//! 貼り付けの履歴の保存. 項目と形式は rs-terminal の `paste_history.json` と同じ.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// 残す件数.
pub const MAX_ENTRIES: usize = 50;
/// 履歴に残す文字列の, 最大の文字数. これより長い文字列は残さない.
pub const MAX_LENGTH: usize = 100_000;

/// 新しい順の履歴.
#[derive(Debug, Default)]
pub struct PasteHistory {
    path: Option<PathBuf>,
    /// ファイルに保存しないときの履歴.
    memory: Vec<String>,
    /// ファイルが無いときの, 記録を止めているかどうか.
    paused: bool,
}

impl PasteHistory {
    /// 履歴を作ります.
    ///
    /// # Arguments
    ///
    /// * `path` - 保存するファイル. [`None`] なら, 保存しない.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            memory: Vec::new(),
            paused: false,
        }
    }

    /// 新しい順の一覧. 保存するときは, ほかのウィンドウが書いた内容も含むように, 毎回読みます.
    pub fn list(&self, save: bool) -> Vec<String> {
        match &self.path {
            Some(path) if save => read(path),
            _ => self.memory.clone(),
        }
    }

    /// 貼り付けを記録するかどうか.
    pub fn recording(&self) -> bool {
        match &self.path {
            Some(path) => !marker(path).exists(),
            None => !self.paused,
        }
    }

    /// 貼り付けを記録するかどうかを変えます. 次の起動でも, 同じです.
    ///
    /// # Errors
    ///
    /// 目印のファイルを, 作れないか消せないとき.
    pub fn set_recording(&mut self, recording: bool) -> Result<(), String> {
        self.paused = !recording;
        match &self.path {
            Some(path) if recording => delete(&marker(path)),
            Some(path) => write(&marker(path), &[]),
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

    /// 全て消します. ファイルも消します.
    ///
    /// # Errors
    ///
    /// ファイルを消せないとき.
    pub fn clear(&mut self) -> Result<(), String> {
        self.memory.clear();
        self.path.as_deref().map_or(Ok(()), delete)
    }

    /// 保存しない設定なら, 残っているファイルは消す.
    fn store(&mut self, entries: Vec<String>, save: bool) -> Result<(), String> {
        match &self.path {
            Some(path) if save => write(path, &entries),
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

/// ファイルを読む. 無いか, 読めなければ, 空.
fn read(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| {
        if error.kind() != ErrorKind::NotFound {
            log::warn!("Failed to read the paste history: {error}");
        }
        "[]".to_string()
    });
    serde_json::from_str(&text)
        .inspect_err(|error| log::warn!("The paste history is malformed: {error}"))
        .unwrap_or_default()
}

/// 利用者だけが読めるファイルに書く. 途中で失敗しても, 元の内容を残す.
fn write(path: &Path, entries: &[String]) -> Result<(), String> {
    let run = || -> std::io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let temporary = path.with_extension("json.tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let json = serde_json::to_string_pretty(entries)?;
        options.open(&temporary)?.write_all(json.as_bytes())?;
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
