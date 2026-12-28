#!/bin/bash
# Linux のパッケージに署名して, 自動更新が読む latest.json を作る.
#
# 使い方: scripts/latest-json.sh <パッケージのディレクトリ> <版> <ダウンロードの場所>
# 環境変数: TAURI_SIGNING_PRIVATE_KEY (秘密鍵の中身), TAURI_SIGNING_PRIVATE_KEY_PASSWORD
#           PUBLIC_KEY (公開鍵のファイル. 既定は crates/app/updater.pub)
set -euo pipefail

directory=$1
version=$2
url=$3
public_key=${PUBLIC_KEY:-$(dirname "$0")/../crates/app/updater.pub}

# minisign の 2 行目の, 鍵の番号 (方式の 2 バイトの後の 8 バイト)
key_id() {
  sed -n 2p | base64 -d | od -An -tx1 -j2 -N8
}

expected=$(key_id < "$public_key")
packages='{}'
for kind in deb rpm AppImage; do
  files=("$directory"/*."$kind")
  if [ ${#files[@]} -ne 1 ] || [ ! -f "${files[0]}" ]; then
    echo "expected one $kind file in $directory" >&2
    exit 1
  fi
  file=${files[0]}
  npx --yes @tauri-apps/cli@2.13.1 signer sign --app-version "$version" "$file" > /dev/null
  signature=$(base64 -d "$file.sig")
  rm "$file.sig"
  # 組み込んだ公開鍵と合わない署名では, 配ったアプリが更新を受け取れない
  if [ "$(key_id <<< "$signature")" != "$expected" ]; then
    echo "the private key does not match $public_key" >&2
    exit 1
  fi
  packages=$(jq --arg kind "${kind,,}" --arg url "$url/$(basename "$file")" --arg signature "$signature" \
    '.[$kind] = {url: $url, signature: $signature}' <<< "$packages")
done
jq -n --arg version "$version" --argjson packages "$packages" \
  '{version: $version, packages: $packages}' > "$directory/latest.json"
