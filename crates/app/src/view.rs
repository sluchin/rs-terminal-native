//! 端末の画面を描きます.

use std::time::Duration;

use eframe::egui::output::IMEOutput;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Color32, Event, FontId, IMEPurpose, Id, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2,
};
use rs_terminal_native_core::colors::Rgb;
use rs_terminal_native_core::terminal::{Cell, CursorShape, Screen, Size, Underline};

/// 太字にするために, ずらして重ねる幅.
const BOLD_OFFSET: f32 = 0.6;

/// 選んでいる範囲に重ねる色 (白の 30%).
const SELECTION: Color32 = Color32::from_rgba_premultiplied(77, 77, 77, 77);
/// カーソルの色.
const CURSOR: Color32 = Color32::WHITE;
/// カーソルが点滅する間隔 (秒). rs-terminal (xterm.js) に合わせる.
const BLINK_SECONDS: f64 = 0.6;
/// 下線と縦線のカーソルの太さ.
const CURSOR_LINE: f32 = 2.0;
/// 表示している位置を示す帯の幅.
const SCROLLBAR_WIDTH: f32 = 4.0;
/// 表示している位置を示す帯の, 最小の高さ.
const SCROLLBAR_MIN_HEIGHT: f32 = 12.0;

/// 表示している位置を示す帯の範囲. さかのぼっていなければ [`None`].
pub fn scrollbar_rect(area: Rect, screen: &Screen) -> Option<Rect> {
    if screen.offset == 0 {
        return None;
    }
    let total = (screen.history + screen.rows) as f32;
    let height = (area.height() * screen.rows as f32 / total)
        .max(SCROLLBAR_MIN_HEIGHT)
        .min(area.height());
    let above = (screen.history - screen.offset) as f32 / screen.history as f32;
    let top = area.top() + (area.height() - height) * above;
    let min = Pos2::new(area.right() - SCROLLBAR_WIDTH, top);
    let size = Vec2::new(SCROLLBAR_WIDTH, height);
    Some(Rect::from_min_size(min, size))
}

