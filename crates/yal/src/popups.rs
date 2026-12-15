//! The Popup watch (ticket 19): follows the windows the X display maps at its top level, and tells
//! its owner of each of the application's Popups as it maps, as the App profile's window rules
//! tell them apart, by Structural signals only: whether a window bypasses the window manager,
//! whether it belongs to another, and its size; never its title or its pixels (ADR 0006).
//!
//! While its owner says so, it hides each Popup as it maps, with every window the Popup owns, by
//! unmapping them. A Popup is override-redirect, so no window manager stands between its map and
//! the screen, and nothing can keep it from being mapped: it is unmapped as soon as the watch
//! hears of it, after one round trip to the display for its facts. A Popup hidden that maps again,
//! as one the application moves may, is hidden again and is no new Popup. When its owner stops it
//! hiding, it shows again what it hid that is still there.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

use crate::profile::{Profile, WindowClass, WindowFacts};

/// How long the watch's thread waits for the display between looks at whether it is to stop.
const TICK: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};

/// What the watch is started with.
pub struct Options {
    /// The X display; `None` for the one `DISPLAY` names.
    pub display: Option<String>,
    /// Whether a window's process, named by its id, is one of the Session's and runs the
    /// application; asked of a Popup only, as it maps.
    pub accept: Box<dyn Fn(u32) -> bool + Send>,
    /// The App profile whose window rules tell a Popup.
    pub profile: Profile,
    /// Whether to hide each Popup as it maps, with the windows it owns; its owner may change it
    /// at any time.
    pub hide: Arc<AtomicBool>,
    /// Told, from the watch's own thread, of each Popup as it first maps; it must not wait for
    /// anything.
    pub popped: Box<dyn Fn() + Send>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("display", &self.display)
            .field("profile", &self.profile.id)
            .field("hide", &self.hide)
            .finish_non_exhaustive()
    }
}

/// A running Popup watch. Dropping it stops it.
pub struct Watch {
    stopping: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("the X display: {e}")
}

impl Watch {
    /// Starts the watch on its own connection to the display, listening before it returns.
    pub fn start(options: Options) -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(options.display.as_deref()).map_err(failed)?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .map(|s| s.root)
            .ok_or("the X display has no such screen")?;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .map_err(failed)?
        .check()
        .map_err(failed)?;
        let pid = conn
            .intern_atom(false, b"_NET_WM_PID")
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .atom;
        let stopping = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let thread = {
            let (stopping, ended) = (Arc::clone(&stopping), Arc::clone(&ended));
            std::thread::spawn(move || {
                let mut watching = Watching {
                    conn,
                    root,
                    pid,
                    options,
                    hidden: HashSet::new(),
                    hidden_owned: HashSet::new(),
                };
                watching.run(&stopping);
                ended.store(true, Ordering::SeqCst);
            })
        };
        Ok(Self {
            stopping,
            ended,
            thread: Some(thread),
        })
    }

    /// Whether the watch ended without being stopped: its display went away or failed.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the watch reads of a window as it maps.
struct Facts {
    pid: Option<u32>,
    /// The window it belongs to (`WM_TRANSIENT_FOR`); `None` for none, or none named.
    owner: Option<Window>,
    width: u32,
    height: u32,
}

struct Watching {
    conn: RustConnection,
    root: Window,
    /// `_NET_WM_PID`.
    pid: u32,
    options: Options,
    /// The Popups it hid, while they last.
    hidden: HashSet<Window>,
    /// The windows it hid with them, while they last.
    hidden_owned: HashSet<Window>,
}

