//! PowerShell を探す処理を, 偽の環境変数とファイルで確かめる.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rs_terminal_native_core::powershell::detect;

fn find(vars: &[(&str, String)], files: &[PathBuf]) -> Vec<(String, String)> {
    let vars: HashMap<_, _> = vars.iter().cloned().collect();
    detect(
        |name| vars.get(name).cloned(),
        |path: &Path| files.iter().any(|file| file == path),
    )
    .into_iter()
    .map(|choice| (choice.label, choice.value))
    .collect()
}

fn path(parts: &[&str]) -> PathBuf {
    parts.iter().collect()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn finds_windows_powershell_and_powershell_7() {
    let windows = path(&[
        "/win",
        "System32",
        "WindowsPowerShell",
        "v1.0",
        "powershell.exe",
    ]);
    let pwsh = path(&["/pf", "PowerShell", "7", "pwsh.exe"]);
    let vars = [
        ("SystemRoot", "/win".to_string()),
        ("ProgramFiles", "/pf".to_string()),
    ];
    assert_eq!(
        find(&vars, &[windows.clone(), pwsh.clone()]),
        [
            ("Windows PowerShell".to_string(), text(&windows)),
            ("PowerShell 7".to_string(), text(&pwsh)),
        ]
    );
    // 入っていなければ, 出さない
    assert_eq!(find(&vars, &[]), []);
    assert_eq!(find(&[], &[windows, pwsh]), []);
}

#[test]
fn finds_powershell_7_on_the_path() {
    let pwsh = path(&["/store", "pwsh.exe"]);
    let dirs = std::env::join_paths(["/none", "/store"]).unwrap();
    let vars = [("PATH", dirs.to_string_lossy().into_owned())];
    assert_eq!(
        find(&vars, std::slice::from_ref(&pwsh)),
        [("PowerShell 7".to_string(), text(&pwsh))]
    );
}
