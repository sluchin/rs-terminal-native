//! 画面の入力を, 端末へ送る文字列にします.

use eframe::egui::{Event, ImeEvent, Key as EguiKey, Modifiers, MouseWheelUnit};
use rs_terminal_native_core::keys::{encode, Key, Mods};
use rs_terminal_native_core::layout::{Command, Direction};
use rs_terminal_native_core::paste;
use rs_terminal_native_core::terminal::{Modes, Scroll};

/// ホイールの 1 目盛りで移動する行数.
const WHEEL_LINES: f32 = 3.0;

/// 入力の状態.
#[derive(Debug, Default)]
pub struct Input {
    /// IME で変換中の文字. 変換していなければ空.
    pub preedit: String,
    /// 1 行に満たないで残った, ホイールの移動量 (行).
    wheel: f32,
}

/// 画面の出来事から決まる操作.
#[derive(Debug, Default, PartialEq)]
pub struct Actions {
    /// 端末へ送る文字列.
    pub data: String,
    /// 表示する位置の移動 (順に行う).
    pub scrolls: Vec<Scroll>,
    /// 選んでいる文字列をコピーする.
    pub copy: bool,
    /// クリップボードの文字列を貼り付ける (文字列は, 後の出来事で届く).
    pub paste: bool,
    /// プログラムへ通知する, ホイールの目盛りの数 (正の数は上).
    pub wheel: i32,
    /// タブと画面を変える操作 (順に行う).
    pub commands: Vec<Command>,
}

