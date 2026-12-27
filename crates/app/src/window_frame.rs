//! OS の枠を使わないウィンドウ (Wayland) の, ボタン, 移動, 大きさの変更.
//!
//! Wayland では, タイトルバーをアプリが描く. 1 行を節約するため, ボタンはタブの列に置く.

use eframe::egui::{
    self, vec2, Color32, CursorIcon, Event, Id, PointerButton, Pos2, Rect, ResizeDirection, Sense,
    Stroke, StrokeKind, Ui, ViewportCommand,
};

/// ボタン 1 つの幅.
pub const BUTTON_WIDTH: f32 = 28.0;
/// 最小化, 最大化, 閉じるの, 3 つのボタンの幅.
pub const BUTTONS_WIDTH: f32 = BUTTON_WIDTH * 3.0;
/// 大きさを変えるためにつかめる, 端の幅.
const EDGE: f32 = 5.0;
/// ボタンの印の色.
const MARK: Color32 = Color32::from_rgb(212, 212, 212);

/// 最大化しているかどうか.
fn maximized(ui: &Ui) -> bool {
    ui.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// `bar` の右端に, 最小化, 最大化 (元に戻す), 閉じるのボタンを出します.
pub fn buttons(ui: &mut Ui, bar: Rect) {
    let size = vec2(BUTTON_WIDTH, bar.height());
    for (index, name) in ["minimize", "maximize", "close"].into_iter().enumerate() {
        let left = bar.right() - BUTTONS_WIDTH + BUTTON_WIDTH * index as f32;
        let rect = Rect::from_min_size(Pos2::new(left, bar.top()), size);
        let response = ui.interact(rect, Id::unique(("window", name)), Sense::CLICK);
        if response.hovered() {
            ui.painter()
                .rect_filled(rect.shrink(4.0), 3.0, Color32::from_gray(80));
        }
        // 記号は, フォントに無いことがあるので, 線で描く
        let mark = Rect::from_center_size(rect.center(), vec2(9.0, 9.0));
        let stroke = Stroke::new(1.0, MARK);
        let painter = ui.painter();
        match name {
            "minimize" => {
                painter.hline(mark.x_range(), mark.bottom(), stroke);
            }
            "maximize" => {
                painter.rect_stroke(mark, 0.0, stroke, StrokeKind::Middle);
            }
            _ => {
                painter.line_segment([mark.left_top(), mark.right_bottom()], stroke);
                painter.line_segment([mark.right_top(), mark.left_bottom()], stroke);
            }
        }
        if response.clicked() {
            let command = match name {
                "minimize" => ViewportCommand::Minimized(true),
                "maximize" => ViewportCommand::Maximized(!maximized(ui)),
                _ => ViewportCommand::Close,
            };
            ui.send_viewport_cmd(command);
        }
    }
}

/// `rect` をドラッグするとウィンドウを動かし, ダブルクリックすると最大化 (元に戻す) します.
pub fn drag_area(ui: &mut Ui, rect: Rect) {
    let response = ui.interact(
        rect,
        ui.unique_id().with("window-drag"),
        Sense::CLICK | Sense::DRAG,
    );
    if response.double_clicked() {
        ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized(ui)));
    } else if response.drag_started_by(PointerButton::Primary) {
        ui.send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// 位置が端なら, 大きさを変える向きと, カーソルの形を返します.
fn edge(window: Rect, pos: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    let left = pos.x < window.left() + EDGE;
    let right = pos.x > window.right() - EDGE;
    let top = pos.y < window.top() + EDGE;
    let bottom = pos.y > window.bottom() - EDGE;
    use ResizeDirection as To;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => (To::NorthWest, CursorIcon::ResizeNorthWest),
        (true, _, _, true) => (To::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, true, _) => (To::NorthEast, CursorIcon::ResizeNorthEast),
        (_, true, _, true) => (To::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (To::West, CursorIcon::ResizeWest),
        (_, true, ..) => (To::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (To::North, CursorIcon::ResizeNorth),
        (.., true) => (To::South, CursorIcon::ResizeSouth),
        _ => return None,
    })
}

/// ウィンドウのボタンを置く範囲 (`bar` の右端).
pub fn buttons_rect(bar: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(bar.right() - BUTTONS_WIDTH, bar.top()), bar.max)
}

/// 端として扱う位置なら, 向きとカーソルの形を返す. ボタンの上は, ボタンを優先する.
fn grip(ui: &Ui, pos: Pos2, buttons: Option<Rect>) -> Option<(ResizeDirection, CursorIcon)> {
    if maximized(ui) || buttons.is_some_and(|rect| rect.contains(pos)) {
        return None;
    }
    edge(ui.ctx().content_rect(), pos)
}

/// 大きさの変更を始める押下かどうか.
pub fn resizes(ui: &Ui, event: &Event, buttons: Option<Rect>) -> bool {
    matches!(
        event,
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. }
            if grip(ui, *pos, buttons).is_some()
    )
}

/// ウィンドウの輪郭を描き, 端のドラッグで大きさを変えます. ほかの描画の後で呼びます.
/// 最大化している間は, 何もしません. `buttons` の上では, 大きさを変えません.
pub fn edges(ui: &mut Ui, buttons: Option<Rect>) {
    if maximized(ui) {
        return;
    }
    let window = ui.ctx().content_rect();
    let layer = egui::LayerId::new(egui::Order::Foreground, Id::unique("window-outline"));
    ui.ctx().layer_painter(layer).rect_stroke(
        window,
        0.0,
        Stroke::new(1.0, Color32::from_gray(80)),
        StrokeKind::Inside,
    );
    let Some((direction, cursor)) = ui
        .input(|i| i.pointer.hover_pos())
        .and_then(|pos| grip(ui, pos, buttons))
    else {
        return;
    };
    ui.ctx().set_cursor_icon(cursor);
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}
