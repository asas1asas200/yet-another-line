//! The menu entry, its icon and start on login (`docs/desktop.md`), with the Stand-in in
//! a Bench: Provisioning writes an entry that runs the AppImage and names the window class the
//! Stand-in's windows carry; launching it starts the application, and shows the one that runs;
//! start on login starts it hidden; the entry follows the AppImage to a new place, Doctor reports
//! one left behind; and Wipe leaves the desktop's folders as they were before the installation.
//!
//! A program of the test's own stands in for the AppImage file: it runs the ya-line under test as
//! the AppImage runs its own. Entries are launched by GLib (`gio launch`), as a desktop launches
//! them. The Stand-in comes installed, from the prepared Environment (`docs/checks.md`); for the
//! Wipe, which starts no Session, it is installed on ya-line's double of Wine.

use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use bench::{Bench, Kind, Options};
use common::fixture::{Fixture, LONG, get};
use common::stand_in::{eventually, finish};
use common::{Run, TestDirs, copy_program, write_program, ya_line_binary};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

/// Runs `command` to its end, as the Fixture runs ya-line.
fn run(command: Command) -> Run {
    let finished = finish(command, LONG);
    Run::from(Output {
        status: finished.status,
        stdout: finished.stdout.into_bytes(),
        stderr: Vec::new(),
    })
}

/// The value of `name` in the `[Desktop Entry]` group of `text`.
fn key<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
}

/// The arguments an `Exec` value stands for, as the Desktop Entry Specification reads it: the
/// string type's escapes first, then the quoting, with `%%` a percent sign. It holds no field code.
fn arguments(value: &str) -> Vec<String> {
    let mut unescaped = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => unescaped.push('\\'),
                Some(other) => {
                    unescaped.push('\\');
                    unescaped.push(other);
                }
                None => unescaped.push('\\'),
            }
        } else {
            unescaped.push(c);
        }
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = unescaped.chars().peekable();
    let mut started = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => current.push(chars.next().expect("an escaped character")),
            '%' => {
                assert_eq!(chars.next(), Some('%'), "a field code in {value:?}");
                current.push('%');
                started = true;
            }
            ' ' if !quoted => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            _ => {
                current.push(c);
                started = true;
            }
        }
    }
    assert!(!quoted, "an unclosed quote in {value:?}");
    if started {
        args.push(current);
    }
    args
}

/// A program at `at` that stands in for the AppImage file: it runs the ya-line under test with the
/// root and overlay the Fixture gives ya-line, as the AppImage runs its own ya-line.
fn fake_appimage(f: &Fixture, at: &Path) {
    fs::create_dir_all(at.parent().expect("a folder")).expect("its folder");
    let script = format!(
        "#!/bin/sh\nexec env YA_LINE_ROOT='{root}' {overlay}='{overlay_path}' '{ya_line}' \"$@\"\n",
        root = f.root.display(),
        overlay = ya_line::runtime::OVERLAY_VAR,
        overlay_path = common::runtime_overlay().display(),
        ya_line = ya_line_binary().display(),
    );
    write_program(at, script.as_bytes());
}

/// Notes `image` as the AppImage ya-line was last started from, as the AppImage's start notes it,
/// in the data folder of a ya-line root.
fn note_appimage(root: &Path, image: &Path) {
    note_appimage_in(&root.join("data"), image);
}

/// [`note_appimage`] in the data folder `data`.
fn note_appimage_in(data: &Path, image: &Path) {
    fs::create_dir_all(data).expect("the data folder");
    fs::write(
        data.join("appimage.path"),
        image.as_os_str().as_encoded_bytes(),
    )
    .expect("the note");
}

/// Launches the desktop file at `file` as a desktop does, with the Bench's environment: GLib reads
/// it, refuses it when its `TryExec` names no program, and starts what its `Exec` says.
fn launch(bench: &Bench, file: &Path) {
    let out = bench
        .command("gio")
        .arg("launch")
        .arg(file)
        .output()
        .expect("gio runs");
    assert!(
        out.status.success(),
        "gio launch {}: {out:?}",
        file.display()
    );
}

