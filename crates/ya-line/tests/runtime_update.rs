//! A Runtime update and a Rollback with the Stand-in running, in an X11 Bench: the
//! pinned Runtime under two identifiers, as a Compatibility list kept as fetched names them, so
//! that the update is real and needs only the archive the Bench serves.
//!
//! - The Stand-in starts on the Runtime the list recommends, which becomes the Current runtime.
//! - A later list recommends the other identifier: `ya-line status` offers it with its size, and
//!   nothing is downloaded until `ya-line runtime update`, which installs it while the Session runs
//!   on the first; the Session goes on, on the first.
//! - The update unpacked the Runtime's files with the times its archive gives them: its
//!   `wine.inf` has the time of the Prefix's Wine, as each revision of a Runtime unpacked from one
//!   archive has, and the next start leaves the Prefix as it is and runs the Stand-in on the new
//!   Runtime, with no drive to the Host's root and the personal folders still the Host's.
//! - With the new Runtime's `wine.inf` of another time, as another Wine build's is, the next start
//!   brings the Prefix up to it (Wine's `.update-timestamp` then holds that time) and starts
//!   nothing that the Prefix registers to start with Windows, checks again the steps that were
//!   satisfied before, and the Stand-in runs on it (its wine server is the new Runtime's), with no
//!   drive to the Host's root, neither copy of Wine's `/` place, and the personal folders still the
//!   Host's.
//! - `ya-line runtime rollback` and the next start: the Stand-in runs on the first again, the
//!   Prefix brought back to its Wine.
//! - The first Runtime is the patched one the built-in list recommends, the other the plain archive
//!   under another identifier: the Prefix the first made registers the Windows Runtime
//!   classes of video messages, Wine having written the keys, without ya-line's mark; the start on
//!   the plain one leaves no key of theirs, and the Rollback brings them back.
//!
//! Its Runtimes are its own, links into the store every run shares, as every Session test's are:
//! an update removes the Runtimes ya-line no longer keeps, which unlinks them only. The Stand-in
//! comes installed, from the prepared Environment (`docs/checks.md`). Needs the built Stand-in and
//! the pinned Runtime's archive.

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};

use bench::{Fake, Kind};
use common::fixture::{Fixture, get};
use ya_line::compatibility::{List, Time};

/// The second identifier the pinned Runtime goes by here.
const OTHER: &str = "kron4ek-11.21-wow64-again";

/// Keeps a list as one fetched from the project, published `later_by` seconds after the built-in
/// one, that names the pinned Runtime under its own identifier and under [`OTHER`], and recommends
/// `recommended`.
fn keep_list(f: &Fixture, recommended: &str, later_by: u64) {
    let built_in = List::built_in();
    let pin = built_in
        .runtimes
        .iter()
        .find(|r| r.id == built_in.recommended)
        .expect("the built-in list names its recommended Runtime");
    let entry = |id: &str| {
        serde_json::json!({
            "id": id, "wine": pin.wine, "url": pin.url, "sha256": pin.sha256,
            "size": pin.size, "unpacked": pin.unpacked, "root": pin.root,
        })
    };
    let list = serde_json::json!({
        "schema": 1,
        "published": Time(built_in.published.0 + later_by).to_string(),
        "recommended": recommended,
        "runtimes": [entry(&pin.id), entry(OTHER)],
        "applications": {},
    });
    let path = ya_line::compatibility::kept_path(&ya_line::paths::Paths::under(&f.root));
    fs::create_dir_all(path.parent().expect("a folder")).expect("the cache");
    fs::write(path, list.to_string()).expect("the list");
}

/// The Runtime's directory.
fn runtime_dir(f: &Fixture, id: &str) -> PathBuf {
    f.root.join("data/runtimes").join(id)
}

/// The time Wine compares with a Prefix's `.update-timestamp`: its `wine.inf`'s.
fn inf_time(dir: &Path) -> i64 {
    use std::os::unix::fs::MetadataExt as _;
    fs::metadata(dir.join("share/wine/wine.inf"))
        .expect("the Runtime's wine.inf")
        .mtime()
}

/// The time the pinned Runtime's archive gives its `wine.inf`, as it was packed.
fn packed_inf_time() -> i64 {
    let list = List::built_in();
    let pin = list
        .runtimes
        .iter()
        .find(|r| r.id == list.recommended)
        .expect("the built-in list names its recommended Runtime");
    let archive = common::stand_in::assets().join(pin.url.rsplit('/').next().expect("a file name"));
    let file = fs::File::open(&archive).expect("the pinned Runtime's archive");
    let mut tar = tar::Archive::new(liblzma::read::XzDecoder::new(std::io::BufReader::new(file)));
    let inf = Path::new(&pin.root).join("share/wine/wine.inf");
    for entry in tar.entries().expect("the archive's entries") {
        let entry = entry.expect("an entry of the archive");
        if entry.path().expect("an entry's name").ends_with(&inf) {
            return i64::try_from(entry.header().mtime().expect("an entry's time"))
                .expect("a time");
        }
    }
    panic!("{} has no {}", archive.display(), inf.display());
}

