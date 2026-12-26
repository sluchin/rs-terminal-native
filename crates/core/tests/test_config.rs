use std::path::PathBuf;

use rs_pty::shell::{MingwShell, Shell};
use rs_terminal_native_core::colors::Rgb;
use rs_terminal_native_core::config::{default_path, load, Config};
use rs_terminal_native_core::language::Language;

/// このテストだけが使うディレクトリ.
fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rstn-config-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn loads_the_file() {
    let dir = directory("load");
    let path = dir.join("config.json");
    assert_eq!(load(None, Language::Japanese), Ok(Config::default()));
    assert_eq!(load(Some(&path), Language::Japanese), Ok(Config::default()));
    let json = r#"{"fontSize": 100, "scrollback": 999999, "shell": "", "cwd": "",
                   "keybindings": {"newTab": "Ctrl+T"}, "unknown": 1}"#;
    std::fs::write(&path, json).unwrap();
    let config = load(Some(&path), Language::Japanese).unwrap();
    assert_eq!((config.font_size, config.scrollback), (72, 100_000));
    assert_eq!((config.shell, config.cwd), (None, None));
    assert_eq!(config.keybindings.new_tab, "Ctrl+T");
    assert_eq!(config.keybindings.close_pane, "Mod+Shift+W");

    std::fs::write(&path, "{").unwrap();
    assert!(load(Some(&path), Language::Japanese)
        .unwrap_err()
        .contains("書式"));
    assert!(load(Some(&dir), Language::Japanese)
        .unwrap_err()
        .contains("読めません"));
    std::fs::remove_dir_all(dir).unwrap();
    assert!(default_path().is_some_and(|p| p.ends_with("rs-terminal-native/config.json")));
}

#[test]
fn reads_the_colors() {
    let mut config = Config::default();
    let (theme, errors) = config.theme(Language::Japanese);
    assert_eq!(theme.background, Rgb(0x18, 0x1a, 0x20));
    assert!(errors.is_empty());
    config.foreground = "#fA0".to_string();
    assert_eq!(
        config.theme(Language::Japanese).0.foreground,
        Rgb(0xff, 0xaa, 0x00)
    );
    for bad in ["red", "#12", "#gggggg", "#あ"] {
        config.background = bad.to_string();
        let (theme, errors) = config.theme(Language::Japanese);
        assert_eq!(theme.background, Rgb(0x18, 0x1a, 0x20));
        assert_eq!(errors.len(), 1, "{bad}");
    }
}

#[test]
fn chooses_the_shell_and_the_directory() {
    let default = Shell {
        program: "sh".to_string(),
        args: vec!["-l".to_string()],
        env: Vec::new(),
    };
    let mut config = Config::default();
    assert_eq!(
        config
            .shell(&default, &[], Language::Japanese)
            .unwrap()
            .args,
        ["-l"]
    );
    config.shell = Some("zsh".to_string());
    let shell = config.shell(&default, &[], Language::Japanese).unwrap();
    assert_eq!((shell.program.as_str(), shell.args.len()), ("zsh", 0));
    config.shell_args = vec!["-i".to_string()];
    assert_eq!(
        config
            .shell(&default, &[], Language::Japanese)
            .unwrap()
            .args,
        ["-i"]
    );

    let home = directory("home");
    std::fs::create_dir_all(home.join("work")).unwrap();
    let choose = |cwd: Option<&str>, home: Option<PathBuf>| {
        let config = Config {
            cwd: cwd.map(str::to_string),
            ..Config::default()
        };
        config.directory(home)
    };
    let some = Some(home.clone());
    assert_eq!(choose(None, some.clone()), some);
    assert_eq!(choose(Some("~"), some.clone()), some);
    assert_eq!(
        choose(Some("~/work"), some.clone()),
        Some(home.join("work"))
    );
    assert_eq!(choose(Some("/"), some.clone()), Some(PathBuf::from("/")));
    assert_eq!(choose(Some("/nonexistent"), some.clone()), some);
    assert_eq!(choose(Some("~/work"), None), None);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn resolves_the_names_of_mingw_shells() {
    let default = Shell {
        program: "cmd.exe".to_string(),
        args: Vec::new(),
        env: Vec::new(),
    };
    let mingw = [MingwShell {
        name: "ucrt64",
        bash: "/msys64/usr/bin/bash.exe".into(),
        msystem: Some("UCRT64"),
    }];
    let config = Config {
        shell: Some("UCRT64".to_string()),
        ..Config::default()
    };
    let shell = config.shell(&default, &mingw, Language::Japanese).unwrap();
    assert_eq!(shell.program, "/msys64/usr/bin/bash.exe");
    assert_eq!(shell.args, ["--login", "-i"]);
    assert!(shell
        .env
        .contains(&("MSYSTEM".to_string(), "UCRT64".to_string())));
    let error = |mingw: &[MingwShell], language| config.shell(&default, mingw, language);
    assert_eq!(
        error(&[], Language::Japanese).unwrap_err(),
        "シェル UCRT64 が見つかりません (見つかったもの: なし)"
    );
    let other = [MingwShell {
        name: "git-bash",
        ..mingw[0].clone()
    }];
    assert_eq!(
        error(&other, Language::English).unwrap_err(),
        "The shell UCRT64 was not found (found: git-bash)"
    );
}
