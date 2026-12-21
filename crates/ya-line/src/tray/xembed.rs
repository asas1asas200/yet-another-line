//! The X side of the Tray bridge: an XEmbed tray manager, after freedesktop.org's System Tray
//! Protocol and XEmbed, that holds its icons in one window off the screen, each in a place of its
//! own.
//!
//! An icon off the screen is still drawn: the window that holds the icons is redirected with the
//! Composite extension, so the server draws them to memory wherever they lie. Damage says when the
//! icon changed, and the bridge then reads its picture. A click reaches the icon as a synthetic
//! event (see `Tray::click`).

use std::collections::{HashMap, VecDeque};
use std::io::Read as _;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::xfixes::{
    ConnectionExt as _, SaveSetMapping, SaveSetMode, SaveSetTarget, SelectionEventMask,
};
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ButtonPressEvent,
    ChangeWindowAttributesAux, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _,
    CreateWindowAux, EventMask, ImageFormat, ImageOrder, KeyButMask, PropMode,
    SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, VisualClass, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use super::sni::{self, Actions, Item, Observer, Pixmaps, Watching};
use super::{CLASS, Command, Event as ItemEvent, Looks, Options, State, Waker};

/// `SYSTEM_TRAY_REQUEST_DOCK`, the opcode of an icon that asks to be docked.
const REQUEST_DOCK: u32 = 0;
/// `XEMBED_EMBEDDED_NOTIFY`, which tells an icon that it was docked.
const EMBEDDED_NOTIFY: u32 = 0;
/// `XEMBED_MAPPED`, the flag of `_XEMBED_INFO` by which an icon asks to be shown.
const XEMBED_MAPPED: u32 = 1;
/// Where the windows that hold icons lie: off every screen, so that nothing of them shows, while
/// they stay mapped, which an icon needs to be drawn at all.
const OFF_SCREEN: i16 = -16384;
/// The largest icon held, in either direction; a larger window is held at this size.
const LARGEST: u16 = 256;
/// How long after a change of an icon its picture is read: Wine may draw it in more than one
/// step.
const SETTLE: Duration = Duration::from_millis(30);
/// How long after a read of an icon's picture that gave nothing it is read again, while it was
/// never shown, and how many times.
const RETRY: Duration = Duration::from_millis(250);
const RETRIES: u8 = 40;
/// How long the server may take to tell its time at the start.
const TIME_LIMIT: Duration = Duration::from_secs(5);
/// The most events handled before the bridge looks at its commands and icons again.
const BATCH: usize = 64;
/// The most events kept in the bridge's state.
const EVENTS_KEPT: usize = 256;
/// How long the selection a tray of the Host's let go stays free before the bridge takes it: a
/// panel that starts again takes it back first, also one that, finding it held, would not take
/// it from its owner (ADR 0007).
const GRACE: Duration = Duration::from_secs(2);

/// Runs the bridge on its thread: says on `ready` whether it could start, then serves until it is
/// told to stop or the display goes.
pub(super) fn run(
    options: Options,
    shared: &Mutex<State>,
    waker: &Arc<Waker>,
    inbox: &Receiver<Command>,
    woken: &UnixStream,
    ready: &Sender<Result<(), String>>,
) {
    let mut tray = match Tray::connect(options, shared, waker) {
        Ok(tray) => tray,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    if let Err(e) = tray.settle() {
        let _ = ready.send(Err(e));
        return;
    }
    let _ = ready.send(Ok(()));
    // After the bridge counts as started: its owner does not wait for the session bus, which
    // the X side does not need.
    tray.observe();
    if tray.serve(inbox, woken) == Ending::Stop {
        tray.leave();
    }
}

/// How serving ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Told to stop: the bridge gives up the selection and its icons.
    Stop,
    /// Told to end as a killed process does, or the display went: nothing is given back.
    Abandon,
}

struct Atoms {
    selection: u32,
    opcode: u32,
    manager: u32,
    xembed: u32,
    xembed_info: u32,
    orientation: u32,
    visual: u32,
    pid: u32,
    window_type: u32,
    window_type_dnd: u32,
    /// A property of the bridge's own window, changed to learn the server's time.
    time: u32,
    /// The property of the bridge's window that names the Environment it serves.
    environment: u32,
}

