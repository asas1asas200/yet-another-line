//! The X display as yal sees it: the client windows of the display with their Structural signals
//! (ADR 0006): process id, override-redirect, transient, mapped, place and size. A window's title
//! and pixels are never read here.
//!
//! Requests are sent in batches and their replies read afterwards, so a look at a display with a
//! hundred windows costs a few round trips, not hundreds: the Supervisor looks often.

use x11rb::connection::Connection;
use x11rb::cookie::Cookie;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState, Window as XId};
use x11rb::rust_connection::RustConnection;

/// How many levels below the root windows are looked for: a window manager's frame holds the
/// client window, and some frames are nested.
const DEPTH: usize = 3;

/// One client window, as the X server shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// The window's identifier.
    pub id: u32,
    /// `_NET_WM_PID`: the process that made it.
    pub pid: u32,
    /// Whether it bypasses the window manager.
    pub override_redirect: bool,
    /// Whether it has `WM_TRANSIENT_FOR`: it belongs to another window.
    pub transient: bool,
    /// Whether it is mapped: the application shows it. A window manager may still keep it out of
    /// sight, as i3 does with the windows of a workspace that is not shown.
    pub mapped: bool,
    /// Its place on the screen, inside its border.
    pub x: i32,
    /// See `x`.
    pub y: i32,
    /// Its size, borders excluded.
    pub width: u32,
    /// See `width`.
    pub height: u32,
}

/// A connection to the X display.
pub struct Display {
    conn: RustConnection,
    screen: usize,
    root: XId,
    pid_atom: u32,
    xembed_atom: u32,
}

/// One output's place on the X screen, as RandR names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    /// Where it starts on the screen.
    pub x: i32,
    /// See `x`.
    pub y: i32,
    /// Its size in pixels.
    pub width: u32,
    /// See `width`.
    pub height: u32,
}

impl std::fmt::Debug for Display {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Display").field("root", &self.root).finish()
    }
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("the X display: {e}")
}

