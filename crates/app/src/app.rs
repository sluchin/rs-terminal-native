//! アプリケーションの画面. 1 回の描画で, 入力を送り, 端末の内容を描く.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use eframe::egui::{self, Color32, CursorIcon, Event, Id, Pos2, Rect, Sense, StrokeKind};
use rs_pty::error::PtyError;
use rs_pty::shell::{choices, MingwShell, Shell, ShellChoice};
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::config::{self, Config};
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::{Command, Direction, Layout, DEFAULT_RATIO};
use rs_terminal_native_core::paste;
use rs_terminal_native_core::paste_history::PasteHistory;
use rs_terminal_native_core::session::Session;
use rs_terminal_native_core::session_log::{self, SessionLog};
use rs_terminal_native_core::startup::StartupLog;
use rs_terminal_native_core::terminal::{Scroll, Size};

use crate::about;
use crate::elevate::{self, Elevated, RunAsAdmin};
use crate::fonts;
use crate::history::{self, HistoryWindow, Request, Target};
use crate::input::Input;
use crate::keymap::{Action as KeyAction, Keymap};
use crate::mouse::{Action, Grid, Mouse, AUTO_SCROLL_INTERVAL};
use crate::notice;
use crate::panes::{self, Divider};
use crate::searchbar::{self, SearchBar};
use crate::tabbar::{self, ShellMenu, Shortcuts, TabAction, TabBar, TabItem};
use crate::update::Updates;
use crate::view;
use crate::window_frame;

/// 画面の大きさが決まるまでの, 端末の大きさ.
const INITIAL_SIZE: Size = Size { cols: 80, rows: 24 };
/// シェルがタイトルを指定していないときの, ウィンドウのタイトル.
pub const TITLE: &str = "rs-terminal-native";
/// 境界の色.
const DIVIDER_COLOR: Color32 = Color32::from_gray(70);
/// クリップボードの内容が届くのを待つ秒数.
const CLIPBOARD_WAIT: f64 = 0.5;
/// 内容が届かないと決めるまでに, 元のウィンドウを描く回数. 読み取りの要求は,
/// ウィンドウを描いた後に処理されるので, 最小化している間は数えない.
const CLIPBOARD_FRAMES: u8 = 3;

/// 頼んだクリップボードの読み取り.
#[derive(Debug, Clone, Copy)]
struct Reading {
    target: Target,
    /// 待つのをやめる時刻.
    deadline: f64,
    /// 頼んでから, 元のウィンドウを描いた回数.
    frames: u8,
}
/// 分割したときに, 選んでいる画面を囲む色.
const ACTIVE_COLOR: Color32 = Color32::from_rgb(36, 114, 200);

/// 失敗をログに出します (端末の操作の失敗は, 続けて使えるので, 止めない).
pub fn report<E: std::fmt::Display>(result: Result<(), E>) {
    if let Err(error) = result {
        log::warn!("{error}");
    }
}

/// 出来事を, 画面に届けるかを決めます.
///
/// # Arguments
///
/// * `event` - 画面の出来事.
/// * `rect` - 画面の範囲.
/// * `active` - 選んでいる画面かどうか.
/// * `hovered` - マウスがこの画面の上にあるかどうか.
/// * `captured` - メニューや入力欄が, 操作を受けているかどうか.
fn routes(event: &Event, rect: Rect, active: bool, hovered: bool, captured: bool) -> bool {
    match event {
        Event::PointerButton {
            pos, pressed: true, ..
        }
        | Event::MiddleClickPaste { pos, .. } => !captured && rect.contains(*pos),
        // 画面の外へのドラッグと, 放す操作は, どの画面にも知らせる
        Event::PointerButton { .. } | Event::PointerMoved(_) => true,
        Event::MouseWheel { .. } => !captured && hovered,
        Event::Ime(_) | Event::Text(_) | Event::Key { .. } | Event::Paste(_) => !captured && active,
        _ => false,
    }
}

/// ログの保存先を選ぶ関数. 引数は, 最初に出すファイルの名前と, 最初に開くディレクトリ. やめたら [`None`].
pub type ChooseLog = fn(String, Option<PathBuf>) -> Option<PathBuf>;

/// 新しいウィンドウとして起動するときの引数.
pub const NEW_WINDOW: &str = "--new-window";
/// 最初のタブのシェルを渡す引数. この後に, シェルを置く.
pub const SHELL: &str = "--shell";

/// アプリケーションを動かす環境.
#[derive(Debug, Clone)]
pub struct Settings {
    /// 設定ファイルの場所. [`None`] なら, 既定の設定.
    pub path: Option<PathBuf>,
    /// 設定で指定しないときのシェル.
    pub shell: Shell,
    /// ホームディレクトリ.
    pub home: Option<PathBuf>,
    /// 使えるフォント. [`None`] なら, 標準のフォントを使う.
    pub fonts: Option<fn(&str) -> fontdb::Database>,
    /// ログの保存先を選ぶ関数. 画面を止めないように, 別のスレッドで呼ぶ.
    pub choose_log: ChooseLog,
    /// 新しいウィンドウで起動するプログラム (この実行ファイル). 分からなければ [`None`].
    pub program: Option<PathBuf>,
    /// 見つかった MinGW 系の `bash`. Windows 以外では [`None`] (シェルを選ぶ項目を出さない).
    pub mingw: Option<Vec<MingwShell>>,
    /// 見つかった PowerShell. シェルを選ぶ項目の, `cmd.exe` の次に出す.
    pub powershell: Vec<ShellChoice>,
    /// 最初のタブで使うシェル (管理者のウィンドウで選んだもの). 設定の引数は渡さない.
    pub first_shell: Option<String>,
    /// 管理者としてプログラムを起動する関数.
    pub run_as_admin: RunAsAdmin,
    /// 画面の言語.
    pub language: Language,
    /// 利用者のデータのディレクトリ. 履歴のハッシュの鍵を置く. 無ければ, 履歴の隣に置く.
    pub data: Option<PathBuf>,
}

