use eframe::egui::{
    vec2, Event, ImeEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase,
};
use rs_terminal_native::input::Input;
use rs_terminal_native_core::layout::{Command, Direction};
use rs_terminal_native_core::mouse_report::Tracking;
use rs_terminal_native_core::terminal::{Modes, Scroll};

const CELL_HEIGHT: f32 = 20.0;

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn preedit(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: text.to_string(),
        active_range_chars: None,
    })
}

fn send(events: &[Event]) -> String {
    translate(&mut Input::default(), events, Modifiers::NONE)
}

fn translate(input: &mut Input, events: &[Event], modifiers: Modifiers) -> String {
    input
        .translate(events, modifiers, Modes::default(), CELL_HEIGHT)
        .data
}

#[test]
fn sends_text_keys_and_paste() {
    let events = [
        Event::Text("a".to_string()),
        key(Key::A, Modifiers::NONE),
        key(Key::C, Modifiers::CTRL),
        key(Key::Enter, Modifiers::NONE),
        Event::Paste("貼".to_string()),
    ];
    assert_eq!(send(&events), "a\x03\r貼");
}

#[test]
fn sends_every_named_key() {
    use Key::*;
    let keys = [
        Tab, Backspace, Escape, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Home, End, PageUp,
        PageDown, Insert, Delete, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    ];
    for k in keys {
        assert!(!send(&[key(k, Modifiers::NONE)]).is_empty(), "{k:?}");
    }
    for k in [Space, OpenBracket, CloseBracket, Backslash, Slash, Minus] {
        assert_eq!(send(&[key(k, Modifiers::CTRL)]).len(), 1, "{k:?}");
    }
    assert_eq!(send(&[key(Num1, Modifiers::CTRL)]), "");
    assert_eq!(send(&[key(F13, Modifiers::NONE)]), "");
}

#[test]
fn alt_sends_an_escape_prefix_once() {
    let events = [key(Key::F, Modifiers::ALT), Event::Text("f".to_string())];
    let mut input = Input::default();
    assert_eq!(translate(&mut input, &events, Modifiers::ALT), "\x1bf");
}

#[test]
fn sends_the_committed_text_only_once() {
    let mut input = Input::default();
    let none = Modifiers::NONE;
    assert_eq!(
        translate(&mut input, &[preedit("にほ"), key(Key::Enter, none)], none),
        ""
    );
    assert_eq!(input.preedit, "にほ");
    let commit = [
        preedit(""),
        Event::Ime(ImeEvent::Commit("日本".to_string())),
        preedit(""),
    ];
    assert_eq!(translate(&mut input, &commit, none), "日本");
    assert_eq!(input.preedit, "");
}

fn wheel(unit: MouseWheelUnit, y: f32) -> Event {
    Event::MouseWheel {
        unit,
        delta: vec2(0.0, y),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: MouseWheelSource::Wheel,
    }
}

fn scrolls(input: &mut Input, events: &[Event], modes: Modes) -> Vec<Scroll> {
    input
        .translate(events, Modifiers::NONE, modes, CELL_HEIGHT)
        .scrolls
}

#[test]
fn scrolls_with_the_wheel_and_shift_page_keys() {
    let mut input = Input::default();
    let modes = Modes::default();
    let events = [
        wheel(MouseWheelUnit::Line, 1.0),
        key(Key::PageUp, Modifiers::SHIFT),
        key(Key::PageDown, Modifiers::SHIFT),
    ];
    assert_eq!(
        scrolls(&mut input, &events, modes),
        [Scroll::Lines(3), Scroll::PageUp, Scroll::PageDown]
    );
    // 点の移動量は, 1 行に満たない分を次に持ち越す
    let half = [wheel(MouseWheelUnit::Point, -10.0)];
    assert_eq!(scrolls(&mut input, &half, modes), []);
    assert_eq!(scrolls(&mut input, &half, modes), [Scroll::Lines(-1)]);
}

#[test]
fn returns_to_the_bottom_on_input() {
    let mut input = Input::default();
    let modes = Modes::default();
    let text = [Event::Text("a".to_string())];
    assert_eq!(scrolls(&mut input, &text, modes), [Scroll::Bottom]);
    assert_eq!(
        scrolls(&mut input, &[preedit("に")], modes),
        [Scroll::Bottom]
    );
}