/// Gives the Runtime's `wine.inf` the time `secs`.
fn set_inf_time(f: &Fixture, id: &str, secs: i64) {
    let time = std::time::UNIX_EPOCH
        + std::time::Duration::from_secs(u64::try_from(secs).expect("a time after 1970"));
    fs::File::options()
        .write(true)
        .open(runtime_dir(f, id).join("share/wine/wine.inf"))
        .expect("wine.inf")
        .set_modified(time)
        .expect("another time");
}

/// The time the Prefix was last brought up to a Wine by.
fn prefix_time(f: &Fixture) -> i64 {
    let text = fs::read_to_string(f.prefix().join(".update-timestamp")).expect("the timestamp");
    text.trim().parse().expect("a number")
}

/// The Provisioning steps a start reported, in order, as `id state`.
fn steps(run: &common::Run) -> Vec<String> {
    for record in run.of_kind("step") {
        if !get(record, "reason").is_empty() {
            eprintln!(
                "  {} {}: {}",
                get(record, "id"),
                get(record, "state"),
                get(record, "reason")
            );
        }
    }
    run.of_kind("step")
        .into_iter()
        .map(|r| format!("{} {}", get(r, "id"), get(r, "state")))
        .collect()
}

/// Whether the Prefix's machine-wide hive holds the key.
fn has_key(f: &Fixture, key: &str) -> bool {
    ya_line::registry::Hive::read(&f.prefix().join("system.reg"))
        .expect("system.reg")
        .has_key(key)
}

/// The keys of the Windows Runtime classes of video messages the Prefix's machine-wide hive holds,
/// in either view, each with whether it carries ya-line's mark (`docs/provisioning.md`).
fn video_class_keys(f: &Fixture) -> Vec<(String, bool)> {
    let hive = ya_line::registry::Hive::read(&f.prefix().join("system.reg")).expect("system.reg");
    ya_line::provision::CLASS_VIEWS
        .iter()
        .flat_map(|view| {
            ya_line::provision::VIDEO_CLASSES
                .iter()
                .map(move |(class, _)| format!(r"{view}\{class}"))
        })
        .filter(|key| hive.has_key(key))
        .map(|key| {
            let marked = hive.value(&key, "ya-line").is_some();
            (key, marked)
        })
        .collect()
}

/// Every class in both views, once the Session stopped and Wine wrote its registry.
const ALL_VIDEO_CLASS_KEYS: usize = 2 * ya_line::provision::VIDEO_CLASSES.len();

/// The Prefix was brought up to another Wine, and the Shared folders step, satisfied before that,
/// was checked again and applied after it, for what Wine's update brought back: its shell lists
/// the Host's root among its places again (the step's reason says so). Any other step the update
/// made needed again was applied after it too.
fn assert_brought_up(run: &common::Run) {
    let reported = steps(run);
    let at = |step: &str| reported.iter().position(|s| s == step);
    let prefix = at("prefix applied").unwrap_or_else(|| panic!("{reported:?}"));
    assert!(
        at("folders satisfied").is_some_and(|i| i < prefix),
        "{reported:?}"
    );
    for (i, record) in reported.iter().enumerate().filter(|(i, _)| *i > prefix) {
        if let Some(step) = record.strip_suffix(" needed") {
            let applied = at(&format!("{step} applied"));
            assert!(applied.is_some_and(|a| a > i), "{step}: {reported:?}");
        }
    }
    let again: Vec<&str> = run
        .of_kind("step")
        .into_iter()
        .filter(|r| get(r, "id") == "folders" && get(r, "state") == "needed")
        .map(|r| get(r, "reason"))
        .collect();
    assert_eq!(
        again,
        ["Wine's shell lists the Host's root among its places"],
        "{reported:?}"
    );
}

/// The five user directories of the Bench's user, as `user-dirs.dirs` names them.
const USER_DIRS: [(&str, &str); 5] = [
    ("XDG_DESKTOP_DIR", "Desktop"),
    ("XDG_DOCUMENTS_DIR", "Documents"),
    ("XDG_DOWNLOAD_DIR", "Downloads"),
    ("XDG_PICTURES_DIR", "Pictures"),
    ("XDG_VIDEOS_DIR", "Videos"),
];

