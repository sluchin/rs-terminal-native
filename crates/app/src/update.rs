//! 新しいリリースを知らせて, アプリケーションが終わるときに入れ替えます.

use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, pos2, Align2, Color32, FontId, Id, Rect, Ui};
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::update::{self, Kind, Release, Run, Update, Version};

use crate::tabbar;

/// 知らせの帯の高さ.
const HEIGHT: f32 = tabbar::HEIGHT;
/// 背景の色.
const BACKGROUND: Color32 = Color32::from_rgb(42, 63, 90);

/// 終わるときに入れ替える更新.
#[derive(Clone, Default)]
pub struct PendingUpdate(Arc<Mutex<Option<Update>>>);

impl PendingUpdate {
    /// 待っている更新があれば, 入れ替えます. 失敗しても, ログに残すだけにします.
    ///
    /// # Arguments
    ///
    /// * `program` - 動いている実行ファイル. 無くなっていれば, ほかのウィンドウが入れ替えた後なので, 何もしない.
    /// * `run` - 外のプログラムを動かす関数.
    pub fn install(&self, program: Option<PathBuf>, run: Run<'_>) {
        let Some(update) = lock(&self.0).take() else {
            return;
        };
        if program.is_some_and(|program| !program.exists()) {
            log::info!("the update is already installed");
            return;
        }
        match update.install(run) {
            Ok(()) => log::info!("installed the update"),
            Err(error) => log::error!("could not install the update: {error}"),
        }
    }
}

/// 更新の調べ方.
pub struct Source {
    /// `latest.json` の場所.
    pub manifest: String,
    /// 署名の公開鍵. 空なら, 入れ替えずに, リリースのページだけを案内する.
    pub key: String,
    /// 動いている版.
    pub current: Option<Version>,
    /// アプリの入れ方を調べる関数. 外のプログラムを動かすので, 新しい版があるときだけ呼ぶ.
    pub kind: fn() -> Option<Kind>,
    /// 閉じた知らせの版を覚えるファイル.
    pub dismissed: Option<PathBuf>,
    /// 調べ直す間隔.
    pub interval: Duration,
}

/// ダウンロードの状態.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Idle,
    Downloading,
    Ready,
    Failed,
}

#[derive(Default)]
struct State {
    enabled: bool,
    release: Option<Release>,
    kind: Option<Kind>,
    phase: Phase,
    /// 知らせを閉じた版.
    closed: Option<Version>,
    /// 「更新を確認」で調べて, 新しい版が無かったか (一時的に知らせる).
    up_to_date: bool,
    /// 「更新を確認」で見つけたか (止めていても, `enable(false)` まで知らせる).
    forced: bool,
}

struct Shared {
    source: Source,
    context: egui::Context,
    pending: PendingUpdate,
    state: Mutex<State>,
}

/// 更新の知らせ.
pub struct Updates {
    shared: Arc<Shared>,
    /// 調べ直しを頼む口. 無くなると, 調べるスレッドが終わる.
    wake: Sender<()>,
}

/// 途中で止まったスレッドがあっても, 中身を使う.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// 新しいリリースを調べる. 通信できないときは, 知らせない (出している知らせは残す).
    fn check(&self) {
        if !lock(&self.state).enabled {
            return;
        }
        self.check_now(false);
    }

    /// 新しいリリースを調べる.
    ///
    /// # Arguments
    ///
    /// * `force` - 止めていても調べ, 閉じた版も知らせ直すか (「≡」のメニューの「更新を確認」).
    ///   新しい版が無ければ, 一時的にそれを知らせる.
    fn check_now(&self, force: bool) {
        let release = match update::latest(&self.source.manifest) {
            Ok(release) => release,
            Err(error) => return log::debug!("could not check for updates: {error}"),
        };
        if self.source.current.is_none_or(|v| release.version <= v) {
            if force {
                lock(&self.state).up_to_date = true;
                self.context.request_repaint();
            }
            return;
        }
        let known = lock(&self.state).release.as_ref() == Some(&release);
        if known && !force {
            return;
        }
        // `force` のときは, 閉じた版の記録を見ずに, 必ず知らせる
        let dismissed = (!force)
            .then_some(self.source.dismissed.as_ref())
            .flatten()
            .and_then(|path| std::fs::read_to_string(path).ok());
        let kind = (self.source.kind)().filter(|kind| {
            !self.source.key.is_empty() && release.packages.contains_key(kind.name())
        });
        let mut state = lock(&self.state);
        state.up_to_date = false;
        if force {
            state.forced = true;
        }
        state.closed = (dismissed.and_then(|text| Version::parse(text.trim()))
            == Some(release.version))
        .then_some(release.version);
        if !known {
            // もっと新しい版が出たら, ダウンロードは始めからになる
            state.phase = Phase::Idle;
        }
        state.kind = kind;
        state.release = Some(release);
        drop(state);
        self.context.request_repaint();
    }

    fn download(&self, release: &Release, kind: Kind) {
        let result = Update::download(release, kind, &self.source.key);
        let mut state = lock(&self.state);
        let phase = match result {
            Ok(update) => {
                *lock(&self.pending.0) = Some(update);
                Phase::Ready
            }
            Err(error) => {
                log::error!("could not download the update: {error}");
                Phase::Failed
            }
        };
        // ダウンロード中に, もっと新しい版が見つかったら, その版の状態は変えない
        if state.release.as_ref() == Some(release) {
            state.phase = phase;
        }
        drop(state);
        self.context.request_repaint();
    }
}

