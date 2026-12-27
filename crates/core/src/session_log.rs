//! 端末の出力を, ファイルへ記録します (ログの記録).
//!
//! 出力は, そのまま (制御文字を含む), または, 制御文字を除いた文字だけで書く. 行の頭に, 時刻を付けることもできる.

use crate::language::Language;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

/// 行の頭に付ける時刻の文字列を作る関数.
pub type Clock = Box<dyn Fn() -> String + Send>;

/// 行の頭に付ける時刻 (`[2026-12-14 09:30:00] `) を作ります.
pub fn local_timestamp() -> String {
    chrono::Local::now()
        .format("[%Y-%m-%d %H:%M:%S] ")
        .to_string()
}

/// 保存の画面に最初に出す, ログのファイルの名前を作ります.
pub fn default_name() -> String {
    chrono::Local::now()
        .format("rs-terminal-native-%Y%m%d-%H%M%S.log")
        .to_string()
}

/// [`PlainFilter`] の状態.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    /// ふつうの文字.
    #[default]
    Text,
    /// ESC の直後.
    Escape,
    /// CSI (`ESC [`) の途中. 終わりの文字 (`@` から `~`) まで.
    Csi,
    /// OSC (`ESC ]`) の途中. BEL か `ESC \` まで.
    Osc,
    /// OSC の途中で ESC が来た直後 (`ESC \` の終わりを待つ).
    OscEscape,
    /// DCS, SOS, PM, APC (`ESC P` など) の途中. `ESC \` まで (BEL では終わらない).
    Control,
    /// 文字集合の指定 (`ESC (` など) の直後. 1 文字で終わる.
    Charset,
}

/// ESC の次の文字から, 状態を決めます.
fn after_escape(c: char) -> State {
    match c {
        '\x1b' => State::Escape,
        '[' => State::Csi,
        ']' => State::Osc,
        'P' | 'X' | '^' | '_' => State::Control,
        '(' | ')' | '*' | '+' | '#' | '%' => State::Charset,
        _ => State::Text,
    }
}

/// 出力から, 制御文字とエスケープシーケンスを取り除くもの. 出力が途中で切れても, 状態を持ち越す.
#[derive(Debug, Default)]
pub struct PlainFilter {
    state: State,
}

impl PlainFilter {
    /// 文字列から, エスケープシーケンスと, 改行とタブ以外の制御文字を取り除きます.
    pub fn feed(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            // CAN と SUB は, どのシーケンスも中断する
            if matches!(c, '\x18' | '\x1a') {
                self.state = State::Text;
                continue;
            }
            self.state = match self.state {
                State::Text => {
                    if c == '\n' || c == '\t' || !c.is_control() {
                        out.push(c);
                    }
                    if c == '\x1b' {
                        State::Escape
                    } else {
                        State::Text
                    }
                }
                State::Escape => after_escape(c),
                State::Csi if ('@'..='~').contains(&c) => State::Text,
                State::Csi => State::Csi,
                State::Osc => match c {
                    '\x07' => State::Text,
                    '\x1b' => State::OscEscape,
                    _ => State::Osc,
                },
                State::Control if c == '\x1b' => State::OscEscape,
                State::Control => State::Control,
                State::OscEscape if c == '\\' => State::Text,
                // `ESC \` でなければ, ESC から新しいシーケンスが始まっている
                State::OscEscape => after_escape(c),
                State::Charset => State::Text,
            };
        }
        out
    }
}

/// 行の頭に, 時刻を付けるもの. 出力が行の途中で切れても, 行の頭かどうかを持ち越す.
struct Stamper {
    clock: Clock,
    at_line_start: bool,
}

impl Stamper {
    /// 行の頭の文字の前に, 時刻を足します.
    fn apply(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if self.at_line_start {
                out.push_str(&(self.clock)());
            }
            out.push(c);
            self.at_line_start = c == '\n';
        }
        out
    }
}

/// 1 つの画面の記録.
pub struct SessionLog {
    writer: Box<dyn Write + Send>,
    filter: Option<PlainFilter>,
    stamper: Option<Stamper>,
}

impl SessionLog {
    /// 記録を作ります.
    ///
    /// # Arguments
    ///
    /// * `writer` - 書き出し先.
    /// * `plain` - true なら, 制御文字を取り除く.
    /// * `clock` - 行の頭に付ける時刻を作る関数. [`None`] なら, 付けない.
    pub fn new(writer: Box<dyn Write + Send>, plain: bool, clock: Option<Clock>) -> Self {
        Self {
            writer,
            filter: plain.then(PlainFilter::default),
            stamper: clock.map(|clock| Stamper {
                clock,
                at_line_start: true,
            }),
        }
    }

    /// 端末の出力を書きます.
    ///
    /// # Errors
    ///
    /// 書けなかったとき.
    pub fn write_output(&mut self, text: &str) -> std::io::Result<()> {
        let mut text = match &mut self.filter {
            Some(filter) => filter.feed(text),
            None => text.to_string(),
        };
        if let Some(stamper) = &mut self.stamper {
            text = stamper.apply(&text);
        }
        self.writer.write_all(text.as_bytes())?;
        self.writer.flush()
    }
}

/// ログのファイルを開きます.
///
/// # Arguments
///
/// * `path` - ファイルの場所. 無ければ作る.
/// * `append` - true なら, 末尾に足す. false なら, 中身を消して書く.
///
/// # Errors
///
/// 開けなかったとき, その理由.
pub fn open_log_file(path: &Path, append: bool, language: Language) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.create(true);
    if append {
        options.append(true);
    } else {
        options.write(true).truncate(true);
    }
    options.open(path).map_err(|error| {
        let path = path.display();
        language.pick(
            format!("ログのファイルを開けません ({path}): {error}"),
            format!("Could not open the log file ({path}): {error}"),
        )
    })
}
