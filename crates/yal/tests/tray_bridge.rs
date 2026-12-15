//! The Tray bridge's mechanism (ADR 0007) with the Stand-in on the Managed runtime, in both Bench
//! kinds. With no XEmbed tray, the bridge holds the tray selection and presents the Stand-in's
//! icon at the Bench's StatusNotifierItem host, under a fixed title, with the picture the
//! Stand-in's tray rules expect; the picture follows the icon within a second; activating the
//! item clicks the icon; the icons of another Prefix's Session and of another program are left
//! undocked, and the other Session's shows nowhere. With an XEmbed tray, the bridge stays out of
//! the way and Wine docks there. The icon follows when a tray takes the selection or goes while
//! the Stand-in runs, when a bridge takes over from another, and when the bridge ends and another
//! starts. Wine's stand-alone tray window, which shows by default when a tray goes and nothing
//! takes its place, shows in none of these: the tests turn it off in the Prefix, as Provisioning
//! is to.
//!
//! Needs what crates/yal/tests/stand_in.rs needs.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bench::fakes::sni::pictures;
use bench::x11::XWindow;
use bench::{Bench, Fake, Kind, Options};
use common::stand_in::{SOON, StandIn, eventually, managed_runtime};
use serde_json::Value;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, CreateWindowAux,
    EventMask, MapState, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};
use yal::profile::{IconImage, WindowClass as Class};
use yal::tray::{Bridge, Options as BridgeOptions};

/// How soon the picture at the StatusNotifierItem host follows the icon (the ticket's criterion).
const FOLLOWS: Duration = Duration::from_secs(1);
/// The item's title and id.
const TITLE: &str = "Stand-in";
const ID: &str = "yal-stand-in";
/// How often the display is looked at for windows of Wine's shell.
const SAMPLE: Duration = Duration::from_millis(20);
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
    Bridge::start(BridgeOptions {
        display: Some(bench.display().to_owned()),
        bus: Some(bench.bus().to_owned()),
        id: ID.into(),
        title: TITLE.into(),
        accept: Box::new(move |pid| {
            pid.is_some_and(|pid| yal::procs::members(&prefix).iter().any(|p| p.pid == pid))
        }),
        take_over,
    })
    .unwrap_or_else(|e| panic!("the Tray bridge starts: {e}; {:?}", bench.ended_programs()))
}

/// The items registered at the StatusNotifierItem host now, in the order they came.
fn items(bench: &Bench) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for event in bench.recorded(Fake::Sni) {
        let Some(item) = event["item"].as_str().map(str::to_owned) else {
            continue;
        };
        match event["event"].as_str() {
            Some("registered") => {
                items.retain(|i| *i != item);
                items.push(item);
            }
            Some("unregistered") => items.retain(|i| *i != item),
            _ => {}
        }
    }
    items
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
    let snapshot: Value = si.bench.recorded(Fake::Sni).into_iter().rev().find(|e| {
        e["event"] == "snapshot" && e["item"] == item.as_str() && e.get("error").is_none()
    })?;
    let (width, height, argb) = pictures(&snapshot["icon"]).into_iter().next()?;
    let pixels = argb
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[a, r, g, b]| if a == 0 { (0, 0, 0) } else { (r, g, b) })
        .collect();
    let image = IconImage {
        width,
        height,
        pixels,
    };
    Some(Shown {
        item: item.clone(),
        state: si.profile.tray_state(&image).map(|s| s.state.clone()),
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

/// The running Stand-in, to drive again after the Bench changed: the control port it was started
/// with goes with it.
fn again<'a>(bench: &'a Bench, wine: &Path, port: u16) -> StandIn<'a> {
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

/// Asks the XEmbed tray of the Bench's display to dock a window of the test's own, as a program
/// other than Wine would. Gives the connection, which keeps the window.
fn ask_to_dock(bench: &Bench) -> RustConnection {
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom
    };
    let (selection, opcode, pid, xembed_info) = (
        atom(&format!("_NET_SYSTEM_TRAY_S{screen}")),
        atom("_NET_SYSTEM_TRAY_OPCODE"),
        atom("_NET_WM_PID"),
        atom("_XEMBED_INFO"),
    );
    let window = conn.generate_id().expect("an id");
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        16,
        16,
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .expect("a window");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        pid,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )
    .expect("its process");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        xembed_info,
        xembed_info,
        &[0, XEMBED_MAPPED],
    )
    .expect("its XEmbed information");
    let owner = conn
        .get_selection_owner(selection)
        .expect("the tray")
        .reply()
        .expect("the tray")
        .owner;
    let request = ClientMessageEvent::new(32, owner, opcode, [CURRENT_TIME, 0, window, 0, 0]);
    conn.send_event(false, owner, EventMask::NO_EVENT, request)
        .expect("the request");
    conn.flush().expect("the request");
    conn
}