/// 表示する色にします.
fn color(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

/// 端末の文字の形.
fn font(size: f32) -> FontId {
    FontId::monospace(size)
}

/// 1 文字 (半角) が使う大きさ.
pub fn cell_size(ui: &Ui, font_size: f32) -> Vec2 {
    let font = font(font_size);
    ui.fonts_mut(|fonts| Vec2::new(fonts.glyph_width(&font, 'M'), fonts.row_height(&font)))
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

/// X11 で動いているかどうか (`winit` は, Wayland の接続先があれば Wayland を使う).
///
/// # Arguments
///
/// * `unix` - macOS 以外の Unix かどうか.
/// * `wayland_display` - 環境変数 `WAYLAND_DISPLAY` か `WAYLAND_SOCKET` の値.
pub fn is_x11(unix: bool, wayland_display: Option<&str>) -> bool {
    unix && wayland_display.is_none_or(str::is_empty)
}

/// 1 文字と, その下線と取り消し線を描きます.
fn draw_cell(painter: &Painter, c: &Cell, rect: Rect, font_size: f32) {
    let fg = color(c.fg);
    if !c.text.is_empty() {
        let format = TextFormat {
            font_id: font(font_size),
            color: fg,
            italics: c.italic,
            ..Default::default()
        };
        let galley = painter.layout_job(LayoutJob::single_section(c.text.clone(), format));
        if c.bold {
            let shifted = rect.min + Vec2::new(BOLD_OFFSET, 0.0);
            painter.galley(shifted, galley.clone(), fg);
        }
        painter.galley(rect.min, galley, fg);
    }
    let line = |above_bottom: f32| {
        painter.hline(
            rect.x_range(),
            rect.bottom() - above_bottom,
            Stroke::new(1.0, fg),
        );
    };
    match c.underline {
        Underline::None => {}
        Underline::Single => line(1.0),
        Underline::Double => {
            line(0.5);
            line(2.5);
        }
    }
    if c.strikeout {
        line(rect.height() / 2.0);
    }
}

/// 点滅するカーソルを, 今は表示するかどうか. 次に切り替わる時刻に, 描き直しを予約します.
///
/// 入力したときと, カーソルが動いたときは, 表示する状態から数え直します.
fn blink(ui: &Ui, position: (usize, usize)) -> bool {
    let (now, typed) = ui.input(|input| {
        let typed = input
            .events
            .iter()
            .any(|e| matches!(e, Event::Key { .. } | Event::Text(_) | Event::Ime(_)));
        (input.time, typed)
    });
    let start = ui.data_mut(|data| {
        let state = data.get_temp_mut_or(Id::unique("cursor_blink"), (position, now));
        if typed || state.0 != position {
            *state = (position, now);
        }
        state.1
    });
    let phases = (now - start) / BLINK_SECONDS;
    let rest = (1.0 - phases.fract()) * BLINK_SECONDS;
    ui.ctx()
        .request_repaint_after(Duration::from_secs_f64(rest));
    (phases as u64).is_multiple_of(2)
}

/// 画面を描くときの, 入力との関係.
#[derive(Debug, Clone, Copy)]
pub struct Focus {
    /// キー入力を受ける画面かどうか (そうでなければ, カーソルを薄くする).
    pub active: bool,
    /// IME にカーソルの位置を知らせるかどうか (端末が入力を受けているときだけ).
    pub ime: bool,
    /// X11 で動いているかどうか.
    pub x11: bool,
    /// 文字の大きさ.
    pub font_size: f32,
}

/// 画面を描いて, IME にカーソルの位置を知らせます.
///
/// # Arguments
///
/// * `ui` - 描く先.
/// * `area` - 描く範囲.
/// * `screen` - 表示する内容.
/// * `preedit` - IME で変換中の文字.
/// * `focus` - 入力との関係.
pub fn draw(ui: &Ui, area: Rect, screen: &Screen, preedit: &str, focus: Focus) {
    let cell = cell_size(ui, focus.font_size);
    let position = |row: usize, col: usize| -> Pos2 {
        area.min + Vec2::new(col as f32 * cell.x, row as f32 * cell.y)
    };
    // 全角の文字が, 隣の画面にはみ出さないようにする
    let painter = &ui.painter_at(area);
    let background = color(screen.background);
    let foreground = color(screen.foreground);
    painter.rect_filled(area, 0.0, background);

    let rect = |c: &Cell| {
        let width = if c.wide { cell.x * 2.0 } else { cell.x };
        Rect::from_min_size(position(c.row, c.col), Vec2::new(width, cell.y))
    };
    // 隣の背景が文字を隠さないように, 背景を全て塗ってから, 文字を描く
    for c in &screen.cells {
        if let Some(bg) = c.bg {
            painter.rect_filled(rect(c), 0.0, color(bg));
        }
    }
    for span in &screen.selection {
        let width = (span.end + 1 - span.start) as f32 * cell.x;
        let selected =
            Rect::from_min_size(position(span.row, span.start), Vec2::new(width, cell.y));
        painter.rect_filled(selected, 0.0, SELECTION);
    }
    // 文字は 1 つずつ桁の位置に置く (代わりのフォントの幅が違っても, 後ろがずれない)
    for c in &screen.cells {
        draw_cell(painter, c, rect(c), focus.font_size);
    }

    let cursor = position(screen.cursor.0, screen.cursor.1);
    let cursor_rect = Rect::from_min_size(cursor, cell);
    if !preedit.is_empty() {
        let galley = painter.layout_no_wrap(preedit.to_string(), font(focus.font_size), foreground);
        let rect = Rect::from_min_size(cursor, galley.size());
        painter.rect_filled(rect, 0.0, background);
        painter.galley(cursor, galley, foreground);
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, foreground),
        );
    } else if screen.cursor_visible {
        let under = screen
            .cells
            .iter()
            .find(|c| (c.row, c.col) == screen.cursor);
        let block = under.map_or(cursor_rect, rect);
        if focus.ime && ui.input(|input| input.focused) {
            if !screen.cursor_blinking || blink(ui, screen.cursor) {
                match screen.cursor_shape {
                    CursorShape::Block => {
                        painter.rect_filled(block, 0.0, CURSOR);
                        // 下の文字は, 背景の色で描き直す
                        if let Some(c) = under {
                            let inverted = Cell {
                                fg: screen.background,
                                ..c.clone()
                            };
                            draw_cell(painter, &inverted, block, focus.font_size);
                        }
                    }
                    CursorShape::Underline => {
                        let top = Pos2::new(block.left(), block.bottom() - CURSOR_LINE);
                        let line = Rect::from_min_max(top, block.max);
                        painter.rect_filled(line, 0.0, CURSOR);
                    }
                    CursorShape::Beam => {
                        let size = Vec2::new(CURSOR_LINE, block.height());
                        let line = Rect::from_min_size(block.min, size);
                        painter.rect_filled(line, 0.0, CURSOR);
                    }
                }
            }
        } else {
            // 入力を受けていないときは, 点滅しない枠にする
            let color = if focus.active {
                CURSOR
            } else {
                CURSOR.gamma_multiply(0.4)
            };
            painter.rect_stroke(block, 0.0, Stroke::new(1.0, color), StrokeKind::Inside);
        }
    }

    if let Some(bar) = scrollbar_rect(area, screen) {
        painter.rect_filled(bar, 0.0, foreground.gamma_multiply(0.5));
    }

    if !focus.ime {
        return;
    }
    ui.ctx().output_mut(|output| {
        output.ime = Some(IMEOutput {
            purpose: IMEPurpose::Normal,
            rect: area,
            cursor_rect: ime_rect(cursor_rect, focus.x11),
            should_interrupt_composition: false,
        });
    });
}
