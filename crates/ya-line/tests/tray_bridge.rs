//! The Tray bridge's mechanism (ADR 0007) with the Stand-in on the Managed runtime, in both Bench
//! kinds. With no XEmbed tray and a StatusNotifierItem host, the bridge holds the tray selection
//! and presents the Stand-in's icon at the Bench's host, under a fixed title, with the picture
//! the Stand-in's tray rules expect; the picture follows the icon within a second; activating the
//! item clicks the icon; the icons of another Prefix's Session and of another program are left
//! undocked, and the other Session's shows nowhere. With an XEmbed tray, the bridge stays out of
//! the way and Wine docks there. The icon follows when a tray takes the selection or goes while
//! the Stand-in runs, when a bridge takes over from another, and when the bridge ends and another
//! starts. Wine's stand-alone tray window, which shows by default when a tray goes and nothing
//! takes its place, shows in none of these: it is off in the Prefix, a copy of the prepared
//! Environment's (`docs/checks.md`), as Provisioning leaves it.
//!
//! Needs what crates/ya-line/tests/stand_in.rs needs.

use crate::common;

use std::path::Path;
use std::time::{Duration, Instant};

use bench::fakes::sni::pictures;
use bench::x11::XWindow;
use bench::{Bench, Fake, Kind, Options};
use common::stand_in::{SOON, StandIn, eventually, managed_runtime};
use common::tray::{SAMPLE, Watch, items, picture_state, snapshot};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, CreateWindowAux,
    EventMask, MapState, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};
use ya_line::profile::WindowClass as Class;
use ya_line::tray::{Bridge, Options as BridgeOptions};

/// How soon the picture at the StatusNotifierItem host follows the icon.
const FOLLOWS: Duration = Duration::from_secs(1);
/// The item's title and id.
const TITLE: &str = "Stand-in";
const ID: &str = "ya-line-stand-in";
/// How the note of a bridge that left an icon undocked begins.
const LEFT_UNDOCKED: &str = "left an icon that is not its Session's undocked";
/// `_XEMBED_INFO`'s flag for a client that asks to be shown.
const XEMBED_MAPPED: u32 = 1;
/// How long a window of Wine's shell is given to show once Wine took the icon back from a tray
/// that went. Shown, Wine's stand-alone tray window showed within a quarter of it.
const MARGIN: Duration = Duration::from_secs(2);

/// A Tray bridge on the Bench's display and bus that holds the icons of the Session in `prefix`
/// only, as a Supervisor's would; `take_over` as for a Supervisor that replaces another.
fn bridge(bench: &Bench, prefix: &Path, take_over: bool) -> Bridge {
    let prefix = prefix.to_owned();
    let of_the_session = move |pid: Option<u32>| {
        pid.is_some_and(|pid| {
            ya_line::procs::members(&prefix)
                .iter()
                .any(|p| p.pid == pid)
        })
    };
    bridge_that_accepts(bench, of_the_session, take_over)
}

/// A Tray bridge on the Bench's display and bus that docks the icons of the processes `accept`
/// accepts.
fn bridge_that_accepts(
    bench: &Bench,
    accept: impl Fn(Option<u32>) -> bool + Send + 'static,
    take_over: bool,
) -> Bridge {
    Bridge::start(BridgeOptions {
        display: Some(bench.display().to_owned()),
        bus: Some(bench.bus().to_owned()),
        id: ID.into(),
        title: TITLE.into(),
        accept: Box::new(accept),
        take_over,
        environment: "default".into(),
        menu: Vec::new(),
        events: None,
        looks: None,
    })
    .unwrap_or_else(|e| panic!("the Tray bridge starts: {e}; {:?}", bench.ended_programs()))
}

/// A Tray bridge that docks every icon, and holds the selection.
fn bridge_for_all(bench: &Bench) -> Bridge {
    let tray = bridge_that_accepts(bench, |_| true, false);
    wait_for_bridge("the bridge to take the selection", bench, &tray, || {
        tray.state().manager
    });
    tray
}

/// The one item at the StatusNotifierItem host, as its latest snapshot shows it.
struct Shown {
    item: String,
    /// The state its picture shows by the Stand-in's tray rules; `None` when no rule knows it.
    state: Option<String>,
    title: String,
    id: String,
}

/// The one item at the StatusNotifierItem host, when there is exactly one and it has been read.
fn presented(si: &StandIn) -> Option<Shown> {
    let items = items(si.bench);
    let [item] = items.as_slice() else {
        return None;
    };
    let snapshot = snapshot(si.bench, item)?;
    pictures(&snapshot["icon"]).first()?;
    Some(Shown {
        item: item.clone(),
        state: picture_state(&si.profile, &snapshot),
        title: snapshot["title"].as_str().unwrap_or_default().to_owned(),
        id: snapshot["id"].as_str().unwrap_or_default().to_owned(),
    })
}

