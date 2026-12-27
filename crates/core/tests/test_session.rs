#![cfg(unix)]

use rs_terminal_native_core::language::Language;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use rs_pty::shell::Shell;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::session::{login_shell, macos_shell, Session};
use rs_terminal_native_core::session_log::{open_log_file, SessionLog};
use rs_terminal_native_core::terminal::Size;

const SIZE: Size = Size { cols: 40, rows: 5 };

fn sh(script: &str) -> Shell {
    Shell {
        program: "/bin/sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        env: Vec::new(),
    }
}

fn spawn(script: &str) -> (Session, Receiver<()>) {
    let (sender, changed) = channel();
    let session = Session::spawn(&sh(script), None, SIZE, move || {
        let _ = sender.send(());
    })
    .unwrap();
    (session, changed)
}

fn text(session: &Session) -> String {
    let screen = session.terminal().screen(Theme::default());
    screen.cells.iter().map(|c| c.text.as_str()).collect()
}

fn wait(changed: &Receiver<()>, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "時間内に終わらない"
        );
        let _ = changed.recv_timeout(Duration::from_millis(50));
    }
}

#[test]
fn runs_a_program_and_sends_input() {
    let (mut session, changed) = spawn("read line; stty size; echo got-$line");
    session.resize(Size { cols: 30, rows: 4 }).unwrap();
    session.resize(Size { cols: 30, rows: 4 }).unwrap();
    session.write("abc\r");
    wait(&changed, || {
        session.exited() && text(&session).contains("got-abc")
    });
    assert!(text(&session).contains("430"));
}

#[test]
fn answers_queries_from_the_program() {
    // カーソルの位置を問い合わせて, 返事の長さを数える
    let (session, changed) =
        spawn("stty raw -echo; printf '\\033[6n'; n=$(head -c 6 | wc -c); echo len=$n");
    wait(&changed, || text(&session).contains("len=6"));
}

#[test]
fn reports_a_missing_program() {
    let shell = Shell {
        program: "/nonexistent".to_string(),
        args: Vec::new(),
        env: Vec::new(),
    };
    assert!(Session::spawn(&shell, None, SIZE, || {}).is_err());
    assert!(!login_shell().program.is_empty());
}

/// 書き込みに失敗する書き出し先.
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _data: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("full"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn records_the_output_until_stopped() {
    let path = std::env::temp_dir().join(format!("rstn-session-log-{}", std::process::id()));
    let (session, changed) = spawn("read a; echo recorded; read b");
    let file = open_log_file(&path, false, Language::Japanese).unwrap();
    session.start_log(SessionLog::new(Box::new(file), true, None));
    assert!(session.logging());
    session.write("\r");
    wait(&changed, || {
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("recorded\n")
    });
    session.stop_log();
    assert!(!session.logging());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn stops_recording_when_the_log_cannot_be_written() {
    let (session, changed) = spawn("read a; echo shown; read b");
    session.start_log(SessionLog::new(Box::new(Broken), false, None));
    session.write("\r");
    wait(&changed, || text(&session).contains("shown"));
    assert!(!session.logging());
    assert_eq!(session.take_log_failure().as_deref(), Some("full"));
    assert!(session.take_log_failure().is_none());
}

#[test]
fn starts_a_login_shell_with_utf8_on_macos() {
    let shell = macos_shell(login_shell(), false);
    assert_eq!(shell.args, ["-l"]);
    assert_eq!(shell.env, [("LC_CTYPE".to_string(), "UTF-8".to_string())]);
    // ロケールがあれば, 変えない
    assert!(macos_shell(login_shell(), true).env.is_empty());
}

#[test]
fn shows_an_unfinished_synchronized_update() {
    let (session, changed) =
        spawn("stty raw -echo; printf '\\033[?2026hheld\\033[6n'; head -c 1; read a");
    wait(&changed, || session.terminal().sync_remaining().is_some());
    wait(&changed, || session.flush_sync().is_none());
    assert!(text(&session).contains("held"));
}

/// 画面を止めずに書けることを, 時間で確かめる.
fn writes_at_once(session: &Session, data: &str) {
    let start = Instant::now();
    session.write(data);
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn does_not_wait_for_a_program_that_reads_nothing() {
    let (mut session, changed) = spawn("stty raw -echo; echo ready; sleep 30");
    wait(&changed, || text(&session).contains("ready"));
    writes_at_once(&session, &"a".repeat(1_000_000));
    writes_at_once(&session, "b");
    session.resize(Size { cols: 30, rows: 4 }).unwrap();
    let start = Instant::now();
    drop(session);
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn delivers_a_large_input_in_order() {
    let (session, changed) =
        spawn("stty raw -echo; echo ready; head -c 1000003 | tail -c 3; read a");
    wait(&changed, || text(&session).contains("ready"));
    writes_at_once(&session, &"a".repeat(1_000_000));
    writes_at_once(&session, "xyz");
    wait(&changed, || text(&session).contains("xyz"));
}
