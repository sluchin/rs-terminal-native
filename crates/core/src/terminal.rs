//! 端末の状態. 制御文字の解釈は `alacritty_terminal` が行う.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll as GridScroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::{self, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};
use alacritty_terminal::vte::ansi::{CursorShape as AnsiCursorShape, CursorStyle};

use crate::colors::{dim, resolve, Rgb, Theme};
use crate::link;
use crate::mouse_report::{Format, Tracking};
use crate::search::{self, Find, Options};

/// 端末の大きさ (文字の数).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// 桁数.
    pub cols: u16,
    /// 行数.
    pub rows: u16,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.cols)
    }
}

/// 表示する位置の移動.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    /// 行の数だけ移動する. 正の数は, 過去の方へ.
    Lines(i32),
    /// 1 画面分, 過去の方へ.
    PageUp,
    /// 1 画面分, 新しい方へ.
    PageDown,
    /// 最新の行へ.
    Bottom,
}

/// ダブルクリックで単語を選ぶときの区切り (xterm.js の既定と同じ).
const WORD_SEPARATORS: &str = " ()[]{}',\"`\t";

/// 画面の上の位置.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// 表示している行 (0 から).
    pub row: usize,
    /// 桁 (0 から).
    pub col: usize,
    /// 文字の右半分かどうか.
    pub right: bool,
}

/// 選ぶ単位.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// 文字.
    Char,
    /// 単語.
    Word,
    /// 行.
    Line,
}

/// 選んでいる範囲のうち, 1 行分.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// 表示している行.
    pub row: usize,
    /// 始めの桁.
    pub start: usize,
    /// 終わりの桁 (この桁も含む).
    pub end: usize,
}

/// 入力の変換に使う, 端末の状態.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modes {
    /// アプリケーションカーソルモード (矢印キーを, その形で送る).
    pub app_cursor: bool,
    /// 別の画面 (`vim`, `less` など) を表示している. 履歴は無い.
    pub alt_screen: bool,
    /// 別の画面では, ホイールの操作を矢印キーにして送る.
    pub alt_scroll: bool,
    /// 貼り付けた文字列を, 目印で挟んで送る (bracketed paste).
    pub bracketed_paste: bool,
    /// プログラムが知らせてほしいマウスの操作. 要求していなければ [`None`].
    pub mouse: Option<Tracking>,
    /// マウスの操作を知らせる形式.
    pub mouse_format: Format,
}

/// 画面の 1 文字.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// 行 (0 から).
    pub row: usize,
    /// 桁 (0 から).
    pub col: usize,
    /// 文字. 結合文字があれば, 後ろに続く.
    pub text: String,
    /// 2 桁を使う文字かどうか.
    pub wide: bool,
    /// 文字の色.
    pub fg: Rgb,
    /// 背景の色. 画面の背景と同じでよければ [`None`].
    pub bg: Option<Rgb>,
    /// 太字.
    pub bold: bool,
    /// 斜体.
    pub italic: bool,
    /// 下線.
    pub underline: Underline,
    /// 取り消し線.
    pub strikeout: bool,
}

/// 下線の種類.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Underline {
    /// 無し.
    #[default]
    None,
    /// 1 本 (波線, 点線, 破線も, 1 本の線で表示する).
    Single,
    /// 2 本.
    Double,
}

/// プログラムが指定するカーソルの形.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    /// 文字全体を塗る.
    #[default]
    Block,
    /// 下線.
    Underline,
    /// 文字の左の縦線.
    Beam,
}

/// 画面に表示する内容.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Screen {
    /// 背景の色.
    pub background: Rgb,
    /// 指定の無い文字の色.
    pub foreground: Rgb,
    /// 表示するものがある文字 (空白でも, 背景の色や線があれば含む).
    pub cells: Vec<Cell>,
    /// カーソルの位置 (行, 桁).
    pub cursor: (usize, usize),
    /// カーソルを表示するかどうか.
    pub cursor_visible: bool,
    /// カーソルの形.
    pub cursor_shape: CursorShape,
    /// カーソルが点滅するかどうか.
    pub cursor_blinking: bool,
    /// 表示している行数.
    pub rows: usize,
    /// 履歴の行数.
    pub history: usize,
    /// 最新の行から, さかのぼっている行数.
    pub offset: usize,
    /// 選んでいる範囲 (行ごと).
    pub selection: Vec<Span>,
}

