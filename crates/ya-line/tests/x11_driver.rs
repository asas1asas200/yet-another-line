//! What the X11 driver of ya-line's recommended Runtime fixes (ADR 0009), on sway, with the
//! Stand-in's main window without a frame (`frameless`), as LINE's is, so that its rectangle as
//! Windows sees it is the X window's.
//!
//! - Clicks reach the window under the pointer on a desktop whose output does not begin at the X
//!   screen's origin (`monitor-layouts`, ticket 68). Xwayland's screen begins at the origin of
//!   sway's layout whether or not an output is there, and Wine 11.21 took the virtual screen to
//!   begin there too: every window was off by the output's place, and a click, mapped from the
//!   screen's coordinates, landed outside the virtual screen, clamped to its edge. The main window
//!   floats (`for_window`). With the output at the origin, a press of the right button in its
//!   middle reaches it, and Windows has it where X shows it. The output then moves to 4000,989
//!   while the Session runs, as an output does when a screen is plugged in or arranged, and sway
//!   moves the window to another place on it: Windows has the window where X shows it, less the
//!   output's place, and a press in its middle reaches it. Wine 11.21 kept the window where it
//!   was, taking its new place to be off its screen, and the press landed at the screen's corner.
//! - A window that draws its own frame is not maximized because sway tiles it (`tiled-windows`,
//!   ticket 69). sway tells every X window it tiles that it is maximized, and Wine 11.21 maximized
//!   such a window for it, which the application takes to cover its monitor's work area: LINE's
//!   window grew over the screen once floated, and kept that size. With the Compositor rules on,
//!   as they are at first, the main window tiled alone, then beside the second window, is not
//!   maximized, not in full screen, and Windows has it where X shows it; floated, it takes its own
//!   size again.
//! - On a desktop whose window manager maximizes a window to the work area, as GNOME's, Xfce's and
//!   KDE Plasma's do, such a window is maximized as before, and stays so, where X shows it:
//!   maximized by the application, as LINE's maximize button does, and by the window manager, each
//!   then restored. The Session starts once the desktop's work area has settled, as GNOME's dock
//!   comes a moment after its session.
//! - On those desktops, a panel that takes more of the screen while the Session runs shrinks the
//!   work area Windows has (ticket 73): the Stand-in hears of it as of Windows' taskbar taking
//!   another part of the screen (`WM_SETTINGCHANGE` with `SPI_SETWORKAREA`), on which Qt reads each
//!   screen's available geometry again, and a window the application maximizes then is maximized
//!   over the new work area, and stays so, where X shows it. Wine 11.21 read the work area as a
//!   process started and followed no later change of it: the window, given the old work area, did
//!   not stay maximized. That maximize comes after the window manager's restore, which GNOME's
//!   window manager announces after it has resized the window: Wine asked it for the state it had
//!   already, waited for an answer that never came, and asked for no maximize after it, until the
//!   overlay's tenth patch took the window manager's own change for the answer.
//!
//! The pointer is sway's own, through a virtual pointer device (`common::virtual_pointer`). The
//! Stand-in comes installed, from the prepared Environment (`docs/checks.md`). Needs what
//! `crates/ya-line/tests/stand_in.rs` needs.

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bench::{Kind, Options, x11::XWindow};
use common::fixture::Fixture;
use common::stand_in::eventually;
use common::virtual_pointer::{BTN_RIGHT, VirtualPointer};
use serde_json::Value;
use x11rb::COPY_DEPTH_FROM_PARENT;
use x11rb::COPY_FROM_PARENT;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// sway floats every window of the Stand-in's from the start.
const FLOAT: &str = r#"for_window [class="stand-in"] floating enable"#;

/// Where the output moves to: away from the X screen's origin along both axes.
const AWAY: (i64, i64) = (4000, 989);

/// Where on the moved output sway then puts the main window's frame: far from where the window
/// was on it, in the output's middle.
const ON_IT: (i64, i64) = (100, 80);

/// The Stand-in's main window's own size.
const OWN_SIZE: (u32, u32) = (480, 300);

