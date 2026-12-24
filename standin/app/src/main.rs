//! `stand-in.exe`: the Stand-in's main program. It shows a desktop what LINE shows it (a main
//! window, a second window, Popups, Shadow windows, a tray icon with two states and a menu) and
//! lets a test drive all of it through a control interface (`control.rs`, listed in
//! `docs/stand-in.md`). Everything runs on one window thread; the control interface's threads hand
//! their commands to it.

#![windows_subsystem = "windows"]

mod call_program;
mod capture;
mod control;
mod draw;
mod folders;
mod fonts;
mod helper;
mod item_dialog;
mod viewer;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use std::time::Duration;

use stand_in_common::{
    CALL_EXE, MAIN_CLASS, SHOW_MESSAGE, VIEWER_EXE, apply_pending_version, call_file,
    frameless_file, install_dir, login_first_file, second_start_delay_file, set_pending_version,
    viewer_file, wide,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, RECT, WPARAM,
};
use windows_sys::Win32::Globalization::{
    GetACP, GetUserDefaultLocaleName, GetUserDefaultUILanguage,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_WINDOW, DEFAULT_GUI_FONT, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DrawTextW,
    EndPaint, FillRect, FrameRect, GetMonitorInfoW, GetStockObject, GetSysColor, GetSysColorBrush,
    HBRUSH, HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT, SetBkColor,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{cmb13, edt1};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetActiveWindow, IsWindowEnabled, SetFocus, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BN_CLICKED, BS_PUSHBUTTON, CREATESTRUCTW, CW_USEDEFAULT, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL,
    EndMenu, EnumThreadWindows, FLASHW_ALL, FLASHW_TIMERNOFG, FLASHWINFO, FindWindowW,
    FlashWindowEx, GW_OWNER, GWL_STYLE, GetClassNameW, GetClientRect, GetCursorPos, GetDlgItem,
    GetMessageW, GetPropW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, HICON, HMENU, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDCANCEL, IDOK, IsIconic,
    IsWindowVisible, IsZoomed, KillTimer, LoadCursorW, MA_NOACTIVATE, MF_SEPARATOR, MF_STRING,
    MINMAXINFO, MSG, MoveWindow, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SPI_GETWORKAREA, SPI_SETWORKAREA, SW_HIDE,
    SW_MAXIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetCursor, SetDlgItemTextW, SetForegroundWindow, SetProcessDPIAware, SetTimer, SetWindowLongW,
    SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WA_INACTIVE, WM_ACTIVATE, WM_ACTIVATEAPP,
    WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_CREATE, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_ENDSESSION, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCLBUTTONDOWN,
    WM_NCRBUTTONDOWN, WM_NULL, WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETFONT, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WM_WINDOWPOSCHANGED,
    WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPSIBLINGS, WS_DISABLED, WS_EX_CLIENTEDGE,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MAXIMIZEBOX,
    WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_THICKFRAME,
    WS_VISIBLE,
};

use crate::control::{Request, WM_CONTROL, quote};
use crate::draw::Side;

/// The Win32 classes of the other windows.
const SECOND_CLASS: &str = "YaLineStandInSecond";
const CALL_CLASS: &str = "YaLineStandInCall";
const POPUP_CLASS: &str = "YaLineStandInPopup";
const SHADOW_CLASS: &str = "YaLineStandInShadow";
const STRIP_CLASS: &str = "YaLineStandInStrip";
const MORE_CLASS: &str = "YaLineStandInMore";
const LIST_CLASS: &str = "YaLineStandInList";
/// Held while a Stand-in runs, so a second start can tell.
const RUNNING_MUTEX: &str = r"Local\YaLineStandIn.Running";

/// The address the link opens through the shell.
const LINK_URL: &str = "https://example.com/ya-line-stand-in";

/// The size the main window opens at. As every size here, in pixels at 96 DPI ([`draw::scaled`]).
const MAIN_SIZE: (i32, i32) = (480, 300);
/// The size the second window opens at.
const SECOND_SIZE: (i32, i32) = (360, 240);
/// How wide a Shadow window is.
const SHADOW_THICKNESS: i32 = 12;
/// A Popup's size and its distance from the work area's edges.
const POPUP_SIZE: (i32, i32) = (320, 84);
const POPUP_MARGIN: i32 = 12;

/// The tray icon's messages arrive as this.
const WM_TRAY: u32 = WM_APP + 1;
/// Opens the tray menu or the file dialog after a control command was answered.
const WM_OPEN_MENU: u32 = WM_APP + 3;
const WM_OPEN_FILE_DIALOG: u32 = WM_APP + 4;
/// Opens the item dialog a test asked for, after its command was answered.
const WM_ITEM_DIALOG: u32 = WM_APP + 5;
/// Retries adding the tray icon while the shell's tray is not there yet.
const TIMER_TRAY: usize = 1;
/// The main window's timer that watches for what an answer waits for: a menu or a dialog that
/// opened, a dialog that refused a path.
const TIMER_WATCH: usize = 2;
/// Closes a Popup that was raised for a limited time.
const TIMER_POPUP: usize = 1;

/// Child controls of the main window.
const ID_LABEL: usize = 100;
const ID_EDIT: usize = 101;
const ID_LINK: usize = 102;
const ID_OPEN: usize = 103;
const ID_CHOSEN: usize = 104;
const ID_MORE: usize = 105;
/// `SS_NOTIFY`: a static control that reports clicks.
const SS_NOTIFY: u32 = 0x100;
/// The tray menu's items.
const MENU_ITEMS: [(u32, &str, &str); 3] = [
    (1, "show", "Show"),
    (2, "second", "Open a second window"),
    (3, "exit", "Exit"),
];

/// What the window thread knows. Borrowed only briefly and never across a call that can send a
/// message back to a window procedure.
struct State {
    instance: HINSTANCE,
    mutex: HANDLE,
    version: String,
    main: HWND,
    /// The main window's style and place from before it turned full screen, while it is.
    before_full_screen: Option<(i32, RECT)>,
    edit: HWND,
    link: HWND,
    chosen_label: HWND,
    second: HWND,
    /// The call window, while it is open.
    call: HWND,
    /// The Popups, each with its slot: its place counted up from the bottom right.
    popups: Vec<(HWND, i32)>,
    popup_serial: u32,
    shadows: HashMap<usize, [HWND; 4]>,
    /// The strip, while it is open.
    strip: HWND,
    /// The More menu, while it is open.
    more_menu: HWND,
    /// The list, hidden or not, once it opened.
    list: HWND,
    icons: [HICON; 3],
    look: draw::Look,
    tray_added: bool,
    tray_clicks: u32,
    tray_double_clicks: u32,
    /// The presses of the right button that reached the main window.
    right_clicks: u32,
    /// The turns of the wheel that reached the main window.
    wheel_turns: u32,
    /// The times the main window heard that the desktop's work area changed.
    work_area_changes: u32,
    /// Whether only a double click on its tray icon shows it, as LINE's does
    /// (`YA_LINE_STANDIN_TRAY=double-click`); a single click then does nothing.
    tray_double_click_only: bool,
    links: u32,
    /// Whether it refuses the end of a Windows session, as a program with unsaved work does.
    refuse_end_session: bool,
    menu_open: bool,
    menu_choice: Option<u32>,
    menu_last: String,
    file_dialog_open: bool,
    chosen: String,
    show_message: u32,
    taskbar_created: u32,
    /// Answers that wait for something to happen.
    menu_shown_waiter: Option<Sender<String>>,
    menu_done_waiter: Option<Sender<String>>,
    dialog_shown_waiter: Option<Sender<String>>,
    dialog_action: Option<DialogAction>,
    /// The paths of the files dropped onto the main window, since a test last asked.
    dropped: Vec<String>,
    /// How long the process goes on once its windows and its tray icon have gone.
    lasts: Duration,
}

/// What a test asked the open file dialog to do, answered once it is done.
struct DialogAction {
    /// A path to choose, or `None` to cancel.
    choose: Option<String>,
    /// Whether the dialog has been told.
    posted: bool,
    reply: Sender<String>,
}

