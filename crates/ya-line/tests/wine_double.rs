//! ya-line's double of Wine (`tests/assets/wine-double.rs`) held to the pinned Runtime:
//! without this test, a test on the double proves nothing about ya-line on Wine.
//!
//! In one X11 Bench, two ya-line roots provision the Stand-in from nothing, one on the double and
//! one on the pinned Runtime. Both Wines are chosen by path, as a user chooses a Wine, so that
//! ya-line decides alike for both: what it decides by a Managed runtime's capabilities, the colour
//! emoji font and the classes of video messages, it decides one way for every Wine at a path. Both
//! must leave:
//!
//! - the same answer from every step's check: as the first Provisioning reports its steps, checked
//!   and applied, as a second finds them, and as Doctor finds them;
//! - the same values, as ya-line reads them (`registry::Hive`), of every value the double's log
//!   names as set or removed, and the same keys of those it names as removed: what the double
//!   writes of the registry, its `wineboot`, its `reg` and the Stand-in's installer, is what Wine
//!   writes there. A key's other values, which Wine's own boot fills, ya-line does not read and the
//!   double does not imitate;
//! - the application as the App profile's checks see it: installed, at its version, with its entry
//!   point, the files of its program and data folders, and the installer's shortcuts where ya-line
//!   left them in the user's profile.
//!
//! And a Windows program that fails ends with a status that is not 0 on both, as ya-line takes an
//! installer's failure from it.
//!
//! Needs the built Stand-in (`scripts/build-stand-in --here`), the pinned Runtime's archive
//! (`scripts/fetch-test-assets`), `rustc`, which builds the double, and `x86_64-w64-mingw32-gcc`.

use crate::common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use bench::{Bench, Kind, Options};
use common::{Run, ya_line_binary};
use ya_line::environment::{Environment, WINDOWS_USER};
use ya_line::paths::Paths;
use ya_line::profile::Profile;
use ya_line::records::Record;
use ya_line::registry::{Hive, Value};

/// The personal folders of a desktop session's home, which Wine links the Prefix's to.
const HOST_FOLDERS: [&str; 7] = [
    "Desktop",
    "Documents",
    "Downloads",
    "Music",
    "Pictures",
    "Videos",
    "Templates",
];

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// One ya-line root in the Bench, its Runtime a Wine at a path.
struct Root<'a> {
    bench: &'a Bench,
    dir: PathBuf,
    /// The double's log, for the root on the double.
    log: Option<PathBuf>,
}

impl Root<'_> {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.bench.command(ya_line_binary());
        command
            .args(args)
            .env("YA_LINE_ROOT", &self.dir)
            .env(ya_line::runtime::OVERLAY_VAR, common::runtime_overlay());
        if let Some(log) = &self.log {
            command.env(common::wine_double::LOG_VAR, log);
        }
        command
    }

    fn ya_line(&self, args: &[&str]) -> Run {
        let run = Run::from(self.command(args).output().expect("ya-line runs"));
        run.assert_exit_matches_errors();
        run
    }

    fn succeed(&self, args: &[&str]) -> Run {
        let run = self.ya_line(args);
        assert_eq!(run.status, 0, "ya-line {}:\n{}", args.join(" "), run.stdout);
        run
    }

    fn environment(&self) -> Environment {
        Environment::new(&Paths::under(&self.dir), "default")
    }

    fn prefix(&self) -> PathBuf {
        self.environment().prefix()
    }

    /// The value `name` of `key` under `root` (`HKCU`, `HKLM`) as ya-line reads it, with this root's
    /// path in a text value written `ROOT`, as each root's handler of links is its own.
    fn value(&self, root: &str, key: &str, name: &str) -> Option<Value> {
        let value = self.hive(root).value(key, name).cloned();
        match value {
            Some(Value::Text(text)) => Some(Value::Text(
                text.replace(self.dir.to_str().expect("UTF-8"), "ROOT"),
            )),
            other => other,
        }
    }

    fn hive(&self, root: &str) -> std::sync::Arc<Hive> {
        match root {
            "HKCU" => self.environment().user_hive(),
            "HKLM" => self.environment().system_hive(),
            other => panic!("the double names no root {other}"),
        }
    }

    /// Every file under the folder `windows` names in the Prefix, by its path there.
    fn files(&self, windows: &str) -> BTreeSet<String> {
        let Some(dir) = self.environment().host_path(windows) else {
            return BTreeSet::new();
        };
        let mut found = BTreeSet::new();
        let mut pending = vec![dir.clone()];
        while let Some(at) = pending.pop() {
            for entry in fs::read_dir(&at).expect("a folder").filter_map(Result::ok) {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let name = path.strip_prefix(&dir).expect("inside").display();
                    found.insert(name.to_string());
                }
            }
        }
        found
    }

    /// Runs the Windows program at `windows` in the Prefix with `wine`, as ya-line's one Windows
    /// user, and gives how it ended.
    fn run_program(&self, wine: &Path, windows: &str) -> std::process::ExitStatus {
        let status = self
            .bench
            .command(wine)
            .arg(windows)
            .env("WINEPREFIX", self.prefix())
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "winemenubuilder.exe=d")
            .env("USER", WINDOWS_USER)
            .env("LOGNAME", WINDOWS_USER)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("the program runs");
        // A wine server, which only real Wine has, is ended, so that it writes nothing later.
        let wineserver = wine.with_file_name("wineserver");
        if wineserver.is_file() {
            let _ = self
                .bench
                .command(&wineserver)
                .arg("-k")
                .env("WINEPREFIX", self.prefix())
                .status();
        }
        status
    }
}

