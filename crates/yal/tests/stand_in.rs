//! The Stand-in (docs/stand-in.md) on the Managed runtime in both Bench kinds: installed by its own
//! installer, started through its launcher as its App profile says, driven through its control
//! interface, and observed from outside: its windows on the X display by Structural signals,
//! classified with its App profile; its tray icon at the Bench's XEmbed tray, its state told by
//! the profile's tray rules; its link at the Bench's opener; its version in the registry.
//!
//! Needs the built Stand-in in `target/stand-in` (`scripts/build-stand-in --here`) and the pinned
//! Runtime's archive in the test-asset directory (`scripts/fetch-test-assets`); `scripts/check`
//! runs both first. No network is used.

mod common;

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::x11::XWindow;
use bench::{Bench, Fake, Kind, Options};
use common::{Run, yal_binary};
use serde_json::Value;
use yal::profile::{IconImage, Profile, WindowClass, WindowFacts};
use yal::runtime::manifest::{BUILT_IN, Manifest};

/// How long one observable change may take to show.
const SOON: Duration = Duration::from_secs(30);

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

/// The built Stand-in: `target/stand-in`.
fn built(file: &str) -> PathBuf {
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

/// Waits until `check` gives a value, failing with `what` after `SOON`.
fn eventually<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + SOON;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "{what} did not happen within {SOON:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The pinned Runtime's `wine`, installed by `yal runtime update` from `bench`'s HTTP server into
/// a root under the target directory that every run shares: yal installs it once, and its lock
/// makes a concurrent update wait for the first.
fn managed_runtime(bench: &Bench) -> PathBuf {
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
    let run = Run::from(
        bench
            .command(yal_binary())
            .args(["runtime", "update"])
            .env("YAL_ROOT", target_dir().join("test-runtime"))
            .output()
            .expect("yal runs"),
    );
    run.assert_exit_matches_errors();
    assert_eq!(run.status, 0, "{}", run.stdout);
    PathBuf::from(run.first("runtime").get("path").expect("a wine"))
}

/// What a program printed, and how it ended.
struct Finished {
    status: std::process::ExitStatus,
    stdout: String,
}

/// Runs a command to its end, failing the test when it takes longer than `limit`: a program that
/// waits for input it will never get must not hang the suite. Its output goes to a file, not a
/// pipe: the programs a Wine program starts, and the wine server, inherit its output and outlive
/// it, so a pipe would never end.
fn finish(mut command: Command, limit: Duration) -> Finished {
    let mut out = tempfile::tempfile().expect("a file for the output");
    let mut child = command
        .stdout(out.try_clone().expect("a second handle"))
        .stderr(Stdio::null())
        .spawn()
        .expect("the program starts");
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().expect("the program can be waited for") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{command:?} did not end within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stdout = String::new();
    out.seek(SeekFrom::Start(0))
        .expect("the output can be read");
    out.read_to_string(&mut stdout)
        .expect("the output can be read");
    Finished { status, stdout }
}

/// A free port on the loopback interface.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("a free port")
        .port()
}

/// A Stand-in in a Prefix of its own inside a Bench.
struct StandIn<'a> {
    bench: &'a Bench,
    wine: PathBuf,
    prefix: PathBuf,
    profile: Profile,
    port: u16,
    control: Option<(BufReader<TcpStream>, TcpStream)>,
}

impl<'a> StandIn<'a> {
    fn new(bench: &'a Bench, wine: PathBuf) -> Self {
        Self {
            bench,
            wine,
            prefix: bench.dir().join("prefix"),
            profile: Profile::built_in("stand-in").expect("the Stand-in's profile"),
            port: free_port(),
            control: None,
        }
    }

    fn wine(&self) -> Command {
        let mut command = self.bench.command(&self.wine);
        command
            .env("WINEPREFIX", &self.prefix)
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
            .stdin(Stdio::null());
        command
    }

