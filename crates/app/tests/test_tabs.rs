//! タブと分割を, 画面の操作で確かめる.
#![cfg(unix)]

use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, Rect,
    Shape, ViewportCommand, ViewportId,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::App;
use rs_terminal_native::tabbar::{HEIGHT, TAB_WIDTH};
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::layout::{Command, Direction, Node};

const WIDTH: f32 = 800.0;

fn shell(program: &str, script: &str) -> Shell {
    Shell {
        program: program.to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        env: Vec::new(),
    }
}

struct Screen {
    context: egui::Context,
    app: App,
}

impl Screen {
    fn new(script: &str) -> Self {
        Self::with(&shell("/bin/sh", script))
    }

    fn with(shell: &Shell) -> Self {
        let context = egui::Context::default();
        let app = App::new(context.clone(), shell, false).unwrap();
        let mut screen = Self { context, app };
        screen.frame(Vec::new());
        screen
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDTH, 500.0))),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        // テストではテクスチャを描画の装置へ送らないので, 捨てることを知らせる
        output.textures_delta.clear();
        output
    }

    fn press(&mut self, pos: Pos2, button: PointerButton, pressed: bool) -> FullOutput {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ])
    }

    fn click_with(&mut self, pos: Pos2, button: PointerButton) -> FullOutput {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.press(pos, button, true);
        let output = self.press(pos, button, false);
        // メニューは, 開いた次の描画で現れる
        self.frame(Vec::new());
        self.frame(Vec::new());
        output
    }

    fn click(&mut self, pos: Pos2) -> FullOutput {
        self.click_with(pos, PointerButton::Primary)
    }

    fn right_click(&mut self, pos: Pos2) -> FullOutput {
        self.click_with(pos, PointerButton::Secondary)
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.press(from, PointerButton::Primary, true);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(Vec::new());
        self.press(to, PointerButton::Primary, false);
        self.frame(Vec::new());
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
        self.frame(Vec::new());
    }

    /// 文字列が描かれている位置.
    fn find(&mut self, text: &str) -> Option<Pos2> {
        fn search(shape: &Shape, text: &str) -> Option<Pos2> {
            match shape {
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| search(shape, text)),
                Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            }
        }
        let output = self.frame(Vec::new());
        output.shapes.iter().find_map(|s| search(&s.shape, text))
    }

    /// メニューの項目を押す.
    fn choose(&mut self, text: &str) -> FullOutput {
        let pos = self.find(text).expect(text);
        self.click(pos)
    }

    fn tabs(&self) -> Vec<u64> {
        self.app.layout().tabs().iter().map(|tab| tab.id).collect()
    }

    fn active(&self) -> u64 {
        self.app.layout().active_tab().id
    }

    fn active_pane(&self) -> u64 {
        self.app.layout().active_tab().active_pane
    }

    fn ratio(&self) -> f32 {
        match &self.app.layout().active_tab().root {
            Node::Leaf(_) => panic!("分割していない"),
            Node::Split { ratio, .. } => *ratio,
        }
    }

    fn size(&self, pane: u64) -> (usize, String) {
        let screen = self
            .app
            .pane(pane)
            .unwrap()
            .terminal()
            .screen(Theme::default());
        let text = screen.cells.iter().map(|c| c.text.as_str()).collect();
        (screen.rows, text)
    }

    fn until(&mut self, done: impl Fn(&mut Self, &FullOutput) -> bool) {
        let start = Instant::now();
        loop {
            let output = self.frame(Vec::new());
            if done(self, &output) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "時間内に終わらない"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// タブの中央.
fn tab(index: usize) -> Pos2 {
    pos2(TAB_WIDTH * index as f32 + 50.0, HEIGHT / 2.0)
}

/// タブの閉じるボタン.
fn close(index: usize) -> Pos2 {
    pos2(TAB_WIDTH * (index + 1) as f32 - HEIGHT / 2.0, HEIGHT / 2.0)
}

/// 「+」ボタン.
fn plus(count: usize) -> Pos2 {
    pos2(TAB_WIDTH * count as f32 + HEIGHT / 2.0, HEIGHT / 2.0)
}

fn commands(output: &FullOutput) -> &[egui::OutputCommand] {
    &output.platform_output.commands
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    }
}

#[test]
fn adds_selects_moves_and_closes_tabs() {
    let mut s = Screen::new("read line");
    let first = s.active();
    s.click(plus(1));
    let second = s.active();
    s.click(pos2(WIDTH - HEIGHT / 2.0, HEIGHT / 2.0));
    s.choose("新しいタブ");
    let third = s.active();
    assert_eq!(s.tabs(), [first, second, third]);

    s.click(tab(0));
    assert_eq!(s.active(), first);
    // 右端より右で放すと, 最後に移る
    s.drag(tab(0), pos2(700.0, HEIGHT / 2.0));
    assert_eq!(s.tabs(), [second, third, first]);
    // 同じタブの中のドラッグは, 並びを変えない
    s.drag(tab(0), tab(0) + vec2(40.0, 0.0));
    assert_eq!(s.tabs(), [second, third, first]);

    s.click(close(1));
    assert_eq!(s.tabs(), [second, first]);
    s.key(Key::T, shift());
    assert_eq!(s.tabs().len(), 3);
    s.key(Key::PageDown, Modifiers::COMMAND);
    assert_eq!(s.active(), second);
}

#[test]
fn closes_tabs_from_the_menu() {
    let mut s = Screen::new("read line");
    s.app.apply(Command::NewTab);
    s.app.apply(Command::NewTab);
    s.frame(Vec::new());
    let tabs = s.tabs();
    s.right_click(tab(0));
    s.choose("他のタブを閉じる");
    assert_eq!(s.tabs(), [tabs[0]]);

    s.app.apply(Command::NewTab);
    s.app.apply(Command::NewTab);
    s.frame(Vec::new());
    let tabs = s.tabs();
    s.right_click(tab(1));
    s.choose("他のタブを閉じる");
    assert_eq!(s.tabs(), [tabs[1]]);

    s.right_click(tab(0));
    s.choose("タブを閉じる");
    assert_ne!(s.tabs(), [tabs[1]]);
}

#[test]
fn sets_the_title_of_a_tab() {
    let mut s = Screen::new("read line");
    let rename = |s: &mut Screen| {
        s.right_click(tab(0));
        s.choose("タイトルを設定");
        s.frame(Vec::new());
    };
    let name = |s: &Screen| s.app.layout().active_tab().name.clone();

    // 入力欄は全て選んでいるので, 打つと置き換わる
    rename(&mut s);
    s.frame(vec![Event::Text("work".to_string())]);
    s.key(Key::Enter, Modifiers::NONE);
    assert_eq!(name(&s).as_deref(), Some("work"));
    assert!(s.find("work").is_some());

    rename(&mut s);
    s.frame(vec![Event::Text("other".to_string())]);
    s.key(Key::Escape, Modifiers::NONE);
    assert_eq!(name(&s).as_deref(), Some("work"));

    // ほかの場所を押すと決まる
    rename(&mut s);
    s.frame(vec![Event::Text("next".to_string())]);
    s.click(pos2(400.0, 300.0));
    assert_eq!(name(&s).as_deref(), Some("next"));
}

#[test]
fn splits_selects_and_resizes_panes() {
    let mut s = Screen::new("read line");
    let left = s.active_pane();
    s.key(Key::E, shift());
    let right = s.active_pane();
    assert_ne!(left, right);

    s.click(pos2(100.0, 300.0));
    assert_eq!(s.active_pane(), left);

    // 文字は, 選んでいる画面だけに届く
    s.frame(vec![Event::Text("typed".to_string())]);
    s.until(|s, _| s.size(left).1.contains("typed"));
    assert!(!s.size(right).1.contains("typed"));

    let middle = pos2((WIDTH - 4.0) / 2.0 + 2.0, 300.0);
    s.drag(middle, pos2(200.0, 300.0));
    assert!((s.ratio() - 0.25).abs() < 0.01, "{}", s.ratio());
    let divider = pos2((WIDTH - 4.0) * s.ratio() + 2.0, 300.0);
    // 直前のクリックと続けて数えないように, 時間を空ける
    for _ in 0..60 {
        s.frame(Vec::new());
    }
    s.click(divider);
    s.click(divider);
    assert_eq!(s.ratio(), 0.5);

    // 上下の分割の境界 (選んでいる左の画面を分ける)
    s.key(Key::O, shift());
    let below = s.active_pane();
    assert!(s.size(below).0 < s.size(right).0);
    let border = pos2(200.0, HEIGHT + (500.0 - HEIGHT) / 2.0);
    s.frame(vec![Event::PointerMoved(border)]);
    let output = s.frame(Vec::new());
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::ResizeVertical
    );

    s.key(Key::W, shift());
    s.key(Key::W, shift());
    assert_eq!(s.app.layout().panes().len(), 1);
}

