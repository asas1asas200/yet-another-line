//! The notification bridge, with the Stand-in on the Managed runtime, in the modes of
//! `notifications.mode`. A test for each thing it does, so that they run side by side:
//!
//! - **Popups and menus.** In popups mode, the default, a Popup the Stand-in raises shows, and the
//!   Bench's notification service receives nothing. In native mode the Stand-in's More menu, which a
//!   click on its button opens a few pixels from the pointer, in a Popup's shape, is no Popup: it
//!   shows and stays, also when the Stand-in moves it and shows it again while the pointer is away,
//!   and brings no notification; Escape closes it, and so does a click elsewhere.
//! - **A burst of Popups**, in native mode, the pointer away from where they come: it brings one
//!   Native notification, under the application's name, with a fixed sentence, ya-line's icon and
//!   an action that shows the application; a Popup a few seconds later is of the same burst, one
//!   more than ten seconds after the last brings the next. Neither the Popups nor the windows they
//!   own show, their Shadow windows among them with `shadows.hide` off (ya-line hides them
//!   otherwise): each is unmapped within a moment of its map, as another client of the display sees,
//!   and stays so when the Stand-in moves it and shows it again; the Stand-in still counts them open.
//!   Its tray menu still shows. Clicking the notification shows the application; a click on another
//!   program's does not.
//! - **The Unread indicator**, in native mode: turning to yes without a Popup, it brings a
//!   notification of its own once the burst is over.
//! - **Both**: the More menu brings no notification; a Popup, the pointer away, shows, and one
//!   Native notification comes; so it does for the indicator.
//! - **The notification service going**, in native mode, with the Shadow windows hidden as by
//!   default: a Popup is hidden while the service serves the bus; when it goes, the Popup shows
//!   again within the two seconds in which the Supervisor asks, and none of its Shadow windows maps.
//! - **No notification service**: Doctor skips its check in popups mode, and warns in native mode,
//!   naming the setting; `ya-line status` says `notifications=none`; and a Session in native mode
//!   shows its Popups, since no notification can go in their place.
//!
//! Nothing any Popup says reaches the notification service or any session log, in each of them.
//!
//! The X11 Bench runs all of it. The sway Bench runs the steps whose outcome sway or XWayland can
//! change, the windows mapped, shown, hidden and counted through the display, the pointer and the
//! keyboard through XWayland: in popups mode a Popup shown with its Shadow windows hidden; in
//! native mode the More menu, which shows and stays and closes; the Popups and their Shadow
//! windows unmapped as they map, never counted, and hidden again when the Stand-in moves them; the
//! tray menu shown; a click on the notification showing the application; nothing of a Popup in
//! the session logs; and the Popup shown again when the service goes, without its Shadow windows.
//! What no compositor changes, the X11 Bench alone proves: what the notification says and its
//! icon, the bursts and their ten-second waits, popups mode sending nothing, a click on another
//! program's notification, the Unread indicator's notification, both mode, nothing of a Popup
//! reaching the notification service, and the Bench with no notification service.
//!
//! A Runtime update the Compatibility list recommends is told of, in the sway Bench, in popups mode:
//! one Native notification, from ya-line, that names the Runtime by its revision, whose click opens
//! the Launcher window; a Session started again tells of it no more, and a list that recommends
//! another Runtime has that one told of, while the Session runs.
//!
//! The Bench's XEmbed tray is stopped first, so that the Tray bridge holds the icon and the Unread
//! indicator is observed. The Stand-in comes installed, from the prepared Environment
//! (`docs/checks.md`). Needs the built Stand-in and the pinned Runtime's archive, as the tray tests
//! do.

use crate::common;

use std::time::Duration;

use bench::{Fake, Kind, Options};
use common::Run;
use common::fixture::{Fixture, get};
use common::maps::{Maps, SHOWN_AT_MOST};
use common::stand_in::eventually;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ya_line::records::Record;

/// What a Popup says in these tests: a sender and a secret, which must reach nothing of ya-line's.
const SECRET: &str = "Alice: the code is 4242";
/// How long nothing is given to happen before it counts as not happening.
const QUIET: Duration = Duration::from_secs(3);
/// How long a burst of arrivals lasts past its latest, with a margin.
const BURST: Duration = Duration::from_millis(10_500);

/// `f` with the Bench's XEmbed tray stopped, so that the Tray bridge holds the icon and the Unread
/// indicator is observed.
fn without_xembed(mut f: Fixture) -> Fixture {
    f.bench.stop_xembed();
    f
}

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