impl State {
    fn new() -> Self {
        Self {
            instance: null_mut(),
            mutex: null_mut(),
            version: String::new(),
            main: null_mut(),
            before_full_screen: None,
            edit: null_mut(),
            link: null_mut(),
            chosen_label: null_mut(),
            second: null_mut(),
            call: null_mut(),
            popups: Vec::new(),
            popup_serial: 0,
            shadows: HashMap::new(),
            strip: null_mut(),
            more_menu: null_mut(),
            list: null_mut(),
            icons: [null_mut(); 3],
            look: draw::Look::Idle,
            tray_added: false,
            tray_clicks: 0,
            tray_double_clicks: 0,
            right_clicks: 0,
            wheel_turns: 0,
            work_area_changes: 0,
            tray_double_click_only: std::env::var("YA_LINE_STANDIN_TRAY").as_deref()
                == Ok("double-click"),
            links: 0,
            refuse_end_session: false,
            menu_open: false,
            menu_choice: None,
            menu_last: String::new(),
            file_dialog_open: false,
            chosen: String::new(),
            show_message: 0,
            taskbar_created: 0,
            menu_shown_waiter: None,
            menu_done_waiter: None,
            dialog_shown_waiter: None,
            dialog_action: None,
            dropped: Vec::new(),
            lasts: Duration::ZERO,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|state| f(&mut state.borrow_mut()))
}

fn main() {
    // Started by the viewer's name, it is the viewer; by the call program's, the call
    // program.
    let me = std::env::current_exe().ok();
    let started_as = |exe: &str| {
        me.as_ref()
            .and_then(|path| path.file_name())
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(exe))
    };
    if started_as(VIEWER_EXE) {
        viewer::run();
    }
    if started_as(CALL_EXE) {
        call_program::run(std::env::args().skip(1).any(|a| a == "--stay"));
    }
    // `--fonts FILE`: what the Stand-in sees of the fonts, written to FILE, and no window.
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--fonts") {
        let written = args
            .next()
            .is_some_and(|file| std::fs::write(file, fonts::report()).is_ok());
        std::process::exit(if written { 0 } else { 1 });
    }
    // SAFETY: every call below follows its Win32 contract; strings are terminated UTF-16 that
    // outlive the calls.
    unsafe {
        let show_message = RegisterWindowMessageW(wide(SHOW_MESSAGE).as_ptr());
        let mutex = single_instance(show_message);
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        with(|s| {
            s.instance = instance;
            s.mutex = mutex;
            s.version = apply_pending_version();
            s.show_message = show_message;
            s.taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            s.icons = draw::Look::ALL.map(draw::tray_icon);
        });
        helper::start();
        for (class, procedure) in [
            (MAIN_CLASS, main_proc as WindowProc),
            (SECOND_CLASS, second_proc),
            (CALL_CLASS, call_proc),
            (POPUP_CLASS, popup_proc),
            (SHADOW_CLASS, shadow_proc),
            // The strip takes no activation either.
            (STRIP_CLASS, shadow_proc),
            (MORE_CLASS, more_proc),
            (LIST_CLASS, list_proc),
            // LINE's capture overlay.
            (capture::CLASS, capture::procedure),
        ] {
            register_class(instance, class, procedure);
        }
        // As an application that shows a login window first may, when a test asks (`login-first`):
        // the thread's first top-level window, opened and closed before the main window is made.
        if login_first_file().exists() {
            open_and_close_a_first_window(instance);
        }
        // Without a frame when a test asks (`frameless`), as LINE's main window is: a popup with a
        // system menu, the buttons to minimize and maximize it and a sizing frame it draws no part
        // of, which Wine has the window manager manage as resizable and gives no decorations.
        let style = if frameless_file().exists() {
            WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX
        } else {
            WS_OVERLAPPEDWINDOW
        };
        let main = CreateWindowExW(
            0,
            wide(MAIN_CLASS).as_ptr(),
            wide("Stand-in").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            draw::scaled(MAIN_SIZE.0),
            draw::scaled(MAIN_SIZE.1),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if main.is_null() {
            std::process::exit(2);
        }
        with(|s| s.main = main);
        // Files dropped onto it from the Host's file manager, as Wine hands them on.
        windows_sys::Win32::UI::Shell::DragAcceptFiles(main, 1);
        if control::start(main).is_err() {
            std::process::exit(3);
        }
        ensure_shadows(main);
        add_tray();
        // Started hidden, as on login, it shows only its tray icon.
        if std::env::var("YA_LINE_STANDIN_START_HIDDEN").as_deref() != Ok("1") {
            ShowWindow(main, SW_SHOW);
            SetForegroundWindow(main);
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            // While the More menu is open, it takes the next press on any of the Stand-in's
            // windows, and Escape: either closes it and does nothing else, as a menu does.
            if closes_more_menu(&message) && close_more_menu() {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    // The answer to `exit` is still on its way.
    control::drain(Duration::from_secs(2));
    std::thread::sleep(with(|s| s.lasts));
}

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Opens a top-level window of the second window's class, shows it for half a second while the
/// thread's messages go on, and closes it.
fn open_and_close_a_first_window(instance: HINSTANCE) {
    // SAFETY: the class name outlives the call; the window belongs to this thread, and messages
    // are dispatched to its own procedure.
    unsafe {
        let first = CreateWindowExW(
            0,
            wide(SECOND_CLASS).as_ptr(),
            wide("Login").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            draw::scaled(320),
            draw::scaled(200),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if first.is_null() {
            return;
        }
        ShowWindow(first, SW_SHOW);
        let until = std::time::Instant::now() + Duration::from_millis(500);
        let mut message: MSG = std::mem::zeroed();
        while std::time::Instant::now() < until {
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        DestroyWindow(first);
    }
}

/// Makes this process the one Stand-in, and returns the mutex that says so. A Stand-in that runs
/// already is asked to show its window instead, as LINE does, and this process ends. One that is
/// still starting is waited for; one that is ending lets go of the mutex when its window goes, and
/// this process takes its place.
fn single_instance(show_message: u32) -> HANDLE {
    let name = wide(RUNNING_MUTEX);
    let class = wide(MAIN_CLASS);
    for _ in 0..100 {
        // SAFETY: the strings are terminated UTF-16; the handle is closed when not kept.
        unsafe {
            let mutex = CreateMutexW(null(), 0, name.as_ptr());
            if mutex.is_null() {
                std::process::exit(4);
            }
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return mutex;
            }
            CloseHandle(mutex);
            let window = FindWindowW(class.as_ptr(), null());
            if !window.is_null() {
                // As a program that is slow to start may, when a test asks (`second-start-delay`).
                let delay = std::fs::read_to_string(second_start_delay_file())
                    .ok()
                    .and_then(|text| text.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                std::thread::sleep(Duration::from_secs(delay));
                // Posting to a window of another process is allowed.
                let shown = PostMessageW(window, show_message, 0, 0) != 0;
                std::process::exit(if shown { 0 } else { 1 });
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::process::exit(1);
}

fn register_class(instance: HINSTANCE, name: &str, procedure: WindowProc) {
    let name = wide(name);
    // SAFETY: the class structure is complete and its strings outlive the call.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: with(|s| s.icons[0]),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as usize as HBRUSH,
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: with(|s| s.icons[0]),
        };
        RegisterClassExW(&class);
    }
}

fn low_word(value: usize) -> usize {
    value & 0xffff
}

fn high_word(value: usize) -> usize {
    (value >> 16) & 0xffff
}

/// A window's text.
fn text_of(window: HWND) -> String {
    // SAFETY: the buffer holds the length the window reports plus the terminating zero.
    unsafe {
        let len = GetWindowTextLengthW(window).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let copied = GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
    }
}

fn set_text(window: HWND, text: &str) {
    // SAFETY: the text is a terminated UTF-16 string.
    unsafe { SetWindowTextW(window, wide(text).as_ptr()) };
}

fn is_visible(window: HWND) -> bool {
    // SAFETY: any handle may be asked; a stale one answers false.
    !window.is_null() && unsafe { IsWindowVisible(window) } != 0
}

fn is_minimized(window: HWND) -> bool {
    // SAFETY: any handle may be asked; a stale one answers false.
    !window.is_null() && unsafe { IsIconic(window) } != 0
}

/// Grabs a part of the screen as Qt's `QScreen::grabWindow(0)` does, LINE's capture tool among its
/// users: through the screen's DC (`GetDC(NULL)`, `BitBlt` with `CAPTUREBLT`). Says whether the copy
/// succeeded, how many of its pixels are not black, and its most common colour, as `#rrggbb`.
fn grab_screen(x: i32, y: i32, width: i32, height: i32) -> Result<Answer, String> {
    let copied = capture::copy_screen(x, y, width, height)?;
    Ok(Answer::new()
        .flag("copied", copied.copied)
        .number("lines", copied.lines)
        .number("nonblack", copied.nonblack)
        .text("common", &format!("#{:06x}", copied.common)))
}

fn is_maximized(window: HWND) -> bool {
    // SAFETY: any handle may be asked; a stale one answers false.
    !window.is_null() && unsafe { IsZoomed(window) } != 0
}

// The main window.

/// Whether `window` has a caption.
fn has_caption(window: HWND) -> bool {
    // SAFETY: reads a window's style; a window that is gone reads as none.
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
    style & WS_CAPTION == WS_CAPTION
}

unsafe extern "system" fn main_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window; every call below follows its contract.
    unsafe {
        match message {
            // Without a caption, the whole window is its client area (`frameless`): no frame
            // shows, as LINE draws its own.
            WM_NCCALCSIZE if wparam != 0 && !has_caption(window) => 0,
            // Maximized without a caption, it covers its monitor's work area, as LINE's main window
            // does, not the whole monitor, as Windows gives a popup: Wine puts a window that covers
            // its monitor in full screen.
            WM_GETMINMAXINFO if !has_caption(window) => {
                let info = &mut *(lparam as *mut MINMAXINFO);
                let mut monitor: MONITORINFO = std::mem::zeroed();
                monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(
                    MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                    &mut monitor,
                ) != 0
                {
                    let (work, whole) = (monitor.rcWork, monitor.rcMonitor);
                    info.ptMaxPosition = POINT {
                        x: work.left - whole.left,
                        y: work.top - whole.top,
                    };
                    info.ptMaxSize = POINT {
                        x: work.right - work.left,
                        y: work.bottom - work.top,
                    };
                }
                0
            }
            WM_CREATE => {
                let create = &*(lparam as *const CREATESTRUCTW);
                create_controls(window, create.hInstance);
                0
            }
            WM_SIZE => {
                layout(window);
                0
            }
            WM_COMMAND => {
                let (id, code) = (low_word(wparam), high_word(wparam) as u32);
                if id == ID_LINK && code == windows_sys::Win32::UI::WindowsAndMessaging::STN_CLICKED
                {
                    let _ = open_link(LINK_URL);
                } else if id == ID_OPEN && code == BN_CLICKED {
                    open_file_dialog(window);
                } else if id == ID_MORE && code == BN_CLICKED {
                    open_more_menu();
                }
                0
            }
            WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                if lparam as HWND == with(|s| s.link) {
                    SetTextColor(dc, 0x00c0_6515);
                }
                SetBkMode(dc, TRANSPARENT as i32);
                SetBkColor(dc, GetSysColor(COLOR_WINDOW));
                GetSysColorBrush(COLOR_WINDOW) as LRESULT
            }
            WM_SETCURSOR if wparam as HWND == with(|s| s.link) => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                1
            }
            WM_CLOSE => {
                // Closing hides the Stand-in to its tray icon, as LINE does.
                ShowWindow(window, SW_HIDE);
                0
            }
            // Counted, for a test to tell whether the right button and the wheel reach the window
            // at its edge, where the Resize zones lie.
            WM_RBUTTONDOWN => {
                with(|s| s.right_clicks += 1);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_MOUSEWHEEL => {
                with(|s| s.wheel_turns += 1);
                0
            }
            // Counted, for a test to tell whether the window hears that the work area changed, as
            // Windows' shell says when its taskbar takes another part of the screen and as Qt
            // reads each screen's available geometry again on.
            WM_SETTINGCHANGE if wparam == SPI_SETWORKAREA as usize => {
                with(|s| s.work_area_changes += 1);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_WINDOWPOSCHANGED => {
                let result = DefWindowProcW(window, message, wparam, lparam);
                update_shadows(window);
                result
            }
            windows_sys::Win32::UI::WindowsAndMessaging::WM_DROPFILES => {
                let paths = folders::dropped_paths(wparam as windows_sys::Win32::UI::Shell::HDROP);
                with(|s| s.dropped.extend(paths));
                0
            }
            // Another program took the activation: the More menu closes, as a menu does.
            WM_ACTIVATEAPP if wparam == 0 => {
                close_more_menu();
                0
            }
            WM_DESTROY => {
                remove_tray();
                // A start from now on becomes the Stand-in instead of waiting for this one.
                let mutex = with(|s| std::mem::replace(&mut s.mutex, null_mut()));
                if !mutex.is_null() {
                    CloseHandle(mutex);
                }
                PostQuitMessage(0);
                0
            }
            WM_TRAY => {
                let double_click_only = with(|s| s.tray_double_click_only);
                match low_word(lparam as usize) as u32 {
                    WM_LBUTTONUP => {
                        // Counted here only: a click that reached the icon through the tray.
                        with(|s| s.tray_clicks += 1);
                        if !double_click_only {
                            show_main();
                        }
                    }
                    WM_LBUTTONDBLCLK => {
                        with(|s| s.tray_double_clicks += 1);
                        if double_click_only {
                            show_main();
                        }
                    }
                    WM_RBUTTONUP | WM_CONTEXTMENU => open_menu(window),
                    _ => {}
                }
                0
            }
            WM_CONTROL => {
                while let Some(request) = control::next() {
                    handle(window, request);
                }
                0
            }
            WM_OPEN_MENU => {
                open_menu(window);
                0
            }
            WM_OPEN_FILE_DIALOG => {
                open_file_dialog(window);
                0
            }
            WM_ITEM_DIALOG => {
                item_dialog::run(window);
                0
            }
            WM_TIMER if wparam == TIMER_TRAY => {
                add_tray();
                0
            }
            WM_TIMER if wparam == TIMER_WATCH => {
                watch();
                0
            }
            WM_QUERYENDSESSION => isize::from(!with(|s| s.refuse_end_session)),
            WM_ENDSESSION => {
                if wparam != 0 && !with(|s| s.refuse_end_session) {
                    remove_tray();
                    std::process::exit(0);
                }
                0
            }
            _ if message != 0 && message == with(|s| s.show_message) => {
                show_main();
                0
            }
            _ if message != 0 && message == with(|s| s.taskbar_created) => {
                // The shell's tray came back: the icon has to be added again.
                with(|s| s.tray_added = false);
                add_tray();
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

fn create_controls(window: HWND, instance: HINSTANCE) {
    let version = with(|s| s.version.clone());
    let child = |ex_style: u32, class: &str, text: &str, style: u32, id: usize| -> HWND {
        // SAFETY: the strings outlive the call; the id is passed in the menu slot as Win32
        // expects for child windows.
        unsafe {
            let made = CreateWindowExW(
                ex_style,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                window,
                id as HMENU,
                instance,
                null(),
            );
            SendMessageW(
                made,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as WPARAM,
                1,
            );
            made
        }
    };
    child(0, "STATIC", &format!("Stand-in {version}"), 0, ID_LABEL);
    let edit = child(
        WS_EX_CLIENTEDGE,
        "EDIT",
        "",
        WS_TABSTOP | ES_AUTOHSCROLL as u32,
        ID_EDIT,
    );
    let link = child(0, "STATIC", LINK_URL, SS_NOTIFY, ID_LINK);
    child(
        0,
        "BUTTON",
        "Open a file\u{2026}",
        WS_TABSTOP | BS_PUSHBUTTON as u32,
        ID_OPEN,
    );
    child(
        0,
        "BUTTON",
        "More",
        WS_TABSTOP | BS_PUSHBUTTON as u32,
        ID_MORE,
    );
    let chosen_label = child(0, "STATIC", "", 0, ID_CHOSEN);
    with(|s| {
        s.edit = edit;
        s.link = link;
        s.chosen_label = chosen_label;
    });
}

fn layout(window: HWND) {
    // SAFETY: the rectangle is written by GetClientRect; the children belong to this window.
    unsafe {
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(window, &mut client);
        let width = (client.right - 32).max(40);
        for (id, x, y, w, h) in [
            (ID_LABEL, 16, 16, width, 20),
            (ID_EDIT, 16, 44, width, 26),
            (ID_LINK, 16, 82, width, 20),
            (ID_OPEN, 16, 112, 150, 28),
            (ID_MORE, 178, 112, 80, 28),
            (ID_CHOSEN, 16, 152, width, 20),
        ] {
            let child = GetDlgItem(window, id as i32);
            MoveWindow(child, x, y, w, h, 1);
        }
    }
}

fn show_main() {
    let (main, edit) = with(|s| (s.main, s.edit));
    // SAFETY: both windows belong to this thread.
    unsafe {
        ShowWindow(
            main,
            if IsIconic(main) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(main);
        SetFocus(edit);
    }
}

fn open_link(url: &str) -> Result<u32, String> {
    let main = with(|s| s.main);
    // SAFETY: the strings outlive the call; ShellExecuteW returns a number, not a real handle.
    let result = unsafe {
        ShellExecuteW(
            main,
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        return Err(format!("the shell could not open the link (code {result})"));
    }
    Ok(with(|s| {
        s.links += 1;
        s.links
    }))
}

// The file dialog.

fn open_file_dialog(owner: HWND) {
    if with(|s| std::mem::replace(&mut s.file_dialog_open, true)) {
        return;
    }
    let mut buffer = vec![0u16; 1024];
    let filter: Vec<u16> = "All files\0*.*\0\0".encode_utf16().collect();
    // SAFETY: the structure is zeroed and then filled; the buffers outlive the modal call.
    let chosen = unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = owner;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = buffer.as_mut_ptr();
        dialog.nMaxFile = buffer.len() as u32;
        dialog.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        (GetOpenFileNameW(&mut dialog) != 0).then(|| {
            let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
            String::from_utf16_lossy(&buffer[..end])
        })
    };
    let (label, action, shown_waiter) = with(|s| {
        s.file_dialog_open = false;
        if let Some(path) = &chosen {
            s.chosen = path.clone();
        }
        (
            s.chosen_label,
            s.dialog_action.take(),
            s.dialog_shown_waiter.take(),
        )
    });
    if let Some(path) = &chosen {
        set_text(label, path);
    }
    if let Some(waiter) = shown_waiter {
        let _ = waiter.send(control::error("the file dialog closed before it was seen"));
    }
    if let Some(action) = action {
        let answer = match (&action.choose, &chosen) {
            (None, _) => Answer::new().end(),
            (Some(_), Some(path)) => Answer::new().text("chosen", path).end(),
            (Some(_), None) => control::error("the file dialog closed without a choice"),
        };
        let _ = action.reply.send(answer);
    }
}

/// The visible window of class `class` on this thread that `owner` owns, if one is.
fn owned_window(class: &str, owner: HWND) -> Option<HWND> {
    struct Search {
        class: Vec<u16>,
        owner: HWND,
        found: HWND,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` points to the Search below for the duration of the enumeration.
        unsafe {
            let search = &mut *(data as *mut Search);
            let mut name = [0u16; 16];
            let len = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32).max(0);
            if name[..len as usize] == search.class[..]
                && (search.owner.is_null() || GetWindow(window, GW_OWNER) == search.owner)
                && IsWindowVisible(window) != 0
            {
                search.found = window;
                return 0;
            }
            1
        }
    }
    let mut search = Search {
        class: class.encode_utf16().collect(),
        owner,
        found: null_mut(),
    };
    // SAFETY: the callback only reads windows and writes into `search`, which outlives the call.
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(visit),
            &mut search as *mut Search as LPARAM,
        )
    };
    (!search.found.is_null()).then_some(search.found)
}

/// The open file dialog, while it shows: a visible dialog window owned by the main window.
fn file_dialog() -> Option<HWND> {
    owned_window("#32770", with(|s| s.main))
}

/// A message box the file dialog shows, such as its refusal of a path that does not exist.
fn message_box_of(dialog: HWND) -> Option<HWND> {
    owned_window("#32770", dialog)
}

/// Carries out what a test asked the file dialog to do, one step at a time: a message box the
/// dialog shows is closed first, and only then is the dialog told; a box that comes up after the
/// dialog was told to choose is its refusal, reported to the test. Pressing a dialog's button
/// while its message box runs leaves the program stuck in Wine, so that never happens.
fn dialog_step() {
    let Some(dialog) = file_dialog() else {
        // Not open, or closing: when the dialog returns, the answer goes out.
        return;
    };
    if let Some(message_box) = message_box_of(dialog) {
        // SAFETY: the message box belongs to this thread.
        unsafe { PostMessageW(message_box, WM_COMMAND, IDOK as WPARAM, 0) };
        let refused = with(|s| s.dialog_action.take_if(|a| a.posted && a.choose.is_some()));
        if let Some(action) = refused {
            let _ = action
                .reply
                .send(control::error("the file dialog refused the path"));
        }
        return;
    }
    let Some(choose) = with(|s| {
        s.dialog_action.as_mut().filter(|a| !a.posted).map(|a| {
            a.posted = true;
            a.choose.clone()
        })
    }) else {
        return;
    };
    // SAFETY: the dialog belongs to this thread; the path outlives the calls.
    unsafe {
        if let Some(path) = choose {
            let path = wide(&path);
            if SetDlgItemTextW(dialog, cmb13 as i32, path.as_ptr()) == 0 {
                SetDlgItemTextW(dialog, edt1 as i32, path.as_ptr());
            }
            PostMessageW(dialog, WM_COMMAND, IDOK as WPARAM, 0);
        } else {
            PostMessageW(dialog, WM_COMMAND, IDCANCEL as WPARAM, 0);
        }
    }
}

/// The timer's look at what answers wait for; it stops when none waits.
fn watch() {
    let main = with(|s| s.main);
    if with(|s| s.menu_shown_waiter.is_some())
        && owned_window("#32768", null_mut()).is_some()
        && let Some(waiter) = with(|s| s.menu_shown_waiter.take())
    {
        let _ = waiter.send(Answer::new().end());
    }
    if with(|s| s.dialog_shown_waiter.is_some())
        && file_dialog().is_some()
        && let Some(waiter) = with(|s| s.dialog_shown_waiter.take())
    {
        let _ = waiter.send(Answer::new().end());
    }
    dialog_step();
    let waiting = with(|s| {
        s.menu_shown_waiter.is_some()
            || s.dialog_shown_waiter.is_some()
            || s.dialog_action.is_some()
    });
    if !waiting {
        // SAFETY: the timer belongs to the main window.
        unsafe { KillTimer(main, TIMER_WATCH) };
    }
}

/// Starts the watch timer.
fn start_watch() {
    let main = with(|s| s.main);
    // SAFETY: the timer belongs to the main window.
    unsafe { SetTimer(main, TIMER_WATCH, 50, None) };
}

// The tray icon and its menu.

fn tray_data() -> NOTIFYICONDATAW {
    // SAFETY: a zeroed NOTIFYICONDATAW is valid; the fields that matter are set below.
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = with(|s| s.main);
    data.uID = 1;
    data
}

fn add_tray() {
    let mut data = tray_data();
    let (main, icon) = with(|s| (s.main, s.icons[s.look.index()]));
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon;
    for (slot, unit) in data.szTip.iter_mut().zip("Stand-in".encode_utf16()) {
        *slot = unit;
    }
    // SAFETY: the structure is complete; the timer belongs to the main window.
    let added = unsafe {
        let added =
            Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0;
        if added {
            KillTimer(main, TIMER_TRAY);
        } else {
            // The shell's tray is not there yet: try again shortly.
            SetTimer(main, TIMER_TRAY, 1000, None);
        }
        added
    };
    with(|s| s.tray_added = added);
}

fn remove_tray() {
    let data = tray_data();
    // SAFETY: the structure names the icon added before.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    with(|s| s.tray_added = false);
}

fn set_look(look: draw::Look) {
    let added = with(|s| {
        s.look = look;
        s.tray_added
    });
    if !added {
        return;
    }
    let mut data = tray_data();
    data.uFlags = NIF_ICON;
    data.hIcon = with(|s| s.icons[look.index()]);
    // SAFETY: the structure names the icon added before.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

fn open_menu(owner: HWND) {
    if with(|s| s.menu_open) {
        return;
    }
    // SAFETY: the menu is created, tracked and destroyed here; the strings outlive each call.
    let returned = unsafe {
        let menu = CreatePopupMenu();
        for (id, name, label) in MENU_ITEMS {
            if name == "exit" {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            AppendMenuW(menu, MF_STRING, id as usize, wide(label).as_ptr());
        }
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Without this the menu would not close when the user clicks elsewhere.
        SetForegroundWindow(owner);
        with(|s| {
            s.menu_open = true;
            s.menu_choice = None;
        });
        let returned = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            0,
            owner,
            null(),
        );
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(menu);
        returned
    };
    let (picked, shown_waiter) = with(|s| {
        s.menu_open = false;
        (s.menu_choice.take(), s.menu_shown_waiter.take())
    });
    let picked = picked.or((returned > 0).then_some(returned as u32));
    if let Some(waiter) = shown_waiter {
        let _ = waiter.send(control::error("the tray menu closed before it was seen"));
    }
    if let Some(id) = picked {
        run_menu_item(id);
    }
    if let Some(waiter) = with(|s| s.menu_done_waiter.take()) {
        let last = with(|s| s.menu_last.clone());
        let _ = waiter.send(Answer::new().text("menu_last", &last).end());
    }
}

fn run_menu_item(id: u32) {
    let Some((_, name, _)) = MENU_ITEMS.iter().find(|(item, _, _)| *item == id) else {
        return;
    };
    with(|s| s.menu_last = (*name).to_owned());
    match *name {
        "show" => show_main(),
        "second" => open_second(),
        _ => {
            let main = with(|s| s.main);
            // SAFETY: the main window belongs to this thread.
            unsafe { DestroyWindow(main) };
        }
    }
}

// The main window's own full screen.

/// Turns the main window full screen, or back, as an application does of its own accord, such as a
/// video player: a popup without any frame, over its whole monitor.
fn set_full_screen(on: bool) -> Result<(), String> {
    let (main, before) = with(|s| (s.main, s.before_full_screen));
    // SAFETY: the main window belongs to this thread, and both structures live for the calls.
    unsafe {
        let (style, place) = match (on, before) {
            (true, None) => {
                let mut place: RECT = std::mem::zeroed();
                GetWindowRect(main, &mut place);
                let style = GetWindowLongW(main, GWL_STYLE);
                with(|s| s.before_full_screen = Some((style, place)));
                let mut monitor: MONITORINFO = std::mem::zeroed();
                monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(
                    MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST),
                    &mut monitor,
                );
                (
                    (WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS) as i32,
                    monitor.rcMonitor,
                )
            }
            (false, Some(before)) => {
                with(|s| s.before_full_screen = None);
                before
            }
            (true, _) => return Err("the main window is full screen already".into()),
            (false, _) => return Err("the main window is not full screen".into()),
        };
        SetWindowLongW(main, GWL_STYLE, style);
        SetWindowPos(
            main,
            null_mut(),
            place.left,
            place.top,
            place.right - place.left,
            place.bottom - place.top,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
    Ok(())
}

// The second window.

fn open_second() {
    let (existing, instance) = with(|s| (s.second, s.instance));
    // SAFETY: the windows belong to this thread; strings outlive the calls.
    unsafe {
        if !existing.is_null() {
            ShowWindow(existing, SW_SHOWNORMAL);
            SetForegroundWindow(existing);
            return;
        }
        let second = CreateWindowExW(
            0,
            wide(SECOND_CLASS).as_ptr(),
            wide("Stand-in: second window").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            draw::scaled(SECOND_SIZE.0),
            draw::scaled(SECOND_SIZE.1),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if second.is_null() {
            return;
        }
        with(|s| s.second = second);
        ensure_shadows(second);
        ShowWindow(second, SW_SHOW);
        SetForegroundWindow(second);
    }
}

// The call window: as a call plug-in's Popup for a call coming in, such as LINE's, is under Wine.
// A popup with a system menu and a sizing frame it draws no part of, as Qt draws a frameless
// window, which Wine has the window manager manage as resizable, owned by no window, as a main
// window is, but thin: a topmost tool window shown without activation, at the place asked. A
// window of a fixed size would float on sway and i3 by itself.

/// The call window's size: that of LINE's Popup for a call coming in.
const CALL_SIZE: (i32, i32) = (304, 66);

fn open_call(x: i32, y: i32) -> Result<(), String> {
    let (existing, instance) = with(|s| (s.call, s.instance));
    if !existing.is_null() {
        return Err("the call window is open already".into());
    }
    // SAFETY: the window belongs to this thread; strings outlive the call.
    unsafe {
        let call = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wide(CALL_CLASS).as_ptr(),
            wide("Stand-in: call").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_THICKFRAME,
            x,
            y,
            draw::scaled(CALL_SIZE.0),
            draw::scaled(CALL_SIZE.1),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if call.is_null() {
            return Err("the call window could not be created".into());
        }
        with(|s| s.call = call);
        ShowWindow(call, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

unsafe extern "system" fn call_proc(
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
            WM_PAINT => {
                paint_text(window, "Call", true);
                0
            }
            WM_DESTROY => {
                with(|s| {
                    if s.call == window {
                        s.call = null_mut();
                    }
                });
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe extern "system" fn second_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window.
    unsafe {
        match message {
            WM_PAINT => {
                paint_text(window, "Second window", false);
                0
            }
            WM_WINDOWPOSCHANGED => {
                let result = DefWindowProcW(window, message, wparam, lparam);
                update_shadows(window);
                result
            }
            WM_DESTROY => {
                // Its Shadow windows, which it owns, are gone already.
                with(|s| {
                    s.shadows.remove(&(window as usize));
                    if s.second == window {
                        s.second = null_mut();
                    }
                });
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// Paints a window's client area with `text` in its middle, framed when asked.
fn paint_text(window: HWND, text: &str, framed: bool) {
    // SAFETY: painting between BeginPaint and EndPaint on this thread's window.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        let mut area: RECT = std::mem::zeroed();
        GetClientRect(window, &mut area);
        FillRect(dc, &area, GetSysColorBrush(COLOR_WINDOW));
        if framed {
            FrameRect(
                dc,
                &area,
                GetStockObject(windows_sys::Win32::Graphics::Gdi::GRAY_BRUSH),
            );
        }
        let old_font =
            windows_sys::Win32::Graphics::Gdi::SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
        SetBkMode(dc, TRANSPARENT as i32);
        let mut units: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(
            dc,
            units.as_mut_ptr(),
            units.len() as i32,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        windows_sys::Win32::Graphics::Gdi::SelectObject(dc, old_font);
        EndPaint(window, &paint);
    }
}

// Popups.

/// Raises a Popup that shows `text`, or its number when there is none, closed after `seconds`
/// when that is not 0.
fn raise_popup(seconds: u32, text: &str) -> Result<usize, String> {
    let (instance, serial, index) = with(|s| {
        s.popup_serial += 1;
        // The lowest place no Popup holds, so a Popup never covers another.
        let slot = (0..)
            .find(|slot| !s.popups.iter().any(|(_, used)| used == slot))
            .unwrap_or(0);
        (s.instance, s.popup_serial, slot)
    });
    // SAFETY: the rectangle is written by SystemParametersInfoW; strings outlive the calls.
    unsafe {
        let mut work: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let (width, height) = (draw::scaled(POPUP_SIZE.0), draw::scaled(POPUP_SIZE.1));
        let margin = draw::scaled(POPUP_MARGIN);
        let x = work.right - width - margin;
        let y = work.bottom - (height + margin) * (index + 1);
        // Not activated, no caption or frame, owning nothing: Wine maps it override-redirect,
        // where it keeps the place it asked for.
        let popup = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(POPUP_CLASS).as_ptr(),
            wide(&if text.is_empty() {
                format!("Popup {serial}")
            } else {
                text.to_owned()
            })
            .as_ptr(),
            WS_POPUP,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if popup.is_null() {
            return Err("the Popup could not be created".into());
        }
        with(|s| s.popups.push((popup, index)));
        ensure_shadows(popup);
        ShowWindow(popup, SW_SHOWNOACTIVATE);
        if seconds > 0 {
            SetTimer(popup, TIMER_POPUP, seconds.saturating_mul(1000), None);
        }
    }
    Ok(with(|s| s.popups.len()))
}

/// Hides every open Popup, moves it a little up and shows it again, as an application that stacks
/// its Popups anew may.
fn move_popups() {
    let popups: Vec<HWND> = with(|s| s.popups.iter().map(|(popup, _)| *popup).collect());
    for popup in popups {
        // SAFETY: the windows belong to this thread; the rectangle is written by GetWindowRect.
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            GetWindowRect(popup, &mut rect);
            ShowWindow(popup, SW_HIDE);
            MoveWindow(
                popup,
                rect.left,
                rect.top - 8,
                rect.right - rect.left,
                rect.bottom - rect.top,
                1,
            );
            ShowWindow(popup, SW_SHOWNOACTIVATE);
        }
    }
}

/// Opens the strip: a window the main window owns, borderless and not activated, so that Wine maps
/// it override-redirect, in the middle of the main window and 10 by 120 pixels, as thin as a Shadow
/// window though it is none, as a menu that opens growing is at first. Disabled, as the Shadow
/// windows are, so that Wine never activates it and makes it a managed window.
fn open_strip() -> Result<(), String> {
    if !with(|s| s.strip.is_null()) {
        return Err("the strip is open".into());
    }
    let (instance, main) = with(|s| (s.instance, s.main));
    // SAFETY: the rectangle is written by GetWindowRect; the class name outlives the call; the
    // windows belong to this thread.
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(main, &mut rect);
        let strip = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(STRIP_CLASS).as_ptr(),
            null(),
            WS_POPUP | WS_DISABLED,
            (rect.left + rect.right) / 2,
            (rect.top + rect.bottom) / 2,
            10,
            120,
            main,
            null_mut(),
            instance,
            null(),
        );
        if strip.is_null() {
            return Err("the strip could not be created".into());
        }
        with(|s| s.strip = strip);
        ShowWindow(strip, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

fn close_popups() {
    let popups: Vec<HWND> = with(|s| s.popups.iter().map(|(p, _)| *p).collect());
    for popup in popups {
        // SAFETY: the Popups belong to this thread.
        unsafe { DestroyWindow(popup) };
    }
}

unsafe extern "system" fn popup_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window.
    unsafe {
        match message {
            WM_PAINT => {
                paint_text(window, &text_of(window), true);
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_LBUTTONUP => {
                // Clicking a Popup shows the main window, as clicking LINE's opens its chat.
                show_main();
                DestroyWindow(window);
                0
            }
            WM_TIMER => {
                DestroyWindow(window);
                0
            }
            WM_WINDOWPOSCHANGED => {
                let result = DefWindowProcW(window, message, wparam, lparam);
                update_shadows(window);
                result
            }
            WM_DESTROY => {
                // Its Shadow windows, which it owns, are gone already.
                with(|s| {
                    s.popups.retain(|(p, _)| *p != window);
                    s.shadows.remove(&(window as usize));
                });
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

// The More menu: a menu of the application's own, as LINE's "..." menu is.

/// The More menu's size: that of LINE's "..." menu.
const MORE_MENU_SIZE: (i32, i32) = (124, 205);

/// Opens the More menu beneath the More button, its left edge at the pointer, as a menu opened
/// from a button opens beneath it, a few pixels from the pointer that clicked: LINE's "..." menu
/// mapped 6 pixels from it. Not activated, without a caption or frame, and owned by no window, so
/// that Wine maps it override-redirect, in the shape of a Popup, as LINE's menus are.
fn open_more_menu() {
    let (open, instance, main) = with(|s| (!s.more_menu.is_null(), s.instance, s.main));
    if open {
        return;
    }
    // SAFETY: the point and the rectangle are written by the calls; the strings outlive the call;
    // the windows belong to this thread.
    unsafe {
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        let mut button: RECT = std::mem::zeroed();
        GetWindowRect(GetDlgItem(main, ID_MORE as i32), &mut button);
        let (width, height) = (
            draw::scaled(MORE_MENU_SIZE.0),
            draw::scaled(MORE_MENU_SIZE.1),
        );
        let menu = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(MORE_CLASS).as_ptr(),
            wide("Menu").as_ptr(),
            WS_POPUP,
            at.x,
            button.bottom,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if menu.is_null() {
            return;
        }
        with(|s| s.more_menu = menu);
        ShowWindow(menu, SW_SHOWNOACTIVATE);
    }
}

/// Closes the More menu; whether it was open.
fn close_more_menu() -> bool {
    let menu = with(|s| std::mem::replace(&mut s.more_menu, null_mut()));
    if menu.is_null() {
        return false;
    }
    // SAFETY: the menu belongs to this thread.
    unsafe { DestroyWindow(menu) };
    true
}

/// Whether `message` closes the More menu while it is open: a press of a mouse button on any of
/// the Stand-in's windows, the menu's own included, or Escape.
fn closes_more_menu(message: &MSG) -> bool {
    match message.message {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
            true
        }
        WM_KEYDOWN => message.wParam == usize::from(VK_ESCAPE),
        _ => false,
    }
}

unsafe extern "system" fn more_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window.
    unsafe {
        match message {
            WM_PAINT => {
                paint_text(window, "Menu", true);
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_DESTROY => {
                with(|s| {
                    if s.more_menu == window {
                        s.more_menu = null_mut();
                    }
                });
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

// The list: a menu whose own margin holds its shadow, as LINE's drop-down lists and menus are.

/// What the list shows, without its margin.
const LIST_SIZE: (i32, i32) = (200, 160);
/// How wide the list's margin is, its outer half wholly transparent.
const LIST_MARGIN: i32 = 40;

/// Shows the list over the main window: the window it opened in before, when there is one, as LINE
/// shows a drop-down list again. Shown first and painted then, as Qt does, topmost, not activated
/// and owned by no window, so that Wine maps it override-redirect, and layered, so that it blends by
/// its own alpha.
fn show_list() -> Result<(), String> {
    let (instance, main, open) = with(|s| (s.instance, s.main, s.list));
    let (width, height) = (
        draw::scaled(LIST_SIZE.0 + 2 * LIST_MARGIN),
        draw::scaled(LIST_SIZE.1 + 2 * LIST_MARGIN),
    );
    // SAFETY: the rectangle is written by GetWindowRect; the class name outlives the call; the
    // windows belong to this thread.
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(main, &mut rect);
        let (x, y) = (rect.left + draw::scaled(40), rect.top + draw::scaled(40));
        let list = if open.is_null() {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                wide(LIST_CLASS).as_ptr(),
                null(),
                WS_POPUP,
                x,
                y,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        } else {
            open
        };
        if list.is_null() {
            return Err("the list could not be created".into());
        }
        with(|s| s.list = list);
        ShowWindow(list, SW_SHOWNOACTIVATE);
        draw::list(list, x, y, width, height, draw::scaled(LIST_MARGIN));
    }
    Ok(())
}

unsafe extern "system" fn list_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // It has the pixels it is given and no others, as Qt's windows have.
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // SAFETY: called by the system with a valid window.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

// Shadow windows.

/// Creates the four Shadow windows of `target`, hidden, with the styles of LINE's: borderless
/// popups with the child style too, layered, topmost tool windows, owned by their window so they
/// follow it, and enabled. They take the pointer, as LINE's may to resize their window by its
/// edge: Wine 11 gives a `WS_EX_TRANSPARENT` window an empty input shape, which a Shadow window of
/// LINE's does not have. Topmost, they lie above every window of the application's in Windows'
/// stacking, its main window included, and enabled, they are what Wine finds first when it looks
/// for a window to activate as the active window closes, as it finds LINE's.
fn ensure_shadows(target: HWND) {
    if with(|s| s.shadows.contains_key(&(target as usize))) {
        return;
    }
    let instance = with(|s| s.instance);
    let class = wide(SHADOW_CLASS);
    let mut made: [HWND; 4] = [null_mut(); 4];
    for slot in &mut made {
        // SAFETY: the class name outlives the call.
        *slot = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.as_ptr(),
                null(),
                WS_POPUP | WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                target,
                null_mut(),
                instance,
                null(),
            )
        };
        // Made with the child style, a window is put at the bottom of the stacking whatever its
        // extended style asks; LINE's Shadow windows are topmost, as a window is made so after.
        // SAFETY: the window was just made on this thread.
        unsafe {
            SetWindowPos(
                *slot,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    with(|s| s.shadows.insert(target as usize, made));
}

/// Places the Shadow windows of `target` along its edges while it is shown, and hides them
/// while it is hidden or minimised.
fn update_shadows(target: HWND) {
    let Some(shadows) = with(|s| s.shadows.get(&(target as usize)).copied()) else {
        return;
    };
    // SAFETY: the windows belong to this thread; the rectangle is written by GetWindowRect.
    unsafe {
        if !is_visible(target) || IsIconic(target) != 0 {
            for shadow in shadows {
                if is_visible(shadow) {
                    ShowWindow(shadow, SW_HIDE);
                }
            }
            return;
        }
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(target, &mut rect);
        let (x, y) = (rect.left, rect.top);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let t = draw::scaled(SHADOW_THICKNESS);
        let places = [
            (Side::Left, x - t, y, t, h),
            (Side::Top, x - t, y - t, w + 2 * t, t),
            (Side::Right, x + w, y, t, h),
            (Side::Bottom, x - t, y + h, w + 2 * t, t),
        ];
        for (shadow, (side, sx, sy, sw, sh)) in shadows.iter().zip(places) {
            draw::shadow(*shadow, side, sx, sy, sw, sh);
            if !is_visible(*shadow) {
                ShowWindow(*shadow, SW_SHOWNOACTIVATE);
            }
        }
    }
}

unsafe extern "system" fn shadow_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by the system with a valid window.
    unsafe {
        match message {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            // Activated, as Wine activates one when a topmost window that had the activation
            // closes, a Shadow window has its window's Shadow windows drawn anew, itself among
            // them, as LINE's are: Wine made one of LINE's that it had activated a managed window,
            // which takes a change of its place or of its picture while it is the active window.
            WM_ACTIVATE if (wparam & 0xffff) as u32 != WA_INACTIVE => {
                let owner = GetWindow(window, GW_OWNER);
                if !owner.is_null() {
                    update_shadows(owner);
                }
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

// The control interface's commands.

/// An answer under construction: `{"ok":true,...}`.
struct Answer(String);

impl Answer {
    fn new() -> Self {
        Self(String::from("{\"ok\":true"))
    }

    fn text(mut self, key: &str, value: &str) -> Self {
        let _ = write!(self.0, ",\"{key}\":{}", quote(value));
        self
    }

    fn number(mut self, key: &str, value: impl std::fmt::Display) -> Self {
        let _ = write!(self.0, ",\"{key}\":{value}");
        self
    }

    /// A value that is JSON already.
    fn raw(mut self, key: &str, json: &str) -> Self {
        let _ = write!(self.0, ",\"{key}\":{json}");
        self
    }

    fn flag(mut self, key: &str, value: bool) -> Self {
        let _ = write!(self.0, ",\"{key}\":{value}");
        self
    }

    fn end(mut self) -> String {
        self.0.push('}');
        self.0
    }
}

/// What to do once a command has been answered.
enum After {
    Nothing,
    OpenMenu,
    OpenFileDialog,
    OpenItemDialog,
    /// The process goes on for this long once its windows and its tray icon have gone.
    Exit(Duration),
}

/// Runs one command. A command answers at once, or keeps its reply to answer once what it asked
/// for has happened (a menu or a dialog has opened, a dialog has closed); the control interface
/// gives up after twenty seconds either way.
fn handle(main: HWND, request: Request) {
    let Request { command, reply } = request;
    // The name ends at the first space; the argument is the rest, spaces and all.
    let (name, argument) = command.split_once(' ').unwrap_or((command.as_str(), ""));
    let mut reply = Some(reply);
    let (answer, after) = match run(main, name.trim(), argument, &mut reply) {
        Ok((answer, after)) => (answer.end(), after),
        Err(why) => (control::error(&why), After::Nothing),
    };
    if let Some(reply) = reply {
        let _ = reply.send(answer);
    }
    // SAFETY: posting to and destroying this thread's own window.
    unsafe {
        match after {
            After::Nothing => {}
            After::OpenMenu => {
                PostMessageW(main, WM_OPEN_MENU, 0, 0);
            }
            After::OpenFileDialog => {
                PostMessageW(main, WM_OPEN_FILE_DIALOG, 0, 0);
            }
            After::OpenItemDialog => {
                PostMessageW(main, WM_ITEM_DIALOG, 0, 0);
            }
            After::Exit(lasts) => {
                // Whatever modal loop runs, the process ends within three seconds more.
                std::thread::spawn(move || {
                    std::thread::sleep(lasts + Duration::from_secs(3));
                    std::process::exit(0);
                });
                with(|s| s.lasts = lasts);
                DestroyWindow(main);
            }
        }
    }
}

fn run(
    main: HWND,
    name: &str,
    argument: &str,
    reply: &mut Option<Sender<String>>,
) -> Result<(Answer, After), String> {
    let done = |answer: Answer| Ok((answer, After::Nothing));
    let word = argument.trim();
    match name {
        "ping" => done(Answer::new()),
        "version" => done(Answer::new().text("version", &with(|s| s.version.clone()))),
        "end-session" => match word {
            "refuse" | "accept" => {
                with(|s| s.refuse_end_session = word == "refuse");
                done(Answer::new())
            }
            _ => Err("end-session takes refuse or accept".into()),
        },
        "state" => done(state()),
        "show" => {
            show_main();
            done(Answer::new())
        }
        "hide" => {
            // SAFETY: the main window belongs to this thread.
            unsafe { ShowWindow(main, SW_HIDE) };
            done(Answer::new())
        }
        "close" => {
            // SAFETY: as a click on the close button does.
            unsafe { SendMessageW(main, WM_CLOSE, 0, 0) };
            done(Answer::new())
        }
        "minimize" => {
            // SAFETY: the main window belongs to this thread. Shown minimized and not activated,
            // as X saw LINE's main window when a message arrived while LINE was in its tray.
            unsafe { ShowWindow(main, SW_SHOWMINNOACTIVE) };
            done(Answer::new())
        }
        "grab" => {
            let numbers: Vec<i32> = word
                .split_whitespace()
                .map(|n| {
                    n.parse()
                        .map_err(|_| "grab takes X Y WIDTH HEIGHT".to_owned())
                })
                .collect::<Result<_, _>>()?;
            let [x, y, width, height] = numbers[..] else {
                return Err("grab takes X Y WIDTH HEIGHT".to_owned());
            };
            done(grab_screen(x, y, width, height)?)
        }
        "flash" => {
            // Until the window comes to the foreground, as an application flashes its window for
            // something new: Wine asks the window manager for attention for it.
            let info = FLASHWINFO {
                cbSize: u32::try_from(std::mem::size_of::<FLASHWINFO>()).unwrap_or(u32::MAX),
                hwnd: main,
                dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
                uCount: 0,
                dwTimeout: 0,
            };
            // SAFETY: `info` lives for the call, and the main window belongs to this thread.
            unsafe { FlashWindowEx(&info) };
            done(Answer::new())
        }
        "maximize" => {
            // SAFETY: the main window belongs to this thread. As the application's own maximize
            // button does, LINE's among them.
            unsafe { ShowWindow(main, SW_MAXIMIZE) };
            done(Answer::new())
        }
        "restore" => {
            // SAFETY: the main window belongs to this thread.
            unsafe { ShowWindow(main, SW_RESTORE) };
            done(Answer::new())
        }
        "full-screen" => {
            set_full_screen(match word {
                "on" => true,
                "off" => false,
                _ => return Err("full-screen takes on or off".into()),
            })?;
            done(Answer::new())
        }
        "second-start-delay" => {
            let seconds: u64 = word
                .trim()
                .parse()
                .map_err(|_| "second-start-delay takes a number of seconds".to_owned())?;
            let file = second_start_delay_file();
            if seconds == 0 {
                let _ = std::fs::remove_file(&file);
            } else {
                std::fs::write(&file, seconds.to_string()).map_err(|e| e.to_string())?;
            }
            done(Answer::new())
        }
        "login-first" => {
            let file = login_first_file();
            match word {
                "on" => std::fs::write(&file, b"").map_err(|e| e.to_string())?,
                "off" => {
                    let _ = std::fs::remove_file(&file);
                }
                _ => return Err("login-first takes on or off".into()),
            }
            done(Answer::new())
        }
        "frameless" => {
            let file = frameless_file();
            match word {
                "on" => std::fs::write(&file, b"").map_err(|e| e.to_string())?,
                "off" => {
                    let _ = std::fs::remove_file(&file);
                }
                _ => return Err("frameless takes on or off".into()),
            }
            done(Answer::new())
        }
        "second" => {
            open_second();
            if with(|s| s.second.is_null()) {
                return Err("the second window could not be created".into());
            }
            done(Answer::new())
        }
        "call" => {
            let place: Vec<i32> = word
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .map_err(|_| "call takes a place: x and y".to_owned())?;
            let [x, y] = place[..] else {
                return Err("call takes a place: x and y".into());
            };
            open_call(x, y)?;
            done(Answer::new())
        }
        "viewer" => {
            // As LINE starts its media plug-in: a program of its own, whose file the viewer writes
            // anew as it starts.
            let _ = std::fs::remove_file(viewer_file());
            let child = std::process::Command::new(install_dir().join(VIEWER_EXE))
                .spawn()
                .map_err(|e| format!("the viewer could not start: {e}"))?;
            done(Answer::new().number("pid", child.id()))
        }
        "close-viewer" => {
            if !viewer::close() {
                return Err("there is no viewer window".into());
            }
            done(Answer::new())
        }
        "call-program" => {
            // As LINE runs its call plug-in: a program of its own, whose file the call program
            // writes anew.
            let stay = match word {
                "" => false,
                "stay" => true,
                _ => return Err("call-program takes nothing, or stay".into()),
            };
            let _ = std::fs::remove_file(call_file());
            let mut command = std::process::Command::new(install_dir().join(CALL_EXE));
            if stay {
                command.arg("--stay");
            }
            let child = command
                .spawn()
                .map_err(|e| format!("the call program could not start: {e}"))?;
            done(Answer::new().number("pid", child.id()))
        }
        "library" => {
            if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err("library takes the name of a library, without .dll".into());
            }
            done(Answer::new().text("library", viewer::library(word)))
        }
        "close-call" => {
            let call = with(|s| s.call);
            if call.is_null() {
                return Err("there is no call window".into());
            }
            // SAFETY: the call window belongs to this thread.
            unsafe { DestroyWindow(call) };
            done(Answer::new())
        }
        "close-second" => {
            let second = with(|s| s.second);
            if second.is_null() {
                return Err("there is no second window".into());
            }
            // SAFETY: the second window belongs to this thread.
            unsafe { SendMessageW(second, WM_CLOSE, 0, 0) };
            if !with(|s| s.second.is_null()) {
                return Err("the second window did not close".into());
            }
            done(Answer::new())
        }
        "popup" => {
            let (first, text) = word.split_once(' ').unwrap_or((word, ""));
            let seconds = if first.is_empty() {
                0
            } else {
                first.parse::<u32>().map_err(|_| {
                    "popup takes a number of seconds and a text, or nothing".to_owned()
                })?
            };
            done(Answer::new().number("popups", raise_popup(seconds, text.trim())?))
        }
        "popup-move" => {
            move_popups();
            done(Answer::new().number("popups", with(|s| s.popups.len())))
        }
        "more-menu-move" => {
            let menu = with(|s| s.more_menu);
            if menu.is_null() {
                return Err("the More menu is not open".into());
            }
            // SAFETY: the menu belongs to this thread; the rectangle is written by GetWindowRect.
            unsafe {
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(menu, &mut rect);
                ShowWindow(menu, SW_HIDE);
                MoveWindow(
                    menu,
                    rect.left,
                    rect.top + 8,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    1,
                );
                ShowWindow(menu, SW_SHOWNOACTIVATE);
            }
            done(Answer::new())
        }
        "strip" => {
            open_strip()?;
            done(Answer::new())
        }
        "strip-size" => {
            let strip = with(|s| s.strip);
            if strip.is_null() {
                return Err("there is no strip".into());
            }
            let size = word.split_once(' ').and_then(|(width, height)| {
                Some((
                    width.parse::<i32>().ok()?,
                    height.trim().parse::<i32>().ok()?,
                ))
            });
            let Some((width, height)) = size else {
                return Err("strip-size takes a width and a height in pixels".into());
            };
            // SAFETY: the strip belongs to this thread; the rectangle is written by GetWindowRect.
            unsafe {
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(strip, &mut rect);
                MoveWindow(strip, rect.left, rect.top, width, height, 1);
            }
            done(Answer::new())
        }
        "strip-hide" | "strip-show" => {
            let strip = with(|s| s.strip);
            if strip.is_null() {
                return Err("there is no strip".into());
            }
            let how = if name == "strip-hide" {
                SW_HIDE
            } else {
                SW_SHOWNOACTIVATE
            };
            // SAFETY: the strip belongs to this thread.
            unsafe { ShowWindow(strip, how) };
            done(Answer::new())
        }
        "strip-close" => {
            let strip = with(|s| std::mem::replace(&mut s.strip, null_mut()));
            if !strip.is_null() {
                // SAFETY: the strip belongs to this thread.
                unsafe { DestroyWindow(strip) };
            }
            done(Answer::new())
        }
        "list" => {
            show_list()?;
            done(Answer::new())
        }
        "list-hide" => {
            let list = with(|s| s.list);
            if list.is_null() {
                return Err("there is no list".into());
            }
            // SAFETY: the list belongs to this thread.
            unsafe { ShowWindow(list, SW_HIDE) };
            done(Answer::new())
        }
        "close-popups" => {
            close_popups();
            done(Answer::new().number("popups", with(|s| s.popups.len())))
        }
        "tray" => {
            let Some(look) = draw::Look::ALL.into_iter().find(|l| l.name() == word) else {
                return Err("tray takes idle, unread or other".into());
            };
            set_look(look);
            if !with(|s| s.tray_added) {
                return Err(
                    "there is no tray icon now; it shows this picture when it comes".into(),
                );
            }
            done(Answer::new())
        }
        "tray-click" => {
            // What a left click on the icon does, without counting as a click.
            show_main();
            done(Answer::new())
        }
        "menu" => {
            if with(|s| s.menu_open) {
                return Err("the tray menu is open already".into());
            }
            let waiter = reply.take();
            with(|s| s.menu_shown_waiter = waiter);
            start_watch();
            Ok((Answer::new(), After::OpenMenu))
        }
        "menu-choose" | "menu-close" => {
            if !with(|s| s.menu_open) {
                return Err("the tray menu is not open".into());
            }
            if name == "menu-choose" {
                let Some((id, _, _)) = MENU_ITEMS.iter().find(|(_, n, _)| *n == word) else {
                    return Err("menu-choose takes show, second or exit".into());
                };
                with(|s| s.menu_choice = Some(*id));
            }
            // Answered once the menu has closed and its item has run.
            let waiter = reply.take();
            with(|s| s.menu_done_waiter = waiter);
            // SAFETY: ends the menu this thread is tracking.
            unsafe { EndMenu() };
            done(Answer::new())
        }
        "text" => {
            let edit = with(|s| s.edit);
            done(Answer::new().text("text", &text_of(edit)))
        }
        "set-text" => {
            let edit = with(|s| s.edit);
            set_text(edit, argument);
            done(Answer::new())
        }
        "link" => {
            let url = if word.is_empty() { LINK_URL } else { argument };
            let opened = open_link(url)?;
            done(Answer::new().number("links", opened))
        }
        "file-dialog" => {
            if with(|s| s.file_dialog_open) {
                return Err("the file dialog is open already".into());
            }
            let waiter = reply.take();
            with(|s| s.dialog_shown_waiter = waiter);
            start_watch();
            Ok((Answer::new(), After::OpenFileDialog))
        }
        "item-dialog" => {
            item_dialog::ask(item_dialog::Ask::parse(argument)?)?;
            Ok((Answer::new(), After::OpenItemDialog))
        }
        "capture" => {
            let mark = match word {
                "" => false,
                "mark" => true,
                _ => return Err("capture takes nothing or mark".into()),
            };
            capture::start(with(|s| s.instance), mark)?;
            done(Answer::new())
        }
        "capture-result" => done(Answer::new().raw("capture", &capture::result_json())),
        "capture-end" => {
            capture::end();
            done(Answer::new())
        }
        "item-dialog-result" => done(
            Answer::new()
                .raw("dialog", &item_dialog::state_json())
                .flag("wines_dialog", file_dialog().is_some()),
        ),
        "write-file" => {
            // As an application writes the file a save dialog named.
            std::fs::write(argument, "written by the Stand-in\n")
                .map_err(|e| format!("{argument} could not be written: {e}"))?;
            done(Answer::new())
        }
        "item-dialog-cancel" => {
            // Wine's own item dialog: a dialog window the main window owns, as GetOpenFileName's.
            let Some(dialog) = file_dialog() else {
                return Err("no dialog of Wine's is open".into());
            };
            // SAFETY: the dialog belongs to this thread.
            unsafe { PostMessageW(dialog, WM_COMMAND, IDCANCEL as WPARAM, 0) };
            done(Answer::new())
        }
        "file-dialog-choose" | "file-dialog-cancel" => {
            if !with(|s| s.file_dialog_open) || file_dialog().is_none() {
                return Err("the file dialog is not open".into());
            }
            if with(|s| s.dialog_action.is_some()) {
                return Err("the file dialog is busy with the last command".into());
            }
            if name == "file-dialog-choose" && word.is_empty() {
                return Err("file-dialog-choose takes a path".into());
            }
            let Some(waiter) = reply.take() else {
                return Err("no reply".into());
            };
            with(|s| {
                s.dialog_action = Some(DialogAction {
                    choose: (name == "file-dialog-choose").then(|| argument.to_owned()),
                    posted: false,
                    reply: waiter,
                });
            });
            dialog_step();
            start_watch();
            done(Answer::new())
        }
        "title" => {
            set_text(main, argument);
            done(Answer::new())
        }
        "fonts" => done(Answer::new().raw("families", &fonts::families_json())),
        "folders" => done(Answer::new().raw("folders", &folders::folders_json())),
        "save-download" => done(Answer::new().text("path", &folders::save_download(word)?)),
        "save-marked" => done(Answer::new().text("path", &folders::save_marked(word)?)),
        "open" => done(Answer::new().flag("opens", folders::opens(argument))),
        "explore" => {
            let (how, path) = word.split_once(' ').unwrap_or((word, ""));
            let process = folders::explore(how, path.trim())?;
            done(Answer::new().number("process", process))
        }
        "dropped" => {
            let paths = with(|s| std::mem::take(&mut s.dropped));
            let list: Vec<String> = paths.iter().map(|p| control::quote(p)).collect();
            done(Answer::new().raw("paths", &format!("[{}]", list.join(","))))
        }
        "file-dialog-places" => {
            let Some(dialog) = file_dialog() else {
                return Err("the file dialog is not open".into());
            };
            let list: Vec<String> = folders::places(dialog)
                .iter()
                .map(|p| control::quote(p))
                .collect();
            done(Answer::new().raw("places", &format!("[{}]", list.join(","))))
        }
        "outline-failures" => done(Answer::new().raw("families", &fonts::outline_failures_json())),
        "glyphs" => done(Answer::new().raw("languages", &fonts::glyphs_json())),
        "edit-rect" => {
            let edit = with(|s| s.edit);
            done(Answer::new().raw("edit", &rect_json(edit)))
        }
        "rects" => {
            let (second, popups, strip, more_menu, list) =
                with(|s| (s.second, s.popups.clone(), s.strip, s.more_menu, s.list));
            let or_null = |window: HWND| {
                if window.is_null() {
                    "null".to_owned()
                } else {
                    rect_json(window)
                }
            };
            // SAFETY: asks the main window for one of its controls.
            let more = unsafe { GetDlgItem(main, ID_MORE as i32) };
            let mut answer = Answer::new().raw("main", &rect_json(main));
            answer = answer
                .raw("second", &or_null(second))
                .raw("strip", &or_null(strip))
                .raw("more", &rect_json(more))
                .raw("more_menu", &or_null(more_menu))
                .raw("list", &or_null(list));
            let popups: Vec<String> = popups.into_iter().map(|(p, _)| rect_json(p)).collect();
            done(answer.raw("popups", &format!("[{}]", popups.join(","))))
        }
        "dpi" => done(Answer::new().number("dpi", draw::dpi())),
        "update" => {
            let valid = !word.is_empty()
                && word.len() <= 64
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
            if !valid {
                return Err("update takes a version: letters, digits, dots, dashes".into());
            }
            if !set_pending_version(word) {
                return Err("the registry could not be written".into());
            }
            done(Answer::new().text("pending", word))
        }
        "exit" => {
            let seconds = match word {
                "" => 0,
                word => word
                    .parse()
                    .map_err(|_| "exit takes a number of seconds, or nothing".to_owned())?,
            };
            Ok((Answer::new(), After::Exit(Duration::from_secs(seconds))))
        }
        _ => Err(format!("unknown command {name:?}")),
    }
}

/// A window's rectangle in screen coordinates as Windows sees it, frame included:
/// `[left, top, right, bottom]`.
fn rect_json(window: HWND) -> String {
    // SAFETY: the rectangle is written by GetWindowRect.
    let rect = unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(window, &mut rect);
        rect
    };
    format!(
        "[{},{},{},{}]",
        rect.left, rect.top, rect.right, rect.bottom
    )
}

/// The Windows locale the Stand-in runs with, its user interface language and the code page of
/// programs that are not Unicode, as Windows reports them: what Wine took from the locale of the
/// Host's C library.
fn locale() -> (String, u16, u32) {
    // LOCALE_NAME_MAX_LENGTH.
    let mut name = [0u16; 85];
    // SAFETY: the buffer holds as many characters as it says.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // The length counts the terminating null; 0 is a failure.
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    let name = String::from_utf16_lossy(&name[..length.min(name.len())]);
    // SAFETY: neither takes an argument.
    let (ui_language, code_page) = unsafe { (GetUserDefaultUILanguage(), GetACP()) };
    (name, ui_language, code_page)
}

/// Everything a test can observe from inside, in one answer.
fn state() -> Answer {
    let (main, second, edit, popups, shadows, look, tray_added, more_menu) = with(|s| {
        (
            s.main,
            s.second,
            s.edit,
            s.popups.len(),
            s.shadows.values().flatten().copied().collect::<Vec<_>>(),
            s.look,
            s.tray_added,
            s.more_menu,
        )
    });
    let (
        version,
        links,
        (tray_clicks, tray_double_clicks),
        (right_clicks, wheel_turns, work_area_changes),
        menu_open,
        menu_last,
        file_dialog_open,
        chosen,
    ) = with(|s| {
        (
            s.version.clone(),
            s.links,
            (s.tray_clicks, s.tray_double_clicks),
            (s.right_clicks, s.wheel_turns, s.work_area_changes),
            s.menu_open,
            s.menu_last.clone(),
            s.file_dialog_open,
            s.chosen.clone(),
        )
    });
    let (locale, ui_language, code_page) = locale();
    let second_state = if second.is_null() {
        "none"
    } else if is_visible(second) {
        "shown"
    } else {
        "hidden"
    };
    // SAFETY: asks for the window of this thread's that has the activation.
    let active = unsafe { GetActiveWindow() };
    let active_role = if active.is_null() {
        "none"
    } else if active == main {
        "main"
    } else if active == second {
        "second"
    } else if shadows.contains(&active) {
        "shadow"
    } else if active as usize == capture::overlay() {
        "capture"
    } else {
        "other"
    };
    Answer::new()
        .text("version", &version)
        .text("main", if is_visible(main) { "shown" } else { "hidden" })
        .text("active", active_role)
        .flag("minimized", is_minimized(main))
        .flag("maximized", is_maximized(main))
        .text("second", second_state)
        .number("popups", popups)
        .number(
            "shadows",
            shadows.iter().filter(|s| is_visible(**s)).count(),
        )
        .text("tray", look.name())
        .flag("tray_icon", tray_added)
        .number("tray_clicks", tray_clicks)
        .number("tray_double_clicks", tray_double_clicks)
        .number("right_clicks", right_clicks)
        .number("wheel_turns", wheel_turns)
        .number("work_area_changes", work_area_changes)
        .flag("menu", menu_open)
        .text("menu_last", &menu_last)
        .flag("more_menu", is_visible(more_menu))
        .flag("file_dialog", file_dialog_open)
        // SAFETY: reading the main window's state and a property Wine's X11 driver sets on it.
        .flag("main_enabled", unsafe { IsWindowEnabled(main) } != 0)
        .number("x_window", unsafe {
            GetPropW(main, wide("__wine_x11_whole_window").as_ptr()) as usize
        })
        .text("chosen", &chosen)
        .text("text", &text_of(edit))
        .text("title", &text_of(main))
        .number("links", links)
        .text("helper", &helper::result())
        .text(
            "viewer",
            std::fs::read_to_string(viewer_file())
                .unwrap_or_default()
                .trim(),
        )
        .text(
            "call_program",
            &std::fs::read_to_string(call_file())
                .unwrap_or_default()
                .lines()
                .filter_map(|line| line.split_whitespace().next())
                .collect::<Vec<_>>()
                .join(" "),
        )
        .text("locale", &locale)
        .number("ui_language", ui_language)
        .number("code_page", code_page)
}
