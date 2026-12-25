//! 画面と履歴の中の文字列を探します. 向きと探し始める位置は, rs-terminal (xterm.js) と同じです.

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Boundary, Column, Direction, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::search::RegexSearch;
use alacritty_terminal::term::Term;

/// 検索の方法.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// 大文字と小文字を区別する.
    pub case_sensitive: bool,
    /// 文字列を正規表現として扱う.
    pub regex: bool,
}

/// 探す向き.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Find {
    /// 入力の途中. いま一致している位置も含めて, 後ろへ探す.
    Incremental,
    /// 後ろ (下) へ.
    Next,
    /// 前 (上) へ.
    Previous,
}

/// 端末に表示している行を, この行数より上に置かない (検索の入力欄に隠れる).
const HIDDEN_ROWS: i32 = 2;

/// 探す文字列を, 正規表現にする.
fn compile(query: &str, options: Options) -> Result<RegexSearch, String> {
    let case = if options.case_sensitive {
        "(?-i)"
    } else {
        "(?i)"
    };
    let body = if options.regex {
        query.to_string()
    } else {
        regex_syntax::escape(query)
    };
    RegexSearch::new(&format!("{case}{body}")).map_err(|error| error.to_string())
}

/// 一致した箇所を選んで, 表示します.
///
/// 見つからないときと, 空の文字列は, 選んでいる範囲を消します.
///
/// # Returns
///
/// 見つかったかどうか.
///
/// # Errors
///
/// 正規表現が正しくないとき.
pub(crate) fn search<T: alacritty_terminal::event::EventListener>(
    term: &mut Term<T>,
    query: &str,
    options: Options,
    find: Find,
) -> Result<bool, String> {
    if query.is_empty() {
        term.selection = None;
        return Ok(false);
    }
    let mut regex = compile(query, options)?;
    let selection = term.selection.as_ref();
    let selected = selection.and_then(|selection| selection.to_range(term));
    let (direction, side) = match find {
        Find::Previous => (Direction::Left, Side::Right),
        Find::Incremental | Find::Next => (Direction::Right, Side::Left),
    };
    let origin = match (find, selected) {
        (Find::Previous, Some(range)) => range.start.sub(term, Boundary::None, 1),
        (Find::Previous, None) => Point::new(term.bottommost_line(), term.last_column()),
        (Find::Next, Some(range)) => range.end.add(term, Boundary::None, 1),
        (Find::Incremental, Some(range)) => range.start,
        (_, None) => Point::new(term.topmost_line(), Column(0)),
    };
    let Some(found) = term.search_next(&mut regex, origin, direction, side, None) else {
        term.selection = None;
        return Ok(false);
    };
    let mut selection = Selection::new(SelectionType::Simple, *found.start(), Side::Left);
    selection.update(*found.end(), Side::Right);
    term.selection = Some(selection);
    reveal(term, found.start().line.0);
    Ok(true)
}

/// 行が表示の外にあれば, 中央に来るように移動する.
fn reveal<T: alacritty_terminal::event::EventListener>(term: &mut Term<T>, line: i32) {
    let offset = term.grid().display_offset() as i32;
    let rows = term.screen_lines() as i32;
    let row = line + offset;
    if !(HIDDEN_ROWS..rows).contains(&row) {
        // 範囲の外の移動量は, 端で止まる
        term.scroll_display(Scroll::Delta(rows / 2 - row));
    }
}