/// 検索の入力欄の上の操作かどうか (端末には届けない).
fn covered(event: &Event, bar: Option<Rect>, pointer: Option<Pos2>) -> bool {
    let Some(bar) = bar else {
        return false;
    };
    match event {
        Event::PointerButton {
            pos, pressed: true, ..
        }
        | Event::MiddleClickPaste { pos, .. } => bar.contains(*pos),
        Event::MouseWheel { .. } => pointer.is_some_and(|pos| bar.contains(pos)),
        _ => false,
    }
}

/// 1 つの画面.
struct Pane {
    session: Session,
    input: Input,
    mouse: Mouse,
    search: SearchBar,
}

impl Pane {
    /// シェルを起動する.
    fn spawn(context: &egui::Context, shell: &Shell, cwd: Option<&Path>) -> Result<Self, PtyError> {
        let context = context.clone();
        let session = Session::spawn(shell, cwd, INITIAL_SIZE, move || {
            context.request_repaint();
        })?;
        Ok(Self {
            session,
            input: Input::default(),
            mouse: Mouse::default(),
            search: SearchBar::default(),
        })
    }

    /// 設定を反映する.
    fn configure(&mut self, scrollback: u32, keymap: &Rc<Keymap>, right_click_paste: bool) {
        self.session.terminal().set_scrollback(scrollback);
        self.input.keymap = keymap.clone();
        self.mouse.right_click_paste = right_click_paste;
    }

    /// マウスによる操作を行う. 選び終わったら, 選んだ文字列を返す.
    fn act(&mut self, context: &egui::Context, action: Action) -> Option<String> {
        match action {
            Action::Report(data) => {
                self.session.terminal().clear_selection();
                self.session.write(&data);
            }
            Action::Start(position, unit) => {
                self.session.terminal().start_selection(position, unit);
            }
            Action::Extend(position) => self.session.terminal().extend_selection(position),
            Action::Scroll(scroll) => self.session.terminal().scroll(scroll),
            Action::Paste => context.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Action::Open(url) => context.open_url(egui::OpenUrl::new_tab(url)),
            Action::Finish => {
                // X11 と Wayland では, 中クリックで貼り付けられるようになる
                let text = self.session.terminal().selected_text()?;
                context.output_mut(|output| {
                    output
                        .commands
                        .push(egui::OutputCommand::TextSelectionSettled(text.clone()));
                });
                return Some(text);
            }
        }
        None
    }
}

/// アプリケーション.
pub struct App {
    context: egui::Context,
    /// 読み込んだフォントの指定.
    loaded_fonts: Option<String>,
    /// 起動の記録. 記録しないときは [`None`].
    startup: Option<StartupLog>,
    settings: Settings,
    config: Config,
    theme: Theme,
    keymap: Rc<Keymap>,
    /// 設定ファイルを読めなかった理由.
    load_error: Option<String>,
    /// 解釈できなかった設定.
    config_errors: Vec<String>,
    /// 設定のシェルを起動できなかった理由.
    shell_error: Option<String>,
    /// 次に作る画面で使うシェル (メニューで選んだもの).
    chosen_shell: Option<String>,
    /// ログを始められなかった理由.
    log_error: Option<String>,
    /// 新しいウィンドウを開けなかった理由.
    window_error: Option<String>,
    /// ログの保存先を選んでいる画面の番号と, 選んだ結果を受け取る口.
    choosing: Option<(u64, Receiver<Option<PathBuf>>)>,
    /// 閉じた知らせ. 内容が変わったら, また表示する.
    dismissed: Vec<String>,
    layout: Layout,
    panes: HashMap<u64, Pane>,
    tabbar: TabBar,
    /// 「〜について」を出しているか.
    about: bool,
    title: String,
    x11: bool,
    /// クリップボードの履歴.
    history: PasteHistory,
    /// 出している履歴のウィンドウ.
    history_window: Option<HistoryWindow>,
    /// 待っているクリップボードの読み取り.
    reading: Option<Reading>,
    /// 履歴を保存できなかった理由.
    history_error: Option<String>,
    /// 新しいリリースの知らせ. 調べないときは [`None`].
    updates: Option<Updates>,
}

impl App {
    /// 既定の設定で, アプリケーションを作ります.
    ///
    /// # Arguments
    ///
    /// * `context` - 画面. シェルの出力があると, 描き直しを頼む.
    /// * `shell` - 起動するプログラム.
    /// * `x11` - X11 で動いているかどうか.
    ///
    /// # Errors
    ///
    /// シェルを起動できないとき.
    pub fn new(context: egui::Context, shell: &Shell, x11: bool) -> Result<Self, String> {
        let settings = Settings {
            path: None,
            shell: shell.clone(),
            home: None,
            fonts: None,
            choose_log: |_, _| None,
            program: None,
            mingw: None,
            powershell: Vec::new(),
            first_shell: None,
            run_as_admin: elevate::run_as_admin,
            language: Language::default(),
            data: None,
        };
        Self::with_settings(context, settings, x11)
    }

    /// OS の枠を使わないウィンドウにします (Wayland). ウィンドウのボタンは, タブの列に置きます.
    pub fn use_own_frame(&mut self) {
        self.tabbar.own_frame = true;
    }

