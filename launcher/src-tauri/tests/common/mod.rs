//! What the tests of the real Launcher window share: the programs, the translations, waiting for
//! the window, and keeping evidence when it does not show what is wanted.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bench::Bench;
use bench::webdriver::Window;
use serde_json::Value;

/// How long the window may take to show something.
pub const WAIT: Duration = Duration::from_secs(30);

/// How long, in seconds, the wrapped `yal` waits before it runs, so that the loading state stays
/// on screen long enough to be seen.
pub const DELAY: &str = "3";

/// The `yal` the window runs: `YAL_TEST_BINARY`, else the one Cargo built beside this test.
pub fn yal_binary() -> PathBuf {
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

pub fn launcher_binary() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_yal-launcher"))
}

/// The Launcher's translations, as the frontend ships them.
pub fn translations(locale: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../src/i18n")
        .join(format!("{locale}.json"));
    let text = fs::read_to_string(&path).expect("the translation file");
    serde_json::from_str(&text).expect("valid translations")
}

pub fn translated<'a>(messages: &'a Value, path: &[&str]) -> &'a str {
    path.iter()
        .fold(messages, |value, key| &value[*key])
        .as_str()
        .unwrap_or_else(|| panic!("no translation at {path:?}"))
}

/// A `yal` that waits [`DELAY`] seconds and then runs the real one, named by `YAL_REAL`.
pub fn slow_yal(bench: &Bench) -> PathBuf {
    let path = bench.dir().join("bin/yal-slow");
    fs::create_dir_all(path.parent().expect("a directory")).expect("the directory");
    fs::write(
        &path,
        format!("#!/bin/sh\nsleep {DELAY}\nexec \"$YAL_REAL\" \"$@\"\n"),
    )
    .expect("the wrapper");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("an executable wrapper");
    path
}

/// Waits up to `limit` until `read` returns what is wanted. On a timeout it keeps a screenshot
/// and the markup of the window in the target directory and fails with the last value seen.
pub fn wait_within(
    window: &Window,
    limit: Duration,
    what: &str,
    want: &str,
    mut read: impl FnMut(&Window) -> Option<String>,
) {
    let deadline = Instant::now() + limit;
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

/// [`wait_within`] for [`WAIT`].
pub fn wait_until(
    window: &Window,
    what: &str,
    want: &str,
    read: impl FnMut(&Window) -> Option<String>,
) {
    wait_within(window, WAIT, what, want, read);
}

/// Saves what the window showed, for a failure report.
pub fn keep_evidence(window: &Window, what: &str) -> String {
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

/// One attribute of the first element that matches `css`.
pub fn attribute_of(window: &Window, css: &str, name: &str) -> Option<String> {
    let element = window.find(css)?;
    window.attribute(&element, name).ok().flatten()
}

/// The visible text of the first element that matches `css`.
pub fn text_of(window: &Window, css: &str) -> Option<String> {
    let element = window.find(css)?;
    window.text(&element).ok()
}

pub fn state_of(window: &Window) -> Option<String> {
    attribute_of(window, "[data-testid=status-state]", "data-state")
}

pub fn state_text(window: &Window) -> Option<String> {
    text_of(window, "[data-testid=status-state]")
}

/// The text an element holds, read in the page: WebDriver's rendered text of an element in a
/// line-clamped box, such as a list item's title, comes back empty.
pub fn content_of(window: &Window, css: &str) -> Option<String> {
    let selector = serde_json::to_string(css).expect("a selector");
    let script = format!(
        "const e = document.querySelector({selector}); return e ? e.textContent.trim() : null;"
    );
    window.execute(&script).ok()?.as_str().map(str::to_owned)
}

pub fn click(window: &Window, css: &str) {
    let element = window
        .wait_for(css, WAIT)
        .unwrap_or_else(|e| panic!("{css}: {e}; {}", keep_evidence(window, css)));
    window
        .click(&element)
        .unwrap_or_else(|e| panic!("clicking {css}: {e}"));
}

/// Waits until an element matches `css`, keeping evidence if none does in time.
pub fn wait_for(window: &Window, limit: Duration, css: &str) {
    if window.wait_for(css, limit).is_err() {
        panic!("nothing matched {css}; {}", keep_evidence(window, css));
    }
}
