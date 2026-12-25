//! アプリケーションの画面. 1 回の描画で, 入力を送り, 端末の内容を描く.

use std::collections::HashMap;

use eframe::egui::{self, Color32, CursorIcon, Event, Id, Pos2, Rect, Sense, StrokeKind};
use rs_pty::shell::Shell;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::layout::{Command, Direction, Layout, DEFAULT_RATIO};
use rs_terminal_native_core::session::Session;
use rs_terminal_native_core::terminal::Size;

use crate::input::Input;
use crate::mouse::{Action, Grid, Mouse, AUTO_SCROLL_INTERVAL};
use crate::panes::{self, Divider};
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
pub fn report(result: Result<(), String>) {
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

/// 1 つの画面.
struct Pane {
    session: Session,
    input: Input,
    mouse: Mouse,
}

impl Pane {
    /// シェルを起動する.
    fn spawn(context: &egui::Context, shell: &Shell) -> Result<Self, String> {
        let context = context.clone();
        let session = Session::spawn(shell, None, INITIAL_SIZE, move || {
            context.request_repaint();
        })?;
        Ok(Self {
            session,
            input: Input::default(),
            mouse: Mouse::default(),
        })
    }

    /// マウスによる操作を行う.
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

/// アプリケーション.
pub struct App {
    context: egui::Context,
    shell: Shell,
    layout: Layout,
    panes: HashMap<u64, Pane>,
    tabbar: TabBar,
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
        let layout = Layout::default();
        let first = Pane::spawn(&context, shell)?;
        let panes = HashMap::from([(layout.active_tab().active_pane, first)]);
        Ok(Self {
            context,
            shell: shell.clone(),
            layout,
            panes,
            tabbar: TabBar::default(),
            title: String::new(),
            x11,
        })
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
            match Pane::spawn(&self.context, &self.shell) {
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
                    label: tabbar::label(tab.name.as_deref(), title),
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

    /// 画面の右クリックのメニュー.
    fn context_menu(&mut self, ui: &mut egui::Ui, id: u64, rect: Rect, reports: bool) {
        let Some(pane) = self.panes.get(&id) else {
            return;
        };
        let response = ui.interact(rect, Id::unique(("pane", id)), Sense::CLICK);
        // プログラムがマウスを要求している間の右クリックは, プログラムへ送る
        if reports && !response.context_menu_opened() {
            return;
        }
        response.context_menu(|ui| {
            let selected = pane.session.terminal().selected_text();
            let copy = egui::Button::new("コピー");
            if ui.add_enabled(selected.is_some(), copy).clicked() {
                ui.ctx().copy_text(selected.unwrap_or_default());
            }
            if ui.button("貼り付け").clicked() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.close_exited() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let area = ui.max_rect();
        let (bar, body) = area.split_top_bottom_at_y(area.top() + tabbar::HEIGHT);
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
        let captured = self.tabbar.renaming() || egui::Popup::is_any_open(ui.ctx());

        let items = self.tab_items();
        let tab = self.layout.active_tab();
        let (active_tab, active) = (tab.id, tab.active_pane);
        let arrangement = panes::arrange(&tab.root, body);
        let mut commands = self.tabbar.show(ui, bar, &items, active_tab);
        let cell = view::cell_size(ui);
        let split = arrangement.panes.len() > 1;

        for &(id, rect) in &arrangement.panes {
            let is_active = id == active;
            let hovered = pointer.map_or(is_active, |pos: Pos2| rect.contains(pos));
            let routed: Vec<Event> = events
                .iter()
                .filter(|event| routes(event, rect, is_active, hovered, captured))
                .cloned()
                .collect();
            if !is_active
                && routed
                    .iter()
                    .any(|event| matches!(event, Event::PointerButton { pressed: true, .. }))
            {
                commands.push(Command::SelectPane(id));
            }

            let Some(pane) = self.panes.get_mut(&id) else {
                continue;
            };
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
            if !actions.data.is_empty() {
                log::debug!("send: {:?}", actions.data);
                pane.session.terminal().clear_selection();
                report(pane.session.write(&actions.data));
            }

            let screen = pane.session.terminal().screen(Theme::default());
            let focus = view::Focus {
                active: is_active,
                // 名前の入力中は, IME を入力欄が使う
                ime: is_active && !self.tabbar.renaming(),
                x11: self.x11,
            };
            view::draw(ui, rect, &screen, &pane.input.preedit, focus);
            self.context_menu(ui, id, rect, modes.mouse.is_some() && !modifiers.shift);
            if split && is_active {
                ui.painter()
                    .rect_stroke(rect, 0.0, (1.0, ACTIVE_COLOR), StrokeKind::Inside);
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
    }
}
