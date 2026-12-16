//! A double click on an application's tray icon, which is how LINE is shown again from its tray
//! (a second start of LineLauncher does not show it): yal finds the icon that the Prefix's
//! programs docked in a tray and double-clicks it, and Wine hands the program one double click.
//! With the Stand-in in its double-click mode (`YAL_STANDIN_TRAY=double-click`), in both Bench
//! kinds, one Bench each: the Stand-in, hidden to its tray as its close button does, shows its
//! main window on the double click, which in that mode nothing but a double click does, and
//! counts one double click and the two clicks it is made of.
//!
//! Needs the built Stand-in (`scripts/build-stand-in --here`) and the pinned Runtime's archive
//! (`scripts/fetch-test-assets`); `scripts/check` provides both.

mod common;

use bench::Kind;
use common::fixture::{Fixture, LONG};
use common::stand_in::{eventually, finish};
use yal::x11::Display;

#[test]
fn a_double_click_on_the_tray_icon_reaches_the_application_in_an_x11_bench() {
    double_click_shows(Kind::X11);
}

#[test]
fn a_double_click_on_the_tray_icon_reaches_the_application_in_a_sway_bench() {
    double_click_shows(Kind::Sway);
}

fn double_click_shows(kind: Kind) {
    let f = Fixture::new(kind);
    let mut start = f.bench.command(common::yal_binary());
    start
        .args(["start"])
        .env("YAL_ROOT", &f.root)
        .env("YAL_STANDIN_TRAY", "double-click");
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