impl Atoms {
    fn intern(conn: &RustConnection, screen: usize) -> Result<Self, String> {
        let names = [
            format!("_NET_SYSTEM_TRAY_S{screen}"),
            "_NET_SYSTEM_TRAY_OPCODE".into(),
            "MANAGER".into(),
            "_XEMBED".into(),
            "_XEMBED_INFO".into(),
            "_NET_SYSTEM_TRAY_ORIENTATION".into(),
            "_NET_SYSTEM_TRAY_VISUAL".into(),
            "_NET_WM_PID".into(),
            "_NET_WM_WINDOW_TYPE".into(),
            "_NET_WM_WINDOW_TYPE_DND".into(),
            "_YA_LINE_TRAY_TIME".into(),
            "_YA_LINE_ENVIRONMENT".into(),
        ];
        let cookies = names
            .iter()
            .map(|name| conn.intern_atom(false, name.as_bytes()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(x_failed)?;
        let atoms = cookies
            .into_iter()
            .map(|cookie| cookie.reply().map(|r| r.atom))
            .collect::<Result<Vec<_>, _>>()
            .map_err(x_failed)?;
        Ok(Self {
            selection: atoms[0],
            opcode: atoms[1],
            manager: atoms[2],
            xembed: atoms[3],
            xembed_info: atoms[4],
            orientation: atoms[5],
            visual: atoms[6],
            pid: atoms[7],
            window_type: atoms[8],
            window_type_dnd: atoms[9],
            time: atoms[10],
            environment: atoms[11],
        })
    }
}

fn x_failed(e: impl std::fmt::Display) -> String {
    format!("the X display failed the Tray bridge: {e}")
}

/// One icon the bridge holds.
struct Icon {
    /// Its place in the strip: the icon lies `slot` times `LARGEST` pixels from the strip's left.
    slot: u16,
    /// Its Damage object, which reports its changes.
    damage: u32,
    width: u16,
    height: u16,
    /// When its picture is to be read.
    due: Option<Instant>,
    /// The picture shown last, as `argb` gives it.
    picture: Option<Vec<u8>>,
    /// Its item at the StatusNotifierItem host, once it had a picture to show.
    item: Option<Item>,
    /// Whether the watcher took the item.
    registered: bool,
    /// What its picture shows, by the owner's rules, once a picture was read.
    looks: Option<Looks>,
    /// Whether its item asks for attention, as the host was last told.
    attention: bool,
    /// Whether it is unmapped, as its `_XEMBED_INFO` asks.
    hidden: bool,
    /// How many reads gave no picture since it was docked, while none was shown.
    retries: u8,
}

struct Tray<'a> {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    /// The bridge's window: it owns the selection and receives the icons' requests.
    manager: Window,
    /// The window off the screen that holds every icon, each in a place of its own, for as long
    /// as the bridge runs. One window for the bridge's life rather than one an icon: sway 1.9
    /// with wlroots 0.17 ends when some ten X windows are mapped and destroyed within a few
    /// milliseconds, and Wine makes an icon's window anew, twice, each time it docks the icon
    /// again; the icons, inside the strip, are no windows of the screen's.
    strip: Window,
    /// How many icons the strip has room for.
    room: u16,
    /// Whether the server sends image bytes least significant first.
    lsb_first: bool,
    /// Whether the bridge holds the selection.
    holds: bool,
    /// The server time it took the selection at, which it gives the selection up with: the
    /// release then cannot take the selection from a tray that took it since (ICCCM).
    taken_at: u32,
    /// Until when a selection that a tray of the Host's let go is left to that tray.
    left_until: Option<Instant>,
    /// Whether the bridge takes the selection once the server tells its time.
    taking: bool,
    icons: HashMap<Window, Icon>,
    /// Icons to click once the server tells its time.
    clicks: Vec<Window>,
    /// Events read while waiting for something else, handled first.
    backlog: VecDeque<Event>,
    options: Options,
    shared: &'a Mutex<State>,
    waker: &'a Arc<Waker>,
    /// Who runs the StatusNotifierItem watcher, as last told; `None` when none runs.
    watcher: Option<String>,
    /// Whether a StatusNotifierItem host is registered with it, as last told.
    host: bool,
    /// Whether it was asked to keep the icons with no host too ([`super::Bridge::keep`]).
    kept: bool,
    /// Tells the bridge about the watcher while it runs.
    observer: Option<Observer>,
}

impl<'a> Tray<'a> {
    fn connect(
        options: Options,
        shared: &'a Mutex<State>,
        waker: &'a Arc<Waker>,
    ) -> Result<Self, String> {
        let (conn, screen_number) = x11rb::connect(options.display.as_deref())
            .map_err(|e| format!("cannot connect to the X display: {e}"))?;
        // Each extension must be told the version the client speaks before it is used.
        conn.xfixes_query_version(5, 0)
            .map_err(x_failed)?
            .reply()
            .map_err(|_| "the X display has no XFixes extension".to_owned())?;
        conn.damage_query_version(1, 1)
            .map_err(x_failed)?
            .reply()
            .map_err(|_| "the X display has no Damage extension".to_owned())?;
        conn.composite_query_version(0, 4)
            .map_err(x_failed)?
            .reply()
            .map_err(|_| "the X display has no Composite extension".to_owned())?;
        let atoms = Atoms::intern(&conn, screen_number)?;
        let setup = conn.setup();
        let screen = &setup.roots[screen_number];
        let root = screen.root;
        let lsb_first = setup.image_byte_order == ImageOrder::LSB_FIRST;
        // An icon drawn in a visual with alpha keeps its transparency; without one it would be
        // drawn on a background of its own.
        let visual = screen
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| d.visuals.iter())
            .find(|v| {
                v.class == VisualClass::TRUE_COLOR
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff_0000, 0xff00, 0xff)
            })
            .map_or(screen.root_visual, |v| v.visual_id);
        let manager = conn.generate_id().map_err(x_failed)?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            manager,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(x_failed)?;
        // The class tells another bridge that the selection is a bridge's; Doctor can tell the
        // bridge from a tray of the Host's by it too. The Environment it serves tells a successor
        // whether it may take the selection over.
        conn.change_property8(
            PropMode::REPLACE,
            manager,
            atoms.environment,
            AtomEnum::STRING,
            options.environment.as_bytes(),
        )
        .map_err(x_failed)?;
        conn.change_property8(
            PropMode::REPLACE,
            manager,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            CLASS,
        )
        .map_err(x_failed)?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms.orientation,
            AtomEnum::CARDINAL,
            &[0],
        )
        .map_err(x_failed)?;
        conn.change_property32(
            PropMode::REPLACE,
            manager,
            atoms.visual,
            AtomEnum::VISUALID,
            &[visual],
        )
        .map_err(x_failed)?;
        let strip = conn.generate_id().map_err(x_failed)?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            strip,
            root,
            OFF_SCREEN,
            OFF_SCREEN,
            LARGEST,
            LARGEST,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .map_err(x_failed)?;
        conn.change_property8(
            PropMode::REPLACE,
            strip,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            CLASS,
        )
        .map_err(x_failed)?;
        // A compositor such as sway gives the keyboard to an override-redirect window of no type
        // that maps; this type is one it leaves alone.
        conn.change_property32(
            PropMode::REPLACE,
            strip,
            atoms.window_type,
            AtomEnum::ATOM,
            &[atoms.window_type_dnd],
        )
        .map_err(x_failed)?;
        // Drawn to memory, so that the icons are drawn although they lie off the screen.
        conn.composite_redirect_window(strip, Redirect::AUTOMATIC)
            .map_err(x_failed)?;
        conn.map_window(strip).map_err(x_failed)?;
        // Told when the selection changes hands, the bridge can take it when a tray goes.
        conn.xfixes_select_selection_input(
            manager,
            atoms.selection,
            SelectionEventMask::SET_SELECTION_OWNER
                | SelectionEventMask::SELECTION_WINDOW_DESTROY
                | SelectionEventMask::SELECTION_CLIENT_CLOSE,
        )
        .map_err(x_failed)?;
        Ok(Self {
            conn,
            root,
            atoms,
            manager,
            strip,
            room: 1,
            lsb_first,
            holds: false,
            left_until: None,
            taking: false,
            taken_at: CURRENT_TIME,
            icons: HashMap::new(),
            clicks: Vec::new(),
            backlog: VecDeque::new(),
            options,
            shared,
            waker,
            watcher: None,
            host: false,
            kept: false,
            observer: None,
        })
    }

    /// Starts watching the StatusNotifierItem watcher: what it learns comes as commands.
    fn observe(&mut self) {
        let waker = Arc::clone(self.waker);
        let tell = Arc::new(move |watching| waker.send(Command::Watcher(watching)));
        match sni::observe(self.options.bus.as_deref(), tell) {
            Ok(observer) => self.observer = Some(observer),
            Err(e) => self.note(e),
        }
    }

    /// Takes the selection over from this Environment's bridge, when told to, or stands by: a free
    /// selection is taken once a StatusNotifierItem host is known to be there (`may_take`).
    fn settle(&mut self) -> Result<(), String> {
        let time = self.server_time()?;
        let owner = self.owner();
        if self.options.take_over
            && owner.is_some_and(|o| o != NONE && self.is_bridge(o) && self.serves_ours(o))
        {
            self.take(time);
        } else if owner.is_some_and(|o| o != NONE) {
            self.note("stands by: another XEmbed tray holds the selection");
        }
        self.publish();
        Ok(())
    }

    /// Takes the selection at the server's next time if the bridge may now: it is free, the
    /// selection a tray of the Host's let go has been left to it long enough, and a
    /// StatusNotifierItem host shows items, or the bridge was asked to keep the icons. Without
    /// either, the icon would show nowhere, and the selection held would only keep a panel's tray
    /// from it.
    fn may_take(&mut self) {
        let wanted = !self.holds && !self.taking && (self.host || self.kept);
        if takes_now(wanted, &mut self.left_until, Instant::now()) && self.owner() == Some(NONE) {
            self.taking = true;
            self.ask_time();
        }
    }

    /// The server's time now, which taking a selection needs (ICCCM): a change of a property of
    /// the bridge's window reports it. Other events read meanwhile are kept for later.
    fn server_time(&mut self) -> Result<u32, String> {
        self.ask_time();
        self.conn.flush().map_err(x_failed)?;
        let deadline = Instant::now() + TIME_LIMIT;
        loop {
            match self.conn.poll_for_event().map_err(x_failed)? {
                Some(Event::PropertyNotify(ev))
                    if ev.window == self.manager && ev.atom == self.atoms.time =>
                {
                    return Ok(ev.time);
                }
                Some(other) => self.backlog.push_back(other),
                None if Instant::now() > deadline => {
                    return Err("the X display did not tell its time".into());
                }
                None => {
                    let wait = Timespec {
                        tv_sec: 0,
                        tv_nsec: 20_000_000,
                    };
                    let _ = poll(
                        &mut [PollFd::new(self.conn.stream(), PollFlags::IN)],
                        Some(&wait),
                    );
                }
            }
        }
    }

    /// Asks the server for its time: it answers with a `PropertyNotify` on the bridge's window.
    fn ask_time(&self) {
        let _ = self.conn.change_property32(
            PropMode::APPEND,
            self.manager,
            self.atoms.time,
            AtomEnum::CARDINAL,
            &[],
        );
    }

    /// Takes the selection at `time` when nobody holds it, or when another bridge does and this
    /// one takes over, and announces it: Wine then docks its icons with this bridge.
    fn take(&mut self, time: u32) {
        let owner = self.owner();
        if owner == Some(self.manager) {
            self.holds = true;
            return;
        }
        let free = owner == Some(NONE);
        let bridge = owner.is_some_and(|o| o != NONE && self.is_bridge(o) && self.serves_ours(o));
        if !free && !(self.options.take_over && bridge) {
            self.holds = false;
            self.note("stands by: another XEmbed tray holds the selection");
            return;
        }
        let _ = self
            .conn
            .set_selection_owner(self.manager, self.atoms.selection, time);
        if self.owner() != Some(self.manager) {
            self.holds = false;
            self.note("stands by: another XEmbed tray took the selection first");
            return;
        }
        self.holds = true;
        self.taken_at = time;
        let announce = ClientMessageEvent::new(
            32,
            self.root,
            self.atoms.manager,
            [time, self.atoms.selection, self.manager, 0, 0],
        );
        let _ = self
            .conn
            .send_event(false, self.root, EventMask::STRUCTURE_NOTIFY, announce);
        let _ = self.conn.flush();
        self.note(if bridge {
            "took the XEmbed tray selection over from another bridge"
        } else {
            "holds the XEmbed tray selection"
        });
    }

    /// Whether `window` is a Tray bridge's, by its class.
    fn is_bridge(&self, window: Window) -> bool {
        self.conn
            .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|r| r.value == CLASS)
    }

    /// Whether the bridge's window `window` serves this bridge's Environment.
    fn serves_ours(&self, window: Window) -> bool {
        self.conn
            .get_property(
                false,
                window,
                self.atoms.environment,
                AtomEnum::STRING,
                0,
                256,
            )
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|r| r.value == self.options.environment.as_bytes())
    }

    fn owner(&self) -> Option<Window> {
        self.conn
            .get_selection_owner(self.atoms.selection)
            .ok()?
            .reply()
            .ok()
            .map(|r| r.owner)
    }

    fn serve(&mut self, inbox: &Receiver<Command>, mut woken: &UnixStream) -> Ending {
        loop {
            let mut drained = [0u8; 64];
            while woken.read(&mut drained).is_ok_and(|n| n > 0) {}
            while let Ok(command) = inbox.try_recv() {
                match command {
                    Command::Stop => {
                        // What has arrived is handled first, so that the bridge leaves knowing
                        // what it can: that a successor took the selection, or Wine an icon.
                        self.handle_received();
                        return Ending::Stop;
                    }
                    Command::Abandon => return Ending::Abandon,
                    Command::Activate(icon) => {
                        if self.icons.contains_key(&icon) {
                            self.clicks.push(icon);
                            self.ask_time();
                        }
                    }
                    Command::Watcher(watching) => self.follow_watcher(watching),
                    Command::Keep => {
                        if !self.kept {
                            self.kept = true;
                            self.note("keeps the icons with no StatusNotifierItem host too");
                        }
                        self.may_take();
                        self.publish();
                    }
                }
            }
            self.read_due();
            if self.left_until.is_some_and(|until| until <= Instant::now()) {
                self.may_take();
            }
            // Requests answered above may have read events: handle them, a batch at a time so
            // that commands and pictures are not kept waiting by a stream of events.
            for _ in 0..BATCH {
                let event = match self.backlog.pop_front() {
                    Some(event) => event,
                    None => match self.conn.poll_for_event() {
                        Ok(Some(event)) => event,
                        Ok(None) => break,
                        Err(_) => return Ending::Abandon,
                    },
                };
                self.handle(event);
            }
            if self.conn.flush().is_err() {
                return Ending::Abandon;
            }
            // A flush that had to wait reads what arrives meanwhile, and a batch may have left
            // events behind: the socket can then be quiet while events wait.
            match self.conn.poll_for_event() {
                Ok(Some(event)) => {
                    self.backlog.push_back(event);
                    continue;
                }
                Ok(None) => {}
                Err(_) => return Ending::Abandon,
            }
            if !self.backlog.is_empty() {
                continue;
            }
            let wait = self
                .icons
                .values()
                .filter_map(|icon| icon.due)
                .chain(self.left_until)
                .min()
                .map(|due| {
                    let left = due.saturating_duration_since(Instant::now());
                    Timespec {
                        tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
                        tv_nsec: i64::from(left.subsec_nanos()),
                    }
                });
            let mut fds = [
                PollFd::new(self.conn.stream(), PollFlags::IN),
                PollFd::new(&woken, PollFlags::IN),
            ];
            let _ = poll(&mut fds, wait.as_ref());
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::ClientMessage(ev)
                if ev.window == self.manager && ev.type_ == self.atoms.opcode =>
            {
                let data = ev.data.as_data32();
                if data[1] == REQUEST_DOCK {
                    self.dock(data[2]);
                }
            }
            Event::PropertyNotify(ev)
                if ev.window == self.manager && ev.atom == self.atoms.time =>
            {
                for icon in std::mem::take(&mut self.clicks) {
                    self.click(icon, ev.time);
                }
                if std::mem::take(&mut self.taking) && !self.holds && (self.host || self.kept) {
                    self.take(ev.time);
                    self.publish();
                }
            }
            Event::PropertyNotify(ev)
                if ev.atom == self.atoms.xembed_info && self.icons.contains_key(&ev.window) =>
            {
                self.follow_xembed_info(ev.window);
            }
            Event::DamageNotify(ev) => {
                let _ = self.conn.damage_subtract(ev.damage, NONE, NONE);
                if let Some(icon) = self.icons.get_mut(&ev.drawable) {
                    icon.due.get_or_insert_with(|| Instant::now() + SETTLE);
                }
            }
            Event::ConfigureNotify(ev) if ev.event != ev.window => {
                if let Some(icon) = self.icons.get_mut(&ev.window) {
                    let (width, height) = (ev.width.clamp(1, LARGEST), ev.height.clamp(1, LARGEST));
                    if (width, height) != (icon.width, icon.height) {
                        icon.width = width;
                        icon.height = height;
                        icon.due.get_or_insert_with(|| Instant::now() + SETTLE);
                    }
                    // Larger than its place, it would cover the next one.
                    if (width, height) != (ev.width, ev.height) {
                        let _ = self.conn.configure_window(
                            ev.window,
                            &ConfigureWindowAux::new()
                                .width(u32::from(width))
                                .height(u32::from(height)),
                        );
                    }
                }
            }
            Event::ReparentNotify(ev) => {
                // Docked elsewhere: another tray took the selection, and Wine docked the icon
                // with it. The event may be older than the bridge's own last reparenting of the
                // icon, so where the icon is now decides.
                if self.icons.contains_key(&ev.window)
                    && ev.parent != self.strip
                    && self.parent_of(ev.window) != Some(self.strip)
                {
                    let _ = self.conn.change_window_attributes(
                        ev.window,
                        &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
                    );
                    let _ = self.conn.xfixes_change_save_set(
                        SaveSetMode::DELETE,
                        SaveSetTarget::ROOT,
                        SaveSetMapping::UNMAP,
                        ev.window,
                    );
                    self.drop_icon(ev.window);
                    self.note(format!(
                        "an icon went to another tray (window {:#x})",
                        ev.window
                    ));
                }
            }
            Event::DestroyNotify(ev) => {
                if self.icons.contains_key(&ev.window) {
                    self.drop_icon(ev.window);
                    self.note(format!("an icon went away (window {:#x})", ev.window));
                }
            }
            Event::SelectionClear(ev) if ev.selection == self.atoms.selection => {
                self.holds = false;
                self.note("another XEmbed tray took the selection");
                self.publish();
            }
            Event::XfixesSelectionNotify(ev)
                if ev.selection == self.atoms.selection && !self.holds && ev.owner == NONE =>
            {
                self.note("the XEmbed tray went");
                // Left to a panel that starts again for a moment; then who holds it decides.
                self.left_until = Some(Instant::now() + GRACE);
                self.publish();
            }
            Event::SelectionRequest(ev) if ev.selection == self.atoms.selection => {
                // Nothing is converted: the refusal is a notification with no property (ICCCM).
                let refusal = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: ev.time,
                    requestor: ev.requestor,
                    selection: ev.selection,
                    target: ev.target,
                    property: NONE,
                };
                let _ = self
                    .conn
                    .send_event(false, ev.requestor, EventMask::NO_EVENT, refusal);
            }
            // Errors come from requests about windows that went meanwhile.
            _ => {}
        }
    }

    /// Handles every event that has arrived and none more.
    fn handle_received(&mut self) {
        loop {
            let event = match self.backlog.pop_front() {
                Some(event) => event,
                None => match self.conn.poll_for_event() {
                    Ok(Some(event)) => event,
                    Ok(None) | Err(_) => return,
                },
            };
            self.handle(event);
        }
    }

    /// Docks the icon of window `icon`, as it asked.
    fn dock(&mut self, icon: Window) {
        // A request sent before another tray took the selection: answered, it would take the
        // icon from that tray.
        if !self.holds {
            self.note(format!(
                "left an icon undocked: another XEmbed tray holds the selection (window {icon:#x})"
            ));
            return;
        }
        if let Some(held) = self.icons.get(&icon) {
            // Asked again, as Wine asks every tray that announces itself: embed it again.
            let slot = held.slot;
            self.embed(icon, slot);
            return;
        }
        // Told of the icon's end before anything else: Wine makes an icon's window anew each time
        // it docks the icon again in a tray whose visual differs from the window's, and so may
        // destroy the window it asked for a moment after asking. Gone after this, the window is
        // told of; gone before it, it has no geometry.
        let _ = self.conn.change_window_attributes(
            icon,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
        );
        let Some(geometry) = self
            .conn
            .get_geometry(icon)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return;
        };
        let pid = self.pid_of(icon);
        let whose = format!("window {icon:#x}, process {}", pid.unwrap_or(0));
        // Only an XEmbed client's window, which carries `_XEMBED_INFO`, as Wine's icon windows
        // do before they ask: named in a request, any other window of the Session's, such as an
        // application's own, would be moved off the screen and read.
        let refusal = if self.xembed_flags(icon).is_none() {
            Some("left a window that is no XEmbed icon undocked")
        } else if !(self.options.accept)(pid) {
            Some("left an icon that is not its Session's undocked")
        } else {
            None
        };
        if let Some(refusal) = refusal {
            let _ = self.conn.change_window_attributes(
                icon,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
            self.note(format!("{refusal} ({whose})"));
            return;
        }
        let (width, height) = (
            geometry.width.clamp(1, LARGEST),
            geometry.height.clamp(1, LARGEST),
        );
        let Ok(damage) = self.conn.generate_id() else {
            return;
        };
        if (width, height) != (geometry.width, geometry.height) {
            let _ = self.conn.configure_window(
                icon,
                &ConfigureWindowAux::new()
                    .width(u32::from(width))
                    .height(u32::from(height)),
            );
        }
        // The first place free; the strip grows when none is.
        let slot = (0..)
            .find(|slot| !self.icons.values().any(|held| held.slot == *slot))
            .unwrap_or(0);
        if slot >= self.room {
            self.room = slot + 1;
            let _ = self.conn.configure_window(
                self.strip,
                &ConfigureWindowAux::new().width(u32::from(self.room) * u32::from(LARGEST)),
            );
        }
        let _ = self
            .conn
            .damage_create(damage, icon, ReportLevel::NON_EMPTY);
        // In the save-set, the icon outlives the bridge: if the bridge ends without giving it
        // back, the server puts it on the root window instead of destroying it with the strip,
        // and Wine docks it again with the next tray; destroyed, it was never docked again.
        // Put back unmapped, as the bridge gives icons back itself: mapped, it would be a window
        // of the screen's that the window manager takes on and Wine destroys at once.
        let _ = self.conn.xfixes_change_save_set(
            SaveSetMode::INSERT,
            SaveSetTarget::ROOT,
            SaveSetMapping::UNMAP,
            icon,
        );
        self.icons.insert(
            icon,
            Icon {
                slot,
                damage,
                width,
                height,
                due: Some(Instant::now() + SETTLE),
                picture: None,
                item: None,
                registered: false,
                looks: None,
                attention: false,
                hidden: false,
                retries: 0,
            },
        );
        self.embed(icon, slot);
        self.note(format!("docked an icon of {width}x{height} ({whose})"));
        self.publish();
    }

    /// Puts `icon` in its place in the strip, tells it so, and shows it if it asks to be.
    fn embed(&mut self, icon: Window, slot: u16) {
        let x = i16::try_from(u32::from(slot) * u32::from(LARGEST)).unwrap_or(i16::MAX);
        let _ = self.conn.reparent_window(icon, self.strip, x, 0);
        let notify = ClientMessageEvent::new(
            32,
            icon,
            self.atoms.xembed,
            [CURRENT_TIME, EMBEDDED_NOTIFY, 0, self.strip, 0],
        );
        let _ = self
            .conn
            .send_event(false, icon, EventMask::NO_EVENT, notify);
        self.follow_xembed_info(icon);
    }

    /// Maps or unmaps `icon` as its `_XEMBED_INFO` asks; an icon without one is shown. An icon
    /// hidden takes its item and its looks away with it, since nothing of it can be seen; shown
    /// again, it is read again and presented again. An icon that is no longer in the strip is left
    /// alone: Wine withdraws an icon and asks for it to be shown again as it goes to a tray that
    /// took the selection, and an answer to the first that came late would hide it in that tray.
    fn follow_xembed_info(&mut self, icon: Window) {
        if self.parent_of(icon) != Some(self.strip) {
            return;
        }
        let flags = self.xembed_flags(icon);
        if flags.is_none_or(|f| f & XEMBED_MAPPED != 0) {
            let _ = self.conn.map_window(icon);
            if let Some(held) = self.icons.get_mut(&icon) {
                // Shown again, it is read as a new icon is.
                if held.hidden {
                    held.retries = 0;
                }
                held.hidden = false;
                held.due.get_or_insert_with(|| Instant::now() + SETTLE);
            }
        } else {
            let _ = self.conn.unmap_window(icon);
            if let Some(held) = self.icons.get_mut(&icon)
                && !held.hidden
            {
                held.hidden = true;
                let presented = held.item.take().is_some();
                let looked = held.looks.take().is_some();
                held.registered = false;
                held.picture = None;
                held.due = None;
                held.attention = false;
                self.note(format!("an icon asks to be hidden (window {icon:#x})"));
                if presented || looked {
                    self.publish();
                }
            }
        }
    }

    /// The flags of `window`'s `_XEMBED_INFO`; `None` when it has none, or is gone.
    fn xembed_flags(&self, window: Window) -> Option<u32> {
        self.conn
            .get_property(
                false,
                window,
                self.atoms.xembed_info,
                self.atoms.xembed_info,
                0,
                2,
            )
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .nth(1)
    }

    /// The window `window` is a child of; `None` when it is gone.
    fn parent_of(&self, window: Window) -> Option<Window> {
        self.conn
            .query_tree(window)
            .ok()?
            .reply()
            .ok()
            .map(|tree| tree.parent)
    }

    fn pid_of(&self, window: Window) -> Option<u32> {
        self.conn
            .get_property(false, window, self.atoms.pid, AtomEnum::CARDINAL, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    }

    /// Reads the picture of every icon whose time came, and shows it at the StatusNotifierItem host
    /// when it changed.
    fn read_due(&mut self) {
        let now = Instant::now();
        let due: Vec<Window> = self
            .icons
            .iter()
            .filter(|(_, icon)| icon.due.is_some_and(|d| d <= now))
            .map(|(window, _)| *window)
            .collect();
        for window in due {
            self.read(window);
        }
    }

    /// Has the icon of `window` read again a little later, its size taken anew, while it is shown
    /// and nothing of it was: a read that gave nothing would otherwise wait for a change that may
    /// never come, as under load, where a docked icon was never presented. An icon
    /// shown once is read at its changes alone.
    fn again(&mut self, window: Window) {
        let geometry = self
            .conn
            .get_geometry(window)
            .ok()
            .and_then(|c| c.reply().ok());
        let Some(icon) = self.icons.get_mut(&window) else {
            return;
        };
        if let Some(geometry) = geometry {
            icon.width = geometry.width.clamp(1, LARGEST);
            icon.height = geometry.height.clamp(1, LARGEST);
        }
        if icon.hidden || icon.picture.is_some() || icon.retries >= RETRIES {
            return;
        }
        icon.retries += 1;
        icon.due.get_or_insert_with(|| Instant::now() + RETRY);
    }

    fn read(&mut self, window: Window) {
        let Some(icon) = self.icons.get_mut(&window) else {
            return;
        };
        icon.due = None;
        let (width, height) = (icon.width, icon.height);
        let Some(image) = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, !0)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            // Not shown, gone, or no longer the size it had when it was docked: a change of size
            // can reach the icon's old parent while Wine docks it, and the bridge never hears of
            // it. Tried again a little later, its size read anew.
            self.again(window);
            return;
        };
        if image.data.len() != usize::from(width) * usize::from(height) * 4 {
            return;
        }
        // A picture with nothing on it is a moment of Wine's drawing, not the icon.
        let Some(picture) = argb(&image.data, image.depth, self.lsb_first) else {
            self.again(window);
            return;
        };
        let (side, picture) = what_shows(&picture, width, height);
        let Some(icon) = self.icons.get_mut(&window) else {
            return;
        };
        // What the picture shows is known once it is read, whether a host has it or not.
        let looks = self
            .options
            .looks
            .as_ref()
            .map(|looks| looks(side, &picture));
        let attention = looks.as_ref().is_some_and(|looks| looks.attention);
        let looked = icon.looks != looks;
        icon.looks = looks;
        let pictured = icon.picture.as_ref() != Some(&picture);
        if !pictured && icon.attention == attention {
            if looked {
                self.publish();
            }
            return;
        }
        // The picture and the status count as shown only once the StatusNotifierItem host was
        // told, so that a failure is tried again at the icon's next read.
        let pixmaps: Pixmaps = vec![(i32::from(side), i32::from(side), picture.clone())];
        if let Some(item) = &icon.item {
            let told = item.update(pictured.then_some(pixmaps), attention);
            // An item the watcher did not take is offered again with each new picture, while a
            // watcher runs.
            let offered = (!icon.registered && self.watcher.is_some()).then(|| item.register());
            if told.is_ok() {
                icon.picture = Some(picture);
                icon.attention = attention;
            }
            if matches!(offered, Some(Ok(()))) {
                icon.registered = true;
            }
            if let Err(e) = told {
                self.note(e);
            }
            let changed = offered.is_some();
            match offered {
                Some(Ok(())) => self.note(format!(
                    "presents an icon at the StatusNotifierItem host (window {window:#x})"
                )),
                Some(Err(e)) => self.note(e),
                None => {}
            }
            if changed || looked {
                self.publish();
            }
            return;
        }
        let started = Item::start(
            self.options.bus.as_deref(),
            &self.options.id,
            &self.options.title,
            (pixmaps, attention),
            self.actions(window),
        );
        match started {
            Ok(item) => {
                // Kept whether the watcher takes it or not: one that comes later registers it.
                let registered = item.register();
                if let Some(icon) = self.icons.get_mut(&window) {
                    icon.item = Some(item);
                    icon.registered = registered.is_ok();
                    icon.picture = Some(picture);
                    icon.attention = attention;
                }
                match registered {
                    Ok(()) => self.note(format!(
                        "presents an icon at the StatusNotifierItem host (window {window:#x})"
                    )),
                    Err(e) => self.note(e),
                }
                self.publish();
            }
            Err(e) => {
                self.note(e);
                if looked {
                    self.publish();
                }
            }
        }
    }

    /// What the item of the icon in `window` does when a host acts on it.
    fn actions(&self, window: Window) -> Actions {
        match &self.options.events {
            Some(events) => {
                let (activated, chosen) = (Arc::clone(events), Arc::clone(events));
                Actions {
                    activate: Arc::new(move || activated(ItemEvent::Activated(window))),
                    menu: self.options.menu.clone(),
                    choose: Arc::new(move |index| chosen(ItemEvent::Chosen(index))),
                }
            }
            None => {
                let waker = Arc::clone(self.waker);
                Actions {
                    activate: Arc::new(move || waker.send(Command::Activate(window))),
                    menu: Vec::new(),
                    choose: Arc::new(|_| {}),
                }
            }
        }
    }

    /// Follows the watcher: a watcher that came, or came again, knows none of the items, which
    /// register with it.
    fn follow_watcher(&mut self, watching: Watching) {
        let came = watching.owner.is_some() && watching.owner != self.watcher;
        self.watcher = watching.owner;
        self.host = watching.host;
        if came {
            let windows: Vec<Window> = self.icons.keys().copied().collect();
            for window in windows {
                let Some(icon) = self.icons.get_mut(&window) else {
                    continue;
                };
                let Some(item) = &icon.item else {
                    continue;
                };
                let registered = item.register();
                icon.registered = registered.is_ok();
                match registered {
                    Ok(()) => self.note(format!(
                        "presents an icon at the StatusNotifierItem host again (window {window:#x})"
                    )),
                    Err(e) => self.note(e),
                }
            }
        }
        self.may_take();
        self.publish();
    }

    /// Clicks `icon` with the left button at `time`, as a click in a tray does.
    ///
    /// The events name no root window, so Wine places the click relative to where Windows
    /// believes the icon is: on the screen, since Wine does not follow a window off it. Placed by
    /// root coordinates, the click would lie off the screen, where Windows does not let the
    /// cursor go; Wine moves it to the nearest point of the screen, which is the icon only by
    /// chance.
    fn click(&mut self, icon: Window, time: u32) {
        let Some(held) = self.icons.get(&icon) else {
            return;
        };
        let (x, y) = (
            i16::try_from(held.width / 2).unwrap_or(0),
            i16::try_from(held.height / 2).unwrap_or(0),
        );
        for (response_type, state) in [
            (BUTTON_PRESS_EVENT, KeyButMask::from(0u16)),
            (BUTTON_RELEASE_EVENT, KeyButMask::BUTTON1),
        ] {
            let event = ButtonPressEvent {
                response_type,
                detail: 1,
                sequence: 0,
                time,
                root: NONE,
                event: icon,
                child: NONE,
                root_x: 0,
                root_y: 0,
                event_x: x,
                event_y: y,
                state,
                same_screen: true,
            };
            let _ = self
                .conn
                .send_event(false, icon, EventMask::NO_EVENT, event);
        }
        let _ = self.conn.flush();
        self.note(format!("clicked an icon (window {icon:#x})"));
    }

    /// Forgets `icon`: its Damage object and its item go, and its place is free.
    fn drop_icon(&mut self, icon: Window) {
        if let Some(held) = self.icons.remove(&icon) {
            let _ = self.conn.damage_destroy(held.damage);
            drop(held.item);
        }
        self.publish();
    }

    /// Gives the selection up, then every icon back. Under XEmbed, the embedder ends embedding
    /// by unmapping the icon and putting it on the root window, and Wine tries at once to dock it
    /// again: the selection goes first, so that Wine does not try this bridge. What the bridge
    /// believes may be older than what has happened, as when a successor took the selection a
    /// moment ago: the selection is given up with the time it was taken at, which leaves a later
    /// holder's in place, and only icons still in the strip are given back.
    fn leave(&mut self) {
        if self.holds {
            let _ = self
                .conn
                .set_selection_owner(NONE, self.atoms.selection, self.taken_at);
            self.holds = false;
        }
        let icons: Vec<Window> = self.icons.keys().copied().collect();
        for icon in icons {
            if self.parent_of(icon) == Some(self.strip) {
                let _ = self.conn.unmap_window(icon);
                let _ = self.conn.reparent_window(icon, self.root, 0, 0);
            }
            let _ = self.conn.xfixes_change_save_set(
                SaveSetMode::DELETE,
                SaveSetTarget::ROOT,
                SaveSetMapping::UNMAP,
                icon,
            );
            let _ = self.conn.change_window_attributes(
                icon,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
            self.drop_icon(icon);
        }
        let _ = self.conn.destroy_window(self.strip);
        let _ = self.conn.destroy_window(self.manager);
        // A round trip, so that the server has done all of it before the connection closes.
        let _ = self.conn.get_input_focus().map(|c| c.reply());
        self.note("gave the selection up and its icons back");
        self.publish();
    }

    fn note(&self, what: impl Into<String>) {
        if let Ok(mut state) = self.shared.lock() {
            if state.events.len() == EVENTS_KEPT {
                state.events.remove(0);
            }
            state.events.push(what.into());
            state.noted += 1;
        }
    }

    fn publish(&self) {
        if let Ok(mut state) = self.shared.lock() {
            state.manager = self.holds;
            let mut icons: Vec<u32> = self.icons.keys().copied().collect();
            icons.sort_unstable();
            let mut presented: Vec<u32> = self
                .icons
                .iter()
                .filter(|(_, icon)| icon.item.is_some() && icon.registered)
                .map(|(window, _)| *window)
                .collect();
            presented.sort_unstable();
            let mut items: Vec<String> = self
                .icons
                .values()
                .filter(|icon| icon.registered)
                .filter_map(|icon| icon.item.as_ref().map(|item| item.name().to_owned()))
                .collect();
            items.sort_unstable();
            let mut looks: Vec<(u32, Looks)> = self
                .icons
                .iter()
                .filter_map(|(window, icon)| Some((*window, icon.looks.clone()?)))
                .collect();
            looks.sort_unstable_by_key(|(window, _)| *window);
            state.icons = icons;
            state.presented = presented;
            state.items = items;
            state.host = self.host;
            state.looks = looks;
        }
    }
}

