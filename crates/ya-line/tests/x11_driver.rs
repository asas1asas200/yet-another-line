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
//!
//! The pointer is sway's own, through a virtual pointer device (`common::virtual_pointer`). The
//! Stand-in comes installed, from the prepared Environment (`docs/checks.md`). Needs what
//! `crates/ya-line/tests/stand_in.rs` needs.

mod common;

use std::path::PathBuf;
use std::time::Duration;

use bench::{Kind, Options, x11::XWindow};
use common::fixture::Fixture;
use common::stand_in::eventually;
use common::virtual_pointer::{BTN_RIGHT, VirtualPointer};
use serde_json::Value;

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
