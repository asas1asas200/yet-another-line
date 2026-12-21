//! The Bench itself: both kinds start, run commands, isolate, record and tear down completely.

use std::io::{BufRead, Read};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::{Bench, Fake, Kind, Options};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask,
    StackMode, WindowClass,
};

/// The kinds this file starts: those whose programs the check container has. A GNOME Bench
/// needs a desktop installation's GNOME Shell: tests/gnome.rs starts one in a desktop image.
const KINDS: [Kind; 2] = [Kind::X11, Kind::Sway];

fn start(options: &Options) -> Bench {
    Bench::start(options).unwrap_or_else(|e| panic!("the Bench did not start: {e}"))
}

fn run(bench: &Bench, program: &str, args: &[&str]) -> (i32, String) {
    let out = bench.command(program).args(args).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A connection to the Bench's session bus.
fn bus_of(bench: &Bench) -> zbus::blocking::Connection {
    zbus::blocking::connection::Builder::address(bench.bus())
        .unwrap()
        .build()
        .unwrap()
}

fn smoke(kind: Kind) {
    let bench = start(&Options::new(kind));
    // The display answers.
    let (code, text) = run(&bench, "xwininfo", &["-root"]);
    assert_eq!(code, 0, "{text}");
    // The session bus answers, and it is the Bench's own.
    let (code, text) = run(&bench, "busctl", &["--user", "list", "--no-pager"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("org.freedesktop.Notifications"), "{text}");
    // The compositor answers through its IPC.
    let out = bench.msg(&["-t", "get_version"]).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The command's exit status comes back.
    assert_eq!(run(&bench, "sh", &["-c", "exit 7"]).0, 7);
    let dir = bench.dir().to_owned();
    let teardown = bench.stop().unwrap();
    assert!(teardown.left.is_empty(), "left: {:?}", teardown.left);
    assert!(!dir.exists());
}

#[test]
fn an_x11_bench_starts_runs_and_stops() {
    smoke(Kind::X11);
}

#[test]
fn a_sway_bench_starts_runs_and_stops() {
    smoke(Kind::Sway);
}

/// Ends the Bench's own `program`, as a crash would, and checks that the Bench says so, alone and
/// in the error of a look at its display.
fn says_which_program_ended(kind: Kind, programs: &[&str], name: &str) {
    let bench = start(&Options::new(kind));
    assert!(
        bench.ended_programs().is_empty(),
        "{:?}",
        bench.ended_programs()
    );
    let pid = bench
        .processes()
        .into_iter()
        .find(|pid| {
            std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .is_ok_and(|comm| programs.contains(&comm.trim()))
        })
        .unwrap_or_else(|| panic!("the Bench runs none of {programs:?}"));
    let killed = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let ended = format!("{name} ended by signal 9");
    eventually(&ended, || bench.ended_programs().contains(&ended));
    let error = bench.x11_windows().expect_err("the display is gone");
    assert!(error.to_string().contains(&ended), "{error}");
    let teardown = bench.stop().unwrap();
    assert!(teardown.left.is_empty(), "left: {:?}", teardown.left);
}

#[test]
fn an_x11_bench_whose_display_server_ended_says_so() {
    says_which_program_ended(Kind::X11, &["Xvfb", "Xvnc"], "x");
}

#[test]
fn a_sway_bench_whose_compositor_ended_says_so() {
    says_which_program_ended(Kind::Sway, &["sway"], "sway");
}

/// A Bench started from inside another one, with nothing but the environment it inherits: its
/// windows and its bus are its own, and nothing of the outer session leaks into it.
#[test]
fn a_bench_started_inside_another_reaches_nothing_of_the_outer_session() {
    let outer = start(&Options::new(Kind::Sway).only(&[]));
    let _outer_name = zbus::blocking::connection::Builder::address(outer.bus())
        .unwrap()
        .name("org.ya_line.BenchProbe")
        .unwrap()
        .build()
        .unwrap();
    // The window is looked for until it is there, for ten seconds at most.
    let script = r#"xmessage -name bench-probe probe &
for look in $(seq 100); do
  case $(xwininfo -root -tree) in *'"bench-probe"'*) break;; esac
  sleep 0.1
done
xwininfo -root -tree; echo @@
DISPLAY="$1" xwininfo -root -tree; echo @@
busctl --user list --no-pager; echo @@
env"#;
    for kind in KINDS {
        let out = outer
            .command(env!("CARGO_BIN_EXE_ya-line-bench"))
            .args(["run", "--kind", kind.name(), "--without"])
            .arg("notifications,sni,xembed,opener,http")
            .args(["--", "sh", "-c", script, "probe", outer.display()])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{kind:?}: {text}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let parts: Vec<&str> = text.split("@@\n").collect();
        let [inner_tree, outer_tree, names, env] = parts[..] else {
            panic!("{kind:?}: {text}");
        };
        assert!(
            inner_tree.contains("\"bench-probe\""),
            "{kind:?}: {inner_tree}"
        );
        assert!(
            !outer_tree.contains("bench-probe"),
            "{kind:?}: {outer_tree}"
        );
        assert!(
            !names.contains("org.ya_line.BenchProbe"),
            "{kind:?}: {names}"
        );
        let var = |name: &str| {
            env.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
                .map(str::to_owned)
        };
        assert_ne!(var("DISPLAY").as_deref(), Some(outer.display()), "{kind:?}");
        assert_ne!(
            var("DBUS_SESSION_BUS_ADDRESS").as_deref(),
            Some(outer.bus()),
            "{kind:?}"
        );
        assert_ne!(
            var("XDG_RUNTIME_DIR"),
            outer
                .var("XDG_RUNTIME_DIR")
                .map(|v| v.to_string_lossy().into_owned()),
            "{kind:?}"
        );
        assert_eq!(var("XAUTHORITY"), None, "{kind:?}");
        if kind == Kind::X11 {
            assert_eq!(var("WAYLAND_DISPLAY"), None, "{kind:?}");
        }
    }
    outer.stop().unwrap();
}

#[test]
fn the_notification_fake_records_and_can_be_switched_off() {
    let bench = start(&Options::new(Kind::X11).only(&[Fake::Notifications]));
    let (code, text) = run(
        &bench,
        "busctl",
        &[
            "--user",
            "call",
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Notify",
            "susssasa{sv}i",
            "probe-app",
            "0",
            "probe-icon",
            "probe summary",
            "probe body",
            "2",
            "default",
            "Show",
            "0",
            "5000",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let recorded = bench.recorded(Fake::Notifications);
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0]["summary"], "probe summary");
    assert_eq!(recorded[0]["body"], "probe body");
    assert_eq!(recorded[0]["app_icon"], "probe-icon");

    // A click is an ActionInvoked signal; CloseNotification is answered with NotificationClosed.
    let client = bus_of(&bench);
    let signals = zbus::blocking::MessageIterator::for_match_rule(
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.Notifications")
            .unwrap()
            .build(),
        &client,
        None,
    )
    .unwrap();
    bench.invoke_notification(1, "default").unwrap();
    let notifications = zbus::blocking::Proxy::new(
        &client,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .unwrap();
    let _: () = notifications.call("CloseNotification", &(1u32,)).unwrap();
    let seen: Vec<(String, String)> = signals
        .take(3)
        .map(|m| {
            let m = m.unwrap();
            let member = m.header().member().unwrap().to_string();
            let body = if member == "ActionInvoked" {
                let (id, key): (u32, String) = m.body().deserialize().unwrap();
                format!("{id} {key}")
            } else {
                let (id, reason): (u32, u32) = m.body().deserialize().unwrap();
                format!("{id} {reason}")
            };
            (member, body)
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("ActionInvoked".to_owned(), "1 default".to_owned()),
            ("NotificationClosed".to_owned(), "1 2".to_owned()),
            ("NotificationClosed".to_owned(), "1 3".to_owned()),
        ]
    );
    bench.stop().unwrap();

    let off = start(&Options::new(Kind::X11).only(&[]));
    let (_, names) = run(&off, "busctl", &["--user", "list", "--no-pager"]);
    assert!(!names.contains("org.freedesktop.Notifications"), "{names}");
    assert!(off.recorded(Fake::Notifications).is_empty());
    off.stop().unwrap();
}

struct ProbeItem;

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl ProbeItem {
    #[zbus(property)]
    fn title(&self) -> String {
        "probe title".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "Active".into()
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        vec![(1, 1, vec![255, 1, 2, 3])]
    }
}

#[test]
fn the_tray_item_host_records_items_and_can_be_switched_off() {
    let mut bench = start(&Options::new(Kind::Sway).only(&[Fake::Sni]));
    let item = zbus::blocking::connection::Builder::address(bench.bus())
        .unwrap()
        .serve_at("/StatusNotifierItem", ProbeItem)
        .unwrap()
        .build()
        .unwrap();
    let watcher = zbus::blocking::Proxy::new(
        &item,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    )
    .unwrap();
    let name = item.unique_name().unwrap().to_string();
    let _: () = watcher
        .call("RegisterStatusNotifierItem", &(name.as_str(),))
        .unwrap();
    eventually("a snapshot of the item", || {
        bench
            .recorded(Fake::Sni)
            .iter()
            .any(|e| e["event"] == "snapshot" && e["title"] == "probe title")
    });
    assert_eq!(bench.sni_items().len(), 1);
    let snapshot = bench
        .recorded(Fake::Sni)
        .into_iter()
        .find(|e| e["event"] == "snapshot")
        .unwrap();
    assert_eq!(snapshot["icon"][0]["width"], 1);
    assert_eq!(snapshot["status"], "Active");
    // The item's connection closes once nothing holds it any more.
    drop(watcher);
    drop(item);
    eventually("the item to be unregistered", || {
        bench
            .recorded(Fake::Sni)
            .iter()
            .any(|e| e["event"] == "unregistered")
    });
    // A host that goes away gives up the watcher's name; one that comes back takes it again.
    let names = |bench: &Bench| run(bench, "busctl", &["--user", "list", "--no-pager"]).1;
    bench.stop_sni();
    eventually("the watcher to leave the bus", || {
        !names(&bench).contains("org.kde.StatusNotifierWatcher")
    });
    bench.start_sni().unwrap();
    eventually("the watcher to come back", || {
        names(&bench).contains("org.kde.StatusNotifierWatcher")
    });
    bench.stop().unwrap();

    let off = start(&Options::new(Kind::Sway).only(&[]));
    let (_, names) = run(&off, "busctl", &["--user", "list", "--no-pager"]);
    assert!(!names.contains("org.kde.StatusNotifierWatcher"), "{names}");
    off.stop().unwrap();
}

struct SilentItem;

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl SilentItem {
    #[zbus(property)]
    fn title(&self) -> String {
        std::thread::sleep(Duration::from_secs(60));
        String::new()
    }
}

#[test]
fn an_item_that_stops_answering_cannot_hold_up_teardown() {
    let bench = start(&Options::new(Kind::X11).only(&[Fake::Sni]));
    let item = zbus::blocking::connection::Builder::address(bench.bus())
        .unwrap()
        .serve_at("/StatusNotifierItem", SilentItem)
        .unwrap()
        .build()
        .unwrap();
    let name = item.unique_name().unwrap().to_string();
    let watcher = zbus::blocking::Proxy::new(
        &item,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    )
    .unwrap();
    let _: () = watcher
        .call("RegisterStatusNotifierItem", &(name.as_str(),))
        .unwrap();
    // The host is now waiting for the item's properties.
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    bench.stop().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

/// Asks the tray on `display` to dock a new window, as Wine's X11 driver does.
fn request_dock(display: &str) -> (x11rb::rust_connection::RustConnection, u32) {
    let (conn, screen) = x11rb::connect(Some(display)).unwrap();
    let root = conn.setup().roots[screen].root;
    let intern = |n: &str| {
        conn.intern_atom(false, n.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let selection = intern("_NET_SYSTEM_TRAY_S0");
    let opcode = intern("_NET_SYSTEM_TRAY_OPCODE");
    let tray = conn
        .get_selection_owner(selection)
        .unwrap()
        .reply()
        .unwrap()
        .owner;
    assert_ne!(tray, x11rb::NONE, "no XEmbed tray");
    let icon = conn.generate_id().unwrap();
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        icon,
        root,
        0,
        0,
        16,
        16,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .unwrap();
    let request = ClientMessageEvent::new(32, tray, opcode, [0, 0, icon, 0, 0]);
    conn.send_event(false, tray, EventMask::NO_EVENT, request)
        .unwrap();
    conn.flush().unwrap();
    (conn, icon)
}

#[test]
fn the_xembed_tray_records_docked_icons_and_can_be_switched_off() {
    let mut bench = start(&Options::new(Kind::X11).only(&[Fake::XEmbed]));
    let (_conn, icon) = request_dock(bench.display());
    eventually("the icon to dock", || {
        bench
            .recorded(Fake::XEmbed)
            .iter()
            .any(|e| e["event"] == "dock" && e["window"] == icon)
    });
    // The tray can go away and come back while a test runs. Its icons survive it, back on the
    // root window, as with a panel that exits.
    bench.stop_xembed();
    assert!(
        bench
            .recorded(Fake::XEmbed)
            .iter()
            .any(|e| e["event"] == "stopped")
    );
    assert!(
        bench
            .recorded(Fake::XEmbed)
            .iter()
            .any(|e| e["event"] == "undock" && e["window"] == icon && e["how"] == "tray-stopped")
    );
    // Back on the root window, where the window manager may put it in a frame of its own at
    // once: i3 does, and a look that comes after that would never see the root window as its
    // parent.
    let root = _conn.setup().roots[0].root;
    let parent = |window| {
        _conn
            .query_tree(window)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|t| t.parent)
    };
    eventually("the icon to be back on the root window", || {
        parent(icon).is_some_and(|p| p == root || parent(p) == Some(root))
    });
    bench.start_xembed().unwrap();
    bench.stop().unwrap();

    let off = start(&Options::new(Kind::X11).only(&[]));
    let (conn, _) = x11rb::connect(Some(off.display())).unwrap();
    let selection = conn
        .intern_atom(false, b"_NET_SYSTEM_TRAY_S0")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let owner = conn
        .get_selection_owner(selection)
        .unwrap()
        .reply()
        .unwrap()
        .owner;
    assert_eq!(owner, x11rb::NONE);
    drop(conn);
    off.stop().unwrap();
}

/// Windows that ask the fake tray to dock them and go at once, each at another moment within a
/// millisecond of asking, as Wine's icon windows do when Wine makes them anew: afterwards the
/// recording counts none of them docked.
#[test]
fn the_xembed_tray_records_no_window_that_went_at_once_as_docked() {
    let bench = start(&Options::new(Kind::X11).only(&[Fake::XEmbed]));
    let (conn, first) = request_dock(bench.display());
    let root = conn.setup().roots[0].root;
    let opcode = conn
        .intern_atom(false, b"_NET_SYSTEM_TRAY_OPCODE")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let tray = conn
        .get_selection_owner(
            conn.intern_atom(false, b"_NET_SYSTEM_TRAY_S0")
                .unwrap()
                .reply()
                .unwrap()
                .atom,
        )
        .unwrap()
        .reply()
        .unwrap()
        .owner;
    conn.destroy_window(first).unwrap();
    for round in 0..300_u64 {
        let icon = conn.generate_id().unwrap();
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            icon,
            root,
            0,
            0,
            16,
            16,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .unwrap();
        let request = ClientMessageEvent::new(32, tray, opcode, [0, 0, icon, 0, 0]);
        conn.send_event(false, tray, EventMask::NO_EVENT, request)
            .unwrap();
        conn.flush().unwrap();
        std::thread::sleep(Duration::from_micros(round * 7919 % 1000));
        conn.destroy_window(icon).unwrap();
        conn.flush().unwrap();
    }
    let docked = || {
        let mut docked: Vec<u64> = Vec::new();
        for event in bench.recorded(Fake::XEmbed) {
            let window = event["window"].as_u64().unwrap_or_default();
            match event["event"].as_str() {
                Some("dock") => docked.push(window),
                Some("undock") => docked.retain(|d| *d != window),
                _ => {}
            }
        }
        docked
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !docked().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(docked().is_empty(), "recorded as docked: {:?}", docked());
    // Some lived long enough to be docked, so that docking itself was tried.
    let docks = bench
        .recorded(Fake::XEmbed)
        .iter()
        .filter(|e| e["event"] == "dock")
        .count();
    assert!(docks > 0, "the tray docked none of them");
    bench.stop().unwrap();
}

#[test]
fn the_file_manager_fake_records_what_it_is_asked_to_show() {
    let bench = start(&Options::new(Kind::X11).only(&[Fake::FileManager]));
    let call = |method: &str, uri: &str| {
        run(
            &bench,
            "busctl",
            &[
                "--user",
                "call",
                "org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
                method,
                "ass",
                "1",
                uri,
                "probe-startup",
            ],
        )
    };
    let item = "file:///home/someone/Downloads/photo%201.jpg";
    let (code, text) = call("ShowItems", item);
    assert_eq!(code, 0, "{text}");
    let (code, text) = call("ShowFolders", "file:///home/someone/Downloads");
    assert_eq!(code, 0, "{text}");
    let recorded = bench.recorded(Fake::FileManager);
    assert_eq!(recorded.len(), 2, "{recorded:?}");
    assert_eq!(recorded[0]["method"], "ShowItems");
    assert_eq!(recorded[0]["uris"], serde_json::json!([item]));
    assert_eq!(recorded[0]["startup_id"], "probe-startup");
    assert_eq!(recorded[1]["method"], "ShowFolders");
    bench.stop().unwrap();

    // Switched off, the name is nobody's.
    let off = start(&Options::new(Kind::X11).only(&[]));
    let (code, _) = run(
        &off,
        "busctl",
        &[
            "--user",
            "call",
            "org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1",
            "ShowFolders",
            "ass",
            "0",
            "",
        ],
    );
    assert_ne!(code, 0);
    off.stop().unwrap();
}

#[test]
fn the_opener_fake_records_arguments_and_environment() {
    let bench = start(&Options::new(Kind::X11).only(&[Fake::Opener]));
    let url = "https://example.org/a b?q=\"x\"&lang=\u{65e5}\u{672c}";
    let (code, text) = run(&bench, "xdg-open", &[url]);
    assert_eq!(code, 0, "{text}");
    let opened = bench.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].args, [url]);
    assert_eq!(
        opened[0].var("HOME"),
        bench.var("HOME").and_then(|v| v.to_str())
    );
    let recorded = bench.recorded(Fake::Opener);
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0]["args"][0], url);
    bench.stop().unwrap();

    let off = start(&Options::new(Kind::X11).only(&[]));
    assert!(!off.dir().join("bin/xdg-open").exists());
    off.stop().unwrap();
}

#[test]
fn the_http_server_serves_ranges_and_records_requests() {
    let bench = start(&Options::new(Kind::X11).only(&[Fake::Http]));
    std::fs::create_dir_all(bench.www().join("host/dir")).unwrap();
    std::fs::write(bench.www().join("host/dir/file.bin"), b"0123456789").unwrap();
    let url = format!("{}/host/dir/file.bin", bench.http_url().unwrap());
    let (code, body) = run(&bench, "curl", &["-sS", "--noproxy", "*", "-r", "4-", &url]);
    assert_eq!(code, 0, "{body}");
    assert_eq!(body, "456789");
    let recorded = bench.recorded(Fake::Http);
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0]["path"], "/host/dir/file.bin");
    assert_eq!(recorded[0]["status"], 206);
    assert_eq!(recorded[0]["headers"]["range"], "bytes=4-");
    assert_eq!(
        bench.var(bench::MIRROR_VAR).and_then(|v| v.to_str()),
        bench.http_url().as_deref()
    );
    bench.stop().unwrap();

    let bench = start(&Options::new(Kind::X11).only(&[Fake::Http]));
    std::fs::create_dir_all(bench.www().join("host")).unwrap();
    std::fs::write(bench.www().join("host/f"), b"0123456789").unwrap();
    let url = format!("{}/host/f", bench.http_url().unwrap());
    // A planned status answers every request for the path.
    bench.http_trouble("/host/f", bench::fakes::http::Trouble::Status(503));
    let (_, code) = run(
        &bench,
        "curl",
        &[
            "-s",
            "--noproxy",
            "*",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            &url,
        ],
    );
    assert_eq!(code, "503");
    // A planned cut is spent on the first response with a body, not on a HEAD request.
    bench.http_trouble("/host/f", bench::fakes::http::Trouble::CutAfter(3));
    let (head, _) = run(&bench, "curl", &["-sS", "--noproxy", "*", "-I", &url]);
    assert_eq!(head, 0);
    let (cut, body) = run(&bench, "curl", &["-sS", "--noproxy", "*", &url]);
    assert_ne!(cut, 0, "{body}");
    let (whole, body) = run(&bench, "curl", &["-sS", "--noproxy", "*", &url]);
    assert_eq!((whole, body.as_str()), (0, "0123456789"));
    let (suffix, body) = run(&bench, "curl", &["-sS", "--noproxy", "*", "-r", "-3", &url]);
    assert_eq!((suffix, body.as_str()), (0, "789"));
    // A server that ignores ranges sends the whole file with 200.
    bench.http_trouble("/host/f", bench::fakes::http::Trouble::IgnoreRange);
    let (_, answer) = run(
        &bench,
        "curl",
        &[
            "-sS",
            "--noproxy",
            "*",
            "-r",
            "4-",
            "-w",
            " %{http_code}",
            &url,
        ],
    );
    assert_eq!(answer, "0123456789 200");
    // A planned redirect answers 302 with the location.
    bench.http_trouble(
        "/host/f",
        bench::fakes::http::Trouble::Redirect("https://elsewhere.example/f"),
    );
    let (_, answer) = run(
        &bench,
        "curl",
        &[
            "-sS",
            "--noproxy",
            "*",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code} %{redirect_url}",
            &url,
        ],
    );
    assert_eq!(answer, "302 https://elsewhere.example/f");
    // A slow body arrives whole, at about the rate asked for.
    let big: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(bench.www().join("host/big"), &big).unwrap();
    bench.http_trouble("/host/big", bench::fakes::http::Trouble::Slow(40_000));
    let began = std::time::Instant::now();
    let (_, size) = run(
        &bench,
        "curl",
        &[
            "-sS",
            "--noproxy",
            "*",
            "-o",
            "/dev/null",
            "-w",
            "%{size_download}",
            &format!("{}/host/big", bench.http_url().unwrap()),
        ],
    );
    assert_eq!(size, "20000");
    let took = began.elapsed();
    assert!(took >= std::time::Duration::from_millis(400), "{took:?}");
    // One that would take minutes ends as the trouble is cleared, whole.
    bench.http_trouble("/host/big", bench::fakes::http::Trouble::Slow(100));
    let mut slow = bench
        .command("curl")
        .args(["-sS", "--noproxy", "*", "-o"])
        .arg(bench.dir().join("slow"))
        .arg(format!("{}/host/big", bench.http_url().unwrap()))
        .spawn()
        .unwrap();
    let asked = || {
        let asked = bench.recorded(bench::Fake::Http);
        asked.iter().filter(|r| r["path"] == "/host/big").count() == 2
    };
    while !asked() {
        assert!(slow.try_wait().unwrap().is_none(), "curl ended");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    bench.http_clear_trouble("/host/big");
    assert!(slow.wait().unwrap().success());
    assert_eq!(std::fs::read(bench.dir().join("slow")).unwrap(), big);
    // Cleared, the path is served again.
    bench.http_clear_trouble("/host/f");
    let (_, body) = run(&bench, "curl", &["-sS", "--noproxy", "*", &url]);
    assert_eq!(body, "0123456789");
    bench.stop().unwrap();

    let off = start(&Options::new(Kind::X11).only(&[]));
    assert_eq!(off.http_url(), None);
    assert_eq!(off.var(bench::MIRROR_VAR), None);
    assert!(off.recorded(Fake::Http).is_empty());
    off.stop().unwrap();
}

