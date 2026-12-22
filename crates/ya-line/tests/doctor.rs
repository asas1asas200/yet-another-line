//! `ya-line doctor` in Benches: each Host check passes in a Bench that has what it looks for and
//! fails for its intended reason in one made to lack it; the Environment checks before and after
//! Provisioning; and `ya-line provision` stopping at a failed blocker before it changes anything.
//! The checks that need another distribution's files run in containers (`doctor_containers.rs`).
//!
//! Needs the built Stand-in (`scripts/build-stand-in --here`), the pinned Runtime installed in
//! `target/test-runtime` (`scripts/fetch-test-assets`, then the provision tests or `ya-line runtime
//! update`), which `scripts/check` provides, and `rustc`, which builds ya-line's double of Wine.

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use bench::fakes::http::Trouble;
use bench::{Bench, Fake, Kind, Options};
use common::prepared::{self, Files};
use common::{Run, Silent, TestDirs, ya_line_binary};
use ya_line::doctor::XWAYLAND;
use ya_line::doctor::distro;
use ya_line::records::Record;
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

/// Every Host check's code.
const HOST: [&str; 18] = [
    "host/architecture",
    "host/c-library",
    "host/display",
    "host/xwayland",
    "host/origin-output",
    "host/libraries",
    "host/optional-libraries",
    "host/session-bus",
    "host/notifications",
    "host/tray",
    "host/input-method",
    "host/xim",
    "host/ibus-xim",
    "host/opener",
    "host/shared-folders",
    "host/scale",
    "host/fonts",
    "host/disk-space",
];

/// Every Environment check's code.
const ENVIRONMENT: [&str; 8] = [
    "environment/runtime",
    "environment/stamp",
    "environment/step",
    "environment/application",
    "environment/compatibility",
    "environment/compatibility-list",
    "environment/desktop-entry",
    "environment/locale",
];

/// The address the Stand-in's profile downloads its installer from.
const INSTALLER: &str = "stand-in.ya-line.invalid/stand-in-setup.exe";

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// The findings of one check.
fn findings<'a>(run: &'a Run, code: &str) -> Vec<&'a Record> {
    let found: Vec<&Record> = run
        .of_kind("check")
        .into_iter()
        .filter(|r| get(r, "code") == code)
        .collect();
    assert!(!found.is_empty(), "no finding of {code}:\n{}", run.stdout);
    found
}

/// The one finding of a check that has one.
fn finding<'a>(run: &'a Run, code: &str) -> &'a Record {
    let found = findings(run, code);
    assert_eq!(found.len(), 1, "{code}:\n{}", run.stdout);
    found[0]
}

/// Asserts a check's result, and that its finding says why.
fn assert_result(run: &Run, code: &str, result: &str, says: &str) {
    let record = finding(run, code);
    assert_eq!(get(record, "result"), result, "{code}:\n{}", run.stdout);
    assert!(
        get(record, "finding").contains(says),
        "{code} should say {says:?}:\n{}",
        run.stdout
    );
}

/// A ya-line root inside a Bench.
struct Fixture {
    bench: Bench,
    root: PathBuf,
}

impl Fixture {
    fn new(options: &Options) -> Self {
        let bench = Bench::start(options).expect("a Bench");
        let root = bench.dir().join("ya-line-root");
        common::acknowledge_notice(&root);
        Self { bench, root }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.bench.command(ya_line_binary());
        command
            .args(args)
            .env("YA_LINE_ROOT", &self.root)
            .env(ya_line::runtime::OVERLAY_VAR, common::runtime_overlay());
        command
    }

    fn run(&self, mut command: Command) -> Run {
        let run = Run::from(command.output().expect("ya-line runs"));
        run.assert_exit_matches_errors();
        run
    }

    fn doctor(&self) -> Run {
        self.run(self.command(&["doctor"]))
    }

    /// `ya-line doctor` without one variable of the Bench's environment.
    fn doctor_without(&self, variable: &str) -> Run {
        let mut command = self.command(&["doctor"]);
        command.env_remove(variable);
        self.run(command)
    }

    /// Serves what Provisioning downloads, shares the Managed runtimes of earlier runs, and makes
    /// sure the pinned Runtime is among them.
    fn ready_to_provision(&self) {
        common::fixture::serve_assets(&self.bench);
        common::stand_in::runtimes_from_store(&self.bench, &self.root);
        let update = self.run(self.command(&["runtime", "update"]));
        assert_eq!(update.status, 0, "{}", update.stdout);
    }

    /// Records an AppImage that ya-line was started from, whose menu entry Provisioning makes
    /// (`docs/desktop.md`).
    fn started_from_an_appimage(&self) {
        let image = self.bench.dir().join("ya-line.AppImage");
        fs::write(&image, "").expect("the AppImage");
        fs::create_dir_all(self.root.join("data")).expect("the data folder");
        let started_from = self.root.join("data/appimage.path");
        fs::write(started_from, image.as_os_str().as_encoded_bytes()).expect("where it is");
    }

    /// Serves the Stand-in's installer and chooses ya-line's double of Wine as the Runtime, as a
    /// user chooses a Wine at a path (`tests/assets/wine-double.rs`).
    fn ready_to_provision_on_double(&self) {
        common::fixture::serve_assets(&self.bench);
        let double = common::wine_double::runtime();
        let chosen = self.run(self.command(&["runtime", "use", double.to_str().expect("UTF-8")]));
        assert_eq!(chosen.status, 0, "{}", chosen.stdout);
    }
}

