//! A main window the application minimized, on i3 and sway, which minimize nothing (ticket 36),
//! with the Stand-in on the Managed runtime in both Bench kinds, one Bench each. The compositor
//! keeps its defaults: a window opens where the user is, and takes the focus. A window of the
//! test's own holds the focus, as the window a user types into. The Stand-in hides in its tray as
//! LINE does, its main window closed, and then shows it minimized and not activated, as X saw
//! LINE's main window when a message arrived while LINE was in its tray:
//!
//! - With `compositor.rules` off, the compositor shows the minimized main window and focuses it,
//!   and Windows keeps it minimized: what ya-line spares a user, as long as Wine does it.
//! - Switched on, a Supervisor started again takes the Session over and has that window hidden at
//!   once, as Windows and X see it, and the test's window has the focus again.
//! - Minimized again, the main window shows for a moment at most, as a client of the test's own
//!   hears its maps from the window itself, and is hidden again, the focus back on the test's
//!   window.
//! - `ya-line show` shows it again, focused and not minimized: Windows and X are in step again.
//! - The session log notes the duty once for each Supervisor, and nothing each time it hid the
//!   window, so that it does not keep when messages arrived.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive, as the tray tests do.

mod common;

use std::time::{Duration, Instant};

use bench::{Bench, Kind};
use common::fixture::Fixture;
use common::stand_in::eventually;
use serde_json::Value;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
    WindowClass as XClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

/// How long the compositor may show a minimized main window before ya-line has it hidden: a moment,
/// under the load of a full check.
const SHOWN_AT_MOST: Duration = Duration::from_secs(2);
/// How long the minimized main window must go on showing with the rules off.
const STILL: Duration = Duration::from_secs(2);

/// The compositor's answer to `args`, with `-r` for raw JSON.
fn msg(bench: &Bench, args: &[&str]) -> Value {
    let mut all = vec!["-r"];
    all.extend_from_slice(args);
    let out = bench.msg(&all).expect("the compositor's message tool runs");
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

/// A node's children in the compositor's tree, tiled and floating.
fn children(node: &Value) -> impl Iterator<Item = &Value> {
    ["nodes", "floating_nodes"]
        .into_iter()
        .filter_map(|key| node[key].as_array())
        .flatten()
}

/// The X window the compositor focuses.
fn focused_window(bench: &Bench) -> Option<u32> {
    fn find(node: &Value) -> Option<u32> {
        if node["focused"] == true {
            return node["window"].as_u64().and_then(|w| u32::try_from(w).ok());
        }
        children(node).find_map(find)
    }
    find(&msg(bench, &["-t", "get_tree"]))
}

/// The X window of the Session's main window.
fn main_window(f: &Fixture) -> u32 {
    eventually("the Session's main window", || {
        let members = f.members();
        f.bench
            .x11_windows()
            .ok()?
            .into_iter()
            .find(|w| {
                !w.override_redirect
                    && w.transient_for.is_none()
                    && w.pid.is_some_and(|p| members.contains(&p))
                    && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
            })
            .map(|w| w.id)
    })
}

/// Whether X shows `window`: it is mapped, and so is every window it lies in.
fn viewable(f: &Fixture, window: u32) -> bool {
    f.bench
        .x11_windows()
        .ok()
        .into_iter()
        .flatten()
        .any(|w| w.id == window && w.viewable)
}

/// What the test sees of the main window and the focus, for a failure's message.
fn about(f: &Fixture, main: u32) -> String {
    format!(
        "Windows: {}; X shows the main window: {}; the focus: {:?}",
        f.ask("state"),
        viewable(f, main),
        focused_window(&f.bench)
    )
}

/// Waits until `check` holds, telling `tell` when it does not in time.
fn until(what: &str, mut check: impl FnMut() -> bool, tell: impl Fn() -> String) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !check() {
        assert!(Instant::now() < deadline, "{what}: {}", tell());
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A window of the test's own, as the window a user types into.
struct Holder {
    _conn: RustConnection,
    window: u32,
}

impl Holder {
    fn open(bench: &Bench) -> Self {
        let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().expect("an id");
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            400,
            300,
            0,
            XClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().background_pixel(0x0000_8000),
        )
        .expect("the window");
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"holder\0holder\0",
        )
        .expect("its class");
        conn.map_window(window).expect("mapped");
        conn.flush().expect("flushed");
        Self {
            _conn: conn,
            window,
        }
    }
}

