//! The main flow in the real Launcher window (ticket 08), driven through WebDriver in a Bench of
//! each kind, with the real `yal` and the Stand-in in LINE's place: Install shows the
//! Provisioning steps by name with their progress; Start, then Show with Stop beside it; closing
//! the window leaves the Session running, and the window opened again shows it running without a
//! flash of another state; Show and Stop with the real `yal`; and Stop while a start waits for the
//! application's window, which ends both for good.
//!
//! Needs what `window.rs` needs, the built Stand-in (`scripts/build-stand-in --here`) and the
//! pinned Runtime's archive (`scripts/fetch-test-assets`); `scripts/check` provides them all.

mod common;

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use bench::fakes::http::Trouble;
use bench::webdriver::{Driver, Window};
use bench::{Bench, Kind, Options};
use common::{
    WAIT, attribute_of, keep_evidence, launcher_binary, slow_yal, text_of, translated,
    translations, wait_until, wait_within, yal_binary,
};
use serde_json::Value;
use yal::records::{Line, Record, parse_line};
use yal::runtime::manifest::{BUILT_IN, Manifest};

/// The address the Stand-in's profile downloads its installer from.
const INSTALLER: &str = "stand-in.yal.invalid/stand-in-setup.exe";
/// How fast the installer is served, in bytes a second: slow enough to watch its download.
const INSTALLER_RATE: u64 = 150_000;
/// How long a step that provisions or starts the application may take.
const LONG: Duration = Duration::from_secs(300);

/// Notes, from the moment it runs, every state, primary action, step state and progress the
/// window shows, each when it changes, so that nothing it showed in passing is missed.
const OBSERVER: &str = r#"
const seen = { states: [], actions: [], primary: [], loading: [], progress: [], steps: {} };
window.__seen = seen;
const note = (list, value) => {
  if (value !== null && value !== undefined && list[list.length - 1] !== value) list.push(value);
};
const look = () => {
  const state = document.querySelector('[data-testid=status-state]');
  note(seen.states, state && state.getAttribute('data-state'));
  const primary = document.querySelector('[data-testid=action-primary]');
  note(seen.actions, primary && primary.getAttribute('data-action'));
  note(seen.primary, primary && primary.getAttribute('data-action') + '|' + primary.getAttribute('data-loading'));
  note(seen.loading, document.querySelector('[data-testid=status-loading]') !== null);
  for (const p of document.querySelectorAll('[data-testid=progress]')) {
    const numbers = p.querySelector('[data-testid=progress-numbers]');
    note(seen.progress, [
      p.getAttribute('data-step'),
      p.getAttribute('data-indeterminate'),
      p.getAttribute('data-total') || '',
      numbers ? numbers.textContent.trim() : '',
    ].join('|'));
  }
  for (const s of document.querySelectorAll('[data-testid=step]')) {
    const id = s.getAttribute('data-step');
    seen.steps[id] = seen.steps[id] || [];
    note(seen.steps[id], s.getAttribute('data-state'));
  }
};
look();
new MutationObserver(look).observe(document, {
  subtree: true, childList: true, attributes: true, characterData: true,
});
return true;
"#;

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
}