#[test]
fn keeps_the_size_of_hidden_tabs() {
    let mut s = Screen::new("read line");
    let first = s.active_pane();
    let rows = s.size(first).0;
    s.app.apply(Command::NewTab);
    s.app.apply(Command::Split(Direction::Column));
    s.frame(Vec::new());
    assert!(s.size(s.active_pane()).0 < rows);
    assert_eq!(s.size(first).0, rows);
}

#[test]
fn copies_on_selection_and_pastes_with_the_right_button() {
    let mut s = Screen::new("echo hello; read line");
    let pane = s.active_pane();
    s.until(|s, _| s.size(pane).1.contains("hello"));
    let at = pos2(2.0, HEIGHT + 2.0);
    let end = pos2(700.0, HEIGHT + 2.0);
    s.press(at, PointerButton::Primary, true);
    s.frame(vec![Event::PointerMoved(end)]);
    let output = s.press(end, PointerButton::Primary, false);
    assert!(commands(&output).iter().any(|command| matches!(
        command,
        egui::OutputCommand::CopyText(t) if t.starts_with("hello")
    )));

    // 右クリックは, メニューを出さずに, 貼り付けを求める
    let output = s.press(pos2(300.0, 300.0), PointerButton::Secondary, true);
    let requested = output.viewport_output.values().any(|viewport| {
        viewport
            .commands
            .contains(&egui::ViewportCommand::RequestPaste)
    });
    assert!(requested);
    s.press(pos2(300.0, 300.0), PointerButton::Secondary, false);
    assert!(s.find("検索").is_none());
}

