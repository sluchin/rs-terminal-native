use rs_terminal_native_core::keys::Mods;
use rs_terminal_native_core::mouse_report::{encode, Button, Format, Kind};

fn send(kind: Kind, button: Button, format: Format) -> String {
    encode(kind, button, 1, 2, Mods::default(), format).unwrap()
}

#[test]
fn reports_in_the_sgr_format() {
    let cases = [
        (Kind::Press, Button::Left, "\x1b[<0;3;2M"),
        (Kind::Release, Button::Middle, "\x1b[<1;3;2m"),
        (Kind::Motion, Button::Right, "\x1b[<34;3;2M"),
        (Kind::Motion, Button::None, "\x1b[<35;3;2M"),
        (Kind::Press, Button::WheelUp, "\x1b[<64;3;2M"),
        (Kind::Press, Button::WheelDown, "\x1b[<65;3;2M"),
    ];
    for (kind, button, expected) in cases {
        assert_eq!(send(kind, button, Format::Sgr), expected);
    }
    let mods = Mods {
        ctrl: true,
        alt: true,
        shift: true,
    };
    let sent = encode(Kind::Press, Button::Left, 0, 0, mods, Format::Sgr);
    assert_eq!(sent.as_deref(), Some("\x1b[<28;1;1M"));
}

#[test]
fn reports_in_the_byte_formats() {
    assert_eq!(
        send(Kind::Press, Button::Left, Format::Normal),
        "\x1b[M #\""
    );
    // 離したときは, ボタンを区別しない
    assert_eq!(
        send(Kind::Release, Button::Left, Format::Utf8),
        "\x1b[M##\""
    );
    let at = |col, format| encode(Kind::Press, Button::Left, 0, col, Mods::default(), format);
    assert!(at(94, Format::Normal).is_some());
    assert_eq!(at(95, Format::Normal), None);
    assert!(at(95, Format::Utf8).is_some());
    assert_eq!(at(2015, Format::Utf8), None);
}
