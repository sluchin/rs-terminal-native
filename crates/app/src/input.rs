//! 画面の入力を, 端末へ送る文字列にします.

use eframe::egui::{Event, ImeEvent, Key as EguiKey, Modifiers};
use rs_terminal_native_core::keys::{encode, Key, Mods};

/// 入力の状態.
#[derive(Debug, Default)]
pub struct Input {
    /// IME で変換中の文字. 変換していなければ空.
    pub preedit: String,
}

impl Input {
    /// 画面の出来事を順に処理して, 端末へ送る文字列を返します.
    ///
    /// # Arguments
    ///
    /// * `events` - 画面の出来事.
    /// * `modifiers` - 押している修飾キー.
    /// * `app_cursor` - アプリケーションカーソルモードかどうか.
    pub fn translate(
        &mut self,
        events: &[Event],
        modifiers: Modifiers,
        app_cursor: bool,
    ) -> String {
        let mut out = String::new();
        for event in events {
            match event {
                Event::Ime(ImeEvent::Preedit { text, .. }) => self.preedit.clone_from(text),
                Event::Ime(ImeEvent::Commit(text)) => {
                    self.preedit.clear();
                    out.push_str(text);
                }
                // Alt と押した文字は, キーの出来事で送る
                Event::Text(text) if !modifiers.alt => out.push_str(text),
                Event::Paste(text) => out.push_str(text),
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
                        terminal_key(*key).and_then(|key| encode(key, mods, app_cursor))
                    {
                        out.push_str(&text);
                    }
                }
                _ => {}
            }
        }
        out
    }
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