#[test]
fn a_person_can_attach_by_vnc_to_either_kind() {
    for kind in KINDS {
        let bench = start(&Options::new(kind).only(&[]).vnc());
        let port = bench.vnc_port().expect("a VNC port");
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut banner = [0u8; 4];
        stream.read_exact(&mut banner).unwrap();
        assert_eq!(&banner, b"RFB ", "{kind:?}");
        drop(stream);
        bench.stop().unwrap();
    }
}

#[test]
fn a_person_can_attach_by_vnc_on_the_address_asked_for_in_either_kind() {
    for kind in KINDS {
        // A port that is free now, as a container that publishes one has it. Another test can
        // take it before the VNC server binds it, which then ends: another port is chosen.
        let (bench, port) = (0..5)
            .find_map(|_| {
                let port = std::net::TcpListener::bind(("127.0.0.1", 0))
                    .and_then(|l| l.local_addr())
                    .unwrap()
                    .port();
                // The loopback interface: a test serves no desktop beyond this machine.
                let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
                match Bench::start(&Options::new(kind).only(&[]).vnc_on(address)) {
                    Ok(bench) => Some((bench, port)),
                    Err(e) if e.to_string().contains("Address already in use") => None,
                    Err(e) => panic!("the Bench did not start: {e}"),
                }
            })
            .expect("a free port within five tries");
        assert_eq!(bench.vnc_port(), Some(port), "{kind:?}");
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut banner = [0u8; 4];
        stream.read_exact(&mut banner).unwrap();
        assert_eq!(&banner, b"RFB ", "{kind:?}");
        drop(stream);
        bench.stop().unwrap();
    }
}

