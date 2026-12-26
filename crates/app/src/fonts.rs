//! 設定の `fontFamily` のフォントを, 画面で使えるようにします.

use std::io;
#[cfg(all(unix, not(target_os = "macos")))]
use std::process::Command;
use std::sync::Arc;

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use fontdb::{Database, Family, Query, ID};

/// CSS の `font-family` の書き方を, 名前の一覧にします.
pub fn families(list: &str) -> Vec<&str> {
    list.split(',')
        .map(|name| name.trim().trim_matches(['\'', '"']))
        .filter(|name| !name.is_empty())
        .collect()
}

/// 一覧のフォントを読み込みます.
///
/// OS の全てのフォントを読むと, ファイルがキャッシュに無いときに 10 秒以上かかることがあるので,
/// Linux では `fc-match` で探したファイルだけを読む.
pub fn load(list: &str) -> Database {
    load_with(list, fc_match)
}

/// 一覧の先頭から `find` でファイルを探して, 目的のフォントが見つかるまで読み込みます.
/// `find` が使えなければ, OS の全てのフォントを読み込みます.
///
/// # Arguments
///
/// * `list` - CSS の `font-family` の書き方の一覧.
/// * `find` - 名前に最も近いフォントのファイルを返す関数.
pub fn load_with(list: &str, find: impl Fn(&str) -> io::Result<String>) -> Database {
    let mut database = Database::new();
    // `any` は, 目的のフォントが見つかったところで終える
    families(list).into_iter().any(|name| match find(name) {
        Ok(file) => {
            // 読めないファイルは飛ばして, 次の名前を探す
            let _ = database.load_font_file(file);
            query(&database, name).is_some()
        }
        Err(_) => load_all(&mut database),
    });
    database
}

/// OS の全てのフォントを読み込みます. 続きを探さないように, `true` を返します.
fn load_all(database: &mut Database) -> bool {
    database.load_system_fonts();
    true
}

/// fontconfig が無い OS では, 探せない.
#[cfg(any(not(unix), target_os = "macos"))]
fn fc_match(_name: &str) -> io::Result<String> {
    Err(io::ErrorKind::Unsupported.into())
}

/// fontconfig に, 名前に最も近いフォントのファイルを聞きます.
#[cfg(all(unix, not(target_os = "macos")))]
fn fc_match(name: &str) -> io::Result<String> {
    // `-` や `:` は, fontconfig の書式の区切りになる
    let pattern: String = name
        .chars()
        .flat_map(|c| {
            let escape = matches!(c, '\\' | '-' | ':' | ',').then_some('\\');
            escape.into_iter().chain([c])
        })
        .collect();
    let output = Command::new("fc-match")
        .args(["-f", "%{file}", "--", &pattern])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// 名前が一致するフォントを探します.
fn query(database: &Database, name: &str) -> Option<ID> {
    database.query(&Query {
        families: &[Family::Name(name)],
        ..Query::default()
    })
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
        let id = query(database, name)?;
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
