//! The GNOME Bench: GNOME Shell headless with its Xwayland, in the session the distribution logs
//! into, with the desktop's own notification service and tray in place of the Bench's fakes.
//!
//! GNOME Shell comes with a desktop installation, not with the check container, so the tests that
//! start one are ignored there: `scripts/check-gnome-bench` runs them in the desktop image of
//! Ubuntu 22.04 (`container/desktop/images`).

use std::collections::HashMap;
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

/// What a process runs, its arguments apart by spaces.
fn command_line(pid: u32) -> String {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|line| String::from_utf8_lossy(&line).replace('\0', " "))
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

/// A window of the test's own, mapped: an X client as Wine's programs are.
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
    let pid = atom(conn, "_NET_WM_PID");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        pid,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )
    .unwrap();
    conn.map_window(window).unwrap();
    conn.flush().unwrap();
    window
}

/// A GNOME Bench is a GNOME session on Wayland: an X client's window is mapped through GNOME
/// Shell's Xwayland and managed by its window manager, and the session's settings daemon serves
/// the X display's settings; the StatusNotifierItem host is GNOME
/// Shell's AppIndicator extension, whose tray also holds the X display's tray selection; and
/// notifications go to GNOME Shell's own service. None of the Bench's fakes of those runs or can
/// be started, and teardown leaves nothing.
#[test]
#[ignore = "needs GNOME Shell: scripts/check-gnome-bench runs it in a desktop image"]
fn a_gnome_bench_shows_x_windows_and_has_the_desktops_own_tray_and_notification_service() {
    let options = Options::new(Kind::Gnome);
    assert_eq!(options.fakes, [Fake::Opener, Fake::Http, Fake::FileManager]);
    let mut bench =
        Bench::start(&options).unwrap_or_else(|e| panic!("the Bench did not start: {e}"));
    let shell = bench
        .processes()
        .into_iter()
        .find(|pid| {
            std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .is_ok_and(|comm| comm.trim() == "gnome-shell")
        })
        .expect("the Bench runs gnome-shell");
    let var = |name: &str| bench.var(name).map(|v| v.to_string_lossy().into_owned());

    // The session's environment, as a GNOME session on Wayland has it.
    assert_eq!(var("XDG_SESSION_TYPE").as_deref(), Some("wayland"));
    let desktop = var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    assert!(desktop.split(':').any(|d| d == "GNOME"), "{desktop}");
    assert_eq!(var("DISPLAY").as_deref(), Some(bench.display()));
    let wayland = std::path::Path::new(&var("XDG_RUNTIME_DIR").unwrap())
        .join(var("WAYLAND_DISPLAY").expect("WAYLAND_DISPLAY"));
    assert!(
        std::os::unix::net::UnixStream::connect(&wayland).is_ok(),
        "{wayland:?}"
    );
    // The system bus is an empty one of the Bench's own.
    let system = var("DBUS_SYSTEM_BUS_ADDRESS").unwrap_or_default();
    assert!(system.contains(&*bench.dir().to_string_lossy()), "{system}");

    // The display is served by GNOME Shell's Xwayland, which Xwayland 22.1 tells by no extension
    // of its own: the shell started it with that display on its command line.
    let xwayland = bench::procs::children(shell)
        .into_iter()
        .find(|pid| {
            command_line(*pid)
                .split(' ')
                .next()
                .is_some_and(|program| program.ends_with("Xwayland"))
        })
        .expect("GNOME Shell's Xwayland");
    assert!(
        command_line(xwayland)
            .split(' ')
            .any(|arg| arg == bench.display()),
        "{}",
        command_line(xwayland)
    );

    // An X client's window is shown through Xwayland, managed by GNOME Shell's window manager.
    let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let window = probe_window(&conn, root);
    eventually("the probe window to show", || {
        bench.x11_windows().unwrap().iter().any(|w| {
            w.id == window && w.viewable && w.class.as_deref() == Some("Ya-line-bench-probe")
        })
    });
    eventually("the window manager to manage the probe window", || {
        root_windows(&conn, root, "_NET_CLIENT_LIST").contains(&window)
    });
    // The session's settings daemon serves the X display's settings, as XSETTINGS and as X
    // resources.
    let xsettings = atom(&conn, &format!("_XSETTINGS_S{screen}"));
    eventually("XSETTINGS on the display", || {
        conn.get_selection_owner(xsettings)
            .unwrap()
            .reply()
            .unwrap()
            .owner
            != x11rb::NONE
    });
    eventually("Xft.dpi among the X resources", || {
        let resources = conn
            .get_property(
                false,
                root,
                AtomEnum::RESOURCE_MANAGER,
                AtomEnum::STRING,
                0,
                u32::MAX / 4,
            )
            .unwrap()
            .reply()
            .unwrap();
        String::from_utf8_lossy(&resources.value).contains("Xft.dpi:")
    });

    let connection = zbus::blocking::connection::Builder::address(bench.bus())
        .unwrap()
        .build()
        .unwrap();
    let bus = zbus::blocking::fdo::DBusProxy::new(&connection).unwrap();

    // The tray: Ubuntu's AppIndicator extension, inside GNOME Shell, is the StatusNotifierItem
    // watcher and its host, and its tray holds the X display's tray selection.
    assert_eq!(owner(&bus, sni::WATCHER), Some(shell));
    let watcher =
        zbus::blocking::Proxy::new(&connection, sni::WATCHER, sni::WATCHER_PATH, sni::WATCHER)
            .unwrap();
    assert!(
        watcher
            .get_property::<bool>("IsStatusNotifierHostRegistered")
            .unwrap()
    );
    let selection = atom(&conn, &format!("_NET_SYSTEM_TRAY_S{screen}"));
    let tray = conn
        .get_selection_owner(selection)
        .unwrap()
        .reply()
        .unwrap();
    assert_ne!(tray.owner, x11rb::NONE, "no XEmbed tray");

    // Notifications: GNOME Shell's notification service, a process of the Bench, takes them.
    let service = owner(&bus, notifications::NAME).expect("a notification service");
    assert!(
        command_line(service).contains("org.gnome.Shell.Notifications"),
        "{}",
        command_line(service)
    );
    assert!(bench.processes().contains(&service));
    let proxy = zbus::blocking::Proxy::new(
        &connection,
        notifications::NAME,
        notifications::PATH,
        notifications::NAME,
    )
    .unwrap();
    let (name, vendor, _, _): (String, String, String, String) =
        proxy.call("GetServerInformation", &()).unwrap();
    assert_eq!((name.as_str(), vendor.as_str()), ("gnome-shell", "GNOME"));
    let id: u32 = proxy
        .call(
            "Notify",
            &(
                "ya-line-bench",
                0u32,
                "",
                "Bench probe",
                "",
                Vec::<&str>::new(),
                HashMap::<&str, zbus::zvariant::Value<'_>>::new(),
                2000i32,
            ),
        )
        .unwrap();
    assert!(id > 0);

    // None of the fakes of the desktop's own services ran, nor can one start later.
    for fake in Kind::Gnome.desktop_services() {
        assert!(bench.recorded(*fake).is_empty(), "{fake:?}");
    }
    assert!(bench.start_sni().is_err());
    assert!(bench.start_sni_without_host().is_err());
    assert!(bench.start_xembed().is_err());
    assert!(bench.take_over_xembed().is_err());
    drop(conn);
    let dir = bench.dir().to_owned();
    let teardown = bench.stop().unwrap();
    assert!(teardown.left.is_empty(), "left: {:?}", teardown.left);
    assert!(!dir.exists());
}

