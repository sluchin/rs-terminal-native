//! 画面の言語の決め方を確かめる.

use rs_pty::error::{Cause, PtyError};
use rs_terminal_native_core::language::Language;

#[test]
fn follows_the_variables_and_then_the_os() {
    let detect = |variables: &[(&str, &str)], os: Option<&str>| {
        let get = |name: &str| {
            variables
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_string())
        };
        Language::detect(get, os.map(str::to_string))
    };
    let (ja, en) = (Language::Japanese, Language::English);
    assert_eq!(detect(&[("LANG", "ja_JP.UTF-8")], None), ja);
    assert_eq!(detect(&[("LC_ALL", "C"), ("LANG", "ja_JP")], None), en);
    assert_eq!(
        detect(&[("LC_ALL", ""), ("LC_MESSAGES", "ja")], Some("en-US")),
        ja
    );
    assert_eq!(detect(&[], Some("ja-JP")), ja);
    assert_eq!(detect(&[], Some("fr-FR")), en);
    assert_eq!(detect(&[], None), en);
    assert_eq!((ja.pick(1, 2), en.pick(1, 2)), (1, 2));
}

#[test]
fn translates_every_pty_error() {
    let cause = || Cause::Other("why".to_string());
    let shell = |found: &[&str]| PtyError::ShellNotFound {
        name: "ucrt64".to_string(),
        found: found.iter().map(|name| (*name).to_string()).collect(),
    };
    let errors = [
        PtyError::Open(cause()),
        PtyError::Spawn {
            program: "sh".to_string(),
            cause: cause(),
        },
        PtyError::Read(cause()),
        PtyError::Write(cause()),
        PtyError::Resize(cause()),
        PtyError::NotRunning { id: 3 },
        shell(&[]),
        shell(&["msys2", "git-bash"]),
    ];
    let japanese = errors.each_ref().map(|e| Language::Japanese.pty_error(e));
    assert_eq!(
        japanese,
        [
            "疑似端末を作れません: why",
            "プログラムを起動できません (sh): why",
            "出力を読めません: why",
            "入力を書けません: why",
            "大きさを変えられません: why",
            "疑似端末が起動していません: 3",
            "シェル ucrt64 が見つかりません (見つかったもの: なし)",
            "シェル ucrt64 が見つかりません (見つかったもの: msys2, git-bash)",
        ]
    );
    for error in &errors {
        assert_eq!(Language::English.pty_error(error), error.to_string());
    }
}
