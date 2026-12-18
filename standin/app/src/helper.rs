//! A helper trusted LINE's way: the main program serves a named pipe and starts its launcher as a
//! helper that connects to it, then asks Windows whether the client's image is the launcher's file,
//! `NtQueryInformationProcess(process, ProcessImageFileMapping, &file)`, as LINE asks of its
//! updater and its call plug-in before it trusts them (ticket 40). Wine 11.21 does not answer that
//! query and ya-line's overlay does (ADR 0009). It asks twice, of the launcher's file and of
//! another, its own: LINE's trust rests on the answer telling the two apart. The state reports what
//! came of it as `helper`: `authenticated` (yes for the launcher's file, no for the other),
//! `refused:STATUS` with the first answer's status in hexadecimal, `lenient` when the other file is
//! taken for the client's image too, `failed:STEP` when the exchange itself did not happen (a
//! helper that does not connect within 15 seconds is `failed:connect`), or `waiting` before it
//! ends. The outcome is also written to the helper file (`helper_file`), which a start removes
//! first.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use stand_in_common::{LAUNCHER_EXE, helper_file, wide};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_EXECUTE, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, WriteFile,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// `ProcessImageFileMapping`: the class LINE asks with.
const PROCESS_IMAGE_FILE_MAPPING: u32 = 44;
/// `SYNCHRONIZE`, which the file handle the query takes is opened with besides `FILE_EXECUTE`.
const SYNCHRONIZE: u32 = 0x0010_0000;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        process: HANDLE,
        class: u32,
        info: *mut c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
}

static RESULT: Mutex<String> = Mutex::new(String::new());
/// Whether the helper has connected, and whether the pipe was opened by the watch instead.
static CONNECTED: AtomicBool = AtomicBool::new(false);
static TIMED_OUT: AtomicBool = AtomicBool::new(false);
/// How long the helper has to connect.
const CONNECT_WITHIN: Duration = Duration::from_secs(15);

/// What came of the helper's exchange so far.
pub fn result() -> String {
    let result = RESULT.lock().map(|r| r.clone()).unwrap_or_default();
    if result.is_empty() {
        "waiting".to_owned()
    } else {
        result
    }
}

/// Starts the exchange on a thread of its own.
pub fn start() {
    let file = helper_file();
    let _ = std::fs::remove_file(&file);
    std::thread::spawn(move || {
        let outcome = exchange();
        let _ = std::fs::write(&file, &outcome);
        if let Ok(mut result) = RESULT.lock() {
            *result = outcome;
        }
    });
}

fn exchange() -> String {
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(ToOwned::to_owned))
    else {
        return "failed:dir".to_owned();
    };
    let launcher = dir.join(LAUNCHER_EXE);
    let name = format!(r"\\.\pipe\ya-line-stand-in-helper-{}", std::process::id());
    let wide_name = wide(&name);
    // SAFETY: every call follows its Win32 contract; the strings are terminated UTF-16 that outlive
    // the calls, and each handle is closed once.
    unsafe {
        let pipe = CreateNamedPipeW(
            wide_name.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            1,
            64,
            64,
            0,
            null(),
        );
        if pipe == INVALID_HANDLE_VALUE {
            return "failed:pipe".to_owned();
        }
        let started = std::process::Command::new(&launcher)
            .args(["--helper", &name])
            .spawn();
        if started.is_err() {
            CloseHandle(pipe);
            return "failed:start".to_owned();
        }
        // A helper that does not connect would leave the wait below without end: the watch
        // connects in its place, and the exchange then says so.
        let watched = name.clone();
        std::thread::spawn(move || {
            std::thread::sleep(CONNECT_WITHIN);
            if !CONNECTED.load(Ordering::SeqCst)
                && std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&watched)
                    .is_ok()
            {
                TIMED_OUT.store(true, Ordering::SeqCst);
            }
        });
        let connected =
            ConnectNamedPipe(pipe, null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED;
        CONNECTED.store(true, Ordering::SeqCst);
        if !connected || TIMED_OUT.load(Ordering::SeqCst) {
            CloseHandle(pipe);
            return "failed:connect".to_owned();
        }
        let other = std::env::current_exe().unwrap_or_default();
        let outcome = authenticate(pipe, &launcher.to_string_lossy(), &other.to_string_lossy());
        // The helper waits for one byte before it ends, so that it runs while it is asked about.
        let mut written = 0;
        WriteFile(pipe, [1u8].as_ptr(), 1, &mut written, null_mut());
        CloseHandle(pipe);
        outcome
    }
}

/// Asks whether the pipe's client runs the image at `launcher`, and whether it runs the one at
/// `other`, which it does not.
///
/// # Safety
///
/// `pipe` is a connected server end of a named pipe.
unsafe fn authenticate(pipe: HANDLE, launcher: &str, other: &str) -> String {
    // SAFETY: as the caller promises; the process handle opened here is closed here.
    unsafe {
        let mut pid = 0u32;
        if GetNamedPipeClientProcessId(pipe, &mut pid) == 0 {
            return "failed:client".to_owned();
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return "failed:process".to_owned();
        }
        let outcome = match (image_is(process, launcher), image_is(process, other)) {
            (None, _) | (_, None) => "failed:file".to_owned(),
            (Some(0), Some(0)) => "lenient".to_owned(),
            (Some(0), Some(_)) => "authenticated".to_owned(),
            (Some(status), _) => format!("refused:{:08x}", status.cast_unsigned()),
        };
        CloseHandle(process);
        outcome
    }
}

/// The status of LINE's question, whether `process` runs the image at `path`; `None` when the
/// file cannot be opened.
///
/// # Safety
///
/// `process` is an open process handle with query rights.
unsafe fn image_is(process: HANDLE, path: &str) -> Option<i32> {
    // SAFETY: as the caller promises; the file handle opened here is closed here, and the string
    // outlives the call that reads it.
    unsafe {
        let file = CreateFileW(
            wide(path).as_ptr(),
            FILE_EXECUTE | SYNCHRONIZE | FILE_READ_ATTRIBUTES | GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut handle = file;
        let status = NtQueryInformationProcess(
            process,
            PROCESS_IMAGE_FILE_MAPPING,
            (&raw mut handle).cast(),
            u32::try_from(size_of::<HANDLE>()).unwrap_or(8),
            null_mut(),
        );
        CloseHandle(file);
        Some(status)
    }
}
