//! Compositor rules, with the Stand-in on the Managed runtime in both Bench kinds, i3
//! on X11 and sway, one Bench each. The Bench's compositor assigns every window of the Stand-in's
//! to workspace 9, which is not shown, so that the first window of a Session opens where it is not
//! shown, and ignores the windows' own requests to be activated, so that whatever it focuses or
//! marks urgent, ya-line or the test asked for. Its panel has no XEmbed tray, so that the Tray
//! bridge presents the application's item:
//!
//! - A window of another Prefix's Stand-in waits on workspace 8 all through the Session's start.
//!   The Supervisor names the compositor in the session log and brings the Session's first main
//!   window, and only it, into view; the compositor tiles it by its own defaults.
//! - Popups, as the profile tells them, are in no part of the compositor's tree. Keys typed into
//!   another X window while they come, and while half of them close on their own, all arrive there,
//!   on the Stand-in's workspace and away from it, and the focus stays where it was. On sway, keys
//!   typed into a native Wayland window on the Stand-in's workspace while Popups come and go
//!   arrive there too, but for a few at most: sway would give the Popups and the Shadow windows the
//!   keyboard. (Shadow windows, which ya-line hides by default, are left to show, so that the rules
//!   keep them from it.)
//! - A main window hidden and shown again by `ya-line show`, while another main window of the
//!   Session's waits on workspace 5, opens on workspace 9 again, and it, not the other, is brought
//!   into view, also when the application takes a while to answer. Activating the application's
//!   item at the panel while its window is on a workspace not shown brings the window into view,
//!   and does not hide it; while its window is in the scratchpad, it hides the application.
//! - A user who moves to another workspace while the Session starts stays there: the first window
//!   is marked urgent instead.
//! - With `compositor.rules` off, the first window stays where the compositor opened it, and a
//!   start and a show request end all the same, though i3 does not map that window. On sway, a
//!   Popup shown while the rules were off, which maps again after they are on, takes no key.
//! - The compositor did all ya-line asked of it: no record of the Session's says otherwise.
//! - The compositor's configuration and marks are the same after the Sessions as before, also
//!   after a Supervisor was killed and another adopted and ended its Session, and nothing in the
//!   configuration directory changed. That ya-line sends a compositor nothing but commands for one
//!   window is for the compositor module's own tests to show.
//!
//! And in a Bench of each kind of its own, the Stand-in's main window without a frame,
//! as LINE's is (`frameless`), alone on its workspace. i3 tiles it over its whole output without a
//! frame, and sway, with a title bar, tells it that it is maximized, which has Wine maximize it
//! over the whole monitor: either way Wine puts it in full screen.
//!
//! - With the rules on, the compositor holds the main window not full screen, with a frame: on i3
//!   ya-line's of a pixel, on sway its own title bar (ya-line's once sway takes the window shown
//!   again without one), and ya-line's once sway is configured without borders, as many are. The
//!   window does not cover its output, and holds no Resize zones, as the frame resizes it,
//!   while a call's window, which floats without a frame, holds its seven, the top off. A
//!   second window of the Session's then shows beside it: viewable, and tiled by the compositor on
//!   the same workspace, apart from the main window. Alone again, the main window stays out of full
//!   screen; so it does after a dialog that has Wine set its motif hints anew, from which i3 takes
//!   the window's frame anew, and when hidden and shown again. The compositor holds none of the
//!   Session's other windows, its Shadow windows among them, and a call's window, which the profile
//!   does not call a main window, gets no frame of ya-line's.
//! - While the Supervisor is halted, as on a machine too busy to let it run, the compositor tiles a
//!   call's window, and Wine puts the main window in full screen as it shows again and, on i3, as a
//!   dialog closes. Once it runs on, the Supervisor has the call's window float at its own size,
//!   but not again after its user tiled it, and takes the main window out of full screen.
//! - With the rules off, Wine has the main window full screen, and the second window opens on the
//!   same workspace, tiled under it: i3 does not map it, and sway tells it is not visible. Switched
//!   on, and taken over by a Supervisor started again, the main window is framed and left in full
//!   screen.
//!
//! In another Bench of each kind, with the rules on and the same main window:
//!
//! - A full screen of the application's own, as a video player's, is left alone, on i3 also its
//!   next one soon after, and also when the Supervisor is halted as the application asks for it.
//!   Once the application ends it, the window is framed at its tile's size, and Wine does not have
//!   it full screen again. On sway Wine may end the application's full screen by itself, whatever
//!   ya-line does (`docs/known-issues.md`): there it is asked for until it lasts.
//! - A call's window that opens alone on its workspace while the Supervisor is halted is tiled over
//!   the whole output, and Wine has it full screen. Once the Supervisor runs on, it floats at its
//!   own size, out of full screen.
//! - On i3, a frame of the user's own stays; when i3 took it away for a dialog while the Supervisor
//!   was halted, the window gets ya-line's, and leaves the full screen Wine asked for meanwhile.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive, as the tray tests do.

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use bench::x11::XWindow;
use bench::{Bench, Fake, Kind, Options};
use common::fixture::Fixture;
use common::stand_in::{StandIn, eventually, finish, managed_runtime};
use common::terminal::{Terminal, type_line};
use serde_json::Value;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, WindowClass as XClass,
};
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};
use ya_line::profile::{WindowClass, WindowFacts};

/// Every window of the Stand-in's, of any Prefix, opens on workspace 9.
const ASSIGN: &str = r#"assign [class="stand-in"] workspace 9"#;
/// The compositor ignores a window's own requests to be activated, which it would otherwise answer
/// by marking the window urgent or focusing it.
const NO_ACTIVATION: &str = "focus_on_window_activation none";
/// How long nothing is given to happen before it counts as not happening.
const QUIET: Duration = Duration::from_secs(3);
/// What the test types while Popups come: one key a letter.
const TYPED: &str = "thequickbrownfoxjumpsoverthelazydog";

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

/// The workspace that has the focus.
fn focused_workspace(bench: &Bench) -> String {
    msg(bench, &["-t", "get_workspaces"])
        .as_array()
        .expect("workspaces")
        .iter()
        .find(|w| w["focused"] == true)
        .and_then(|w| w["name"].as_str())
        .unwrap_or_default()
        .to_owned()
}

/// Moves to workspace `name`, as a user does, and checks that the compositor did and that the
/// focus stays there.
fn show_workspace(f: &Fixture, name: &str) {
    let done = msg(&f.bench, &[&format!("workspace {name}")]);
    assert_eq!(done[0]["success"], true, "{done}");
    stays_on(f, name);
}

