# rs-terminal-native

WebView を使わず、Rust だけで描画するクロスプラットフォーム (Linux、Windows、macOS) のターミナルです。

[rs-terminal](https://github.com/sluchin/rs-terminal) (Tauri と xterm.js を使う版) と同じ機能を目指します。

## 状況

開発の準備中です。まだ動くものはありません。実装の順序と方式は [TODO.md](TODO.md) にあります。

## 技術構成 (予定)

| 役割 | 使うもの |
|:---|:---|
| 画面 | `eframe` (`egui`)。日本語入力が条件を満たさなければ `winit` と `wgpu` |
| 端末の解釈 | [alacritty_terminal](https://crates.io/crates/alacritty_terminal) |
| 疑似端末 | [rs-pty](https://github.com/sluchin/rs-pty) |

## ライセンス

[GNU General Public License v3.0](LICENSE)
