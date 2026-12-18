//! Zone marks (ticket 46), with the Stand-in on the Managed runtime in an X11 Bench whose user has
//! the five user directories in `user-dirs.dirs`, so that the personal folders of the Prefix are the
//! Host's, as real installs share them (`docs/folders.md`):
//!
//! - A file the Stand-in saves and marks as come from the Internet, as LINE does, through
//!   CreateFileW, leaves its `:Zone.Identifier` file beside it, a file of its own (one saved into
//!   the Prefix outside the folders ya-line looks after stays to show it); in the Host's Downloads
//!   the Supervisor deletes it within two seconds and keeps the file. So with "Save as" into a
//!   folder two levels inside Documents, and into a folder made while the Session runs.
//! - A mark from before the Session is deleted as it starts; one the watch did not see completed,
//!   as it ends. A mark with no file beside it, and one in a hidden folder, are kept.
//! - The session log tells of these by counts and kinds: no file's name is in it.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bench::Kind;
use common::fixture::Fixture;
use common::stand_in::eventually;

/// The zone information Windows gives a file from the Internet.
const ZONE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";

/// The five user directories of the Bench's user, by the keys `user-dirs.dirs` names them by.
const USER_DIRS: [(&str, &str); 5] = [
    ("XDG_DESKTOP_DIR", "Desktop"),
    ("XDG_DOCUMENTS_DIR", "Documents"),
    ("XDG_DOWNLOAD_DIR", "Downloads"),
    ("XDG_PICTURES_DIR", "Pictures"),
    ("XDG_VIDEOS_DIR", "Videos"),
];

/// Writes the Bench user's `user-dirs.dirs` and makes the directories it names.
fn user_dirs(f: &Fixture) -> PathBuf {
    let home = f.bench.home().to_path_buf();
    fs::create_dir_all(home.join(".config")).expect("the user's configuration folder");
    let text: String = USER_DIRS
        .iter()
        .map(|(key, name)| format!("{key}=\"$HOME/{name}\"\n"))
        .collect();
    fs::write(home.join(".config/user-dirs.dirs"), text).expect("user-dirs.dirs");
    for (_, name) in USER_DIRS {
        fs::create_dir_all(home.join(name)).expect("a user directory");
    }
    home
}

fn mark(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{}", ya_line::zone::SUFFIX))
}

/// Whether anything is at `path`.
fn there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// A path under the Windows user's profile, as the Stand-in names it.
fn windows(path: &str) -> String {
    format!(r"C:\users\{}\{path}", ya_line::environment::WINDOWS_USER)
}

/// Has the Stand-in save the file at the Windows path `path` and mark it, as LINE does; gives how
/// long after its answer the mark `host_mark` took to go.
fn save_marked(f: &Fixture, path: &str, host_mark: &Path) -> Duration {
    f.ask(&format!("save-marked {path}"));
    let answered = Instant::now();
    eventually(&format!("{} to go", host_mark.display()), || {
        (!there(host_mark)).then_some(())
    });
    answered.elapsed()
}

/// The session log's `zone-marks` records.
fn zone_records(f: &Fixture) -> Vec<ya_line::records::Record> {
    f.log()
        .lines()
        .filter_map(ya_line::records::Record::parse)
        .filter(|r| r.get("event") == Some("zone-marks"))
        .collect()
}

/// How many Zone marks the session log tells were deleted, found as `found`.
fn deleted(records: &[ya_line::records::Record], found: &str) -> usize {
    records
        .iter()
        .filter(|r| r.get("found") == Some(found))
        .filter_map(|r| r.get("deleted")?.parse::<usize>().ok())
        .sum()
}