/// Asks sway, and gives its answer.
fn msg(f: &Fixture, args: &[&str]) -> Value {
    let out = f.bench.msg(args).expect("swaymsg");
    assert!(out.status.success(), "swaymsg {args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).expect("sway's answer as JSON")
}

/// The output's name and its rectangle in sway's layout: x, y, width, height.
fn output(f: &Fixture) -> (String, (i64, i64, i64, i64)) {
    let outputs = msg(f, &["-t", "get_outputs", "-r"]);
    let output = &outputs[0];
    let rect = &output["rect"];
    let number = |key: &str| rect[key].as_i64().expect("a number");
    (
        output["name"].as_str().expect("a name").to_owned(),
        (number("x"), number("y"), number("width"), number("height")),
    )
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
                    && w.viewable
                    && w.transient_for.is_none()
                    && w.pid.is_some_and(|p| members.contains(&p))
                    && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
            })
            .map(|w| w.id)
    })
}

/// The X window `id`, as X shows it now.
fn x_window(f: &Fixture, id: u32) -> Option<XWindow> {
    f.bench.x11_windows().ok()?.into_iter().find(|w| w.id == id)
}

/// The main window's rectangle as Windows sees it: left, top, right, bottom.
fn windows_rect(f: &Fixture) -> Option<(i64, i64, i64, i64)> {
    let rect: Vec<i64> = f.ask("rects")["main"]
        .as_array()?
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    let [left, top, right, bottom] = rect[..] else {
        return None;
    };
    Some((left, top, right, bottom))
}

/// Waits until Windows has the main window where X shows it, less `origin`, the place in sway's
/// layout of the output that is Windows' screen; gives the X window.
fn where_x_shows_it(f: &Fixture, main: u32, origin: (i64, i64)) -> XWindow {
    eventually("Windows to have the main window where X shows it", || {
        let w = x_window(f, main)?;
        let (x, y) = (i64::from(w.x) - origin.0, i64::from(w.y) - origin.1);
        let expected = (x, y, x + i64::from(w.width), y + i64::from(w.height));
        (windows_rect(f)? == expected).then_some(w)
    })
}

fn number(f: &Fixture, key: &str) -> u64 {
    f.ask("state")[key].as_u64().unwrap_or(0)
}

/// Presses and releases the right button in the middle of the window `w`, with a pointer of sway's
/// own, which the compositor moves over its outputs, here the one at `output`; waits until the
/// press reached the main window, as the Stand-in counts it.
fn right_click(f: &Fixture, w: &XWindow, output: (i64, i64, i64, i64)) {
    let var = |name: &str| f.bench.var(name).map(PathBuf::from).unwrap_or_default();
    let socket = var("XDG_RUNTIME_DIR").join(var("WAYLAND_DISPLAY"));
    let size = |v: i64| u32::try_from(v).expect("a size");
    let mut pointer = VirtualPointer::connect(&socket, size(output.2), size(output.3))
        .unwrap_or_else(|e| panic!("a virtual pointer on sway's seat: {e}"));
    let middle = |at: i32, extent: u32, start: i64| {
        i32::try_from(i64::from(at) + i64::from(extent / 2) - start).expect("a place")
    };
    let before = number(f, "right_clicks");
    pointer
        .put(
            middle(w.x, w.width, output.0),
            middle(w.y, w.height, output.1),
        )
        .expect("the pointer moves");
    std::thread::sleep(Duration::from_millis(300));
    pointer.button(BTN_RIGHT, true).expect("a press");
    std::thread::sleep(Duration::from_millis(100));
    pointer.button(BTN_RIGHT, false).expect("a release");
    eventually("the press to reach the main window", || {
        (number(f, "right_clicks") == before + 1).then_some(())
    });
}

/// Starts a Session whose main window has no frame, and waits for it to show; gives its X window.
fn start_frameless(f: &Fixture) -> u32 {
    f.succeed(&["start"]);
    main_window(f);
    f.ask("frameless on");
    f.succeed(&["stop"]);
    eventually("the Session's processes to end", || {
        f.members().is_empty().then_some(())
    });
    f.succeed(&["start"]);
    f.main_until("shown");
    main_window(f)
}

