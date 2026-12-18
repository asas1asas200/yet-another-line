//! Real LINE through yal (tickets 13 to 15): from a new Environment of its own, one Provision and
//! one Start end with LINE's login window, in both Bench kinds, i3 on X11 and sway, one Bench each.
//! The Bench's local server serves the pinned Runtime and LINE's installer from the test assets;
//! LINE itself, once it runs, reaches LINE's servers as it would on a user's computer. The
//! compositor floats LINE's windows, so that the login window keeps its own size and LINE maps the
//! Shadow windows around it.
//!
//! Ignored by default: it needs LINE's installer among the test assets
//! (`scripts/fetch-test-assets --line`), and `osslsigncode` and `openssl`, which the check
//! container has; `scripts/check-line` runs it. The Environment unpacks a Runtime of its own: the
//! LINE step signs the Runtime's libraries in place, which must not touch the one the other tests
//! share.
//!
//! What it holds, by Structural signals only (ADR 0006):
//!
//! - Every Provisioning step of LINE's profile is applied, the LINE step among them.
//! - LINE gets past its check of the system libraries' signatures: its main window shows, managed
//!   and owned by no other window, with Shadow windows of its own, and no window of LineLauncher's
//!   shows. When the check fails, LINE's message comes in a plain dialog, without Shadow windows,
//!   and with a window of LineLauncher's beside it.
//! - None of LINE's Shadow windows stays mapped: the profile recognises every one, corners too.
//! - `yal status` reports one main window, LINE's version, which the test prints for the record,
//!   and the SHA-256 of the installer it ran, which is the served file's.
//! - `yal stop` ends the Session and leaves no process of the Prefix.
//! - A second `yal provision` finds every step satisfied and downloads nothing.

mod common;

use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use bench::x11::XWindow;
use bench::{Bench, Kind, Options};
use common::fixture::{Fixture, get};
use common::stand_in::assets;
use sha2::{Digest, Sha256};
use yal::profile::Profile;
use yal::runtime::manifest::{BUILT_IN, Manifest};

/// The compositor's rule that floats LINE's windows.
const FLOAT: &str = r#"for_window [class="line.exe"] floating enable"#;
/// How long LINE may take from its Start to its login window: it may update itself first.
const LOGIN_WINDOW: Duration = Duration::from_secs(240);
/// How long the Shadow windows are watched once the login window shows.
const WATCH: Duration = Duration::from_secs(3);

#[test]
#[ignore = "needs LINE's installer in the test assets, osslsigncode and openssl; scripts/check-line runs it"]
fn line_reaches_its_login_window_in_an_x11_bench() {
    reaches_the_login_window(Kind::X11);
}

#[test]
#[ignore = "needs LINE's installer in the test assets, osslsigncode and openssl; scripts/check-line runs it"]
fn line_reaches_its_login_window_in_a_sway_bench() {
    reaches_the_login_window(Kind::Sway);
}

