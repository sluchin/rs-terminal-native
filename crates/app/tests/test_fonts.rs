use eframe::egui::{FontDefinitions, FontFamily};
use rs_terminal_native::fonts::{definitions, families};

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
