//! クリップボードの履歴のウィンドウを, 画面の操作で確かめる.
//! テストの画面は複数のウィンドウを持てないので, 元のウィンドウの中に出る.
#![cfg(unix)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{App, Settings};
use rs_terminal_native::history;
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::language::Language;

struct Screen {
    context: egui::Context,
    app: App,
    directory: PathBuf,
}

impl Screen {
    fn new(name: &str, config: &str) -> Self {
        Self::with_data(name, config, None)
    }

    /// `data` は, 一時ディレクトリの中の, データのディレクトリの名前.
    fn with_data(name: &str, config: &str, data: Option<&str>) -> Self {
        let directory =
            std::env::temp_dir().join(format!("rstn-window-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("config.json"), config).unwrap();
        let context = egui::Context::default();
        let settings = Settings {
            path: Some(directory.join("config.json")),
            shell: Shell {
                program: "/bin/sh".to_string(),
                args: vec![
                    "-c".to_string(),
                    "while read line; do echo got-$line; done".to_string(),
                ],
                env: Vec::new(),
            },
            home: None,
            fonts: None,
            choose_log: |_, _| None,
            program: None,
            mingw: None,
            powershell: Vec::new(),
            data: data.map(|data| directory.join(data)),
            first_shell: None,
            run_as_admin: |_, _| Err("unused".to_string()),
            language: Language::default(),
        };
        let app = App::with_settings(context.clone(), settings, false).unwrap();
        let mut screen = Self {
            context,
            app,
            directory,
        };
        screen.frame(Vec::new());
        screen
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0))),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
        output
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
    }

    fn click_with(&mut self, pos: Pos2, button: PointerButton) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    fn click(&mut self, pos: Pos2) {
        self.click_with(pos, PointerButton::Primary);
    }

    /// 文字列が描かれている位置.
    fn find(&mut self, text: &str) -> Option<Pos2> {
        fn search(shape: &Shape, text: &str) -> Option<Pos2> {
            match shape {
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| search(shape, text)),
                Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            }
        }
        let output = self.frame(Vec::new());
        output.shapes.iter().find_map(|s| search(&s.shape, text))
    }

    fn press(&mut self, text: &str) {
        let pos = self.find(text).unwrap_or_else(|| panic!("no {text}"));
        self.click(pos);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.settle();
    }

    /// クリップボードの内容が届いたことにする.
    fn clipboard(&mut self, text: &str) {
        self.frame(vec![Event::Paste(text.to_string())]);
        self.settle();
    }

    fn open(&mut self) {
        self.click(pos2(900.0 - HEIGHT / 2.0, HEIGHT / 2.0));
        self.press("クリップボードの履歴");
        assert!(self.shown());
    }

    fn shown(&mut self) -> bool {
        self.find("全履歴を消去").is_some()
    }

    fn saved(&self) -> Vec<String> {
        let file = self.directory.join("paste_history.json");
        let text = std::fs::read_to_string(file).unwrap_or_else(|_| "[]".to_string());
        serde_json::from_str(&text).unwrap()
    }

    fn until(&mut self, expected: &str) {
        let start = Instant::now();
        loop {
            let screen = self.app.session().terminal().screen(Theme::default());
            let text: String = screen.cells.iter().map(|c| c.text.as_str()).collect();
            if text.contains(expected) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{text}");
            std::thread::sleep(Duration::from_millis(20));
            self.frame(Vec::new());
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn keeps_what_was_pasted_and_pastes_it_again_while_staying_open() {
    let mut screen = Screen::new("paste", r#"{"pasteHistoryDefaults": ["fixed", "moved"]}"#);
    screen.frame(vec![Event::Paste("first".to_string())]);
    screen.key(Key::Enter, Modifiers::NONE);
    screen.until("got-first");
    assert_eq!(screen.saved(), ["first"]);

    screen.open();
    // 開いたときのクリップボードは, 端末に渡さず, 履歴に足す
    screen.clipboard("outside");
    assert_eq!(screen.saved(), ["outside", "first"]);
    screen.press("first");
    screen.press("fixed");
    assert!(screen.shown(), "貼り付けても閉じない");
    screen.until("firstfixed");
    // 矢印と Ctrl+N で, 最後の項目まで移る
    screen.key(Key::ArrowDown, Modifiers::NONE);
    screen.key(Key::N, Modifiers::CTRL);
    screen.key(Key::ArrowUp, Modifiers::NONE);
    screen.key(Key::N, Modifiers::CTRL);
    screen.key(Key::ArrowDown, Modifiers::NONE);
    screen.key(Key::Enter, Modifiers::NONE);
    // テストではキーが端末にも届くので, シェルの出力と貼り付けた文字の順序は決まらない
    screen.until("moved");

    // 開いたままもう一度開いても, 1 つのまま. ショートカットでも開く
    screen.key(Key::H, Modifiers::COMMAND | Modifiers::SHIFT);
    screen.press("閉じる");
    assert!(!screen.shown());
    screen.key(Key::H, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(screen.shown());
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(!screen.shown());
}

#[test]
fn adds_and_deletes_entries() {
    let mut screen = Screen::new("edit", "{}");
    screen.clipboard("one");
    screen.frame(vec![Event::MiddleClickPaste {
        pos: pos2(100.0, 300.0),
        text: "two".to_string(),
    }]);
    screen.settle();
    screen.open();
    // 空のクリップボードは何も届かないので, 待つのをやめるまで描く
    for _ in 0..40 {
        screen.frame(Vec::new());
    }
    assert_eq!(screen.saved(), ["two", "one"]);

    // 入力欄に書くか, 右クリックで貼って, 追加する
    screen.press("追加する文字列");
    screen.frame(vec![Event::Text("typed ".to_string())]);
    screen.settle();
    let field = screen.find("typed ").unwrap();
    screen.click_with(field, PointerButton::Secondary);
    screen.clipboard("pasted");
    screen.key(Key::V, Modifiers::COMMAND | Modifiers::SHIFT);
    screen.clipboard("!");
    screen.press("追加");
    assert_eq!(screen.saved(), ["typed pasted!", "two", "one"]);

    // Delete は, チェックが無ければ, 選んでいる項目を消す
    screen.click(pos2(5.0, 650.0));
    screen.key(Key::Delete, Modifiers::NONE);
    assert_eq!(screen.saved(), ["two", "one"]);
    // 消した内容は, クリップボードに残っていても, 自動では入れ直さない
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    screen.clipboard("typed pasted!");
    assert_eq!(screen.saved(), ["two", "one"]);

    // チェックを付けた項目だけを消す
    let one = screen.find("one").unwrap();
    let delete = screen.find("選択を削除").unwrap();
    screen.click(delete);
    assert_eq!(screen.saved(), ["two", "one"]);
    let checkbox = pos2(one.x - 30.0, one.y);
    screen.click(checkbox);
    screen.click(checkbox);
    screen.click(checkbox);
    screen.press("選択を削除");
    assert_eq!(screen.saved(), ["two"]);

    screen.press("全履歴を消去");
    assert!(screen.saved().is_empty());
    assert!(screen.find("履歴はありません").is_some());
    screen.key(Key::Delete, Modifiers::NONE);
    screen.key(Key::Enter, Modifiers::NONE);
    // 空のクリップボードは何も届かないので, しばらくすると待つのをやめて, 貼り付けは端末に届く
    let field = screen.find("追加する文字列").unwrap();
    screen.click_with(field, PointerButton::Secondary);
    for _ in 0..40 {
        screen.frame(Vec::new());
    }
    screen.clipboard("late");
    assert_eq!(screen.saved(), ["late"]);
}

#[test]
fn says_so_when_it_cannot_save() {
    let mut screen = Screen::new("error", "{}");
    std::fs::create_dir_all(screen.directory.join("paste_history.json")).unwrap();
    screen.frame(vec![Event::Paste("lost".to_string())]);
    screen.settle();
    assert!(screen.app.messages()[0].contains("クリップボードの履歴を保存できません"));
}

#[test]
fn closes_with_the_window_button() {
    let mut screen = Screen::new("menu", "{}");
    screen.open();
    // ウィンドウの閉じるボタン
    let mut input = RawInput::default();
    let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    viewport.events.push(egui::ViewportEvent::Close);
    let app = &mut screen.app;
    let mut output = screen.context.run_ui(input, |ui| {
        app.ui(ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    screen.settle();
    assert!(!screen.shown());
}

#[test]
fn titles_the_window_in_the_language() {
    let title = history::builder(Language::default(), false).title;
    assert_eq!(title.as_deref(), Some("クリップボードの履歴"));
}

#[test]
fn records_only_while_checked() {
    let mut screen = Screen::new("record", "{}");
    // ウィンドウに戻ると, ほかのアプリでコピーした文字列を取り込む
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    screen.clipboard("before");
    assert_eq!(screen.saved(), ["before"]);
    screen.open();
    screen.clipboard("before");
    screen.press("クリップボードを記録する");
    screen.clipboard("secret");
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    assert_eq!(screen.saved(), ["before"]);
    // 再開するときのクリップボードは, 取り込まない
    screen.press("クリップボードを記録する");
    screen.clipboard("password");
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    screen.clipboard("password");
    assert_eq!(screen.saved(), ["before"]);
    screen.clipboard("after");
    assert_eq!(screen.saved(), ["after", "before"]);
}

#[test]
fn asks_for_the_clipboard_only_once_at_a_time() {
    // 2 回求めると, 2 つ目が端末に貼り付く
    let mut screen = Screen::new("once", "{}");
    let requests = |output: egui::FullOutput| {
        output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .filter(|command| matches!(command, egui::ViewportCommand::RequestPaste))
            .count()
    };
    let mut count = requests(screen.frame(vec![Event::Key {
        key: Key::H,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
    }]));
    // 開いたウィンドウが前面に来る
    for _ in 0..3 {
        count += requests(screen.frame(vec![Event::WindowFocused(true)]));
    }
    assert_eq!(count, 1);
}

/// 最小化している元のウィンドウで, 1 回描く.
fn minimized(screen: &mut Screen, events: Vec<Event>, time: f64) -> usize {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
        time: Some(time),
        events,
        ..Default::default()
    };
    let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    root.minimized = Some(true);
    let app = &mut screen.app;
    let mut output = screen.context.run_ui(input, |ui| {
        app.ui(ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
        .viewport_output
        .values()
        .flat_map(|viewport| &viewport.commands)
        .filter(|command| matches!(command, egui::ViewportCommand::RequestPaste))
        .count()
}

#[test]
fn asks_only_once_while_the_window_is_minimized() {
    let mut screen = Screen::new("hidden", "{}");
    let count: usize = (1..6)
        .map(|n| {
            let focused = vec![Event::WindowFocused(true)];
            minimized(&mut screen, focused, f64::from(n) * 10.0)
        })
        .sum();
    assert_eq!(count, 1);
    // 遅れて届いた内容は, 端末ではなく, 履歴に入る
    minimized(&mut screen, vec![Event::Paste("late".to_string())], 60.0);
    assert_eq!(screen.saved(), ["late"]);
}

#[test]
fn does_not_paste_another_entry_when_the_list_moves_under_the_pointer() {
    let mut screen = Screen::new("shift", "{}");
    screen.clipboard("aaa");
    screen.clipboard("bbb");
    screen.open();
    for _ in 0..40 {
        screen.frame(Vec::new());
    }
    let pos = screen.find("aaa").unwrap();
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    screen.frame(vec![Event::PointerMoved(pos)]);
    screen.frame(vec![Event::WindowFocused(true), button(true)]);
    screen.clipboard("new");
    screen.frame(vec![button(false)]);
    screen.settle();
    screen.key(Key::Escape, Modifiers::NONE);
    screen.key(Key::Enter, Modifiers::NONE);
    screen.until("got-aaa");
}

#[test]
fn keeps_deleted_entries_out_after_a_restart() {
    let mut screen = Screen::new("restart", "{}");
    screen.open();
    screen.clipboard("password");
    screen.press("全履歴を消去");
    let history = rs_terminal_native_core::paste_history::PasteHistory::new(Some(
        screen.directory.join("paste_history.json"),
    ));
    assert!(history.excluded("password", true));
}

#[test]
fn follows_the_chosen_entry_when_a_newer_one_arrives() {
    let mut screen = Screen::new("follow", "{}");
    screen.clipboard("aaa");
    screen.clipboard("bbb");
    screen.open();
    for _ in 0..40 {
        screen.frame(Vec::new());
    }
    screen.key(Key::ArrowDown, Modifiers::NONE);
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.clipboard("new");
    screen.key(Key::Enter, Modifiers::NONE);
    screen.until("got-aaa");
}

#[test]
fn removes_the_saved_history_when_saving_is_turned_off() {
    let mut screen = Screen::new("off", "{}");
    screen.clipboard("secret");
    assert_eq!(screen.saved(), ["secret"]);
    let config = screen.directory.join("config.json");
    std::fs::write(config, r#"{"savePasteHistory": false}"#).unwrap();
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    assert!(!screen.directory.join("paste_history.json").exists());
}

#[test]
fn says_so_when_it_cannot_take_a_text_back() {
    let mut screen = Screen::new("include", "{}");
    screen.open();
    screen.clipboard("word");
    screen.press("全履歴を消去");
    // 一時ファイルの場所にディレクトリがあると, 書けない
    let temporary = screen.directory.join("paste_history.excluded.tmp");
    std::fs::create_dir_all(temporary).unwrap();
    screen.frame(vec![Event::MiddleClickPaste {
        pos: pos2(100.0, 300.0),
        text: "word".to_string(),
    }]);
    screen.settle();
    assert!(screen.saved().contains(&"word".to_string()));
}

#[test]
fn keeps_the_order_when_the_clipboard_has_not_changed() {
    let mut screen = Screen::new("unchanged", "{}");
    let back = |screen: &mut Screen, text: &str| {
        screen.frame(vec![Event::WindowFocused(true)]);
        screen.settle();
        screen.clipboard(text);
    };
    back(&mut screen, "copied");
    screen.frame(vec![Event::MiddleClickPaste {
        pos: pos2(100.0, 300.0),
        text: "selected".to_string(),
    }]);
    screen.settle();
    assert_eq!(screen.saved(), ["selected", "copied"]);
    back(&mut screen, "copied");
    assert_eq!(screen.saved(), ["selected", "copied"]);
    // 変わっていれば, 前と同じ内容に戻っても, 取り込む
    back(&mut screen, "other");
    back(&mut screen, "copied");
    assert_eq!(screen.saved(), ["copied", "other", "selected"]);
}

/// 一時ファイルの場所にディレクトリを作って, 書けなくする.
fn block(screen: &Screen, file: &str) {
    std::fs::create_dir_all(screen.directory.join(format!("{file}.tmp"))).unwrap();
}

#[test]
fn clears_even_when_the_exclusions_cannot_be_saved() {
    let mut screen = Screen::new("blocked", "{}");
    screen.open();
    screen.clipboard("secret");
    block(&screen, "paste_history.excluded");
    screen.press("全履歴を消去");
    assert!(!screen.directory.join("paste_history.json").exists());
    assert!(!screen.app.messages().is_empty());
}

#[test]
fn does_not_resume_recording_when_it_cannot_exclude() {
    let mut screen = Screen::new("resume", "{}");
    screen.open();
    screen.clipboard("word");
    screen.press("クリップボードを記録する");
    block(&screen, "paste_history.excluded");
    screen.press("クリップボードを記録する");
    screen.clipboard("password");
    assert!(screen.directory.join("paste_history.off").exists());
    assert!(!screen.app.messages().is_empty());
}

#[test]
fn resumes_recording_with_an_empty_clipboard_and_can_stop_before_that() {
    let mut screen = Screen::new("empty", "{}");
    screen.open();
    screen.clipboard("word");
    let off = screen.directory.join("paste_history.off");
    screen.press("クリップボードを記録する");
    // 再開を待っている間に, また止める
    screen.press("クリップボードを記録する");
    screen.press("クリップボードを記録する");
    for _ in 0..40 {
        screen.frame(Vec::new());
    }
    assert!(off.exists());
    screen.press("クリップボードを記録する");
    for _ in 0..40 {
        screen.frame(Vec::new());
    }
    assert!(!off.exists());
}

#[test]
fn leaves_no_hash_while_not_recording() {
    let mut screen = Screen::new("nohash", "{}");
    screen.open();
    screen.clipboard("word");
    screen.press("クリップボードを記録する");
    let seen = screen.directory.join("paste_history.seen");
    let before = std::fs::read_to_string(&seen).unwrap();
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    screen.clipboard("password");
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), before);
}

#[test]
fn keeps_the_key_in_the_data_directory() {
    let mut screen = Screen::with_data("data", "{}", Some("data"));
    screen.clipboard("word");
    let key = screen
        .directory
        .join("data/rs-terminal-native/paste_history.key");
    assert!(key.exists());
    assert!(!screen.directory.join("paste_history.key").exists());
}