#[test]
fn the_command_line_refuses_a_vnc_address_without_a_port() {
    let bin = env!("CARGO_BIN_EXE_ya-line-bench");
    for value in ["127.0.0.1:0", "somewhere", "5900"] {
        let out = Command::new(bin)
            .args(["run", "--kind", "x11", "--vnc-on", value, "--", "true"])
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(125), "{value}: {said}");
        assert!(
            said.contains("--vnc-on needs ADDRESS:PORT"),
            "{value}: {said}"
        );
    }
}

#[test]
fn the_command_line_prints_how_to_attach() {
    let bin = env!("CARGO_BIN_EXE_ya-line-bench");
    let out = Command::new(bin)
        .args(["run", "--kind", "x11", "--vnc", "--", "true"])
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Attach by VNC to 127.0.0.1 port"), "{text}");
    let status = Command::new(bin)
        .args(["run", "--kind", "sway", "--", "sh", "-c", "exit 5"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(5));
}

#[test]
fn teardown_stops_every_process_started_inside_and_removes_the_directory() {
    for kind in KINDS {
        let bench = start(&Options::new(kind));
        // A process that detaches from the command that started it, and one that also clears
        // its environment, so only its working directory says where it came from.
        let mut detached = Vec::new();
        for how in ["setsid", "env -i setsid"] {
            let (_, pid) = run(
                &bench,
                "sh",
                &["-c", &format!("{how} sleep 300 > /dev/null 2>&1 & echo $!")],
            );
            detached.push(pid.trim().parse::<u32>().unwrap());
        }
        let before = bench.processes();
        for pid in &detached {
            assert!(before.contains(pid), "{before:?} lacks {pid}");
        }
        let dir = bench.dir().to_owned();
        let teardown = bench.stop().unwrap();
        for pid in &detached {
            assert!(teardown.stopped.contains(pid), "{pid} was not stopped");
        }
        assert!(teardown.left.is_empty(), "left: {:?}", teardown.left);
        for pid in before {
            let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            let alive = state
                .rsplit_once(')')
                .and_then(|(_, r)| r.split_whitespace().next())
                .is_some_and(|s| s != "Z");
            assert!(!alive, "{pid} is still running");
        }
        assert!(!dir.exists());
    }
}

/// Runs `ya-line-bench` with `args` until the Bench is ready, as [`spawn`] does.
fn spawn_cli(args: &[&str], stdin: Stdio) -> (std::process::Child, std::path::PathBuf) {
    spawn(
        Command::new(env!("CARGO_BIN_EXE_ya-line-bench"))
            .args(args)
            .stdin(stdin),
    )
}

/// Runs `command`, a `ya-line-bench run`, its standard error read line by line until the Bench is
/// ready; returns the process and the Bench's directory.
fn spawn(command: &mut Command) -> (std::process::Child, std::path::PathBuf) {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut lines = std::io::BufReader::new(stderr).lines();
    let ready = lines
        .by_ref()
        .map_while(Result::ok)
        .find(|l| l.starts_with("Bench ready"))
        .expect("the Bench starts");
    // Keep reading so the program never blocks on a full pipe.
    std::thread::spawn(move || lines.for_each(drop));
    let dir = ready
        .split_once("directory=")
        .map(|(_, d)| std::path::PathBuf::from(d.trim()))
        .unwrap();
    (child, dir)
}

fn send(child: &std::process::Child, signal: rustix::process::Signal) {
    let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
    rustix::process::kill_process(pid, signal).unwrap();
}

fn wait_with_timeout(child: &mut std::process::Child) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "ya-line-bench did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The processes that carry the Bench's marker, whoever started them.
fn marked(dir: &std::path::Path) -> Vec<u32> {
    let id = dir
        .file_name()
        .unwrap()
        .to_string_lossy()
        .trim_start_matches("yb-")
        .to_owned();
    let marker = format!("{}={id}", bench::ID_VAR).into_bytes();
    std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| bench::procs::alive(*pid))
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/environ"))
                .is_ok_and(|env| env.split(|b| *b == 0).any(|e| e == marker.as_slice()))
        })
        .collect()
}

