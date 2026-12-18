//! Where ya-line keeps its files, and the disk space each place takes (`ya-line paths`).
//!
//! Every place is reported at once with its path and `state=measuring`, then again with its size
//! once measured, so a reader can show where things are while the sizes are worked out. A size is
//! the space the files take on disk, as `du -s -x -D` counts it: blocks in use, each file once
//! however many links it has, the place itself followed when it is a symbolic link but no link
//! below it, and other file systems not entered.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::out::Out;
use crate::paths::Paths;
use crate::records::Record;

/// The record kind of a place.
pub const RECORD: &str = "place";

/// A place's states in `place` records.
pub mod state {
    /// Its size is being measured.
    pub const MEASURING: &str = "measuring";
    /// Its size is known: `size`, in bytes.
    pub const MEASURED: &str = "measured";
    /// Nothing is there yet.
    pub const ABSENT: &str = "absent";
    /// Its size could not be measured: `reason` says why.
    pub const UNKNOWN: &str = "unknown";
    /// Every state, in the order a place goes through them.
    pub const ALL: [&str; 4] = [MEASURING, MEASURED, ABSENT, UNKNOWN];
}

/// The places' names, in the order they are reported: the configuration, the data (Runtimes and
/// Environments), the cache (downloads) and the logs.
pub const NAMES: [&str; 4] = ["config", "data", "cache", "logs"];

/// The places with their paths, in the order of [`NAMES`].
pub fn places(paths: &Paths) -> [(&'static str, PathBuf); 4] {
    let [config, data, cache, logs] = NAMES;
    [
        (config, paths.config.clone()),
        (data, paths.data.clone()),
        (cache, paths.cache.clone()),
        (logs, paths.logs()),
    ]
}

fn record(name: &str, path: &Path, state: &str) -> Record {
    Record::new(RECORD)
        .field("name", name)
        .field("path", path.display().to_string())
        .field("state", state)
}

/// `ya-line paths`: every place with its path, then each with its size.
pub fn report(paths: &Paths, out: &mut Out) {
    let places = places(paths);
    for (name, path) in &places {
        out.record(&record(name, path, state::MEASURING));
    }
    for (name, path) in &places {
        let done = match measure(path) {
            Ok(None) => record(name, path, state::ABSENT).field("size", "0"),
            Ok(Some(size)) => record(name, path, state::MEASURED).field("size", size.to_string()),
            Err(e) => record(name, path, state::UNKNOWN).field("reason", e.kind().to_string()),
        };
        out.record(&done);
    }
}

/// The disk space the files under `path` take, `None` when there is nothing there.
///
/// `path` itself is followed when it is a symbolic link, as `du -D` does, so that a place moved to
/// another disk and linked back is measured where it is; nothing below it is followed. A file that
/// goes away while the place is measured, as files of a running application do, counts as nothing.
/// An error carries its kind only: the name of a file inside the Prefix can be Content (ADR 0006).
pub fn measure(path: &Path) -> io::Result<Option<u64>> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.kind().into()),
    };
    let gone = |e: &io::Error| e.kind() == io::ErrorKind::NotFound;
    let mut seen = HashSet::new();
    let mut total = 0;
    let mut pending = vec![(path.to_owned(), meta)];
    let device = pending[0].1.dev();
    while let Some((path, meta)) = pending.pop() {
        if meta.dev() != device {
            continue;
        }
        // A file with several links is counted once.
        if meta.nlink() > 1 && !meta.is_dir() && !seen.insert((meta.dev(), meta.ino())) {
            continue;
        }
        total += meta.blocks() * 512;
        if !meta.is_dir() {
            continue;
        }
        let entries = match fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(e) if gone(&e) => continue,
            Err(e) => return Err(e.kind().into()),
        };
        for entry in entries {
            let child = match entry {
                Ok(entry) => entry.path(),
                Err(e) if gone(&e) => continue,
                Err(e) => return Err(e.kind().into()),
            };
            match fs::symlink_metadata(&child) {
                Ok(meta) => pending.push((child, meta)),
                Err(e) if gone(&e) => {}
                Err(e) => return Err(e.kind().into()),
            }
        }
    }
    Ok(Some(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_there_is_absent_and_a_tree_counts_each_file_once() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(measure(&dir.path().join("missing")).unwrap(), None);
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("a"), vec![1u8; 100_000]).unwrap();
        fs::write(root.join("sub/b"), vec![2u8; 50_000]).unwrap();
        let one = measure(&root).unwrap().unwrap();
        // A second link to a file takes no more space; neither does a link to elsewhere.
        fs::hard_link(root.join("a"), root.join("sub/a-again")).unwrap();
        std::os::unix::fs::symlink(dir.path(), root.join("outside")).unwrap();
        let symlink = fs::symlink_metadata(root.join("outside")).unwrap().blocks() * 512;
        assert_eq!(measure(&root).unwrap().unwrap(), one + symlink);
        assert!(one >= 150_000, "{one}");
    }

    #[test]
    fn a_place_that_is_a_link_is_measured_where_it_leads() {
        let dir = tempfile::tempdir().unwrap();
        let moved = dir.path().join("elsewhere");
        fs::create_dir(&moved).unwrap();
        fs::write(moved.join("a"), vec![1u8; 200_000]).unwrap();
        let place = dir.path().join("place");
        std::os::unix::fs::symlink(&moved, &place).unwrap();
        let size = measure(&place).unwrap().unwrap();
        assert_eq!(size, measure(&moved).unwrap().unwrap());
        assert!(size >= 200_000, "{size}");
        // A link that leads nowhere is a place with nothing there yet.
        std::os::unix::fs::symlink(dir.path().join("nowhere"), dir.path().join("dangling"))
            .unwrap();
        assert_eq!(measure(&dir.path().join("dangling")).unwrap(), None);
    }

    #[test]
    fn a_folder_that_cannot_be_read_gives_the_kind_of_error_and_no_name() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("place/a received file's folder");
        fs::create_dir_all(&secret).unwrap();
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
        let readable = fs::read_dir(&secret).is_ok();
        let result = measure(&dir.path().join("place"));
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o700)).unwrap();
        if readable {
            // A privileged user reads any folder: nothing to see here.
            return;
        }
        let error = result.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert!(!error.to_string().contains("received"), "{error}");
    }
}
