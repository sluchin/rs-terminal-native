//! 管理者として起動するときの, コマンドラインの形を確かめる.

use rs_terminal_native::elevate::command_line;

#[test]
fn quotes_the_arguments_for_windows() {
    assert_eq!(
        command_line(&["--new-window", "--shell", "cmd.exe"]),
        "--new-window --shell cmd.exe"
    );
    // 空白を含むパスと, 空の引数は囲む
    assert_eq!(
        command_line(&[r"C:\Program Files\PowerShell\7\pwsh.exe", ""]),
        r#""C:\Program Files\PowerShell\7\pwsh.exe" """#
    );
    // 囲まないときの `\` は, そのまま
    assert_eq!(command_line(&[r"C:\a\"]), r"C:\a\");
    // `"` の前と, 閉じる `"` の前の `\` は 2 倍にする
    assert_eq!(command_line(&[r#"a\"b"#]), r#""a\\\"b""#);
    assert_eq!(command_line(&[r"a b\"]), r#""a b\\""#);
}
