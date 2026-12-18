//! `stand-in-call.exe`: the Stand-in's call program (ticket 61), the main program under another
//! name, as the installer puts it. It is a program of its own, as LINE's call plug-in,
//! `LineCall.exe`, is, and shows one window as large as LineCall's call window, managed and owned by
//! no window, as that window is under Wine. It writes to the call file what becomes of its call, a
//! word a line: `open` once it has shown its window; `close` when the window is asked to close
//! (`WM_CLOSE`), as its close button or the window manager's asks, after which it hides the window
//! and, two seconds later, as a call plug-in that has told the other side that the call has ended,
//! writes `ended` and ends; and `end-session` when the end of a Windows session reaches it, after
//! which it ends at once. Started with `--stay`, it hides its window when asked to close and goes
//! on running, as a call plug-in that runs from its application's start would, until something
//! else ends it.

use std::io::Write as _;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use stand_in_common::{call_file, data_dir, wide};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, IDC_ARROW,
    KillTimer, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOW,
    SetProcessDPIAware, SetTimer, ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY,
    WM_ENDSESSION, WM_NCCALCSIZE, WM_QUERYENDSESSION, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

const CLASS: &str = "YaLineStandInCallProgram";
/// The size of LineCall's call window as X saw it in a voice call (LINE 26.7.0.4043, 2026-12-18).
const SIZE: (i32, i32) = (318, 575);
/// Where it opens, inside the Bench's screen.
const PLACE: (i32, i32) = (40, 40);
/// The timer that ends the call a moment after its window was asked to close.
const TIMER_HANG_UP: usize = 1;
/// How long telling the other side that the call has ended takes, in milliseconds: long enough that
/// an end of session that came at once would reach it first.
const HANG_UP_TIME: u32 = 2000;

/// Whether it goes on running once its window was asked to close (`--stay`).
static STAY: AtomicBool = AtomicBool::new(false);

/// Adds `word` to the call file, on a line of its own.
fn note(word: &str) {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(call_file());
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{word}");
    }
}

/// Runs the call program until its call has ended, or until something else ends it with `stay`.
pub fn run(stay: bool) -> ! {
    STAY.store(stay, Ordering::SeqCst);
    let _ = std::fs::create_dir_all(data_dir());
    // SAFETY: every call below follows its Win32 contract; strings are terminated UTF-16 that
    // outlive the calls.
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        let name = wide(CLASS);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(call_proc),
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
        // A window that draws its own frame, as Qt's are: a popup with a system menu and a resizing
        // frame, which Wine manages, owned by no window.
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            name.as_ptr(),
            wide("Stand-in: call program").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            PLACE.0,
            PLACE.1,
            SIZE.0,
            SIZE.1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            std::process::exit(2);
        }
        ShowWindow(window, SW_SHOW);
        note("open");
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    std::process::exit(0)
}

unsafe extern "system" fn call_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window of this thread.
    unsafe {
        match message {
            // The whole window is its client area: no frame shows.
            WM_NCCALCSIZE if wparam != 0 => 0,
            // Asked to close, as its close button asks: the call ends, and the other side is told
            // before the program ends.
            WM_CLOSE => {
                note("close");
                ShowWindow(window, SW_HIDE);
                if !STAY.load(Ordering::SeqCst) {
                    SetTimer(window, TIMER_HANG_UP, HANG_UP_TIME, None);
                }
                0
            }
            WM_TIMER if wparam == TIMER_HANG_UP => {
                KillTimer(window, TIMER_HANG_UP);
                note("ended");
                DestroyWindow(window);
                0
            }
            WM_QUERYENDSESSION => 1,
            WM_ENDSESSION => {
                if wparam != 0 {
                    note("end-session");
                    std::process::exit(0);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}
