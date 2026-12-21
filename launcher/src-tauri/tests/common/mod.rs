//! What the tests of the real Launcher window share: the programs, the translations, waiting for
//! the window, and keeping evidence when it does not show what is wanted.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bench::Bench;
use bench::webdriver::{Element, Window};
use serde_json::Value;

/// How long the window may take to show something.
pub const WAIT: Duration = Duration::from_secs(30);

/// The directory of this build profile's programs (`target/debug`): the nearest one above this
/// test's own path that holds `ya-line`, inside Cargo's target directory. How deep below it Cargo
/// puts a test program differs between versions (`deps/`, or `build/<package>/<hash>/out/`), so the
/// levels are not counted; the search ends at the target directory, so that no `ya-line` above it
/// is ever taken for this build's.
fn profile_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().expect("the test's own path");
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent()?;
    exe.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(target) && *dir != target)
        .find(|dir| dir.join("ya-line").is_file())
        .map(Path::to_owned)
}

/// The `ya-line` the window runs: `YA_LINE_TEST_BINARY`, else the one Cargo built for this profile.
pub fn ya_line_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("YA_LINE_TEST_BINARY") {
        return path.into();
    }
    profile_dir().map(|dir| dir.join("ya-line")).unwrap_or_else(|| {
        panic!("no ya-line built for this test's profile: build it first (cargo build -p ya-line) or set YA_LINE_TEST_BINARY")
    })
}

pub fn launcher_binary() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_ya-line-launcher"))
}

/// The address the Stand-in's profile downloads its installer from.
pub const INSTALLER: &str = "stand-in.ya-line.invalid/stand-in-setup.exe";

/// The directory Cargo builds into.
pub fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
}

