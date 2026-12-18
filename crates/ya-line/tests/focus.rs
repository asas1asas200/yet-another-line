//! Popups take no focus on a desktop's own Bench (ticket 34): GNOME Shell, Xfce and KDE Plasma,
//! whose window managers ya-line gives no rules (`docs/desktops.md`). A window of the test's own
//! has the focus, as the desktop gives it on request (`_NET_ACTIVE_WINDOW`), and keys are typed
//! into it while the Stand-in raises six Popups, three of which close on their own while the keys
//! still go: every key arrives there, the desktop still names that window active afterwards, and
//! the three Popups that stay show. On i3 and sway, `crates/ya-line/tests/compositor.rs` holds the
//! same with ya-line's Compositor rules.
//!
//! Runs in a desktop image: `scripts/check-desktop-suites DESKTOP`, as the Bench kinds of a
//! desktop's own come with a desktop installation, not with the check container. The Stand-in
//! comes installed, from the prepared Environment (`docs/checks.md`). Needs what
//! `crates/ya-line/tests/stand_in.rs` needs.

mod common;

use std::time::{Duration, Instant};

use bench::Kind;
use common::fixture::{Fixture, get};
use common::stand_in::eventually;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

/// What the test types while Popups come: one key a letter.
const TYPED: &str = "thequickbrownfoxjumpsoverthelazydog";

fn atom(conn: &RustConnection, name: &str) -> u32 {
    conn.intern_atom(false, name.as_bytes())
        .expect("an atom")
        .reply()
        .expect("an atom")
        .atom
}

/// The window the desktop names active (`_NET_ACTIVE_WINDOW`), if any.
fn active(conn: &RustConnection, root: Window) -> Option<Window> {
    let property = atom(conn, "_NET_ACTIVE_WINDOW");
    conn.get_property(false, root, property, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()
        .filter(|w| *w != x11rb::NONE)
}

/// The windows the window manager manages (`_NET_CLIENT_LIST`).
fn managed(conn: &RustConnection, root: Window) -> Vec<Window> {
    let property = atom(conn, "_NET_CLIENT_LIST");
    conn.get_property(false, root, property, AtomEnum::WINDOW, 0, 4096)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32().map(Iterator::collect))
        .unwrap_or_default()
}

fn popups_take_no_focus(kind: Kind) {
    let f = Fixture::prepared(kind);
    f.succeed(&["start"]);
    let bench = &f.bench;
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let target = conn.generate_id().expect("an id");
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        target,
        root,
        0,
        0,
        400,
        300,
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &CreateWindowAux::new()
            .background_pixel(0x00ff_ffff)
            .event_mask(EventMask::KEY_PRESS),
    )
    .expect("the target");
    conn.change_property8(
        PropMode::REPLACE,
        target,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"typing\0typing\0",
    )
    .expect("its class");
    conn.map_window(target).expect("mapped");
    conn.flush().expect("flushed");
    eventually("the window manager to manage the target", || {
        managed(&conn, root).contains(&target).then_some(())
    });
    // Asked as a pager asks, which every desktop honours.
    let deadline = Instant::now() + Duration::from_secs(10);
    while active(&conn, root) != Some(target) {
        assert!(
            Instant::now() < deadline,
            "the desktop did not make the target active"
        );
        let _ = bench
            .command("xdotool")
            .args(["windowactivate", &target.to_string()])
            .output();
        std::thread::sleep(Duration::from_millis(300));
    }
    std::thread::sleep(Duration::from_millis(300));
    let mut typer = bench.command("xdotool");
    typer.args(["type", "--delay", "80", TYPED]);
    let typing = std::thread::spawn(move || typer.output().expect("xdotool runs"));
    for n in 0..6 {
        // Every other Popup closes on its own a second after it came.
        let seconds = if n % 2 == 0 { 1 } else { 0 };
        f.ask(&format!("popup {seconds} Popup {n}"));
        std::thread::sleep(Duration::from_millis(250));
    }
    let typed = typing.join().expect("the typing thread");
    assert!(typed.status.success(), "{typed:?}");
    std::thread::sleep(Duration::from_millis(500));
    let mut presses = 0;
    while let Some(event) = conn.poll_for_event().expect("events") {
        if let Event::KeyPress(ev) = event
            && ev.event == target
        {
            presses += 1;
        }
    }
    assert_eq!(presses, TYPED.len(), "keys lost while Popups came and went");
    assert_eq!(
        active(&conn, root),
        Some(target),
        "the desktop made another window active"
    );
    // The Popups that stay show, and ya-line counts them.
    let status = f.status_until("windows.popup", "3");
    assert_eq!(get(&status, "windows.popup"), "3", "{}", status.to_line());
    f.shot(&format!("{}-popups-no-focus", kind.name()));
    f.ask("close-popups");
    drop(conn);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// In Ubuntu's GNOME session. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn popups_take_no_focus_in_a_gnome_bench() {
    popups_take_no_focus(Kind::Gnome);
}

/// In Xfce. Runs in a desktop image: `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn popups_take_no_focus_in_an_xfce_bench() {
    popups_take_no_focus(Kind::Xfce);
}

/// In KDE Plasma. Runs in a desktop image: `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn popups_take_no_focus_in_a_kde_bench() {
    popups_take_no_focus(Kind::Kde);
}
