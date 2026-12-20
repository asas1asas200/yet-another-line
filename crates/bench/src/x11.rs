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

/// The text the display's clipboard (`CLIPBOARD`) holds now, as a program pasting it gets it: its
/// owner is asked for it as UTF-8 and answers through a window of this connection's. `None` when
/// no program owns the clipboard, or the owner gives no text within `wait`.
pub fn clipboard_text(display: &str, wait: std::time::Duration) -> Result<Option<String>> {
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};
    let conn = connect(display)?;
    let screen = &conn.setup().roots[0];
    let window = conn.generate_id()?;
    conn.create_window(
        0,
        window,
        screen.root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )?;
    let clipboard = atom(&conn, "CLIPBOARD")?;
    let utf8 = atom(&conn, "UTF8_STRING")?;
    let property = atom(&conn, "YA_LINE_BENCH_CLIPBOARD")?;
    if conn.get_selection_owner(clipboard)?.reply()?.owner == x11rb::NONE {
        return Ok(None);
    }
    conn.convert_selection(window, clipboard, utf8, property, x11rb::CURRENT_TIME)?;
    conn.flush()?;
    let deadline = std::time::Instant::now() + wait;
    while std::time::Instant::now() < deadline {
        match conn.poll_for_event()? {
            Some(Event::SelectionNotify(notify)) if notify.requestor == window => {
                if notify.property == x11rb::NONE {
                    return Ok(None);
                }
                let reply = conn
                    .get_property(true, window, property, AtomEnum::ANY, 0, u32::MAX / 4)?
                    .reply()?;
                return Ok(Some(String::from_utf8_lossy(&reply.value).into_owned()));
            }
            Some(_) => {}
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    Ok(None)
}

/// Whether a client owns the selection of the display's screen named `prefix` and the screen's
/// number, such as a settings daemon's `_XSETTINGS_S0` or a tray's `_NET_SYSTEM_TRAY_S0`.
pub fn screen_selection_owned(display: &str, prefix: &str) -> Result<bool> {
    let (conn, screen) = x11rb::connect(Some(display))?;
    // An atom no program has made yet names a selection nobody owns; asking does not make it.
    let name = format!("{prefix}{screen}");
    let selection = conn.intern_atom(true, name.as_bytes())?.reply()?.atom;
    if selection == x11rb::NONE {
        return Ok(false);
    }
    Ok(conn.get_selection_owner(selection)?.reply()?.owner != x11rb::NONE)
}

/// Whether a window manager runs on the display, as EWMH tells it: the root window names a window
/// (`_NET_SUPPORTING_WM_CHECK`) that names itself in turn.
pub fn window_manager_runs(display: &str) -> Result<bool> {
    let (conn, screen) = x11rb::connect(Some(display))?;
    let root = conn.setup().roots[screen].root;
    let check = conn
        .intern_atom(true, b"_NET_SUPPORTING_WM_CHECK")?
        .reply()?
        .atom;
    if check == x11rb::NONE {
        return Ok(false);
    }
    let named = |window| -> Result<Option<u32>> {
        let reply = conn
            .get_property(false, window, check, AtomEnum::WINDOW, 0, 1)?
            .reply()?;
        Ok(reply.value32().and_then(|mut v| v.next()))
    };
    let Some(wm) = named(root)? else {
        return Ok(false);
    };
    Ok(named(wm).ok().flatten() == Some(wm))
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

/// What happened to files dropped onto a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dropped {
    /// Whether the window said, while the files were over it, that it would take them.
    pub accepted: bool,
    /// Whether it said, after the drop, that it took them.
    pub finished: bool,
}

/// Drags the files of `uris` (`file://` addresses) from a source of the test's own onto the
/// window `target` at `(x, y)` on the screen and drops them there, as a file manager does through
/// the XDND protocol (version 5): the window asks for the files' addresses as `text/uri-list`.
/// As a file manager's drag does while the pointer moves, it says where the files are again, a
/// pixel further right each time, until the window takes them, five times at most: Wine asks a
/// window's OLE drop target as the files enter (`DragEnter`), but takes its answer only from the
/// next position on (`DragOver`), so one position alone is refused by every window but one that
/// takes `WM_DROPFILES`.
pub fn drop_files(
    display: &str,
    target: Window,
    (x, y): (i32, i32),
    uris: &[String],
) -> Result<Dropped> {
    use std::time::{Duration, Instant};
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        ClientMessageEvent, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
        SelectionNotifyEvent, WindowClass,
    };
    use x11rb::wrapper::ConnectionExt as _;

    let conn = connect(display)?;
    let root = conn.setup().roots[0].root;
    let names = [
        "XdndAware",
        "XdndEnter",
        "XdndPosition",
        "XdndStatus",
        "XdndLeave",
        "XdndDrop",
        "XdndFinished",
        "XdndSelection",
        "XdndActionCopy",
        "text/uri-list",
    ];
    let mut atoms = std::collections::HashMap::new();
    for name in names {
        atoms.insert(name, atom(&conn, name)?);
    }
    // The protocol's version is the lower of the target's and this source's, 5.
    let Some(aware) = card32(&conn, target, atoms["XdndAware"], AtomEnum::ATOM.into())? else {
        return err("the window takes no drops: it has no XdndAware");
    };
    let version = aware.min(5);
    let source = conn.generate_id()?;
    conn.create_window(
        0,
        source,
        root,
        -10,
        -10,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )?;
    conn.set_selection_owner(source, atoms["XdndSelection"], x11rb::CURRENT_TIME)?;
    let send = |kind: &str, data: [u32; 5]| -> Result<()> {
        let event = ClientMessageEvent::new(32, target, atoms[kind], data);
        conn.send_event(false, target, EventMask::NO_EVENT, event)?;
        conn.flush()?;
        Ok(())
    };
    let position = |step: i32| (((x + step).max(0) as u32) << 16) | (y.max(0) as u32 & 0xFFFF);
    send(
        "XdndEnter",
        [source, version << 24, atoms["text/uri-list"], 0, 0],
    )?;
    let at = |step: i32| -> Result<()> {
        send(
            "XdndPosition",
            [
                source,
                0,
                position(step),
                x11rb::CURRENT_TIME,
                atoms["XdndActionCopy"],
            ],
        )
    };
    const POSITIONS: i32 = 5;
    let mut positions = 1;
    at(0)?;
    let list: String = uris.iter().map(|u| format!("{u}\r\n")).collect();
    let mut dropped = Dropped {
        accepted: false,
        finished: false,
    };
    let mut asked_to_drop = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !dropped.finished {
        let Some(event) = conn.poll_for_event()? else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        match event {
            Event::ClientMessage(message) if message.type_ == atoms["XdndStatus"] => {
                let data = message.data.as_data32();
                dropped.accepted = data[1] & 1 == 1;
                if !asked_to_drop {
                    if dropped.accepted {
                        asked_to_drop = true;
                        send("XdndDrop", [source, 0, x11rb::CURRENT_TIME, 0, 0])?;
                    } else if positions < POSITIONS {
                        at(positions)?;
                        positions += 1;
                    } else {
                        break;
                    }
                }
            }
            Event::ClientMessage(message) if message.type_ == atoms["XdndFinished"] => {
                dropped.finished = message.data.as_data32()[1] & 1 == 1;
                break;
            }
            Event::SelectionRequest(request) if request.selection == atoms["XdndSelection"] => {
                let property = if request.target == atoms["text/uri-list"] {
                    let property = if request.property == x11rb::NONE {
                        request.target
                    } else {
                        request.property
                    };
                    conn.change_property8(
                        PropMode::REPLACE,
                        request.requestor,
                        property,
                        atoms["text/uri-list"],
                        list.as_bytes(),
                    )?;
                    property
                } else {
                    x11rb::NONE
                };
                let notify = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: request.time,
                    requestor: request.requestor,
                    selection: request.selection,
                    target: request.target,
                    property,
                };
                conn.send_event(false, request.requestor, EventMask::NO_EVENT, notify)?;
                conn.flush()?;
            }
            _ => {}
        }
    }
    // A drop refused, or one that did not finish in time, is left: the target forgets it.
    if !dropped.accepted || !asked_to_drop {
        let _ = send("XdndLeave", [source, 0, 0, 0, 0]);
    }
    let _ = conn.destroy_window(source);
    let _ = conn.flush();
    Ok(dropped)
}

