//! Helpers shared by the tests: run `ya-line` as a black box in disposable directories, and drive
//! the Stand-in in a Bench (`stand_in`).

pub mod fixture;
pub mod maps;
pub mod prepared;
pub mod stand_in;
pub mod terminal;
pub mod tray;
pub mod update;
pub mod video;
pub mod virtual_pointer;
pub mod wine_double;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use bench::{Bench, Kind};
use x11rb::connection::Connection as _;
use ya_line::codes;
use ya_line::records::{Line, Record, parse_line};

/// The `ya-line` under test: the binary `YA_LINE_TEST_BINARY` names (the check runs these tests
/// against the static release build that way), else the one Cargo built for this test run.
pub fn ya_line_binary() -> PathBuf {
    std::env::var_os("YA_LINE_TEST_BINARY")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_ya-line")))
}

/// The colour the screen shows at `x`, `y`: the root window's on X11, what sway shows on sway.
pub fn screen(bench: &Bench, kind: Kind, x: i32, y: i32) -> (u8, u8, u8) {
    match kind {
        Kind::X11 => {
            let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
            let root = conn.setup().roots[screen].root;
            let pixels = bench.pixels(root).expect("the screen's pixels");
            let at = usize::try_from(y).expect("y") * pixels.width as usize
                + usize::try_from(x).expect("x");
            pixels.rgb[at]
        }
        Kind::Sway => {
            let out = bench
                .command("grim")
                .args(["-g", &format!("{x},{y} 1x1"), "-t", "ppm", "-"])
                .output()
                .expect("grim runs");
            assert!(out.status.success(), "{out:?}");
            // A binary PPM of one pixel ends with its three bytes.
            let data = &out.stdout[out.stdout.len() - 3..];
            (data[0], data[1], data[2])
        }
        Kind::Gnome | Kind::Xfce | Kind::Kde => {
            unreachable!(
                "a desktop's own Bench is asked no pixel: its compositor's are no X window's"
            )
        }
    }
}

/// ya-line's overlay of the pinned Runtime (ADR 0009), as `scripts/fetch-test-assets` builds it
/// into the test-asset directory. A ya-line that is not the AppImage finds it only through
/// `YA_LINE_RUNTIME_OVERLAY`, which each test that may install the pinned Runtime gives it, as the
/// AppImage gives ya-line its own.
pub fn runtime_overlay() -> PathBuf {
    stand_in::assets().join("runtime-overlay")
}

/// Records in the ya-line root `root` that its user has acknowledged the first-run notice, as a
/// test that installs is not about the notice (`crates/ya-line/tests/notice.rs` is): `ya-line
/// config set`, run with nothing but the root and a search path, so that it writes nowhere else.
pub fn acknowledge_notice(root: &Path) {
    let output = Command::new(ya_line_binary())
        .args([
            "config",
            "set",
            ya_line::notice::SETTING,
            &ya_line::notice::VERSION.to_string(),
        ])
        .env_clear()
        .env("YA_LINE_ROOT", root)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("ya-line runs");
    assert!(output.status.success(), "{output:?}");
}

/// Switches off, in the ya-line root `root`, the looks for a newer ya-line that a Supervisor makes
/// by itself (`update.check`), as a test that runs one is not about updates (`tests/update.rs`
/// is): its daily look would be one more request to the Bench's server.
pub fn quiet_updates(root: &Path) {
    let output = Command::new(ya_line_binary())
        .args(["config", "set", ya_line::update::CHECK_SETTING, "false"])
        .env_clear()
        .env("YA_LINE_ROOT", root)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("ya-line runs");
    assert!(output.status.success(), "{output:?}");
}

/// Disposable directories for one test: a home with its own XDG directories, a temporary
/// directory, a working directory and a ya-line root.
pub struct TestDirs {
    pub dir: tempfile::TempDir,
}

