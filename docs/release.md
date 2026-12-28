# リリースと自動更新

## 自動更新の仕組み

- 起動時と 1 時間ごとに、最新のリリースの `latest.json` を読む。下書きと先行版は対象にならない。
- 新しい版があれば、画面の上に知らせる。「更新する」は、`latest.json` に入れ方と同じ形式があるときだけ出す。
- 入れ方は、AppImage の環境変数 (`APPIMAGE`、`APPDIR`)、`dpkg-query -S`、`rpm -qf` の順に調べる。パッケージでは、`pkexec` が無ければ「更新する」を出さない。
- 「更新する」を押すと、ファイルをダウンロードして署名を確かめる。入れ替えは、ウィンドウを閉じた後に行う。
- 署名には版の番号も含める。古い版のファイルを新しい版と偽っても、入れ替えない。
- パッケージは `pkexec` で `dpkg -i` か `rpm -U` を動かす。AppImage は、同じディレクトリに書いてから名前を変えて置き換える。

| 場所 | 内容 |
|:---|:---|
| `crates/core/src/update.rs` | 問い合わせ、署名の確認、入れ替え |
| `crates/app/src/update.rs` | 知らせと、終わるときの入れ替え |
| `crates/app/updater.pub` | 署名の公開鍵。空のときは「更新する」を出さない |
| `scripts/latest-json.sh` | 署名と `latest.json` の作成 |

`latest.json` の形は、次のとおり。`signature` は minisign の署名の 4 行。

```json
{
  "version": "0.2.0",
  "packages": {
    "deb": { "url": "https://...", "signature": "untrusted comment: ..." },
    "rpm": { "url": "https://...", "signature": "untrusted comment: ..." },
    "appimage": { "url": "https://...", "signature": "untrusted comment: ..." }
  }
}
```

## 署名の鍵の準備

最初に 1 回だけ行う。

1. 鍵を作り、公開鍵をリポジトリに置く。

   ```bash
   mkdir -p ~/.tauri
   npx @tauri-apps/cli signer generate -w ~/.tauri/rsterminalnative.key
   base64 -d ~/.tauri/rsterminalnative.key.pub > crates/app/updater.pub
   ```

2. 秘密鍵 (`~/.tauri/rsterminalnative.key`) の控えを取る。鍵のファイルとパスワードは、別の場所に置く。
3. GitHub の Settings の Environments で `release` を作る。
   - Required reviewers に自分を加える。
   - Deployment branches and tags を Selected branches and tags にして、タグの `v*` だけを許す。
4. 秘密鍵とパスワードを `release` に登録する。2 つ目のコマンドは、値を聞く。

   ```bash
   gh secret set TAURI_SIGNING_PRIVATE_KEY --env release < ~/.tauri/rsterminalnative.key
   gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --env release
   ```

秘密鍵かパスワードを失うと、配ったアプリに更新を届けられない。利用者は、新しい鍵のアプリを手で入れ直すことになる。

## リリースの手順

1. `Cargo.toml` の版を上げて、`main` に push する。
2. タグ `vX.Y.Z` を push する。版は `Cargo.toml` にそろえる。
3. パッケージができた後に、Actions の Release のページで、`release` への実行を承認する。
4. できた下書きのリリースに、パッケージと `latest.json` があることを確かめる。
5. 下書きを公開する。公開するまで、更新は届かない。
