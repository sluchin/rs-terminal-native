//! rs-terminal-native の画面 (`egui`).

/// アプリケーションの画面のモジュール.
pub mod app;
/// 画面の入力を, 端末へ送る文字列にするモジュール.
pub mod input;
/// マウスの操作を, 文字を選ぶ操作にするモジュール.
pub mod mouse;
/// 分割した画面の配置を決めるモジュール.
pub mod panes;
/// タブの列と, 「≡」のメニューのモジュール.
pub mod tabbar;
/// 端末の画面を描くモジュール.
pub mod view;
