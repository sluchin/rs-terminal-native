use eframe::egui::{Event, ImeEvent, Key, Modifiers};
use rs_terminal_native::input::Input;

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
    Input::default().translate(events, Modifiers::NONE, false)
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
    assert_eq!(input.translate(&events, Modifiers::ALT, false), "\x1bf");
}

#[test]
fn sends_the_committed_text_only_once() {
    let mut input = Input::default();
    let none = Modifiers::NONE;
    assert_eq!(
        input.translate(&[preedit("にほ"), key(Key::Enter, none)], none, false),
        ""
    );
    assert_eq!(input.preedit, "にほ");
    let commit = [
        preedit(""),
        Event::Ime(ImeEvent::Commit("日本".to_string())),
        preedit(""),
    ];
    assert_eq!(input.translate(&commit, none, false), "日本");
    assert_eq!(input.preedit, "");
}