/// The clipboard as a client of the test's own holds it, from `copy_files` or `copy_text`, until
/// this is dropped or another client takes the clipboard.
#[derive(Debug)]
pub struct Copied {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<Vec<String>>>>,
}

impl Copied {
    /// Whether another client took the clipboard.
    pub fn lost(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(std::thread::JoinHandle::is_finished)
    }

    /// Gives the clipboard up; says which targets were asked for while it was held, in order.
    pub fn asked(mut self) -> Result<Vec<String>> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        match self.thread.take().map(std::thread::JoinHandle::join) {
            Some(Ok(asked)) => asked,
            Some(Err(_)) => err("the clipboard's owner ended with a panic"),
            None => Ok(Vec::new()),
        }
    }
}

impl Drop for Copied {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Copies the files of `uris` (`file://` addresses) to the clipboard as a file manager's Ctrl+C
/// does, Nautilus's, Thunar's or Dolphin's: the clipboard offers them as `text/uri-list` (a line
/// each, ended by CR LF), as `x-special/gnome-copied-files` (`copy`, then a line each) and as their
/// addresses for text, `UTF8_STRING` and `STRING`, besides `TARGETS` and `TIMESTAMP`.
pub fn copy_files(display: &str, uris: &[String]) -> Result<Copied> {
    let list: String = uris.iter().map(|u| format!("{u}\r\n")).collect();
    let gnome = format!("copy\n{}", uris.join("\n"));
    let text = uris.join("\n");
    own_clipboard(
        display,
        vec![
            ("x-special/gnome-copied-files", gnome.into_bytes()),
            ("text/uri-list", list.into_bytes()),
            ("UTF8_STRING", text.clone().into_bytes()),
            ("STRING", text.into_bytes()),
        ],
    )
}

/// Copies `text` to the clipboard as a text editor does: `UTF8_STRING` and `STRING`, besides
/// `TARGETS` and `TIMESTAMP`.
pub fn copy_text(display: &str, text: &str) -> Result<Copied> {
    own_clipboard(
        display,
        vec![
            ("UTF8_STRING", text.as_bytes().to_vec()),
            ("STRING", text.as_bytes().to_vec()),
        ],
    )
}

/// Owns the clipboard with what `offers` names, each target with its bytes, and answers every
/// request for them from a thread of its own until the `Copied` it gives is dropped or another
/// client takes the clipboard.
fn own_clipboard(display: &str, offers: Vec<(&str, Vec<u8>)>) -> Result<Copied> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
        WindowClass,
    };
    use x11rb::wrapper::ConnectionExt as _;

    let conn = connect(display)?;
    let root = conn.setup().roots[0].root;
    let window = conn.generate_id()?;
    conn.create_window(
        0,
        window,
        root,
        -10,
        -10,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )?;
    let clipboard = atom(&conn, "CLIPBOARD")?;
    let targets = atom(&conn, "TARGETS")?;
    let timestamp = atom(&conn, "TIMESTAMP")?;
    let mut names = std::collections::HashMap::new();
    let mut data = Vec::new();
    for (name, bytes) in offers {
        let target = atom(&conn, name)?;
        names.insert(target, name.to_owned());
        data.push((target, bytes));
    }
    names.insert(targets, "TARGETS".to_owned());
    names.insert(timestamp, "TIMESTAMP".to_owned());
    conn.set_selection_owner(window, clipboard, x11rb::CURRENT_TIME)?;
    if conn.get_selection_owner(clipboard)?.reply()?.owner != window {
        return err("the clipboard could not be owned");
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = Arc::clone(&stop);
    let thread = std::thread::spawn(move || -> Result<Vec<String>> {
        let mut asked = Vec::new();
        while !stopping.load(Ordering::SeqCst) {
            let Some(event) = conn.poll_for_event()? else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            let request = match event {
                Event::SelectionRequest(request) if request.selection == clipboard => request,
                Event::SelectionClear(_) => break,
                _ => continue,
            };
            asked.push(
                names
                    .get(&request.target)
                    .cloned()
                    .unwrap_or_else(|| format!("#{}", request.target)),
            );
            let property = if request.property == x11rb::NONE {
                request.target
            } else {
                request.property
            };
            let answered = if request.target == targets {
                let mut offered = vec![targets, timestamp];
                offered.extend(data.iter().map(|(target, _)| *target));
                conn.change_property32(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    AtomEnum::ATOM,
                    &offered,
                )?;
                true
            } else if request.target == timestamp {
                conn.change_property32(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    AtomEnum::INTEGER,
                    &[0],
                )?;
                true
            } else if let Some((target, bytes)) = data.iter().find(|(t, _)| *t == request.target) {
                conn.change_property8(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    *target,
                    bytes,
                )?;
                true
            } else {
                false
            };
            let notify = SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: request.time,
                requestor: request.requestor,
                selection: request.selection,
                target: request.target,
                property: if answered { property } else { x11rb::NONE },
            };
            conn.send_event(false, request.requestor, EventMask::NO_EVENT, notify)?;
            conn.flush()?;
        }
        let _ = conn.destroy_window(window);
        let _ = conn.flush();
        Ok(asked)
    });
    Ok(Copied {
        stop,
        thread: Some(thread),
    })
}
