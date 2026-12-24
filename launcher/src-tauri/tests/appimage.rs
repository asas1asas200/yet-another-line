//! The built AppImage (`docs/appimage.md`): a Session started from it gets the
//! environment the AppImage was started with, and outlives the Launcher window and the AppImage
//! file; a newer AppImage leaves a Supervisor of another version running, reports it and restarts
//! it on request; its window installs and starts the application through the installation guide
//! with Next alone; the Launcher window opens from it on the oldest supported
//! distribution and on a current rolling one, in both kinds of Bench, and closing it unmounts the
//! image; and what is left mounted inside a Bench is unmounted before the Bench's directory is
//! removed.
//!
//! These need a built AppImage, `YA_LINE_APPIMAGE`, with FUSE to mount it, the built Stand-in, the
//! pinned Runtime's archive, the fonts ya-line offers among the test assets, `tauri-driver` and
//! WebKitWebDriver, a static `ya-line-bench` (`YA_LINE_BENCH_STATIC`) and the distributions'
//! images: `scripts/check-appimage` provides them all and runs these. They are ignored otherwise.

mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use bench::webdriver::Driver;
use bench::{Bench, Kind, Options};
use common::{
    attribute_of, click, page_of, press_to, serve_stand_in, wait_until, wait_within, ya_line_binary,
};
use serde_json::Value;
use ya_line::records::{Line, Record, parse_line};

/// How long anything a test waits for may take.
const SOON: Duration = Duration::from_secs(60);
/// How long a command that provisions may take.
const LONG: Duration = Duration::from_secs(300);
/// A variable the AppImage is started with, which every program of the Session must have.
const MARKER: (&str, &str) = ("YA_LINE_TEST_LAUNCHED", "from-the-desktop");
/// The variables of the AppImage's runtime and of the GTK plugin's hook: none may reach a program
/// of the Session.
const BUNDLER: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "YA_LINE_LAUNCH_ENVIRONMENT",
    "GTK_DATA_PREFIX",
    "GTK_THEME",
    "GTK_EXE_PREFIX",
    "GTK_PATH",
    "GTK_IM_MODULE_FILE",
    "GDK_PIXBUF_MODULE_FILE",
    "GDK_BACKEND",
    "GSETTINGS_SCHEMA_DIR",
    "GI_TYPELIB_PATH",
    "GIO_EXTRA_MODULES",
];

fn appimage() -> PathBuf {
    std::env::var_os("YA_LINE_APPIMAGE")
        .map(PathBuf::from)
        .expect("YA_LINE_APPIMAGE names the AppImage to test")
}

