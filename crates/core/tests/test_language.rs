//! 画面の言語の決め方を確かめる.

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
