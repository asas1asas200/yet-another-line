//! Unpacking a Runtime's archive (`.tar.xz`) with path checks.
//!
//! Every entry must lie inside the archive's one top directory, which becomes the Runtime's
//! directory. Entries are refused when their path is absolute or climbs with `..`, when they are
//! anything but a directory, a regular file or a symbolic link, and when a link's target is
//! absolute, leads out of the Runtime or runs through another link of the archive. Links are made
//! after every file is written, so no file is ever written through a link from the archive, and
//! then every link is resolved by the kernel beneath the Runtime's directory as a second check.
//! Files keep only their permission bits, never set-user-ID, set-group-ID or sticky, and the time
//! they were packed with, as Wine tells one Wine from another by its `wine.inf`'s. Nothing
//! becomes visible to the rest of ya-line here: the caller unpacks into a partial directory and
//! renames it when everything succeeded.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use rustix::fs::{Mode, OFlags, ResolveFlags};
use rustix::io::Errno;

use tar::EntryType;

use crate::codes;
use crate::out::{Failure, Out};
use crate::progress::{Progress, Step};

const CHUNK: usize = 256 * 1024;

fn unsafe_entry(path: &Path, why: &str) -> Failure {
    Failure::new(
        codes::RUNTIME_UNSAFE_ARCHIVE,
        format!("{}: {why}", path.display()),
    )
}

fn failed(reason: impl Into<String>) -> Failure {
    Failure::new(codes::RUNTIME_UNPACK_FAILED, reason)
}

/// The part of an entry's path below the archive's top directory `root`, checked to stay
/// inside it; `None` for the top directory itself.
fn inside(path: &Path, root: &str) -> Result<Option<PathBuf>, Failure> {
    let mut components = path.components().filter(|c| *c != Component::CurDir);
    match components.next() {
        Some(Component::Normal(first)) if first == root => {}
        Some(Component::RootDir | Component::Prefix(_)) => {
            return Err(unsafe_entry(path, "an absolute path"));
        }
        Some(Component::ParentDir) => return Err(unsafe_entry(path, "a path that climbs with ..")),
        _ => return Err(unsafe_entry(path, "outside the archive's top directory")),
    }
    let mut below = PathBuf::new();
    for component in components {
        match component {
            Component::Normal(part) => below.push(part),
            Component::ParentDir => return Err(unsafe_entry(path, "a path that climbs with ..")),
            _ => return Err(unsafe_entry(path, "an absolute path")),
        }
    }
    Ok((!below.as_os_str().is_empty()).then_some(below))
}

/// Checks that a link at `at` (relative to the Runtime) pointing to `target` stays inside.
fn link_stays_inside(at: &Path, target: &Path) -> Result<(), Failure> {
    let mut depth: i64 = at.components().count() as i64 - 1;
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return Err(unsafe_entry(at, "a link that leads out of the Runtime"));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(unsafe_entry(at, "a link to an absolute path"));
            }
        }
    }
    Ok(())
}

/// Whether the target of a link at `at` runs through another of the archive's `links` before
/// its last part. Such a link resolves where the check of its own target did not look: with
/// `t/dot -> .`, the target `dot/dot/../..` of a link in `t` reads as staying in `t` and leads out.
fn runs_through_a_link(at: &Path, target: &Path, links: &HashSet<&PathBuf>) -> bool {
    let mut walked: Vec<&OsStr> = at.parent().map(|p| p.iter().collect()).unwrap_or_default();
    let parts: Vec<Component> = target.components().collect();
    for (i, part) in parts.iter().enumerate() {
        match part {
            Component::Normal(name) => {
                walked.push(name);
                let more = parts[i + 1..]
                    .iter()
                    .any(|c| !matches!(c, Component::CurDir));
                if more && links.contains(&walked.iter().collect::<PathBuf>()) {
                    return true;
                }
            }
            Component::ParentDir => {
                walked.pop();
            }
            _ => {}
        }
    }
    false
}

/// How many times a resolution the kernel could not vouch for is asked again.
const RESOLVE_ATTEMPTS: u32 = 1000;