fn eventually<T>(what: &str, limit: Duration, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "{what} did not happen within {limit:?}"
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// A process's environment, by name.
fn environ(pid: u32) -> BTreeMap<OsString, OsString> {
    let bytes = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    bytes
        .split(|b| *b == 0)
        .filter(|e| !e.is_empty())
        .filter_map(|entry| {
            let at = entry.iter().position(|b| *b == b'=')?;
            Some((
                OsString::from_vec(entry[..at].to_vec()),
                OsString::from_vec(entry[at + 1..].to_vec()),
            ))
        })
        .collect()
}

fn pids() -> Vec<u32> {
    fs::read_dir("/proc")
        .expect("/proc")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect()
}

/// The processes of this test's ya-line root whose program's path ends with `program`.
fn running(root: &Path, program: &str) -> Vec<u32> {
    let wanted = OsString::from(root.as_os_str());
    pids()
        .into_iter()
        .filter(|pid| {
            fs::read_link(format!("/proc/{pid}/exe"))
                .is_ok_and(|exe| exe.to_string_lossy().ends_with(program))
                && environ(*pid).get(&OsString::from("YA_LINE_ROOT")) == Some(&wanted)
        })
        .collect()
}

/// The Supervisors of this test's ya-line root, but for a program that one of them is starting.
fn supervisors(root: &Path) -> Vec<u32> {
    let wanted = OsString::from(root.as_os_str());
    let found: Vec<u32> = pids()
        .into_iter()
        .filter(|pid| {
            let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            cmdline.split(|b| *b == 0).nth(1) == Some(b"supervise".as_slice())
                && environ(*pid).get(&OsString::from("YA_LINE_ROOT")) == Some(&wanted)
        })
        .collect();
    bench::procs::without_children(&found)
}

/// Whether `path` is inside an AppImage mounted in `tmp`, where the AppImage's runtime mounts the
/// image of each AppImage process (`.mount_` and a random part).
fn in_an_image(path: &Path, tmp: &Path) -> bool {
    path.strip_prefix(tmp).is_ok_and(|rest| {
        rest.components()
            .next()
            .is_some_and(|c| c.as_os_str().to_string_lossy().starts_with(".mount_"))
    })
}

/// Whether a process runs a program, works in a directory, maps a file or holds a descriptor of
/// anything inside an AppImage mounted in `tmp`.
fn uses_an_image(pid: u32, tmp: &Path) -> bool {
    let inside = |path: PathBuf| in_an_image(&path, tmp);
    let descriptors = fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|fd| fs::read_link(fd.path()).ok());
    fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(inside)
        || fs::read_link(format!("/proc/{pid}/cwd")).is_ok_and(inside)
        || fs::read_to_string(format!("/proc/{pid}/maps"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.split_whitespace().nth(5))
            .any(|file| in_an_image(Path::new(file), tmp))
        || descriptors.into_iter().any(inside)
}

/// The AppImages mounted in `tmp` now.
fn mounted(tmp: &Path) -> Vec<PathBuf> {
    fs::read_to_string("/proc/self/mountinfo")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(PathBuf::from)
        .filter(|point| in_an_image(point, tmp))
        .collect()
}

/// Checks that an environment carries the launch environment's marker and nothing of the
/// AppImage: none of the runtime's or the hook's variables unless the launch environment has it
/// with the same value, and no value that names the image.
fn assert_launch_environment(
    what: &str,
    env: &BTreeMap<OsString, OsString>,
    launch: &BTreeMap<OsString, OsString>,
    image_dir: &Path,
) {
    let marker = env.get(&OsString::from(MARKER.0));
    assert_eq!(
        marker,
        Some(&OsString::from(MARKER.1)),
        "{what} lacks the launch environment's {}",
        MARKER.0
    );
    for name in BUNDLER {
        let name = OsString::from(name);
        assert!(
            env.get(&name).is_none_or(|v| launch.get(&name) == Some(v)),
            "{what} has {name:?}={:?}",
            env.get(&name)
        );
    }
    let image = image_dir.as_os_str().as_encoded_bytes();
    for (name, value) in env {
        let value = value.as_encoded_bytes();
        assert!(
            !value.windows(image.len()).any(|w| w == image),
            "{what} has {name:?} naming the image: {value:?}"
        );
    }
}

/// What `ya-line --version` prints after `ya-line `.
fn version_of(ya_line: &Path) -> String {
    let out = Command::new(ya_line)
        .arg("--version")
        .output()
        .expect("ya-line --version runs");
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .strip_prefix("ya-line ")
        .expect("ya-line's banner")
        .to_owned()
}

/// A Bench with the Stand-in served, a ya-line root, and a copy of the AppImage to delete.
struct Fixture {
    bench: Bench,
    root: PathBuf,
    image: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let bench = Bench::start(&Options::new(Kind::X11)).expect("a Bench");
        let root = serve_stand_in(&bench, &ya_line_binary());
        // The AppImage installs LINE unless the configuration names another App profile
        // (`docs/app-profile.md`): these tests choose the Stand-in, which the Bench serves.
        let chosen = bench
            .command(ya_line_binary())
            .args(["config", "set", "environment.default.profile", "stand-in"])
            .env("YA_LINE_ROOT", &root)
            .stdin(Stdio::null())
            .output()
            .expect("ya-line config set runs");
        assert!(
            chosen.status.success(),
            "the Stand-in's App profile is chosen"
        );
        let image = bench.dir().join("ya-line-x86_64.AppImage");
        fs::copy(appimage(), &image).expect("the AppImage is copied");
        fs::set_permissions(&image, fs::Permissions::from_mode(0o755)).expect("executable");
        Self { bench, root, image }
    }

    /// The AppImage with `args`, started as from the desktop: the Bench's environment, the ya-line
    /// root and the marker.
    fn appimage(&self, args: &[&str]) -> Command {
        let mut command = self.bench.command(&self.image);
        command
            .args(args)
            .env("YA_LINE_ROOT", &self.root)
            .env(MARKER.0, MARKER.1)
            .stdin(Stdio::null());
        command
    }

    /// The environment the AppImage is started with.
    fn launch_environment(&self) -> BTreeMap<OsString, OsString> {
        let command = self.appimage(&[]);
        command
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_owned(), v?.to_owned())))
            .collect()
    }

    /// The Bench's temporary directory, where the AppImage's runtime mounts the image.
    fn tmp(&self) -> PathBuf {
        self.bench
            .env()
            .find(|(name, _)| *name == "TMPDIR")
            .map(|(_, dir)| PathBuf::from(dir))
            .expect("the Bench sets TMPDIR")
    }

    /// The copy of ya-line the data directory holds.
    fn copy(&self) -> PathBuf {
        self.root.join("data/bin/ya-line")
    }

    /// Runs a command to its end and returns its records; it must succeed.
    fn run(&self, mut command: Command, limit: Duration) -> Vec<Record> {
        let out = self.bench.dir().join("command.out");
        let file = fs::File::create(&out).expect("a file for the output");
        let mut child = command
            .stdout(file)
            .stderr(Stdio::null())
            .spawn()
            .expect("the command starts");
        let status = eventually("the command to end", limit, || child.try_wait().ok()?);
        let text = fs::read_to_string(&out).unwrap_or_default();
        assert!(status.success(), "{command:?} failed: {text}");
        text.lines()
            .filter_map(|line| match parse_line(line) {
                Line::Record(record) => Some(record),
                Line::Text(_) => None,
            })
            .collect()
    }

    fn status_with(&self, command: Command) -> Record {
        self.run(command, SOON)
            .into_iter()
            .find(|r| r.is("status"))
            .expect("a status record")
    }

    /// The Launcher window, opened from the AppImage: the process of the window and its X window.
    fn open_window(&self) -> (Child, u32, u32) {
        let log_path = self.bench.dir().join("appimage.log");
        let log = fs::File::create(&log_path).expect("a log");
        let mut child = self
            .appimage(&[])
            .stdout(log.try_clone().expect("a second handle"))
            .stderr(log)
            .spawn()
            .expect("the AppImage starts");
        let launcher = eventually("the Launcher window's process", SOON, || {
            if let Ok(Some(status)) = child.try_wait() {
                panic!(
                    "the AppImage ended ({status}): {}",
                    fs::read_to_string(&log_path).unwrap_or_default()
                );
            }
            running(&self.root, "/usr/bin/ya-line-launcher")
                .first()
                .copied()
        });
        let window = eventually("the Launcher window on the screen", SOON, || {
            let windows = self.bench.x11_windows().ok()?;
            windows
                .iter()
                .find(|w| w.viewable && w.pid == Some(launcher) && w.width > 100)
                .map(|w| w.id)
        });
        (child, launcher, window)
    }

    /// Closes the window as a person does, through the window manager, and waits for the
    /// AppImage to end.
    fn close_window(&self, mut child: Child, window: u32) {
        let out = self
            .bench
            .msg(&[&format!("[id={window}] kill")])
            .expect("i3-msg runs");
        assert!(out.status.success(), "{out:?}");
        eventually("the AppImage to end", SOON, || child.try_wait().ok()?);
    }

    fn prefix(&self) -> PathBuf {
        self.root.join("data/environments/default/prefix")
    }

    fn members(&self) -> Vec<u32> {
        ya_line::procs::members(&self.prefix())
            .iter()
            .map(|p| p.pid)
            .collect()
    }

    /// The running `stand-in.exe` processes of the Session.
    fn stand_in(&self) -> Vec<u32> {
        self.members()
            .into_iter()
            .filter(|pid| {
                ya_line::procs::image(*pid).is_some_and(|i| i.eq_ignore_ascii_case("stand-in.exe"))
            })
            .collect()
    }

    /// Asks the Stand-in one command; it must succeed.
    fn ask(&self, command: &str) -> Value {
        let port_file = eventually("the Stand-in's control port", SOON, || {
            let users = self.prefix().join("drive_c/users");
            fs::read_dir(users)
                .ok()?
                .filter_map(Result::ok)
                .map(|u| u.path().join("AppData/Local/YaLineStandIn/control.port"))
                .find(|p| p.is_file())
        });
        let port: u16 = fs::read_to_string(port_file)
            .expect("the port")
            .trim()
            .parse()
            .expect("a port number");
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("the control interface");
        stream.set_read_timeout(Some(SOON)).expect("a timeout");
        let mut writer = stream.try_clone().expect("a second handle");
        writeln!(writer, "{command}").expect("sent");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .expect("an answer");
        let answer: Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(answer["ok"], true, "{command}: {answer}");
        answer
    }

    /// Checks that the Session runs on: the same programs, the application answering, and the
    /// copy of ya-line reporting it running.
    fn assert_runs_on(&self, application: &[u32]) {
        assert_eq!(self.stand_in(), application, "the application went on");
        self.ask("state");
        let mut status = self.bench.command(self.copy());
        status.arg("status").env("YA_LINE_ROOT", &self.root);
        let record = self.status_with(status);
        assert_eq!(record.get("state"), Some("running"));
    }

    fn stop(&self) {
        let mut stop = self.bench.command(self.copy());
        stop.arg("stop").env("YA_LINE_ROOT", &self.root);
        self.run(stop, LONG);
        assert!(self.members().is_empty(), "the Prefix still has programs");
    }
}

