//! The Tray bridge's mechanism (ADR 0007). Where nobody holds the XEmbed tray selection of the X
//! display and a StatusNotifierItem host shows items, the bridge takes it, so that Wine docks the
//! application's tray icon with the bridge, and the bridge presents each icon it holds as a
//! StatusNotifierItem on the session bus. What a host does with an item goes to the bridge's
//! owner, or, for an owner that asks for none, an activation clicks the icon. Where an XEmbed
//! tray holds the selection, the bridge stays out of the way, and when that tray goes, leaves the
//! selection to it for a moment before it takes it. When a tray takes the selection from the
//! bridge, Wine docks its icons there. Each item has a menu of the owner's choosing, and
//! registers again with a StatusNotifierItem watcher that starts again.
//!
//! The icon's picture is read to be shown again: it is the one part of the application's windows
//! ya-line reads (ADR 0006), and it goes to the StatusNotifierItem host and to the owner's rules
//! ([`Options::looks`]), which tell what it shows, and nowhere else. The item asks the host for
//! attention while the rules say so.

pub mod menu;
mod sni;
mod xembed;

use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// The `WM_CLASS` of the bridge's windows, instance and class: another bridge, Doctor and
/// `ya-line status` tell a bridge's tray from a tray of the Host's by it.
pub const CLASS: &[u8] = b"tray-bridge\0ya-line\0";

/// The setting that switches the Tray bridge on and off.
pub const SETTING: &str = "tray.bridge";

/// How long the bridge's thread may take to start, and to end: one that waits for an X display that
/// does not answer is left to itself, and ends once the display answers.
const LIMIT: Duration = Duration::from_secs(5);

/// A connection to the session bus for [`host_registered`], whose calls do not wait long.
pub fn session_bus() -> Result<zbus::blocking::Connection, String> {
    sni::session_bus()
}

/// Whether a StatusNotifierItem host is registered with the watcher on `bus`'s bus, so that the
/// bridge's items show; `false` when no watcher runs.
pub fn host_registered(bus: &zbus::blocking::Connection) -> Result<bool, String> {
    sni::host_registered(bus)
}

/// What an icon's picture shows, as the bridge's owner tells it ([`Options::looks`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looks {
    /// The name of the state the picture shows; `None` for a picture the owner does not know.
    pub state: Option<String>,
    /// Whether the item asks for attention while its icon shows it.
    pub attention: bool,
}

/// Tells what an icon's picture shows: given its side, in pixels, and its ARGB32 pixels as the
/// StatusNotifierItem host gets them.
pub type LooksOf = Arc<dyn Fn(u16, &[u8]) -> Looks + Send + Sync>;

/// What a StatusNotifierItem host did with an item, told to the bridge's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The item of the icon in this X window was activated, as a click on it in a panel does.
    Activated(u32),
    /// The menu's item at this index was chosen.
    Chosen(usize),
}

/// What the bridge is started with.
pub struct Options {
    /// The X display; `None` for the one `DISPLAY` names.
    pub display: Option<String>,
    /// The address of the session bus; `None` for the one the environment names.
    pub bus: Option<String>,
    /// The item's `Id`, the same in every Session of one application.
    pub id: String,
    /// The item's `Title`: fixed, with no Content.
    pub title: String,
    /// Which icons to hold, told by the process that made the icon's window (its `_NET_WM_PID`,
    /// when it has one). An icon refused is not docked, and shows nowhere: Wine has sent its
    /// request and looks no further.
    pub accept: Box<dyn Fn(Option<u32>) -> bool + Send>,
    /// Whether to take the selection from another Tray bridge of the same `environment` that
    /// holds it, as the bridge of a Supervisor that replaces another does. A tray of another
    /// program's, and the bridge of another Environment's Session, are never taken from.
    pub take_over: bool,
    /// The Environment whose Session the bridge serves, which its window names.
    pub environment: String,
    /// The labels of each item's menu, in order; none for items without a menu.
    pub menu: Vec<String>,
    /// Told what a StatusNotifierItem host did with an item, from the thread that serves the
    /// item's connection, which waits for it: it must not wait for anything itself. With none, an
    /// activation clicks the icon.
    pub events: Option<Arc<dyn Fn(Event) + Send + Sync>>,
    /// Tells what each new picture of an icon shows, from the bridge's own thread: it must be
    /// quick. With none, no item asks for attention and the state tells no looks.
    pub looks: Option<LooksOf>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("display", &self.display)
            .field("bus", &self.bus)
            .field("id", &self.id)
            .field("title", &self.title)
            .field("take_over", &self.take_over)
            .field("environment", &self.environment)
            .field("menu", &self.menu)
            .finish_non_exhaustive()
    }
}

/// What the bridge does now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// Whether it holds the XEmbed tray selection: Wine docks new icons with it.
    pub manager: bool,
    /// The X windows of the icons it holds.
    pub icons: Vec<u32>,
    /// The X windows of the icons it presents at a StatusNotifierItem host.
    pub presented: Vec<u32>,
    /// The bus names its items were registered by, one for each icon it presents.
    pub items: Vec<String>,
    /// Whether a StatusNotifierItem host is registered with the watcher, so that items show.
    pub host: bool,
    /// What happened, in order, in Structural signals only: the latest, as many as are kept.
    pub events: Vec<String>,
    /// How many events happened in all, kept or not.
    pub noted: u64,
    /// What the picture of each icon it holds shows, by its X window, once a picture was read.
    pub looks: Vec<(u32, Looks)>,
}

