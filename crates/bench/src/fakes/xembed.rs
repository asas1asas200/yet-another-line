//! A fake XEmbed tray: it takes the `_NET_SYSTEM_TRAY_S<screen>` selection, docks every icon that
//! asks, and records docks and undocks. Docked icons are in the tray's save-set, so when the tray
//! stops, as a panel that exits does, the X server hands them back to the root window instead of
//! destroying them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::json;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux,
    EventMask, PropMode, SetMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use crate::error::{Result, err};
use crate::record::Recorder;

const REQUEST_DOCK: u32 = 0;
const XEMBED_EMBEDDED_NOTIFY: u32 = 0;
const ICON_SIZE: u16 = 24;

struct Atoms {
    selection: u32,
    opcode: u32,
    manager: u32,
    xembed: u32,
    orientation: u32,
    visual: u32,
    pid: u32,
}

fn intern(conn: &RustConnection, name: &str) -> Result<u32> {
    Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

/// The server's time now: append nothing to a property of `window` and read the time of the
/// resulting `PropertyNotify`. The window must select property changes.
fn server_time(conn: &RustConnection, window: Window, property: u32) -> Result<u32> {
    conn.change_property32(PropMode::APPEND, window, property, AtomEnum::CARDINAL, &[])?;
    conn.flush()?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        match conn.poll_for_event()? {
            Some(Event::PropertyNotify(ev)) if ev.window == window => return Ok(ev.time),
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    err("the X server did not report the time")
}

/// The running fake tray.
#[derive(Debug)]
pub struct XEmbedTray {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// The display, the selection and the window that holds it: a stop waits until the server
    /// has given the selection up.
    display: String,
    selection: u32,
    manager: Window,
}

impl XEmbedTray {
    /// Takes the tray selection on `display`. Fails when another tray already holds it.
    pub fn start(display: &str, recorder: Recorder) -> Result<Self> {
        Self::start_with(display, recorder, false)
    }

    /// Takes the tray selection on `display` from the tray that holds it, if one does, as a
    /// panel that starts after another tray does.
    pub fn take_over(display: &str, recorder: Recorder) -> Result<Self> {
        Self::start_with(display, recorder, true)
    }

    fn start_with(display: &str, recorder: Recorder, take_over: bool) -> Result<Self> {
        let (conn, screen_num) = x11rb::connect(Some(display))?;
        let screen = conn.setup().roots[screen_num].clone();
        let atoms = Atoms {
            selection: intern(&conn, &format!("_NET_SYSTEM_TRAY_S{screen_num}"))?,
            opcode: intern(&conn, "_NET_SYSTEM_TRAY_OPCODE")?,
            manager: intern(&conn, "MANAGER")?,
            xembed: intern(&conn, "_XEMBED")?,
            orientation: intern(&conn, "_NET_SYSTEM_TRAY_ORIENTATION")?,
            visual: intern(&conn, "_NET_SYSTEM_TRAY_VISUAL")?,
            pid: intern(&conn, "_NET_WM_PID")?,
        };
        let owner = conn.get_selection_owner(atoms.selection)?.reply()?.owner;
        if owner != NONE && !take_over {
            return err("another XEmbed tray owns the selection");
        }
        let manager = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            manager,
            screen.root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
        )?;
        // Icons are shown in a strip at the top right of the screen.
        let strip = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            strip,
            screen.root,
            i16::try_from(screen.width_in_pixels.saturating_sub(8 * ICON_SIZE)).unwrap_or(0),
            0,
            8 * ICON_SIZE,
            ICON_SIZE,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(screen.black_pixel)
                .event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )?;
        conn.map_window(strip)?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms.orientation,
            AtomEnum::CARDINAL,
            &[0],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms.visual,
            AtomEnum::VISUALID,
            &[screen.root_visual],
        )?;
        // ICCCM: take the selection with a real server time, which a property change yields.
        let time = server_time(&conn, manager, atoms.orientation)?;
        conn.set_selection_owner(manager, atoms.selection, time)?;
        if conn.get_selection_owner(atoms.selection)?.reply()?.owner != manager {
            return err("could not take the XEmbed tray selection");
        }
        let announce = ClientMessageEvent::new(
            32,
            screen.root,
            atoms.manager,
            [time, atoms.selection, manager, 0, 0],
        );
        conn.send_event(false, screen.root, EventMask::STRUCTURE_NOTIFY, announce)?;
        conn.flush()?;
        recorder.record(&json!({ "event": "started", "manager": manager }));
        let stop = Arc::new(AtomicBool::new(false));
        let selection = atoms.selection;
        let thread = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let mut tray = Tray {
                    conn,
                    atoms,
                    strip,
                    docked: Vec::new(),
                    recorder,
                };
                tray.run(&stop);
            })
        };
        Ok(Self {
            stop,
            thread: Some(thread),
            display: display.to_owned(),
            selection,
            manager,
        })
    }

    /// Gives the selection up and stops, as a panel that exits would.
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
            self.wait_until_given_up();
        }
    }

    /// Waits, a few seconds at the most, until the server has given the selection up: it does as
    /// it takes in that the tray's connection closed, which a tray started at once might come
    /// before. Another tray may hold it by then. A display that is gone has nothing to wait for.
    fn wait_until_given_up(&self) {
        let Ok((conn, _)) = x11rb::connect(Some(&self.display)) else {
            return;
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            let owner = conn
                .get_selection_owner(self.selection)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.owner);
            if owner != Some(self.manager) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for XEmbedTray {
    fn drop(&mut self) {
        self.halt();
    }
}

struct Tray {
    conn: RustConnection,
    atoms: Atoms,
    strip: Window,
    docked: Vec<Window>,
    recorder: Recorder,
}

impl Tray {
    fn run(&mut self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            match self.conn.poll_for_event() {
                Ok(Some(event)) => self.handle(event),
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => return,
            }
        }
        // Like a panel that exits: the connection closes, the selection goes with the manager
        // window, and the server gives the docked icons back to the root window.
        for icon in std::mem::take(&mut self.docked) {
            self.recorder
                .record(&json!({ "event": "undock", "window": icon, "how": "tray-stopped" }));
        }
        self.recorder.record(&json!({ "event": "stopped" }));
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::ClientMessage(ev) if ev.type_ == self.atoms.opcode => {
                let data = ev.data.as_data32();
                if data[1] == REQUEST_DOCK {
                    self.dock(data[2]);
                }
            }
            Event::DestroyNotify(ev) => self.undock(ev.window, "destroyed"),
            Event::ReparentNotify(ev) if ev.parent != self.strip => {
                self.undock(ev.window, "reparented");
            }
            Event::SelectionClear(ev) if ev.selection == self.atoms.selection => {
                self.recorder.record(&json!({ "event": "lost-selection" }));
            }
            _ => {}
        }
    }

    fn dock(&mut self, icon: Window) {
        if self.docked.contains(&icon) {
            return;
        }
        let x = i16::try_from(self.docked.len() * usize::from(ICON_SIZE)).unwrap_or(0);
        // Told of the icon's end before anything else, as a tray must be: Wine makes an icon's
        // window anew when it docks the icon again, and may destroy the window it asked for a
        // moment after asking. Gone after this, the window is told of; gone before it, it has no
        // geometry, and nothing is recorded.
        let _ = self.conn.change_window_attributes(
            icon,
            &x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
                .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
        );
        if self
            .conn
            .get_geometry(icon)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_none()
        {
            return;
        }
        let pid = self
            .conn
            .get_property(false, icon, self.atoms.pid, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().and_then(|mut v| v.next()));
        let class = self
            .conn
            .get_property(false, icon, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                r.value
                    .split(|b| *b == 0)
                    .filter(|s| !s.is_empty())
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // In the save-set, the icon survives the tray: the server reparents it to the root window
        // when this connection closes.
        let _ = self.conn.change_save_set(SetMode::INSERT, icon);
        let _ = self.conn.reparent_window(icon, self.strip, x, 0);
        let _ = self.conn.configure_window(
            icon,
            &ConfigureWindowAux::new()
                .width(u32::from(ICON_SIZE))
                .height(u32::from(ICON_SIZE)),
        );
        let notify = ClientMessageEvent::new(
            32,
            icon,
            self.atoms.xembed,
            [CURRENT_TIME, XEMBED_EMBEDDED_NOTIFY, 0, self.strip, 0],
        );
        let _ = self
            .conn
            .send_event(false, icon, EventMask::NO_EVENT, notify);
        let _ = self.conn.map_window(icon);
        let _ = self.conn.flush();
        self.docked.push(icon);
        self.recorder.record(&json!({
            "event": "dock",
            "window": icon,
            "pid": pid,
            "class": class,
        }));
    }

    fn undock(&mut self, icon: Window, how: &str) {
        if let Some(i) = self.docked.iter().position(|w| *w == icon) {
            self.docked.remove(i);
            self.recorder
                .record(&json!({ "event": "undock", "window": icon, "how": how }));
        }
    }
}
