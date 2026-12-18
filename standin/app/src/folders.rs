//! What the Stand-in sees of the Host's folders (ticket 25): its drives, Windows' personal folders,
//! a file it saves into Downloads, a file it saves and marks as come from the Internet, the places
//! its file dialog lists, whether a path opens, and the files dropped onto its main window; and
//! Wine's file browser started as LINE's "Open folder" starts it (ticket 47).

use std::ptr::{null, null_mut};

use stand_in_common::wide;
use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_WRITE, GetLastError, HWND, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, GetLogicalDrives, WriteFile,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Threading::{CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::UI::Controls::cmb2;
use windows_sys::Win32::UI::Shell::{
    DragFinish, DragQueryFileW, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads,
    FOLDERID_Pictures, FOLDERID_Videos, HDROP, SHGetKnownFolderPath,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CB_GETCOUNT, CB_GETLBTEXT, CB_GETLBTEXTLEN, GetDlgItem, SendMessageW,
};
use windows_sys::core::GUID;

use crate::control::quote;

/// The personal folders the Stand-in reports, by the names ya-line's settings give them.
const KNOWN: [(&str, &GUID); 5] = [
    ("desktop", &FOLDERID_Desktop),
    ("documents", &FOLDERID_Documents),
    ("downloads", &FOLDERID_Downloads),
    ("pictures", &FOLDERID_Pictures),
    ("videos", &FOLDERID_Videos),
];

/// A personal folder's Windows path, by its name in [`KNOWN`].
fn known_path(id: &GUID) -> Option<String> {
    let mut path = null_mut();
    // SAFETY: the shell allocates the string, which is read and freed here.
    unsafe {
        if SHGetKnownFolderPath(id, 0, null_mut(), &mut path) != 0 || path.is_null() {
            return None;
        }
        let mut length = 0;
        while *path.add(length) != 0 {
            length += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(path, length));
        CoTaskMemFree(path.cast());
        Some(text)
    }
}

/// `{"drives":["C:",...],"known":{"downloads":"C:\\users\\user\\Downloads",...}}`.
pub fn folders_json() -> String {
    // SAFETY: a plain query.
    let mask = unsafe { GetLogicalDrives() };
    let drives: Vec<String> = (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| quote(&format!("{}:", char::from(b'A' + i))))
        .collect();
    let known: Vec<String> = KNOWN
        .iter()
        .map(|(name, id)| {
            let path = known_path(id).map_or_else(|| "null".to_owned(), |p| quote(&p));
            format!("{}:{path}", quote(name))
        })
        .collect();
    format!(
        "{{\"drives\":[{}],\"known\":{{{}}}}}",
        drives.join(","),
        known.join(",")
    )
}

/// Saves a file named `name` into the Downloads folder, as an application saves a file it
/// received; gives its Windows path.
pub fn save_download(name: &str) -> Result<String, String> {
    if name.is_empty() || name.contains(['\\', '/', ':']) {
        return Err("save-download takes a file name".into());
    }
    let folder = known_path(&FOLDERID_Downloads).ok_or("there is no Downloads folder")?;
    let path = format!("{folder}\\{name}");
    std::fs::write(&path, "saved by the Stand-in\n")
        .map_err(|e| format!("{path} could not be written: {e}"))?;
    Ok(path)
}

/// The zone information Windows gives a file that came from the Internet.
const ZONE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";

/// Saves a file at the Windows path `path`, then marks it as come from the Internet, as LINE does
/// with a file it saves: its zone information goes to `PATH:Zone.Identifier` through CreateFileW,
/// an alternate data stream on Windows, which Wine makes a file of its own beside the saved one
/// (ticket 46). Gives the path.
pub fn save_marked(path: &str) -> Result<String, String> {
    if path.is_empty() || path.ends_with('\\') {
        return Err("save-marked takes a Windows path".into());
    }
    std::fs::write(path, "saved by the Stand-in\n")
        .map_err(|e| format!("{path} could not be written: {e}"))?;
    let stream = format!("{path}:Zone.Identifier");
    // SAFETY: the string outlives the call that reads it, and the buffer the one that writes it;
    // the handle opened here is closed here.
    unsafe {
        let file = CreateFileW(
            wide(&stream).as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return Err(format!(
                "{stream} could not be made: error {}",
                GetLastError()
            ));
        }
        let mut written = 0;
        let wrote = WriteFile(
            file,
            ZONE.as_ptr(),
            ZONE.len() as u32,
            &mut written,
            null_mut(),
        );
        CloseHandle(file);
        if wrote == 0 || written as usize != ZONE.len() {
            return Err(format!("{stream} could not be written"));
        }
    }
    Ok(path.to_owned())
}

/// Starts Wine's file browser as LINE 26.7's "Open folder" starts it: `CreateProcessW` with no
/// program named, so that the bare `explorer` the command line begins with is looked for on the
/// search path, and the command line `explorer /select, PATH` (`select`) or `explorer PATH`
/// (`folder`), the path unquoted. Gives the new process's Windows id.
pub fn explore(how: &str, path: &str) -> Result<u32, String> {
    let line = match (how, path.is_empty()) {
        ("select", false) => format!("explorer /select, {path}"),
        ("folder", false) => format!("explorer {path}"),
        _ => return Err("explore takes select or folder, and a path".into()),
    };
    let mut line: Vec<u16> = line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the structures are zeroed and then filled; the command line is a writable,
    // NUL-terminated buffer that outlives the call, as CreateProcessW requires; the handles it
    // gives are closed.
    unsafe {
        let mut startup: STARTUPINFOW = std::mem::zeroed();
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        let mut info: PROCESS_INFORMATION = std::mem::zeroed();
        let started = CreateProcessW(
            null(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            0,
            null(),
            null(),
            &startup,
            &mut info,
        );
        if started == 0 {
            return Err(format!("CreateProcessW failed with {}", GetLastError()));
        }
        CloseHandle(info.hThread);
        CloseHandle(info.hProcess);
        Ok(info.dwProcessId)
    }
}

/// Whether the file at the Windows path `path` opens for reading.
pub fn opens(path: &str) -> bool {
    std::fs::File::open(path).is_ok()
}

/// The places the file dialog `dialog` lists in its "Look in" box.
pub fn places(dialog: HWND) -> Vec<String> {
    // SAFETY: the dialog and its box belong to this thread; each buffer is as long as the box
    // says the item is, and one more.
    unsafe {
        let combo = GetDlgItem(dialog, cmb2 as i32);
        if combo.is_null() {
            return Vec::new();
        }
        let count = SendMessageW(combo, CB_GETCOUNT, 0, 0).max(0) as usize;
        (0..count)
            .filter_map(|i| {
                let length = SendMessageW(combo, CB_GETLBTEXTLEN, i, 0);
                if length < 0 {
                    return None;
                }
                let mut buffer = vec![0u16; length as usize + 1];
                let got = SendMessageW(combo, CB_GETLBTEXT, i, buffer.as_mut_ptr() as isize);
                (got >= 0).then(|| String::from_utf16_lossy(&buffer[..got as usize]))
            })
            .collect()
    }
}

/// The paths of the files dropped with `drop`, which is finished.
pub fn dropped_paths(drop: HDROP) -> Vec<String> {
    // SAFETY: the drop handle comes with WM_DROPFILES; each buffer is as long as the handle says
    // the path is, and one more; the handle is finished after.
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
        let paths = (0..count)
            .map(|i| {
                let length = DragQueryFileW(drop, i, null_mut(), 0);
                let mut buffer = vec![0u16; length as usize + 1];
                let got = DragQueryFileW(drop, i, buffer.as_mut_ptr(), buffer.len() as u32);
                String::from_utf16_lossy(&buffer[..got as usize])
            })
            .collect();
        DragFinish(drop);
        paths
    }
}
