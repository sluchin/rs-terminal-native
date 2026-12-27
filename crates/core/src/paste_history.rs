//! クリップボードの履歴の保存. 項目と形式は rs-terminal の `paste_history.json` と同じ.

use std::collections::HashSet;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use siphasher::sip::SipHasher24;

/// 残す件数.
pub const MAX_ENTRIES: usize = 50;
/// 履歴に残す文字列の, 最大の文字数. これより長い文字列は残さない.
pub const MAX_LENGTH: usize = 100_000;
/// 自動では取り込まない文字列を, 覚える件数.
const MAX_EXCLUDED: usize = 200;

/// ハッシュの鍵.
type Key = [u8; 16];

/// 新しい順の履歴.
///
/// ハッシュには端末ごとの乱数の鍵を使う. 鍵を設定ディレクトリと別の場所に置くと, 設定ディレクトリだけが
/// 持ち出されても, 消した内容を総当たりで調べられない.
#[derive(Debug)]
pub struct PasteHistory {
    path: Option<PathBuf>,
    /// ファイルに保存しないときの履歴.
    memory: Vec<String>,
    /// ファイルが無いときの, 記録を止めているかどうか.
    paused: bool,
    /// 自動では取り込まない文字列の, ハッシュ (新しい順).
    excluded: Vec<u64>,
    /// 前に見たクリップボードの内容の, ハッシュ.
    seen: Option<u64>,
    /// ハッシュの鍵の保存先.
    key_file: Option<PathBuf>,
    /// 保存しないときの, ハッシュの鍵.
    memory_key: Key,
}

impl Default for PasteHistory {
    fn default() -> Self {
        Self::new(None)
    }
}

impl PasteHistory {
    /// 履歴を作ります.
    ///
    /// # Arguments
    ///
    /// * `path` - 保存するファイル. [`None`] なら, 保存しない.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            key_file: path.as_deref().map(|path| path.with_extension("key")),
            memory_key: random_key(),
            path,
            memory: Vec::new(),
            paused: false,
            excluded: Vec::new(),
            seen: None,
        }
    }

    /// ハッシュの鍵の保存先を, 履歴の隣から変えます.
    pub fn with_key_file(mut self, file: PathBuf) -> Self {
        self.key_file = Some(file);
        self
    }

    /// 新しい順の一覧. 保存するときは, ほかのウィンドウが書いた内容も含むように, 毎回読みます.
    pub fn list(&self, save: bool) -> Vec<String> {
        match &self.path {
            Some(path) if save => read(path),
            _ => self.memory.clone(),
        }
    }

    /// クリップボードを記録するかどうか.
    pub fn recording(&self) -> bool {
        match &self.path {
            Some(path) => !marker(path).exists(),
            None => !self.paused,
        }
    }

    /// クリップボードを記録するかどうかを変えます. 次の起動でも, 同じです.
    ///
    /// # Errors
    ///
    /// 目印のファイルを, 作れないか消せないとき.
    pub fn set_recording(&mut self, recording: bool) -> Result<(), String> {
        self.paused = !recording;
        match &self.path {
            Some(path) if recording => delete(&marker(path)),
            Some(path) => write(&marker(path), b""),
            None => Ok(()),
        }
    }

    /// 文字列を先頭に足します. 同じ文字列は 1 つにします. 空白だけの文字列と, 長すぎる文字列は足しません.
    ///
    /// # Errors
    ///
    /// ファイルを書けないとき.
    pub fn add(&mut self, text: &str, save: bool) -> Result<(), String> {
        if text.trim().is_empty() || text.chars().count() > MAX_LENGTH {
            return Ok(());
        }
        let mut entries = self.list(save);
        entries.retain(|entry| entry != text);
        entries.insert(0, text.to_string());
        entries.truncate(MAX_ENTRIES);
        self.store(entries, save)
    }

    /// 指定の文字列を消します.
    ///
    /// # Errors
    ///
    /// ファイルを書けないとき.
    pub fn remove(&mut self, texts: &[String], save: bool) -> Result<(), String> {
        let mut entries = self.list(save);
        entries.retain(|entry| !texts.contains(entry));
        self.store(entries, save)
    }

    /// 文字列を, 自動では取り込まないようにします. 保存するときは, ほかのウィンドウと
    /// 次の起動にも伝わるように, ハッシュをファイルに書きます (文字列そのものは書かない).
    ///
    /// # Errors
    ///
    /// ファイルを書けないとき.
    pub fn exclude(&mut self, texts: &[String], save: bool) -> Result<(), String> {
        let key = self.key(save);
        let mut hashes: Vec<u64> = texts.iter().map(|text| hash(key, text)).collect();
        let mut seen: HashSet<u64> = hashes.iter().copied().collect();
        hashes.extend(
            self.exclusions(save)
                .into_iter()
                .filter(|h| seen.insert(*h)),
        );
        hashes.truncate(MAX_EXCLUDED);
        self.store_exclusions(hashes, save)
    }

    /// 文字列を, また取り込めるようにします (利用者がコピーや追加をしたとき).
    ///
    /// # Errors
    ///
    /// ファイルを書けないとき.
    pub fn include(&mut self, text: &str, save: bool) -> Result<(), String> {
        let target = hash(self.key(save), text);
        let mut hashes = self.exclusions(save);
        let count = hashes.len();
        hashes.retain(|h| *h != target);
        if hashes.len() == count {
            return Ok(());
        }
        self.store_exclusions(hashes, save)
    }

    /// 自動では取り込まない文字列かどうか.
    pub fn excluded(&self, text: &str, save: bool) -> bool {
        let target = hash(self.key(save), text);
        self.exclusions(save).contains(&target)
    }

    /// クリップボードの内容を覚えて, 前に覚えた内容から変わったかどうかを返します.
    /// 保存するときは, ほかのウィンドウと次の起動にも伝わるように, ハッシュをファイルに書きます.
    pub fn see(&mut self, text: &str, save: bool) -> bool {
        let new = hash(self.key(save), text);
        let file = match &self.path {
            Some(path) if save => Some(seen_file(path)),
            _ => None,
        };
        let old = match &file {
            Some(file) => std::fs::read_to_string(file)
                .ok()
                .and_then(|text| text.parse().ok()),
            None => self.seen,
        };
        if old == Some(new) {
            return false;
        }
        self.seen = Some(new);
        if let Some(file) = file {
            // 書けないときは, 次も取り込むだけ
            if let Err(error) = write(&file, new.to_string().as_bytes()) {
                log::warn!("Failed to remember the clipboard: {error}");
            }
        }
        true
    }

    /// 保存しない設定になったら, 残っているファイルを消します.
    ///
    /// # Errors
    ///
    /// ファイルを消せないとき.
    pub fn discard_files(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        delete(path)?;
        delete(&backup(path))?;
        delete(&exclusion_file(path))?;
        delete(&seen_file(path))?;
        self.key_file.as_deref().map_or(Ok(()), delete)
    }

    /// ハッシュの鍵. 保存するときは, ファイルから読み, 無ければ作る.
    fn key(&self, save: bool) -> Key {
        match (&self.path, &self.key_file) {
            (Some(path), Some(file)) if save => load_key(path, file).unwrap_or_else(|error| {
                log::warn!("Failed to keep the key of the clipboard history: {error}");
                self.memory_key
            }),
            _ => self.memory_key,
        }
    }

    fn exclusions(&self, save: bool) -> Vec<u64> {
        match &self.path {
            Some(path) if save => std::fs::read_to_string(exclusion_file(path))
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default(),
            _ => self.excluded.clone(),
        }
    }

    fn store_exclusions(&mut self, hashes: Vec<u64>, save: bool) -> Result<(), String> {
        match &self.path {
            Some(path) if save => {
                let json = serde_json::to_string(&hashes).map_err(|e| e.to_string())?;
                write(&exclusion_file(path), json.as_bytes())
            }
            _ => {
                self.excluded = hashes;
                Ok(())
            }
        }
    }

    /// 全て消します. ファイルも消します.
    ///
    /// # Errors
    ///
    /// ファイルを消せないとき.
    pub fn clear(&mut self) -> Result<(), String> {
        self.memory.clear();
        let Some(path) = &self.path else {
            return Ok(());
        };
        delete(&backup(path))?;
        delete(path)
    }

    /// 保存しない設定なら, 残っているファイルは消す.
    fn store(&mut self, entries: Vec<String>, save: bool) -> Result<(), String> {
        match &self.path {
            Some(path) if save => {
                keep_malformed(path)?;
                let json = serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?;
                write(path, json.as_bytes())
            }
            path => {
                self.memory = entries;
                path.as_deref().map_or(Ok(()), delete)
            }
        }
    }
}

