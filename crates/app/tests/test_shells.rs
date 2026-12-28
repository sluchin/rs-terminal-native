//! Windows のシェルを選ぶ項目を, 画面の操作で確かめる. `bash` の代わりに, 偽のスクリプトを起動する.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::{MingwShell, Shell, ShellChoice};
use rs_terminal_native::app::{App, Settings};
use rs_terminal_native::elevate::Elevated;
use rs_terminal_native::tabbar::{HEIGHT, TAB_WIDTH};
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::language::Language;

struct Screen {
    context: egui::Context,
    app: App,
}

impl Screen {
    fn new(bash: PathBuf, language: Language) -> Self {
        Self::with(bash, language, |_| {})
    }

    /// 設定を `change` で変えてから, 画面を作る.
    fn with(bash: PathBuf, language: Language, change: impl FnOnce(&mut Settings)) -> Self {
        let context = egui::Context::default();
        let mut settings = Settings {
            path: None,
            shell: Shell {
                program: "/bin/sh".to_string(),
                args: Vec::new(),
                env: Vec::new(),
            },
            home: None,
            fonts: None,
            choose_log: |_, _| None,
            program: None,
            mingw: Some(vec![MingwShell {
                name: "git-bash",
                bash: bash.clone(),
                msystem: None,
            }]),
            powershell: vec![ShellChoice {
                value: bash.to_string_lossy().into_owned(),
                label: "PowerShell 7".to_string(),
            }],
            first_shell: None,
            run_as_admin: |_, _| Err("unused".to_string()),
            language,
            data: None,
        };
        change(&mut settings);
        let app = App::with_settings(context.clone(), settings, false).unwrap();
        let mut screen = Self { context, app };
        screen.frame(Vec::new());
        screen
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 500.0))),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
        output
    }

    fn click(&mut self, pos: Pos2, button: PointerButton) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(Vec::new());
        self.frame(Vec::new());
    }

    /// `at` を右クリックして, 出たメニューの項目を押す.
    fn choose(&mut self, at: Pos2, text: &str) {
        fn find(shape: &Shape, text: &str) -> Option<Pos2> {
            match shape {
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, text)),
                Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            }
        }
        self.click(at, PointerButton::Secondary);
        let output = self.frame(Vec::new());
        let item = output.shapes.iter().find_map(|s| find(&s.shape, text));
        self.click(item.expect(text), PointerButton::Primary);
    }

    fn tabs(&self) -> usize {
        self.app.layout().tabs().len()
    }
}

