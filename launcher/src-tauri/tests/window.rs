//! The real Launcher window, opened in a Bench and driven through WebDriver (`tauri-driver` with
//! `WebKitWebDriver`). The window runs the real `yal` against a root inside the Bench, so what it
//! shows is compared with what `yal status` itself reports there.
//!
//! Needs `tauri-driver` (from `cargo install tauri-driver`), `WebKitWebDriver` and the tools a
//! Bench needs; see `docs/bench.md`. The `yal` it runs is `YAL_TEST_BINARY`, else the one Cargo
//! built beside this test.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bench::webdriver::{Driver, Window};
use bench::{Bench, Kind, Options};
use serde_json::Value;
use yal::records::{Line, kind, parse_line};

/// How long the window may take to show something.
const WAIT: Duration = Duration::from_secs(30);

/// How long, in seconds, the wrapped `yal` waits before it runs, so the loading state stays on
/// screen long enough to be seen.
const DELAY: &str = "3";

fn yal_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("YAL_TEST_BINARY") {
        return path.into();
    }
    // This test runs from <target>/<profile>/deps/; Cargo puts yal in <target>/<profile>/.
    let exe = std::env::current_exe().expect("the test's own path");
    let path = exe
        .parent()
        .and_then(Path::parent)
        .map(|dir| dir.join("yal"))
        .expect("a target directory");
    assert!(
        path.is_file(),
        "no yal at {}: build it first (cargo build -p yal) or set YAL_TEST_BINARY",
        path.display()
    );
    path
}

fn launcher_binary() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_yal-launcher"))
}

/// The Launcher's translations, as the frontend ships them.
fn translations(locale: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../src/i18n")
        .join(format!("{locale}.json"));
    let text = fs::read_to_string(&path).expect("the translation file");
    serde_json::from_str(&text).expect("valid translations")
}

fn translated<'a>(messages: &'a Value, path: &[&str]) -> &'a str {
    path.iter()
        .fold(messages, |value, key| &value[*key])
        .as_str()
        .unwrap_or_else(|| panic!("no translation at {path:?}"))
}

/// A `yal` that waits [`DELAY`] seconds and then runs the real one, named by `YAL_REAL`.
fn slow_yal(bench: &Bench) -> PathBuf {
    let path = bench.dir().join("bin/yal-slow");
    fs::write(
        &path,
        format!("#!/bin/sh\nsleep {DELAY}\nexec \"$YAL_REAL\" \"$@\"\n"),
    )
    .expect("the wrapper");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("an executable wrapper");
    path
}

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

/// Waits until `read` returns what is wanted. On a timeout it keeps a screenshot and the markup
/// of the window in the target directory and fails with the last value seen.
fn wait_until(
    window: &Window,
    what: &str,
    want: &str,
    mut read: impl FnMut(&Window) -> Option<String>,
) {
    let deadline = Instant::now() + WAIT;
    let mut last = None;
    while Instant::now() < deadline {
        last = read(window);
        if last.as_deref() == Some(want) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let kept = keep_evidence(window, what);
    panic!("{what}: wanted {want:?}, last saw {last:?}; {kept}");
}

/// Saves what the window showed, for a failure report.
fn keep_evidence(window: &Window, what: &str) -> String {
    let exe = std::env::current_exe().expect("the test's own path");
    let Some(dir) = exe
        .parent()
        .and_then(Path::parent)
        .map(|d| d.join("window-test"))
    else {
        return "nothing kept".into();
    };
    let name: String = what
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let _ = fs::create_dir_all(&dir);
    if let Ok(png) = window.screenshot() {
        let _ = fs::write(dir.join(format!("{name}.png")), png);
    }
    if let Ok(source) = window.source() {
        let _ = fs::write(dir.join(format!("{name}.html")), source);
    }
    format!("screenshot and markup kept in {}", dir.display())
}

fn state_of(window: &Window) -> Option<String> {
    let element = window.find("[data-testid=status-state]")?;
    window.attribute(&element, "data-state").ok().flatten()
}

fn state_text(window: &Window) -> Option<String> {
    let element = window.find("[data-testid=status-state]")?;
    window.text(&element).ok()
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
    let bin = root.join(
        "data/environments/default/prefix/drive_c/users/someone/AppData/Local/YalStandIn/bin",
    );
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
