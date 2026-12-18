//! What a Managed runtime holds, file by file, as ya-line installed it, or as the LINE step signed
//! it since: every folder, every link with where it leads, and every file with its mode, size and
//! SHA-256, in `ya-line-runtime.files` beside the Runtime's stamp. Repair (ticket 30) compares the
//! Runtime with it to find what the Runtime's check cannot see, such as a library that was changed
//! or removed while `wine --version` still answers, and installs the Runtime again when anything
//! differs.
//!
//! One line per entry, sorted by path, its fields separated by tabs, the path last: a folder as
//! `d`, `bin`; a file as `f`, its mode in octal, its size, its SHA-256, `bin/wine`; a link as `l`,
//! where it leads, `bin/wine64`.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use sha2::{Digest, Sha256};

/// The record's file name in a Runtime's directory.
pub const FILE: &str = "ya-line-runtime.files";

/// Whether `name`, at the top of a Runtime, is ya-line's own rather than the Runtime's: the stamp,
/// the record, or a record being written (`ya-line-runtime.files.<pid>`).
fn ya_lines(name: &str) -> bool {
    name == super::STAMP
        || name == FILE
        || name
            .strip_prefix(FILE)
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
}

/// The entries of the tree under `dir`, as the record holds them: every entry but ya-line's own
/// ([`ya_lines`]). A name with a tab or a line break in it cannot be recorded.
fn entries(dir: &Path) -> io::Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path
                .strip_prefix(dir)
                .map_err(|_| io::Error::other("an entry outside the Runtime"))?;
            let name = relative
                .to_str()
                .filter(|name| !name.contains(['\t', '\n']))
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "an unrecordable name"))?
                .to_owned();
            if ya_lines(&name) {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            let kind = meta.file_type();
            if kind.is_symlink() {
                let target = fs::read_link(&path)?;
                let target = target
                    .to_str()
                    .filter(|t| !t.contains(['\t', '\n']))
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "an unrecordable link")
                    })?
                    .to_owned();
                lines.push(format!("l\t{target}\t{name}"));
            } else if kind.is_dir() {
                lines.push(format!("d\t{name}"));
                pending.push(path);
            } else if kind.is_file() {
                let mode = meta.permissions().mode() & 0o777;
                lines.push(format!(
                    "f\t{mode:o}\t{}\t{}\t{name}",
                    meta.len(),
                    digest(&path)?
                ));
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "an entry that is no file, folder or link",
                ));
            }
        }
    }
    // By path, the last field, so that the record does not depend on the order of the folders.
    lines.sort_by(|a, b| a.rsplit('\t').next().cmp(&b.rsplit('\t').next()));
    Ok(lines)
}

pub(crate) fn digest(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Records the tree under `dir` as it is now, written whole or not at all.
pub fn seal(dir: &Path) -> io::Result<()> {
    let mut text = entries(dir)?.join("\n");
    text.push('\n');
    let draft = dir.join(format!("{FILE}.{}", std::process::id()));
    fs::write(&draft, text)?;
    fs::rename(&draft, dir.join(FILE)).inspect_err(|_| {
        let _ = fs::remove_file(&draft);
    })
}

/// What a comparison of a Runtime with its record found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The Runtime is the tree its record holds.
    Same,
    /// It has no record, as a Runtime an older ya-line installed: it cannot be compared.
    Unrecorded,
    /// What differs first, by the entry's path inside the Runtime.
    Differs(String),
}

