//! The process table, read from `/proc`.
//!
//! Membership of a Session is decided here and nowhere else: a process belongs to an
//! Environment's Session when its environment names exactly that Environment's Prefix in
//! `WINEPREFIX`. There are no process-id files.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// One process seen in the process table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// Its process id.
    pub pid: u32,
    /// Its command name as the kernel reports it (`/proc/<pid>/comm`).
    pub comm: String,
}

/// The processes whose environment has `WINEPREFIX` equal to `prefix`, byte for byte.
pub fn members(prefix: &Path) -> Vec<Process> {
    let wanted = prefix.as_os_str().as_bytes();
    with_wine_prefix(|value| value == wanted)
}

/// The processes whose `WINEPREFIX` begins with `start`, byte for byte: the Prefixes a name
/// begins, whether or not their directories exist yet.
pub fn members_of_prefixes_starting(start: &Path) -> Vec<Process> {
    let start = start.as_os_str().as_bytes();
    with_wine_prefix(|value| value.starts_with(start))
}

/// The processes that have `WINEPREFIX` in their environment with a value `wanted` accepts.
fn with_wine_prefix(wanted: impl Fn(&[u8]) -> bool) -> Vec<Process> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found: Vec<Process> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| environ_var(*pid, "WINEPREFIX").is_some_and(|v| wanted(&v)))
        .map(|pid| Process {
            pid,
            comm: fs::read_to_string(format!("/proc/{pid}/comm"))
                .map(|c| c.trim_end().to_owned())
                .unwrap_or_default(),
        })
        .collect();
    found.sort_by_key(|p| p.pid);
    found
}

/// Whether the process with this id has exactly `entry` (`NAME=value`) in its environment.
/// Processes that cannot be read, such as other users', do not have it.
pub fn environ_has(pid: u32, entry: &[u8]) -> bool {
    fs::read(format!("/proc/{pid}/environ"))
        .map(|env| env.split(|b| *b == 0).any(|e| e == entry))
        .unwrap_or(false)
}

/// The value of one variable in a process's environment.
pub fn environ_var(pid: u32, name: &str) -> Option<Vec<u8>> {
    let env = fs::read(format!("/proc/{pid}/environ")).ok()?;
    let mut prefix = name.as_bytes().to_vec();
    prefix.push(b'=');
    env.split(|b| *b == 0)
        .find_map(|e| e.strip_prefix(prefix.as_slice()).map(<[u8]>::to_vec))
}

/// Whether a process with this id exists now.
pub fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// The image name of a process: for a Wine program, the last part of the Windows path Wine puts
/// first in its command line, such as `stand-in.exe` from `C:\...\stand-in.exe`. The process's
/// own name is no guide, since a program that names its main thread renames the process.
pub fn image(pid: u32) -> Option<String> {
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let program = cmdline.split(|b| *b == 0).next()?;
    let program = String::from_utf8_lossy(program);
    program
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// A path as bytes, for building environment entries.
pub fn bytes(path: &OsStr) -> &[u8] {
    path.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    /// What `look` returns once it equals `want`, or after two seconds whatever it returns then:
    /// a loaded machine may take a moment to show a new process.
    fn settled<T: PartialEq>(want: &T, look: impl Fn() -> T) -> T {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let seen = look();
            if seen == *want || Instant::now() > deadline {
                return seen;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn membership_is_an_exact_match_of_the_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        let spawn = |value: &Path| {
            Command::new("sleep")
                .arg("30")
                .env("WINEPREFIX", value)
                .spawn()
                .unwrap()
        };
        let mut member = spawn(&prefix);
        let mut longer = spawn(&dir.path().join("prefix2"));
        let mut slash = spawn(&dir.path().join("prefix/"));
        let want = vec![member.id()];
        let pids = settled(&want, || members(&prefix).iter().map(|p| p.pid).collect());
        let others = [longer.id(), slash.id()];
        for child in [&mut member, &mut longer, &mut slash] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(pids, want, "the others were {others:?}");
    }

    #[test]
    fn prefixes_can_be_found_by_how_their_names_begin() {
        let dir = tempfile::tempdir().unwrap();
        let spawn = |value: &Path| {
            Command::new("sleep")
                .arg("30")
                .env("WINEPREFIX", value)
                .spawn()
                .unwrap()
        };
        // Neither Prefix directory exists: only the names count.
        let mut one = spawn(&dir.path().join("prefix.partial-1"));
        let mut two = spawn(&dir.path().join("prefix.partial-22"));
        let mut other = spawn(&dir.path().join("prefix"));
        let mut want = vec![one.id(), two.id()];
        want.sort_unstable();
        let start = dir.path().join("prefix.partial-");
        let pids = settled(&want, || {
            members_of_prefixes_starting(&start)
                .iter()
                .map(|p| p.pid)
                .collect()
        });
        for child in [&mut one, &mut two, &mut other] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(pids, want);
    }

    #[test]
    fn a_process_image_is_the_last_part_of_its_program() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let image = settled(&Some("sleep".to_owned()), || image(child.id()));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(image.as_deref(), Some("sleep"));
        assert_eq!(super::image(u32::MAX), None);
    }
}