#[test]
fn an_interrupted_command_line_still_tears_its_bench_down() {
    for signal in [rustix::process::Signal::TERM, rustix::process::Signal::INT] {
        let (mut child, dir) = spawn_cli(
            &[
                "run",
                "--kind",
                "x11",
                "--",
                "sh",
                "-c",
                "setsid sleep 300 & sleep 60",
            ],
            Stdio::null(),
        );
        assert!(dir.exists());
        std::thread::sleep(Duration::from_millis(300));
        send(&child, signal);
        let status = wait_with_timeout(&mut child);
        // The command was ended by the signal passed on to it.
        assert_eq!(status.code(), Some(128 + signal.as_raw()), "{signal:?}");
        assert!(!dir.exists(), "{signal:?}: {} is left", dir.display());
        assert!(marked(&dir).is_empty(), "{signal:?}: {:?}", marked(&dir));
    }
}

#[test]
fn without_a_command_the_bench_waits_for_an_interrupt_even_without_input() {
    let (mut child, dir) = spawn_cli(&["run", "--kind", "x11", "--vnc"], Stdio::null());
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        child.try_wait().unwrap().is_none(),
        "it ended at the end of its input"
    );
    send(&child, rustix::process::Signal::TERM);
    assert_eq!(wait_with_timeout(&mut child).code(), Some(0));
    assert!(!dir.exists());
}

