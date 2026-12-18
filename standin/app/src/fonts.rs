//! What the Stand-in sees of the fonts (ticket 23): the families Windows lists, how a text in
//! each language ya-line sees to draws in the Windows font an application of that language asks
//! for, and which TrueType families give no outline metrics, which is what crashes a Qt application
//! such as LINE (Wine bug 53795). The same answers come from the control interface (`fonts`,
//! `glyphs`, `outline-failures`) and from `stand-in.exe --fonts FILE`, which writes them to a file
//! and ends without opening a window, so that a test can ask outside a Session.

use std::mem::zeroed;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    CreateFontIndirectW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    EnumFontFamiliesExW, ExtTextOutW, GDI_ERROR, GdiFlush, GetFontData, GetOutlineTextMetricsW,
    GetTextFaceW, GetTextMetricsW, HBITMAP, HDC, HGDIOBJ, LOGFONTW, NONANTIALIASED_QUALITY, PatBlt,
    SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TMPF_TRUETYPE, TRANSPARENT,
    TRUETYPE_FONTTYPE, WHITENESS,
};

use crate::control::quote;

/// For each language: its tag, the Windows font an application of it asks for, and a text in it.
/// Emoji are drawn from the Basic Multilingual Plane, which plain text output draws a character at
/// a time.
pub const SAMPLES: &[(&str, &str, &str)] = &[
    ("zh-tw", "Microsoft JhengHei UI", "繁體中文測試"),
    ("zh-cn", "Microsoft YaHei UI", "简体中文测试"),
    ("ja", "Yu Gothic UI", "日本語のテスト"),
    ("ko", "Malgun Gothic", "한국어시험"),
    ("th", "Leelawadee UI", "ภาษาไทย"),
    ("emoji", "Segoe UI Emoji", "☺❤☀⭐✨"),
];

/// A code point that no font has: drawn, it shows a font's missing-glyph shape.
const UNASSIGNED: u16 = 0x0378;

/// The side of the square a character is drawn in, in pixels.
const SIZE: i32 = 64;

/// A memory device context with a 32-bit bitmap selected, freed when dropped.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u32,
}

