//! アプリケーションの画面. 1 回の描画で, 入力を送り, 端末の内容を描く.

use eframe::egui;
use rs_pty::shell::Shell;
use rs_terminal_native_core::session::Session;
use rs_terminal_native_core::terminal::Size;

use crate::input::Input;
use crate::view;

/// 画面の大きさが決まるまでの, 端末の大きさ.
const INITIAL_SIZE: Size = Size { cols: 80, rows: 24 };
/// シェルがタイトルを指定していないときの, ウィンドウのタイトル.
pub const TITLE: &str = "rs-terminal-native";

/// 失敗をログに出します (端末の操作の失敗は, 続けて使えるので, 止めない).
pub fn report(result: Result<(), String>) {
    if let Err(error) = result {
        log::warn!("{error}");
    }
}

/// アプリケーション.
pub struct App {
    session: Session,
    input: Input,
    title: String,
    x11: bool,
}

impl App {
    /// シェルを起動して, アプリケーションを作ります.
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
        let session = Session::spawn(shell, None, INITIAL_SIZE, move || {
            context.request_repaint();
        })?;
        Ok(Self {
            session,
            input: Input::default(),
            title: String::new(),
            x11,
        })
    }

    /// 動いているシェル.
    pub fn session(&self) -> &Session {
        &self.session
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.session.exited() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let size = view::grid_size(ui.max_rect().size(), view::cell_size(ui));
        report(self.session.resize(size));

        let (events, modifiers) = ui.input(|i| (i.events.clone(), i.modifiers));
        for event in &events {
            if matches!(
                event,
                egui::Event::Ime(_) | egui::Event::Text(_) | egui::Event::Key { .. }
            ) {
                log::debug!("input: {event:?}");
            }
        }
        let app_cursor = self.session.terminal().app_cursor();
        let data = self.input.translate(&events, modifiers, app_cursor);
        if !data.is_empty() {
            log::debug!("send: {data:?}");
            report(self.session.write(&data));
        }

        let (screen, title) = {
            let terminal = self.session.terminal();
            let title = terminal.title().unwrap_or(TITLE).to_string();
            (terminal.screen(), title)
        };
        if title != self.title {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        view::draw(ui, &screen, &self.input.preedit, self.x11);
    }
}
