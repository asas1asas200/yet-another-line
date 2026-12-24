//! Which processes belong to a Bench, and stopping them by process id without ever signalling a
//! process that does not belong.
//!
//! A process belongs to a Bench when it carries the Bench's marker in its environment, when its
//! parent belongs, or when this process adopted it (it is a child subreaper, see
//! [`adopt_orphans`]) and its working directory or one of its open files lies inside the Bench's
//! directory. The last rule finds a process that cleared its environment and left its parent, as
//! `env -i setsid sleep 300 &` does. A child that still runs this process's own program is no
//! member by that rule: forked and not yet running a program of its own, it holds this process's
//! open files, and those may lie inside another Bench's directory, as a test's thread that starts
//! a program while another's Bench ends would otherwise see it ended (its `install` was).
//!
//! Before a process is signalled it is pinned with a pidfd and its membership is checked again, so
//! a process id that was reused in between is never signalled.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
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

/// This process's own program, which a child it forks runs until it starts a program of its own.
fn own_program() -> Option<PathBuf> {
    fs::read_link("/proc/self/exe").ok()
}

/// Whether a process runs `own`, this process's program: a child that has not started a program
/// of its own yet.
fn runs_own_program(pid: u32, own: Option<&Path>) -> bool {
    own.is_some_and(|own| fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == own))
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

/// The running children of a process.
pub fn children(pid: u32) -> Vec<u32> {
    let mut found: Vec<u32> = all_processes()
        .into_iter()
        .filter(|(_, (ppid, state))| *ppid == pid && running(*state))
        .map(|(child, _)| child)
        .collect();
    found.sort_unstable();
    found
}

/// `pids` without the children of others among them. Until a child runs the program it was started
/// for, which a busy computer can put off for milliseconds, it is a copy of its parent, program and
/// command line too: a test that finds a process by either would count it twice.
pub fn without_children(pids: &[u32]) -> Vec<u32> {
    pids.iter()
        .copied()
        .filter(|pid| stat(*pid).is_some_and(|(parent, _)| !pids.contains(&parent)))
        .collect()
}

/// The live processes that belong to the Bench, other than this process.
pub fn members(scope: Scope<'_>) -> Vec<u32> {
    let me = std::process::id();
    let own = own_program();
    let table = all_processes();
    let live = |pid: &u32| *pid != me && table.get(pid).is_some_and(|(_, s)| running(*s));
    let mut found: HashSet<u32> = table
        .iter()
        .filter(|(pid, _)| live(pid))
        .filter(|(pid, (ppid, _))| {
            carries(**pid, scope.marker)
                || (*ppid == me
                    && !runs_own_program(**pid, own.as_deref())
                    && works_in(**pid, scope.dir))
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
    fn the_children_of_others_are_left_out_and_those_that_ended() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let (me, pid) = (std::process::id(), child.id());
        assert_eq!(without_children(&[pid, me]), [me]);
        assert_eq!(without_children(&[pid]), [pid]);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(without_children(&[pid]).is_empty());
    }

    #[test]
    fn a_child_that_runs_this_program_still_is_no_member_by_where_it_works() {
        let dir = std::env::temp_dir().join(format!("yb-procs-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let own = own_program();
        assert!(runs_own_program(std::process::id(), own.as_deref()));
        // A child that works inside the directory is a member once it runs a program of its own.
        let mut child = Command::new("sleep")
            .arg("30")
            .current_dir(&dir)
            .spawn()
            .unwrap();
        let pid = child.id();
        // `spawn` returns a moment before the child runs it, a long one on a busy computer.
        let deadline = Instant::now() + Duration::from_secs(10);
        while runs_own_program(pid, own.as_deref()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!runs_own_program(pid, own.as_deref()));
        let scope = Scope {
            marker: b"YA_LINE_BENCH_TEST=none",
            dir: &dir,
        };
        assert!(members(scope).contains(&pid));
        // This program run again, as a child that has only forked still runs it: working in the
        // directory makes it no member.
        let mut copy = Command::new(own.as_deref().unwrap())
            .args([
                "--exact",
                "procs::tests::sleeps_when_asked",
                "--test-threads",
                "1",
            ])
            .env(SLEEP_ASKED, "1")
            .current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let copy_pid = copy.id();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !runs_own_program(copy_pid, own.as_deref()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let seen = members(scope);
        let copy_alive = alive(copy_pid);
        for process in [&mut child, &mut copy] {
            let _ = process.kill();
            process.wait().unwrap();
        }
        fs::remove_dir_all(&dir).unwrap();
        assert!(copy_alive);
        assert!(!seen.contains(&copy_pid), "{seen:?}");
    }

    /// Set for the run of this program that the test above starts.
    const SLEEP_ASKED: &str = "YA_LINE_BENCH_PROCS_SLEEP";

    /// Sleeps when the test above runs this program again, and does nothing otherwise.
    #[test]
    fn sleeps_when_asked() {
        if std::env::var_os(SLEEP_ASKED).is_some() {
            std::thread::sleep(Duration::from_secs(30));
        }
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