/// The number a `ya-line status` key reports.
fn number(status: &Record, key: &str) -> u32 {
    get(status, key)
        .parse()
        .unwrap_or_else(|_| panic!("{key} is not a number in {}", status.to_line()))
}

/// The `check` record of `code` in a run of `ya-line doctor`.
fn check<'a>(run: &'a Run, code: &str) -> &'a Record {
    run.of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == code)
        .unwrap_or_else(|| panic!("no {code} check in:\n{}", run.stdout))
}

fn xdotool(f: &Fixture, args: &[&str]) {
    let out = f
        .bench
        .command("xdotool")
        .args(args)
        .output()
        .expect("xdotool runs");
    assert!(out.status.success(), "{out:?}");
}

/// Where the pointer rests away from every window these tests open: the middle of the screen, far
/// from the Popups at the screen's bottom right and from the More menu beneath its button. Not a
/// corner: with the pointer in the top left one, the X11 Bench's Wine showed the tray icon's
/// tooltip, a window of `explorer.exe` that maps for five seconds.
fn away(f: &Fixture) -> (i64, i64) {
    let (width, height) = f.bench.screen_size().expect("the screen's size");
    (i64::from(width / 2), i64::from(height / 2))
}

/// Moves the pointer to `x`, `y` on the screen, and clicks there with the left button when asked,
/// as a person does.
fn point(f: &Fixture, (x, y): (i64, i64), click: bool) {
    let (x, y) = (x.to_string(), y.to_string());
    let mut args = vec!["mousemove", x.as_str(), y.as_str()];
    if click {
        args.extend(["click", "1"]);
    }
    xdotool(f, &args);
}

/// The middle of a rectangle the Stand-in gave, `[left, top, right, bottom]` on the screen.
fn middle(rect: &Value) -> (i64, i64) {
    let edge = |i: usize| rect[i].as_i64().expect("an edge");
    ((edge(0) + edge(2)) / 2, (edge(1) + edge(3)) / 2)
}

/// Whether the Stand-in's More menu is open, as the Stand-in tells.
fn more_menu_open(f: &Fixture) -> bool {
    f.ask("state")["more_menu"] == true
}

/// Opens the Stand-in's More menu with a click in the middle of its button, as a person does: the
/// menu opens beneath the button, a few pixels from the pointer. Gives its window, once it shows.
fn open_more_menu(f: &Fixture) -> u32 {
    point(f, middle(&f.ask("rects")["more"]), true);
    eventually("the More menu to open", || more_menu_open(f).then_some(()));
    eventually("the More menu to show", || {
        let stand_in: Vec<u32> = f
            .members()
            .into_iter()
            .filter(|pid| {
                ya_line::procs::image(*pid)
                    .is_some_and(|image| image.eq_ignore_ascii_case("stand-in.exe"))
            })
            .collect();
        let shown: Vec<u32> = f
            .bench
            .x11_windows()
            .ok()?
            .into_iter()
            .filter(|w| {
                w.viewable
                    && w.pid.is_some_and(|pid| stand_in.contains(&pid))
                    && f.profile.classify(&ya_line::profile::WindowFacts {
                        override_redirect: w.override_redirect,
                        transient: w.transient_for.is_some(),
                        width: w.width,
                        height: w.height,
                        image: None,
                    }) == ya_line::profile::WindowClass::Popup
            })
            .map(|w| w.id)
            .collect();
        match shown.as_slice() {
            [menu] => Some(*menu),
            _ => None,
        }
    })
}

/// Closes the More menu with Escape, and waits until it is gone.
fn escape_more_menu(f: &Fixture) {
    xdotool(f, &["key", "Escape"]);
    eventually("Escape to close the More menu", || {
        (!more_menu_open(f)).then_some(())
    });
    f.status_until("windows.popup", "0");
}