    /// 設定ファイルを読み込んで, アプリケーションを作ります.
    ///
    /// # Errors
    ///
    /// シェルを起動できないとき.
    pub fn with_settings(
        context: egui::Context,
        settings: Settings,
        x11: bool,
    ) -> Result<Self, String> {
        let (config, load_error) = match config::load(settings.path.as_deref(), settings.language) {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(error)),
        };
        let mut app = Self {
            context,
            startup: None,
            loaded_fonts: None,
            settings,
            config: Config::default(),
            theme: Theme::default(),
            keymap: Rc::default(),
            load_error,
            config_errors: Vec::new(),
            shell_error: None,
            chosen_shell: None,
            log_error: None,
            window_error: None,
            choosing: None,
            dismissed: Vec::new(),
            layout: Layout::default(),
            panes: HashMap::new(),
            tabbar: TabBar::default(),
            about: false,
            title: String::new(),
            x11,
            history: PasteHistory::default(),
            history_window: None,
            reading: None,
            history_error: None,
            updates: None,
        };
        // 履歴は, 設定ファイルと同じディレクトリに置く
        let file = app.settings.path.as_deref();
        let mut history = PasteHistory::new(file.map(|p| p.with_file_name("paste_history.json")));
        // ハッシュの鍵は, 設定と別の場所に置く
        if let Some(data) = &app.settings.data {
            let key = data.join("rs-terminal-native").join("paste_history.key");
            history = history.with_key_file(key);
        }
        app.history = history;
        app.tabbar.language = app.settings.language;
        app.configure(config);
        app.chosen_shell = app.settings.first_shell.clone();
        let first = app
            .spawn()
            .map_err(|error| app.settings.language.pty_error(&error))?;
        app.panes.insert(app.layout.active_tab().active_pane, first);
        Ok(app)
    }

    /// 画面を描いたことと, シェルの最初の出力を, 起動の記録に書きます.
    pub fn record_startup_to(&mut self, log: StartupLog) {
        self.startup = Some(log);
    }

    /// 新しいリリースを調べて, 画面の上に知らせます. 設定の `checkForUpdates` で止められます.
    pub fn use_updates(&mut self, updates: Updates) {
        updates.enable(self.config.check_for_updates);
        self.updates = Some(updates);
    }

    /// 描画のたびに, 起動の記録を進める. 出力を記録したら終える.
    fn record_startup(&mut self) {
        let Some(mut log) = self.startup.take() else {
            return;
        };
        log.frame();
        let cells = self.session().terminal().screen(self.theme).cells;
        if cells.iter().any(|cell| !cell.text.trim().is_empty()) {
            log.mark("output");
        }
        if !(log.has("output") && log.has("second-frame")) {
            self.startup = Some(log);
        }
    }

    /// 使っている設定.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// 画面の上に知らせる内容.
    pub fn messages(&self) -> Vec<String> {
        self.load_error
            .iter()
            .chain(&self.config_errors)
            .chain(&self.shell_error)
            .chain(&self.log_error)
            .chain(&self.window_error)
            .chain(&self.history_error)
            .cloned()
            .collect()
    }

    /// 設定を反映する.
    fn configure(&mut self, config: Config) {
        let (theme, mut errors) = config.theme(self.settings.language);
        let (keymap, key_errors) = Keymap::build(&config.keybindings, self.settings.language);
        errors.extend(key_errors);
        self.theme = theme;
        self.keymap = Rc::new(keymap);
        // メニューに出すキーは, 設定の書き方の `Mod` を, OS の修飾キーの名前にする
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let shown = |text: &str| text.replace("Mod", modifier);
        self.tabbar.shortcuts = Shortcuts {
            find: shown(&config.keybindings.find),
            copy: shown(&config.keybindings.copy),
            paste: shown(&config.keybindings.paste),
            select_all: shown(&config.keybindings.select_all),
        };
        self.config_errors = errors;
        if let Some(updates) = &self.updates {
            updates.enable(config.check_for_updates);
        }
        // 保存しない設定なら, パスワードなどが残らないように, すぐに消す
        if !config.save_paste_history {
            let result = self.history.discard_files();
            self.update_history(result);
        }
        for pane in self.panes.values_mut() {
            pane.configure(config.scrollback, &self.keymap, config.right_click_paste);
        }
        // 読み込みには時間がかかるので, 名前が変わったときだけにする
        let changed = self.loaded_fonts.as_ref() != Some(&config.font_family);
        if let Some(load) = self.settings.fonts.filter(|_| changed) {
            let database = load(&config.font_family);
            self.context
                .set_fonts(fonts::definitions(&database, &config.font_family));
            self.loaded_fonts = Some(config.font_family.clone());
        }
        self.config = config;
    }

    /// 設定ファイルを読み直す. 読めないときは, 使っている設定のままにする.
    fn reload(&mut self) {
        match config::load(self.settings.path.as_deref(), self.settings.language) {
            Ok(config) => {
                self.load_error = None;
                if config != self.config {
                    self.shell_error = None;
                    self.configure(config);
                }
            }
            Err(error) => self.load_error = Some(error),
        }
    }

    /// 設定のシェルで, 画面を作る. 起動できなければ, 既定のシェルを使う.
    /// メニューでシェルを選んだときは, そのシェルだけを使う.
    fn spawn(&mut self) -> Result<Pane, PtyError> {
        let cwd = self.config.directory(self.settings.home.clone());
        let mingw = self.settings.mingw.as_deref().unwrap_or_default();
        let mut pane = if let Some(chosen) = self.chosen_shell.take() {
            // 設定の引数は, 設定のシェル向けなので渡さない
            let config = Config {
                shell: Some(chosen),
                shell_args: Vec::new(),
                ..Config::default()
            };
            config
                .shell(&self.settings.shell, mingw)
                .and_then(|shell| Pane::spawn(&self.context, &shell, cwd.as_deref()))
                .inspect_err(|error| {
                    self.shell_error = Some(self.settings.language.pty_error(error));
                })?
        } else {
            self.config
                .shell(&self.settings.shell, mingw)
                .and_then(|shell| Pane::spawn(&self.context, &shell, cwd.as_deref()))
                .or_else(|error| {
                    if self.config.shell.is_none() {
                        return Err(error);
                    }
                    let pane = Pane::spawn(&self.context, &self.settings.shell, cwd.as_deref())?;
                    self.shell_error = Some(self.settings.language.pick(
                        format!(
                            "設定のシェルを使えません: {}",
                            self.settings.language.pty_error(&error)
                        ),
                        format!("Could not use the configured shell: {error}"),
                    ));
                    Ok(pane)
                })?
        };
        pane.configure(
            self.config.scrollback,
            &self.keymap,
            self.config.right_click_paste,
        );
        Ok(pane)
    }

    /// タブと画面の状態.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 画面で動いているシェル.
    pub fn pane(&self, id: u64) -> Option<&Session> {
        self.panes.get(&id).map(|pane| &pane.session)
    }

    /// 選んでいる画面で動いているシェル.
    pub fn session(&self) -> &Session {
        // 画面とシェルは, `sync` で常にそろえる
        &self.panes[&self.layout.active_tab().active_pane].session
    }

    /// タブと画面を変える操作を行います.
    pub fn apply(&mut self, command: Command) {
        self.layout.apply(command);
        self.sync();
    }

    /// 画面の状態に合わせて, シェルを起動するか終了する.
    fn sync(&mut self) {
        let ids = self.layout.panes();
        self.panes.retain(|id, _| ids.contains(id));
        for id in ids {
            if self.panes.contains_key(&id) {
                continue;
            }
            match self.spawn() {
                Ok(pane) => {
                    self.panes.insert(id, pane);
                }
                Err(error) => {
                    report(Err(error));
                    self.layout.apply(Command::ClosePane(id));
                }
            }
        }
        self.context.request_repaint();
    }

    /// シェルが終了した画面を閉じる. ウィンドウを閉じるなら `false`.
    fn close_exited(&mut self) -> bool {
        let exited: Vec<u64> = self
            .panes
            .iter()
            .filter(|(_, pane)| pane.session.exited())
            .map(|(id, _)| *id)
            .collect();
        for id in exited {
            if self.layout.panes().len() == 1 {
                return false;
            }
            self.apply(Command::ClosePane(id));
        }
        // 新しいシェルを起動できないと, 画面が無くなる
        self.panes
            .contains_key(&self.layout.active_tab().active_pane)
    }

    /// 履歴を変えた結果を, ウィンドウと知らせに反映する.
    fn update_history(&mut self, result: Result<(), String>) {
        self.history_error = result.err().map(|error| {
            self.settings.language.pick(
                format!("クリップボードの履歴を保存できません ({error})"),
                format!("Could not save the clipboard history ({error})"),
            )
        });
        if let Some(window) = &mut self.history_window {
            window.entries = self.history.list(self.config.save_paste_history);
        }
    }

    /// クリップボードに入れた文字列や, 貼り付けた文字列を, 記録する設定なら, 履歴に足す.
    fn record(&mut self, text: &str) {
        if self.history.recording() {
            self.include(text);
            self.remember(text);
        }
    }

    /// 利用者がコピーや追加をした文字列は, また取り込めるようにする.
    fn include(&mut self, text: &str) {
        let result = self.history.include(text, self.config.save_paste_history);
        if result.is_err() {
            self.update_history(result);
        }
    }

    /// 文字列を, 自動では取り込まないようにする.
    fn exclude(&mut self, texts: &[String]) -> Result<(), String> {
        self.history.exclude(texts, self.config.save_paste_history)
    }

    /// 文字列を履歴に足す.
    fn remember(&mut self, text: &str) {
        let result = self.history.add(text, self.config.save_paste_history);
        self.update_history(result);
    }

    /// クリップボードを読む. 子のウィンドウからの要求は処理されないので, 元のウィンドウに頼む.
    fn read_clipboard(&mut self, target: Target) {
        let deadline = self.context.input(|i| i.time) + CLIPBOARD_WAIT;
        // 読み取り中は, 重ねて頼まない. 重ねると, 2 つ目の内容が端末に貼り付く
        match &mut self.reading {
            // 履歴への取り込みは, ほかの使い道を上書きしない.
            // 記録を再開するための読み取りは, 上書きされると再開できない
            Some(reading) if target == Target::History || reading.target == Target::Skip => {}
            Some(reading) => {
                reading.target = target;
                reading.deadline = deadline;
            }
            None => {
                self.reading = Some(Reading {
                    target,
                    deadline,
                    frames: 0,
                });
                self.context.send_viewport_cmd_to(
                    egui::ViewportId::ROOT,
                    egui::ViewportCommand::RequestPaste,
                );
            }
        }
        self.context.request_repaint();
    }

    /// ほかのアプリがクリップボードに入れた文字列を, 記録する設定なら読む.
    fn import_clipboard(&mut self) {
        if self.history.recording() {
            self.read_clipboard(Target::History);
        }
    }

    /// 読み取りを頼んだ内容が届いていたら, 端末や入力欄へは渡さずに使う.
    fn take_clipboard(&mut self, ui: &egui::Ui, events: &mut Vec<Event>) {
        let Some(mut reading) = self.reading else {
            return;
        };
        if ui.input(|i| i.viewport().visible()) != Some(false) {
            reading.frames = reading.frames.saturating_add(1);
        }
        let found = events.iter().position(|e| matches!(e, Event::Paste(_)));
        let Some(Event::Paste(text)) = found.map(|index| events.remove(index)) else {
            // 空のクリップボードは, 何も届かない
            let expired =
                reading.frames >= CLIPBOARD_FRAMES && ui.input(|i| i.time) > reading.deadline;
            self.reading = (!expired).then_some(reading);
            // 除外するものが無いので, そのまま記録を再開する
            if expired && reading.target == Target::Skip {
                let result = self.history.set_recording(true);
                self.update_history(result);
            }
            return;
        };
        // 同じ描画で利用者の貼り付けも届くことがあるので, 取り除くのは 1 つだけ
        ui.input_mut(|i| {
            if let Some(index) = i.events.iter().position(|e| matches!(e, Event::Paste(_))) {
                i.events.remove(index);
            }
        });
        self.reading = None;
        let save = self.config.save_paste_history;
        match (reading.target, &mut self.history_window) {
            (Target::Draft, Some(window)) => window.draft.push_str(&text),
            // 前に見た内容のままなら, 順番を変えない
            (Target::History, _)
                // 記録を止めている間は, ハッシュも残さない
                if self.history.recording()
                    && self.history.see(&text, save)
                    && !self.history.excluded(&text, save) =>
            {
                self.record(&text);
            }
            (Target::Skip, _) => {
                // 除外できなければ, 再開しない
                let result = self
                    .exclude(&[text])
                    .and_then(|()| self.history.set_recording(true));
                if let Some(window) = &mut self.history_window {
                    window.recording = result.is_ok();
                }
                self.update_history(result);
            }
            _ => {}
        }
    }

    /// 履歴のウィンドウを開く. 開いていれば, 手前に出す.
    pub fn open_history(&mut self) {
        if self.history_window.is_some() {
            self.context
                .send_viewport_cmd_to(history::viewport(), egui::ViewportCommand::Focus);
            return;
        }
        let mut window = HistoryWindow::default();
        window.entries = self.history.list(self.config.save_paste_history);
        window.recording = self.history.recording();
        window.own_frame = self.tabbar.own_frame;
        self.history_window = Some(window);
        // いまのクリップボードの中身も, 履歴に入れる
        self.import_clipboard();
    }

    /// 履歴のウィンドウを描いて, 操作を行う.
    fn show_history(&mut self) {
        let Some(window) = &mut self.history_window else {
            return;
        };
        let (language, keymap) = (self.settings.language, self.keymap.clone());
        let defaults = &self.config.paste_history_defaults;
        let is_paste = |key, modifiers| keymap.action(key, modifiers) == Some(&KeyAction::Paste);
        let requests = self.context.show_viewport_immediate(
            history::viewport(),
            history::builder(language, window.own_frame),
            |ui, _| window.show(ui, language, defaults, is_paste),
        );
        for request in requests {
            self.handle_history(request);
        }
    }

    /// 履歴のウィンドウの操作を行う.
    fn handle_history(&mut self, request: Request) {
        let save = self.config.save_paste_history;
        match request {
            Request::Paste(text) => self.paste_text(&text),
            Request::Add(text) => {
                self.include(&text);
                self.remember(&text);
            }
            Request::Remove(texts) => {
                // 除外の一覧を保存できなくても, 消すのは必ず行う
                let excluded = self.exclude(&texts);
                let result = self.history.remove(&texts, save).and(excluded);
                self.update_history(result);
            }
            Request::Clear => {
                let entries = self.history.list(save);
                let excluded = self.exclude(&entries);
                let result = self.history.clear().and(excluded);
                self.update_history(result);
            }
            Request::Read(target) => {
                // ほかのウィンドウで保存をやめていたら, 書く前に反映する
                if target == Target::History {
                    self.reload();
                }
                self.read_clipboard(target);
            }
            Request::Record(recording) => {
                // 止めている間にコピーしたもの (パスワードなど) は, 再開しても取り込まない
                if recording {
                    // 除外できてから, 記録を再開する
                    self.read_clipboard(Target::Skip);
                } else {
                    if let Some(reading) = &mut self.reading {
                        if reading.target == Target::Skip {
                            reading.target = Target::History;
                        }
                    }
                    let result = self.history.set_recording(false);
                    self.update_history(result);
                }
            }
            Request::Close => self.history_window = None,
        }
    }

    /// 選んでいる画面に, 文字列を貼り付ける.
    fn paste_text(&mut self, text: &str) {
        let session = self.session();
        let bracketed = session.terminal().modes().bracketed_paste;
        session.terminal().clear_selection();
        session.terminal().scroll(Scroll::Bottom);
        session.write(&paste::encode(text, bracketed));
        self.context.request_repaint();
    }

    /// タブのメニューで選んだ操作を, 選んでいる画面に行う. コピーした文字列があれば返す.
    fn tab_action(&mut self, context: &egui::Context, action: TabAction) -> Option<String> {
        let id = self.layout.active_tab().active_pane;
        let copy_on_select = self.config.copy_on_select;
        let pane = self.panes.get_mut(&id)?;
        let mut terminal = pane.session.terminal();
        let copied = match action {
            TabAction::Copy => terminal.selected_text(),
            TabAction::SelectAll => {
                terminal.select_all();
                terminal
                    .selected_text()
                    .filter(|text| copy_on_select && !text.trim().is_empty())
            }
            TabAction::ClearSelection => {
                terminal.clear_selection();
                None
            }
            TabAction::Reset => {
                terminal.reset();
                None
            }
            TabAction::ResetAndClear => {
                terminal.reset_and_clear();
                None
            }
            TabAction::Paste => {
                context.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                None
            }
            TabAction::Find => {
                pane.search.open();
                None
            }
        };
        drop(terminal);
        if let Some(text) = &copied {
            context.copy_text(text.clone());
        }
        context.request_repaint();
        copied
    }

    /// 別のプロセスを起動して, 新しいウィンドウを開く. タブと端末は, ウィンドウごとに独立する.
    fn open_window(&mut self) {
        let started = match &self.settings.program {
            Some(program) => std::process::Command::new(program)
                .arg(NEW_WINDOW)
                .spawn()
                .map_err(|e| e.to_string()),
            None => Err(self
                .settings
                .language
                .pick(
                    "実行ファイルの場所が分かりません",
                    "Unknown executable path",
                )
                .to_string()),
        };
        match started {
            Ok(mut child) => {
                // 終了したプロセスが残らないように, 待つ
                std::thread::spawn(move || child.wait());
                self.window_error = None;
            }
            Err(error) => {
                self.window_error = Some(self.settings.language.pick(
                    format!("新しいウィンドウを開けません ({error})"),
                    format!("Could not open a new window ({error})"),
                ));
            }
        }
    }

    /// 右クリックのメニューで選べるシェル. Windows 以外では空.
    fn shell_menu(&self) -> ShellMenu {
        let Some(mingw) = &self.settings.mingw else {
            return ShellMenu::default();
        };
        let mut tabs = choices(true, mingw);
        // 先頭は cmd.exe
        let after = tabs.len().min(1);
        tabs.splice(after..after, self.settings.powershell.iter().cloned());
        // 管理者で開けるのは, cmd.exe と PowerShell. MinGW 系は, 普通の利用者の環境を使うので出さない
        let admin = tabs
            .iter()
            .filter(|shell| shell.value == "cmd.exe" || self.settings.powershell.contains(shell))
            .cloned()
            .collect();
        ShellMenu { tabs, admin }
    }

    /// 管理者として, 選んだシェルで新しいウィンドウを開く. 確認の画面でやめたときは, 何も出さない.
    fn open_admin_window(&mut self, shell: &str) {
        let language = self.settings.language;
        let started = match &self.settings.program {
            Some(program) => (self.settings.run_as_admin)(program, &[NEW_WINDOW, SHELL, shell]),
            None => Err(language
                .pick(
                    "実行ファイルの場所が分かりません",
                    "Unknown executable path",
                )
                .to_string()),
        };
        self.window_error = match started {
            Ok(Elevated::Started | Elevated::Cancelled) => None,
            Err(error) => Some(language.pick(
                format!("管理者として開けません ({error})"),
                format!("Could not open as administrator ({error})"),
            )),
        };
    }

    /// 選んでいる画面の記録を, 止めるか, 保存先を選び始める.
    fn toggle_log(&mut self) {
        if self.session().logging() {
            self.session().stop_log();
            return;
        }
        if self.choosing.is_some() {
            return;
        }
        let (sender, receiver) = channel();
        let (choose, home) = (self.settings.choose_log, self.settings.home.clone());
        let context = self.context.clone();
        std::thread::spawn(move || {
            // 受け取る側が無くなるのは, アプリを終了するときだけ
            let _ = sender.send(choose(session_log::default_name(), home));
            context.request_repaint();
        });
        self.choosing = Some((self.layout.active_tab().active_pane, receiver));
    }

    /// 画面ごとに, 期限を過ぎた同期更新を反映して, 記録の失敗を知らせる.
    fn poll_panes(&mut self) {
        for pane in self.panes.values() {
            if let Some(remaining) = pane.session.flush_sync() {
                self.context.request_repaint_after(remaining);
            }
            if let Some(error) = pane.session.take_log_failure() {
                self.log_error = Some(self.settings.language.pick(
                    format!("ログを書けないので, 記録をやめました ({error})"),
                    format!("Stopped logging because the log could not be written ({error})"),
                ));
            }
        }
    }

    /// ログの保存先が選ばれていたら, 記録を始める.
    fn start_chosen_log(&mut self) {
        let Some((id, receiver)) = &self.choosing else {
            return;
        };
        let id = *id;
        let chosen = receiver.try_recv();
        if chosen == Err(TryRecvError::Empty) {
            return;
        }
        self.choosing = None;
        // 選んでいるあいだに閉じた画面は, 記録しない
        let (Ok(Some(path)), Some(pane)) = (chosen, self.panes.get(&id)) else {
            return;
        };
        match session_log::open_log_file(&path, self.config.log_append, self.settings.language) {
            Ok(file) => {
                let clock = self
                    .config
                    .log_timestamp
                    .then(|| Box::new(session_log::local_timestamp) as session_log::Clock);
                let log = SessionLog::new(Box::new(file), self.config.log_plain, clock);
                pane.session.start_log(log);
                self.log_error = None;
            }
            Err(error) => self.log_error = Some(error),
        }
    }

    /// 検索の入力欄が受けている間に, 端末にも届ける出来事かどうか.
    fn passes(&self, event: &Event) -> bool {
        match event {
            Event::Key {
                key,
                physical_key,
                modifiers,
                ..
            } => self
                .keymap
                .action(physical_key.unwrap_or(*key), *modifiers)
                .is_some(),
            Event::Ime(_) | Event::Text(_) | Event::Paste(_) => false,
            _ => true,
        }
    }

    /// タブの列に出す内容.
    fn tab_items(&self) -> Vec<TabItem> {
        self.layout
            .tabs()
            .iter()
            .map(|tab| {
                let terminal = self
                    .panes
                    .get(&tab.active_pane)
                    .map(|pane| pane.session.terminal());
                let title = terminal.as_ref().and_then(|terminal| terminal.title());
                TabItem {
                    id: tab.id,
                    selected: terminal.as_ref().is_some_and(|t| t.has_selection()),
                    pinned: tab.pinned,
                    label: tabbar::label(tab.name.as_deref(), title, self.settings.language),
                }
            })
            .collect()
    }

    /// 境界を描いて, ドラッグとダブルクリックの操作を返す.
    fn divider(&self, ui: &mut egui::Ui, divider: &Divider) -> Option<Command> {
        let tab = self.layout.active_tab().id;
        let id = Id::unique(("divider", tab, &divider.path));
        let response = ui.interact(divider.rect, id, Sense::CLICK | Sense::DRAG);
        ui.painter().rect_filled(divider.rect, 0.0, DIVIDER_COLOR);
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(match divider.direction {
                Direction::Row => CursorIcon::ResizeHorizontal,
                Direction::Column => CursorIcon::ResizeVertical,
            });
        }
        let ratio = if response.double_clicked() {
            DEFAULT_RATIO
        } else if response.dragged() {
            divider.ratio_at(response.interact_pointer_pos()?)
        } else {
            return None;
        };
        Some(Command::Resize {
            tab,
            path: divider.path.clone(),
            ratio,
        })
    }
}