impl Display {
    /// Connects to the display `DISPLAY` names.
    pub fn open() -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(failed)?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .ok_or_else(|| failed("no screen"))?
            .root;
        let intern = |name: &str| -> Result<u32, String> {
            Ok(conn
                .intern_atom(false, name.as_bytes())
                .map_err(failed)?
                .reply()
                .map_err(failed)?
                .atom)
        };
        let pid_atom = intern("_NET_WM_PID")?;
        let xembed_atom = intern("_XEMBED_INFO")?;
        Ok(Self {
            conn,
            screen,
            root,
            pid_atom,
            xembed_atom,
        })
    }

    /// The outputs of the screen, from RandR 1.5's monitors: one for each active output.
    pub fn monitors(&self) -> Result<Vec<Monitor>, String> {
        use x11rb::protocol::randr::ConnectionExt as _;
        let reply = self
            .conn
            .randr_get_monitors(self.root, true)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        Ok(reply
            .monitors
            .iter()
            .map(|m| Monitor {
                x: i32::from(m.x),
                y: i32::from(m.y),
                width: u32::from(m.width),
                height: u32::from(m.height),
            })
            .collect())
    }

    /// Whether a program owns the screen's system tray selection (`_NET_SYSTEM_TRAY_S<n>`): an
    /// XEmbed tray docks icons on this screen.
    pub fn tray_owned(&self) -> Result<bool, String> {
        let name = format!("_NET_SYSTEM_TRAY_S{}", self.screen);
        // An atom no program has made yet names a selection nobody owns; asking does not make it.
        let atom = self
            .conn
            .intern_atom(true, name.as_bytes())
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .atom;
        if atom == x11rb::NONE {
            return Ok(false);
        }
        let owner = self
            .conn
            .get_selection_owner(atom)
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .owner;
        Ok(owner != x11rb::NONE)
    }

    /// The size of the screen.
    pub fn screen_size(&self) -> (u32, u32) {
        let screen = self.conn.setup().roots.iter().find(|s| s.root == self.root);
        screen.map_or((0, 0), |s| {
            (u32::from(s.width_in_pixels), u32::from(s.height_in_pixels))
        })
    }

    /// Every window that names its process (`_NET_WM_PID`), except icons docked in a tray
    /// (`_XEMBED_INFO`), which are not windows of their own. A window that goes away while it is
    /// looked at is left out.
    pub fn windows(&self) -> Result<Vec<Window>, String> {
        let conn = &self.conn;
        // The tree, level by level.
        let mut all: Vec<XId> = Vec::new();
        let mut level = vec![self.root];
        for _ in 0..DEPTH + 1 {
            let cookies: Vec<_> = level
                .iter()
                .map(|w| conn.query_tree(*w))
                .collect::<Result<_, _>>()
                .map_err(failed)?;
            let mut next = Vec::new();
            for cookie in cookies {
                if let Ok(tree) = cookie.reply() {
                    next.extend(tree.children);
                }
            }
            all.extend(&next);
            level = next;
        }
        // Which name their process.
        let pids = card32_of(conn, &all, self.pid_atom, AtomEnum::CARDINAL.into())?;
        let named: Vec<(XId, u32)> = all
            .iter()
            .zip(pids)
            .filter_map(|(w, pid)| Some((*w, pid?)))
            .collect();
        let ids: Vec<XId> = named.iter().map(|(w, _)| *w).collect();
        let docked = exists_of(conn, &ids, self.xembed_atom)?;
        let transient = card32_of(
            conn,
            &ids,
            AtomEnum::WM_TRANSIENT_FOR.into(),
            AtomEnum::WINDOW.into(),
        )?;
        let attributes: Vec<_> = ids
            .iter()
            .map(|w| conn.get_window_attributes(*w))
            .collect::<Result<_, _>>()
            .map_err(failed)?;
        let geometry: Vec<_> = ids
            .iter()
            .map(|w| conn.get_geometry(*w))
            .collect::<Result<_, _>>()
            .map_err(failed)?;
        let places: Vec<_> = ids
            .iter()
            .map(|w| conn.translate_coordinates(*w, self.root, 0, 0))
            .collect::<Result<_, _>>()
            .map_err(failed)?;
        let mut found = Vec::new();
        for (i, (((attributes, geometry), place), (id, pid))) in attributes
            .into_iter()
            .zip(geometry)
            .zip(places)
            .zip(named)
            .enumerate()
        {
            let (Ok(attributes), Ok(geometry), Ok(place)) =
                (attributes.reply(), geometry.reply(), place.reply())
            else {
                continue;
            };
            if docked[i] {
                continue;
            }
            found.push(Window {
                id,
                pid,
                override_redirect: attributes.override_redirect,
                transient: transient[i].is_some_and(|w| w != 0),
                mapped: attributes.map_state != MapState::UNMAPPED,
                x: i32::from(place.dst_x),
                y: i32::from(place.dst_y),
                width: u32::from(geometry.width),
                height: u32::from(geometry.height),
            });
        }
        found.sort_by_key(|w| w.id);
        Ok(found)
    }
}

/// The first 32-bit value of a property of each window, `None` where it has none.
fn card32_of(
    conn: &RustConnection,
    windows: &[XId],
    property: u32,
    kind: u32,
) -> Result<Vec<Option<u32>>, String> {
    let cookies: Vec<Cookie<'_, RustConnection, _>> = windows
        .iter()
        .map(|w| conn.get_property(false, *w, property, kind, 0, 1))
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    Ok(cookies
        .into_iter()
        .map(|c| {
            c.reply()
                .ok()
                .and_then(|r| r.value32().and_then(|mut v| v.next()))
        })
        .collect())
}

/// Whether each window has a property, whatever its type.
fn exists_of(conn: &RustConnection, windows: &[XId], property: u32) -> Result<Vec<bool>, String> {
    let cookies: Vec<Cookie<'_, RustConnection, _>> = windows
        .iter()
        .map(|w| conn.get_property(false, *w, property, AtomEnum::ANY, 0, 0))
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    Ok(cookies
        .into_iter()
        .map(|c| {
            c.reply()
                .is_ok_and(|r| r.type_ != u32::from(AtomEnum::NONE))
        })
        .collect())
}