/// 端末から届く出来事を, 後で取り出せるように送るもの.
struct Listener(Sender<Event>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // 受け取る側は Terminal が持つので, 端末があるあいだは失敗しない
        let _ = self.0.send(event);
    }
}

/// 指定しないときの, さかのぼって見られる行数.
const SCROLLBACK: usize = 10_000;

/// 端末の動作の設定.
fn config(scrollback: usize) -> Config {
    Config {
        // rs-terminal に合わせて, 指定が無ければ点滅する塊にする
        default_cursor_style: CursorStyle {
            shape: AnsiCursorShape::Block,
            blinking: true,
        },
        scrolling_history: scrollback,
        semantic_escape_chars: WORD_SEPARATORS.to_string(),
        ..Config::default()
    }
}

/// 「リセット」で端末に与える指示. 順に, スクロールする範囲 (カーソルの位置は保つ), 文字集合,
/// 色と属性, カーソルの表示, マウスとフォーカスの通知, 貼り付けの囲み, 矢印とテンキー, 原点, 挿入,
/// 折り返し, 代替画面.
const RESET: &[u8] = b"\x1b7\x1b[r\x1b8\x1b(B\x1b)B\x0f\x1b[0m\x1b[?25h\
\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1005l\x1b[?1006l\x1b[?2004l\
\x1b[?1l\x1b>\x1b[?6l\x1b[4l\x1b[?7h\x1b[?1049l";

/// 端末.
pub struct Terminal {
    term: Term<Listener>,
    parser: Processor,
    events: Receiver<Event>,
    title: Option<String>,
}

impl Terminal {
    /// 指定した大きさの, 空の端末を作ります.
    pub fn new(size: Size) -> Self {
        let (sender, events) = channel();
        Self {
            term: Term::new(config(SCROLLBACK), &size, Listener(sender)),
            parser: Processor::new(),
            events,
            title: None,
        }
    }

    /// 文字列を探して, 一致した箇所を選びます.
    ///
    /// # Returns
    ///
    /// 見つかったかどうか.
    ///
    /// # Errors
    ///
    /// 正規表現が正しくないとき.
    pub fn search(&mut self, query: &str, options: Options, find: Find) -> Result<bool, String> {
        search::search(&mut self.term, query, options, find)
    }

    /// さかのぼって見られる行数を変えます.
    pub fn set_scrollback(&mut self, lines: u32) {
        self.term.set_options(config(lines as usize));
    }

    /// プログラムの出力を反映します.
    ///
    /// # Returns
    ///
    /// プログラムへ返す応答 (カーソルの位置の問い合わせへの返事など). 無ければ空.
    pub fn advance(&mut self, bytes: &[u8]) -> String {
        // 同期更新の期限が過ぎていれば, ためた出力を先に反映する
        if self.sync_remaining() == Some(Duration::ZERO) {
            self.parser.stop_sync(&mut self.term);
        }
        self.parser.advance(&mut self.term, bytes);
        self.drain_events()
    }

    /// 同期更新 (`ESC [?2026h`) で出力をためていれば, 反映するまでの残りの時間.
    pub fn sync_remaining(&self) -> Option<Duration> {
        let deadline = self.parser.sync_timeout().sync_timeout()?;
        Some(deadline.saturating_duration_since(Instant::now()))
    }

    /// 期限を過ぎた同期更新を終えて, ためた出力を反映します.
    /// 終わりの指示が届かないと, 画面が変わらないままになるので, 描く前に呼びます.
    ///
    /// # Returns
    ///
    /// プログラムへ返す応答. 無ければ空.
    pub fn flush_sync(&mut self) -> String {
        if self.sync_remaining() != Some(Duration::ZERO) {
            return String::new();
        }
        self.parser.stop_sync(&mut self.term);
        self.drain_events()
    }

    /// 端末から届いた出来事を取り出して, プログラムへ返す応答をまとめる.
    fn drain_events(&mut self) -> String {
        let mut replies = String::new();
        for event in self.events.try_iter() {
            match event {
                Event::PtyWrite(text) => replies.push_str(&text),
                Event::Title(title) => self.title = Some(title),
                Event::ResetTitle => self.title = None,
                _ => {}
            }
        }
        replies
    }