impl eframe::App for App {
    // ウィンドウの大きさ, 位置, 最大化は `eframe` が保存して復元する. 画面の部品の状態は残さない.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.close_exited() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.record_startup();
        // ウィンドウに戻ったときに, 直した設定を反映する
        if ui.input(|i| i.events.contains(&Event::WindowFocused(true))) {
            self.reload();
        }
        self.start_chosen_log();
        self.poll_panes();
        let area = ui.max_rect();
        let (bar, rest) = area.split_top_bottom_at_y(area.top() + tabbar::HEIGHT);
        let height = self.updates.as_ref().map_or(0.0, Updates::height);
        let (update_band, rest) = rest.split_top_bottom_at_y(rest.top() + height);
        let mut messages = self.messages();
        if messages == self.dismissed {
            messages.clear();
        }
        let top = rest.top() + notice::height(&messages);
        let (band, body) = rest.split_top_bottom_at_y(top);
        let (mut events, modifiers, time, pointer) = ui.input(|i| {
            (
                i.events.clone(),
                i.modifiers,
                i.time,
                i.pointer.latest_pos(),
            )
        });
        self.take_clipboard(ui, &mut events);
        // 大きさを変えるための端の押下は, 端末に渡さない (放した知らせが届かない)
        let window_buttons = window_frame::buttons_rect(bar);
        if self.tabbar.own_frame {
            events.retain(|event| !window_frame::resizes(ui, event, Some(window_buttons)));
        }
        // ウィンドウに戻ったら, ほかのアプリでコピーした文字列を取り込む
        if events.contains(&Event::WindowFocused(true)) {
            self.import_clipboard();
        }
        // クリップボードに入れた文字列と貼り付けた文字列 (と, クリップボードの内容かどうか),
        // 履歴を開く操作
        let mut clipped = Vec::new();
        let mut history = false;
        let mut select_all = false;
        for event in &events {
            if matches!(event, Event::Ime(_) | Event::Text(_) | Event::Key { .. }) {
                log::debug!("input: {event:?}");
            }
        }
        // メニューや入力欄が開いている間は, 端末を操作しない
        let captured = self.about || self.tabbar.renaming() || egui::Popup::is_any_open(ui.ctx());