impl Watching {
    fn run(&mut self, stopping: &AtomicBool) {
        while !stopping.load(Ordering::SeqCst) {
            loop {
                match self.conn.poll_for_event() {
                    Ok(Some(event)) => self.handle(&event),
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            if !self.options.hide.load(Ordering::SeqCst) {
                self.show_hidden();
            }
            if self.conn.flush().is_err() {
                return;
            }
            let mut fds = [PollFd::new(self.conn.stream(), PollFlags::IN)];
            let _ = poll(&mut fds, Some(&TICK));
        }
    }

    fn handle(&mut self, event: &Event) {
        match event {
            Event::MapNotify(ev) if ev.event == self.root => {
                self.mapped(ev.window, ev.override_redirect);
            }
            Event::DestroyNotify(ev) => {
                self.hidden.remove(&ev.window);
                self.hidden_owned.remove(&ev.window);
            }
            _ => {}
        }
    }

    /// A window mapped at the top level: a Popup of the application's is told of, and hidden
    /// while the watch hides them; a window a hidden Popup owns is hidden with it.
    fn mapped(&mut self, window: Window, override_redirect: bool) {
        let hide = self.options.hide.load(Ordering::SeqCst);
        if self.hidden.contains(&window) {
            // Mapped again, as an application that moves its Popup may have Wine do.
            if hide {
                self.unmap(window);
            }
            return;
        }
        let Some(facts) = self.facts(window) else {
            return;
        };
        if hide
            && facts
                .owner
                .is_some_and(|owner| self.hidden.contains(&owner))
        {
            self.unmap(window);
            self.hidden_owned.insert(window);
            return;
        }
        let class = self.options.profile.classify(&WindowFacts {
            override_redirect,
            transient: facts.owner.is_some(),
            width: facts.width,
            height: facts.height,
        });
        if class != WindowClass::Popup || !facts.pid.is_some_and(|pid| (self.options.accept)(pid)) {
            return;
        }
        if hide {
            self.unmap(window);
            self.hidden.insert(window);
            self.hide_owned(window);
            let _ = self.conn.flush();
        }
        (self.options.popped)();
    }

    fn unmap(&self, window: Window) {
        let _ = self.conn.unmap_window(window);
        let _ = self.conn.flush();
    }

    /// Maps again what it hid and is still there, the Popups first: its owner stopped it hiding,
    /// as when no notification can be sent in their place.
    fn show_hidden(&mut self) {
        for window in self.hidden.drain().chain(self.hidden_owned.drain()) {
            let _ = self.conn.map_window(window);
        }
    }

    /// The facts of `window`, asked in one round trip; `None` when it is gone.
    fn facts(&self, window: Window) -> Option<Facts> {
        let pid = self
            .conn
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok()?;
        let owner = self
            .conn
            .get_property(
                false,
                window,
                AtomEnum::WM_TRANSIENT_FOR,
                AtomEnum::WINDOW,
                0,
                1,
            )
            .ok()?;
        let geometry = self.conn.get_geometry(window).ok()?;
        let pid = pid.reply().ok().and_then(|r| r.value32()?.next());
        let owner = owner
            .reply()
            .ok()
            .and_then(|r| r.value32()?.next())
            .filter(|w| *w != 0);
        let geometry = geometry.reply().ok()?;
        Some(Facts {
            pid,
            owner,
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
        })
    }

    /// Unmaps the windows at the top level that belong to `popup` and are mapped already: its
    /// Shadow windows, which the application may show before it.
    fn hide_owned(&mut self, popup: Window) {
        let Some(tree) = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return;
        };
        // Every question first, then every answer: one round trip for all the windows.
        let asked: Vec<_> = tree
            .children
            .iter()
            .map(|child| {
                (
                    *child,
                    self.conn
                        .get_property(
                            false,
                            *child,
                            AtomEnum::WM_TRANSIENT_FOR,
                            AtomEnum::WINDOW,
                            0,
                            1,
                        )
                        .ok(),
                    self.conn.get_window_attributes(*child).ok(),
                )
            })
            .collect();
        for (child, owner, attributes) in asked {
            let owner = owner
                .and_then(|c| c.reply().ok())
                .and_then(|r| r.value32()?.next());
            let shown = attributes
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| a.map_state != MapState::UNMAPPED);
            if owner == Some(popup) && shown {
                let _ = self.conn.unmap_window(child);
                self.hidden_owned.insert(child);
            }
        }
    }
}
