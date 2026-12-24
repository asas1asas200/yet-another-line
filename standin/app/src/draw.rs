//! The Stand-in's pictures, drawn at run time so it carries no artwork: the tray icon in its two
//! states, the translucent edges of Shadow windows, and the list; and how large its windows are.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetDeviceCaps, HBITMAP, LOGPIXELSY, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, HICON, ICONINFO, ULW_ALPHA, UpdateLayeredWindow,
};

/// The colour of the icon's disc: teal, as in ya-line's own colours.
const TEAL: (u8, u8, u8) = (0x00, 0x89, 0x7b);
/// The colour of the icon no rule of the Stand-in's profile knows.
const GREY: (u8, u8, u8) = (0x9e, 0x9e, 0x9e);
/// The colour of the unread dot.
pub const RED: (u8, u8, u8) = (0xe5, 0x39, 0x35);
/// How dark a Shadow window is where it meets its window, out of 255.
const SHADOW_ALPHA: u32 = 72;
/// The colour of the list, opaque, `0xAARRGGBB`.
const LIST: u32 = 0xff40_4040;

/// The DPI Windows has the program draw at, once it is DPI-aware: the Prefix's.
pub fn dpi() -> i32 {
    // SAFETY: the screen's device context is released right after.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
        ReleaseDC(std::ptr::null_mut(), screen);
        dpi
    }
}

/// As many pixels at that DPI as `pixels` are at 96, to the nearest one: how large a window opens,
/// as LINE's grow with the DPI.
pub fn scaled(pixels: i32) -> i32 {
    (pixels * dpi() + 48) / 96
}

/// A 32-bit top-down bitmap whose pixels can be written: premultiplied 0xAARRGGBB.
struct Dib {
    bitmap: HBITMAP,
    pixels: *mut u32,
    width: i32,
    height: i32,
}

impl Dib {
    fn new(width: i32, height: i32) -> Option<Self> {
        // SAFETY: an all-zero BITMAPINFO is a valid value of the plain C structure.
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: a zero-filled header with the fields above describes a 32-bit DIB; `bits`
        // receives its pixels.
        let bitmap = unsafe {
            CreateDIBSection(
                std::ptr::null_mut(),
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            )
        };
        (!bitmap.is_null() && !bits.is_null()).then_some(Self {
            bitmap,
            pixels: bits.cast(),
            width,
            height,
        })
    }

    fn set(&mut self, x: i32, y: i32, argb: u32) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            // SAFETY: the index lies inside the width * height pixels the DIB owns.
            unsafe { *self.pixels.add((y * self.width + x) as usize) = argb };
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: the bitmap was created by this value and is deleted once.
        unsafe { DeleteObject(self.bitmap) };
    }
}

fn premultiplied((r, g, b): (u8, u8, u8), alpha: u32) -> u32 {
    let scale = |c: u8| u32::from(c) * alpha / 255;
    (alpha << 24) | (scale(r) << 16) | (scale(g) << 8) | scale(b)
}

/// Draws a disc with a soft edge.
fn disc(dib: &mut Dib, cx: f32, cy: f32, radius: f32, colour: (u8, u8, u8)) {
    for y in 0..dib.height {
        for x in 0..dib.width {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let coverage = (radius + 0.5 - d).clamp(0.0, 1.0);
            if coverage > 0.0 {
                dib.set(x, y, premultiplied(colour, (coverage * 255.0) as u32));
            }
        }
    }
}

/// What the tray icon shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// A teal disc: nothing is unread.
    Idle,
    /// The teal disc with a red dot at the top right: something is unread.
    Unread,
    /// A grey disc, which no rule of the Stand-in's profile knows, as an application's icon
    /// after an update that changed it.
    Other,
}

impl Look {
    /// Every look, in the order the icons are made.
    pub const ALL: [Look; 3] = [Look::Idle, Look::Unread, Look::Other];

