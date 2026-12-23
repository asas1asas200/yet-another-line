//! A double click on an application's tray icon, which is how LINE is shown again from its tray
//! (a second start of LineLauncher does not show it): ya-line finds the icon that the Prefix's
//! programs docked in a tray and double-clicks it, and Wine hands the program one double click.
//! With the Stand-in in its double-click mode (`YA_LINE_STANDIN_TRAY=double-click`), in both Bench
//! kinds, one Bench each: the Stand-in, hidden to its tray as its close button does, shows its
//! main window on the double click, which in that mode nothing but a double click does, and
//! counts one double click and the two clicks it is made of.
//!
//! On a desktop with no tray at all, neither an XEmbed tray nor a StatusNotifierItem host, Wine
//! docks the icon nowhere until the Supervisor is asked to show the application: its Tray bridge
//! then keeps the icon, and a double click on it shows the application from then on.
//!
//! An application that is ending has no icon to double-click, and one that has ended leaves Wine's
//! own programs for some seconds: a start in either begins it anew.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in (`scripts/build-stand-in --here`) and the pinned Runtime's archive
//! (`scripts/fetch-test-assets`); `scripts/check` provides both.

use crate::common;

use bench::{Fake, Kind, Options};
use common::fixture::get;
use common::fixture::{Fixture, LONG};
use common::stand_in::{SOON, StandIn, eventually, finish, managed_runtime};
use ya_line::x11::{Display, TrayOwner};

#[test]
fn a_double_click_on_the_tray_icon_reaches_the_application_in_an_x11_bench() {
    double_click_shows(Kind::X11);
}

#[test]
fn a_double_click_on_the_tray_icon_reaches_the_application_in_a_sway_bench() {
    double_click_shows(Kind::Sway);
}

#[test]
fn with_no_tray_a_show_keeps_the_icon_for_a_double_click_in_an_x11_bench() {
    kept_icon_shows(&no_tray(Kind::X11));
}

#[test]
fn with_no_tray_a_show_keeps_the_icon_for_a_double_click_in_a_sway_bench() {
    kept_icon_shows(&no_tray(Kind::Sway));
}

/// In GNOME's own session, which has no tray, as Fedora's and Arch Linux's GNOME have none. Runs
/// in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn with_no_tray_a_show_keeps_the_icon_for_a_double_click_in_a_gnome_bench() {
    kept_icon_shows(&Options::new(Kind::Gnome).gnome_own_session());
}

/// LINE's end, as a start right after it meets it: its windows and its tray icon go first, its
/// process a moment later, and what Wine keeps of the Session some seconds after that, the service
/// that LINE has Wine start (`lsass.exe`) among it.
#[test]
fn a_start_while_the_application_ends_starts_it_anew_in_an_x11_bench() {
    let (f, display) = started(&Options::new(Kind::X11));
    let wine = StandIn {
        prefix: f.prefix(),
        ..StandIn::new(&f.bench, managed_runtime(&f.bench))
    };
    let runs = |image: &str| {
        f.members()
            .into_iter()
            .any(|pid| ya_line::procs::image(pid).is_some_and(|i| i.eq_ignore_ascii_case(image)))
    };
    // Its Supervisor has it show its window as LINE is asked to, by a double click on its icon: it
    // alone reads LINE's profile, as it starts.
    let as_line = || {
        f.succeed(&["config", "set", "environment.default.profile", "line"]);
        f.succeed(&["restart-supervisor"]);
        f.succeed(&["config", "set", "environment.default.profile", "stand-in"]);
        let mut service = wine.wine();
        service.args(["net", "start", "SamSs"]);
        assert!(finish(service, SOON).status.success(), "the service starts");
        assert!(runs("lsass.exe"));
    };
    let starts_anew = |when: &str| {
        let start = f.succeed(&["start"]);
        let events: Vec<_> = start
            .of_kind("session")
            .into_iter()
            .map(|session| get(session, "event"))
            .collect();
        assert_eq!(events, ["started"], "{when}: {}", f.log());
        assert_eq!(f.main(), "shown", "{when}");
    };

    as_line();
    f.ask("exit 3");
    eventually("the Stand-in's icon to go", || {
        let icons = display.tray_icons(&f.members()).ok()?;
        icons.is_empty().then_some(())
    });
    assert!(runs("stand-in.exe"), "it is still ending");
    starts_anew("while it ends");

    as_line();
    f.ask("exit");
    eventually("the Stand-in to end", || {
        (!runs("stand-in.exe")).then_some(())
    });
    assert!(runs("lsass.exe"), "Wine keeps its service for a while");
    starts_anew("once it has ended");
    f.succeed(&["stop"]);
}

