//! `stand-in-viewer.exe`: the Stand-in's viewer, the main program under another name,
//! as the installer puts it. It is a program of its own, as LINE's media plug-in is, and shows one
//! window as large as LINE's photo viewer, managed and owned by no window, as that viewer is under
//! Wine: sway and i3 would tile it beside the main window, and ya-line floats it. As it starts, it
//! writes to the viewer file whether it could load `msvcp140_2`, the library the Stand-in's App
//! profile has Wine load no copy of for this program alone, so that a test sees Wine apply to it
//! what ya-line wrote for it. It ends when its window closes.

use std::ptr::{null, null_mut};

use stand_in_common::{data_dir, viewer_file, wide};
use windows_sys::Win32::Foundation::{FreeLibrary, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, IDC_ARROW,
    LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SW_SHOW, SetProcessDPIAware,
    ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_NCCALCSIZE, WNDCLASSEXW,
    WS_EX_APPWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use crate::draw;

const CLASS: &str = "YaLineStandInViewer";
/// The size of LINE's photo viewer as X saw it at 96 DPI (LINE 26.7.0.4043, 2026-12-18).
const SIZE: (i32, i32) = (602, 762);
/// Where it opens, inside the Bench's screen.
const PLACE: (i32, i32) = (340, 20);
/// The library the Stand-in's App profile overrides for the viewer.
const LIBRARY: &str = "msvcp140_2";

/// Whether the library of this name loads in this program: `loaded`, or `missing` when Wine loads
/// no copy of it.
pub fn library(name: &str) -> &'static str {
    // SAFETY: a terminated UTF-16 name; a module that loads is freed again.
    unsafe {
        let module = LoadLibraryW(wide(&format!("{name}.dll")).as_ptr());
        if module.is_null() {
            "missing"
        } else {
            FreeLibrary(module);
            "loaded"
        }
    }
}

/// Asks the viewer's window, if one is there, to close, as its own close button would; whether
/// there was one.
pub fn close() -> bool {
    // SAFETY: a terminated UTF-16 class name; the message is posted, not sent.
    unsafe {
        let window = FindWindowW(wide(CLASS).as_ptr(), null());
        !window.is_null() && PostMessageW(window, WM_CLOSE, 0, 0) != 0
    }
}

/// Runs the viewer until its window closes.
pub fn run() -> ! {
    let _ = std::fs::create_dir_all(data_dir());
    let written = std::fs::write(viewer_file(), format!("{LIBRARY}={}", library(LIBRARY)));
    if written.is_err() {
        std::process::exit(4);
    }
    // SAFETY: every call below follows its Win32 contract; strings are terminated UTF-16 that
    // outlive the calls.
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        let name = wide(CLASS);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(viewer_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as usize as HBRUSH,
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&class);
        // A window that draws its own frame, as Qt's are: a popup with a resizing frame, which Wine
        // manages, owned by no window.
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            name.as_ptr(),
            wide("Stand-in: viewer").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            PLACE.0,
            PLACE.1,
            draw::scaled(SIZE.0),
            draw::scaled(SIZE.1),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            std::process::exit(2);
        }
        ShowWindow(window, SW_SHOW);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    std::process::exit(0)
}

unsafe extern "system" fn viewer_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window.
    unsafe {
        match message {
            // The whole window is its client area: no frame shows.
            WM_NCCALCSIZE if wparam != 0 => 0,
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}
