//! The Stand-in's viewer, a program of its own as LINE's media plug-in is (ticket 52), with the
//! Stand-in on the Managed runtime in both Bench kinds, i3 on X11 and sway, one Bench each:
//!
//! - Provisioning has Wine load no copy of `msvcp140_2` for the viewer, as the Stand-in's App
//!   profile asks: the viewer cannot load the library, and the Stand-in itself, another program
//!   of the same Prefix, can. So Wine applies what ya-line wrote for one program to that program
//!   alone.
//! - The viewer's window, managed and owned by no window as a main window is, floats from its start
//!   at its own size, and the main window keeps its size: LINE ended its photo viewer when i3 tiled
//!   the viewer beside the main window. ya-line counts the viewer as none of the application's main
//!   windows.
//! - With `compositor.rules` off, the compositor tiles the viewer: ya-line's float is what keeps it from
//!   that.
//! - `ya-line stop` ends the viewer with the application.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive, as the compositor tests do.

mod common;

use std::time::Duration;

use bench::x11::XWindow;
use bench::{Bench, Kind};
use common::fixture::Fixture;
use common::stand_in::eventually;
use serde_json::Value;

/// The size of the Stand-in's viewer, as LINE's photo viewer's.
const VIEWER: (u32, u32) = (602, 762);

/// The compositor's tree, as raw JSON.
fn tree(bench: &Bench) -> Value {
    let out = bench
        .msg(&["-r", "-t", "get_tree"])
        .expect("the compositor's message tool runs");
    serde_json::from_slice(&out.stdout).expect("the tree as JSON")
}

/// Whether the X window `window` is in the compositor's tree, and whether it floats there.
fn floats(bench: &Bench, window: u32) -> Option<bool> {
    fn find(node: &Value, window: u32, floats: bool) -> Option<bool> {
        if node["window"].as_u64() == Some(u64::from(window)) {
            return Some(floats);
        }
        [("nodes", floats), ("floating_nodes", true)]
            .into_iter()
            .flat_map(|(key, floating)| {
                node[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(move |child| (child, floating))
            })
            .find_map(|(child, floating)| find(child, window, floating))
    }
    find(&tree(bench), window, false)
}

/// The Session's managed windows of the program `image`, as X shows them now.
fn windows_of(f: &Fixture, image: &str) -> Vec<XWindow> {
    let members = f.members();
    f.bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            !w.override_redirect
                && w.viewable
                && w.pid.is_some_and(|pid| {
                    members.contains(&pid)
                        && ya_line::procs::image(pid).is_some_and(|i| i.eq_ignore_ascii_case(image))
                })
        })
        .collect()
}

/// The Stand-in's main window once the compositor has tiled it, as X shows it a moment after.
fn main_window(f: &Fixture) -> XWindow {
    let main = eventually("the main window in the compositor's tree", || {
        windows_of(f, "stand-in.exe")
            .into_iter()
            .find(|w| floats(&f.bench, w.id) == Some(false))
    });
    std::thread::sleep(Duration::from_millis(500));
    windows_of(f, "stand-in.exe")
        .into_iter()
        .find(|w| w.id == main.id)
        .expect("the main window")
}

/// Opens the viewer and waits for the compositor to take its window, and for the viewer to say
/// whether it loaded the library: the window as X shows it then, whether it floats, and what the
/// viewer found.
fn open_viewer(f: &Fixture) -> (XWindow, bool, String) {
    f.ask("viewer");
    let (window, floating) = eventually("the viewer's window in the compositor's tree", || {
        windows_of(f, "stand-in-viewer.exe")
            .into_iter()
            .find_map(|w| floats(&f.bench, w.id).map(|floating| (w, floating)))
    });
    let found = eventually("the viewer to report the library", || {
        let state = f.ask("state");
        let viewer = state["viewer"].as_str().unwrap_or_default().to_owned();
        (!viewer.is_empty()).then_some(viewer)
    });
    // As X shows it once the compositor placed it.
    std::thread::sleep(Duration::from_millis(500));
    let window = windows_of(f, "stand-in-viewer.exe")
        .into_iter()
        .find(|w| w.id == window.id)
        .expect("the viewer's window");
    (window, floating, found)
}

fn close_viewer(f: &Fixture) {
    f.ask("close-viewer");
    eventually("the viewer to end", || {
        windows_of(f, "stand-in-viewer.exe")
            .is_empty()
            .then_some(())
    });
}

fn exercise(kind: Kind) {
    let f = Fixture::prepared(kind);
    f.succeed(&["start"]);
    f.main_until("shown");
    let main = main_window(&f);
    // The Stand-in itself loads the library: Wine's own copy, as it has no other.
    assert_eq!(f.ask("library msvcp140_2")["library"], "loaded");

    // The viewer: Wine loads no copy of the library for it, as ya-line wrote, and its window floats
    // at its own size while the main window keeps its own.
    let (viewer, floating, found) = open_viewer(&f);
    assert_eq!(found, "msvcp140_2=missing");
    assert!(floating, "the viewer's window was tiled");
    assert_eq!((viewer.width, viewer.height), VIEWER, "{viewer:?}");
    let now = main_window(&f);
    assert_eq!(
        (now.width, now.height),
        (main.width, main.height),
        "{now:?}"
    );
    let status = f.status();
    assert_eq!(
        common::fixture::get(&status, "windows.main"),
        "1",
        "{status:?}"
    );
    assert!(f.log().contains("event=float windows=on"), "{}", f.log());
    close_viewer(&f);
    f.succeed(&["stop"]);

    // With the rules off, nothing floats the viewer: the compositor tiles it beside the main
    // window, which gives it room.
    f.succeed(&["config", "set", "compositor.rules", "false"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    let main = main_window(&f);
    let (_, floating, found) = open_viewer(&f);
    assert_eq!(found, "msvcp140_2=missing");
    assert!(!floating, "the viewer's window floated with the rules off");
    let now = eventually("the main window to make room", || {
        windows_of(&f, "stand-in.exe")
            .into_iter()
            .find(|w| w.id == main.id && w.width < main.width)
    });
    assert!(now.width < main.width, "{now:?}");
    assert!(f.log().contains("event=float windows=off"), "{}", f.log());

    // Stop ends the viewer with the application.
    f.succeed(&["stop"]);
    assert!(
        windows_of(&f, "stand-in-viewer.exe").is_empty() && f.members().is_empty(),
        "a program of the Session's outlived the stop: {:?}",
        f.members()
    );
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn the_viewer_loads_as_ya_line_wrote_and_floats_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn the_viewer_loads_as_ya_line_wrote_and_floats_in_a_sway_bench() {
    exercise(Kind::Sway);
}