/// Compares the Runtime under `dir` with its record.
pub fn verify(dir: &Path) -> Verdict {
    let Ok(recorded) = fs::read_to_string(dir.join(FILE)) else {
        return Verdict::Unrecorded;
    };
    let now = match entries(dir) {
        Ok(now) => now,
        Err(e) => return Verdict::Differs(format!("the Runtime could not be read: {}", e.kind())),
    };
    let recorded: Vec<&str> = recorded.lines().collect();
    let path_of = |line: &str| line.rsplit('\t').next().unwrap_or_default().to_owned();
    let mut was = recorded.iter().peekable();
    let mut is = now.iter().peekable();
    let differs = loop {
        match (was.peek(), is.peek()) {
            (None, None) => return Verdict::Same,
            (Some(a), Some(b)) if **a == b.as_str() => {
                was.next();
                is.next();
            }
            (Some(a), Some(b)) => {
                let (a, b) = (path_of(a), path_of(b));
                break match a.cmp(&b) {
                    std::cmp::Ordering::Equal => format!("{a} in the Runtime has changed"),
                    std::cmp::Ordering::Less => format!("{a} is missing from the Runtime"),
                    std::cmp::Ordering::Greater => format!("{b} was added to the Runtime"),
                };
            }
            (Some(a), None) => break format!("{} is missing from the Runtime", path_of(a)),
            (None, Some(b)) => break format!("{} was added to the Runtime", path_of(b)),
        }
    };
    Verdict::Differs(differs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("bin")).unwrap();
        fs::create_dir_all(dir.path().join("lib/wine")).unwrap();
        fs::write(dir.path().join("bin/wine"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(
            dir.path().join("bin/wine"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        fs::write(dir.path().join("lib/wine/kernel32.dll"), "MZ...").unwrap();
        std::os::unix::fs::symlink("wine", dir.path().join("bin/wine64")).unwrap();
        fs::write(dir.path().join(super::super::STAMP), "id = \"x\"\n").unwrap();
        dir
    }

    #[test]
    fn a_sealed_runtime_verifies_until_anything_in_it_changes() {
        let dir = runtime();
        let root = dir.path();
        let differs = |why: &str| Verdict::Differs(why.to_owned());
        assert_eq!(verify(root), Verdict::Unrecorded);
        seal(root).unwrap();
        assert_eq!(verify(root), Verdict::Same);
        // The stamp is not the Runtime's tree: writing it again changes nothing.
        fs::write(root.join(super::super::STAMP), "id = \"y\"\n").unwrap();
        assert_eq!(verify(root), Verdict::Same);

        // A library's contents, at the same size.
        fs::write(root.join("lib/wine/kernel32.dll"), "MZ,,,").unwrap();
        assert_eq!(
            verify(root),
            differs("lib/wine/kernel32.dll in the Runtime has changed")
        );
        seal(root).unwrap();
        // A mode.
        fs::set_permissions(root.join("bin/wine"), fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(verify(root), differs("bin/wine in the Runtime has changed"));
        fs::set_permissions(root.join("bin/wine"), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(verify(root), Verdict::Same);
        // Where a link leads.
        fs::remove_file(root.join("bin/wine64")).unwrap();
        std::os::unix::fs::symlink("elsewhere", root.join("bin/wine64")).unwrap();
        assert_eq!(
            verify(root),
            differs("bin/wine64 in the Runtime has changed")
        );
        fs::remove_file(root.join("bin/wine64")).unwrap();
        std::os::unix::fs::symlink("wine", root.join("bin/wine64")).unwrap();
        assert_eq!(verify(root), Verdict::Same);
        // A file gone, and one added.
        fs::remove_file(root.join("lib/wine/kernel32.dll")).unwrap();
        assert_eq!(
            verify(root),
            differs("lib/wine/kernel32.dll is missing from the Runtime")
        );
        fs::write(root.join("lib/wine/kernel32.dll"), "MZ,,,").unwrap();
        fs::write(root.join("lib/wine/extra.dll"), "MZ").unwrap();
        assert_eq!(
            verify(root),
            differs("lib/wine/extra.dll was added to the Runtime")
        );
        // The last entry gone.
        fs::remove_file(root.join("lib/wine/extra.dll")).unwrap();
        fs::remove_file(root.join("lib/wine/kernel32.dll")).unwrap();
        fs::remove_dir(root.join("lib/wine")).unwrap();
        fs::remove_dir(root.join("lib")).unwrap();
        assert_eq!(verify(root), differs("lib is missing from the Runtime"));
    }

    #[test]
    fn the_record_does_not_depend_on_the_order_folders_list_their_entries_in() {
        let a = runtime();
        let b = runtime();
        seal(a.path()).unwrap();
        seal(b.path()).unwrap();
        assert_eq!(
            fs::read_to_string(a.path().join(FILE)).unwrap(),
            fs::read_to_string(b.path().join(FILE)).unwrap()
        );
        // A record being written beside it is not the Runtime's.
        fs::write(a.path().join(format!("{FILE}.77")), "draft").unwrap();
        assert_eq!(verify(a.path()), Verdict::Same);
        fs::remove_file(a.path().join(format!("{FILE}.77"))).unwrap();
        // No draft is left beside it.
        let names: Vec<String> = fs::read_dir(a.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !names.iter().any(|n| n.starts_with(&format!("{FILE}."))),
            "{names:?}"
        );
    }
}