/// 記録を止めている目印のファイル.
fn marker(path: &Path) -> PathBuf {
    path.with_extension("off")
}

/// 鍵を使った, 文字列のハッシュ (SipHash). 版が違う実行ファイルでも, 同じ値になる.
fn hash(key: Key, text: &str) -> u64 {
    SipHasher24::new_with_key(&key).hash(text.as_bytes())
}

/// 乱数の鍵を作ります.
fn random_key() -> Key {
    let mut key = Key::default();
    // OS の乱数を使えないときは, 0 の鍵になる
    let _ = getrandom::fill(&mut key);
    key
}

/// 鍵を読みます. 無ければ作り, 前の鍵で作ったハッシュのファイルを消します.
fn load_key(path: &Path, file: &Path) -> Result<Key, String> {
    if let Some(key) = std::fs::read(file)
        .ok()
        .and_then(|bytes| Key::try_from(bytes).ok())
    {
        return Ok(key);
    }
    let key = random_key();
    write(file, &key)?;
    delete(&exclusion_file(path))?;
    delete(&seen_file(path))?;
    Ok(key)
}

/// 自動では取り込まない文字列のハッシュのファイル.
fn exclusion_file(path: &Path) -> PathBuf {
    path.with_extension("excluded")
}

/// 前に見たクリップボードの内容のハッシュのファイル.
fn seen_file(path: &Path) -> PathBuf {
    path.with_extension("seen")
}

/// 書式が壊れた履歴を残すファイル.
fn backup(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

/// 書式が壊れたファイルは, 上書きする前に, 名前を変えて残す.
fn keep_malformed(path: &Path) -> Result<(), String> {
    // UTF-8 でない形に壊れていても残すので, バイト列で読む
    let malformed = std::fs::read(path)
        .is_ok_and(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).is_err());
    if malformed {
        std::fs::rename(path, backup(path)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// ファイルを読む. 無いか, 読めなければ, 空.
fn read(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| {
        if error.kind() != ErrorKind::NotFound {
            log::warn!("Failed to read the clipboard history: {error}");
        }
        "[]".to_string()
    });
    serde_json::from_str(&text)
        .inspect_err(|error| log::warn!("The clipboard history is malformed: {error}"))
        .unwrap_or_default()
}

/// 利用者だけが読めるファイルに書く. 途中で失敗しても, 元の内容を残す.
fn write(path: &Path, contents: &[u8]) -> Result<(), String> {
    let run = || -> std::io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&temporary)?.write_all(contents)?;
        std::fs::rename(&temporary, path)
    };
    run().map_err(|error| error.to_string())
}

/// ファイルを消す. 無ければ, 何もしない.
fn delete(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}