#[test]
fn closes_panes_and_the_window_when_shells_exit() {
    let mut s = Screen::new("read line");
    let first = s.active_pane();
    s.app.apply(Command::Split(Direction::Row));
    let second = s.active_pane();
    s.app.pane(second).unwrap().write("\n");
    s.until(|s, _| s.app.layout().panes() == [first]);
    s.app.session().write("\n");
    s.until(|_, output| {
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Close)
    });
}

#[test]
fn does_not_add_a_pane_whose_shell_cannot_start() {
    let link = std::env::temp_dir().join(format!("rs-terminal-native-{}", std::process::id()));
    std::os::unix::fs::symlink("/bin/sh", &link).unwrap();
    let mut s = Screen::with(&shell(link.to_str().unwrap(), "read line"));
    std::fs::remove_file(&link).unwrap();
    let pane = s.active_pane();
    s.app.apply(Command::NewTab);
    s.app.apply(Command::Split(Direction::Row));
    assert_eq!(s.app.layout().panes(), [pane]);
}

/// 選んでいる画面の, 選択中の文字列.
fn selected(s: &Screen) -> Option<String> {
    s.app.session().terminal().selected_text()
}

#[test]
fn searches_the_pane() {
    let mut s =
        Screen::new("printf 'alpha one\\r\\nAlpha two\\r\\n'; read line; echo got-$line; read x");
    let pane = s.active_pane();
    s.until(|s, _| s.size(pane).1.contains("two"));
    let typed = |s: &mut Screen, text: &str| {
        s.frame(vec![Event::Text(text.to_string())]);
        s.frame(Vec::new());
    };
    s.key(Key::F, shift());
    s.frame(Vec::new());
    typed(&mut s, "alpha");
    assert_eq!(selected(&s).as_deref(), Some("alpha"));
    s.key(Key::Enter, Modifiers::NONE);
    assert_eq!(selected(&s).as_deref(), Some("Alpha"));
    s.key(Key::Enter, Modifiers::SHIFT);
    s.frame(Vec::new());

    // 入力欄の上のボタン
    let button = |index: f32| pos2(WIDTH - HEIGHT * (5.0 - index) + HEIGHT / 2.0, HEIGHT * 1.5);
    s.click(button(3.0));
    assert_eq!(selected(&s).as_deref(), Some("Alpha"));
    s.click(button(2.0));
    assert_eq!(selected(&s).as_deref(), Some("alpha"));
    s.click(button(0.0));
    s.click(button(0.0));
    s.click(button(1.0));
    typed(&mut s, "(");
    assert_eq!(selected(&s).as_deref(), Some("alpha"));

    // コピーのキーは, 入力欄が受けている間も効く
    s.frame(vec![Event::Key {
        key: Key::C,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: shift(),
    }]);
    // 入力欄の上の操作は, 端末に届かない
    s.click(pos2(WIDTH - 200.0, HEIGHT * 1.5));
    assert!(selected(&s).is_some());
    s.frame(vec![
        Event::PointerMoved(button(0.0)),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        },
    ]);

    // Esc で閉じる. Esc と入力欄の文字は, 端末に届かない
    s.key(Key::Escape, Modifiers::NONE);
    s.frame(Vec::new());
    typed(&mut s, "ok");
    s.key(Key::Enter, Modifiers::NONE);
    s.until(|s, _| s.size(pane).1.contains("got-ok"));
}