    /// 大きさを変えます.
    pub fn resize(&mut self, size: Size) {
        self.term.resize(size);
    }

    /// プログラムが指定したタイトル.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// 入力の変換に使う状態.
    pub fn modes(&self) -> Modes {
        let mode = self.term.mode();
        let mouse = if mode.contains(TermMode::MOUSE_MOTION) {
            Some(Tracking::Motion)
        } else if mode.contains(TermMode::MOUSE_DRAG) {
            Some(Tracking::Drag)
        } else {
            mode.contains(TermMode::MOUSE_REPORT_CLICK)
                .then_some(Tracking::Click)
        };
        let mouse_format = if mode.contains(TermMode::SGR_MOUSE) {
            Format::Sgr
        } else if mode.contains(TermMode::UTF8_MOUSE) {
            Format::Utf8
        } else {
            Format::Normal
        };
        Modes {
            mouse,
            mouse_format,
            app_cursor: mode.contains(TermMode::APP_CURSOR),
            alt_screen: mode.contains(TermMode::ALT_SCREEN),
            alt_scroll: mode.contains(TermMode::ALTERNATE_SCROLL),
            bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        }
    }

    /// 表示する位置を移動します. さかのぼっている間に出力があっても, 表示する行は変わりません.
    pub fn scroll(&mut self, scroll: Scroll) {
        self.term.scroll_display(match scroll {
            Scroll::Lines(lines) => GridScroll::Delta(lines),
            Scroll::PageUp => GridScroll::PageUp,
            Scroll::PageDown => GridScroll::PageDown,
            Scroll::Bottom => GridScroll::Bottom,
        });
    }

    /// 画面の位置を, 履歴も含めた位置にします.
    fn point(&self, position: Position) -> (Point, Side) {
        let offset = self.term.grid().display_offset();
        let line = position.row as i32 - offset as i32;
        let side = if position.right {
            Side::Right
        } else {
            Side::Left
        };
        (Point::new(Line(line), Column(position.col)), side)
    }

    /// 画面の位置にある, http と https のリンクの URL. 無ければ [`None`].
    pub fn link_at(&self, position: Position) -> Option<String> {
        link::at(&self.term, self.point(position).0)
    }

    /// 文字を選び始めます. 選んでいた範囲は, 解除します.
    pub fn start_selection(&mut self, position: Position, unit: Unit) {
        let (point, side) = self.point(position);
        let kind = match unit {
            Unit::Char => SelectionType::Simple,
            Unit::Word => SelectionType::Semantic,
            Unit::Line => SelectionType::Lines,
        };
        self.term.selection = Some(Selection::new(kind, point, side));
    }

    /// 選ぶ範囲を, 指定した位置まで広げます. 選び始めていなければ, その位置から選び始めます
    /// (マウスを要求するプログラムの上で, Shift を押してドラッグするとき).
    pub fn extend_selection(&mut self, position: Position) {
        let (point, side) = self.point(position);
        match self.term.selection.as_mut() {
            Some(selection) => selection.update(point, side),
            None => self.start_selection(position, Unit::Char),
        }
    }

    /// スクロールバックを含む全ての文字を選びます. 末尾の空の行は, 含めません.
    pub fn select_all(&mut self) {
        let grid = self.term.grid();
        let top = grid.topmost_line();
        let mut bottom = grid.bottommost_line();
        while bottom > top && grid[bottom].is_clear() {
            bottom -= 1;
        }
        let start = Point::new(top, Column(0));
        let end = Point::new(bottom, grid.last_column());
        let mut selection = Selection::new(SelectionType::Lines, start, Side::Left);
        selection.update(end, Side::Right);
        self.term.selection = Some(selection);
    }

    /// 選択を解除します.
    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    /// 範囲を選んでいるかどうか. 文字列は作らないので, 毎回の描画で調べても軽い.
    pub fn has_selection(&self) -> bool {
        self.term.selection.as_ref().is_some_and(|s| !s.is_empty())
    }

    /// 画面の文字を残して, プログラムが変えた状態を元に戻します.
    /// バイナリを表示して字が化けたときや, マウスの通知が残ったときに使います.
    pub fn reset(&mut self) {
        self.parser.stop_sync(&mut self.term);
        self.advance(RESET);
    }

