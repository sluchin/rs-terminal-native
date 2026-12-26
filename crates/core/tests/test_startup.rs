use rs_terminal_native_core::startup::{default_path, StartupLog};
use std::fs;

#[test]
fn writes_each_stage_once() {
    let directory = std::env::temp_dir().join(format!("rstn-startup-{}", std::process::id()));
    let path = directory.join("sub").join("startup.log");
    let mut log = StartupLog::new(Some(path.clone()));
    log.mark("main");
    log.mark("main");
    log.frame();
    log.frame();
    log.frame();
    assert!(log.has("second-frame"));
    let text = fs::read_to_string(&path).unwrap();
    let stages: Vec<&str> = text.lines().filter_map(|l| l.rsplit(' ').next()).collect();
    assert_eq!(stages, ["main", "first-frame", "second-frame"]);
    // 大きくなった記録は, 次の起動で作り直す
    fs::write(&path, vec![b'x'; 70_000]).unwrap();
    StartupLog::new(Some(path.clone())).mark("main");
    assert!(fs::metadata(&path).unwrap().len() < 200);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn records_only_in_memory_without_a_file() {
    let mut log = StartupLog::new(None);
    log.mark("main");
    assert!(log.has("main"));
    assert!(default_path()
        .unwrap()
        .ends_with("rs-terminal-native/startup.log"));
}
