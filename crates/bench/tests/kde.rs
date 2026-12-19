//! The KDE Bench: an X server with KDE Plasma's KWin, KDE daemon, shell and xembedsniproxy, whose
//! system tray is the session's StatusNotifierItem host and whose XEmbed tray is xembedsniproxy's,
//! and Plasma's notification server, in place of the Bench's fakes.
//!
//! Plasma comes with a desktop installation, not with the check container, so the tests that start
//! one are ignored there: `scripts/check-desktop-bench kde` runs them in the desktop image of
//! Kubuntu 22.04 (`container/desktop/images`).

use std::process::Command;
use std::time::{Duration, Instant};

use bench::fakes::{notifications, sni};
use bench::{Bench, Fake, Kind, Options};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The name of a process's program, as `/proc` gives it.
fn comm(pid: u32) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|comm| comm.trim().to_owned())
        .unwrap_or_default()
}

/// The process that owns `name` on the Bench's session bus, if any does.
fn owner(bus: &zbus::blocking::fdo::DBusProxy<'_>, name: &str) -> Option<u32> {
    let name = zbus::names::BusName::try_from(name).ok()?;
    bus.get_connection_unix_process_id(name).ok()
}

fn atom(conn: &RustConnection, name: &str) -> u32 {
    conn.intern_atom(false, name.as_bytes())
        .unwrap()
        .reply()
        .unwrap()
        .atom
}

/// The windows a property of the root window lists, such as `_NET_CLIENT_LIST`.
fn root_windows(conn: &RustConnection, root: Window, property: &str) -> Vec<Window> {
    let property = atom(conn, property);
    conn.get_property(false, root, property, AtomEnum::WINDOW, 0, 4096)
        .unwrap()
        .reply()
        .unwrap()
        .value32()
        .map(Iterator::collect)
        .unwrap_or_default()
}

/// A window of the test's own, named `ya-line-bench-probe`, mapped at the top level.
fn probe_window(conn: &RustConnection, root: Window) -> Window {
    let window = conn.generate_id().unwrap();
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        240,
        120,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .unwrap();
    conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"ya-line-bench-probe\0Ya-line-bench-probe\0",
    )
    .unwrap();
    conn.map_window(window).unwrap();
    conn.flush().unwrap();
    window
}

/// The program whose connection owns `name` on the Bench's session bus, as `/proc` names it.
fn owner_comm(bus: &zbus::blocking::fdo::DBusProxy<'_>, name: &str) -> String {
    owner(bus, name).map(comm).unwrap_or_default()
}

