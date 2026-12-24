use eframe::egui::{self, pos2, vec2, Rect};
use rs_terminal_native::view::{cell_size, draw, grid_size, ime_rect, is_x11};
use rs_terminal_native_core::terminal::{Size, Terminal};

#[test]
fn counts_the_characters_that_fit() {
    let cell = vec2(10.0, 20.0);
    assert_eq!(
        grid_size(vec2(805.0, 500.0), cell),
        Size { cols: 80, rows: 25 }
    );
    assert_eq!(grid_size(vec2(0.0, 0.0), cell), Size { cols: 2, rows: 2 });
}

#[test]
fn moves_the_ime_position_below_the_line_on_x11() {
    let cursor = Rect::from_min_size(pos2(10.0, 0.0), vec2(8.0, 18.0));
    assert_eq!(ime_rect(cursor, false), cursor);
    assert_eq!(ime_rect(cursor, true).min, pos2(10.0, 18.0));
    assert!(is_x11(true, None));
    assert!(is_x11(true, Some("")));
    assert!(!is_x11(true, Some("wayland-0")));
    assert!(!is_x11(false, None));
}

#[test]
fn draws_the_screen_and_asks_for_the_ime() {
    let mut terminal = Terminal::new(Size { cols: 20, rows: 3 });
    terminal.advance("abc 漢".as_bytes());
    let screen = terminal.screen();
    let context = egui::Context::default();
    for preedit in ["", "にほ"] {
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            assert!(cell_size(ui).x > 0.0);
            draw(ui, &screen, preedit, false);
        });
        assert!(output.platform_output.ime.is_some());
        assert!(!output.shapes.is_empty());
        // テストではテクスチャを描画の装置へ送らないので, 捨てることを知らせる
        output.textures_delta.clear();
    }
}
