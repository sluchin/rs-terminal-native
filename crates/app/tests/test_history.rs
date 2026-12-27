//! 貼り付けの履歴のウィンドウを, 画面の操作で確かめる.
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
        self.press("貼り付けの履歴");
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
    let mut screen = Screen::new("paste", r#"{"pasteHistoryDefaults": ["fixed"]}"#);
    screen.frame(vec![Event::Paste("first".to_string())]);
    screen.key(Key::Enter, Modifiers::NONE);
    screen.until("got-first");
    assert_eq!(screen.saved(), ["first"]);

    screen.open();
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();
    assert_eq!(screen.saved(), ["first"], "開くだけでは足さない");
    screen.press("first");
    screen.press("fixed");
    assert!(screen.shown(), "貼り付けても閉じない");
    screen.key(Key::ArrowDown, Modifiers::NONE);
    screen.key(Key::ArrowUp, Modifiers::NONE);
    screen.key(Key::N, Modifiers::CTRL);
    screen.key(Key::Enter, Modifiers::NONE);
    screen.until("firstfixedfixed");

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
    assert!(screen.app.messages()[0].contains("貼り付けの履歴を保存できません"));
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
fn keeps_the_title_readable() {
    let title = |ascii| history::builder(Language::default(), ascii).title;
    assert_eq!(title(false).as_deref(), Some("貼り付けの履歴"));
    assert_eq!(title(true).as_deref(), Some("Paste history"));
}

#[test]
fn records_only_while_checked() {
    let mut screen = Screen::new("record", "{}");
    screen.clipboard("before");
    screen.open();
    screen.press("貼り付けを記録する");
    screen.clipboard("secret");
    assert_eq!(screen.saved(), ["before"]);
    screen.press("貼り付けを記録する");
    screen.clipboard("after");
    assert_eq!(screen.saved(), ["after", "before"]);
}
