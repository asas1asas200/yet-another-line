//! What the Stand-in's three programs share: their names, where they install, and the registry
//! entry that records the installed version, as LINE's installer records its own.

use std::path::PathBuf;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

/// The version this build installs.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The main program's file name.
pub const MAIN_EXE: &str = "stand-in.exe";
/// The launcher's file name.
pub const LAUNCHER_EXE: &str = "stand-in-launcher.exe";

/// The viewer's file name: a copy of the main program, which shows the viewer when started by this
/// name, a program of its own as LINE's media plug-in is (ticket 52).
pub const VIEWER_EXE: &str = "stand-in-viewer.exe";

/// The call program's file name: a copy of the main program, which shows a call's window when
/// started by this name, a program of its own as LINE's call plug-in is (ticket 61).
pub const CALL_EXE: &str = "stand-in-call.exe";

/// The Stand-in's registry entry, where an installer records what it installed.
pub const UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\YaLineStandIn";
/// The value that holds the installed version.
pub const VERSION_VALUE: &str = "DisplayVersion";
/// The value that holds the version to become on the next start.
pub const PENDING_VALUE: &str = "PendingVersion";

/// The Win32 class of the main window; a second start finds the first one by it.
pub const MAIN_CLASS: &str = "YaLineStandInMain";
/// The message a second start sends the first one to make it show itself.
pub const SHOW_MESSAGE: &str = "YaLineStandIn.Show";
/// The variable that fixes the control interface's port; without it the port is chosen freely.
pub const CONTROL_PORT_VAR: &str = "YA_LINE_STANDIN_CONTROL_PORT";

/// A string as Windows wants it: UTF-16 with a terminating zero.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `%LOCALAPPDATA%\YaLineStandIn`: everything the Stand-in keeps.
pub fn data_dir() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(r"AppData\Local"))
        })
        .unwrap_or_else(|| PathBuf::from(r"C:\"));
    local.join("YaLineStandIn")
}

/// The file that holds what came of the main program's helper (`helper` in the state), once it
/// came to something, for a run that reads files and not the control interface.
pub fn helper_file() -> PathBuf {
    data_dir().join("helper")
}

/// The file in which the viewer writes, as it starts, whether it could load the library the
/// Stand-in's App profile has Wine load no copy of for it (`viewer` in the main program's state).
pub fn viewer_file() -> PathBuf {
    data_dir().join("viewer")
}

/// The file in which the call program writes what becomes of its call, a word a line
/// (`call_program` in the main program's state).
pub fn call_file() -> PathBuf {
    data_dir().join("call")
}

/// Where the programs are installed.
pub fn install_dir() -> PathBuf {
    data_dir().join("bin")
}

/// The file in which the main program writes its control interface's port.
pub fn control_port_file() -> PathBuf {
    data_dir().join("control.port")
}

/// The file that holds how many seconds a Stand-in started again waits before it asks the one
/// that runs to show its window (`second-start-delay`).
pub fn second_start_delay_file() -> PathBuf {
    data_dir().join("second-start.delay")
}

/// The file that, while it exists, has the Stand-in open a first window and close it before it
/// makes its main window, as an application that shows a login window first does
/// (`login-first`).
pub fn login_first_file() -> PathBuf {
    data_dir().join("login-first")
}

/// The file that, while it exists, has the Stand-in make its main window without a frame, as
/// LINE's main window is (`frameless`).
pub fn frameless_file() -> PathBuf {
    data_dir().join("frameless")
}

/// An open key under `HKEY_CURRENT_USER`, closed when dropped.
#[derive(Debug)]
pub struct Key(HKEY);

impl Key {
    /// Opens the key for reading.
    pub fn open(path: &str) -> Option<Self> {
        let mut key: HKEY = std::ptr::null_mut();
        let path = wide(path);
        // SAFETY: the path is a terminated UTF-16 string and `key` receives the handle.
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    /// Opens an existing key for reading and writing.
    pub fn open_writable(path: &str) -> Option<Self> {
        let mut key: HKEY = std::ptr::null_mut();
        let path = wide(path);
        // SAFETY: as above.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                KEY_READ | KEY_WRITE,
                &mut key,
            )
        };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    /// Opens the key for writing, creating it when it is missing.
    pub fn create(path: &str) -> Option<Self> {
        let mut key: HKEY = std::ptr::null_mut();
        let path = wide(path);
        // SAFETY: as above; the class, security attributes and disposition are optional.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    /// A text value.
    pub fn string(&self, name: &str) -> Option<String> {
        let name = wide(name);
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let mut kind = 0u32;
        // SAFETY: the buffer's size in bytes is passed with it.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS || kind != REG_SZ {
            return None;
        }
        let len = (size as usize / 2).min(buf.len());
        let text = String::from_utf16_lossy(&buf[..len]);
        Some(text.trim_end_matches('\0').to_owned())
    }

    /// Sets a text value.
    pub fn set_string(&self, name: &str, value: &str) -> bool {
        let name = wide(name);
        let value = wide(value);
        // SAFETY: the data is the terminated string, its size given in bytes.
        let status = unsafe {
            RegSetValueExW(
                self.0,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        status == ERROR_SUCCESS
    }

    /// Sets a number value.
    pub fn set_dword(&self, name: &str, value: u32) -> bool {
        let name = wide(name);
        // SAFETY: the data is four bytes.
        let status = unsafe {
            RegSetValueExW(
                self.0,
                name.as_ptr(),
                0,
                REG_DWORD,
                (&raw const value).cast(),
                4,
            )
        };
        status == ERROR_SUCCESS
    }

    /// Removes a value; a missing one is not an error.
    pub fn delete(&self, name: &str) {
        let name = wide(name);
        // SAFETY: the name is a terminated UTF-16 string.
        unsafe { RegDeleteValueW(self.0, name.as_ptr()) };
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this value and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

/// The version installed now, after a pending one took effect.
pub fn installed_version() -> Option<String> {
    Key::open(UNINSTALL_KEY)?.string(VERSION_VALUE)
}

/// Makes a pending version the installed one, as an update applied at start does. Returns the
/// version in effect.
pub fn apply_pending_version() -> String {
    // Opened, not created: a Stand-in started without its installer leaves no key behind.
    if let Some(key) = Key::open_writable(UNINSTALL_KEY)
        && let Some(pending) = key.string(PENDING_VALUE)
    {
        key.set_string(VERSION_VALUE, &pending);
        key.delete(PENDING_VALUE);
    }
    installed_version().unwrap_or_else(|| VERSION.to_owned())
}

/// Schedules `version` for the next start.
pub fn set_pending_version(version: &str) -> bool {
    Key::create(UNINSTALL_KEY).is_some_and(|k| k.set_string(PENDING_VALUE, version))
}
