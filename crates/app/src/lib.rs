//! rs-terminal-native の画面 (`egui`).

/// 「rs-terminal-native について」のモジュール.
pub mod about;
/// アプリケーションの画面のモジュール.
pub mod app;
/// 管理者として新しいウィンドウを開くモジュール.
pub mod elevate;
/// 設定のフォントを読み込むモジュール.
pub mod fonts;
/// クリップボードの履歴のウィンドウ.
pub mod history;
/// 画面の入力を, 端末へ送る文字列にするモジュール.
pub mod input;
/// キーの割り当てのモジュール.
pub mod keymap;
/// マウスの操作を, 文字を選ぶ操作にするモジュール.
pub mod mouse;
/// 画面の上の知らせのモジュール.
pub mod notice;
/// 分割した画面の配置を決めるモジュール.
pub mod panes;
/// 画面内の検索の入力欄のモジュール.
pub mod searchbar;
/// タブの列と, 「≡」のメニューのモジュール.
pub mod tabbar;
/// 新しいリリースを知らせるモジュール.
pub mod update;
/// 端末の画面を描くモジュール.
pub mod view;
pub mod window_frame;