/// Each Host check passes in a Bench of either kind that has all it looks for, or is skipped where
/// it does not apply: the X display's on a Wayland session, which XWayland's covers, and
/// XWayland's elsewhere. A Bench runs no input method unless a test starts one
/// (`tests/input.rs`), so the input method's check says none runs, which is no blocker, and the
/// two that need one are skipped. The exit status is zero although the Environment is not made
/// ready yet: those findings are not blockers. The optional libraries are this machine's own, so
/// their result is not asserted here; a container test proves both of their results.
#[test]
fn every_host_check_passes_in_a_bench_that_has_what_it_looks_for() {
    for kind in [Kind::X11, Kind::Sway] {
        let f = Fixture::new(&Options::new(kind));
        let run = f.doctor();
        let skipped = match kind {
            Kind::X11 | Kind::Xfce | Kind::Kde => "host/xwayland",
            Kind::Sway | Kind::Gnome => "host/display",
        };
        for code in HOST {
            if code == "host/fonts" {
                // One finding for each language and one for the fonts kept from Wine; which
                // fonts there are is this machine's own, as tests/fonts.rs, which sets them,
                // proves both results.
                let languages = findings(&run, code);
                assert_eq!(
                    languages.len(),
                    ya_line::fonts::LANGUAGES.len() + 1,
                    "{}",
                    run.stdout
                );
                for record in languages {
                    let result = get(record, "result");
                    assert!(
                        matches!(result, "passed" | "failed"),
                        "{kind:?} {code}:\n{}",
                        run.stdout
                    );
                }
                continue;
            }
            if code == "host/shared-folders" {
                // A Bench's user has no user-directory settings: they name no folder but the Desktop
                // GLib takes as `$HOME/Desktop`, so each finding fails, as tests/folders.rs, which
                // writes them, shows otherwise. Each names places in the Prefix, never a Host path.
                for record in findings(&run, code) {
                    assert_eq!(
                        get(record, "result"),
                        "failed",
                        "{kind:?} {code}:\n{}",
                        run.stdout
                    );
                    assert!(
                        !get(record, "finding").contains('/'),
                        "{kind:?} {code}:\n{}",
                        run.stdout
                    );
                }
                continue;
            }
            let result = get(finding(&run, code), "result");
            match code {
                "host/optional-libraries" => assert!(
                    matches!(result, "passed" | "failed"),
                    "{kind:?} {code}:\n{}",
                    run.stdout
                ),
                // No input method runs in a Bench.
                "host/input-method" => {
                    assert_eq!(result, "failed", "{kind:?} {code}:\n{}", run.stdout)
                }
                // A guess from the X server's screens, or none from sway's headless output.
                "host/scale" => assert!(
                    matches!(result, "passed" | "unknown"),
                    "{kind:?} {code}:\n{}",
                    run.stdout
                ),
                "host/xim" | "host/ibus-xim" => {
                    assert_eq!(result, "skipped", "{kind:?} {code}:\n{}", run.stdout)
                }
                _ if code == skipped => {
                    assert_eq!(result, "skipped", "{kind:?} {code}:\n{}", run.stdout)
                }
                _ => assert_eq!(result, "passed", "{kind:?} {code}:\n{}", run.stdout),
            }
        }
        assert_eq!(run.status, 0, "{kind:?}:\n{}", run.stdout);
        assert!(run.error_codes().is_empty(), "{kind:?}:\n{}", run.stdout);
        // Every record has the fields a reader needs; only one that failed carries a remedy.
        for record in run.of_kind("check") {
            for key in ["code", "severity", "result", "finding"] {
                assert!(record.get(key).is_some(), "{key}: {record:?}");
            }
            assert!(
                matches!(get(record, "severity"), "blocker" | "warning" | "info"),
                "{record:?}"
            );
            assert_eq!(
                record.get("remedy").is_some(),
                get(record, "result") == "failed",
                "{record:?}"
            );
        }
        match kind {
            Kind::X11 | Kind::Xfce | Kind::Kde => {
                assert_result(&run, "host/xwayland", "skipped", "not a Wayland session");
            }
            Kind::Sway | Kind::Gnome => {
                assert_result(&run, "host/xwayland", "passed", "XWayland answers");
            }
        }
        assert_result(
            &run,
            "host/tray",
            "passed",
            "a StatusNotifierItem host and an XEmbed tray",
        );
        f.bench.stop().expect("the Bench stops");
    }
}

/// The architecture check reads what the system reports: a 32-bit personality reports i686.
#[test]
fn the_architecture_check_fails_on_a_system_that_reports_another_architecture() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[]));
    let mut command = f.bench.command("setarch");
    command
        .arg("i686")
        .arg(ya_line_binary())
        .arg("doctor")
        .env("YA_LINE_ROOT", &f.root);
    let run = f.run(command);
    assert_result(
        &run,
        "host/architecture",
        "failed",
        "this system reports i686",
    );
    assert_eq!(
        get(finding(&run, "host/architecture"), "severity"),
        "blocker"
    );
    assert!(
        run.error_codes().contains(&"host/architecture".to_owned()),
        "{}",
        run.stdout
    );
    assert_ne!(run.status, 0);
    f.bench.stop().expect("the Bench stops");
}

