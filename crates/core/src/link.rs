//! 画面の位置にある, http と https のリンクを調べます.
//!
//! 端末の出力は信用できないので, ほかの種類の URL は返さない.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::Term;

/// 折り返した行を, 前と後ろにたどる行数の上限.
const WRAPPED_LINES: i32 = 100;

/// `point` の位置にあるリンクの URL.
///
/// プログラムが OSC 8 で指定したリンクを先に使い, 無ければ, 画面の文字から探す
/// (折り返した行は, つなげる).
pub(crate) fn at<T>(term: &Term<T>, mut point: Point) -> Option<String> {
    let grid = term.grid();
    // 全角の文字の右半分は, 左の桁にする
    if grid[point].flags.contains(Flags::WIDE_CHAR_SPACER) {
        point.column -= 1;
    }
    if let Some(link) = grid[point].hyperlink() {
        return Some(link.uri().to_string()).filter(|uri| scheme(uri.chars()).is_some());
    }
    let last = grid.last_column();
    let wraps = |line: Line| grid[line][last].flags.contains(Flags::WRAPLINE);
    let mut top = point.line;
    let limit = (point.line - WRAPPED_LINES).max(grid.topmost_line());
    while top > limit && wraps(top - 1) {
        top -= 1;
    }
    let mut bottom = point.line;
    let limit = (point.line + WRAPPED_LINES).min(grid.bottommost_line());
    while bottom < limit && wraps(bottom) {
        bottom += 1;
    }
    let spacers = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
    let mut chars = Vec::new();
    let mut clicked = 0;
    for line in top.0..=bottom.0 {
        for column in 0..grid.columns() {
            let here = Point::new(Line(line), Column(column));
            let cell = &grid[here];
            if !cell.flags.intersects(spacers) {
                if here == point {
                    clicked = chars.len();
                }
                chars.push(cell.c);
            }
        }
    }
    find(&chars, clicked)
}

/// `http://` か `https://` で始まれば, その長さ. 大文字と小文字は区別しない.
fn scheme(text: impl Iterator<Item = char> + Clone) -> Option<usize> {
    ["http://", "https://"].into_iter().find_map(|prefix| {
        let head = text.clone().take(prefix.len());
        head.map(|c| c.to_ascii_lowercase())
            .eq(prefix.chars())
            .then_some(prefix.len())
    })
}

/// `index` の文字を含むリンク. 区切りの文字は, rs-terminal (xterm.js) に合わせる.
fn find(chars: &[char], index: usize) -> Option<String> {
    let stops = |c: char| c.is_whitespace() || c.is_control() || "\"'!*(){}|\\^<>`".contains(c);
    let mut start = 0;
    while start <= index {
        let Some(length) = scheme(chars[start..].iter().copied()) else {
            start += 1;
            continue;
        };
        let body = start + length;
        let mut end = body;
        while end < chars.len() && !stops(chars[end]) {
            end += 1;
        }
        // 文の区切りは, URL に含めない
        while end > body && ":,.?~[]".contains(chars[end - 1]) {
            end -= 1;
        }
        if end > body && index < end {
            return Some(chars[start..end].iter().collect());
        }
        start = end;
    }
    None
}
