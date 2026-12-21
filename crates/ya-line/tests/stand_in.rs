//! The Stand-in (docs/stand-in.md) on the Managed runtime in both Bench kinds: installed by its own
//! installer, started through its launcher as its App profile says, driven through its control
//! interface, and observed from outside: its windows on the X display by Structural signals,
//! classified with its App profile; its tray icon at the Bench's XEmbed tray, its state told by
//! the profile's tray rules; its link at the Bench's opener; its version in the registry.
//!
//! Needs the built Stand-in in `target/stand-in` (`scripts/build-stand-in --here`) and the pinned
//! Runtime's archive in the test-asset directory (`scripts/fetch-test-assets`); `scripts/check`
//! runs both first. No network is used.

use crate::common;

use std::fs;

use bench::{Bench, Kind, Options};
use common::stand_in::{StandIn, managed_runtime};
use ya_line::profile::WindowClass;

fn exercise(kind: Kind) {
    let bench = Bench::start(&Options::new(kind)).expect("a Bench");
    let wine = managed_runtime(&bench);
    let mut si = StandIn::new(&bench, wine);

    // Installed unattended into the user's local application data, with its version recorded.
    si.install();
    let bin = si.local_app_data().join("YaLineStandIn/bin");
    for file in [
        "stand-in.exe",
        "stand-in-launcher.exe",
        "stand-in-viewer.exe",
        "stand-in-call.exe",
    ] {
        assert!(bin.join(file).is_file(), "{file} is not installed");
    }
    assert_eq!(si.registry_version(), "1.0.0");

    // Started through the launcher: the main window with its Shadow windows, and the tray icon.
    si.start();
    assert_eq!(si.ask("version")["version"], "1.0.0");
    let main = si.wait("the main window", |si| {
        si.viewable()
            .remove(&WindowClass::Main)
            .filter(|m| m.len() == 1)
            .map(|mut m| m.remove(0))
    });
    assert!(!main.override_redirect && main.transient_for.is_none());
    si.check_shadows(&[(main.id, "main")]);
    si.wait("the tray icon to dock", |si| si.docked_icon());
    si.wait("the idle tray icon", |si| {
        (si.tray_state()? == "idle").then_some(())
    });
    assert_eq!(si.state()["tray_icon"], true);
    // Its helper, started as LINE starts its updater, is trusted as LINE trusts one: the Runtime
    // answers the question LINE asks of a helper that connects to it, as ya-line's overlay makes it
    // answer (ADR 0009).
    si.wait("the helper's answer", |si| {
        (si.state()["helper"].as_str()? != "waiting").then_some(())
    });
    assert_eq!(si.state()["helper"], "authenticated");

    // Popups: at the bottom right, override-redirect, owned by nothing; they close.
    assert_eq!(si.ask("popup")["popups"], 1);
    let screen = bench.screen_size().expect("the screen's size");
    let popup = si.wait("a Popup", |si| {
        si.viewable()
            .remove(&WindowClass::Popup)
            .and_then(|mut p| p.pop())
    });
    assert!(popup.override_redirect && popup.transient_for.is_none());
    // A Popup has its Shadow windows too, at the edges Windows gives it.
    si.wait("the Popup's Shadow windows", |si| {
        let rect = si.ask("rects")["popups"][0].clone();
        let edge = |i: usize| rect[i].as_i64().map(|v| v as i32);
        let (l, t, r, b) = (edge(0)?, edge(1)?, edge(2)?, edge(3)?);
        let mut expected = vec![
            (l - 12, t, 12, (b - t) as u32),
            (l - 12, t - 12, (r - l + 24) as u32, 12),
            (r, t, 12, (b - t) as u32),
            (l - 12, b, (r - l + 24) as u32, 12),
        ];
        let shadows = si.shadows_of(popup.id);
        let mut placed: Vec<(i32, i32, u32, u32)> = shadows
            .iter()
            .map(|s| (s.x, s.y, s.width, s.height))
            .collect();
        expected.sort_unstable();
        placed.sort_unstable();
        (placed == expected && shadows.iter().any(|s| s.viewable)).then_some(())
    });
    assert!(
        popup.x + popup.width as i32 <= screen.0 as i32
            && popup.y + popup.height as i32 <= screen.1 as i32
            && popup.x > screen.0 as i32 / 2
            && popup.y > screen.1 as i32 / 2,
        "{popup:?} is not at the bottom right of {screen:?}"
    );
    assert_eq!(si.ask("popup")["popups"], 2);
    si.wait("two Popups", |si| {
        (si.count(WindowClass::Popup) == 2).then_some(())
    });
    assert_eq!(si.ask("close-popups")["popups"], 0);
    si.wait("the Popups to close", |si| {
        (si.count(WindowClass::Popup) == 0).then_some(())
    });

    // A second top-level window, with Shadow windows of its own.
    si.ask("second");
    let second = si.wait("the second window", |si| {
        si.viewable()
            .remove(&WindowClass::Main)
            .and_then(|m| m.into_iter().find(|w| w.id != main.id))
    });
    assert_eq!(si.state()["second"], "shown");
    si.check_shadows(&[(main.id, "main"), (second.id, "second")]);
    // Beside another window, part of the main window's shadow lies on the screen and shows; it
    // goes when the main window is hidden, and comes back with it.
    si.wait("a Shadow window of the main window to show", |si| {
        si.shadows_of(main.id)
            .iter()
            .any(|s| s.viewable)
            .then_some(())
    });
    si.ask("hide");
    si.wait("the main window's Shadow windows to hide with it", |si| {
        si.shadows_of(main.id)
            .iter()
            .all(|s| !s.viewable)
            .then_some(())
    });
    si.ask("show");
    si.check_shadows(&[(main.id, "main")]);
    si.wait("the main window's shadow to show again", |si| {
        si.shadows_of(main.id)
            .iter()
            .any(|s| s.viewable)
            .then_some(())
    });
    si.ask("close-second");
    si.wait("the second window to close", |si| {
        (si.count(WindowClass::Main) == 1 && si.shadows_of(main.id).len() == 4).then_some(())
    });
    assert_eq!(
        si.windows()
            .iter()
            .filter(|w| si.class_of(w) == WindowClass::Shadow)
            .count(),
        4,
        "the second window's Shadow windows outlived it"
    );

    // The tray icon's states, seen from outside.
    si.ask("tray unread");
    si.wait("the unread tray icon", |si| {
        (si.tray_state()? == "unread").then_some(())
    });
    si.ask("tray idle");
    si.wait("the idle tray icon again", |si| {
        (si.tray_state()? == "idle").then_some(())
    });

    // The tray menu: override-redirect, but it belongs to the main window, so it is no Popup.
    // The command answers once the menu shows.
    si.ask("menu");
    assert_eq!(si.state()["menu"], true);
    let menu = si.wait("the tray menu's window", |si| {
        si.viewable()
            .remove(&WindowClass::Other)
            .and_then(|o| o.into_iter().find(|w| w.override_redirect))
    });
    assert_eq!(menu.transient_for, Some(main.id));
    assert_eq!(si.count(WindowClass::Popup), 0);
    // The choice answers once the menu has closed and its item has run.
    assert_eq!(si.ask("menu-choose second")["menu_last"], "second");
    assert_eq!(si.state()["second"], "shown");
    si.wait("the menu's second window", |si| {
        (si.count(WindowClass::Main) == 2).then_some(())
    });
    let state = si.state();
    assert_eq!(
        (state["menu"].clone(), state["menu_last"].clone()),
        (false.into(), "second".into())
    );
    si.ask("close-second");
    si.wait("the second window to close", |si| {
        (si.count(WindowClass::Main) == 1).then_some(())
    });

    // Closing the main window hides the Stand-in to its tray icon.
    si.ask("close");
    si.wait("the main window to hide", |si| {
        (si.count(WindowClass::Main) == 0 && si.count(WindowClass::Shadow) == 0).then_some(())
    });
    let state = si.state();
    assert_eq!(state["main"], "hidden");
    assert_eq!(state["shadows"], 0, "Windows still shows a Shadow window");
    assert!(
        si.docked_icon().is_some(),
        "the tray icon went with the window"
    );
    assert_eq!(si.processes().len(), 1);
    // A real click on the icon in the tray shows the window again.
    si.click_tray_icon();
    si.wait("a click on the tray icon to show the window", |si| {
        (si.count(WindowClass::Main) == 1).then_some(())
    });
    assert_eq!(si.state()["tray_clicks"], 1);
    // The command does what the click does, without counting as one.
    si.ask("close");
    si.wait("the main window to hide", |si| {
        (si.count(WindowClass::Main) == 0).then_some(())
    });
    si.ask("tray-click");
    si.wait("the command to show the window", |si| {
        (si.count(WindowClass::Main) == 1).then_some(())
    });
    assert_eq!(si.state()["tray_clicks"], 1);

    // Starting it again shows the window of the running one; no second process stays.
    si.ask("close");
    si.wait("the main window to hide", |si| {
        (si.count(WindowClass::Main) == 0).then_some(())
    });
    let running = si.processes();
    si.start();
    si.wait("the running Stand-in to show itself", |si| {
        (si.count(WindowClass::Main) == 1).then_some(())
    });
    assert_eq!(si.state()["main"], "shown");
    si.wait("one Stand-in process", |si| {
        (si.processes() == running).then_some(())
    });

    // The text field, the link through the shell, and the file dialog.
    si.ask("set-text Stand-in text 1");
    assert_eq!(si.ask("text")["text"], "Stand-in text 1");
    si.ask("set-text  padded ");
    assert_eq!(si.ask("text")["text"], " padded ");
    assert_eq!(si.ask("link")["links"], 1);
    let opened = si.wait("the link to reach the opener", |_| {
        let opened = bench.opened();
        (!opened.is_empty()).then_some(opened)
    });
    assert_eq!(opened[0].args, ["https://example.com/ya-line-stand-in"]);
    fs::write(si.prefix.join("drive_c/ya-line-pick.txt"), "picked").expect("a file to pick");
    // The dialog answers once it shows; a path it refuses is reported, and it stays usable:
    // cancelled, opened again, and a file chosen.
    si.ask("file-dialog");
    let dialog = si.wait("the file dialog's window", |si| {
        si.viewable()
            .remove(&WindowClass::Other)
            .and_then(|o| o.into_iter().find(|w| !w.override_redirect))
    });
    assert_eq!(dialog.transient_for, Some(main.id));
    assert_eq!(si.state()["file_dialog"], true);
    let refusal = si.refused(r"file-dialog-choose C:\no-such-folder\nope.txt");
    assert!(refusal.contains("refused"), "{refusal}");
    assert_eq!(si.state()["file_dialog"], true);
    si.ask("file-dialog-cancel");
    assert_eq!(si.state()["file_dialog"], false);
    si.ask("file-dialog");
    let chosen = si.ask(r"file-dialog-choose C:\ya-line-pick.txt");
    assert_eq!(chosen["chosen"], r"C:\ya-line-pick.txt");
    let state = si.state();
    assert_eq!(
        (state["file_dialog"].clone(), state["chosen"].clone()),
        (false.into(), r"C:\ya-line-pick.txt".into())
    );
    si.wait("the file dialog to close", |si| {
        (si.count(WindowClass::Other) == 0).then_some(())
    });

    assert_eq!(si.ask("dpi")["dpi"], 96);

    // What the next starts are like is kept in a file of the setting's name, which tests of such a
    // start write themselves (`Fixture::next_start`).
    for setting in ["login-first", "frameless"] {
        let file = si.local_app_data().join("YaLineStandIn").join(setting);
        si.ask(&format!("{setting} on"));
        assert!(file.is_file(), "{setting}");
        si.ask(&format!("{setting} off"));
        assert!(!file.exists(), "{setting}");
    }

    // An update to another version takes effect at the next start.
    assert_eq!(si.ask("update 1.2.3")["pending"], "1.2.3");
    assert_eq!(si.ask("version")["version"], "1.0.0");
    si.ask("exit");
    si.disconnect();
    si.wait("the Stand-in to end", |si| {
        si.processes().is_empty().then_some(())
    });
    si.wait("its windows and tray icon to go", |si| {
        (si.viewable().is_empty() && si.docked_icon().is_none()).then_some(())
    });
    si.start();
    assert_eq!(si.ask("version")["version"], "1.2.3");
    assert_eq!(si.registry_version(), "1.2.3");
    si.ask("exit");
    si.disconnect();
    si.wait("the Stand-in to end", |si| {
        si.processes().is_empty().then_some(())
    });
    bench.stop().expect("the Bench stops");
}

#[test]
fn the_stand_in_shows_what_line_shows_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn the_stand_in_shows_what_line_shows_in_a_sway_bench() {
    exercise(Kind::Sway);
}
