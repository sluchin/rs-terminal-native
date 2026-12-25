use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::search::{Find, Options};
use rs_terminal_native_core::terminal::{Size, Terminal};

fn terminal(text: &str) -> Terminal {
    let mut terminal = Terminal::new(Size { cols: 20, rows: 4 });
    terminal.advance(text.as_bytes());
    terminal
}

/// 選んでいる文字列と, その表示の行.
fn found(terminal: &Terminal) -> Option<(String, usize)> {
    let screen = terminal.screen(Theme::default());
    let row = screen.selection.first()?.row;
    Some((terminal.selected_text()?, row))
}

#[test]
fn moves_between_matches() {
    let lines: String = (0..20).map(|i| format!("row{i} Word\r\n")).collect();
    let mut terminal = terminal(&lines);
    let options = Options::default();
    let find = |terminal: &mut Terminal, query: &str, direction| {
        assert_eq!(terminal.search(query, options, direction), Ok(true));
        found(terminal).unwrap().0
    };
    // 何も選んでいなければ, 次は最も古い行から, 前は最も新しい行から
    assert_eq!(find(&mut terminal, "row", Find::Incremental), "row");
    assert_eq!(find(&mut terminal, "row1", Find::Incremental), "row1");
    let row = |terminal: &Terminal| {
        let screen = terminal.screen(Theme::default());
        screen.history - screen.offset + screen.selection[0].row
    };
    assert_eq!(row(&terminal), 1);
    assert_eq!(find(&mut terminal, "row1", Find::Next), "row1");
    assert_eq!(row(&terminal), 10);
    find(&mut terminal, "row1", Find::Previous);
    assert_eq!(row(&terminal), 1);
    // 端を越えると, 反対の端へ回る
    find(&mut terminal, "row1", Find::Previous);
    assert_eq!(row(&terminal), 19);
    terminal.clear_selection();
    find(&mut terminal, "word", Find::Previous);
    assert_eq!(row(&terminal), 19);
    terminal.clear_selection();
    find(&mut terminal, "word", Find::Next);
    assert_eq!(row(&terminal), 0);
}

#[test]
fn applies_the_options() {
    let mut terminal = terminal("abc ABC a.c 漢字\r\n");
    let search = |terminal: &mut Terminal, query: &str, case_sensitive, regex| {
        terminal.clear_selection();
        let options = Options {
            case_sensitive,
            regex,
        };
        let result = terminal.search(query, options, Find::Next);
        result.map(|_| found(terminal).map(|(text, _)| text))
    };
    let text = |text: &str| Ok(Some(text.to_string()));
    assert_eq!(search(&mut terminal, "ABC", false, false), text("abc"));
    assert_eq!(search(&mut terminal, "ABC", true, false), text("ABC"));
    assert_eq!(search(&mut terminal, "a.c", true, false), text("a.c"));
    assert_eq!(search(&mut terminal, "A.C", true, true), text("ABC"));
    assert_eq!(search(&mut terminal, "漢字", false, false), text("漢字"));
    assert_eq!(search(&mut terminal, "none", false, false), Ok(None));
    assert_eq!(search(&mut terminal, "", false, false), Ok(None));
    assert!(search(&mut terminal, "(", false, true).is_err());
    assert_eq!(search(&mut terminal, "(", false, false), Ok(None));
}
