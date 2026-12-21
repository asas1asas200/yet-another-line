//! The Tray bridge under the Supervisor, and the Unread indicator it observes,
//! with the Stand-in on the Managed runtime in both Bench kinds, one Bench each, through the
//! desktops a user may have, one after the other:
//!
//! - A StatusNotifierItem host only: the Supervisor presents exactly one item, under the
//!   application's name and the profile's id, whose picture follows the application's tray icon.
//!   Activating it hides the application when it is shown and shows it when hidden; its menu
//!   offers Show, Open ya-line and Quit, in English. Show shows the application; when the panel
//!   starts again the item comes back; Open ya-line runs the AppImage ya-line was started from;
//!   Quit ends the Session as `ya-line stop` does, and the item goes with it. `ya-line status` says
//!   `tray=statusnotifier`. The Unread indicator follows the icon's state: `unread=yes` within a
//!   second of the Stand-in's icon showing its unread state, the item asking for attention
//!   meanwhile, and `unread=no` within a second of the idle state; the host is told of each change
//!   of status. An icon no rule of the profile knows makes it `unknown`, and the session log says
//!   once in the Session that its state is unrecognised, with nothing of the picture; its status
//!   records leave the indicator out.
//! - An XEmbed tray as well, and Japanese as the Launcher window's language: the icon docks in the
//!   XEmbed tray and no item is presented, `tray=xembed`; the bridge does not observe an icon in
//!   another tray, and `unread=unknown`, whatever the icon shows. A tray that starts again at
//!   once gets
//!   the selection back, though it would not take it from an owner. When the tray goes, the item
//!   comes, with its menu in Japanese, asking for attention from the start for an icon that shows
//!   its unread state; when a tray takes the selection back, the icon docks there, the item goes,
//!   and `unread=unknown` again.
//! - No StatusNotifierItem host: when the XEmbed tray goes, the bridge leaves the selection free
//!   for good, using no processor meanwhile, and a tray that starts later gets it.
//! - No tray of either kind: `tray=none`, `unread=unknown`, and Doctor lists the tray as
//!   information with a remedy.
//! - The Tray bridge switched off, with a StatusNotifierItem host: no item, `tray=none`,
//!   `unread=unknown`.
//!
//! Wine's stand-alone tray window shows at no point: Provisioning switched it off.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in (`scripts/build-stand-in --here`) and the pinned Runtime's archive
//! (`scripts/fetch-test-assets`); `scripts/check` provides both.

use crate::common;

use std::fs;
use std::time::{Duration, Instant};

use bench::{Fake, Kind};
use common::fixture::{Fixture, get};
use common::stand_in::{SOON, eventually};
use common::tray::{Watch, items, picture_state, registrations, signals, snapshot};
use common::{Run, write_program};
use serde_json::Value;
use ya_line::records::Record;
use ya_line::registry::{Hive, Value as RegistryValue};
use ya_line::x11::Display;

/// The item's title and id: the application's name and the profile's identifier.
const TITLE: &str = "Stand-in";
const ID: &str = "ya-line-stand-in";
/// The menu, in English and in Japanese.
const MENU: [&str; 3] = ["Show Stand-in", "Open ya-line", "Quit Stand-in"];
const MENU_JA: [&str; 3] = ["Stand-in を表示", "ya-line を開く", "Stand-in を終了"];
/// How long nothing is given to happen before it counts as not happening.
const QUIET: Duration = Duration::from_secs(3);
/// How long the bridge leaves a selection a tray let go to that tray.
const GRACE: Duration = Duration::from_secs(2);
/// How soon `ya-line status` reports the Unread indicator of a new icon state.
const UNREAD_LIMIT: Duration = Duration::from_secs(1);

/// What the tray tests ask of a Fixture.
trait Tray {
    fn one_item(&self, state: &str) -> (String, Value);
    fn one_item_unknown(&self) -> (String, Value);
    fn no_item(&self, why: &str);
    fn docked(&self) -> Vec<u64>;
}

impl Tray for Fixture {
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

/// The `check` record of `code` in a run of `ya-line doctor`.
fn check<'a>(run: &'a Run, code: &str) -> &'a Record {
    run.of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == code)
        .unwrap_or_else(|| panic!("no {code} check in:\n{}", run.stdout))
}

