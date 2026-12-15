//! The Tray bridge under the Supervisor (ticket 17), and the Unread indicator it observes (ticket
//! 18), with the Stand-in on the Managed runtime in both Bench kinds, one Bench each, through the
//! desktops a user may have, one after the other:
//!
//! - A StatusNotifierItem host only: the Supervisor presents exactly one item, under the
//!   application's name and the profile's id, whose picture follows the application's tray icon.
//!   Activating it hides the application when it is shown and shows it when hidden; its menu
//!   offers Show, Open yal and Quit, in English. Show shows the application; when the panel
//!   starts again the item comes back; Open yal runs the AppImage yal was started from; Quit ends
//!   the Session as `yal stop` does, and the item goes with it. `yal status` says
//!   `tray=statusnotifier`. The Unread indicator follows the icon's state: `unread=yes` within a
//!   second of the Stand-in's icon showing its unread state, the item asking for attention
//!   meanwhile, and `unread=no` within a second of the idle state; the host is told of each
//!   change of status. An icon no rule of the profile knows makes it `unknown`, and the session
//!   log says once in the Session that its state is unrecognised, with nothing of the picture; its
//!   status records leave the indicator out.
//! - An XEmbed tray as well, and Japanese as the Launcher window's language: the icon docks in the
//!   XEmbed tray and no item is presented, `tray=xembed`; the bridge does not observe an icon in
//!   another tray, and `unread=unknown`, whatever the icon shows. A tray that starts again at
//!   once gets
//!   the selection back, though it would not take it from an owner. When the tray goes, the item
//!   comes, with its menu in Japanese, asking for attention from the start for an icon that shows
//!   its unread state; when a tray takes the selection back, the icon docks there, the item goes,
//!   and `unread=unknown` again.
//! - No StatusNotifierItem host: when the XEmbed tray goes, the bridge leaves the selection free
//!   for good, and a tray that starts later gets it.
//! - No tray of either kind: `tray=none`, `unread=unknown`, and Doctor lists the tray as
//!   information with a remedy.
//! - The Tray bridge switched off, with a StatusNotifierItem host: no item, `tray=none`,
//!   `unread=unknown`.
//!
//! Wine's stand-alone tray window shows at no point: Provisioning switched it off.
//!
//! Needs the built Stand-in (`scripts/build-stand-in --here`) and the pinned Runtime's archive
//! (`scripts/fetch-test-assets`); `scripts/check` provides both.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use bench::{Bench, Fake, Kind, Options};
use common::stand_in::{SOON, assets, built, eventually, finish, target_dir};
use common::tray::{Watch, items, picture_state, registrations, signals, snapshot};
use common::{Run, write_program};
use serde_json::Value;
use yal::profile::Profile;
use yal::records::Record;
use yal::registry::{Hive, Value as RegistryValue};
use yal::runtime::manifest::{BUILT_IN, Manifest};

/// The address the Stand-in's profile downloads its installer from.
const INSTALLER: &str = "stand-in.yal.invalid/stand-in-setup.exe";
/// How long a command that may provision may take.
const LONG: Duration = Duration::from_secs(300);
/// The item's title and id: the application's name and the profile's identifier.
const TITLE: &str = "Stand-in";
const ID: &str = "yal-stand-in";
/// The menu, in English and in Japanese.
const MENU: [&str; 3] = ["Show Stand-in", "Open yal", "Quit Stand-in"];
const MENU_JA: [&str; 3] = ["Stand-in を表示", "yal を開く", "Stand-in を終了"];
/// How long nothing is given to happen before it counts as not happening.
const QUIET: Duration = Duration::from_secs(3);
/// How long the bridge leaves a selection a tray let go to that tray.
const GRACE: Duration = Duration::from_secs(2);
/// How soon `yal status` reports the Unread indicator of a new icon state.
const UNREAD_LIMIT: Duration = Duration::from_secs(1);

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// A Bench that serves the pinned Runtime and the Stand-in's installer, with a yal root inside.
struct Fixture {
    bench: Bench,
    root: PathBuf,
    profile: Profile,
}