/// The maps and unmaps of one window, as a client of the test's own hears them from the window
/// itself, wherever the compositor puts it.
struct Watched {
    conn: RustConnection,
    window: u32,
}

impl Watched {
    fn start(bench: &Bench, window: u32) -> Self {
        let (conn, _) = x11rb::connect(Some(bench.display())).expect("the display");
        conn.change_window_attributes(
            window,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )
        .expect("asked")
        .check()
        .expect("listening");
        Self { conn, window }
    }

    /// The next map or unmap heard before `deadline`: `true` for a map.
    fn next(&self, deadline: Instant) -> Option<bool> {
        while Instant::now() < deadline {
            match self.conn.poll_for_event().expect("the display") {
                Some(Event::MapNotify(ev)) if ev.window == self.window => return Some(true),
                Some(Event::UnmapNotify(ev)) if ev.window == self.window => return Some(false),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        None
    }

    /// How long the window showed once it next mapped, which it must within half a minute;
    /// `None` when it was not unmapped within `limit` of its map.
    fn shown_for(&self, limit: Duration) -> Option<Duration> {
        let mapped = loop {
            match self.next(Instant::now() + Duration::from_secs(30)) {
                Some(true) => break Instant::now(),
                Some(false) => {}
                None => panic!("the window did not map"),
            }
        };
        loop {
            match self.next(mapped + limit) {
                Some(false) => return Some(mapped.elapsed()),
                Some(true) => {}
                None => return None,
            }
        }
    }
}

fn exercise(kind: Kind) {
    let f = Fixture::prepared(kind);

    // Off: what ya-line spares a user.
    f.succeed(&["config", "set", "compositor.rules", "false"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    let main = main_window(&f);
    assert!(f.log().contains("event=minimized hide=off"), "{}", f.log());
    f.ask("close");
    f.main_until("hidden");
    let holder = Holder::open(&f.bench);
    until(
        "the test's window to have the focus",
        || focused_window(&f.bench) == Some(holder.window),
        || about(&f, main),
    );
    f.ask("minimize");
    until(
        "the compositor to show the minimized main window and focus it, rules off",
        || viewable(&f, main) && focused_window(&f.bench) == Some(main),
        || about(&f, main),
    );
    std::thread::sleep(STILL);
    let state = f.ask("state");
    assert!(
        state["main"] == "shown" && state["minimized"] == true && viewable(&f, main),
        "the minimized main window did not go on showing, minimized as Windows sees it: {}",
        about(&f, main)
    );

    // On, as a Supervisor started again takes the Session over: hidden at once.
    f.succeed(&["config", "set", "compositor.rules", "true"]);
    f.succeed(&["restart-supervisor"]);
    until(
        "the adopted Session's minimized main window to be hidden, the focus back",
        || {
            f.main() == "hidden"
                && !viewable(&f, main)
                && focused_window(&f.bench) == Some(holder.window)
        },
        || about(&f, main),
    );
    assert!(f.log().contains("event=minimized hide=on"), "{}", f.log());

    // On, as the Session runs: shown for a moment at most.
    let watched = Watched::start(&f.bench, main);
    f.ask("minimize");
    let shown = watched.shown_for(SHOWN_AT_MOST);
    println!("{kind:?}: the minimized main window showed for {shown:?}");
    assert!(
        shown.is_some(),
        "the minimized main window still shows {SHOWN_AT_MOST:?} after it mapped: {}",
        about(&f, main)
    );
    until(
        "the main window to be hidden, the focus back",
        || f.main() == "hidden" && focused_window(&f.bench) == Some(holder.window),
        || about(&f, main),
    );

    // Shown again: focused, and not minimized.
    f.succeed(&["show"]);
    f.main_until("shown");
    until(
        "the main window to show, focused and not minimized",
        || {
            f.ask("state")["minimized"] == false
                && viewable(&f, main)
                && focused_window(&f.bench) == Some(main)
        },
        || about(&f, main),
    );

    // Once for each Supervisor, and never for a window hidden.
    let log = f.log();
    assert_eq!(log.matches("event=minimized").count(), 2, "{log}");
    f.succeed(&["stop"]);
    drop(watched);
    drop(holder);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_minimized_main_window_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn a_minimized_main_window_in_a_sway_bench() {
    exercise(Kind::Sway);
}