        let items = self.tab_items();
        let tab = self.layout.active_tab();
        let (active_tab, active) = (tab.id, tab.active_pane);
        let arrangement = panes::arrange(&tab.root, body);
        let logging = self.session().logging();
        let shells = self.shell_menu();
        let mut commands = self
            .tabbar
            .show(ui, bar, &items, active_tab, logging, &shells);
        if let Some(shell) = self.tabbar.take_admin_request() {
            self.open_admin_window(&shell);
        }
        if let Some(shell) = self.tabbar.take_shell_request() {
            self.chosen_shell = Some(shell);
            self.apply(Command::NewTab);
        }
        if self.tabbar.take_log_toggle() {
            self.toggle_log();
        }
        if let Some((id, action)) = self.tabbar.take_tab_action() {
            self.apply(Command::SelectTab(id));
            clipped.extend(self.tab_action(ui.ctx(), action).map(|text| (text, true)));
        }
        if self.tabbar.take_window_request() {
            self.open_window();
        }
        let check_requested = self.tabbar.take_check_request();
        if let Some(updates) = &self.updates {
            updates.show(ui, update_band, self.settings.language);
            if check_requested {
                updates.check_now();
            }
        }
        if notice::show(ui, band, &messages) {
            self.dismissed = messages;
            self.context.request_repaint();
        }
        let font_size = f32::from(self.config.font_size);
        let cell = view::cell_size(ui, font_size);
        let split = arrangement.panes.len() > 1;
        // 検索の入力欄が受けている間は, 割り当てたキーだけを端末の操作にする
        let searching = arrangement
            .panes
            .iter()
            .any(|(id, _)| self.panes.get(id).is_some_and(|pane| pane.search.focused()));

