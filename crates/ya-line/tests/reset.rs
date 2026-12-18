//! The reset levels (ticket 30) with the Stand-in on the pinned Runtime in an X11 Bench:
//!
//! - Repair applies every step again: each step's work is damaged in turn, a Repair restores it,
//!   and a Provisioning after it finds every step satisfied. What no check sees, a library of the
//!   Runtime changed and one of Wine's programs gone from the Prefix, a Provisioning leaves and a
//!   Repair puts back. Repair runs the installer kept since the install, or one downloaded anew
//!   once the application has updated itself.
//! - Repair clears what a plug-in download that did not finish left, a plug-in recorded with a
//!   folder that holds no file, after it keeps a copy of the settings file, and leaves every
//!   plug-in with a file and every other byte of the application's data as they were.
//! - Reinstall removes the program folder and installs again with the installer downloaded anew,
//!   and the data folder, with a marker planted in it, is the same byte for byte.
//! - Wipe removes ya-line's places but the settings, a downloaded font and the Environment's font
//!   links and fontconfig cache among them (ticket 23), leaves the Host's files a Shared folder led
//!   to, and with `--settings` the settings too; an install then starts over from nothing.
//! - Each level refuses while the application runs, and with `--stop` stops it first.
//! - A Wipe cut short names the place it could not remove, and an install continues from what it
//!   left.
//!
//! Needs the built Stand-in and the pinned Runtime's archive.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bench::{Fake, Kind};
use common::fixture::{Fixture, get};
use common::stand_in::assets;
use sha2::{Digest, Sha256};

/// The Environment's directory.
fn environment(f: &Fixture) -> PathBuf {
    f.root.join("data/environments/default")
}

/// The Steps a Provisioning reported, as `id state`.
fn steps(run: &common::Run) -> Vec<String> {
    run.of_kind("step")
        .into_iter()
        .map(|r| format!("{} {}", get(r, "id"), get(r, "state")))
        .collect()
}

/// A Provisioning that finds every step satisfied and applies nothing.
fn assert_all_satisfied(f: &Fixture, after: &str) {
    let run = f.succeed(&["provision"]);
    let reported = steps(&run);
    assert!(
        !reported.is_empty() && reported.iter().all(|s| s.ends_with(" satisfied")),
        "after {after}: {reported:?}"
    );
}

