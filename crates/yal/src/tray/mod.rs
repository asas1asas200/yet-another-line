//! The Tray bridge's mechanism (ADR 0007). Where nobody holds the XEmbed tray selection of the X
//! display, the bridge takes it, so that Wine docks the application's tray icon with the bridge,
//! and the bridge presents each icon it holds as a StatusNotifierItem on the session bus;
//! activating the item clicks the icon. Where an XEmbed tray holds the selection, the bridge
//! stays out of the way and takes the selection when that tray goes. When a tray takes the
//! selection from the bridge, Wine docks its icons there.
//!
//! The icon's picture is read to be shown again: it is the one part of the application's windows
//! yal reads (ADR 0006), and it goes to the StatusNotifierItem host and nowhere else.

mod sni;
mod xembed;

use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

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
    /// Whether to take the selection from another Tray bridge that holds it, as the bridge of a
    /// Supervisor that replaces another does. A tray of another program's is never taken from.
    pub take_over: bool,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("display", &self.display)
            .field("bus", &self.bus)
            .field("id", &self.id)
            .field("title", &self.title)
            .field("take_over", &self.take_over)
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
    /// What happened, in order, in Structural signals only.
    pub events: Vec<String>,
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
    thread: Option<JoinHandle<()>>,
}

impl Bridge {
    /// Connects to the display and starts the bridge's thread. Returns once the bridge holds the
    /// selection or stands by for another tray.
    pub fn start(options: Options) -> Result<Self, String> {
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
        match settled.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                waker,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("the Tray bridge ended as it started".into())
            }
        }
    }

    /// What the bridge does now.
    pub fn state(&self) -> State {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Gives the selection up, gives the icons back to Wine, and ends.
    pub fn stop(mut self) {
        self.halt(Command::Stop);
    }

    /// Ends as the bridge of a Supervisor that is killed does: its connections close with the
    /// selection and the icons still held, and the X server puts the icons on the root window.
    pub fn abandon(mut self) {
        self.halt(Command::Abandon);
    }

    fn halt(&mut self, how: Command) {
        if let Some(thread) = self.thread.take() {
            self.waker.send(how);
            let _ = thread.join();
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.halt(Command::Stop);
    }
}
