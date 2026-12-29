//! 新しいリリースの知らせを, 画面の操作で確かめる.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Event, Modifiers, OutputCommand, PointerButton, Pos2, RawInput, Rect, Shape,
};
use eframe::App as _;
use rs_pty::shell::Shell;
use rs_terminal_native::app::{App, Settings};
use rs_terminal_native::update::{PendingUpdate, Source, Updates};
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::update::{Kind, Version};

/// テスト用の公開鍵. 秘密鍵は残していない.
const KEY: &str = "untrusted comment: minisign public key: D74C6C00553EC226\n\
    RWQmwj5VAGxM19WhLkPcBu0ncm+5IJDy21MYObxQSXd1NVbWvdGcsvz4";
/// 版 0.2.0 の [`DATA`] の署名 (`tauri signer sign --app-version 0.2.0`).
const SIGNATURE: &str = "untrusted comment: signature from tauri secret key\n\
    RUQmwj5VAGxM161mhsBHH3CvSAIvgbRtJn+PUs7bQOGOABpspTyb09JYcpm3Wi4LJJaVNrf7f9xtByAp7fM+Emn+n2lMhpeN+gs=\n\
    trusted comment: timestamp:1798445982\tfile:update.bin\tversion:0.2.0\n\
    CPviWHonVpQEJABwrlKw1pGRrbQ644jfSBq2D5X/N37NkwFxnlfFCHD2nmq96y+K6GFN49iFCxrNO6utDgTVAw==";
/// 更新のファイルの中身.
const DATA: &[u8] = b"new version\n";

/// 要求のパスごとに, 決めた中身を返す HTTP サーバー. 無いパスは 404 にする.
fn serve(files: impl Fn(&str) -> Vec<(String, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let files = files(&base);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let path = request.split(' ').nth(1).unwrap_or_default();
            let (status, body) = match files.iter().find(|(name, _)| name == path) {
                Some((_, body)) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &b""[..]),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    base
}

type Manifest = Arc<Mutex<String>>;

/// `latest.json` だけは, 途中で変えられるサーバー.
fn serve_manifest(manifest: &Manifest) -> String {
    let files = serve(|_| vec![("/file".to_string(), DATA.to_vec())]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    *manifest.lock().unwrap() = json("0.2.0", &format!("{files}/file"));
    let manifest = manifest.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let body = manifest.lock().unwrap().clone();
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            )
            .unwrap();
        }
    });
    base
}

fn json(version: &str, url: &str) -> String {
    serde_json::json!({
        "version": version,
        "packages": { "deb": { "url": url, "signature": SIGNATURE } },
    })
    .to_string()
}