/// Without an X display, the display check fails, and so does `ya-line doctor`; an address where no
/// display answers fails it too.
#[test]
fn the_display_check_fails_without_a_display_that_answers() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[]));
    let run = f.doctor_without("DISPLAY");
    assert_result(&run, "host/display", "failed", "DISPLAY is not set");
    assert_eq!(run.error_codes(), ["host/display"], "{}", run.stdout);
    // Neither an output's place nor an XEmbed tray can be told without a display.
    assert_eq!(
        get(finding(&run, "host/origin-output"), "result"),
        "unknown"
    );
    let mut command = f.command(&["doctor"]);
    command.env("DISPLAY", ":4242");
    let run = f.run(command);
    assert_result(&run, "host/display", "failed", ":4242");
    assert_eq!(run.error_codes(), ["host/display"], "{}", run.stdout);
    f.bench.stop().expect("the Bench stops");
}

/// The run of a ya-line whose output the test read as it came.
fn run_of(status: std::process::ExitStatus, stdout: String) -> Run {
    Run::from(std::process::Output {
        status,
        stdout: stdout.into_bytes(),
        stderr: Vec::new(),
    })
}

/// How long after a probe's own limit, five seconds, ya-line may end on a busy machine: far less
/// than if it waited for the answer.
const NOT_WAITED_FOR: std::time::Duration = std::time::Duration::from_secs(60);

/// A display that takes the connection and never answers is reported as not answering within the
/// probe's limit, instead of holding `ya-line doctor`; and each check's record comes as soon as it
/// has run, before the one that waits.
#[test]
fn a_display_that_never_answers_is_reported_and_not_waited_for() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[]));
    let silent = Silent::display();
    let display = format!("127.0.0.1:{}", silent.port - 6000);
    let mut command = f.command(&["doctor"]);
    command
        .env("DISPLAY", &display)
        .stdout(std::process::Stdio::piped());
    let began = std::time::Instant::now();
    let mut child = command.spawn().expect("ya-line doctor starts");
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(
        child.stdout.take().expect("its output"),
    ));
    let first = lines.next().expect("a first line").expect("a line");
    let first_after = began.elapsed();
    assert!(first.contains("code=host/architecture"), "{first}");
    let rest: Vec<String> = lines.map(|l| l.expect("a line")).collect();
    let status = child.wait().expect("ya-line doctor ends");
    let took = began.elapsed();
    assert!(
        first_after + std::time::Duration::from_secs(3) < took
            && took >= std::time::Duration::from_secs(5),
        "the first record after {first_after:?}, the end after {took:?}"
    );
    assert!(took < NOT_WAITED_FOR, "{took:?}");
    let stdout = std::iter::once(first)
        .chain(rest)
        .collect::<Vec<_>>()
        .join("\n");
    let run = run_of(status, stdout);
    assert_result(
        &run,
        "host/display",
        "failed",
        &format!("the X display {display} did not answer within 5 seconds"),
    );
    assert_eq!(run.error_codes(), ["host/display"], "{}", run.stdout);
    run.assert_exit_matches_errors();
    f.bench.stop().expect("the Bench stops");
}

/// Provisioning stops on a display that never answers as soon as Doctor reports it, with its code.
#[test]
fn provisioning_stops_on_a_display_that_never_answers() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[]));
    let silent = Silent::display();
    let mut command = f.command(&["provision"]);
    command.env("DISPLAY", format!("127.0.0.1:{}", silent.port - 6000));
    let began = std::time::Instant::now();
    let provision = f.run(command);
    assert!(began.elapsed() < NOT_WAITED_FOR);
    assert_eq!(
        provision.error_codes(),
        ["host/display"],
        "{}",
        provision.stdout
    );
    f.bench.stop().expect("the Bench stops");
}

/// A bus that takes the connection and never answers is reported as such a display is.
#[test]
fn a_bus_that_never_answers_is_reported_and_not_waited_for() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[]));
    let socket = f.bench.dir().join("silent-bus");
    let _bus = Silent::bus(&socket);
    let mut command = f.command(&["doctor"]);
    command.env(
        "DBUS_SESSION_BUS_ADDRESS",
        format!("unix:path={}", socket.display()),
    );
    let began = std::time::Instant::now();
    let run = f.run(command);
    assert!(began.elapsed() < NOT_WAITED_FOR);
    assert_result(
        &run,
        "host/session-bus",
        "failed",
        "the session bus did not answer within 5 seconds",
    );
    f.bench.stop().expect("the Bench stops");
}

