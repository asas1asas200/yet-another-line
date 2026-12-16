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
//!
//! While its owner asks, it hides each Shadow window of the application's as it maps, and those
//! that show as it begins (ticket 21): the frames the application draws around its windows would
//! otherwise hang above other windows, Wine stacking them above the windows the window manager
//! raises, and take the pointer meant for what lies beneath. A window is told again at each map and
//! as it changes size: one hidden that grows thicker out of the rule within a moment, as a menu the
//! application first made thin would, shows again, and one of the application's that shows and
//! turns into a Shadow window is hidden. A window that the App profile does not call a Shadow
//! window, such as a dialog or a menu, is left alone.
//!
//! On sway, while its owner asks, it also keeps each override-redirect window of the application's
//! from the keyboard's focus (ticket 20). sway gives an override-redirect window the keyboard's
//! focus as it shows unless one of its types is of a few (a menu, a tooltip, a notification, a
//! utility window and the like), and Wine marks every such window normal or dialog, so that each
//! Popup and Shadow window of the application's would take the keys from the window the user types
//! into. The watch adds `_NET_WM_WINDOW_TYPE_NOTIFICATION` to the window's types, as no X11 window
//! manager gives such a window the focus either; the window's own types stay first. It does so as
//! soon as the window is made, which Wine does well before it maps it, and again whenever Wine sets
//! the window's types anew; a window the application made before the watch began, as when a
//! Supervisor started again takes the Session over, it adds the type to as the watch begins. A
//! window that the application made and showed at once may still take the keys before the type
//! comes, which no Bench has shown.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConfigureNotifyEvent, ConnectionExt as _, EventMask,
    MapState, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::profile::{Profile, WindowClass, WindowFacts};

/// The setting that switches the hiding of the application's Shadow windows on and off.
pub const SHADOWS_SETTING: &str = "shadows.hide";

