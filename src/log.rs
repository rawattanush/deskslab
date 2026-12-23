//! A short diary for troubleshooting: `%LOCALAPPDATA%\Deskslab\deskslab.log`. It stays on the PC.

use std::io::Write;
use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX: u64 = 128 * 1024;

/// `2026-01-31 08:05:09`
pub fn now() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

pub fn note(what: &str) {
    let dir = &crate::paths::paths().data;
    if !dir.is_dir() {
        return; // not installed: leave no traces
    }
    let path = dir.join("deskslab.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}  {}", now(), what);
    }
}