/// Resolves every link the way the kernel does, beneath `target`: a link that leads out is
/// refused whatever the checks above concluded. A link that leads nowhere (to a missing file, or
/// in a loop) leads nowhere outside either. A kernel without `openat2` leaves the checks above.
///
/// When a rename or a mount anywhere on the system races with resolving `..`, the kernel cannot
/// tell whether the result stays beneath and says so (`EAGAIN`) instead of answering; it is asked
/// again, and a link it never vouches for is not taken as safe.
fn verify_links(target: &Path, links: &[(PathBuf, PathBuf)]) -> Result<(), Failure> {
    let root = File::open(target).map_err(|e| failed(format!("{}: {e}", target.display())))?;
    for (at, _) in links {
        let mut attempts = 0;
        loop {
            match rustix::fs::openat2(
                &root,
                at,
                OFlags::PATH | OFlags::CLOEXEC,
                Mode::empty(),
                ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS,
            ) {
                Err(Errno::XDEV) => {
                    return Err(unsafe_entry(at, "a link that leads out of the Runtime"));
                }
                Err(Errno::NOSYS) => return Ok(()),
                Err(Errno::AGAIN) if attempts < RESOLVE_ATTEMPTS => {
                    attempts += 1;
                    std::thread::yield_now();
                }
                Err(Errno::AGAIN) => {
                    return Err(failed(format!(
                        "{}: the kernel could not resolve the link safely while other files \
                         were being renamed; try again",
                        at.display()
                    )));
                }
                Ok(_) | Err(_) => break,
            }
        }
    }
    Ok(())
}

