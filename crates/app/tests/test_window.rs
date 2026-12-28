//! 新しいウィンドウを, 画面の操作で確かめる.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{App, Settings};
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native_core::language::Language;

fn frame(context: &egui::Context, app: &mut App, events: Vec<Event>) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 500.0))),
        events,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        app.ui(ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
}

fn click(context: &egui::Context, app: &mut App, pos: Pos2) {
    frame(context, app, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            context,
            app,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    frame(context, app, Vec::new());
    frame(context, app, Vec::new());
}

/// 文字列が描かれている位置.
fn find(shape: &Shape, text: &str) -> Option<Pos2> {
    match shape {
        Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, text)),
        Shape::Text(t) if t.galley.text() == text => {
            Some(t.galley.rect.translate(t.pos.to_vec2()).center())
        }
        _ => None,
    }
}

/// 「≡」のメニューの「新しいウィンドウ」を押して, 知らせを返す.
fn open_window(program: Option<PathBuf>) -> Vec<String> {
    let context = egui::Context::default();
    let settings = Settings {
        path: None,
        shell: Shell {
            program: "/bin/sh".to_string(),
            args: Vec::new(),
            env: Vec::new(),
        },
        home: None,
        fonts: None,
        choose_log: |_, _| None,
        program,
        mingw: None,
        powershell: Vec::new(),
        data: None,
        first_shell: None,
        run_as_admin: |_, _| Err("unused".to_string()),
        language: Language::default(),
    };
    let mut app = App::with_settings(context.clone(), settings, false).unwrap();
    frame(&context, &mut app, Vec::new());
    click(&context, &mut app, pos2(800.0 - HEIGHT / 2.0, HEIGHT / 2.0));
    let output = frame(&context, &mut app, Vec::new());
    let item = output
        .shapes
        .iter()
        .find_map(|s| find(&s.shape, "新しいウィンドウ"))
        .unwrap();
    click(&context, &mut app, item);
    app.messages().iter().map(ToString::to_string).collect()
}

#[test]
fn starts_the_program_as_a_new_window() {
    let directory = std::env::temp_dir().join(format!("rstn-window-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let program = directory.join("program");
    std::fs::write(&program, "#!/bin/sh\necho \"$@\" > \"$0.args\"\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(open_window(Some(program)).is_empty());
    let args = directory.join("program.args");
    let start = Instant::now();
    while std::fs::read_to_string(&args).unwrap_or_default() != "--new-window\n" {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn reports_a_window_that_cannot_be_opened() {
    for program in [None, Some(PathBuf::from("/no/such/program"))] {
        let messages = open_window(program);
        assert!(messages[0].starts_with("新しいウィンドウを開けません"));
    }
}
