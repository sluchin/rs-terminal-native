//! アプリケーションの画面. 1 回の描画で, 入力を送り, 端末の内容を描く.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use eframe::egui::{self, Color32, CursorIcon, Event, Id, Pos2, Rect, Sense, StrokeKind};
use rs_pty::error::PtyError;
use rs_pty::shell::{choices, MingwShell, Shell};
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::config::{self, Config};
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::{Command, Direction, Layout, DEFAULT_RATIO};
use rs_terminal_native_core::session::Session;
use rs_terminal_native_core::session_log::{self, SessionLog};
use rs_terminal_native_core::startup::StartupLog;
use rs_terminal_native_core::terminal::Size;

use crate::about;
use crate::fonts;
use crate::input::Input;
use crate::keymap::Keymap;
use crate::mouse::{Action, Grid, Mouse, AUTO_SCROLL_INTERVAL};
use crate::notice;
use crate::panes::{self, Divider};
use crate::searchbar::{self, SearchBar};
use crate::tabbar::{self, TabBar, TabItem};
use crate::view;

/// 画面の大きさが決まるまでの, 端末の大きさ.
const INITIAL_SIZE: Size = Size { cols: 80, rows: 24 };
/// シェルがタイトルを指定していないときの, ウィンドウのタイトル.
pub const TITLE: &str = "rs-terminal-native";
/// 境界の色.
const DIVIDER_COLOR: Color32 = Color32::from_gray(70);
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
    /// 画面の言語.
    pub language: Language,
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
    fn configure(&mut self, scrollback: u32, keymap: &Rc<Keymap>) {
        self.session.terminal().set_scrollback(scrollback);
        self.input.keymap = keymap.clone();
    }

    /// マウスによる操作を行う.
    fn act(&mut self, context: &egui::Context, action: Action) {
        match action {
            Action::Report(data) => {
                self.session.terminal().clear_selection();
                report(self.session.write(&data));
            }
            Action::Start(position, unit) => {
                self.session.terminal().start_selection(position, unit);
            }
            Action::Extend(position) => self.session.terminal().extend_selection(position),
            Action::Scroll(scroll) => self.session.terminal().scroll(scroll),
            Action::Finish => {
                // X11 と Wayland では, 中クリックで貼り付けられるようになる
                if let Some(text) = self.session.terminal().selected_text() {
                    context.output_mut(|output| {
                        output
                            .commands
                            .push(egui::OutputCommand::TextSelectionSettled(text));
                    });
                }
            }
        }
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
            language: Language::default(),
        };
        Self::with_settings(context, settings, x11)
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
        };
        app.tabbar.language = app.settings.language;
        app.configure(config);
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
        self.config_errors = errors;
        for pane in self.panes.values_mut() {
            pane.configure(config.scrollback, &self.keymap);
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
        pane.configure(self.config.scrollback, &self.keymap);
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

/// 画面の右クリックのメニュー.
///
/// # Arguments
///
/// * `reports` - プログラムがマウスを要求しているかどうか.
fn context_menu(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    language: Language,
    id: u64,
    rect: Rect,
    reports: bool,
) {
    let response = ui.interact(rect, Id::unique(("pane", id)), Sense::CLICK);
    // プログラムがマウスを要求している間の右クリックは, プログラムへ送る
    if reports && !response.context_menu_opened() {
        return;
    }
    let mut find = false;
    response.context_menu(|ui| {
        let selected = pane.session.terminal().selected_text();
        let copy = egui::Button::new(language.pick("コピー", "Copy"));
        if ui.add_enabled(selected.is_some(), copy).clicked() {
            ui.ctx().copy_text(selected.unwrap_or_default());
        }
        if ui.button(language.pick("貼り付け", "Paste")).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if ui.button(language.pick("検索", "Search")).clicked() {
            find = true;
        }
    });
    if find {
        pane.search.open();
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
        let area = ui.max_rect();
        let (bar, rest) = area.split_top_bottom_at_y(area.top() + tabbar::HEIGHT);
        let mut messages = self.messages();
        if messages == self.dismissed {
            messages.clear();
        }
        let top = rest.top() + notice::height(&messages);
        let (band, body) = rest.split_top_bottom_at_y(top);
        let (events, modifiers, time, pointer) = ui.input(|i| {
            (
                i.events.clone(),
                i.modifiers,
                i.time,
                i.pointer.latest_pos(),
            )
        });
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
        let shells = match &self.settings.mingw {
            Some(mingw) => choices(true, mingw),
            None => Vec::new(),
        };
        let mut commands = self
            .tabbar
            .show(ui, bar, &items, active_tab, logging, &shells);
        if let Some(shell) = self.tabbar.take_shell_request() {
            self.chosen_shell = Some(shell);
            self.apply(Command::NewTab);
        }
        if self.tabbar.take_log_toggle() {
            self.toggle_log();
        }
        if self.tabbar.take_window_request() {
            self.open_window();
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
                for action in pane.mouse.translate(&routed, time, grid, modifiers, modes) {
                    pane.act(ui.ctx(), action);
                }
                if actions.wheel != 0 {
                    let data = pane.mouse.wheel(actions.wheel, grid, modifiers, modes);
                    report(pane.session.write(&data));
                }
                if pane.mouse.dragging() {
                    // マウスを動かさなくても, 画面の外へのドラッグで移動を続ける
                    ui.ctx()
                        .request_repaint_after_secs(AUTO_SCROLL_INTERVAL as f32);
                }
                if actions.copy {
                    if let Some(text) = pane.session.terminal().selected_text() {
                        ui.ctx().copy_text(text);
                    }
                }
                if actions.paste {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                if actions.find {
                    pane.search.open();
                }
                if !actions.data.is_empty() {
                    log::debug!("send: {:?}", actions.data);
                    pane.session.terminal().clear_selection();
                    report(pane.session.write(&actions.data));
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
                let reports = modes.mouse.is_some() && !modifiers.shift;
                context_menu(ui, pane, self.settings.language, id, rect, reports);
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
        self.about |= self.tabbar.take_about_request();
        if self.about && about::show(ui.ctx(), self.settings.language) {
            self.about = false;
            self.context.request_repaint();
        }
    }
}
