//! 貼り付けの履歴のウィンドウ. 閉じるまで出したままにする.

use std::collections::BTreeSet;

use eframe::egui::{
    self, Button, Event, Key, Modifiers, ScrollArea, TextEdit, Ui, ViewportBuilder, ViewportId,
};
use rs_terminal_native_core::language::Language;

/// 一覧に出す, 1 つの項目の最大の文字数.
const PREVIEW_LENGTH: usize = 200;

/// ウィンドウの番号.
pub fn viewport() -> ViewportId {
    ViewportId::from_hash_of("paste-history")
}

/// ウィンドウの作り方. ほかのウィンドウの後ろに隠れないように, 手前に置く (Wayland では効かない).
///
/// # Arguments
///
/// * `language` - 画面の言語.
/// * `ascii_title` - タイトルを英語にするかどうか. Wayland のタイトルバーは, 日本語が豆腐になる
///   ことがある (タイトル用のフォントに無い字を, ほかのフォントで補わないため).
pub fn builder(language: Language, ascii_title: bool) -> ViewportBuilder {
    let title = if ascii_title {
        "Paste history"
    } else {
        language.pick("貼り付けの履歴", "Paste history")
    };
    ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([420.0, 480.0])
        .with_always_on_top()
}

/// ウィンドウの操作.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// 端末に貼り付ける.
    Paste(String),
    /// 履歴に足す.
    Add(String),
    /// 履歴から消す.
    Remove(Vec<String>),
    /// 履歴を全て消す.
    Clear,
    /// クリップボードを, 入力欄へ読む.
    Read,
    /// 貼り付けを記録するかどうかを変える.
    Record(bool),
    /// ウィンドウを閉じる.
    Close,
}

/// ウィンドウの状態.
#[derive(Debug, Default)]
pub struct HistoryWindow {
    /// 新しい順の履歴.
    pub entries: Vec<String>,
    /// 入力欄の文字列.
    pub draft: String,
    /// 貼り付けを記録するかどうか.
    pub recording: bool,
    checked: BTreeSet<String>,
    /// キーで選んでいる位置 (履歴, 定型文の順に数える).
    cursor: usize,
}

/// 1 行で表示する形.
fn preview(text: &str) -> String {
    let line = text.replace("\r\n", "↵").replace('\n', "↵");
    line.chars().take(PREVIEW_LENGTH).collect()
}

impl HistoryWindow {
    /// チェックを付けた項目.
    fn selected(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|entry| self.checked.contains(*entry))
            .cloned()
            .collect()
    }

    /// キーの操作. 入力欄を使っている間の矢印などは, 文字の編集に使う.
    fn keys(&mut self, ui: &Ui, defaults: &[String], typing: bool, requests: &mut Vec<Request>) {
        let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(Modifiers::NONE, Key::Escape) {
            requests.push(Request::Close);
        }
        if typing {
            return;
        }
        let count = self.entries.len() + defaults.len();
        let down = pressed(Modifiers::NONE, Key::ArrowDown) || pressed(Modifiers::CTRL, Key::N);
        let up = pressed(Modifiers::NONE, Key::ArrowUp) || pressed(Modifiers::CTRL, Key::P);
        self.cursor = (self.cursor + usize::from(down))
            .saturating_sub(usize::from(up))
            .min(count.saturating_sub(1));
        if pressed(Modifiers::NONE, Key::Enter) {
            let item = self.entries.iter().chain(defaults).nth(self.cursor);
            requests.extend(item.cloned().map(Request::Paste));
        }
        if pressed(Modifiers::NONE, Key::Delete) {
            let mut targets = self.selected();
            if targets.is_empty() {
                targets.extend(self.entries.get(self.cursor).cloned());
            }
            if !targets.is_empty() {
                requests.push(Request::Remove(targets));
            }
        }
    }

    /// ウィンドウの中身を描いて, 行う操作を返します.
    ///
    /// # Arguments
    ///
    /// * `ui` - 描く先.
    /// * `language` - 画面の言語.
    /// * `defaults` - いつも出す定型の文字列.
    /// * `is_paste` - キーが, 貼り付けに割り当てたものかを返す関数.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        language: Language,
        defaults: &[String],
        is_paste: impl Fn(Key, Modifiers) -> bool,
    ) -> Vec<Request> {
        let mut requests = Vec::new();
        let draft_id = egui::Id::unique("paste-history-draft");
        let typing = ui.memory(|memory| memory.has_focus(draft_id));
        self.keys(ui, defaults, typing, &mut requests);
        if ui.input(|i| i.viewport().close_requested()) {
            requests.push(Request::Close);
        }

        egui::Frame::central_panel(ui.style()).show(ui, |ui| {
            let record = language.pick("貼り付けを記録する", "Record pastes");
            if ui.checkbox(&mut self.recording, record).changed() {
                requests.push(Request::Record(self.recording));
            }
            ui.separator();
            let height = (ui.available_height() - 110.0).max(60.0);
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.entries.is_empty() {
                        ui.label(language.pick("履歴はありません", "No history"));
                    }
                    for (index, entry) in self.entries.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let mut checked = self.checked.contains(entry);
                            if ui.checkbox(&mut checked, "").changed() && checked {
                                self.checked.insert(entry.clone());
                            } else if !checked {
                                self.checked.remove(entry);
                            }
                            let item = Button::selectable(index == self.cursor, preview(entry));
                            if ui.add(item.truncate()).clicked() {
                                requests.push(Request::Paste(entry.clone()));
                            }
                        });
                    }
                    if !defaults.is_empty() {
                        ui.separator();
                        ui.label(language.pick("定型文", "Fixed phrases"));
                    }
                    for (index, text) in defaults.iter().enumerate() {
                        let selected = self.entries.len() + index == self.cursor;
                        let item = Button::selectable(selected, preview(text));
                        if ui.add(item.truncate()).clicked() {
                            requests.push(Request::Paste(text.clone()));
                        }
                    }
                });
            ui.separator();
            let input = ui.add(
                TextEdit::multiline(&mut self.draft)
                    .id(draft_id)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(language.pick("追加する文字列", "Text to add")),
            );
            let paste_key = input.has_focus()
                && ui.input(|i| {
                    i.events.iter().any(|event| {
                        matches!(event, Event::Key { key, pressed: true, modifiers, .. }
                            if is_paste(*key, *modifiers))
                    })
                });
            if input.secondary_clicked() || paste_key {
                requests.push(Request::Read);
            }
            ui.horizontal(|ui| {
                let filled = !self.draft.trim().is_empty();
                let add = Button::new(language.pick("追加", "Add"));
                if ui.add_enabled(filled, add).clicked() {
                    requests.push(Request::Add(std::mem::take(&mut self.draft)));
                }
                let selected = self.selected();
                let delete = Button::new(language.pick("選択を削除", "Delete selected"));
                if ui.add_enabled(!selected.is_empty(), delete).clicked() {
                    requests.push(Request::Remove(selected));
                }
                let clear = Button::new(language.pick("全履歴を消去", "Clear all history"));
                if ui.add_enabled(!self.entries.is_empty(), clear).clicked() {
                    requests.push(Request::Clear);
                }
                if ui.button(language.pick("閉じる", "Close")).clicked() {
                    requests.push(Request::Close);
                }
            });
        });
        requests
    }
}
