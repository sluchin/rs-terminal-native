use alacritty_terminal::grid::Dimensions;
use rs_terminal_native_core::terminal::{Cell, Size, Terminal};

const SIZE: Size = Size { cols: 10, rows: 3 };

fn cell(row: usize, col: usize, text: &str, wide: bool) -> Cell {
    Cell {
        row,
        col,
        text: text.to_string(),
        wide,
    }
}

#[test]
fn places_wide_and_combining_characters() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance("漢a\r\ne\u{301} b".as_bytes());
    let screen = terminal.screen();
    assert_eq!(
        screen.cells,
        vec![
            cell(0, 0, "漢", true),
            cell(0, 2, "a", false),
            cell(1, 0, "e\u{301}", false),
            cell(1, 2, "b", false),
        ]
    );
    assert_eq!(screen.cursor, (1, 3));
    assert!(screen.cursor_visible);
}

#[test]
fn replies_to_queries_and_keeps_the_title() {
    let mut terminal = Terminal::new(SIZE);
    assert_eq!(terminal.advance(b"ab\x1b[6n"), "\x1b[1;3R");
    assert_eq!(terminal.title(), None);
    terminal.advance(b"\x1b]0;hello\x07");
    assert_eq!(terminal.title(), Some("hello"));
    // ベルは, 何も返さない
    assert_eq!(terminal.advance(b"\x07"), "");
    // 積んでおいた, タイトルの無い状態に戻すと, 消える
    terminal.advance(b"\x1b]0;\x07\x1bc\x1b[22;0t\x1b]0;again\x07");
    assert_eq!(terminal.title(), Some("again"));
    terminal.advance(b"\x1b[23;0t");
}

#[test]
fn follows_modes_and_resizing() {
    let mut terminal = Terminal::new(SIZE);
    assert!(!terminal.app_cursor());
    terminal.advance(b"\x1b[?1h\x1b[?25l");
    assert!(terminal.app_cursor());
    assert!(!terminal.screen().cursor_visible);
    terminal.advance(b"123456789");
    // 折り返し直して, 上の行は履歴に送られる
    terminal.resize(Size { cols: 5, rows: 3 });
    let last = terminal.screen().cells.pop().unwrap();
    assert_eq!((last.row, last.col, last.text.as_str()), (0, 3, "9"));
}

#[test]
fn reports_its_dimensions() {
    assert_eq!(SIZE.columns(), 10);
    assert_eq!(SIZE.screen_lines(), 3);
    assert_eq!(SIZE.total_lines(), 3);
}
