//! マウスの操作を, 文字を選ぶ操作か, プログラムへの通知にします.
//!
//! プログラムがマウスの操作を要求している間は, 通知する. Shift を押すと, 文字を選ぶ.
//! リンクの上の Ctrl+クリック (macOS は Cmd+クリック) は, どちらでもリンクを開く.

use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2};
use rs_terminal_native_core::keys::Mods;
use rs_terminal_native_core::mouse_report::{encode, Button, Kind, Tracking};
use rs_terminal_native_core::terminal::{Modes, Position, Scroll, Size, Unit};

/// 続けたクリックとみなす時間 (秒).
const MULTI_CLICK_TIME: f64 = 0.4;
/// 画面の外へドラッグしているときに, 1 行移動する間隔 (秒).
pub const AUTO_SCROLL_INTERVAL: f64 = 0.05;

/// 端末を表示している場所.
#[derive(Debug, Clone, Copy)]
pub struct Grid {
    /// 表示している範囲.
    pub area: Rect,
    /// 1 文字の大きさ.
    pub cell: Vec2,
    /// 端末の大きさ.
    pub size: Size,
}

impl Grid {
    /// 画面の点に, 一番近い文字の位置.
    pub fn position(&self, pos: Pos2) -> Position {
        let cols = f32::from(self.size.cols);
        let x = ((pos.x - self.area.left()) / self.cell.x).clamp(0.0, cols - 0.01);
        let rows = f32::from(self.size.rows);
        let y = ((pos.y - self.area.top()) / self.cell.y).clamp(0.0, rows - 0.01);
        Position {
            row: y as usize,
            col: x as usize,
            right: x.fract() >= 0.5,
        }
    }
}

/// マウスによる操作 (順に行う).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 選び始める.
    Start(Position, Unit),
    /// 範囲を広げる.
    Extend(Position),
    /// 表示する位置を移動する.
    Scroll(Scroll),
    /// 選び終わった.
    Finish,
    /// クリップボードから貼り付ける.
    Paste,
    /// プログラムへ送る.
    Report(String),
    /// リンクを既定のブラウザーで開く.
    Open(String),
}

/// マウスの状態.
#[derive(Debug, Default)]
pub struct Mouse {
    /// 右クリックで貼り付けるかどうか.
    pub right_click_paste: bool,
    /// ドラッグ中なら, マウスの位置.
    drag: Option<Pos2>,
    /// 直前のクリックの時刻, 位置, 続けた回数.
    click: Option<(f64, usize, usize, u8)>,
    /// 画面の外へのドラッグで, 最後に移動した時刻.
    scrolled: f64,
    /// プログラムへ通知した, 押したままのボタン.
    held: Option<(PointerButton, Button)>,
    /// マウスの位置.
    pointer: Pos2,
    /// 直前に通知した移動先 (行, 桁).
    moved: Option<(usize, usize)>,
}