/// A Bench of `kind` without the fakes of an XEmbed tray and of a StatusNotifierItem host.
fn no_tray(kind: Kind) -> Options {
    Options::new(kind).without(Fake::XEmbed).without(Fake::Sni)
}

/// Starts the Stand-in in its double-click mode under a Supervisor, in a Bench made from
/// `options`, and opens the Bench's display.
fn started(options: &Options) -> (Fixture, Display) {
    let f = Fixture::prepared_with_options(options);
    let mut start = f.bench.command(common::ya_line_binary());
    start
        .args(["start"])
        .env("YA_LINE_ROOT", &f.root)
        .env("YA_LINE_STANDIN_TRAY", "double-click");
    let started = finish(start, LONG);
    assert!(started.status.success(), "{}", started.stdout);
    let display = Display::open_on(f.bench.display()).expect("the Bench's display");
    (f, display)
}

/// Hides the Stand-in to its tray, as its close button does.
fn hide(f: &Fixture, display: &Display) {
    let members = f.members();
    let main = display
        .windows()
        .expect("the windows")
        .into_iter()
        .find(|w| members.contains(&w.pid) && w.mapped && !w.override_redirect && !w.transient)
        .expect("the main window");
    display.close(main.id).expect("asked to close");
    eventually("the Stand-in to hide", || {
        (f.ask("state")["main"] == "hidden").then_some(())
    });
}

fn kept_icon_shows(options: &Options) {
    let (f, display) = started(options);
    hide(&f, &display);
    // No tray holds the selection, and with no StatusNotifierItem host the bridge takes nothing:
    // the icon is docked nowhere.
    assert_eq!(display.tray_owner(), Ok(TrayOwner::Nobody));
    assert!(
        display
            .tray_icons(&f.members())
            .expect("the icons")
            .is_empty()
    );

    // Asked to show the application, the Supervisor has the bridge keep the icon. The Stand-in
    // is shown by a second start, as its profile says.
    f.succeed(&["show"]);
    assert_eq!(f.ask("state")["main"], "shown");
    let icon = eventually("the bridge to keep the Stand-in's icon", || {
        (display.tray_owner() == Ok(TrayOwner::Bridge))
            .then(|| display.tray_icons(&f.members()).ok()?.into_iter().next())
            .flatten()
    });
    assert!(f.log().contains("event=tray bridge=keep"), "{}", f.log());
    // No tray shows it.
    assert_eq!(get(&f.status(), "tray"), "none");
    if options.kind == Kind::Gnome {
        f.shot("gnome-own-session-shown-with-no-tray");
    }

    // From then on a double click on the kept icon shows the application.
    hide(&f, &display);
    display.double_click(&icon).expect("the double click");
    let state = eventually("the double click to show the Stand-in", || {
        let state = f.ask("state");
        (state["main"] == "shown").then_some(state)
    });
    assert_eq!(state["tray_double_clicks"], 1, "{state}");
    assert_eq!(state["tray_clicks"], 2, "{state}");
}

fn double_click_shows(kind: Kind) {
    let f = Fixture::prepared(kind);
    let mut start = f.bench.command(common::ya_line_binary());
    start
        .args(["start"])
        .env("YA_LINE_ROOT", &f.root)
        .env("YA_LINE_STANDIN_TRAY", "double-click");
    let started = finish(start, LONG);
    assert!(started.status.success(), "{}", started.stdout);
    let display = Display::open_on(f.bench.display()).expect("the Bench's display");

    // Hidden to its tray, as its close button does.
    let members = f.members();
    let main = display
        .windows()
        .expect("the windows")
        .into_iter()
        .find(|w| members.contains(&w.pid) && w.mapped && !w.override_redirect && !w.transient)
        .expect("the main window");
    display.close(main.id).expect("asked to close");
    eventually("the Stand-in to hide", || {
        (f.ask("state")["main"] == "hidden").then_some(())
    });

    let icon = eventually("the Stand-in's icon in a tray", || {
        display.tray_icons(&f.members()).ok()?.into_iter().next()
    });
    display.double_click(&icon).expect("the double click");
    let state = eventually("the double click to show the Stand-in", || {
        let state = f.ask("state");
        (state["main"] == "shown").then_some(state)
    });
    assert_eq!(state["tray_double_clicks"], 1, "{state}");
    assert_eq!(state["tray_clicks"], 2, "{state}");
}
