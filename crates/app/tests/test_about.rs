//! 「〜について」の画面を, 画面の操作で確かめる.
#![cfg(unix)]

use std::time::Duration;

use eframe::egui::{
    self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::App;
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native_core::colors::Theme;

struct Screen {
    context: egui::Context,
    app: App,
}

impl Screen {
    fn new() -> Self {
        let context = egui::Context::default();
        let shell = Shell {
            program: "/bin/sh".to_string(),
            args: vec![
                "-c".to_string(),
                "while read line; do echo got$line; done".to_string(),
            ],
            env: Vec::new(),
        };
        let app = App::new(context.clone(), &shell, false).unwrap();
        let mut screen = Self { context, app };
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

    fn open(&mut self) {
        self.click(pos2(800.0 - HEIGHT / 2.0, HEIGHT / 2.0));
        let item = self.find("rs-terminal-native について").unwrap();
        self.click(item);
        assert!(self.shown());
    }

    fn shown(&mut self) -> bool {
        self.find("ライセンス").is_some()
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(Vec::new());
    }

    fn text(&self) -> String {
        let screen = self.app.session().terminal().screen(Theme::default());
        screen.cells.iter().map(|c| c.text.as_str()).collect()
    }
}

#[test]
fn shows_the_information_and_closes() {
    let mut screen = Screen::new();
    screen.open();
    assert!(screen.find(env!("CARGO_PKG_VERSION")).is_some());
    assert!(screen.find("GPL-3.0-or-later").is_some());
    let close = screen.find("閉じる").unwrap();
    screen.click(close);
    assert!(!screen.shown());

    screen.open();
    screen.key(Key::Escape);
    assert!(!screen.shown());

    screen.open();
    screen.click(pos2(20.0, 400.0));
    assert!(!screen.shown());

    screen.open();
    screen.key(Key::Enter);
    assert!(!screen.shown());
}

#[test]
fn keeps_the_input_from_the_shell_while_shown() {
    let mut screen = Screen::new();
    screen.open();
    screen.frame(vec![Event::Text("hidden".to_string())]);
    screen.key(Key::Escape);
    screen.frame(vec![Event::Text("typed".to_string())]);
    screen.key(Key::Enter);
    let start = std::time::Instant::now();
    while !screen.text().contains("gottyped") {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
        screen.frame(Vec::new());
    }
    assert!(!screen.text().contains("hidden"));
}
