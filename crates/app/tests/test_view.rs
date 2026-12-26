use eframe::egui::{self, pos2, vec2, Rect};
use rs_terminal_native::view::{
    cell_size, draw, grid_size, ime_rect, is_x11, scrollbar_rect, Focus,
};
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::terminal::{Screen, Size, Terminal};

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
    terminal.advance("abc 漢\x1b[1;3;4;9;44mx\x1b[0;4:2my\x1b[0;7m ".as_bytes());
    let screen = terminal.screen(Theme::default());
    let context = egui::Context::default();
    for preedit in ["", "にほ"] {
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            assert!(cell_size(ui, 15.0).x > 0.0);
            let area = ui.max_rect();
            // 選んでいない画面は, カーソルを薄くして, IME に知らせない
            let other = Focus {
                active: false,
                ime: false,
                x11: false,
                font_size: 15.0,
            };
            draw(ui, area, &screen, preedit, other);
            assert!(ui.ctx().output(|o| o.ime.is_none()));
            let focus = Focus {
                active: true,
                ime: true,
                x11: false,
                font_size: 15.0,
            };
            draw(ui, area, &screen, preedit, focus);
        });
        assert!(output.platform_output.ime.is_some());
        assert!(!output.shapes.is_empty());
        // テストではテクスチャを描画の装置へ送らないので, 捨てることを知らせる
        output.textures_delta.clear();
    }
}

#[test]
fn shows_the_position_only_while_scrolled_back() {
    let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
    let mut screen = Screen {
        rows: 10,
        history: 30,
        ..Default::default()
    };
    assert_eq!(scrollbar_rect(area, &screen), None);
    screen.offset = 30;
    let top = scrollbar_rect(area, &screen).unwrap();
    assert_eq!((top.top(), top.height()), (0.0, 25.0));
    screen.offset = 15;
    assert_eq!(scrollbar_rect(area, &screen).unwrap().top(), 37.5);
    // 履歴が長くても, 帯は見える高さにする
    screen.history = 10_000;
    assert_eq!(scrollbar_rect(area, &screen).unwrap().height(), 12.0);
    let context = egui::Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        let focus = Focus {
            active: true,
            ime: true,
            x11: false,
            font_size: 15.0,
        };
        draw(ui, ui.max_rect(), &screen, "", focus);
    });
    output.textures_delta.clear();
}

/// 指定の時刻に画面を描いて, 塗りと枠のカーソルの有無を返します.
fn cursor_shapes(
    context: &egui::Context,
    screen: &Screen,
    time: f64,
    events: Vec<egui::Event>,
    focused: bool,
) -> (bool, bool) {
    let input = egui::RawInput {
        time: Some(time),
        events,
        focused,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        let focus = Focus {
            active: true,
            ime: true,
            x11: false,
            font_size: 15.0,
        };
        draw(ui, ui.max_rect(), screen, "", focus);
    });
    output.textures_delta.clear();
    let white = egui::Color32::WHITE;
    let rects = output.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Rect(rect) => Some(rect),
        _ => None,
    });
    let filled = rects.clone().any(|r| r.fill == white);
    let outlined = rects.clone().any(|r| r.stroke.color == white);
    (filled, outlined)
}

#[test]
fn blinks_the_cursor_while_the_terminal_has_the_input() {
    let mut terminal = Terminal::new(Size { cols: 20, rows: 3 });
    terminal.advance("漢\r".as_bytes());
    let screen = terminal.screen(Theme::default());
    let context = egui::Context::default();
    let shapes = |time, events, focused| cursor_shapes(&context, &screen, time, events, focused);
    assert_eq!(shapes(0.0, vec![], true), (true, false));
    assert_eq!(shapes(0.7, vec![], true), (false, false));
    assert_eq!(shapes(1.3, vec![], true), (true, false));
    // 入力すると, 表示する状態から数え直す
    let typed = vec![egui::Event::Text("a".into())];
    assert_eq!(shapes(1.9, typed, true), (true, false));
    // ウィンドウがフォーカスを失うと, 枠にする
    assert_eq!(shapes(2.6, vec![], false), (false, true));
}

/// 画面を描いて, 白で塗った範囲の大きさを返します.
fn cursor_size(context: &egui::Context, screen: &Screen, time: f64) -> Option<egui::Vec2> {
    let input = egui::RawInput {
        time: Some(time),
        focused: true,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        let focus = Focus {
            active: true,
            ime: true,
            x11: false,
            font_size: 15.0,
        };
        draw(ui, ui.max_rect(), screen, "", focus);
    });
    output.textures_delta.clear();
    output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == egui::Color32::WHITE => Some(r.rect.size()),
        _ => None,
    })
}

#[test]
fn draws_the_cursor_shape_the_program_asks_for() {
    let mut terminal = Terminal::new(Size { cols: 20, rows: 3 });
    let context = egui::Context::default();
    let mut size = |sequence: &str, time| {
        terminal.advance(sequence.as_bytes());
        cursor_size(&context, &terminal.screen(Theme::default()), time)
    };
    let block = size("", 0.0).unwrap();
    // 点滅しない縦線と下線は, 時刻が進んでも表示する
    assert_eq!(size("\x1b[6 q", 0.7), Some(vec2(2.0, block.y)));
    assert_eq!(size("\x1b[4 q", 0.7), Some(vec2(block.x, 2.0)));
    // 点滅する形は, 消える時間がある. 0 は, 最初の形に戻す
    assert_eq!(size("\x1b[5 q", 0.7), None);
    assert_eq!(size("\x1b[0 q", 1.3), Some(block));
}