/// A KDE Bench is a Plasma session on X: an X client's window is managed by KWin; xembedsniproxy
/// holds the display's tray selection; the KDE daemon owns the StatusNotifierItem watcher, with
/// Plasma's system tray registered as its host; and Plasma's shell owns the notification service.
/// None of the Bench's fakes of those runs, and teardown leaves nothing.
#[test]
#[ignore = "needs KDE Plasma: scripts/check-desktop-bench kde runs it in a desktop image"]
fn a_kde_bench_manages_x_windows_and_has_the_desktops_own_tray_and_notification_service() {
    let options = Options::new(Kind::Kde);
    assert_eq!(options.fakes, [Fake::Opener, Fake::Http, Fake::FileManager]);
    let bench = Bench::start(&options).unwrap_or_else(|e| panic!("the Bench did not start: {e}"));
    let var = |name: &str| bench.var(name).map(|v| v.to_string_lossy().into_owned());
    assert_eq!(var("XDG_SESSION_TYPE").as_deref(), Some("x11"));
    assert_eq!(var("XDG_CURRENT_DESKTOP").as_deref(), Some("KDE"));
    assert_eq!(var("KDE_FULL_SESSION").as_deref(), Some("true"));
    assert_eq!(var("DISPLAY").as_deref(), Some(bench.display()));
    let running: Vec<String> = bench.processes().into_iter().map(comm).collect();
    for program in ["kwin_x11", "kded5", "plasmashell", "xembedsniproxy"] {
        assert!(
            running.iter().any(|p| p == program),
            "{program}: {running:?}"
        );
    }

    // An X client's window is managed by KWin.
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let window = probe_window(&conn, root);
    eventually("the window manager to manage the probe window", || {
        root_windows(&conn, root, "_NET_CLIENT_LIST").contains(&window)
    });
    // xembedsniproxy holds the tray selection.
    let selection = atom(&conn, &format!("_NET_SYSTEM_TRAY_S{screen}"));
    let tray = conn
        .get_selection_owner(selection)
        .unwrap()
        .reply()
        .unwrap()
        .owner;
    assert_ne!(tray, x11rb::NONE);

    // The KDE daemon owns the watcher, with Plasma's system tray registered as its host, and
    // Plasma's shell the notification service.
    let connection = zbus::blocking::connection::Builder::address(bench.bus())
        .unwrap()
        .build()
        .unwrap();
    let bus = zbus::blocking::fdo::DBusProxy::new(&connection).unwrap();
    assert_eq!(owner_comm(&bus, sni::WATCHER), "kded5");
    let watcher =
        zbus::blocking::Proxy::new(&connection, sni::WATCHER, sni::WATCHER_PATH, sni::WATCHER)
            .unwrap();
    let host: bool = watcher
        .get_property("IsStatusNotifierHostRegistered")
        .unwrap();
    assert!(host, "no StatusNotifierItem host is registered");
    assert_eq!(owner_comm(&bus, notifications::NAME), "plasmashell");
    let reply = connection
        .call_method(
            Some(notifications::NAME),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "GetServerInformation",
            &(),
        )
        .expect("the notification service answers");
    let (name, vendor, _, _): (String, String, String, String) =
        reply.body().deserialize().unwrap();
    assert!(
        name.contains("Plasma") || vendor.contains("KDE"),
        "{name} {vendor}"
    );
    drop(conn);
    let stopped = bench.stop().expect("the Bench stops");
    assert!(stopped.left.is_empty(), "{stopped:?}");
}

/// `ya-line-bench run --kind kde` starts a KDE Bench, runs the command in it, and tears it down.
#[test]
#[ignore = "needs KDE Plasma: scripts/check-desktop-bench kde runs it in a desktop image"]
fn the_command_line_starts_and_tears_down_a_kde_bench() {
    let script = r#"xmessage -name bench-probe probe & sleep 2
ya-line-bench windows; echo "@@$XDG_SESSION_TYPE@@$XDG_CURRENT_DESKTOP@@"; exit 3"#;
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_ya-line-bench"));
    let out = Command::new(bin)
        .args(["run", "--kind", "kde", "--", "sh", "-c", script])
        .env("PATH", {
            let mut path = std::ffi::OsString::from(bin.parent().unwrap());
            path.push(":");
            path.push(std::env::var_os("PATH").unwrap_or_default());
            path
        })
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let said = format!("{text}{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(
        text.lines()
            .any(|l| l.contains("class=Xmessage") && l.contains("viewable=yes")),
        "{said}"
    );
    assert!(text.contains("@@x11@@KDE@@"), "{said}");
}

/// A KDE Bench has its desktop's own notification service and trays, and no configuration lines:
/// it refuses the fakes of those services and configuration lines before it starts anything, so
/// this runs without Plasma.
#[test]
fn a_kde_bench_refuses_what_its_desktop_does_not_take() {
    for fake in Kind::Kde.desktop_services() {
        let error =
            Bench::start(&Options::new(Kind::Kde).only(&[*fake])).expect_err("the fake is refused");
        assert!(error.to_string().contains(fake.name()), "{error}");
    }
    let error = Bench::start(&Options::new(Kind::Kde).compositor(&["exec true"]))
        .expect_err("configuration is refused");
    assert!(error.to_string().contains("configuration"), "{error}");
    assert_eq!(Kind::from_name("kde"), Some(Kind::Kde));
}
