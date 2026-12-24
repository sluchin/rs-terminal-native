//! キーを, 端末へ送るバイト列にします (xterm の形).
//!
//! 文字の入力と IME の確定した文字は, そのまま送るので, ここでは扱いません.

/// 文字の入力にならないキー, または修飾キーと押した文字のキー.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Enter.
    Enter,
    /// Tab.
    Tab,
    /// Backspace.
    Backspace,
    /// Escape.
    Escape,
    /// 上.
    Up,
    /// 下.
    Down,
    /// 左.
    Left,
    /// 右.
    Right,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Insert.
    Insert,
    /// Delete.
    Delete,
    /// ファンクションキー (1 から 12).
    Function(u8),
    /// 文字のキー (英字は小文字).
    Char(char),
}

/// 一緒に押した修飾キー.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    /// Ctrl.
    pub ctrl: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
}

/// キーを, 端末へ送る文字列にします.
///
/// # Arguments
///
/// * `key` - 押したキー.
/// * `mods` - 修飾キー.
/// * `app_cursor` - アプリケーションカーソルモードかどうか.
///
/// # Returns
///
/// 送る文字列. 文字の入力として届くもの (修飾の無い文字のキー) は [`None`].
pub fn encode(key: Key, mods: Mods, app_cursor: bool) -> Option<String> {
    // xterm の修飾の番号
    let modifier = 1 + u8::from(mods.shift) + 2 * u8::from(mods.alt) + 4 * u8::from(mods.ctrl);
    let prefix = if mods.alt { "\x1b" } else { "" };
    let cursor = |last: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{last}")
        } else if app_cursor {
            format!("\x1bO{last}")
        } else {
            format!("\x1b[{last}")
        }
    };
    let tilde = |number: u8| {
        if modifier > 1 {
            format!("\x1b[{number};{modifier}~")
        } else {
            format!("\x1b[{number}~")
        }
    };
    Some(match key {
        Key::Enter => format!("{prefix}\r"),
        Key::Tab if mods.shift => "\x1b[Z".to_string(),
        Key::Tab => format!("{prefix}\t"),
        Key::Backspace if mods.ctrl => format!("{prefix}\x08"),
        Key::Backspace => format!("{prefix}\x7f"),
        Key::Escape => format!("{prefix}\x1b"),
        Key::Up => cursor('A'),
        Key::Down => cursor('B'),
        Key::Right => cursor('C'),
        Key::Left => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Function(n @ 1..=4) => {
            let last = char::from(b'P' + n - 1);
            if modifier > 1 {
                format!("\x1b[1;{modifier}{last}")
            } else {
                format!("\x1bO{last}")
            }
        }
        Key::Function(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)]),
        Key::Function(_) => return None,
        Key::Char(c) if mods.ctrl => format!("{prefix}{}", control(c)?),
        Key::Char(c) if mods.alt => {
            let c = if mods.shift {
                c.to_ascii_uppercase()
            } else {
                c
            };
            format!("\x1b{c}")
        }
        Key::Char(_) => return None,
    })
}

/// Ctrl と押した文字の, 制御文字.
fn control(c: char) -> Option<char> {
    let code = match c {
        'a'..='z' => c as u8 - b'a' + 1,
        ' ' | '@' => 0,
        '[' => 27,
        '\\' => 28,
        ']' => 29,
        '^' => 30,
        '_' | '/' => 31,
        _ => return None,
    };
    Some(char::from(code))
}
