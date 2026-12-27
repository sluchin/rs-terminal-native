use rs_terminal_native_core::paste_history::{PasteHistory, MAX_ENTRIES, MAX_LENGTH};
use std::path::PathBuf;

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rstn-history-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

#[test]
fn keeps_the_newest_first_without_duplicates() {
    let directory = directory("order");
    let file = directory.join("sub").join("paste_history.json");
    let mut history = PasteHistory::new(Some(file.clone()));
    assert!(history.list(true).is_empty());
    for text in ["a", "b", "a", " \n"] {
        history.add(text, true).unwrap();
    }
    history.add(&"x".repeat(MAX_LENGTH + 1), true).unwrap();
    assert_eq!(history.list(true), ["a", "b"]);
    // ほかのウィンドウも, 同じファイルを読む
    assert_eq!(PasteHistory::new(Some(file.clone())).list(true), ["a", "b"]);
    for n in 0..MAX_ENTRIES + 5 {
        history.add(&n.to_string(), true).unwrap();
    }
    assert_eq!(history.list(true).len(), MAX_ENTRIES);
    history.remove(&["54".to_string()], true).unwrap();
    assert_eq!(history.list(true)[0], "53");
    history.clear().unwrap();
    history.clear().unwrap();
    assert!(!file.exists());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keeps_it_in_memory_when_not_saving() {
    let directory = directory("memory");
    let file = directory.join("paste_history.json");
    let mut history = PasteHistory::new(Some(file.clone()));
    history.add("saved", true).unwrap();
    // 保存しない設定にすると, ファイルは消える
    history.add("secret", false).unwrap();
    assert!(!file.exists());
    assert_eq!(history.list(false), ["secret"]);
    let mut nowhere = PasteHistory::default();
    nowhere.add("a", true).unwrap();
    assert_eq!(nowhere.list(true), ["a"]);
    nowhere.clear().unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn reports_what_it_cannot_write_or_read() {
    let directory = directory("errors");
    // ファイルの場所にディレクトリがある
    let file = directory.join("paste_history.json");
    std::fs::create_dir_all(&file).unwrap();
    let mut history = PasteHistory::new(Some(file.clone()));
    assert!(history.list(true).is_empty());
    assert!(history.add("a", true).is_err());
    assert!(history.clear().is_err());
    std::fs::remove_dir_all(&file).unwrap();
    std::fs::write(&file, "not json").unwrap();
    assert!(history.list(true).is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn remembers_whether_to_record() {
    let directory = directory("recording");
    let file = directory.join("paste_history.json");
    let mut history = PasteHistory::new(Some(file.clone()));
    assert!(history.recording());
    history.set_recording(false).unwrap();
    assert!(!history.recording());
    assert!(!PasteHistory::new(Some(file)).recording());
    history.set_recording(true).unwrap();
    assert!(history.recording());
    let mut nowhere = PasteHistory::default();
    nowhere.set_recording(false).unwrap();
    assert!(!nowhere.recording());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn remembers_what_not_to_import_without_writing_the_text() {
    let directory = directory("excluded");
    let file = directory.join("paste_history.json");
    let mut history = PasteHistory::new(Some(file.clone()));
    history.exclude(&["secret".to_string()], true).unwrap();
    // ほかのウィンドウと, 次の起動にも伝わる
    let mut other = PasteHistory::new(Some(file.clone()));
    assert!(other.excluded("secret", true));
    let saved = std::fs::read_to_string(directory.join("paste_history.excluded")).unwrap();
    assert!(!saved.contains("secret"));
    other.include("nothing", true).unwrap();
    other.include("secret", true).unwrap();
    assert!(!history.excluded("secret", true));
    // 保存しないときは, 覚えるだけで, ファイルは消せる
    history.exclude(&["memory".to_string()], false).unwrap();
    assert!(history.excluded("memory", false));
    history.add("saved", true).unwrap();
    history.discard_files().unwrap();
    assert!(!file.exists());
    assert!(!directory.join("paste_history.excluded").exists());
    PasteHistory::default().discard_files().unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keeps_a_malformed_file_aside() {
    let directory = directory("malformed");
    let file = directory.join("paste_history.json");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(&file, "[\"keep\",]").unwrap();
    let mut history = PasteHistory::new(Some(file));
    history.add("new", true).unwrap();
    let backup = directory.join("paste_history.json.bak");
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), "[\"keep\",]");
    assert_eq!(history.list(true), ["new"]);
    history.clear().unwrap();
    assert!(!backup.exists());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn tells_whether_the_clipboard_has_changed() {
    let directory = directory("seen");
    let file = directory.join("paste_history.json");
    let mut history = PasteHistory::new(Some(file.clone()));
    assert!(history.see("a", true));
    assert!(!history.see("a", true));
    // ほかのウィンドウにも伝わる
    assert!(!PasteHistory::new(Some(file.clone())).see("a", true));
    assert!(history.see("b", true));
    // 保存しないときは, 覚えるだけ
    assert!(history.see("c", false));
    assert!(!history.see("c", false));
    history.discard_files().unwrap();
    assert!(!directory.join("paste_history.seen").exists());
    // 書けなくても, 変わったと答える
    std::fs::create_dir_all(directory.join("paste_history.seen")).unwrap();
    assert!(history.see("d", true));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn hashes_with_a_key_kept_apart() {
    let directory = directory("key");
    let hashes = |name: &str| {
        let file = directory.join(name).join("paste_history.json");
        let key = directory.join(name).join("data").join("key");
        let mut history = PasteHistory::new(Some(file)).with_key_file(key.clone());
        history.exclude(&["password".to_string()], true).unwrap();
        let excluded = directory.join(name).join("paste_history.excluded");
        #[cfg(unix)]
        for saved in [&key, &excluded] {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(saved).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        (history, key, excluded)
    };
    let (mut first, key, excluded) = hashes("first");
    let (_, _, other) = hashes("second");
    assert_ne!(
        std::fs::read_to_string(&excluded).unwrap(),
        std::fs::read_to_string(other).unwrap()
    );
    // 鍵が無くなったら, 前の鍵のハッシュは消して, 作り直す
    std::fs::remove_file(&key).unwrap();
    assert!(first.see("x", true));
    assert!(!excluded.exists());
    // 鍵を保存できないときは, 起動している間だけの鍵を使う
    std::fs::remove_file(&key).unwrap();
    std::fs::create_dir(&key).unwrap();
    first.exclude(&["y".to_string()], true).unwrap();
    assert!(first.excluded("y", true));
    std::fs::remove_dir(&key).unwrap();
    first.discard_files().unwrap();
    assert!(!key.exists());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keeps_a_file_which_is_not_utf8() {
    let directory = directory("binary");
    let file = directory.join("paste_history.json");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(&file, [0xff, 0xfe]).unwrap();
    PasteHistory::new(Some(file)).add("new", true).unwrap();
    let backup = directory.join("paste_history.json.bak");
    assert_eq!(std::fs::read(backup).unwrap(), [0xff, 0xfe]);
    std::fs::remove_dir_all(directory).unwrap();
}
