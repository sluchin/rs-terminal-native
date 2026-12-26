//! シェルを起動して, その出力を端末の状態に反映します.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rs_pty::error::PtyError;
use rs_pty::pty::{default_shell, PtySession};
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

/// 記録中なら, 出力を書きます. 書けなかったときは, 記録をやめます.
fn record(log: &Mutex<Option<SessionLog>>, text: &str) {
    let mut slot = lock(log);
    let failed = slot.as_mut().and_then(|log| log.write_output(text).err());
    if let Some(error) = failed {
        *slot = None;
        log::warn!("ログを書けないので, 記録をやめます: {error}");
    }
}

/// 出力を端末に反映して, 問い合わせに返事をする関数.
fn output_handler<F: Fn()>(
    terminal: Arc<Mutex<Terminal>>,
    pty: Arc<Mutex<Option<PtySession>>>,
    log: Arc<Mutex<Option<SessionLog>>>,
    changed: Arc<F>,
) -> impl Fn(String) {
    move |text| {
        record(&log, &text);
        let replies = lock(&terminal).advance(text.as_bytes());
        if !replies.is_empty() {
            if let Some(pty) = lock(&pty).as_mut() {
                // 返事を書けないのは, プログラムが終了するときだけ
                let _ = pty.write(&replies);
            }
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
    pty: Arc<Mutex<Option<PtySession>>>,
    log: Arc<Mutex<Option<SessionLog>>>,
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
        let pty: Arc<Mutex<Option<PtySession>>> = Arc::default();
        let exited = Arc::new(AtomicBool::new(false));
        let changed = Arc::new(changed);

        let log: Arc<Mutex<Option<SessionLog>>> = Arc::default();
        let on_output = output_handler(terminal.clone(), pty.clone(), log.clone(), changed.clone());
        let on_exit = exit_handler(exited.clone(), changed);
        // 起動してすぐの問い合わせにも返事ができるように, 登録するまでロックを持つ
        let mut slot = lock(&pty);
        *slot = Some(PtySession::spawn(
            shell, cwd, size.rows, size.cols, on_output, on_exit,
        )?);
        drop(slot);
        let session = Self {
            terminal,
            pty,
            log,
            exited,
            size,
        };
        Ok(session)
    }

    /// 端末の状態. 持っているあいだは, 出力の反映が止まる.
    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        lock(&self.terminal)
    }

    /// 入力を, プログラムへ送ります.
    ///
    /// # Errors
    ///
    /// 書き込みに失敗したとき.
    pub fn write(&self, data: &str) -> Result<(), PtyError> {
        // 疑似端末は, 起動に成功した後は, 常にある
        lock(&self.pty)
            .as_mut()
            .map_or(Ok(()), |pty| pty.write(data))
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
        lock(&self.pty)
            .as_ref()
            .map_or(Ok(()), |pty| pty.resize(size.rows, size.cols))
    }

    /// これから先の出力を記録します. 記録中なら, 置き換えます.
    pub fn start_log(&self, log: SessionLog) {
        *lock(&self.log) = Some(log);
    }

    /// 記録をやめます.
    pub fn stop_log(&self) {
        *lock(&self.log) = None;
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
        if let Some(pty) = lock(&self.pty).as_mut() {
            pty.kill();
        }
    }
}