#[test]
fn clicks_reach_the_window_under_the_pointer_when_the_output_begins_away_from_the_origin() {
    let f = Fixture::prepared_with_options(&Options::new(Kind::Sway).compositor(&[FLOAT]));
    let main = start_frameless(&f);
    let (name, at_first) = output(&f);
    assert_eq!((at_first.0, at_first.1), (0, 0), "{at_first:?}");
    let w = where_x_shows_it(&f, main, (0, 0));
    right_click(&f, &w, at_first);

    // The output moves while the Session runs, and sway puts the window, floating on it, at another
    // place on it.
    let (x, y) = (AWAY.0.to_string(), AWAY.1.to_string());
    msg(&f, &["output", &name, "pos", &x, &y]);
    let moved = eventually("the output to move", || {
        let (_, rect) = output(&f);
        ((rect.0, rect.1) == AWAY).then_some(rect)
    });
    let (x, y) = (
        (AWAY.0 + ON_IT.0).to_string(),
        (AWAY.1 + ON_IT.1).to_string(),
    );
    msg(
        &f,
        &[
            &format!("[id={main}]"),
            "move",
            "absolute",
            "position",
            &x,
            &y,
        ],
    );
    // sway places the window's frame there, a pixel's or a title bar's worth from the window.
    eventually(
        "sway to put the main window at its place on the moved output",
        || {
            let w = x_window(&f, main)?;
            let near = |at: i32, place: i64| (i64::from(at) - place).abs() <= 40;
            (near(w.x, AWAY.0 + ON_IT.0) && near(w.y, AWAY.1 + ON_IT.1)).then_some(())
        },
    );
    let w = where_x_shows_it(&f, main, AWAY);
    right_click(&f, &w, moved);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_window_that_draws_its_own_frame_is_not_maximized_for_a_tile() {
    let f = Fixture::prepared(Kind::Sway);
    let main = start_frameless(&f);
    let held = |when: &str| {
        let w = where_x_shows_it(&f, main, (0, 0));
        let state = f.ask("state");
        assert_eq!(state["maximized"], false, "{when}: {state}");
        let tree = msg(&f, &["-t", "get_tree"]);
        let node = find(&tree, main).expect("the main window in sway's tree");
        assert_eq!(node["fullscreen_mode"], 0, "{when}: {node}");
        w
    };
    // Alone on its workspace, framed by ya-line, as the Compositor rules are at first.
    let alone = held("tiled alone");
    // Beside the second window: the tile is narrower, and the window follows it.
    f.ask("second");
    let beside = eventually("the main window's tile to narrow", || {
        let w = x_window(&f, main)?;
        (w.width < alone.width).then_some(w)
    });
    let beside_held = held("tiled beside the second window");
    assert_eq!(beside_held.width, beside.width);
    // Floated, it takes its own size.
    msg(&f, &[&format!("[id={main}]"), "floating", "enable"]);
    eventually("the floated main window to take its own size", || {
        let w = x_window(&f, main)?;
        ((w.width, w.height) == OWN_SIZE).then_some(())
    });
    held("floated");
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// The node of sway's tree that holds the X window `window`.
fn find(node: &Value, window: u32) -> Option<&Value> {
    if node["window"].as_u64() == Some(u64::from(window)) {
        return Some(node);
    }
    ["nodes", "floating_nodes"]
        .iter()
        .filter_map(|key| node[*key].as_array())
        .flatten()
        .find_map(|child| find(child, window))
}

/// How long a state is watched to hold, as Wine undoing it at once would not let it.
const HOLDS: Duration = Duration::from_secs(3);

/// How high the panel that comes while the Session runs is, in pixels.
const PANEL: u32 = 64;

/// A connection to the Bench's X display, and its screen.
fn x(f: &Fixture) -> (RustConnection, usize) {
    x11rb::connect(Some(f.bench.display())).expect("the display")
}

fn atom(conn: &RustConnection, name: &str) -> u32 {
    conn.intern_atom(false, name.as_bytes())
        .expect("an atom")
        .reply()
        .expect("an atom")
        .atom
}

/// The first work area the window manager publishes on the root window (`_NET_WORKAREA`):
/// x, y, width, height.
fn work_area(f: &Fixture) -> Option<(u32, u32, u32, u32)> {
    let (conn, screen) = x(f);
    let root = conn.setup().roots[screen].root;
    let reply = conn
        .get_property(
            false,
            root,
            atom(&conn, "_NET_WORKAREA"),
            AtomEnum::CARDINAL,
            0,
            4,
        )
        .ok()?
        .reply()
        .ok()?;
    let values: Vec<u32> = reply.value32()?.collect();
    let [x, y, width, height] = values[..] else {
        return None;
    };
    Some((x, y, width, height))
}

/// Whether the window manager holds the window `window` maximized, as its `_NET_WM_STATE` says.
fn held_maximized(f: &Fixture, window: u32) -> bool {
    let (conn, _) = x(f);
    let vertical = atom(&conn, "_NET_WM_STATE_MAXIMIZED_VERT");
    conn.get_property(
        false,
        window,
        atom(&conn, "_NET_WM_STATE"),
        AtomEnum::ATOM,
        0,
        32,
    )
    .ok()
    .and_then(|cookie| cookie.reply().ok())
    .and_then(|reply| {
        reply
            .value32()
            .map(|mut atoms| atoms.any(|a| a == vertical))
    })
    .unwrap_or(false)
}

/// Asks the window manager to maximize the window `window`, or to restore it, as a pager or a
/// keyboard shortcut does (EWMH `_NET_WM_STATE`), until the window manager's state shows it:
/// GNOME's window manager now and then takes no notice of such a request, and the next one does
/// it, as a shortcut pressed again does. Five requests at most, two seconds apart.
fn window_manager_maximizes(f: &Fixture, window: u32, maximize: bool) {
    for _ in 0..5 {
        let (conn, screen) = x(f);
        let root = conn.setup().roots[screen].root;
        let event = ClientMessageEvent::new(
            32,
            window,
            atom(&conn, "_NET_WM_STATE"),
            [
                u32::from(maximize),
                atom(&conn, "_NET_WM_STATE_MAXIMIZED_VERT"),
                atom(&conn, "_NET_WM_STATE_MAXIMIZED_HORZ"),
                2,
                0,
            ],
        );
        conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )
        .expect("the request");
        conn.flush().expect("the request is sent");
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if held_maximized(f, window) == maximize {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        eprintln!("the window manager took no notice of the request: asking again");
    }
}

/// A panel along the bottom of the screen, `PANEL` pixels high, that keeps them from every other
/// window (`_NET_WM_STRUT_PARTIAL`), as a desktop's panel or dock does; it goes with its connection.
fn panel(f: &Fixture) -> RustConnection {
    let (conn, screen) = x(f);
    let root = conn.setup().roots[screen].root;
    let (width, height) = f.bench.screen_size().expect("the screen's size");
    let window = conn.generate_id().expect("an id");
    let size = |v: u32| u16::try_from(v).expect("a size");
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        i16::try_from(height - PANEL).expect("a place"),
        size(width),
        size(PANEL),
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .expect("the panel");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atom(&conn, "_NET_WM_WINDOW_TYPE"),
        AtomEnum::ATOM,
        &[atom(&conn, "_NET_WM_WINDOW_TYPE_DOCK")],
    )
    .expect("its type");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atom(&conn, "_NET_WM_STRUT"),
        AtomEnum::CARDINAL,
        &[0, 0, 0, PANEL],
    )
    .expect("its strut");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atom(&conn, "_NET_WM_STRUT_PARTIAL"),
        AtomEnum::CARDINAL,
        &[0, 0, 0, PANEL, 0, 0, 0, 0, 0, 0, 0, width - 1],
    )
    .expect("its strut");
    conn.map_window(window).expect("the panel shows");
    conn.flush().expect("the panel shows");
    conn
}