impl Screen {
    /// 選んでいる画面に `expected` が出るのを待つ.
    fn wait_for(&self, expected: &str) {
        let start = Instant::now();
        while !self
            .app
            .session()
            .terminal()
            .screen(Theme::default())
            .cells
            .iter()
            .map(|cell| cell.text.as_str())
            .collect::<String>()
            .contains(expected)
        {
            assert!(start.elapsed() < Duration::from_secs(10), "{expected}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// 引数を表示して入力を待つ, 偽のシェルを作る.
fn fake_shell(name: &str) -> PathBuf {
    let bash = std::env::temp_dir().join(format!("rstn-{name}-{}", std::process::id()));
    std::fs::write(&bash, "#!/bin/sh\necho chosen$1$2\nread line\n").unwrap();
    std::fs::set_permissions(&bash, std::fs::Permissions::from_mode(0o755)).unwrap();
    bash
}

/// 選んだシェルで新しいタブを開いて, その出力に `expected` が出るのを待つ.
fn open_with(item: &str, name: &str, expected: &str) {
    let bash = fake_shell(name);
    let mut screen = Screen::new(bash.clone(), Language::Japanese);
    // タブの右クリック
    screen.choose(pos2(40.0, HEIGHT / 2.0), item);
    assert_eq!(screen.tabs(), 2);
    screen.wait_for(expected);
    std::fs::remove_file(bash).unwrap();
}

#[test]
fn opens_a_tab_with_the_chosen_shell() {
    open_with("Git Bash で新しいタブ", "bash", "chosen--login-i");
}

#[test]
fn opens_a_tab_with_powershell_without_arguments() {
    open_with("PowerShell 7 で新しいタブ", "pwsh", "chosen");
}

#[test]
fn reports_a_chosen_shell_that_cannot_start() {
    let mut screen = Screen::new(PathBuf::from("/no/such/bash"), Language::Japanese);
    // 「+」の右クリック. cmd.exe は, ここには無い
    let plus = pos2(TAB_WIDTH + HEIGHT / 2.0, HEIGHT / 2.0);
    screen.choose(plus, "cmd.exe で新しいタブ");
    assert_eq!(screen.tabs(), 1);
    assert!(screen.app.messages()[0].starts_with("プログラムを起動できません (cmd.exe)"));
}

#[test]
fn shows_the_menus_and_errors_in_english() {
    let mut screen = Screen::new(PathBuf::from("/no/such/bash"), Language::English);
    screen.choose(pos2(40.0, HEIGHT / 2.0), "New tab with Git Bash");
    assert!(screen.app.messages()[0].starts_with("Could not start the program (/no/such/bash)"));
}

/// 管理者として起動するように頼まれた, プログラムと引数.
static ELEVATED: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());

fn record(program: &Path, args: &[&str]) -> Result<Elevated, String> {
    let args = args.iter().map(ToString::to_string).collect();
    ELEVATED.lock().unwrap().push((program.to_path_buf(), args));
    Ok(Elevated::Started)
}

#[test]
fn opens_an_administrator_window_with_the_chosen_shell() {
    let program = || Some(PathBuf::from("/opt/app/rs-terminal-native"));
    let mut screen = Screen::with(PathBuf::from("/no/such/bash"), Language::Japanese, |s| {
        s.program = program();
        s.run_as_admin = record;
    });
    // PowerShell は, 見つかったパスで開く
    screen.choose(pos2(40.0, HEIGHT / 2.0), "管理者として PowerShell 7 を開く");
    screen.choose(pos2(40.0, HEIGHT / 2.0), "管理者として cmd.exe を開く");
    let args = |shell: &str| {
        ["--new-window", "--shell", shell]
            .map(String::from)
            .to_vec()
    };
    assert_eq!(
        *ELEVATED.lock().unwrap(),
        [
            (program().unwrap(), args("/no/such/bash")),
            (program().unwrap(), args("cmd.exe")),
        ]
    );
    // タブは増えず, 知らせも出ない
    assert_eq!(screen.tabs(), 1);
    assert!(screen.app.messages().is_empty());

    // MinGW 系は, 管理者の項目を出さない
    screen.click(pos2(40.0, HEIGHT / 2.0), PointerButton::Secondary);
    let output = screen.frame(Vec::new());
    let texts = format!("{:?}", output.shapes);
    assert!(texts.contains("Git Bash で新しいタブ"));
    assert!(!texts.contains("管理者として Git Bash"));
}

#[test]
fn reports_an_administrator_window_that_cannot_open() {
    let open = |run: fn(&Path, &[&str]) -> Result<Elevated, String>| {
        let mut screen = Screen::with(PathBuf::from("/no/such/bash"), Language::Japanese, |s| {
            s.program = Some(PathBuf::from("/opt/app/rs-terminal-native"));
            s.run_as_admin = run;
        });
        screen.choose(pos2(40.0, HEIGHT / 2.0), "管理者として cmd.exe を開く");
        screen.app.messages()
    };
    // 確認の画面でやめたときは, 知らせない
    assert!(open(|_, _| Ok(Elevated::Cancelled)).is_empty());
    let messages = open(|_, _| Err("denied".to_string()));
    assert_eq!(messages, ["管理者として開けません (denied)"]);
}

#[test]
fn reports_an_administrator_window_without_the_executable_path() {
    let mut screen = Screen::with(PathBuf::from("/no/such/bash"), Language::Japanese, |s| {
        s.program = None;
    });
    screen.choose(pos2(40.0, HEIGHT / 2.0), "管理者として cmd.exe を開く");
    assert_eq!(
        screen.app.messages(),
        ["管理者として開けません (実行ファイルの場所が分かりません)"]
    );
}

#[test]
fn starts_the_first_tab_with_the_given_shell() {
    let bash = fake_shell("first");
    let shell = bash.to_string_lossy().into_owned();
    let screen = Screen::with(bash.clone(), Language::Japanese, |s| {
        s.first_shell = Some(shell);
    });
    // 設定の引数は渡さない
    screen.wait_for("chosen");
    assert_eq!(screen.tabs(), 1);
    std::fs::remove_file(bash).unwrap();
}