/// A Session started from the AppImage's window gets the environment the AppImage was started
/// with, not the window's, in every program: the Supervisor, Wine's programs, and a Host program
/// the application starts. Its Supervisor runs from the copy in the data directory, and no program
/// of the Session runs, works in, maps or holds anything of an image, or the runtime's pipe that
/// keeps an image mounted: each image is unmounted once the process that opened it ends, and the
/// Session outlives the window and the AppImage file (ADR 0003).
#[test]
#[ignore = "needs a built AppImage; scripts/check-appimage runs it"]
fn a_session_from_the_appimage_gets_the_launch_environment_and_outlives_the_window_and_the_file() {
    let f = Fixture::new();
    let tmp = f.tmp();
    let launch = f.launch_environment();
    let (window, launcher, window_id) = f.open_window();
    // The window has the hook's variables and the image's; what the window runs starts from it.
    let window_env = environ(launcher);
    let image_dir = PathBuf::from(
        window_env
            .get(&OsString::from("APPDIR"))
            .expect("the window knows its image"),
    );
    assert!(window_env.contains_key(&OsString::from("GTK_PATH")));
    assert_eq!(mounted(&tmp), std::slice::from_ref(&image_dir));
    // The copy is there before anything is started.
    assert_eq!(
        fs::read(f.copy()).expect("the copy in the data directory"),
        fs::read(image_dir.join("usr/bin/ya-line")).expect("the image's ya-line")
    );

    // A start as the window's runs: with the window's environment and in its directory, from a
    // process of an image, which holds what the image's runtime passes on. It goes through the
    // AppImage, which mounts the image again.
    let mut start = f.bench.command(&f.image);
    start
        .arg("start")
        .env_clear()
        .envs(&window_env)
        .current_dir(fs::read_link(format!("/proc/{launcher}/cwd")).expect("its directory"));
    f.run(start, LONG);
    let application = f.stand_in();
    assert!(!application.is_empty(), "the application runs");
    eventually("the start's image to be unmounted", SOON, || {
        (mounted(&tmp) == std::slice::from_ref(&image_dir)).then_some(())
    });

    let [supervisor] = supervisors(&f.root)[..] else {
        panic!("one Supervisor runs");
    };
    assert_eq!(
        fs::read_link(format!("/proc/{supervisor}/exe")).expect("its program"),
        fs::canonicalize(f.copy()).expect("the copy")
    );
    // The Supervisor's environment is the launch environment exactly.
    assert_eq!(environ(supervisor), launch, "the Supervisor's environment");
    for pid in f.members().into_iter().chain([supervisor]) {
        assert!(!uses_an_image(pid, &tmp), "process {pid} uses an image");
        assert_launch_environment(
            &format!("process {pid}"),
            &environ(pid),
            &launch,
            &image_dir,
        );
    }
    // A Host program: the application opens its link in the Host's browser through Wine.
    f.ask("link");
    let opened = eventually("the Host's opener to run", SOON, || {
        f.bench.opened().into_iter().next()
    });
    let opener_env: BTreeMap<OsString, OsString> = opened
        .env
        .iter()
        .filter_map(|e| {
            let (name, value) = e.split_once('=')?;
            Some((OsString::from(name), OsString::from(value)))
        })
        .collect();
    assert_launch_environment("the Host's opener", &opener_env, &launch, &image_dir);
    // ya-line hands the link to the Host itself: the opener gets the launch environment
    // exactly, nothing of Wine's or ya-line's, but what the shell that runs it sets for itself.
    let shell_own = ["PWD", "OLDPWD", "SHLVL", "_"].map(OsString::from);
    let opener_own: BTreeMap<OsString, OsString> = opener_env
        .into_iter()
        .filter(|(name, _)| !shell_own.contains(name))
        .collect();
    assert_eq!(opener_own, launch, "the Host's opener's environment");
    assert_eq!(
        opened.args,
        ["https://example.com/ya-line-stand-in"],
        "the link the opener got"
    );
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        f.bench.opened().len(),
        1,
        "the opener was called more than once"
    );

    // The window closes, and its image is unmounted with it.
    f.close_window(window, window_id);
    eventually("every image to be unmounted", SOON, || {
        mounted(&tmp).is_empty().then_some(())
    });
    f.assert_runs_on(&application);
    // The AppImage file goes.
    fs::remove_file(&f.image).expect("the AppImage is deleted");
    f.assert_runs_on(&application);
    assert_eq!(supervisors(&f.root), [supervisor]);
    f.stop();
    f.bench.stop().expect("the Bench stops");
}

