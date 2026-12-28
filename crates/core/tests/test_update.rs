//! 更新の確認, ダウンロード, 入れ替えを確かめる.

use std::cell::RefCell;
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use rs_terminal_native_core::update::{latest, verify, Kind, Release, Update, Version};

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

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// `kind` の形式だけがあるリリース.
fn release(base: &str, kind: &str) -> Release {
    let json = serde_json::json!({
        "version": "0.2.0",
        "packages": { kind: { "url": format!("{base}/file"), "signature": SIGNATURE } },
    });
    Release::parse(json.to_string().as_bytes()).unwrap()
}

fn download(kind: Kind) -> Update {
    let base = serve(|_| vec![("/file".to_string(), DATA.to_vec())]);
    Update::download(&release(&base, kind.name()), kind, KEY).unwrap()
}

#[test]
fn compares_versions_as_numbers() {
    assert!(version("v0.10.0") > version("0.9.9"));
    assert_eq!(version("v1.2.3").to_string(), "1.2.3");
    for text in ["", "1.2", "1.2.3.4", "1.2.x", "1.2.3-rc1"] {
        assert_eq!(Version::parse(text), None, "{text}");
    }
}

#[test]
fn reads_the_latest_release() {
    let base = serve(|_| {
        vec![
            ("/ok".to_string(), br#"{"version": "0.2.0"}"#.to_vec()),
            ("/version".to_string(), br#"{"version": "new"}"#.to_vec()),
            ("/broken".to_string(), b"{".to_vec()),
            ("/large".to_string(), vec![b' '; 1024 * 1024 + 1]),
        ]
    });
    let release = latest(&format!("{base}/ok")).unwrap();
    assert_eq!(release.version, version("0.2.0"));
    assert!(release.packages.is_empty());
    assert!(release.page().ends_with("/releases/tag/v0.2.0"));
    for path in ["version", "broken", "large", "missing"] {
        assert!(latest(&format!("{base}/{path}")).is_err(), "{path}");
    }
}

#[test]
fn finds_how_the_program_was_installed() {
    let program = Path::new("/mount/usr/bin/app");
    let none = |_: &str| None;
    let detect_with = |owner: &'static str, pkexec: bool| {
        Kind::detect(program, none, &move |tool, args| {
            if tool == "pkexec" {
                assert_eq!(args, ["--version"]);
                return if pkexec {
                    Ok(true)
                } else {
                    Err(io::ErrorKind::NotFound.into())
                };
            }
            assert_eq!(args[1], program.as_os_str());
            match tool {
                "dpkg-query" if owner == "missing" => Err(io::ErrorKind::NotFound.into()),
                _ => Ok(tool == owner),
            }
        })
    };
    let detect = |owner| detect_with(owner, true);
    assert_eq!(detect("dpkg-query"), Some(Kind::Deb));
    assert_eq!(detect("rpm"), Some(Kind::Rpm));
    assert_eq!(detect("missing"), None);
    // `pkexec` が無ければ, パッケージは入れ替えられない
    assert_eq!(detect_with("dpkg-query", false), None);
    assert_eq!(detect_with("rpm", false), None);

    // 環境変数があっても, AppImage の外で動いていれば, 使わない
    let appimage = |directory: &'static str| {
        let get = move |name: &str| {
            Some(PathBuf::from(match name {
                "APPIMAGE" => "/home/me/app.AppImage",
                _ => directory,
            }))
        };
        Kind::detect(program, get, &|_, _| Ok(false))
    };
    let file = PathBuf::from("/home/me/app.AppImage");
    assert_eq!(appimage("/mount"), Some(Kind::AppImage(file)));
    assert_eq!(appimage("/other"), None);
}

#[test]
fn accepts_only_the_signed_data_of_the_version() {
    let new = version("0.2.0");
    assert_eq!(verify(DATA, SIGNATURE, KEY, new), Ok(()));
    assert!(verify(b"changed", SIGNATURE, KEY, new).is_err());
    assert!(verify(DATA, "broken", KEY, new).is_err());
    assert!(verify(DATA, SIGNATURE, "broken", new).is_err());
    // 古い版のファイルを, 新しい版と偽ったとき
    let error = verify(DATA, SIGNATURE, KEY, version("0.3.0")).unwrap_err();
    assert!(error.contains("0.3.0"), "{error}");
    // 版の番号を書き換えると, 署名が合わない
    let forged = SIGNATURE.replace("version:0.2.0", "version:0.3.0");
    assert!(verify(DATA, &forged, KEY, version("0.3.0")).is_err());
}

#[test]
fn refuses_a_download_that_cannot_be_verified() {
    let base = serve(|_| vec![("/file".to_string(), b"changed".to_vec())]);
    assert!(Update::download(&release(&base, "deb"), Kind::Deb, KEY).is_err());
    let error = Update::download(&release(&base, "deb"), Kind::Rpm, KEY).unwrap_err();
    assert!(error.contains("rpm"), "{error}");
    let missing = release(&format!("{base}/missing"), "deb");
    assert!(Update::download(&missing, Kind::Deb, KEY).is_err());
}

#[test]
fn installs_a_package_as_the_administrator() {
    for (kind, tool, option) in [(Kind::Deb, "dpkg", "-i"), (Kind::Rpm, "rpm", "-U")] {
        let update = download(kind);
        let used = RefCell::new(PathBuf::new());
        let run = |program: &str, args: &[&OsStr]| {
            assert_eq!(program, "pkexec");
            assert_eq!(args[..2], [OsStr::new(tool), OsStr::new(option)]);
            assert_eq!(std::fs::read(args[2]).unwrap(), DATA);
            *used.borrow_mut() = args[2].into();
            Ok(true)
        };
        assert_eq!(update.install(&run), Ok(()));
        // 使ったファイルは残さない
        assert!(!used.borrow().exists());
        assert!(update.install(&|_, _| Ok(false)).is_err());
        let missing = |_: &str, _: &[&OsStr]| Err(io::ErrorKind::NotFound.into());
        assert!(update.install(&missing).is_err());
    }
}

#[test]
fn replaces_the_appimage_and_keeps_its_permissions() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("app.AppImage");
    std::fs::write(&file, "old version").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let before = std::fs::metadata(&file).unwrap().permissions();

    let update = download(Kind::AppImage(file.clone()));
    assert_eq!(update.install(&|_, _| Ok(false)), Ok(()));
    assert_eq!(std::fs::read(&file).unwrap(), DATA);
    assert_eq!(std::fs::metadata(&file).unwrap().permissions(), before);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);

    // 元のファイルが無くなっていたら, 作らない
    std::fs::remove_file(&file).unwrap();
    assert!(update.install(&|_, _| Ok(false)).is_err());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn runs_a_program_and_tells_whether_it_succeeded() {
    use rs_terminal_native_core::update::run;
    assert!(run("sh", &["-c".as_ref(), "exit 0".as_ref()]).unwrap());
    assert!(!run("sh", &["-c".as_ref(), "exit 1".as_ref()]).unwrap());
    assert!(run("/nonexistent/program", &[]).is_err());
}