impl TestDirs {
    pub fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("ya-line-test-")
            .tempdir()
            .unwrap();
        for sub in [
            "home",
            "xdg-config",
            "xdg-data",
            "xdg-cache",
            "xdg-state",
            "xdg-run",
            "tmp",
            "cwd",
            "root",
        ] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        Self { dir }
    }

    pub fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    pub fn root(&self) -> PathBuf {
        self.path("root")
    }

    /// A `ya-line` command whose whole environment and working directory are these directories'.
    pub fn ya_line(&self) -> Command {
        let mut cmd = Command::new(ya_line_binary());
        cmd.current_dir(self.path("cwd"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.path("home"))
            .env("XDG_CONFIG_HOME", self.path("xdg-config"))
            .env("XDG_DATA_HOME", self.path("xdg-data"))
            .env("XDG_CACHE_HOME", self.path("xdg-cache"))
            .env("XDG_STATE_HOME", self.path("xdg-state"))
            .env("XDG_RUNTIME_DIR", self.path("xdg-run"))
            .env("TMPDIR", self.path("tmp"))
            .env("YA_LINE_ROOT", self.root());
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Run {
        Run::from(self.ya_line().args(args).output().unwrap())
    }
}

/// A listener that takes connections and never answers, as a display or a bus that hangs would.
pub struct Silent {
    /// The TCP port of a silent display; 0 for a silent bus.
    pub port: u16,
}

impl Silent {
    /// A TCP port for X display `N`, 6000 + N, that answers nothing.
    pub fn display() -> Self {
        for number in 100..400 {
            if let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 6000 + number)) {
                std::thread::spawn(move || {
                    let mut held = Vec::new();
                    for stream in listener.incoming().flatten() {
                        held.push(stream);
                    }
                });
                return Self {
                    port: 6000 + number,
                };
            }
        }
        panic!("no free port for a silent display");
    }

    /// A Unix socket that answers nothing, for a bus address.
    pub fn bus(path: &Path) -> Self {
        let listener = std::os::unix::net::UnixListener::bind(path).expect("a socket");
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                held.push(stream);
            }
        });
        Self { port: 0 }
    }
}

/// Puts `bytes` at `path` as a program that anyone may run. The test process never holds `path`
/// open for writing: a program a test writes and then runs can fail to start with `ETXTBSY`
/// ("Text file busy") when another test's thread forks while the file is open, since the child
/// holds the descriptor until it starts a program of its own. So the bytes go to a draft beside
/// it, which is never run, and [`copy_program`] puts the program in place.
pub fn write_program(path: &Path, bytes: &[u8]) {
    let mut draft = path.as_os_str().to_owned();
    draft.push(".draft");
    let draft = PathBuf::from(draft);
    std::fs::write(&draft, bytes).expect("the program's draft is written");
    copy_program(&draft, path);
    std::fs::remove_file(&draft).expect("the program's draft is removed");
}

/// Copies the program at `from` to `to`, which anyone may run, through `install`, a process of
/// its own, so that the test process never holds `to` open for writing ([`write_program`]).
pub fn copy_program(from: &Path, to: &Path) {
    let status = Command::new("install")
        .arg("-m")
        .arg("0755")
        .arg(from)
        .arg(to)
        .status()
        .expect("install runs");
    assert!(
        status.success(),
        "install {} {}: {status}",
        from.display(),
        to.display()
    );
}

/// What one run of `ya-line` produced.
pub struct Run {
    pub status: i32,
    pub stdout: String,
    pub records: Vec<Record>,
}

impl From<Output> for Run {
    fn from(output: Output) -> Self {
        let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
        let records = stdout
            .lines()
            .filter_map(|l| match parse_line(l) {
                Line::Record(r) => Some(r),
                Line::Text(_) => None,
            })
            .collect();
        Self {
            status: output.status.code().unwrap_or(-1),
            stdout,
            records,
        }
    }
}

impl Run {
    pub fn of_kind(&self, kind: &str) -> Vec<&Record> {
        self.records.iter().filter(|r| r.is(kind)).collect()
    }

    pub fn first(&self, kind: &str) -> &Record {
        self.of_kind(kind)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no {kind} record in:\n{}", self.stdout))
    }

    /// The error codes reported; each must be one the registry lists.
    pub fn error_codes(&self) -> Vec<String> {
        let found: Vec<String> = self
            .of_kind("error")
            .iter()
            .map(|r| r.get("code").unwrap_or_default().to_owned())
            .collect();
        for code in &found {
            assert!(
                codes::find(code).is_some(),
                "{code:?} is not in the registry:\n{}",
                self.stdout
            );
        }
        found
    }

    /// The rule every command keeps: non-zero exactly when an error code was emitted.
    pub fn assert_exit_matches_errors(&self) {
        assert_eq!(
            self.status != 0,
            !self.error_codes().is_empty(),
            "exit status {} with error codes {:?}:\n{}",
            self.status,
            self.error_codes(),
            self.stdout
        );
    }
}

/// Every file and directory under `dir`, relative to it, sorted.
pub fn listing(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            found.push(path.strip_prefix(dir).unwrap().display().to_string());
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(path);
            }
        }
    }
    found.sort();
    found
}