/// On a Wayland session without XWayland, the XWayland check fails and names the package for the
/// Host's distribution, with the command that installs it; the display's own check gives way to
/// it, so that the one failure has the one code that says what to install, in `ya-line doctor` and
/// when Provisioning stops.
#[test]
fn the_xwayland_check_fails_on_a_wayland_session_without_xwayland() {
    let f = Fixture::new(&Options::new(Kind::Sway).only(&[]));
    let run = f.doctor_without("DISPLAY");
    assert_result(
        &run,
        "host/xwayland",
        "failed",
        "a Wayland session without XWayland",
    );
    assert_eq!(get(finding(&run, "host/display"), "result"), "skipped");
    assert_eq!(run.error_codes(), ["host/xwayland"], "{}", run.stdout);
    let record = finding(&run, "host/xwayland");
    assert_eq!(get(record, "severity"), "blocker");
    // What the record names follows the Host's family, which this machine's release information
    // gives; every family's command when it cannot be told.
    let family = distro::host_family();
    let install = distro::install_line(family, &[XWAYLAND]);
    assert_eq!(get(record, "install"), install);
    match family {
        Some(family) => {
            assert_eq!(get(record, "family"), family.name());
            assert_eq!(get(record, "packages"), XWAYLAND.name(family));
        }
        None => assert_eq!(record.get("packages"), None),
    }
    for command in ["provision", "start"] {
        let mut stopped = f.command(&[command]);
        stopped.env_remove("DISPLAY");
        let stopped = f.run(stopped);
        assert_eq!(
            stopped.error_codes(),
            ["host/xwayland"],
            "{command}:\n{}",
            stopped.stdout
        );
        let error = stopped.first("error");
        assert!(
            get(error, "reason").ends_with(&format!("install with: {install}")),
            "{command}: {error:?}"
        );
        let checks = stopped.of_kind("check");
        assert_eq!(checks.len(), 1, "{command}:\n{}", stopped.stdout);
        assert_eq!(get(checks[0], "code"), "host/xwayland");
    }
    f.bench.stop().expect("the Bench stops");
}

/// With the only output moved away from the screen's origin, along either axis, the origin check
/// fails and names where the outputs are; moved back, it passes.
/// The origin check, on a sway whose outputs it moves: outputs that do not begin at the X screen's
/// origin are a warning on a Runtime of which ya-line cannot tell whether it places windows where
/// the outputs are, a Wine at a path, and pass on the recommended one, which does
/// (`monitor-layouts`). Two outputs that begin at the origin together, one at its left
/// edge and the other at its top edge, pass on any Runtime.
#[test]
fn the_origin_check_fails_when_the_outputs_begin_elsewhere_on_a_runtime_without_the_fix() {
    let f = Fixture::new(&Options::new(Kind::Sway).only(&[]));
    let outputs = || -> serde_json::Value {
        let outputs = f.bench.msg(&["-t", "get_outputs", "-r"]).expect("swaymsg");
        serde_json::from_slice(&outputs.stdout).expect("the outputs as JSON")
    };
    let name = outputs()[0]["name"]
        .as_str()
        .expect("an output's name")
        .to_owned();
    let place = |name: &str, x: &str, y: &str| {
        let moved = f
            .bench
            .msg(&["output", name, "pos", x, y])
            .expect("swaymsg");
        assert!(moved.status.success(), "{moved:?}");
    };
    let detail = |run: &Run| get(finding(run, "host/origin-output"), "finding").to_owned();

    // The recommended Runtime places windows where the outputs are.
    place(&name, "200", "0");
    let run = f.wait_for_doctor(|run| detail(run).contains("at 200,0"));
    assert_result(
        &run,
        "host/origin-output",
        "passed",
        "where the selected Runtime places windows",
    );

    // A Wine at a path: ya-line cannot tell, and warns.
    let double = common::wine_double::runtime();
    let chosen = f.run(f.command(&["runtime", "use", double.to_str().expect("UTF-8")]));
    assert_eq!(chosen.status, 0, "{}", chosen.stdout);
    for (x, y) in [("200", "0"), ("0", "100")] {
        place(&name, x, y);
        let run =
            f.wait_for_doctor(|run| get(finding(run, "host/origin-output"), "result") == "failed");
        assert_result(&run, "host/origin-output", "failed", &format!("at {x},{y}"));
        assert_eq!(
            get(finding(&run, "host/origin-output"), "severity"),
            "warning"
        );
        // A warning does not make the command fail.
        assert!(run.error_codes().is_empty(), "{}", run.stdout);
        place(&name, "0", "0");
        let run =
            f.wait_for_doctor(|run| get(finding(run, "host/origin-output"), "result") == "passed");
        assert_result(&run, "host/origin-output", "passed", "at 0,0");
    }

    // Two outputs, neither at the origin, that begin there together: the first lower down at the
    // left edge, the second beside it at the top edge.
    let made = f.bench.msg(&["create_output"]).expect("swaymsg");
    assert!(made.status.success(), "{made:?}");
    let all = outputs();
    let second = all
        .as_array()
        .expect("the outputs")
        .iter()
        .map(|o| o["name"].as_str().expect("an output's name"))
        .find(|n| *n != name)
        .expect("a second output")
        .to_owned();
    let width = all[0]["rect"]["width"].as_i64().expect("a width");
    place(&name, "0", "100");
    place(&second, &width.to_string(), "0");
    let run = f.wait_for_doctor(|run| detail(run).contains(&format!("at {width},0")));
    assert_result(&run, "host/origin-output", "passed", "begin at 0,0");
    f.bench.stop().expect("the Bench stops");
}