/// Windows that ask the bridge to dock them and go at once, each at another moment within a
/// millisecond of asking, as Wine's icon windows do when Wine makes them anew: the bridge holds
/// none of them afterwards.
fn windows_that_go_at_once(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).without(Fake::XEmbed)).expect("a Bench");
    let tray = Bridge::start(BridgeOptions {
        display: Some(bench.display().to_owned()),
        bus: Some(bench.bus().to_owned()),
        id: ID.into(),
        title: TITLE.into(),
        accept: Box::new(|_| true),
        take_over: false,
    })
    .expect("the Tray bridge starts");
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom
    };
    let (opcode, xembed_info) = (atom("_NET_SYSTEM_TRAY_OPCODE"), atom("_XEMBED_INFO"));
    let owner = conn
        .get_selection_owner(atom(&format!("_NET_SYSTEM_TRAY_S{screen}")))
        .expect("the tray")
        .reply()
        .expect("the tray")
        .owner;
    let ask = |xembed: bool| {
        let window = conn.generate_id().expect("an id");
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            16,
            16,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .expect("a window");
        if xembed {
            conn.change_property32(
                PropMode::REPLACE,
                window,
                xembed_info,
                xembed_info,
                &[0, XEMBED_MAPPED],
            )
            .expect("its XEmbed information");
        }
        let request = ClientMessageEvent::new(32, owner, opcode, [CURRENT_TIME, 0, window, 0, 0]);
        conn.send_event(false, owner, EventMask::NO_EVENT, request)
            .expect("the request");
        conn.flush().expect("the request");
        window
    };
    // A window that is no XEmbed client's is left undocked, whoever asks.
    let plain = ask(false);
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
    conn.destroy_window(plain).expect("the window goes");
    for round in 0..300_u64 {
        let window = ask(true);
        std::thread::sleep(Duration::from_micros(round * 7919 % 1000));
        conn.destroy_window(window).expect("the window goes");
        conn.flush().expect("the window goes");
    }
    conn.get_input_focus()
        .expect("a round trip")
        .reply()
        .expect("a round trip");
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
    if let Err(e) = conn.get_input_focus().map(|c| c.reply()) {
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
    let tray = Bridge::start(BridgeOptions {
        display: Some(bench.display().to_owned()),
        bus: Some(bench.bus().to_owned()),
        id: ID.into(),
        title: TITLE.into(),
        accept: Box::new(|_| true),
        take_over: false,
    })
    .expect("the Tray bridge starts");
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom
    };
    let (opcode, xembed_info) = (atom("_NET_SYSTEM_TRAY_OPCODE"), atom("_XEMBED_INFO"));
    let selection = atom(&format!("_NET_SYSTEM_TRAY_S{screen}"));
    let manager = conn
        .get_selection_owner(selection)
        .expect("the bridge")
        .reply()
        .expect("the bridge")
        .owner;
    bench
        .take_over_xembed()
        .expect("a tray takes the selection");
    wait_for_bridge("the bridge to lose the selection", &bench, &tray, || {
        !tray.state().manager
    });
    let window = conn.generate_id().expect("an id");
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        16,
        16,
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .expect("a window");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        xembed_info,
        xembed_info,
        &[0, XEMBED_MAPPED],
    )
    .expect("its XEmbed information");
    let request = ClientMessageEvent::new(32, manager, opcode, [CURRENT_TIME, 0, window, 0, 0]);
    conn.send_event(false, manager, EventMask::NO_EVENT, request)
        .expect("the request");
    conn.flush().expect("the request");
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