/// The AppImage's own ya-line, written over to be of another version, as the ya-line of an AppImage
/// built from another commit is. Returns it and its version.
fn image_ya_line_of_another_version(f: &Fixture) -> (PathBuf, String) {
    let dir = f.bench.dir().join("extracted");
    fs::create_dir_all(&dir).expect("a directory");
    let status = f
        .bench
        .command(&f.image)
        .args(["--appimage-extract", "usr/bin/ya-line"])
        .current_dir(&dir)
        .stdout(Stdio::null())
        .status()
        .expect("the AppImage extracts");
    assert!(status.success());
    let ya_line = dir.join("squashfs-root/usr/bin/ya-line");
    let version = version_of(&ya_line);
    let (release, build) = version.split_once('+').expect("a build identifier");
    let other = format!("{release}+{}", "0".repeat(build.len()));
    let bytes = fs::read(&ya_line).expect("ya-line");
    let mut patched = Vec::with_capacity(bytes.len());
    let mut rest = bytes.as_slice();
    while let Some(at) = rest
        .windows(version.len())
        .position(|w| w == version.as_bytes())
    {
        patched.extend_from_slice(&rest[..at]);
        patched.extend_from_slice(other.as_bytes());
        rest = &rest[at + version.len()..];
    }
    patched.extend_from_slice(rest);
    let path = f.bench.dir().join("ya-line-of-another-version");
    fs::write(&path, patched).expect("written");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
    assert_eq!(version_of(&path), other);
    (path, other)
}

