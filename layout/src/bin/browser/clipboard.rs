//! Буфер обмена через системные команды macOS (`pbpaste`, `pbcopy`): новых зависимостей не нужно.
//! Если команды нет (другая система) или она не отвечает, вставка и копирование молча ничего не делают.
use std::io::Write;
use std::process::{Command, Stdio};

/// Текст из буфера обмена.
pub fn read() -> Option<String> {
    let out = Command::new("pbpaste").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

/// Кладёт текст в буфер обмена.
pub fn write(text: &str) {
    let Ok(mut child) = Command::new("pbcopy").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    else {
        return;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let _ = child.wait();
}
