//! rs-terminal-native の起動.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::time::Duration;

use eframe::egui;
use rs_pty::shell::detect_mingw_shells;
use rs_terminal_native::app::{App, Settings, NEW_WINDOW, SHELL, TITLE};
use rs_terminal_native::update::{PendingUpdate, Source, Updates};
use rs_terminal_native::{elevate, fonts, view};
use rs_terminal_native_core::config::default_path;
use rs_terminal_native_core::language::Language;
use rs_terminal_native_core::powershell;
use rs_terminal_native_core::session::{login_shell, macos_shell};
use rs_terminal_native_core::startup::{self, StartupLog};
use rs_terminal_native_core::update::{self, Kind, Version};

// OS の保存の画面を出すので, cargo test では確かめられない.
#[cfg(not(tarpaulin_include))]
fn choose_log(name: String, directory: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_file_name(name);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog.save_file()
}

// OS の失敗の理由 (`strerror`) を, 利用者の言語にする. Rust は, 何もしなければ C ロケールのままになる.
// プロセス全体の設定を変えるので, ほかのスレッドを作る前に呼ぶ. 表示は実機で確かめる.
#[cfg(not(tarpaulin_include))]
fn use_system_messages() {
    #[cfg(unix)]
    // SAFETY: 起動してすぐで, ほかのスレッドは無い. 渡すのは, 空の C の文字列
    unsafe {
        libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
        libc::setlocale(libc::LC_MESSAGES, c"".as_ptr());
    }
}

// 動いているアプリの入れ方. Windows と macOS では入れ替えず, リリースのページだけを案内する.
#[cfg(not(tarpaulin_include))]
fn installed_kind() -> Option<Kind> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    let get = |name: &str| std::env::var_os(name).map(Into::into);
    Kind::detect(&program, get, &update::run)
}

// 実際のファイルと環境変数を読むので, cargo test では確かめない (`powershell::detect` を確かめている).
#[cfg(not(tarpaulin_include))]
fn detect_powershell() -> Vec<rs_pty::shell::ShellChoice> {
    if !cfg!(windows) {
        return Vec::new();
    }
    powershell::detect(|name| std::env::var(name).ok(), std::path::Path::is_file)
}

// ウィンドウを開いてイベントループを回すだけなので, cargo test では確かめられない.
#[cfg(not(tarpaulin_include))]
fn main() -> eframe::Result {
    // 起動が遅いときに, どの段階で時間がかかったかを調べる
    let mut startup = StartupLog::new(startup::default_path());
    startup.mark("main");
    use_system_messages();
    env_logger::init();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            // デスクトップ登録用のファイル (`linux/*.desktop`) と同じ名前にする
            .with_app_id(TITLE)
            // 読めなければ, アイコンなしで開く
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../icons/256x256.png"))
                    .unwrap_or_default(),
            )
            // 前回の大きさがあれば, `eframe` が置き換える
            .with_inner_size([800.0, 500.0])
            .with_min_inner_size([400.0, 300.0]),
        // Ctrl-C, Ctrl-X, Ctrl-V は, クリップボードの操作にせず, キーのまま受け取る
        clipboard_shortcuts: false,
        ..Default::default()
    };
    let x11 = view::is_x11(
        cfg!(all(unix, not(target_os = "macos"))),
        // `winit` は, `WAYLAND_SOCKET` だけでも Wayland を使う
        ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
            .as_deref(),
    );
    // Wayland では OS が枠を描かないので, タブの列にウィンドウのボタンを置く
    let own_frame = cfg!(all(unix, not(target_os = "macos"))) && !x11;
    options.viewport = options.viewport.with_decorations(!own_frame);
    if std::env::args().any(|arg| arg == NEW_WINDOW) {
        // 復元した位置のままだと, 元のウィンドウの真上に重なる. Windows と macOS では, ずれない
        options.window_builder = Some(Box::new(|mut viewport| {
            viewport.position = viewport.position.map(|p| p + egui::vec2(30.0, 30.0));
            viewport
        }));
    }
    let pending = PendingUpdate::default();
    let downloaded = pending.clone();
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            startup.mark("window");
            let mut shell = login_shell();
            if cfg!(target_os = "macos") {
                let has_locale = ["LC_ALL", "LC_CTYPE", "LANG"]
                    .iter()
                    .any(|name| std::env::var_os(name).is_some());
                shell = macos_shell(shell, has_locale);
            }
            let settings = Settings {
                path: default_path(),
                data: dirs::data_local_dir(),
                shell,
                home: dirs::home_dir(),
                fonts: Some(fonts::load),
                choose_log,
                program: std::env::current_exe().ok(),
                mingw: cfg!(windows).then(detect_mingw_shells),
                powershell: detect_powershell(),
                // 管理者のウィンドウは, 選んだシェルで開く
                first_shell: std::env::args().skip_while(|arg| arg != SHELL).nth(1),
                run_as_admin: elevate::run_as_admin,
                language: Language::detect(
                    |name| std::env::var(name).ok(),
                    sys_locale::get_locale(),
                ),
            };
            let mut app = App::with_settings(creation.egui_ctx.clone(), settings, x11)?;
            startup.mark("shell");
            if own_frame {
                app.use_own_frame();
            }
            app.record_startup_to(startup);
            let source = Source {
                manifest: update::MANIFEST.to_string(),
                key: include_str!("../updater.pub").to_string(),
                current: Version::parse(env!("CARGO_PKG_VERSION")),
                kind: installed_kind,
                dismissed: dirs::data_local_dir()
                    .map(|directory| directory.join(TITLE).join("update_dismissed")),
                interval: Duration::from_secs(60 * 60),
            };
            app.use_updates(Updates::new(creation.egui_ctx.clone(), source, downloaded));
            Ok(Box::new(app))
        }),
    );
    // ウィンドウを閉じてシェルを終えた後に, 入れ替える
    pending.install(std::env::current_exe().ok(), &update::run);
    result
}