    /// Runs the installer the way the profile says, unattended and within its time.
    fn install(&self) {
        let mut command = self.wine();
        command
            .arg(built("stand-in-setup.exe"))
            .args(&self.profile.installer.arguments);
        let output = finish(command, self.profile.installer.timeout);
        assert!(
            output.status.success(),
            "the installer failed: {}",
            output.status
        );
    }

    /// `%LOCALAPPDATA%` of the Prefix, on the Host.
    fn local_app_data(&self) -> PathBuf {
        let users = self.prefix.join("drive_c/users");
        fs::read_dir(&users)
            .expect("the Prefix has users")
            .filter_map(Result::ok)
            .map(|e| e.path().join("AppData/Local"))
            .find(|p| p.join("YalStandIn").is_dir())
            .expect("the Stand-in is installed for a user")
    }

    /// The profile's entry point, on the Host.
    fn entry(&self) -> PathBuf {
        let path = &self.profile.entry.path;
        let rest = path
            .strip_prefix("%LOCALAPPDATA%\\")
            .expect("the entry lies in %LOCALAPPDATA%");
        rest.split('\\')
            .fold(self.local_app_data(), |dir, part| dir.join(part))
    }

    /// Starts the Stand-in through its entry point and waits for the launcher to end. A Stand-in
    /// that is not running gets a fresh control port: the last one may still be held by the
    /// connection to the one before.
    fn start(&mut self) {
        if self.control.is_none() {
            self.port = free_port();
        }
        let mut command = self.wine();
        command
            .arg(self.entry())
            .args(&self.profile.entry.arguments)
            .env("YAL_STANDIN_CONTROL_PORT", self.port.to_string());
        let output = finish(command, SOON);
        assert!(
            output.status.success(),
            "the launcher failed: {}",
            output.status
        );
    }

    /// Asks the running Stand-in one command, connecting first when needed; it must succeed.
    fn ask(&mut self, command: &str) -> Value {
        let answer = self.answer(command);
        assert_eq!(answer["ok"], true, "{command}: {answer}");
        answer
    }

    /// Asks one command that must fail, and returns its reason.
    fn refused(&mut self, command: &str) -> String {
        let answer = self.answer(command);
        assert_eq!(answer["ok"], false, "{command}: {answer}");
        answer["error"].as_str().unwrap_or_default().to_owned()
    }

    /// Asks one command and returns its answer, whatever it is.
    fn answer(&mut self, command: &str) -> Value {
        if self.control.is_none() {
            let port = self.port;
            let stream = eventually("the control interface to answer", || {
                TcpStream::connect(("127.0.0.1", port)).ok()
            });
            stream.set_read_timeout(Some(SOON)).expect("a read timeout");
            let reader = BufReader::new(stream.try_clone().expect("a second handle"));
            self.control = Some((reader, stream));
        }
        let (reader, writer) = self.control.as_mut().expect("connected");
        writeln!(writer, "{command}").expect("the command is sent");
        let mut line = String::new();
        reader.read_line(&mut line).expect("an answer");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{command}: {e}: {line:?}"))
    }