impl Canvas {
    fn new() -> Option<Self> {
        // SAFETY: every call follows its contract; the bitmap stays selected while drawn into.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0);
            Some(Self {
                dc,
                bitmap,
                old,
                pixels: bits.cast(),
            })
        }
    }

    /// Draws `text` in the selected font on white and gives the pixels.
    fn draw(&self, text: &[u16]) -> Vec<u32> {
        // SAFETY: the bitmap is SIZE by SIZE 32-bit pixels and stays selected meanwhile.
        unsafe {
            PatBlt(self.dc, 0, 0, SIZE, SIZE, WHITENESS);
            ExtTextOutW(
                self.dc,
                4,
                4,
                0,
                null(),
                text.as_ptr(),
                text.len() as u32,
                null(),
            );
            GdiFlush();
            std::slice::from_raw_parts(self.pixels, (SIZE * SIZE) as usize).to_vec()
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: the objects were made by `new` and are freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// A font of the family `face`, `height` pixels high, drawn without smoothing so that equal
/// shapes give equal pixels.
fn font(face: &str, height: i32) -> windows_sys::Win32::Graphics::Gdi::HFONT {
    // SAFETY: an all-zero LOGFONTW is a valid value of the plain C structure.
    let mut logfont: LOGFONTW = unsafe { zeroed() };
    logfont.lfHeight = -height;
    logfont.lfWeight = 400;
    logfont.lfCharSet = DEFAULT_CHARSET;
    logfont.lfQuality = NONANTIALIASED_QUALITY;
    for (slot, unit) in logfont
        .lfFaceName
        .iter_mut()
        .zip(face.encode_utf16().take(31))
    {
        *slot = unit;
    }
    // SAFETY: the structure is complete.
    unsafe { CreateFontIndirectW(&logfont) }
}

/// How `sample` draws in the font Windows gives for `face`: the face it gave, and how many of the
/// sample's characters drew as that font's missing-glyph shape or as nothing.
pub fn glyphs(face: &str, sample: &str) -> Option<(String, usize)> {
    let canvas = Canvas::new()?;
    let font = font(face, 40);
    // SAFETY: the font is selected while drawn with, and freed after.
    unsafe {
        let old = SelectObject(canvas.dc, font);
        let mut name = [0u16; 64];
        GetTextFaceW(canvas.dc, name.len() as i32, name.as_mut_ptr());
        let length = name.iter().position(|u| *u == 0).unwrap_or(name.len());
        let given = String::from_utf16_lossy(&name[..length]);
        let missing = canvas.draw(&[UNASSIGNED]);
        let mut boxes = 0;
        for c in sample.chars() {
            let mut units = [0u16; 2];
            let drawn = canvas.draw(c.encode_utf16(&mut units));
            let blank = drawn.iter().all(|p| p & 0x00FF_FFFF == 0x00FF_FFFF);
            if blank || drawn == missing {
                boxes += 1;
            }
        }
        SelectObject(canvas.dc, old);
        DeleteObject(font);
        Some((given, boxes))
    }
}

/// The font families Windows lists, by name, each once, with whether it is TrueType; vertical
/// variants (`@` and a name) left out.
pub fn families() -> Vec<(String, bool)> {
    unsafe extern "system" fn each(
        logfont: *const LOGFONTW,
        _metrics: *const TEXTMETRICW,
        kind: u32,
        data: LPARAM,
    ) -> i32 {
        // SAFETY: `data` is the list `families` passed, and Windows hands a valid LOGFONTW.
        let (list, face) = unsafe {
            (
                &mut *(data as *mut Vec<(String, bool)>),
                &(*logfont).lfFaceName,
            )
        };
        let length = face.iter().position(|u| *u == 0).unwrap_or(face.len());
        let name = String::from_utf16_lossy(&face[..length]);
        if !name.is_empty() && !name.starts_with('@') && !list.iter().any(|(n, _)| *n == name) {
            list.push((name, kind & TRUETYPE_FONTTYPE != 0));
        }
        1
    }
    let mut list: Vec<(String, bool)> = Vec::new();
    // SAFETY: the callback runs during the call only, with the list it is given.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut logfont: LOGFONTW = zeroed();
        logfont.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesExW(dc, &logfont, Some(each), &raw mut list as LPARAM, 0);
        DeleteDC(dc);
    }
    list.sort();
    list
}

/// The `cmap` table's tag, as `GetFontData` takes it.
const CMAP: u32 = u32::from_le_bytes(*b"cmap");

/// The families Qt takes for outline fonts and for which Windows gives no outline metrics. Qt's
/// Windows font engine takes a face for TrueType when Windows says so or when the face has a
/// `cmap` table, and then asks for its outline metrics without looking at the answer: a colour
/// emoji font made of bitmaps has a `cmap` table, Windows calls it a raster font and gives it no
/// outline metrics, and Qt crashes on it (Wine bug 53795).
pub fn outline_failures() -> Vec<String> {
    let Some(canvas) = Canvas::new() else {
        return Vec::new();
    };
    let mut failures = Vec::new();
    for (name, _) in families() {
        let font = font(&name, 16);
        // SAFETY: the font is selected while asked about, and freed after; the metrics are
        // written into a structure of their own size.
        unsafe {
            let old = SelectObject(canvas.dc, font);
            let mut metrics: TEXTMETRICW = zeroed();
            let truetype = GetTextMetricsW(canvas.dc, &mut metrics) != 0
                && u32::from(metrics.tmPitchAndFamily) & u32::from(TMPF_TRUETYPE) != 0;
            // `GDI_ERROR`, as the unsigned number GetFontData answers with.
            let has_cmap = GetFontData(canvas.dc, CMAP, 0, null_mut(), 0) != GDI_ERROR as u32;
            if (truetype || has_cmap) && GetOutlineTextMetricsW(canvas.dc, 0, null_mut()) == 0 {
                failures.push(name);
            }
            SelectObject(canvas.dc, old);
            DeleteObject(font);
        }
    }
    failures
}

fn names_json(names: impl IntoIterator<Item = String>) -> String {
    let quoted: Vec<String> = names.into_iter().map(|n| quote(&n)).collect();
    format!("[{}]", quoted.join(","))
}

/// The families Windows lists, as a JSON list.
pub fn families_json() -> String {
    names_json(families().into_iter().map(|(name, _)| name))
}

/// The TrueType families without outline metrics, as a JSON list.
pub fn outline_failures_json() -> String {
    names_json(outline_failures())
}

/// For each sample, as a JSON object by language: the face Windows gave and how many characters
/// drew as missing.
pub fn glyphs_json() -> String {
    let parts: Vec<String> = SAMPLES
        .iter()
        .map(|(language, face, sample)| {
            let (given, boxes) = glyphs(face, sample).unwrap_or_default();
            format!(
                "{}:{{\"face\":{},\"missing\":{boxes}}}",
                quote(language),
                quote(&given)
            )
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}

/// The answers of `fonts`, `outline-failures` and `glyphs` in one JSON object, for `--fonts FILE`.
pub fn report() -> String {
    format!(
        "{{\"families\":{},\"outline_failures\":{},\"glyphs\":{}}}",
        families_json(),
        outline_failures_json(),
        glyphs_json()
    )
}
