//! `ya-line provision` in a Bench with the Stand-in's App profile: from an empty root to an
//! Environment with the Stand-in installed; a second run that changes nothing; a run killed and run
//! again at each moment that leaves something of its own behind (while it makes the Prefix, while a
//! step changes the registry through Wine, while it downloads the installer, while the installer
//! runs and after it ended); the Host left without menu entries or associations; registry changes
//! that survive the wine server; the stamp's states; and each failure path's code.
//!
//! What only Wine shows runs on the pinned Runtime: the Prefix `wineboot` makes, registry changes
//! that hold once the wine server ended, a kill while Wine makes the Prefix or changes its registry,
//! the installer's own process, the menu builder, the install from end to end. What ya-line does
//! around Wine, its records and codes, its stamp, its downloads, what it removes and keeps and what
//! it does after a kill, runs on ya-line's double of Wine (`tests/assets/wine-double.rs`),
//! chosen as a user chooses a Wine at a path, in a second or two where a Provisioning on Wine
//! takes about a minute: `tests/wine_double.rs` holds the double to the pinned Runtime on real Wine.
//! Each test on the double says why it suffices, and where what it no longer shows on real Wine is
//! still proven.
//!
//! Needs the built Stand-in (`scripts/build-stand-in --here`), the pinned Runtime's archive
//! (`scripts/fetch-test-assets`), `rustc`, which builds the double, and `x86_64-w64-mingw32-gcc`,
//! which `scripts/check` provides, and the distribution's Wine, which one test uses as a System
//! runtime.

use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::fakes::http::Trouble;
use bench::{Bench, Kind, Options};
use common::{Run, write_program, ya_line_binary};
use sha2::Digest as _;
use ya_line::records::Record;
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

/// The personal folders of a desktop session's home.
const HOST_FOLDERS: [&str; 7] = [
    "Desktop",
    "Documents",
    "Downloads",
    "Music",
    "Pictures",
    "Videos",
    "Templates",
];

/// The address the Stand-in's profile downloads its installer from.
const INSTALLER: &str = "stand-in.ya-line.invalid/stand-in-setup.exe";

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
}