/// The steps a Provisioning reported, `id state` each, in order.
fn steps(run: &Run) -> Vec<String> {
    run.of_kind("step")
        .into_iter()
        .map(|r| format!("{} {}", get(r, "id"), get(r, "state")))
        .collect()
}

/// What Doctor finds of each step's check, `step result` each, in order.
fn doctor_steps(run: &Run) -> Vec<String> {
    run.of_kind("check")
        .into_iter()
        .filter(|r| get(r, "code") == "environment/step")
        .map(|r| format!("{} {}", get(r, "step"), get(r, "result")))
        .collect()
}

/// A Windows program that ends with exit code 3, built with MinGW.
fn failing_program(dir: &Path) -> PathBuf {
    let source = dir.join("fail.c");
    fs::write(&source, "int main(void) { return 3; }\n").expect("the source");
    let exe = dir.join("fail.exe");
    let status = Command::new("x86_64-w64-mingw32-gcc")
        .arg("-o")
        .arg(&exe)
        .arg(&source)
        .status()
        .expect("x86_64-w64-mingw32-gcc runs");
    assert!(status.success());
    exe
}

#[test]
fn the_double_leaves_what_the_pinned_runtime_leaves() {
    let bench = Bench::start(&Options::new(Kind::X11)).expect("a Bench");
    for folder in HOST_FOLDERS {
        fs::create_dir_all(bench.home().join(folder)).expect("a personal folder");
    }
    common::fixture::serve_assets(&bench);
    let pinned = common::stand_in::managed_runtime(&bench);
    let double = common::wine_double::runtime();
    let double_wine = double.join("bin/wine");
    let roots = [
        Root {
            bench: &bench,
            dir: bench.dir().join("root-double"),
            log: Some(bench.dir().join("double.log")),
        },
        Root {
            bench: &bench,
            dir: bench.dir().join("root-pinned"),
            log: None,
        },
    ];
    for (root, wine) in roots.iter().zip([&double_wine, &pinned]) {
        common::acknowledge_notice(&root.dir);
        root.succeed(&["runtime", "use", wine.to_str().expect("UTF-8")]);
    }

    // Every step's check, as the first Provisioning reports it and applies the step, and as a
    // second and Doctor find it.
    let first: Vec<Vec<String>> = roots
        .iter()
        .map(|root| steps(&root.succeed(&["provision"])))
        .collect();
    assert_eq!(first[0], first[1], "the first Provisioning's steps");
    assert!(
        first[0].iter().any(|s| s == "application applied"),
        "{:?}",
        first[0]
    );
    let second: Vec<Vec<String>> = roots
        .iter()
        .map(|root| steps(&root.succeed(&["provision"])))
        .collect();
    assert_eq!(second[0], second[1], "the second Provisioning's steps");
    assert!(
        second[0].iter().all(|s| s.ends_with(" satisfied")),
        "{:?}",
        second[0]
    );
    let doctor: Vec<Vec<String>> = roots
        .iter()
        .map(|root| doctor_steps(&root.ya_line(&["doctor"])))
        .collect();
    assert_eq!(doctor[0], doctor[1], "Doctor's findings of the steps");
    assert!(!doctor[0].is_empty(), "Doctor found no step");

    // Each value the double set or removed, and each key it removed, as ya-line reads it on both.
    let (values, keys) = common::wine_double::logged(roots[0].log.as_ref().expect("a log"));
    assert!(!values.is_empty(), "the double logged no value");
    for (hive, key, name) in &values {
        assert_eq!(
            roots[0].value(hive, key, name),
            roots[1].value(hive, key, name),
            "{hive}\\{key} {name:?}"
        );
    }
    for (hive, key) in &keys {
        assert_eq!(
            roots[0].hive(hive).has_key(key),
            roots[1].hive(hive).has_key(key),
            "{hive}\\{key}"
        );
    }

    // The application as the App profile's checks see it.
    let profile = Profile::built_in("stand-in").expect("the Stand-in's profile");
    let status: Vec<Record> = roots
        .iter()
        .map(|root| root.ya_line(&["status"]).first("status").clone())
        .collect();
    for key in [
        "installed",
        "application.profile",
        "application.version",
        "stamp",
    ] {
        assert_eq!(get(&status[0], key), get(&status[1], key), "{key}");
    }
    assert_eq!(get(&status[0], "installed"), "yes");
    for root in &roots {
        let environment = root.environment();
        let entry = environment.entry(&profile).expect("the entry point");
        assert!(entry.starts_with(root.prefix()), "{}", entry.display());
    }
    for windows in profile
        .files
        .program
        .iter()
        .chain(&profile.files.data)
        .map(String::as_str)
        .chain([r"%USERPROFILE%"])
    {
        let names: Vec<BTreeSet<String>> = roots
            .iter()
            .map(|root| {
                root.files(windows)
                    .into_iter()
                    .filter(|name| windows != r"%USERPROFILE%" || name.ends_with("Stand-in.lnk"))
                    .collect()
            })
            .collect();
        assert_eq!(names[0], names[1], "{windows}");
    }

    // A Windows program that fails, on each.
    let program = failing_program(bench.dir());
    for (root, wine) in roots.iter().zip([&double_wine, &pinned]) {
        fs::copy(&program, root.prefix().join("drive_c/fail.exe")).expect("the program");
        let status = root.run_program(wine, r"C:\fail.exe");
        assert!(!status.success(), "{}: {status}", wine.display());
    }
    bench.stop().expect("the Bench stops");
}