/// Waits until no program of the Prefix runs, so that no wine server writes the registry over what
/// the test changes in its files.
fn wait_until_idle(f: &Fixture) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !ya_line::procs::of_prefix(&f.prefix()).is_empty() {
        assert!(
            Instant::now() < deadline,
            "the Prefix's programs did not end"
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Takes the value `name` out of the Prefix's user hive, as damage a Repair must undo.
fn drop_user_value(f: &Fixture, name: &str) {
    wait_until_idle(f);
    let path = f.prefix().join("user.reg");
    let text = fs::read_to_string(&path).expect("user.reg");
    let start = format!("\"{name}\"=");
    let kept: String = text
        .lines()
        .filter(|line| !line.starts_with(&start))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_ne!(kept.len(), text.len(), "{name} was not in user.reg");
    fs::write(&path, kept).expect("user.reg written");
}

/// Sets a value of the Prefix's user hive in the section of `key`, as a program of the Prefix
/// would have written it, while nothing runs there.
fn set_user_value(f: &Fixture, key: &str, name: &str, data: &str) {
    wait_until_idle(f);
    let path = f.prefix().join("user.reg");
    let text = fs::read_to_string(&path).expect("user.reg");
    let header = format!("[{}]", key.replace('\\', "\\\\"));
    let start = format!("\"{name}\"=");
    let mut inside = false;
    let mut set = false;
    let mut kept = String::new();
    for line in text.lines() {
        if line.starts_with('[') {
            inside = line.starts_with(&header);
        }
        if inside && line.starts_with(&start) {
            kept.push_str(&format!("{start}\"{data}\"\n"));
            set = true;
        } else {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    assert!(set, "{name} was not under {key} in user.reg");
    fs::write(&path, kept).expect("user.reg written");
}

/// The recommended Runtime's identifier, the one the tests' store holds.
fn pinned() -> String {
    ya_line::runtime::manifest::Manifest::parse(ya_line::runtime::manifest::BUILT_IN)
        .expect("the manifest")
        .recommended
}

/// The application's program and data folders on the Host.
fn program(f: &Fixture) -> PathBuf {
    f.prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
        .join("AppData/Local/YaLineStandIn/bin")
}

fn data(f: &Fixture) -> PathBuf {
    f.prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
        .join("AppData/Local/YaLineStandIn/data")
}

/// Every file under `dir`, by its path there, with its SHA-256.
fn digests(dir: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).expect("a folder").filter_map(Result::ok) {
            let path = entry.path();
            if entry.file_type().expect("a type").is_dir() {
                pending.push(path);
            } else {
                let digest = Sha256::digest(fs::read(&path).expect("a file"));
                let name = path
                    .strip_prefix(dir)
                    .expect("inside")
                    .display()
                    .to_string();
                found.push((name, format!("{digest:x}")));
            }
        }
    }
    found.sort();
    found
}

/// How many times the Bench's server was asked for the Stand-in's installer.
fn installer_asked(f: &Fixture) -> usize {
    f.bench
        .recorded(Fake::Http)
        .iter()
        .filter(|r| {
            r["path"]
                .as_str()
                .is_some_and(|p| p.ends_with("/stand-in-setup.exe"))
        })
        .count()
}

#[test]
fn repair_restores_each_steps_registry_values_in_turn() {
    let f = Fixture::new(Kind::X11);
    f.succeed(&["provision"]);
    for (step, value) in [
        ("prefix", "winemenubuilder.exe"),
        ("graphics", "Graphics"),
        ("input", "InputStyle"),
        ("scale", "LogPixels"),
    ] {
        drop_user_value(&f, value);
        let repair = f.succeed(&["reset", "repair"]);
        let done = repair.of_kind("reset");
        assert_eq!(get(done.last().expect("a reset record"), "state"), "done");
        assert!(
            steps(&repair).contains(&format!("{step} applied")),
            "{step}: {:?}",
            steps(&repair)
        );
        assert_all_satisfied(&f, &format!("{step} was damaged and repaired"));
    }
    f.bench.stop().expect("the Bench stops");
}

/// What a test does to a step's work.
type Damage = Box<dyn Fn(&Fixture)>;

#[test]
fn repair_restores_each_steps_files_in_turn() {
    let f = Fixture::new(Kind::X11);
    f.succeed(&["provision"]);
    let damages: [(&str, Damage); 6] = [
        (
            "dll-overrides",
            Box::new(|f: &Fixture| {
                let file = f.prefix().join("user.reg");
                let user = fs::read_to_string(&file).expect("user.reg");
                let changed = user.replace("\"msvcp140_2\"=\"\"", "\"msvcp140_2\"=\"builtin\"");
                assert_ne!(changed, user, "the viewer's override is not in user.reg");
                fs::write(&file, changed).expect("user.reg changes");
            }),
        ),
        (
            "fonts",
            Box::new(|f: &Fixture| {
                fs::remove_file(environment(f).join("fonts.conf")).expect("fonts.conf goes")
            }),
        ),
        (
            "handoff",
            Box::new(|f: &Fixture| {
                fs::remove_file(f.root.join("data/bin/ya-line-open-url")).expect("the handler goes")
            }),
        ),
        (
            "folders",
            Box::new(|f: &Fixture| {
                std::os::unix::fs::symlink("/", f.prefix().join("dosdevices/z:")).expect("Z:")
            }),
        ),
        (
            "application",
            Box::new(|f: &Fixture| fs::remove_dir_all(program(f)).expect("the program goes")),
        ),
        (
            "runtime",
            Box::new(|f: &Fixture| {
                fs::remove_file(f.root.join("data/runtimes").join(pinned()))
                    .expect("the Runtime goes")
            }),
        ),
    ];
    for (step, damage) in damages {
        wait_until_idle(&f);
        damage(&f);
        let repair = f.succeed(&["reset", "repair"]);
        assert!(
            steps(&repair).contains(&format!("{step} applied")),
            "{step}: {:?}",
            steps(&repair)
        );
        assert_all_satisfied(&f, &format!("{step} was damaged and repaired"));
    }
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn repair_puts_back_what_no_check_sees_and_a_provisioning_leaves() {
    let f = Fixture::new(Kind::X11);
    // A Runtime of this root's own, installed and recorded as ya-line installs one, rather than a
    // link to the tests' store, which Repair is not to change.
    let runtime = f.root.join("data/runtimes").join(pinned());
    fs::remove_file(&runtime).expect("the link to the store goes");
    f.succeed(&["provision"]);
    assert!(
        runtime.join(ya_line::runtime::seal::FILE).is_file(),
        "the Runtime's files were not recorded"
    );
    // A library of the Runtime that `wine --version` does not load, changed.
    let library = runtime.join("lib/wine/x86_64-windows/notepad.exe");
    let original = fs::read(&library).expect("the library");
    let mut changed = original.clone();
    changed.extend_from_slice(b"damage");
    fs::write(&library, &changed).expect("the library changed");
    // One of Wine's own programs, gone from the Prefix.
    wait_until_idle(&f);
    let program = f.prefix().join("drive_c/windows/system32/xcopy.exe");
    assert!(program.is_file(), "the Prefix has no xcopy.exe");
    fs::remove_file(&program).expect("xcopy.exe goes");

    assert_all_satisfied(&f, "damage no check sees");
    assert!(!program.exists(), "a Provisioning put xcopy.exe back");
    assert_eq!(fs::read(&library).expect("the library"), changed);

    let repair = f.succeed(&["reset", "repair"]);
    assert_eq!(
        get(repair.of_kind("reset").last().expect("done"), "state"),
        "done"
    );
    assert_eq!(
        fs::read(&library).expect("the library"),
        original,
        "the Runtime's library was not put back"
    );
    assert!(program.is_file(), "xcopy.exe was not put back");
    assert_all_satisfied(&f, "a Repair");
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn repair_runs_the_kept_installer_unless_the_application_has_updated_itself() {
    let f = Fixture::new(Kind::X11);
    f.succeed(&["provision"]);
    let asked = installer_asked(&f);
    f.succeed(&["reset", "repair"]);
    assert_eq!(installer_asked(&f), asked, "the kept installer did not run");
    // The application's version, as the registry holds it, is another now: it updated itself.
    set_user_value(
        &f,
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\YaLineStandIn",
        "DisplayVersion",
        "9.9.9",
    );
    f.succeed(&["reset", "repair"]);
    assert_eq!(
        installer_asked(&f),
        asked + 1,
        "the installer was not downloaded anew"
    );
    assert_all_satisfied(&f, "a Repair after an update");
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn repair_clears_what_a_plugin_download_that_did_not_finish_left_and_nothing_else() {
    let f = Fixture::new(Kind::X11);
    f.succeed(&["provision"]);
    // What LINE leaves of a download that did not finish, laid out as the Stand-in's profile says:
    // a plug-in recorded with a folder that holds no file, beside one fully fetched; and the rest
    // of the application's data.
    let plugin = data(&f).join("plugin");
    fs::create_dir_all(plugin.join("Call/1.0.0.940")).expect("an empty plug-in folder");
    fs::create_dir_all(plugin.join("Media/1.2.0.671")).expect("a plug-in folder");
    fs::write(plugin.join("Media/1.2.0.671/media.dll"), "fetched").expect("a plug-in");
    fs::write(plugin.join("plugin.bin"), [1u8, 2, 3]).expect("a file beside");
    fs::create_dir_all(data(&f).join("chats")).expect("a data folder");
    fs::write(data(&f).join("chats/one.db"), "a chat").expect("a file");
    let settings = data(&f).join("stand-in.ini");
    let before = "[global]\r\nexecuted_plugin_version_Call=1.0.0.940\r\n\
                  executed_plugin_version_Media=1.2.0.671\r\nother=1\r\n\
                  [account]\r\nexecuted_plugin_version_Call=keep\r\n";
    fs::write(&settings, before).expect("the settings file");
    let kept = |digests: Vec<(String, String)>| -> Vec<(String, String)> {
        digests
            .into_iter()
            .filter(|(name, _)| name != "stand-in.ini")
            .collect()
    };
    let others = kept(digests(&data(&f)));

    let run = f.succeed(&["reset", "repair"]);
    let records = run.of_kind("reset");
    assert_eq!(
        get(records[0], "removes"),
        "stale-plugins",
        "{}",
        run.stdout
    );
    let cleared: Vec<_> = records
        .iter()
        .filter(|r| get(r, "state") == "cleared")
        .collect();
    assert_eq!(cleared.len(), 1, "{}", run.stdout);
    assert_eq!(get(cleared[0], "plugin"), "Call");
    assert_eq!(get(records.last().expect("done"), "state"), "done");
    // The record is gone, every other byte is as it was, and the copy is of the file as it was.
    assert_eq!(
        fs::read_to_string(&settings).expect("the settings file"),
        "[global]\r\nexecuted_plugin_version_Media=1.2.0.671\r\nother=1\r\n\
         [account]\r\nexecuted_plugin_version_Call=keep\r\n"
    );
    let backup = PathBuf::from(get(cleared[0], "backup"));
    assert!(
        backup.starts_with(environment(&f).join("backups")),
        "{backup:?}"
    );
    assert_eq!(fs::read_to_string(&backup).expect("the copy"), before);
    // The empty folders are gone; every file of the data folder is as it was.
    assert!(
        !plugin.join("Call").exists(),
        "the empty plug-in folder stayed"
    );
    assert_eq!(
        kept(digests(&data(&f))),
        others,
        "the application's data changed"
    );
    assert_all_satisfied(&f, "a Repair that cleared a plug-in");

    // Nothing is left to clear: a second Repair keeps no copy and changes nothing.
    let after = fs::read(&settings).expect("the settings file");
    let again = f.succeed(&["reset", "repair"]);
    assert!(!again.stdout.contains("state=cleared"), "{}", again.stdout);
    assert_eq!(fs::read(&settings).expect("the settings file"), after);
    assert_eq!(
        fs::read_dir(environment(&f).join("backups"))
            .expect("the copies")
            .count(),
        1
    );
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn reinstall_replaces_the_program_and_keeps_the_data_byte_for_byte() {
    let f = Fixture::new(Kind::X11);
    f.succeed(&["provision"]);
    // What the application's user would have: files and a folder in its data folder.
    fs::create_dir_all(data(&f).join("chats")).expect("a data folder");
    fs::write(data(&f).join("marker.bin"), [0u8, 1, 2, 254, 255]).expect("a marker");
    fs::write(data(&f).join("chats/one.db"), "a chat").expect("a file");
    let before = digests(&data(&f));
    // The program as a Reinstall must not find it again: a file the installer does not make, and
    // the launcher changed. A file's inode tells nothing: a new file can get the old one's number.
    let launcher = program(&f).join("stand-in-launcher.exe");
    let installed = fs::read(&launcher).expect("the launcher");
    fs::write(program(&f).join("planted.txt"), "not the installer's").expect("a planted file");
    fs::write(&launcher, b"changed").expect("the launcher changed");
    let asked = installer_asked(&f);

    let run = f.succeed(&["reset", "reinstall"]);
    let records = run.of_kind("reset");
    assert_eq!(
        get(records[0], "removes"),
        "application,installer",
        "{}",
        run.stdout
    );
    assert_eq!(get(records.last().expect("done"), "state"), "done");
    assert_eq!(digests(&data(&f)), before, "the data folder changed");
    assert_eq!(
        fs::read(&launcher).expect("the launcher, there again"),
        installed,
        "the program was not installed again"
    );
    assert!(
        !program(&f).join("planted.txt").exists(),
        "the program folder was not removed"
    );
    assert_eq!(
        installer_asked(&f),
        asked + 1,
        "the installer was not downloaded anew"
    );
    assert_eq!(get(&f.status(), "installed"), "yes");
    assert_all_satisfied(&f, "a Reinstall");
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn wipe_removes_ya_lines_places_and_an_install_starts_over() {
    let f = Fixture::new(Kind::X11);
    // A Shared folder with a file, which Wipe leaves as it is.
    let projects = f.bench.dir().join("projects");
    fs::create_dir_all(&projects).expect("a folder");
    fs::write(projects.join("plan.txt"), "plan").expect("a file");
    f.succeed(&["folders", "share", &projects.to_string_lossy()]);
    f.succeed(&["start"]);
    f.main_until("shown");
    f.succeed(&["stop"]);
    // A font downloaded into the Environment, from the Bench's server (ticket 23).
    let offer = ya_line::fonts::offer("noto-sans-thai").expect("the Thai offer");
    let served = f.bench.www().join(offer.url.trim_start_matches("https://"));
    fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    fs::copy(assets().join("NotoSansThai-Regular.ttf"), &served).expect("served");
    f.succeed(&["fonts", "download", "noto-sans-thai"]);
    let fonts = [
        environment(&f).join("fonts/noto-sans-thai.ttf"),
        environment(&f).join("wine-fonts"),
        environment(&f).join("fontconfig-cache"),
    ];
    for there in &fonts {
        assert!(there.exists(), "{} is not there", there.display());
    }
    assert!(f.root.join("state").is_dir() && f.root.join("cache").is_dir());

    let run = f.succeed(&["reset", "wipe"]);
    assert_eq!(get(run.of_kind("reset")[0], "keeps"), "settings");
    for gone in ["data", "cache", "state", "run"] {
        assert!(!f.root.join(gone).exists(), "{gone} is still there");
    }
    for gone in &fonts {
        assert!(!gone.exists(), "{} is still there", gone.display());
    }
    assert!(
        f.root.join("config/config.toml").is_file(),
        "the settings went"
    );
    assert_eq!(
        fs::read_to_string(projects.join("plan.txt")).expect("kept"),
        "plan"
    );

    f.succeed(&["reset", "wipe", "--settings"]);
    let left: Vec<String> = fs::read_dir(&f.root)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(left.is_empty(), "left in ya-line's root: {left:?}");

    // An install starts over from nothing, the first-run notice and the Runtime too.
    let refused = f.ya_line(&["provision"]);
    assert_eq!(
        refused.error_codes(),
        ["notice/unacknowledged"],
        "{}",
        refused.stdout
    );
    assert!(
        refused
            .stdout
            .lines()
            .any(|line| line == ya_line::notice::TEXT),
        "{}",
        refused.stdout
    );
    let again = f.succeed(&["provision", "--acknowledge"]);
    assert!(
        steps(&again).contains(&"runtime applied".to_owned()),
        "{:?}",
        steps(&again)
    );
    assert_eq!(get(&f.status(), "installed"), "yes");
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn each_level_refuses_while_the_application_runs_unless_told_to_stop_it() {
    let f = Fixture::new(Kind::X11);
    f.succeed(&["start"]);
    f.main_until("shown");
    for level in ["repair", "reinstall", "wipe"] {
        let refused = f.ya_line(&["reset", level]);
        assert_eq!(
            refused.error_codes(),
            ["reset/application-runs"],
            "{level}: {}",
            refused.stdout
        );
        assert_eq!(get(&f.status(), "state"), "running", "after {level}");
    }
    assert!(f.root.join("data/environments/default/prefix").is_dir());
    // Before the first-run notice is acknowledged, as after a ya-line whose notice says something
    // new, Repair and Reinstall refuse before they stop anything.
    f.succeed(&["config", "set", ya_line::notice::SETTING, "0"]);
    for level in ["repair", "reinstall"] {
        let refused = f.ya_line(&["reset", level, "--stop"]);
        assert_eq!(
            refused.error_codes(),
            ["notice/unacknowledged"],
            "{level}: {}",
            refused.stdout
        );
        assert!(refused.of_kind("reset").is_empty(), "{}", refused.stdout);
        assert_eq!(get(&f.status(), "state"), "running", "after {level}");
    }
    assert_eq!(get(&f.status(), "notice"), "no");
    let repaired = f.succeed(&["reset", "repair", "--stop", "--acknowledge"]);
    assert_eq!(get(&f.status(), "notice"), "yes");
    assert_eq!(
        get(repaired.of_kind("reset").last().expect("done"), "state"),
        "done"
    );
    assert_eq!(get(&f.status(), "state"), "stopped");
    assert!(ya_line::procs::members(&f.prefix()).is_empty());
    // Wipe stops it too, and then removes the Environment.
    f.succeed(&["start"]);
    f.main_until("shown");
    let wiped = f.succeed(&["reset", "wipe", "--stop"]);
    assert_eq!(
        get(wiped.of_kind("reset").last().expect("done"), "state"),
        "done"
    );
    assert!(
        !f.root.join("data").exists(),
        "the Environment is still there"
    );
    assert!(ya_line::procs::of_prefix(&f.prefix()).is_empty());
    // --settings belongs to Wipe alone.
    let usage = f.ya_line(&["reset", "repair", "--settings"]);
    assert_eq!(usage.error_codes(), ["cli/usage"], "{}", usage.stdout);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_wipe_cut_short_names_the_place_and_an_install_continues() {
    // A folder's mode stops its owner, not the superuser, whom nothing would stop here.
    assert!(
        !rustix::process::geteuid().is_root(),
        "this test needs a user whom file modes bind"
    );
    let f = Fixture::new(Kind::X11);
    f.succeed(&["provision"]);
    // ya-line's root cannot be written: the data folder cannot be renamed aside.
    let mode = |path: &Path, mode: u32| {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("its mode")
    };
    mode(&f.root, 0o555);
    let cut = f.ya_line(&["reset", "wipe"]);
    mode(&f.root, 0o755);
    assert_eq!(cut.error_codes(), ["reset/failed"], "{}", cut.stdout);
    let error = cut.of_kind("error");
    let reason = get(error[0], "reason");
    assert!(reason.contains("data"), "{reason}");
    assert!(!reason.contains('/'), "a path in {reason}");
    // The Environments went first: an install starts over.
    assert!(!environment(&f).exists());
    let again = f.succeed(&["provision"]);
    assert!(
        steps(&again).contains(&"application applied".to_owned()),
        "{:?}",
        steps(&again)
    );
    f.bench.stop().expect("the Bench stops");
}
