//! LINE's capture, as the Stand-in copies the screen for it. It shows a window over the
//! whole screen first, and 50 pixels beyond it on every side: topmost, layered, and with every
//! pixel transparent, like LINE's capture overlay; asked, it shows a mark, an opaque square over a
//! part of the screen it names. Then a thread of its own copies the screen through the screen's DC
//! (`GetDC(NULL)`, `BitBlt` with `SRCCOPY | CAPTUREBLT`), in four by four parts, as LINE's worker
//! thread does. The copy may wait while the desktop's screenshot portal asks the user; the window
//! thread goes on meanwhile. `capture-result` answers how far the copy got, what each part holds,
//! where the window is, where it was clicked and which keys it heard; `capture-end` closes the
//! window.

use std::ptr::null_mut;
use std::sync::Mutex;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BitBlt,
    CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetPropW, GetSystemMetrics, GetWindowRect,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW,
    ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_KEYDOWN, WM_LBUTTONDOWN, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use stand_in_common::wide;

/// The overlay's Win32 class.
pub const CLASS: &str = "YaLineStandInCapture";

/// How many parts the screen is copied in, across and down, as LINE copies it.
const PARTS: i32 = 4;

/// How far the window reaches beyond the screen on every side, as LINE's capture overlay does.
const MARGIN: i32 = 50;

/// The mark: an opaque square of `#c03030` over the screen's part from `MARK_AT` to
/// `MARK_AT + MARK_SIZE`, across and down, from the screen's top-left corner.
const MARK_AT: i32 = 100;
const MARK_SIZE: i32 = 100;
const MARK: u32 = 0xffc0_3030;

/// A copy of a part of the screen, told by its pixels.
#[derive(Debug, Clone, Copy)]
pub struct Copied {
    /// Whether `BitBlt` said it copied.
    pub copied: bool,
    /// How many lines `GetDIBits` gave.
    pub lines: i32,
    /// How many pixels are not black.
    pub nonblack: usize,
    /// The most common colour, `0xRRGGBB`.
    pub common: u32,
}

#[derive(Debug, Clone, Copy)]
struct Part {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    copied: Copied,
}

#[derive(Debug)]
struct Capture {
    /// The overlay, as its handle's bits: a handle cannot cross threads.
    overlay: usize,
    started: Option<Instant>,
    /// The parts, once all are copied.
    parts: Option<Vec<Part>>,
    /// The mark's part of the screen, copied after them when the mark shows.
    marked: Option<Copied>,
    took_ms: u128,
    /// Where the overlay was clicked, on the screen.
    clicks: Vec<(i32, i32)>,
    /// The virtual-key codes of the keys pressed while the overlay had the keyboard, as LINE's
    /// capture closes on Escape.
    keys: Vec<u32>,
}

static CAPTURE: Mutex<Capture> = Mutex::new(Capture {
    overlay: 0,
    started: None,
    parts: None,
    marked: None,
    took_ms: 0,
    clicks: Vec::new(),
    keys: Vec::new(),
});

fn capture() -> std::sync::MutexGuard<'static, Capture> {
    CAPTURE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Copies a part of the screen as Qt's `QScreen::grabWindow(0)` does, LINE's capture among its
/// users: through the screen's DC (`GetDC(NULL)`, `BitBlt` with `CAPTUREBLT`).
pub fn copy_screen(x: i32, y: i32, width: i32, height: i32) -> Result<Copied, String> {
    if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return Err("a copy of the screen takes a size from 1 to 4096".to_owned());
    }
    // SAFETY: every handle made here is released here; the buffer holds width * height pixels of
    // 32 bits, as the header asks GetDIBits for.
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("no screen DC".to_owned());
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap);
        let copied = BitBlt(
            memory,
            0,
            0,
            width,
            height,
            screen,
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        ) != 0;
        SelectObject(memory, old);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut pixels = vec![0u32; (width * height) as usize];
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        let mut counts = std::collections::HashMap::new();
        for pixel in &pixels {
            *counts.entry(pixel & 0x00ff_ffff).or_insert(0u32) += 1;
        }
        let nonblack = pixels.iter().filter(|p| *p & 0x00ff_ffff != 0).count();
        let common = counts
            .iter()
            .max_by_key(|(_, n)| **n)
            .map(|(colour, _)| *colour)
            .unwrap_or_default();
        Ok(Copied {
            copied,
            lines,
            nonblack,
            common,
        })
    }
}

/// Where a window is on the screen.
fn window_rect(window: HWND) -> RECT {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: any handle may be asked; a stale one leaves the rectangle empty.
    unsafe { GetWindowRect(window, &mut rect) };
    rect
}

/// The overlay's window procedure: it keeps where it is clicked and which keys it hears, and does
/// what any window does.
pub unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_LBUTTONDOWN {
        // The client area is the whole window: a popup without a frame.
        let x = (lparam & 0xffff) as i16 as i32;
        let y = ((lparam >> 16) & 0xffff) as i16 as i32;
        let rect = window_rect(window);
        capture().clicks.push((rect.left + x, rect.top + y));
    }
    if message == WM_KEYDOWN {
        capture().keys.push(wparam as u32);
    }
    // SAFETY: the arguments are the ones the window got.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The virtual screen: its left, top, width and height.
