//! `ya-line paths`: where ya-line keeps its files, under the XDG directories or one root, and the
//! disk space each place takes, checked against `du`.

use crate::common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::{Run, TestDirs};
use ya_line::records::Record;

const NAMES: [&str; 4] = ["config", "data", "cache", "logs"];

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

/// The disk space `du` says the files under `path` take, in bytes, on its file system.
fn du(path: &Path) -> u64 {
    let out = Command::new("du")
        .args(["-s", "-x", "--block-size=1"])
        .arg(path)
        .output()
        .expect("du runs");
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .expect("a size")
}

fn places(run: &Run) -> Vec<&Record> {
    run.of_kind("place")
}

#[test]
fn every_place_is_reported_first_then_measured_as_du_counts_it() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    // Something in three of the places; the cache has nothing yet.
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(root.join("config/config.toml"), "schema = 1\n").unwrap();
    let env = root.join("data/environments/default");
    fs::create_dir_all(&env).unwrap();
    fs::write(env.join("big"), vec![7u8; 3_000_000]).unwrap();
    fs::hard_link(env.join("big"), env.join("big-again")).unwrap();
    std::os::unix::fs::symlink("/usr", env.join("elsewhere")).unwrap();
    fs::create_dir_all(root.join("state/logs/default")).unwrap();
    fs::write(
        root.join("state/logs/default/session.log"),
        "x".repeat(10_000),
    )
    .unwrap();

    let run = dirs.run(&["paths"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let records = places(&run);
    assert_eq!(records.len(), 8, "{}", run.stdout);
    // First every place with its path, still being measured; then each with its size.
    for (i, name) in NAMES.iter().enumerate() {
        assert_eq!(get(records[i], "name"), *name);
        assert_eq!(get(records[i], "state"), "measuring");
        assert_eq!(get(records[i + 4], "name"), *name);
        assert_eq!(get(records[i], "path"), get(records[i + 4], "path"));
    }
    let path = |name: &str| {
        let record = records[4..]
            .iter()
            .find(|r| get(r, "name") == name)
            .unwrap();
        (record, std::path::PathBuf::from(get(record, "path")))
    };
    let expected = [
        ("config", root.join("config")),
        ("data", root.join("data")),
        ("cache", root.join("cache")),
        ("logs", root.join("state/logs")),
    ];
    for (name, place) in expected {
        let (record, reported) = path(name);
        assert_eq!(reported, place, "{name}");
        if name == "cache" {
            assert_eq!(get(record, "state"), "absent", "{record:?}");
            assert_eq!(get(record, "size"), "0");
        } else {
            assert_eq!(get(record, "state"), "measured", "{record:?}");
            let size: u64 = get(record, "size").parse().expect("a size in bytes");
            assert_eq!(size, du(&place), "{name}");
        }
    }
    // The big file is counted once and the link to /usr is not followed.
    let (data, _) = path("data");
    let size: u64 = get(data, "size").parse().unwrap();
    assert!((3_000_000..4_000_000).contains(&size), "{size}");
}

#[test]
fn without_a_root_the_places_are_the_xdg_directories() {
    let dirs = TestDirs::new();
    let run = Run::from(
        dirs.ya_line()
            .env_remove("YA_LINE_ROOT")
            .arg("paths")
            .output()
            .unwrap(),
    );
    assert_eq!(run.status, 0, "{}", run.stdout);
    let measured: Vec<(String, String)> = places(&run)[4..]
        .iter()
        .map(|r| (get(r, "name").to_owned(), get(r, "path").to_owned()))
        .collect();
    let expected: Vec<(String, String)> = [
        ("config", dirs.path("xdg-config").join("ya-line")),
        ("data", dirs.path("xdg-data").join("ya-line")),
        ("cache", dirs.path("xdg-cache").join("ya-line")),
        ("logs", dirs.path("xdg-state").join("ya-line/logs")),
    ]
    .into_iter()
    .map(|(name, path)| (name.to_owned(), path.display().to_string()))
    .collect();
    assert_eq!(measured, expected);
}

#[test]
fn a_place_moved_elsewhere_and_linked_back_is_measured_where_it_is() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    let moved = dirs.path("bigger-disk/ya-line-data");
    fs::create_dir_all(moved.join("environments/default")).unwrap();
    fs::write(moved.join("environments/default/big"), vec![7u8; 2_000_000]).unwrap();
    fs::create_dir_all(&root).unwrap();
    std::os::unix::fs::symlink(&moved, root.join("data")).unwrap();

    let run = dirs.run(&["paths"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let data = places(&run)[4..]
        .iter()
        .find(|r| get(r, "name") == "data")
        .copied()
        .unwrap();
    assert_eq!(get(data, "state"), "measured", "{data:?}");
    let size: u64 = get(data, "size").parse().unwrap();
    assert_eq!(size, du(&moved));
}

#[test]
fn a_place_that_cannot_be_read_is_unknown_with_the_kind_of_error_only() {
    use std::os::unix::fs::PermissionsExt;
    let dirs = TestDirs::new();
    let root = dirs.root();
    // A folder inside the Prefix whose name is something a user received.
    let secret = root.join("data/environments/default/prefix/drive_c/a received file's folder");
    fs::create_dir_all(&secret).unwrap();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    let privileged = fs::read_dir(&secret).is_ok();
    let run = dirs.run(&["paths"]);
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o700)).unwrap();
    if privileged {
        // A privileged user reads any folder, so nothing here cannot be read.
        return;
    }
    // An unknown size is no failure of the command.
    assert_eq!(run.status, 0, "{}", run.stdout);
    let data = places(&run)[4..]
        .iter()
        .find(|r| get(r, "name") == "data")
        .copied()
        .unwrap();
    assert_eq!(get(data, "state"), "unknown", "{data:?}");
    assert_eq!(get(data, "reason"), "permission denied", "{data:?}");
    assert!(!run.stdout.contains("received"), "{}", run.stdout);
    // The other places are measured all the same.
    let cache = places(&run)[4..]
        .iter()
        .find(|r| get(r, "name") == "cache")
        .copied()
        .unwrap();
    assert_eq!(get(cache, "state"), "absent", "{cache:?}");
}
