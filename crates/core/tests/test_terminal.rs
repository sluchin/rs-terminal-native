use alacritty_terminal::grid::Dimensions;
use rs_terminal_native_core::colors::{Rgb, Theme};
use rs_terminal_native_core::mouse_report::{Format, Tracking};
use rs_terminal_native_core::terminal::{
    Cell, Modes, Position, Scroll, Size, Span, Terminal, Underline, Unit,
};

const SIZE: Size = Size { cols: 10, rows: 3 };

fn cell(row: usize, col: usize, text: &str, wide: bool) -> Cell {
    Cell {
        row,
        col,
        text: text.to_string(),
        wide,
        fg: Theme::default().foreground,
        bg: None,
        bold: false,
        italic: false,
        underline: Underline::None,
        strikeout: false,
    }
}

#[test]
fn places_wide_and_combining_characters() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance("漢a\r\ne\u{301} b".as_bytes());
    let screen = terminal.screen(Theme::default());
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
    assert!(!terminal.modes().app_cursor);
    terminal.advance(b"\x1b[?1h\x1b[?25l");
    assert!(terminal.modes().app_cursor);
    assert!(!terminal.screen(Theme::default()).cursor_visible);
    terminal.advance(b"123456789");
    // 折り返し直して, 上の行は履歴に送られる
    terminal.resize(Size { cols: 5, rows: 3 });
    let last = terminal.screen(Theme::default()).cells.pop().unwrap();
    assert_eq!((last.row, last.col, last.text.as_str()), (0, 3, "9"));
}

#[test]
fn reports_its_dimensions() {
    assert_eq!(SIZE.columns(), 10);
    assert_eq!(SIZE.screen_lines(), 3);
    assert_eq!(SIZE.total_lines(), 3);
}

/// 出力を反映して, 表示する文字を返す.
fn cells(output: &str) -> Vec<Cell> {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance(output.as_bytes());
    terminal.screen(Theme::default()).cells
}

#[test]
fn resolves_16_colors_256_colors_and_true_color() {
    let cases = [
        ("31", Rgb(0xcc, 0x00, 0x00)),
        ("92", Rgb(0x8a, 0xe2, 0x34)),
        // 太字は, 0 から 7 の色を明るくする
        ("1;31", Rgb(0xef, 0x29, 0x29)),
        ("1;38;5;1", Rgb(0xef, 0x29, 0x29)),
        ("1;38;5;9", Rgb(0xef, 0x29, 0x29)),
        ("38;5;16", Rgb(0, 0, 0)),
        ("38;5;110", Rgb(135, 175, 215)),
        ("38;5;231", Rgb(255, 255, 255)),
        ("38;5;232", Rgb(8, 8, 8)),
        ("38;5;255", Rgb(238, 238, 238)),
        ("38;2;1;2;3", Rgb(1, 2, 3)),
        ("2;38;2;30;60;90", Rgb(20, 40, 60)),
    ];
    for (sgr, expected) in cases {
        assert_eq!(cells(&format!("\x1b[{sgr}mx"))[0].fg, expected, "{sgr}");
    }
}

#[test]
fn keeps_blanks_that_show_something() {
    let theme = Theme::default();
    // 背景の色, 反転, 下線, 取り消し線のある空白は, 残す
    let shown = cells("\x1b[44m \x1b[0;7m \x1b[0;4m \x1b[0;9m \x1b[0m ");
    assert_eq!(shown.len(), 4);
    assert_eq!(shown[0].bg, Some(Rgb(0x34, 0x65, 0xa4)));
    assert_eq!(shown[1].bg, Some(theme.foreground));
    assert_eq!(shown[1].fg, theme.background);
    assert_eq!(shown[2].underline, Underline::Single);
    assert!(shown[3].strikeout);
}

#[test]
fn keeps_the_attributes() {
    let shown = cells("\x1b[1;3;4:2ma\x1b[0;4:3mb\x1b[0;8mc");
    assert_eq!(shown.len(), 2, "隠した文字は表示しない");
    assert!(shown[0].bold && shown[0].italic);
    assert_eq!(shown[0].underline, Underline::Double);
    assert_eq!(shown[1].underline, Underline::Single);
    let hidden = cells("\x1b[8;41mc");
    assert_eq!(hidden[0].text, "");
}

#[test]
fn follows_colors_changed_by_the_program() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance(b"\x1b]4;1;#010203\x07\x1b]10;#040506\x07\x1b]11;#070809\x07");
    terminal.advance(b"\x1b[31ma\x1b[0mb");
    let screen = terminal.screen(Theme::default());
    assert_eq!(screen.background, Rgb(7, 8, 9));
    assert_eq!(screen.cells[0].fg, Rgb(1, 2, 3));
    assert_eq!(screen.cells[1].fg, Rgb(4, 5, 6));
    assert_eq!(screen.cells[1].bg, None);
}