struct Screen {
    context: egui::Context,
    app: App,
    directory: PathBuf,
    pending: PendingUpdate,
    manifest: Manifest,
    opened: Vec<String>,
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

impl Screen {
    fn new(name: &str, kind: fn() -> Option<Kind>, config: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("rstn-update-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("config.json"), config).unwrap();
        let context = egui::Context::default();
        let settings = Settings {
            path: Some(directory.join("config.json")),
            shell: Shell {
                program: "/bin/sh".to_string(),
                args: vec!["-c".to_string(), "read line".to_string()],
                env: Vec::new(),
            },
            home: None,
            fonts: None,
            choose_log: |_, _| None,
            program: None,
            mingw: None,
            powershell: Vec::new(),
            data: None,
            first_shell: None,
            run_as_admin: |_, _| Err("unused".to_string()),
            language: Language::English,
        };
        let app = App::with_settings(context.clone(), settings, false).unwrap();
        let mut screen = Self {
            context,
            app,
            directory,
            pending: PendingUpdate::default(),
            manifest: Manifest::default(),
            opened: Vec::new(),
        };
        screen.watch(kind);
        screen
    }

    /// 更新を調べ始める. もう一度呼ぶと, 起動し直したのと同じになる.
    fn watch(&mut self, kind: fn() -> Option<Kind>) {
        let source = Source {
            manifest: serve_manifest(&self.manifest),
            key: KEY.to_string(),
            current: Version::parse("0.1.0"),
            kind,
            dismissed: Some(self.dismissed()),
            interval: Duration::from_millis(50),
        };
        let updates = Updates::new(self.context.clone(), source, self.pending.clone());
        self.app.use_updates(updates);
    }

    fn dismissed(&self) -> PathBuf {
        self.directory.join("data").join("update_dismissed")
    }

    /// 1 回描いて, 画面の文字列と, その中央の位置を返す.
    fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Pos2)> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 500.0))),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.context.run_ui(input, |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
        for command in output.platform_output.commands {
            if let OutputCommand::OpenUrl(open) = command {
                self.opened.push(open.url);
            }
        }
        let texts = output.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) => {
                let center = text.pos + text.galley.size() / 2.0;
                Some((text.galley.text().to_string(), center))
            }
            _ => None,
        });
        texts.collect()
    }

    fn find(&mut self, text: &str) -> Option<Pos2> {
        let texts = self.frame(Vec::new());
        texts.into_iter().find(|(t, _)| t == text).map(|(_, p)| p)
    }

    fn wait(&mut self, text: &str) -> Pos2 {
        let start = Instant::now();
        loop {
            if let Some(pos) = self.find(text) {
                return pos;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{text}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn click(&mut self, text: &str) {
        let pos = self.wait(text);
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
}

const AVAILABLE: &str = "Version v0.2.0 is available";
const READY: &str = "Version v0.2.0 will be installed when you quit";

#[test]
fn downloads_the_update_and_installs_it_at_exit() {
    let mut screen = Screen::new("install", || Some(Kind::Deb), "{}");
    screen.wait(AVAILABLE);
    screen.click("Update");
    screen.wait(READY);
    assert_eq!(screen.find("Update"), None);

    // 閉じても, 入れ替えはする. 覚えないので, 次の起動でまた知らせる
    screen.click("Close");
    assert_eq!(screen.find(READY), None);
    assert!(!screen.dismissed().exists());

    let count = std::cell::Cell::new(0);
    let run = |program: &str, _: &[&std::ffi::OsStr]| {
        assert_eq!(program, "pkexec");
        count.set(count.get() + 1);
        Ok(true)
    };
    screen.pending.install(None, &run);
    screen.pending.install(None, &run);
    assert_eq!(count.get(), 1);
}

#[test]
fn does_not_install_what_another_window_has_installed() {
    let mut screen = Screen::new("replaced", || Some(Kind::Deb), "{}");
    screen.click("Update");
    screen.wait(READY);
    let deleted = PathBuf::from("/usr/bin/rs-terminal-native (deleted)");
    screen
        .pending
        .install(Some(deleted), &|_, _| panic!("installed twice"));
}

#[test]
fn a_failed_installation_does_not_stop_the_exit() {
    let mut screen = Screen::new("cancelled", || Some(Kind::Deb), "{}");
    screen.click("Update");
    screen.wait(READY);
    let program = std::env::current_exe().ok();
    screen.pending.install(program, &|_, _| Ok(false));
}

#[test]
fn a_failed_download_can_be_tried_again() {
    let mut screen = Screen::new("failed", || Some(Kind::Deb), "{}");
    screen.wait(AVAILABLE);
    // 0.2.0 の署名が付いた 0.3.0
    let good = screen.manifest.lock().unwrap().clone();
    *screen.manifest.lock().unwrap() =
        good.replace("\"version\":\"0.2.0\"", "\"version\":\"0.3.0\"");
    screen.wait("Version v0.3.0 is available");
    for _ in 0..2 {
        screen.click("Update");
        screen.wait("Could not download version v0.3.0");
    }
    screen.click("Close");
    assert_eq!(
        std::fs::read_to_string(screen.dismissed()).unwrap(),
        "0.3.0"
    );
}

#[test]
fn only_opens_the_release_page_when_it_cannot_install() {
    let mut screen = Screen::new("page", || None, "{}");
    screen.wait(AVAILABLE);
    assert_eq!(screen.find("Update"), None);
    screen.click("Open the release page");
    assert_eq!(
        screen.opened,
        ["https://github.com/sluchin/rs-terminal-native/releases/tag/v0.2.0"]
    );

    // 閉じた版は, 起動し直しても知らせない
    screen.click("Close");
    screen.watch(|| None);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(screen.find(AVAILABLE), None);
}

#[test]
fn closes_the_notice_even_if_it_cannot_be_remembered() {
    let mut screen = Screen::new("unsaved", || None, "{}");
    std::fs::write(screen.directory.join("data"), "").unwrap();
    screen.click("Close");
    assert_eq!(screen.find(AVAILABLE), None);
}

#[test]
fn does_not_check_when_the_config_says_so() {
    let off = r#"{"checkForUpdates": false}"#;
    let mut screen = Screen::new("off", || None, off);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(screen.find(AVAILABLE), None);

    // 設定を直してウィンドウに戻ると, 調べる
    let config = screen.directory.join("config.json");
    std::fs::write(&config, "{}").unwrap();
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.wait(AVAILABLE);
    std::fs::write(&config, off).unwrap();
    screen.frame(vec![Event::WindowFocused(true)]);
    assert_eq!(screen.find(AVAILABLE), None);
}

#[test]
fn stays_quiet_when_the_release_cannot_be_read() {
    let mut screen = Screen::new("broken", || None, r#"{"checkForUpdates": false}"#);
    *screen.manifest.lock().unwrap() = "{".to_string();
    std::fs::write(screen.directory.join("config.json"), "{}").unwrap();
    screen.frame(vec![Event::WindowFocused(true)]);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(screen.find(AVAILABLE), None);
}

#[test]
fn checks_for_updates_from_the_menu_even_when_off() {
    let off = r#"{"checkForUpdates": false}"#;
    let mut screen = Screen::new("menu-off", || Some(Kind::Deb), off);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(screen.find(AVAILABLE), None);
    screen.click("≡");
    screen.click("Check for updates");
    screen.wait(AVAILABLE);
}

#[test]
fn tells_from_the_menu_when_there_is_no_update_and_can_be_closed() {
    let mut screen = Screen::new("up-to-date", || None, "{}");
    // 更新を知らせる版ではなく, 動いている版 (0.1.0) と同じ版を, 最新として返す
    *screen.manifest.lock().unwrap() = json("0.1.0", "http://unused");
    screen.click("≡");
    screen.click("Check for updates");
    screen.wait("No updates found");
    assert_eq!(screen.find(AVAILABLE), None);
    screen.click("Close");
    assert_eq!(screen.find("No updates found"), None);
}

#[test]
fn shows_a_dismissed_version_again_from_the_menu() {
    let mut screen = Screen::new("redismiss", || Some(Kind::Deb), "{}");
    screen.wait(AVAILABLE);
    screen.click("Close");
    assert_eq!(screen.find(AVAILABLE), None);
    screen.click("≡");
    screen.click("Check for updates");
    screen.wait(AVAILABLE);
}