impl Fixture {
    /// Runs `ya-line doctor` until `done` holds for its result, for at most ten seconds: the X
    /// server learns of a compositor's change a moment after it is made.
    fn wait_for_doctor(&self, done: impl Fn(&Run) -> bool) -> Run {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let run = self.doctor();
            if done(&run) || std::time::Instant::now() >= deadline {
                return run;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

/// The session bus is found as D-Bus clients find it: through its address, else in the user's
/// runtime directory, where a systemd user bus is. Without either, or at an address where no bus
/// is, the check fails, as a warning, and what needs the bus cannot be told.
#[test]
fn the_session_bus_check_fails_without_a_bus() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[Fake::Notifications, Fake::XEmbed]));
    // The Bench's bus is in its runtime directory too, so a client without the address finds it.
    let run = f.doctor_without("DBUS_SESSION_BUS_ADDRESS");
    assert_result(
        &run,
        "host/session-bus",
        "passed",
        "the session bus answers",
    );
    assert_eq!(get(finding(&run, "host/notifications"), "result"), "passed");
    // With nothing in the runtime directory either, there is no bus.
    let empty = f.bench.dir().join("empty-runtime");
    std::fs::create_dir_all(&empty).expect("an empty directory");
    let mut command = f.command(&["doctor"]);
    command
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env("XDG_RUNTIME_DIR", &empty);
    let run = f.run(command);
    assert_eq!(
        get(finding(&run, "host/session-bus"), "result"),
        "failed",
        "{}",
        run.stdout
    );
    assert_eq!(
        get(finding(&run, "host/session-bus"), "severity"),
        "warning"
    );
    assert_eq!(
        get(finding(&run, "host/notifications"), "result"),
        "unknown"
    );
    // The XEmbed tray is on the display, not the bus.
    assert_result(&run, "host/tray", "passed", "an XEmbed tray");
    assert!(run.error_codes().is_empty(), "{}", run.stdout);
    let mut command = f.command(&["doctor"]);
    let nowhere = f.bench.dir().join("no-bus");
    command.env(
        "DBUS_SESSION_BUS_ADDRESS",
        format!("unix:path={}", nowhere.display()),
    );
    let run = f.run(command);
    assert_eq!(
        get(finding(&run, "host/session-bus"), "result"),
        "failed",
        "{}",
        run.stdout
    );
    f.bench.stop().expect("the Bench stops");
}

/// Without a notification service on the bus the notification check fails, as a warning, while
/// `notifications.mode` asks for Native notifications; the application's own Popups need none,
/// and the check is skipped then.
#[test]
fn the_notification_check_fails_without_a_notification_service() {
    let f = Fixture::new(&Options::new(Kind::X11).without(Fake::Notifications));
    let run = f.doctor();
    assert_result(
        &run,
        "host/notifications",
        "skipped",
        "nothing serves org.freedesktop.Notifications; only Native notifications need it",
    );
    let set = f.run(f.command(&["config", "set", "notifications.mode", "native"]));
    assert_eq!(set.status, 0, "{}", set.stdout);
    let run = f.doctor();
    assert_result(
        &run,
        "host/notifications",
        "failed",
        "nothing serves org.freedesktop.Notifications",
    );
    assert_eq!(
        get(finding(&run, "host/notifications"), "severity"),
        "warning"
    );
    assert_eq!(get(finding(&run, "host/session-bus"), "result"), "passed");
    assert!(run.error_codes().is_empty(), "{}", run.stdout);
    // A service the bus starts when it is called counts, and is not started by looking.
    let services = f.bench.dir().join("dbus-services");
    let marker = f.bench.dir().join("notification-service-started");
    std::fs::write(
        services.join("org.freedesktop.Notifications.service"),
        format!(
            "[D-BUS Service]\nName=org.freedesktop.Notifications\nExec=/bin/touch {}\n",
            marker.display()
        ),
    )
    .expect("a service file");
    let reload = f
        .bench
        .command("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--dest=org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.ReloadConfig",
        ])
        .output()
        .expect("dbus-send runs");
    assert!(reload.status.success(), "{reload:?}");
    let run = f.doctor();
    assert_result(
        &run,
        "host/notifications",
        "passed",
        "org.freedesktop.Notifications is started on demand",
    );
    assert!(!marker.exists(), "looking started the service");
    f.bench.stop().expect("the Bench stops");
}

/// Without a tray of either kind the tray check fails, as information. With either kind alone it
/// passes and names that kind, except a StatusNotifierItem host while the Tray bridge, through
/// which the icon shows there, is switched off; a Tray bridge that holds the XEmbed tray
/// selection meanwhile is no tray of the Host's either.
#[test]
fn the_tray_check_fails_without_a_tray_of_either_kind() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[Fake::Notifications]));
    let run = f.doctor();
    assert_result(
        &run,
        "host/tray",
        "failed",
        "neither a StatusNotifierItem host nor an XEmbed tray",
    );
    assert_eq!(get(finding(&run, "host/tray"), "severity"), "info");
    assert!(run.error_codes().is_empty(), "{}", run.stdout);

    // A watcher no host has registered with shows nothing either.
    let mut f = f;
    f.bench
        .start_sni_without_host()
        .expect("a watcher without a host");
    let run = f.doctor();
    assert_result(
        &run,
        "host/tray",
        "failed",
        "a StatusNotifierItem watcher without a host",
    );
    f.bench.stop().expect("the Bench stops");
    for (fake, says) in [
        (Fake::Sni, "a StatusNotifierItem host"),
        (Fake::XEmbed, "an XEmbed tray"),
    ] {
        let f = Fixture::new(&Options::new(Kind::X11).only(&[fake]));
        let run = f.doctor();
        assert_result(&run, "host/tray", "passed", says);
        assert!(!get(finding(&run, "host/tray"), "finding").contains(" and "));
        if fake == Fake::Sni {
            let set = f.run(f.command(&["config", "set", "tray.bridge", "false"]));
            assert_eq!(set.status, 0, "{}", set.stdout);
            let run = f.doctor();
            assert_result(&run, "host/tray", "failed", "is switched off (tray.bridge)");
            // A Tray bridge, which holds the selection while a host shows items, is no XEmbed
            // tray of the Host's.
            let bridge = ya_line::tray::Bridge::start(ya_line::tray::Options {
                display: Some(f.bench.display().to_owned()),
                bus: Some(f.bench.bus().to_owned()),
                id: "ya-line-stand-in".into(),
                title: "Stand-in".into(),
                accept: Box::new(|_| false),
                take_over: false,
                environment: "default".into(),
                menu: Vec::new(),
                events: None,
                looks: None,
            })
            .expect("a Tray bridge");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !bridge.state().manager {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the bridge did not take the selection: {:?}",
                    bridge.state()
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let run = f.doctor();
            assert_result(&run, "host/tray", "failed", "is switched off (tray.bridge)");
            bridge.stop();
        }
        f.bench.stop().expect("the Bench stops");
    }
}

