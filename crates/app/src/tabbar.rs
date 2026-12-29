//! タブの列と, 「≡」のメニューを表示します.
//!
//! 端末のキー入力を奪わないように, タブとボタンはキーボードのフォーカスを受け取らない.

use crate::about::NAME;
use crate::window_frame;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Id, Key, Popup, Rect, Sense, TextEdit, Ui, UiBuilder,
};
use rs_pty::shell::ShellChoice;
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::layout::Command;

/// タブの列の高さ.
pub const HEIGHT: f32 = 28.0;
/// タブの最大の幅.
pub const TAB_WIDTH: f32 = 200.0;

/// 列の背景の色.
const BAR: Color32 = Color32::from_rgb(45, 45, 45);
/// 選んでいるタブの色.
const ACTIVE: Color32 = Color32::from_rgb(30, 30, 30);
/// 文字の色.
const TEXT: Color32 = Color32::from_rgb(212, 212, 212);
/// 落とす先を示す色.
const TARGET: Color32 = Color32::from_rgb(36, 114, 200);
/// タブが多くても, ウィンドウをつかめるように残す幅.
const GRIP: f32 = 40.0;

/// タブの右クリックのメニューで選ぶ, そのタブの画面への操作.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    /// 検索の入力欄を開く.
    Find,
    /// 選んでいる文字列をコピーする.
    Copy,
    /// クリップボードから貼り付ける.
    Paste,
    /// 全ての文字を選ぶ.
    SelectAll,
    /// 選択を解除する.
    ClearSelection,
    /// 端末の状態を元に戻す.
    Reset,
    /// 状態を元に戻して, 画面とスクロールバックを消す.
    ResetAndClear,
}

/// メニューの右に出すキー. 割り当てが無ければ, 空.
#[derive(Debug, Default, Clone)]
pub struct Shortcuts {
    /// 検索.
    pub find: String,
    /// コピー.
    pub copy: String,
    /// 貼り付け.
    pub paste: String,
    /// すべて選択.
    pub select_all: String,
}

/// 表示するタブ.
#[derive(Debug, Clone)]
pub struct TabItem {
    /// タブの番号.
    pub id: u64,
    /// 表示する名前.
    pub label: String,
    /// 画面の文字を選んでいるか (「コピー」と「選択解除」を選べるか).
    pub selected: bool,
    /// ピン留めしたか.
    pub pinned: bool,
}

/// タブに出す名前を決めます. 手で付けた名前, 端末のタイトル, 「ターミナル」(英語は `Terminal`) の順に使います.
pub fn label(name: Option<&str>, title: Option<&str>, language: Language) -> String {
    let title = title.map(str::trim).filter(|title| !title.is_empty());
    name.or(title)
        .unwrap_or(language.pick("ターミナル", "Terminal"))
        .to_string()
}

/// 横の位置に当たるタブの番号. 右端を越えたら, 最後のタブにします.
///
/// # Arguments
///
/// * `x` - 横の位置.
/// * `rects` - タブの範囲 (並べた順).
pub fn index_at(x: f32, rects: &[Rect]) -> usize {
    rects
        .iter()
        .position(|rect| x <= rect.right())
        .unwrap_or(rects.len().saturating_sub(1))
}

/// タブの範囲を, 左から順に決めます (多いときは, 幅を縮める).
///
/// # Arguments
///
/// * `bar` - タブの列の範囲.
/// * `count` - タブの数.
pub fn tab_rects(bar: Rect, count: usize) -> Vec<Rect> {
    // 右端の「+」と「≡」の分を残す
    let width = ((bar.width() - HEIGHT * 2.0) / count as f32).min(TAB_WIDTH);
    (0..count)
        .map(|index| {
            let left = bar.left() + width * index as f32;
            Rect::from_min_size(pos2(left, bar.top()), vec2(width, bar.height()))
        })
        .collect()
}

/// 名前を入力している状態.
#[derive(Debug)]
struct Rename {
    id: u64,
    value: String,
    /// 入力欄にフォーカスを移したか.
    focused: bool,
}