/// Checks for a second that the focus stays on workspace `name`: nothing takes the user away.
fn stays_on(f: &Fixture, name: &str) {
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        assert_eq!(
            focused_workspace(&f.bench),
            name,
            "the focus left workspace {name}: {}\nthe session log:\n{}",
            msg(&f.bench, &["-t", "get_workspaces"]),
            f.log()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Waits until `check` holds, at most 30 seconds; fails with what `tell` says otherwise.
fn until(what: &str, mut check: impl FnMut() -> bool, tell: impl Fn() -> String) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !check() {
        assert!(
            Instant::now() < deadline,
            "{what} did not happen within 30s: {}",
            tell()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What the test knows of the main window `main`, for a failure's message.
fn about(f: &Fixture, main: u32) -> String {
    let window = f
        .bench
        .x11_windows()
        .unwrap_or_default()
        .into_iter()
        .find(|w| w.id == main);
    format!(
        "the Stand-in says {}; the window is {window:?}, at {:?} in the tree; workspaces {}\nthe session log:\n{}",
        f.ask("state"),
        place_of(&f.bench, main),
        msg(&f.bench, &["-t", "get_workspaces"]),
        f.log()
    )
}

/// Where the Stand-in opens its call window.
const CALL_AT: (i32, i32) = (700, 500);
/// The size it gives it.
const CALL_SIZE: (u32, u32) = (304, 66);

/// Opens the Stand-in's call window and waits for the compositor to take it: the window, as X
/// shows it then, and its place in the tree.
fn open_call(f: &Fixture) -> (XWindow, (String, bool)) {
    let before: Vec<u32> = session_windows(f).into_iter().map(|w| w.id).collect();
    f.ask(&format!("call {} {}", CALL_AT.0, CALL_AT.1));
    // The Session's new managed window that the compositor takes: Wine's helper windows, which
    // it makes at times, never map.
    let (call, place) = eventually("the call window in the compositor's tree", || {
        session_windows(f).into_iter().find_map(|w| {
            if w.override_redirect || before.contains(&w.id) {
                return None;
            }
            place_of(&f.bench, w.id).map(|place| (w, place))
        })
    });
    // As X shows it once the compositor placed it.
    std::thread::sleep(Duration::from_millis(500));
    let call = session_windows(f)
        .into_iter()
        .find(|w| w.id == call.id)
        .expect("the call window");
    (call, place)
}

/// Opens the Stand-in's call window with the Compositor rules on, and waits until it floats at the
/// size the Stand-in gives it: as the compositor takes it, or a moment later on a machine so busy
/// that the compositor tiled it before the Popup watch came to it. The window, as X shows it then,
/// and the workspace it is on.
fn open_floating_call(f: &Fixture) -> (XWindow, String) {
    let (call, _) = open_call(f);
    until(
        "the call window to float at its own size",
        || {
            let window = x_window(f, call.id);
            place_of(&f.bench, call.id).is_some_and(|(_, floats)| floats)
                && (window.width, window.height) == CALL_SIZE
        },
        || about(f, call.id),
    );
    let (workspace, _) = place_of(&f.bench, call.id).expect("the call window's place");
    (x_window(f, call.id), workspace)
}

/// The Supervisor, stopped until this goes: as on a machine too busy to let it run.
struct Halted(rustix::process::Pid);

impl Halted {
    fn supervisor(f: &Fixture) -> Self {
        let pid = i32::try_from(f.supervisor_pid())
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .expect("the Supervisor's pid");
        rustix::process::kill_process(pid, rustix::process::Signal::STOP).expect("stopped");
        Self(pid)
    }
}

impl Drop for Halted {
    fn drop(&mut self) {
        let _ = rustix::process::kill_process(self.0, rustix::process::Signal::CONT);
    }
}

/// The names of the workspaces the compositor shows now.
fn shown(bench: &Bench) -> Vec<String> {
    msg(bench, &["-t", "get_workspaces"])
        .as_array()
        .expect("workspaces")
        .iter()
        .filter(|w| w["visible"] == true)
        .filter_map(|w| w["name"].as_str().map(str::to_owned))
        .collect()
}

/// The children of a node of the compositor's tree, tiled and floating.
fn children(node: &Value) -> impl Iterator<Item = &Value> {
    ["nodes", "floating_nodes"]
        .into_iter()
        .filter_map(|key| node[key].as_array())
        .flatten()
}

/// The workspace that holds the X window `window`, and whether it floats there.
fn place_of(bench: &Bench, window: u32) -> Option<(String, bool)> {
    fn find(
        node: &Value,
        window: u32,
        workspace: Option<&str>,
        floats: bool,
    ) -> Option<(String, bool)> {
        let workspace = if node["type"] == "workspace" {
            node["name"].as_str()
        } else {
            workspace
        };
        if node["window"].as_u64() == Some(u64::from(window)) {
            return workspace.map(|w| (w.to_owned(), floats));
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
            .find_map(|(child, floating)| find(child, window, workspace, floating))
    }
    find(&msg(bench, &["-t", "get_tree"]), window, None, false)
}

/// The node of the X window `window` in the compositor's tree.
fn node_of(bench: &Bench, window: u32) -> Option<Value> {
    fn find(node: &Value, window: u32) -> Option<Value> {
        if node["window"].as_u64() == Some(u64::from(window)) {
            return Some(node.clone());
        }
        children(node).find_map(|child| find(child, window))
    }
    find(&msg(bench, &["-t", "get_tree"]), window)
}

/// Checks that the compositor did all ya-line asked of it in this Session.
fn no_failure(f: &Fixture) {
    let log = f.log();
    let failed: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("event=compositor") && line.contains("failed="))
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// The X window that has the focus in the compositor's tree.
fn focused_window(bench: &Bench) -> Option<u32> {
    fn find(node: &Value) -> Option<u32> {
        if node["focused"] == true {
            return node["window"].as_u64().and_then(|w| u32::try_from(w).ok());
        }
        children(node).find_map(find)
    }
    find(&msg(bench, &["-t", "get_tree"]))
}

/// The Stand-in's managed windows that belong to no other, mapped or not, of the processes
/// `pick` picks.
fn main_windows(bench: &Bench, pick: impl Fn(u32) -> bool) -> Vec<u32> {
    bench
        .x11_windows()
        .unwrap_or_default()
        .into_iter()
        .filter(|w| {
            !w.override_redirect
                && w.transient_for.is_none()
                && w.pid.is_some_and(&pick)
                && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
        })
        .map(|w| w.id)
        .collect()
}

/// The X window of the Session's main window.
fn main_window(f: &Fixture) -> u32 {
    eventually("the Session's main window", || {
        let members = f.members();
        main_windows(&f.bench, |pid| members.contains(&pid))
            .first()
            .copied()
    })
}

/// The Session's windows: those of the application's processes, mapped or not.
fn session_windows(f: &Fixture) -> Vec<XWindow> {
    let members = f.members();
    f.bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            w.pid.is_some_and(|pid| {
                members.contains(&pid)
                    && ya_line::procs::image(pid)
                        .is_some_and(|image| f.profile.is_application_image(&image))
            })
        })
        .collect()
}

/// The class the profile gives `window`.
fn class_of(f: &Fixture, window: &XWindow) -> WindowClass {
    f.profile.classify(&WindowFacts {
        override_redirect: window.override_redirect,
        transient: window.transient_for.is_some(),
        width: window.width,
        height: window.height,
        image: None,
    })
}

/// Every file below `dir` with its contents.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut walk = vec![dir.to_owned()];
    while let Some(at) = walk.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk.push(path);
            } else {
                found.insert(
                    path.display().to_string(),
                    std::fs::read(&path).unwrap_or_default(),
                );
            }
        }
    }
    found
}