fn reaches_the_login_window(kind: Kind) {
    for tool in ["osslsigncode", "openssl"] {
        let found = Command::new("sh")
            .args(["-c", &format!("command -v {tool}")])
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(
            found,
            "{tool} is missing: run scripts/check-in-container scripts/check-line"
        );
    }
    let f = line_fixture(kind);

    f.succeed(&["config", "set", "environment.default.profile", "line"]);
    let provision = f.succeed(&["provision"]);
    let applied: Vec<&str> = provision
        .of_kind("step")
        .into_iter()
        .filter(|step| get(step, "state") == "applied")
        .map(|step| get(step, "id"))
        .collect();
    for id in [
        "runtime",
        "prefix",
        "graphics",
        "application",
        "line-runnable",
    ] {
        assert!(
            applied.contains(&id),
            "{id} was not applied:\n{}",
            provision.stdout
        );
    }

    f.succeed(&["start"]);
    let main = login_window(&f.bench);
    let looked = Instant::now();
    while looked.elapsed() < WATCH {
        let shown: Vec<XWindow> = windows(&f.bench)
            .into_iter()
            .filter(|w| w.viewable && is_shadow_of(w, main.id))
            .collect();
        assert!(shown.is_empty(), "Shadow windows of LINE show: {shown:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let status = f.status();
    assert_eq!(get(&status, "windows.main"), "1", "{}", status.to_line());
    let version = get(&status, "application.version");
    assert!(!version.is_empty(), "{}", status.to_line());
    // The installer the step ran is the one served, as its checksum says.
    let installer = installer_asset(&f.profile.installer.url);
    let served: String = Sha256::digest(fs::read(&installer).expect("the installer"))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        get(&status, "application.sha256"),
        served,
        "{}",
        status.to_line()
    );
    eprintln!(
        "LINE {version} reached its login window on the Runtime {} in a {kind:?} Bench",
        get(&status, "runtime.id")
    );

    f.succeed(&["stop"]);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !f.members().is_empty() {
        assert!(
            Instant::now() < deadline,
            "processes of the Prefix are left after Stop: {:?}",
            f.members()
        );
        std::thread::sleep(Duration::from_millis(250));
    }

    // A second Provision finds every step satisfied, and downloads nothing: no step reports any
    // progress.
    let again = f.succeed(&["provision"]);
    let changed: Vec<(&str, &str)> = again
        .of_kind("step")
        .into_iter()
        .map(|step| (get(step, "id"), get(step, "state")))
        .filter(|(_, state)| *state != "satisfied")
        .collect();
    assert!(changed.is_empty(), "{changed:?}:\n{}", again.stdout);
    assert!(
        again.of_kind("progress").is_empty(),
        "the second Provision downloaded:\n{}",
        again.stdout
    );
}

/// The test asset served for `url`, named as its last part.
fn installer_asset(url: &str) -> std::path::PathBuf {
    assets().join(url.rsplit('/').next().expect("a file name"))
}

/// A Bench that serves the pinned Runtime, LINE's installer and the fonts yal offers, with a yal
/// root inside that has no Runtime yet.
fn line_fixture(kind: Kind) -> Fixture {
    let bench = Bench::start(&Options::new(kind).compositor(&[FLOAT])).expect("a Bench");
    let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    serve(&bench, &manifest.recommended().url);
    let profile = Profile::built_in("line").expect("LINE's profile");
    serve(&bench, &profile.installer.url);
    common::fixture::serve_fonts(&bench);
    let root = bench.dir().join("yal-root");
    fs::create_dir_all(&root).expect("the yal root");
    common::acknowledge_notice(&root);
    Fixture {
        bench,
        root,
        profile,
    }
}

/// Serves the test asset named as the last part of `url` at `url` on the Bench's local server.
fn serve(bench: &Bench, url: &str) {
    let asset = assets().join(url.rsplit('/').next().expect("a file name"));
    assert!(
        asset.is_file(),
        "{} is missing: run scripts/fetch-test-assets --line",
        asset.display()
    );
    let served = bench.www().join(url.trim_start_matches("https://"));
    fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    std::os::unix::fs::symlink(&asset, &served).expect("the asset is served");
}

fn windows(bench: &Bench) -> Vec<XWindow> {
    bench.x11_windows().expect("the windows of the display")
}

fn has_class(window: &XWindow, class: &str) -> bool {
    window
        .class
        .as_deref()
        .is_some_and(|c| c.eq_ignore_ascii_case(class))
}

fn is_shadow_of(window: &XWindow, main: u32) -> bool {
    has_class(window, "line.exe") && window.override_redirect && window.transient_for == Some(main)
}

/// Waits for LINE's main window with Shadow windows of its own while no window of LineLauncher's
/// shows, and gives it.
fn login_window(bench: &Bench) -> XWindow {
    let deadline = Instant::now() + LOGIN_WINDOW;
    loop {
        let all = windows(bench);
        let launcher = all
            .iter()
            .any(|w| w.viewable && has_class(w, "linelauncher.exe"));
        let main = all.iter().find(|w| {
            has_class(w, "line.exe")
                && w.viewable
                && !w.override_redirect
                && w.transient_for.is_none()
                && all.iter().any(|s| is_shadow_of(s, w.id))
        });
        if let (Some(main), false) = (main, launcher) {
            return main.clone();
        }
        assert!(
            Instant::now() < deadline,
            "LINE's login window did not show within {LOGIN_WINDOW:?}; the windows: {all:?}"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}
