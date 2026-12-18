//! The real Launcher window, opened in a Bench and driven through WebDriver (`tauri-driver` with
//! `WebKitWebDriver`). The window runs the real `ya-line` against a root inside the Bench, so what
//! it shows is compared with what `ya-line status` itself reports there.
//!
//! Needs `tauri-driver` (from `cargo install tauri-driver`), `WebKitWebDriver` and the tools a
//! Bench needs; see `docs/bench.md`. The `ya-line` it runs is `YA_LINE_TEST_BINARY`, else the one
//! Cargo built beside this test.

mod common;

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use bench::webdriver::Driver;
use bench::{Bench, Kind, Options};
use common::{
    WAIT, click, guide_done, launcher_binary, slow_ya_line, state_of, state_text, translated,
    translations, wait_until, ya_line_binary,
};
use ya_line::records::{Line, kind, parse_line};

/// The fields of the status record the real `ya-line status` prints with this root.
fn reported_state(bench: &Bench, ya_line: &Path, root: &OsStr) -> String {
    let output = bench
        .command(ya_line)
        .arg("status")
        .env("YA_LINE_ROOT", root)
        .output()
        .expect("ya-line status runs");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 output");
    stdout
        .lines()
        .find_map(|line| match parse_line(line) {
            Line::Record(record) if record.kind() == kind::STATUS => {
                record.get("state").map(str::to_owned)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no state in the output of ya-line status: {stdout}"))
}

/// One window in a Bench of `kind`: loading first, then what `ya-line status` reports, then the
/// change when an application appears in the Environment.
fn shows_what_ya_line_status_reports(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).only(&[])).expect("a Bench");
    let ya_line = ya_line_binary();
    let root = bench.dir().join("root");
    let reported = reported_state(&bench, &ya_line, root.as_os_str());
    assert_eq!(reported, "not-installed");
    guide_done(&bench, &ya_line, &root);

    let wrapper = slow_ya_line(&bench);
    let driver = Driver::start(
        &bench,
        &[
            ("YA_LINE_BIN", wrapper.as_os_str()),
            ("YA_LINE_REAL", ya_line.as_os_str()),
            ("YA_LINE_ROOT", root.as_os_str()),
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

    // An application appears in the Environment; `ya-line status` and the window both follow.
    let bin = root
        .join("data/environments/default/prefix/drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
        .join("AppData/Local/YaLineStandIn/bin");
    fs::create_dir_all(&bin).expect("the application's directory");
    fs::write(bin.join("stand-in-launcher.exe"), "MZ").expect("an entry point");
    let reported = reported_state(&bench, &ya_line, root.as_os_str());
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
fn window_shows_what_ya_line_status_reports_on_x11() {
    shows_what_ya_line_status_reports(Kind::X11);
}

#[test]
fn window_shows_what_ya_line_status_reports_on_sway() {
    shows_what_ya_line_status_reports(Kind::Sway);
}

/// The language: the setting wins over the system's; a real failure of `ya-line` shows its code and
/// translated message in the system's language.
#[test]
fn window_language_and_a_real_failure() {
    let mut bench = Bench::start(&Options::new(Kind::X11).only(&[])).expect("a Bench");
    bench.add_locale("ja_JP.UTF-8").expect("a Japanese locale");
    let ya_line = ya_line_binary();
    let ja = translations("ja");

    // The setting overrides the system's language (the Bench's is C.UTF-8, so English).
    let root = bench.dir().join("root");
    let set = bench
        .command(&ya_line)
        .args(["config", "set", "general.language", "ja"])
        .env("YA_LINE_ROOT", &root)
        .output()
        .expect("ya-line config set runs");
    assert!(set.status.success(), "{set:?}");
    guide_done(&bench, &ya_line, &root);
    let driver = Driver::start(
        &bench,
        &[
            ("YA_LINE_BIN", ya_line.as_os_str()),
            ("YA_LINE_ROOT", root.as_os_str()),
        ],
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

    // With a root ya-line refuses, every command fails with paths/relative-root; the window shows
    // the code and the message in the system's language, Japanese here.
    let driver = Driver::start(
        &bench,
        &[
            ("YA_LINE_BIN", ya_line.as_os_str()),
            ("YA_LINE_ROOT", OsStr::new("relative/root")),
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

/// A `ya-line` that writes what `ya-line report` prints to `$YA_LINE_TEE` as well, so that a test
/// sees the text the window was given; every other command is the real `ya-line`'s.
fn teeing_ya_line(bench: &Bench) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = bench.dir().join("bin/ya-line-tee");
    fs::create_dir_all(path.parent().expect("a directory")).expect("the directory");
    fs::write(
        &path,
        "#!/bin/sh\n\
         if [ \"$1\" = report ]; then\n\
         \"$YA_LINE_REAL\" \"$@\" >\"$YA_LINE_TEE\"\n\
         status=$?\n\
         cat \"$YA_LINE_TEE\"\n\
         exit \"$status\"\n\
         fi\n\
         exec \"$YA_LINE_REAL\" \"$@\"\n",
    )
    .expect("the wrapper");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("an executable wrapper");
    path
}

/// The Diagnostic report in the real window: built, then shown exactly as `ya-line report` printed
/// it; copied onto the X display's clipboard and saved where the user chose in GTK's file chooser,
/// both exactly as shown; and no request reached the Bench's server meanwhile.
#[test]
fn window_report_is_shown_copied_and_saved_as_ya_line_printed_it() {
    let bench = Bench::start(&Options::new(Kind::X11).only(&[bench::Fake::Http])).expect("a Bench");
    let ya_line = ya_line_binary();
    let root = bench.dir().join("root");
    guide_done(&bench, &ya_line, &root);
    let printed = bench.dir().join("printed.txt");
    let wrapper = teeing_ya_line(&bench);
    // The user's Documents folder, as the desktop names it; the window starts in the home, where a
    // dialog opened on the working directory would save.
    let documents = bench.home().join("Documents");
    fs::create_dir_all(&documents).expect("Documents");
    fs::write(
        bench.home().join(".config/user-dirs.dirs"),
        "XDG_DOCUMENTS_DIR=\"$HOME/Documents\"\n",
    )
    .expect("the user's folders");
    let driver = Driver::start(
        &bench,
        &[
            ("YA_LINE_BIN", wrapper.as_os_str()),
            ("YA_LINE_REAL", ya_line.as_os_str()),
            ("YA_LINE_ROOT", root.as_os_str()),
            ("YA_LINE_TEE", printed.as_os_str()),
        ],
    )
    .expect("tauri-driver starts");
    let window = driver.open(launcher_binary()).expect("the window opens");
    let en = translations("en");
    wait_until(&window, "the state", "not-installed", state_of);
    click(&window, "[data-testid=open-settings]");
    click(&window, "[data-testid=tab-maintenance]");
    click(&window, "[data-testid=report-build]");
    window
        .wait_for("[data-testid=report-preview]", WAIT)
        .expect("the report is shown");
    let shown = window
        .execute("return document.querySelector('[data-testid=report-preview]').textContent")
        .expect("the preview's text");
    let shown = shown.as_str().expect("text").to_owned();
    let printed = fs::read_to_string(&printed).expect("what ya-line report printed");
    assert_eq!(
        shown,
        printed.trim_end_matches('\n'),
        "the window shows another text"
    );
    assert!(shown.starts_with(ya_line::report::FIRST_LINE), "{shown}");

    // Copy: the text on the display's clipboard, as a program pasting it gets it.
    click(&window, "[data-testid=report-copy]");
    wait_until(
        &window,
        "Copy to be done",
        translated(&en, &["settings", "maintenance", "report", "copied"]),
        |w| {
            w.find("[data-testid=report-done]")
                .and_then(|e| w.text(&e).ok())
        },
    );
    let copied = bench
        .clipboard_text(WAIT)
        .expect("the clipboard can be asked")
        .expect("text on the clipboard");
    assert_eq!(copied, shown, "the clipboard holds another text");

    // Save: GTK's file chooser, answered as a person answers it, with a path typed in.
    let saved = bench.dir().join("saved/the report.txt");
    fs::create_dir_all(saved.parent().expect("a folder")).expect("the folder");
    click(&window, "[data-testid=report-save]");
    let title = translated(&en, &["settings", "maintenance", "report", "saveTitle"]);
    let found = bench
        .command("xdotool")
        .args(["search", "--sync", "--name", title])
        .output()
        .expect("xdotool runs");
    assert!(found.status.success(), "no file chooser: {found:?}");
    for args in [
        vec!["key", "--clearmodifiers", "ctrl+a"],
        vec!["type", "--delay", "20", &saved.to_string_lossy()],
        vec!["key", "Return"],
    ] {
        let done = bench
            .command("xdotool")
            .args(&args)
            .output()
            .expect("xdotool runs");
        assert!(done.status.success(), "xdotool {args:?}: {done:?}");
    }
    wait_until(
        &window,
        "Save to be done",
        translated(&en, &["settings", "maintenance", "report", "saved"]),
        |w| {
            w.find("[data-testid=report-done]")
                .and_then(|e| w.text(&e).ok())
        },
    );
    assert_eq!(
        fs::read_to_string(&saved).expect("the saved report"),
        shown,
        "the file holds another text"
    );

    // Saved again with a name alone: into the folder the dialog opened on, Documents, never the
    // window's working directory.
    let name = "only-a-name.txt";
    click(&window, "[data-testid=report-save]");
    let found = bench
        .command("xdotool")
        .args(["search", "--sync", "--name", title])
        .output()
        .expect("xdotool runs");
    assert!(found.status.success(), "no file chooser: {found:?}");
    for args in [
        vec!["key", "--clearmodifiers", "ctrl+a"],
        vec!["type", "--delay", "20", name],
        vec!["key", "Return"],
    ] {
        let done = bench
            .command("xdotool")
            .args(&args)
            .output()
            .expect("xdotool runs");
        assert!(done.status.success(), "xdotool {args:?}: {done:?}");
    }
    let landed = documents.join(name);
    let deadline = std::time::Instant::now() + WAIT;
    while !landed.is_file() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        !bench.home().join(name).exists(),
        "saved in the working directory"
    );
    assert_eq!(
        fs::read_to_string(&landed).expect("the report in Documents"),
        shown
    );

    assert!(
        bench.recorded(bench::Fake::Http).is_empty(),
        "a request reached the server"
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
