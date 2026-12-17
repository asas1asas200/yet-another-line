//! Helpers shared by the tests: run `yal` as a black box in disposable directories, and drive the
//! Stand-in in a Bench (`stand_in`).

#![allow(dead_code)]

pub mod fixture;
pub mod maps;
pub mod stand_in;
pub mod tray;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use yal::codes;
use yal::records::{Line, Record, parse_line};

/// The `yal` under test: the binary `YAL_TEST_BINARY` names (the check runs these tests against
/// the static release build that way), else the one Cargo built for this test run.
pub fn yal_binary() -> PathBuf {
    std::env::var_os("YAL_TEST_BINARY")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_yal")))
}

/// yal's overlay of the pinned Runtime (ADR 0009), as `scripts/fetch-test-assets` builds it into
/// the test-asset directory. A yal that is not the AppImage finds it only through
/// `YAL_RUNTIME_OVERLAY`, which each test that may install the pinned Runtime gives it, as the
/// AppImage gives yal its own.
pub fn runtime_overlay() -> PathBuf {
    stand_in::assets().join("runtime-overlay")
}

/// Records in the yal root `root` that its user has acknowledged the first-run notice, as a test
/// that installs is not about the notice (`crates/yal/tests/notice.rs` is): `yal config set`, run
/// with nothing but the root and a search path, so that it writes nowhere else.
pub fn acknowledge_notice(root: &Path) {
    let output = Command::new(yal_binary())
        .args([
            "config",
            "set",
            yal::notice::SETTING,
            &yal::notice::VERSION.to_string(),
        ])
        .env_clear()
        .env("YAL_ROOT", root)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("yal runs");
    assert!(output.status.success(), "{output:?}");
}

/// Disposable directories for one test: a home with its own XDG directories, a temporary
/// directory, a working directory and a yal root.
pub struct TestDirs {
    pub dir: tempfile::TempDir,
}

impl TestDirs {
    pub fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("yal-test-")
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

    /// A `yal` command whose whole environment and working directory are these directories'.
    pub fn yal(&self) -> Command {
        let mut cmd = Command::new(yal_binary());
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
            .env("YAL_ROOT", self.root());
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Run {
        Run::from(self.yal().args(args).output().unwrap())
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

/// What one run of `yal` produced.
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
