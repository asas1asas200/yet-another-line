//! The notification bridge (ticket 19), with the Stand-in on the Managed runtime in both Bench
//! kinds, one Bench each, through the three modes of `notifications.mode` in turn:
//!
//! - popups, the default: a Popup the Stand-in raises shows, and the Bench's notification service
//!   receives nothing.
//! - native: a burst of Popups brings one Native notification, under the application's name, with
//!   a fixed sentence, yal's icon and an action that shows the application; a Popup a few seconds
//!   later is of the same burst, one more than ten seconds after the last brings the next. Neither the Popups
//!   nor the windows they own show: each is unmapped within a moment of its map, as another client
//!   of the display sees, and stays so when the Stand-in moves it and shows it again; the Stand-in
//!   still counts them open. Its tray menu still shows. Nothing any Popup says reaches the service
//!   or any session log. Clicking the notification shows the application; a click on another
//!   program's does not. The Unread indicator turning to yes without a Popup brings a notification
//!   of its own once the burst is over.
//! - both: the Popup shows, and one Native notification comes; so it does for the indicator.
//!
//! A second Bench has no notification service: Doctor skips its check in popups mode, and warns
//! in native mode, naming the setting; `yal status` says `notifications=none`; and a Session in
//! native mode shows its Popups, since no notification can go in their place.
//!
//! The Bench's XEmbed tray is stopped first, so that the Tray bridge holds the icon and the Unread
//! indicator is observed. Needs the built Stand-in and the pinned Runtime's archive, as the tray
//! tests do.

mod common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bench::{Bench, Fake, Kind, Options};
use common::Run;
use common::fixture::{Fixture, get};
use common::stand_in::eventually;
use serde_json::Value;
use sha2::{Digest, Sha256};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt as _, EventMask};
use yal::records::Record;

/// What a Popup says in these tests: a sender and a secret, which must reach nothing of yal's.
const SECRET: &str = "Alice: the code is 4242";
/// How long nothing is given to happen before it counts as not happening.
const QUIET: Duration = Duration::from_secs(3);
/// How long a burst of arrivals lasts past its latest, with a margin.
const BURST: Duration = Duration::from_millis(10_500);
/// How long a hidden Popup, or a window it owns, may stay mapped: a moment, under the load of a
/// full check.
const SHOWN_AT_MOST: Duration = Duration::from_millis(250);

/// The notifications the Bench's notification service received, in order.
fn notified(f: &Fixture) -> Vec<Value> {
    f.bench
        .recorded(Fake::Notifications)
        .into_iter()
        .filter(|e| e["event"] == "notify")
        .collect()
}

/// Waits until the notification service has received `count` notifications, then gives them, and
/// fails if more come within [`QUIET`].
fn notified_exactly(f: &Fixture, count: usize) -> Vec<Value> {
    eventually(&format!("{count} Native notifications"), || {
        (notified(f).len() >= count).then_some(())
    });
    std::thread::sleep(QUIET);
    let sent = notified(f);
    assert_eq!(
        sent.len(),
        count,
        "{sent:#?}\nthe session log:\n{}",
        f.log()
    );
    sent
}

/// The number a `yal status` key reports.
fn number(status: &Record, key: &str) -> u32 {
    get(status, key)
        .parse()
        .unwrap_or_else(|_| panic!("{key} is not a number in {}", status.to_line()))
}

/// The `check` record of `code` in a run of `yal doctor`.
fn check<'a>(run: &'a Run, code: &str) -> &'a Record {
    run.of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == code)
        .unwrap_or_else(|| panic!("no {code} check in:\n{}", run.stdout))
}

/// Every session log the Fixture's Environment has, the current one and those moved along.
fn all_logs(f: &Fixture) -> String {
    let dir = f.root.join("state/logs/default");
    let mut text = String::new();
    for entry in std::fs::read_dir(&dir).expect("the logs") {
        let path = entry.expect("an entry").path();
        text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
    }
    text
}

