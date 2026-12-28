#![cfg(unix)]

use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand,
    PointerButton, RawInput, TouchPhase, ViewportCommand, ViewportId,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{report, App, TITLE};
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::startup::StartupLog;

fn sh(script: &str) -> Shell {
    Shell {
        program: "/bin/sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        env: Vec::new(),
    }
}

/// 1 回描いて, ウィンドウへの指示を返す.
fn frame(context: &egui::Context, app: &mut App, events: Vec<Event>) -> Vec<ViewportCommand> {
    let input = RawInput {
        events,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        app.ui(ui, &mut eframe::Frame::_new_kittest());
    });
    // テストではテクスチャを描画の装置へ送らないので, 捨てることを知らせる
    output.textures_delta.clear();
    output
        .viewport_output
        .remove(&ViewportId::ROOT)
        .map(|viewport| viewport.commands)
        .unwrap_or_default()
}

fn text(app: &App) -> String {
    let screen = app.session().terminal().screen(Theme::default());
    screen.cells.iter().map(|c| c.text.as_str()).collect()
}

/// 条件が成り立つまで描き続ける. 出た指示をまとめて返す.
fn frames_until(
    context: &egui::Context,
    app: &mut App,
    done: impl Fn(&App, &[ViewportCommand]) -> bool,
) -> Vec<ViewportCommand> {
    let start = Instant::now();
    let mut commands = Vec::new();
    loop {
        commands.extend(frame(context, app, Vec::new()));
        if done(app, &commands) {
            return commands;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "時間内に終わらない"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn sends_input_shows_the_title_and_closes() {
    let context = egui::Context::default();
    let script = "printf '\\033]0;hello\\007'; read line; echo got-$line; read done";
    let mut app = App::new(context.clone(), &sh(script), false).unwrap();

    let title = ViewportCommand::Title("hello".to_string());
    frames_until(&context, &mut app, |_, commands| commands.contains(&title));

    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(
        &context,
        &mut app,
        vec![Event::Text("abc".to_string()), enter.clone(), Event::Copy],
    );
    frames_until(&context, &mut app, |app, _| text(app).contains("got-abc"));

    frame(&context, &mut app, vec![enter]);
    frames_until(&context, &mut app, |_, commands| {
        commands.contains(&ViewportCommand::Close)
    });
}

#[test]
fn uses_the_default_title_and_logs_the_input() {
    log::set_max_level(log::LevelFilter::Debug);
    let context = egui::Context::default();
    let mut app = App::new(context.clone(), &sh("read line"), true).unwrap();
    let commands = frame(&context, &mut app, vec![Event::Text("a".to_string())]);
    assert!(commands.contains(&ViewportCommand::Title(TITLE.to_string())));
}

#[test]
fn reports_failures_without_stopping() {
    report(Ok::<(), String>(()));
    report(Err("失敗".to_string()));
    let shell = Shell {
        program: "/nonexistent".to_string(),
        args: Vec::new(),
        env: Vec::new(),
    };
    assert!(App::new(egui::Context::default(), &shell, false).is_err());
}

#[test]
fn scrolls_back_with_shift_page_up() {
    let context = egui::Context::default();
    let script = "i=0; while [ $i -lt 2000 ]; do echo line$i; i=$((i+1)); done; read line";
    let mut app = App::new(context.clone(), &sh(script), false).unwrap();
    frames_until(&context, &mut app, |app, _| text(app).contains("line1999"));
    let page_up = Event::Key {
        key: Key::PageUp,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    };
    frame(&context, &mut app, vec![page_up]);
    assert!(app.session().terminal().screen(Theme::default()).offset > 0);
    frame(&context, &mut app, vec![Event::Text("a".to_string())]);
    assert_eq!(app.session().terminal().screen(Theme::default()).offset, 0);
}

#[test]
fn selects_copies_and_pastes() {
    let context = egui::Context::default();
    let mut app = App::new(context.clone(), &sh("echo hello; read line"), false).unwrap();
    frames_until(&context, &mut app, |app, _| text(app).contains("hello"));

    let button = |x: f32, pressed| Event::PointerButton {
        pos: pos2(x, HEIGHT + 2.0),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let commands = |app: &mut App, events| {
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
        output.platform_output.commands
    };
    let settled = commands(&mut app, vec![button(1.0, true), button(5000.0, false)]);
    assert!(matches!(
        &settled[..],
        [OutputCommand::TextSelectionSettled(t), OutputCommand::CopyText(copied)]
            if t.starts_with("hello") && t == copied
    ));

    let shift = Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    };
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: shift,
    };
    let copied = commands(&mut app, vec![key(Key::C)]);
    assert!(matches!(
        &copied[..],
        [OutputCommand::CopyText(t)] if t.starts_with("hello")
    ));
    let sent = frame(&context, &mut app, vec![key(Key::V)]);
    assert!(sent.contains(&ViewportCommand::RequestPaste));
    // 何も選んでいなければ, コピーしない
    frame(&context, &mut app, vec![Event::Paste("x".to_string())]);
    assert!(commands(&mut app, vec![key(Key::C)]).is_empty());
}

#[test]
fn scrolls_while_dragging_above_the_window() {
    let context = egui::Context::default();
    let script = "i=0; while [ $i -lt 2000 ]; do echo line$i; i=$((i+1)); done; read line";
    let mut app = App::new(context.clone(), &sh(script), false).unwrap();
    frames_until(&context, &mut app, |app, _| text(app).contains("line1999"));
    let press = Event::PointerButton {
        pos: pos2(1.0, HEIGHT + 2.0),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    let above = Event::PointerMoved(pos2(1.0, -10.0));
    frame(&context, &mut app, vec![press, above]);
    frames_until(&context, &mut app, |app, _| {
        app.session().terminal().screen(Theme::default()).offset > 0
    });
}

#[test]
fn reports_the_mouse_to_the_program() {
    let context = egui::Context::default();
    // クリックとホイールの通知を要求して, 届いたバイト数を数える
    let script = "stty raw -echo; printf '\\033[?1000h\\033[?1006hready'; \
                  n=$(head -c 28 | wc -c); printf len=%s $n; read line";
    let mut app = App::new(context.clone(), &sh(script), false).unwrap();
    frames_until(&context, &mut app, |app, _| text(app).contains("ready"));
    let button = |pressed| Event::PointerButton {
        pos: pos2(1.0, HEIGHT + 2.0),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 1.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: MouseWheelSource::Wheel,
    };
    frame(&context, &mut app, vec![button(true), button(false), wheel]);
    frames_until(&context, &mut app, |app, _| text(app).contains("len=28"));
}

#[test]
fn keeps_only_the_window_geometry_between_runs() {
    let app = App::new(egui::Context::default(), &sh("read line"), false).unwrap();
    assert!(!eframe::App::persist_egui_memory(&app));
}

#[test]
fn records_the_startup_stages_on_the_way_to_the_first_output() {
    let context = egui::Context::default();
    let path = std::env::temp_dir().join(format!("rstn-app-startup-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let script = "echo ready; read line";
    let mut app = App::new(context.clone(), &sh(script), false).unwrap();
    app.record_startup_to(StartupLog::new(Some(path.clone())));
    let written = || std::fs::read_to_string(&path).unwrap_or_default();
    frames_until(&context, &mut app, |_, _| {
        written().contains("output") && written().contains("second-frame")
    });
    assert!(written().contains("first-frame"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn opens_a_link_with_ctrl_click_and_shows_it_on_hover() {
    let context = egui::Context::default();
    let script = "printf 'https://example.com/page'; read line";
    let mut app = App::new(context.clone(), &sh(script), false).unwrap();
    frames_until(&context, &mut app, |app, _| text(app).contains("page"));

    // タブの列の下の, 1 行目の左端
    let pos = pos2(3.0, HEIGHT + 5.0);
    let run = |app: &mut App, modifiers: Modifiers, mut events: Vec<Event>| {
        events.insert(0, Event::ModifiersChanged(modifiers));
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
        output.platform_output
    };
    run(&mut app, Modifiers::NONE, vec![Event::PointerMoved(pos)]);
    let hovered = run(&mut app, Modifiers::NONE, Vec::new());
    assert_ne!(hovered.cursor_icon, egui::CursorIcon::PointingHand);
    let held = run(&mut app, Modifiers::COMMAND, Vec::new());
    assert_eq!(held.cursor_icon, egui::CursorIcon::PointingHand);

    let press = Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::COMMAND,
    };
    let output = run(&mut app, Modifiers::COMMAND, vec![press]);
    assert!(output
        .commands
        .contains(&OutputCommand::OpenUrl(egui::OpenUrl::new_tab(
            "https://example.com/page"
        ))));
}