impl Fixture {
    fn new(kind: Kind) -> Self {
        let bench = Bench::start(&Options::new(kind)).expect("a Bench");
        let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
        let pin = manifest.recommended();
        let archive = assets().join(pin.url.rsplit('/').next().expect("a file name"));
        assert!(
            archive.is_file(),
            "{} is missing: run scripts/fetch-test-assets",
            archive.display()
        );
        let served = bench.www().join(pin.url.trim_start_matches("https://"));
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        std::os::unix::fs::symlink(&archive, &served).expect("the archive is served");
        let installer = bench.www().join(INSTALLER);
        fs::create_dir_all(installer.parent().expect("a directory")).expect("www directories");
        fs::copy(built("stand-in-setup.exe"), &installer).expect("the installer is served");
        let root = bench.dir().join("yal-root");
        // The Managed runtimes of earlier runs, so that this test does not unpack one again.
        let shared = target_dir().join("test-runtime/data/runtimes");
        fs::create_dir_all(&shared).expect("the shared runtimes");
        fs::create_dir_all(root.join("data")).expect("the data directory");
        std::os::unix::fs::symlink(&shared, root.join("data/runtimes")).expect("linked");
        Self {
            bench,
            root,
            profile: Profile::built_in("stand-in").expect("the Stand-in's profile"),
        }
    }

    fn yal(&self, args: &[&str]) -> Run {
        let mut command: Command = self.bench.command(common::yal_binary());
        command.args(args).env("YAL_ROOT", &self.root);
        let finished = finish(command, LONG);
        Run::from(Output {
            status: finished.status,
            stdout: finished.stdout.into_bytes(),
            stderr: Vec::new(),
        })
    }

    /// Runs a command that must succeed.
    fn succeed(&self, args: &[&str]) -> Run {
        let run = self.yal(args);
        assert_eq!(run.status, 0, "yal {}:\n{}", args.join(" "), run.stdout);
        run
    }

    fn status(&self) -> Record {
        self.yal(&["status"]).first("status").clone()
    }