/// The `_XEMBED_INFO` flags of `window`, `None` when it has none or is gone.
fn xembed_flags(bench: &Bench, window: u32) -> Option<u32> {
    let (conn, _) = x11rb::connect(Some(bench.display())).ok()?;
    let atom = conn
        .intern_atom(false, b"_XEMBED_INFO")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let reply = conn
        .get_property(false, window, atom, atom, 0, 2)
        .ok()?
        .reply()
        .ok()?;
    reply.value32()?.nth(1)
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
        let (conn, _) = x11rb::connect(Some(bench.display())).expect("the display");
        for &window in windows {
            conn.change_window_attributes(
                window,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
            )
            .expect("the window's events")
            .check()
            .expect("the window's events");
        }
        Self {
            conn,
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

/// What a watch saw.
struct Seen {
    /// The windows of Wine's shell on the screen that were no icon, with when each was first seen.
    windows: Vec<(XWindow, Instant)>,
    samples: u32,
    failures: u32,
}

/// Looks at the display every `SAMPLE`, from its start to its end, for windows of Wine's shell
/// (`explorer.exe`) shown on the screen that are no icon: its stand-alone tray window, tooltips,
/// balloons. Icon windows, which carry `_XEMBED_INFO`, are left out, docked or not: one that a
/// tray which went put back on the root window shows there until Wine docks it again, and is not
/// counted. A window shown for less than a sample can be missed.
struct Watch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Seen>>,
}

impl Watch {
    fn start(bench: &Bench) -> Self {
        let display = bench.display().to_owned();
        let screen = bench.screen_size().expect("the screen's size");
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let (conn, _) = x11rb::connect(Some(&display)).expect("the display");
                let xembed_info = conn
                    .intern_atom(false, b"_XEMBED_INFO")
                    .expect("an atom")
                    .reply()
                    .expect("an atom")
                    .atom;
                // Whether a window is no icon; `None` when it went before it could be asked, as
                // an icon window does when Wine makes it anew.
                let no_icon = |window: u32| {
                    conn.get_property(false, window, xembed_info, xembed_info, 0, 2)
                        .ok()
                        .and_then(|c| c.reply().ok())
                        .map(|r| r.value_len == 0)
                };
                let mut seen = Seen {
                    windows: Vec::new(),
                    samples: 0,
                    failures: 0,
                };
                while !stop.load(Ordering::SeqCst) {
                    match bench::x11::windows(&display) {
                        Ok(windows) => {
                            seen.samples += 1;
                            for window in windows {
                                let shell = window
                                    .class
                                    .as_deref()
                                    .is_some_and(|c| c.eq_ignore_ascii_case("explorer.exe"));
                                if shell
                                    && window.viewable
                                    && window.on_screen(screen)
                                    && !seen.windows.iter().any(|(w, _)| w.id == window.id)
                                    && no_icon(window.id) == Some(true)
                                {
                                    seen.windows.push((window, Instant::now()));
                                }
                            }
                        }
                        Err(_) => seen.failures += 1,
                    }
                    std::thread::sleep(SAMPLE);
                }
                seen
            })
        };
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Ends the watch. It must have looked, and always succeeded.
    fn end(mut self, bench: &Bench) -> Seen {
        self.stop.store(true, Ordering::SeqCst);
        let seen = self
            .thread
            .take()
            .expect("a watch")
            .join()
            .expect("the watch ends");
        assert!(
            seen.samples >= 10 && seen.failures == 0,
            "the watch looked {} times and failed {} times; {:?}",
            seen.samples,
            seen.failures,
            bench.ended_programs()
        );
        seen
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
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
    assert!(tray.state().manager, "{:?}", tray.state());

    // The selection is the display's, so other programs ask the bridge too; it leaves their icons
    // undocked.
    let _other = ask_to_dock(&bench);
    eventually("the bridge to leave another program's icon", || {
        left_undocked(&tray)
            .iter()
            .any(|&(_, pid)| pid == std::process::id())
            .then_some(())
    });
    assert!(tray.state().icons.is_empty(), "{:?}", tray.state());

    let port = {
        let mut si = StandIn::new(&bench, wine.clone());
        si.install();
        si.turn_off_wine_tray_window();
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
        let mut other = StandIn::new(&bench, wine.clone());
        other.prefix = bench.dir().join("other-prefix");
        other.install();
        other.start();
        let (window, _) = other.wait("the other Prefix's icon to be left undocked", |si| {
            let members: Vec<u32> = yal::procs::members(&si.prefix)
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
            yal::procs::of_prefix(&other.prefix)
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
        si.wait("the icon to dock in the tray", |si| si.docked_icon());
        let_go(&bench, &tray, false);
        si.wait("the idle icon in the tray", |si| {
            (si.tray_state()? == "idle").then_some(())
        });
        click_shows(&mut si, "a click on the docked icon", |si| {
            si.click_tray_icon();
        });
        si.disconnect();
    }

    // The tray goes; the bridge takes the selection again and presents the icon again. Wine
    // tries to dock the icon at once, possibly before the bridge holds the selection; the icon
    // then waits in Wine's hidden window until the bridge announces itself.
    bench.stop_xembed();
    {
        let mut si = again(&bench, &wine, port);
        wait_for_bridge(
            "the bridge to hold the selection again",
            &bench,
            &tray,
            || tray.state().manager,
        );
        let item = wait_presented(&mut si, &tray, "idle");
        activation_shows(&mut si, "activating the item again", &item);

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
        let mut si = StandIn::new(&bench, wine.clone());
        si.install();
        si.turn_off_wine_tray_window();
        si.start();
        si.wait("the icon to dock in the tray", |si| si.docked_icon());
        si.wait("the idle icon in the tray", |si| {
            (si.tray_state()? == "idle").then_some(())
        });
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

    // The tray goes; the bridge takes the selection and presents the icon.
    bench.stop_xembed();
    {
        let mut si = again(&bench, &wine, port);
        wait_for_bridge("the bridge to hold the selection", &bench, &tray, || {
            tray.state().manager
        });
        let item = wait_presented(&mut si, &tray, "idle");
        let unread = picture_follows(&mut si, "unread");
        let idle = picture_follows(&mut si, "idle");
        assert!(unread < FOLLOWS && idle < FOLLOWS, "{unread:?}, {idle:?}");
        activation_shows(&mut si, "activating the item", &item);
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
        si.wait("the idle icon in the tray again", |si| {
            (si.tray_state()? == "idle").then_some(())
        });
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
    let mut si = StandIn::new(&bench, wine);
    si.install();
    si.turn_off_wine_tray_window();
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
        let mut si = StandIn::new(&bench, wine.clone());
        si.install();
        if turned_off {
            si.turn_off_wine_tray_window();
        }
        si.start();
        let icon = si.wait("the icon to dock in the tray", |si| si.docked_icon());
        si.disconnect();
        (si.port, icon)
    };
    assert_eq!(xembed_flags(&bench, icon), Some(1));
    bench.stop_xembed();
    // Wine withdraws the icon from embedding, or drops its window, and in the same step docks it
    // anew or shows its stand-alone window.
    eventually("Wine to take the icon back", || {
        (xembed_flags(&bench, icon) != Some(1)).then_some(())
    });
    let taken_back = Instant::now();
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
