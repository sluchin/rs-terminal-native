//! 端末の状態. 制御文字の解釈は `alacritty_terminal` が行う.

use std::sync::mpsc::{channel, Receiver, Sender};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;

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
}

/// 画面に表示する内容.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Screen {
    /// 空白でない文字.
    pub cells: Vec<Cell>,
    /// カーソルの位置 (行, 桁).
    pub cursor: (usize, usize),
    /// カーソルを表示するかどうか.
    pub cursor_visible: bool,
}

/// 端末から届く出来事を, 後で取り出せるように送るもの.
struct Listener(Sender<Event>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // 受け取る側は Terminal が持つので, 端末があるあいだは失敗しない
        let _ = self.0.send(event);
    }
}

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
            term: Term::new(Config::default(), &size, Listener(sender)),
            parser: Processor::new(),
            events,
            title: None,
        }
    }

    /// プログラムの出力を反映します.
    ///
    /// # Returns
    ///
    /// プログラムへ返す応答 (カーソルの位置の問い合わせへの返事など). 無ければ空.
    pub fn advance(&mut self, bytes: &[u8]) -> String {
        self.parser.advance(&mut self.term, bytes);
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

    /// 矢印キーを, アプリケーションカーソルモードの形で送るかどうか.
    pub fn app_cursor(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    /// 画面に表示する内容を返します.
    pub fn screen(&self) -> Screen {
        let content = self.term.renderable_content();
        let offset = content.display_offset as i32;
        let cursor = content.cursor.point;
        let cells = content
            .display_iter
            .filter(|cell| {
                !cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            })
            .filter(|cell| cell.c != ' ' && cell.c != '\t')
            .map(|cell| {
                let mut text = String::from(cell.c);
                text.extend(cell.zerowidth().into_iter().flatten());
                Cell {
                    row: (cell.point.line.0 + offset).max(0) as usize,
                    col: cell.point.column.0,
                    text,
                    wide: cell.flags.contains(Flags::WIDE_CHAR),
                }
            })
            .collect();
        Screen {
            cells,
            cursor: ((cursor.line.0 + offset).max(0) as usize, cursor.column.0),
            cursor_visible: content.mode.contains(TermMode::SHOW_CURSOR),
        }
    }
}