/// 表示している文字を, つなげて返す.
fn shown(terminal: &Terminal) -> String {
    let screen = terminal.screen(Theme::default());
    screen.cells.iter().map(|c| c.text.as_str()).collect()
}

#[test]
fn scrolls_back_through_the_history() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8");
    let screen = terminal.screen(Theme::default());
    assert_eq!((screen.rows, screen.history, screen.offset), (3, 5, 0));
    assert_eq!(shown(&terminal), "678");

    terminal.scroll(Scroll::Lines(1));
    assert_eq!(shown(&terminal), "567");
    assert!(!terminal.screen(Theme::default()).cursor_visible);
    terminal.scroll(Scroll::PageUp);
    assert_eq!(shown(&terminal), "234");
    // さかのぼっている間の出力では, 表示する行は変わらない
    terminal.advance(b"\r\n9");
    assert_eq!(shown(&terminal), "234");
    terminal.scroll(Scroll::PageDown);
    assert_eq!(shown(&terminal), "567");
    terminal.scroll(Scroll::Bottom);
    assert_eq!(shown(&terminal), "789");
    assert!(terminal.screen(Theme::default()).cursor_visible);
}

#[test]
fn reports_the_alternate_screen() {
    let mut terminal = Terminal::new(SIZE);
    let normal = Modes {
        app_cursor: false,
        alt_screen: false,
        alt_scroll: true,
        bracketed_paste: false,
        mouse: None,
        mouse_format: Format::Normal,
    };
    assert_eq!(terminal.modes(), normal);
    terminal.advance(b"\x1b[?1049h\x1b[?1007l");
    let modes = terminal.modes();
    assert!(modes.alt_screen && !modes.alt_scroll);
}

fn at(row: usize, col: usize, right: bool) -> Position {
    Position { row, col, right }
}

#[test]
fn selects_characters_words_and_lines() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance("ab cd:ef\r\n漢字".as_bytes());
    // 選び始めていなければ, その位置から選び始める
    terminal.extend_selection(at(0, 0, false));
    assert_eq!(terminal.selected_text(), None);
    terminal.extend_selection(at(0, 1, true));
    assert_eq!(terminal.selected_text().as_deref(), Some("ab"));
    // 動かさないクリックは, 何も選ばない
    terminal.start_selection(at(0, 1, false), Unit::Char);
    assert_eq!(terminal.selected_text(), None);

    terminal.extend_selection(at(1, 1, true));
    assert_eq!(terminal.selected_text().as_deref(), Some("b cd:ef\n漢"));
    let spans = terminal.screen(Theme::default()).selection;
    let span = |row, start, end| Span { row, start, end };
    assert_eq!(spans, [span(0, 1, 9), span(1, 0, 1)]);

    terminal.start_selection(at(0, 4, false), Unit::Word);
    assert_eq!(terminal.selected_text().as_deref(), Some("cd:ef"));
    terminal.start_selection(at(0, 4, false), Unit::Line);
    assert_eq!(terminal.selected_text().as_deref(), Some("ab cd:ef\n"));
    terminal.clear_selection();
    assert_eq!(terminal.selected_text(), None);
    assert!(terminal.screen(Theme::default()).selection.is_empty());
}

#[test]
fn selects_in_the_history() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance(b"one\r\ntwo\r\nthree\r\nfour");
    terminal.scroll(Scroll::Lines(1));
    terminal.start_selection(at(0, 0, false), Unit::Word);
    assert_eq!(terminal.selected_text().as_deref(), Some("one"));
    // 出力で流れても, 同じ文字を選んでいる
    terminal.advance(b"\r\nfive");
    assert_eq!(terminal.selected_text().as_deref(), Some("one"));
    terminal.scroll(Scroll::Bottom);
    assert!(terminal.screen(Theme::default()).selection.is_empty());
}

#[test]
fn reports_the_requested_mouse_events() {
    let mut terminal = Terminal::new(SIZE);
    let cases = [
        ("\x1b[?1000h", Some(Tracking::Click), Format::Normal),
        ("\x1b[?1002h\x1b[?1005h", Some(Tracking::Drag), Format::Utf8),
        (
            "\x1b[?1003h\x1b[?1006h",
            Some(Tracking::Motion),
            Format::Sgr,
        ),
        ("\x1b[?1003l", None, Format::Sgr),
    ];
    for (output, mouse, format) in cases {
        terminal.advance(output.as_bytes());
        let modes = terminal.modes();
        assert_eq!(
            (modes.mouse, modes.mouse_format),
            (mouse, format),
            "{output:?}"
        );
    }
}

