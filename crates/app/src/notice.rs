//! 設定の誤りなどを, 画面の上に知らせます.

use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Ui};

use crate::tabbar;

/// 1 行の高さ.
const LINE: f32 = 20.0;
/// 背景の色.
const BACKGROUND: Color32 = Color32::from_rgb(90, 40, 40);

/// 知らせる帯の高さ.
pub fn height(messages: &[String]) -> f32 {
    if messages.is_empty() {
        0.0
    } else {
        messages.len() as f32 * LINE + 8.0
    }
}

/// 帯を描きます. 閉じるボタンを押したら `true`.
pub fn show(ui: &mut Ui, rect: Rect, messages: &[String]) -> bool {
    if messages.is_empty() {
        return false;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BACKGROUND);
    for (index, message) in messages.iter().enumerate() {
        painter.text(
            rect.min + vec2(8.0, 4.0 + LINE * index as f32),
            Align2::LEFT_TOP,
            message,
            FontId::proportional(13.0),
            Color32::WHITE,
        );
    }
    let size = vec2(tabbar::HEIGHT, tabbar::HEIGHT);
    let close = Rect::from_min_size(pos2(rect.right() - size.x, rect.top()), size);
    tabbar::button(ui, close, Id::unique("close-notice"), "×").clicked()
}