/// In native mode, the Stand-in's More menu, of a Popup's shape, is no Popup: opened by
/// a click, it shows and stays, also when the Stand-in hides it, moves it and shows it again while
/// the pointer is away, and brings no notification. Escape closes it, and so does a click
/// elsewhere once it is open again.
fn menus_show(f: &Fixture) {
    let sent = notified(f).len();
    let maps = Maps::start(&f.bench);
    let menu = open_more_menu(f);
    // ya-line counts it among the Popups, by its shape.
    f.status_until("windows.popup", "1");
    std::thread::sleep(Duration::from_secs(1));
    // The pointer goes away, and the Stand-in moves the menu: it maps again, and shows still.
    point(f, away(f), false);
    f.ask("more-menu-move");
    std::thread::sleep(QUIET);
    for _ in 0..5 {
        let now = f.status();
        assert_eq!(get(&now, "windows.popup"), "1", "{}", now.to_line());
        std::thread::sleep(Duration::from_millis(400));
    }
    assert!(more_menu_open(f));
    // Of its two maps, only the first was undone, by the Stand-in as it moved it: none a moment
    // after the map. But on sway the Popup watch maps it once more, at once, when it mapped before
    // it had the type that keeps it from sway's focus, as it may on a busy machine.
    let (shown, mapped) = maps.shown_of(|w| w == menu);
    let undone = shown.iter().filter(|d| **d <= SHOWN_AT_MOST).count();
    let late = usize::from(f.bench.kind() == Kind::Sway && mapped == 3);
    assert_eq!(
        (mapped, undone),
        (2 + late, late),
        "the menu's maps, and those undone a moment after: shown for {shown:?}"
    );
    drop(maps);
    escape_more_menu(f);
    // Open again, a click elsewhere closes it: in the text field.
    open_more_menu(f);
    f.status_until("windows.popup", "1");
    point(f, middle(&f.ask("edit-rect")["edit"]), true);
    eventually("a click elsewhere to close the More menu", || {
        (!more_menu_open(f)).then_some(())
    });
    f.status_until("windows.popup", "0");
    std::thread::sleep(QUIET);
    assert_eq!(notified(f).len(), sent, "{:#?}", notified(f));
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

/// Popups, the default: a Session started, and a Popup the Stand-in raises shows, its Shadow
/// windows hidden, as every Shadow window is by default. The Popup stays open.
fn popup_shows(f: &Fixture) {
    f.succeed(&["start"]);
    f.main_until("shown");
    let before = f.status_until("windows.popup", "0");
    f.ask(&format!("popup 0 {SECRET}"));
    let shown = f.status_until("windows.popup", "1");
    assert_eq!(
        number(&shown, "windows.shadow"),
        number(&before, "windows.shadow"),
        "{}",
        shown.to_line()
    );
}

/// Native mode, the Shadow windows left to show, so that those of the Popups are hidden as windows
/// a hidden Popup owns: a Session started, its main window shown.
fn start_native(f: &Fixture) {
    f.succeed(&["config", "set", "shadows.hide", "false"]);
    f.succeed(&["config", "set", "notifications.mode", "native"]);
    f.succeed(&["start"]);
    f.main_until("shown");
}

/// Neither the Popups, `count` of them, nor their Shadow windows show, while the Stand-in keeps
/// them open: each was unmapped within a moment of its map, as `maps` heard, and the status never
/// counts one, nor a Shadow window more than `before` did.
fn popups_hidden(f: &Fixture, maps: &Maps, before: &Record, count: usize) {
    let (hidden, mapped) = maps.shown();
    assert!(mapped >= count, "only {mapped} windows mapped");
    assert!(
        hidden.len() >= count && hidden[0] < SHOWN_AT_MOST,
        "hidden windows stayed mapped for {hidden:?}"
    );
    eprintln!(
        "{:?}: the longest a hidden window stayed mapped: {:?}",
        f.bench.kind(),
        hidden[0]
    );
    for _ in 0..5 {
        let now = f.status();
        assert_eq!(get(&now, "windows.popup"), "0", "{}", now.to_line());
        assert_eq!(
            number(&now, "windows.shadow"),
            number(before, "windows.shadow"),
            "{}",
            now.to_line()
        );
        std::thread::sleep(Duration::from_millis(400));
    }
    assert_eq!(f.ask("state")["popups"], count);
}

/// The Stand-in moves its Popups and shows them again: they stay hidden.
fn moved_popups_stay_hidden(f: &Fixture, maps: &Maps) {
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
}

/// The tray menu, which the main window owns, still shows.
fn tray_menu_shows(f: &Fixture) {
    let before_menu = number(&f.status(), "windows.other");
    f.ask("menu");
    eventually("the tray menu to show", || {
        (number(&f.status(), "windows.other") > before_menu).then_some(())
    });
    f.ask("menu-close");
}

/// Clicking the notification `note` shows the application, which is hidden.
fn clicking_shows(f: &Fixture, note: &Value) {
    let id = u32::try_from(note["id"].as_u64().expect("an id")).expect("a number");
    f.bench
        .invoke_notification(id, "default")
        .expect("the notification is clicked");
    f.main_until("shown");
    assert!(
        f.log().contains("event=notification action=show"),
        "{}",
        f.log()
    );
}

/// Nothing a Popup says reached the notification service or any session log, and the status records
/// in the logs keep no count of Popups.
fn nothing_of_popups_is_kept(f: &Fixture) {
    let logs = all_logs(f);
    let received = serde_json::to_string(&f.bench.recorded(Fake::Notifications)).expect("JSON");
    for piece in ["Alice", "4242", "code is"] {
        assert!(!logs.contains(piece), "{piece} reached a session log");
        assert!(
            !received.contains(piece),
            "{piece} reached the service: {received}"
        );
    }
    assert!(!logs.contains("windows.popup="), "{logs}");
}

/// In native mode, with the Shadow windows hidden as by default: when the notification service goes,
/// a Popup hidden and still open shows again, and none of its Shadow windows maps.
fn popups_show_again_when_the_service_goes(kind: Kind) {
    let mut f = without_xembed(Fixture::prepared(kind));
    f.succeed(&["config", "set", "notifications.mode", "native"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    f.status_until("windows.popup", "0");
    f.ask("popup 0 Popup");
    std::thread::sleep(QUIET);
    let now = f.status();
    assert_eq!(get(&now, "windows.popup"), "0", "{}", now.to_line());
    let members = f.members();
    let shadows: Vec<u32> = f
        .bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            w.pid.is_some_and(|pid| members.contains(&pid))
                && f.profile.classify(&ya_line::profile::WindowFacts {
                    override_redirect: w.override_redirect,
                    transient: w.transient_for.is_some(),
                    width: w.width,
                    height: w.height,
                    image: None,
                }) == ya_line::profile::WindowClass::Shadow
        })
        .map(|w| w.id)
        .collect();
    assert_eq!(
        shadows.len(),
        8,
        "the Shadow windows of the main window and the Popup"
    );
    let maps = Maps::start(&f.bench);
    f.bench.stop_notifications();
    f.status_until("windows.popup", "1");
    std::thread::sleep(QUIET);
    let (_, mapped) = maps.shown_of(|w| shadows.contains(&w));
    assert_eq!(mapped, 0, "Shadow windows mapped as the Popup showed again");
    assert_eq!(get(&f.status(), "windows.shadow"), "0");
    drop(maps);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn popups_show_again_when_the_notification_service_goes_in_an_x11_bench() {
    popups_show_again_when_the_service_goes(Kind::X11);
}

#[test]
fn popups_show_again_when_the_notification_service_goes_in_a_sway_bench() {
    popups_show_again_when_the_service_goes(Kind::Sway);
}

#[test]
fn popups_show_unannounced_and_a_menu_is_no_popup_in_an_x11_bench() {
    let f = without_xembed(Fixture::prepared(Kind::X11));

    // Popups, the default: the Popup shows, and the notification service gets nothing.
    popup_shows(&f);
    std::thread::sleep(QUIET);
    assert!(notified(&f).is_empty(), "{:#?}", notified(&f));
    f.ask("close-popups");
    f.succeed(&["stop"]);

    // Native: a menu the Stand-in opens is no Popup, and shows unannounced.
    start_native(&f);
    menus_show(&f);
    f.succeed(&["stop"]);
    nothing_of_popups_is_kept(&f);
    f.bench.stop().expect("the Bench stops");
}

/// In native mode, the pointer away from where they come.
#[test]
fn a_burst_of_popups_brings_one_native_notification_and_shows_none_in_an_x11_bench() {
    let f = without_xembed(Fixture::prepared(Kind::X11));
    start_native(&f);
    point(&f, away(&f), false);
    let before = f.status_until("windows.popup", "0");
    let maps = Maps::start(&f.bench);
    for n in 1..=3 {
        f.ask(&format!("popup 0 {SECRET} ({n})"));
    }
    assert_eq!(f.ask("state")["popups"], 3);
    let sent = notified_exactly(&f, 1);
    let note = &sent[0];
    assert_eq!(note["app_name"], "ya-line", "{note}");
    assert_eq!(note["summary"], "Stand-in", "{note}");
    assert_eq!(note["body"], "Something new has arrived.", "{note}");
    assert_eq!(
        note["actions"],
        serde_json::json!(["default", "Show Stand-in"]),
        "{note}"
    );
    let (width, height, pixels) = ya_line::notify::icon_rgba().expect("ya-line's icon");
    let icon = &note["hints"]["image-data"];
    assert_eq!(icon["width"], width, "{note}");
    assert_eq!(icon["height"], height, "{note}");
    assert_eq!(icon["has_alpha"], true, "{note}");
    assert_eq!(
        icon["sha256"],
        format!("{:x}", Sha256::digest(&pixels)),
        "ya-line's icon: {note}"
    );
    // A Popup within ten seconds of the last is of the same burst.
    f.ask(&format!("popup 0 {SECRET} (4)"));
    notified_exactly(&f, 1);
    popups_hidden(&f, &maps, &before, 4);
    // Moved and shown again, they bring nothing.
    moved_popups_stay_hidden(&f, &maps);
    assert_eq!(notified(&f).len(), 1);
    // A Popup more than ten seconds after the last, the moves being none, brings the next
    // notification.
    std::thread::sleep(BURST);
    f.ask(&format!("popup 0 {SECRET} (5)"));
    let sent = notified_exactly(&f, 2);
    tray_menu_shows(&f);
    // Clicking the notification shows the application; a click on another program's does not.
    f.ask("hide");
    f.main_until("hidden");
    f.bench
        .invoke_notification(9999, "default")
        .expect("another notification is clicked");
    std::thread::sleep(QUIET);
    assert_eq!(f.main(), "hidden");
    clicking_shows(&f, &sent[1]);
    // The application closes its Popups as it would.
    f.ask("close-popups");
    assert_eq!(f.ask("state")["popups"], 0);
    f.succeed(&["stop"]);
    drop(maps);
    nothing_of_popups_is_kept(&f);
    f.bench.stop().expect("the Bench stops");
}

/// The Unread indicator turning to yes, with no Popup open and the burst of the last one over,
/// brings a notification, the one after `sent`.
fn the_indicator_brings_the_next(f: &Fixture, sent: usize) {
    f.ask("close-popups");
    std::thread::sleep(BURST);
    f.status_until("unread", "no");
    f.ask("tray unread");
    f.status_until("unread", "yes");
    notified_exactly(f, sent + 1);
}

#[test]
fn the_unread_indicator_brings_a_native_notification_once_the_burst_is_over() {
    let f = without_xembed(Fixture::prepared(Kind::X11));
    start_native(&f);
    point(&f, away(&f), false);
    f.status_until("windows.popup", "0");
    f.ask(&format!("popup 0 {SECRET}"));
    notified_exactly(&f, 1);
    the_indicator_brings_the_next(&f, 1);
    f.succeed(&["stop"]);
    nothing_of_popups_is_kept(&f);
    f.bench.stop().expect("the Bench stops");
}

/// The More menu shows, and brings no notification; a Popup, the pointer away, shows, and one
/// notification comes; so it does for the indicator.
#[test]
fn both_mode_shows_the_popup_and_sends_the_notification() {
    let f = without_xembed(Fixture::prepared(Kind::X11));
    f.succeed(&["config", "set", "notifications.mode", "both"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    f.status_until("windows.popup", "0");
    open_more_menu(&f);
    f.status_until("windows.popup", "1");
    std::thread::sleep(QUIET);
    assert!(notified(&f).is_empty(), "{:#?}", notified(&f));
    escape_more_menu(&f);
    point(&f, away(&f), false);
    f.ask(&format!("popup 0 {SECRET}"));
    f.status_until("windows.popup", "1");
    notified_exactly(&f, 1);
    the_indicator_brings_the_next(&f, 1);
    f.succeed(&["stop"]);
    let logs = all_logs(&f);
    assert!(logs.contains("event=notifications mode=both"), "{logs}");
    nothing_of_popups_is_kept(&f);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn with_no_notification_service_doctor_warns_and_popups_show_in_native_mode() {
    let f = without_xembed(Fixture::prepared_with_options(
        &Options::new(Kind::X11).without(Fake::Notifications),
    ));
    let status = f.status();
    assert_eq!(
        get(&status, "notifications"),
        "none",
        "{}",
        status.to_line()
    );
    // Popups need none: Doctor skips the check.
    let doctor = f.ya_line(&["doctor"]);
    let found = check(&doctor, "host/notifications");
    assert_eq!(get(found, "result"), "skipped", "{}", doctor.stdout);
    // Native notifications do: Doctor warns, naming the setting.
    f.succeed(&["config", "set", "notifications.mode", "native"]);
    let doctor = f.ya_line(&["doctor"]);
    let found = check(&doctor, "host/notifications");
    assert_eq!(get(found, "severity"), "warning", "{}", doctor.stdout);
    assert_eq!(get(found, "result"), "failed", "{}", doctor.stdout);
    assert!(
        get(found, "finding").contains("notifications.mode"),
        "{}",
        doctor.stdout
    );
    assert!(!get(found, "remedy").is_empty(), "{}", doctor.stdout);
    // With no notification to go in their place, the Popups show, and are never hidden. (Shadow
    // windows, which ya-line hides by default, are left to show here, so that what is hidden is
    // what the notifications hide.)
    start_native(&f);
    let maps = Maps::start(&f.bench);
    f.ask(&format!("popup 0 {SECRET}"));
    f.status_until("windows.popup", "1");
    std::thread::sleep(QUIET);
    let now = f.status();
    assert_eq!(get(&now, "windows.popup"), "1", "{}", now.to_line());
    let (hidden, mapped) = maps.shown();
    assert!(mapped >= 1, "the Popup mapped");
    assert!(hidden.is_empty(), "windows were hidden: {hidden:?}");
    drop(maps);
    assert!(
        f.log()
            .contains("event=notifications mode=native service=none"),
        "{}",
        f.log()
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// Keeps a Compatibility list where ya-line keeps the one it fetched: the built-in list, published
/// `later_by` seconds after it, that recommends the Runtime `id`.
fn keep_list_recommending(f: &Fixture, id: &str, later_by: u64) {
    let built_in = ya_line::compatibility::List::built_in();
    let mut list: Value =
        serde_json::from_str(ya_line::compatibility::BUILT_IN).expect("the built-in list");
    list["recommended"] = Value::from(id);
    list["published"] =
        Value::from(ya_line::compatibility::Time(built_in.published.0 + later_by).to_string());
    let path = ya_line::compatibility::kept_path(&ya_line::paths::Paths::under(&f.root));
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the list's folder");
    std::fs::write(&path, list.to_string()).expect("the list is kept");
}

/// The notifications from ya-line itself, not from the application, the service received.
fn from_ya_line(f: &Fixture) -> Vec<Value> {
    notified(f)
        .into_iter()
        .filter(|n| n["summary"] == "ya-line")
        .collect()
}

#[test]
fn a_recommended_runtime_is_told_of_once_and_opens_the_launcher_window_in_a_sway_bench() {
    let f = Fixture::prepared(Kind::Sway);
    let paths = ya_line::paths::Paths::under(&f.root);
    let older = "kron4ek-11.21-wow64-ya-line4";
    keep_list_recommending(&f, older, 60);
    assert_eq!(get(&f.status(), "runtime.update"), older);

    // One notification as the Session starts, which names the Runtime by its revision.
    f.succeed(&["start"]);
    f.main_until("shown");
    let told = eventually("the Runtime update told of", || {
        from_ya_line(&f).into_iter().next()
    });
    std::thread::sleep(QUIET);
    assert_eq!(from_ya_line(&f).len(), 1, "{:#?}", notified(&f));
    let body = told["body"].as_str().unwrap_or_default();
    assert!(body.contains("Wine 11.21 (ya-line4)"), "{told}");
    assert!(
        f.log()
            .contains(&format!("event=runtime update={older} told=yes")),
        "{}",
        f.log()
    );

    // Its click opens the Launcher window, from the AppImage ya-line was last started from: one of
    // the test's own, which notes that it ran, noted once the Session runs and no longer after the
    // click, so that no start sees it.
    let opened = f.bench.dir().join("launcher-window-opened");
    let image = f.bench.dir().join("ya-line-x86_64.AppImage");
    std::fs::write(&image, format!("#!/bin/sh\ntouch '{}'\n", opened.display()))
        .expect("the AppImage of the test's own");
    std::fs::set_permissions(&image, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("the AppImage runs");
    let noted = paths.data.join("appimage.path");
    std::fs::write(&noted, image.as_os_str().as_encoded_bytes()).expect("the AppImage is noted");
    let id = u32::try_from(told["id"].as_u64().expect("an id")).expect("a number");
    f.bench
        .invoke_notification(id, "default")
        .expect("the notification is clicked");
    eventually("the Launcher window to open", || {
        opened.exists().then_some(())
    });
    assert!(
        f.log().contains("event=notification action=open"),
        "{}",
        f.log()
    );
    std::fs::remove_file(&noted).expect("the note is removed");

    // Started again, the Session tells of it no more.
    f.succeed(&["stop"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    std::thread::sleep(QUIET);
    assert_eq!(from_ya_line(&f).len(), 1, "{:#?}", notified(&f));

    // A list that recommends another Runtime has that one told of, the Session running.
    let other = "kron4ek-11.21-wow64-ya-line3";
    keep_list_recommending(&f, other, 120);
    let next = eventually("the next Runtime update told of", || {
        from_ya_line(&f).into_iter().nth(1)
    });
    assert!(
        next["body"]
            .as_str()
            .unwrap_or_default()
            .contains("Wine 11.21 (ya-line3)"),
        "{next}"
    );
    f.succeed(&["stop"]);
}

/// In a sway Bench, the steps whose outcome sway or XWayland can change; the X11 Bench's tests
/// prove the rest (the module's comment names both).
#[test]
fn popups_menus_and_notifications_follow_the_mode_in_a_sway_bench() {
    let f = without_xembed(Fixture::prepared(Kind::Sway));

    // Popups, the default: the Popup shows, its Shadow windows hidden.
    popup_shows(&f);
    f.ask("close-popups");
    f.succeed(&["stop"]);

    // Native: the More menu shows; a burst of Popups, the pointer away, and their
    // Shadow windows do not, also when moved; the tray menu shows; and clicking the notification
    // shows the application.
    start_native(&f);
    menus_show(&f);
    point(&f, away(&f), false);
    let before = f.status_until("windows.popup", "0");
    let maps = Maps::start(&f.bench);
    for n in 1..=3 {
        f.ask(&format!("popup 0 {SECRET} ({n})"));
    }
    assert_eq!(f.ask("state")["popups"], 3);
    let note = eventually("a Native notification", || notified(&f).into_iter().next());
    // The time the X11 Bench's test gives each window of the burst to map and be hidden, as it
    // counts the notifications.
    std::thread::sleep(QUIET);
    popups_hidden(&f, &maps, &before, 3);
    moved_popups_stay_hidden(&f, &maps);
    tray_menu_shows(&f);
    f.ask("hide");
    f.main_until("hidden");
    clicking_shows(&f, &note);
    f.ask("close-popups");
    f.succeed(&["stop"]);
    drop(maps);
    nothing_of_popups_is_kept(&f);
    f.bench.stop().expect("the Bench stops");
}

/// What a monitor of the Bench's session bus heard of calls to the notification service's
/// `Notify`, as `dbus-monitor` prints them: each call's text, its arguments one a line.
struct Heard {
    text: std::sync::Arc<std::sync::Mutex<String>>,
    child: std::process::Child,
}

impl Heard {
    fn start(f: &Fixture) -> Self {
        use std::io::Read as _;
        let mut child = f
            .bench
            .command("dbus-monitor")
            .args([
                "--session",
                "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("dbus-monitor runs");
        let text = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let mut stdout = child.stdout.take().expect("its output");
        let kept = std::sync::Arc::clone(&text);
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                kept.lock()
                    .expect("the text")
                    .push_str(&String::from_utf8_lossy(&buffer[..n]));
            }
        });
        // The monitor takes its place on the bus before anything is sent: the bus then takes its
        // name from it, which it prints.
        eventually("the monitor to listen", || {
            let text = text.lock().expect("the text");
            text.contains("member=NameLost").then_some(())
        });
        Self { text, child }
    }

    /// The calls to the service's well-known name heard so far. GNOME Shell 42 serves the name
    /// from a process of its own, which relays each call to the shell, by its unique name: the
    /// monitor hears that as a second call, which is no second notification.
    fn calls(&self) -> Vec<String> {
        let text = self.text.lock().expect("the text").clone();
        text.split("method call ")
            .filter(|call| {
                call.contains("member=Notify")
                    && call.contains("destination=org.freedesktop.Notifications ")
            })
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// On a desktop with its own notification service: Popups by default, and in native mode one
/// notification for a burst, sent to the desktop's service, carrying no word of the Popup's.
fn notifications_reach_the_desktops_own_service(kind: Kind) {
    let f = Fixture::prepared(kind);
    let heard = Heard::start(&f);
    f.succeed(&["start"]);
    f.main_until("shown");
    f.ask(&format!("popup 0 {SECRET}"));
    f.status_until("windows.popup", "1");
    std::thread::sleep(QUIET);
    assert!(heard.calls().is_empty(), "{:#?}", heard.calls());
    f.ask("close-popups");
    f.succeed(&["stop"]);

    f.succeed(&["config", "set", "notifications.mode", "native"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    for n in 1..=3 {
        f.ask(&format!("popup 0 {SECRET} ({n})"));
    }
    let calls = eventually("a notification sent to the desktop's service", || {
        let calls = heard.calls();
        (!calls.is_empty()).then_some(calls)
    });
    std::thread::sleep(Duration::from_millis(500));
    f.shot(&format!("{}-native-notification", kind.name()));
    std::thread::sleep(QUIET);
    let calls_after = heard.calls();
    assert_eq!(calls_after.len(), 1, "{calls_after:#?}");
    let call = &calls[0];
    for word in [
        r#"string "ya-line""#,
        r#"string "Stand-in""#,
        r#"string "Something new has arrived.""#,
    ] {
        assert!(call.contains(word), "{word} is not in {call}");
    }
    assert!(!call.contains("4242") && !call.contains("Alice"), "{call}");
    // The Popups stay hidden.
    for _ in 0..5 {
        let now = f.status();
        assert_eq!(get(&now, "windows.popup"), "0", "{}", now.to_line());
        std::thread::sleep(Duration::from_millis(400));
    }
    let status = f.status();
    assert_eq!(
        get(&status, "notifications"),
        "service",
        "{}",
        status.to_line()
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// In GNOME's own session, whose notification service is GNOME Shell's. Runs in a desktop image:
/// `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn notifications_reach_the_desktops_own_service_in_a_gnome_bench() {
    notifications_reach_the_desktops_own_service(Kind::Gnome);
}

/// In Xfce, whose notification service is xfce4-notifyd. Runs in a desktop image:
/// `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn notifications_reach_the_desktops_own_service_in_an_xfce_bench() {
    notifications_reach_the_desktops_own_service(Kind::Xfce);
}

/// In KDE Plasma, whose notification service is Plasma's shell. Runs in a desktop image:
/// `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn notifications_reach_the_desktops_own_service_in_a_kde_bench() {
    notifications_reach_the_desktops_own_service(Kind::Kde);
}

/// How long a window may go on asking for attention once ya-line is to take it back.
const TAKEN_BACK_WITHIN: Duration = Duration::from_secs(1);

/// Whether the window manager says `window` asks for attention (`_NET_WM_STATE_DEMANDS_ATTENTION`).
fn demands_attention(f: &Fixture, window: u32) -> bool {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
    let (conn, _) = x11rb::connect(Some(f.bench.display())).expect("the display");
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("asked")
            .reply()
            .expect("an atom")
            .atom
    };
    let states: Vec<u32> = conn
        .get_property(false, window, atom("_NET_WM_STATE"), AtomEnum::ATOM, 0, 32)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| Some(r.value32()?.collect()))
        .unwrap_or_default();
    states.contains(&atom("_NET_WM_STATE_DEMANDS_ATTENTION"))
}

/// The Stand-in's main window, as X knows it.
fn main_x_window(f: &Fixture) -> u32 {
    f.ask("state")["x_window"]
        .as_u64()
        .and_then(|w| u32::try_from(w).ok())
        .expect("the Stand-in names its main window's X window")
}

/// Minimizes the Stand-in's main window, as its own button does, and has it flash, as an
/// application flashes its window when something arrives: GNOME Shell takes the request for a
/// window it does not show in full.
fn minimize_and_flash(f: &Fixture) {
    f.ask("minimize");
    eventually("the main window to be minimized", || {
        (f.ask("state")["minimized"] == true).then_some(())
    });
    f.ask("flash");
}

/// Under GNOME Shell, which shows a banner of its own, '"LINE" is ready', for a window that asks
/// for attention, as Wine asks for one the application flashes, and holds the Native notification
/// back behind it until the application is focused:
///
/// - popups, the default: the flashed window asks for attention, and goes on asking: ya-line
///   leaves it, and the session log says the duty is off.
/// - native: ya-line takes the attention back within a moment, and it stays taken back; the
///   session log says the duty is on.
fn attention_gives_way_to_native_notifications(kind: Kind) {
    let f = Fixture::prepared(kind);
    f.succeed(&["start"]);
    f.main_until("shown");
    let window = main_x_window(&f);
    minimize_and_flash(&f);
    eventually("the main window to ask for attention", || {
        demands_attention(&f, window).then_some(())
    });
    std::thread::sleep(QUIET);
    assert!(
        demands_attention(&f, window),
        "the attention was taken back in popups mode"
    );
    assert!(f.log().contains("event=attention clear=off"), "{}", f.log());
    f.succeed(&["stop"]);

    f.succeed(&["config", "set", "notifications.mode", "native"]);
    f.succeed(&["start"]);
    f.main_until("shown");
    assert!(f.log().contains("event=attention clear=on"), "{}", f.log());
    let window = main_x_window(&f);
    minimize_and_flash(&f);
    let mut asked_since: Option<std::time::Instant> = None;
    let deadline = std::time::Instant::now() + QUIET;
    while std::time::Instant::now() < deadline {
        if demands_attention(&f, window) {
            let since = *asked_since.get_or_insert_with(std::time::Instant::now);
            assert!(
                since.elapsed() < TAKEN_BACK_WITHIN,
                "the main window still asks for attention {TAKEN_BACK_WITHIN:?} after it asked"
            );
        } else {
            asked_since = None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !demands_attention(&f, window),
        "the main window asks for attention"
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// In Ubuntu's GNOME session. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn attention_gives_way_to_native_notifications_in_a_gnome_bench() {
    attention_gives_way_to_native_notifications(Kind::Gnome);
}
