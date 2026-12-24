//! rs-terminal-native の起動.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use rs_terminal_native::app::{App, TITLE};
use rs_terminal_native::view;
use rs_terminal_native_core::session::login_shell;

// ウィンドウを開いてイベントループを回すだけなので, cargo test では確かめられない.
#[cfg(not(tarpaulin_include))]
fn main() -> eframe::Result {
    env_logger::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([800.0, 500.0]),
        // Ctrl-C, Ctrl-X, Ctrl-V は, クリップボードの操作にせず, キーのまま受け取る
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(|creation| {
            let x11 = view::is_x11(
                cfg!(all(unix, not(target_os = "macos"))),
                std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
            );
            Ok(Box::new(App::new(
                creation.egui_ctx.clone(),
                &login_shell(),
                x11,
            )?))
        }),
    )
}
