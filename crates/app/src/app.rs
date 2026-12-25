//! アプリケーションの画面. 1 回の描画で, 入力を送り, 端末の内容を描く.

use eframe::egui;
use rs_pty::shell::Shell;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::session::Session;
use rs_terminal_native_core::terminal::Size;

use crate::input::Input;
use crate::mouse::{Action, Grid, Mouse, AUTO_SCROLL_INTERVAL};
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
    mouse: Mouse,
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
            mouse: Mouse::default(),
            title: String::new(),
            x11,
        })
    }

    /// 動いているシェル.
    pub fn session(&self) -> &Session {
        &self.session
    }
}

impl App {
    /// マウスによる操作を行います.
    fn act(&mut self, context: &egui::Context, action: Action) {
        if let Action::Report(data) = &action {
            self.session.terminal().clear_selection();
            report(self.session.write(data));
            return;
        }
        let mut terminal = self.session.terminal();
        match action {
            Action::Start(position, unit) => terminal.start_selection(position, unit),
            Action::Extend(position) => terminal.extend_selection(position),
            Action::Scroll(scroll) => terminal.scroll(scroll),
            // 上で処理した
            Action::Report(_) => {}
            Action::Finish => {
                // X11 と Wayland では, 中クリックで貼り付けられるようになる
                if let Some(text) = terminal.selected_text() {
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.session.exited() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let cell = view::cell_size(ui);
        let size = view::grid_size(ui.max_rect().size(), cell);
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
        let modes = self.session.terminal().modes();
        let actions = self.input.translate(&events, modifiers, modes, cell.y);
        for scroll in actions.scrolls {
            self.session.terminal().scroll(scroll);
        }
        let grid = Grid {
            area: ui.max_rect(),
            cell,
            size,
        };
        let time = ui.input(|i| i.time);
        for action in self.mouse.translate(&events, time, grid, modifiers, modes) {
            self.act(ui.ctx(), action);
        }
        if actions.wheel != 0 {
            let report_data = self.mouse.wheel(actions.wheel, grid, modifiers, modes);
            report(self.session.write(&report_data));
        }
        if self.mouse.dragging() {
            // マウスを動かさなくても, 画面の外へのドラッグで移動を続ける
            ui.ctx()
                .request_repaint_after_secs(AUTO_SCROLL_INTERVAL as f32);
        }
        if actions.copy {
            if let Some(text) = self.session.terminal().selected_text() {
                ui.ctx().copy_text(text);
            }
        }
        if actions.paste {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if !actions.data.is_empty() {
            log::debug!("send: {:?}", actions.data);
            self.session.terminal().clear_selection();
            report(self.session.write(&actions.data));
        }

        let (screen, title) = {
            let terminal = self.session.terminal();
            let title = terminal.title().unwrap_or(TITLE).to_string();
            (terminal.screen(Theme::default()), title)
        };
        if title != self.title {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        view::draw(ui, &screen, &self.input.preedit, self.x11);
    }
}