/// タブの列.
#[derive(Debug, Default)]
pub struct TabBar {
    /// OS の枠を使わず, ウィンドウのボタンをこの列に置くか.
    pub own_frame: bool,
    /// メニューの言語.
    pub language: Language,
    rename: Option<Rename>,
    /// 右クリックのメニューに出すキー.
    pub shortcuts: Shortcuts,
    /// 右クリックのメニューで選んだ操作と, そのタブ.
    tab_action: Option<(u64, TabAction)>,
    /// 「≡」のメニューで, ログの開始か停止を選んだか.
    log_toggled: bool,
    /// 「≡」のメニューで, 新しいウィンドウを選んだか.
    window_requested: bool,
    /// 右クリックのメニューで, 新しいタブに選んだシェル.
    shell_requested: Option<String>,
    /// 右クリックのメニューで, 管理者のウィンドウに選んだシェル.
    admin_requested: Option<String>,
    /// 「≡」のメニューで, 「〜について」を選んだか.
    about_requested: bool,
    /// 「≡」のメニューで, クリップボードの履歴を選んだか.
    history_requested: bool,
    /// 「≡」のメニューで, 「更新を確認」を選んだか.
    check_requested: bool,
}

/// 右クリックのメニューで選べるシェル.
#[derive(Debug, Clone, Default)]
pub struct ShellMenu {
    /// 新しいタブで開けるシェル. 空なら, メニューを出さない.
    pub tabs: Vec<ShellChoice>,
    /// 管理者のウィンドウで開けるシェル.
    pub admin: Vec<ShellChoice>,
}

impl TabBar {
    /// 名前を入力中かどうか (入力中は, キー入力を端末へ送らない).
    pub fn renaming(&self) -> bool {
        self.rename.is_some()
    }

    /// タブの画面への操作が選ばれていたら返して, 忘れます.
    pub fn take_tab_action(&mut self) -> Option<(u64, TabAction)> {
        self.tab_action.take()
    }

    /// ログの開始か停止が選ばれていたら `true` を返して, 忘れます.
    pub fn take_log_toggle(&mut self) -> bool {
        std::mem::take(&mut self.log_toggled)
    }

    /// 新しいウィンドウが選ばれていたら `true` を返して, 忘れます.
    pub fn take_window_request(&mut self) -> bool {
        std::mem::take(&mut self.window_requested)
    }

    /// 新しいタブに使うシェルが選ばれていたら返して, 忘れます.
    pub fn take_shell_request(&mut self) -> Option<String> {
        self.shell_requested.take()
    }

    /// 管理者のウィンドウで開くシェルが選ばれていたら返して, 忘れます.
    pub fn take_admin_request(&mut self) -> Option<String> {
        self.admin_requested.take()
    }

    /// クリップボードの履歴が選ばれていたら `true` を返して, 忘れます.
    pub fn take_history_request(&mut self) -> bool {
        std::mem::take(&mut self.history_requested)
    }

    /// 「〜について」が選ばれていたら `true` を返して, 忘れます.
    pub fn take_about_request(&mut self) -> bool {
        std::mem::take(&mut self.about_requested)
    }

    /// 「更新を確認」が選ばれていたら `true` を返して, 忘れます.
    pub fn take_check_request(&mut self) -> bool {
        std::mem::take(&mut self.check_requested)
    }