impl Updates {
    /// 更新を調べるスレッドを始めます. [`Updates::enable`] を呼ぶまでは, 調べません.
    ///
    /// # Arguments
    ///
    /// * `context` - 画面. 新しい版が見つかると, 描き直しを頼む.
    /// * `source` - 更新の調べ方.
    /// * `pending` - ダウンロードした更新を置く所.
    pub fn new(context: egui::Context, source: Source, pending: PendingUpdate) -> Self {
        let (wake, woken) = channel();
        let shared = Arc::new(Shared {
            source,
            context,
            pending,
            state: Mutex::default(),
        });
        let checker = shared.clone();
        thread::spawn(move || {
            while woken.recv_timeout(checker.source.interval) != Err(RecvTimeoutError::Disconnected)
            {
                checker.check();
            }
        });
        Self { shared, wake }
    }

    /// 更新を調べて知らせるかを決めます. 調べるようにしたときは, すぐに調べます.
    /// 止めたときは, 「更新を確認」で見つけた知らせも隠します.
    pub fn enable(&self, enabled: bool) {
        let mut state = lock(&self.shared.state);
        let before = std::mem::replace(&mut state.enabled, enabled);
        if !enabled {
            state.forced = false;
        }
        drop(state);
        if enabled && !before {
            // 調べるスレッドは, `self` があるあいだ動いている
            let _ = self.wake.send(());
        }
    }

    /// 今すぐ, 止めていても, 閉じた版も含めて調べ直します (「≡」のメニューの「更新を確認」).
    pub fn check_now(&self) {
        let shared = self.shared.clone();
        thread::spawn(move || shared.check_now(true));
    }

    /// 出す知らせ. 無ければ [`None`].
    ///
    /// 止めていても, 「更新を確認」で見つけた知らせは, 次に止めるまで出す.
    fn notice(&self) -> Option<(Release, Option<Kind>, Phase)> {
        let state = lock(&self.shared.state);
        let release = state.release.as_ref()?;
        let shown = (state.enabled || state.forced) && state.closed != Some(release.version);
        shown.then(|| (release.clone(), state.kind.clone(), state.phase))
    }

    /// 「更新を確認」で調べて, 新しい版が無かったか (一時的に知らせる).
    fn up_to_date(&self) -> bool {
        lock(&self.shared.state).up_to_date
    }

    /// 知らせの帯の高さ. 知らせが無ければ 0.
    pub fn height(&self) -> f32 {
        if self.notice().is_some() || self.up_to_date() {
            HEIGHT
        } else {
            0.0
        }
    }

    /// 知らせの帯を描いて, ボタンの操作を受けます.
    pub fn show(&self, ui: &mut Ui, rect: Rect, language: Language) {
        let Some((release, kind, phase)) = self.notice() else {
            if self.up_to_date() {
                self.show_up_to_date(ui, rect, language);
            }
            return;
        };
        let version = release.version;
        ui.painter().rect_filled(rect, 0.0, BACKGROUND);
        let text = match phase {
            Phase::Ready => language.pick(
                format!("新しい版 v{version} は、終了するときに入れ替えます"),
                format!("Version v{version} will be installed when you quit"),
            ),
            Phase::Failed => language.pick(
                format!("新しい版 v{version} をダウンロードできませんでした"),
                format!("Could not download version v{version}"),
            ),
            _ => language.pick(
                format!("新しい版 v{version} があります"),
                format!("Version v{version} is available"),
            ),
        };
        ui.painter().text(
            pos2(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(13.0),
            Color32::WHITE,
        );

        // 右から並べる
        let mut right = rect.right();
        if button(ui, rect, &mut right, language.pick("閉じる", "Close")) {
            self.close(version, phase);
        }
        let page = language.pick("リリースページを開く", "Open the release page");
        if button(ui, rect, &mut right, page) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(release.page()));
        }
        let Some(kind) = kind.filter(|_| phase != Phase::Ready) else {
            return;
        };
        if phase == Phase::Downloading {
            let text = language.pick("ダウンロード中...", "Downloading...");
            button(ui, rect, &mut right, text);
        } else if button(ui, rect, &mut right, language.pick("更新する", "Update")) {
            lock(&self.shared.state).phase = Phase::Downloading;
            let shared = self.shared.clone();
            thread::spawn(move || shared.download(&release, kind));
        }
    }

    /// 「更新を確認」で調べて, 新しい版が無かったときの, 一時的な知らせを描きます.
    fn show_up_to_date(&self, ui: &mut Ui, rect: Rect, language: Language) {
        ui.painter().rect_filled(rect, 0.0, BACKGROUND);
        ui.painter().text(
            pos2(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            language.pick("新しい版はありません", "No updates found"),
            FontId::proportional(13.0),
            Color32::WHITE,
        );
        let mut right = rect.right();
        if button(ui, rect, &mut right, language.pick("閉じる", "Close")) {
            lock(&self.shared.state).up_to_date = false;
            self.shared.context.request_repaint();
        }
    }

    /// 知らせを閉じる. ダウンロードを始めた後は, 入れ替えに失敗したときのために, 次の起動でまた知らせる.
    fn close(&self, version: Version, phase: Phase) {
        lock(&self.shared.state).closed = Some(version);
        self.shared.context.request_repaint();
        if matches!(phase, Phase::Downloading | Phase::Ready) {
            return;
        }
        if let Some(path) = &self.shared.source.dismissed {
            let saved = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(path, version.to_string()));
            if let Err(error) = saved {
                log::warn!("could not save the dismissed version: {error}");
            }
        }
    }
}

/// 帯の右から, 文字の幅のボタンを置く. 押されたら `true`.
fn button(ui: &mut Ui, band: Rect, right: &mut f32, text: &str) -> bool {
    let font = FontId::proportional(16.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let left = *right - galley.size().x - 20.0;
    let rect = Rect::from_min_max(pos2(left, band.top()), pos2(*right, band.bottom()));
    *right = left;
    tabbar::button(ui, rect, Id::unique(("update", text)), text).clicked()
}