fn assets() -> PathBuf {
    std::env::var_os("YAL_TEST_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| target_dir().join("test-assets"))
}

/// A file of the built Stand-in.
fn built(file: &str) -> PathBuf {
    let path = target_dir().join("stand-in").join(file);
    assert!(
        path.is_file(),
        "{} is missing: run scripts/build-stand-in --here",
        path.display()
    );
    path
}

/// A Bench that serves the pinned Runtime and the Stand-in's installer, with a yal root inside.
struct Fixture {
    bench: Bench,
    root: PathBuf,
    yal: PathBuf,
}

impl Fixture {
    fn new(kind: Kind) -> Self {
        let bench = Bench::start(&Options::new(kind)).expect("a Bench");
        let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
        let pin = manifest.recommended();
        let archive = assets().join(pin.url.rsplit('/').next().expect("a file name"));
        assert!(
            archive.is_file(),
            "{} is missing: run scripts/fetch-test-assets",
            archive.display()
        );
        let served = bench.www().join(pin.url.trim_start_matches("https://"));
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        std::os::unix::fs::symlink(&archive, &served).expect("the archive is served");
        let installer = bench.www().join(INSTALLER);
        fs::create_dir_all(installer.parent().expect("a directory")).expect("www directories");
        fs::copy(built("stand-in-setup.exe"), &installer).expect("the installer is served");
        let root = bench.dir().join("yal-root");
        // The pinned Runtime, installed once for every test that shares it (a run that finds it
        // installed changes nothing), so that Provisioning finds its step satisfied.
        let yal = yal_binary();
        let installed = bench
            .command(&yal)
            .args(["runtime", "update"])
            .env("YAL_ROOT", target_dir().join("test-runtime"))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .expect("yal runtime update runs");
        assert!(
            installed.status.success(),
            "the pinned Runtime: {}",
            String::from_utf8_lossy(&installed.stdout)
        );
        let shared = target_dir().join("test-runtime/data/runtimes");
        fs::create_dir_all(root.join("data")).expect("the data directory");
        std::os::unix::fs::symlink(&shared, root.join("data/runtimes")).expect("linked");
        Self { bench, root, yal }
    }

    /// The status record the real `yal status` prints. Its output goes to a file: a program it
    /// starts, such as a Supervisor that adopts the Session, must not hold a pipe open.
    fn status(&self) -> Record {
        let path = self.bench.dir().join("status.out");
        let file = fs::File::create(&path).expect("a file for the output");
        let status = self
            .bench
            .command(&self.yal)
            .arg("status")
            .env("YAL_ROOT", &self.root)
            .stdin(Stdio::null())
            .stdout(file)
            .stderr(Stdio::null())
            .status()
            .expect("yal status runs");
        let mut text = String::new();
        fs::File::open(&path)
            .and_then(|mut f| f.read_to_string(&mut text))
            .expect("its output");
        assert!(status.success(), "yal status failed: {text}");
        text.lines()
            .find_map(|line| match parse_line(line) {
                Line::Record(record) if record.kind() == "status" => Some(record),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no status record in {text}"))
    }

    /// A WebDriver for windows that run `yal_bin` (the real `yal`, or a wrapper that runs it),
    /// with `extra` in their environment and so in the application's.
    fn driver(&self, yal_bin: &Path, extra: &[(&str, &OsStr)]) -> Driver {
        let mut env = vec![
            ("YAL_BIN", yal_bin.as_os_str()),
            ("YAL_REAL", self.yal.as_os_str()),
            ("YAL_ROOT", self.root.as_os_str()),
        ];
        env.extend_from_slice(extra);
        Driver::start(&self.bench, &env).expect("tauri-driver starts")
    }

    /// The Session logs, newest first: records and their times only (`docs/session.md`), for a
    /// failure report.
    fn session_logs(&self) -> String {
        let dir = self.root.join("state/logs/default");
        let mut out = String::new();
        for name in ["session.log", "session.1.log", "session.2.log"] {
            if let Ok(text) = fs::read_to_string(dir.join(name)) {
                out.push_str(&format!("--- {name}\n{text}"));
            }
        }
        out
    }

    /// Closes the Launcher window as a person would, through the compositor, which picks it by
    /// its class or application id, never by a title; then waits for the Launcher's end.
    fn close_window(&self) {
        let launchers = self.launchers();
        assert_eq!(launchers.len(), 1, "one Launcher window: {launchers:?}");
        let criterion = match self.bench.kind() {
            Kind::X11 => "[class=\"^Yal-launcher$\"] kill",
            Kind::Sway => "[app_id=\"^yal-launcher$\"] kill",
        };
        let closed = self
            .bench
            .msg(&[criterion])
            .expect("the compositor answers");
        assert!(closed.status.success(), "{closed:?}");
        eventually(WAIT, "the Launcher's end", || self.launchers().is_empty());
    }

    /// The Launcher windows' processes in the Bench.
    fn launchers(&self) -> Vec<u32> {
        let launcher = fs::canonicalize(launcher_binary()).expect("the Launcher");
        self.bench
            .processes()
            .into_iter()
            .filter(|pid| {
                fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == launcher)
            })
            .collect()
    }
}

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// The text an element holds, read in the page: WebDriver's rendered text of an element in a
/// line-clamped box, such as a list item's title, comes back empty.
fn content_of(window: &Window, css: &str) -> Option<String> {
    let selector = serde_json::to_string(css).expect("a selector");
    let script = format!(
        "const e = document.querySelector({selector}); return e ? e.textContent.trim() : null;"
    );
    window.execute(&script).ok()?.as_str().map(str::to_owned)
}

fn primary_action(window: &Window) -> Option<String> {
    attribute_of(window, "[data-testid=action-primary]", "data-action")
}

fn click(window: &Window, css: &str) {
    let element = window
        .wait_for(css, WAIT)
        .unwrap_or_else(|e| panic!("{css}: {e}; {}", keep_evidence(window, css)));
    window
        .click(&element)
        .unwrap_or_else(|e| panic!("clicking {css}: {e}"));
}

/// Waits until an element matches `css`, keeping evidence if none does in time.
fn wait_for(window: &Window, limit: Duration, css: &str) {
    if window.wait_for(css, limit).is_err() {
        panic!("nothing matched {css}; {}", keep_evidence(window, css));
    }
}

fn observe(window: &Window) {
    let installed = window.execute(OBSERVER).expect("the observer is installed");
    assert_eq!(installed, Value::Bool(true));
}

fn seen(window: &Window) -> Value {
    window
        .execute("return window.__seen;")
        .expect("what was seen")
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Waits until `check` holds, or fails after `limit` naming `what`.
fn eventually(limit: Duration, what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !check() {
        assert!(
            Instant::now() < deadline,
            "{what} did not happen within {limit:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn install_start_close_reopen_stop(kind: Kind) {
    let fixture = Fixture::new(kind);
    let en = translations("en");
    let installer_size = fs::metadata(fixture.bench.www().join(INSTALLER))
        .expect("the installer")
        .len();
    fixture
        .bench
        .http_trouble(&format!("/{INSTALLER}"), Trouble::Slow(INSTALLER_RATE));
    assert_eq!(get(&fixture.status(), "state"), "not-installed");

    // Install: the steps by name, with real numbers for the download and an indeterminate bar
    // where there are none.
    let driver = fixture.driver(&fixture.yal, &[]);
    let window = driver.open(launcher_binary()).expect("the window opens");
    observe(&window);
    wait_until(
        &window,
        "the primary action on an empty root",
        "install",
        primary_action,
    );
    assert_eq!(
        text_of(&window, "[data-testid=action-primary]").as_deref(),
        Some(translated(&en, &["action", "install"]))
    );
    click(&window, "[data-testid=action-primary]");
    wait_for(
        &window,
        LONG,
        "[data-testid=progress][data-step=prefix][data-indeterminate=yes]",
    );
    assert_eq!(
        content_of(&window, "[data-step=prefix] [data-testid=step-name]").as_deref(),
        Some(translated(&en, &["steps", "prefix"]))
    );
    assert_eq!(
        attribute_of(&window, "[data-testid=action-primary]", "data-action").as_deref(),
        Some("install")
    );
    wait_for(
        &window,
        LONG,
        "[data-testid=progress][data-step=download][data-indeterminate=no]",
    );
    let numbers = text_of(
        &window,
        "[data-step=download] [data-testid=progress-numbers]",
    )
    .unwrap_or_default();
    assert!(
        numbers.contains(" of "),
        "the download's numbers: {numbers:?}"
    );
    assert_eq!(
        attribute_of(&window, "[data-step=download]", "data-total"),
        Some(installer_size.to_string())
    );
    wait_within(
        &window,
        LONG,
        "the primary action once installed",
        "start",
        primary_action,
    );
    let record = seen(&window);
    let steps = &record["steps"];
    for id in ["runtime", "prefix", "graphics", "application"] {
        assert!(steps[id].is_array(), "step {id} was never shown: {record}");
    }
    assert_eq!(strings(&steps["runtime"]), ["satisfied"], "{record}");
    for id in ["prefix", "application"] {
        let states = strings(&steps[id]);
        assert_eq!(
            states.last().map(String::as_str),
            Some("applied"),
            "{id}: {record}"
        );
        assert!(states.iter().any(|s| s == "applying"), "{id}: {record}");
    }
    let progress = strings(&record["progress"]);
    let download = format!("download|no|{installer_size}|");
    assert!(
        progress
            .iter()
            .any(|p| p.starts_with(&download) && p.contains(" of ")),
        "the download's numbers were not shown: {record}"
    );
    assert!(
        progress.iter().any(|p| p.starts_with("install|yes|")),
        "the installer's run was not shown: {record}"
    );
    assert_eq!(get(&fixture.status(), "state"), "stopped");

    // Start: it says so while starting, then Show with Stop beside it.
    click(&window, "[data-testid=action-primary]");
    wait_until(&window, "the primary action while starting", "yes", |w| {
        attribute_of(
            w,
            "[data-testid=action-primary][data-action=start]",
            "data-loading",
        )
    });
    wait_within(
        &window,
        LONG,
        "the primary action once started",
        "show",
        primary_action,
    );
    wait_for(&window, WAIT, "[data-testid=action-stop]");
    let running = fixture.status();
    assert_eq!(get(&running, "state"), "running");
    assert_eq!(get(&running, "supervisor"), "running");
    assert_eq!(get(&running, "windows.main"), "1");
    // The observer may come after the window's first status, which the real yal sends at once:
    // the loading state's `none` is then not among what it saw.
    let mut actions = strings(&seen(&window)["actions"]);
    if actions.first().map(String::as_str) == Some("none") {
        actions.remove(0);
    }
    assert_eq!(
        actions,
        ["install", "start", "show"],
        "no other action showed"
    );

    // Closing the window as a person would.
    fixture.close_window();
    drop(window);
    drop(driver);
    let still = fixture.status();
    assert_eq!(
        get(&still, "state"),
        "running",
        "the Session outlives the window"
    );
    assert_eq!(get(&still, "supervisor"), "running");
    assert_eq!(get(&still, "windows.main"), "1");

    // Opened again, it says it is loading, then shows the running state and nothing else.
    let wrapper = slow_yal(&fixture.bench);
    let driver = fixture.driver(&wrapper, &[]);
    let window = driver
        .open(launcher_binary())
        .expect("the window opens again");
    observe(&window);
    wait_until(
        &window,
        "the primary action when reopened",
        "show",
        primary_action,
    );
    wait_for(&window, WAIT, "[data-testid=action-stop]");
    let record = seen(&window);
    assert_eq!(strings(&record["states"]), ["running"], "{record}");
    assert_eq!(strings(&record["actions"]), ["none", "show"], "{record}");
    // The loading button, then Show: not a disabled Unknown in between.
    assert_eq!(
        strings(&record["primary"]),
        ["none|yes", "show|no"],
        "{record}"
    );
    // Before the page has drawn anything the observer sees no loading state; the first thing
    // drawn is the loading state, whose action is `none`.
    assert!(
        strings(&record["loading"]).iter().any(|l| l == "true"),
        "it said it was loading first: {record}"
    );

    // Show: it says so while showing, then Show again, with nothing failed.
    click(&window, "[data-testid=action-primary]");
    wait_until(&window, "the Show button while showing", "yes", |w| {
        attribute_of(
            w,
            "[data-testid=action-primary][data-action=show]",
            "data-loading",
        )
    });
    wait_until(&window, "the Show button once shown", "no", |w| {
        attribute_of(
            w,
            "[data-testid=action-primary][data-action=show]",
            "data-loading",
        )
    });
    assert!(
        window.find("[data-testid=action-error]").is_none(),
        "yal show failed"
    );

    // Stop: it says so while stopping, then Start.
    click(&window, "[data-testid=action-stop]");
    wait_until(&window, "the Stop button while stopping", "yes", |w| {
        attribute_of(w, "[data-testid=action-stop]", "data-loading")
    });
    wait_within(
        &window,
        LONG,
        "the primary action once stopped",
        "start",
        primary_action,
    );
    let record = seen(&window);
    assert_eq!(
        strings(&record["states"]),
        ["running", "stopped"],
        "{record}"
    );
    assert_eq!(
        strings(&record["actions"]),
        ["none", "show", "start"],
        "{record}"
    );
    let stopped = fixture.status();
    assert_eq!(get(&stopped, "state"), "stopped");
    assert_eq!(get(&stopped, "processes"), "0");
    fixture.close_window();
    drop(window);
    drop(driver);

    // Stop while a start waits for the application's window: the Stand-in starts hidden, so its
    // start waits; Stop ends both, and nothing starts the application again.
    let driver = fixture.driver(
        &fixture.yal,
        &[("YAL_STANDIN_START_HIDDEN", OsStr::new("1"))],
    );
    let window = driver.open(launcher_binary()).expect("the window opens");
    wait_until(&window, "the primary action", "start", primary_action);
    click(&window, "[data-testid=action-primary]");
    wait_within(&window, LONG, "the state while starting", "running", |w| {
        attribute_of(w, "[data-testid=status-state]", "data-state")
    });
    assert_eq!(
        attribute_of(&window, "[data-testid=action-primary]", "data-loading").as_deref(),
        Some("yes"),
        "it says it is starting"
    );
    click(&window, "[data-testid=action-stop]");
    // A Stand-in stopped as it starts has no window for the end of session to ask yet, so the
    // stop may need its next level: up to forty seconds.
    let usable = Instant::now() + LONG;
    while window
        .find("[data-testid=action-primary][data-action=start][data-loading=no]:not([disabled])")
        .is_none()
    {
        assert!(
            Instant::now() < usable,
            "Start did not become usable again; {}\n{}",
            keep_evidence(&window, "start-after-stop"),
            fixture.session_logs()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let quiet = Instant::now() + Duration::from_secs(5);
    while Instant::now() < quiet {
        let now = fixture.status();
        assert_eq!(
            get(&now, "processes"),
            "0",
            "the application was started again"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(
        window.find("[data-testid=action-error]").is_none(),
        "a start that Stop ended is no failure"
    );

    window.close().expect("the window closes");
    drop(driver);
    let teardown = fixture.bench.stop().expect("the Bench stops");
    assert!(
        teardown.left.is_empty(),
        "left running: {:?}",
        teardown.left
    );
}

#[test]
fn the_main_flow_on_x11() {
    install_start_close_reopen_stop(Kind::X11);
}

#[test]
fn the_main_flow_on_sway() {
    install_start_close_reopen_stop(Kind::Sway);
}
