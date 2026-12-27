//! シェルを起動して, その出力を端末の状態に反映します.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rs_pty::error::PtyError;
use rs_pty::pty::{default_shell, PtySession, PtyWriter};
use rs_pty::shell::Shell;

use crate::session_log::SessionLog;
use crate::terminal::{Size, Terminal};

/// ロックを取ります (別のスレッドが panic していても, 使い続ける).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 起動するシェルの既定値.
pub fn login_shell() -> Shell {
    Shell {
        program: default_shell(),
        args: Vec::new(),
        env: Vec::new(),
    }
}

/// macOS 向けに, シェルの起動の仕方を直します.
///
/// Finder から起動したアプリは, ターミナルで決まる環境変数を持たないので, ログインシェルにして
/// `PATH` を設定させ, ロケールが無ければ文字コードを UTF-8 にします.
///
/// # Arguments
///
/// * `has_locale` - 文字コードを決める環境変数 (`LC_ALL`, `LC_CTYPE`, `LANG`) があるかどうか.
pub fn macos_shell(mut shell: Shell, has_locale: bool) -> Shell {
    shell.args.push("-l".to_string());
    if !has_locale {
        shell
            .env
            .push(("LC_CTYPE".to_string(), "UTF-8".to_string()));
    }
    shell
}

/// 記録中なら, 出力を書きます. 書けなかったときは, 記録をやめて, 理由を残します.
fn record(log: &Mutex<Option<SessionLog>>, failure: &Mutex<Option<String>>, text: &str) {
    let mut slot = lock(log);
    let failed = slot.as_mut().and_then(|log| log.write_output(text).err());
    if let Some(error) = failed {
        *slot = None;
        log::warn!("ログを書けないので, 記録をやめます: {error}");
        *lock(failure) = Some(error.to_string());
    }
}

/// たまった入力を, 順にプログラムへ書く. 読まないプログラムへの書き込みは戻らないので, 別のスレッドで呼ぶ.
fn write_queued(writer: PtyWriter, queue: Receiver<String>) {
    for data in queue {
        // 書けないのは, プログラムが終了するときだけ
        let _ = writer
            .write(&data)
            .inspect_err(|error| log::warn!("{error}"));
    }
}

/// 出力を端末に反映して, 問い合わせに返事をする関数.
fn output_handler<F: Fn()>(
    terminal: Arc<Mutex<Terminal>>,
    input: Sender<String>,
    log: Arc<Mutex<Option<SessionLog>>>,
    failure: Arc<Mutex<Option<String>>>,
    changed: Arc<F>,
) -> impl Fn(String) {
    move |text| {
        record(&log, &failure, &text);
        let replies = lock(&terminal).advance(text.as_bytes());
        if !replies.is_empty() {
            // 送れないのは, プログラムが終了するときだけ
            let _ = input.send(replies);
        }
        changed();
    }
}

/// プログラムの終了を覚える関数.
fn exit_handler<F: Fn()>(exited: Arc<AtomicBool>, changed: Arc<F>) -> impl FnOnce() {
    move || {
        exited.store(true, Ordering::SeqCst);
        changed();
    }
}

/// 動いているシェルと, その画面.
pub struct Session {
    terminal: Arc<Mutex<Terminal>>,
    pty: PtySession,
    /// 書き込みを待つ入力の送り先.
    input: Sender<String>,
    log: Arc<Mutex<Option<SessionLog>>>,
    log_failure: Arc<Mutex<Option<String>>>,
    exited: Arc<AtomicBool>,
    size: Size,
}

impl Session {
    /// シェルを起動します.
    ///
    /// # Arguments
    ///
    /// * `shell` - 起動するプログラム.
    /// * `cwd` - 起動するディレクトリ. [`None`] なら, 引き継ぐ.
    /// * `size` - 端末の大きさ.
    /// * `changed` - 画面が変わったときに呼ぶ関数 (別のスレッドから呼ぶ).
    ///
    /// # Errors
    ///
    /// 疑似端末の作成か, プログラムの起動に失敗したとき.
    pub fn spawn<F>(
        shell: &Shell,
        cwd: Option<&Path>,
        size: Size,
        changed: F,
    ) -> Result<Self, PtyError>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let terminal = Arc::new(Mutex::new(Terminal::new(size)));
        // 起動してすぐの問い合わせへの返事も, 書き込みのスレッドが始まるまでためておく
        let (input, queue) = channel();
        let exited = Arc::new(AtomicBool::new(false));
        let changed = Arc::new(changed);

        let log: Arc<Mutex<Option<SessionLog>>> = Arc::default();
        let log_failure: Arc<Mutex<Option<String>>> = Arc::default();
        let on_output = output_handler(
            terminal.clone(),
            input.clone(),
            log.clone(),
            log_failure.clone(),
            changed.clone(),
        );
        let on_exit = exit_handler(exited.clone(), changed);
        let pty = PtySession::spawn(shell, cwd, size.rows, size.cols, on_output, on_exit)?;
        let writer = pty.writer();
        thread::spawn(move || write_queued(writer, queue));
        let session = Self {
            terminal,
            pty,
            input,
            log,
            log_failure,
            exited,
            size,
        };
        Ok(session)
    }

    /// 端末の状態. 持っているあいだは, 出力の反映が止まる.
    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        lock(&self.terminal)
    }

    /// 入力を, プログラムへ送ります. 書き終わるのを待ちません.
    pub fn write(&self, data: &str) {
        // 送れないのは, 書き込みのスレッドが無いときだけ (プログラムの終了と同じに扱う)
        let _ = self.input.send(data.to_string());
    }

    /// 端末の大きさを変えます. 同じ大きさなら, 何もしません.
    ///
    /// # Errors
    ///
    /// 疑似端末の大きさを変えられないとき.
    pub fn resize(&mut self, size: Size) -> Result<(), PtyError> {
        if size == self.size {
            return Ok(());
        }
        self.size = size;
        lock(&self.terminal).resize(size);
        self.pty.resize(size.rows, size.cols)
    }

    /// これから先の出力を記録します. 記録中なら, 置き換えます.
    pub fn start_log(&self, log: SessionLog) {
        *lock(&self.log) = Some(log);
    }

    /// 記録をやめます.
    pub fn stop_log(&self) {
        *lock(&self.log) = None;
    }

    /// 記録を書けずにやめていれば, その理由を返して, 忘れます.
    pub fn take_log_failure(&self) -> Option<String> {
        lock(&self.log_failure).take()
    }

    /// 期限を過ぎた同期更新を反映します.
    ///
    /// # Returns
    ///
    /// まだ期限の前なら, 残りの時間 (その後に, もう一度呼ぶ).
    pub fn flush_sync(&self) -> Option<Duration> {
        let (replies, remaining) = {
            let mut terminal = lock(&self.terminal);
            (terminal.flush_sync(), terminal.sync_remaining())
        };
        if !replies.is_empty() {
            self.write(&replies);
        }
        remaining
    }

    /// 出力を記録中かどうか.
    pub fn logging(&self) -> bool {
        lock(&self.log).is_some()
    }

    /// プログラムが終了したかどうか.
    pub fn exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.pty.kill();
    }
}
