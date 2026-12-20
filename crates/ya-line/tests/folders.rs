//! Shared folders and the tidy Prefix (ticket 25), with the Stand-in on the Managed runtime in an
//! X11 Bench, whose user has the five user directories in `user-dirs.dirs`, Downloads under a name
//! of its own (`Téléchargements`), as a French desktop names it:
//!
//! - Provisioning removes the drive that exposes the Host's root and both copies of Wine's `/`
//!   place, and points the Windows user's Desktop, Documents, Downloads, Pictures and Videos at the
//!   Bench's user directories as `user-dirs.dirs` names them; the Stand-in sees drive C: alone and
//!   its Downloads folder in the profile; a file it saves there appears in the Host's Downloads.
//! - The Stand-in's installer, which writes a desktop shortcut, leaves none on the Host's desktop,
//!   and the folders Wine makes with a Prefix leave nothing set aside.
//! - The Stand-in's file dialog lists Desktop, Documents and C:, no `/` and no Z:, and refuses a
//!   path on Z: and one by Wine's `\\?\unix\` names; a Z: path does not open, while a
//!   `\\?\unix\` one still does for the program itself: tidiness, not a security boundary.
//!   Its item dialog, as Qt opens LINE's, is Wine's own where no desktop portal answers (ticket
//!   72, `tests/file_chooser.rs` for the desktop's own).
//! - Unshared, Downloads becomes a folder of the Prefix's own and the Host's folder keeps its file.
//! - `ya-line folders share` shares a folder as the first letter the Prefix does not take (a drive
//!   Wine made, as for a removable medium, is passed over and left alone); it shows as that drive
//!   with its file, and in the file dialog; unshared, the drive goes and the folder stays.
//! - The Host's root is refused as a shared folder, and a link to it shares nothing and stops no
//!   start; Doctor says why.
//! - A shared folder removed from the Host: Doctor warns, and a Session starts all the same.
//! - A file dragged onto the Stand-in from a shared folder, and one from outside the shared
//!   folders, arrive with a path on drive C: that opens: the recommended Runtime names a file no
//!   drive reaches through a link to its folder from `C:\windows\temp\dropped` (ticket 70), where
//!   Wine 11.21 gave its `\\?\unix\` name, which LINE does not take; the test prints and checks
//!   the form each arrives in.
//! - Files copied as a file manager copies them, from a shared folder and from two folders outside
//!   them, and pasted with Ctrl+V into the Stand-in's text field, arrive as a drop of all three,
//!   each named as a dropped file is, and the field gets no text: the recommended Runtime drops
//!   the files a file manager copied where Ctrl+V would paste them, as LINE sends dropped files and
//!   pastes copied ones only as pictures or names (ticket 74). Text copied as a text editor copies
//!   it still pastes as text.
//!
//! Needs the built Stand-in and the pinned Runtime's archive.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use bench::Kind;
use common::fixture::{Fixture, get};
use common::stand_in::eventually;
use serde_json::Value;

/// The five user directories of the Bench's user: the key `user-dirs.dirs` names each by, the
/// Windows folder that is to lead to it, and its name in the home directory.
const USER_DIRS: [(&str, &str, &str); 5] = [
    ("XDG_DESKTOP_DIR", "Desktop", "Desktop"),
    ("XDG_DOCUMENTS_DIR", "Documents", "Documents"),
    ("XDG_DOWNLOAD_DIR", "Downloads", DOWNLOADS),
    ("XDG_PICTURES_DIR", "Pictures", "Pictures"),
    ("XDG_VIDEOS_DIR", "Videos", "Videos"),
];

/// The Host's Downloads, by a name Wine would not guess.
const DOWNLOADS: &str = "Téléchargements";

/// Writes the Bench user's `user-dirs.dirs` and makes the directories it names.
fn user_dirs(f: &Fixture) -> PathBuf {
    let home = f.bench.home();
    let config = home.join(".config");
    fs::create_dir_all(&config).expect("the user's configuration folder");
    let text: String = USER_DIRS
        .iter()
        .map(|(key, _, name)| format!("{key}=\"$HOME/{name}\"\n"))
        .collect();
    fs::write(config.join("user-dirs.dirs"), text).expect("user-dirs.dirs");
    for (_, _, name) in USER_DIRS {
        fs::create_dir_all(home.join(name)).expect("a user directory");
    }
    home.to_path_buf()
}