/// Waits until the work area the window manager publishes has stayed the same for `HOLDS`.
fn settled_work_area(f: &Fixture) {
    let until = Instant::now() + Duration::from_secs(60);
    let mut last = (work_area(f), Instant::now());
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(250));
        let now = work_area(f);
        if now != last.0 {
            last = (now, Instant::now());
        } else if now.is_some() && last.1.elapsed() >= HOLDS {
            return;
        }
    }
    panic!("the work area did not settle: {:?}", last.0);
}

/// Waits until Windows considers the main window maximized, or not, as `maximized` says, then
/// watches that it stays so for `HOLDS`; a maximized window is also where X shows it.
fn holds(f: &Fixture, main: u32, maximized: bool, when: &str) {
    eventually(&format!("{when}: maximized={maximized}"), || {
        (f.ask("state")["maximized"] == maximized).then_some(())
    });
    let until = Instant::now() + HOLDS;
    while Instant::now() < until {
        let state = f.ask("state");
        assert_eq!(state["maximized"], maximized, "{when}: {state}");
        std::thread::sleep(Duration::from_millis(200));
    }
    if maximized {
        // Windows has the window where X shows it.
        let until = Instant::now() + Duration::from_secs(10);
        let mut seen = None;
        while Instant::now() < until {
            let w = x_window(f, main);
            let rect = windows_rect(f);
            if let (Some(w), Some(rect)) = (w, rect) {
                let (x, y) = (i64::from(w.x), i64::from(w.y));
                let shown = (x, y, x + i64::from(w.width), y + i64::from(w.height));
                if rect == shown {
                    return;
                }
                seen = Some((rect, shown));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        panic!(
            "{when}: Windows has the main window at {:?} and X shows it at {:?}, as left, top, \
             right, bottom; the work area is {:?}",
            seen.map(|s| s.0),
            seen.map(|s| s.1),
            work_area(f)
        );
    }
}

fn maximizes_where_a_maximized_window_goes(kind: Kind) {
    let f = Fixture::prepared(kind);
    settled_work_area(&f);
    let main = start_frameless(&f);
    // The application maximizes it, as LINE's maximize button does, then restores it.
    f.ask("maximize");
    holds(&f, main, true, "maximized by the application");
    f.ask("restore");
    holds(&f, main, false, "restored by the application");
    // The window manager maximizes it, as its keyboard shortcut does, then restores it.
    window_manager_maximizes(&f, main, true);
    holds(&f, main, true, "maximized by the window manager");
    window_manager_maximizes(&f, main, false);
    holds(&f, main, false, "restored by the window manager");
    // A panel takes more of the screen while the Session runs: the work area shrinks, the Stand-in
    // hears of it, and a window the application maximizes then is maximized over the new one.
    let before = work_area(&f).expect("a work area");
    let heard = f.ask("state")["work_area_changes"].as_u64().unwrap_or(0);
    let _panel = panel(&f);
    eventually("the work area to shrink for the panel", || {
        let now = work_area(&f)?;
        (now.3 < before.3).then_some(())
    });
    settled_work_area(&f);
    let after = work_area(&f).expect("a work area");
    eventually("the Stand-in to hear that the work area changed", || {
        (f.ask("state")["work_area_changes"].as_u64().unwrap_or(0) > heard).then_some(())
    });
    f.ask("maximize");
    holds(
        &f,
        main,
        true,
        "maximized by the application after the panel came",
    );
    let shown = x_window(&f, main).expect("the main window");
    assert!(
        i64::from(shown.y) + i64::from(shown.height) <= i64::from(after.1) + i64::from(after.3),
        "maximized after the panel came, X shows the main window at {shown:?}, below the work area \
         {after:?}"
    );
    f.ask("restore");
    holds(
        &f,
        main,
        false,
        "restored by the application after the panel came",
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// In GNOME's own session, on Wayland. Runs in a desktop image: `scripts/check-desktop-suites
/// gnome x11_driver`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn a_window_that_draws_its_own_frame_maximizes_where_a_maximized_window_goes_in_a_gnome_bench() {
    maximizes_where_a_maximized_window_goes(Kind::Gnome);
}

/// In Xfce. Runs in a desktop image: `scripts/check-desktop-suites xfce x11_driver`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn a_window_that_draws_its_own_frame_maximizes_where_a_maximized_window_goes_in_an_xfce_bench() {
    maximizes_where_a_maximized_window_goes(Kind::Xfce);
}

/// In KDE Plasma. Runs in a desktop image: `scripts/check-desktop-suites kde x11_driver`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn a_window_that_draws_its_own_frame_maximizes_where_a_maximized_window_goes_in_a_kde_bench() {
    maximizes_where_a_maximized_window_goes(Kind::Kde);
}
