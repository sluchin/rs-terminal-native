//! 設定ファイルを読み込みます.
//!
//! 項目は rs-terminal の `config.json` と同じ. 書いていない項目は, 既定値になる.
//! 場所は, rs-terminal と別の `<設定ディレクトリ>/rs-terminal-native/config.json`.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rs_pty::error::PtyError;
use rs_pty::shell::{resolve, MingwShell, Shell, MINGW_NAMES};
use serde::Deserialize;

use crate::colors::{Rgb, Theme};
use crate::language::Language;

/// 文字の大きさの下限.
pub const MIN_FONT_SIZE: u16 = 6;
/// 文字の大きさの上限.
pub const MAX_FONT_SIZE: u16 = 72;
/// スクロールバックの行数の上限. 大きすぎると, 端末ごとに多くのメモリを使う.
pub const MAX_SCROLLBACK: u32 = 100_000;

/// キーの割り当て. 値は `Mod+Shift+T` の形の文字列. 空なら, 割り当てない.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Keybindings {
    /// 新しいタブを開く.
    pub new_tab: String,
    /// いまの画面を閉じる.
    pub close_pane: String,
    /// いまの画面を左右に分ける.
    pub split_row: String,
    /// いまの画面を上下に分ける.
    pub split_column: String,
    /// 次のタブへ移る.
    pub next_tab: String,
    /// 前のタブへ移る.
    pub prev_tab: String,
    /// タブを右へ動かす.
    pub move_tab_next: String,
    /// タブを左へ動かす.
    pub move_tab_prev: String,
    /// いまの画面で, 文字列を検索する.
    pub find: String,
    /// 選んだ文字列をコピーする.
    pub copy: String,
    /// クリップボードの文字列を貼り付ける.
    pub paste: String,
    /// クリップボードの履歴を開く.
    pub paste_history: String,
    /// 全ての文字を選ぶ.
    pub select_all: String,
}

impl Default for Keybindings {
    fn default() -> Self {
        Self {
            new_tab: "Mod+Shift+T".to_string(),
            close_pane: "Mod+Shift+W".to_string(),
            split_row: "Mod+Shift+E".to_string(),
            split_column: "Mod+Shift+O".to_string(),
            next_tab: "Mod+PageDown".to_string(),
            prev_tab: "Mod+PageUp".to_string(),
            move_tab_next: "Mod+Shift+PageDown".to_string(),
            move_tab_prev: "Mod+Shift+PageUp".to_string(),
            find: "Mod+Shift+F".to_string(),
            copy: "Mod+Shift+C".to_string(),
            paste: "Mod+Shift+V".to_string(),
            paste_history: "Mod+Shift+H".to_string(),
            select_all: "Mod+Shift+A".to_string(),
        }
    }
}

/// 設定.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// 端末のフォント (CSS の `font-family` の書き方).
    pub font_family: String,
    /// 端末の文字の大きさ.
    pub font_size: u16,
    /// さかのぼって見られる行数.
    pub scrollback: u32,
    /// 背景の色.
    pub background: String,
    /// 文字の色.
    pub foreground: String,
    /// 起動するシェル. 無ければ, OS の既定.
    pub shell: Option<String>,
    /// シェルに渡す引数.
    pub shell_args: Vec<String>,
    /// シェルを起動するディレクトリ. 無ければ, ホームディレクトリ.
    pub cwd: Option<String>,
    /// ログを, 既にあるファイルの末尾に足す.
    pub log_append: bool,
    /// ログから, 制御文字を取り除く.
    pub log_plain: bool,
    /// ログの行の頭に, 時刻を付ける.
    pub log_timestamp: bool,
    /// マウスで選んでボタンを放したときに, コピーする.
    pub copy_on_select: bool,
    /// 右クリックで貼り付ける. プログラムがマウスを要求していても, 右ボタンは渡さない.
    pub right_click_paste: bool,
    /// クリップボードの履歴を, ファイルに保存する.
    pub save_paste_history: bool,
    /// クリップボードの履歴に, いつも出す定型の文字列.
    pub paste_history_defaults: Vec<String>,
    /// 新しいリリースがあるかを GitHub に問い合わせて, 知らせる.
    pub check_for_updates: bool,
    /// キーの割り当て.
    pub keybindings: Keybindings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font_family: "Menlo, Consolas, 'DejaVu Sans Mono', monospace".to_string(),
            font_size: 14,
            scrollback: 10_000,
            background: "#181a20".to_string(),
            foreground: "#e6e6e6".to_string(),
            shell: None,
            shell_args: Vec::new(),
            cwd: None,
            log_append: true,
            log_plain: true,
            log_timestamp: false,
            copy_on_select: true,
            right_click_paste: true,
            save_paste_history: true,
            paste_history_defaults: Vec::new(),
            check_for_updates: true,
            keybindings: Keybindings::default(),
        }
    }
}