/// Writes the Bench user's `user-dirs.dirs` and makes the directories it names.
fn user_dirs(f: &Fixture) -> PathBuf {
    let home = f.bench.home();
    fs::create_dir_all(home.join(".config")).expect("the configuration folder");
    let text: String = USER_DIRS
        .iter()
        .map(|(key, name)| format!("{key}=\"$HOME/{name}\"\n"))
        .collect();
    fs::write(home.join(".config/user-dirs.dirs"), text).expect("user-dirs.dirs");
    for (_, name) in USER_DIRS {
        fs::create_dir_all(home.join(name)).expect("a user directory");
    }
    home.to_path_buf()
}

/// The personal folders of the Prefix's Windows user still lead to the Host's directories.
fn assert_shared(f: &Fixture, home: &Path, when: &str) {
    let profile = f
        .prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER);
    for (_, name) in USER_DIRS {
        let link = fs::read_link(profile.join(name));
        assert_eq!(
            link.ok().as_deref(),
            Some(home.join(name).as_path()),
            "{when}: {name}"
        );
    }
}

/// The Runtime directory the Session's wine server runs from.
fn wineserver_of(f: &Fixture) -> PathBuf {
    let server = ya_line::procs::members(&f.prefix())
        .into_iter()
        .filter_map(|p| fs::read_link(format!("/proc/{}/exe", p.pid)).ok())
        .find(|exe| exe.file_name().is_some_and(|n| n == "wineserver"))
        .expect("the Session's wine server");
    fs::canonicalize(server)
        .expect("the wine server's file")
        .ancestors()
        .find(|dir| dir.join(ya_line::runtime::STAMP).is_file())
        .expect("a Runtime's directory")
        .to_owned()
}

/// How many times the Bench's server was asked for the pinned Runtime's archive.
fn archive_asked(f: &Fixture) -> usize {
    let list = List::built_in();
    let url = &list
        .runtimes
        .iter()
        .find(|r| r.id == list.recommended)
        .expect("the pinned Runtime")
        .url;
    let path = url.trim_start_matches("https:/");
    f.bench
        .recorded(Fake::Http)
        .iter()
        .filter(|r| r["path"].as_str() == Some(path))
        .count()
}

/// Starts a Session, waits for the Stand-in's main window, and gives the start's records.
fn start(f: &Fixture) -> common::Run {
    let run = f.succeed(&["start"]);
    f.main_until("shown");
    run
}

/// The Prefix keeps no drive to the Host's root, and Wine's shell lists no `/`.
fn assert_tidy(f: &Fixture, when: &str) {
    let root = fs::read_link(f.prefix().join("dosdevices/z:"));
    assert!(root.is_err(), "{when}: Z: leads to {root:?}");
    for key in ya_line::folders::UNIX_ROOT_KEYS {
        assert!(!has_key(f, key), "{when}: {key}");
    }
}

