//! rs-terminal-native の, GUI に依存しない部分 (端末の状態, PTY, キーの変換).

/// 端末の色の指定を, 表示する RGB にするモジュール.
pub mod colors;
/// 設定ファイルを読み込むモジュール.
pub mod config;
/// キーを, 端末へ送るバイト列にするモジュール.
pub mod keys;
/// タブと, 分割した画面の状態を持つモジュール.
/// 画面の言語を決めます.
pub mod language;
pub mod layout;
/// 画面の中のリンクを調べるモジュール.
mod link;
/// マウスの操作を, プログラムへ知らせる形にするモジュール.
pub mod mouse_report;
/// 貼り付ける文字列を, 端末へ送る形にするモジュール.
pub mod paste;
/// クリップボードの履歴を保存するモジュール.
pub mod paste_history;
/// Windows の PowerShell を探すモジュール.
pub mod powershell;
/// 画面と履歴の中の文字列を探すモジュール.
pub mod search;
/// シェルを起動して, その出力を端末の状態に反映するモジュール.
pub mod session;
/// 端末の出力をファイルへ記録するモジュール.
pub mod session_log;
/// 起動の各段階の時刻を記録するモジュール.
pub mod startup;
/// 端末の状態 (画面の文字とカーソル) を持つモジュール.
pub mod terminal;
/// 新しいリリースを調べて, 入れ替えるモジュール.
pub mod update;
