#![cfg(unix)]

use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers, RawInput, ViewportCommand, ViewportId};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{report, App, TITLE};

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
    let screen = app.session().terminal().screen();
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
    report(Ok(()));
    report(Err("失敗".to_string()));
    let shell = Shell {
        program: "/nonexistent".to_string(),
        args: Vec::new(),
        env: Vec::new(),
    };
    assert!(App::new(egui::Context::default(), &shell, false).is_err());
}