#[test]
fn limits_the_scrollback() {
    let mut terminal = Terminal::new(Size { cols: 10, rows: 2 });
    terminal.set_scrollback(3);
    terminal.advance("a\r\n".repeat(10).as_bytes());
    assert_eq!(terminal.screen(Theme::default()).history, 3);
    terminal.set_scrollback(0);
    assert_eq!(terminal.screen(Theme::default()).history, 0);
}

#[test]
fn resets_the_state_and_keeps_or_clears_the_text() {
    let mut terminal = Terminal::new(SIZE);
    terminal.advance(b"kept\r\n\x1b[?1000h\x1b[?2004h\x1b(0");
    assert!(terminal.modes().mouse.is_some());
    terminal.reset();
    assert!(terminal.modes().mouse.is_none());
    assert!(!terminal.modes().bracketed_paste);
    terminal.advance(b"q");
    terminal.select_all();
    assert!(terminal.has_selection());
    assert_eq!(terminal.selected_text().unwrap().trim_end(), "kept\nq");
    terminal.reset_and_clear();
    assert!(!terminal.has_selection());
    terminal.select_all();
    assert_eq!(terminal.selected_text().unwrap().trim(), "");
}

#[test]
fn ends_a_synchronized_update_that_is_never_closed() {
    let text = |terminal: &Terminal| -> String {
        let screen = terminal.screen(Theme::default());
        screen.cells.iter().map(|c| c.text.as_str()).collect()
    };
    let wait = || std::thread::sleep(std::time::Duration::from_millis(200));
    let mut terminal = Terminal::new(SIZE);
    assert!(terminal.sync_remaining().is_none());
    terminal.advance(b"\x1b[?2026ha\x1b[6n");
    assert!(terminal.sync_remaining().is_some());
    assert_eq!(terminal.flush_sync(), "");
    assert_eq!(text(&terminal), "");
    wait();
    // ためていた問い合わせにも, 返事をする
    assert!(terminal.flush_sync().ends_with('R'));
    assert_eq!(text(&terminal), "a");
    // 描く前に次の出力が届いたときも, 期限で反映する
    terminal.advance(b"\x1b[?2026hb");
    wait();
    terminal.advance(b"c");
    assert_eq!(text(&terminal), "abc");
    terminal.advance(b"\x1b[?2026hd");
    terminal.reset();
    terminal.advance(b"e");
    assert_eq!(text(&terminal), "abcde");
}

#[test]
fn finds_http_links_on_the_screen() {
    let mut terminal = Terminal::new(Size { cols: 20, rows: 6 });
    // 2 行に折り返す URL, 括弧と句点で区切る URL, OSC 8, 全角を含む URL
    terminal.advance(b"see https://example.com/long/path?q=1.\r\n");
    terminal.advance(b"(HTTP://a.b) http://\r\n");
    terminal.advance(b"\x1b]8;;https://osc.example\x07here\x1b]8;;\x07 ");
    terminal.advance(b"\x1b]8;;file:///etc/passwd\x07http://x\x1b]8;;\x07\r\n");
    terminal.advance("http://a/漢字".as_bytes());
    let link = |row, col| {
        terminal.link_at(Position {
            row,
            col,
            right: false,
        })
    };
    let long = Some("https://example.com/long/path?q=1".to_string());
    assert_eq!(link(0, 4), long);
    assert_eq!(link(1, 0), long);
    assert_eq!(link(0, 3), None);
    // 末尾の句点
    assert_eq!(link(1, 17), None);
    assert_eq!(link(2, 1), Some("HTTP://a.b".to_string()));
    assert_eq!(link(2, 0), None);
    assert_eq!(link(2, 11), None);
    // 中身の無い URL
    assert_eq!(link(2, 14), None);
    assert_eq!(link(3, 0), Some("https://osc.example".to_string()));
    // OSC 8 の行き先が http でなければ, 文字が URL でも開かない
    assert_eq!(link(3, 6), None);
    assert_eq!(link(4, 10), Some("http://a/漢字".to_string()));
}

#[test]
fn joins_only_a_limited_number_of_wrapped_lines() {
    let mut terminal = Terminal::new(Size { cols: 10, rows: 3 });
    terminal.advance(format!("http://{}", "a".repeat(2500)).as_bytes());
    let link = |terminal: &Terminal| {
        terminal.link_at(Position {
            row: 0,
            col: 0,
            right: false,
        })
    };
    // 前にたどる上限を超えると, 始まりが見つからない
    assert_eq!(link(&terminal), None);
    terminal.scroll(Scroll::Lines(1000));
    // 後ろにたどる上限で切れる (1 行目と, 続く 100 行)
    assert_eq!(link(&terminal).map(|url| url.len()), Some(1010));
}
