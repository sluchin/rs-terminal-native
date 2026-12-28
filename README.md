# rs-terminal-native

WebView を使わず、Rust だけで描画するクロスプラットフォーム (Linux、Windows、macOS) のターミナルです。

[rs-terminal](https://github.com/sluchin/rs-terminal) (Tauri と xterm.js を使う版) と同じ機能を目指します。

## 状況

試作の段階です。シェルの起動と、入出力の表示 (色と属性を含む)、日本語入力、スクロールバック、マウスで選ぶとコピー、右クリックで貼り付け、キーでのコピーと貼り付け (Ctrl+Shift+C / V、macOS は Cmd+Shift+C / V)、`vim` などへのマウスの通知、タブと分割、設定ファイル、画面内の検索、ログの記録、ウィンドウの大きさと位置の保存、新しいウィンドウ、Windows のシェルの選択ができます。画面の言語は日本語と英語です。実装の順序と方式は [TODO.md](TODO.md) にあります。

## インストール

[Releases](https://github.com/sluchin/rs-terminal-native/releases) から、OS に合うファイルを入手します。

| OS | ファイル | 入れ方 |
|:---|:---|:---|
| Debian、Ubuntu | `.deb` | `sudo apt install ./rs-terminal-native_<版>_amd64.deb` |
| Fedora など | `.rpm` | `sudo dnf install ./rs-terminal-native-<版>-1.x86_64.rpm` |
| そのほかの Linux | `.AppImage` | `chmod +x` を付けて実行する |
| Windows | `-setup.exe` (NSIS) か `.msi` | 実行する |
| Windows (インストールしない) | `_portable.zip` | 展開して `rs-terminal-native.exe` を実行する |
| macOS (Apple Silicon、Intel) | `.dmg` | 開いて、アプリを「アプリケーション」に移す |

- Linux は x86_64 で、glibc 2.39 以降 (Ubuntu 24.04、Debian 13、Fedora 40 以降) が必要です。
- コード署名をしていません。Windows は SmartScreen の画面で「詳細情報」から「実行」を選びます。macOS は一度開こうとしたあと、「システム設定」の「プライバシーとセキュリティ」で「このまま開く」を選びます。
- macOS では、シェルをログインシェル (`-l`) で起動します。Finder から起動しても `PATH` が設定されます。設定の `shellArgs` を書くと、`-l` の代わりにその引数を渡します。

## 更新

起動したときと 1 時間ごとに、新しいリリースがあるかを GitHub に問い合わせ、あれば画面の上に知らせます。

| 入れ方 | 更新の方法 |
|:---|:---|
| `.deb`、`.rpm` | 「更新する」でダウンロードし、終了するときに入れ替える。管理者のパスワードを聞く (`pkexec` が無いときは、リリースページを開くだけ) |
| `.AppImage` | 「更新する」でダウンロードし、終了するときにファイルを置き換える |
| Windows、macOS、自分でビルドしたもの | 「リリースページを開く」から、手で入れ直す |

- 入れ替えに失敗したときやパスワードの入力をやめたときは、元の版のまま残り、次の起動でまた知らせます。
- 「閉じる」を押すと、その版は知らせません。「更新する」を押した後の「閉じる」は、知らせを消すだけです。
- 問い合わせを止めるときは、設定の `checkForUpdates` を `false` にします。

仕組みとリリースの手順は [docs/release.md](docs/release.md) にあります。

## クリップボードの履歴

`Ctrl+Shift+H` (macOS は `Cmd+Shift+H`)、「≡」のメニューで、別のウィンドウに開きます。閉じるまで出たままになります。

- 「クリップボードを記録する」にチェックがある間、このターミナルでコピーした文字列と貼り付けた文字列を、新しい順に 50 件まで残します。チェックは次の起動にも引き継ぎます。外している間も、「追加」は使えます。
- ほかのアプリでコピーした文字列は、このターミナルのウィンドウに戻ったときに加わります。戻る前に次の文字列をコピーすると、前の文字列は残りません。クリップボードの内容が前回の取り込みから変わっていなければ、順番は変えません。
- 項目をクリックするか `Enter` を押すと、元のウィンドウで選んでいる画面に貼り付けます。
- 入力欄に右クリックで貼って「追加」もできます。
- チェックを付けて「選択を削除」(`Delete`)、または「全履歴を消去」で消します。
- 消した文字列は、クリップボードに残っていても、自動では入れ直しません。そのための記録を `paste_history.excluded`、前回の内容の記録を `paste_history.seen` に保存します。どちらも文字列そのものではなく、ハッシュです。ハッシュには端末ごとの乱数の鍵を使い、鍵は利用者のデータのディレクトリ (Linux は `~/.local/share/rs-terminal-native/`) の `paste_history.key` に置きます。鍵とハッシュの両方を読める人は、短いパスワードを総当たりで調べられます。この記録は保存が有効なときだけ残るので、`savePasteHistory` が `false` のときは、再起動すると消した内容が戻ることがあります。
- `paste_history.json` の書式が壊れていると、次の保存のときに `paste_history.json.bak` へ移します。
- 履歴は `config.json` と同じディレクトリの `paste_history.json` に保存します。コピーしたパスワードも残るので、残したくないときは `savePasteHistory` を `false` にします。
- Wayland では、ウィンドウを常に手前に置くことができません。
- Wayland では、タイトルバーを出さず、タブの列の右端に最小化、最大化、閉じるのボタンを置きます。列の空いた所のドラッグで移動し、ダブルクリックで最大化します。大きさは、ウィンドウの端のドラッグで変えます。

## 起動の記録

起動の各段階の時刻を `startup.log` に追記します。起動が遅いときの調査に使います。64 KB を超えた記録は、次の起動で作り直します。

| OS | 場所 |
| :--- | :--- |
| Linux | `~/.local/state/rs-terminal-native/startup.log` |
| Windows | `%LOCALAPPDATA%\rs-terminal-native\startup.log` |
| macOS | `~/Library/Application Support/rs-terminal-native/startup.log` |

| 段階 | 意味 |
| :--- | :--- |
| `main` | プログラムの開始 |
| `window` | ウィンドウと描画の準備の完了 |
| `shell` | 設定のフォントの読み込みと、シェルの起動の完了 |
| `first-frame` | 1 回目の描画の開始 |
| `second-frame` | 2 回目の描画の開始 (1 回目の表示の後) |
| `output` | シェルの最初の出力 |

## キー操作

macOS は、Ctrl の代わりに Cmd でも操作できます。割り当ては、設定の `keybindings` で変えられます。

マウスで選んでボタンを放すとコピーし、右クリックで貼り付けます (Tera Term と同じ)。`http` と `https` のリンク (OSC 8 で指定されたものを含む) は、`Ctrl`+クリック (macOS は `Cmd`+クリック) で既定のブラウザーが開きます。リンクにマウスを乗せると、行き先の URL が出ます。タブの右クリックのメニューには、検索、コピー、貼り付け、すべて選択、選択解除、リセット、リセットしてクリア、タブをピン留め、タイトルを設定、他のタブを閉じる、タブを閉じるがあります。割り当てたキーは右に表示します。画面の操作は、そのタブの選んでいる画面に行います。「リセット」は、文字を残して、化けた文字集合やマウスの通知などを元に戻し、「リセットしてクリア」は、画面とスクロールバックも消します。ピン留めしたタブは左端に並び、「×」の代わりに「📌」を出します。「他のタブを閉じる」でも閉じません。ピン留めは、アプリを終了すると外れます。

| 操作 | キー |
|:---|:---|
| 新しいタブ | Ctrl+Shift+T |
| いまの画面を閉じる | Ctrl+Shift+W |
| 左右に分割 / 上下に分割 | Ctrl+Shift+E / Ctrl+Shift+O |
| 次のタブ / 前のタブ | Ctrl+PageDown / Ctrl+PageUp |
| タブを右へ / 左へ動かす | Ctrl+Shift+PageDown / Ctrl+Shift+PageUp |
| コピー / 貼り付け | Ctrl+Shift+C / Ctrl+Shift+V |
| クリップボードの履歴 | Ctrl+Shift+H |
| すべて選択 | Ctrl+Shift+A |
| 画面内の検索 | Ctrl+Shift+F |

検索の入力欄では、Enter で次 (下)、Shift+Enter で前 (上) へ移り、Esc で閉じます。`Aa` は大文字と小文字の区別、`.*` は正規表現です。入力欄への貼り付けは Ctrl+Shift+V です。

タブ列の右端の「≡」の「ログを開始」で、選んでいる画面の出力を、ファイルへ記録します。保存の画面でファイルを選ぶと、そこから先の出力を書きます。「ログを停止」か、シェルの終了で止まります。末尾に足すか (`logAppend`)、制御文字を取り除くか (`logPlain`)、行の頭に時刻を付けるか (`logTimestamp`) は、設定で決めます。

画面の言語は、環境変数 `LC_ALL`、`LC_MESSAGES`、`LANG`、どれも無ければ OS の表示言語で決めます。日本語でなければ英語です。失敗の理由のうち OS が返すものは、エラー番号を OS の言語の文にして出します (`... (os error 2)`)。下の層が番号を返さない失敗は、返された文をそのまま出します。

「≡」の「rs-terminal-native について」で、バージョン、ライセンス、リポジトリを確認できます。

「≡」の「新しいウィンドウ」で、もう 1 つウィンドウを開きます。別のプロセスなので、タブ、端末、ログは、ウィンドウごとに独立します。

Windows では、タブか「+」の右クリックのメニューに、「`cmd.exe` で新しいタブ」と、見つかった PowerShell (Windows PowerShell、PowerShell 7) と MinGW 系のシェル (Git Bash、MSYS2、MSYS2 MinGW64、MSYS2 UCRT64、MinGW) の項目が出ます。選んだシェルには、設定の `shellArgs` を渡しません。「+」や分割は、設定の `shell` で開きます。

`cmd.exe` と PowerShell は、「管理者として ... を開く」も選べます。管理者のプログラムはこのウィンドウの中では動かせないので、確認の画面 (UAC) の後に、管理者の新しいウィンドウで開きます。

いつも PowerShell で開くときは、設定の `shell` を `powershell.exe` か `pwsh.exe` にします。

設定の `shell` には、次の名前も書けます。見つかった `bash` を、ログインシェル (`--login -i`) で起動します。

| 名前 | シェル |
| :--- | :--- |
| `msys2` | MSYS2 の `bash` |
| `mingw64` | MSYS2 の MinGW64 環境 |
| `ucrt64` | MSYS2 の UCRT64 環境 |
| `git-bash` | Git for Windows の `bash` |
| `mingw-msys` | 古い MinGW の MSYS 1.0 の `bash` |
| `mingw` | `mingw64`、`mingw-msys`、`git-bash` のうち、最初に見つかったもの |

ウィンドウの大きさ、位置、最大化は、終了するときに保存して、次の起動で戻します。保存先は `eframe` のデータディレクトリ (Linux は `~/.local/share/rs-terminal-native/app.ron`) です。Wayland では、位置を復元できません。

## 設定

設定は JSON のファイル `config.json` に書きます。ファイルが無くても動きます。書いていない項目は、既定値になります。直したあとにウィンドウに戻ると、読み直します。

| OS | 場所 |
|:---|:---|
| Linux | `~/.config/rs-terminal-native/config.json` |
| macOS | `~/Library/Application Support/rs-terminal-native/config.json` |
| Windows | `%APPDATA%\rs-terminal-native\config.json` |

```json
{
  "fontFamily": "JetBrains Mono, monospace",
  "fontSize": 15,
  "keybindings": { "newTab": "Ctrl+T" }
}
```

| 項目 | 内容 | 既定値 |
|:---|:---|:---|
| `fontFamily` | フォント。先頭から探して、最初に見つかったものを使う (`monospace` などの総称は、探さない) | `Menlo, Consolas, 'DejaVu Sans Mono', monospace` |
| `fontSize` | 文字の大きさ。6 から 72 | `14` |
| `scrollback` | さかのぼれる行数。0 から 100000 | `10000` |
| `background` | 背景の色。`#rgb` か `#rrggbb` | `#181a20` |
| `foreground` | 文字の色。`#rgb` か `#rrggbb` | `#e6e6e6` |
| `shell` | 起動するシェルのパス。起動できなければ、OS の既定を使う | 環境変数 `SHELL` (Windows では `COMSPEC`) |
| `shellArgs` | シェルに渡す引数 | `[]` |
| `cwd` | シェルを起動するディレクトリ。先頭の `~` はホームディレクトリ | ホームディレクトリ |
| `logAppend` | ログを、既にあるファイルの末尾に足す | `true` |
| `logPlain` | ログから、制御文字を取り除く | `true` |
| `logTimestamp` | ログの行の頭に、時刻を付ける | `false` |
| `copyOnSelect` | マウスで選んでボタンを放したときに、コピーする | `true` |
| `rightClickPaste` | 右クリックで貼り付ける。プログラムがマウスを使っていても、右ボタンは渡さない | `true` |
| `savePasteHistory` | クリップボードの履歴を `paste_history.json` に保存する | `true` |
| `pasteHistoryDefaults` | クリップボードの履歴に、いつも出す定型の文字列 (例: `["git status"]`) | `[]` |
| `checkForUpdates` | 新しいリリースがあるかを GitHub に問い合わせて、知らせる | `true` |
| `keybindings` | キーの割り当て。項目は `newTab`、`closePane`、`splitRow`、`splitColumn`、`nextTab`、`prevTab`、`moveTabNext`、`moveTabPrev`、`find`、`copy`、`paste`、`pasteHistory`、`selectAll` (空の文字列で外す) | 上の表 |

`shell`、`shellArgs`、`cwd` は、次に開くタブと分割から使います。`logAppend`、`logPlain`、`logTimestamp` は、次に始める記録から使います。

`keybindings` の値は、`Mod+Shift+T` のように、修飾キーとキーを `+` でつなぎます。

- 修飾キーは `Mod` (Ctrl か Cmd)、`Ctrl`、`Cmd`、`Alt`、`Shift` です。`Mod`、`Ctrl`、`Cmd`、`Alt` のどれかが必要です。
- キーは、英字、数字、`F1` から `F12`、`PageUp`、`PageDown`、`Home`、`End`、`Tab`、`Enter`、`Space`、`Backspace`、`Delete`、`Insert`、`Up`、`Down`、`Left`、`Right` です。

`rs-terminal` との違い: 色は 16 進の形だけです。`imeWorkaround` はありません。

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

## リリース

1. `Cargo.toml` の `version` を上げる
2. `v<版>` の形のタグを push する
3. GitHub Actions が 3 つの OS のインストーラを作り、下書きのリリースに置く
4. 内容を確かめて、公開する

タグと `version` が違うと、ビルドは失敗します。パッケージの設定を変えるプルリクエストでは、インストーラを作れることだけを確かめます。インストーラは `cargo-packager`、`rpm` は `cargo-generate-rpm` で作ります。

## 自動テスト

GitHub Actions は、`main` への push とプルリクエストで、整形、clippy、テストを Linux、Windows、macOS で、カバレッジを Linux で確かめます。Windows では、`#![cfg(unix)]` のテストを実行しません。

## 技術構成

| 役割 | 使うもの |
|:---|:---|
| 画面 | `eframe` (`egui`)。日本語入力が条件を満たさなければ `winit` と `wgpu` |
| 端末の解釈 | [alacritty_terminal](https://crates.io/crates/alacritty_terminal) |
| 疑似端末 | [rs-pty](https://github.com/sluchin/rs-pty) |

## ライセンス

[GNU General Public License v3.0](LICENSE)