fn virtual_screen() -> (i32, i32, i32, i32) {
    // SAFETY: plain queries.
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Shows the overlay, with the mark when `mark`, and copies the screen from a thread of its own.
/// Called on the window thread, which the overlay then belongs to.
pub fn start(instance: HINSTANCE, mark: bool) -> Result<(), String> {
    if capture().overlay != 0 {
        return Err("a capture is open".into());
    }
    let (left, top, width, height) = virtual_screen();
    if width <= 0 || height <= 0 {
        return Err("no screen".into());
    }
    let (window_width, window_height) = (width + 2 * MARGIN, height + 2 * MARGIN);
    // SAFETY: the overlay is made and given its content on this thread; the DIB section holds
    // window_width * window_height pixels of 32 bits, all zero, transparent, but the mark's.
    let overlay = unsafe {
        let class = wide(CLASS);
        let title = wide("Capture");
        let overlay = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            left - MARGIN,
            top - MARGIN,
            window_width,
            window_height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if overlay.is_null() {
            return Err("the overlay could not be made".into());
        }
        let screen = GetDC(null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = window_width;
        info.bmiHeader.biHeight = -window_height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(memory, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if mark && !bits.is_null() {
            let pixels = std::slice::from_raw_parts_mut(
                bits.cast::<u32>(),
                (window_width * window_height) as usize,
            );
            for y in MARGIN + MARK_AT..MARGIN + MARK_AT + MARK_SIZE {
                for x in MARGIN + MARK_AT..MARGIN + MARK_AT + MARK_SIZE {
                    pixels[(y * window_width + x) as usize] = MARK;
                }
            }
        }
        let old = SelectObject(memory, bitmap);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let at = POINT {
            x: left - MARGIN,
            y: top - MARGIN,
        };
        let size = SIZE {
            cx: window_width,
            cy: window_height,
        };
        let origin = POINT { x: 0, y: 0 };
        UpdateLayeredWindow(
            overlay, screen, &at, &size, memory, &origin, 0, &blend, ULW_ALPHA,
        );
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        ShowWindow(overlay, SW_SHOW);
        overlay
    };
    {
        let mut capture = capture();
        capture.overlay = overlay as usize;
        capture.started = Some(Instant::now());
        capture.parts = None;
        capture.marked = None;
        capture.took_ms = 0;
        capture.clicks.clear();
        capture.keys.clear();
    }
    std::thread::spawn(move || {
        let started = Instant::now();
        let mut parts = Vec::new();
        for row in 0..PARTS {
            for column in 0..PARTS {
                let x = left + width * column / PARTS;
                let y = top + height * row / PARTS;
                let part_width = left + width * (column + 1) / PARTS - x;
                let part_height = top + height * (row + 1) / PARTS - y;
                let copied = copy_screen(x, y, part_width, part_height).unwrap_or(Copied {
                    copied: false,
                    lines: 0,
                    nonblack: 0,
                    common: 0,
                });
                parts.push(Part {
                    x,
                    y,
                    width: part_width,
                    height: part_height,
                    copied,
                });
            }
        }
        // The part the mark lies over, where the window drew it if it shows where it is.
        let marked = mark
            .then(|| copy_screen(left + MARK_AT, top + MARK_AT, MARK_SIZE, MARK_SIZE).ok())
            .flatten();
        let mut capture = capture();
        capture.took_ms = started.elapsed().as_millis();
        capture.marked = marked;
        capture.parts = Some(parts);
    });
    Ok(())
}

/// How far the capture got: whether the overlay shows, its X window, where it is, where it was
/// clicked and which keys it heard, whether the copy is done, how long it took, and each part, as
/// JSON.
pub fn result_json() -> String {
    let capture = capture();
    let overlay = capture.overlay as HWND;
    let rect = window_rect(overlay);
    let clicks = capture
        .clicks
        .iter()
        .map(|(x, y)| format!("[{x},{y}]"))
        .collect::<Vec<_>>()
        .join(",");
    let keys = capture
        .keys
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let x_window = if overlay.is_null() {
        0
    } else {
        let name = wide("__wine_x11_whole_window");
        // SAFETY: the property is read, by name, from the overlay, which this thread made.
        unsafe { GetPropW(overlay, name.as_ptr()) as usize }
    };
    let parts = capture
        .parts
        .as_ref()
        .map(|parts| {
            parts
                .iter()
                .map(|p| {
                    format!(
                        "{{\"x\":{},\"y\":{},\"width\":{},\"height\":{},\"copied\":{},\"lines\":{},\"nonblack\":{},\"common\":\"#{:06x}\"}}",
                        p.x,
                        p.y,
                        p.width,
                        p.height,
                        p.copied.copied,
                        p.copied.lines,
                        p.copied.nonblack,
                        p.copied.common
                    )
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    let marked = capture.marked.map_or_else(
        || "null".to_owned(),
        |m| {
            format!(
                "{{\"copied\":{},\"nonblack\":{},\"common\":\"#{:06x}\"}}",
                m.copied, m.nonblack, m.common
            )
        },
    );
    format!(
        "{{\"open\":{},\"x_window\":{x_window},\"window\":[{},{},{},{}],\"clicks\":[{clicks}],\"keys\":[{keys}],\"done\":{},\"took_ms\":{},\"parts\":[{parts}],\"mark\":{marked}}}",
        capture.overlay != 0,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        capture.parts.is_some(),
        capture.took_ms
    )
}

/// The overlay, while a capture is open; 0 otherwise.
pub fn overlay() -> usize {
    capture().overlay
}

/// Closes the overlay. Called on the window thread, which the overlay belongs to.
pub fn end() {
    let overlay = std::mem::take(&mut capture().overlay);
    if overlay != 0 {
        // SAFETY: the overlay belongs to this thread; no lock is held while it hears of its end.
        unsafe { DestroyWindow(overlay as HWND) };
    }
}