/// What the bridge's thread is asked to do.
#[derive(Debug)]
enum Command {
    /// Click the icon of this X window, as a left click does.
    Activate(u32),
    /// Give the icons back and end.
    Stop,
    /// End without giving anything back, as a process that is killed does.
    Abandon,
    /// The StatusNotifierItem watcher is now as told.
    Watcher(sni::Watching),
    /// Keep the icons from now on, with no StatusNotifierItem host too.
    Keep,
}

/// Wakes the bridge's thread with a command, from any thread.
#[derive(Debug)]
struct Waker {
    commands: Sender<Command>,
    stream: UnixStream,
}

impl Waker {
    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
        let _ = (&self.stream).write_all(&[1]);
    }
}

/// A running Tray bridge. Dropping it stops it.
#[derive(Debug)]
pub struct Bridge {
    shared: Arc<Mutex<State>>,
    waker: Arc<Waker>,
    /// What the thread told as it started; it closes as the thread ends.
    settled: Receiver<Result<(), String>>,
    thread: Option<JoinHandle<()>>,
}

impl Bridge {
    /// Connects to the display and starts the bridge's thread. Returns once the bridge holds the
    /// selection or stands by for another tray.
    pub fn start(options: Options) -> Result<Self, String> {
        Self::start_within(options, LIMIT)
    }

    fn start_within(options: Options, limit: Duration) -> Result<Self, String> {
        let (stream, woken) =
            UnixStream::pair().map_err(|e| format!("cannot make the bridge's wake pipe: {e}"))?;
        woken
            .set_nonblocking(true)
            .map_err(|e| format!("cannot make the bridge's wake pipe: {e}"))?;
        let (commands, inbox) = channel();
        let waker = Arc::new(Waker { commands, stream });
        let shared = Arc::new(Mutex::new(State::default()));
        let (ready, settled) = channel();
        let thread = {
            let shared = Arc::clone(&shared);
            let waker = Arc::clone(&waker);
            std::thread::Builder::new()
                .name("tray-bridge".into())
                .spawn(move || xembed::run(options, &shared, &waker, &inbox, &woken, &ready))
                .map_err(|e| format!("cannot start the Tray bridge: {e}"))?
        };
        match settled.recv_timeout(limit) {
            Ok(Ok(())) => Ok(Self {
                shared,
                waker,
                settled,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(RecvTimeoutError::Timeout) => {
                waker.send(Command::Stop);
                Err("the X display did not answer in time".into())
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = thread.join();
                Err("the Tray bridge ended as it started".into())
            }
        }
    }

    /// Clicks the icon in this X window, as a left click does, if the bridge holds it.
    pub fn click(&self, window: u32) {
        self.waker.send(Command::Activate(window));
    }

    /// Has the bridge keep the icons from now on where it would not: it then takes a free
    /// selection with no StatusNotifierItem host as well, as when it shows items, so that Wine
    /// docks the icons with it and they can be clicked. Where no tray holds the selection, Wine
    /// docks the application's icon nowhere, and a double click on it is how some applications are
    /// shown (ADR 0007).
    pub fn keep(&self) {
        self.waker.send(Command::Keep);
    }

    /// What the bridge does now.
    pub fn state(&self) -> State {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Gives the selection up, gives the icons back to Wine, and ends; returns what it did last.
    pub fn stop(mut self) -> State {
        self.halt(Command::Stop, LIMIT);
        self.state()
    }

    /// Ends as the bridge of a Supervisor that is killed does: its connections close with the
    /// selection and the icons still held, and the X server puts the icons on the root window,
    /// unmapped.
    pub fn abandon(mut self) {
        self.halt(Command::Abandon, LIMIT);
    }

    fn halt(&mut self, how: Command, limit: Duration) {
        if let Some(thread) = self.thread.take() {
            self.waker.send(how);
            if self.settled.recv_timeout(limit) != Err(RecvTimeoutError::Timeout) {
                let _ = thread.join();
            }
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.halt(Command::Stop, LIMIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::x11::tests::{A_MOMENT, in_time, silent_display};

    #[test]
    fn a_bridge_on_a_display_that_does_not_answer_is_given_up() {
        let (_listener, display) = silent_display();
        let options = Options {
            display: Some(display),
            bus: None,
            id: "ya-line-test".into(),
            title: "Test".into(),
            accept: Box::new(|_| false),
            take_over: false,
            environment: "test".into(),
            menu: Vec::new(),
            events: None,
            looks: None,
        };
        let started = in_time(move || Bridge::start_within(options, A_MOMENT));
        assert_eq!(started.unwrap_err(), "the X display did not answer in time");
    }

    #[test]
    fn a_bridge_whose_display_answers_no_more_does_not_hold_its_end_up() {
        let (stream, _woken) = UnixStream::pair().unwrap();
        let (commands, _inbox) = channel();
        let (ready, settled) = channel();
        let (_answers, answer) = channel::<()>();
        let mut bridge = Bridge {
            shared: Arc::default(),
            waker: Arc::new(Waker { commands, stream }),
            settled,
            // It waits for as long as the test runs.
            thread: Some(std::thread::spawn(move || {
                let _ready = ready;
                let _ = answer.recv();
            })),
        };
        in_time(move || bridge.halt(Command::Stop, A_MOMENT));
    }
}
