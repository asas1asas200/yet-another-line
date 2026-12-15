//! Where yal keeps its files, and the disk space each place takes (`yal paths`).
//!
//! Every place is reported at once with its path and `state=measuring`, then again with its size
//! once measured, so a reader can show where things are while the sizes are worked out. A size is
//! the space the files take on disk, as `du` counts it: blocks in use, each file once however many
//! links it has, symbolic links not followed and other file systems not entered.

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
}

/// The places, in the order they are reported: the configuration, the data (Runtimes and
/// Environments), the cache (downloads) and the logs.
pub fn places(paths: &Paths) -> [(&'static str, PathBuf); 4] {
    [
        ("config", paths.config.clone()),
        ("data", paths.data.clone()),
        ("cache", paths.cache.clone()),
        ("logs", paths.logs()),
    ]
}

fn record(name: &str, path: &Path, state: &str) -> Record {
    Record::new(RECORD)
        .field("name", name)
        .field("path", path.display().to_string())
        .field("state", state)
}

/// `yal paths`: every place with its path, then each with its size.
pub fn report(paths: &Paths, out: &mut Out) {
    let places = places(paths);
    for (name, path) in &places {
        out.record(&record(name, path, state::MEASURING));
    }
    for (name, path) in &places {
        let done = match measure(path) {
            Ok(None) => record(name, path, state::ABSENT).field("size", "0"),
            Ok(Some(size)) => record(name, path, state::MEASURED).field("size", size.to_string()),
            Err(e) => record(name, path, state::UNKNOWN).field("reason", e.to_string()),
        };
        out.record(&done);
    }
}

/// The disk space the files under `path` take, `None` when there is nothing there.
pub fn measure(path: &Path) -> io::Result<Option<u64>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
    };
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
        let failed = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
        for entry in fs::read_dir(&path).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let child = entry.path();
            let meta = fs::symlink_metadata(&child).map_err(failed)?;
            pending.push((child, meta));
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
}