/// Waits until the StatusNotifierItem host shows one item in `state`, presented by `tray`, and
/// gives the item. Its title and id must be the bridge's.
fn wait_presented(si: &mut StandIn, tray: &Bridge, state: &str) -> String {
    let deadline = Instant::now() + SOON;
    loop {
        // The host's one item must be this bridge's, not one of a bridge before it: the host
        // names an item by its bus name and object path.
        let ours: Vec<String> = tray
            .state()
            .items
            .iter()
            .map(|name| format!("{name}/StatusNotifierItem"))
            .collect();
        if let Some(shown) = presented(si)
            && shown.state.as_deref() == Some(state)
            && ours == [shown.item.clone()]
        {
            assert_eq!(
                (shown.title.as_str(), shown.id.as_str()),
                (TITLE, ID),
                "{}",
                shown.item
            );
            return shown.item;
        }
        if Instant::now() > deadline {
            panic!(
                "the icon at the StatusNotifierItem host in state {state} did not happen within \
                 {SOON:?}; the host's items: {:?}; the bridge: {:?}; the display held:\n{}",
                items(si.bench),
                tray.state(),
                si.dump()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Sets the Stand-in's icon to `state` and measures how long the StatusNotifierItem host takes to
/// show it.
fn picture_follows(si: &mut StandIn, state: &str) -> Duration {
    si.ask(&format!("tray {state}"));
    let asked = Instant::now();
    loop {
        if presented(si).is_some_and(|shown| shown.state.as_deref() == Some(state)) {
            return asked.elapsed();
        }
        assert!(
            asked.elapsed() < Duration::from_secs(10),
            "the StatusNotifierItem host never showed {state}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A Stand-in that comes installed, in the Prefix whose icons the bridge presents.
fn installed<'a>(bench: &'a Bench, wine: &Path) -> StandIn<'a> {
    StandIn::prepared(bench, wine.to_owned(), bench.dir().join("prefix"))
}

/// The running Stand-in, to drive again after the Bench changed: the control port it answered at
/// goes with it.
fn again<'a>(bench: &'a Bench, wine: &Path, port: Option<u16>) -> StandIn<'a> {
    let mut si = StandIn::new(bench, wine.to_owned());
    si.port = port;
    si
}

/// Hides the Stand-in's window, has `click` click its icon, and waits for the click to reach the
/// Stand-in through its icon and show the window again.
fn click_shows(si: &mut StandIn, what: &str, click: impl FnOnce(&mut StandIn)) {
    let clicks = si.state()["tray_clicks"].as_u64().unwrap_or(0);
    si.ask("hide");
    si.wait("the main window to hide", |si| {
        (si.count(Class::Main) == 0).then_some(())
    });
    click(si);
    si.wait(&format!("{what} to show the window"), |si| {
        (si.count(Class::Main) == 1).then_some(())
    });
    assert_eq!(si.state()["tray_clicks"], clicks + 1, "{what}");
}

/// What the display says of `window`, for a failure's message: its parent, map state, size,
/// process and `_XEMBED_INFO` flags.
fn describe(bench: &Bench, window: u32) -> String {
    let Ok((conn, _)) = x11rb::connect(Some(bench.display())) else {
        return format!("{window:#x}: no display");
    };
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(0, |r| r.atom)
    };
    let (pid, xembed_info) = (atom("_NET_WM_PID"), atom("_XEMBED_INFO"));
    let parent = conn
        .query_tree(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|t| t.parent);
    let mapped = conn
        .get_window_attributes(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|a| a.map_state);
    let size = conn
        .get_geometry(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|g| (g.width, g.height));
    let card = |property, kind| {
        conn.get_property(false, window, property, kind, 0, 2)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>()))
    };
    format!(
        "{window:#x}: parent {parent:?}, {mapped:?}, size {size:?}, process {:?}, \
         _XEMBED_INFO {:?}",
        card(pid, u32::from(AtomEnum::CARDINAL)),
        card(xembed_info, xembed_info)
    )
}