/// What the compositor holds that a rule could leave: its configuration and its marks.
fn rules(bench: &Bench) -> (Value, Value) {
    (
        msg(bench, &["-t", "get_config"]),
        msg(bench, &["-t", "get_marks"]),
    )
}

/// Types [`TYPED`] into a window of the test's own, on the workspace that has the focus, while
/// the Stand-in raises six Popups, three of which close on their own while the keys still go.
/// Checks that every key arrived there and that the focus stayed on that window; and, while the
/// three other Popups show and ya-line counts them, that no window of the Session's but its main
/// window `main` is in the compositor's tree. Closes the Popups, and gives the connection that
/// holds the window, which still has the focus: the window goes with the connection.
fn type_while_popups_come(f: &Fixture, main: u32) -> x11rb::rust_connection::RustConnection {
    let bench = &f.bench;
    let here = focused_workspace(bench);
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
        XClass::INPUT_OUTPUT,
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
    eventually("the compositor to take the target", || {
        place_of(bench, target).map(|_| ())
    });
    let focused = msg(bench, &[&format!("[id={target}] focus")]);
    assert_eq!(focused[0]["success"], true, "{focused}");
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
    assert_eq!(focused_workspace(bench), here);
    assert_eq!(
        focused_window(bench),
        Some(target),
        "the focus left the window the keys went to"
    );
    // The Popups that stay are the ones ya-line counts, and the compositor holds none of them.
    f.status_until("windows.popup", "3");
    let windows = session_windows(f);
    let popups = windows
        .iter()
        .filter(|w| w.viewable && class_of(f, w) == WindowClass::Popup)
        .count();
    assert_eq!(popups, 3, "{windows:?}");
    for window in &windows {
        let place = place_of(bench, window.id);
        assert_eq!(place.is_some(), window.id == main, "{window:?}: {place:?}");
    }
    f.ask("close-popups");
    conn
}

/// On sway: types [`TYPED`] into a native Wayland terminal of the test's own, which it opens on the
/// workspace that has the focus, once `before` has happened and while `meanwhile` does; gives the
/// line the terminal read, which a terminal that lost its Return never ends.
fn type_natively(
    f: &Fixture,
    before: impl FnOnce(&Fixture),
    meanwhile: impl FnOnce(&Fixture),
) -> String {
    let terminal = Terminal::open(&f.bench);
    // The Stand-in's window, which the terminal made smaller, has its Shadow windows follow it.
    std::thread::sleep(Duration::from_secs(1));
    before(f);
    let typing = type_line(&f.bench, TYPED, 80);
    meanwhile(f);
    typing.join().expect("the typing");
    terminal.line()
}

/// Checks that what was typed into the native window came through but for a key or a few: a window
/// that sway shows before ya-line could mark it has the keyboard for the moment until ya-line maps
/// it again (docs/session.md), which a busy machine makes longer. Without that a Popup holds the
/// keyboard until it closes, a dozen keys and more.
fn came_through(line: &str, otherwise: &str) {
    const A_FEW: usize = 3;
    let mut typed = TYPED.chars();
    let in_order = line.chars().all(|key| typed.any(|t| t == key));
    let lost = TYPED.len().saturating_sub(line.len());
    assert!(in_order && lost <= A_FEW, "{otherwise}: {line:?}");
    if lost > 0 {
        eprintln!("{lost} of the keys were lost: {line:?}");
    }
}

