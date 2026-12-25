//! 画面内の検索の入力欄を表示します.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{pos2, vec2, Color32, Id, Key, Rect, Sense, TextEdit, Ui, UiBuilder};
use rs_terminal_native_core::search::{Find, Options};
use rs_terminal_native_core::terminal::Terminal;

use crate::tabbar::{self, HEIGHT};

/// 入力欄全体の幅.
pub const WIDTH: f32 = 360.0;
/// 背景の色.
const BACKGROUND: Color32 = Color32::from_rgb(45, 45, 45);
/// 有効な切り替えの色.
const ON: Color32 = Color32::from_rgb(36, 114, 200);
/// 正規表現が正しくないときの文字の色.
const INVALID: Color32 = Color32::from_rgb(239, 41, 41);

/// 画面の中の, 入力欄の範囲 (右上).
pub fn rect(pane: Rect) -> Rect {
    let width = WIDTH.min(pane.width());
    Rect::from_min_size(pos2(pane.right() - width, pane.top()), vec2(width, HEIGHT))
}

/// 画面ごとの検索の状態. 閉じても, 入力した文字列は残す.
#[derive(Debug, Default)]
pub struct SearchBar {
    open: bool,
    query: String,
    options: Options,
    /// 入力欄が, キー入力を受けているか.
    focused: bool,
    /// 次の描画で, 入力欄にフォーカスを移す.
    wants_focus: bool,
    invalid: bool,
}

impl SearchBar {
    /// 表示しているかどうか.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 入力欄がキー入力を受けているかどうか.
    pub fn focused(&self) -> bool {
        self.open && self.focused
    }

    /// 入力欄を開いて, 文字列を全て選びます.
    pub fn open(&mut self) {
        self.open = true;
        self.focused = true;
        self.wants_focus = true;
    }

    /// 入力欄を閉じる. 一致した箇所は, 選んだままにする.
    fn close(&mut self) {
        self.open = false;
        self.focused = false;
    }

    /// 探して, 正規表現の誤りを覚える.
    fn find(&mut self, terminal: &mut Terminal, find: Find) {
        self.invalid = terminal.search(&self.query, self.options, find).is_err();
    }

    /// 開いていれば描いて, 操作を行います.
    ///
    /// # Arguments
    ///
    /// * `ui` - 描く先.
    /// * `id` - 画面の番号.
    /// * `pane` - 画面の範囲.
    /// * `terminal` - 探す端末.
    pub fn show(&mut self, ui: &mut Ui, id: u64, pane: Rect, terminal: &mut Terminal) {
        if !self.open {
            return;
        }
        let bar = rect(pane);
        ui.painter().rect_filled(bar, 0.0, BACKGROUND);
        let buttons = ["Aa", ".*", "↑", "↓", "×"];
        let left = bar.right() - HEIGHT * buttons.len() as f32;
        self.input(
            ui,
            id,
            Rect::from_min_max(bar.min, pos2(left, bar.bottom())),
            terminal,
        );
        for (index, text) in buttons.into_iter().enumerate() {
            let x = left + HEIGHT * index as f32;
            let rect = Rect::from_min_size(pos2(x, bar.top()), vec2(HEIGHT, HEIGHT));
            if (index == 0 && self.options.case_sensitive) || (index == 1 && self.options.regex) {
                ui.painter().rect_filled(rect.shrink(2.0), 3.0, ON);
            }
            let button = tabbar::button(ui, rect, Id::unique(("search", id, index)), text);
            if !button.clicked() {
                continue;
            }
            self.wants_focus = true;
            match index {
                0 => self.options.case_sensitive = !self.options.case_sensitive,
                1 => self.options.regex = !self.options.regex,
                2 => self.find(terminal, Find::Previous),
                3 => self.find(terminal, Find::Next),
                _ => self.close(),
            }
            // 区別の設定を変えたら, 探し直す
            if index < 2 && !self.query.is_empty() {
                self.find(terminal, Find::Next);
            }
        }
        if self.wants_focus {
            ui.ctx().request_repaint();
        }
    }

    /// 文字列の入力欄.
    fn input(&mut self, ui: &mut Ui, id: u64, rect: Rect, terminal: &mut Terminal) {
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect.shrink(3.0)));
        let color = self.invalid.then_some(INVALID);
        let mut edit = TextEdit::singleline(&mut self.query)
            .id(Id::unique(("search-input", id)))
            .desired_width(f32::INFINITY);
        if let Some(color) = color {
            edit = edit.text_color(color);
        }
        let mut output = edit.show(&mut child);
        let response = output.response;
        if response.changed() {
            self.find(terminal, Find::Incremental);
        }
        let (enter, escape, shift) = ui.input(|i| {
            (
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
                i.modifiers.shift,
            )
        });
        if response.lost_focus() && escape {
            self.close();
            return;
        }
        if response.lost_focus() && enter {
            let find = if shift { Find::Previous } else { Find::Next };
            self.find(terminal, find);
            response.request_focus();
        }
        if self.wants_focus {
            self.wants_focus = false;
            response.request_focus();
            let end = CCursor::new(self.query.chars().count());
            let all = CCursorRange::two(CCursor::new(0), end);
            output.state.cursor.set_char_range(Some(all));
            output.state.store(ui.ctx(), response.id);
        }
        self.focused = response.has_focus();
        ui.interact(rect, Id::unique(("search-area", id)), Sense::HOVER);
    }
}