fn exercise(kind: Kind) {
    let mut f = Fixture::prepared(kind);
    let watch = Watch::start(&f.bench);

    // A StatusNotifierItem host only.
    f.bench.stop_xembed();
    // The AppImage ya-line was started from, as its start notes it: here a program that says it
    // ran.
    let opened = f.bench.dir().join("launcher-opened");
    let appimage = f.bench.dir().join("ya-line-x86_64.AppImage");
    write_program(
        &appimage,
        format!("#!/bin/sh\necho opened >> '{}'\n", opened.display()).as_bytes(),
    );
    fs::write(
        ya_line::appimage::record_path(
            &ya_line::paths::Paths::from_lookup(|name| {
                (name == "YA_LINE_ROOT").then(|| f.root.clone())
            })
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

    // Open ya-line runs the AppImage ya-line was started from.
    f.bench.choose_sni_menu(&item, MENU[1]).expect("chosen");
    eventually("the AppImage to run", || {
        fs::read_to_string(&opened)
            .ok()
            .filter(|t| t.lines().count() == 1)
    });

    // Quit ends the Session as `ya-line stop` does, and the item goes with it.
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
    f.status_until("tray", "xembed");
    // The two can come apart in one record, as the bridge takes the tray before it sees the
    // icon: each is waited for.
    let status = f.status_until("unread", "unknown");
    assert_eq!(get(&status, "tray"), "xembed", "{}", status.to_line());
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
    f.status_until("tray", "statusnotifier");
    // The two can come apart in one record, as the bridge takes the tray before it sees the
    // icon: each is waited for.
    let status = f.status_until("unread", "yes");
    assert_eq!(
        get(&status, "tray"),
        "statusnotifier",
        "{}",
        status.to_line()
    );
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
    f.status_until("tray", "xembed");
    // The two can come apart in one record, as the bridge takes the tray before it sees the
    // icon: each is waited for.
    let status = f.status_until("unread", "unknown");
    assert_eq!(get(&status, "tray"), "xembed", "{}", status.to_line());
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
    // Once the selection was left to that tray for long enough, the bridge has nothing to do, and
    // uses no processor.
    let settled = Duration::from_millis(500);
    std::thread::sleep(GRACE + settled);
    let before = bridge_ticks(&f);
    std::thread::sleep(QUIET - settled);
    let used = bridge_ticks(&f) - before;
    assert!(used < 25, "{used} ticks of the processor's time");
    f.status_until("tray", "none");
    f.bench
        .start_xembed()
        .expect("a tray starts: the bridge left the selection free");
    f.status_until("tray", "xembed");
    f.succeed(&["stop"]);

    // No tray of either kind.
    f.bench.stop_xembed();
    f.succeed(&["start"]);
    f.status_until("tray", "none");
    // The two can come apart in one record, as the bridge takes the tray before it sees the
    // icon: each is waited for.
    let status = f.status_until("unread", "unknown");
    assert_eq!(get(&status, "tray"), "none", "{}", status.to_line());
    let doctor = f.ya_line(&["doctor"]);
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
    f.status_until("tray", "none");
    // The two can come apart in one record, as the bridge takes the tray before it sees the
    // icon: each is waited for.
    let status = f.status_until("unread", "unknown");
    assert_eq!(get(&status, "tray"), "none", "{}", status.to_line());
    f.no_item("the Tray bridge is switched off");
    assert!(f.log().contains("event=tray bridge=off"), "{}", f.log());
    let doctor = f.ya_line(&["doctor"]);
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

/// The processor time the Tray bridge's thread in the Supervisor has used, in the kernel's clock
/// ticks of 10 ms.
fn bridge_ticks(f: &Fixture) -> u64 {
    fs::read_dir(format!("/proc/{}/task", f.supervisor_pid()))
        .expect("the Supervisor's threads")
        .flatten()
        .map(|thread| thread.path())
        .find(|thread| {
            fs::read_to_string(thread.join("comm")).is_ok_and(|name| name == "tray-bridge\n")
        })
        .and_then(|thread| {
            // `utime` and `stime` are the 12th and 13th fields after the name (proc(5)).
            let stat = fs::read_to_string(thread.join("stat")).ok()?;
            let mut times = stat.rsplit(')').next()?.split_whitespace().skip(11);
            let mut time = || times.next()?.parse::<u64>().ok();
            Some(time()? + time()?)
        })
        .expect("the Tray bridge's thread")
}

/// The Session's windows with `_XEMBED_INFO`, each with whether a window other than the root holds
/// it: an icon docked in an XEmbed tray. Eight levels deep: Xfce's panel holds an icon in a socket of
/// its tray plugin, in a plug of the plugin's own, in a socket of the panel's.
fn docked_icons(f: &Fixture) -> Vec<(u32, bool)> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
    let (conn, screen) = x11rb::connect(Some(f.bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom
    };
    let (pid, xembed_info) = (atom("_NET_WM_PID"), atom("_XEMBED_INFO"));
    let members = f.members();
    let mut found = Vec::new();
    let mut pending = vec![(root, 0)];
    while let Some((window, depth)) = pending.pop() {
        let Ok(Ok(tree)) = conn.query_tree(window).map(|c| c.reply()) else {
            continue;
        };
        if depth < 8 {
            pending.extend(tree.children.iter().map(|w| (*w, depth + 1)));
        }
        let card = |property| {
            conn.get_property(false, window, property, AtomEnum::ANY, 0, 2)
                .ok()
                .and_then(|c| c.reply().ok())
                .and_then(|r| r.value32().and_then(|mut v| v.next()))
        };
        if window != root
            && card(xembed_info).is_some()
            && card(pid).is_some_and(|p| members.contains(&p))
        {
            found.push((window, tree.parent != root));
        }
    }
    found
}

/// ya-line finds an icon of `docked` where the desktop's tray holds it, as it does to show an
/// application again by a double click on its icon.
fn found_in_the_tray(f: &Fixture, docked: &[(u32, bool)]) {
    let display = Display::open_on(f.bench.display()).expect("the Bench's display");
    eventually("ya-line to find the icon in the tray", || {
        let found = display.tray_icons(&f.members()).ok()?;
        docked
            .iter()
            .any(|(window, held)| *held && found.iter().any(|icon| icon.id == *window))
            .then_some(())
    });
}

/// On a desktop whose own XEmbed tray holds the tray selection: Wine docks the icon there, and
/// `ya-line status` says so (ADR 0007).
fn docks_in_the_desktops_own_tray(kind: Kind) {
    let f = Fixture::prepared(kind);
    f.succeed(&["start"]);
    let status = f.status_until("tray", "xembed");
    let docked = eventually("the Stand-in's icon docked in the desktop's tray", || {
        let icons = docked_icons(&f);
        icons.iter().any(|(_, held)| *held).then_some(icons)
    });
    eprintln!("{kind:?}: status {status:?}; icons {docked:?}");
    found_in_the_tray(&f, &docked);
    f.shot(&format!("{}-tray-docked", kind.name()));
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// In Ubuntu's GNOME session, whose AppIndicator extension is an XEmbed tray in GNOME Shell's own
/// process. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn the_icon_docks_in_the_desktops_own_tray_in_a_gnome_bench() {
    docks_in_the_desktops_own_tray(Kind::Gnome);
}

/// In Xfce, whose panel's status tray is an XEmbed tray. Runs in a desktop image:
/// `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn the_icon_docks_in_the_desktops_own_tray_in_an_xfce_bench() {
    docks_in_the_desktops_own_tray(Kind::Xfce);
}

/// In KDE Plasma, where xembedsniproxy holds the XEmbed tray selection: Wine docks the icon with
/// it, as with any XEmbed tray of the Host's (`tray=xembed`), and xembedsniproxy registers it as a
/// StatusNotifierItem, which Plasma's system tray shows. Runs in a desktop image:
/// `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn the_icon_docks_in_the_desktops_own_tray_in_a_kde_bench() {
    let f = Fixture::prepared(Kind::Kde);
    f.succeed(&["start"]);
    let status = f.status_until("tray", "xembed");
    let docked = eventually("the Stand-in's icon docked with xembedsniproxy", || {
        let icons = docked_icons(&f);
        icons.iter().any(|(_, held)| *held).then_some(icons)
    });
    let registered = eventually("xembedsniproxy to register the icon as an item", || {
        let items = items_by_program(&f);
        items
            .iter()
            .any(|(_, program)| program == "xembedsniproxy")
            .then_some(items)
    });
    eprintln!("Kde: status {status:?}; icons {docked:?}; items {registered:?}");
    found_in_the_tray(&f, &docked);
    f.shot("kde-tray-docked");
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// The items registered with the session's StatusNotifierItem watcher, each with the program whose
/// connection registered it, as `/proc` names it.
fn items_by_program(f: &Fixture) -> Vec<(String, String)> {
    let Ok(connection) = zbus::blocking::connection::Builder::address(f.bench.bus())
        .and_then(zbus::blocking::connection::Builder::build)
    else {
        return Vec::new();
    };
    let Ok(watcher) = zbus::blocking::Proxy::new(
        &connection,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    ) else {
        return Vec::new();
    };
    let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&connection) else {
        return Vec::new();
    };
    let items: Vec<String> = watcher
        .get_property("RegisteredStatusNotifierItems")
        .unwrap_or_default();
    items
        .into_iter()
        .map(|item| {
            let service = item.split('/').next().unwrap_or_default().to_owned();
            let program = zbus::names::BusName::try_from(service.as_str())
                .ok()
                .and_then(|name| dbus.get_connection_unix_process_id(name).ok())
                .and_then(|pid| fs::read_to_string(format!("/proc/{pid}/comm")).ok())
                .map(|comm| comm.trim().to_owned())
                .unwrap_or_default();
            (item, program)
        })
        .collect()
}
