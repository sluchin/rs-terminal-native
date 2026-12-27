//! OS の枠を使わないウィンドウ (Wayland) の操作を, 画面で確かめる.
#![cfg(unix)]

use eframe::egui::{
    self, pos2, vec2, CursorIcon, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput,
    Rect, ResizeDirection, ViewportCommand, ViewportId,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::App;
use rs_terminal_native::history;
use rs_terminal_native::tabbar::HEIGHT;
use rs_terminal_native::window_frame::BUTTON_WIDTH;
use rs_terminal_native_core::language::Language;

const WIDTH: f32 = 800.0;
const TALL: f32 = 500.0;

struct Screen {
    context: egui::Context,
    app: App,
    time: f64,
    maximized: bool,
}

impl Screen {
    fn new() -> Self {
        let context = egui::Context::default();
        let shell = Shell {
            program: "/bin/sh".to_string(),
            args: vec!["-c".to_string(), "read line".to_string()],
            env: Vec::new(),
        };
        let mut app = App::new(context.clone(), &shell, false).unwrap();
        app.use_own_frame();
        let mut screen = Self {
            context,
            app,
            time: 0.0,
            maximized: false,
        };
        screen.frame(Vec::new());
        screen
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 0.05;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, TALL))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .maximized = Some(self.maximized);
        let app = &mut self.app;
        let mut output = self.context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
        output
    }

    /// 出力にある, ウィンドウへの指示.
    fn commands(output: FullOutput) -> Vec<ViewportCommand> {
        output
            .viewport_output
            .into_values()
            .flat_map(|viewport| viewport.commands)
            .filter(|command| {
                matches!(
                    command,
                    ViewportCommand::Minimized(_)
                        | ViewportCommand::Maximized(_)
                        | ViewportCommand::Close
                        | ViewportCommand::StartDrag
                        | ViewportCommand::BeginResize(_)
                )
            })
            .collect()
    }

    fn button(&mut self, pos: Pos2, pressed: bool) -> Vec<ViewportCommand> {
        Self::commands(self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]))
    }

    fn click(&mut self, pos: Pos2) -> Vec<ViewportCommand> {
        self.frame(vec![Event::PointerMoved(pos)]);
        let mut commands = self.button(pos, true);
        commands.extend(self.button(pos, false));
        commands
    }
}

/// 右端から `from_right` 番目のボタンの位置.
fn window_button(from_right: f32) -> Pos2 {
    pos2(WIDTH - BUTTON_WIDTH * (from_right - 0.5), HEIGHT / 2.0)
}

#[test]
fn has_window_buttons_in_the_tab_bar() {
    let mut s = Screen::new();
    assert_eq!(
        s.click(window_button(3.0)),
        [ViewportCommand::Minimized(true)]
    );
    assert_eq!(
        s.click(window_button(2.0)),
        [ViewportCommand::Maximized(true)]
    );
    s.maximized = true;
    s.time += 1.0;
    assert_eq!(
        s.click(window_button(2.0)),
        [ViewportCommand::Maximized(false)]
    );
    assert_eq!(s.click(window_button(1.0)), [ViewportCommand::Close]);
}

#[test]
fn moves_and_maximizes_by_the_empty_part_of_the_tab_bar() {
    let mut s = Screen::new();
    let empty = pos2(500.0, HEIGHT / 2.0);
    assert!(s.click(empty).is_empty());
    assert_eq!(s.click(empty), [ViewportCommand::Maximized(true)]);
    s.time += 1.0;
    s.frame(vec![Event::PointerMoved(empty)]);
    s.button(empty, true);
    let moved = s.frame(vec![Event::PointerMoved(empty + vec2(30.0, 0.0))]);
    assert_eq!(Screen::commands(moved), [ViewportCommand::StartDrag]);
}

#[test]
fn resizes_by_the_edges() {
    let mut s = Screen::new();
    use ResizeDirection as To;
    let (right, bottom) = (WIDTH - 1.0, TALL - 1.0);
    for (pos, direction, cursor) in [
        (pos2(1.0, 1.0), To::NorthWest, CursorIcon::ResizeNorthWest),
        (
            pos2(1.0, bottom),
            To::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            pos2(right, bottom),
            To::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
        (pos2(1.0, 200.0), To::West, CursorIcon::ResizeWest),
        (pos2(right, 200.0), To::East, CursorIcon::ResizeEast),
        (pos2(500.0, 1.0), To::North, CursorIcon::ResizeNorth),
        (pos2(500.0, bottom), To::South, CursorIcon::ResizeSouth),
    ] {
        s.time += 1.0;
        s.frame(vec![Event::PointerMoved(pos)]);
        let output = s.frame(Vec::new());
        assert_eq!(output.platform_output.cursor_icon, cursor);
        assert!(s
            .button(pos, true)
            .contains(&ViewportCommand::BeginResize(direction)));
        s.button(pos, false);
    }
    s.maximized = true;
    s.time += 1.0;
    assert!(s.click(pos2(1.0, 200.0)).is_empty());
}

#[test]
fn draws_a_header_on_the_history_window() {
    assert_eq!(
        history::builder(Language::default(), true).decorations,
        Some(false)
    );
    let mut s = Screen::new();
    s.app.open_history();
    let heading = "クリップボードの履歴";
    // 描かれている文字の位置
    let find = |output: &FullOutput, text: &str| {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    s.frame(Vec::new());
    let output = s.frame(Vec::new());
    let y = find(&output, heading)[0].y;
    let close = find(&output, "×")
        .into_iter()
        .find(|pos| (pos.y - y).abs() < 2.0)
        .unwrap();
    s.click(close);
    let output = s.frame(Vec::new());
    assert!(find(&output, heading).is_empty());
}

#[test]
fn prefers_the_window_buttons_to_the_corner() {
    let mut s = Screen::new();
    assert_eq!(s.click(pos2(WIDTH - 1.0, 1.0)), [ViewportCommand::Close]);
}

#[test]
fn does_not_start_a_selection_from_the_edge() {
    let mut s = Screen::new();
    s.app.session().write("");
    let edge = pos2(WIDTH - 1.0, 200.0);
    s.frame(vec![Event::PointerMoved(edge)]);
    s.button(edge, true);
    // 放した知らせは届かない
    s.frame(vec![Event::PointerMoved(pos2(100.0, 200.0))]);
    s.app.session().terminal().select_all();
    s.app.session().terminal().clear_selection();
    s.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
    assert!(!s.app.session().terminal().has_selection());
}

#[test]
fn resizes_the_history_window_by_the_top_right_corner() {
    let context = egui::Context::default();
    let mut window = history::HistoryWindow::default();
    let corner = pos2(WIDTH - 1.0, 1.0);
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, TALL))),
            events,
            ..Default::default()
        };
        window.own_frame = true;
        let mut output = context.run_ui(input, |ui| {
            window.show(ui, Language::default(), &[], |_, _| false);
        });
        output.textures_delta.clear();
        Screen::commands(output)
    };
    frame(vec![Event::PointerMoved(corner)]);
    let commands = frame(vec![Event::PointerButton {
        pos: corner,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(
        commands,
        [ViewportCommand::BeginResize(ResizeDirection::NorthEast)]
    );
}
