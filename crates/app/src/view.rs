//! 端末の画面を描きます.

use eframe::egui::output::IMEOutput;
use eframe::egui::{Align2, Color32, FontId, IMEPurpose, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use rs_terminal_native_core::terminal::{Screen, Size};

/// 文字の大きさ.
const FONT_SIZE: f32 = 15.0;
/// 背景の色.
const BACKGROUND: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e);
/// 文字の色.
const FOREGROUND: Color32 = Color32::from_rgb(0xd4, 0xd4, 0xd4);

/// 端末の文字の形.
fn font() -> FontId {
    FontId::monospace(FONT_SIZE)
}

/// 1 文字 (半角) が使う大きさ.
pub fn cell_size(ui: &Ui) -> Vec2 {
    ui.fonts_mut(|fonts| Vec2::new(fonts.glyph_width(&font(), 'M'), fonts.row_height(&font())))
}

/// 表示できる文字の数.
///
/// # Arguments
///
/// * `area` - 端末を表示する大きさ.
/// * `cell` - 1 文字の大きさ.
pub fn grid_size(area: Vec2, cell: Vec2) -> Size {
    let count = |length: f32, unit: f32| (length / unit).floor().clamp(2.0, 1000.0) as u16;
    Size {
        cols: count(area.x, cell.x),
        rows: count(area.y, cell.y),
    }
}

/// IME に知らせる, カーソルの範囲.
///
/// X11 の `winit` は, 範囲の左上の点だけを使い, その下に候補ウィンドウを出すので, 1 行下げる.
/// ほかの環境は, 範囲を避けて候補ウィンドウを出すので, そのまま知らせる.
///
/// # Arguments
///
/// * `cursor` - カーソルの範囲.
/// * `x11` - X11 で動いているかどうか.
pub fn ime_rect(cursor: Rect, x11: bool) -> Rect {
    if x11 {
        cursor.translate(Vec2::new(0.0, cursor.height()))
    } else {
        cursor
    }
}

/// X11 で動いているかどうか (`winit` は, `WAYLAND_DISPLAY` があれば Wayland を使う).
///
/// # Arguments
///
/// * `unix` - macOS 以外の Unix かどうか.
/// * `wayland_display` - 環境変数 `WAYLAND_DISPLAY` の値.
pub fn is_x11(unix: bool, wayland_display: Option<&str>) -> bool {
    unix && wayland_display.is_none_or(str::is_empty)
}

/// 画面を描いて, IME にカーソルの位置を知らせます.
///
/// # Arguments
///
/// * `ui` - 描く先.
/// * `screen` - 表示する内容.
/// * `preedit` - IME で変換中の文字.
/// * `x11` - X11 で動いているかどうか.
pub fn draw(ui: &Ui, screen: &Screen, preedit: &str, x11: bool) {
    let area = ui.max_rect();
    let cell = cell_size(ui);
    let position = |row: usize, col: usize| -> Pos2 {
        area.min + Vec2::new(col as f32 * cell.x, row as f32 * cell.y)
    };
    let painter = ui.painter();
    painter.rect_filled(area, 0.0, BACKGROUND);

    // 文字は 1 つずつ桁の位置に置く (代わりのフォントの幅が違っても, 後ろがずれない)
    for c in &screen.cells {
        painter.text(
            position(c.row, c.col),
            Align2::LEFT_TOP,
            &c.text,
            font(),
            FOREGROUND,
        );
    }

    let cursor = position(screen.cursor.0, screen.cursor.1);
    let cursor_rect = Rect::from_min_size(cursor, cell);
    if !preedit.is_empty() {
        let galley = painter.layout_no_wrap(preedit.to_string(), font(), FOREGROUND);
        let rect = Rect::from_min_size(cursor, galley.size());
        painter.rect_filled(rect, 0.0, BACKGROUND);
        painter.galley(cursor, galley, FOREGROUND);
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, FOREGROUND),
        );
    } else if screen.cursor_visible {
        painter.rect_stroke(
            cursor_rect,
            0.0,
            Stroke::new(1.0, FOREGROUND),
            StrokeKind::Inside,
        );
    }

    ui.ctx().output_mut(|output| {
        output.ime = Some(IMEOutput {
            purpose: IMEPurpose::Normal,
            rect: area,
            cursor_rect: ime_rect(cursor_rect, x11),
            should_interrupt_composition: false,
        });
    });
}