/// The Stand-in's main window as its program sees it: `shown` or `hidden`.
fn main_window(f: &Fixture) -> String {
    f.ask("state")["main"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// `WM_CLASS` of the viewable window of the Session's `stand-in.exe`, instance and class.
fn stand_in_class(f: &Fixture) -> Option<(String, String)> {
    let window = f.bench.x11_windows().ok()?.into_iter().find(|w| {
        w.viewable
            && w.pid.is_some_and(|pid| {
                ya_line::procs::image(pid).is_some_and(|i| i.eq_ignore_ascii_case("stand-in.exe"))
            })
            && !w.override_redirect
    })?;
    let (conn, _) = x11rb::connect(Some(f.bench.display())).ok()?;
    let reply = conn
        .get_property(
            false,
            window.id,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            0,
            64,
        )
        .ok()?
        .reply()
        .ok()?;
    let mut parts = reply.value.split(|b| *b == 0);
    let instance = String::from_utf8_lossy(parts.next()?).into_owned();
    let class = String::from_utf8_lossy(parts.next()?).into_owned();
    Some((instance, class))
}

/// The processes of the Session's main program.
fn stand_ins(f: &Fixture) -> Vec<u32> {
    f.members()
        .into_iter()
        .filter(|pid| {
            ya_line::procs::image(*pid).is_some_and(|i| i.eq_ignore_ascii_case("stand-in.exe"))
        })
        .collect()
}

#[test]
fn the_entry_runs_the_appimage_its_windows_match_and_it_shows_the_running_application() {
    let f = Fixture::prepared(Kind::X11);
    // A place with a space and a quote, which the entry's `Exec` quotes.
    let image = f.bench.dir().join("my apps/it's ya-line.AppImage");
    fake_appimage(&f, &image);
    note_appimage(&f.root, &image);
    f.succeed(&["provision"]);

    let entry_file = f.root.join("desktop/applications/ya-line-default.desktop");
    let entry = fs::read_to_string(&entry_file).expect("the menu entry");
    let image_text = image.to_str().expect("UTF-8");
    assert_eq!(key(&entry, "Type"), Some("Application"));
    assert_eq!(key(&entry, "Name"), Some("Stand-in"));
    assert_eq!(
        arguments(key(&entry, "Exec").expect("Exec")),
        [image_text, "start"]
    );
    assert_eq!(key(&entry, "TryExec"), Some(image_text));
    assert_eq!(key(&entry, "X-YaLine-Environment"), Some("default"));
    let icon = PathBuf::from(key(&entry, "Icon").expect("Icon"));
    assert_eq!(fs::read(&icon).expect("the icon"), ya_line::desktop::ICON);
    assert!(icon.starts_with(f.root.join("data")), "{}", icon.display());
    let class = key(&entry, "StartupWMClass")
        .expect("StartupWMClass")
        .to_owned();
    assert_eq!(class, "stand-in.exe");
    // Its action opens the Launcher window: the AppImage without arguments.
    let action = entry
        .split("[Desktop Action launcher]\n")
        .nth(1)
        .expect("the action");
    let action_exec = action
        .lines()
        .find_map(|line| line.strip_prefix("Exec="))
        .expect("the action's Exec");
    assert_eq!(arguments(action_exec), [image_text]);

    // Launching it starts the application, whose window carries the class the entry names: a dock
    // matches the window to the entry by it.
    launch(&f.bench, &entry_file);
    eventually("the Stand-in's main window", || {
        (f.try_ask("state")["main"] == "shown").then_some(())
    });
    let (instance, window_class) = eventually("the main window's class", || stand_in_class(&f));
    assert_eq!(
        (instance.as_str(), window_class.as_str()),
        (class.as_str(), class.as_str())
    );
    let first = stand_ins(&f);
    assert_eq!(first.len(), 1, "{first:?}");

    // Closed to its tray icon, as its close button does, and launched again: the one that runs
    // shows, and no other starts.
    f.ask("close");
    eventually("the main window to hide", || {
        (main_window(&f) == "hidden").then_some(())
    });
    launch(&f.bench, &entry_file);
    eventually("the main window to show again", || {
        (main_window(&f) == "shown").then_some(())
    });
    assert_eq!(stand_ins(&f), first);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn start_on_login_starts_the_application_hidden_and_opens_no_window() {
    let f = Fixture::prepared(Kind::X11);
    let image = f.bench.dir().join("ya-line.AppImage");
    fake_appimage(&f, &image);
    note_appimage(&f.root, &image);
    f.succeed(&["provision"]);
    let autostart_file = f.root.join("desktop/autostart/ya-line-default.desktop");
    assert!(!autostart_file.exists(), "off by default");

    let set = f.succeed(&["config", "set", "general.start_on_login", "true"]);
    assert_eq!(get(set.first("config"), "value"), "true");
    let autostart = fs::read_to_string(&autostart_file).expect("the file that starts it on login");
    // It runs ya-line's start, hidden: the Launcher window, which the AppImage opens without
    // arguments, stays closed.
    assert_eq!(
        arguments(key(&autostart, "Exec").expect("Exec")),
        [image.to_str().unwrap(), "start", "--hidden"]
    );
    assert_eq!(key(&autostart, "StartupWMClass"), Some("stand-in.exe"));

    // Logging in runs it: the application starts, its window shows and is closed to its tray icon.
    launch(&f.bench, &autostart_file);
    eventually("the Session to start hidden", || {
        f.log().contains("event=hide start=hidden").then_some(())
    });
    eventually("the main window to hide", || {
        (main_window(&f) == "hidden").then_some(())
    });
    let state = f.ask("state");
    assert_eq!(state["tray_icon"], true, "{state}");
    // As X shows it too, once Wine has unmapped it: the Session runs with no main window shown.
    let status = f.status_until("windows.main", "0");
    assert_eq!(get(&status, "state"), "running", "{}", status.to_line());

    // A start on login of an application that runs leaves it as it is.
    let again = f.ya_line(&["start", "--hidden"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert_eq!(main_window(&f), "hidden");
    // The menu entry shows it.
    launch(
        &f.bench,
        &f.root.join("desktop/applications/ya-line-default.desktop"),
    );
    eventually("the main window to show", || {
        (main_window(&f) == "shown").then_some(())
    });

    // Off: the file goes at once, and the entry stays.
    f.succeed(&["config", "set", "general.start_on_login", "false"]);
    assert!(!autostart_file.exists());
    assert!(
        f.root
            .join("desktop/applications/ya-line-default.desktop")
            .is_file()
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// The image laid out at `root` as an AppImage's: its `AppRun` is the ya-line under test, which
/// runs its `usr/bin/ya-line`, the same ya-line.
fn appdir(root: &Path) {
    fs::create_dir_all(root.join("usr/bin")).unwrap();
    copy_program(&ya_line_binary(), &root.join("AppRun"));
    copy_program(&ya_line_binary(), &root.join("usr/bin/ya-line"));
}

/// Runs the image at `appdir`, mounted from the AppImage file `image`, with `args`, as the
/// AppImage's runtime runs it.
fn run_mounted(dirs: &TestDirs, appdir: &Path, image: &Path, args: &[&str]) -> Run {
    let plain = dirs.ya_line();
    let mut mounted = Command::new(appdir.join("AppRun"));
    mounted.env_clear();
    for (name, value) in plain.get_envs() {
        if let Some(value) = value {
            mounted.env(name, value);
        }
    }
    mounted
        .env("APPDIR", appdir)
        .env("APPIMAGE", image)
        .args(args)
        .current_dir(dirs.path("cwd"));
    run(mounted)
}

#[test]
fn the_entry_follows_the_appimage_to_its_new_place_and_doctor_reports_one_left_behind() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    common::acknowledge_notice(&root);
    let appdir_path = dirs.path("mount");
    appdir(&appdir_path);
    let old = dirs.path("Downloads/ya-line.AppImage");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, "").unwrap();
    // Started from the AppImage, ya-line notes where it is.
    let run = run_mounted(&dirs, &appdir_path, &old, &["paths"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    // The application counts as installed once its entry point is in the Prefix; start on login
    // then puts the entry and the file that starts it in place.
    let launcher = root.join(
        "data/environments/default/prefix/drive_c/users/user/AppData/Local/YaLineStandIn/bin/stand-in-launcher.exe",
    );
    fs::create_dir_all(launcher.parent().unwrap()).unwrap();
    fs::write(&launcher, "").unwrap();
    let set = dirs.run(&["config", "set", "general.start_on_login", "true"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    let entry_file = root.join("desktop/applications/ya-line-default.desktop");
    let autostart_file = root.join("desktop/autostart/ya-line-default.desktop");
    for file in [&entry_file, &autostart_file] {
        let text = fs::read_to_string(file).unwrap();
        assert_eq!(key(&text, "TryExec"), old.to_str(), "{}", file.display());
    }
    let passed = dirs.run(&["doctor"]);
    let check = passed
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/desktop-entry")
        .expect("the entry's check")
        .clone();
    assert_eq!(get(&check, "result"), "passed", "{}", check.to_line());

    // Moved: Doctor says so, with the remedy, and names no path.
    let new = dirs.path("Apps/ya-line.AppImage");
    fs::create_dir_all(new.parent().unwrap()).unwrap();
    fs::rename(&old, &new).unwrap();
    let doctor = dirs.run(&["doctor"]);
    let check = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/desktop-entry")
        .expect("the entry's check")
        .clone();
    assert_eq!(get(&check, "result"), "failed", "{}", check.to_line());
    assert_eq!(
        get(&check, "remedy"),
        ya_line::codes::ENVIRONMENT_DESKTOP_ENTRY.remedy()
    );
    assert!(
        !check.to_line().contains("Downloads"),
        "{}",
        check.to_line()
    );

    // Started from its new place, ya-line points both files there.
    let run = run_mounted(&dirs, &appdir_path, &new, &["paths"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    for file in [&entry_file, &autostart_file] {
        let text = fs::read_to_string(file).unwrap();
        assert_eq!(key(&text, "TryExec"), new.to_str(), "{}", file.display());
        assert_eq!(
            arguments(key(&text, "Exec").unwrap())[0],
            new.to_str().unwrap()
        );
    }
    let doctor = dirs.run(&["doctor"]);
    let check = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/desktop-entry")
        .expect("the entry's check")
        .clone();
    assert_eq!(get(&check, "result"), "passed", "{}", check.to_line());
}

/// Every file under `dir`, by its path below it.
fn files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(at) = todo.pop() {
        let Ok(entries) = fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push(
                    path.strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    found.sort();
    found
}

#[test]
fn start_on_login_writes_nothing_outside_the_users_own_folders() {
    // The desktop's own layout: no ya-line root.
    let dirs = TestDirs::new();
    let ya_line = |args: &[&str]| {
        let mut command = dirs.ya_line();
        command.env_remove("YA_LINE_ROOT").args(args);
        Run::from(command.output().unwrap())
    };
    let data = dirs.path("xdg-data/ya-line");
    let image = dirs.path("Apps/ya-line.AppImage");
    fs::create_dir_all(image.parent().unwrap()).unwrap();
    fs::write(&image, "").unwrap();
    note_appimage_in(&data, &image);
    let launcher = data.join(
        "environments/default/prefix/drive_c/users/user/AppData/Local/YaLineStandIn/bin/stand-in-launcher.exe",
    );
    fs::create_dir_all(launcher.parent().unwrap()).unwrap();
    fs::write(&launcher, "").unwrap();
    let set = ya_line(&["config", "set", "general.start_on_login", "true"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    // The menu entry, and the hidden entries that name the windows of the Stand-in's other programs
    // and the Launcher window's.
    assert_eq!(
        files(&dirs.path("xdg-data/applications")),
        [
            "ya-line-default-stand-in-call.desktop",
            "ya-line-default-stand-in-launcher.desktop",
            "ya-line-default-stand-in-viewer.desktop",
            "ya-line-default.desktop",
            "ya-line-launcher.desktop",
        ]
    );
    assert_eq!(
        files(&dirs.path("xdg-config/autostart")),
        ["ya-line-default.desktop"]
    );
    assert!(files(&data).contains(&"desktop/ya-line.png".to_owned()));
    // Nothing else: no file in the home, the cache, the state, the runtime folder or a ya-line
    // root.
    for outside in [
        "home",
        "xdg-cache",
        "xdg-state",
        "xdg-run",
        "tmp",
        "cwd",
        "root",
    ] {
        assert_eq!(
            files(&dirs.path(outside)),
            Vec::<String>::new(),
            "{outside}"
        );
    }
    let config: Vec<String> = fs::read_dir(dirs.path("xdg-config"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let mut config = config;
    config.sort();
    assert_eq!(config, ["autostart", "ya-line"]);
    // Off again: the file goes, and the folder ya-line made for it stays until Wipe.
    let off = ya_line(&["config", "set", "general.start_on_login", "false"]);
    assert_eq!(off.status, 0, "{}", off.stdout);
    assert_eq!(
        files(&dirs.path("xdg-config/autostart")),
        Vec::<String>::new()
    );
}

#[test]
fn start_on_login_that_cannot_be_set_up_stays_off_and_says_why() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    let image = dirs.path("ya-line.AppImage");
    fs::write(&image, "").unwrap();
    note_appimage(&root, &image);
    let launcher = root.join(
        "data/environments/default/prefix/drive_c/users/user/AppData/Local/YaLineStandIn/bin/stand-in-launcher.exe",
    );
    fs::create_dir_all(launcher.parent().unwrap()).unwrap();
    fs::write(&launcher, "").unwrap();
    // A file where the folder of what starts on login is to be: it cannot be made.
    fs::create_dir_all(root.join("desktop")).unwrap();
    fs::write(root.join("desktop/autostart"), "").unwrap();
    let set = dirs.run(&["config", "set", "general.start_on_login", "true"]);
    assert_eq!(set.error_codes(), ["desktop/unwritable"], "{}", set.stdout);
    set.assert_exit_matches_errors();
    assert!(
        !set.stdout.contains(&*root.to_string_lossy()),
        "{}",
        set.stdout
    );
    let get_it = dirs.run(&["config", "get", "general.start_on_login"]);
    let record = get_it.first("config");
    assert_eq!(get(record, "value"), "false");
    assert_eq!(
        get(record, "set"),
        "no",
        "the setting went back to what it was"
    );
}

/// Every file and folder under `dir`, by its path below it, a file with its bytes; `None` when
/// `dir` is not there.
fn tree(dir: &Path) -> Option<BTreeMap<PathBuf, Option<Vec<u8>>>> {
    if !dir.exists() {
        return None;
    }
    let mut found = BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(at) = todo.pop() {
        for entry in fs::read_dir(&at).unwrap().filter_map(Result::ok) {
            let path = entry.path();
            let below = path.strip_prefix(dir).unwrap().to_owned();
            if path.is_dir() {
                found.insert(below, None);
                todo.push(path);
            } else {
                found.insert(below, Some(fs::read(&path).unwrap()));
            }
        }
    }
    Some(found)
}

#[test]
fn wipe_leaves_the_desktops_folders_as_they_were_before_the_installation() {
    // In the desktop's own layout, in the Bench's home: no ya-line root.
    let bench = Bench::start(&Options::new(Kind::X11)).expect("a Bench");
    common::fixture::serve_assets(&bench);
    let home = bench.dir().join("home");
    let applications = home.join(".local/share/applications");
    let autostart = home.join(".config/autostart");
    // Another program's entry was there, and no folder for what starts on login.
    fs::create_dir_all(&applications).unwrap();
    fs::write(
        applications.join("org.example.Other.desktop"),
        "[Desktop Entry]\nType=Application\nName=Other\nExec=other\n",
    )
    .unwrap();
    let before = (tree(&applications), tree(&autostart));
    assert_eq!(before.1, None);

    let data = home.join(".local/share/ya-line");
    let ya_line = |args: &[&str]| -> Run {
        let mut command = bench.command(ya_line_binary());
        command
            .args(args)
            .env(ya_line::runtime::OVERLAY_VAR, common::runtime_overlay());
        run(command)
    };
    let notice = ya_line(&[
        "config",
        "set",
        ya_line::notice::SETTING,
        &ya_line::notice::VERSION.to_string(),
    ]);
    assert_eq!(notice.status, 0, "{}", notice.stdout);
    let image = bench.dir().join("ya-line.AppImage");
    let script = format!(
        "#!/bin/sh\nexec env {overlay}='{overlay_path}' '{ya_line}' \"$@\"\n",
        overlay = ya_line::runtime::OVERLAY_VAR,
        overlay_path = common::runtime_overlay().display(),
        ya_line = ya_line_binary().display(),
    );
    write_program(&image, script.as_bytes());
    note_appimage_in(&data, &image);
    // The Stand-in installed on ya-line's double of Wine: the entry, the start on login
    // and the Wipe are ya-line's, and the Prefix only has to hold the application. A Wipe on real
    // Wine is `reset.rs`'s.
    let double = common::wine_double::runtime();
    let chosen = ya_line(&["runtime", "use", double.to_str().expect("UTF-8")]);
    assert_eq!(chosen.status, 0, "{}", chosen.stdout);
    let provision = ya_line(&["provision"]);
    assert_eq!(provision.status, 0, "{}", provision.stdout);
    assert_eq!(
        get(provision.first("provision"), "stamp"),
        "fresh",
        "{}",
        provision.stdout
    );
    let on = ya_line(&["config", "set", "general.start_on_login", "true"]);
    assert_eq!(on.status, 0, "{}", on.stdout);
    assert!(applications.join("ya-line-default.desktop").is_file());
    assert!(applications.join("ya-line-launcher.desktop").is_file());
    assert!(autostart.join("ya-line-default.desktop").is_file());

    let wipe = ya_line(&["reset", "wipe"]);
    assert_eq!(wipe.status, 0, "{}", wipe.stdout);
    assert_eq!((tree(&applications), tree(&autostart)), before);
    assert!(
        !data.exists(),
        "ya-line's data folder, with the icon, is gone"
    );
    bench.stop().expect("the Bench stops");
}