/// The maps and unmaps of the windows at the display's top level, with their times, as a client of
/// its own hears them.
struct Maps {
    heard: Arc<Mutex<Vec<(Instant, u32, bool)>>>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Maps {
    fn start(bench: &Bench) -> Self {
        let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
        let root = conn.setup().roots[screen].root;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .expect("asked")
        .check()
        .expect("listening");
        let heard = Arc::new(Mutex::new(Vec::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let thread = {
            let (heard, stopping) = (Arc::clone(&heard), Arc::clone(&stopping));
            std::thread::spawn(move || {
                while !stopping.load(Ordering::SeqCst) {
                    while let Ok(Some(event)) = conn.poll_for_event() {
                        let now = Instant::now();
                        let mut heard = heard.lock().expect("the record");
                        match event {
                            Event::MapNotify(ev) if ev.event == root => {
                                heard.push((now, ev.window, true));
                            }
                            Event::UnmapNotify(ev) if ev.event == root => {
                                heard.push((now, ev.window, false));
                            }
                            _ => {}
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        Self {
            heard,
            stopping,
            thread: Some(thread),
        }
    }

    /// From now on only.
    fn clear(&self) {
        self.heard.lock().expect("the record").clear();
    }

    /// How long each window that was mapped and then unmapped stayed mapped, the longest first,
    /// and how many windows mapped in all.
    fn shown(&self) -> (Vec<Duration>, usize) {
        let heard = self.heard.lock().expect("the record");
        let mut mapped: HashMap<u32, Instant> = HashMap::new();
        let mut shown = Vec::new();
        let mut maps = 0;
        for (at, window, map) in heard.iter() {
            if *map {
                maps += 1;
                mapped.insert(*window, *at);
            } else if let Some(since) = mapped.remove(window) {
                shown.push(at.duration_since(since));
            }
        }
        shown.sort_unstable_by(|a, b| b.cmp(a));
        (shown, maps)
    }
}

impl Drop for Maps {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn exercise(kind: Kind) {
    let mut f = Fixture::new(kind);
    f.bench.stop_xembed();

    // Popups, the default: the Popup shows, and the notification service gets nothing.
    f.succeed(&["start"]);
    f.main_until("shown");
    let before = f.status_until("windows.popup", "0");
    f.ask(&format!("popup 0 {SECRET}"));
    let shown = f.status_until("windows.popup", "1");
    assert!(
        number(&shown, "windows.shadow") > number(&before, "windows.shadow"),
        "the Popup's Shadow windows show with it: {}",
        shown.to_line()
    );
    std::thread::sleep(QUIET);
    assert!(notified(&f).is_empty(), "{:#?}", notified(&f));
    f.ask("close-popups");
    f.succeed(&["stop"]);

    // Native: a burst of Popups brings one notification, and none of them shows.
    f.succeed(&["config", "set", "notifications.mode", "native"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    let before = f.status_until("windows.popup", "0");
    let maps = Maps::start(&f.bench);
    for n in 1..=3 {
        f.ask(&format!("popup 0 {SECRET} ({n})"));
    }
    assert_eq!(f.ask("state")["popups"], 3);
    let sent = notified_exactly(&f, 1);
    let note = &sent[0];
    assert_eq!(note["app_name"], "yal", "{note}");
    assert_eq!(note["summary"], "Stand-in", "{note}");
    assert_eq!(note["body"], "Something new has arrived.", "{note}");
    assert_eq!(
        note["actions"],
        serde_json::json!(["default", "Show Stand-in"]),
        "{note}"
    );
    let (width, height, pixels) = yal::notify::icon_rgba().expect("yal's icon");
    let icon = &note["hints"]["image-data"];
    assert_eq!(icon["width"], width, "{note}");
    assert_eq!(icon["height"], height, "{note}");
    assert_eq!(icon["has_alpha"], true, "{note}");
    assert_eq!(
        icon["sha256"],
        format!("{:x}", Sha256::digest(&pixels)),
        "yal's icon: {note}"
    );
    // A Popup within ten seconds of the last is of the same burst.
    f.ask(&format!("popup 0 {SECRET} (4)"));
    notified_exactly(&f, 1);
    // Neither the Popups nor their Shadow windows show, while the Stand-in keeps them open: each
    // was unmapped within a moment of its map, and the status never counts one.
    let (hidden, mapped) = maps.shown();
    assert!(mapped >= 4, "only {mapped} windows mapped");
    assert!(
        hidden.len() >= 4 && hidden[0] < SHOWN_AT_MOST,
        "hidden windows stayed mapped for {hidden:?}"
    );
    eprintln!(
        "{kind:?}: the longest a hidden window stayed mapped: {:?}",
        hidden[0]
    );
    for _ in 0..5 {
        let now = f.status();
        assert_eq!(get(&now, "windows.popup"), "0", "{}", now.to_line());
        assert_eq!(
            number(&now, "windows.shadow"),
            number(&before, "windows.shadow"),
            "{}",
            now.to_line()
        );
        std::thread::sleep(Duration::from_millis(400));
    }
    assert_eq!(f.ask("state")["popups"], 4);
    // The Stand-in moves its Popups and shows them again: they stay hidden, and bring nothing.
    maps.clear();
    f.ask("popup-move");
    std::thread::sleep(QUIET);
    let (again, _) = maps.shown();
    assert!(
        again.first().is_none_or(|longest| *longest < SHOWN_AT_MOST),
        "moved Popups stayed mapped for {again:?}"
    );
    let now = f.status();
    assert_eq!(get(&now, "windows.popup"), "0", "{}", now.to_line());
    assert_eq!(notified(&f).len(), 1);
    // A Popup more than ten seconds after the last, the moves being none, brings the next
    // notification.
    std::thread::sleep(BURST);
    f.ask(&format!("popup 0 {SECRET} (5)"));
    let sent = notified_exactly(&f, 2);
    // The tray menu, which the main window owns, still shows.
    let before_menu = number(&f.status(), "windows.other");
    f.ask("menu");
    eventually("the tray menu to show", || {
        (number(&f.status(), "windows.other") > before_menu).then_some(())
    });
    f.ask("menu-close");
    // Clicking the notification shows the application; a click on another program's does not.
    f.ask("hide");
    f.main_until("hidden");
    f.bench
        .invoke_notification(9999, "default")
        .expect("another notification is clicked");
    std::thread::sleep(QUIET);
    assert_eq!(f.main(), "hidden");
    let id = u32::try_from(sent[1]["id"].as_u64().expect("an id")).expect("a number");
    f.bench
        .invoke_notification(id, "default")
        .expect("the notification is clicked");
    f.main_until("shown");
    assert!(
        f.log().contains("event=notification action=show"),
        "{}",
        f.log()
    );
    // The application closes its Popups as it would.
    f.ask("close-popups");
    assert_eq!(f.ask("state")["popups"], 0);
    // Without a Popup, the Unread indicator turning to yes brings one, once the burst is over.
    std::thread::sleep(BURST);
    f.status_until("unread", "no");
    f.ask("tray unread");
    f.status_until("unread", "yes");
    notified_exactly(&f, 3);
    f.ask("tray idle");
    f.succeed(&["stop"]);
    drop(maps);

    // Both: the Popup shows, and one notification comes; so it does for the indicator.
    f.succeed(&["config", "set", "notifications.mode", "both"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    f.status_until("windows.popup", "0");
    f.ask(&format!("popup 0 {SECRET}"));
    f.status_until("windows.popup", "1");
    notified_exactly(&f, 4);
    f.ask("close-popups");
    std::thread::sleep(BURST);
    f.status_until("unread", "no");
    f.ask("tray unread");
    notified_exactly(&f, 5);
    f.ask("tray idle");
    f.succeed(&["stop"]);
    let logs = all_logs(&f);
    assert!(logs.contains("event=notifications mode=both"), "{logs}");
    // Nothing a Popup says reached the notification service or any session log, and the status
    // records in the logs keep no count of Popups.
    let everything = serde_json::to_string(&f.bench.recorded(Fake::Notifications)).expect("JSON");
    for piece in ["Alice", "4242", "code is"] {
        assert!(
            !everything.contains(piece),
            "{piece} reached the service: {everything}"
        );
        assert!(!logs.contains(piece), "{piece} reached a session log");
    }
    assert!(!logs.contains("windows.popup="), "{logs}");
    f.bench.stop().expect("the Bench stops");

    // No notification service.
    let mut g = Fixture::with_options(&Options::new(kind).without(Fake::Notifications));
    g.bench.stop_xembed();
    let status = g.status();
    assert_eq!(
        get(&status, "notifications"),
        "none",
        "{}",
        status.to_line()
    );
    // Popups need none: Doctor skips the check.
    let doctor = g.yal(&["doctor"]);
    let found = check(&doctor, "host/notifications");
    assert_eq!(get(found, "result"), "skipped", "{}", doctor.stdout);
    // Native notifications do: Doctor warns, naming the setting.
    g.succeed(&["config", "set", "notifications.mode", "native"]);
    let doctor = g.yal(&["doctor"]);
    let found = check(&doctor, "host/notifications");
    assert_eq!(get(found, "severity"), "warning", "{}", doctor.stdout);
    assert_eq!(get(found, "result"), "failed", "{}", doctor.stdout);
    assert!(
        get(found, "finding").contains("notifications.mode"),
        "{}",
        doctor.stdout
    );
    assert!(!get(found, "remedy").is_empty(), "{}", doctor.stdout);
    // With no notification to go in their place, the Popups show, and are never hidden.
    g.succeed(&["start"]);
    g.main_until("shown");
    let maps = Maps::start(&g.bench);
    g.ask(&format!("popup 0 {SECRET}"));
    g.status_until("windows.popup", "1");
    std::thread::sleep(QUIET);
    let now = g.status();
    assert_eq!(get(&now, "windows.popup"), "1", "{}", now.to_line());
    let (hidden, mapped) = maps.shown();
    assert!(mapped >= 1, "the Popup mapped");
    assert!(hidden.is_empty(), "windows were hidden: {hidden:?}");
    drop(maps);
    assert!(
        g.log()
            .contains("event=notifications mode=native service=none"),
        "{}",
        g.log()
    );
    g.succeed(&["stop"]);
    g.bench.stop().expect("the Bench stops");
}

#[test]
fn notifications_follow_the_mode_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn notifications_follow_the_mode_in_a_sway_bench() {
    exercise(Kind::Sway);
}
