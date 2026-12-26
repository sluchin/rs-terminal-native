//! 起動の各段階の時刻を, ファイルに記録します (起動が遅いときの調査用).
//!
//! 途中で止まっても, どこまで進んだかが分かるように, 段階ごとに 1 行を追記する.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

/// 記録がこの大きさを超えたら, 次の起動で作り直す (バイト).
const LIMIT: u64 = 64 * 1024;

/// 記録するファイルの場所. 状態のディレクトリが無い OS では, ローカルのデータのディレクトリに置く.
pub fn default_path() -> Option<PathBuf> {
    let directory = dirs::state_dir().or_else(dirs::data_local_dir)?;
    Some(directory.join("rs-terminal-native").join("startup.log"))
}

/// 起動の記録.
#[derive(Debug)]
pub struct StartupLog {
    path: Option<PathBuf>,
    start: Instant,
    stages: Vec<&'static str>,
}

impl StartupLog {
    /// 記録を始めます. 書けないときは, 何も記録しません.
    ///
    /// # Arguments
    ///
    /// * `path` - 記録するファイル. [`None`] なら, 記録しない.
    pub fn new(path: Option<PathBuf>) -> Self {
        if let Some(path) = &path {
            if let Some(directory) = path.parent() {
                let _ = fs::create_dir_all(directory);
            }
            if fs::metadata(path).is_ok_and(|file| file.len() > LIMIT) {
                let _ = fs::remove_file(path);
            }
        }
        Self {
            path,
            start: Instant::now(),
            stages: Vec::new(),
        }
    }

    /// 段階を記録済みかどうか.
    pub fn has(&self, stage: &str) -> bool {
        self.stages.contains(&stage)
    }

    /// 段階に着いた時刻と, 記録を始めてからの秒数を書きます. 同じ段階は, 最初の 1 回だけ書きます.
    pub fn mark(&mut self, stage: &'static str) {
        if self.has(stage) {
            return;
        }
        self.stages.push(stage);
        let Some(path) = &self.path else {
            return;
        };
        let line = format!(
            "{} pid={} +{:.3}s {stage}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            std::process::id(),
            self.start.elapsed().as_secs_f64(),
        );
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    /// 画面を描くたびに呼びます. 1 回目と 2 回目を記録します (2 回目は, 1 回目の表示の後).
    pub fn frame(&mut self) {
        let stage = if self.has("first-frame") {
            "second-frame"
        } else {
            "first-frame"
        };
        self.mark(stage);
    }
}
