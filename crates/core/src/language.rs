//! 画面の言語を決めます.

/// 画面の言語. 日本語でなければ, 英語にします.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    /// 日本語.
    #[default]
    Japanese,
    /// 英語.
    English,
}

impl Language {
    /// 環境変数 (`LC_ALL`, `LC_MESSAGES`, `LANG` の順), どれも無ければ OS の表示言語から決めます.
    ///
    /// # Arguments
    ///
    /// * `get` - 環境変数を読む関数.
    /// * `os` - OS の表示言語 (`ja-JP` など. 分からなければ [`None`]).
    pub fn detect(get: impl Fn(&str) -> Option<String>, os: Option<String>) -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|name| get(name))
            .find(|value| !value.is_empty())
            .or(os)
            .unwrap_or_default();
        let language = locale.split(['.', '_', '@', '-']).next();
        if language.is_some_and(|language| language.eq_ignore_ascii_case("ja")) {
            Self::Japanese
        } else {
            Self::English
        }
    }

    /// 言語に合う方を返します.
    pub fn pick<T>(self, japanese: T, english: T) -> T {
        match self {
            Self::Japanese => japanese,
            Self::English => english,
        }
    }
}