/// A newer AppImage that finds a Supervisor of another version running leaves it running, though
/// its start puts its own copy of ya-line in place; it reports the other version, and replaces the
/// Supervisor only on request, by one that takes the Session over (ADR 0003).
#[test]
#[ignore = "needs a built AppImage; scripts/check-appimage runs it"]
fn a_newer_appimage_leaves_a_supervisor_of_another_version_running_and_restarts_it_on_request() {
    let f = Fixture::new();
    let (other_ya_line, other) = image_ya_line_of_another_version(&f);
    let mut start = f.bench.command(&other_ya_line);
    start.arg("start").env("YA_LINE_ROOT", &f.root);
    f.run(start, LONG);
    let [old] = supervisors(&f.root)[..] else {
        panic!("one Supervisor runs");
    };
    let application = f.stand_in();

    let (window, _, window_id) = f.open_window();
    let this = version_of(&f.copy());
    assert_ne!(this, other, "the AppImage put its own copy in place");
    assert_eq!(supervisors(&f.root), [old], "the Supervisor runs on");
    let status = f.status_with(f.appimage(&["status"]));
    assert_eq!(status.get("supervisor.version"), Some(other.as_str()));
    assert_eq!(status.get("supervisor.current"), Some("no"));

    let records = f.run(f.appimage(&["restart-supervisor"]), SOON);
    let restarted = records
        .iter()
        .find(|r| r.is("supervisor"))
        .expect("a supervisor record");
    assert_eq!(restarted.get("state"), Some("restarted"));
    assert_eq!(restarted.get("previous"), Some(other.as_str()));
    assert_eq!(restarted.get("version"), Some(this.as_str()));
    // The window's status stream may start a Supervisor at the same moment; the one that does not
    // get the Session's lock ends at once.
    let new = eventually("one Supervisor to run", SOON, || {
        match supervisors(&f.root)[..] {
            [one] => Some(one),
            _ => None,
        }
    });
    assert_ne!(new, old);
    assert_eq!(
        fs::read_link(format!("/proc/{new}/exe")).expect("its program"),
        fs::canonicalize(f.copy()).expect("the copy")
    );
    f.assert_runs_on(&application);
    let status = f.status_with(f.appimage(&["status"]));
    assert_eq!(status.get("supervisor.current"), Some("yes"));

    // The new Supervisor holds nothing of the image it was started through.
    f.close_window(window, window_id);
    eventually("every image to be unmounted", SOON, || {
        mounted(&f.tmp()).is_empty().then_some(())
    });
    f.stop();
    f.bench.stop().expect("the Bench stops");
}