#[test]
fn opens_the_search_with_the_key() {
    let mut s = Screen::new("read line");
    s.key(Key::F, shift());
    s.frame(Vec::new());
    assert!(s.find("Aa").is_some());
    s.click(pos2(WIDTH - HEIGHT / 2.0, HEIGHT * 1.5));
    assert!(s.find("Aa").is_none());
}

#[test]
fn selects_and_copies_everything_from_the_tab_menu() {
    let mut s = Screen::new("printf 'first\\r\\nsecond\\r\\n'; read line");
    let pane = s.active_pane();
    s.until(|s, _| s.size(pane).1.contains("second"));
    s.app.apply(Command::NewTab);
    s.frame(Vec::new());
    s.right_click(tab(0));
    let pos = s.find("すべて選択").unwrap();
    s.press(pos, PointerButton::Primary, true);
    let output = s.press(pos, PointerButton::Primary, false);
    assert_eq!(s.active_pane(), pane, "選んだタブに切り替わる");
    assert!(matches!(
        commands(&output),
        [egui::OutputCommand::CopyText(t)] if t.trim_end() == "first\nsecond"
    ));
}

#[test]
fn copies_nothing_from_an_empty_screen() {
    let mut s = Screen::new("read line");
    s.right_click(tab(0));
    let output = s.choose("すべて選択");
    assert!(commands(&output).is_empty());
}

#[test]
fn works_on_the_pane_from_the_tab_menu() {
    let mut s = Screen::new("printf 'hello\\r\\n'; read line; echo got-$line; read x");
    let pane = s.active_pane();
    s.until(|s, _| s.size(pane).1.contains("hello"));
    let menu = |s: &mut Screen, item: &str| {
        s.right_click(tab(0));
        s.choose(item)
    };
    let selected = |s: &Screen| s.app.session().terminal().selected_text();

    // キーを右に出す. 何も選んでいないので, コピーと選択解除は押せない
    s.right_click(tab(0));
    let modifier = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    for key in ["F", "C", "V"] {
        let text = format!("{modifier}+Shift+{key}");
        assert!(s.find(&text).is_some(), "{text}");
    }
    assert!(commands(&s.choose("コピー")).is_empty());
    s.key(Key::Escape, Modifiers::NONE);

    menu(&mut s, "すべて選択");
    assert!(selected(&s).is_some());
    s.right_click(tab(0));
    let pos = s.find("コピー").unwrap();
    s.press(pos, PointerButton::Primary, true);
    let output = s.press(pos, PointerButton::Primary, false);
    assert!(matches!(
        commands(&output),
        [egui::OutputCommand::CopyText(t)] if t.starts_with("hello")
    ));
    menu(&mut s, "選択解除");
    assert_eq!(selected(&s), None);

    s.right_click(tab(0));
    let pos = s.find("貼り付け").unwrap();
    s.press(pos, PointerButton::Primary, true);
    let output = s.press(pos, PointerButton::Primary, false);
    let sent = &output.viewport_output[&ViewportId::ROOT].commands;
    assert!(sent.contains(&ViewportCommand::RequestPaste));

    menu(&mut s, "リセット");
    assert!(s.size(pane).1.contains("hello"));
    menu(&mut s, "リセットしてクリア");
    assert!(!s.size(pane).1.contains("hello"));

    menu(&mut s, "検索");
    s.frame(Vec::new());
    assert!(s.find("Aa").is_some());
}

