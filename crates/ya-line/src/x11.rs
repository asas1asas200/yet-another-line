//! The X display as ya-line sees it: the client windows of the display with their Structural
//! signals (ADR 0006): process id, override-redirect, transient, mapped, place and size; and who
//! holds the XEmbed tray selection. A window's title and pixels are never read here, but the window
//! manager's own name, for the Diagnostic report ([`Display::window_manager`]). Asked to, it asks a
//! window to close, as the close button of its frame does, and double-clicks a tray icon, as a
//! person does.
//!
//! Requests are sent in batches and their replies read afterwards, so a look at a display with a
//! hundred windows costs a few round trips, not hundreds: the Supervisor looks often.
//!
//! A display that takes the connection and then answers nothing, as one whose X server hangs, holds
//! nobody up for long: each wait for it has a limit ([`Limited`]).

use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, sockopt};
use x11rb::connection::Connection;
use x11rb::cookie::Cookie;
use x11rb::errors::{ConnectError, ConnectionError, ReplyError};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ButtonPressEvent, ClientMessageEvent,
    ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask, MapState, PropMode, Window as XId,
    WindowClass,
};
use x11rb::reexports::x11rb_protocol::parse_display::{ConnectAddress, parse_display};
use x11rb::reexports::x11rb_protocol::xauth::{Family, get_auth};
use x11rb::rust_connection::{DefaultStream, PollMode, RustConnection, Stream};
use x11rb::utils::RawFdContainer;
use x11rb::wrapper::ConnectionExt as _;

/// How many levels below the root windows are looked for: a window manager's frame holds the
/// client window, and some frames are nested. A docked icon can lie deeper: see [`below`].
const DEPTH: usize = 3;

/// How long a display may take to take a connection up: longer than anyone waits who asks one on a
/// thread of its own, as Doctor does, so that such a thread ends as well.
const CONNECT_LIMIT: Duration = Duration::from_secs(10);
/// How long whoever holds something up meanwhile waits for a display to take a connection up.
pub const SOON: Duration = Duration::from_secs(2);
/// How long a display may take for an answer once it has taken the connection up. Another program
/// may hold the X server for itself for a while (`GrabServer`), as one that takes a picture of a
/// part of the screen does while its user chooses it.
const ANSWER_LIMIT: Duration = Duration::from_secs(5);

/// A connection to an X display on which each wait has a limit.
pub(crate) type Conn = RustConnection<Limited>;

/// The stream of a [`Conn`]: x11rb's own, which waits for the display without end, with a limit.
/// After one wait in vain the connection counts as broken, so that whoever asks the display several
/// things waits for it once.
#[derive(Debug)]
pub(crate) struct Limited {
    stream: DefaultStream,
    /// How long a wait may take, in milliseconds; 0 once one was in vain.
    limit: AtomicU64,
}

impl Limited {
    fn new(stream: DefaultStream, limit: Duration) -> Self {
        let stream = Self {
            stream,
            limit: AtomicU64::new(0),
        };
        stream.allow(limit);
        stream
    }

    /// Lets each wait from now on take `limit`.
    fn allow(&self, limit: Duration) {
        let millis = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX);
        self.limit.store(millis, Ordering::SeqCst);
    }

    /// How long a wait may take, unless one was in vain.
    fn allowed(&self) -> io::Result<Duration> {
        match self.limit.load(Ordering::SeqCst) {
            0 => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "it did not answer in time",
            )),
            millis => Ok(Duration::from_millis(millis)),
        }
    }
}