    /// 状態を元に戻して, 画面とスクロールバックを消します.
    pub fn reset_and_clear(&mut self) {
        self.parser.stop_sync(&mut self.term);
        self.advance(b"\x1bc");
        self.clear_selection();
    }

    /// 選んでいる文字列. 何も選んでいなければ [`None`].
    pub fn selected_text(&self) -> Option<String> {
        self.term
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    /// 画面に表示する内容を返します.
    ///
    /// # Arguments
    ///
    /// * `theme` - 指定の無い文字と背景の色.
    pub fn screen(&self, theme: Theme) -> Screen {
        let content = self.term.renderable_content();
        let offset = content.display_offset as i32;
        let cursor = content.cursor.point;
        let cursor_row = (cursor.line.0 + offset).max(0) as usize;
        let rows = self.term.screen_lines();
        let history = self.term.grid().history_size();
        let display_offset = content.display_offset;
        let last_column = self.term.columns() - 1;
        let selection = content.selection.map_or_else(Vec::new, |range| {
            (0..rows)
                .filter_map(|row| {
                    let line = Line(row as i32 - offset);
                    (range.start.line..=range.end.line)
                        .contains(&line)
                        .then(|| Span {
                            row,
                            start: if line == range.start.line {
                                range.start.column.0
                            } else {
                                0
                            },
                            end: if line == range.end.line {
                                range.end.column.0
                            } else {
                                last_column
                            },
                        })
                })
                .collect()
        });
        let cells = content
            .display_iter
            .filter(|cell| {
                !cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            })
            .filter_map(|cell| {
                let row = (cell.point.line.0 + offset).max(0) as usize;
                styled(cell.cell, row, cell.point.column.0, content.colors, theme)
            })
            .collect();
        Screen {
            foreground: theme.foreground,
            background: resolve(
                Color::Named(NamedColor::Background),
                false,
                content.colors,
                theme,
            ),
            cells,
            cursor: (cursor_row, cursor.column.0),
            cursor_shape: match content.cursor.shape {
                AnsiCursorShape::Underline => CursorShape::Underline,
                AnsiCursorShape::Beam => CursorShape::Beam,
                _ => CursorShape::Block,
            },
            cursor_blinking: self.term.cursor_style().blinking,
            // さかのぼって, 画面の下に外れたカーソルは, 表示しない
            cursor_visible: content.mode.contains(TermMode::SHOW_CURSOR) && cursor_row < rows,
            rows,
            history,
            offset: display_offset,
            selection,
        }
    }
}

/// 端末の 1 文字を, 表示する形にします. 表示するものが無ければ [`None`].
fn styled(
    cell: &cell::Cell,
    row: usize,
    col: usize,
    colors: &Colors,
    theme: Theme,
) -> Option<Cell> {
    let flags = cell.flags;
    let bold = flags.contains(Flags::BOLD);
    let mut fg = resolve(cell.fg, bold, colors, theme);
    let mut bg = resolve(cell.bg, false, colors, theme);
    if flags.contains(Flags::DIM) {
        fg = dim(fg);
    }
    if flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    let background = resolve(Color::Named(NamedColor::Background), false, colors, theme);
    let bg = (bg != background).then_some(bg);
    let underline = if flags.contains(Flags::DOUBLE_UNDERLINE) {
        Underline::Double
    } else if flags.intersects(Flags::ALL_UNDERLINES) {
        Underline::Single
    } else {
        Underline::None
    };
    let strikeout = flags.contains(Flags::STRIKEOUT);
    let blank = cell.c == ' ' || cell.c == '\t' || flags.contains(Flags::HIDDEN);
    if blank && bg.is_none() && underline == Underline::None && !strikeout {
        return None;
    }
    let mut text = String::new();
    if !blank {
        text.push(cell.c);
        text.extend(cell.zerowidth().into_iter().flatten());
    }
    Some(Cell {
        row,
        col,
        text,
        wide: flags.contains(Flags::WIDE_CHAR),
        fg,
        bg,
        bold,
        italic: flags.contains(Flags::ITALIC),
        underline,
        strikeout,
    })
}