/// Before Provisioning every Environment check says what is missing.
#[test]
fn before_provisioning_the_environment_checks_say_what_is_missing() {
    let f = Fixture::new(&Options::new(Kind::X11));
    // An empty root: not even the Runtime is there.
    let empty = f.doctor();
    assert_eq!(empty.status, 0, "{}", empty.stdout);
    assert_result(&empty, "environment/runtime", "failed", "is not there");
    let runtime_step = findings(&empty, "environment/step")
        .into_iter()
        .find(|r| get(r, "step") == "runtime")
        .expect("the Runtime's step");
    assert_eq!(get(runtime_step, "result"), "failed", "{}", empty.stdout);
    // With a Runtime, only the Prefix and the application are missing, and the menu entry of the
    // AppImage ya-line was started from. Nothing here is what Wine does, so ya-line's double of Wine
    // is enough.
    f.ready_to_provision_on_double();
    f.started_from_an_appimage();
    let before = f.doctor();
    assert_eq!(before.status, 0, "{}", before.stdout);
    assert_result(
        &before,
        "environment/runtime",
        "passed",
        "answers with Wine 11.21",
    );
    assert_result(&before, "environment/stamp", "failed", "no stamp");
    assert_eq!(
        get(finding(&before, "environment/stamp"), "stamp"),
        "unknown"
    );
    // Before Provisioning every step of the Stand-in's profile is needed, in the order Provisioning
    // applies them, but the Runtime's, and the one that is for a fix of ya-line's, which it does not
    // take a Wine at a path to have. The pinned Runtime has them all, and the first Provisioning on
    // it applies every step (`tests/provision.rs`). Whether a font is to be downloaded, this
    // machine's fonts say (`tests/fonts.rs`).
    let fonts = |step: &str| step == "font-downloads";
    let steps: Vec<(&str, &str)> = findings(&before, "environment/step")
        .iter()
        .map(|r| (get(r, "step"), get(r, "result")))
        .filter(|(step, _)| !fonts(step))
        .collect();
    let profile = ya_line::profile::Profile::built_in("stand-in").expect("the Stand-in's profile");
    let expected: Vec<(&str, &str)> = ya_line::provision::steps(&profile)
        .iter()
        .map(|step| step.id())
        .filter(|step| !fonts(step))
        .map(|step| match step {
            "runtime" | "winrt-classes" => (step, "passed"),
            _ => (step, "failed"),
        })
        .collect();
    assert_eq!(steps, expected, "{}", before.stdout);
    assert_result(
        &before,
        "environment/application",
        "failed",
        "is not installed",
    );
    assert_eq!(
        get(finding(&before, "environment/application"), "profile"),
        "stand-in"
    );
    // Nothing is installed for the Compatibility list to judge; the list is the one ya-line
    // carries, and Doctor fetches nothing.
    assert_result(
        &before,
        "environment/compatibility",
        "skipped",
        "is not installed",
    );
    assert_result(
        &before,
        "environment/compatibility-list",
        "passed",
        "the one this ya-line carries",
    );
}

