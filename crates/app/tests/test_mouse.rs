use eframe::egui::{pos2, vec2, Event, Modifiers, PointerButton, Pos2, Rect};
use rs_terminal_native::mouse::{Action, Grid, Mouse};
use rs_terminal_native_core::mouse_report::{Format, Tracking};
use rs_terminal_native_core::terminal::{Modes, Position, Scroll, Size, Unit};

fn grid() -> Grid {
    Grid {
        area: Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0)),
        cell: vec2(10.0, 20.0),
        size: Size { cols: 10, rows: 5 },
    }
}

/// マウスを要求していない端末で, 操作する.
fn select(mouse: &mut Mouse, events: &[Event], time: f64) -> Vec<Action> {
    mouse.translate(
        events,
        time,
        grid(),
        Modifiers::NONE,
        Modes::default(),
        &none,
    )
}

/// リンクの無い画面.
fn none(_: Position) -> Option<String> {
    None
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
        select(&mut mouse, &events, 1.0),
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
    assert!(select(&mut mouse, &outside, 2.0).is_empty());
}

#[test]
fn counts_clicks_and_extends_with_shift() {
    let mut mouse = Mouse::default();
    let mut click = |time, modifiers| {
        let events = [button(pos2(0.0, 0.0), true, modifiers)];
        select(&mut mouse, &events, time).remove(0)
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
    assert!(select(&mut mouse, &events, 1.0).contains(&up));
    // 間隔が空くまでは, 移動しない
    assert!(select(&mut mouse, &[], 1.01).is_empty());
    assert_eq!(select(&mut mouse, &[], 1.1)[0], up);
    let below = [Event::PointerMoved(pos2(0.0, 200.0))];
    let actions = select(&mut mouse, &below, 1.2);
    assert!(actions.contains(&Action::Scroll(Scroll::Lines(-1))));
}

fn modes(tracking: Tracking) -> Modes {
    Modes {
        mouse: Some(tracking),
        mouse_format: Format::Sgr,
        ..Default::default()
    }
}

fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn reports(mouse: &mut Mouse, events: &[Event], tracking: Tracking) -> Vec<String> {
    mouse
        .translate(events, 1.0, grid(), Modifiers::NONE, modes(tracking), &none)
        .into_iter()
        .map(|action| match action {
            Action::Report(data) => data,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn reports_buttons_and_drags() {
    let events = [
        press(pos2(12.0, 25.0), PointerButton::Primary, true),
        Event::PointerMoved(pos2(13.0, 26.0)),
        Event::PointerMoved(pos2(38.0, 45.0)),
        press(pos2(38.0, 45.0), PointerButton::Primary, false),
        Event::PointerMoved(pos2(50.0, 45.0)),
    ];
    let mut mouse = Mouse::default();
    assert_eq!(
        reports(&mut mouse, &events, Tracking::Drag),
        ["\x1b[<0;2;2M", "\x1b[<32;4;3M", "\x1b[<0;4;3m"]
    );
    let mut mouse = Mouse::default();
    assert_eq!(
        reports(&mut mouse, &events, Tracking::Click),
        ["\x1b[<0;2;2M", "\x1b[<0;4;3m"]
    );
    let mut mouse = Mouse::default();
    assert_eq!(
        reports(&mut mouse, &events, Tracking::Motion)
            .last()
            .unwrap(),
        "\x1b[<35;6;3M"
    );
    let others = [
        press(pos2(0.0, 0.0), PointerButton::Middle, true),
        press(pos2(0.0, 0.0), PointerButton::Middle, false),
        press(pos2(0.0, 0.0), PointerButton::Secondary, true),
        // 通知していないボタンを離しても, 送らない
        press(pos2(0.0, 0.0), PointerButton::Middle, false),
        press(pos2(0.0, 0.0), PointerButton::Extra1, true),
        press(pos2(500.0, 0.0), PointerButton::Primary, true),
    ];
    assert_eq!(
        reports(&mut Mouse::default(), &others, Tracking::Click),
        ["\x1b[<1;1;1M", "\x1b[<1;1;1m", "\x1b[<2;1;1M"]
    );
}

#[test]
fn stops_reporting_and_selects_with_shift() {
    let mut mouse = Mouse::default();
    let down = [press(pos2(0.0, 0.0), PointerButton::Primary, true)];
    assert_eq!(reports(&mut mouse, &down, Tracking::Click).len(), 1);
    // 押している間に要求が無くなったら, 離しても送らない
    let up = [press(pos2(0.0, 0.0), PointerButton::Primary, false)];
    assert!(select(&mut mouse, &up, 2.0).is_empty());
    let down = [button(pos2(0.0, 0.0), true, Modifiers::SHIFT)];
    let actions = mouse.translate(
        &down,
        9.0,
        grid(),
        Modifiers::SHIFT,
        modes(Tracking::Click),
        &none,
    );
    assert_eq!(actions, [Action::Extend(at(0, 0, false))]);
}

#[test]
fn reports_the_wheel_at_the_pointer() {
    let mut mouse = Mouse::default();
    let moved = [Event::PointerMoved(pos2(25.0, 45.0))];
    assert!(reports(&mut mouse, &moved, Tracking::Click).is_empty());
    let sgr = modes(Tracking::Click);
    let wheel = |notches| mouse.wheel(notches, grid(), Modifiers::NONE, sgr);
    assert_eq!(wheel(2), "\x1b[<64;3;3M".repeat(2));
    assert_eq!(wheel(-1), "\x1b[<65;3;3M");
    // 元の形式で表せない位置は, 送らない
    let wide = Grid {
        area: Rect::from_min_size(pos2(0.0, 0.0), vec2(2000.0, 100.0)),
        size: Size { cols: 200, rows: 5 },
        ..grid()
    };
    let mut mouse = Mouse::default();
    let far = [Event::PointerMoved(pos2(1500.0, 0.0))];
    select(&mut mouse, &far, 1.0);
    let normal = Modes::default();
    assert_eq!(mouse.wheel(1, wide, Modifiers::NONE, normal), "");
}

#[test]
fn pastes_with_the_right_button_without_reporting_it() {
    let mut mouse = Mouse::default();
    mouse.right_click_paste = true;
    let click = [
        Event::PointerButton {
            pos: pos2(0.0, 0.0),
            button: PointerButton::Secondary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: pos2(0.0, 0.0),
            button: PointerButton::Secondary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ];
    assert_eq!(select(&mut mouse, &click, 1.0), [Action::Paste]);
    // プログラムがマウスを要求していても, 貼り付ける
    let wanted = Modes {
        mouse: Some(Tracking::Click),
        ..Modes::default()
    };
    let actions = mouse.translate(&click, 2.0, grid(), Modifiers::NONE, wanted, &none);
    assert_eq!(actions, [Action::Paste]);
}

#[test]
fn opens_a_link_with_ctrl_click_only() {
    let mut mouse = Mouse::default();
    // 1 行目だけにリンクがある
    let link = |position: Position| (position.row == 0).then(|| "https://a.example".to_string());
    let open = Action::Open("https://a.example".to_string());
    let wanted = modes(Tracking::Click);
    let mut run = |pos, pressed, modifiers, time, modes| {
        let events = [button(pos, pressed, modifiers)];
        mouse.translate(&events, time, grid(), modifiers, modes, &link)
    };
    let top = pos2(0.0, 0.0);
    // 続けて押しても 1 回だけ開き, 放しても何もしない. マウスを要求するプログラムにも, 渡さない
    assert_eq!(
        run(top, true, Modifiers::COMMAND, 1.0, wanted),
        std::slice::from_ref(&open)
    );
    assert!(run(top, false, Modifiers::COMMAND, 1.0, wanted).is_empty());
    assert!(run(top, true, Modifiers::COMMAND, 1.1, wanted).is_empty());
    assert!(run(top, false, Modifiers::COMMAND, 1.1, wanted).is_empty());
    assert_eq!(
        run(top, true, Modifiers::COMMAND, 5.0, Modes::default()),
        [open]
    );
    // Ctrl を押さないクリックは, 文字を選ぶ
    assert_eq!(
        run(top, true, Modifiers::NONE, 9.0, Modes::default()),
        [Action::Start(at(0, 0, false), Unit::Char)]
    );
    run(top, false, Modifiers::NONE, 9.0, Modes::default());
    // リンクの無い所と, 範囲の外では, 開かない
    assert_eq!(
        run(
            pos2(0.0, 25.0),
            true,
            Modifiers::COMMAND,
            15.0,
            Modes::default()
        ),
        [Action::Start(at(1, 0, false), Unit::Char)]
    );
    run(top, false, Modifiers::NONE, 15.0, Modes::default());
    assert!(run(
        pos2(500.0, 0.0),
        true,
        Modifiers::COMMAND,
        20.0,
        Modes::default()
    )
    .is_empty());
}
