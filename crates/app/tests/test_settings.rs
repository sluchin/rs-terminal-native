//! 設定ファイルの反映を, 画面の操作で確かめる.
#![cfg(unix)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, FontDefinitions, Key, Modifiers, PointerButton, RawInput, Rect,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{App, Settings};
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::language::Language;

/// 標準のフォントだけを, 使えるフォントにする.
fn hack_fonts(_: &str) -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    let hack = FontDefinitions::default().font_data["Hack"].font.clone();
    fonts.load_font_data(hack.as_ref().as_ref().to_vec());
    fonts
}

struct Directory(PathBuf);

impl Directory {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rstn-app-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, json: &str) {
        std::fs::write(self.0.join("config.json"), json).unwrap();
    }

    fn settings(&self, script: &str) -> Settings {
        Settings {
            path: Some(self.0.join("config.json")),
            shell: Shell {
                program: "/bin/sh".to_string(),
                args: vec!["-c".to_string(), script.to_string()],
                env: Vec::new(),
            },
            home: Some(self.0.clone()),
            fonts: Some(hack_fonts),
            choose_log: |_, _| None,
            program: None,
            mingw: None,
            powershell: Vec::new(),
            data: None,
            first_shell: None,
            run_as_admin: |_, _| Err("unused".to_string()),
            language: Language::default(),
        }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn frame(context: &egui::Context, app: &mut App, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 500.0))),
        events,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        app.ui(ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
}

fn until(context: &egui::Context, app: &mut App, text: &str) {
    let start = Instant::now();
    loop {
        frame(context, app, Vec::new());
        let screen = app.session().terminal().screen(Theme::default());
        let shown: String = screen.cells.iter().map(|c| c.text.as_str()).collect();
        if shown.contains(text) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{shown}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn start(directory: &Directory, script: &str) -> (egui::Context, App) {
    let context = egui::Context::default();
    let mut app = App::with_settings(context.clone(), directory.settings(script), false).unwrap();
    frame(&context, &mut app, Vec::new());
    (context, app)
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn reads_the_config_again_when_focused() {
    let directory = Directory::new("reload");
    let (context, mut app) = start(&directory, "pwd; read line");
    until(&context, &mut app, "rstn-app-reload");
    assert!(app.messages().is_empty());

    directory.write(
        r##"{"foreground": "#010203", "fontFamily": "Hack",
             "keybindings": {"newTab": "Ctrl+T"}}"##,
    );
    frame(&context, &mut app, vec![Event::WindowFocused(true)]);
    assert_eq!(app.config().foreground, "#010203");
    frame(&context, &mut app, vec![key(Key::T, Modifiers::CTRL)]);
    frame(&context, &mut app, Vec::new());
    assert_eq!(app.layout().tabs().len(), 2);

    // 読めないときは, 使っている設定のまま, 理由を知らせる
    directory.write("{");
    frame(&context, &mut app, vec![Event::WindowFocused(true)]);
    assert_eq!(app.config().foreground, "#010203");
    assert_eq!(app.messages().len(), 1);

    // 閉じるボタンで, 知らせを消す
    let close = pos2(800.0 - HEIGHT / 2.0, HEIGHT + HEIGHT / 2.0);
    let button = |pressed| Event::PointerButton {
        pos: close,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let rows = |app: &App| app.session().terminal().screen(Theme::default()).rows;
    let before = rows(&app);
    frame(&context, &mut app, vec![Event::PointerMoved(close)]);
    frame(&context, &mut app, vec![button(true)]);
    frame(&context, &mut app, vec![button(false)]);
    frame(&context, &mut app, Vec::new());
    assert!(rows(&app) > before);

    directory.write("{}");
    frame(&context, &mut app, vec![Event::WindowFocused(true)]);
    assert!(app.messages().is_empty());
}

#[test]
fn reports_wrong_settings_at_start() {
    let directory = Directory::new("errors");
    directory.write(
        r##"{"background": "red", "shell": "/nonexistent",
             "keybindings": {"copy": "C"}}"##,
    );
    let (context, mut app) = start(&directory, "echo fallback; read line");
    assert_eq!(app.messages().len(), 3);
    // 既定のシェルで起動する
    until(&context, &mut app, "fallback");

    directory.write("{");
    let (_, app) = start(&directory, "read line");
    assert_eq!(app.messages().len(), 1);
}

#[test]
fn starts_the_configured_shell() {
    let directory = Directory::new("shell");
    directory.write(r#"{"shell": "/bin/sh", "shellArgs": ["-c", "echo configured; read line"]}"#);
    let (context, mut app) = start(&directory, "read line");
    until(&context, &mut app, "configured");
}

#[test]
fn fails_when_no_shell_starts() {
    let directory = Directory::new("none");
    directory.write(r#"{"shell": "/nonexistent"}"#);
    let mut settings = directory.settings("");
    settings.shell.program = "/nonexistent".to_string();
    assert!(App::with_settings(egui::Context::default(), settings, false).is_err());
}