    /// タブの列を描いて, 行う操作を返します.
    ///
    /// # Arguments
    ///
    /// * `ui` - 描く先.
    /// * `bar` - タブの列の範囲.
    /// * `items` - 並べた順のタブ.
    /// * `active` - 選んでいるタブの番号.
    /// * `logging` - 選んでいる画面の出力を記録中か.
    /// * `shells` - 右クリックのメニューで選べるシェル. 空なら, 出さない.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        bar: Rect,
        items: &[TabItem],
        active: u64,
        logging: bool,
        shells: &ShellMenu,
    ) -> Vec<Command> {
        let language = self.language;
        let mut commands = Vec::new();
        ui.painter().rect_filled(bar, 0.0, BAR);
        // 右端にウィンドウのボタンを置くときは, その左を, タブと「≡」に使う
        let mut used = bar;
        let mut tabs = bar;
        if self.own_frame {
            used.max.x -= window_frame::BUTTONS_WIDTH;
            tabs.max.x = used.max.x - GRIP;
        }
        let rects = tab_rects(tabs, items.len());
        // 名前を入力中のタブが閉じたら, 入力をやめる. 残すと, キーが端末に届かない
        self.rename
            .take_if(|rename| items.iter().all(|item| item.id != rename.id));
        for (index, (item, rect)) in items.iter().zip(&rects).enumerate() {
            let id = Id::unique(("tab", item.id));
            if item.id == active {
                ui.painter().rect_filled(*rect, 0.0, ACTIVE);
            }
            if let Some(rename) = self.rename.as_mut().filter(|r| r.id == item.id) {
                if edit(ui, *rect, rename, &mut commands) {
                    self.rename = None;
                }
                continue;
            }
            let response = ui.interact(*rect, id, Sense::CLICK | Sense::DRAG);
            if response.clicked() {
                commands.push(Command::SelectTab(item.id));
            }
            if let Some(pos) = response.interact_pointer_pos() {
                let target = index_at(pos.x, &rects);
                if response.drag_stopped() {
                    commands.push(Command::MoveTab(item.id, target));
                } else if response.dragged() && target != index {
                    ui.painter()
                        .hline(rects[target].x_range(), bar.bottom() - 1.0, (2.0, TARGET));
                }
            }
            response.context_menu(|ui| {
                let keys = self.shortcuts.clone();
                let selected = item.selected;
                let actions = [
                    (
                        language.pick("検索", "Search"),
                        TabAction::Find,
                        true,
                        keys.find,
                    ),
                    (
                        language.pick("コピー", "Copy"),
                        TabAction::Copy,
                        selected,
                        keys.copy,
                    ),
                    (
                        language.pick("貼り付け", "Paste"),
                        TabAction::Paste,
                        true,
                        keys.paste,
                    ),
                    (
                        language.pick("すべて選択", "Select all"),
                        TabAction::SelectAll,
                        true,
                        keys.select_all,
                    ),
                    (
                        language.pick("選択解除", "Clear selection"),
                        TabAction::ClearSelection,
                        selected,
                        String::new(),
                    ),
                    (
                        language.pick("リセット", "Reset"),
                        TabAction::Reset,
                        true,
                        String::new(),
                    ),
                    (
                        language.pick("リセットしてクリア", "Reset and clear"),
                        TabAction::ResetAndClear,
                        true,
                        String::new(),
                    ),
                ];
                for (label, action, enabled, key) in actions {
                    let button = egui::Button::new(label).shortcut_text(key);
                    if ui.add_enabled(enabled, button).clicked() {
                        self.tab_action = Some((item.id, action));
                    }
                }
                let pin = if item.pinned {
                    language.pick("ピン留めを外す", "Unpin tab")
                } else {
                    language.pick("タブをピン留め", "Pin tab")
                };
                if ui.button(pin).clicked() {
                    commands.push(Command::TogglePin(item.id));
                }
                if ui
                    .button(language.pick("タイトルを設定", "Set title"))
                    .clicked()
                {
                    self.rename = Some(Rename {
                        id: item.id,
                        value: item.label.clone(),
                        focused: false,
                    });
                }
                let others =
                    egui::Button::new(language.pick("他のタブを閉じる", "Close other tabs"));
                let closable = items.iter().any(|t| t.id != item.id && !t.pinned);
                if ui.add_enabled(closable, others).clicked() {
                    commands.push(Command::CloseOthers(item.id));
                }
                if ui
                    .button(language.pick("タブを閉じる", "Close tab"))
                    .clicked()
                {
                    commands.push(Command::CloseTab(item.id));
                }
                self.shell_items(ui, shells);
            });

            let close = Rect::from_min_max(pos2(rect.right() - HEIGHT, rect.top()), rect.max);
            let text = Rect::from_min_max(rect.min + vec2(8.0, 0.0), close.left_bottom());
            ui.painter_at(text).text(
                text.left_center(),
                Align2::LEFT_CENTER,
                &item.label,
                FontId::proportional(13.0),
                TEXT,
            );
            if item.pinned {
                // 誤って閉じないように, 閉じるボタンの代わりに, ピンを出す
                ui.painter().text(
                    close.center(),
                    Align2::CENTER_CENTER,
                    "📌",
                    FontId::proportional(12.0),
                    TEXT,
                );
            } else if button(ui, close, id.with("close"), "×").clicked() {
                commands.push(Command::CloseTab(item.id));
            }
        }

        let end = rects.last().map_or(bar.left(), |rect| rect.right());
        let square = vec2(HEIGHT, HEIGHT);
        let new = Rect::from_min_size(pos2(end, bar.top()), square);
        let response = button(ui, new, Id::unique("new-tab"), "+");
        if response.clicked() {
            commands.push(Command::NewTab);
        }
        if !shells.tabs.is_empty() {
            response.context_menu(|ui| self.shell_items(ui, shells));
        }
        let menu = Rect::from_min_size(pos2(used.right() - HEIGHT, bar.top()), square);
        if self.own_frame {
            let grip = Rect::from_min_max(new.right_top(), menu.left_bottom());
            window_frame::drag_area(ui, grip);
            window_frame::buttons(ui, bar);
        }
        let response = button(ui, menu, Id::unique("app-menu"), "≡");
        Popup::menu(&response).show(|ui| {
            if ui.button(language.pick("新しいタブ", "New tab")).clicked() {
                commands.push(Command::NewTab);
            }
            if ui
                .button(language.pick("新しいウィンドウ", "New window"))
                .clicked()
            {
                self.window_requested = true;
            }
            let history = language.pick("クリップボードの履歴", "Clipboard history");
            if ui.button(history).clicked() {
                self.history_requested = true;
            }
            let log = if logging {
                language.pick("ログを停止", "Stop logging")
            } else {
                language.pick("ログを開始", "Start logging")
            };
            if ui.button(log).clicked() {
                self.log_toggled = true;
            }
            let check = language.pick("更新を確認", "Check for updates");
            if ui.button(check).clicked() {
                self.check_requested = true;
            }
            let about = language.pick(format!("{NAME} について"), format!("About {NAME}"));
            if ui.button(about).clicked() {
                self.about_requested = true;
            }
        });
        commands
    }

    /// 右クリックのメニューに, シェルを選んで新しいタブを開く項目と, 管理者のウィンドウを開く項目を出す.
    fn shell_items(&mut self, ui: &mut Ui, shells: &ShellMenu) {
        for shell in &shells.tabs {
            if ui
                .button(self.language.pick(
                    format!("{} で新しいタブ", shell.label),
                    format!("New tab with {}", shell.label),
                ))
                .clicked()
            {
                self.shell_requested = Some(shell.value.clone());
            }
        }
        if !shells.admin.is_empty() {
            ui.separator();
        }
        for shell in &shells.admin {
            if ui
                .button(self.language.pick(
                    format!("管理者として {} を開く", shell.label),
                    format!("Open {} as administrator", shell.label),
                ))
                .clicked()
            {
                self.admin_requested = Some(shell.value.clone());
            }
        }
    }
}