impl Mouse {
    /// ドラッグ中かどうか.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// 画面の出来事を順に処理して, 行う操作を返します.
    ///
    /// # Arguments
    ///
    /// * `events` - 画面の出来事.
    /// * `time` - 現在の時刻 (秒).
    /// * `grid` - 端末を表示している場所.
    /// * `modifiers` - 押している修飾キー.
    /// * `modes` - 端末の状態.
    /// * `link` - 指定した位置にあるリンクの URL を返す関数.
    pub fn translate(
        &mut self,
        events: &[Event],
        time: f64,
        grid: Grid,
        modifiers: Modifiers,
        modes: Modes,
        link: &dyn Fn(Position) -> Option<String>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        for event in events {
            if self.open(event, time, grid, link, &mut actions) {
                continue;
            }
            if self.report(event, grid, modifiers, modes, &mut actions) {
                continue;
            }
            match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed: true,
                    ..
                } if self.right_click_paste && grid.area.contains(*pos) => {
                    actions.push(Action::Paste);
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                } if grid.area.contains(*pos) => {
                    self.drag = Some(*pos);
                    let position = grid.position(*pos);
                    // Shift を押したクリックは, 選んでいる範囲を広げる
                    if modifiers.shift {
                        actions.push(Action::Extend(position));
                    } else {
                        actions.push(Action::Start(position, self.unit(position, time)));
                    }
                }
                Event::PointerMoved(pos) if self.dragging() => {
                    self.drag = Some(*pos);
                    actions.push(Action::Extend(grid.position(*pos)));
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } if self.dragging() => {
                    self.drag = None;
                    actions.push(Action::Extend(grid.position(*pos)));
                    actions.push(Action::Finish);
                }
                _ => {}
            }
        }
        // 上下の外へドラッグしている間は, 一定の間隔で移動して, 範囲を広げる
        if let Some(pos) = self.drag {
            let lines = if pos.y < grid.area.top() {
                1
            } else if pos.y > grid.area.bottom() {
                -1
            } else {
                0
            };
            if lines != 0 && time - self.scrolled >= AUTO_SCROLL_INTERVAL {
                self.scrolled = time;
                actions.push(Action::Scroll(Scroll::Lines(lines)));
                actions.push(Action::Extend(grid.position(pos)));
            }
        }
        actions
    }

    /// リンクの上の Ctrl+クリックを処理します. 処理したら `true`.
    fn open(
        &mut self,
        event: &Event,
        time: f64,
        grid: Grid,
        link: &dyn Fn(Position) -> Option<String>,
        actions: &mut Vec<Action>,
    ) -> bool {
        let Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers,
        } = event
        else {
            return false;
        };
        if !modifiers.command || !grid.area.contains(*pos) {
            return false;
        }
        let position = grid.position(*pos);
        let Some(url) = link(position) else {
            return false;
        };
        // 続けて押しても, 1 回だけ開く
        if self.unit(position, time) == Unit::Char {
            actions.push(Action::Open(url));
        }
        true
    }

    /// プログラムへ通知する出来事を処理します. 処理したら `true`.
    fn report(
        &mut self,
        event: &Event,
        grid: Grid,
        modifiers: Modifiers,
        modes: Modes,
        actions: &mut Vec<Action>,
    ) -> bool {
        let wanted = modes.mouse.is_some() && !modifiers.shift;
        let (kind, button, pos) = match event {
            Event::PointerButton {
                pos,
                button,
                pressed: true,
                ..
            } => {
                self.pointer = *pos;
                // 貼り付けに使う右ボタンは, 渡さない. 渡すと, アプリの側でも貼り付けることがある
                let pastes = self.right_click_paste && *button == PointerButton::Secondary;
                let Some(code) = report_button(*button).filter(|_| !pastes) else {
                    return false;
                };
                if !wanted || !grid.area.contains(*pos) {
                    return false;
                }
                self.held = Some((*button, code));
                (Kind::Press, code, *pos)
            }
            Event::PointerButton {
                pos,
                button,
                pressed: false,
                ..
            } => {
                let Some((_, code)) = self.held.filter(|(held, _)| held == button) else {
                    return false;
                };
                self.held = None;
                (Kind::Release, code, *pos)
            }
            Event::PointerMoved(pos) => {
                self.pointer = *pos;
                let code = self.held.map_or(Button::None, |(_, code)| code);
                let follows = match modes.mouse {
                    Some(Tracking::Motion) => {
                        self.held.is_some()
                            || (wanted && !self.dragging() && grid.area.contains(*pos))
                    }
                    Some(Tracking::Drag) => self.held.is_some(),
                    Some(Tracking::Click) | None => false,
                };
                let position = grid.position(*pos);
                if !follows || self.moved == Some((position.row, position.col)) {
                    // ボタンを押している間の移動は, 文字を選ぶ操作にしない
                    return self.held.is_some();
                }
                (Kind::Motion, code, *pos)
            }
            _ => return false,
        };
        let position = grid.position(pos);
        self.moved = Some((position.row, position.col));
        // 押している間に, プログラムが要求をやめたら, 何も送らない
        if modes.mouse.is_some() {
            actions.extend(
                encode(
                    kind,
                    button,
                    position.row,
                    position.col,
                    mods(modifiers),
                    modes.mouse_format,
                )
                .map(Action::Report),
            );
        }
        true
    }

    /// ホイールの操作を, プログラムへ送る文字列にします.
    ///
    /// # Arguments
    ///
    /// * `notches` - ホイールの目盛りの数 (正の数は上).
    /// * `grid` - 端末を表示している場所.
    /// * `modifiers` - 押している修飾キー.
    /// * `modes` - 端末の状態.
    pub fn wheel(&self, notches: i32, grid: Grid, modifiers: Modifiers, modes: Modes) -> String {
        let button = if notches > 0 {
            Button::WheelUp
        } else {
            Button::WheelDown
        };
        let position = grid.position(self.pointer);
        encode(
            Kind::Press,
            button,
            position.row,
            position.col,
            mods(modifiers),
            modes.mouse_format,
        )
        .map_or_else(String::new, |text| {
            text.repeat(notches.unsigned_abs() as usize)
        })
    }

    /// クリックした回数から, 選ぶ単位を決めます (1 回は文字, 2 回は単語, 3 回は行).
    fn unit(&mut self, position: Position, time: f64) -> Unit {
        let (row, col) = (position.row, position.col);
        let count = match self.click {
            Some((last, r, c, count)) if time - last < MULTI_CLICK_TIME && (r, c) == (row, col) => {
                count % 3 + 1
            }
            _ => 1,
        };
        self.click = Some((time, row, col, count));
        match count {
            1 => Unit::Char,
            2 => Unit::Word,
            _ => Unit::Line,
        }
    }
}

/// プログラムへ通知するボタン.
fn report_button(button: PointerButton) -> Option<Button> {
    match button {
        PointerButton::Primary => Some(Button::Left),
        PointerButton::Middle => Some(Button::Middle),
        PointerButton::Secondary => Some(Button::Right),
        PointerButton::Extra1 | PointerButton::Extra2 => None,
    }
}

/// 通知する修飾キー.
fn mods(modifiers: Modifiers) -> Mods {
    Mods {
        ctrl: modifiers.ctrl,
        alt: modifiers.alt,
        shift: modifiers.shift,
    }
}
