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
    let mut wanted = b"WINEPREFIX=".to_vec();
    wanted.extend_from_slice(prefix.as_os_str().as_bytes());
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found: Vec<Process> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| environ_has(*pid, &wanted))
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

/// A path as bytes, for building environment entries.
pub fn bytes(path: &OsStr) -> &[u8] {
    path.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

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
        let pids: Vec<u32> = members(&prefix).iter().map(|p| p.pid).collect();
        for child in [&mut member, &mut longer, &mut slash] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(pids, vec![member.id()]);
    }
}
