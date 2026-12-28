//! 管理者として, このアプリケーションの新しいウィンドウを開きます (Windows だけ).
//!
//! 管理者のプログラムは, 管理者でないプロセスの疑似コンソールの中では動かせない.
//! そのため, タブではなく, 管理者の別のウィンドウ (別のプロセス) で開く.

use std::path::Path;

/// 管理者として起動した結果.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Elevated {
    /// 起動した.
    Started,
    /// 利用者が, 確認の画面でやめた.
    Cancelled,
}

/// 管理者としてプログラムを起動する関数. 失敗したら, その理由.
pub type RunAsAdmin = fn(&Path, &[&str]) -> Result<Elevated, String>;

/// 引数を, Windows のコマンドラインの 1 行にします (`CommandLineToArgvW` が元の引数に戻せる形).
///
/// 空白, タブ, `"` を含む引数と空の引数は `"` で囲み, `"` の前の `\` は 2 倍にします.
pub fn command_line(args: &[&str]) -> String {
    let quoted = args.iter().map(|arg| {
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            return (*arg).to_string();
        }
        let mut text = String::from('"');
        // まだ書いていない, 続いている `\` の数
        let mut backslashes = 0;
        for c in arg.chars() {
            if c == '\\' {
                backslashes += 1;
                continue;
            }
            let count = if c == '"' {
                backslashes * 2 + 1
            } else {
                backslashes
            };
            text.extend(std::iter::repeat_n('\\', count));
            text.push(c);
            backslashes = 0;
        }
        // 閉じる `"` の前の `\` も 2 倍にする
        text.extend(std::iter::repeat_n('\\', backslashes * 2));
        text.push('"');
        text
    });
    quoted.collect::<Vec<_>>().join(" ")
}

/// 管理者としてプログラムを起動します. 確認の画面 (UAC) が出ているあいだは, 戻りません.
///
/// # Errors
///
/// 起動できないとき. Windows 以外では, いつも失敗します.
// OS の確認の画面を出すので, cargo test では確かめられない (引数の形は `command_line` を確かめている).
#[cfg(not(tarpaulin_include))]
pub fn run_as_admin(program: &Path, args: &[&str]) -> Result<Elevated, String> {
    #[cfg(windows)]
    {
        windows::run_as_admin(program, &command_line(args))
    }
    #[cfg(not(windows))]
    {
        let _ = (program, args);
        Err("only on Windows".to_string())
    }
}

#[cfg(windows)]
#[cfg(not(tarpaulin_include))]
mod windows {
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{GetLastError, ERROR_CANCELLED};
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    use super::Elevated;

    /// 終わりに 0 を付けた UTF-16.
    fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    pub fn run_as_admin(program: &Path, parameters: &str) -> Result<Elevated, String> {
        let verb = wide("runas");
        let file = wide(program);
        let parameters = wide(parameters);
        // SAFETY: すべての欄が 0 (null) の構造体は, 正しい値.
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.nShow = SW_SHOWNORMAL as _;
        // SAFETY: 文字列は, 呼び出しが終わるまで生きている.
        if unsafe { ShellExecuteExW(&mut info) } != 0 {
            return Ok(Elevated::Started);
        }
        // SAFETY: 直前の呼び出しの失敗の理由を読むだけ.
        let error = unsafe { GetLastError() };
        if error == ERROR_CANCELLED {
            Ok(Elevated::Cancelled)
        } else {
            Err(std::io::Error::from_raw_os_error(error as i32).to_string())
        }
    }
}
