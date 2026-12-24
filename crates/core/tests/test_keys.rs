use rs_terminal_native_core::keys::{encode, Key, Mods};

const NONE: Mods = Mods {
    ctrl: false,
    alt: false,
    shift: false,
};
const CTRL: Mods = Mods { ctrl: true, ..NONE };
const ALT: Mods = Mods { alt: true, ..NONE };
const SHIFT: Mods = Mods {
    shift: true,
    ..NONE
};

#[test]
fn special_keys() {
    let cases = [
        (Key::Enter, NONE, "\r"),
        (Key::Enter, ALT, "\x1b\r"),
        (Key::Tab, NONE, "\t"),
        (Key::Tab, SHIFT, "\x1b[Z"),
        (Key::Backspace, NONE, "\x7f"),
        (Key::Backspace, CTRL, "\x08"),
        (Key::Escape, NONE, "\x1b"),
        (Key::Up, NONE, "\x1b[A"),
        (Key::Down, CTRL, "\x1b[1;5B"),
        (Key::Right, SHIFT, "\x1b[1;2C"),
        (Key::Left, ALT, "\x1b[1;3D"),
        (Key::Home, NONE, "\x1b[H"),
        (Key::End, NONE, "\x1b[F"),
        (Key::Insert, NONE, "\x1b[2~"),
        (Key::Delete, CTRL, "\x1b[3;5~"),
        (Key::PageUp, NONE, "\x1b[5~"),
        (Key::PageDown, NONE, "\x1b[6~"),
        (Key::Function(1), NONE, "\x1bOP"),
        (Key::Function(4), SHIFT, "\x1b[1;2S"),
        (Key::Function(5), NONE, "\x1b[15~"),
        (Key::Function(12), NONE, "\x1b[24~"),
    ];
    for (key, mods, expected) in cases {
        assert_eq!(
            encode(key, mods, false).as_deref(),
            Some(expected),
            "{key:?} {mods:?}"
        );
    }
    assert_eq!(encode(Key::Function(13), NONE, false), None);
}

#[test]
fn cursor_keys_in_application_mode() {
    assert_eq!(encode(Key::Up, NONE, true).as_deref(), Some("\x1bOA"));
    assert_eq!(encode(Key::Up, CTRL, true).as_deref(), Some("\x1b[1;5A"));
}

#[test]
fn characters_with_modifiers() {
    let cases = [
        ('a', CTRL, "\x01"),
        ('c', CTRL, "\x03"),
        ('z', CTRL, "\x1a"),
        (' ', CTRL, "\0"),
        ('@', CTRL, "\0"),
        ('[', CTRL, "\x1b"),
        ('\\', CTRL, "\x1c"),
        (']', CTRL, "\x1d"),
        ('^', CTRL, "\x1e"),
        ('/', CTRL, "\x1f"),
        ('f', ALT, "\x1bf"),
    ];
    for (c, mods, expected) in cases {
        assert_eq!(
            encode(Key::Char(c), mods, false).as_deref(),
            Some(expected),
            "{c:?}"
        );
    }
    let alt_shift = Mods { shift: true, ..ALT };
    assert_eq!(
        encode(Key::Char('f'), alt_shift, false).as_deref(),
        Some("\x1bF")
    );
    // 修飾の無い文字は, 文字の入力として届く
    assert_eq!(encode(Key::Char('a'), NONE, false), None);
    assert_eq!(encode(Key::Char('1'), CTRL, false), None);
}
