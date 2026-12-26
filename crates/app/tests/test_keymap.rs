use eframe::egui::{Key, Modifiers};
use rs_terminal_native::keymap::{parse_chord, Action, Keymap};
use rs_terminal_native_core::config::Keybindings;
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::Command;

#[test]
fn parses_key_names() {
    let key = |text: &str| parse_chord(text, Language::Japanese).map(|chord| chord.key);
    assert_eq!(key("Ctrl+t"), Ok(Key::T));
    assert_eq!(key("Ctrl+5"), Ok(Key::Num5));
    assert_eq!(key("Alt+F3"), Ok(Key::F3));
    assert_eq!(key("Mod+PageUp"), Ok(Key::PageUp));
    assert_eq!(key("Mod+ArrowLeft"), Ok(Key::ArrowLeft));
    assert_eq!(key("Mod+up"), Ok(Key::ArrowUp));
    for name in [
        "PageDown",
        "Home",
        "End",
        "Tab",
        "Enter",
        "Space",
        "Backspace",
    ] {
        assert!(key(&format!("Mod+{name}")).is_ok(), "{name}");
    }
    for name in ["Delete", "Insert", "Down", "Right"] {
        assert!(key(&format!("Mod+{name}")).is_ok(), "{name}");
    }
    for bad in ["Ctrl+F13", "Ctrl+??", "Ctrl+", "Hyper+T", "Shift+T", "T"] {
        assert!(key(bad).is_err(), "{bad}");
    }
    let chord = parse_chord("Control + Super + Option + Shift + A", Language::Japanese).unwrap();
    assert!(chord.ctrl && chord.meta && chord.alt && chord.shift && !chord.command);
    assert!(parse_chord("Cmd+A", Language::Japanese).unwrap().meta);
}

#[test]
fn builds_the_keymap() {
    let bindings = Keybindings {
        new_tab: "Ctrl+T".to_string(),
        close_pane: "Ctrl+T".to_string(),
        split_row: "x".to_string(),
        split_column: String::new(),
        ..Default::default()
    };
    let (keymap, errors) = Keymap::build(&bindings, Language::Japanese);
    assert_eq!(errors.len(), 2);
    assert!(errors[0].contains("newTab と同じ"));
    assert_eq!(
        keymap.action(Key::T, Modifiers::CTRL),
        Some(&Action::Layout(Command::NewTab))
    );
    // 修飾キーは, 多くても少なくても合わない
    let shift = Modifiers {
        shift: true,
        ..Modifiers::CTRL
    };
    assert_eq!(keymap.action(Key::T, shift), None);
    assert_eq!(keymap.action(Key::T, Modifiers::NONE), None);
    let mac = Modifiers {
        mac_cmd: true,
        shift: true,
        ..Modifiers::NONE
    };
    assert_eq!(keymap.action(Key::C, mac), Some(&Action::Copy));
}

#[test]
fn assigns_the_search_key() {
    let shift = Modifiers {
        shift: true,
        ..Modifiers::CTRL
    };
    assert_eq!(Keymap::default().action(Key::F, shift), Some(&Action::Find));
}
