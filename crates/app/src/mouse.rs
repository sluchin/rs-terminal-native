//! マウスの操作を, 文字を選ぶ操作にします.

use eframe::egui::{Event, PointerButton, Pos2, Rect, Vec2};
use rs_terminal_native_core::terminal::{Position, Scroll, Size, Unit};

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
    fn position(&self, pos: Pos2) -> Position {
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

/// 文字を選ぶ操作 (順に行う).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 選び始める.
    Start(Position, Unit),
    /// 範囲を広げる.
    Extend(Position),
    /// 表示する位置を移動する.
    Scroll(Scroll),
    /// 選び終わった.
    Finish,
}

/// マウスの状態.
#[derive(Debug, Default)]
pub struct Mouse {
    /// ドラッグ中なら, マウスの位置.
    drag: Option<Pos2>,
    /// 直前のクリックの時刻, 位置, 続けた回数.
    click: Option<(f64, usize, usize, u8)>,
    /// 画面の外へのドラッグで, 最後に移動した時刻.
    scrolled: f64,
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
    pub fn translate(&mut self, events: &[Event], time: f64, grid: Grid) -> Vec<Action> {
        let mut actions = Vec::new();
        for event in events {
            match event {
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