#[test]
fn an_update_and_a_rollback_with_the_stand_in_running() {
    let f = Fixture::prepared_for_updates(Kind::X11);
    let home = user_dirs(&f);
    let pinned = List::built_in().recommended;

    keep_list(&f, &pinned, 60);
    start(&f);
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), pinned);
    assert_eq!(get(&status, "runtime.update"), "");
    let doctor = f.ya_line(&["doctor"]);
    let known = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/runtime-known")
        .expect("Doctor's environment/runtime-known");
    assert_eq!(get(known, "result"), "passed", "{}", doctor.stdout);

    // A later list recommends the other identifier: offered with its size, nothing downloaded. The
    // server may have served the archive already, to install the pinned Runtime in the store every
    // run shares: what counts is what it serves from now on.
    let served = archive_asked(&f);
    // While a Session runs, `ya-line status` gives the Supervisor's record, which it builds again
    // every quarter of a second: what changed shows within that.
    keep_list(&f, OTHER, 120);
    let status = f.status_until("runtime.update", OTHER);
    assert_eq!(get(&status, "runtime.id"), pinned);
    assert_eq!(get(&status, "runtime.update"), OTHER);
    let size = List::built_in()
        .runtimes
        .iter()
        .find(|r| r.id == pinned)
        .expect("the pinned Runtime")
        .size;
    assert_eq!(get(&status, "runtime.update.size"), size.to_string());
    assert!(
        !runtime_dir(&f, OTHER).exists(),
        "installed before it was asked for"
    );
    assert_eq!(
        archive_asked(&f),
        served,
        "downloaded before it was asked for"
    );

    // The update while the Session runs: installed beside the first, which goes on running.
    let update = f.succeed(&["runtime", "update"]);
    assert_eq!(get(update.first("runtime"), "id"), OTHER);
    assert_eq!(archive_asked(&f), served + 1);
    assert!(runtime_dir(&f, OTHER).join("bin/wine").is_file());
    let status = f.status_until("runtime.id", OTHER);
    assert_eq!(get(&status, "state"), "running");
    assert_eq!(get(&status, "runtime.previous"), pinned);
    assert!(runtime_dir(&f, &pinned).join("bin/wine").is_file());
    f.succeed(&["stop"]);
    // The Session ran on the patched Runtime, which made the Prefix: Wine registered its classes,
    // and no key carries ya-line's mark.
    let keys = video_class_keys(&f);
    assert_eq!(keys.len(), ALL_VIDEO_CLASS_KEYS, "{keys:?}");
    assert!(keys.iter().all(|(_, marked)| !marked), "{keys:?}");

    // The update unpacked wine.inf with the time the archive gives it, which every revision of a
    // Runtime unpacked from that archive has: the Prefix, brought up to the first, is the new one's
    // too, and the next start leaves it as it is. The store's Runtime the Prefix was made with may
    // be an older ya-line's, which gave its files the time it unpacked them: the new one gets the
    // store's time here, as it would have had it had both been unpacked as they are now.
    let before = inf_time(&runtime_dir(&f, &pinned));
    assert_eq!(prefix_time(&f), before);
    assert_eq!(inf_time(&runtime_dir(&f, OTHER)), packed_inf_time());
    set_inf_time(&f, OTHER, before);
    let run = start(&f);
    let reported = steps(&run);
    eprintln!("the steps of the start on {OTHER}, of the same archive: {reported:?}");
    assert!(
        reported.iter().any(|s| s == "prefix satisfied"),
        "{reported:?}"
    );
    assert!(
        !reported.iter().any(|s| s == "prefix applied"),
        "{reported:?}"
    );
    assert_eq!(prefix_time(&f), before);
    assert_eq!(get(&f.status(), "runtime.id"), OTHER);
    assert_eq!(
        wineserver_of(&f),
        fs::canonicalize(runtime_dir(&f, OTHER)).expect("the new Runtime")
    );
    assert_tidy(&f, "on the new Runtime, of the same archive");
    assert_shared(&f, &home, "on the new Runtime, of the same archive");
    f.succeed(&["stop"]);

    // Another Wine build's wine.inf: the next start brings the Prefix up to it, then checks again
    // the steps that were satisfied before it.
    set_inf_time(&f, OTHER, before + 86_400);
    let with_windows = f.start_with_windows();
    let run = start(&f);
    eprintln!("the steps of the start on {OTHER}: {:?}", steps(&run));
    assert_brought_up(&run);
    assert!(!with_windows.exists(), "the update started a program");
    assert_eq!(prefix_time(&f), inf_time(&runtime_dir(&f, OTHER)));
    assert_eq!(get(&f.status(), "runtime.id"), OTHER);
    assert_eq!(
        wineserver_of(&f),
        fs::canonicalize(runtime_dir(&f, OTHER)).expect("the new Runtime")
    );
    assert_tidy(&f, "on the new Runtime");
    assert_shared(&f, &home, "on the new Runtime");
    f.succeed(&["stop"]);
    // The plain Runtime: no key of the classes it does not have is left, though Wine wrote them.
    assert_eq!(video_class_keys(&f), Vec::new());

    // The Rollback: the first Runtime again from the next start, and the Prefix back to its Wine.
    let back = f.succeed(&["runtime", "rollback"]);
    assert_eq!(get(back.first("runtime"), "id"), pinned);
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), pinned);
    assert_eq!(get(&status, "runtime.previous"), OTHER);
    assert_eq!(get(&status, "runtime.update"), OTHER);
    let run = start(&f);
    eprintln!(
        "the steps of the start after the Rollback: {:?}",
        steps(&run)
    );
    assert_brought_up(&run);
    assert_eq!(prefix_time(&f), before);
    assert_eq!(get(&f.status(), "runtime.id"), pinned);
    assert_eq!(
        wineserver_of(&f),
        fs::canonicalize(runtime_dir(&f, &pinned)).expect("the first Runtime")
    );
    assert_tidy(&f, "after the Rollback");
    assert_shared(&f, &home, "after the Rollback");
    f.succeed(&["stop"]);
    let keys = video_class_keys(&f);
    assert_eq!(keys.len(), ALL_VIDEO_CLASS_KEYS, "{keys:?}");
    f.bench.stop().expect("the Bench stops");
}