impl Stream for Limited {
    fn poll(&self, mode: PollMode) -> io::Result<()> {
        let mut flags = PollFlags::empty();
        flags.set(PollFlags::IN, mode.readable());
        flags.set(PollFlags::OUT, mode.writable());
        let deadline = Instant::now() + self.allowed()?;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let left = Timespec::try_from(left).unwrap_or_default();
            match poll(&mut [PollFd::new(self, flags)], Some(&left)) {
                Ok(0) => {
                    self.allow(Duration::ZERO);
                    return self.allowed().map(|_| ());
                }
                Ok(_) => return Ok(()),
                Err(Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn read(&self, buf: &mut [u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.allowed()?;
        self.stream.read(buf, fds)
    }

    fn write(&self, buf: &[u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.allowed()?;
        self.stream.write(buf, fds)
    }

    fn write_vectored(
        &self,
        bufs: &[io::IoSlice<'_>],
        fds: &mut Vec<RawFdContainer>,
    ) -> io::Result<usize> {
        self.allowed()?;
        self.stream.write_vectored(bufs, fds)
    }
}

impl AsFd for Limited {
    fn as_fd(&self) -> BorrowedFd<'_> {
        AsFd::as_fd(&self.stream)
    }
}

/// Connects to the display of that name, the one `DISPLAY` names for `None`, as [`x11rb::connect`]
/// does. It has `limit` to take the connection up, and [`ANSWER_LIMIT`] for each answer after that.
pub(crate) fn connect(name: Option<&str>, limit: Duration) -> Result<(Conn, usize), ConnectError> {
    let parsed = parse_display(name)?;
    let screen = usize::from(parsed.screen);
    let mut failure = ConnectError::UnknownError;
    for address in parsed.connect_instruction() {
        let (stream, (family, peer)) = match open_stream(&address, limit) {
            Ok(opened) => opened,
            Err(e) => {
                failure = e.into();
                continue;
            }
        };
        let (name, data) = get_auth(family, &peer, parsed.display)
            .ok()
            .flatten()
            .unwrap_or_default();
        let stream = Limited::new(stream, limit);
        let conn = RustConnection::connect_to_stream_with_auth_info(stream, screen, name, data)?;
        conn.stream().allow(ANSWER_LIMIT);
        return Ok((conn, screen));
    }
    Err(failure)
}

/// A stream to the display at `address`, with what its access control goes by. A display that takes
/// no connection up has room for a few that wait, and one more would wait for that room without
/// end: it waits for `limit`.
fn open_stream(
    address: &ConnectAddress<'_>,
    limit: Duration,
) -> io::Result<(DefaultStream, (Family, Vec<u8>))> {
    let ConnectAddress::Socket(path) = address else {
        return DefaultStream::connect(address);
    };
    let flags = SocketFlags::CLOEXEC;
    let socket = rustix::net::socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
    sockopt::set_socket_timeout(&socket, sockopt::Timeout::Send, Some(limit))?;
    rustix::net::connect(&socket, &SocketAddrUnix::new(path.as_str())?)?;
    DefaultStream::from_unix_stream(UnixStream::from(socket))
}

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
    /// The window it belongs to, as `WM_TRANSIENT_FOR` names it.
    pub owner: Option<u32>,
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
    conn: Conn,
    screen: usize,
    root: XId,
    pid_atom: u32,
    xembed_atom: u32,
    protocols_atom: u32,
    delete_atom: u32,
}

/// Who holds the screen's XEmbed tray selection (`_NET_SYSTEM_TRAY_S<n>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayOwner {
    /// Nobody: no XEmbed tray runs on the screen.
    Nobody,
    /// A Tray bridge of ya-line's, told by its windows' class: it shows icons only at a
    /// StatusNotifierItem host.
    Bridge,
    /// An XEmbed tray of the Host's, such as a panel's: icons dock there and show.
    Host,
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
    /// Its width in millimetres, as the output reports it: 0 when it reports none.
    pub width_mm: u32,
    /// Its height in millimetres, as the output reports it: 0 when it reports none.
    pub height_mm: u32,
}

impl std::fmt::Debug for Display {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Display").field("root", &self.root).finish()
    }
}

/// The message that asks the client window `window` to close, as the close button of its window
/// manager's frame does: `WM_DELETE_WINDOW` (ICCCM), with the atoms `WM_PROTOCOLS` and
/// `WM_DELETE_WINDOW` as the display names them.
pub(crate) fn close_request(protocols: u32, delete: u32, window: u32) -> ClientMessageEvent {
    ClientMessageEvent::new(
        32,
        window,
        protocols,
        [delete, x11rb::CURRENT_TIME, 0, 0, 0],
    )
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("the X display: {e}")
}

impl Display {
    /// Connects to the display `DISPLAY` names.
    pub fn open() -> Result<Self, String> {
        Self::connect(None, CONNECT_LIMIT)
    }

    /// Connects to the display `DISPLAY` names when it takes the connection up within `limit`, as
    /// for whoever holds something up meanwhile ([`SOON`]).
    pub fn open_within(limit: Duration) -> Result<Self, String> {
        Self::connect(None, limit)
    }

    /// Connects to the display of that name, such as `:1`.
    pub fn open_on(name: &str) -> Result<Self, String> {
        Self::connect(Some(name), CONNECT_LIMIT)
    }

    fn connect(name: Option<&str>, limit: Duration) -> Result<Self, String> {
        let (conn, screen) = connect(name, limit).map_err(failed)?;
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
        let protocols_atom = intern("WM_PROTOCOLS")?;
        let delete_atom = intern("WM_DELETE_WINDOW")?;
        Ok(Self {
            conn,
            screen,
            root,
            pid_atom,
            xembed_atom,
            protocols_atom,
            delete_atom,
        })
    }

    /// The text of the root window's property `name`, as i3 keeps its IPC socket in
    /// `I3_SOCKET_PATH`; `None` when the root has none.
    pub fn root_text(&self, name: &str) -> Option<String> {
        let atom = self
            .conn
            .intern_atom(true, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom;
        if atom == u32::from(AtomEnum::NONE) {
            return None;
        }
        // The whole property, however long: the X display's resources run to many kilobytes,
        // `xrdb` sorts them, and `Xft.dpi` comes late.
        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::ANY, 0, u32::MAX / 4)
            .ok()?
            .reply()
            .ok()?;
        // A STRING property is Latin-1: a byte that is not UTF-8 does not lose the rest.
        let text = String::from_utf8_lossy(&reply.value).into_owned();
        (!text.is_empty()).then_some(text)
    }

    /// The name the window manager gives itself, `_NET_WM_NAME` of the window the root window's
    /// `_NET_SUPPORTING_WM_CHECK` names, as GNOME's, KDE's, Xfce's and i3 give it: the one title
    /// this module reads, of the desktop's own program, never an application's window. That window
    /// must name itself in its own `_NET_SUPPORTING_WM_CHECK`, as EWMH has it: a stale property,
    /// left by a window manager that has gone, can name a window the X server has given to another
    /// program since, whose title is not read. `None` when the window manager gives no name.
    pub fn window_manager(&self) -> Option<String> {
        let atom = |name: &str| -> Option<u32> {
            let atom = self
                .conn
                .intern_atom(true, name.as_bytes())
                .ok()?
                .reply()
                .ok()?
                .atom;
            (atom != u32::from(AtomEnum::NONE)).then_some(atom)
        };
        let check = atom("_NET_SUPPORTING_WM_CHECK")?;
        let checked = |of: u32| -> Option<u32> {
            self.conn
                .get_property(false, of, check, AtomEnum::WINDOW, 0, 1)
                .ok()?
                .reply()
                .ok()?
                .value32()?
                .next()
        };
        let window = supporting_window(self.root, checked)?;
        let name = self
            .conn
            .get_property(
                false,
                window,
                atom("_NET_WM_NAME")?,
                atom("UTF8_STRING")?,
                0,
                256,
            )
            .ok()?
            .reply()
            .ok()?;
        let text = String::from_utf8_lossy(&name.value).into_owned();
        (!text.is_empty()).then_some(text)
    }

    /// The XIM servers the display names in the root window's `XIM_SERVERS`, by name (`fcitx` for
    /// `@server=fcitx`), each with whether a client holds its selection: whether it answers.
    pub fn xim_servers(&self) -> Result<Vec<(String, bool)>, String> {
        let atom = self
            .conn
            .intern_atom(true, b"XIM_SERVERS")
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .atom;
        if atom == x11rb::NONE {
            return Ok(Vec::new());
        }
        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::ATOM, 0, 64)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let servers: Vec<u32> = reply.value32().map(Iterator::collect).unwrap_or_default();
        // Every question first, then every answer.
        let asked: Vec<_> = servers
            .iter()
            .map(|server| {
                (
                    self.conn.get_atom_name(*server).ok(),
                    self.conn.get_selection_owner(*server).ok(),
                )
            })
            .collect();
        Ok(asked
            .into_iter()
            .filter_map(|(name, owner)| {
                let name = String::from_utf8(name?.reply().ok()?.name).ok()?;
                let held = owner?.reply().ok()?.owner != x11rb::NONE;
                Some((name.strip_prefix("@server=")?.to_owned(), held))
            })
            .collect())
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
                width_mm: m.width_in_millimeters,
                height_mm: m.height_in_millimeters,
            })
            .collect())
    }

    /// Each connected output that shows part of the screen: where, its size in pixels, and its
    /// size in millimetres as the output itself reports it, 0 when it reports none. A RandR
    /// monitor's size is no measure: an X server makes it up from the screen's declared size when
    /// the output reports none, as XWayland does for an output of sway's that has no physical size.
    pub fn outputs(&self) -> Result<Vec<Monitor>, String> {
        use x11rb::protocol::randr::{self, ConnectionExt as _};
        let resources = self
            .conn
            .randr_get_screen_resources_current(self.root)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let mut outputs = Vec::new();
        for output in &resources.outputs {
            let info = self
                .conn
                .randr_get_output_info(*output, resources.config_timestamp)
                .map_err(failed)?
                .reply()
                .map_err(failed)?;
            if info.connection != randr::Connection::CONNECTED || info.crtc == x11rb::NONE {
                continue;
            }
            let crtc = self
                .conn
                .randr_get_crtc_info(info.crtc, resources.config_timestamp)
                .map_err(failed)?
                .reply()
                .map_err(failed)?;
            // The output's millimetres are those of the panel; turned a quarter, its pixels are not.
            let turned = u16::from(crtc.rotation)
                & (u16::from(randr::Rotation::ROTATE90) | u16::from(randr::Rotation::ROTATE270))
                != 0;
            let (width_mm, height_mm) = if turned {
                (info.mm_height, info.mm_width)
            } else {
                (info.mm_width, info.mm_height)
            };
            outputs.push(Monitor {
                x: i32::from(crtc.x),
                y: i32::from(crtc.y),
                width: u32::from(crtc.width),
                height: u32::from(crtc.height),
                width_mm,
                height_mm,
            });
        }
        Ok(outputs)
    }

    /// Who holds the screen's system tray selection (`_NET_SYSTEM_TRAY_S<n>`): nobody, a Tray
    /// bridge, or an XEmbed tray of the Host's.
    pub fn tray_owner(&self) -> Result<TrayOwner, String> {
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
            return Ok(TrayOwner::Nobody);
        }
        let owner = self
            .conn
            .get_selection_owner(atom)
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .owner;
        if owner == x11rb::NONE {
            return Ok(TrayOwner::Nobody);
        }
        let class = self
            .conn
            .get_property(false, owner, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 64)
            .map_err(failed)?
            .reply();
        match class {
            Ok(class) if class.value == crate::tray::CLASS => Ok(TrayOwner::Bridge),
            Ok(_) => Ok(TrayOwner::Host),
            // The owner's window went as it was asked about, and the selection with it.
            Err(ReplyError::X11Error(_)) => Ok(TrayOwner::Nobody),
            Err(e) => Err(failed(e)),
        }
    }

    /// Asks the client window `window` to close, as the close button of its window manager's
    /// frame does: with `WM_DELETE_WINDOW` (ICCCM). What it does then is its program's to choose:
    /// an application that lives in the tray hides its window there.
    pub fn close(&self, window: u32) -> Result<(), String> {
        let event = close_request(self.protocols_atom, self.delete_atom, window);
        self.conn
            .send_event(false, window, EventMask::NO_EVENT, event)
            .map_err(failed)?
            .check()
            .map_err(failed)
    }

    /// Whether the window manager keeps the client window `window` in the iconic state (ICCCM's
    /// `WM_STATE`): minimized, mapped or not, as a window manager that minimizes windows keeps one
    /// it minimized; a window its application hid is withdrawn instead. False when the window is
    /// gone or has no such state.
    pub fn iconic(&self, window: u32) -> bool {
        const ICONIC: u32 = 3;
        let Some(atom) = self
            .conn
            .intern_atom(true, b"WM_STATE")
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.atom)
            .filter(|atom| *atom != x11rb::NONE)
        else {
            return false;
        };
        self.conn
            .get_property(false, window, atom, atom, 0, 2)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().and_then(|mut values| values.next()))
            == Some(ICONIC)
    }

    /// Whether the keyboard's input focus is in the client window `window`: on it, or on a window
    /// inside it. Not when the focus is on no window or follows the pointer.
    pub fn focused(&self, window: u32) -> bool {
        let focus = self
            .conn
            .get_input_focus()
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.focus);
        focus.is_some_and(|focus| self.within(focus, window))
    }

    /// Whether `inner` is `outer` or lies inside it, following the parents up to the root.
    fn within(&self, mut inner: u32, outer: u32) -> bool {
        // The focus's None and PointerRoot name no window.
        const NO_WINDOW: [u32; 2] = [0, 1];
        for _ in 0..=DEPTH * 2 {
            if inner == outer {
                return true;
            }
            if NO_WINDOW.contains(&inner) || inner == self.root {
                return false;
            }
            match self
                .conn
                .query_tree(inner)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
            {
                Some(tree) => inner = tree.parent,
                None => return false,
            }
        }
        false
    }

    /// Asks the window manager to activate `window`, which gives it the focus, as a pager asks for
    /// its user (EWMH's `_NET_ACTIVE_WINDOW`, the source a pager): the focus is the window
    /// manager's to give.
    pub fn activate(&self, window: u32) -> Result<(), String> {
        const PAGER: u32 = 2;
        let atom = self
            .conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .atom;
        // A real time, which some window managers want of a request to activate a window.
        let time = self.server_time().unwrap_or(x11rb::CURRENT_TIME);
        let event = ClientMessageEvent::new(32, window, atom, [PAGER, time, 0, 0, 0]);
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )
            .map_err(failed)?
            .check()
            .map_err(failed)
    }

    /// Presses and releases Return as the keyboard does (XTest), while the input focus is in
    /// `window`, and only then; says whether it did. A program takes such a key as the user's, as
    /// it may not take one sent to its window (`SendEvent`), and the key goes where the focus is:
    /// so the X server is held (`GrabServer`) from the look at the focus to the key's release, and
    /// no other client, the window manager or one the user types into, can move the focus in
    /// between and receive a Return not meant for it. Fails without the XTest extension or a key
    /// for Return.
    pub fn press_return(&self, window: u32) -> Result<bool, String> {
        /// The key symbol Return (`XK_Return`).
        const RETURN: u32 = 0xff0d;
        let key = self.keycode_of(RETURN)?;
        self.conn.grab_server().map_err(failed)?;
        let pressed = self.press_if_focused(window, key);
        let ungrabbed = self.conn.ungrab_server().map_err(failed);
        let _ = self.conn.flush();
        ungrabbed?;
        pressed
    }

    /// Presses and releases `key` (XTest) when the input focus is in `window`, while the server is
    /// held ([`Self::press_return`]).
    fn press_if_focused(&self, window: u32, key: u8) -> Result<bool, String> {
        use x11rb::protocol::xproto::{KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
        use x11rb::protocol::xtest::ConnectionExt as _;
        if !self.focused(window) {
            return Ok(false);
        }
        for kind in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
            self.conn
                .xtest_fake_input(kind, key, x11rb::CURRENT_TIME, self.root, 0, 0, 0)
                .map_err(failed)?;
        }
        // A question answered after both: the server has made the key's events, which go where
        // the focus is, before it is let go.
        self.conn
            .get_input_focus()
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        Ok(true)
    }

    /// The key that gives `keysym` unshifted, by the keyboard's mapping.
    fn keycode_of(&self, keysym: u32) -> Result<u8, String> {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let mapping = self
            .conn
            .get_keyboard_mapping(first, last - first + 1)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let per_key = usize::from(mapping.keysyms_per_keycode).max(1);
        mapping
            .keysyms
            .chunks(per_key)
            .position(|symbols| symbols.first() == Some(&keysym))
            .and_then(|index| u8::try_from(usize::from(first) + index).ok())
            .ok_or_else(|| failed("no key gives Return"))
    }

    /// Asks the window manager to mark `window` as one that wants the user: EWMH's
    /// `_NET_WM_STATE_DEMANDS_ATTENTION`, which a client other than the window's (a pager) may
    /// ask for, and which i3 takes for urgency.
    pub fn demand_attention(&self, window: u32) -> Result<(), String> {
        let atom = |name: &str| -> Result<u32, String> {
            Ok(self
                .conn
                .intern_atom(false, name.as_bytes())
                .map_err(failed)?
                .reply()
                .map_err(failed)?
                .atom)
        };
        // Add, the state, no second state, and a pager's request.
        const ADD: u32 = 1;
        const PAGER: u32 = 2;
        let event = ClientMessageEvent::new(
            32,
            window,
            atom("_NET_WM_STATE")?,
            [ADD, atom("_NET_WM_STATE_DEMANDS_ATTENTION")?, 0, PAGER, 0],
        );
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )
            .map_err(failed)?
            .check()
            .map_err(failed)
    }

    /// The screen's size in pixels and in millimetres, as the X server declares them: width in
    /// pixels, width in millimetres, height in pixels, height in millimetres.
    pub fn screen_with_mm(&self) -> (u32, u32, u32, u32) {
        let screen = &self.conn.setup().roots[self.screen];
        (
            u32::from(screen.width_in_pixels),
            u32::from(screen.width_in_millimeters),
            u32::from(screen.height_in_pixels),
            u32::from(screen.height_in_millimeters),
        )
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
        self.scan(false)
    }

    /// The icons that processes in `pids` docked in a tray (`_XEMBED_INFO`), wherever they are
    /// embedded: in a tray of the desktop's, or in a Tray bridge's strip.
    pub fn tray_icons(&self, pids: &[u32]) -> Result<Vec<Window>, String> {
        Ok(self
            .scan(true)?
            .into_iter()
            .filter(|icon| pids.contains(&icon.pid))
            .collect())
    }

    /// Double-clicks `icon` with the left button at its middle, as a person does on an icon in a
    /// tray: two presses and releases, stamped with the server's time, which the program takes
    /// for one double click. The events name no root window, as the Tray bridge's clicks do, so
    /// Wine places them where Windows believes the icon is.
    pub fn double_click(&self, icon: &Window) -> Result<(), String> {
        let time = self.server_time()?;
        let (x, y) = (
            i16::try_from(icon.width / 2).unwrap_or(0),
            i16::try_from(icon.height / 2).unwrap_or(0),
        );
        let pressed = KeyButMask::from(0u16);
        for (later, response_type, state) in [
            (0, BUTTON_PRESS_EVENT, pressed),
            (0, BUTTON_RELEASE_EVENT, KeyButMask::BUTTON1),
            (1, BUTTON_PRESS_EVENT, pressed),
            (1, BUTTON_RELEASE_EVENT, KeyButMask::BUTTON1),
        ] {
            let event = ButtonPressEvent {
                response_type,
                detail: 1,
                sequence: 0,
                time: time.wrapping_add(later),
                root: x11rb::NONE,
                event: icon.id,
                child: x11rb::NONE,
                root_x: 0,
                root_y: 0,
                event_x: x,
                event_y: y,
                state,
                same_screen: true,
            };
            self.conn
                .send_event(false, icon.id, EventMask::NO_EVENT, event)
                .map_err(failed)?;
        }
        self.conn.flush().map_err(failed)
    }

    /// The server's time now, as it stamps a change to a property of a window of ya-line's own.
    fn server_time(&self) -> Result<u32, String> {
        let conn = &self.conn;
        let atom = conn
            .intern_atom(false, b"_YA_LINE_TIME")
            .map_err(failed)?
            .reply()
            .map_err(failed)?
            .atom;
        let window = conn.generate_id().map_err(failed)?;
        conn.create_window(
            0,
            window,
            self.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(failed)?;
        conn.change_property32(PropMode::APPEND, window, atom, AtomEnum::CARDINAL, &[])
            .map_err(failed)?;
        conn.flush().map_err(failed)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let time = loop {
            match conn.poll_for_event().map_err(failed)? {
                Some(Event::PropertyNotify(e)) if e.window == window => break Some(e.time),
                Some(_) => {}
                None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                None => break None,
            }
        };
        let _ = conn.destroy_window(window);
        let _ = conn.flush();
        time.ok_or_else(|| failed("the server did not tell its time"))
    }

    /// The client windows of the display, as [`Self::windows`] tells them: the icons docked in a
    /// tray only, or every other.
    fn scan(&self, docked_only: bool) -> Result<Vec<Window>, String> {
        let conn = &self.conn;
        let all = below(self.root, docked_only, |level| {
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
            Ok(next)
        })?;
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
            if docked[i] != docked_only {
                continue;
            }
            found.push(Window {
                id,
                pid,
                override_redirect: attributes.override_redirect,
                transient: transient[i].is_some_and(|w| w != 0),
                owner: transient[i].filter(|w| *w != 0),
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

/// Sends what `conn` has yet to send, then waits until the display says something or one of
/// `others` can be read, for `limit` at the most, or for good without one. An event that was read
/// already is given at once instead: a round trip, and a flush that has to wait, read the events
/// that arrive meanwhile, and the display's socket can then be quiet while they wait to be handled.
pub(crate) fn wait<S: Stream + AsFd>(
    conn: &RustConnection<S>,
    others: &[BorrowedFd<'_>],
    limit: Option<Duration>,
) -> Result<Option<Event>, ConnectionError> {
    conn.flush()?;
    if let Some(event) = conn.poll_for_event()? {
        return Ok(Some(event));
    }
    let mut fds = vec![PollFd::new(conn.stream(), PollFlags::IN)];
    fds.extend(others.iter().map(|fd| PollFd::new(fd, PollFlags::IN)));
    let limit = limit.and_then(|limit| Timespec::try_from(limit).ok());
    let _ = poll(&mut fds, limit.as_ref());
    Ok(None)
}

/// The windows below `root`, level by level, where `children` gives those of a whole level: as far
/// down as [`DEPTH`], and for the icons docked in a tray to the end of the tree. Xfce's panel runs
/// its tray as a program of its own, so the icon there is in a socket of the tray's, in a plug of
/// that program's, in a socket of the panel's.
fn below(
    root: XId,
    docked_only: bool,
    children: impl Fn(&[XId]) -> Result<Vec<XId>, String>,
) -> Result<Vec<XId>, String> {
    let levels = if docked_only { usize::MAX } else { DEPTH + 1 };
    let mut all = Vec::new();
    let mut level = vec![root];
    for _ in 0..levels {
        level = children(&level)?;
        if level.is_empty() {
            break;
        }
        all.extend(&level);
    }
    Ok(all)
}

/// The window that names the window manager: the one the root window's `_NET_SUPPORTING_WM_CHECK`
/// names (`check` reads that property of a window), as long as it names itself in its own, as EWMH
/// has it. A stale property can name a window another program has since, which names none, or
/// another.
fn supporting_window(root: u32, check: impl Fn(u32) -> Option<u32>) -> Option<u32> {
    let window = check(root)?;
    (check(window)? == window).then_some(window)
}

/// The first 32-bit value of a property of each window, `None` where it has none.
fn card32_of(
    conn: &Conn,
    windows: &[XId],
    property: u32,
    kind: u32,
) -> Result<Vec<Option<u32>>, String> {
    let cookies: Vec<Cookie<'_, Conn, _>> = windows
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
fn exists_of(conn: &Conn, windows: &[XId], property: u32) -> Result<Vec<bool>, String> {
    let cookies: Vec<Cookie<'_, Conn, _>> = windows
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::Write as _;
    use std::net::TcpListener;
    use x11rb::protocol::xproto::{MAP_NOTIFY_EVENT, MapNotifyEvent, Setup};

    /// The limit of a wait that is in vain.
    pub(crate) const A_MOMENT: Duration = Duration::from_millis(100);

    /// A display that takes connections and never answers, and its name.
    pub(crate) fn silent_display() -> (TcpListener, String) {
        let silent = (100..400).find_map(|n| {
            let listener = TcpListener::bind(("127.0.0.1", 6000 + n)).ok()?;
            Some((listener, format!("127.0.0.1:{n}")))
        });
        silent.expect("a free port for a display")
    }

    /// What `ask` gives, unless it still waits after ten seconds.
    pub(crate) fn in_time<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> T {
        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::spawn(move || answer.send(ask()));
        answered
            .recv_timeout(Duration::from_secs(10))
            .expect("it waits without end")
    }

    #[test]
    fn a_display_that_takes_the_connection_and_never_answers_is_given_up() {
        let (_listener, name) = silent_display();
        let opened = in_time(move || Display::connect(Some(&name), A_MOMENT));
        let why = opened.unwrap_err();
        assert_eq!(why, "the X display: it did not answer in time");
    }

    #[test]
    fn a_display_with_no_room_for_one_more_connection_is_given_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("X1");
        let (family, kind) = (AddressFamily::UNIX, SocketType::STREAM);
        let listener = rustix::net::socket(family, kind, None).unwrap();
        rustix::net::bind(&listener, &SocketAddrUnix::new(&path).unwrap()).unwrap();
        rustix::net::listen(&listener, 0).unwrap();
        // The only place for one that waits.
        let _waits = UnixStream::connect(&path).unwrap();
        let address = ConnectAddress::Socket(path.to_str().unwrap().to_owned());
        assert!(in_time(move || open_stream(&address, A_MOMENT)).is_err());
    }

    #[test]
    fn a_connection_that_waited_in_vain_counts_as_broken() {
        let (ours, mut display) = UnixStream::pair().unwrap();
        let (stream, _) = DefaultStream::from_unix_stream(ours).unwrap();
        let stream = Limited::new(stream, A_MOMENT);
        let read = |stream: &Limited| {
            stream.poll(PollMode::Readable)?;
            stream.read(&mut [0; 1], &mut Vec::new())
        };
        display.write_all(b"a").unwrap();
        assert_eq!(read(&stream).unwrap(), 1);
        let (stream, waited) = in_time(move || {
            let waited = read(&stream);
            (stream, waited)
        });
        assert_eq!(waited.unwrap_err().kind(), io::ErrorKind::TimedOut);
        // An answer that comes late does not mend it.
        display.write_all(b"b").unwrap();
        assert!(stream.read(&mut [0; 1], &mut Vec::new()).is_err());
    }

    #[test]
    fn the_window_manager_is_named_by_a_window_that_names_itself() {
        let named = |pairs: &[(u32, u32)]| {
            let map: HashMap<u32, u32> = pairs.iter().copied().collect();
            move |window: u32| map.get(&window).copied()
        };
        assert_eq!(supporting_window(1, named(&[(1, 7), (7, 7)])), Some(7));
        // A stale property: the window it names is another program's now, naming none or another.
        assert_eq!(supporting_window(1, named(&[(1, 7)])), None);
        assert_eq!(supporting_window(1, named(&[(1, 7), (7, 9), (9, 9)])), None);
        assert_eq!(supporting_window(1, named(&[])), None);
    }

    #[test]
    fn an_event_read_already_is_given_at_once_while_the_displays_socket_is_quiet() {
        let (ours, mut display) = UnixStream::pair().unwrap();
        let (stream, _) = DefaultStream::from_unix_stream(ours).unwrap();
        let setup = Setup {
            resource_id_mask: 0xff,
            ..Setup::default()
        };
        let conn = RustConnection::for_connected_stream(stream, setup).unwrap();
        // Two windows map at once: a look for an event reads both, and gives the first.
        for window in [1, 2] {
            let mapped = MapNotifyEvent {
                response_type: MAP_NOTIFY_EVENT,
                window,
                ..MapNotifyEvent::default()
            };
            display.write_all(&<[u8; 32]>::from(mapped)).unwrap();
        }
        let window = |event| match event {
            Some(Event::MapNotify(ev)) => Some(ev.window),
            _ => None,
        };
        assert_eq!(window(conn.poll_for_event().unwrap()), Some(1));
        let limit = Duration::from_secs(1);
        assert_eq!(window(wait(&conn, &[], Some(limit)).unwrap()), Some(2));
        // Nothing more: it waits.
        let limit = Duration::from_millis(1);
        assert_eq!(window(wait(&conn, &[], Some(limit)).unwrap()), None);
    }

    #[test]
    fn a_docked_icon_is_looked_for_to_the_end_of_the_tree_and_a_window_within_its_frames() {
        // Each window holds the next one, down to the seventh.
        let children = |level: &[XId]| Ok(level.iter().map(|w| w + 1).filter(|w| *w < 8).collect());
        assert_eq!(below(1, true, children), Ok(vec![2, 3, 4, 5, 6, 7]));
        assert_eq!(below(1, false, children), Ok(vec![2, 3, 4, 5]));
    }
}