/// 名前の入力欄を表示する. Enter か, ほかを押すと決め, Esc でやめる.
///
/// # Returns
///
/// 入力を終えたら `true`.
fn edit(ui: &mut Ui, rect: Rect, rename: &mut Rename, commands: &mut Vec<Command>) -> bool {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect.shrink(2.0)));
    let mut output = TextEdit::singleline(&mut rename.value)
        .desired_width(f32::INFINITY)
        .show(&mut child);
    let response = output.response;
    if !rename.focused {
        rename.focused = true;
        response.request_focus();
        let end = CCursor::new(rename.value.chars().count());
        let all = CCursorRange::two(CCursor::new(0), end);
        output.state.cursor.set_char_range(Some(all));
        output.state.store(ui.ctx(), response.id);
    } else if response.lost_focus() {
        if !ui.input(|i| i.key_pressed(Key::Escape)) {
            commands.push(Command::Rename(rename.id, rename.value.clone()));
        }
        return true;
    }
    false
}

/// フォーカスを受け取らないボタン.
pub(crate) fn button(ui: &mut Ui, rect: Rect, id: Id, text: &str) -> egui::Response {
    let response = ui.interact(rect, id, Sense::CLICK);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink(4.0), 3.0, Color32::from_gray(80));
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(16.0),
        TEXT,
    );
    response
}
