//! 貼り付ける文字列を, 端末へ送る形にします (xterm.js と同じ).

/// 貼り付ける文字列を, 端末へ送る形にします.
///
/// 改行は, Enter キーと同じ CR にする.
///
/// # Arguments
///
/// * `text` - 貼り付ける文字列.
/// * `bracketed` - 目印で挟むかどうか. 挟むときは, 中の ESC を記号に置き換える
///   (文字列の途中で, 終わりの目印を作れないようにする).
pub fn encode(text: &str, bracketed: bool) -> String {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "\u{241b}"))
    } else {
        text
    }
}