/// Unpacks `archive` into `target`, an empty directory, taking what lies under the archive's
/// top directory `root`. `unpacked`, when known, is the total size of the files for progress.
pub fn unpack(
    archive: &Path,
    root: &str,
    target: &Path,
    unpacked: Option<u64>,
    out: &mut Out,
) -> Result<(), Failure> {
    let file = File::open(archive).map_err(|e| failed(format!("{}: {e}", archive.display())))?;
    let decoder = liblzma::read::XzDecoder::new(BufReader::new(file));
    let mut tar = tar::Archive::new(decoder);
    let mut progress = Progress::new(Step::Unpack, unpacked.unwrap_or(0));
    progress.set(0, out);
    let mut links: Vec<(PathBuf, PathBuf)> = Vec::new();
    let entries = tar
        .entries()
        .map_err(|e| failed(format!("{}: {e}", archive.display())))?;
    let mut buf = vec![0; CHUNK];
    for entry in entries {
        let mut entry = entry.map_err(|e| failed(format!("{}: {e}", archive.display())))?;
        let path = entry
            .path()
            .map_err(|e| failed(format!("an entry's name: {e}")))?
            .into_owned();
        let kind = entry.header().entry_type();
        if matches!(kind, EntryType::XGlobalHeader) {
            continue;
        }
        let Some(below) = inside(&path, root)? else {
            if kind.is_dir() {
                continue;
            }
            return Err(unsafe_entry(&path, "the top directory is not a directory"));
        };
        let dest = target.join(&below);
        match kind {
            EntryType::Directory => {
                fs::create_dir_all(&dest)
                    .map_err(|e| failed(format!("{}: {e}", dest.display())))?;
            }
            EntryType::Regular | EntryType::Continuous => {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| failed(format!("{}: {e}", parent.display())))?;
                }
                let mode = entry.header().mode().unwrap_or(0o644) & 0o777 | 0o600;
                let mut file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
                    .mode(mode)
                    .open(&dest)
                    .map_err(|e| failed(format!("{}: {e}", dest.display())))?;
                loop {
                    let n = match entry.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => n,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(e) => return Err(failed(format!("{}: {e}", path.display()))),
                    };
                    file.write_all(&buf[..n])
                        .map_err(|e| failed(format!("{}: {e}", dest.display())))?;
                    progress.add(n as u64, out);
                }
                // The mode a file was created with is masked by the umask; set it as packed.
                fs::set_permissions(&dest, fs::Permissions::from_mode(mode))
                    .map_err(|e| failed(format!("{}: {e}", dest.display())))?;
                // And the time it was packed with, as tar keeps it: Wine brings a Prefix up to
                // another Wine when its `wine.inf` has another time than the Prefix's
                // `.update-timestamp` holds, so that revisions of ya-line's Runtime unpacked from
                // one archive would otherwise each bring the Prefix up again (ADR 0009).
                if let Ok(packed) = entry.header().mtime() {
                    file.set_modified(UNIX_EPOCH + Duration::from_secs(packed))
                        .map_err(|e| failed(format!("{}: {e}", dest.display())))?;
                }
            }
            EntryType::Symlink => {
                let target_path = entry
                    .link_name()
                    .map_err(|e| failed(format!("{}: {e}", path.display())))?
                    .ok_or_else(|| unsafe_entry(&path, "a link without a target"))?
                    .into_owned();
                link_stays_inside(&below, &target_path)?;
                links.push((below, target_path));
            }
            EntryType::Link => return Err(unsafe_entry(&path, "a hard link")),
            other => {
                return Err(unsafe_entry(
                    &path,
                    &format!("an entry of type {other:?}, which a Runtime does not contain"),
                ));
            }
        }
    }
    let link_paths: HashSet<&PathBuf> = links.iter().map(|(at, _)| at).collect();
    for (at, to) in &links {
        // A link below another link would be made somewhere its check did not look.
        if at
            .ancestors()
            .skip(1)
            .any(|a| link_paths.contains(&a.to_path_buf()))
        {
            return Err(unsafe_entry(at, "a link inside another link"));
        }
        if runs_through_a_link(at, to, &link_paths) {
            return Err(unsafe_entry(at, "a link that runs through another link"));
        }
        // Something already there (a directory or file of the archive) would be replaced by a
        // link that files were checked without.
        let dest = target.join(at);
        if dest.symlink_metadata().is_ok() {
            return Err(unsafe_entry(at, "a link where the archive also has a file"));
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| failed(format!("{}: {e}", parent.display())))?;
        }
        std::os::unix::fs::symlink(to, &dest)
            .map_err(|e| failed(format!("{}: {e}", dest.display())))?;
    }
    verify_links(target, &links)?;
    progress.finish(out);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_must_stay_below_the_top_directory() {
        let ok = inside(Path::new("top/bin/wine"), "top").unwrap();
        assert_eq!(ok.as_deref(), Some(Path::new("bin/wine")));
        assert_eq!(inside(Path::new("./top/"), "top").unwrap(), None);
        assert_eq!(
            inside(Path::new("top/./a"), "top").unwrap().as_deref(),
            Some(Path::new("a"))
        );
        for bad in [
            "/etc/passwd",
            "../x",
            "top/../../x",
            "other/x",
            "top/a/../../x",
        ] {
            let err = inside(Path::new(bad), "top").unwrap_err();
            assert_eq!(err.code, codes::RUNTIME_UNSAFE_ARCHIVE, "{bad}");
        }
    }

    #[test]
    fn links_must_stay_inside() {
        for (at, to) in [
            ("bin/notepad", "wine"),
            ("a/b/c", "../../d"),
            ("a/b", "./c/../d"),
        ] {
            link_stays_inside(Path::new(at), Path::new(to)).unwrap();
        }
        for (at, to) in [("a", ".."), ("a/b", "../../x"), ("bin/x", "/usr/bin/wine")] {
            assert!(
                link_stays_inside(Path::new(at), Path::new(to)).is_err(),
                "{at} -> {to}"
            );
        }
    }

    #[test]
    fn links_must_not_run_through_other_links() {
        let dot = PathBuf::from("t/dot");
        let bin = PathBuf::from("bin");
        let links: HashSet<&PathBuf> = [&dot, &bin].into_iter().collect();
        for (at, to) in [
            ("t/esc", "dot/dot/../.."),
            ("t/x", "../t/dot/.."),
            ("a", "bin/wine"),
            ("t/y", "./dot/x"),
        ] {
            assert!(
                runs_through_a_link(Path::new(at), Path::new(to), &links),
                "{at} -> {to}"
            );
        }
        for (at, to) in [
            ("t/to-dot", "dot"),
            ("t/to-dot-here", "dot/."),
            ("a", "bin"),
            ("lib/x", "../share/x"),
            ("t/z", "other/../file"),
        ] {
            assert!(
                !runs_through_a_link(Path::new(at), Path::new(to), &links),
                "{at} -> {to}"
            );
        }
    }

    /// The time the entries of a test archive were packed with.
    const PACKED: u64 = 1_761_907_860;

    /// One entry of a test archive.
    enum Made<'a> {
        /// A regular file: path, content, mode.
        File(&'a str, &'a [u8], u32),
        /// A symbolic link: path, target.
        Link(&'a str, &'a str),
    }

    /// Writes a `.tar.xz` holding `entries`.
    fn archive(dir: &Path, entries: &[Made]) -> PathBuf {
        let path = dir.join("test.tar.xz");
        let file = File::create(&path).unwrap();
        let mut tar = tar::Builder::new(liblzma::write::XzEncoder::new(file, 0));
        for entry in entries {
            let mut header = tar::Header::new_gnu();
            header.set_mtime(PACKED);
            match entry {
                Made::Link(name, target) => {
                    header.set_mode(0o777);
                    header.set_entry_type(EntryType::Symlink);
                    header.set_size(0);
                    tar.append_link(&mut header, name, target).unwrap();
                }
                Made::File(name, data, mode) => {
                    header.set_mode(*mode);
                    header.set_entry_type(EntryType::Regular);
                    header.set_size(data.len() as u64);
                    tar.append_data(&mut header, name, *data).unwrap();
                }
            }
        }
        tar.into_inner().unwrap().finish().unwrap();
        path
    }

    fn unpack_entries(entries: &[Made]) -> (tempfile::TempDir, Result<(), Failure>) {
        let dir = tempfile::tempdir().unwrap();
        let path = archive(dir.path(), entries);
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let mut out = Out::to(Box::new(std::io::sink()));
        let result = unpack(&path, "top", &target, None, &mut out);
        (dir, result)
    }

    #[test]
    fn a_chain_of_links_that_leads_out_is_refused() {
        let (_dir, result) = unpack_entries(&[
            Made::File("top/t/file", b"x", 0o644),
            Made::Link("top/t/dot", "."),
            Made::Link("top/t/esc", "dot/dot/../.."),
        ]);
        let failure = result.unwrap_err();
        assert_eq!(failure.code, codes::RUNTIME_UNSAFE_ARCHIVE);
        assert!(
            failure.reason.contains("runs through another link"),
            "{failure}"
        );
    }

    #[test]
    fn the_kernel_check_refuses_a_link_that_leads_out() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir_all(target.join("t")).unwrap();
        std::os::unix::fs::symlink(".", target.join("t/dot")).unwrap();
        std::os::unix::fs::symlink("dot/dot/../..", target.join("t/esc")).unwrap();
        std::os::unix::fs::symlink("dot", target.join("t/fine")).unwrap();
        std::os::unix::fs::symlink("missing/x", target.join("t/dangling")).unwrap();
        let fine = |at: &str| (PathBuf::from(at), PathBuf::new());
        verify_links(
            &target,
            &[fine("t/dot"), fine("t/fine"), fine("t/dangling")],
        )
        .unwrap();
        let failure = verify_links(&target, &[fine("t/esc")]).unwrap_err();
        assert_eq!(failure.code, codes::RUNTIME_UNSAFE_ARCHIVE);
    }

    /// The kernel answers `EAGAIN` instead of `EXDEV` when a rename anywhere on the system races
    /// with resolving `..`. A link that leads out is never taken as safe for it, however busy the
    /// system is: here another thread renames a file back and forth the whole time.
    #[test]
    fn a_link_that_leads_out_is_refused_while_files_are_renamed() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir_all(target.join("t")).unwrap();
        std::os::unix::fs::symlink(".", target.join("t/dot")).unwrap();
        std::os::unix::fs::symlink("dot/dot/../..", target.join("t/esc")).unwrap();
        let busy = dir.path().join("busy");
        fs::create_dir(&busy).unwrap();
        fs::write(busy.join("a"), b"x").unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let renamer = {
            let done = Arc::clone(&done);
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    let _ = fs::rename(busy.join("a"), busy.join("b"));
                    let _ = fs::rename(busy.join("b"), busy.join("a"));
                }
            })
        };
        let link = [(PathBuf::from("t/esc"), PathBuf::new())];
        let taken = (0..2000)
            .filter(|_| verify_links(&target, &link).is_ok())
            .count();
        done.store(true, Ordering::Relaxed);
        renamer.join().unwrap();
        assert_eq!(taken, 0, "a link that leads out was taken as safe");
    }

    #[test]
    fn files_keep_only_their_permission_bits() {
        let (dir, result) = unpack_entries(&[
            Made::File("top/bin/setuid", b"x", 0o4755),
            Made::File("top/bin/setgid", b"x", 0o2750),
            Made::File("top/share/sticky", b"x", 0o1644),
            Made::File("top/share/unreadable", b"x", 0o000),
        ]);
        result.unwrap();
        let mode = |p: &str| {
            fs::metadata(dir.path().join("target").join(p))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777
        };
        assert_eq!(mode("bin/setuid"), 0o755);
        assert_eq!(mode("bin/setgid"), 0o750);
        assert_eq!(mode("share/sticky"), 0o644);
        assert_eq!(mode("share/unreadable"), 0o600);
    }

    #[test]
    fn files_keep_the_time_they_were_packed_with() {
        // Unpacked at any time, a `wine.inf` has its archive's time: Wine takes revisions of a
        // Runtime unpacked from one archive for the same Wine, and updates no Prefix between them.
        let (dir, result) = unpack_entries(&[
            Made::File("top/share/wine/wine.inf", b"[Version]", 0o644),
            Made::File("top/share/unreadable", b"x", 0o000),
        ]);
        result.unwrap();
        for path in ["share/wine/wine.inf", "share/unreadable"] {
            let time = fs::metadata(dir.path().join("target").join(path))
                .unwrap()
                .modified()
                .unwrap();
            assert_eq!(time, UNIX_EPOCH + Duration::from_secs(PACKED), "{path}");
        }
    }
}
