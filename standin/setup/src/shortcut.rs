//! Shortcuts in the Start menu and on the desktop, made the way installers make them: a shell link
//! object saved to a `.lnk` file. Under Wine, saving a link into one of those folders asks Wine's
//! menu builder to write a matching menu entry on the Host, which is what an Environment must
//! not let happen; the Stand-in makes them so that tests can tell.
//!
//! `windows-sys` has no COM interfaces, so the two used here are declared by their vtables.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use stand_in_common::wide;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows_sys::Win32::UI::Shell::{CSIDL_DESKTOPDIRECTORY, CSIDL_PROGRAMS, SHGetFolderPathW};
use windows_sys::core::{GUID, HRESULT};

const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

type Method = unsafe extern "system" fn();

/// `IShellLinkW`'s vtable, in its declared order.
#[repr(C)]
struct ShellLinkVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: Method,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_path: Method,
    get_id_list: Method,
    set_id_list: Method,
    get_description: Method,
    set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT,
    get_working_directory: Method,
    set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT,
    get_arguments: Method,
    set_arguments: Method,
    get_hotkey: Method,
    set_hotkey: Method,
    get_show_cmd: Method,
    set_show_cmd: Method,
    get_icon_location: Method,
    set_icon_location: Method,
    set_relative_path: Method,
    resolve: Method,
    set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT,
}

/// `IPersistFile`'s vtable, in its declared order.
#[repr(C)]
struct PersistFileVtbl {
    query_interface: Method,
    add_ref: Method,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_class_id: Method,
    is_dirty: Method,
    load: Method,
    save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT,
    save_completed: Method,
    get_cur_file: Method,
}

/// A folder of the current user's shell (`CSIDL_*`).
fn folder(csidl: u32) -> Option<PathBuf> {
    let mut path = [0u16; 260];
    // SAFETY: the buffer holds MAX_PATH characters, as the function requires.
    let hr = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            csidl as i32,
            std::ptr::null_mut(),
            0,
            path.as_mut_ptr(),
        )
    };
    if hr < 0 {
        return None;
    }
    let len = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Some(PathBuf::from(String::from_utf16_lossy(&path[..len])))
}

/// Saves a shortcut to `target` named `name.lnk` in `dir`.
fn save(dir: &Path, name: &str, target: &Path, description: &str) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let file = wide(&dir.join(format!("{name}.lnk")).display().to_string());
    let target_w = wide(&target.display().to_string());
    let work_w = wide(
        &target
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    let description_w = wide(description);
    // SAFETY: COM is initialised on this thread; every pointer comes from COM and is released
    // once; the strings are terminated UTF-16 that outlive the calls.
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut link: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut link,
        ) < 0
            || link.is_null()
        {
            return false;
        }
        let vtbl = &**(link as *mut *const ShellLinkVtbl);
        let mut ok = (vtbl.set_path)(link, target_w.as_ptr()) >= 0
            && (vtbl.set_working_directory)(link, work_w.as_ptr()) >= 0
            && (vtbl.set_description)(link, description_w.as_ptr()) >= 0;
        if ok {
            let mut persist: *mut c_void = std::ptr::null_mut();
            ok = (vtbl.query_interface)(link, &IID_IPERSIST_FILE, &mut persist) >= 0
                && !persist.is_null();
            if ok {
                let pvtbl = &**(persist as *mut *const PersistFileVtbl);
                ok = (pvtbl.save)(persist, file.as_ptr(), 1) >= 0;
                (pvtbl.release)(persist);
            }
        }
        (vtbl.release)(link);
        ok
    }
}

/// The Stand-in's shortcuts: one in the Start menu's programs, one on the desktop.
pub fn create(target: &Path) -> bool {
    let description = "Stand-in, ya-line's test program";
    let menu = folder(CSIDL_PROGRAMS).map(|p| p.join("Stand-in"));
    let desktop = folder(CSIDL_DESKTOPDIRECTORY);
    match (menu, desktop) {
        (Some(menu), Some(desktop)) => {
            save(&menu, "Stand-in", target, description)
                && save(&desktop, "Stand-in", target, description)
        }
        _ => false,
    }
}
