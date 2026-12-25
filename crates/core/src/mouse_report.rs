//! マウスの操作を, プログラムへ知らせる形にします (xterm の形).

use crate::keys::Mods;

/// プログラムが知らせてほしい操作.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracking {
    /// ボタンを押したときと離したとき.
    Click,
    /// 上に加えて, ボタンを押したままの移動.
    Drag,
    /// 上に加えて, ボタンを押していない移動.
    Motion,
}

/// 知らせる形式.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Format {
    /// 元の形式. 位置を 1 バイトで表す.
    #[default]
    Normal,
    /// 位置を UTF-8 の 1 文字で表す形式 (モード 1005).
    Utf8,
    /// 数字で表す形式 (モード 1006).
    Sgr,
}

/// ボタン.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// 左.
    Left,
    /// 中.
    Middle,
    /// 右.
    Right,
    /// 押していない (移動のとき).
    None,
    /// ホイールを上へ.
    WheelUp,
    /// ホイールを下へ.
    WheelDown,
}

/// 操作の種類.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 押した (ホイールも).
    Press,
    /// 離した.
    Release,
    /// 移動した.
    Motion,
}

/// 元の形式で表せる, 最大の位置 (1 から). これより大きいと 1 バイトの文字にならない.
const NORMAL_MAX: usize = 95;
/// UTF-8 の形式で表せる, 最大の位置 (1 から).
const UTF8_MAX: usize = 2015;

/// マウスの操作を, プログラムへ送る文字列にします.
///
/// # Arguments
///
/// * `kind` - 操作の種類.
/// * `button` - ボタン.
/// * `row` - 行 (0 から).
/// * `col` - 桁 (0 から).
/// * `mods` - 修飾キー.
/// * `format` - 知らせる形式.
///
/// # Returns
///
/// 送る文字列. 形式で表せない位置は [`None`].
pub fn encode(
    kind: Kind,
    button: Button,
    row: usize,
    col: usize,
    mods: Mods,
    format: Format,
) -> Option<String> {
    let mut code: u8 = match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::None => 3,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
    };
    // SGR 以外は, どのボタンを離したかを表せない
    if kind == Kind::Release && format != Format::Sgr {
        code = 3;
    }
    if kind == Kind::Motion {
        code += 32;
    }
    code += 4 * u8::from(mods.shift) + 8 * u8::from(mods.alt) + 16 * u8::from(mods.ctrl);
    let (x, y) = (col + 1, row + 1);
    if format == Format::Sgr {
        let last = if kind == Kind::Release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{x};{y}{last}"));
    }
    let max = if format == Format::Utf8 {
        UTF8_MAX
    } else {
        NORMAL_MAX
    };
    let character = |value: usize| {
        (value <= max)
            .then(|| char::from_u32(value as u32 + 32))
            .flatten()
    };
    Some(format!(
        "\x1b[M{}{}{}",
        char::from(code + 32),
        character(x)?,
        character(y)?
    ))
}