#[test]
fn zone_marks_in_an_x11_bench() {
    let f = Fixture::prepared(Kind::X11);
    let home = user_dirs(&f);
    let downloads = home.join("Downloads");
    let documents = home.join("Documents");
    // From before the Session: a saved file with its mark, a mark with no file, and a file with its
    // mark in a hidden folder.
    fs::write(downloads.join("qzx-earlier.txt"), "saved").unwrap();
    fs::write(mark(&downloads, "qzx-earlier.txt"), ZONE).unwrap();
    fs::write(mark(&downloads, "qzx-lonely.txt"), ZONE).unwrap();
    let hidden = documents.join(".qzx-hidden");
    fs::create_dir(&hidden).unwrap();
    fs::write(hidden.join("qzx-kept.txt"), "saved").unwrap();
    fs::write(mark(&hidden, "qzx-kept.txt"), ZONE).unwrap();
    let work = documents.join("qzxWork/2026");
    fs::create_dir_all(&work).unwrap();

    f.succeed(&["start"]);
    f.main_until("shown");
    let profile = f
        .prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER);
    assert_eq!(
        fs::read_link(profile.join("Downloads")).expect("Downloads is a link"),
        downloads,
        "the shared layout"
    );
    eventually("the mark from before to go as the Session starts", || {
        (!there(&mark(&downloads, "qzx-earlier.txt"))).then_some(())
    });
    // The session log tells of that look while the Session runs.
    eventually("the session log to tell of the look as it started", || {
        let records = zone_records(&f);
        (records.iter().any(|r| r.get("watching").is_some()) && deleted(&records, "start") == 1)
            .then_some(())
    });

    // Saved into the Prefix outside the folders ya-line looks after, the mark stays: Wine makes the
    // stream a file of its own, and ya-line leaves it there.
    f.ask(r"save-marked C:\users\Public\qzx-outside.txt");
    let outside = f.prefix().join("drive_c/users/Public");
    assert_eq!(
        fs::read(mark(&outside, "qzx-outside.txt")).expect("the mark Wine made"),
        ZONE
    );

    // Saved into Downloads, as LINE saves a file it received.
    let took = save_marked(
        &f,
        &windows(r"Downloads\qzx-received.pdf"),
        &mark(&downloads, "qzx-received.pdf"),
    );
    println!("the mark in Downloads went {took:?} after the save");
    assert!(took < Duration::from_secs(2), "{took:?}");
    assert_eq!(
        fs::read_to_string(downloads.join("qzx-received.pdf")).unwrap(),
        "saved by the Stand-in\n"
    );
    // "Save as" two levels inside Documents, and into a folder made while the Session runs.
    save_marked(
        &f,
        &windows(r"Documents\qzxWork\2026\qzx-report.txt"),
        &mark(&work, "qzx-report.txt"),
    );
    assert!(there(&work.join("qzx-report.txt")));
    let trip = home.join("Pictures/qzxTrip");
    fs::create_dir(&trip).unwrap();
    save_marked(
        &f,
        &windows(r"Pictures\qzxTrip\qzx-photo.jpg"),
        &mark(&trip, "qzx-photo.jpg"),
    );
    assert!(there(&trip.join("qzx-photo.jpg")));

    // A mark made complete without a write the kernel tells of, by a file linked beside it, waits
    // for the look as the Session ends. The witnesses show the watch has taken what came before.
    fs::write(mark(&downloads, "qzx-linked.txt"), ZONE).unwrap();
    save_marked(
        &f,
        &windows(r"Downloads\qzx-witness.txt"),
        &mark(&downloads, "qzx-witness.txt"),
    );
    fs::hard_link(
        downloads.join("qzx-received.pdf"),
        downloads.join("qzx-linked.txt"),
    )
    .unwrap();
    save_marked(
        &f,
        &windows(r"Downloads\qzx-witness2.txt"),
        &mark(&downloads, "qzx-witness2.txt"),
    );
    assert!(there(&mark(&downloads, "qzx-linked.txt")));
    f.succeed(&["stop"]);
    assert!(!there(&mark(&downloads, "qzx-linked.txt")));

    // Kept: a mark with no file, one in a hidden folder, one outside the folders.
    assert!(there(&mark(&downloads, "qzx-lonely.txt")));
    assert!(there(&mark(&hidden, "qzx-kept.txt")));
    assert!(there(&mark(&outside, "qzx-outside.txt")));

    // The session log: counts and kinds, no file's name.
    let records = zone_records(&f);
    let watching: Vec<&str> = records.iter().filter_map(|r| r.get("watching")).collect();
    // Downloads, Desktop, Documents, qzxWork, 2026, Pictures and Videos; not the hidden folder.
    assert_eq!(watching, ["7"], "{records:?}");
    assert_eq!(deleted(&records, "start"), 1, "{records:?}");
    assert_eq!(deleted(&records, "end"), 1, "{records:?}");
    // The saves into Downloads, qzxWork and qzxTrip and the two witnesses: as written, or the one
    // into qzxTrip in the look again after the folder came.
    assert_eq!(
        deleted(&records, "watch") + deleted(&records, "sweep"),
        5,
        "{records:?}"
    );
    // Every file and folder the test made is named with `qzx`.
    let log = f.log();
    assert!(!log.contains("qzx"), "a name in the session log:\n{log}");
}
