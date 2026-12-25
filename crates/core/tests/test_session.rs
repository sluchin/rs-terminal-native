#![cfg(unix)]

use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use rs_pty::shell::Shell;
use rs_terminal_native_core::colors::Theme;
use rs_terminal_native_core::session::{login_shell, Session};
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
    session.write("abc\r").unwrap();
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