#[test]
fn the_command_runs_in_the_callers_directory() {
    let here = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ya-line-bench"))
        .args(["run", "--kind", "x11", "--", "pwd"])
        .current_dir(here.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        here.path().canonicalize().unwrap().display().to_string()
    );
}

#[test]
fn a_bench_left_behind_is_cleaned_up_by_the_next_one_and_by_the_command() {
    // A folder of their own for these Benches, so that no other test's Bench cleans them up first.
    let own = tempfile::tempdir().unwrap();
    let command = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ya-line-bench"));
        command.args(args).env("TMPDIR", own.path());
        command
    };
    let sleeping = || {
        let mut sleeping = command(&["run", "--kind", "x11", "--", "sleep", "300"]);
        spawn(sleeping.stdin(Stdio::null()))
    };
    for cleaner in [&["run", "--kind", "x11", "--", "true"][..], &["clean"]] {
        let (mut living, stays) = sleeping();
        let (mut killed, left) = sleeping();
        // Killed without a chance to tear down, as a killed test run would be.
        send(&killed, rustix::process::Signal::KILL);
        killed.wait().unwrap();
        assert!(left.exists());
        assert!(!marked(&left).is_empty());
        assert!(command(cleaner).output().unwrap().status.success());
        assert!(!left.exists(), "{} is left", left.display());
        assert!(marked(&left).is_empty(), "{:?}", marked(&left));
        // One whose program lives is no other's to clean up.
        assert!(stays.exists());
        send(&living, rustix::process::Signal::TERM);
        wait_with_timeout(&mut living);
        assert!(!stays.exists(), "{} is left", stays.display());
    }
}