    /// Waits until `check` gives a value; on failure, says what the display held.
    fn wait<T>(&mut self, what: &str, mut check: impl FnMut(&mut Self) -> Option<T>) -> T {
        let deadline = Instant::now() + SOON;
        loop {
            if let Some(value) = check(self) {
                return value;
            }
            if Instant::now() > deadline {
                panic!(
                    "{what} did not happen within {SOON:?}; the display held:\n{}",
                    self.dump()
                );
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// The Stand-in's windows, one line each, for failure messages.
    fn dump(&self) -> String {
        let screen = self.bench.screen_size().ok();
        self.windows()
            .iter()
            .map(|w| {
                format!(
                    "{:#x} {:?} viewable={} override={} {}x{}{:+}{:+} transient={:?} type={:?} screen={screen:?}",
                    w.id,
                    self.class_of(w),
                    w.viewable,
                    w.override_redirect,
                    w.width,
                    w.height,
                    w.x,
                    w.y,
                    w.transient_for,
                    w.window_type,
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Forgets the connection, after the Stand-in ended.
    fn disconnect(&mut self) {
        self.control = None;
    }

    fn state(&mut self) -> Value {
        self.ask("state")
    }

    /// The Stand-in's windows on the display, as its profile attributes them: windows whose
    /// process is one of the profile's images. The Prefix has windows of Wine's own as well.
    fn windows(&self) -> Vec<XWindow> {
        self.bench
            .x11_windows()
            .expect("the display can be read")
            .into_iter()
            .filter(|w| {
                w.pid
                    .and_then(yal::procs::image)
                    .is_some_and(|image| self.profile.is_application_image(&image))
            })
            .collect()
    }

    fn class_of(&self, window: &XWindow) -> WindowClass {
        self.profile.classify(&WindowFacts {
            override_redirect: window.override_redirect,
            transient: window.transient_for.is_some(),
            width: window.width,
            height: window.height,
        })
    }

    /// The viewable windows by class.
    fn viewable(&self) -> HashMap<WindowClass, Vec<XWindow>> {
        let mut by_class: HashMap<WindowClass, Vec<XWindow>> = HashMap::new();
        for window in self.windows().into_iter().filter(|w| w.viewable) {
            by_class
                .entry(self.class_of(&window))
                .or_default()
                .push(window);
        }
        by_class
    }

    fn count(&self, class: WindowClass) -> usize {
        self.viewable().get(&class).map_or(0, Vec::len)
    }

    /// The Shadow windows that belong to `window`, mapped or not.
    fn shadows_of(&self, window: u32) -> Vec<XWindow> {
        self.windows()
            .into_iter()
            .filter(|w| w.transient_for == Some(window) && self.class_of(w) == WindowClass::Shadow)
            .collect()
    }

    /// Checks the Shadow windows of the given windows (X window, and its name in the `rects`
    /// answer): four each, 12 pixels wide, override-redirect, placed exactly along the edges of
    /// the window's rectangle as Windows sees it, and mapped exactly where they lie on the
    /// screen. Windows' rectangle can differ from where the window manager put the X window (under
    /// sway a tiled window keeps its maximized rectangle); the Shadow windows follow Windows', as
    /// LINE's do.
    fn check_shadows(&mut self, windows: &[(u32, &str)]) {
        let screen = self.bench.screen_size().expect("the screen's size");
        for &(window, name) in windows {
            self.wait("the Shadow windows to follow their window", |si| {
                let rect = si.ask("rects")[name].clone();
                let edge = |i: usize| rect[i].as_i64().map(|v| v as i32);
                let (l, t, r, b) = (edge(0)?, edge(1)?, edge(2)?, edge(3)?);
                let t12 = 12;
                let mut expected = vec![
                    (l - t12, t, t12 as u32, (b - t) as u32),
                    (l - t12, t - t12, (r - l + 2 * t12) as u32, t12 as u32),
                    (r, t, t12 as u32, (b - t) as u32),
                    (l - t12, b, (r - l + 2 * t12) as u32, t12 as u32),
                ];
                let shadows = si.shadows_of(window);
                let mut placed: Vec<(i32, i32, u32, u32)> = shadows
                    .iter()
                    .map(|s| (s.x, s.y, s.width, s.height))
                    .collect();
                expected.sort_unstable();
                placed.sort_unstable();
                let settled = placed == expected
                    && shadows
                        .iter()
                        .all(|s| s.override_redirect && s.viewable == s.on_screen(screen));
                settled.then_some(())
            });
        }
    }

    /// The process IDs of the running main program. Wine puts a program's Windows command line
    /// in its process's command line; the process's name is no guide, since a program that names
    /// its main thread renames the process (the Stand-in's is `main`).
    fn processes(&self) -> Vec<u32> {
        self.bench
            .processes()
            .into_iter()
            .filter(|pid| {
                yal::procs::image(*pid)
                    .is_some_and(|name| name.eq_ignore_ascii_case("stand-in.exe"))
            })
            .collect()
    }

    /// The installed version, as the profile says to read it, through Wine's `reg`.
    fn registry_version(&self) -> String {
        let key = format!("HKCU\\{}", self.profile.version.registry_key);
        let mut command = self.wine();
        command.args([
            "reg",
            "query",
            &key,
            "/v",
            &self.profile.version.registry_value,
        ]);
        let output = finish(command, SOON);
        output
            .stdout
            .lines()
            .find(|l| l.contains(&self.profile.version.registry_value))
            .and_then(|l| l.split_whitespace().last())
            .unwrap_or_default()
            .to_owned()
    }

    /// The tray icon docked at the Bench's XEmbed tray, if one is.
    fn docked_icon(&self) -> Option<u32> {
        let mut docked: Vec<u32> = Vec::new();
        for event in self.bench.recorded(Fake::XEmbed) {
            let window = event["window"].as_u64().map(|w| w as u32);
            match (event["event"].as_str(), window) {
                (Some("dock"), Some(w)) => docked.push(w),
                (Some("undock"), Some(w)) => docked.retain(|d| *d != w),
                _ => {}
            }
        }
        docked.last().copied()
    }

    /// The tray icon's state, told from its pixels by the profile's rules; `None` while there is
    /// no icon or no rule knows its picture.
    fn tray_state(&self) -> Option<String> {
        let icon = self.docked_icon()?;
        let pixels = self.bench.pixels(icon).ok()?;
        let image = IconImage {
            width: pixels.width,
            height: pixels.height,
            pixels: pixels.rgb,
        };
        self.profile.tray_state(&image).map(|s| s.state.clone())
    }

    /// Clicks the middle of the docked tray icon with the left button, as a person does. Wine's
    /// docked icon answers a click near its middle; one near its corner does not reach it.
    fn click_tray_icon(&self) {
        let icon = self.docked_icon().expect("a docked tray icon");
        let (width, height) = self
            .bench
            .x11_windows()
            .expect("the display can be read")
            .into_iter()
            .find(|w| w.id == icon)
            .map_or((24, 24), |w| (w.width, w.height));
        let mut command = self.bench.command("xdotool");
        command.args([
            "mousemove",
            "--window",
            &icon.to_string(),
            &(width / 2).to_string(),
            &(height / 2).to_string(),
            "click",
            "1",
        ]);
        let output = finish(command, SOON);
        assert!(output.status.success(), "xdotool: {}", output.status);
    }
}

fn exercise(kind: Kind) {
    let bench = Bench::start(&Options::new(kind)).expect("a Bench");
    let wine = managed_runtime(&bench);
    let mut si = StandIn::new(&bench, wine);

    // Installed unattended into the user's local application data, with its version recorded.
    si.install();
    let bin = si.local_app_data().join("YalStandIn/bin");
    for file in ["stand-in.exe", "stand-in-launcher.exe"] {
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
    assert_eq!(opened[0].args, ["https://example.com/yal-stand-in"]);
    fs::write(si.prefix.join("drive_c/yal-pick.txt"), "picked").expect("a file to pick");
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
    let chosen = si.ask(r"file-dialog-choose C:\yal-pick.txt");
    assert_eq!(chosen["chosen"], r"C:\yal-pick.txt");
    let state = si.state();
    assert_eq!(
        (state["file_dialog"].clone(), state["chosen"].clone()),
        (false.into(), r"C:\yal-pick.txt".into())
    );
    si.wait("the file dialog to close", |si| {
        (si.count(WindowClass::Other) == 0).then_some(())
    });

    assert_eq!(si.ask("dpi")["dpi"], 96);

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
