//! Which processes belong to a Bench, and stopping them by process id without ever signalling a
//! process that does not belong.
//!
//! A process belongs to a Bench when it carries the Bench's marker in its environment, when its
//! parent belongs, or when this process adopted it (it is a child subreaper, see
//! [`adopt_orphans`]) and its working directory or one of its open files lies inside the Bench's
//! directory. The last rule finds a process that cleared its environment and left its parent, as
//! `env -i setsid sleep 300 &` does.
//!
//! Before a process is signalled it is pinned with a pidfd and its membership is checked again, so
//! a process id that was reused in between is never signalled.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

/// How long a process may take to end after it was asked to.
pub const GRACE: Duration = Duration::from_secs(3);

/// Makes this process the reaper of orphans among its descendants, so a process that leaves its
/// parent inside a Bench stays a descendant of the process that started the Bench.
pub fn adopt_orphans() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if let Some(on) = Pid::from_raw(1) {
            let _ = rustix::process::set_child_subreaper(Some(on));
        }
    });
}

/// What identifies a Bench's processes.
#[derive(Debug, Clone, Copy)]
pub struct Scope<'a> {
    /// The `NAME=VALUE` entry its processes carry in their environment.
    pub marker: &'a [u8],
    /// The Bench's directory.
    pub dir: &'a Path,
}

/// A process's parent and state, from `/proc/PID/stat`.
fn stat(pid: u32) -> Option<(u32, char)> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name is in parentheses and may contain anything; the fields follow the last one.
    let rest = text.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let ppid = fields.next()?.parse().ok()?;
    Some((ppid, state))
}

fn running(state: char) -> bool {
    state != 'Z' && state != 'X'
}

/// Whether a process exists and has not ended.
pub fn alive(pid: u32) -> bool {
    stat(pid).is_some_and(|(_, state)| running(state))
}

fn carries(pid: u32, marker: &[u8]) -> bool {
    fs::read(format!("/proc/{pid}/environ"))
        .map(|env| env.split(|b| *b == 0).any(|e| e == marker))
        .unwrap_or(false)
}

/// Whether a process works in `dir`: its working directory or an open file lies inside.
fn works_in(pid: u32, dir: &Path) -> bool {
    let cwd = fs::read_link(format!("/proc/{pid}/cwd"));
    if cwd.is_ok_and(|cwd| cwd.starts_with(dir)) {
        return true;
    }
    fs::read_dir(format!("/proc/{pid}/fd")).is_ok_and(|fds| {
        fds.flatten()
            .filter_map(|fd| fs::read_link(fd.path()).ok())
            .any(|target| target.starts_with(dir))
    })
}

fn all_processes() -> HashMap<u32, (u32, char)> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return HashMap::new();
    };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| Some((pid, stat(pid)?)))
        .collect()
}

/// The live processes that belong to the Bench, other than this process.
pub fn members(scope: Scope<'_>) -> Vec<u32> {
    let me = std::process::id();
    let table = all_processes();
    let live = |pid: &u32| *pid != me && table.get(pid).is_some_and(|(_, s)| running(*s));
    let mut found: HashSet<u32> = table
        .iter()
        .filter(|(pid, _)| live(pid))
        .filter(|(pid, (ppid, _))| {
            carries(**pid, scope.marker) || (*ppid == me && works_in(**pid, scope.dir))
        })
        .map(|(pid, _)| *pid)
        .collect();
    // Everything below a member belongs too.
    loop {
        let more: Vec<u32> = table
            .iter()
            .filter(|(pid, (ppid, _))| live(pid) && !found.contains(pid) && found.contains(ppid))
            .map(|(pid, _)| *pid)
            .collect();
        if more.is_empty() {
            break;
        }
        found.extend(more);
    }
    let mut found: Vec<u32> = found.into_iter().collect();
    found.sort_unstable();
    found
}

/// A process pinned so that its id cannot be taken by another while it is signalled.
struct Pinned {
    pid: u32,
    fd: OwnedFd,
}

impl Pinned {
    fn ended(&self) -> bool {
        let mut fds = [PollFd::new(&self.fd, PollFlags::IN)];
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        poll(&mut fds, Some(&now)).is_ok_and(|n| n > 0)
    }

    fn signal(&self, signal: Signal) {
        let _ = pidfd_send_signal(&self.fd, signal);
    }
}

fn wait_until_ended(pinned: &[Pinned], timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while pinned.iter().any(|p| !p.ended()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Stops the processes among `pids` that still belong once pinned: asks them to end, waits up to
/// `grace`, then forces those that did not. `members_now` lists what belongs at the moment it is
/// called. Returns the ids it signalled.
pub fn stop(pids: &[u32], members_now: impl Fn() -> Vec<u32>, grace: Duration) -> Vec<u32> {
    let candidates: Vec<Pinned> = pids
        .iter()
        .filter_map(|&pid| {
            let id = Pid::from_raw(i32::try_from(pid).ok()?)?;
            let fd = pidfd_open(id, PidfdFlags::empty()).ok()?;
            Some(Pinned { pid, fd })
        })
        .collect();
    // Pinned now: an id that was reused before its pidfd was taken no longer belongs.
    let members: HashSet<u32> = members_now().into_iter().collect();
    let pinned: Vec<Pinned> = candidates
        .into_iter()
        .filter(|p| members.contains(&p.pid))
        .collect();
    for process in &pinned {
        process.signal(Signal::TERM);
    }
    wait_until_ended(&pinned, grace);
    for process in pinned.iter().filter(|p| !p.ended()) {
        process.signal(Signal::KILL);
    }
    wait_until_ended(&pinned, Duration::from_secs(2));
    pinned.iter().map(|p| p.pid).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn stop_signals_only_what_still_belongs() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        assert!(stop(&[pid], Vec::new, GRACE).is_empty());
        assert!(alive(pid));
        assert_eq!(stop(&[pid], || vec![pid], GRACE), [pid]);
        child.wait().unwrap();
        assert!(!alive(pid));
    }

    #[test]
    fn a_process_that_ignores_the_request_is_forced() {
        let mut child = Command::new("sh")
            .args(["-c", "trap '' TERM; while :; do sleep 0.1; done"])
            .spawn()
            .unwrap();
        // Let the shell set its trap.
        std::thread::sleep(Duration::from_millis(200));
        let pid = child.id();
        let started = Instant::now();
        assert_eq!(
            stop(&[pid], || vec![pid], Duration::from_millis(300)),
            [pid]
        );
        child.wait().unwrap();
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