/// After Provisioning each Environment check passes, with the Runtime's version, the stamp's
/// state, each step and the application's version. The Environment is the prepared one
/// (`docs/checks.md`), which this Provisioning makes ready.
#[test]
fn after_provisioning_every_environment_check_passes() {
    let f = Fixture::new(&Options::new(Kind::X11));
    f.ready_to_provision();
    f.started_from_an_appimage();
    if !prepared::fresh_forced() {
        let data = f.root.join("data");
        prepared::restore(&prepared::store(), &f.bench, &data, Files::Shared);
    }
    let provision = f.run(f.command(&["provision"]));
    assert_eq!(provision.status, 0, "{}", provision.stdout);
    // The blockers passed, so Provisioning printed no check record.
    assert!(
        provision.of_kind("check").is_empty(),
        "{}",
        provision.stdout
    );

    let after = f.doctor();
    assert_eq!(after.status, 0, "{}", after.stdout);
    for code in ENVIRONMENT {
        for record in findings(&after, code) {
            assert_eq!(get(record, "result"), "passed", "{code}:\n{}", after.stdout);
        }
    }
    assert_eq!(get(finding(&after, "environment/stamp"), "stamp"), "fresh");
    // One finding for each Provisioning step of the Stand-in's profile.
    let profile = ya_line::profile::Profile::built_in("stand-in").expect("the Stand-in's profile");
    assert_eq!(
        findings(&after, "environment/step").len(),
        ya_line::provision::steps(&profile).len()
    );
    // The list this ya-line carries knows the Stand-in's version on the pinned Runtime.
    let judged = finding(&after, "environment/compatibility");
    let pin = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    assert_eq!(
        (
            get(judged, "status"),
            get(judged, "runtime"),
            get(judged, "version")
        ),
        ("works", pin.recommended.as_str(), "1.0.0"),
        "{}",
        after.stdout
    );
    assert_eq!(
        get(finding(&after, "environment/compatibility-list"), "source"),
        "built-in"
    );
    let application = finding(&after, "environment/application");
    assert!(!get(application, "version").is_empty(), "{application:?}");
    assert!(
        get(application, "finding").contains(get(application, "version")),
        "{application:?}"
    );
    // Once everything is there, Provisioning needs no more space.
    assert_result(&after, "host/disk-space", "passed", "needs no more space");
    // An install that left the application's files without being recorded as complete is not
    // taken for an installed application: Doctor sees it as Provisioning does.
    std::fs::remove_file(f.root.join("data/environments/default/installed.toml"))
        .expect("the record of the install");
    let interrupted = f.doctor();
    assert_result(
        &interrupted,
        "environment/application",
        "failed",
        "no install of Stand-in is recorded as complete",
    );
    let step = findings(&interrupted, "environment/step")
        .into_iter()
        .find(|r| get(r, "step") == "application")
        .expect("the application's step");
    assert_eq!(get(step, "result"), "failed");
    assert!(
        !get(finding(&interrupted, "host/disk-space"), "finding").contains("needs no more space"),
        "{}",
        interrupted.stdout
    );
    f.bench.stop().expect("the Bench stops");
}

/// A blocker that fails stops `ya-line provision` with its code and its check record, before
/// anything is downloaded or installed; and so `ya-line start`, which provisions first.
#[test]
fn provision_stops_at_a_failed_blocker_before_it_changes_anything() {
    let f = Fixture::new(&Options::new(Kind::X11));
    for command in ["provision", "start"] {
        let mut run = f.command(&[command]);
        run.env_remove("DISPLAY");
        let run = f.run(run);
        assert_eq!(
            run.error_codes(),
            ["host/display"],
            "{command}:\n{}",
            run.stdout
        );
        let checks = run.of_kind("check");
        assert_eq!(
            checks.len(),
            1,
            "{command}: only the failed blocker:\n{}",
            run.stdout
        );
        assert_eq!(get(checks[0], "code"), "host/display");
        assert_eq!(get(checks[0], "result"), "failed");
        assert!(!get(checks[0], "remedy").is_empty());
        assert!(run.of_kind("step").is_empty(), "{command}:\n{}", run.stdout);
        assert!(
            run.of_kind("progress").is_empty(),
            "{command}:\n{}",
            run.stdout
        );
        // Nothing was downloaded or made but the lock it held: no Runtime, no download, no
        // Prefix.
        for dir in [
            "data/runtimes",
            "cache/downloads",
            "data/environments/default/prefix",
        ] {
            assert!(!f.root.join(dir).exists(), "{command}: {dir} was made");
        }
    }
    f.bench.stop().expect("the Bench stops");
}

/// What an interrupted run left half made is gone by the time a blocker stops `ya-line provision`,
/// so that it does not count as used disk space. A Runtime's stays while another run installs one,
/// which nothing waits for.
#[test]
fn what_an_interrupted_run_left_goes_before_the_blockers_look() {
    let dirs = TestDirs::new();
    // No process has an id above 2^22.
    let [prefix, draft, installer, runtime] = [
        "data/environments/default/prefix.partial-4194305",
        "data/environments/default/installed.toml.4194305",
        "cache/downloads/stand-in/setup.exe.part-4194305",
        "data/runtimes/.partial-wine-4194305",
    ]
    .map(|left| dirs.root().join(left));
    for folder in [&prefix, &runtime] {
        fs::create_dir_all(folder).expect("a folder half made");
    }
    for file in [&draft, &installer] {
        fs::create_dir_all(file.parent().expect("a folder")).expect("its folder");
        fs::write(file, "half").expect("a file half written");
    }
    let provision = || {
        let run = dirs.run(&["provision", "--acknowledge"]);
        assert_eq!(run.error_codes(), ["host/display"], "{}", run.stdout);
        [&prefix, &draft, &installer, &runtime].map(|left| left.exists())
    };
    let installing = fs::File::create(dirs.root().join("data/runtimes/.lock")).expect("the lock");
    installing.lock().expect("held as by another install");
    assert_eq!(provision(), [false, false, false, true]);
    drop(installing);
    assert_eq!(provision(), [false; 4]);
}

/// A configuration ya-line cannot read leaves what Provisioning needs unknown, so the disk check
/// says so instead of guessing, and Provisioning fails with the configuration's own code.
#[test]
fn a_configuration_ya_line_cannot_read_leaves_the_disk_check_unknown() {
    let f = Fixture::new(&Options::new(Kind::X11).only(&[]));
    std::fs::create_dir_all(f.root.join("config")).expect("the configuration directory");
    std::fs::write(
        f.root.join("config/config.toml"),
        "schema = 1\n[general\nlanguage = \"en\"\n",
    )
    .expect("a configuration");
    let run = f.doctor();
    assert_result(
        &run,
        "host/disk-space",
        "unknown",
        "what Provisioning needs cannot be told",
    );
    assert!(run.error_codes().is_empty(), "{}", run.stdout);
    let provision = f.run(f.command(&["provision"]));
    assert_eq!(
        provision.error_codes(),
        ["config/unreadable"],
        "{}",
        provision.stdout
    );
    f.bench.stop().expect("the Bench stops");
}