/// The downloaded test assets (`scripts/fetch-test-assets`).
pub fn assets() -> PathBuf {
    std::env::var_os("YA_LINE_TEST_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| target_dir().join("test-assets"))
}

/// A file of the built Stand-in, in the checkout's `target/stand-in` where
/// `scripts/build-stand-in` puts it, whatever directory Cargo builds into.
pub fn built(file: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/stand-in")
        .join(file);
    assert!(
        path.is_file(),
        "{} is missing: run scripts/build-stand-in --here",
        path.display()
    );
    path
}

/// Keeps the installation guide done in `root`, so that the window opens on its main view: for the
/// tests of the main view, which the guide takes the place of on a first install
/// (`docs/launcher.md`). The looks for a newer ya-line that the window makes as it opens are
/// switched off too ([`quiet_updates`]).
pub fn guide_done(bench: &Bench, ya_line: &Path, root: &Path) {
    let set = bench
        .command(ya_line)
        .args(["config", "set", "guide.step", "done"])
        .env("YA_LINE_ROOT", root)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("ya-line config set runs");
    assert!(set.status.success(), "{set:?}");
    quiet_updates(bench, ya_line, root);
}

/// Switches off, in `root`, the looks for a newer ya-line that the window makes as it opens while
/// the application does not run and that a Supervisor makes daily (`update.check`,
/// `docs/update.md`): each would be a request to the Bench's server, which a test of the window is
/// not about.
pub fn quiet_updates(bench: &Bench, ya_line: &Path, root: &Path) {
    let set = bench
        .command(ya_line)
        .args(["config", "set", "update.check", "false"])
        .env("YA_LINE_ROOT", root)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("ya-line config set runs");
    assert!(set.status.success(), "{set:?}");
}

/// Makes `bench` serve each font ya-line offers from where it downloads them, as installing
/// downloads those that cover what no font of the Host covers (`docs/fonts.md`): copies, which a
/// test may replace, but for the large one, a link to the test asset. The server serves the path it
/// is asked for decoded.
pub fn serve_fonts(bench: &Bench) {
    for offer in ya_line::fonts::OFFERS {
        let asset = assets().join(offer.url.rsplit('/').next().expect("a file name"));
        assert!(
            asset.is_file(),
            "{} is missing: run scripts/fetch-test-assets",
            asset.display()
        );
        let path = offer
            .url
            .trim_start_matches("https://")
            .replace("%5B", "[")
            .replace("%5D", "]");
        assert!(
            !path.contains('%'),
            "{path}: an escape this does not decode"
        );
        let served = bench.www().join(path);
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        if offer.size > 4_000_000 {
            std::os::unix::fs::symlink(&asset, &served).expect("the font is served");
        } else {
            fs::copy(&asset, &served).expect("the font is served");
        }
    }
}

/// Makes `bench` serve the pinned Runtime's archive, the Stand-in's installer and the fonts ya-line
/// offers from where their manifest, App profile and ya-line download them, and returns a ya-line
/// root in the Bench whose data directory has the pinned Runtime installed already: it is installed
/// once, with `ya-line`, for every test that shares it (a run that finds it installed changes
/// nothing), so that Provisioning finds its step satisfied.
pub fn serve_stand_in(bench: &Bench, ya_line: &Path) -> PathBuf {
    use ya_line::runtime::manifest::{BUILT_IN, Manifest};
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
    serve_fonts(bench);
    let installed = bench
        .command(ya_line)
        .args(["runtime", "update"])
        .env("YA_LINE_ROOT", target_dir().join("test-runtime"))
        // ya-line's overlay of the pinned Runtime, as scripts/fetch-test-assets builds it (ADR
        // 0009): a ya-line that is not the AppImage finds it only here.
        .env("YA_LINE_RUNTIME_OVERLAY", assets().join("runtime-overlay"))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .expect("ya-line runtime update runs");
    assert!(
        installed.status.success(),
        "the pinned Runtime: {}",
        String::from_utf8_lossy(&installed.stdout)
    );
    // Runtimes of the root's own, each a link into the store every run shares, as ya-line's own
    // tests have them: what ya-line records of the Runtimes it keeps, and what an update removes,
    // stay the root's.
    let root = bench.dir().join("ya-line-root");
    let store = target_dir().join("test-runtime/data/runtimes");
    let own = root.join("data/runtimes");
    fs::create_dir_all(&own).expect("the root's Runtimes");
    for entry in fs::read_dir(&store)
        .expect("the store")
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.')
            || !path.join("ya-line-runtime.toml").is_file()
        {
            continue;
        }
        std::os::unix::fs::symlink(&path, own.join(entry.file_name())).expect("a Runtime linked");
    }
    // The first-run notice acknowledged, as a test that installs is not about the notice.
    let acknowledged = bench
        .command(ya_line)
        .args(["notice", "--acknowledge"])
        .env("YA_LINE_ROOT", &root)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("ya-line notice runs");
    assert!(acknowledged.status.success(), "{acknowledged:?}");
    quiet_updates(bench, ya_line, &root);
    root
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

/// A `ya-line` that waits, each time it is run, until it may go on, and then is the real one, named
/// by `YA_LINE_REAL`: what the window shows meanwhile stays until the test has seen it.
pub struct HeldYaLine {
    pub program: PathBuf,
    go: PathBuf,
}

impl HeldYaLine {
    /// One that waits from the start.
    pub fn new(bench: &Bench) -> Self {
        let held = Self {
            program: bench.dir().join("bin/ya-line-held"),
            go: bench.dir().join("ya-line-may-go-on"),
        };
        fs::create_dir_all(held.program.parent().expect("a directory")).expect("the directory");
        fs::write(
            &held.program,
            format!(
                "#!/bin/sh\nwhile [ ! -e \"{}\" ]; do sleep 0.1; done\n\
                 exec \"$YA_LINE_REAL\" \"$@\"\n",
                held.go.display()
            ),
        )
        .expect("the wrapper");
        fs::set_permissions(&held.program, fs::Permissions::from_mode(0o755))
            .expect("an executable wrapper");
        held
    }

    /// Lets those that wait go on, and every later one, until [`Self::hold`].
    pub fn release(&self) {
        fs::write(&self.go, "").expect("the file that lets it go on");
    }

    /// Has each one run from now on wait again.
    pub fn hold(&self) {
        fs::remove_file(&self.go).expect("the file that let it go on");
    }
}

/// Answers GTK's file chooser named `title`, on an X11 Bench, as a person does: once it is shown
/// and has the focus, `path` is typed in place of what its name field holds, and Return pressed.
/// The dialog is made and named before it is shown, and gets the focus after that: keys sent sooner
/// would go to the window behind it. Keeps evidence of `window` when none is shown in time.
pub fn answer_file_chooser(bench: &Bench, window: &Window, title: &str, path: &str) {
    let xdotool = |args: &[&str]| {
        let run = bench.command("xdotool").args(args).output();
        run.expect("xdotool runs")
    };
    let shown = || {
        let found = xdotool(&["search", "--onlyvisible", "--name", title]);
        let ids = String::from_utf8_lossy(&found.stdout).into_owned();
        ids.lines().next().map(str::to_owned)
    };
    let within = Instant::now() + WAIT;
    let dialog = loop {
        if let Some(id) = shown() {
            break id;
        }
        assert!(
            Instant::now() < within,
            "no file chooser named {title:?} within {WAIT:?}; {}",
            keep_evidence(window, "file chooser")
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    for args in [
        &["windowactivate", "--sync", &dialog][..],
        &["key", "--clearmodifiers", "ctrl+a"],
        &["type", "--delay", "20", path],
        &["key", "Return"],
    ] {
        let done = xdotool(args);
        assert!(done.status.success(), "xdotool {args:?}: {done:?}");
    }
    // Gone, so that the next one of that name is another.
    while shown().is_some() {
        assert!(
            Instant::now() < within + WAIT,
            "the file chooser named {title:?} did not close"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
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

/// Saves what the window showed, for a failure report, in `window-test` beside the profile's
/// programs (`target/debug/window-test`).
pub fn keep_evidence(window: &Window, what: &str) -> String {
    let dir = profile_dir()
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("window-test");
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

/// Clicks the first element that matches `css`, once a person could: see [`click_found`].
pub fn click(window: &Window, css: &str) {
    let selector = serde_json::to_string(css).expect("a selector");
    click_found(window, css, &format!("document.querySelector({selector})"));
}

/// Clicks the element that the script expression `find` yields, once a person could: when it is
/// shown, nothing covers its centre, and it has kept its place for a moment. Being in the page is
/// not enough: an overlay that is still opening is transparent, lets the pointer through to what
/// lies under it and moves, and a WebDriver click lands wherever the element's centre is, so an
/// early click presses something else. A disabled control takes no pointer events, so this waits
/// for it to be enabled. Even so a page on a busy machine can move the element between the look and
/// the click, which then lands beside it and presses nothing: the element is clicked again until a
/// click reached it ([`click_reaches`]). Fails at once when `find` is a broken script, and
/// otherwise, when no click reached it within [`WAIT`], with the last reason, keeping evidence.
pub fn click_found(window: &Window, what: &str, find: &str) {
    // "at X Y WIDTH HEIGHT" when the element can be clicked, else why it cannot.
    let probe = format!(
        "const e = {find}; if (!e) return 'it is not in the page'; \
         e.scrollIntoView({{ block: 'nearest', inline: 'nearest' }}); \
         for (let a = e; a; a = a.parentElement) {{ \
           const s = getComputedStyle(a); \
           if (s.display === 'none') return 'it is not displayed'; \
           if (s.visibility === 'hidden') return 'it is hidden'; \
           if (s.opacity === '0') return 'it is transparent'; \
         }} \
         const r = e.getBoundingClientRect(); \
         if (!r.width || !r.height) return 'it has no size'; \
         const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); \
         if (!hit) return 'nothing takes the pointer at its centre'; \
         if (!e.contains(hit)) {{ \
           const c = typeof hit.className === 'string' ? hit.className.trim() : ''; \
           return 'its centre goes to ' + hit.tagName.toLowerCase() + \
             (c ? '.' + c.split(/\\s+/).join('.') : ''); \
         }} \
         return 'at ' + [r.x, r.y, r.width, r.height].join(' ');"
    );
    let deadline = Instant::now() + WAIT;
    let mut last: Option<String> = None;
    loop {
        let seen = match window.execute(&probe) {
            Ok(value) => value.as_str().unwrap_or_default().to_owned(),
            Err(e) if e.to_string().contains("javascript error") => {
                panic!("looking for {what} failed: {e}");
            }
            // The page may be loading; try again.
            Err(e) => e.to_string(),
        };
        let place = seen.strip_prefix("at ").map(str::to_owned);
        let why = if place.is_some() && place == last {
            match window.find_by_script(&format!("return {find};")) {
                Some(element) => match click_reaches(window, &element, find) {
                    Ok(true) => return,
                    Ok(false) => {
                        eprintln!("{what}: a click landed beside it; clicking again");
                        "the click landed beside it".to_owned()
                    }
                    Err(e) => format!("the click was refused: {e}"),
                },
                None => "it went away".to_owned(),
            }
        } else if place.is_some() {
            "it moves".to_owned()
        } else {
            seen
        };
        if Instant::now() > deadline {
            let kept = keep_evidence(window, what);
            panic!("{what} could not be clicked: {why}; {kept}");
        }
        last = place;
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Clicks `element`, which the script expression `find` yields, and says whether it received the
/// click: the page notes the first click that arrives anywhere in it. A page that is gone after the
/// click, with its note, was changed by it.
fn click_reaches(window: &Window, element: &Element, find: &str) -> bench::Result<bool> {
    window.execute(&format!(
        "const e = {find}; const press = {{ arrived: false, reached: false }}; \
         window.yaLinePress = press; \
         window.addEventListener('click', (click) => {{ \
           press.arrived = true; press.reached = !!e && e.contains(click.target); \
         }}, {{ capture: true, once: true }});"
    ))?;
    window.click(element)?;
    // The driver answers once the page has handled the click; a click that lands on nothing at all
    // never arrives, so this does not wait long for one.
    let given_up = Instant::now() + Duration::from_secs(2);
    loop {
        let press = window.execute(
            "const press = window.yaLinePress; \
             return !press || press.reached ? 'reached' : press.arrived ? 'beside' : 'none';",
        );
        match press.as_ref().map(|value| value.as_str()) {
            Ok(Some("beside")) => return Ok(false),
            Ok(Some("none")) if Instant::now() < given_up => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(Some("none")) => return Ok(false),
            _ => return Ok(true),
        }
    }
}

/// Waits until an element matches `css`, keeping evidence if none does in time.
pub fn wait_for(window: &Window, limit: Duration, css: &str) {
    if window.wait_for(css, limit).is_err() {
        panic!("nothing matched {css}; {}", keep_evidence(window, css));
    }
}

/// The page the guide shows, by its name.
pub fn page_of(window: &Window) -> Option<String> {
    attribute_of(window, "[data-testid=guide]", "data-page")
}

/// Clicks `css` on the page `from` and waits until the guide shows `to`.
pub fn press_to(window: &Window, css: &str, from: &str, to: &str) {
    click(window, css);
    wait_until(window, &format!("the page after {from}"), to, page_of);
}