/// The AppImage's own window, with the WebKit and the ya-line it carries, takes a first install
/// through the installation guide as `guide.rs` takes the development build's: I understand and
/// Next alone install the Stand-in, and Start LINE starts it. WebDriver drives the window the
/// AppImage opens, with the clicks `guide.rs` makes.
#[test]
#[ignore = "needs a built AppImage; scripts/check-appimage runs it"]
fn next_alone_in_the_appimages_window_installs_and_starts_the_application() {
    let f = Fixture::new();
    // A first run: the notice not acknowledged yet, and nothing of the guide kept.
    let mut unset = f.bench.command(ya_line_binary());
    unset
        .args(["config", "set", "notice.acknowledged", "0"])
        .env("YA_LINE_ROOT", &f.root);
    f.run(unset, SOON);
    let driver = Driver::start(&f.bench, &[("YA_LINE_ROOT", f.root.as_os_str())])
        .expect("tauri-driver starts");
    let window = driver.open(&f.image).expect("the AppImage's window opens");
    wait_until(&window, "the guide's first page", "welcome", page_of);
    click(&window, "[data-testid=notice-acknowledge]");
    wait_until(&window, "Your computer", "computer", page_of);
    for (from, to) in [
        ("computer", "languages"),
        ("languages", "typing"),
        ("typing", "display"),
        ("display", "folders"),
        ("folders", "login"),
    ] {
        press_to(&window, "[data-testid=guide-next]", from, to);
    }
    press_to(&window, "[data-testid=guide-install]", "login", "install");
    wait_within(&window, LONG, "Done", "finish", page_of);
    click(&window, "[data-testid=guide-start]");
    wait_within(
        &window,
        LONG,
        "the main view's Show once the application runs",
        "show",
        |w| attribute_of(w, "[data-testid=action-primary]", "data-action"),
    );
    assert!(window.find("[data-testid=guide]").is_none());
    assert!(!f.stand_in().is_empty(), "the application runs");

    f.stop();
    window.close().expect("the window closes");
    drop(driver);
    eventually("every image to be unmounted", SOON, || {
        mounted(&f.tmp()).is_empty().then_some(())
    });
    f.bench.stop().expect("the Bench stops");
}

/// What is left mounted inside a Bench, such as the image of an AppImage whose program teardown
/// does not find, or stopped before the image was unmounted, is unmounted by the function teardown
/// uses before it removes the Bench's directory; it leaves the program serving it alone.
#[test]
#[ignore = "needs a built AppImage; scripts/check-appimage runs it"]
fn what_is_left_mounted_inside_a_bench_is_unmounted_before_its_directory_is_removed() {
    let dir = common::target_dir().join(format!("unmount-{}", std::process::id()));
    let tmp = dir.join("tmp");
    fs::create_dir_all(&tmp).expect("a directory");
    // The AppImage's runtime mounts the image in its TMPDIR, says where, and serves it until it is
    // stopped.
    let mut runtime = Command::new(appimage())
        .arg("--appimage-mount")
        .env("TMPDIR", &tmp)
        .stdout(Stdio::piped())
        .spawn()
        .expect("the AppImage starts");
    let mut line = String::new();
    BufReader::new(runtime.stdout.take().expect("its output"))
        .read_line(&mut line)
        .expect("it says where it mounted the image");
    let point = PathBuf::from(line.trim());
    assert_eq!(mounted(&tmp), std::slice::from_ref(&point));
    let unmounted = bench::unmount_inside(&dir);
    let left = mounted(&tmp);
    let serving = runtime.try_wait().expect("the runtime").is_none();
    // Stopped and removed before anything is asserted, so that a failure leaves nothing behind.
    let _ = runtime.kill();
    let _ = runtime.wait();
    eventually("the directory to be removed", SOON, || {
        fs::remove_dir_all(&dir).ok()
    });
    assert_eq!(unmounted, std::slice::from_ref(&point));
    assert_eq!(left, Vec::<PathBuf>::new());
    assert!(serving, "the runtime ended");
}