#[test]
fn a_locale_the_host_lacks_can_be_added() {
    let mut bench = start(&Options::new(Kind::X11).only(&[]));
    bench.add_locale("ja_JP.UTF-8").unwrap();
    let out = bench
        .command("locale")
        .arg("charmap")
        .env("LC_ALL", "ja_JP.UTF-8")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "UTF-8");
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(bench.add_locale("not-a-locale").is_err());
    bench.stop().unwrap();
}

/// A client of the Bench's display: a managed window of class `probe`, and a red
/// override-redirect window that belongs to it.
fn probe_windows(bench: &Bench) -> (x11rb::rust_connection::RustConnection, u32, u32) {
    use x11rb::protocol::xproto::{AtomEnum, PropMode};
    use x11rb::wrapper::ConnectionExt as _;
    let (conn, screen_num) = x11rb::connect(Some(bench.display())).unwrap();
    let screen = &conn.setup().roots[screen_num];
    let pid_atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let make = |override_redirect: bool, colour: u32, (x, y, w, h): (i16, i16, u16, u16)| {
        let window = conn.generate_id().unwrap();
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            screen.root,
            x,
            y,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(colour)
                .override_redirect(u32::from(override_redirect)),
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"probe\0probe\0",
        )
        .unwrap();
        conn.change_property32(
            PropMode::REPLACE,
            window,
            pid_atom,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .unwrap();
        window
    };
    let managed = make(false, 0x00_80_80_80, (10, 10, 200, 100));
    let popup = make(true, 0x00_ff_00_00, (300, 300, 40, 30));
    conn.change_property32(
        PropMode::REPLACE,
        popup,
        AtomEnum::WM_TRANSIENT_FOR,
        AtomEnum::WINDOW,
        &[managed],
    )
    .unwrap();
    conn.map_window(managed).unwrap();
    conn.map_window(popup).unwrap();
    conn.flush().unwrap();
    (conn, managed, popup)
}

