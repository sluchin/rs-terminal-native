//! キーの割り当てを解釈して, 押されたキーから操作を決めます.

use eframe::egui::{Key, Modifiers};
use rs_terminal_native_core::config::Keybindings;
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::{Command, Direction};

/// キーで呼ぶ操作.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// タブと画面を変える.
    Layout(Command),
    /// 選んでいる文字列をコピーする.
    Copy,
    /// クリップボードの文字列を貼り付ける.
    Paste,
    /// クリップボードの履歴を開く.
    History,
    /// 全ての文字を選ぶ.
    SelectAll,
    /// 検索の入力欄を開く.
    Find,
}

/// 割り当てた 1 つのキー.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    /// キー.
    pub key: Key,
    /// Ctrl か Cmd のどちらか (設定の `Mod`).
    pub command: bool,
    /// Ctrl.
    pub ctrl: bool,
    /// Cmd.
    pub meta: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
}

impl Chord {
    /// 押されたキーが, この割り当てに合うかどうか.
    fn matches(self, key: Key, modifiers: Modifiers) -> bool {
        let main = if self.command {
            modifiers.command || modifiers.ctrl || modifiers.mac_cmd
        } else {
            modifiers.ctrl == self.ctrl && modifiers.mac_cmd == self.meta
        };
        key == self.key && main && modifiers.alt == self.alt && modifiers.shift == self.shift
    }
}

/// キーの名前をキーにする (大文字と小文字を区別しない).
fn key_of(name: &str) -> Option<Key> {
    let name = name.to_ascii_lowercase();
    let name = match name.strip_prefix("arrow").unwrap_or(&name) {
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "home" => "Home",
        "end" => "End",
        "tab" => "Tab",
        "enter" => "Enter",
        "space" => "Space",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "insert" => "Insert",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        // 英字, 数字, F1 から F12
        other => {
            let single = other.len() == 1 && other.chars().all(|c| c.is_ascii_alphanumeric());
            let function = other
                .strip_prefix('f')
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| (1..=12).contains(&n));
            return (single || function)
                .then(|| Key::from_name(&other.to_ascii_uppercase()))
                .flatten();
        }
    };
    Key::from_name(name)
}

/// `Mod+Shift+T` の形の文字列を解釈します.
///
/// # Errors
///
/// 解釈できないときは, 理由.
pub fn parse_chord(text: &str, language: Language) -> Result<Chord, String> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let name = parts.pop().unwrap_or_default();
    let mut chord = Chord {
        key: key_of(name).ok_or_else(|| {
            language.pick(
                format!("知らないキーの名前です: {name}"),
                format!("Unknown key name: {name}"),
            )
        })?,
        command: false,
        ctrl: false,
        meta: false,
        alt: false,
        shift: false,
    };
    for name in parts {
        match name.to_ascii_lowercase().as_str() {
            "mod" => chord.command = true,
            "ctrl" | "control" => chord.ctrl = true,
            "cmd" | "meta" | "super" => chord.meta = true,
            "alt" | "option" => chord.alt = true,
            "shift" => chord.shift = true,
            _ => {
                return Err(language.pick(
                    format!("知らない修飾キーの名前です: {name}"),
                    format!("Unknown modifier key name: {name}"),
                ))
            }
        }
    }
    // 文字を打つだけのキーを奪わないようにする
    if !(chord.command || chord.ctrl || chord.meta || chord.alt) {
        return Err(language
            .pick(
                "Mod, Ctrl, Cmd, Alt のどれかが必要です",
                "One of Mod, Ctrl, Cmd and Alt is required",
            )
            .to_string());
    }
    Ok(chord)
}

/// キーの割り当て全体.
#[derive(Debug, Clone)]
pub struct Keymap {
    entries: Vec<(Chord, Action)>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::build(&Keybindings::default(), Language::default()).0
    }
}

impl Keymap {
    /// 設定から作ります. 空の割り当ては外し, 解釈できないものと重複は, 外して理由を返します.
    pub fn build(bindings: &Keybindings, language: Language) -> (Self, Vec<String>) {
        let layout = Action::Layout;
        let all = [
            ("newTab", &bindings.new_tab, layout(Command::NewTab)),
            (
                "closePane",
                &bindings.close_pane,
                layout(Command::CloseActivePane),
            ),
            (
                "splitRow",
                &bindings.split_row,
                layout(Command::Split(Direction::Row)),
            ),
            (
                "splitColumn",
                &bindings.split_column,
                layout(Command::Split(Direction::Column)),
            ),
            ("nextTab", &bindings.next_tab, layout(Command::Cycle(1))),
            ("prevTab", &bindings.prev_tab, layout(Command::Cycle(-1))),
            (
                "moveTabNext",
                &bindings.move_tab_next,
                layout(Command::MoveActive(1)),
            ),
            (
                "moveTabPrev",
                &bindings.move_tab_prev,
                layout(Command::MoveActive(-1)),
            ),
            ("find", &bindings.find, Action::Find),
            ("copy", &bindings.copy, Action::Copy),
            ("paste", &bindings.paste, Action::Paste),
            ("pasteHistory", &bindings.paste_history, Action::History),
            ("selectAll", &bindings.select_all, Action::SelectAll),
        ];
        let mut entries: Vec<(Chord, Action)> = Vec::new();
        let mut names = Vec::new();
        let mut errors = Vec::new();
        for (name, text, action) in all {
            if text.is_empty() {
                continue;
            }
            let chord = parse_chord(text, language).and_then(|chord| {
                match entries.iter().position(|(used, _)| *used == chord) {
                    Some(index) => Err(language.pick(
                        format!("{} と同じキーです", names[index]),
                        format!("The same key as {}", names[index]),
                    )),
                    None => Ok(chord),
                }
            });
            match chord {
                Ok(chord) => {
                    entries.push((chord, action));
                    names.push(name);
                }
                Err(reason) => errors.push(language.pick(
                    format!("キーの割り当て {name} ({text}): {reason}"),
                    format!("Key binding {name} ({text}): {reason}"),
                )),
            }
        }
        (Self { entries }, errors)
    }

    /// 押されたキーに割り当てた操作.
    pub fn action(&self, key: Key, modifiers: Modifiers) -> Option<&Action> {
        self.entries
            .iter()
            .find(|(chord, _)| chord.matches(key, modifiers))
            .map(|(_, action)| action)
    }
}