    /// Its place in [`Look::ALL`], and in the icons made in that order.
    pub fn index(self) -> usize {
        match self {
            Look::Idle => 0,
            Look::Unread => 1,
            Look::Other => 2,
        }
    }

    /// Its name, as the `tray` command and the state answer use it.
    pub fn name(self) -> &'static str {
        match self {
            Look::Idle => "idle",
            Look::Unread => "unread",
            Look::Other => "other",
        }
    }
}

/// The tray icon in one of its looks.
pub fn tray_icon(look: Look) -> HICON {
    const SIZE: i32 = 32;
    let Some(mut colour) = Dib::new(SIZE, SIZE) else {
        return std::ptr::null_mut();
    };
    disc(
        &mut colour,
        16.0,
        16.0,
        13.0,
        if look == Look::Other { GREY } else { TEAL },
    );
    if look == Look::Unread {
        disc(&mut colour, 24.0, 8.0, 7.5, (0xff, 0xff, 0xff));
        disc(&mut colour, 24.0, 8.0, 6.0, RED);
    }
    let mask_bits = vec![0u8; (SIZE * SIZE / 8) as usize];
    // SAFETY: a 1-bit bitmap of SIZE x SIZE takes SIZE * SIZE / 8 bytes, all given.
    let mask = unsafe { CreateBitmap(SIZE, SIZE, 1, 1, mask_bits.as_ptr().cast()) };
    let info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: colour.bitmap,
    };
    // SAFETY: both bitmaps are valid; the icon copies them.
    let icon = unsafe { CreateIconIndirect(&info) };
    // SAFETY: the mask was created above and is no longer used.
    unsafe { DeleteObject(mask) };
    icon
}

/// Which edge of its window a Shadow window lies along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

/// Paints a Shadow window at `(x, y)` with size `(w, h)`: darkest where it meets its window.
pub fn shadow(window: HWND, side: Side, x: i32, y: i32, w: i32, h: i32) {
    let Some(mut dib) = Dib::new(w.max(1), h.max(1)) else {
        return;
    };
    for py in 0..dib.height {
        for px in 0..dib.width {
            // Distance from the outer edge, 0 to 1: 1 is next to the window.
            let near = match side {
                Side::Left => (px + 1) as f32 / w as f32,
                Side::Right => (w - px) as f32 / w as f32,
                Side::Top => (py + 1) as f32 / h as f32,
                Side::Bottom => (h - py) as f32 / h as f32,
            };
            let alpha = (near * near * SHADOW_ALPHA as f32) as u32;
            dib.set(px, py, alpha << 24);
        }
    }
    update_layered(window, &dib, x, y);
}

/// Paints the list at `(x, y)` with size `(w, h)`, its margin included, which is `margin` wide: the
/// outer half of the margin wholly transparent, the list's shadow in the inner one.
pub fn list(window: HWND, x: i32, y: i32, w: i32, h: i32, margin: i32) {
    let Some(mut dib) = Dib::new(w.max(1), h.max(1)) else {
        return;
    };
    for py in 0..dib.height {
        for px in 0..dib.width {
            let from_edge = px.min(py).min(w - 1 - px).min(h - 1 - py);
            let argb = match from_edge {
                d if d >= margin => LIST,
                d if d >= margin / 2 => SHADOW_ALPHA << 24,
                _ => 0,
            };
            dib.set(px, py, argb);
        }
    }
    update_layered(window, &dib, x, y);
}

/// Gives a layered window the pixels of `dib` and places it at `(x, y)`.
fn update_layered(window: HWND, dib: &Dib, x: i32, y: i32) {
    let (w, h) = (dib.width, dib.height);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: the screen DC and a memory DC with the DIB selected are released below; every
    // pointer passed refers to a local that outlives the call.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let old = SelectObject(memory, dib.bitmap);
        UpdateLayeredWindow(
            window,
            screen,
            &POINT { x, y },
            &SIZE { cx: w, cy: h },
            memory,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        );
        SelectObject(memory, old);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
}
