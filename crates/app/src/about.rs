//! 「rs-terminal-native について」の画面を表示します.

use eframe::egui::{self, Grid, Id, Modal};
use rs_terminal_native_core::language::Language;

/// アプリケーションの名前.
pub const NAME: &str = "rs-terminal-native";

/// 名前, バージョン, ライセンス, リポジトリを, 画面の中央に出します.
///
/// # Returns
///
/// 「閉じる」ボタン, Esc, 外側のクリックで, 閉じるときは `true`.
pub fn show(context: &egui::Context, language: Language) -> bool {
    let modal = Modal::new(Id::unique("about")).show(context, |ui| {
        ui.heading(NAME);
        Grid::new("about-grid").num_columns(2).show(ui, |ui| {
            for (name, value) in [
                (
                    language.pick("バージョン", "Version"),
                    env!("CARGO_PKG_VERSION"),
                ),
                (
                    language.pick("ライセンス", "License"),
                    env!("CARGO_PKG_LICENSE"),
                ),
                (
                    language.pick("リポジトリ", "Repository"),
                    env!("CARGO_PKG_REPOSITORY"),
                ),
            ] {
                ui.label(name);
                ui.label(value);
                ui.end_row();
            }
        });
        let close = ui.button(language.pick("閉じる", "Close"));
        // Enter でも閉じられるようにする
        close.request_focus();
        close.clicked()
    });
    modal.inner || modal.should_close()
}
