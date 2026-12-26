use eframe::egui::{FontDefinitions, FontFamily};
use rs_terminal_native::fonts::{definitions, families, load, load_with};

#[test]
fn puts_the_configured_font_first() {
    assert_eq!(
        families(" 'DejaVu Sans Mono', \"Menlo\",, monospace"),
        ["DejaVu Sans Mono", "Menlo", "monospace"]
    );
    // 標準のフォントを, 使えるフォントとして登録する
    let mut database = fontdb::Database::new();
    let hack = FontDefinitions::default().font_data["Hack"]
        .font
        .as_ref()
        .as_ref()
        .to_vec();
    database.load_font_data(hack);
    let first =
        |list: &str| definitions(&database, list).families[&FontFamily::Monospace][0].clone();
    assert_eq!(first("Nothing, Hack"), "config:Hack");
    assert_eq!(first("Nothing"), "Hack");
}

#[test]
fn loads_only_the_files_it_is_told_about() {
    let path = std::env::temp_dir().join(format!("rstn-hack-{}.ttf", std::process::id()));
    let hack = FontDefinitions::default().font_data["Hack"]
        .font
        .as_ref()
        .as_ref()
        .to_vec();
    std::fs::write(&path, hack).unwrap();
    let file = path.display().to_string();
    // 目的のフォントが見つかったら, 後ろの名前は探さない
    let database = load_with("Nothing, Hack, Other", |name| {
        assert_ne!(name, "Other");
        Ok(file.clone())
    });
    assert!(definitions(&database, "Hack")
        .font_data
        .contains_key("config:Hack"));
    assert!(load_with("Hack", |_| Ok(String::new())).is_empty());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn finds_the_fonts_of_the_system() {
    // 探せない環境では, 全てのフォントを読み込む
    let all = load_with("Nothing", |_| Err(std::io::ErrorKind::NotFound.into()));
    assert!(load("Nothing-Such:Font").len() <= all.len());
}