fn exercise(kind: Kind) {
    let f = Fixture::prepared_with_options(
        &Options::new(kind)
            .compositor(&[ASSIGN, NO_ACTIVATION])
            .without(Fake::XEmbed),
    );
    let bench = &f.bench;
    // Shadow windows show, so that what keeps them from sway's focus is the rules: ya-line hides
    // them otherwise.
    f.succeed(&["config", "set", "shadows.hide", "false"]);
    let config_home = bench.home().join(".config");
    let config_before = files(&config_home);
    let rules_before = rules(bench);
    let name = match kind {
        Kind::X11 => "i3",
        Kind::Sway => "sway",
        Kind::Gnome | Kind::Xfce | Kind::Kde => {
            unreachable!("ya-line gives GNOME Shell, Xfce and KDE Plasma no Compositor rules")
        }
    };
    // What ya-line asked of the compositor in the Session's log, which a new Session begins anew.
    let asked = || {
        let log = f.log();
        (
            log.matches("event=compositor action=bring").count(),
            log.matches("event=compositor action=urgent").count(),
        )
    };
    // It says so once the compositor has done it, which a test can see first.
    let has_brought = |times| {
        until(
            &format!(
                "the log to say that ya-line had the compositor bring a window, {times} in all"
            ),
            || asked() == (times, 0),
            || f.log(),
        );
    };

    // Another Prefix's Stand-in opens on workspace 9 too; the test moves its window to workspace
    // 8, where it waits, not shown, all through the Session's start.
    let mut other = StandIn::prepared(
        bench,
        managed_runtime(bench),
        bench.dir().join("other-prefix"),
    );
    other.start();
    let theirs = eventually("the other Stand-in's window in the tree", || {
        main_windows(bench, |_| true)
            .into_iter()
            .find(|w| place_of(bench, *w).is_some())
    });
    let moved = msg(
        bench,
        &[&format!("[id={theirs}] move container to workspace 8")],
    );
    assert_eq!(moved[0]["success"], true, "{moved}");
    assert_eq!(focused_workspace(bench), "1");

    // The Session's first window opens on workspace 9, which is not shown, while the user stays
    // on workspace 1: the Supervisor brings it, and only it, into view, and the compositor tiles
    // it by its own defaults.
    f.succeed(&["start"]);
    let main = main_window(&f);
    eventually("the Session's main window to have the focus", || {
        (focused_window(bench) == Some(main)).then_some(())
    });
    assert_eq!(focused_workspace(bench), "9");
    assert_eq!(place_of(bench, main), Some(("9".to_owned(), false)));
    assert_eq!(place_of(bench, theirs), Some(("8".to_owned(), false)));
    assert!(!shown(bench).contains(&"8".to_owned()));
    has_brought(1);
    let log = f.log();
    assert!(
        log.contains(&format!("event=compositor kind={name} rules=on")),
        "{log}"
    );
    assert!(log.contains("event=float windows=on"), "{log}");
    no_failure(&f);
    other.ask("exit");

    // A call window, managed and owned by nothing as the main window is but thin, as a call
    // plug-in's Popup for a call coming in: the Stand-in's profile floats it, and the compositor
    // floats it at the size and place the Stand-in gives it, rather than tile it beside the main
    // window, which keeps its place.
    // i3 puts its frame at that place, the window inside its border and title; sway centres a
    // floating window of X's on its output.
    let (call, workspace) = open_floating_call(&f);
    assert_eq!(workspace, "9", "{}", about(&f, call.id));
    assert!(call.viewable, "{}", about(&f, call.id));
    if kind == Kind::X11 {
        let (dx, dy) = (call.x - CALL_AT.0, call.y - CALL_AT.1);
        assert!(
            (0..=8).contains(&dx) && (0..=32).contains(&dy),
            "{}",
            about(&f, call.id)
        );
    }
    assert_eq!(place_of(bench, main), Some(("9".to_owned(), false)));
    f.ask("close-call");

    // Popups take no place in the tree and no key, on the Stand-in's workspace and away from it.
    // The user moves away while the window they typed into has the focus, and it closes after:
    // on i3, a user who moves to another workspace just as the focus falls to a window of the
    // Stand-in's is taken back to it, as i3 follows the focus request Wine makes then, with no
    // request of ya-line's (docs/session.md).
    let typed_here = type_while_popups_come(&f, main);
    show_workspace(&f, "1");
    drop(typed_here);
    drop(type_while_popups_come(&f, main));
    if kind == Kind::Sway {
        show_workspace(&f, "9");
        // While the Stand-in raises six Popups, three of which close on their own as the keys go.
        let line = type_natively(
            &f,
            |_| {},
            |f| {
                for n in 0..6 {
                    let seconds = if n % 2 == 0 { 1 } else { 0 };
                    f.ask(&format!("popup {seconds} Popup {n}"));
                    std::thread::sleep(Duration::from_millis(250));
                }
            },
        );
        f.ask("close-popups");
        came_through(
            &line,
            "keys typed into a native Wayland window went elsewhere",
        );
    }

    // Hidden where it shows, while another main window of the Session's waits on workspace 5,
    // then shown again by `ya-line show` from workspace 1, the Stand-in started again taking four
    // seconds to tell the running one, as a program slow to start may: the main window opens on
    // workspace 9 again, and it, not the other, is brought into view. (A window Wine hides while i3
    // shows another workspace stays in i3's tree.)
    f.ask("second");
    let second = eventually("the second window in the tree", || {
        let members = f.members();
        main_windows(bench, |pid| members.contains(&pid))
            .into_iter()
            .find(|w| *w != main && place_of(bench, *w).is_some())
    });
    let moved = msg(
        bench,
        &[&format!("[id={second}] move container to workspace 5")],
    );
    assert_eq!(moved[0]["success"], true, "{moved}");
    show_workspace(&f, "9");
    f.ask("hide");
    until(
        "the hidden main window to leave the tree",
        || place_of(bench, main).is_none(),
        || about(&f, main),
    );
    show_workspace(&f, "1");
    f.ask("second-start-delay 4");
    f.succeed(&["show"]);
    f.ask("second-start-delay 0");
    let main = eventually("the main window again", || {
        let members = f.members();
        main_windows(bench, |pid| members.contains(&pid))
            .into_iter()
            .find(|w| *w != second)
    });
    until(
        "the main window to have the focus again",
        || focused_window(bench) == Some(main),
        || about(&f, main),
    );
    assert_eq!(focused_workspace(bench), "9");
    assert_eq!(place_of(bench, second), Some(("5".to_owned(), false)));
    assert!(!shown(bench).contains(&"5".to_owned()));
    has_brought(2);
    f.ask("close-second");
    eventually("the second window to go", || {
        place_of(bench, second).is_none().then_some(())
    });

    // Activated at the panel while its window is on a workspace not shown: the window is brought
    // into view, not hidden.
    show_workspace(&f, "1");
    let item = eventually("the application's item at the panel", || {
        common::tray::items(bench).into_iter().next()
    });
    bench.activate_sni(&item, 0, 0).expect("activated");
    until(
        "the main window to have the focus from the panel",
        || focused_window(bench) == Some(main),
        || about(&f, main),
    );
    assert_eq!(f.main(), "shown");
    has_brought(3);
    // Put away in the scratchpad by its user: activating the item hides the application, as it
    // does a window that shows, and asks nothing of the compositor.
    let stashed = msg(bench, &[&format!("[id={main}] move scratchpad")]);
    assert_eq!(stashed[0]["success"], true, "{stashed}");
    bench.activate_sni(&item, 0, 0).expect("activated");
    until(
        "the application to hide from the panel",
        || f.main() == "hidden",
        || about(&f, main),
    );
    assert_eq!(asked(), (3, 0), "{}", f.log());
    no_failure(&f);
    f.succeed(&["stop"]);
    eventually("the Session's processes to end", || {
        f.members().is_empty().then_some(())
    });

    // A user who moves to workspace 3 while the Session starts stays there: its first window is
    // marked urgent instead.
    show_workspace(&f, "1");
    let mut start = bench.command(common::ya_line_binary());
    start.args(["start"]).env("YA_LINE_ROOT", &f.root);
    let starting = std::thread::spawn(move || finish(start, Duration::from_secs(120)));
    let deadline = Instant::now() + Duration::from_secs(30);
    while f.members().is_empty() {
        if starting.is_finished() || Instant::now() > deadline {
            let ended = starting
                .is_finished()
                .then(|| starting.join().expect("the start").stdout);
            panic!(
                "the start launched nothing; it said {ended:?}\nthe session log:\n{}",
                f.log()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    let members = f.members();
    assert!(
        main_windows(bench, |pid| members.contains(&pid)).is_empty(),
        "the first window opened before the test moved away, so the test cannot tell"
    );
    show_workspace(&f, "3");
    let started = starting.join().expect("the start");
    assert!(started.status.success(), "{}", started.stdout);
    let main = main_window(&f);
    until(
        "the first window to be marked urgent",
        || asked() == (0, 1),
        || about(&f, main),
    );
    stays_on(&f, "3");
    assert!(!shown(bench).contains(&"9".to_owned()));
    let node = node_of(bench, main).expect("the main window in the tree");
    assert_eq!(node["urgent"], true, "{node}");
    no_failure(&f);
    f.succeed(&["stop"]);

    // Killed, then adopted and ended by another Supervisor: nothing stays behind.
    show_workspace(&f, "1");
    f.succeed(&["start"]);
    main_window(&f);
    let supervisor: u32 = f
        .log()
        .lines()
        .rev()
        .find_map(|line| line.split(" pid=").nth(1)?.split(' ').next()?.parse().ok())
        .expect("the Supervisor's pid");
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(i32::try_from(supervisor).expect("a pid")).expect("a pid"),
        rustix::process::Signal::KILL,
    )
    .expect("killed");
    f.succeed(&["start"]);
    assert!(f.log().contains("adopted=yes"), "{}", f.log());
    f.succeed(&["stop"]);

    // Switched off: the first window stays where the compositor opened it, and a start and a show
    // request end all the same, though i3 does not map that window.
    show_workspace(&f, "1");
    f.succeed(&["config", "set", "compositor.rules", "false"]);
    f.succeed(&["start"]);
    let main = main_window(&f);
    eventually("the compositor to take the main window", || {
        place_of(bench, main).map(|_| ())
    });
    std::thread::sleep(QUIET);
    stays_on(&f, "1");
    assert!(!shown(bench).contains(&"9".to_owned()));
    show_workspace(&f, "9");
    f.ask("hide");
    until(
        "the hidden main window to leave the tree, rules off",
        || place_of(bench, main).is_none(),
        || about(&f, main),
    );
    show_workspace(&f, "1");
    f.succeed(&["show"]);
    let main = main_window(&f);
    // i3 may float it now: once i3 tiled the window, Wine set its size hints to that size, the
    // least and the most alike, and i3 floats a window of a fixed size when it takes it again.
    until(
        "the compositor to take the main window again",
        || place_of(bench, main).is_some_and(|(workspace, _)| workspace == "9"),
        || about(&f, main),
    );
    stays_on(&f, "1");
    let log = f.log();
    assert!(
        log.contains(&format!("event=compositor kind={name} rules=off")),
        "{log}"
    );
    assert!(log.contains("event=float windows=off"), "{log}");
    assert_eq!(asked(), (0, 0), "{log}");
    no_failure(&f);
    // With the rules off, nothing floats the call window: the compositor tiles it.
    show_workspace(&f, "9");
    let (call, place) = open_call(&f);
    assert_eq!(place, ("9".to_owned(), false), "{}", about(&f, call.id));
    f.ask("close-call");
    // As the call window goes, Wine gives the focus to the main window, and i3 follows that
    // request even from another workspace (docs/session.md): given time to settle here first, it
    // cannot take the test back to workspace 9.
    std::thread::sleep(QUIET);
    show_workspace(&f, "1");
    if kind == Kind::Sway {
        // A Popup the application showed while the rules were off has no type sway leaves
        // alone. Switched on, and taken over by a Supervisor that starts again, it has one before
        // it maps again, and takes no key as it does.
        f.ask("popup 0 before the rules");
        f.succeed(&["config", "set", "compositor.rules", "true"]);
        f.succeed(&["restart-supervisor"]);
        let shown_again = |f: &Fixture| {
            assert_eq!(f.ask("popup-move")["popups"], 1);
            std::thread::sleep(Duration::from_millis(500));
        };
        came_through(
            &type_natively(&f, shown_again, |_| {}),
            "keys typed into a native Wayland window went to a Popup shown again",
        );
        f.ask("close-popups");
    }
    f.succeed(&["stop"]);

    // The compositor holds no rule of ya-line's, and no configuration file changed.
    assert_eq!(rules(bench), rules_before);
    assert_eq!(files(&config_home), config_before);
    f.bench.stop().expect("the Bench stops");
}

/// The compositor's rectangle of `node`: x, y, width and height.
fn rect(node: &Value) -> (i64, i64, i64, i64) {
    let field = |name: &str| node["rect"][name].as_i64().unwrap_or_default();
    (field("x"), field("y"), field("width"), field("height"))
}

/// Whether two rectangles share any area.
fn overlap(a: (i64, i64, i64, i64), b: (i64, i64, i64, i64)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// The size of the compositor's only output.
fn output_size(bench: &Bench) -> (u32, u32) {
    let outputs = msg(bench, &["-t", "get_outputs"]);
    let output = outputs
        .as_array()
        .expect("outputs")
        .iter()
        .find(|o| o["active"] == true)
        .expect("an active output");
    let (_, _, width, height) = rect(output);
    (
        u32::try_from(width).expect("a width"),
        u32::try_from(height).expect("a height"),
    )
}

/// Whether the compositor holds the X window `window` full screen.
fn full_screen(bench: &Bench, window: u32) -> bool {
    node_of(bench, window).is_some_and(|node| node["fullscreen_mode"] != 0)
}

/// The border the compositor draws around the X window `window`, and its width.
fn border_of(bench: &Bench, window: u32) -> (String, i64) {
    let node = node_of(bench, window).expect("the window in the tree");
    (
        node["border"].as_str().unwrap_or_default().to_owned(),
        node["current_border_width"].as_i64().unwrap_or_default(),
    )
}

/// The X window `window`, as X shows it now.
fn x_window(f: &Fixture, window: u32) -> XWindow {
    f.bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .find(|w| w.id == window)
        .expect("the window")
}

/// Waits for the compositor to hold the Session's main window, and for what comes of it to settle;
/// gives the window.
fn held_main_window(f: &Fixture) -> u32 {
    let main = main_window(f);
    eventually("the compositor to hold the main window", || {
        node_of(&f.bench, main).map(|_| ())
    });
    std::thread::sleep(QUIET);
    main
}

/// The frame a test expects the compositor to hold a window with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    /// ya-line's, of a pixel.
    Yals,
    /// ya-line's, or the compositor's own title bar.
    Either,
}

/// Checks that the compositor holds the main window `main` not full screen and with the frame
/// `expect`, and that the window does not cover the output `size`.
fn framed(f: &Fixture, main: u32, size: (u32, u32), expect: Expect, when: &str) {
    assert!(!full_screen(&f.bench, main), "{when}: {}", about(f, main));
    let (border, width) = border_of(&f.bench, main);
    let ya_lines = (border.as_str(), width) == ("pixel", 1);
    let own = border == "normal";
    let as_expected = match expect {
        Expect::Yals => ya_lines,
        Expect::Either => ya_lines || own,
    };
    assert!(
        as_expected,
        "{when}: {border} {width}, not {expect:?}: {}",
        about(f, main)
    );
    let window = x_window(f, main);
    assert!(window.viewable, "{when}: {}", about(f, main));
    assert!(
        window.width < size.0 && window.height < size.1,
        "{when}: {window:?} on an output of {size:?}"
    );
}

/// Opens the Stand-in's second window beside the main window `main`, which holds the frame
/// `expect`, and checks that it shows: viewable, and tiled by the compositor on the main window's
/// workspace, apart from it. Closes it again.
fn second_shows(f: &Fixture, main: u32, size: (u32, u32), expect: Expect) {
    let bench = &f.bench;
    let workspace = place_of(bench, main).expect("the main window's place").0;
    let (second, node) = open_second(f, main);
    assert!(x_window(f, second).viewable, "{}", about(f, second));
    if f.bench.kind() == Kind::Sway {
        assert_eq!(node["visible"], true, "{node}");
    }
    assert_eq!(place_of(bench, second), Some((workspace, false)));
    let main_node = node_of(bench, main).expect("the main window");
    assert!(
        !overlap(rect(&node), rect(&main_node)),
        "the second window {node} and the main window {main_node}"
    );
    framed(f, main, size, expect, "beside the second window");
    close_second(f, second);
}

/// Hides the main window `main` and shows it again with `ya-line show`; gives it once the
/// compositor holds it again.
fn hide_and_show(f: &Fixture, main: u32) -> u32 {
    f.ask("hide");
    until(
        "the hidden main window to leave the tree",
        || place_of(&f.bench, main).is_none(),
        || about(f, main),
    );
    f.succeed(&["show"]);
    held_main_window(f)
}

/// As [`hide_and_show`], with the Supervisor halted from before the Stand-in hides its main window
/// until Wine has it full screen, and `meanwhile` done with it: the window that shows again then,
/// out of full screen.
fn hide_and_show_late(f: &Fixture, main: u32, meanwhile: impl FnOnce(u32)) -> u32 {
    let halted = Halted::supervisor(f);
    f.ask("hide");
    until(
        "the hidden main window to leave the tree",
        || place_of(&f.bench, main).is_none(),
        || about(f, main),
    );
    f.ask("show");
    let main = held_main_window(f);
    full_screen_meanwhile(f, main, "shown again");
    meanwhile(main);
    drop(halted);
    back_from_full_screen(f, main, "shown again");
    main
}

/// Opens a dialog over the main window `main` and closes it with the Supervisor halted, until Wine
/// has the window full screen, as i3 took its frame away; then waits for the watch to take that
/// back.
fn dialog_late(f: &Fixture, main: u32) {
    let halted = Halted::supervisor(f);
    f.ask("file-dialog");
    f.ask("file-dialog-cancel");
    full_screen_meanwhile(f, main, "after a dialog");
    drop(halted);
    back_from_full_screen(f, main, "after a dialog");
}

/// Waits until Wine has the main window `main` full screen, while the Supervisor is halted.
fn full_screen_meanwhile(f: &Fixture, main: u32, when: &str) {
    until(
        &format!("Wine to have the main window full screen {when}"),
        || full_screen(&f.bench, main),
        || about(f, main),
    );
}

/// Waits until the Popup watch, late, has taken the main window `main` out of full screen, and for
/// what comes of it to settle.
fn back_from_full_screen(f: &Fixture, main: u32, when: &str) {
    until(
        &format!("the watch to take the full screen back {when}"),
        || !full_screen(&f.bench, main),
        || about(f, main),
    );
    std::thread::sleep(Duration::from_secs(1));
}

/// Checks that the call window `call` floats with no frame of ya-line's, and is resized from its
/// Resize zones instead: seven, as the settings are at first, the top off.
fn call_unframed(f: &Fixture, call: u32) {
    assert_ne!(
        border_of(&f.bench, call),
        ("pixel".to_owned(), 1),
        "{}",
        about(f, call)
    );
    eventually("the call window's Resize zones", || {
        (input_only_children(&f.bench, call) == 7).then_some(())
    });
}

/// Closes the Stand-in's call window and waits for the compositor to let go of it.
fn close_call(f: &Fixture, call: u32) {
    f.ask("close-call");
    until(
        "the call window to leave the tree",
        || place_of(&f.bench, call).is_none(),
        || about(f, call),
    );
}

/// Opens the Stand-in's second window and waits for the compositor to hold it, and for what comes
/// of it to settle; gives the window and its node.
fn open_second(f: &Fixture, main: u32) -> (u32, Value) {
    f.ask("second");
    let second = eventually("the second window in the tree", || {
        let members = f.members();
        main_windows(&f.bench, |pid| members.contains(&pid))
            .into_iter()
            .find(|w| *w != main && node_of(&f.bench, *w).is_some())
    });
    std::thread::sleep(Duration::from_secs(1));
    (
        second,
        node_of(&f.bench, second).expect("the second window"),
    )
}

/// Closes the Stand-in's second window and waits for it to go.
fn close_second(f: &Fixture, second: u32) {
    f.ask("close-second");
    eventually("the second window to go", || {
        place_of(&f.bench, second).is_none().then_some(())
    });
}

/// How many input-only windows `window` holds.
fn input_only_children(bench: &Bench, window: u32) -> usize {
    let (conn, _) = x11rb::connect(Some(bench.display())).expect("the display");
    let children = conn
        .query_tree(window)
        .expect("the window's children")
        .reply()
        .expect("the window's children")
        .children;
    children
        .into_iter()
        .filter(|child| {
            conn.get_window_attributes(*child)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| a.class == XClass::INPUT_ONLY)
        })
        .count()
}

fn frames(kind: Kind) {
    let f = Fixture::prepared_with_options(&Options::new(kind).without(Fake::XEmbed));
    let bench = &f.bench;
    let size = output_size(bench);
    // i3 gives a window without a frame of its own none, and ya-line gives it its own. sway mostly
    // gives it a title bar, but not always: in a whole check on a busy machine it gave it none, and
    // ya-line gave it its own. Framed either way, which is what the frame is for.
    let first = if kind == Kind::X11 {
        Expect::Yals
    } else {
        Expect::Either
    };
    f.next_start("frameless");

    // With the rules on: not full screen, and framed.
    f.succeed(&["start"]);
    let main = held_main_window(&f);
    assert!(f.log().contains("event=frame windows=on"), "{}", f.log());
    framed(&f, main, size, first, "as it started");
    // The compositor's frame resizes the main window: no Resize zones, which it would hold as
    // input-only windows of its own.
    assert!(f.log().contains("event=resize zones=on"), "{}", f.log());
    assert_eq!(input_only_children(bench, main), 0, "{}", about(&f, main));
    // The Session's other windows, its Shadow windows among them, are none of the frame's
    // business: the compositor holds none of them.
    let held: Vec<u32> = session_windows(&f)
        .into_iter()
        .filter(|w| w.id != main && place_of(bench, w.id).is_some())
        .map(|w| w.id)
        .collect();
    assert!(held.is_empty(), "{held:?}: {}", about(&f, main));
    second_shows(&f, main, size, first);

    // A call's window, which the profile floats and does not call a main window, keeps the frame
    // the compositor gives it, or none.
    let (call, _) = open_floating_call(&f);
    std::thread::sleep(QUIET);
    call_unframed(&f, call.id);
    close_call(&f, call.id);

    // Once more, with the Supervisor halted as the window opens: the compositor takes it before the
    // Popup watch gives it the type a compositor floats, and tiles it. The watch has it float when
    // it comes to it, at its own size and without a frame.
    let halted = Halted::supervisor(&f);
    let (call, place) = open_call(&f);
    assert!(!place.1, "{}", about(&f, call.id));
    drop(halted);
    until(
        "the call window the compositor tiled to float at its own size",
        || {
            let window = x_window(&f, call.id);
            place_of(bench, call.id).is_some_and(|(_, floats)| floats)
                && (window.width, window.height) == CALL_SIZE
        },
        || about(&f, call.id),
    );
    call_unframed(&f, call.id);
    // Tiled by its user after, it stays tiled.
    let tiled = msg(bench, &[&format!("[id={}] floating disable", call.id)]);
    assert_eq!(tiled[0]["success"], true, "{tiled}");
    std::thread::sleep(QUIET);
    assert!(
        place_of(bench, call.id).is_some_and(|(_, floats)| !floats),
        "{}",
        about(&f, call.id)
    );
    close_call(&f, call.id);

    // Alone again, it does not cover the output, and stays out of full screen.
    std::thread::sleep(QUIET);
    framed(&f, main, size, first, "alone again");

    // A dialog the main window opens disables it, and enabled again as the dialog closes: both
    // times Wine sets its motif hints anew, and i3 takes its frame from them anew.
    f.ask("file-dialog");
    std::thread::sleep(Duration::from_secs(1));
    f.ask("file-dialog-cancel");
    std::thread::sleep(QUIET);
    framed(&f, main, size, first, "after a dialog");

    // The same with the Supervisor halted meanwhile: Wine has the window full screen on i3 by the
    // time the Popup watch comes to it, which frames it and takes the full screen back.
    if kind == Kind::X11 {
        dialog_late(&f, main);
        framed(&f, main, size, first, "after a dialog, late");
    }

    // Hidden and shown again, as from its tray. sway 1.9 takes a window shown again without a
    // frame, unlike the first time, and ya-line gives it its own then.
    let main = hide_and_show(&f, main);
    let again = if kind == Kind::X11 {
        Expect::Yals
    } else {
        Expect::Either
    };
    framed(&f, main, size, again, "shown again");
    if kind == Kind::X11 {
        let main = hide_and_show_late(&f, main, |_| {});
        framed(&f, main, size, again, "shown again, late");
    }

    // A sway without borders, as many are configured, gives the window no frame: ya-line gives it
    // its own.
    if kind == Kind::Sway {
        let done = msg(bench, &["default_border none"]);
        assert_eq!(done[0]["success"], true, "{done}");
        let main = hide_and_show(&f, main);
        framed(&f, main, size, Expect::Yals, "on a sway without borders");
        let main = hide_and_show_late(&f, main, |_| {});
        framed(
            &f,
            main,
            size,
            Expect::Yals,
            "on a sway without borders, late",
        );
        second_shows(&f, main, size, Expect::Yals);
        std::thread::sleep(QUIET);
        framed(
            &f,
            main,
            size,
            Expect::Yals,
            "alone again on a sway without borders",
        );
    }
    f.succeed(&["stop"]);
    eventually("the Session's processes to end", || {
        f.members().is_empty().then_some(())
    });

    // With the rules off: Wine has it full screen, and the second window opens under it.
    f.succeed(&["config", "set", "compositor.rules", "false"]);
    f.succeed(&["start"]);
    let main = main_window(&f);
    until(
        "Wine to have the main window full screen",
        || full_screen(bench, main),
        || about(&f, main),
    );
    assert!(f.log().contains("event=frame windows=off"), "{}", f.log());
    let workspace = place_of(bench, main).expect("the main window's place").0;
    let (second, node) = open_second(&f, main);
    assert_eq!(place_of(bench, second), Some((workspace, false)));
    assert!(full_screen(bench, main), "{}", about(&f, main));
    // i3 does not even map it; sway, which maps every X window, tells it does not show.
    if kind == Kind::Sway {
        assert_eq!(node["visible"], false, "{node}");
    } else {
        assert!(!x_window(&f, second).viewable, "{}", about(&f, second));
    }
    close_second(&f, second);

    // Switched on and taken over by a Supervisor that starts again: the main window, to which the
    // compositor gives no frame (sway's borders are off by now), is framed as the Popup watch
    // begins, and left in full screen, which the watch cannot tell from one the application asked
    // for.
    f.succeed(&["config", "set", "compositor.rules", "true"]);
    f.succeed(&["restart-supervisor"]);
    until(
        "the main window to be framed as the watch begins",
        || border_of(bench, main) == ("pixel".to_owned(), 1),
        || about(&f, main),
    );
    std::thread::sleep(QUIET);
    assert!(full_screen(bench, main), "{}", about(&f, main));
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// How long a full screen is given to be taken back before it counts as left alone: well past the
/// watch's second look at a window whose hints Wine set anew.
const LEFT_ALONE: Duration = Duration::from_secs(1);
/// How long the watch is given to see a window framed again that Wine set its hints anew for.
const SEEN: Duration = Duration::from_millis(500);

/// Opens the Stand-in's call window with the Supervisor halted on workspace `name`, where it is
/// alone, and waits until Wine has it full screen there: the compositor tiled it over the whole
/// output.
fn call_alone_late(f: &Fixture, name: &str) -> (u32, Halted) {
    show_workspace(f, name);
    let halted = Halted::supervisor(f);
    let (call, place) = open_call(f);
    assert_eq!(place, (name.to_owned(), false), "{}", about(f, call.id));
    full_screen_meanwhile(f, call.id, "for the call");
    (call.id, halted)
}

/// Has the Stand-in turn its main window `main` full screen itself, which must last. On sway Wine
/// may end it again by itself, whatever ya-line does (`docs/known-issues.md`): there it is asked for
/// until it lasts.
fn full_screen_left_alone(f: &Fixture, main: u32, when: &str) {
    let tries = if f.bench.kind() == Kind::Sway { 10 } else { 1 };
    for left in (0..tries).rev() {
        f.ask("full-screen on");
        std::thread::sleep(LEFT_ALONE);
        if full_screen(&f.bench, main) {
            return;
        }
        assert!(left > 0, "{when}: {}", about(f, main));
        f.ask("full-screen off");
        std::thread::sleep(LEFT_ALONE);
    }
}

/// Has the Stand-in end its main window's own full screen. i3 4.24 and later tell Wine a window is
/// maximized, and give no answer when Wine asks for that no more, as it did when the window turned
/// full screen: Wine waits for the answer, and asks for nothing else (`docs/known-issues.md`). Its
/// user takes it out of full screen then, by i3's key for that.
fn end_full_screen(f: &Fixture, main: u32) {
    f.ask("full-screen off");
    let version = msg(&f.bench, &["-t", "get_version"]);
    if f.bench.kind() == Kind::X11 && version["minor"].as_u64() >= Some(24) {
        std::thread::sleep(LEFT_ALONE);
        let done = msg(&f.bench, &[&format!("[id={main}] fullscreen disable")]);
        assert_eq!(done[0]["success"], true, "{done}");
    }
}

fn own_full_screen(kind: Kind) {
    let f = Fixture::prepared_with_options(&Options::new(kind).without(Fake::XEmbed));
    let bench = &f.bench;
    let size = output_size(bench);
    let first = if kind == Kind::X11 {
        Expect::Yals
    } else {
        Expect::Either
    };
    f.next_start("frameless");
    f.succeed(&["start"]);
    let main = held_main_window(&f);
    framed(&f, main, size, first, "as it started");
    let home = place_of(bench, main).expect("the main window's place").0;

    // The application's own full screen is left alone, however late the Popup watch comes to it,
    // and the window is framed, and out of full screen, once the application ends it.
    full_screen_left_alone(&f, main, "in time");
    end_full_screen(&f, main);
    if kind == Kind::X11 {
        // So is its next one, soon after: within the two seconds in which the watch takes back one
        // Wine asks for, as the window is framed anew. Not on sway, where Wine often ends any but a
        // window's first since it mapped.
        until(
            "the main window to be framed again",
            || border_of(bench, main) == ("pixel".to_owned(), 1),
            || about(&f, main),
        );
        std::thread::sleep(SEEN);
        full_screen_left_alone(&f, main, "again");
        end_full_screen(&f, main);
    }
    std::thread::sleep(QUIET);
    framed(&f, main, size, first, "full screen no more, in time");
    let main = hide_and_show(&f, main);
    std::thread::sleep(QUIET);
    // Asked for while the Supervisor is halted, and there to stay before it runs on.
    let halted = Halted::supervisor(&f);
    full_screen_left_alone(&f, main, "before the watch");
    drop(halted);
    std::thread::sleep(LEFT_ALONE);
    assert!(full_screen(bench, main), "late: {}", about(&f, main));
    end_full_screen(&f, main);
    std::thread::sleep(QUIET);
    framed(&f, main, size, first, "full screen no more, late");

    // A call's window that opens alone on its workspace while the Supervisor is halted: Wine has it
    // full screen, as the compositor tiled it over the whole output, a sway without borders too.
    // The watch has it float at its own size, out of full screen.
    if kind == Kind::Sway {
        let done = msg(bench, &["default_border none"]);
        assert_eq!(done[0]["success"], true, "{done}");
    }
    let (call, halted) = call_alone_late(&f, "5");
    drop(halted);
    until(
        "the call window to float at its own size, out of full screen",
        || {
            let window = x_window(&f, call);
            place_of(bench, call).is_some_and(|(_, floats)| floats)
                && !full_screen(bench, call)
                && (window.width, window.height) == CALL_SIZE
        },
        || about(&f, call),
    );
    std::thread::sleep(LEFT_ALONE);
    assert!(!full_screen(bench, call), "{}", about(&f, call));
    call_unframed(&f, call);
    close_call(&f, call);
    show_workspace(&f, &home);

    // A frame of the user's, as a rule of i3's gives, is there by the time the Popup watch comes to
    // the window, and stays. A dialog has i3 take it away, as it does ya-line's: the watch, late,
    // gives the window its own, and takes the full screen back that Wine asked for meanwhile.
    if kind == Kind::X11 {
        let theirs = ("pixel".to_owned(), 3);
        let main = hide_and_show_late(&f, main, |main| {
            let done = msg(bench, &[&format!("[id={main}] border pixel 3")]);
            assert_eq!(done[0]["success"], true, "{done}");
        });
        assert_eq!(border_of(bench, main), theirs, "{}", about(&f, main));
        dialog_late(&f, main);
        framed(&f, main, size, Expect::Yals, "without the user's frame");
    }

    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn own_full_screen_in_an_x11_bench() {
    own_full_screen(Kind::X11);
}

#[test]
fn own_full_screen_in_a_sway_bench() {
    own_full_screen(Kind::Sway);
}

#[test]
fn frames_in_an_x11_bench() {
    frames(Kind::X11);
}

#[test]
fn frames_in_a_sway_bench() {
    frames(Kind::Sway);
}

#[test]
fn compositor_rules_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn compositor_rules_in_a_sway_bench() {
    exercise(Kind::Sway);
}
