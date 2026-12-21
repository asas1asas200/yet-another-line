//! A main window the application minimized, with the Stand-in on the Managed runtime, one Bench
//! each: on i3 and sway, which minimize nothing, and on GNOME, Xfce and KDE Plasma, whose window
//! managers minimize windows, in their own Benches (`exercise_stacking`, below).
//!
//! On i3 and sway the compositor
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

use crate::common;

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

/// The window manager's state of `window`: `WM_STATE` (1 normal, 3 iconic) and whether
/// `_NET_WM_STATE` holds `_NET_WM_STATE_HIDDEN`, as a window manager that minimizes windows says
/// of a minimized one.
fn window_manager_state(bench: &Bench, window: u32) -> (Option<u32>, bool) {
    let (conn, _) = x11rb::connect(Some(bench.display())).expect("the display");
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("asked")
            .reply()
            .expect("an atom")
            .atom
    };
    let values = |property: u32, length: u32| -> Vec<u32> {
        conn.get_property(false, window, property, AtomEnum::ANY, 0, length)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default()
    };
    let state = values(atom("WM_STATE"), 2).first().copied();
    let hidden = values(atom("_NET_WM_STATE"), 32).contains(&atom("_NET_WM_STATE_HIDDEN"));
    (state, hidden)
}

/// Whether X shows `window` as the window manager keeps it in the normal state, not hidden.
fn shown_normal(f: &Fixture, window: u32) -> bool {
    viewable(f, window) && window_manager_state(&f.bench, window) == (Some(1), false)
}

/// What the test sees of the main window, for a failure's message on a stacking desktop.
fn about_stacking(f: &Fixture, main: u32) -> String {
    format!(
        "Windows: {}; X shows the main window: {}; its WM_STATE and hidden state: {:?}",
        f.ask("state"),
        viewable(f, main),
        window_manager_state(&f.bench, main)
    )
}

/// Asks the window manager to activate `window`, as a dock or a taskbar does for a click on it:
/// one minimized it shows again.
fn activate(bench: &Bench, window: u32) {
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let active = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")
        .expect("asked")
        .reply()
        .expect("an atom")
        .atom;
    // Source 2: a pager, as a dock or a taskbar is to EWMH.
    let event = x11rb::protocol::xproto::ClientMessageEvent::new(
        32,
        window,
        active,
        [2, x11rb::CURRENT_TIME, 0, 0, 0],
    );
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .expect("sent");
    conn.flush().expect("flushed");
}

/// On a desktop whose window manager minimizes windows. GNOME Shell 42 minimizes a window Wine
/// maps minimized and shows it a moment later, in the normal state, while Windows keeps it
/// minimized: the main window then shows black, as LINE's did when a message arrived while it was
/// in its tray and maximized. The Stand-in does that as LINE did, maximized first:
///
/// - Within a moment the window manager keeps it minimized, or ya-line has it hidden, and nothing
///   shows it in the normal state while Windows keeps it minimized, then or after.
/// - `ya-line show` shows it again, not minimized.
/// - The application minimizes it as it shows, as LINE's own minimize button does: the window
///   manager keeps it minimized and ya-line leaves it alone; shown again from the window manager,
///   as a click in a dock shows it, it stays shown, not minimized.
fn exercise_stacking(kind: Kind) {
    let f = Fixture::prepared(kind);
    f.succeed(&["start"]);
    f.main_until("shown");
    assert!(f.log().contains("event=minimized hide=on"), "{}", f.log());
    f.ask("maximize");
    until(
        "the main window to be maximized",
        || f.ask("state")["maximized"] == true,
        || f.ask("state").to_string(),
    );
    f.ask("close");
    f.main_until("hidden");

    // A message arrives while it is in its tray.
    f.ask("minimize");
    let main = main_window(&f);
    // Shown in the normal state while Windows keeps it minimized: what shows black.
    let black = |f: &Fixture| {
        let state = f.ask("state");
        state["main"] == "shown" && state["minimized"] == true && shown_normal(f, main)
    };
    let mut shown_since: Option<Instant> = None;
    let mut longest = Duration::ZERO;
    let deadline = Instant::now() + SHOWN_AT_MOST + STILL;
    while Instant::now() < deadline {
        if black(&f) {
            let since = *shown_since.get_or_insert_with(Instant::now);
            longest = longest.max(since.elapsed());
            assert!(
                since.elapsed() < SHOWN_AT_MOST,
                "the minimized main window still shows {SHOWN_AT_MOST:?} after it showed: {}",
                about_stacking(&f, main)
            );
        } else {
            shown_since = None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!(
        "{kind:?}: the minimized main window showed for {longest:?} at most; then: {}",
        about_stacking(&f, main)
    );
    let state = f.ask("state");
    assert!(
        state["main"] == "hidden" || (state["minimized"] == true && !shown_normal(&f, main)),
        "the window manager does not keep the minimized main window minimized, nor did ya-line \
         hide it: {}",
        about_stacking(&f, main)
    );

    // Shown again: not minimized.
    f.succeed(&["show"]);
    f.main_until("shown");
    let main = main_window(&f);
    until(
        "the main window to show, not minimized",
        || f.ask("state")["minimized"] == false && shown_normal(&f, main),
        || about_stacking(&f, main),
    );

    // Minimized as it shows, as LINE's own button does: the window manager's, and left alone.
    f.ask("minimize");
    until(
        "the window manager to keep the main window minimized",
        || f.ask("state")["minimized"] == true && !shown_normal(&f, main),
        || about_stacking(&f, main),
    );
    std::thread::sleep(STILL);
    let state = f.ask("state");
    assert!(
        state["main"] == "shown" && state["minimized"] == true,
        "ya-line did not leave alone the main window the application minimized as it showed: {}",
        about_stacking(&f, main)
    );

    // Shown again from the window manager, as a click in a dock shows it: it stays shown.
    // Asked again every two seconds: a window manager now and then takes no notice of a pager's
    // request, as GNOME's did of one to maximize (x11_driver.rs).
    let mut asked: Option<Instant> = None;
    until(
        "the main window to show again from the window manager, not minimized",
        || {
            if asked.is_none_or(|at| at.elapsed() >= Duration::from_secs(2)) {
                activate(&f.bench, main);
                asked = Some(Instant::now());
            }
            f.ask("state")["minimized"] == false && shown_normal(&f, main)
        },
        || about_stacking(&f, main),
    );
    std::thread::sleep(STILL);
    assert!(
        f.main() == "shown" && f.ask("state")["minimized"] == false && shown_normal(&f, main),
        "the main window shown from the window manager did not stay shown: {}",
        about_stacking(&f, main)
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// In Ubuntu's GNOME session. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn a_minimized_main_window_in_a_gnome_bench() {
    exercise_stacking(Kind::Gnome);
}

/// In Xfce. Runs in a desktop image: `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn a_minimized_main_window_in_an_xfce_bench() {
    exercise_stacking(Kind::Xfce);
}

/// In KDE Plasma. Runs in a desktop image: `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn a_minimized_main_window_in_a_kde_bench() {
    exercise_stacking(Kind::Kde);
}
