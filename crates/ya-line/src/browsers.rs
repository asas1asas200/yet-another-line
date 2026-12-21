//! The watch for Wine's file browser. Wine's explorer registers its window with Wine's
//! desktop as browsing its folder, and a later explorer for that folder only brings that window
//! forward and ends (`programs/explorer/explorer.c`, `FindWindowSW`); a browser ended after it
//! registered leaves its registration behind, and every later "Open folder" for that folder then
//! does nothing for the rest of the Session, whatever `folders.open_with` says. So the browser is
//! stopped long before it gets that far: this thread wakes as soon as a program of the Prefix opens
//! one of Wine's explorer images, as Wine does to check the image before it creates the process and
//! again as the process maps it, finds the new explorer among the Prefix's processes, stops it
//! (SIGSTOP) and hands it to the Supervisor, which ends it or lets it go on. It also looks by
//! itself, often only while it may miss an explorer that way ([`next_look`]).
//!
//! Not too soon, either: Wine's `CreateProcess` waits until the new process says it started, which
//! it does before its loader maps `kernel32.dll`; a process stopped or ended before that would make
//! the program that started it, LINE, see `CreateProcess` fail. So the watch takes the explorer
//! once it has mapped `kernel32.dll`, still long before its `WinMain` registers a window.

use std::collections::HashSet;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use crate::explorer::{self, Asked};
use crate::procs;

/// A process of Wine's explorer that asks for a folder, stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its process id.
    pub pid: u32,
    /// Its start time ([`procs::start_time`]).
    pub start: u64,
    /// What it asks for.
    pub asked: Asked,
}

/// How often the watch looks without being woken: while it may miss an explorer, and otherwise.
const LOOK: Duration = Duration::from_millis(250);
const QUIET_LOOK: Duration = Duration::from_secs(2);
/// After an image was opened, how long the watch looks for the process that opened it, which Wine
/// creates a moment after it checked the image, and how often.
const AFTER_OPEN: Duration = Duration::from_secs(2);
const AFTER_OPEN_STEP: Duration = Duration::from_millis(5);
/// How long after an image was opened its process may still come, on a machine that is busy.
const SLOW_START: Duration = Duration::from_secs(30);

/// Wine's explorer images in the Prefix `prefix`: the one in the Windows folder, and the 64-bit and
/// 32-bit ones in its system folders, those that are there.
fn images(prefix: &Path) -> Vec<PathBuf> {
    [
        "drive_c/windows/explorer.exe",
        "drive_c/windows/system32/explorer.exe",
        "drive_c/windows/syswow64/explorer.exe",
    ]
    .iter()
    .map(|image| prefix.join(image))
    .filter(|image| image.is_file())
    .collect()
}

/// Starts the watch of the Prefix `prefix` on a thread of its own; `found` is told of each new
/// browser that asks for a folder, stopped.
pub fn watch(prefix: PathBuf, found: impl Fn(Found) + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("browsers".into())
        .spawn(move || run(&prefix, &found));
}

fn run(prefix: &Path, found: &dyn Fn(Found)) {
    let inotify = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok();
    let mut seen = HashSet::new();
    // One may have been opened just before the watch began.
    let mut last_opened = Instant::now();
    loop {
        let opened = match &inotify {
            Some(fd) => {
                let watched = watch_images(fd, prefix);
                woken(fd, next_look(watched, last_opened.elapsed()))
            }
            None => {
                std::thread::sleep(LOOK);
                false
            }
        };
        if opened {
            last_opened = Instant::now();
        }
        let until = Instant::now() + AFTER_OPEN;
        while !look(prefix, &mut seen, found) && opened && Instant::now() < until {
            std::thread::sleep(AFTER_OPEN_STEP);
        }
        seen.retain(|(pid, start)| procs::start_time(*pid) == Some(*start));
    }
}

/// Has `inotify` watch each image of the Prefix, also one that came or took another's place since
/// the last call, which changes nothing for those it watches already. Whether it watches them all.
fn watch_images(inotify: &OwnedFd, prefix: &Path) -> bool {
    let images = images(prefix);
    let watched = images
        .iter()
        .filter(|image| inotify::add_watch(inotify, *image, WatchFlags::OPEN).is_ok())
        .count();
    watched > 0 && watched == images.len()
}

/// How long the watch waits for an image to be opened before it looks all the same, when the last
/// one was opened `since` ago: seldom while every image is `watched`, unless a process that starts
/// slowly may still be on its way.
fn next_look(watched: bool, since: Duration) -> Duration {
    if watched && since > SLOW_START {
        QUIET_LOOK
    } else {
        LOOK
    }
}

/// Waits at most `timeout` for one of the images to be opened, and takes in what the watch said.
fn woken(fd: &OwnedFd, timeout: Duration) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(fd, PollFlags::IN)];
    let timeout = Timespec {
        tv_sec: i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: i64::from(timeout.subsec_nanos()),
    };
    let ready = poll(&mut fds, Some(&timeout)).is_ok_and(|n| n > 0);
    let mut events = [0u8; 4096];
    while rustix::io::read(fd, &mut events).is_ok_and(|n| n > 0) {}
    ready
}

/// Looks at the Prefix's processes once: each new one that runs Wine's explorer is noted, and one
/// that asks for a folder is stopped and handed on. Whether one was.
fn look(prefix: &Path, seen: &mut HashSet<(u32, u64)>, found: &dyn Fn(Found)) -> bool {
    let mut any = false;
    for member in procs::members(prefix) {
        let Some(start) = procs::start_time(member.pid) else {
            continue;
        };
        if seen.contains(&(member.pid, start)) {
            continue;
        }
        // A program that is just starting may not run the explorer yet: it is looked at again.
        let Some(asked) = procs::cmdline(member.pid).and_then(|c| explorer::read(&c)) else {
            continue;
        };
        if asked != Asked::Desktop && !procs::has_mapped(member.pid, "kernel32.dll") {
            // Not told its creator yet that it started: looked at again.
            continue;
        }
        seen.insert((member.pid, start));
        if asked != Asked::Desktop && procs::stop_if_same(member.pid, start) {
            found(Found {
                pid: member.pid,
                start,
                asked,
            });
            any = true;
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watch_looks_seldom_only_where_it_misses_no_explorer() {
        let (lately, long_ago) = (Duration::from_secs(1), Duration::from_secs(60));
        assert_eq!(next_look(true, long_ago), QUIET_LOOK);
        assert_eq!(next_look(true, lately), LOOK);
        assert_eq!(next_look(false, long_ago), LOOK);
    }

    #[test]
    fn an_image_that_came_or_was_replaced_is_watched_from_the_next_round_on() {
        let prefix = tempfile::tempdir().unwrap();
        let folder = prefix.path().join("drive_c/windows");
        std::fs::create_dir_all(&folder).unwrap();
        let (image, new) = (folder.join("explorer.exe"), folder.join("new"));
        let inotify = inotify::init(CreateFlags::NONBLOCK).unwrap();
        assert!(!watch_images(&inotify, prefix.path()));
        for _ in 0..2 {
            std::fs::write(&new, "").unwrap();
            std::fs::rename(&new, &image).unwrap();
            assert!(watch_images(&inotify, prefix.path()));
            // What it says of the image that went.
            woken(&inotify, Duration::ZERO);
            std::fs::File::open(&image).unwrap();
            assert!(woken(&inotify, Duration::ZERO));
        }
    }
}