impl Input {
    /// 画面の出来事を順に処理して, 行う操作を返します.
    ///
    /// # Arguments
    ///
    /// * `events` - 画面の出来事.
    /// * `modifiers` - 押している修飾キー.
    /// * `modes` - 端末の状態.
    /// * `cell_height` - 1 行の高さ (ホイールの移動量が点のときに使う).
    pub fn translate(
        &mut self,
        events: &[Event],
        modifiers: Modifiers,
        modes: Modes,
        cell_height: f32,
    ) -> Actions {
        let mut actions = Actions::default();
        let out = &mut actions.data;
        let reports = modes.mouse.is_some() && !modifiers.shift;
        for event in events {
            match event {
                Event::Ime(ImeEvent::Preedit { text, .. }) => {
                    self.preedit.clone_from(text);
                    // 変換を始めたら, 入力する位置を表示する
                    if !text.is_empty() {
                        actions.scrolls.push(Scroll::Bottom);
                    }
                }
                Event::Ime(ImeEvent::Commit(text)) => {
                    self.preedit.clear();
                    out.push_str(text);
                }
                // Alt と押した文字は, キーの出来事で送る
                Event::Text(text) if !modifiers.alt => out.push_str(text),
                // プログラムがマウスを要求している間の中クリックは, 貼り付けない
                Event::MiddleClickPaste { .. } if reports => {}
                Event::Paste(text) | Event::MiddleClickPaste { text, .. } => {
                    out.push_str(&paste::encode(text, modes.bracketed_paste));
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if shortcut(*key, *modifiers).is_some() => {
                    actions.commands.extend(shortcut(*key, *modifiers));
                }
                // rs-terminal と同じく, Ctrl (macOS は Cmd) と Shift を押して, コピーと貼り付けをする
                Event::Key {
                    key: key @ (EguiKey::C | EguiKey::V),
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command && modifiers.shift && !modifiers.alt => {
                    if *key == EguiKey::C {
                        actions.copy = true;
                    } else {
                        actions.paste = true;
                    }
                }
                Event::Key {
                    key: key @ (EguiKey::PageUp | EguiKey::PageDown),
                    pressed: true,
                    modifiers,
                    ..
                } if self.preedit.is_empty() && modifiers.shift_only() && !modes.alt_screen => {
                    actions.scrolls.push(if *key == EguiKey::PageUp {
                        Scroll::PageUp
                    } else {
                        Scroll::PageDown
                    });
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if self.preedit.is_empty() => {
                    let mods = Mods {
                        ctrl: modifiers.ctrl,
                        alt: modifiers.alt,
                        shift: modifiers.shift,
                    };
                    if let Some(text) =
                        terminal_key(*key).and_then(|key| encode(key, mods, modes.app_cursor))
                    {
                        out.push_str(&text);
                    }
                }
                Event::MouseWheel { unit, delta, .. } => {
                    // 通知するときは, 1 目盛りを 1 回にする
                    let per_notch = if reports { 1.0 } else { WHEEL_LINES };
                    let lines = self.wheel_lines(*unit, delta.y, cell_height, per_notch);
                    if lines == 0 {
                        continue;
                    }
                    if reports {
                        actions.wheel += lines;
                    } else if !modes.alt_screen {
                        actions.scrolls.push(Scroll::Lines(lines));
                    } else if modes.alt_scroll {
                        let key = if lines > 0 { Key::Up } else { Key::Down };
                        if let Some(text) = encode(key, Mods::default(), modes.app_cursor) {
                            out.push_str(&text.repeat(lines.unsigned_abs() as usize));
                        }
                    }
                }
                _ => {}
            }
        }
        // 入力を送るときは, 最新の行を表示する (ホイールから作った矢印キーは, 別の画面だけ)
        if !actions.data.is_empty() {
            actions.scrolls.push(Scroll::Bottom);
        }
        actions
    }

    /// ホイールの移動量を, 移動する行数にします (正の数は, 過去の方へ).
    fn wheel_lines(
        &mut self,
        unit: MouseWheelUnit,
        delta: f32,
        cell_height: f32,
        per_notch: f32,
    ) -> i32 {
        self.wheel += match unit {
            MouseWheelUnit::Point => delta / cell_height,
            // 1 画面分の移動は, ホイールの装置からは届かないので, 行と同じに扱う
            MouseWheelUnit::Line | MouseWheelUnit::Page => delta * per_notch,
        };
        let lines = self.wheel.trunc();
        self.wheel -= lines;
        lines as i32
    }
}

/// タブと画面を操作するキー (rs-terminal の既定の割り当て).
fn shortcut(key: EguiKey, modifiers: Modifiers) -> Option<Command> {
    if !modifiers.command || modifiers.alt {
        return None;
    }
    Some(match (key, modifiers.shift) {
        (EguiKey::T, true) => Command::NewTab,
        (EguiKey::W, true) => Command::CloseActivePane,
        (EguiKey::E, true) => Command::Split(Direction::Row),
        (EguiKey::O, true) => Command::Split(Direction::Column),
        (EguiKey::PageDown, false) => Command::Cycle(1),
        (EguiKey::PageUp, false) => Command::Cycle(-1),
        (EguiKey::PageDown, true) => Command::MoveActive(1),
        (EguiKey::PageUp, true) => Command::MoveActive(-1),
        _ => return None,
    })
}

/// `egui` のキーを, 端末のキーにします.
fn terminal_key(key: EguiKey) -> Option<Key> {
    Some(match key {
        EguiKey::Enter => Key::Enter,
        EguiKey::Tab => Key::Tab,
        EguiKey::Backspace => Key::Backspace,
        EguiKey::Escape => Key::Escape,
        EguiKey::ArrowUp => Key::Up,
        EguiKey::ArrowDown => Key::Down,
        EguiKey::ArrowLeft => Key::Left,
        EguiKey::ArrowRight => Key::Right,
        EguiKey::Home => Key::Home,
        EguiKey::End => Key::End,
        EguiKey::PageUp => Key::PageUp,
        EguiKey::PageDown => Key::PageDown,
        EguiKey::Insert => Key::Insert,
        EguiKey::Delete => Key::Delete,
        EguiKey::F1 => Key::Function(1),
        EguiKey::F2 => Key::Function(2),
        EguiKey::F3 => Key::Function(3),
        EguiKey::F4 => Key::Function(4),
        EguiKey::F5 => Key::Function(5),
        EguiKey::F6 => Key::Function(6),
        EguiKey::F7 => Key::Function(7),
        EguiKey::F8 => Key::Function(8),
        EguiKey::F9 => Key::Function(9),
        EguiKey::F10 => Key::Function(10),
        EguiKey::F11 => Key::Function(11),
        EguiKey::F12 => Key::Function(12),
        EguiKey::Space => Key::Char(' '),
        EguiKey::OpenBracket => Key::Char('['),
        EguiKey::CloseBracket => Key::Char(']'),
        EguiKey::Backslash => Key::Char('\\'),
        EguiKey::Slash => Key::Char('/'),
        EguiKey::Minus => Key::Char('_'),
        // 英字は, キーの名前が 1 文字の大文字
        other => {
            let mut name = other.name().chars();
            match (name.next(), name.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Key::Char(c.to_ascii_lowercase()),
                _ => return None,
            }
        }
    })
}