fn assets() -> PathBuf {
    std::env::var_os("YA_LINE_TEST_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| target_dir().join("test-assets"))
}

/// A file of the built Stand-in.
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

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// A Bench that serves the pinned Runtime's archive and the Stand-in's installer, with a ya-line
/// root inside it.
struct Fixture {
    bench: Bench,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let bench = Bench::start(&Options::new(Kind::X11)).expect("a Bench");
        // A home as a desktop session has it, with its personal folders: Wine links the Prefix's
        // folders to these when it makes a Prefix.
        for folder in HOST_FOLDERS {
            fs::create_dir_all(bench.home().join(folder)).expect("a personal folder");
        }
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
        common::fixture::serve_fonts(&bench);
        let root = bench.dir().join("ya-line-root");
        common::acknowledge_notice(&root);
        // ya-line was started from an AppImage, which the menu entry runs (`docs/desktop.md`).
        let image = bench.dir().join("ya-line.AppImage");
        fs::write(&image, "").expect("the AppImage");
        fs::create_dir_all(root.join("data")).expect("the data folder");
        fs::write(
            root.join("data/appimage.path"),
            image.as_os_str().as_encoded_bytes(),
        )
        .expect("where the AppImage is");
        Self { bench, root }
    }

    /// Shares the Managed runtimes of earlier runs, so a test that is not about installing the
    /// Runtime does not unpack it again.
    fn share_runtimes(&self) {
        common::stand_in::runtimes_from_store(&self.bench, &self.root);
    }

    /// Chooses ya-line's double of Wine as the Runtime, as a user chooses a Wine at a path (`ya-line
    /// runtime use PATH`), for a test of what ya-line does around Wine.
    fn use_double(&self) {
        let double = common::wine_double::runtime();
        let chosen = self.ya_line(&["runtime", "use", double.to_str().expect("UTF-8")]);
        assert_eq!(chosen.status, 0, "{}", chosen.stdout);
    }

    /// Readies the Wine a test provisions with.
    fn on(&self, wine: Wine) {
        match wine {
            Wine::Pinned => self.share_runtimes(),
            Wine::Double => self.use_double(),
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.bench.command(ya_line_binary());
        command
            .args(args)
            .env("YA_LINE_ROOT", &self.root)
            .env(ya_line::runtime::OVERLAY_VAR, common::runtime_overlay());
        command
    }

    fn ya_line(&self, args: &[&str]) -> Run {
        let run = Run::from(self.command(args).output().expect("ya-line runs"));
        run.assert_exit_matches_errors();
        run
    }

    fn provision(&self) -> Run {
        self.ya_line(&["provision"])
    }

    fn status(&self) -> Record {
        self.ya_line(&["status"]).first("status").clone()
    }

    fn environment(&self) -> PathBuf {
        self.root.join("data/environments/default")
    }

    fn prefix(&self) -> PathBuf {
        self.environment().join("prefix")
    }

    /// The selected Runtime's `wine`, as `ya-line runtime list` reports it.
    fn wine_binary(&self) -> PathBuf {
        let list = self.ya_line(&["runtime", "list"]);
        let selected = list
            .of_kind("runtime")
            .into_iter()
            .find(|r| get(r, "selected") == "yes")
            .unwrap_or_else(|| panic!("no selected Runtime in:\n{}", list.stdout));
        PathBuf::from(get(selected, "path"))
    }

    /// A Wine command in the Environment's Prefix.
    fn wine(&self, args: &[&str]) -> Command {
        let mut command = self.bench.command(self.wine_binary());
        command
            .args(args)
            .env("WINEPREFIX", self.prefix())
            .env("WINEDEBUG", "-all")
            .stdin(Stdio::null());
        command
    }

    /// A program that runs in the Prefix until it is stopped (Notepad, waiting for its user), once
    /// the wine server it started runs.
    fn busy(&self) -> std::process::Child {
        self.busy_with(&[])
    }

    /// [`Fixture::busy`] with more variables in its environment. It runs once Notepad's own
    /// process is in the Prefix, and, on a Runtime with a wine server, once the wine server runs:
    /// ya-line's double of Wine has none.
    fn busy_with(&self, extra: &[(&str, &str)]) -> std::process::Child {
        let child = self
            .wine(&["notepad"])
            .envs(extra.iter().copied())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("Notepad starts");
        let served = self.wine_binary().with_file_name("wineserver").is_file();
        let started = || {
            let running = ya_line::procs::of_prefix(&self.prefix());
            let notepad = running.iter().any(|p| {
                ya_line::procs::image(p.pid).is_some_and(|i| i.eq_ignore_ascii_case("notepad.exe"))
            });
            notepad && (!served || running.iter().any(|p| p.comm == "wineserver"))
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        while !started() {
            assert!(
                Instant::now() < deadline,
                "Notepad did not start in the Prefix"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        child
    }

    /// Every file and directory of the Environment with its size and modification time, to tell
    /// whether a run changed anything; a directory's time changes when an entry is made in it or
    /// removed, so a file a run made and removed again shows too.
    fn snapshot(&self) -> BTreeMap<PathBuf, (u64, i64, i64)> {
        let mut entries = BTreeMap::new();
        let mut pending = vec![self.environment()];
        while let Some(dir) = pending.pop() {
            let meta = dir.symlink_metadata().expect("metadata");
            entries.insert(dir.clone(), (0, meta.mtime(), meta.mtime_nsec()));
            for entry in fs::read_dir(&dir).expect("readable").filter_map(Result::ok) {
                let meta = entry.path().symlink_metadata().expect("metadata");
                if meta.is_dir() {
                    pending.push(entry.path());
                } else {
                    entries.insert(entry.path(), (meta.len(), meta.mtime(), meta.mtime_nsec()));
                }
            }
        }
        entries
    }
}

/// The Wine a test provisions with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wine {
    /// The pinned Runtime, shared from earlier runs.
    Pinned,
    /// ya-line's double of Wine.
    Double,
}

fn steps(run: &Run) -> Vec<(String, String)> {
    run.of_kind("step")
        .into_iter()
        .map(|r| (get(r, "id").to_owned(), get(r, "state").to_owned()))
        .collect()
}

const STEPS: [&str; 13] = [
    "runtime",
    // The check container has no font for Thai: installing downloads Noto Sans Thai.
    "font-downloads",
    "prefix",
    "graphics",
    "fonts",
    "input",
    "scale",
    "dll-overrides",
    "winrt-classes",
    "handoff",
    "folders",
    "application",
    "desktop",
];

/// The state of an Environment that Provisioning made ready, as `ya-line status` reports it.
fn assert_ready(f: &Fixture) {
    let status = f.status();
    assert_eq!(get(&status, "installed"), "yes", "{status:?}");
    assert_eq!(get(&status, "state"), "stopped", "{status:?}");
    assert_eq!(get(&status, "application.profile"), "stand-in");
    assert_eq!(get(&status, "application.version"), "1.0.0");
    assert_eq!(get(&status, "runtime.state"), "ready");
    assert_eq!(get(&status, "stamp"), "fresh");
    // Nothing an interrupted run left half made: neither a Prefix nor an installer.
    let leftovers: Vec<String> = [f.environment(), f.root.join("cache/downloads/stand-in")]
        .iter()
        .flat_map(|dir| fs::read_dir(dir).expect("the folder"))
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("prefix.partial-") || n.contains(".part-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

/// A 64-bit Prefix without Mono or Gecko, holding the installer's shortcuts, and a Host without
/// anything Wine's menu builder writes.
fn assert_prefix_bare_and_host_untouched(f: &Fixture) {
    // A 64-bit Prefix without Mono or Gecko: Wine makes a placeholder `gecko/plugin` folder in
    // every Prefix, but the Gecko engine (`xul.dll`) and Mono (`windows/mono`) are not there.
    let system = fs::read_to_string(f.prefix().join("system.reg")).expect("system.reg");
    assert!(system.contains("#arch=win64"));
    assert!(
        !f.prefix().join("drive_c/windows/mono").exists(),
        "Mono is there"
    );
    assert_eq!(
        find_files(&f.prefix().join("drive_c"), "xul.dll"),
        Vec::<PathBuf>::new(),
        "Gecko is there"
    );

    // The installer saved its shortcuts in the Start menu and on the desktop, which makes Wine's
    // menu builder write entries on the Host when it is on; with it off, the Host has none: no
    // menu entries, icons, file associations or desktop launchers. The Bench's user has the XDG
    // directories but no user-directory settings, so GLib's Desktop, `$HOME/Desktop`, is shared:
    // the installer ran with a Desktop of the Prefix's own, whose shortcut ya-line
    // then removed, and the Start menu's stays in the Prefix.
    let shortcuts = find_files(&f.prefix().join("drive_c/users"), "Stand-in.lnk");
    assert_eq!(shortcuts.len(), 1, "{shortcuts:?}");
    assert!(
        shortcuts[0].to_string_lossy().contains("Start Menu"),
        "{shortcuts:?}"
    );
    // Wine ran as ya-line's one Windows user, not as the Bench's user: the only profile beside
    // Wine's shared one is that user's, so a run under another Unix name finds the same data.
    let mut profiles: Vec<String> = fs::read_dir(f.prefix().join("drive_c/users"))
        .expect("users")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    profiles.sort();
    assert_eq!(profiles, ["Public", ya_line::environment::WINDOWS_USER]);
    // No drive exposes the Host's root: the Prefix has its own drive alone.
    let drives: Vec<String> = fs::read_dir(f.prefix().join("dosdevices"))
        .expect("dosdevices")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.len() == 2 && n.ends_with(':'))
        .collect();
    assert_eq!(drives, ["c:"], "the Prefix's drives");
    // The Prefix's personal folders are its own, but the Desktop GLib names: none other is a link
    // to the Host's, as the Bench's user has no user-directory settings.
    for user in fs::read_dir(f.prefix().join("drive_c/users"))
        .expect("users")
        .filter_map(Result::ok)
    {
        for folder in fs::read_dir(user.path())
            .expect("a profile")
            .filter_map(Result::ok)
        {
            if let Ok(target) = fs::read_link(folder.path()) {
                let desktop = folder.file_name() == "Desktop"
                    && user.file_name() == ya_line::environment::WINDOWS_USER
                    && target == f.bench.home().join("Desktop");
                assert!(
                    desktop || user.path().join(&target).starts_with(f.prefix()),
                    "{} leads to {}",
                    folder.path().display(),
                    target.display()
                );
            }
        }
    }
    let home = f.bench.home();
    for dir in [
        ".local/share/applications",
        ".local/share/mime",
        ".local/share/desktop-directories",
        ".local/share/icons",
        ".config/menus",
    ]
    .into_iter()
    .chain(HOST_FOLDERS)
    {
        let path = home.join(dir);
        let entries: Vec<String> = fs::read_dir(&path)
            .map(|d| {
                d.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        assert!(entries.is_empty(), "{}: {entries:?}", path.display());
    }
}

#[test]
fn provision_makes_an_empty_root_ready_and_a_second_run_changes_nothing() {
    let f = Fixture::new();
    let first = f.provision();
    assert_eq!(first.status, 0, "{}", first.stdout);
    let seen = steps(&first);
    for id in STEPS {
        assert!(
            seen.contains(&(id.to_owned(), "needed".to_owned())),
            "{id}: {seen:?}"
        );
        assert!(
            seen.contains(&(id.to_owned(), "applied".to_owned())),
            "{id}: {seen:?}"
        );
    }
    // Every check comes first, then the steps are applied in their order.
    let states: Vec<&str> = seen.iter().map(|(_, state)| state.as_str()).collect();
    assert_eq!(&states[..STEPS.len()], ["needed"; STEPS.len()], "{seen:?}");
    let applied: Vec<&str> = seen
        .iter()
        .filter(|(_, state)| state == "applied")
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(applied, STEPS, "{seen:?}");
    assert_eq!(get(first.first("provision"), "stamp"), "fresh");
    assert_ready(&f);

    // A second run checks, finds everything satisfied, and changes nothing.
    let before = f.snapshot();
    let second = f.provision();
    assert_eq!(second.status, 0, "{}", second.stdout);
    assert_eq!(
        steps(&second),
        STEPS
            .iter()
            .map(|id| ((*id).to_owned(), "satisfied".to_owned()))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        f.snapshot(),
        before,
        "the second run changed the Environment"
    );

    assert_prefix_bare_and_host_untouched(&f);

    // A registry change made by a step survives the wine server stopping and starting again: it
    // is on disk when Provisioning ends, a new wine server reads it, and it is still there after
    // that server is stopped and another started.
    let user = fs::read_to_string(f.prefix().join("user.reg")).expect("user.reg");
    assert!(
        user.contains("\"Graphics\"=\"x11\""),
        "the driver is not on disk"
    );
    // The input style ya-line chooses whichever input method runs.
    assert!(
        user.contains("\"InputStyle\"=\"overthespot\""),
        "the input style is not on disk"
    );
    // The Stand-in's viewer has Wine load no copy of msvcp140_2, for it alone, and the Environment
    // records the override as ya-line's.
    let hive = ya_line::registry::Hive::parse(&user);
    assert_eq!(
        hive.text(
            r"Software\Wine\AppDefaults\stand-in-viewer.exe\DllOverrides",
            "msvcp140_2"
        ),
        Some(""),
        "the viewer's override is not on disk"
    );
    assert_eq!(
        fs::read_to_string(f.environment().join("dll-overrides")).expect("the record"),
        "stand-in-viewer.exe\tmsvcp140_2\n"
    );
    let graphics = || {
        stdout_of(f.wine(&[
            "reg",
            "query",
            r"HKCU\Software\Wine\Drivers",
            "/v",
            "Graphics",
        ]))
    };
    // A program keeps a wine server running; the server is stopped while it runs.
    let mut busy = f.busy();
    let first = graphics();
    assert!(first.contains("x11"), "{first}");
    let wineserver = f.wine_binary().with_file_name("wineserver");
    let stopped = f
        .bench
        .command(&wineserver)
        .arg("-k")
        .env("WINEPREFIX", f.prefix())
        .env("WINEDEBUG", "-all")
        .status()
        .expect("wineserver runs");
    assert!(
        stopped.success(),
        "no wine server was running to stop: {stopped}"
    );
    let _ = busy.kill();
    let _ = busy.wait();
    let again = graphics();
    assert!(again.contains("x11"), "{again}");
    f.bench.stop().expect("the Bench stops");
}

/// An override ya-line set that the profile no longer names goes at the next Provisioning, and one
/// of the user's own stays, in the same key (`docs/provisioning.md`).
#[test]
fn an_override_the_profile_no_longer_names_goes_and_the_users_own_stays() {
    let f = Fixture::new();
    let first = f.provision();
    assert_eq!(first.status, 0, "{}", first.stdout);
    let key = r"HKCU\Software\Wine\AppDefaults\stand-in-viewer.exe\DllOverrides";
    // A value ya-line set earlier for a library the profile names no more, as its record says, and
    // a value the user set.
    for (dll, order) in [("ole32", "builtin"), ("oleaut32", "native")] {
        let added = f
            .wine(&["reg", "add", key, "/v", dll, "/d", order, "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("reg runs");
        assert!(added.success(), "reg add {dll}: {added}");
    }
    let wineserver = f.wine_binary().with_file_name("wineserver");
    let ended = f
        .bench
        .command(&wineserver)
        .arg("-w")
        .env("WINEPREFIX", f.prefix())
        .env("WINEDEBUG", "-all")
        .status()
        .expect("wineserver runs");
    assert!(ended.success(), "wineserver -w: {ended}");
    let record = f.environment().join("dll-overrides");
    fs::write(
        &record,
        "stand-in-viewer.exe\tmsvcp140_2\nstand-in-viewer.exe\tole32\n",
    )
    .expect("the record");

    let second = f.provision();
    assert_eq!(second.status, 0, "{}", second.stdout);
    let seen = steps(&second);
    for state in ["needed", "applied"] {
        assert!(
            seen.contains(&("dll-overrides".to_owned(), state.to_owned())),
            "{state}: {seen:?}"
        );
    }
    let user = fs::read_to_string(f.prefix().join("user.reg")).expect("user.reg");
    let hive = ya_line::registry::Hive::parse(&user);
    let key = r"Software\Wine\AppDefaults\stand-in-viewer.exe\DllOverrides";
    assert_eq!(hive.text(key, "msvcp140_2"), Some(""));
    assert_eq!(
        hive.text(key, "ole32"),
        None,
        "ya-line's old override stayed"
    );
    assert_eq!(
        hive.text(key, "oleaut32"),
        Some("native"),
        "the user's override went"
    );
    assert_eq!(
        fs::read_to_string(&record).expect("the record"),
        "stand-in-viewer.exe\tmsvcp140_2\n"
    );
    f.bench.stop().expect("the Bench stops");
}

/// Wine's menu builder is what writes menu entries and file associations on the Host, and the
/// pinned Runtime is built without it. So this test provisions on the distribution's Wine, a System
/// runtime that has it, and the Host must stay as clean as with the pinned one. Ubuntu's Wine 9.0
/// aborts while `TMPDIR` is set (`docs/agents/cloud-session.md`), so ya-line runs without it here.
#[test]
fn a_runtime_with_wines_menu_builder_writes_nothing_on_the_host() {
    let f = Fixture::new();
    let ya_line = |args: &[&str]| {
        let run = Run::from(
            f.command(args)
                .env_remove("TMPDIR")
                .output()
                .expect("ya-line runs"),
        );
        run.assert_exit_matches_errors();
        run
    };
    let set = ya_line(&["config", "set", "runtime.selected", "system"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    let run = ya_line(&["provision"]);
    assert_eq!(
        run.status, 0,
        "{}\nThis test needs the distribution's Wine as the System runtime (Debian and Ubuntu: \
         the wine64 package).",
        run.stdout
    );
    // The Runtime has the menu builder, or this test would prove nothing.
    assert!(
        f.prefix()
            .join("drive_c/windows/system32/winemenubuilder.exe")
            .is_file(),
        "the System runtime has no menu builder"
    );
    let status = ya_line(&["status"]);
    let status = status.first("status");
    assert_eq!(get(status, "runtime.source"), "system", "{status:?}");
    assert_eq!(get(status, "runtime.state"), "ready", "{status:?}");
    assert_eq!(get(status, "installed"), "yes", "{status:?}");
    assert_prefix_bare_and_host_untouched(&f);
    f.bench.stop().expect("the Bench stops");
}

/// What a program prints, read from a file rather than a pipe: a wine server it starts inherits
/// its output and outlives it, so a pipe would end only when the server does.
fn stdout_of(mut command: Command) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let mut out = tempfile::tempfile().expect("a file for the output");
    let status = command
        .stdout(out.try_clone().expect("a second handle"))
        .stderr(Stdio::null())
        .status()
        .expect("the program runs");
    assert!(status.success(), "{command:?}: {status}");
    let mut text = String::new();
    out.seek(SeekFrom::Start(0))
        .expect("the output can be read");
    out.read_to_string(&mut text)
        .expect("the output can be read");
    text
}

/// Kills `ya-line provision` on the pinned Runtime once the step `id` is being applied, then runs
/// it again.
fn kill_at(id: &str) {
    kill_at_moment(
        &format!("@@step id={id} state=applying"),
        false,
        Wine::Pinned,
    );
}

/// Whether the Stand-in's installer runs in `prefix`.
fn installer_runs(prefix: &Path) -> bool {
    ya_line::procs::of_prefix(prefix).iter().any(|p| {
        ya_line::procs::image(p.pid).is_some_and(|i| i.eq_ignore_ascii_case("stand-in-setup.exe"))
    })
}

/// Kills `ya-line provision` on `wine` as soon as it reports a line that starts with `marker`, then
/// runs it again and expects the state an uninterrupted run leaves. With `while_installing` the
/// kill comes only once the installer's own process is seen. The installer is then told to wait
/// before it installs (`docs/stand-in.md`): an install takes well under a second, and looking for it
/// every so often can miss it. The pinned Runtime is shared from earlier runs: an install of it cut
/// short, and the next that finishes it from what it left, are `runtime.rs`'s, with a fake Runtime
/// (`an_interrupted_download_resumes_where_it_stopped`,
/// `an_interrupted_unpack_never_leaves_a_runtime_that_can_be_selected`); the Runtime's step
/// installs through the same code as `ya-line runtime update`.
fn kill_at_moment(marker: &str, while_installing: bool, wine: Wine) {
    let f = Fixture::new();
    f.on(wine);
    let mut command = f.command(&["provision"]);
    if while_installing {
        command.env("YA_LINE_STANDIN_SETUP_HOLD", "5");
    }
    let mut child = command
        .stdout(Stdio::piped())
        .spawn()
        .expect("ya-line provision starts");
    let reader = BufReader::new(child.stdout.take().expect("piped"));
    let mut reached = false;
    for line in reader.lines().map_while(Result::ok) {
        if line.starts_with(marker) {
            reached = true;
            break;
        }
    }
    assert!(reached, "provision ended before {marker}");
    if while_installing {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !installer_runs(&f.prefix()) {
            assert!(Instant::now() < deadline, "the installer did not run");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = child.kill();
    let _ = child.wait();

    let again = f.provision();
    assert_eq!(
        again.status, 0,
        "after a kill at {marker}: {}",
        again.stdout
    );
    assert!(
        f.environment().join("installed.toml").is_file(),
        "no install is recorded"
    );
    assert_ready(&f);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_run_killed_while_creating_the_prefix_is_finished_by_the_next() {
    kill_at("prefix");
}

/// The fonts step stands for every step that changes the Prefix's registry through Wine: a run
/// killed in any of them leaves a Wine program and its wine server in the Prefix, and a step
/// half done, which the next run waits for and applies again. It does the most of them: it writes
/// a file of the Environment's, links the fonts Wine is shown, and imports values from a file it
/// puts on drive C:.
#[test]
fn a_run_killed_while_naming_the_fonts_is_finished_by_the_next() {
    kill_at("fonts");
}

/// Killed once the download of the installer has begun, which has made its file by then. A run
/// killed as the application's step begins, a moment before, leaves less: no file, or that one.
///
/// On ya-line's double of Wine: the kill comes while ya-line downloads, with no program
/// of Wine's running, and what the next run makes of what it left is ya-line's alone. That a run
/// after a kill on real Wine ends ready, as [`assert_ready`] holds, the kills that stay on the
/// pinned Runtime prove: while Wine makes the Prefix, while it names the fonts and while the
/// installer runs.
#[test]
fn a_run_killed_while_downloading_the_installer_is_finished_by_the_next() {
    kill_at_moment("@@progress step=download", false, Wine::Double);
}

#[test]
fn a_run_killed_while_the_installer_runs_is_finished_by_the_next() {
    kill_at_moment("@@progress step=install", true, Wine::Pinned);
}

/// A run killed after the installer had finished, before the install was recorded as complete,
/// leaves no stamp and no record: the next run installs again and ends as a first run does.
///
/// On ya-line's double of Wine: what the next run reads, the stamp and the record, and
/// what it does about them, running the installer again, are ya-line's, and the double's installer
/// leaves what the Stand-in's leaves (`tests/wine_double.rs`). The installer run again over an
/// installed application on real Wine is Repair's and Reinstall's (`reset.rs`:
/// `one_repair_puts_back_every_steps_work_and_what_no_check_sees`,
/// `reinstall_replaces_the_program_and_keeps_the_data_byte_for_byte`), and a run that ends ready
/// on real Wine is `provision_makes_an_empty_root_ready_and_a_second_run_changes_nothing`.
#[test]
fn a_run_killed_after_the_installer_finished_is_finished_by_the_next() {
    let f = Fixture::new();
    f.use_double();
    let first = f.provision();
    assert_eq!(first.status, 0, "{}", first.stdout);
    fs::remove_file(f.environment().join("stamp.toml")).expect("no stamp yet");
    fs::remove_file(f.environment().join("installed.toml")).expect("no record yet");
    let again = f.provision();
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert!(
        steps(&again).contains(&("application".to_owned(), "applied".to_owned())),
        "{}",
        again.stdout
    );
    assert_ready(&f);
    assert!(f.environment().join("installed.toml").is_file());
    f.bench.stop().expect("the Bench stops");
}

/// An installer download cut short fails the step, leaves no partial file and nothing in the
/// cache, and the next run downloads it again from its beginning. Cut short in a Reinstall, it
/// leaves everything as it was.
///
/// On ya-line's double of Wine: the download and the cache are ya-line's alone. That
/// the next run ends ready on real Wine, as [`assert_ready`] holds, is
/// `provision_makes_an_empty_root_ready_and_a_second_run_changes_nothing`.
#[test]
fn an_installer_download_cut_short_starts_again_from_the_beginning() {
    let f = Fixture::new();
    f.use_double();
    f.bench
        .http_trouble(&format!("/{INSTALLER}"), Trouble::CutAfter(4096));
    let cut = f.provision();
    assert_ne!(cut.status, 0, "{}", cut.stdout);
    assert_eq!(
        get(cut.first("error"), "code"),
        "application/download-failed",
        "{}",
        cut.stdout
    );
    let cache = f.root.join("cache/downloads/stand-in");
    let kept: Vec<String> = fs::read_dir(&cache)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(kept.is_empty(), "{kept:?}");
    let again = f.provision();
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert_ready(&f);
    let requests: Vec<String> = f
        .bench
        .recorded(bench::Fake::Http)
        .iter()
        .filter(|r| r["path"].as_str() == Some(&format!("/{INSTALLER}")))
        .map(|r| {
            r["headers"]["range"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(requests, ["", ""], "a request asked for part of the file");

    // A Reinstall's cut short has removed nothing: neither the application nor the installer kept
    // since the install, which a Repair runs without a network.
    let installer = cache.join("stand-in-setup.exe");
    let kept = fs::read(&installer).expect("the kept installer");
    f.bench
        .http_trouble(&format!("/{INSTALLER}"), Trouble::CutAfter(4096));
    let cut = f.ya_line(&["reset", "reinstall"]);
    assert_eq!(
        cut.error_codes(),
        ["application/download-failed"],
        "{}",
        cut.stdout
    );
    assert!(
        fs::read(&installer).is_ok_and(|now| now == kept),
        "the kept installer is not as it was"
    );
    assert_ready(&f);
    f.bench.stop().expect("the Bench stops");
}

/// What an interrupted run left of a Prefix it was making is ended and removed by the next run,
/// even when the Prefix itself is ready and a program of the half-made one had not yet made its
/// directory when the next run began.
///
/// On ya-line's double of Wine: the programs left behind are the test's shells, on
/// either Runtime, which ya-line finds by the Prefix's name whatever they run, and the Prefix ready
/// beside them only has to be there. Wine's own programs, left in a Prefix Wine was making, are
/// ended and their Prefix made again on real Wine in
/// `a_run_killed_while_creating_the_prefix_is_finished_by_the_next`.
#[test]
fn a_prefix_an_interrupted_run_was_making_is_removed_by_the_next_run() {
    let f = Fixture::new();
    f.use_double();
    let first = f.provision();
    assert_eq!(first.status, 0, "{}", first.stdout);
    let spawn = |prefix: &Path, script: &str| {
        f.bench
            .command("sh")
            .args(["-c", script])
            .env("WINEPREFIX", prefix)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a leftover program starts")
    };
    // One whose Prefix directory exists, and one that makes its directory only later, as a Wine
    // program that was just starting does.
    let made = f.environment().join("prefix.partial-999998");
    fs::create_dir_all(made.join("drive_c")).expect("a half-made Prefix");
    let mut running = spawn(&made, "exec sleep 120");
    let late = f.environment().join("prefix.partial-999999");
    let mut starting = spawn(
        &late,
        "sleep 2; mkdir -p \"$WINEPREFIX/drive_c\"; exec sleep 120",
    );
    let run = f.provision();
    assert_eq!(run.status, 0, "{}", run.stdout);
    for child in [&mut running, &mut starting] {
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().expect("waitable").is_none() {
            assert!(Instant::now() < deadline, "a leftover program still runs");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    assert!(!made.exists(), "{} is still there", made.display());
    assert!(!late.exists(), "{} was made", late.display());
    assert_ready_again(&f);
    f.bench.stop().expect("the Bench stops");
}

/// Waits until no Wine process of the Environment's Prefix is left. A wine server whose last
/// program was killed can outlive it by far more than its few seconds when the machine is loaded,
/// as in the full check, where these tests run side by side: one left alone after 10 seconds is
/// ended as ya-line ends one, with SIGTERM, so that it writes the registry out.
fn wait_until_gone(f: &Fixture) {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(30);
    let mut ended = false;
    loop {
        let left = ya_line::procs::of_prefix(&f.prefix());
        if left.is_empty() {
            return;
        }
        if !ended
            && started.elapsed() >= Duration::from_secs(10)
            && left.iter().all(|p| p.comm.starts_with("wineserver"))
        {
            for server in &left {
                if let Some(pid) = rustix::process::Pid::from_raw(server.pid as i32) {
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
                }
            }
            ended = true;
        }
        assert!(
            Instant::now() < deadline,
            "the Prefix's programs did not end: {:?}",
            left.iter()
                .map(|p| format!("{} {}", p.pid, p.comm))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The Environment is still ready, as after its first Provisioning.
fn assert_ready_again(f: &Fixture) {
    let status = f.status();
    assert_eq!(get(&status, "installed"), "yes", "{status:?}");
    assert_eq!(get(&status, "application.version"), "1.0.0");
}

/// On ya-line's double of Wine: the stamp is ya-line's own record of what its
/// Provisioning did, and the installer's checksum and the redirect it followed are its download's.
/// On real Wine, a first run ends `fresh` in
/// `provision_makes_an_empty_root_ready_and_a_second_run_changes_nothing`, and the application is
/// installed again over what is left of it by Repair and Reinstall (`reset.rs`).
#[test]
fn the_stamp_tells_how_the_environment_was_last_provisioned() {
    let f = Fixture::new();
    f.use_double();
    assert_eq!(get(&f.status(), "stamp"), "unknown");
    // The installer has moved on its own host: the redirect is followed, through the mirror.
    let moved = f
        .bench
        .www()
        .join("stand-in.ya-line.invalid/moved/stand-in-setup.exe");
    fs::create_dir_all(moved.parent().expect("a directory")).expect("www directories");
    fs::rename(f.bench.www().join(INSTALLER), &moved).expect("the installer moves");
    f.bench.http_trouble(
        &format!("/{INSTALLER}"),
        Trouble::Redirect("/moved/stand-in-setup.exe"),
    );
    let run = f.provision();
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(&f.status(), "stamp"), "fresh");
    let installed = fs::read_to_string(f.environment().join("installed.toml")).expect("installed");
    assert!(installed.contains("sha256 = "), "{installed}");
    // The status says which installer installed the application: the checksum of the file served.
    let served = fs::read(&moved).expect("the installer");
    let sum: String = sha2::Sha256::digest(&served)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(get(&f.status(), "application.sha256"), sum);

    // Another build provisioned it last.
    let stamp = f.environment().join("stamp.toml");
    let text = fs::read_to_string(&stamp).expect("the stamp");
    let foreign: String = text
        .lines()
        .map(|l| {
            if l.starts_with("ya-line = ") {
                "ya-line = \"0.0.1+000000000000\"".to_owned()
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&stamp, foreign).expect("a foreign stamp");
    assert_eq!(get(&f.status(), "stamp"), "foreign");
    // This build finds nothing to do.
    let run = f.provision();
    assert_eq!(get(run.first("provision"), "stamp"), "current");
    assert_eq!(get(&f.status(), "stamp"), "current");

    // Something was undone, and this build applies it again.
    let entry = f.prefix().join("drive_c/users");
    let launcher = find_files(&entry, "stand-in-launcher.exe")
        .pop()
        .expect("the entry point");
    fs::remove_file(&launcher).expect("the entry point goes");
    assert_eq!(get(&f.status(), "installed"), "no");
    let run = f.provision();
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(&f.status(), "stamp"), "refreshed");
    assert_eq!(get(&f.status(), "installed"), "yes");

    fs::write(&stamp, "not = = toml").expect("a damaged stamp");
    assert_eq!(get(&f.status(), "stamp"), "unknown");
    f.bench.stop().expect("the Bench stops");
}

/// Every file called `name` under `dir`.
fn find_files(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_dir() {
            found.extend(find_files(&path, name));
        } else if entry.file_name() == name {
            found.push(path);
        }
    }
    found
}

#[test]
fn the_profile_is_configuration_and_the_version_is_in_status() {
    let f = Fixture::new();
    let entry = f.ya_line(&["config", "get", "environment.default.profile"]);
    assert_eq!(get(entry.first("config"), "value"), "stand-in");
    let refused = f.ya_line(&[
        "config",
        "set",
        "environment.default.profile",
        "no-such-app",
    ]);
    assert_eq!(refused.error_codes(), ["config/invalid-value"]);
    let status = f.status();
    assert_eq!(get(&status, "application.profile"), "stand-in");
    assert_eq!(get(&status, "application.version"), "");
    assert_eq!(get(&status, "installed"), "no");
    f.bench.stop().expect("the Bench stops");
}

/// On ya-line's double of Wine: the step fails before any program of Wine's runs but
/// `wine --version`, which the Runtime's check asks of either.
#[test]
fn a_directory_in_the_prefixs_place_is_left_alone() {
    let f = Fixture::new();
    f.use_double();
    let keep = f.prefix().join("notes.txt");
    fs::create_dir_all(f.prefix()).expect("a directory where the Prefix goes");
    fs::write(&keep, "someone's file").expect("a file in it");
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["provision/prefix-failed"],
        "{}",
        run.stdout
    );
    assert_eq!(
        steps(&run).last(),
        Some(&("prefix".to_owned(), "failed".to_owned()))
    );
    assert_eq!(
        fs::read_to_string(&keep).expect("the file"),
        "someone's file"
    );
    f.bench.stop().expect("the Bench stops");
}

/// A stand-in for `wine` that answers its version and makes a bare 64-bit Prefix, and whose `reg`
/// ends with the exit status `FAKE_REG_EXIT` names without changing anything: for the failure
/// paths of registry changes, which a real Wine does not take on demand.
fn fake_wine(dir: &Path) -> PathBuf {
    let wine = dir.join("fake-wine/bin/wine");
    fs::create_dir_all(wine.parent().expect("a directory")).expect("the fake's directory");
    write_program(
        &wine,
        b"#!/bin/sh\n\
         case \"$1\" in\n\
         --version) echo wine-11.21 ;;\n\
         wineboot) mkdir -p \"$WINEPREFIX\" && printf 'WINE REGISTRY Version 2\\n#arch=win64\\n' \
         > \"$WINEPREFIX/system.reg\" ;;\n\
         reg) exit \"${FAKE_REG_EXIT:-1}\" ;;\n\
         *) exit 1 ;;\n\
         esac\n",
    );
    wine
}

#[test]
fn registry_changes_that_fail_or_do_not_hold_stop_their_step() {
    let f = Fixture::new();
    let wine = fake_wine(f.bench.dir());
    let selected = f.ya_line(&["runtime", "use", wine.to_str().expect("UTF-8")]);
    assert_eq!(selected.status, 0, "{}", selected.stdout);

    // `reg add` fails.
    let run = Run::from(
        f.command(&["provision"])
            .env("FAKE_REG_EXIT", "1")
            .output()
            .expect("ya-line runs"),
    );
    run.assert_exit_matches_errors();
    assert_eq!(
        run.error_codes(),
        ["provision/registry-failed"],
        "{}",
        run.stdout
    );
    assert_eq!(
        steps(&run).last(),
        Some(&("prefix".to_owned(), "failed".to_owned()))
    );
    assert!(
        !f.prefix().exists(),
        "a half-made Prefix took the Prefix's place"
    );

    // `reg add` says it worked, and the setting is still not there.
    let run = Run::from(
        f.command(&["provision"])
            .env("FAKE_REG_EXIT", "0")
            .output()
            .expect("ya-line runs"),
    );
    run.assert_exit_matches_errors();
    assert_eq!(
        run.error_codes(),
        ["provision/step-unsatisfied"],
        "{}",
        run.stdout
    );
    assert_eq!(
        steps(&run).last(),
        Some(&("prefix".to_owned(), "failed".to_owned()))
    );
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn an_environment_that_cannot_be_written_is_reported() {
    let f = Fixture::new();
    fs::create_dir_all(f.environment().parent().expect("a directory")).expect("environments");
    // A file where the Environment's directory goes; permissions would not stop a root user.
    fs::write(f.environment(), "").expect("a file in the way");
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["provision/environment-unwritable"],
        "{}",
        run.stdout
    );
    f.bench.stop().expect("the Bench stops");
}

/// A Windows program that ends with exit code 3, built with MinGW.
fn failing_installer(dir: &Path) -> PathBuf {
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

/// The manifest first, with the recommended Runtime selected: a Wine at a path reads no manifest
/// (`runtime::selected`), so a bad one would fail nothing on it. Then on ya-line's double of Wine:
/// the downloads, the redirects, a Runtime that is not there, a busy Prefix and the
/// codes are ya-line's. What they no longer show on real Wine is proven there elsewhere: the steps
/// before the application's applied, in
/// `provision_makes_an_empty_root_ready_and_a_second_run_changes_nothing`; a Windows program that
/// fails ending with a status that is not 0, as the double ends one it cannot run, in
/// `tests/wine_double.rs`; Wine's programs taken for the application's (`reset.rs`,
/// `each_level_refuses_while_the_application_runs_unless_told_to_stop_it`), and those a killed run
/// left waited for, in `a_run_killed_while_naming_the_fonts_is_finished_by_the_next`.
#[test]
fn each_failure_names_its_step_and_carries_a_code() {
    let f = Fixture::new();
    let installer = f.bench.www().join(INSTALLER);

    // A manifest that cannot be read fails the Runtime's step.
    let manifest = f.bench.dir().join("bad-manifest.toml");
    fs::write(&manifest, "not = = a manifest").expect("a bad manifest");
    let run = Run::from(
        f.command(&["provision"])
            .env("YA_LINE_RUNTIME_MANIFEST", &manifest)
            .output()
            .expect("ya-line runs"),
    );
    run.assert_exit_matches_errors();
    assert_eq!(
        run.error_codes(),
        ["runtime/bad-manifest"],
        "{}",
        run.stdout
    );
    assert_eq!(steps(&run), [("runtime".to_owned(), "failed".to_owned())]);
    f.use_double();

    // No installer at its address.
    fs::remove_file(&installer).expect("the installer goes");
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["application/download-failed"],
        "{}",
        run.stdout
    );
    assert_eq!(
        steps(&run).last(),
        Some(&("application".to_owned(), "failed".to_owned()))
    );
    assert!(
        steps(&run).contains(&("graphics".to_owned(), "applied".to_owned())),
        "{:?}",
        steps(&run)
    );
    assert_eq!(get(&f.status(), "installed"), "no");

    // A redirect to a host the profile does not list is refused; nothing is downloaded.
    fs::copy(built("stand-in-setup.exe"), &installer).expect("the installer again");
    let path = format!("/{INSTALLER}");
    f.bench.http_trouble(
        &path,
        Trouble::Redirect("https://elsewhere.example/stand-in-setup.exe"),
    );
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["application/redirect-refused"],
        "{}",
        run.stdout
    );
    assert_eq!(
        steps(&run).last(),
        Some(&("application".to_owned(), "failed".to_owned()))
    );
    let downloads = f.root.join("cache/downloads/stand-in");
    assert_eq!(fs::read_dir(&downloads).map(|d| d.count()).unwrap_or(0), 0);
    // So is a redirect away from HTTPS on the address's own host.
    f.bench.http_trouble(
        &path,
        Trouble::Redirect("http://stand-in.ya-line.invalid/stand-in-setup.exe"),
    );
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["application/redirect-refused"],
        "{}",
        run.stdout
    );
    f.bench.http_clear_trouble(&path);

    // An installer that fails.
    fs::copy(failing_installer(f.bench.dir()), &installer).expect("the failing installer");
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["provision/install-failed"],
        "{}",
        run.stdout
    );
    assert_eq!(
        steps(&run).last(),
        Some(&("application".to_owned(), "failed".to_owned()))
    );

    // A Runtime that is not there and cannot be installed by ya-line, in settings written whole,
    // which keep the first-run notice's acknowledgement; then the double again.
    let config = f.root.join("config/config.toml");
    fs::create_dir_all(config.parent().expect("a directory")).expect("the config directory");
    fs::write(
        &config,
        format!(
            "schema = 1\n[runtime]\nselected = \"/nowhere/wine\"\n[notice]\nacknowledged = {}\n",
            ya_line::notice::VERSION
        ),
    )
    .expect("config");
    let run = f.provision();
    assert_eq!(run.error_codes(), ["runtime/not-found"], "{}", run.stdout);
    assert_eq!(
        steps(&run).last(),
        Some(&("runtime".to_owned(), "failed".to_owned()))
    );
    fs::write(
        &config,
        format!(
            "schema = 1\n[notice]\nacknowledged = {}\n",
            ya_line::notice::VERSION
        ),
    )
    .expect("the acknowledgement alone");
    f.use_double();

    // A program that runs in the Prefix is the application, or one a person started there: the
    // Environment is not changed under it, and Provisioning says so at once.
    fs::copy(built("stand-in-setup.exe"), &installer).expect("the installer again");
    let mut busy = f.busy();
    let started = Instant::now();
    let run = f.provision();
    assert_eq!(
        run.error_codes(),
        ["provision/prefix-busy"],
        "{}",
        run.stdout
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    let _ = busy.kill();
    let _ = busy.wait();
    wait_until_gone(&f);
    // One an interrupted Provisioning left is waited for, and so not in the way once it ended. One
    // that keeps running stops Provisioning after a limit, by a unit test of `ya_line::provision`.
    let mut left = f.busy_with(&[(ya_line::procs::PROVISIONING_MARK, "1")]);
    let mut provision = f.command(&["provision"]);
    let mut provision = provision.stdout(Stdio::piped()).spawn().expect("it starts");
    let mut lines = BufReader::new(provision.stdout.take().expect("its output")).lines();
    let waits = lines.by_ref().map(|l| l.expect("a line")).find(|line| {
        assert!(!line.contains("state=applying"), "it did not wait: {line}");
        line.starts_with("@@progress ") && line.contains("step=wait")
    });
    assert!(waits.is_some(), "Provisioning did not say that it waits");
    let _ = left.kill();
    let _ = left.wait();
    let rest: Vec<String> = lines.map(|l| l.expect("a line")).collect();
    let ended = provision.wait().expect("it ends");
    assert!(ended.success(), "{}", rest.join("\n"));
    f.bench.stop().expect("the Bench stops");
}