fn display_by_structure(kind: Kind) {
    let bench = start(&Options::new(kind).only(&[]));
    let (_conn, managed, popup) = probe_windows(&bench);
    let mut seen = Vec::new();
    eventually("both probe windows to be viewable", || {
        seen = bench
            .x11_windows()
            .unwrap()
            .into_iter()
            .filter(|w| w.class.as_deref() == Some("probe"))
            .collect();
        seen.len() == 2 && seen.iter().all(|w| w.viewable)
    });
    let find = |id: u32| seen.iter().find(|w| w.id == id).unwrap().clone();
    let (m, p) = (find(managed), find(popup));
    assert!(!m.override_redirect && m.transient_for.is_none(), "{m:?}");
    assert_eq!(m.pid, Some(std::process::id()));
    assert!(p.override_redirect, "{p:?}");
    assert_eq!(p.transient_for, Some(managed));
    assert_eq!((p.x, p.y, p.width, p.height), (300, 300, 40, 30));
    assert!(p.on_screen(bench.screen_size().unwrap()));
    // Viewable is not yet seen: i3 may frame the managed window after the popup mapped, and its
    // frame then covers the popup, whose covered pixels a read gets black. Raised, it shows.
    let mut last = Vec::new();
    eventually("the popup's pixels to be drawn", || {
        _conn
            .configure_window(
                popup,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )
            .unwrap();
        _conn.flush().unwrap();
        let pixels = bench.pixels(popup).unwrap();
        assert_eq!((pixels.width, pixels.height), (40, 30));
        last = pixels.rgb[..4].to_vec();
        pixels.rgb.iter().all(|px| *px == (0xff, 0, 0))
    });
    assert_eq!(last, vec![(0xff, 0, 0); 4]);
    bench.stop().unwrap();
}

#[test]
fn a_test_can_read_the_display_by_structure_in_either_kind() {
    for kind in KINDS {
        display_by_structure(kind);
    }
}
