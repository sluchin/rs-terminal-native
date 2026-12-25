//! 端末の色の指定を, 表示する RGB にします.
//!
//! 16 色は, rs-terminal (xterm.js の既定の色) と同じです.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

/// 表示する色.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `#rgb` か `#rrggbb` の形の色を解釈します.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.trim().strip_prefix('#')?;
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(digits, 16).ok()?;
        let byte = |shift: u32| (value >> shift) as u8;
        match digits.len() {
            3 => {
                let double = |shift: u32| (byte(shift) & 0xf) * 0x11;
                Some(Rgb(double(8), double(4), double(0)))
            }
            6 => Some(Rgb(byte(16), byte(8), byte(0))),
            _ => None,
        }
    }
}

/// 指定の無い文字と背景の色.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// 文字の色.
    pub foreground: Rgb,
    /// 背景の色.
    pub background: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            foreground: Rgb(0xd4, 0xd4, 0xd4),
            background: Rgb(0x1e, 0x1e, 0x1e),
        }
    }
}

/// 0 から 15 の色.
const ANSI: [Rgb; 16] = [
    Rgb(0x2e, 0x34, 0x36),
    Rgb(0xcc, 0x00, 0x00),
    Rgb(0x4e, 0x9a, 0x06),
    Rgb(0xc4, 0xa0, 0x00),
    Rgb(0x34, 0x65, 0xa4),
    Rgb(0x75, 0x50, 0x7b),
    Rgb(0x06, 0x98, 0x9a),
    Rgb(0xd3, 0xd7, 0xcf),
    Rgb(0x55, 0x57, 0x53),
    Rgb(0xef, 0x29, 0x29),
    Rgb(0x8a, 0xe2, 0x34),
    Rgb(0xfc, 0xe9, 0x4f),
    Rgb(0x72, 0x9f, 0xcf),
    Rgb(0xad, 0x7f, 0xa8),
    Rgb(0x34, 0xe2, 0xe2),
    Rgb(0xee, 0xee, 0xec),
];

/// 薄く表示する色.
pub(crate) fn dim(color: Rgb) -> Rgb {
    let scale = |value: u8| (u16::from(value) * 2 / 3) as u8;
    Rgb(scale(color.0), scale(color.1), scale(color.2))
}

/// 256 色の番号の色.
fn indexed(index: u8) -> Rgb {
    match index {
        0..=15 => ANSI[usize::from(index)],
        16..=231 => {
            let n = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            Rgb(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        _ => {
            let gray = 8 + 10 * (index - 232);
            Rgb(gray, gray, gray)
        }
    }
}

/// 色の番号 (`alacritty_terminal` の並び) の色. プログラムが変えていれば, その色.
fn numbered(index: usize, colors: &Colors, theme: Theme) -> Rgb {
    if let Some(rgb) = colors[index] {
        return Rgb(rgb.r, rgb.g, rgb.b);
    }
    match u8::try_from(index) {
        Ok(index) => indexed(index),
        Err(_) if index == NamedColor::Background as usize => theme.background,
        Err(_) => theme.foreground,
    }
}

/// 文字か背景の色の指定を, 表示する色にします.
///
/// # Arguments
///
/// * `color` - 色の指定.
/// * `bright` - 16 色の前半 (0 から 7) を, 明るい色にするかどうか (太字の文字).
/// * `colors` - プログラムが変えた色.
/// * `theme` - 指定の無いときの色.
pub(crate) fn resolve(color: Color, bright: bool, colors: &Colors, theme: Theme) -> Rgb {
    let brighten = |index: usize| {
        if bright && index < 8 {
            index + 8
        } else {
            index
        }
    };
    match color {
        Color::Spec(rgb) => Rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(index) => numbered(brighten(usize::from(index)), colors, theme),
        Color::Named(name) => numbered(brighten(name as usize), colors, theme),
    }
}
