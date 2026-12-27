use rs_terminal_native_core::language::Language;
use std::io::Write;
use std::sync::{Arc, Mutex};

use rs_terminal_native_core::session_log::{
    default_name, local_timestamp, open_log_file, PlainFilter, SessionLog,
};

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Buffer {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Buffer {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn removes_escape_sequences_across_chunks() {
    let mut filter = PlainFilter::default();
    let mut out = filter.feed("a\x1b[1;3");
    out += &filter.feed("1mb\x1b]0;title\x07c\x1b]0;x\x1b\\d\x1b(Be\x1b=f\r\n\tg\x08");
    assert_eq!(out, "abcdef\n\tg");
}

#[test]
fn writes_the_output_as_it_is() {
    let buffer = Buffer::default();
    let mut log = SessionLog::new(Box::new(buffer.clone()), false, None);
    log.write_output("\x1b[1mx\r\n").unwrap();
    assert_eq!(buffer.text(), "\x1b[1mx\r\n");
}

#[test]
fn stamps_the_head_of_each_line() {
    let buffer = Buffer::default();
    let clock = Box::new(|| "> ".to_string());
    let mut log = SessionLog::new(Box::new(buffer.clone()), true, Some(clock));
    log.write_output("a\r\nb").unwrap();
    log.write_output("c\n").unwrap();
    assert_eq!(buffer.text(), "> a\n> bc\n");
}

#[test]
fn appends_or_overwrites_the_file() {
    let path = std::env::temp_dir().join(format!("rstn-log-{}", std::process::id()));
    std::fs::write(&path, "old\n").unwrap();
    open_log_file(&path, true, Language::Japanese)
        .unwrap()
        .write_all(b"a")
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old\na");
    open_log_file(&path, false, Language::Japanese)
        .unwrap()
        .write_all(b"new")
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    std::fs::remove_file(&path).unwrap();
    let error = open_log_file(&path.join("none"), true, Language::Japanese).unwrap_err();
    assert!(error.contains("開けません"), "{error}");
}

#[test]
fn makes_the_name_and_the_timestamp_from_the_current_time() {
    let name = default_name();
    assert!(name.starts_with("rs-terminal-native-") && name.ends_with(".log"));
    assert_eq!(local_timestamp().len(), "[2026-12-14 09:30:00] ".len());
}

#[test]
fn removes_the_contents_of_control_strings() {
    let mut filter = PlainFilter::default();
    let mut out = filter.feed("a\x1bPq#0;2\x07;0\x1b");
    out += &filter.feed("\\b\x1b_apc\x1b\\c\x1b^pm\x1b\\d\x1bXsos\x1b\\e");
    assert_eq!(out, "abcde");
}

#[test]
fn is_interrupted_by_can_sub_and_a_new_escape() {
    let mut filter = PlainFilter::default();
    assert_eq!(filter.feed("\x1b_junk\x18a\x1b]t\x1ab"), "ab");
    // ST でない ESC は, 次のシーケンスの始まり
    assert_eq!(filter.feed("\x1b_bin\x1b[0mc"), "c");
    assert_eq!(filter.feed("\x1bPtmux;\x1b\x1b]0;title\x07\x1b\\d"), "d");
}