/// The distributions the Launcher window must open on: those of `container/desktop/images`, the
/// oldest one ya-line supports and a current rolling one among them, whose images
/// `scripts/check-appimage` builds as `ya-line-desktop:NAME`.
fn distributions() -> Vec<String> {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../container/desktop/images");
    fs::read_to_string(list)
        .expect("container/desktop/images")
        .lines()
        .filter_map(|line| {
            let mut words = line
                .split('#')
                .next()
                .unwrap_or_default()
                .split_whitespace();
            (words.next() == Some("distribution"))
                .then(|| words.next())
                .flatten()
                .map(str::to_owned)
        })
        .collect()
}

/// Whether the Docker daemon confines containers with AppArmor, whose default profile refuses the
/// FUSE mount an AppImage makes. The daemon is asked: from inside a container, this file system
/// does not show whether the Host has AppArmor.
fn docker_confines_with_apparmor() -> bool {
    Command::new("docker")
        .args(["info", "--format", "{{json .SecurityOptions}}"])
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("name=apparmor"))
}

/// Opens the window from the AppImage in a container of `image`, in a Bench of `kind`.
fn window_opens(image: &str, kind: Kind) -> Result<(), String> {
    let probe = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/appimage/window-opens");
    let bench = std::env::var_os("YA_LINE_BENCH_STATIC")
        .map(PathBuf::from)
        .expect("YA_LINE_BENCH_STATIC names a static ya-line-bench");
    let mount = |from: &Path, to: &str| format!("{}:{to}:ro", from.display());
    // Another user than the one who built the image and runs this, with a home of its own: the
    // image must not depend on anything of the machine or the user that built it.
    // The image's entry point runs the command as the user YA_LINE_UID and YA_LINE_GID name.
    let me = fs::metadata("/proc/self").expect("this process");
    let mut command = Command::new("docker");
    command
        .args([
            "run",
            "--rm",
            "--init",
            "--device",
            "/dev/fuse",
            "--cap-add",
            "SYS_ADMIN",
        ])
        .args(["--env", &format!("YA_LINE_UID={}", me.uid() + 1)])
        .args(["--env", &format!("YA_LINE_GID={}", me.gid() + 1)])
        .args(["-v", &mount(&appimage(), "/test/ya-line.AppImage")])
        .args(["-v", &mount(&bench, "/test/ya-line-bench")])
        .args(["-v", &mount(&probe, "/test/window-opens")]);
    if docker_confines_with_apparmor() {
        command.args(["--security-opt", "apparmor=unconfined"]);
    }
    let out = command
        .args([
            image,
            "/test/ya-line-bench",
            "run",
            "--kind",
            kind.name(),
            "--",
        ])
        .args([
            "/test/window-opens",
            "/test/ya-line.AppImage",
            "/test/ya-line-bench",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("docker: {e}"))?;
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        eprintln!("{image}, {}: {said}", kind.name());
        Ok(())
    } else {
        Err(format!("{image}, {}: {said}", kind.name()))
    }
}

/// The Launcher window opens from the AppImage, its page loaded and talking to ya-line, on every
/// distribution of `container/desktop/images`, the oldest supported and a current rolling one among
/// them, with nothing of the window installed there but what a desktop has, in an X11 and in a sway
/// Bench, for a user other than the one who built it.
#[test]
#[ignore = "needs a built AppImage; scripts/check-appimage runs it"]
fn the_launcher_window_opens_on_every_distribution_in_both_kinds_of_bench() {
    let distributions = distributions();
    assert!(distributions.len() >= 2, "{distributions:?}");
    let mut failed = Vec::new();
    for name in &distributions {
        let image = format!("ya-line-desktop:{name}");
        for kind in [Kind::X11, Kind::Sway] {
            if let Err(said) = window_opens(&image, kind) {
                failed.push(said);
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}