        for &(id, rect) in &arrangement.panes {
            let is_active = id == active;
            let hovered = pointer.map_or(is_active, |pos: Pos2| rect.contains(pos));
            let bar = self
                .panes
                .get(&id)
                .filter(|pane| pane.search.is_open())
                .map(|_| searchbar::rect(rect));
            let routed: Vec<Event> = events
                .iter()
                .filter(|event| routes(event, rect, is_active, hovered, captured))
                .filter(|event| !covered(event, bar, pointer))
                .filter(|event| !searching || self.passes(event))
                .cloned()
                .collect();
            let pressed = events.iter().any(|event| {
                matches!(event, Event::PointerButton { pos, pressed: true, .. } if rect.contains(*pos))
            });
            if !is_active && !captured && pressed {
                commands.push(Command::SelectPane(id));
            }

            if let Some(pane) = self.panes.get_mut(&id) {
                // 変換中にほかの画面へ移ると, 終わりの知らせはそちらに届く
                if !is_active {
                    pane.input.preedit.clear();
                }
                let size = view::grid_size(rect.size(), cell);
                report(pane.session.resize(size));
                let modes = pane.session.terminal().modes();
                let actions = pane.input.translate(&routed, modifiers, modes, cell.y);
                commands.extend(actions.commands);
                for scroll in actions.scrolls {
                    pane.session.terminal().scroll(scroll);
                }
                let grid = Grid {
                    area: rect,
                    cell,
                    size,
                };
                let mouse_actions =
                    pane.mouse
                        .translate(&routed, time, grid, modifiers, modes, &|position| {
                            pane.session.terminal().link_at(position)
                        });
                for action in mouse_actions {
                    let selected = pane.act(ui.ctx(), action);
                    if let Some(text) = selected.filter(|_| self.config.copy_on_select) {
                        ui.ctx().copy_text(text.clone());
                        clipped.push((text, true));
                    }
                }
                if actions.wheel != 0 {
                    let data = pane.mouse.wheel(actions.wheel, grid, modifiers, modes);
                    pane.session.write(&data);
                }
                if pane.mouse.dragging() {
                    // マウスを動かさなくても, 画面の外へのドラッグで移動を続ける
                    ui.ctx()
                        .request_repaint_after_secs(AUTO_SCROLL_INTERVAL as f32);
                }
                if actions.copy {
                    if let Some(text) = pane.session.terminal().selected_text() {
                        ui.ctx().copy_text(text.clone());
                        clipped.push((text, true));
                    }
                }
                if actions.paste {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                if actions.find {
                    pane.search.open();
                }
                history |= actions.history;
                select_all |= actions.select_all;
                // マウスを要求するプログラムの上の中クリックは, 貼り付けないので, 記録しない
                let reports = modes.mouse.is_some() && !modifiers.shift;
                clipped.extend(routed.iter().filter_map(|event| match event {
                    Event::MiddleClickPaste { .. } if reports => None,
                    Event::Paste(text) => Some((text.clone(), true)),
                    // 中クリックで貼るのは, クリップボードではなく, 選んだ文字列
                    Event::MiddleClickPaste { text, .. } => Some((text.clone(), false)),
                    _ => None,
                }));
                if !actions.data.is_empty() {
                    log::debug!("send: {:?}", actions.data);
                    pane.session.terminal().clear_selection();
                    pane.session.write(&actions.data);
                }

                let screen = pane.session.terminal().screen(self.theme);
                let focus = view::Focus {
                    active: is_active,
                    // 名前と検索の入力中は, IME を入力欄が使う
                    ime: is_active && !self.about && !self.tabbar.renaming() && !searching,
                    x11: self.x11,
                    font_size,
                };
                view::draw(ui, rect, &screen, &pane.input.preedit, focus);
                // 文字と行き先が違うことがある (OSC 8) ので, 乗せているあいだ, 行き先を出す
                let over = pointer.filter(|pos| rect.contains(*pos) && !pane.mouse.dragging());
                let url = over.and_then(|pos| pane.session.terminal().link_at(grid.position(pos)));
                if let Some(url) = url {
                    if modifiers.command {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    egui::Tooltip::always_open(
                        ui.ctx().clone(),
                        ui.layer_id(),
                        egui::Id::unique(("link", id)),
                        egui::PopupAnchor::Pointer,
                    )
                    .gap(12.0)
                    .show(|ui| ui.label(url));
                }
                let mut terminal = pane.session.terminal();
                pane.search.show(ui, id, rect, &mut terminal);
                drop(terminal);
                if split && is_active {
                    ui.painter()
                        .rect_stroke(rect, 0.0, (1.0, ACTIVE_COLOR), StrokeKind::Inside);
                }
            }
        }
        for divider in &arrangement.dividers {
            commands.extend(self.divider(ui, divider));
        }

        let title = self
            .session()
            .terminal()
            .title()
            .unwrap_or(TITLE)
            .to_string();
        if title != self.title {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        for command in commands {
            self.apply(command);
        }
        if select_all {
            let copied = self.tab_action(ui.ctx(), TabAction::SelectAll);
            clipped.extend(copied.map(|text| (text, true)));
        }
        for (text, clipboard) in clipped {
            // このあと戻ったときに, 変わったと扱わないように, 覚える
            if clipboard && self.history.recording() {
                self.history.see(&text, self.config.save_paste_history);
            }
            self.record(&text);
        }
        if history || self.tabbar.take_history_request() {
            self.open_history();
        }
        self.show_history();
        self.about |= self.tabbar.take_about_request();
        if self.about && about::show(ui.ctx(), self.settings.language) {
            self.about = false;
            self.context.request_repaint();
        }
        // 端のカーソルの形を, 画面の指定より優先するので, 最後に呼ぶ
        if self.tabbar.own_frame {
            window_frame::edges(ui, Some(window_buttons));
        }
    }
}
