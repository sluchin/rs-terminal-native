//! Windows のシェルを選ぶ項目を, 画面の操作で確かめる. `bash` の代わりに, 偽のスクリプトを起動する.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::{MingwShell, Shell};
use rs_terminal_native::app::{App, Settings};
use rs_terminal_native::tabbar::{HEIGHT, TAB_WIDTH};
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::language::Language;

struct Screen {
    context: egui::Context,
    app: App,
}

impl Screen {
    fn new(bash: PathBuf, language: Language) -> Self {
        let context = egui::Context::default();
        let settings = Settings {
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
                bash,
                msystem: None,
            }]),
            language,
            data: None,
        };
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

#[test]
fn opens_a_tab_with_the_chosen_shell() {
    let bash = std::env::temp_dir().join(format!("rstn-bash-{}", std::process::id()));
    std::fs::write(&bash, "#!/bin/sh\necho chosen$1$2\nread line\n").unwrap();
    std::fs::set_permissions(&bash, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut screen = Screen::new(bash.clone(), Language::Japanese);
    // タブの右クリック
    screen.choose(pos2(40.0, HEIGHT / 2.0), "Git Bash で新しいタブ");
    assert_eq!(screen.tabs(), 2);
    let start = Instant::now();
    while !screen
        .app
        .session()
        .terminal()
        .screen(Theme::default())
        .cells
        .iter()
        .map(|cell| cell.text.as_str())
        .collect::<String>()
        .contains("chosen--login-i")
    {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_file(bash).unwrap();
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
