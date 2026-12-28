//! ログの記録を, 画面の操作で確かめる.
#![cfg(unix)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{App, ChooseLog, Settings};
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::Command;

fn shell() -> Shell {
    Shell {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            "while read line; do echo got-$line; done".to_string(),
        ],
        env: Vec::new(),
    }
}

struct Screen {
    context: egui::Context,
    app: App,
    home: PathBuf,
}

impl Screen {
    fn new(name: &str, choose_log: ChooseLog) -> Self {
        let home = std::env::temp_dir().join(format!("rstn-log-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let context = egui::Context::default();
        let settings = Settings {
            path: None,
            shell: shell(),
            home: Some(home.clone()),
            fonts: None,
            choose_log,
            program: None,
            mingw: None,
            powershell: Vec::new(),
            data: None,
            first_shell: None,
            run_as_admin: |_, _| Err("unused".to_string()),
            language: Language::default(),
        };
        let app = App::with_settings(context.clone(), settings, false).unwrap();
        let mut screen = Self { context, app, home };
        screen.frame(Vec::new());
        screen
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 500.0))),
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

    fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(Vec::new());
        self.frame(Vec::new());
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

    /// 「≡」のメニューの項目を押す.
    fn choose(&mut self, text: &str) {
        self.click(pos2(800.0 - HEIGHT / 2.0, HEIGHT / 2.0));
        let pos = self.find(text).expect(text);
        self.click(pos);
    }

    fn until(&mut self, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !done(&self.app) {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
            self.frame(Vec::new());
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

#[test]
fn records_from_the_menu_and_stops() {
    let mut screen = Screen::new("record", |name, home| {
        assert!(name.ends_with(".log"));
        Some(home?.join("out.log"))
    });
    let path = screen.home.join("out.log");
    screen.choose("ログを開始");
    screen.until(|app| app.session().logging());
    screen.app.session().write("abc\r");
    screen.until(|_| {
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("got-abc\n")
    });
    screen.choose("ログを停止");
    assert!(!screen.app.session().logging());
}

#[test]
fn does_nothing_when_the_dialog_is_cancelled() {
    let mut screen = Screen::new("cancel", |_, _| None);
    screen.choose("ログを開始");
    std::thread::sleep(Duration::from_millis(100));
    screen.frame(Vec::new());
    assert!(!screen.app.session().logging());
    assert!(screen.app.messages().is_empty());
}

#[test]
fn reports_a_file_that_cannot_be_opened() {
    // ディレクトリは, ログのファイルとして開けない
    let mut screen = Screen::new("error", |_, home| home);
    screen.choose("ログを開始");
    screen.until(|app| !app.messages().is_empty());
    assert!(screen.app.messages()[0].contains("開けません"));
    assert!(!screen.app.session().logging());
}

#[test]
fn ignores_a_second_request_and_a_closed_pane() {
    let mut screen = Screen::new("closed", |_, home| {
        std::thread::sleep(Duration::from_millis(1500));
        Some(home?.join("out.log"))
    });
    let path = screen.home.join("out.log");
    screen.app.apply(Command::NewTab);
    screen.frame(Vec::new());
    let id = screen.app.layout().active_tab().active_pane;
    screen.choose("ログを開始");
    screen.choose("ログを開始");
    screen.app.apply(Command::ClosePane(id));
    std::thread::sleep(Duration::from_millis(1700));
    screen.frame(Vec::new());
    assert!(!path.exists());
}

#[test]
fn records_nothing_without_a_dialog() {
    let mut screen = Screen::new("none", |_, _| None);
    // 設定を使わない作り方は, 保存の画面を持たない
    screen.app = App::new(screen.context.clone(), &shell(), false).unwrap();
    screen.frame(Vec::new());
    screen.choose("ログを開始");
    std::thread::sleep(Duration::from_millis(100));
    screen.frame(Vec::new());
    assert!(!screen.app.session().logging());
}

// `/dev/full` は, 開けるが書けない. Linux にだけある
#[cfg(target_os = "linux")]
#[test]
fn says_so_when_the_log_cannot_be_written() {
    let mut s = Screen::new("full", |_, _| Some("/dev/full".into()));
    s.choose("ログを開始");
    s.until(|app| app.session().logging());
    s.app.session().write("\r");
    s.until(|app| !app.messages().is_empty());
    assert!(s.app.messages()[0].contains("記録をやめました"));
}
