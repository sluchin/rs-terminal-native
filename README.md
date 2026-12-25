# rs-terminal-native

WebView を使わず、Rust だけで描画するクロスプラットフォーム (Linux、Windows、macOS) のターミナルです。

[rs-terminal](https://github.com/sluchin/rs-terminal) (Tauri と xterm.js を使う版) と同じ機能を目指します。

## 状況

試作の段階です。シェルの起動と、入出力の表示 (色と属性を含む)、日本語入力、スクロールバック、マウスでの選択とコピー、貼り付け (Ctrl+Shift+C / V、macOS は Cmd+Shift+C / V)、`vim` などへのマウスの通知、タブと分割ができます。設定ファイル、検索、ログの記録は、まだありません。実装の順序と方式は [TODO.md](TODO.md) にあります。

## キー操作

macOS は、Ctrl の代わりに Cmd を押します。割り当ての変更は、まだできません。

| 操作 | キー |
|:---|:---|
| 新しいタブ | Ctrl+Shift+T |
| いまの画面を閉じる | Ctrl+Shift+W |
| 左右に分割 / 上下に分割 | Ctrl+Shift+E / Ctrl+Shift+O |
| 次のタブ / 前のタブ | Ctrl+PageDown / Ctrl+PageUp |
| タブを右へ / 左へ動かす | Ctrl+Shift+PageDown / Ctrl+Shift+PageUp |
| コピー / 貼り付け | Ctrl+Shift+C / Ctrl+Shift+V |

## 実行

```bash
cargo run --release -p rs-terminal-native
```

日本語入力を調べるときは、ログを出します。

```bash
RUST_LOG=rs_terminal_native=debug cargo run --release -p rs-terminal-native 2> ime.log
```

このログには、打った文字がそのまま残ります。パスワードを打たないでください。

Wayland のセッションで X11 (XWayland) の動きを確かめるときは、`WAYLAND_DISPLAY=` を付けて実行します。

## テスト

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo tarpaulin
```

カバレッジは 100% を保ちます (`tarpaulin.toml`)。ウィンドウを開く `main` だけは、対象から除いています。

## 技術構成 (予定)

| 役割 | 使うもの |
|:---|:---|
| 画面 | `eframe` (`egui`)。日本語入力が条件を満たさなければ `winit` と `wgpu` |
| 端末の解釈 | [alacritty_terminal](https://crates.io/crates/alacritty_terminal) |
| 疑似端末 | [rs-pty](https://github.com/sluchin/rs-pty) |

## ライセンス

[GNU General Public License v3.0](LICENSE)