/// The blockers look once Provisioning holds the Environment's lock: a run that waits for another
/// one sees what that one leaves, not what it is still making. Here the second run, without a
/// display, reports the wait and fails only once the first has ended.
///
/// On ya-line's double of Wine: the lock, the wait and the blockers are ya-line's, and
/// the first run only has to hold the lock while it downloads the installer.
#[test]
fn the_blockers_look_once_the_provisioning_lock_is_held() {
    let f = Fixture::new(&Options::new(Kind::X11));
    f.ready_to_provision_on_double();
    // The installer comes so slowly that the first run holds the lock until the second waits.
    let installer = format!("/{INSTALLER}");
    f.bench.http_trouble(&installer, Trouble::Slow(1_000));
    let mut first = f.command(&["provision"]);
    first
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut first = first.spawn().expect("the first run starts");
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(
        first.stdout.take().expect("its output"),
    ));
    // Once it applies the application's step, it holds the lock.
    for line in lines.by_ref() {
        let line = line.expect("a line");
        if line.contains("id=application") && line.contains("state=applying") {
            break;
        }
    }
    let mut second = f.command(&["provision"]);
    second
        .env_remove("DISPLAY")
        .stdout(std::process::Stdio::piped());
    let mut second = second.spawn().expect("the second run starts");
    let mut said = std::io::BufRead::lines(std::io::BufReader::new(
        second.stdout.take().expect("its output"),
    ))
    .map(|l| l.expect("a line"));
    let mut stdout = said.next().expect("the second run says something");
    assert!(stdout.contains("step=wait"), "it did not wait: {stdout}");
    f.bench.http_clear_trouble(&installer);
    let second = std::thread::spawn(move || {
        for line in said {
            stdout.push('\n');
            stdout.push_str(&line);
        }
        let ended = second.wait().expect("the second run ends");
        (stdout, ended, std::time::Instant::now())
    });
    let rest: Vec<String> = lines.map(|l| l.expect("a line")).collect();
    let status = first.wait().expect("the first run ends");
    let first_ended = std::time::Instant::now();
    assert!(status.success(), "{}", rest.join("\n"));
    let (stdout, ended, second_ended) = second.join().expect("the second run's thread");
    let second = run_of(ended, stdout);
    second.assert_exit_matches_errors();
    assert_eq!(second.error_codes(), ["host/display"], "{}", second.stdout);
    assert!(
        second_ended >= first_ended,
        "the second run ended before the first:\n{}",
        second.stdout
    );
    let kinds: Vec<&str> = second.records.iter().map(|r| r.kind()).collect();
    let waited = kinds.iter().position(|k| *k == "progress");
    let checked = kinds.iter().position(|k| *k == "check");
    assert!(
        matches!((waited, checked), (Some(w), Some(c)) if w < c),
        "it reports the wait, then the check: {kinds:?}"
    );
    f.bench.stop().expect("the Bench stops");
}

/// `ya-line doctor --markdown` prints the documentation the repository keeps, without running
/// checks.
#[test]
fn the_markdown_documentation_lists_every_check() {
    let run = Run::from(
        Command::new(ya_line_binary())
            .args(["doctor", "--markdown"])
            .env_remove("DISPLAY")
            .output()
            .expect("ya-line runs"),
    );
    assert_eq!(run.status, 0);
    let documented =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/doctor.md"))
            .expect("docs/doctor.md");
    assert!(
        run.stdout == documented,
        "docs/doctor.md is out of date: run `cargo run -q -p ya-line -- doctor --markdown > docs/doctor.md`"
    );
    for code in HOST.iter().chain(&ENVIRONMENT) {
        assert!(run.stdout.contains(&format!("## `{code}`")), "{code}");
    }
}

/// The family whose packages a package manager installs.
fn family_of_manager(manager: &str) -> Option<distro::Family> {
    match manager {
        "apt" => Some(distro::Family::Debian),
        "dnf" => Some(distro::Family::Fedora),
        "pacman" => Some(distro::Family::Arch),
        "zypper" => Some(distro::Family::Suse),
        _ => None,
    }
}

/// What the desktop images add for ya-line beyond a default desktop installation
/// (`container/desktop/images`) is what a user's machine can lack: Doctor's remedies name each.
#[test]
fn doctors_remedies_name_everything_the_desktop_images_add_for_ya_line() {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../container/desktop/images");
    let text = fs::read_to_string(&list).expect("container/desktop/images");
    let mut managers = 0;
    for line in text.lines() {
        let words: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        let Some((&"ya-line", rest)) = words.split_first() else {
            continue;
        };
        let (manager, packages) = rest.split_first().expect("a package manager");
        let family = family_of_manager(manager)
            .unwrap_or_else(|| panic!("no family installs with {manager}"));
        managers += 1;
        for package in packages {
            assert!(
                ya_line::doctor::CHECKS
                    .iter()
                    .any(|check| { check.packages.iter().any(|p| p.name(family) == *package) }),
                "the images add {package} ({manager}) for ya-line, and no remedy of Doctor names it"
            );
        }
    }
    assert!(managers > 0, "the list names what it adds for ya-line");
}
