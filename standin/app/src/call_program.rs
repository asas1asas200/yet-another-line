//! `stand-in-call.exe`: the Stand-in's call program, the main program under another
//! name, as the installer puts it. It is a program of its own, as LINE's call plug-in,
//! `LineCall.exe`, is, and shows one window as large as LineCall's call window, managed and owned
//! by no window, as that window is under Wine. Asked to close it (`WM_CLOSE`), as its close button
//! or the window manager's asks, it does what LineCall does: it asks first, in a confirmation that
//! belongs to the call window, whose default button, OK, ends the call. Confirmed, it hides the
//! call window, and the call has ended a second later, the time a hang-up takes to leave for the
//! other side; the program runs on, as LineCall runs from LINE's start to its end. Started with
//! `--stay`, it asks nothing and the call goes on, as a program that does not take a close request
//! for an end of the call.
//!
//! It writes to the call file what becomes of its call, a word a line, each with the time it
//! happened, in milliseconds since 1970: `open` once it has shown the window; `close` when the
//! window is asked to close; `confirmed` or `cancelled` with the confirmation's answer; `ended` as
//! the call has ended; and `end-session` when the end of a Windows session reaches it, after which
//! it ends at once.

use std::io::Write as _;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use stand_in_common::{call_file, data_dir, wide};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, IDC_ARROW, IDOK, KillTimer,
    LoadCursorW, MB_DEFBUTTON1, MB_ICONQUESTION, MB_OKCANCEL, MSG, MessageBoxW, PostQuitMessage,
    RegisterClassExW, SW_HIDE, SW_SHOW, SetProcessDPIAware, SetTimer, ShowWindow, TranslateMessage,
    WM_CLOSE, WM_DESTROY, WM_ENDSESSION, WM_NCCALCSIZE, WM_QUERYENDSESSION, WM_TIMER, WNDCLASSEXW,
    WS_EX_APPWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use crate::draw;

const CLASS: &str = "YaLineStandInCallProgram";
/// The size of LineCall's call window as X saw it in a voice call at 96 DPI (LINE 26.7.0.4043,
/// 2026-12-18).
const SIZE: (i32, i32) = (318, 575);
/// Where it opens, inside the Bench's screen.
const PLACE: (i32, i32) = (40, 40);
/// The timer that ends the call a moment after it was confirmed.
const TIMER_HANG_UP: usize = 1;
/// How long the call takes to end once confirmed, its window gone, in milliseconds: the time a
/// hang-up takes to leave, within the moment a stop gives it.
const HANG_UP_TIME: u32 = 1000;

/// Whether the call goes on when its window is asked to close (`--stay`).
static STAY: AtomicBool = AtomicBool::new(false);

/// Adds `word` to the call file, with the time now, on a line of its own.
fn note(word: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(call_file());
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{word} {now}");
    }
}

/// Runs the call program until the end of the Windows session, or until something else ends it.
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
        note("open");
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    std::process::exit(0)
}

/// Asks whether to end the call, as LineCall does: a message box that belongs to the call window,
/// its default button OK. Confirmed, the call window goes, and the call ends a moment later.
///
/// # Safety
///
/// `window` is the call window, of this thread.
unsafe fn confirm_end(window: HWND) {
    // SAFETY: the strings are terminated UTF-16 that outlive the call; the window is this
    // thread's, as the caller promises.
    unsafe {
        let answer = MessageBoxW(
            window,
            wide("End this call?").as_ptr(),
            wide("Stand-in: call program").as_ptr(),
            MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON1,
        );
        if answer == IDOK {
            note("confirmed");
            ShowWindow(window, SW_HIDE);
            SetTimer(window, TIMER_HANG_UP, HANG_UP_TIME, None);
        } else {
            note("cancelled");
        }
    }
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
            // Asked to close, as its close button asks: the call ends once that is confirmed.
            WM_CLOSE => {
                note("close");
                if !STAY.load(Ordering::SeqCst) {
                    confirm_end(window);
                }
                0
            }
            WM_TIMER if wparam == TIMER_HANG_UP => {
                KillTimer(window, TIMER_HANG_UP);
                note("ended");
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
