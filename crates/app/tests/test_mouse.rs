use eframe::egui::{pos2, vec2, Event, Modifiers, PointerButton, Pos2, Rect};
use rs_terminal_native::mouse::{Action, Grid, Mouse};
use rs_terminal_native_core::terminal::{Position, Scroll, Size, Unit};

fn grid() -> Grid {
    Grid {
        area: Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0)),
        cell: vec2(10.0, 20.0),
        size: Size { cols: 10, rows: 5 },
    }
}

fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    }
}

fn at(row: usize, col: usize, right: bool) -> Position {
    Position { row, col, right }
}

#[test]
fn drags_to_select() {
    let mut mouse = Mouse::default();
    let events = [
        button(pos2(12.0, 25.0), true, Modifiers::NONE),
        Event::PointerMoved(pos2(38.0, 45.0)),
        button(pos2(500.0, 45.0), false, Modifiers::NONE),
        Event::PointerMoved(pos2(1.0, 1.0)),
    ];
    assert_eq!(
        mouse.translate(&events, 1.0, grid()),
        [
            Action::Start(at(1, 1, false), Unit::Char),
            Action::Extend(at(2, 3, true)),
            Action::Extend(at(2, 9, true)),
            Action::Finish,
        ]
    );
    assert!(!mouse.dragging());
    // 範囲の外で押しても, 始めない
    let outside = [button(pos2(500.0, 0.0), true, Modifiers::NONE)];
    assert!(mouse.translate(&outside, 2.0, grid()).is_empty());
}

#[test]
fn counts_clicks_and_extends_with_shift() {
    let mut mouse = Mouse::default();
    let mut click = |time, modifiers| {
        let events = [button(pos2(0.0, 0.0), true, modifiers)];
        mouse.translate(&events, time, grid())[0]
    };
    let start = |unit| Action::Start(at(0, 0, false), unit);
    assert_eq!(click(1.0, Modifiers::NONE), start(Unit::Char));
    assert_eq!(click(1.1, Modifiers::NONE), start(Unit::Word));
    assert_eq!(click(1.2, Modifiers::NONE), start(Unit::Line));
    assert_eq!(click(1.3, Modifiers::NONE), start(Unit::Char));
    assert_eq!(click(9.0, Modifiers::NONE), start(Unit::Char));
    assert_eq!(
        click(9.1, Modifiers::SHIFT),
        Action::Extend(at(0, 0, false))
    );
}

#[test]
fn scrolls_while_dragging_outside() {
    let mut mouse = Mouse::default();
    let events = [
        button(pos2(0.0, 50.0), true, Modifiers::NONE),
        Event::PointerMoved(pos2(0.0, -5.0)),
    ];
    let up = Action::Scroll(Scroll::Lines(1));
    assert!(mouse.translate(&events, 1.0, grid()).contains(&up));
    // 間隔が空くまでは, 移動しない
    assert!(mouse.translate(&[], 1.01, grid()).is_empty());
    assert_eq!(mouse.translate(&[], 1.1, grid())[0], up);
    let below = [Event::PointerMoved(pos2(0.0, 200.0))];
    let actions = mouse.translate(&below, 1.2, grid());
    assert!(actions.contains(&Action::Scroll(Scroll::Lines(-1))));
}