/// How soon after the watch hid a window as a Shadow window a growth out of the rule shows it
/// again: a menu that opens growing grows at once, while a window that grows later may have been
/// hidden by the application meanwhile, which X does not tell of a window already unmapped.
const OPENING: Duration = Duration::from_secs(2);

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
    /// application; asked of the override-redirect windows its duties concern, as they map or are
    /// made.
    pub accept: Box<dyn Fn(u32) -> bool + Send>,
    /// The App profile whose window rules tell a Popup and a Shadow window.
    pub profile: Profile,
    /// Whether to hide each Popup as it maps, with the windows it owns; its owner may change it
    /// at any time.
    pub hide: Arc<AtomicBool>,
    /// Told, from the watch's own thread, of each Popup as it first maps; it must not wait for
    /// anything.
    pub popped: Box<dyn Fn() + Send>,
    /// Whether to keep each override-redirect window of the application's from the keyboard's
    /// focus, as sway would give it otherwise.
    pub no_focus: bool,
    /// Whether to hide each Shadow window of the application's.
    pub hide_shadows: bool,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("display", &self.display)
            .field("profile", &self.profile.id)
            .field("hide", &self.hide)
            .field("no_focus", &self.no_focus)
            .field("hide_shadows", &self.hide_shadows)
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
        let atom = |name: &[u8]| -> Result<u32, String> {
            Ok(conn
                .intern_atom(false, name)
                .map_err(failed)?
                .reply()
                .map_err(failed)?
                .atom)
        };
        let pid = atom(b"_NET_WM_PID")?;
        let window_type = atom(b"_NET_WM_WINDOW_TYPE")?;
        let notification = atom(b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?;
        let stopping = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let thread = {
            let (stopping, ended) = (Arc::clone(&stopping), Arc::clone(&ended));
            std::thread::spawn(move || {
                let mut watching = Watching {
                    conn,
                    root,
                    pid,
                    window_type,
                    notification,
                    options,
                    hidden: HashSet::new(),
                    hidden_owned: HashSet::new(),
                    followed: HashSet::new(),
                    hidden_shadows: HashMap::new(),
                    shown_ors: HashMap::new(),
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
    /// Its types (`_NET_WM_WINDOW_TYPE`), the preferred first.
    types: Vec<u32>,
}

struct Watching {
    conn: RustConnection,
    root: Window,
    /// `_NET_WM_PID`.
    pid: u32,
    /// `_NET_WM_WINDOW_TYPE`.
    window_type: u32,
    /// `_NET_WM_WINDOW_TYPE_NOTIFICATION`.
    notification: u32,
    options: Options,
    /// The Popups it hid, while they last.
    hidden: HashSet<Window>,
    /// The windows it hid with them, while they last.
    hidden_owned: HashSet<Window>,
    /// The override-redirect windows whose properties it follows, to keep them from sway's
    /// focus: those not yet known to be of another program, while they last.
    followed: HashSet<Window>,
    /// The Shadow windows it hid, while they last.
    hidden_shadows: HashMap<Window, Hidden>,
    /// The application's override-redirect windows that show, while it hides Shadow windows, with
    /// what each shows of itself: one that turns into a Shadow window as it changes size is hidden.
    shown_ors: HashMap<Window, WindowFacts>,
}

/// A Shadow window the watch hid: what it showed of itself then, and when.
struct Hidden {
    facts: WindowFacts,
    at: Instant,
}

/// How thick a window is: its smaller side.
fn thickness(facts: &WindowFacts) -> u32 {
    facts.width.min(facts.height)
}

impl Watching {
    fn run(&mut self, stopping: &AtomicBool) {
        self.follow_those_there();
        self.hide_shadows_there();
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
            Event::CreateNotify(ev) if ev.parent == self.root => {
                if self.options.no_focus && ev.override_redirect {
                    self.follow(ev.window);
                }
            }
            Event::PropertyNotify(ev)
                if self.followed.contains(&ev.window)
                    && (ev.atom == self.pid || ev.atom == self.window_type) =>
            {
                self.keep_from_focus(ev.window);
            }
            Event::MapNotify(ev) if ev.event == self.root => {
                self.mapped(ev.window, ev.override_redirect);
            }
            Event::ConfigureNotify(ev) if ev.event == self.root => {
                self.configured(ev);
            }
            Event::UnmapNotify(ev) if ev.event == self.root => {
                self.shown_ors.remove(&ev.window);
            }
            Event::DestroyNotify(ev) => {
                self.hidden.remove(&ev.window);
                self.hidden_owned.remove(&ev.window);
                self.followed.remove(&ev.window);
                self.hidden_shadows.remove(&ev.window);
                self.shown_ors.remove(&ev.window);
            }
            _ => {}
        }
    }

    /// Follows the override-redirect windows at the top level that are there as the watch begins,
    /// as when a Supervisor started again takes the Session over: the application made them before
    /// any watch followed them, or before one kept them from sway's focus.
    fn follow_those_there(&mut self) {
        if !self.options.no_focus {
            return;
        }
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
            .map(|child| (*child, self.conn.get_window_attributes(*child).ok()))
            .collect();
        let bypassing: Vec<Window> = asked
            .into_iter()
            .filter_map(|(child, attributes)| {
                let bypasses = attributes
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.override_redirect);
                bypasses.then_some(child)
            })
            .collect();
        for window in bypassing {
            self.follow(window);
        }
    }

    /// A window at the top level changed its size or place. A Shadow window it hid that grows
    /// thicker out of the App profile's rule within [`OPENING`] of being hidden, as a menu the
    /// application first made thin would, shows again; one that grows later stays hidden, as the
    /// application may have hidden it meanwhile; one made smaller stays hidden, so that it does
    /// not show as it grows back. A window of the application's that shows and turns into a
    /// Shadow window is hidden.
    fn configured(&mut self, ev: &ConfigureNotifyEvent) {
        let now = |was: &WindowFacts| WindowFacts {
            override_redirect: ev.override_redirect,
            transient: was.transient,
            width: u32::from(ev.width),
            height: u32::from(ev.height),
        };
        if let Some(hidden) = self.hidden_shadows.get(&ev.window) {
            let now = now(&hidden.facts);
            if thickness(&now) > thickness(&hidden.facts)
                && hidden.at.elapsed() < OPENING
                && self.options.profile.classify(&now) != WindowClass::Shadow
            {
                self.hidden_shadows.remove(&ev.window);
                let _ = self.conn.map_window(ev.window);
                let _ = self.conn.flush();
                self.shown_ors.insert(ev.window, now);
            }
            return;
        }
        if let Some(seen) = self.shown_ors.get(&ev.window) {
            let now = now(seen);
            if self.options.profile.classify(&now) == WindowClass::Shadow {
                self.hide_shadow(ev.window, now);
            } else {
                self.shown_ors.insert(ev.window, now);
            }
        }
    }

    /// Hides `window`, a Shadow window of the application's that shows, keeping what it showed of
    /// itself and when.
    fn hide_shadow(&mut self, window: Window, seen: WindowFacts) {
        self.unmap(window);
        self.shown_ors.remove(&window);
        self.hidden_shadows.insert(
            window,
            Hidden {
                facts: seen,
                at: Instant::now(),
            },
        );
    }

    /// Hides the Shadow windows of the application's that show as the watch begins, as when a
    /// Supervisor started again takes the Session over, and follows its other override-redirect
    /// windows that show.
    fn hide_shadows_there(&mut self) {
        if !self.options.hide_shadows {
            return;
        }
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
            .map(|child| (*child, self.conn.get_window_attributes(*child).ok()))
            .collect();
        let shown: Vec<Window> = asked
            .into_iter()
            .filter_map(|(child, attributes)| {
                let shown = attributes
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.override_redirect && a.map_state != MapState::UNMAPPED);
                shown.then_some(child)
            })
            .collect();
        for window in shown {
            let Some(facts) = self.facts(window) else {
                continue;
            };
            if !facts.pid.is_some_and(|pid| (self.options.accept)(pid)) {
                continue;
            }
            let seen = WindowFacts {
                override_redirect: true,
                transient: facts.owner.is_some(),
                width: facts.width,
                height: facts.height,
            };
            if self.options.profile.classify(&seen) == WindowClass::Shadow {
                self.hide_shadow(window, seen);
            } else {
                self.shown_ors.insert(window, seen);
            }
        }
    }

    /// Follows the properties of an override-redirect window, and keeps it from sway's focus when
    /// it is of the application's.
    fn follow(&mut self, window: Window) {
        let listening = self
            .conn
            .change_window_attributes(
                window,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .is_ok();
        if listening {
            self.followed.insert(window);
            self.keep_from_focus(window);
        }
    }

    /// Adds the type sway does not focus to a followed window's types, when it is of the
    /// application's and its types lack it; stops following a window of another program.
    fn keep_from_focus(&mut self, window: Window) {
        let pid = self
            .conn
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok();
        let types = self
            .conn
            .get_property(false, window, self.window_type, AtomEnum::ATOM, 0, 32)
            .ok();
        let pid = pid
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next());
        let types: Vec<u32> = types
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        // A window that names no process yet may name one soon.
        let Some(pid) = pid else { return };
        if !(self.options.accept)(pid) {
            self.followed.remove(&window);
            let _ = self.conn.change_window_attributes(
                window,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
            let _ = self.conn.flush();
            return;
        }
        if !types.contains(&self.notification) {
            self.add_notification_type(window);
        }
    }

    fn add_notification_type(&self, window: Window) {
        let _ = self.conn.change_property32(
            PropMode::APPEND,
            window,
            self.window_type,
            AtomEnum::ATOM,
            &[self.notification],
        );
        let _ = self.conn.flush();
    }

    /// A window mapped at the top level: a Popup of the application's is told of, and hidden
    /// while the watch hides them; a window a hidden Popup owns is hidden with it.
    fn mapped(&mut self, window: Window, override_redirect: bool) {
        let hide = self.options.hide.load(Ordering::SeqCst);
        if !override_redirect {
            // A window the window manager manages is no Popup and no Shadow window, and the only
            // duty there is for one, hiding what a hidden Popup owns, is for while Popups are.
            self.hidden_shadows.remove(&window);
            self.shown_ors.remove(&window);
            if !hide {
                return;
            }
        }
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
        let seen = WindowFacts {
            override_redirect,
            transient: facts.owner.is_some(),
            width: facts.width,
            height: facts.height,
        };
        let class = self.options.profile.classify(&seen);
        // Whether it is the application's, asked only of an override-redirect window a duty
        // concerns.
        let concerned =
            self.options.no_focus || self.options.hide_shadows || class == WindowClass::Popup;
        let ours = override_redirect
            && concerned
            && facts.pid.is_some_and(|pid| (self.options.accept)(pid));
        // First of all: a window that maps without the type, too late for this map, has it for
        // the next.
        if self.options.no_focus && ours && !facts.types.contains(&self.notification) {
            self.add_notification_type(window);
        }
        // Told again at each map, as Wine maps a Shadow window again when its window shows again.
        if self.options.hide_shadows && ours && class == WindowClass::Shadow {
            self.hide_shadow(window, seen);
            return;
        }
        self.hidden_shadows.remove(&window);
        if hide
            && facts
                .owner
                .is_some_and(|owner| self.hidden.contains(&owner))
        {
            self.unmap(window);
            self.hidden_owned.insert(window);
            return;
        }
        if class == WindowClass::Popup && ours {
            if hide {
                self.unmap(window);
                self.hidden.insert(window);
                self.hide_owned(window);
                let _ = self.conn.flush();
            }
            (self.options.popped)();
            if hide {
                return;
            }
        }
        // Followed while it shows, so that it is hidden should it turn into a Shadow window.
        if self.options.hide_shadows && ours {
            self.shown_ors.insert(window, seen);
        }
    }

    fn unmap(&self, window: Window) {
        let _ = self.conn.unmap_window(window);
        let _ = self.conn.flush();
    }

    /// Maps again what it hid and is still there, the Popups first: its owner stopped it hiding,
    /// as when no notification can be sent in their place.
    fn show_hidden(&mut self) {
        for window in self.hidden.drain().chain(self.hidden_owned.drain()) {
            // A Shadow window stays hidden while Shadow windows are.
            if !self.hidden_shadows.contains_key(&window) {
                let _ = self.conn.map_window(window);
            }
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
        let types = self
            .conn
            .get_property(false, window, self.window_type, AtomEnum::ATOM, 0, 32)
            .ok()?;
        let pid = pid.reply().ok().and_then(|r| r.value32()?.next());
        let owner = owner
            .reply()
            .ok()
            .and_then(|r| r.value32()?.next())
            .filter(|w| *w != 0);
        let geometry = geometry.reply().ok()?;
        let types = types
            .reply()
            .ok()
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        Some(Facts {
            pid,
            owner,
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
            types,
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
