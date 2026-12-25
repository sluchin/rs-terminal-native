use rs_terminal_native_core::paste::encode;

#[test]
fn sends_newlines_as_enter() {
    assert_eq!(encode("a\nb\r\nc\r", false), "a\rb\rc\r");
}

#[test]
fn brackets_the_text_without_escapes() {
    assert_eq!(
        encode("a\x1b[201~\nb", true),
        "\x1b[200~a\u{241b}[201~\rb\x1b[201~"
    );
}