/// Whether the bridge takes a free selection at `now`, where `wanted` says that it has a use for
/// it: not before `left_until`, up to when it is left to the tray that let it go. That time is
/// cleared once it is over, wanted or not: `Tray::serve` waits no longer than until then, and would
/// not wait at all from then on.
fn takes_now(wanted: bool, left_until: &mut Option<Instant>, now: Instant) -> bool {
    if left_until.is_some_and(|until| now < until) {
        return false;
    }
    *left_until = None;
    wanted
}

/// The pixels of a Z-pixmap of `depth` 24 or 32, four bytes each in the server's byte order, as
/// StatusNotifierItem carries them: alpha, red, green and blue, one byte each in that order, not
/// premultiplied. A depth of 24 has no alpha and shows every pixel. `None` when no pixel shows.
fn argb(data: &[u8], depth: u8, lsb_first: bool) -> Option<Vec<u8>> {
    let (pixels, _) = data.as_chunks::<4>();
    let mut out = Vec::with_capacity(pixels.len() * 4);
    let mut shows = false;
    for pixel in pixels {
        let [b, g, r, a] = if lsb_first {
            *pixel
        } else {
            [pixel[3], pixel[2], pixel[1], pixel[0]]
        };
        let a = if depth == 32 { a } else { 0xff };
        shows |= a != 0;
        // Render's pixels with alpha are premultiplied; the protocol's are not.
        let straight = |c: u8| -> u8 {
            match a {
                0 => 0,
                0xff => c,
                _ => {
                    u8::try_from(((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).min(255))
                        .unwrap_or(u8::MAX)
                }
            }
        };
        out.extend_from_slice(&[a, straight(r), straight(g), straight(b)]);
    }
    shows.then_some(out)
}

/// The part of an ARGB picture of `width` by `height` that shows: the smallest square around
/// every pixel that shows, filled out with pixels that do not. Wine draws a tray icon's small
/// icon in the middle of its window, whatever the window's size, and a window that a window
/// manager took on while no tray held it comes back larger (i3 and sway make it 75 by 50), with
/// wide margins that show nothing; the picture then is the icon's still. Gives the side and the
/// pixels.
fn what_shows(picture: &[u8], width: u16, height: u16) -> (u16, Vec<u8>) {
    let (w, h) = (usize::from(width), usize::from(height));
    let shows = |x: usize, y: usize| picture.get((y * w + x) * 4).is_some_and(|a| *a != 0);
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if shows(x, y) {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if left >= right || top >= bottom {
        return (width, picture.to_vec());
    }
    let side = (right - left).max(bottom - top);
    // The square is centred on what shows; where it reaches beyond the window, nothing shows.
    let x0 = left.cast_signed() - ((side - (right - left)) / 2).cast_signed();
    let y0 = top.cast_signed() - ((side - (bottom - top)) / 2).cast_signed();
    let mut out = Vec::with_capacity(side * side * 4);
    for row in 0..side.cast_signed() {
        for column in 0..side.cast_signed() {
            let (x, y) = (x0 + column, y0 + row);
            let inside = (0..w.cast_signed()).contains(&x) && (0..h.cast_signed()).contains(&y);
            if inside {
                let at = (y.cast_unsigned() * w + x.cast_unsigned()) * 4;
                out.extend_from_slice(&picture[at..at + 4]);
            } else {
                out.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    (u16::try_from(side).unwrap_or(u16::MAX), out)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{GRACE, argb, takes_now, what_shows};

    #[test]
    fn the_time_a_selection_is_left_free_ends_whether_or_not_the_bridge_takes_it_then() {
        let now = Instant::now();
        for wanted in [true, false] {
            let mut left_until = Some(now + GRACE);
            assert!(!takes_now(wanted, &mut left_until, now));
            assert_eq!(left_until, Some(now + GRACE));
            assert_eq!(takes_now(wanted, &mut left_until, now + GRACE), wanted);
            assert_eq!(left_until, None, "wanted: {wanted}");
        }
    }

    /// A picture of `width` by `height` where the pixels at `shown` are opaque white.
    fn picture(width: usize, height: usize, shown: &[(usize, usize)]) -> Vec<u8> {
        let mut out = vec![0u8; width * height * 4];
        for &(x, y) in shown {
            out[(y * width + x) * 4..(y * width + x) * 4 + 4].copy_from_slice(&[0xff; 4]);
        }
        out
    }

    #[test]
    fn what_shows_is_cut_out_of_a_larger_window() {
        // A 4 by 4 icon in the middle of a 75 by 50 window, as Wine draws it there.
        let shown: Vec<(usize, usize)> = (0..4)
            .flat_map(|y| (0..4).map(move |x| (35 + x, 23 + y)))
            .collect();
        let (side, cut) = what_shows(&picture(75, 50, &shown), 75, 50);
        assert_eq!(side, 4);
        assert_eq!(cut, vec![0xff; 4 * 4 * 4]);
    }

    #[test]
    fn what_shows_is_a_square_centred_on_it() {
        // A bar two pixels high and four wide, in a window of 6 by 6: the square is 4 by 4, with
        // a row that shows nothing above the bar and one below.
        let shown = [
            (1, 2),
            (2, 2),
            (3, 2),
            (4, 2),
            (1, 3),
            (2, 3),
            (3, 3),
            (4, 3),
        ];
        let (side, cut) = what_shows(&picture(6, 6, &shown), 6, 6);
        assert_eq!(side, 4);
        let alpha: Vec<u8> = cut.chunks(4).map(|p| p[0]).collect();
        assert_eq!(
            alpha,
            [
                [0, 0, 0, 0],
                [0xff, 0xff, 0xff, 0xff],
                [0xff, 0xff, 0xff, 0xff],
                [0, 0, 0, 0]
            ]
            .concat()
        );
        // Beside the window's edge, the square reaches beyond it, and nothing shows there.
        let (side, cut) = what_shows(&picture(3, 1, &[(0, 0), (1, 0), (2, 0)]), 3, 1);
        assert_eq!(side, 3);
        let alpha: Vec<u8> = cut.chunks(4).map(|p| p[0]).collect();
        assert_eq!(alpha, [[0, 0, 0], [0xff, 0xff, 0xff], [0, 0, 0]].concat());
    }

    #[test]
    fn a_picture_that_shows_everywhere_stays_as_it_is() {
        let full = picture(
            3,
            3,
            &[
                (0, 0),
                (1, 0),
                (2, 0),
                (0, 1),
                (1, 1),
                (2, 1),
                (0, 2),
                (1, 2),
                (2, 2),
            ],
        );
        assert_eq!(what_shows(&full, 3, 3), (3, full));
    }

    #[test]
    fn a_picture_with_alpha_comes_out_in_argb_order_and_not_premultiplied() {
        // Two pixels, least significant byte first: opaque teal, and red at half alpha,
        // premultiplied (0x80 red at alpha 0x80 is full red).
        let data = [0x7b, 0x89, 0x00, 0xff, 0x00, 0x00, 0x80, 0x80];
        assert_eq!(
            argb(&data, 32, true),
            Some(vec![0xff, 0x00, 0x89, 0x7b, 0x80, 0xff, 0x00, 0x00])
        );
        // The same pixels, most significant byte first.
        let data = [0xff, 0x00, 0x89, 0x7b, 0x80, 0x80, 0x00, 0x00];
        assert_eq!(
            argb(&data, 32, false),
            Some(vec![0xff, 0x00, 0x89, 0x7b, 0x80, 0xff, 0x00, 0x00])
        );
    }

    #[test]
    fn a_picture_without_alpha_is_opaque_and_one_with_nothing_on_it_is_none() {
        let data = [0x01, 0x02, 0x03, 0x00];
        assert_eq!(argb(&data, 24, true), Some(vec![0xff, 0x03, 0x02, 0x01]));
        assert_eq!(argb(&[0; 16], 32, true), None);
    }
}