    /// Waits until `yal status` reports `key=value`.
    fn status_until(&self, key: &str, value: &str) -> Record {
        let deadline = Instant::now() + SOON;
        loop {
            let status = self.status();
            if get(&status, key) == value {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "yal status did not report {key}={value} within {SOON:?}; it reported {}",
                status.to_line()
            );
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// Waits until `yal status` reports `key=value`, at most `limit`, and gives how long it took.
    fn status_within(&self, key: &str, value: &str, limit: Duration) -> Duration {
        let start = Instant::now();
        loop {
            let status = self.status();
            if get(&status, key) == value {
                let took = start.elapsed();
                assert!(
                    took < limit,
                    "yal status reported {key}={value} only after {took:?}, later than {limit:?}"
                );
                return took;
            }
            assert!(
                start.elapsed() < limit,
                "yal status did not report {key}={value} within {limit:?}; it reported {}",
                status.to_line()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn prefix(&self) -> PathBuf {
        self.root.join("data/environments/default/prefix")
    }

    fn members(&self) -> Vec<u32> {
        yal::procs::members(&self.prefix())
            .iter()
            .map(|p| p.pid)
            .collect()
    }

    /// The session log as it is now.
    fn log(&self) -> String {
        fs::read_to_string(self.root.join("state/logs/default/session.log")).unwrap_or_default()
    }

    /// Asks the Stand-in one command on a connection of its own; it must succeed.
    fn ask(&self, command: &str) -> Value {
        let port_file = eventually("the Stand-in's control port", || {
            let users = self.prefix().join("drive_c/users");
            fs::read_dir(users)
                .ok()?
                .filter_map(Result::ok)
                .map(|u| u.path().join("AppData/Local/YalStandIn/control.port"))
                .find(|p| p.is_file())
        });
        let port: u16 = fs::read_to_string(port_file)
            .expect("the port")
            .trim()
            .parse()
            .expect("a port number");
        let stream = eventually("the control interface to answer", || {
            TcpStream::connect(("127.0.0.1", port)).ok()
        });
        stream.set_read_timeout(Some(SOON)).expect("a timeout");
        let mut writer = stream.try_clone().expect("a second handle");
        writeln!(writer, "{command}").expect("sent");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .expect("an answer");
        let answer: Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(answer["ok"], true, "{command}: {answer}");
        answer
    }

    /// Whether the Stand-in's main window is `shown` or `hidden`.
    fn main(&self) -> String {
        self.ask("state")["main"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    /// Waits until the Stand-in's main window is `state`, and `yal status` agrees.
    fn main_until(&self, state: &str) {
        eventually(&format!("the main window to be {state}"), || {
            (self.main() == state).then_some(())
        });
        self.status_until("windows.main", if state == "shown" { "1" } else { "0" });
    }

    /// Waits until the StatusNotifierItem host has exactly one item, read, whose picture shows
    /// `state` by the Stand-in's tray rules, and gives the item and its snapshot.
    fn one_item(&self, state: &str) -> (String, Value) {
        let deadline = Instant::now() + SOON;
        loop {
            let items = items(&self.bench);
            if let [item] = items.as_slice()
                && let Some(snapshot) = snapshot(&self.bench, item)
                && picture_state(&self.profile, &snapshot).as_deref() == Some(state)
            {
                return (item.clone(), snapshot);
            }
            assert!(
                Instant::now() < deadline,
                "the StatusNotifierItem host did not show one item in state {state} within \
                 {SOON:?}; its items: {items:?}; the session log:\n{}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Waits until the StatusNotifierItem host has exactly one item, read, whose picture no rule
    /// of the Stand-in's profile knows, and gives the item and its snapshot.
    fn one_item_unknown(&self) -> (String, Value) {
        eventually("one item whose picture no rule knows", || {
            let items = items(&self.bench);
            let [item] = items.as_slice() else {
                return None;
            };
            let snapshot = snapshot(&self.bench, item)?;
            let pictured = !snapshot["icon"].as_array().is_none_or(Vec::is_empty);
            (pictured && picture_state(&self.profile, &snapshot).is_none())
                .then(|| (item.clone(), snapshot))
        })
    }

    /// Fails if the StatusNotifierItem host gets an item within [`QUIET`].
    fn no_item(&self, why: &str) {
        let until = Instant::now() + QUIET;
        while Instant::now() < until {
            assert!(
                items(&self.bench).is_empty(),
                "{why}, yet the StatusNotifierItem host has {:?}; the session log:\n{}",
                items(&self.bench),
                self.log()
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The windows the XEmbed tray docked whose process is one of the Session's, in order.
    fn docked(&self) -> Vec<u64> {
        let members = self.members();
        self.bench
            .recorded(Fake::XEmbed)
            .into_iter()
            .filter(|e| e["event"] == "dock")
            .filter(|e| {
                e["pid"]
                    .as_u64()
                    .is_some_and(|pid| members.iter().any(|m| u64::from(*m) == pid))
            })
            .filter_map(|e| e["window"].as_u64())
            .collect()
    }
}

fn labels(snapshot: &Value) -> Vec<String> {
    snapshot["menu_labels"]
        .as_array()
        .map(|labels| {
            labels
                .iter()
                .filter_map(|l| l.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The `check` record of `code` in a run of `yal doctor`.
fn check<'a>(run: &'a Run, code: &str) -> &'a Record {
    run.of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == code)
        .unwrap_or_else(|| panic!("no {code} check in:\n{}", run.stdout))
}

fn exercise(kind: Kind) {
    let mut f = Fixture::new(kind);
    let watch = Watch::start(&f.bench);

    // A StatusNotifierItem host only.
    f.bench.stop_xembed();
    // The AppImage yal was started from, as its start notes it: here a program that says it ran.
    let opened = f.bench.dir().join("launcher-opened");
    let appimage = f.bench.dir().join("yal-x86_64.AppImage");
    write_program(
        &appimage,
        format!("#!/bin/sh\necho opened >> '{}'\n", opened.display()).as_bytes(),
    );
    fs::write(
        yal::appimage::record_path(
            &yal::paths::Paths::from_lookup(|name| (name == "YAL_ROOT").then(|| f.root.clone()))
                .expect("the paths"),
        ),
        appimage.as_os_str().as_encoded_bytes(),
    )
    .expect("the record is written");
    f.succeed(&["start"]);
    // Provisioning switched Wine's stand-alone tray window off.
    let hive = Hive::read(&f.prefix().join("user.reg")).expect("the user hive");
    assert_eq!(
        hive.value(r"Software\Wine\Explorer", "ShowSystray"),
        Some(&RegistryValue::Number(0))
    );
    let (item, shown) = f.one_item("idle");
    assert_eq!(shown["title"], TITLE, "{shown}");
    assert_eq!(shown["id"], ID, "{shown}");
    assert_eq!(labels(&shown), MENU, "{shown}");
    f.status_until("tray", "statusnotifier");
    // The picture follows the icon, and the Unread indicator its state, as the profile's rules
    // tell it; the item asks for attention while something is unread.
    f.status_until("unread", "no");
    assert_eq!(shown["status"], "Active", "{shown}");
    f.ask("tray unread");
    let took = f.status_within("unread", "yes", UNREAD_LIMIT);
    let (same, unread) = f.one_item("unread");
    assert_eq!(same, item);
    assert_eq!(unread["status"], "NeedsAttention", "{unread}");
    f.ask("tray idle");
    let took_back = f.status_within("unread", "no", UNREAD_LIMIT);
    let (_, idle) = f.one_item("idle");
    assert_eq!(idle["status"], "Active", "{idle}");
    eprintln!("{kind:?}: unread=yes after {took:?}, unread=no after {took_back:?}");
    // The host was told of each change of status, with the new status.
    let told: Vec<Option<String>> = signals(&f.bench, &item)
        .into_iter()
        .filter(|(signal, _)| signal == "NewStatus")
        .map(|(_, argument)| argument)
        .collect();
    assert_eq!(
        told,
        [Some("NeedsAttention".to_owned()), Some("Active".to_owned())]
    );
    // An icon no rule knows, after the unread state: the indicator is unknown, and the item
    // asks for attention no longer. The session log says so once in the Session, with nothing
    // of the picture, also when such a picture comes again.
    f.ask("tray unread");
    f.status_within("unread", "yes", UNREAD_LIMIT);
    f.one_item("unread");
    f.ask("tray other");
    f.status_within("unread", "unknown", UNREAD_LIMIT);
    let (_, other) = f.one_item_unknown();
    assert_eq!(other["status"], "Active", "{other}");
    f.ask("tray idle");
    f.status_within("unread", "no", UNREAD_LIMIT);
    f.one_item("idle");
    f.ask("tray other");
    f.status_within("unread", "unknown", UNREAD_LIMIT);
    std::thread::sleep(QUIET);
    let log = f.log();
    let unrecognised: Vec<Record> = log
        .lines()
        .filter(|line| line.contains("unrecognised"))
        .filter_map(Record::parse)
        .collect();
    assert_eq!(unrecognised.len(), 1, "{log}");
    let keys: Vec<&str> = unrecognised[0]
        .fields()
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(keys, ["environment", "event", "state", "time"], "{log}");
    assert_eq!(get(&unrecognised[0], "event"), "icon", "{log}");
    assert_eq!(get(&unrecognised[0], "state"), "unrecognised", "{log}");
    // The status records the session log holds leave the indicator out, so that it does not
    // keep when messages arrived.
    let logged: Vec<Record> = log
        .lines()
        .filter_map(Record::parse)
        .filter(|r| r.is("status"))
        .collect();
    assert!(!logged.is_empty(), "{log}");
    assert!(logged.iter().all(|r| r.get("unread").is_none()), "{log}");
    f.ask("tray idle");
    f.status_within("unread", "no", UNREAD_LIMIT);
    f.one_item("idle");

    // Activating the item hides the application when it is shown, and shows it when hidden.
    f.main_until("shown");
    f.bench.activate_sni(&item, 0, 0).expect("activated");
    f.main_until("hidden");
    f.bench.activate_sni(&item, 0, 0).expect("activated");
    f.main_until("shown");
    // Show shows it; when it is shown already, it stays so.
    f.bench.activate_sni(&item, 0, 0).expect("activated");
    f.main_until("hidden");
    f.bench.choose_sni_menu(&item, MENU[0]).expect("chosen");
    f.main_until("shown");
    f.bench.choose_sni_menu(&item, MENU[0]).expect("chosen");
    std::thread::sleep(QUIET);
    assert_eq!(f.main(), "shown");

    // The panel starts again: the item comes back, once.
    f.bench.stop_sni();
    f.bench.start_sni().expect("the host starts again");
    let (item, again) = f.one_item("idle");
    assert_eq!(labels(&again), MENU, "{again}");
    std::thread::sleep(QUIET);
    assert_eq!(registrations(&f.bench, &item), 1, "{:?}", items(&f.bench));

    // Open yal runs the AppImage yal was started from.
    f.bench.choose_sni_menu(&item, MENU[1]).expect("chosen");
    eventually("the AppImage to run", || {
        fs::read_to_string(&opened)
            .ok()
            .filter(|t| t.lines().count() == 1)
    });

    // Quit ends the Session as `yal stop` does, and the item goes with it.
    f.bench.choose_sni_menu(&item, MENU[2]).expect("chosen");
    f.status_until("state", "stopped");
    eventually("the item to go", || {
        items(&f.bench).is_empty().then_some(())
    });
    // The status says stopped as the Session's last process ends; the Supervisor writes the
    // stop's end at its next look, and its own end last.
    let log = eventually("the Supervisor to end", || {
        let log = f.log();
        log.contains("event=supervisor-end").then_some(log)
    });
    let quit = log
        .find("event=tray action=quit")
        .expect("the quit is logged");
    let done = log[quit..]
        .find("level=end-session state=done")
        .map(|i| i + quit)
        .unwrap_or_else(|| panic!("no stop by end-session after the quit in:\n{log}"));
    assert!(log[done..].contains("event=ended"), "{log}");

    // An XEmbed tray as well, and the Launcher window in Japanese.
    f.succeed(&["config", "set", "general.language", "ja"]);
    f.bench.start_xembed().expect("the XEmbed tray starts");
    f.succeed(&["start"]);
    eventually("the icon to dock in the XEmbed tray", || {
        (!f.docked().is_empty()).then_some(())
    });
    let status = f.status_until("tray", "xembed");
    assert_eq!(get(&status, "unread"), "unknown", "{}", status.to_line());
    f.no_item("the icon docked in the XEmbed tray");
    // The tray starts again at once: the bridge leaves the selection to it, also to a tray that
    // would not take it from an owner, as the Bench's does not, and Wine docks the icon there.
    let before = f.docked().len();
    f.bench.stop_xembed();
    f.bench
        .start_xembed()
        .expect("the tray starts again: the bridge left it the selection");
    eventually("the icon to dock in the tray that started again", || {
        (f.docked().len() > before).then_some(())
    });
    f.status_until("tray", "xembed");
    f.no_item("the icon docked in the XEmbed tray again");
    // An icon in another tray is not observed, whatever it shows.
    f.ask("tray unread");
    std::thread::sleep(QUIET);
    let status = f.status();
    assert_eq!(get(&status, "unread"), "unknown", "{}", status.to_line());
    // The tray goes: the item comes, in Japanese, and asks for attention from the start.
    f.bench.stop_xembed();
    let (_, shown) = f.one_item("unread");
    assert_eq!(labels(&shown), MENU_JA, "{shown}");
    assert_eq!(shown["title"], TITLE, "{shown}");
    assert_eq!(shown["status"], "NeedsAttention", "{shown}");
    let status = f.status_until("tray", "statusnotifier");
    assert_eq!(get(&status, "unread"), "yes", "{}", status.to_line());
    f.ask("tray idle");
    f.one_item("idle");
    // A tray comes back: the icon docks there, and the item goes.
    let before = f.docked().len();
    f.bench
        .take_over_xembed()
        .expect("a tray takes the selection");
    eventually("the icon to dock in the tray that came", || {
        (f.docked().len() > before).then_some(())
    });
    eventually("the item to go", || {
        items(&f.bench).is_empty().then_some(())
    });
    let status = f.status_until("tray", "xembed");
    assert_eq!(get(&status, "unread"), "unknown", "{}", status.to_line());
    f.succeed(&["stop"]);

    // No StatusNotifierItem host: when the XEmbed tray goes, the bridge leaves the selection free,
    // since an item would show nowhere, and a tray that would not take it from an owner gets it.
    f.bench.stop_sni();
    f.succeed(&["start"]);
    eventually("the icon to dock in the XEmbed tray", || {
        (!f.docked().is_empty()).then_some(())
    });
    f.status_until("tray", "xembed");
    f.bench.stop_xembed();
    std::thread::sleep(GRACE + QUIET);
    f.status_until("tray", "none");
    f.bench
        .start_xembed()
        .expect("a tray starts: the bridge left the selection free");
    f.status_until("tray", "xembed");
    f.succeed(&["stop"]);

    // No tray of either kind.
    f.bench.stop_xembed();
    f.succeed(&["start"]);
    let status = f.status_until("tray", "none");
    assert_eq!(get(&status, "unread"), "unknown", "{}", status.to_line());
    let doctor = f.yal(&["doctor"]);
    let tray = check(&doctor, "host/tray");
    assert_eq!(get(tray, "severity"), "info", "{}", doctor.stdout);
    assert_eq!(get(tray, "result"), "failed", "{}", doctor.stdout);
    assert!(
        get(tray, "finding").contains("neither a StatusNotifierItem host nor an XEmbed tray"),
        "{}",
        doctor.stdout
    );
    assert!(!get(tray, "remedy").is_empty(), "{}", doctor.stdout);
    f.succeed(&["stop"]);

    // The Tray bridge switched off, with a StatusNotifierItem host.
    f.succeed(&["config", "set", "tray.bridge", "false"]);
    f.bench.start_sni().expect("the host starts");
    f.succeed(&["start"]);
    let status = f.status_until("tray", "none");
    assert_eq!(get(&status, "unread"), "unknown", "{}", status.to_line());
    f.no_item("the Tray bridge is switched off");
    assert!(f.log().contains("event=tray bridge=off"), "{}", f.log());
    let doctor = f.yal(&["doctor"]);
    let tray = check(&doctor, "host/tray");
    assert_eq!(get(tray, "result"), "failed", "{}", doctor.stdout);
    assert!(
        get(tray, "finding").contains("tray.bridge"),
        "{}",
        doctor.stdout
    );
    f.succeed(&["stop"]);

    let seen = watch.end(&f.bench);
    assert!(
        seen.windows.is_empty(),
        "windows of Wine's shell showed: {:?}",
        seen.windows
    );
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn the_supervisor_presents_the_tray_icon_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn the_supervisor_presents_the_tray_icon_in_a_sway_bench() {
    exercise(Kind::Sway);
}
