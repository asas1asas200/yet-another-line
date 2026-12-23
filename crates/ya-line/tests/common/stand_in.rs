//! The Stand-in (docs/stand-in.md) in a Prefix of its own inside a Bench, on the Managed runtime:
//! installed by its own installer, started through its launcher as its App profile says, driven
//! through its control interface, and observed from outside: its windows on the X display by
//! Structural signals, classified with its App profile; its tray icon at the Bench's XEmbed tray,
//! its state told by the profile's tray rules; its version in the registry.
//!
//! Needs the built Stand-in in `target/stand-in` (`scripts/build-stand-in --here`) and the pinned
//! Runtime's archive in the test-asset directory (`scripts/fetch-test-assets`); `scripts/check`
//! runs both first. No network is used.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::x11::XWindow;
use bench::{Bench, Fake};
use serde_json::Value;
use ya_line::profile::{IconImage, Profile, WindowClass, WindowFacts};
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

use super::{Run, ya_line_binary};

/// How long one observable change may take to show where nothing promises when it does: long, as a
/// machine that runs a dozen tests with Wine at once has other work, and only a failure waits so
/// long.
pub const SOON: Duration = Duration::from_secs(60);

pub fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
}

pub fn assets() -> PathBuf {
    std::env::var_os("YA_LINE_TEST_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| target_dir().join("test-assets"))
}

/// The built Stand-in: `target/stand-in`.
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

/// Waits until `check` gives a value, failing with `what` after `SOON`.
pub fn eventually<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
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

/// Gives the ya-line root `root` Runtimes of its own, after `bench` has installed the pinned one in
/// the store every run shares ([`managed_runtime`]): its `data/runtimes` holds a link, by
/// identifier, to the pinned Runtime of the store. ya-line's record of the Runtimes it keeps, its
/// install lock, and what an update removes are then the root's own: removing a link leaves the
/// store as it is, and no test changes what another runs on. The pinned one alone: the
/// store keeps the Runtimes earlier pins installed, and an Environment keeps a Runtime it finds
/// installed until an update, so that a test given one of those would run on a former pin.
pub fn runtimes_from_store(bench: &Bench, root: &Path) {
    runtimes_into(bench, &root.join("data/runtimes"));
}

/// [`runtimes_from_store`] into the Runtimes' folder `own` of a layout of any kind, such as the
/// desktop's own one, whose data folder is not below a root.
pub fn runtimes_into(bench: &Bench, own: &Path) {
    managed_runtime(bench);
    let pinned = Manifest::parse(BUILT_IN)
        .expect("the built-in manifest")
        .recommended()
        .id
        .clone();
    let store = target_dir().join("test-runtime/data/runtimes");
    let own = own.to_owned();
    fs::create_dir_all(&own).expect("the Runtimes' folder");
    for entry in fs::read_dir(&store)
        .expect("the store")
        .filter_map(Result::ok)
    {
        let path = entry.path();
        let installed = path.join(ya_line::runtime::STAMP).is_file();
        if entry.file_name().to_string_lossy() != pinned.as_str() || !installed {
            continue;
        }
        std::os::unix::fs::symlink(&path, own.join(entry.file_name())).expect("a Runtime linked");
    }
}

/// The pinned Runtime's `wine`, installed by `ya-line runtime update` from `bench`'s HTTP server
/// into a root under the target directory that every run shares: ya-line installs it once, and its
/// lock makes a concurrent update wait for the first.
pub fn managed_runtime(bench: &Bench) -> PathBuf {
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
    // A Bench that serves it already, such as a Fixture's, serves it as it is.
    if !served.exists() {
        std::os::unix::fs::symlink(&archive, &served).expect("the archive is served");
    }
    let run = Run::from(
        bench
            .command(ya_line_binary())
            .args(["runtime", "update"])
            .env("YA_LINE_ROOT", target_dir().join("test-runtime"))
            .env(ya_line::runtime::OVERLAY_VAR, super::runtime_overlay())
            .output()
            .expect("ya-line runs"),
    );
    run.assert_exit_matches_errors();
    assert_eq!(run.status, 0, "{}", run.stdout);
    let wine = PathBuf::from(run.first("runtime").get("path").expect("a wine"));
    // A store an older ya-line installed has no record of the Runtime's files, which Repair would
    // take for a Runtime to install again: it gets one, as ya-line records a Runtime it installs.
    let dir = wine
        .parent()
        .and_then(Path::parent)
        .expect("the Runtime's directory");
    if !dir.join(ya_line::runtime::seal::FILE).is_file() {
        ya_line::runtime::seal::seal(dir).expect("the store's Runtime recorded");
    }
    wine
}

/// What a program printed, and how it ended.
pub struct Finished {
    pub status: std::process::ExitStatus,
    pub stdout: String,
}

/// Runs a command to its end, failing the test when it takes longer than `limit`: a program that
/// waits for input it will never get must not hang the suite. Its output goes to a file, not a
/// pipe: the programs a Wine program starts, and the wine server, inherit its output and outlive
/// it, so a pipe would never end.
pub fn finish(mut command: Command, limit: Duration) -> Finished {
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

/// A Stand-in in a Prefix of its own inside a Bench.
pub struct StandIn<'a> {
    pub bench: &'a Bench,
    pub wine: PathBuf,
    pub prefix: PathBuf,
    pub profile: Profile,
    /// Where the running Stand-in's control interface answers, once it did. It listens on a port
    /// the system gives it and writes that down, as one chosen for it here could be another
    /// program's by the time it starts.
    pub port: Option<u16>,
    pub control: Option<(BufReader<TcpStream>, TcpStream)>,
}

impl<'a> StandIn<'a> {
    pub fn new(bench: &'a Bench, wine: PathBuf) -> Self {
        Self {
            bench,
            wine,
            prefix: bench.dir().join("prefix"),
            profile: Profile::built_in("stand-in").expect("the Stand-in's profile"),
            port: None,
            control: None,
        }
    }

    /// A Stand-in that comes installed, in the Prefix `prefix`, which must not be there: a copy of
    /// the prepared Environment's ([`super::prepared`]), with what ya-line's Provisioning set in it.
    /// Wine's stand-alone tray window is off there (`ShowSystray`), as the Tray bridge asks of a
    /// Prefix (ADR 0007).
    pub fn prepared(bench: &'a Bench, wine: PathBuf, prefix: PathBuf) -> Self {
        super::prepared::prefix_alone(bench, &prefix);
        Self {
            prefix,
            ..Self::new(bench, wine)
        }
    }

    /// Has Wine show its stand-alone tray window, as it does in a Prefix that does not say: before
    /// anything runs in the Prefix, in the registry's file.
    pub fn turn_on_wine_tray_window(&self) {
        let file = self.prefix.join("user.reg");
        let registry = fs::read_to_string(&file).expect("user.reg");
        let off = "\"ShowSystray\"=dword:00000000\n";
        assert_eq!(registry.matches(off).count(), 1, "ShowSystray in user.reg");
        fs::write(&file, registry.replace(off, "")).expect("user.reg");
    }

    pub fn wine(&self) -> Command {
        let mut command = self.bench.command(&self.wine);
        command
            .env("USER", ya_line::environment::WINDOWS_USER)
            .env("LOGNAME", ya_line::environment::WINDOWS_USER)
            .env("WINEPREFIX", &self.prefix)
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
            .stdin(Stdio::null());
        command
    }

    /// Runs the installer the way the profile says, unattended and within its time.
    pub fn install(&self) {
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
    pub fn local_app_data(&self) -> PathBuf {
        let users = self.prefix.join("drive_c/users");
        fs::read_dir(&users)
            .expect("the Prefix has users")
            .filter_map(Result::ok)
            .map(|e| e.path().join("AppData/Local"))
            .find(|p| p.join("YaLineStandIn").is_dir())
            .expect("the Stand-in is installed for a user")
    }

    /// The profile's entry point, on the Host.
    pub fn entry(&self) -> PathBuf {
        let path = &self.profile.entry.path;
        let rest = path
            .strip_prefix("%LOCALAPPDATA%\\")
            .expect("the entry lies in %LOCALAPPDATA%");
        rest.split('\\')
            .fold(self.local_app_data(), |dir, part| dir.join(part))
    }

    /// The file in which the Stand-in writes the port of its control interface.
    fn port_file(&self) -> PathBuf {
        self.local_app_data().join("YaLineStandIn/control.port")
    }

    /// Starts the Stand-in through its entry point and waits for the launcher to end. The port that
    /// one before it wrote down is forgotten: another program, such as another test's Stand-in, may
    /// listen there by now.
    pub fn start(&mut self) {
        if self.control.is_none() {
            self.port = None;
            let _ = fs::remove_file(self.port_file());
        }
        let mut command = self.wine();
        command
            .arg(self.entry())
            .args(&self.profile.entry.arguments);
        let output = finish(command, SOON);
        assert!(
            output.status.success(),
            "the launcher failed: {}",
            output.status
        );
    }

    /// Asks the running Stand-in one command, connecting first when needed; it must succeed.
    pub fn ask(&mut self, command: &str) -> Value {
        let answer = self.answer(command);
        assert_eq!(answer["ok"], true, "{command}: {answer}");
        answer
    }

    /// Asks one command that must fail, and returns its reason.
    pub fn refused(&mut self, command: &str) -> String {
        let answer = self.answer(command);
        assert_eq!(answer["ok"], false, "{command}: {answer}");
        answer["error"].as_str().unwrap_or_default().to_owned()
    }

    /// Asks one command and returns its answer, whatever it is.
    pub fn answer(&mut self, command: &str) -> Value {
        if self.control.is_none() {
            let known = self.port;
            let file = self.port_file();
            let (port, stream) = eventually("the control interface to answer", || {
                let port = match known {
                    Some(port) => port,
                    None => fs::read_to_string(&file).ok()?.trim().parse().ok()?,
                };
                Some((port, TcpStream::connect(("127.0.0.1", port)).ok()?))
            });
            self.port = Some(port);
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
    pub fn wait<T>(&mut self, what: &str, mut check: impl FnMut(&mut Self) -> Option<T>) -> T {
        let deadline = Instant::now() + SOON;
        loop {
            if let Some(value) = check(self) {
                return value;
            }
            if Instant::now() > deadline {
                panic!(
                    "{what} did not happen within {SOON:?}; the display held:\n{}\n\
                     processes of the Prefix running: {}; the Bench's programs that ended: {:?}",
                    self.dump(),
                    ya_line::procs::members(&self.prefix).len(),
                    self.bench.ended_programs()
                );
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// The Stand-in's windows, one line each, for failure messages.
    pub fn dump(&self) -> String {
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
    pub fn disconnect(&mut self) {
        self.control = None;
    }

    pub fn state(&mut self) -> Value {
        self.ask("state")
    }

    /// The Stand-in's windows on the display, as its profile attributes them: windows whose
    /// process is one of the profile's images. The Prefix has windows of Wine's own as well.
    pub fn windows(&self) -> Vec<XWindow> {
        self.bench
            .x11_windows()
            .expect("the display can be read")
            .into_iter()
            .filter(|w| {
                w.pid
                    .and_then(ya_line::procs::image)
                    .is_some_and(|image| self.profile.is_application_image(&image))
            })
            .collect()
    }

    pub fn class_of(&self, window: &XWindow) -> WindowClass {
        self.profile.classify(&WindowFacts {
            override_redirect: window.override_redirect,
            transient: window.transient_for.is_some(),
            width: window.width,
            height: window.height,
            image: None,
        })
    }

    /// The viewable windows by class.
    pub fn viewable(&self) -> HashMap<WindowClass, Vec<XWindow>> {
        let mut by_class: HashMap<WindowClass, Vec<XWindow>> = HashMap::new();
        for window in self.windows().into_iter().filter(|w| w.viewable) {
            by_class
                .entry(self.class_of(&window))
                .or_default()
                .push(window);
        }
        by_class
    }

    pub fn count(&self, class: WindowClass) -> usize {
        self.viewable().get(&class).map_or(0, Vec::len)
    }

    /// The Shadow windows that belong to `window`, mapped or not.
    pub fn shadows_of(&self, window: u32) -> Vec<XWindow> {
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
    pub fn check_shadows(&mut self, windows: &[(u32, &str)]) {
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
    pub fn processes(&self) -> Vec<u32> {
        self.bench
            .processes()
            .into_iter()
            .filter(|pid| {
                ya_line::procs::image(*pid)
                    .is_some_and(|name| name.eq_ignore_ascii_case("stand-in.exe"))
            })
            .collect()
    }

    /// The installed version, as the profile says to read it, through Wine's `reg`.
    pub fn registry_version(&self) -> String {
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
    pub fn docked_icon(&self) -> Option<u32> {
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
    pub fn tray_state(&self) -> Option<String> {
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
    /// docked icon answers a click near its middle; one near its corner does not reach it. The
    /// pointer leaves the icon then: over one it rests on, Wine shows a tooltip, which is a window
    /// of Wine's shell that the tray tests watch for.
    pub fn click_tray_icon(&self) {
        let icon = self.docked_icon().expect("a docked tray icon");
        let (width, height) = self
            .bench
            .x11_windows()
            .expect("the display can be read")
            .into_iter()
            .find(|w| w.id == icon)
            .map_or((24, 24), |w| (w.width, w.height));
        let (icon, middle) = (icon.to_string(), (height / 2).to_string());
        let mut command = self.bench.command("xdotool");
        command.args(["mousemove", "--window", &icon]);
        command.args([&(width / 2).to_string(), &middle, "click", "1"]);
        command.args(["mousemove", "--window", &icon]);
        command.args([&(width * 2).to_string(), &middle]);
        let output = finish(command, SOON);
        assert!(output.status.success(), "xdotool: {}", output.status);
    }
}