#[test]
fn pins_a_tab_and_selects_all_with_the_key() {
    let mut s = Screen::new("printf 'hello\\r\\n'; read line");
    let pane = s.active_pane();
    s.until(|s, _| s.size(pane).1.contains("hello"));
    s.key(Key::A, shift());
    assert!(s.app.session().terminal().has_selection());

    let first = s.tabs()[0];
    s.app.apply(Command::NewTab);
    s.frame(Vec::new());
    s.right_click(tab(1));
    s.choose("タブをピン留め");
    s.frame(Vec::new());
    assert_eq!(s.tabs()[1], first, "留めたタブは左端へ移る");
    assert!(s.find("📌").is_some());
    // ほかに閉じられるタブが無いので, 押せない
    s.right_click(tab(1));
    s.choose("他のタブを閉じる");
    assert_eq!(s.tabs().len(), 2);
    s.key(Key::Escape, Modifiers::NONE);
    s.right_click(tab(0));
    s.choose("ピン留めを外す");
    s.frame(Vec::new());
    assert!(s.find("📌").is_none());
}

#[test]
fn stops_renaming_when_the_tab_closes() {
    let mut s = Screen::new("read x; exit 0");
    s.app.apply(Command::NewTab);
    s.frame(Vec::new());
    let first = s.app.layout().tabs()[0].clone();
    s.right_click(tab(0));
    s.choose("タイトルを設定");
    s.frame(Vec::new());
    s.app.pane(first.active_pane).unwrap().write("\r");
    s.until(|s, _| s.tabs().len() == 1);
    s.frame(Vec::new());
    // 残ったタブに, キーが届く
    s.key(Key::Enter, Modifiers::NONE);
    s.until(|s, _| s.app.session().exited());
}

#[test]
fn selects_with_shift_drag_while_the_program_wants_the_mouse() {
    let mut s = Screen::new("printf 'hello world\\033[?1000h'; read x");
    s.until(|s, _| s.app.session().terminal().modes().mouse.is_some());
    let shift = Modifiers::SHIFT;
    let (from, to) = (pos2(2.0, HEIGHT + 5.0), pos2(60.0, HEIGHT + 5.0));
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: shift,
    };
    s.frame(vec![
        Event::ModifiersChanged(shift),
        Event::PointerMoved(from),
        button(from, true),
    ]);
    s.frame(vec![Event::PointerMoved(to)]);
    s.frame(vec![button(to, false)]);
    assert!(s.app.session().terminal().selected_text().is_some());
}

#[test]
fn drops_the_composition_when_another_pane_is_chosen() {
    let mut s = Screen::new("read x; exit 0");
    s.app.apply(Command::Split(Direction::Row));
    s.frame(Vec::new());
    let right = s.active_pane();
    let preedit = |text: &str| {
        Event::Ime(egui::ImeEvent::Preedit {
            text: text.to_string(),
            active_range_chars: None,
        })
    };
    s.frame(vec![preedit("あ")]);
    s.click(pos2(100.0, 200.0));
    s.frame(vec![preedit("")]);
    s.click(pos2(600.0, 200.0));
    assert_eq!(s.active_pane(), right);
    s.key(Key::Enter, Modifiers::NONE);
    s.until(|s, _| s.app.pane(right).is_none());
}

#[test]
fn redraws_after_an_unfinished_synchronized_update() {
    let mut s = Screen::new("printf '\\033[?2026hheld'; read x");
    s.until(|s, _| s.app.session().terminal().sync_remaining().is_some());
    s.until(|s, _| s.size(s.active_pane()).1.contains("held"));
}
