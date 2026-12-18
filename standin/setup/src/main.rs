//! `stand-in-setup.exe`: installs the Stand-in into `%LOCALAPPDATA%\YaLineStandIn\bin`, records it
//! in the registry and puts shortcuts in the Start menu and on the desktop, as LINE's installer
//! does for LINE. `/S` installs without asking, as an unattended install needs; without it, the
//! installer asks first. Exit status: 0 installed, 1 cancelled, 2 a file could not be written,
//! 3 the registry could not be written, 4 the installer was built without the programs it
//! carries, 5 a shortcut could not be made, 6 it was started by a path on no drive.

#![windows_subsystem = "windows"]

mod shortcut;

use std::process::ExitCode;
use std::time::Duration;

use stand_in_common::{
    CALL_EXE, Key, LAUNCHER_EXE, MAIN_EXE, PENDING_VALUE, UNINSTALL_KEY, VERSION, VERSION_VALUE,
    VIEWER_EXE, install_dir, wide,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{IDOK, MB_OKCANCEL, MessageBoxW};

/// Set to a number of seconds, at most [`MAX_HOLD`], the installer waits that long before it
/// writes anything, so that a test can act while it runs (`docs/stand-in.md`).
const HOLD_VAR: &str = "YA_LINE_STANDIN_SETUP_HOLD";
const MAX_HOLD: u64 = 60;

const MAIN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stand-in.exe"));
const LAUNCHER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stand-in-launcher.exe"));

fn main() -> ExitCode {
    if cfg!(payload_missing) {
        return ExitCode::from(4);
    }
    // LINE's installer ends at once, with exit status 2, when it is started by a path on no
    // drive, the `\\?\unix\` path Wine gives a file outside the Prefix's drives; the Stand-in's
    // ends too, so that ya-line's tests see an installer given such a path (D209).
    if !std::env::current_exe().is_ok_and(|exe| on_a_drive(&exe)) {
        return ExitCode::from(6);
    }
    let silent = std::env::args()
        .skip(1)
        .any(|a| a.eq_ignore_ascii_case("/S"));
    if !silent && !confirm() {
        return ExitCode::from(1);
    }
    if let Some(seconds) = std::env::var(HOLD_VAR)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_secs(seconds.min(MAX_HOLD)));
    }
    let dir = install_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return ExitCode::from(2);
    }
    // The viewer and the call program are the main program under other names (tickets 52 and 61).
    for (name, bytes) in [
        (MAIN_EXE, MAIN),
        (LAUNCHER_EXE, LAUNCHER),
        (VIEWER_EXE, MAIN),
        (CALL_EXE, MAIN),
    ] {
        if !write_with_retries(&dir.join(name), bytes) {
            return ExitCode::from(2);
        }
    }
    let Some(key) = Key::create(UNINSTALL_KEY) else {
        return ExitCode::from(3);
    };
    let recorded = key.set_string("DisplayName", "Stand-in")
        && key.set_string(VERSION_VALUE, VERSION)
        && key.set_string("Publisher", "ya-line")
        && key.set_string("InstallLocation", &dir.display().to_string())
        && key.set_string("DisplayIcon", &dir.join(MAIN_EXE).display().to_string())
        && key.set_dword("NoModify", 1)
        && key.set_dword("NoRepair", 1);
    key.delete(PENDING_VALUE);
    if !recorded {
        return ExitCode::from(3);
    }
    if !shortcut::create(&dir.join(LAUNCHER_EXE)) {
        return ExitCode::from(5);
    }
    ExitCode::SUCCESS
}

/// Whether `path` is on a drive: `C:\...`, or `\\?\C:\...` as Windows writes a long one.
fn on_a_drive(path: &std::path::Path) -> bool {
    let full = path.as_os_str().to_string_lossy();
    let text = full.strip_prefix(r"\\?\").unwrap_or(&full).as_bytes();
    text.len() >= 3 && text[0].is_ascii_alphabetic() && text[1] == b':' && text[2] == b'\\'
}

/// A running Stand-in keeps its program file open for a moment after it was asked to end.
fn write_with_retries(path: &std::path::Path, bytes: &[u8]) -> bool {
    for _ in 0..20 {
        if std::fs::write(path, bytes).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

fn confirm() -> bool {
    let text = wide("Install the Stand-in, ya-line's test program?");
    let title = wide("Stand-in setup");
    // SAFETY: both strings are terminated UTF-16; no owner window.
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OKCANCEL,
        )
    };
    answer == IDOK
}
