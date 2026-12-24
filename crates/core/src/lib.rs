//! rs-terminal-native の, GUI に依存しない部分 (端末の状態, PTY, キーの変換).

/// キーを, 端末へ送るバイト列にするモジュール.
pub mod keys;
/// シェルを起動して, その出力を端末の状態に反映するモジュール.
pub mod session;
/// 端末の状態 (画面の文字とカーソル) を持つモジュール.
pub mod terminal;
