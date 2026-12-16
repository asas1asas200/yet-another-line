//! The real Launcher window, opened in a Bench and driven through WebDriver (`tauri-driver` with
//! `WebKitWebDriver`). The window runs the real `yal` against a root inside the Bench, so what it
//! shows is compared with what `yal status` itself reports there.
//!
//! Needs `tauri-driver` (from `cargo install tauri-driver`), `WebKitWebDriver` and the tools a
//! Bench needs; see `docs/bench.md`. The `yal` it runs is `YAL_TEST_BINARY`, else the one Cargo
//! built beside this test.

mod common;

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use bench::webdriver::Driver;
use bench::{Bench, Kind, Options};
use common::{
    WAIT, launcher_binary, slow_yal, state_of, state_text, translated, translations, wait_until,
    yal_binary,
};
use yal::records::{Line, kind, parse_line};

/// The fields of the status record the real `yal status` prints with this root.
fn reported_state(bench: &Bench, yal: &Path, root: &OsStr) -> String {
    let output = bench
        .command(yal)
        .arg("status")
        .env("YAL_ROOT", root)
        .output()
        .expect("yal status runs");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 output");
    stdout
        .lines()
        .find_map(|line| match parse_line(line) {
            Line::Record(record) if record.kind() == kind::STATUS => {
                record.get("state").map(str::to_owned)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no state in the output of yal status: {stdout}"))
}

/// One window in a Bench of `kind`: loading first, then what `yal status` reports, then the
/// change when an application appears in the Environment.
fn shows_what_yal_status_reports(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).only(&[])).expect("a Bench");
    let yal = yal_binary();
    let root = bench.dir().join("root");
    let reported = reported_state(&bench, &yal, root.as_os_str());
    assert_eq!(reported, "not-installed");

    let wrapper = slow_yal(&bench);
    let driver = Driver::start(
        &bench,
        &[
            ("YAL_BIN", wrapper.as_os_str()),
            ("YAL_REAL", yal.as_os_str()),
            ("YAL_ROOT", root.as_os_str()),
        ],
    )
    .expect("tauri-driver starts");
    let window = driver.open(launcher_binary()).expect("the window opens");

    window
        .wait_for("[data-testid=status-loading]", WAIT)
        .expect("the window says it is loading");
    wait_until(&window, "the state the window shows", &reported, state_of);
    let en = translations("en");
    assert_eq!(
        state_text(&window).as_deref(),
        Some(translated(&en, &["status", "state", "not-installed"]))
    );

    // An application appears in the Environment; `yal status` and the window both follow.
    let bin = root
        .join("data/environments/default/prefix/drive_c/users")
        .join(yal::environment::WINDOWS_USER)
        .join("AppData/Local/YalStandIn/bin");
    fs::create_dir_all(&bin).expect("the application's directory");
    fs::write(bin.join("stand-in-launcher.exe"), "MZ").expect("an entry point");
    let reported = reported_state(&bench, &yal, root.as_os_str());
    assert_eq!(reported, "stopped");
    wait_until(&window, "the state after the change", &reported, state_of);

    window.close().expect("the window closes");
    drop(driver);
    let teardown = bench.stop().expect("the Bench stops");
    assert!(
        teardown.left.is_empty(),
        "left running: {:?}",
        teardown.left
    );
}

#[test]
fn window_shows_what_yal_status_reports_on_x11() {
    shows_what_yal_status_reports(Kind::X11);
}

#[test]
fn window_shows_what_yal_status_reports_on_sway() {
    shows_what_yal_status_reports(Kind::Sway);
}

/// The language: the setting wins over the system's; a real failure of `yal` shows its code and
/// translated message in the system's language.
#[test]
fn window_language_and_a_real_failure() {
    let mut bench = Bench::start(&Options::new(Kind::X11).only(&[])).expect("a Bench");
    bench.add_locale("ja_JP.UTF-8").expect("a Japanese locale");
    let yal = yal_binary();
    let ja = translations("ja");

    // The setting overrides the system's language (the Bench's is C.UTF-8, so English).
    let root = bench.dir().join("root");
    let set = bench
        .command(&yal)
        .args(["config", "set", "general.language", "ja"])
        .env("YAL_ROOT", &root)
        .output()
        .expect("yal config set runs");
    assert!(set.status.success(), "{set:?}");
    let driver = Driver::start(
        &bench,
        &[("YAL_BIN", yal.as_os_str()), ("YAL_ROOT", root.as_os_str())],
    )
    .expect("tauri-driver starts");
    let window = driver.open(launcher_binary()).expect("the window opens");
    wait_until(
        &window,
        "the state's text with the language set to ja",
        translated(&ja, &["status", "state", "not-installed"]),
        state_text,
    );
    window.close().expect("the window closes");
    drop(driver);

    // With a root yal refuses, every command fails with paths/relative-root; the window shows
    // the code and the message in the system's language, Japanese here.
    let driver = Driver::start(
        &bench,
        &[
            ("YAL_BIN", yal.as_os_str()),
            ("YAL_ROOT", OsStr::new("relative/root")),
            ("LANG", OsStr::new("ja_JP.UTF-8")),
        ],
    )
    .expect("tauri-driver starts");
    let window = driver.open(launcher_binary()).expect("the window opens");
    let alert = window
        .wait_for("[data-testid=status-error]", WAIT)
        .expect("the window shows the failure");
    assert_eq!(
        window
            .attribute(&alert, "data-code")
            .expect("the code")
            .as_deref(),
        Some("paths/relative-root")
    );
    let message = window
        .find("[data-testid=status-error] [data-testid=error-message]")
        .expect("the message");
    assert_eq!(
        window.text(&message).expect("the message's text"),
        translated(&ja, &["error", "codes", "paths/relative-root", "message"])
    );
    window.close().expect("the window closes");
    drop(driver);

    let teardown = bench.stop().expect("the Bench stops");
    assert!(
        teardown.left.is_empty(),
        "left running: {:?}",
        teardown.left
    );
}