/// Whether the Prefix's machine-wide hive holds the key.
fn has_key(f: &Fixture, key: &str) -> bool {
    ya_line::registry::Hive::read(&f.prefix().join("system.reg"))
        .expect("system.reg")
        .has_key(key)
}

/// Asserts that `paths` is one file named `name`, through a link of the recommended Runtime's from
/// `C:\windows\temp\dropped`: `C:\windows\temp\dropped\PID-NUMBER\NAME`.
fn assert_dropped_through_drive_c(paths: &[String], name: &str) {
    let [path] = paths else {
        panic!("one dropped file: {paths:?}");
    };
    let rest = path
        .strip_prefix(r"C:\windows\temp\dropped\")
        .unwrap_or_else(|| panic!("a path through the links of drive C:: {path}"));
    let (link, file) = rest
        .split_once('\\')
        .unwrap_or_else(|| panic!("a link and a file: {path}"));
    assert!(
        link.split_once('-').is_some_and(|(pid, number)| {
            [pid, number]
                .iter()
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_hexdigit()))
        }),
        "a link named PID-NUMBER: {path}"
    );
    assert_eq!(file, name, "{path}");
}

/// A Host path as Wine's own names reach it, `\\?\unix\...`.
fn unix_name(path: &Path) -> String {
    format!(r"\\?\unix{}", path.display().to_string().replace('/', r"\"))
}

/// The Windows user's profile in the Prefix.
fn profile(f: &Fixture) -> PathBuf {
    f.prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
}

/// The Prefix's drive letters, by their links.
fn drives(f: &Fixture) -> Vec<String> {
    let mut letters: Vec<String> = fs::read_dir(f.prefix().join("dosdevices"))
        .expect("dosdevices")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.len() == 2 && n.ends_with(':'))
        .collect();
    letters.sort();
    letters
}

/// What the running Stand-in sees of its drives and personal folders.
fn seen(f: &Fixture) -> Value {
    f.ask("folders")["folders"].clone()
}

fn strings(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Doctor's `host/shared-folders` findings: result and text.
fn doctor(f: &Fixture) -> Vec<(String, String)> {
    let run = f.ya_line(&["doctor"]);
    run.of_kind("check")
        .into_iter()
        .filter(|r| get(r, "code") == "host/shared-folders")
        .map(|r| (get(r, "result").to_owned(), get(r, "finding").to_owned()))
        .collect()
}

/// Starts a Session and waits for the Stand-in's main window.
fn start(f: &Fixture) {
    f.succeed(&["start"]);
    f.main_until("shown");
}

/// The Stand-in's main window on the X display, with its place on the screen.
fn main_window(f: &Fixture) -> bench::x11::XWindow {
    eventually("the Stand-in's main window", || {
        let members = f.members();
        f.bench
            .x11_windows()
            .unwrap_or_default()
            .into_iter()
            .find(|w| {
                w.viewable
                    && !w.override_redirect
                    && w.transient_for.is_none()
                    && w.pid.is_some_and(|p| members.contains(&p))
                    && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
            })
    })
}

/// The `file://` address of `path` as a file manager writes it: every byte but the unreserved ones
/// and `/` percent-encoded.
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Drops the file `path` onto the Stand-in's main window; gives the paths it received.
fn drop_onto_stand_in(f: &Fixture, path: &Path) -> Vec<String> {
    let window = main_window(f);
    let centre = (
        window.x + window.width as i32 / 2,
        window.y + window.height as i32 / 2,
    );
    let uri = file_uri(path);
    let dropped =
        bench::x11::drop_files(f.bench.display(), window.id, centre, &[uri]).expect("the drop");
    assert!(
        dropped.accepted,
        "the Stand-in did not take the drop: {dropped:?}"
    );
    eventually("the drop to reach the Stand-in", || {
        let paths = strings(&f.ask("dropped")["paths"]);
        (!paths.is_empty()).then_some(paths)
    })
}

/// Clicks the Stand-in's text field, emptied first, and presses Ctrl+V there, as a person pastes,
/// while `copied` holds the clipboard; gives the paths the Stand-in then received as a drop, once
/// `expected` of them came or a few seconds passed, and the text its field holds.
fn paste_into_stand_in(
    f: &Fixture,
    copied: bench::x11::Copied,
    expected: usize,
) -> (Vec<String>, String) {
    f.ask("set-text");
    let rect = f.ask("edit-rect")["edit"].clone();
    let edge = |i: usize| rect[i].as_i64().expect("an edge");
    let (x, y) = ((edge(0) + edge(2)) / 2, (edge(1) + edge(3)) / 2);
    let xdotool = |args: &[&str]| {
        let out = f
            .bench
            .command("xdotool")
            .args(args)
            .output()
            .expect("xdotool runs");
        assert!(out.status.success(), "{out:?}");
    };
    xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"]);
    std::thread::sleep(std::time::Duration::from_secs(1));
    xdotool(&["key", "--clearmodifiers", "ctrl+v"]);
    let mut paths = Vec::new();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < until && paths.len() < expected {
        paths.extend(strings(&f.ask("dropped")["paths"]));
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    // A key that went on to the field would have pasted by now.
    std::thread::sleep(std::time::Duration::from_secs(1));
    paths.extend(strings(&f.ask("dropped")["paths"]));
    let text = f.ask("state")["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let asked = copied.asked().expect("the clipboard's owner");
    eprintln!(
        "pasted: dropped {paths:?}, the field holds {text:?}, the clipboard was asked for {asked:?}"
    );
    (paths, text)
}

#[test]
fn shared_folders_in_an_x11_bench() {
    let f = Fixture::new(Kind::X11);
    let home = user_dirs(&f);
    start(&f);

    // No drive exposes the Host's root, nor does either copy of Wine's `/` place; the personal
    // folders are the Host's, as `user-dirs.dirs` names them.
    assert_eq!(drives(&f), ["c:"], "the Prefix's drives");
    for key in ya_line::folders::UNIX_ROOT_KEYS {
        assert!(!has_key(&f, key), "{key}");
    }
    let profile = profile(&f);
    for (_, windows, name) in USER_DIRS {
        assert_eq!(
            fs::read_link(profile.join(windows)).expect("a link"),
            home.join(name),
            "{windows}"
        );
    }
    // The installer's desktop shortcut stayed off the Host's desktop, and nothing was set aside:
    // the folders Wine makes with a Prefix held only empty folders.
    let on_desktop: Vec<String> = fs::read_dir(home.join("Desktop"))
        .expect("the Host's desktop")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(on_desktop.is_empty(), "the Host's desktop: {on_desktop:?}");
    let kept: Vec<String> = fs::read_dir(&profile)
        .expect("the profile")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("(kept"))
        .collect();
    assert!(kept.is_empty(), "set aside: {kept:?}");
    let folders = seen(&f);
    assert_eq!(strings(&folders["drives"]), ["C:"], "{folders}");
    let downloads = folders["known"]["downloads"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert_eq!(
        downloads.to_lowercase(),
        format!(r"c:\users\{}\downloads", ya_line::environment::WINDOWS_USER),
        "{folders}"
    );
    let saved = f.ask("save-download received.txt");
    assert!(saved["path"].as_str().is_some(), "{saved}");
    let on_host = home.join(DOWNLOADS).join("received.txt");
    assert_eq!(
        fs::read_to_string(&on_host).expect("the file on the Host"),
        "saved by the Stand-in\n"
    );

    // The file dialog: Desktop, Documents and C: among its places (Wine lists Downloads, Pictures
    // and Videos inside the user's folder, not as places), no `/` and no Z:, and a Z: path refused.
    let outside = f.bench.dir().join("outside.txt");
    fs::write(&outside, "outside\n").expect("a file outside the shared folders");
    f.ask("file-dialog");
    let places = strings(&f.ask("file-dialog-places")["places"]);
    eprintln!("the file dialog's places: {places:?}");
    for wanted in ["Desktop", "Documents", "(C:)"] {
        assert!(
            places.iter().any(|p| p.contains(wanted)),
            "{wanted}: {places:?}"
        );
    }
    assert!(
        !places
            .iter()
            .any(|p| p.trim() == "/" || p.to_uppercase().contains("Z:")),
        "{places:?}"
    );
    let on_z = format!("Z:{}", outside.display().to_string().replace('/', r"\"));
    let refused = f.try_ask(&format!("file-dialog-choose {on_z}"));
    assert_eq!(refused["ok"], false, "{refused}");
    f.ask("file-dialog-cancel");
    assert_eq!(f.ask(&format!("open {on_z}"))["opens"], false);
    // Tidiness, not a security boundary: Wine's own names still reach any Host path.
    assert_eq!(
        f.ask(&format!("open {}", unix_name(&outside)))["opens"],
        true
    );
    // The dialog itself does not go there by those names either: typed, the path is refused.
    f.ask("file-dialog");
    let typed = f.try_ask(&format!("file-dialog-choose {}", unix_name(&outside)));
    assert_eq!(typed["ok"], false, "{typed}");
    f.ask("file-dialog-cancel");
    // The item dialog, as Qt opens LINE's, with no desktop portal on the bus: Wine's own, as the
    // recommended Runtime's common dialogs open when the desktop offers no file chooser (ticket
    // 72); cancelled, it says so.
    f.ask("item-dialog open");
    eventually("Wine's own item dialog", || {
        (f.ask("item-dialog-result")["wines_dialog"] == true).then_some(())
    });
    f.ask("item-dialog-cancel");
    let ended = eventually("the item dialog to end", || {
        let dialog = f.ask("item-dialog-result")["dialog"].clone();
        (dialog["open"] == false).then(|| dialog["result"].clone())
    });
    assert_eq!(ended["hr"], "0x800704c7", "{ended}");

    // Dragged from a shared folder: the path the Stand-in gets is on drive C: and opens. Wine turns
    // a dropped file's path into a Windows one through drives only, and the shared folders are
    // links inside drive C:, not drives: the recommended Runtime links the file's folder from
    // C:\windows\temp\dropped and names the file through the link (ticket 70).
    let shared_file = home.join(DOWNLOADS).join("dragged.txt");
    fs::write(&shared_file, "dragged\n").expect("a file to drag");
    let paths = drop_onto_stand_in(&f, &shared_file);
    eprintln!("dropped from a shared folder: {paths:?}");
    assert_dropped_through_drive_c(&paths, "dragged.txt");
    assert_eq!(
        f.ask(&format!("open {}", paths[0]))["opens"],
        true,
        "{paths:?}"
    );
    // Dragged from outside the shared folders: the same.
    let paths = drop_onto_stand_in(&f, &outside);
    eprintln!("dropped from outside the shared folders: {paths:?}");
    assert_dropped_through_drive_c(&paths, "outside.txt");
    assert_eq!(
        f.ask(&format!("open {}", paths[0]))["opens"],
        true,
        "{paths:?}"
    );

    // Copied in the file manager and pasted with Ctrl+V: the three files, of a shared folder and of
    // two folders outside them, arrive as one drop, each on drive C: and opening, and the key goes
    // no further: the text field holds no name (ticket 74).
    let elsewhere = f.bench.dir().join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("another folder");
    let third = elsewhere.join("third file.txt");
    fs::write(&third, "third\n").expect("a third file");
    let uris: Vec<String> = [&shared_file, &outside, &third]
        .iter()
        .map(|p| file_uri(p))
        .collect();
    let copied = bench::x11::copy_files(f.bench.display(), &uris).expect("the files copied");
    let (paths, text) = paste_into_stand_in(&f, copied, 3);
    assert_eq!(paths.len(), 3, "{paths:?}");
    for (path, name) in paths
        .iter()
        .zip(["dragged.txt", "outside.txt", "third file.txt"])
    {
        assert_dropped_through_drive_c(std::slice::from_ref(path), name);
        assert_eq!(f.ask(&format!("open {path}"))["opens"], true, "{paths:?}");
    }
    assert_eq!(text, "", "the key reached the text field");
    // Text copied as a text editor copies it pastes as text, and drops nothing.
    let copied = bench::x11::copy_text(f.bench.display(), "pasted as text").expect("text copied");
    let (paths, text) = paste_into_stand_in(&f, copied, 0);
    assert!(paths.is_empty(), "{paths:?}");
    assert_eq!(text, "pasted as text");
    f.succeed(&["stop"]);

    // Unshared: a folder of the Prefix's own; the Host's folder keeps its file.
    f.succeed(&["config", "set", "folders.downloads", "false"]);
    f.succeed(&["provision"]);
    let meta = fs::symlink_metadata(profile.join("Downloads")).expect("Downloads");
    assert!(meta.is_dir() && !meta.file_type().is_symlink());
    assert!(on_host.is_file(), "the Host's file is gone");
    f.succeed(&["config", "set", "folders.downloads", "true"]);

    // Another folder, shared by `ya-line folders share`. D: is a drive Wine made, as for a
    // removable medium: the folder takes E:, and D: is left alone throughout.
    let medium = f.bench.dir().join("medium");
    fs::create_dir_all(&medium).expect("a medium");
    std::os::unix::fs::symlink(&medium, f.prefix().join("dosdevices/d:")).expect("Wine's D:");
    let projects = f.bench.dir().join("projects");
    fs::create_dir_all(&projects).expect("a folder to share");
    fs::write(projects.join("plan.txt"), "plan\n").expect("a file in it");
    let path = projects.to_string_lossy().into_owned();
    let shared = f.succeed(&["folders", "share", &path]);
    assert_eq!(
        get(shared.of_kind("config")[0], "key"),
        "folders.drive.e",
        "{}",
        shared.stdout
    );
    // Shared again, it keeps its letter.
    let again = f.succeed(&["folders", "share", &path]);
    assert_eq!(get(again.of_kind("config")[0], "key"), "folders.drive.e");
    start(&f);
    assert_eq!(drives(&f), ["c:", "d:", "e:"]);
    assert_eq!(strings(&seen(&f)["drives"]), ["C:", "D:", "E:"]);
    assert_eq!(f.ask(r"open E:\plan.txt")["opens"], true);
    // The file dialog lists the shared drive among its places.
    f.ask("file-dialog");
    let places = strings(&f.ask("file-dialog-places")["places"]);
    eprintln!("the file dialog's places with E: shared: {places:?}");
    assert!(places.iter().any(|p| p.contains("(E:)")), "{places:?}");
    f.ask("file-dialog-cancel");
    f.succeed(&["stop"]);
    f.succeed(&["config", "unset", "folders.drive.e"]);
    f.succeed(&["provision"]);
    assert_eq!(drives(&f), ["c:", "d:"]);
    assert_eq!(
        fs::read_link(f.prefix().join("dosdevices/d:")).expect("Wine's D:"),
        medium
    );
    assert!(
        projects.join("plan.txt").is_file(),
        "the shared folder's file is gone"
    );

    // The Host's root is refused as a shared folder; a link to it is taken, shares nothing, and
    // stops no Provisioning; Doctor names the drive, not the path.
    let refused = f.ya_line(&["config", "set", "folders.drive.f", "/"]);
    assert_eq!(
        refused.error_codes(),
        ["config/invalid-value"],
        "{}",
        refused.stdout
    );
    let to_root = f.bench.dir().join("to-root");
    std::os::unix::fs::symlink("/", &to_root).expect("a link to the root");
    f.succeed(&[
        "config",
        "set",
        "folders.drive.f",
        &to_root.to_string_lossy(),
    ]);
    f.succeed(&["provision"]);
    assert_eq!(drives(&f), ["c:", "d:"]);
    let findings = doctor(&f);
    assert!(
        findings.iter().any(|(result, text)| result == "failed"
            && text.starts_with("Drive F:")
            && text.contains("root")),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|(_, text)| text.contains(&*to_root.to_string_lossy())),
        "{findings:?}"
    );
    f.succeed(&["config", "unset", "folders.drive.f"]);

    // A shared folder gone from the Host: Doctor warns, and a Session starts all the same.
    fs::remove_dir_all(home.join("Videos")).expect("removed");
    let findings = doctor(&f);
    assert!(
        findings
            .iter()
            .any(|(result, text)| result == "failed" && text.contains("Videos")),
        "{findings:?}"
    );
    start(&f);
    let meta = fs::symlink_metadata(profile.join("Videos")).expect("Videos");
    assert!(meta.is_dir() && !meta.file_type().is_symlink());
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}