/// Waits until the Bench's XEmbed tray holds an icon that shows the idle picture, and gives its
/// window; on failure, says what the tray recorded and what the display says of the icon.
fn idle_in_the_tray(si: &StandIn, what: &str) -> u32 {
    let deadline = Instant::now() + SOON;
    loop {
        if let Some(icon) = si.docked_icon()
            && si.tray_state().as_deref() == Some("idle")
        {
            return icon;
        }
        if Instant::now() >= deadline {
            panic!("{what} did not happen within {SOON:?}; {}", tray_tells(si));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Waits until a tray that took the selection from the bridge holds the icon, and it shows there.
/// What it shows is not looked at: Wine makes a new window for each docking, which the bridge never
/// held, and on a busy machine can leave it empty (docs/known-issues.md).
fn back_in_the_tray(si: &StandIn) {
    eventually("the icon to show in the tray that took it back", || {
        si.docked_icon()
            .filter(|&icon| viewable(si.bench, icon))
            .map(|_| ())
    });
}

/// What the Bench's XEmbed tray recorded and what the display says of the icon it holds, for a
/// failure's message.
fn tray_tells(si: &StandIn) -> String {
    format!(
        "the tray recorded {:?}; the icon it holds: {}, in state {:?}",
        si.bench.recorded(Fake::XEmbed),
        si.docked_icon()
            .map_or_else(|| "none".to_owned(), |icon| describe(si.bench, icon)),
        si.tray_state()
    )
}

/// Waits until `check` holds; on failure, says what the bridge did and what the display says
/// of the icons it holds.
fn wait_for_bridge(what: &str, bench: &Bench, tray: &Bridge, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + SOON;
    while !check() {
        if Instant::now() >= deadline {
            let state = tray.state();
            let icons: Vec<String> = state.icons.iter().map(|&i| describe(bench, i)).collect();
            panic!(
                "{what} did not happen within {SOON:?}; the bridge: {state:?}; its icons: {icons:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Waits until `tray` holds no icon and the StatusNotifierItem host shows no item, the bridge
/// holding the selection or not as `manager` says.
fn let_go(bench: &Bench, tray: &Bridge, manager: bool) {
    wait_for_bridge("the bridge to let the icon go", bench, tray, || {
        let state = tray.state();
        state.manager == manager && state.icons.is_empty() && items(bench).is_empty()
    });
}

/// Activates `item` at the StatusNotifierItem host and waits for the window to show.
fn activation_shows(si: &mut StandIn, what: &str, item: &str) {
    click_shows(si, what, |si| {
        si.bench
            .activate_sni(item, 0, 0)
            .expect("the item activates");
    });
}

/// A program of the test's own on the Bench's display, which asks the tray to dock its windows, as
/// a program other than Wine would. Its windows go with it.
struct Program {
    conn: RustConnection,
    screen: usize,
}

impl Program {
    fn start(bench: &Bench) -> Self {
        let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
        Self { conn, screen }
    }

    fn atom(&self, name: &str) -> u32 {
        self.conn
            .intern_atom(false, name.as_bytes())
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom
    }

    /// The window that holds the tray selection.
    fn tray(&self) -> u32 {
        self.conn
            .get_selection_owner(self.atom(&format!("_NET_SYSTEM_TRAY_S{}", self.screen)))
            .expect("the tray")
            .reply()
            .expect("the tray")
            .owner
    }

    /// A window that is not mapped, which no window manager takes on, of this process.
    fn window(&self) -> u32 {
        let window = self.conn.generate_id().expect("an id");
        self.conn
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                self.conn.setup().roots[self.screen].root,
                0,
                0,
                16,
                16,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().override_redirect(1),
            )
            .expect("a window");
        self.conn
            .change_property32(
                PropMode::REPLACE,
                window,
                self.atom("_NET_WM_PID"),
                AtomEnum::CARDINAL,
                &[std::process::id()],
            )
            .expect("its process");
        window
    }

    /// Says in `window`'s XEmbed information whether it asks to be shown.
    fn asks_to_be_shown(&self, window: u32, shown: bool) {
        let info = self.atom("_XEMBED_INFO");
        let flags = if shown { XEMBED_MAPPED } else { 0 };
        self.conn
            .change_property32(PropMode::REPLACE, window, info, info, &[0, flags])
            .expect("its XEmbed information");
    }

    /// A window that is an XEmbed client's and asks to be shown.
    fn icon(&self) -> u32 {
        let window = self.window();
        self.asks_to_be_shown(window, true);
        window
    }

    /// Asks the tray that `manager` is the window of to dock `window`.
    fn ask_to_dock(&self, manager: u32, window: u32) {
        let opcode = self.atom("_NET_SYSTEM_TRAY_OPCODE");
        let request = ClientMessageEvent::new(32, manager, opcode, [CURRENT_TIME, 0, window, 0, 0]);
        self.conn
            .send_event(false, manager, EventMask::NO_EVENT, request)
            .expect("the request");
        self.conn.flush().expect("the request");
    }

    /// Waits until the server has done all that was asked of it.
    fn round_trip(&self) {
        self.conn
            .get_input_focus()
            .expect("a round trip")
            .reply()
            .expect("a round trip");
    }
}

/// Windows that ask the bridge to dock them and go at once, each at another moment within a
/// millisecond of asking, as Wine's icon windows do when Wine makes them anew: the bridge holds
/// none of them afterwards.
fn windows_that_go_at_once(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).without(Fake::XEmbed)).expect("a Bench");
    let tray = bridge_for_all(&bench);
    let program = Program::start(&bench);
    let manager = program.tray();
    // A window that is no XEmbed client's is left undocked, whoever asks.
    let plain = program.window();
    program.ask_to_dock(manager, plain);
    wait_for_bridge(
        "the bridge to leave a window that is no icon",
        &bench,
        &tray,
        || {
            tray.state()
                .events
                .iter()
                .any(|e| e.starts_with("left a window that is no XEmbed icon undocked"))
        },
    );
    assert!(tray.state().icons.is_empty(), "{:?}", tray.state());
    program.conn.destroy_window(plain).expect("the window goes");
    for round in 0..300_u64 {
        let window = program.icon();
        program.ask_to_dock(manager, window);
        std::thread::sleep(Duration::from_micros(round * 7919 % 1000));
        program
            .conn
            .destroy_window(window)
            .expect("the window goes");
        program.conn.flush().expect("the window goes");
    }
    program.round_trip();
    let docked = |tray: &Bridge| {
        tray.state()
            .events
            .iter()
            .filter(|e| e.starts_with("docked"))
            .count()
    };
    wait_for_bridge("the bridge to let every icon go", &bench, &tray, || {
        tray.state().icons.is_empty() && docked(&tray) > 0
    });
    // Afterwards still, once all it was told has arrived; and the display lived through it.
    std::thread::sleep(Duration::from_millis(500));
    assert!(tray.state().icons.is_empty(), "{:?}", tray.state());
    if let Err(e) = program.conn.get_input_focus().map(|c| c.reply()) {
        panic!("the display went: {e}; {:?}", bench.ended_programs());
    }
    tray.stop();
    bench.stop().expect("the Bench stops");
}

/// A bridge that a tray took the selection from docks nothing more, even when asked by a request
/// that comes late, as one Wine sent before the tray took over does: answered, it would take the
/// icon from the tray.
fn a_bridge_that_lost_the_selection(kind: Kind) {
    let mut bench = Bench::start(&Options::new(kind).without(Fake::XEmbed)).expect("a Bench");
    let tray = bridge_for_all(&bench);
    let program = Program::start(&bench);
    let manager = program.tray();
    bench
        .take_over_xembed()
        .expect("a tray takes the selection");
    wait_for_bridge("the bridge to lose the selection", &bench, &tray, || {
        !tray.state().manager
    });
    program.ask_to_dock(manager, program.icon());
    wait_for_bridge(
        "the bridge to leave the icon undocked",
        &bench,
        &tray,
        || {
            tray.state().events.iter().any(|e| {
                e.starts_with("left an icon undocked: another XEmbed tray holds the selection")
            })
        },
    );
    assert!(tray.state().icons.is_empty(), "{:?}", tray.state());
    tray.stop();
    bench.stop().expect("the Bench stops");
}

/// An icon that another tray has docked is that tray's to show. Wine withdraws an icon and asks for
/// it to be shown again as it goes to a tray that takes the selection; a bridge that comes to the
/// first of these only once the tray has the icon, as on a busy machine, leaves it as it is.
#[test]
fn an_icon_that_went_to_another_tray_is_left_as_that_tray_shows_it() {
    let bench = Bench::start(&Options::new(Kind::X11).without(Fake::XEmbed)).expect("a Bench");
    let tray = bridge_for_all(&bench);
    let program = Program::start(&bench);
    let icon = program.icon();
    program.ask_to_dock(program.tray(), icon);
    wait_for_bridge("the bridge to dock the icon", &bench, &tray, || {
        tray.state().icons == [icon]
    });
    // Another tray, of which the bridge sees only that it holds the icon. The server serves nobody
    // else until all of it is done, so that the bridge comes to each of these too late.
    let other = program.window();
    let conn = &program.conn;
    conn.map_window(other).expect("the other tray shows");
    conn.grab_server().expect("the server to itself");
    program.asks_to_be_shown(icon, false);
    conn.reparent_window(icon, other, 0, 0)
        .expect("the other tray takes the icon");
    conn.map_window(icon).expect("the other tray shows it");
    conn.ungrab_server().expect("the server for all again");
    program.round_trip();
    wait_for_bridge("the bridge to let the icon go", &bench, &tray, || {
        tray.state().icons.is_empty()
    });
    assert!(
        viewable(&bench, icon),
        "the bridge hid an icon of another tray's: {}; {:?}",
        describe(&bench, icon),
        tray.state()
    );
    tray.stop();
    bench.stop().expect("the Bench stops");
}

/// The windows `tray` left undocked as no icons of its Session's, each with the process that made
/// it, as its notes name them.
fn left_undocked(tray: &Bridge) -> Vec<(u32, u32)> {
    tray.state()
        .events
        .iter()
        .filter_map(|e| {
            let rest = e.strip_prefix(LEFT_UNDOCKED)?.strip_prefix(" (window 0x")?;
            let (window, rest) = rest.split_once(", process ")?;
            let pid = rest.strip_suffix(')')?;
            Some((u32::from_str_radix(window, 16).ok()?, pid.parse().ok()?))
        })
        .collect()
}

/// Whether `window` shows: it and every window it lies in are mapped.
fn viewable(bench: &Bench, window: u32) -> bool {
    let Ok((conn, _)) = x11rb::connect(Some(bench.display())) else {
        return false;
    };
    conn.get_window_attributes(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|a| a.map_state == MapState::VIEWABLE)
}

/// A connection of its own that gets the `events` of `windows` from now on.
fn events_of(bench: &Bench, windows: &[u32], events: EventMask) -> RustConnection {
    let (conn, _) = x11rb::connect(Some(bench.display())).expect("the display");
    let events = ChangeWindowAttributesAux::new().event_mask(events);
    for &window in windows {
        conn.change_window_attributes(window, &events)
            .expect("the window's events")
            .check()
            .expect("the window's events");
    }
    conn
}

/// Tells when Wine takes an icon back from a tray that goes: it withdraws the icon from embedding,
/// or drops its window, and in the same step docks it anew or shows its stand-alone window. The
/// icon's window may live on at the root window, and says within milliseconds that it asks to be
/// embedded again; so its own events tell, where a look at it now and then would miss it.
struct TakenBack {
    conn: RustConnection,
    icon: u32,
    info: u32,
}

impl TakenBack {
    /// To be made while the tray still holds `icon`.
    fn watch(bench: &Bench, icon: u32) -> Self {
        let events = EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE;
        let conn = events_of(bench, &[icon], events);
        let info = conn
            .intern_atom(false, b"_XEMBED_INFO")
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom;
        Self { conn, icon, info }
    }

    /// When Wine took the icon back, once the tray had let it go; `None` if it did not within
    /// [`SOON`].
    fn wait(&self) -> Option<Instant> {
        let deadline = Instant::now() + SOON;
        let mut let_go = false;
        while Instant::now() < deadline {
            match self.conn.poll_for_event().expect("the icon's events") {
                Some(Event::ReparentNotify(ev)) => let_go |= ev.window == self.icon,
                Some(Event::DestroyNotify(ev)) if ev.window == self.icon => {
                    return Some(Instant::now());
                }
                Some(Event::PropertyNotify(ev)) if let_go && ev.atom == self.info => {
                    return Some(Instant::now());
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        None
    }
}

/// Records whether given windows are mapped, anywhere, from its start to its end, as their own
/// `MapNotify` events tell: none is missed, however briefly the window was mapped, and a window
/// manager that puts a window in a frame of its own does not hide it.
struct MapsOf {
    conn: RustConnection,
    windows: Vec<u32>,
}

impl MapsOf {
    fn start(bench: &Bench, windows: &[u32]) -> Self {
        Self {
            conn: events_of(bench, windows, EventMask::STRUCTURE_NOTIFY),
            windows: windows.to_vec(),
        }
    }

    /// The windows mapped meanwhile.
    fn end(self) -> Vec<u32> {
        self.conn
            .get_input_focus()
            .expect("a round trip")
            .reply()
            .expect("a round trip");
        let mut mapped = Vec::new();
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            if let Event::MapNotify(ev) = event
                && self.windows.contains(&ev.window)
            {
                mapped.push(ev.window);
            }
        }
        mapped
    }
}

/// Ends `watch` and fails if a window of Wine's shell that is no icon showed.
fn nothing_of_the_shell_showed(watch: Watch, bench: &Bench, tray: &Bridge) {
    let seen = watch.end(bench);
    assert!(
        seen.windows.is_empty(),
        "windows of Wine's shell showed: {:?}; the bridge: {:?}",
        seen.windows,
        tray.state().events
    );
}

/// With no XEmbed tray when the Stand-in starts: the bridge holds the selection and presents the
/// icon, and leaves other icons undocked; then a tray takes the selection, and goes again.
fn with_the_bridge_first(kind: Kind) {
    let mut bench = Bench::start(&Options::new(kind).without(Fake::XEmbed)).expect("a Bench");
    let wine = managed_runtime(&bench);
    let watch = Watch::start(&bench);
    let tray = bridge(&bench, &bench.dir().join("prefix"), false);
    // It takes the free selection once it knows that a StatusNotifierItem host shows items.
    wait_for_bridge("the bridge to take the selection", &bench, &tray, || {
        tray.state().manager
    });

    // The selection is the display's, so other programs ask the bridge too; it leaves their icons
    // undocked.
    let program = Program::start(&bench);
    program.ask_to_dock(program.tray(), program.icon());
    eventually("the bridge to leave another program's icon", || {
        left_undocked(&tray)
            .iter()
            .any(|&(_, pid)| pid == std::process::id())
            .then_some(())
    });
    assert!(tray.state().icons.is_empty(), "{:?}", tray.state());

    let port = {
        let mut si = installed(&bench, &wine);
        si.start();
        let item = wait_presented(&mut si, &tray, "idle");
        assert_eq!(si.state()["tray_icon"], true);

        // The picture follows the icon.
        let unread = picture_follows(&mut si, "unread");
        let idle = picture_follows(&mut si, "idle");
        assert!(unread < FOLLOWS && idle < FOLLOWS, "{unread:?}, {idle:?}");

        // Activating the item clicks the icon.
        activation_shows(&mut si, "activating the item", &item);

        // A Session of another Prefix asks too; its icon is left undocked, and shows nowhere:
        // Wine counts it as docked, so not even Wine's stand-alone window, which that Prefix
        // leaves on, shows it; the watch would see that window.
        let mut other = StandIn::prepared(&bench, wine.clone(), bench.dir().join("other-prefix"));
        other.turn_on_wine_tray_window();
        other.start();
        let (window, _) = other.wait("the other Prefix's icon to be left undocked", |si| {
            let members: Vec<u32> = ya_line::procs::members(&si.prefix)
                .iter()
                .map(|p| p.pid)
                .collect();
            left_undocked(&tray)
                .into_iter()
                .find(|(_, pid)| members.contains(pid))
        });
        assert_eq!(other.state()["tray_icon"], true);
        assert_eq!(items(&bench), [item]);
        let until = Instant::now() + MARGIN;
        while Instant::now() < until {
            assert!(!viewable(&bench, window), "the other Prefix's icon showed");
            std::thread::sleep(SAMPLE);
        }
        other.ask("exit");
        other.disconnect();
        // Gone, so that its icon cannot dock with a tray started later.
        eventually("the other Prefix's programs to end", || {
            ya_line::procs::of_prefix(&other.prefix)
                .is_empty()
                .then_some(())
        });
        si.disconnect();
        si.port
    };

    // A tray that starts takes the selection, and Wine docks the icon there; the item goes.
    bench
        .take_over_xembed()
        .expect("a tray takes the selection");
    {
        let mut si = again(&bench, &wine, port);
        back_in_the_tray(&si);
        let_go(&bench, &tray, false);
        click_shows(&mut si, "a click on the docked icon", |si| {
            si.click_tray_icon();
        });
        si.disconnect();
    }

    // The tray goes; the bridge leaves the selection to it for a moment, then takes it again and
    // presents the icon again. Wine tries to dock the icon at once and finds no tray; the icon
    // waits in Wine's hidden window, or on the root window, where the window manager makes it
    // larger, until the bridge announces itself. Docked after such a while with no tray, the icon
    // no longer passes the bridge's clicks on to the Stand-in in Wine 11.21, as after a bridge
    // that stopped (below), so none is made: the Supervisor shows and hides the application
    // without them (ADR 0007).
    bench.stop_xembed();
    {
        let mut si = again(&bench, &wine, port);
        wait_for_bridge(
            "the bridge to hold the selection again",
            &bench,
            &tray,
            || tray.state().manager,
        );
        wait_presented(&mut si, &tray, "idle");

        // The item goes with the Stand-in.
        si.ask("exit");
        si.disconnect();
        let_go(&bench, &tray, true);
    }
    nothing_of_the_shell_showed(watch, &bench, &tray);
    tray.stop();
    bench.stop().expect("the Bench stops");
}

/// With an XEmbed tray when the Stand-in starts: the bridge stays out of the way; then the tray
/// goes, and the bridge presents the icon; then a tray takes the selection back.
fn with_a_tray_first(kind: Kind) {
    let mut bench = Bench::start(&Options::new(kind)).expect("a Bench");
    let wine = managed_runtime(&bench);
    let watch = Watch::start(&bench);
    let tray = bridge(&bench, &bench.dir().join("prefix"), false);
    assert!(!tray.state().manager, "{:?}", tray.state());
    let port = {
        let mut si = installed(&bench, &wine);
        si.start();
        idle_in_the_tray(&si, "the idle icon in the tray");
        let state = tray.state();
        assert!(
            !state.manager && state.icons.is_empty() && items(&bench).is_empty(),
            "{state:?}"
        );
        click_shows(&mut si, "a click on the docked icon", |si| {
            si.click_tray_icon();
        });
        si.disconnect();
        si.port
    };

    // The tray goes; a moment later the bridge takes the selection and presents the icon, whose
    // picture follows it. No click is made: one docked after a while with no tray no longer
    // reaches the Stand-in (above).
    bench.stop_xembed();
    {
        let mut si = again(&bench, &wine, port);
        wait_for_bridge("the bridge to hold the selection", &bench, &tray, || {
            tray.state().manager
        });
        wait_presented(&mut si, &tray, "idle");
        let unread = picture_follows(&mut si, "unread");
        let idle = picture_follows(&mut si, "idle");
        assert!(unread < FOLLOWS && idle < FOLLOWS, "{unread:?}, {idle:?}");
        si.disconnect();
    }

    // A tray takes the selection back, and the icon goes back to it. A real click on an icon docked
    // in a tray after a tray went once is lost in Wine 11.21 (WineHQ bug 60515), and was lost here
    // in both kinds, so none is made.
    bench
        .take_over_xembed()
        .expect("a tray takes the selection");
    {
        let mut si = again(&bench, &wine, port);
        let_go(&bench, &tray, false);
        back_in_the_tray(&si);
        si.ask("exit");
        si.disconnect();
    }
    // The bridge never took the selection from a tray.
    assert!(
        !bench
            .recorded(Fake::XEmbed)
            .iter()
            .any(|e| e["event"] == "lost-selection"),
        "{:?}",
        bench.recorded(Fake::XEmbed)
    );
    nothing_of_the_shell_showed(watch, &bench, &tray);
    tray.stop();
    bench.stop().expect("the Bench stops");
}

/// The bridge of a Supervisor that replaces another takes over from the bridge that runs, and the
/// icon goes to it with its clicks; a bridge that stops, or ends as a killed Supervisor's does,
/// leaves the icon to Wine, which docks it with the next bridge.
fn when_the_bridge_ends(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).without(Fake::XEmbed)).expect("a Bench");
    let wine = managed_runtime(&bench);
    let prefix = bench.dir().join("prefix");
    let watch = Watch::start(&bench);
    let first = bridge(&bench, &prefix, false);
    let mut si = installed(&bench, &wine);
    si.start();
    wait_presented(&mut si, &first, "idle");

    // A successor takes the selection over while the first bridge runs, and the first stops at
    // once, as a replaced Supervisor does, maybe before it has seen the successor take over: the
    // icon goes to the successor, which keeps the selection.
    let second = bridge(&bench, &prefix, true);
    first.stop();
    let item = wait_presented(&mut si, &second, "idle");
    activation_shows(&mut si, "activating the successor's item", &item);
    assert!(second.state().manager, "{:?}", second.state());

    // The successor stops while the Stand-in runs, and then a bridge ends as a killed Supervisor's
    // would; each time the item goes and the next bridge gets the icon and its picture. Wine
    // tries to dock the icon again at once, and when it finds no bridge yet, the icon goes into
    // Wine's hidden window; docked again from there, it no longer passes clicks on to the Stand-in
    // in Wine 11.21, so no click is made here.
    second.stop();
    eventually("the item to go with its bridge", || {
        items(&bench).is_empty().then_some(())
    });
    let third = bridge(&bench, &prefix, false);
    wait_presented(&mut si, &third, "idle");
    let held = third.state().icons;
    let maps = MapsOf::start(&bench, &held);
    third.abandon();
    eventually("the item to go with its bridge", || {
        items(&bench).is_empty().then_some(())
    });
    let fourth = bridge(&bench, &prefix, false);
    wait_presented(&mut si, &fourth, "idle");
    // The icon the killed bridge held went back to the root window unmapped: no window showed
    // for it, for a window manager to take on and Wine to destroy at once. Mapped, it would be
    // seen on sway, whose window manager maps it at once; i3 is asked to map it, and Wine
    // destroyed it before i3 did.
    let mapped = maps.end();
    assert!(
        mapped.is_empty(),
        "the killed bridge's icons {mapped:?} were mapped after it ended"
    );

    si.ask("exit");
    si.disconnect();
    nothing_of_the_shell_showed(watch, &bench, &fourth);
    fourth.stop();
    bench.stop().expect("the Bench stops");
}

/// When the tray goes and nothing takes its place, Wine shows its stand-alone tray window, unless
/// the Prefix turns it off. Gives the windows of Wine's shell that showed, each with how long
/// after Wine took the icon back.
fn when_the_tray_goes_alone(kind: Kind, turned_off: bool) -> Vec<(XWindow, Duration)> {
    let mut bench = Bench::start(&Options::new(kind)).expect("a Bench");
    let wine = managed_runtime(&bench);
    let watch = Watch::start(&bench);
    let (port, icon) = {
        let mut si = installed(&bench, &wine);
        if !turned_off {
            si.turn_on_wine_tray_window();
        }
        si.start();
        // Wine watches the tray only once it has docked the icon there: a tray that went between
        // the two would leave it none the wiser.
        let icon = idle_in_the_tray(&si, "the idle icon in the tray");
        si.disconnect();
        (si.port, icon)
    };
    let taken_back = TakenBack::watch(&bench, icon);
    bench.stop_xembed();
    let taken_back = taken_back.wait().unwrap_or_else(|| {
        panic!(
            "Wine did not take the icon back within {SOON:?}; {}; {}",
            describe(&bench, icon),
            tray_tells(&again(&bench, &wine, port))
        )
    });
    std::thread::sleep(MARGIN);
    let seen = watch.end(&bench);
    let mut si = again(&bench, &wine, port);
    si.ask("exit");
    si.disconnect();
    bench.stop().expect("the Bench stops");
    seen.windows
        .into_iter()
        .map(|(window, at)| (window, at.saturating_duration_since(taken_back)))
        .collect()
}

fn wine_shows_its_tray_window_unless_told_not_to(kind: Kind) {
    let shown = when_the_tray_goes_alone(kind, false);
    let soonest = shown
        .iter()
        .map(|(_, after)| *after)
        .min()
        .unwrap_or_else(|| panic!("Wine showed no window of its own: the watch saw nothing"));
    // So the margin given below is ample.
    assert!(
        soonest < MARGIN / 4,
        "Wine's window showed after {soonest:?}: {shown:?}"
    );
    let shown = when_the_tray_goes_alone(kind, true);
    assert!(
        shown.is_empty(),
        "windows of Wine's shell showed: {shown:?}"
    );
}

#[test]
fn with_no_xembed_tray_the_bridge_presents_the_icon_in_an_x11_bench() {
    with_the_bridge_first(Kind::X11);
}

#[test]
fn with_no_xembed_tray_the_bridge_presents_the_icon_in_a_sway_bench() {
    with_the_bridge_first(Kind::Sway);
}

#[test]
fn with_an_xembed_tray_the_bridge_stays_out_of_the_way_in_an_x11_bench() {
    with_a_tray_first(Kind::X11);
}

#[test]
fn with_an_xembed_tray_the_bridge_stays_out_of_the_way_in_a_sway_bench() {
    with_a_tray_first(Kind::Sway);
}

#[test]
fn the_icon_survives_the_bridge_ending_in_an_x11_bench() {
    when_the_bridge_ends(Kind::X11);
}

#[test]
fn the_icon_survives_the_bridge_ending_in_a_sway_bench() {
    when_the_bridge_ends(Kind::Sway);
}

#[test]
fn windows_that_go_at_once_stay_with_no_bridge_in_an_x11_bench() {
    windows_that_go_at_once(Kind::X11);
}

#[test]
fn windows_that_go_at_once_stay_with_no_bridge_in_a_sway_bench() {
    windows_that_go_at_once(Kind::Sway);
}

#[test]
fn a_bridge_that_lost_the_selection_docks_nothing_in_an_x11_bench() {
    a_bridge_that_lost_the_selection(Kind::X11);
}

#[test]
fn a_bridge_that_lost_the_selection_docks_nothing_in_a_sway_bench() {
    a_bridge_that_lost_the_selection(Kind::Sway);
}

#[test]
fn wine_shows_its_tray_window_when_the_tray_goes_unless_told_not_to_in_an_x11_bench() {
    wine_shows_its_tray_window_unless_told_not_to(Kind::X11);
}

#[test]
fn wine_shows_its_tray_window_when_the_tray_goes_unless_told_not_to_in_a_sway_bench() {
    wine_shows_its_tray_window_unless_told_not_to(Kind::Sway);
}
