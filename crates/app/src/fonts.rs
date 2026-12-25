//! 設定の `fontFamily` のフォントを, 画面で使えるようにします.

use std::sync::Arc;

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use fontdb::{Database, Family, Query};

/// CSS の `font-family` の書き方を, 名前の一覧にします.
pub fn families(list: &str) -> Vec<&str> {
    list.split(',')
        .map(|name| name.trim().trim_matches(['\'', '"']))
        .filter(|name| !name.is_empty())
        .collect()
}

/// 一覧の先頭から探して, 見つかったフォントを等幅の文字の先頭に置きます.
/// 見つからない文字は, 標準のフォントと OS のフォントで表示します.
///
/// # Arguments
///
/// * `database` - 使えるフォント.
/// * `list` - CSS の `font-family` の書き方の一覧.
pub fn definitions(database: &Database, list: &str) -> FontDefinitions {
    let mut definitions = FontDefinitions::default();
    let found = families(list).into_iter().find_map(|name| {
        let id = database.query(&Query {
            families: &[Family::Name(name)],
            ..Query::default()
        })?;
        database.with_face_data(id, |data, index| {
            let mut font = FontData::from_owned(data.to_vec());
            font.index = index;
            (name.to_string(), font)
        })
    });
    if let Some((name, font)) = found {
        let key = format!("config:{name}");
        definitions.font_data.insert(key.clone(), Arc::new(font));
        definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, key);
    }
    definitions
}