impl Config {
    /// 値を, 使える範囲に収めた設定を返します.
    pub fn sanitized(mut self) -> Self {
        self.font_size = self.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.scrollback = self.scrollback.min(MAX_SCROLLBACK);
        self.shell = self.shell.filter(|shell| !shell.is_empty());
        self.cwd = self.cwd.filter(|cwd| !cwd.is_empty());
        self
    }

    /// 指定の無い文字と背景の色. 解釈できない色は既定にして, 理由も返します.
    pub fn theme(&self, language: Language) -> (Theme, Vec<String>) {
        let mut errors = Vec::new();
        let default = Config::default();
        let mut color = |name: &str, value: &str, fallback: &str| {
            Rgb::parse(value).unwrap_or_else(|| {
                errors.push(language.pick(
                    format!("設定の色を解釈できません ({name}: {value})"),
                    format!("Invalid color in the config ({name}: {value})"),
                ));
                Rgb::parse(fallback).unwrap_or_default()
            })
        };
        let theme = Theme {
            foreground: color("foreground", &self.foreground, &default.foreground),
            background: color("background", &self.background, &default.background),
        };
        (theme, errors)
    }

    /// 起動するシェル. 設定の `shell` が `msys2` などの名前なら, 見つかった MinGW 系の `bash` にします.
    ///
    /// # Arguments
    ///
    /// * `default` - 設定が無いときのシェル.
    /// * `mingw` - 見つかった MinGW 系の `bash`.
    ///
    /// # Errors
    ///
    /// MinGW 系の名前なのに, 見つからないとき.
    pub fn shell(&self, default: &Shell, mingw: &[MingwShell]) -> Result<Shell, PtyError> {
        let mut shell = default.clone();
        if let Some(program) = &self.shell {
            if MINGW_NAMES.contains(&program.to_ascii_lowercase().as_str()) {
                return resolve(Some(program), &self.shell_args, mingw, &default.program);
            }
            // 既定の引数 (macOS の `-l`) は, `shellArgs` を書かない限り残す
            shell.program.clone_from(program);
        }
        if !self.shell_args.is_empty() {
            shell.args.clone_from(&self.shell_args);
        }
        Ok(shell)
    }

    /// シェルを起動するディレクトリ. 設定の先頭の `~` は `home` にします.
    /// 設定が無いときと, ディレクトリが無いときは `home`.
    pub fn directory(&self, home: Option<PathBuf>) -> Option<PathBuf> {
        let path = match self.cwd.as_deref() {
            None | Some("~") => None,
            Some(path) => Some(match (path.strip_prefix("~/"), &home) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(path),
            }),
        };
        path.filter(|path| path.is_dir()).or(home)
    }
}

/// 既定の設定ファイルの場所. 設定ディレクトリが分からなければ [`None`].
pub fn default_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("rs-terminal-native").join("config.json"))
}

/// 設定ファイルを読み込みます. ファイルが無ければ, 既定の設定です.
///
/// # Arguments
///
/// * `path` - 設定ファイルの場所. [`None`] なら, 既定の設定.
///
/// # Errors
///
/// 読めないときと, 書式が正しくないときは, その理由.
pub fn load(path: Option<&Path>, language: Language) -> Result<Config, String> {
    let Some(path) = path else {
        return Ok(Config::default());
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Config::default()),
        Err(error) => {
            let path = path.display();
            return Err(language.pick(
                format!("設定ファイルを読めません ({path}): {error}"),
                format!("Could not read the config file ({path}): {error}"),
            ));
        }
    };
    serde_json::from_str::<Config>(&text)
        .map(Config::sanitized)
        .map_err(|error| {
            let path = path.display();
            language.pick(
                format!("設定ファイルの書式が正しくありません ({path}): {error}"),
                format!("The config file is malformed ({path}): {error}"),
            )
        })
}
