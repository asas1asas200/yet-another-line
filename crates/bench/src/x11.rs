//! Looking at a Bench's X display from a test: the windows of its clients with their Structural
//! signals (ADR 0006), never their titles, and the pixels of one window, for tray icons.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat, MapState, Window};
use x11rb::rust_connection::RustConnection;

use crate::error::{Result, err};

/// One client window, as the X server shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XWindow {
    /// The window's identifier.
    pub id: u32,
    /// `_NET_WM_PID`, when the client set it.
    pub pid: Option<u32>,
    /// The class part of `WM_CLASS`; Wine sets it to the program's file name.
    pub class: Option<String>,
    /// Whether it bypasses the window manager.
    pub override_redirect: bool,
    /// Whether it is mapped and every one of its ancestors too.
    pub viewable: bool,
    /// Its place on the screen, inside its border, and its size, borders excluded.
    pub x: i32,
    /// See `x`.
    pub y: i32,
    /// See `x`.
    pub width: u32,
    /// See `x`.
    pub height: u32,
    /// `WM_TRANSIENT_FOR`: the window it belongs to.
    pub transient_for: Option<u32>,
    /// The first entry of `_NET_WM_WINDOW_TYPE`, such as `_NET_WM_WINDOW_TYPE_DIALOG`.
    pub window_type: Option<String>,
}

impl XWindow {
    /// Whether any part of it lies on a screen of `width` by `height` pixels.
    pub fn on_screen(&self, (width, height): (u32, u32)) -> bool {
        self.x < width as i32
            && self.y < height as i32
            && self.x + self.width as i32 > 0
            && self.y + self.height as i32 > 0
    }
}

/// A window's pixels, row by row, as red, green and blue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height` pixels.
    pub rgb: Vec<(u8, u8, u8)>,
}

fn connect(display: &str) -> Result<RustConnection> {
    let (conn, _) = x11rb::connect(Some(display))?;
    Ok(conn)
}

fn atom(conn: &RustConnection, name: &str) -> Result<u32> {
    Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

fn card32(conn: &RustConnection, window: Window, property: u32, kind: u32) -> Result<Option<u32>> {
    let reply = conn
        .get_property(false, window, property, kind, 0, 1)?
        .reply()?;
    Ok(reply.value32().and_then(|mut v| v.next()))
}

/// The size of the display's first screen.
pub fn screen_size(display: &str) -> Result<(u32, u32)> {
    let conn = connect(display)?;
    let screen = &conn.setup().roots[0];
    Ok((
        u32::from(screen.width_in_pixels),
        u32::from(screen.height_in_pixels),
    ))
}

/// Every window on the display, three levels deep, that carries `WM_CLASS` or `_NET_WM_PID`:
/// client windows, including those a window manager put inside its frames, and frames that carry
/// a class of their own (i3's are `i3-frame`).
pub fn windows(display: &str) -> Result<Vec<XWindow>> {
    let conn = connect(display)?;
    let root = conn.setup().roots[0].root;
    let pid_atom = atom(&conn, "_NET_WM_PID")?;
    let type_atom = atom(&conn, "_NET_WM_WINDOW_TYPE")?;
    let mut found = Vec::new();
    let mut pending: Vec<(Window, u32)> = conn
        .query_tree(root)?
        .reply()?
        .children
        .into_iter()
        .map(|w| (w, 0))
        .collect();
    while let Some((window, depth)) = pending.pop() {
        // A window manager's frame holds the client window; look below every window, a few
        // levels deep.
        if depth < 3
            && let Ok(Ok(tree)) = conn.query_tree(window).map(|t| t.reply())
        {
            pending.extend(tree.children.into_iter().map(|w| (w, depth + 1)));
        }
        // A window can disappear while it is looked at; that is not an error.
        let Ok(Ok(class_reply)) = conn
            .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .map(|c| c.reply())
        else {
            continue;
        };
        let pid = card32(&conn, window, pid_atom, AtomEnum::CARDINAL.into()).unwrap_or(None);
        if class_reply.value.is_empty() && pid.is_none() {
            continue;
        }
        let Ok(Ok(attributes)) = conn.get_window_attributes(window).map(|a| a.reply()) else {
            continue;
        };
        let Ok(Ok(geometry)) = conn.get_geometry(window).map(|g| g.reply()) else {
            continue;
        };
        let Ok(Ok(place)) = conn
            .translate_coordinates(window, root, 0, 0)
            .map(|t| t.reply())
        else {
            continue;
        };
        let class = class_reply
            .value
            .split(|b| *b == 0)
            .nth(1)
            .map(|c| String::from_utf8_lossy(c).into_owned());
        let transient_for = card32(
            &conn,
            window,
            AtomEnum::WM_TRANSIENT_FOR.into(),
            AtomEnum::WINDOW.into(),
        )
        .unwrap_or(None)
        .filter(|w| *w != 0);
        let window_type = match card32(&conn, window, type_atom, AtomEnum::ATOM.into()) {
            Ok(Some(kind)) => conn
                .get_atom_name(kind)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|n| String::from_utf8_lossy(&n.name).into_owned()),
            _ => None,
        };
        found.push(XWindow {
            id: window,
            pid,
            class,
            override_redirect: attributes.override_redirect,
            viewable: attributes.map_state == MapState::VIEWABLE,
            x: i32::from(place.dst_x),
            y: i32::from(place.dst_y),
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
            transient_for,
            window_type,
        });
    }
    found.sort_by_key(|w| w.id);
    Ok(found)
}

/// The pixels of a mapped window, as the X server holds them.
pub fn pixels(display: &str, window: u32) -> Result<Pixels> {
    let conn = connect(display)?;
    let geometry = conn.get_geometry(window)?.reply()?;
    let (width, height) = (geometry.width, geometry.height);
    let image = conn
        .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, !0)?
        .reply()?;
    if image.depth != 24 && image.depth != 32 {
        return err(format!("window {window} has depth {}", image.depth));
    }
    // 24- and 32-bit Z-pixmaps are four bytes a pixel, blue first, on every server this runs on.
    let rgb = image
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| (p[2], p[1], p[0]))
        .collect::<Vec<_>>();
    if rgb.len() != usize::from(width) * usize::from(height) {
        return err(format!("window {window} gave {} pixels", rgb.len()));
    }
    Ok(Pixels {
        width: u32::from(width),
        height: u32::from(height),
        rgb,
    })
}