/// `ya-line-bench run --kind gnome` runs a command in the session and tears it down, as for the
/// other kinds: the exit status is the command's, which teardown would have replaced with 125 had
/// it left a process behind.
#[test]
#[ignore = "needs GNOME Shell: scripts/check-gnome-bench runs it in a desktop image"]
fn the_command_line_starts_and_tears_down_a_gnome_bench() {
    let script = r#"xmessage -name bench-probe probe & sleep 2
ya-line-bench windows
echo "@@$XDG_SESSION_TYPE@@$XDG_CURRENT_DESKTOP@@$WAYLAND_DISPLAY@@"; exit 3"#;
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_ya-line-bench"));
    let out = Command::new(bin)
        .args(["run", "--kind", "gnome", "--", "sh", "-c", script])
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
    assert!(text.contains("@@wayland@@"), "{said}");
    assert!(
        text.contains(":GNOME@@") || text.contains("@@GNOME@@"),
        "{said}"
    );
    assert!(text.contains("@@wayland-0@@"), "{said}");
}

/// A GNOME Bench has its desktop's own notification service and tray, no VNC server and no
/// compositor configuration: it refuses to start with the fakes of those services, with VNC or
/// with configuration lines, before it starts anything, so this runs without GNOME Shell.
#[test]
fn a_gnome_bench_refuses_what_its_desktop_does_not_take() {
    for fake in Kind::Gnome.desktop_services() {
        let error = Bench::start(&Options::new(Kind::Gnome).only(&[*fake]))
            .expect_err("the fake is refused");
        assert!(error.to_string().contains(fake.name()), "{error}");
    }
    let error = Bench::start(&Options::new(Kind::Gnome).vnc()).expect_err("VNC is refused");
    assert!(error.to_string().contains("VNC"), "{error}");
    let error = Bench::start(&Options::new(Kind::Gnome).compositor(&["exec true"]))
        .expect_err("configuration is refused");
    assert!(error.to_string().contains("configuration"), "{error}");
    assert_eq!(Kind::from_name("gnome"), Some(Kind::Gnome));
    for kind in [Kind::X11, Kind::Sway] {
        assert_eq!(Options::new(kind).fakes, Fake::ALL);
    }
}