#[test]
fn sends_keys_to_the_alternate_screen() {
    let mut modes = Modes {
        app_cursor: true,
        alt_screen: true,
        alt_scroll: true,
        bracketed_paste: false,
        ..Default::default()
    };
    let events = [
        wheel(MouseWheelUnit::Line, 1.0),
        wheel(MouseWheelUnit::Line, -1.0),
        key(Key::PageUp, Modifiers::SHIFT),
    ];
    let actions = Input::default().translate(&events, Modifiers::NONE, modes, CELL_HEIGHT);
    let expected = "\x1bOA".repeat(3) + &"\x1bOB".repeat(3) + "\x1b[5;2~";
    assert_eq!(actions.data, expected);
    modes.alt_scroll = false;
    let wheel = [wheel(MouseWheelUnit::Line, 1.0)];
    let actions = Input::default().translate(&wheel, Modifiers::NONE, modes, CELL_HEIGHT);
    assert_eq!(actions, Default::default());
}

#[test]
fn copies_and_pastes() {
    let shift = Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    };
    let modes = Modes {
        bracketed_paste: true,
        ..Default::default()
    };
    let mut input = Input::default();
    let events = [key(Key::C, shift), key(Key::V, shift)];
    let actions = input.translate(&events, shift, modes, CELL_HEIGHT);
    assert!(actions.copy && actions.paste);
    assert_eq!(actions.data, "");
    let events = [Event::MiddleClickPaste {
        pos: Default::default(),
        text: "x".to_string(),
    }];
    let actions = input.translate(&events, Modifiers::NONE, modes, CELL_HEIGHT);
    assert_eq!(actions.data, "\x1b[200~x\x1b[201~");
}

#[test]
fn counts_the_wheel_for_the_program() {
    let modes = Modes {
        mouse: Some(Tracking::Click),
        ..Default::default()
    };
    let events = [
        wheel(MouseWheelUnit::Line, 1.0),
        Event::MiddleClickPaste {
            pos: Default::default(),
            text: "x".to_string(),
        },
    ];
    let actions = Input::default().translate(&events, Modifiers::NONE, modes, CELL_HEIGHT);
    assert_eq!((actions.wheel, actions.data.as_str()), (1, ""));
    assert!(actions.scrolls.is_empty());
    // Shift を押すと, 通知しない
    let actions = Input::default().translate(&events, Modifiers::SHIFT, modes, CELL_HEIGHT);
    assert_eq!((actions.wheel, actions.data.as_str()), (0, "x"));
}

#[test]
fn operates_tabs_and_panes_with_shortcuts() {
    let command = Modifiers::COMMAND;
    let shift = Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    };
    let events = [
        key(Key::T, shift),
        key(Key::W, shift),
        key(Key::E, shift),
        key(Key::O, shift),
        key(Key::PageDown, command),
        key(Key::PageUp, command),
        key(Key::PageDown, shift),
        key(Key::PageUp, shift),
    ];
    let actions = Input::default().translate(&events, shift, Modes::default(), CELL_HEIGHT);
    assert_eq!(
        actions.commands,
        [
            Command::NewTab,
            Command::CloseActivePane,
            Command::Split(Direction::Row),
            Command::Split(Direction::Column),
            Command::Cycle(1),
            Command::Cycle(-1),
            Command::MoveActive(1),
            Command::MoveActive(-1),
        ]
    );
    assert_eq!(actions.data, "");
    // Alt を足したキーと, 割り当てのないキーは, 端末のキーのまま
    let alt = Modifiers { alt: true, ..shift };
    let events = [key(Key::T, alt), key(Key::A, command)];
    let actions = Input::default().translate(&events, command, Modes::default(), CELL_HEIGHT);
    assert!(actions.commands.is_empty());
}

#[test]
fn drops_the_text_of_an_alt_key_released_before_the_frame() {
    // Alt をすぐ離すと, 描画の時点の修飾キーには Alt が無い
    let copy = [key(Key::W, Modifiers::ALT), Event::Text("w".to_string())];
    assert_eq!(send(&copy), "\x1bw");
    let next = [
        key(Key::W, Modifiers::ALT),
        key(Key::E, Modifiers::NONE),
        Event::Text("e".to_string()),
    ];
    assert_eq!(send(&next), "\x1bwe");
}

#[test]
fn alt_sends_symbols_and_digits() {
    let alt = Modifiers::ALT;
    let text = |t: &str| Event::Text(t.to_string());
    let send = |events: &[Event]| translate(&mut Input::default(), events, alt);
    assert_eq!(send(&[key(Key::Period, alt), text(".")]), "\x1b.");
    assert_eq!(send(&[key(Key::Minus, alt), text("-")]), "\x1b-");
    // キー配列に合う文字を使う
    assert_eq!(send(&[key(Key::Period, alt), text(">")]), "\x1b>");
    // 文字が届かないか, 記号でなければ, キーの記号を送る
    assert_eq!(send(&[key(Key::Num1, alt)]), "\x1b1");
    assert_eq!(send(&[key(Key::Minus, alt), text("\u{2013}")]), "\x1b-");
    assert_eq!(
        send(&[key(Key::Num1, alt), key(Key::Num2, alt)]),
        "\x1b1\x1b2"
    );
}
