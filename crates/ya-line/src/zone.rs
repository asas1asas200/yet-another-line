//! Zone marks: the files Wine leaves beside each file the application saves.
//!
//! Windows keeps where a saved file came from, its zone information, in a hidden part of the file:
//! an alternate data stream named `Zone.Identifier`. Wine has no such hidden parts and writes the
//! stream as a file of its own named after the saved one, `NAME:Zone.Identifier`, where the user
//! sees it. The Supervisor deletes these in the folders the application saves into, the personal
//! folders of the Prefix's Windows user and the drives of the Shared folders, and in the folders
//! inside them, the shallowest first, at most [`MOST_FOLDERS`]: it looks through them as it
//! starts, watches them while it runs, and looks through them again as it ends. A file is deleted
//! only when it is a Zone mark by every rule of [`delete_mark`]; nothing else is deleted, and no
//! link is followed below the folders themselves. See `docs/folders.md`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::Read as _;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, Stat};

use crate::folders;

/// What Wine adds to a saved file's name for the file that holds its zone information.
pub const SUFFIX: &str = ":Zone.Identifier";

/// What a Zone mark begins with: the section Windows writes zone information under.
pub const HEADER: &[u8] = b"[ZoneTransfer]";

/// The most bytes a Zone mark holds; the application's hold 27.
pub const MOST_BYTES: u64 = 1024;

/// The most folders looked through and watched, the shallowest first: a look through as many in a
/// tree of 51,041 folders, with their watches, took 16 ms, and the watches take about 80 KiB of the
/// kernel's memory (`docs/folders.md`).
pub const MOST_FOLDERS: usize = 1024;

/// How long after a folder came, went or moved, or the kernel dropped events, the folders are
/// looked through again, so that changes that come together are taken together.
const SETTLE: Duration = Duration::from_secs(1);

/// How often the folders are looked through when the kernel did not watch them all.
const UNWATCHED_EVERY: Duration = Duration::from_secs(10);

/// How long the watch's thread waits for events between looks at whether it is to stop, when
/// nothing can wake it for that.
const TICK: Duration = Duration::from_millis(200);

/// How long a stop waits for the last look through the folders, which a folder on a file system
/// that does not answer could hold back for ever: the thread is then left to end with the process.
const STOP_LIMIT: Duration = Duration::from_secs(5);

/// What the kernel is to tell of each folder watched: a file written and closed, or moved in,
/// which may complete a Zone mark; a folder made, or moved in or out; the folder itself gone or
/// moved. A folder is watched as itself, never through a link.
const WATCHED: WatchFlags = WatchFlags::CLOSE_WRITE
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::MOVED_FROM)
    .union(WatchFlags::CREATE)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::MOVE_SELF)
    .union(WatchFlags::ONLYDIR)
    .union(WatchFlags::DONT_FOLLOW)
    .union(WatchFlags::EXCL_UNLINK);

/// The file whose Zone mark an entry of a folder named `entry` would be: what comes before
/// `:Zone.Identifier`, when the name ends so and something comes before it.
pub fn marked(entry: &OsStr) -> Option<&OsStr> {
    match entry.as_bytes().strip_suffix(SUFFIX.as_bytes()) {
        Some(name) if !name.is_empty() => Some(OsStr::from_bytes(name)),
        _ => None,
    }
}

/// Opens the folder `path`, relative to the folder `at`, as itself: never through a link at its
/// end.
fn open_folder(at: impl AsFd, path: &Path) -> Option<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    rustix::fs::openat(at, path, flags, Mode::empty()).ok()
}

/// The entry `name` of the folder `folder`, looked at as itself, when it is a regular file.
fn regular_file(folder: impl AsFd, name: &OsStr) -> Option<Stat> {
    rustix::fs::statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)
        .ok()
        .filter(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile)
}

/// Which file or folder a look saw: its device and inode.
type Id = (u64, u64);

fn id(stat: &Stat) -> Id {
    (stat.st_dev, stat.st_ino)
}

/// Deletes the Zone mark of the file `name` of the folder open as `folder`, the entry
/// `NAME:Zone.Identifier`, when it is one by every rule: a regular file, not a link, of at most
/// [`MOST_BYTES`], that begins with [`HEADER`], beside a regular file, not a link, named `name`.
/// Whether it deleted one. It deletes nothing else, and opens nothing but that regular file.
pub fn delete_mark(folder: impl AsFd, name: &OsStr) -> bool {
    let folder = folder.as_fd();
    if name.is_empty() || name.as_bytes().contains(&b'/') {
        return false;
    }
    let mut mark = name.to_os_string();
    mark.push(SUFFIX);
    // Looked at before it is opened, so that nothing but a regular file is opened.
    let Some(found) = regular_file(folder, &mark) else {
        return false;
    };
    if regular_file(folder, name).is_none() {
        return false;
    }
    let flags =
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let Ok(opened) = rustix::fs::openat(folder, &mark, flags, Mode::empty()) else {
        return false;
    };
    if !rustix::fs::fstat(&opened).is_ok_and(|stat| id(&stat) == id(&found)) {
        return false;
    }
    // One byte more than a mark holds tells a larger file.
    let mut content = Vec::new();
    let read = File::from(opened)
        .take(MOST_BYTES + 1)
        .read_to_end(&mut content);
    if read.is_err() || content.len() as u64 > MOST_BYTES || !content.starts_with(HEADER) {
        return false;
    }
    // Still the file that was read, by that name.
    regular_file(folder, &mark).is_some_and(|stat| id(&stat) == id(&found))
        && rustix::fs::unlinkat(folder, &mark, AtFlags::empty()).is_ok()
}

/// The folders whose Zone marks are deleted, as the Prefix `prefix` of the Environment in
/// `environment_dir` reaches them now: the personal folders of its Windows user, shared or not,
/// Downloads first, where the application saves; then the drives ya-line made of Shared folders
/// (`docs/folders.md`). Each by its path with no link in it, once, never the Host's root nor one
/// that gives no answer.
pub fn roots(prefix: &Path, environment_dir: &Path) -> Vec<PathBuf> {
    let profile = folders::profile(prefix);
    let mut personal: Vec<&folders::Personal> = folders::PERSONAL.iter().collect();
    personal.sort_by_key(|p| p.id != "downloads");
    let drives = folders::recorded(environment_dir)
        .into_iter()
        .map(|letter| prefix.join("dosdevices").join(format!("{letter}:")));
    let places: Vec<PathBuf> = personal
        .iter()
        .map(|p| profile.join(p.windows))
        .chain(drives)
        .collect();
    let mut roots: Vec<PathBuf> = Vec::new();
    for real in folders::real_paths(&places).into_iter().flatten() {
        if real != Path::new("/") && !roots.contains(&real) {
            roots.push(real);
        }
    }
    roots
}

/// What the watch tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// After the look through the folders as it starts: how many folders it watches, whether more
    /// were left out at [`MOST_FOLDERS`], and how many the kernel did not watch, as at its limit
    /// of watches; while there are any, the folders are looked through every ten seconds.
    Watching {
        folders: usize,
        capped: bool,
        refused: usize,
    },
    /// The kernel gave no watch at all, for this reason: the folders are looked through every ten
    /// seconds instead.
    Unwatched(String),
    /// Zone marks deleted, and when they were found.
    Deleted { count: usize, found: Found },
}

/// When Zone marks were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// In the look through the folders as the watch starts.
    Start,
    /// As they were written.
    Watch,
    /// In a look through the folders again: after folders came, went or moved, after the kernel
    /// dropped events, or every ten seconds while it does not watch them all.
    Sweep,
    /// In the look through the folders as the watch ends.
    End,
}

impl Found {
    /// Its name in the session log.
    pub fn name(self) -> &'static str {
        match self {
            Found::Start => "start",
            Found::Watch => "watch",
            Found::Sweep => "sweep",
            Found::End => "end",
        }
    }
}

/// A running watch for Zone marks, on a thread of its own. Dropping it stops it as
/// [`Watch::stop`] does.
pub struct Watch {
    stopping: Arc<AtomicBool>,
    /// What wakes the thread to stop, when the kernel gave one.
    waker: Option<Arc<OwnedFd>>,
    reports: Receiver<Report>,
    /// Closed as the thread ends.
    ended: Receiver<()>,
    /// How long a stop waits for the thread to end.
    limit: Duration,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    /// Starts watching the folders `roots` and the folders inside them; it first looks through
    /// them.
    pub fn start(roots: Vec<PathBuf>) -> Self {
        let inotify =
            inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).map_err(|e| e.to_string());
        Self::spawn(roots, inotify, MOST_FOLDERS, UNWATCHED_EVERY)
    }

    /// Starts the watch's thread, with the kernel's watch `inotify` (or why there is none), at most
    /// `most` folders, looked through every `every` while the kernel does not watch them all.
    fn spawn(
        roots: Vec<PathBuf>,
        inotify: Result<OwnedFd, String>,
        most: usize,
        every: Duration,
    ) -> Self {
        let (sender, reports) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let waker = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)
            .ok()
            .map(Arc::new);
        let (inotify, unwatched) = match inotify {
            Ok(fd) => (Some(fd), None),
            Err(reason) => (None, Some(reason)),
        };
        let watching = Watching {
            roots,
            most,
            every,
            inotify,
            unwatched,
            waker: waker.clone(),
            folders: HashMap::new(),
            again: None,
            reports: sender,
        };
        let (ending, ended) = mpsc::channel();
        let thread = {
            let stopping = Arc::clone(&stopping);
            std::thread::spawn(move || {
                watching.run(&stopping);
                drop(ending);
            })
        };
        Self {
            stopping,
            waker,
            reports,
            ended,
            limit: STOP_LIMIT,
            thread: Some(thread),
        }
    }

    /// What the watch told since it was last asked.
    pub fn reports(&self) -> Vec<Report> {
        self.reports.try_iter().collect()
    }

    /// Stops the watch once it has looked through the folders a last time, and gives what it told
    /// since it was last asked.
    pub fn stop(mut self) -> Vec<Report> {
        self.end();
        self.reports()
    }

    fn end(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(waker) = &self.waker {
            let _ = rustix::io::write(waker.as_fd(), &1u64.to_ne_bytes());
        }
        // A thread held back past the limit is left behind.
        if let Some(thread) = self.thread.take()
            && !matches!(
                self.ended.recv_timeout(self.limit),
                Err(RecvTimeoutError::Timeout)
            )
        {
            let _ = thread.join();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.end();
    }
}

/// A folder looked through: its path, and which folder it was, so that another put in its place
/// since, as a link, is not taken for it.
#[derive(Debug, Clone)]
struct Place {
    path: PathBuf,
    id: Id,
}

impl Place {
    /// The folder at `path` as it is now, by a path with no link at its end.
    fn of(path: &Path) -> Option<Place> {
        let folder = open_folder(CWD, path)?;
        let stat = rustix::fs::fstat(&folder).ok()?;
        Some(Place {
            path: path.to_owned(),
            id: id(&stat),
        })
    }

    /// The folder, open, when it is still the one looked through.
    fn open(&self) -> Option<OwnedFd> {
        let folder = open_folder(CWD, &self.path)?;
        let stat = rustix::fs::fstat(&folder).ok()?;
        (id(&stat) == self.id).then_some(folder)
    }
}

/// What a look through one folder found that matters.
#[derive(Debug, Default)]
struct Listing {
    /// The files whose Zone marks are named there.
    marks: Vec<OsString>,
    /// The folders inside it, by name, each with which folder it is; but no folder whose name
    /// begins with a dot, which Wine shows as hidden and where programs keep their own files, and
    /// no link.
    subfolders: Vec<(OsString, Id)>,
}

/// Looks through the folder open as `folder`.
fn look_through(folder: &OwnedFd) -> Listing {
    let mut found = Listing::default();
    let Ok(mut listing) = Dir::read_from(folder) else {
        return found;
    };
    while let Some(Ok(entry)) = listing.read() {
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if let Some(owner) = marked(name) {
            found.marks.push(owner.to_os_string());
        } else if !name.as_bytes().starts_with(b".")
            && matches!(entry.file_type(), FileType::Directory | FileType::Unknown)
            && let Ok(stat) = rustix::fs::statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)
            && FileType::from_raw_mode(stat.st_mode) == FileType::Directory
        {
            found.subfolders.push((name.to_os_string(), id(&stat)));
        }
    }
    found.subfolders.sort();
    found
}

/// The watch's thread.
struct Watching {
    roots: Vec<PathBuf>,
    most: usize,
    every: Duration,
    inotify: Option<OwnedFd>,
    /// Why the kernel gave no watch.
    unwatched: Option<String>,
    waker: Option<Arc<OwnedFd>>,
    /// The folders watched, by watch.
    folders: HashMap<i32, Place>,
    /// When the folders are to be looked through again.
    again: Option<Instant>,
    reports: Sender<Report>,
}

impl Watching {
    fn run(mut self, stopping: &AtomicBool) {
        self.walk(Found::Start);
        let mut buffer = [MaybeUninit::<u8>::uninit(); 4096];
        while !stopping.load(Ordering::SeqCst) {
            self.wait();
            self.read(&mut buffer);
            if self.again.is_some_and(|at| Instant::now() >= at) {
                self.walk(Found::Sweep);
            }
        }
        // The watches go first: the last look deletes, and watches nothing.
        self.inotify = None;
        self.folders.clear();
        self.walk(Found::End);
    }

    /// Waits for events, for the next look through the folders, or to be woken to stop.
    fn wait(&self) {
        let mut wait = self
            .again
            .map(|at| at.saturating_duration_since(Instant::now()));
        if self.waker.is_none() {
            wait = Some(wait.map_or(TICK, |wait| wait.min(TICK)));
        }
        let timeout = wait.and_then(|wait| Timespec::try_from(wait).ok());
        let mut fds = Vec::new();
        if let Some(waker) = &self.waker {
            fds.push(PollFd::new(&**waker, PollFlags::IN));
        }
        if let Some(inotify) = &self.inotify {
            fds.push(PollFd::new(inotify, PollFlags::IN));
        }
        let _ = poll(&mut fds, timeout.as_ref());
    }

    /// Takes the events the kernel has told of.
    fn read(&mut self, buffer: &mut [MaybeUninit<u8>]) {
        let Some(inotify) = self.inotify.take() else {
            return;
        };
        let mut deleted = 0;
        let mut events = inotify::Reader::new(&inotify, buffer);
        while let Ok(event) = events.next() {
            let name = event
                .file_name()
                .map(|name| OsStr::from_bytes(name.to_bytes()).to_os_string());
            if self.take(event.wd(), event.events(), name.as_deref()) {
                deleted += 1;
            }
        }
        self.inotify = Some(inotify);
        if deleted > 0 {
            self.tell(Report::Deleted {
                count: deleted,
                found: Found::Watch,
            });
        }
    }

    /// Takes one event of the folder watched as `wd`: deletes the Zone mark a file written and
    /// closed or moved in may complete, the file's own or the one it is; has the folders looked
    /// through again soon when folders came, went or moved, or the kernel dropped events. Whether
    /// it deleted a Zone mark.
    fn take(&mut self, wd: i32, events: ReadFlags, name: Option<&OsStr>) -> bool {
        if events.contains(ReadFlags::QUEUE_OVERFLOW) {
            self.look_again(SETTLE);
            return false;
        }
        if events.contains(ReadFlags::IGNORED) {
            if self.folders.remove(&wd).is_some() {
                self.look_again(SETTLE);
            }
            return false;
        }
        let Some(place) = self.folders.get(&wd) else {
            return false;
        };
        if events.intersects(ReadFlags::ISDIR | ReadFlags::DELETE_SELF | ReadFlags::MOVE_SELF) {
            self.look_again(SETTLE);
            return false;
        }
        let Some(name) = name else {
            return false;
        };
        if !events.intersects(ReadFlags::CLOSE_WRITE | ReadFlags::MOVED_TO) {
            return false;
        }
        let Some(folder) = place.open() else {
            // Not the folder looked through any more.
            self.look_again(SETTLE);
            return false;
        };
        delete_mark(&folder, marked(name).unwrap_or(name))
    }

    /// Looks through the folders, the shallowest first, at most `most` of them: deletes the Zone
    /// marks in each and, while the kernel gives a watch, watches each, and lets go of the folders
    /// no longer among them. Has them looked through again after a while when the kernel did not
    /// watch them all.
    fn walk(&mut self, found: Found) {
        self.again = None;
        let mut queue: VecDeque<Place> = self.roots.iter().filter_map(|p| Place::of(p)).collect();
        // The folders still to look through are never more than are left to look through.
        let mut capped = queue.len() > self.most;
        queue.truncate(self.most);
        let mut seen = HashSet::new();
        let mut watched = HashMap::new();
        let (mut deleted, mut refused) = (0, 0);
        while let Some(place) = queue.pop_front() {
            let Some(folder) = place.open() else {
                continue;
            };
            if !seen.insert(place.id) {
                continue;
            }
            if let Some(inotify) = &self.inotify {
                match inotify::add_watch(inotify, &place.path, WATCHED) {
                    Ok(wd) => {
                        watched.insert(wd, place.clone());
                    }
                    Err(_) => refused += 1,
                }
            }
            let listing = look_through(&folder);
            deleted += listing
                .marks
                .iter()
                .filter(|name| delete_mark(&folder, name))
                .count();
            let room = self.most.saturating_sub(seen.len() + queue.len());
            capped |= listing.subfolders.len() > room;
            queue.extend(
                listing
                    .subfolders
                    .into_iter()
                    .take(room)
                    .map(|(name, id)| Place {
                        path: place.path.join(name),
                        id,
                    }),
            );
        }
        if let Some(inotify) = &self.inotify {
            for wd in self.folders.keys().filter(|wd| !watched.contains_key(*wd)) {
                let _ = inotify::remove_watch(inotify, *wd);
            }
        }
        self.folders = watched;
        if found == Found::Start {
            self.tell(match &self.unwatched {
                Some(reason) => Report::Unwatched(reason.clone()),
                None => Report::Watching {
                    folders: self.folders.len(),
                    capped,
                    refused,
                },
            });
        }
        if deleted > 0 {
            self.tell(Report::Deleted {
                count: deleted,
                found,
            });
        }
        if refused > 0 || self.inotify.is_none() {
            self.look_again(self.every);
        }
    }

    /// Has the folders looked through again `after` from now, or sooner if that was asked for.
    fn look_again(&mut self, after: Duration) {
        let at = Instant::now() + after;
        self.again = Some(self.again.map_or(at, |again| again.min(at)));
    }

    fn tell(&self, report: Report) {
        let _ = self.reports.send(report);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    /// The zone information Windows writes for a file from the Internet.
    const ZONE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";

    fn mark(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{name}{SUFFIX}"))
    }

    /// Whether anything is at `path`, a link that leads nowhere included.
    fn there(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    /// Saves `name` into `dir` and marks it, as the application does: the file, then its mark.
    fn save_marked(dir: &Path, name: &str) {
        fs::write(dir.join(name), "saved").unwrap();
        fs::write(mark(dir, name), ZONE).unwrap();
    }

    fn delete(dir: &Path, name: &str) -> bool {
        delete_mark(open_folder(CWD, dir).unwrap(), OsStr::new(name))
    }

    /// Waits up to ten seconds for `check` to hold.
    fn until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(Instant::now() < deadline, "{what} did not happen");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A watch as the Supervisor starts one, of at most `most` folders.
    fn watch(roots: &[&Path], most: usize, every: Duration) -> Watch {
        let inotify =
            inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).map_err(|e| e.to_string());
        let roots = roots.iter().map(|p| p.to_path_buf()).collect();
        Watch::spawn(roots, inotify, most, every)
    }

    /// Gathers what `watch` tells into `told` until `check` holds of all of it.
    fn told_until(
        watch: &Watch,
        told: &mut Vec<Report>,
        what: &str,
        check: impl Fn(&[Report]) -> bool,
    ) {
        until(what, || {
            told.extend(watch.reports());
            check(told)
        });
    }

    /// How many Zone marks were reported deleted, found as `found`.
    fn deleted(told: &[Report], found: Found) -> usize {
        told.iter()
            .map(|report| match report {
                Report::Deleted { count, found: f } if *f == found => *count,
                _ => 0,
            })
            .sum()
    }

    /// Saves a file with its mark into `dir` and waits for the mark to go: the watch has taken
    /// every event that came before.
    fn witness(dir: &Path, name: &str) {
        save_marked(dir, name);
        until(&format!("{name}'s mark to go"), || !there(&mark(dir, name)));
    }

    #[test]
    fn a_zone_mark_beside_its_file_is_deleted_and_the_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        save_marked(dir.path(), "photo.jpg");
        assert!(delete(dir.path(), "photo.jpg"));
        assert!(!there(&mark(dir.path(), "photo.jpg")));
        assert_eq!(
            fs::read_to_string(dir.path().join("photo.jpg")).unwrap(),
            "saved"
        );
        assert!(!delete(dir.path(), "photo.jpg"), "nothing more to delete");
    }

    #[test]
    fn a_mark_of_one_kib_is_deleted_and_one_over_it_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut content = ZONE.to_vec();
        content.resize(1024, b' ');
        fs::write(dir.path().join("full.txt"), "saved").unwrap();
        fs::write(mark(dir.path(), "full.txt"), &content).unwrap();
        content.push(b' ');
        fs::write(dir.path().join("over.txt"), "saved").unwrap();
        fs::write(mark(dir.path(), "over.txt"), &content).unwrap();
        assert!(delete(dir.path(), "full.txt"));
        assert!(!delete(dir.path(), "over.txt"));
        assert!(there(&mark(dir.path(), "over.txt")));
    }

    #[test]
    fn a_mark_without_a_regular_file_beside_it_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        // No file.
        fs::write(mark(dir, "gone.txt"), ZONE).unwrap();
        // A folder.
        fs::create_dir(dir.join("album")).unwrap();
        fs::write(mark(dir, "album"), ZONE).unwrap();
        // A link to a regular file.
        fs::write(dir.join("real.txt"), "saved").unwrap();
        symlink("real.txt", dir.join("link.txt")).unwrap();
        fs::write(mark(dir, "link.txt"), ZONE).unwrap();
        for name in ["gone.txt", "album", "link.txt"] {
            assert!(!delete(dir, name), "{name}");
            assert!(there(&mark(dir, name)), "{name}");
        }
    }

    #[test]
    fn a_mark_that_does_not_begin_with_zone_information_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let contents: [(&str, &[u8]); 4] = [
            ("empty.txt", b""),
            ("other.txt", b"[Other]\r\nZoneId=3\r\n"),
            ("spaced.txt", b" [ZoneTransfer]\r\nZoneId=3\r\n"),
            ("lower.txt", b"[zonetransfer]\r\nZoneId=3\r\n"),
        ];
        for (name, content) in contents {
            fs::write(dir.join(name), "saved").unwrap();
            fs::write(mark(dir, name), content).unwrap();
            assert!(!delete(dir, name), "{name}");
            assert!(there(&mark(dir, name)), "{name}");
        }
    }

    #[test]
    fn a_link_named_as_a_mark_is_kept_and_so_is_what_it_leads_to() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        save_marked(elsewhere.path(), "real.txt");
        fs::write(dir.path().join("a.txt"), "saved").unwrap();
        symlink(
            mark(elsewhere.path(), "real.txt"),
            mark(dir.path(), "a.txt"),
        )
        .unwrap();
        assert!(!delete(dir.path(), "a.txt"));
        assert!(there(&mark(dir.path(), "a.txt")));
        assert!(there(&mark(elsewhere.path(), "real.txt")));
    }

    #[test]
    fn a_folder_or_a_pipe_named_as_a_mark_is_kept_and_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        fs::write(dir.join("a.txt"), "saved").unwrap();
        fs::create_dir(mark(dir, "a.txt")).unwrap();
        fs::write(dir.join("b.txt"), "saved").unwrap();
        // Opened, a pipe with no writer would wait for one.
        rustix::fs::mknodat(
            CWD,
            mark(dir, "b.txt"),
            FileType::Fifo,
            Mode::RUSR | Mode::WUSR,
            0,
        )
        .unwrap();
        for name in ["a.txt", "b.txt"] {
            assert!(!delete(dir, name), "{name}");
            assert!(there(&mark(dir, name)), "{name}");
        }
    }

    #[test]
    fn nothing_but_a_mark_beside_its_file_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        // A file that holds zone information is no mark by its name.
        fs::write(dir.join("notes.txt"), ZONE).unwrap();
        assert!(!delete(dir, "notes.txt"));
        assert!(there(&dir.join("notes.txt")));
        // A mark in a folder inside is not reached by a name with a slash, nor any by no name.
        fs::create_dir(dir.join("sub")).unwrap();
        save_marked(&dir.join("sub"), "a.txt");
        fs::write(dir.join(SUFFIX), ZONE).unwrap();
        assert!(!delete(dir, "sub/a.txt"));
        assert!(!delete(dir, ""));
        assert!(there(&mark(&dir.join("sub"), "a.txt")));
        assert!(there(&dir.join(SUFFIX)));
    }

    #[test]
    fn a_mark_names_the_file_before_its_suffix() {
        let name = |entry: &str| marked(OsStr::new(entry)).map(|n| n.to_str().unwrap().to_owned());
        assert_eq!(name("a.txt:Zone.Identifier").as_deref(), Some("a.txt"));
        assert_eq!(name("a:b:Zone.Identifier").as_deref(), Some("a:b"));
        assert_eq!(name(":Zone.Identifier"), None);
        assert_eq!(name("a.txt"), None);
        assert_eq!(name("a.txt:zone.identifier"), None);
        assert_eq!(name("a.txt:Zone.Identifier.txt"), None);
    }

    #[test]
    fn the_folders_are_the_personal_ones_downloads_first_then_the_shared_drives() {
        let base = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(base.path()).unwrap();
        let prefix = base.join("prefix");
        let profile = folders::profile(&prefix);
        fs::create_dir_all(&profile).unwrap();
        let host = base.join("host");
        for name in ["Downloads", "Documents", "Projects"] {
            fs::create_dir_all(host.join(name)).unwrap();
        }
        symlink(host.join("Downloads"), profile.join("Downloads")).unwrap();
        // A folder of the Prefix's own.
        fs::create_dir(profile.join("Desktop")).unwrap();
        symlink(host.join("Documents"), profile.join("Documents")).unwrap();
        // No Pictures, and a Videos that leads nowhere.
        symlink(host.join("gone"), profile.join("Videos")).unwrap();
        let dosdevices = prefix.join("dosdevices");
        fs::create_dir_all(&dosdevices).unwrap();
        symlink(host.join("Projects"), dosdevices.join("d:")).unwrap();
        symlink("/", dosdevices.join("e:")).unwrap();
        symlink(host.join("Downloads"), dosdevices.join("f:")).unwrap();
        // A drive ya-line did not make.
        symlink(host.join("Projects"), dosdevices.join("g:")).unwrap();
        fs::create_dir_all(host.join("Projects/inside")).unwrap();
        symlink(host.join("Projects/inside"), dosdevices.join("h:")).unwrap();
        // A drive that leads to a file.
        fs::write(host.join("notes.txt"), "notes").unwrap();
        symlink(host.join("notes.txt"), dosdevices.join("i:")).unwrap();
        fs::write(folders::record_file(&base), "d\ne\nf\nh\ni\n").unwrap();
        assert_eq!(
            roots(&prefix, &base),
            [
                host.join("Downloads"),
                profile.join("Desktop"),
                host.join("Documents"),
                host.join("Projects"),
                host.join("Projects/inside"),
            ]
        );
    }

    #[test]
    fn the_folders_are_looked_through_as_the_watch_starts() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let deep = root.join("a/b/c");
        fs::create_dir_all(&deep).unwrap();
        save_marked(root, "top.txt");
        save_marked(&deep, "deep.txt");
        fs::write(mark(root, "lonely.txt"), ZONE).unwrap();
        let watch = watch(&[root], MOST_FOLDERS, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the look as it starts", |told| {
            deleted(told, Found::Start) == 2
        });
        assert_eq!(
            told[0],
            Report::Watching {
                folders: 4,
                capped: false,
                refused: 0
            }
        );
        assert!(!there(&mark(root, "top.txt")));
        assert!(!there(&mark(&deep, "deep.txt")));
        assert!(there(&mark(root, "lonely.txt")));
        assert!(there(&root.join("top.txt")) && there(&deep.join("deep.txt")));
    }

    #[test]
    fn a_mark_written_while_watched_is_deleted_whichever_comes_first() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        let watch = watch(&[root], MOST_FOLDERS, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the watch to start", |told| {
            !told.is_empty()
        });
        // The file, then its mark.
        witness(root, "first.txt");
        // The mark, taken while it has no file; then the file.
        fs::write(mark(&sub, "second.txt"), ZONE).unwrap();
        witness(root, "after-second.txt");
        assert!(there(&mark(&sub, "second.txt")));
        fs::write(sub.join("second.txt"), "saved").unwrap();
        until("the mark of a file written after it to go", || {
            !there(&mark(&sub, "second.txt"))
        });
        // The mark, then the file moved into place, as a download ends.
        fs::write(mark(root, "third.txt"), ZONE).unwrap();
        witness(root, "after-third.txt");
        fs::write(root.join("third.part"), "saved").unwrap();
        fs::rename(root.join("third.part"), root.join("third.txt")).unwrap();
        until("the mark of a file moved into place to go", || {
            !there(&mark(root, "third.txt"))
        });
        for file in [
            root.join("first.txt"),
            sub.join("second.txt"),
            root.join("third.txt"),
        ] {
            assert!(there(&file), "{}", file.display());
        }
        told_until(&watch, &mut told, "five deleted as written", |told| {
            deleted(told, Found::Watch) == 5
        });
    }

    #[test]
    fn a_folder_made_while_watched_is_watched_and_one_moved_out_is_not() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let outside = tempfile::tempdir().unwrap();
        let watch = watch(&[root], MOST_FOLDERS, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the watch to start", |told| {
            !told.is_empty()
        });
        let new = root.join("new");
        fs::create_dir(&new).unwrap();
        save_marked(&new, "early.txt");
        // The look again a moment after the folder came finds the mark, and watches the folder.
        told_until(&watch, &mut told, "the look again", |told| {
            deleted(told, Found::Sweep) == 1
        });
        assert!(!there(&mark(&new, "early.txt")));
        witness(&new, "late.txt");
        // Moved out, the folder is let go at the next look again.
        let moved = outside.path().join("new");
        fs::rename(&new, &moved).unwrap();
        let later = root.join("later");
        fs::create_dir(&later).unwrap();
        save_marked(&later, "early.txt");
        told_until(&watch, &mut told, "the next look again", |told| {
            deleted(told, Found::Sweep) == 2
        });
        save_marked(&moved, "outside.txt");
        witness(&later, "late.txt");
        assert!(there(&mark(&moved, "outside.txt")));
    }

    #[test]
    fn hidden_folders_and_links_are_not_looked_into() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let outside = tempfile::tempdir().unwrap();
        let hidden = root.join(".cache");
        fs::create_dir(&hidden).unwrap();
        save_marked(&hidden, "a.txt");
        save_marked(outside.path(), "a.txt");
        symlink(outside.path(), root.join("link")).unwrap();
        let watch = watch(&[root], MOST_FOLDERS, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the watch to start", |told| {
            !told.is_empty()
        });
        assert_eq!(
            told,
            [Report::Watching {
                folders: 1,
                capped: false,
                refused: 0
            }]
        );
        save_marked(&hidden, "b.txt");
        save_marked(outside.path(), "b.txt");
        witness(root, "witness.txt");
        for name in ["a.txt", "b.txt"] {
            assert!(there(&mark(&hidden, name)), "{name}");
            assert!(there(&mark(outside.path(), name)), "{name}");
        }
    }

    #[test]
    fn at_most_the_shallowest_folders_are_looked_through() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        for name in ["a", "b", "c", "a/deep"] {
            fs::create_dir(root.join(name)).unwrap();
            save_marked(&root.join(name), "x.txt");
        }
        save_marked(root, "x.txt");
        let watch = watch(&[root], 3, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the look as it starts", |told| {
            deleted(told, Found::Start) == 3
        });
        assert_eq!(
            told[0],
            Report::Watching {
                folders: 3,
                capped: true,
                refused: 0
            }
        );
        for (name, kept) in [("a", false), ("b", false), ("c", true), ("a/deep", true)] {
            assert_eq!(there(&mark(&root.join(name), "x.txt")), kept, "{name}");
        }
    }

    #[test]
    fn folders_reached_twice_count_once_and_more_than_the_bound_are_left_out() {
        let base = tempfile::tempdir().unwrap();
        let (one, two) = (base.path().join("one"), base.path().join("two"));
        fs::create_dir_all(one.join("inside")).unwrap();
        fs::create_dir(&two).unwrap();
        save_marked(&one.join("inside"), "x.txt");
        save_marked(&two, "x.txt");
        // A root inside another root, as a drive shared from inside Documents.
        let nested = watch(&[&one, &one.join("inside")], MOST_FOLDERS, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&nested, &mut told, "the look as it starts", |told| {
            deleted(told, Found::Start) == 1
        });
        assert_eq!(
            told[0],
            Report::Watching {
                folders: 2,
                capped: false,
                refused: 0
            }
        );
        // More roots than the bound.
        let bounded = watch(&[&two, &one], 1, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&bounded, &mut told, "the look as it starts", |told| {
            deleted(told, Found::Start) == 1
        });
        assert_eq!(
            told[0],
            Report::Watching {
                folders: 1,
                capped: true,
                refused: 0
            }
        );
        assert!(!there(&mark(&two, "x.txt")));
    }

    #[test]
    fn a_mark_the_watch_did_not_see_completed_is_deleted_as_it_stops() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let watch = watch(&[root], MOST_FOLDERS, UNWATCHED_EVERY);
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the watch to start", |told| {
            !told.is_empty()
        });
        fs::write(mark(root, "linked.txt"), ZONE).unwrap();
        witness(root, "first.txt");
        // A file made by a link is not written: the kernel tells of no write to complete the mark.
        fs::write(root.join("other.txt"), "saved").unwrap();
        fs::hard_link(root.join("other.txt"), root.join("linked.txt")).unwrap();
        witness(root, "second.txt");
        assert!(there(&mark(root, "linked.txt")));
        told.extend(watch.stop());
        assert!(!there(&mark(root, "linked.txt")));
        assert_eq!(deleted(&told, Found::End), 1);
    }

    #[test]
    fn without_a_watch_the_folders_are_looked_through_every_while() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let watch = Watch::spawn(
            vec![root.to_path_buf()],
            Err("no watches here".to_owned()),
            MOST_FOLDERS,
            Duration::from_millis(100),
        );
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the watch to start", |told| {
            !told.is_empty()
        });
        assert_eq!(told, [Report::Unwatched("no watches here".to_owned())]);
        save_marked(root, "a.txt");
        told_until(&watch, &mut told, "a look again", |told| {
            deleted(told, Found::Sweep) == 1
        });
        assert!(!there(&mark(root, "a.txt")));
    }

    #[test]
    fn folders_the_kernel_did_not_watch_are_looked_through_every_while() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        // Not the kernel's watch: it watches no folder.
        let not_a_watch = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).unwrap();
        let watch = Watch::spawn(
            vec![root.to_path_buf()],
            Ok(not_a_watch),
            MOST_FOLDERS,
            Duration::from_millis(100),
        );
        let mut told = Vec::new();
        told_until(&watch, &mut told, "the watch to start", |told| {
            !told.is_empty()
        });
        assert_eq!(
            told,
            [Report::Watching {
                folders: 0,
                capped: false,
                refused: 1
            }]
        );
        save_marked(root, "a.txt");
        told_until(&watch, &mut told, "a look again", |told| {
            deleted(told, Found::Sweep) == 1
        });
    }

    #[test]
    fn a_stop_does_not_wait_past_its_limit_for_a_thread_held_back() {
        let (_reports, reports) = mpsc::channel();
        let (ending, ended) = mpsc::channel::<()>();
        let watch = Watch {
            stopping: Arc::new(AtomicBool::new(false)),
            waker: None,
            reports,
            ended,
            limit: Duration::from_millis(100),
            // As a look through a folder that does not answer.
            thread: Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(30));
                drop(ending);
            })),
        };
        let asked = Instant::now();
        assert_eq!(watch.stop(), []);
        assert!(
            asked.elapsed() < Duration::from_secs(5),
            "{:?}",
            asked.elapsed()
        );
    }

    #[test]
    fn a_look_through_a_folder_names_its_marks_and_its_folders_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        for name in ["b", "a", "c", ".hidden"] {
            fs::create_dir(dir.join(name)).unwrap();
        }
        symlink(dir.join("a"), dir.join("link")).unwrap();
        save_marked(dir, "x.txt");
        let listing = look_through(&open_folder(CWD, dir).unwrap());
        let names: Vec<&OsStr> = listing
            .subfolders
            .iter()
            .map(|(n, _)| n.as_os_str())
            .collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(listing.marks, ["x.txt"]);
    }

    /// How many folders the kernel's watch `inotify` watches.
    fn watches(inotify: &OwnedFd) -> usize {
        use std::os::fd::AsRawFd;
        fs::read_to_string(format!("/proc/self/fdinfo/{}", inotify.as_raw_fd()))
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("inotify wd:"))
            .count()
    }

    #[test]
    fn a_folder_no_longer_among_them_loses_its_watch() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("sub")).unwrap();
        let (reports, _) = mpsc::channel();
        let mut watching = Watching {
            roots: vec![root.path().to_path_buf()],
            most: MOST_FOLDERS,
            every: UNWATCHED_EVERY,
            inotify: Some(inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).unwrap()),
            unwatched: None,
            waker: None,
            folders: HashMap::new(),
            again: None,
            reports,
        };
        watching.walk(Found::Start);
        assert_eq!(watches(watching.inotify.as_ref().unwrap()), 2);
        fs::rename(root.path().join("sub"), outside.path().join("sub")).unwrap();
        watching.walk(Found::Sweep);
        assert_eq!(watching.folders.len(), 1);
        assert_eq!(watches(watching.inotify.as_ref().unwrap()), 1);
    }

    /// A watch's thread that runs nothing, with the folder `dir` watched as 1.
    fn taking(dir: &Path) -> Watching {
        let (reports, _) = mpsc::channel();
        Watching {
            roots: Vec::new(),
            most: MOST_FOLDERS,
            every: UNWATCHED_EVERY,
            inotify: None,
            unwatched: None,
            waker: None,
            folders: HashMap::from([(1, Place::of(dir).unwrap())]),
            again: None,
            reports,
        }
    }

    #[test]
    fn each_event_asks_for_what_it_may_complete() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
            save_marked(dir, name);
        }
        let mut watching = taking(dir);
        let name = |name| Some(OsStr::new(name));
        // A file written and closed, or moved in, by its own name or as the mark.
        assert!(watching.take(1, ReadFlags::CLOSE_WRITE, name("a.txt")));
        assert!(watching.take(1, ReadFlags::MOVED_TO, name("b.txt:Zone.Identifier")));
        // A file made, read or moved out, or a folder unknown: nothing.
        assert!(!watching.take(1, ReadFlags::CREATE, name("c.txt")));
        assert!(!watching.take(1, ReadFlags::MOVED_FROM, name("c.txt")));
        assert!(!watching.take(2, ReadFlags::CLOSE_WRITE, name("c.txt")));
        assert!(!watching.take(1, ReadFlags::CLOSE_WRITE, None));
        assert!(there(&mark(dir, "c.txt")));
        assert_eq!(watching.again, None);
        // A folder made, moved in or out, or the folder itself gone or moved: a look again soon.
        for events in [
            ReadFlags::CREATE | ReadFlags::ISDIR,
            ReadFlags::MOVED_FROM | ReadFlags::ISDIR,
            ReadFlags::DELETE_SELF,
            ReadFlags::MOVE_SELF,
        ] {
            watching.again = None;
            assert!(!watching.take(1, events, name("c.txt")), "{events:?}");
            assert!(watching.again.is_some(), "{events:?}");
            assert!(there(&mark(dir, "c.txt")), "{events:?}");
        }
        // Events the kernel dropped.
        watching.again = None;
        assert!(!watching.take(-1, ReadFlags::QUEUE_OVERFLOW, None));
        assert!(
            watching
                .again
                .is_some_and(|at| at <= Instant::now() + SETTLE)
        );
        // Another folder in the place of the one looked through is not taken for it.
        watching.again = None;
        let moved = dir.with_extension("moved");
        fs::rename(dir, &moved).unwrap();
        fs::create_dir(dir).unwrap();
        save_marked(dir, "d.txt");
        assert!(!watching.take(1, ReadFlags::CLOSE_WRITE, name("d.txt")));
        assert!(watching.again.is_some());
        assert!(there(&mark(dir, "d.txt")));
        fs::remove_dir_all(&moved).unwrap();
        // The folder's watch gone: it is let go, and a look again asked for once.
        watching.again = None;
        assert!(!watching.take(2, ReadFlags::IGNORED, None));
        assert_eq!(watching.again, None);
        assert!(!watching.take(1, ReadFlags::IGNORED, None));
        assert!(watching.again.is_some() && watching.folders.is_empty());
    }

    #[test]
    fn without_a_waker_the_thread_looks_whether_to_stop_every_tick() {
        let dir = tempfile::tempdir().unwrap();
        let watching = taking(dir.path());
        let (waited, done) = mpsc::channel();
        std::thread::spawn(move || {
            watching.wait();
            let _ = waited.send(());
        });
        assert!(done.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn a_look_again_asked_for_twice_comes_at_the_sooner() {
        let dir = tempfile::tempdir().unwrap();
        let mut watching = taking(dir.path());
        watching.look_again(Duration::from_secs(60));
        let later = watching.again.unwrap();
        watching.look_again(Duration::from_secs(1));
        let sooner = watching.again.unwrap();
        assert!(sooner < later);
        watching.look_again(Duration::from_secs(60));
        assert_eq!(watching.again, Some(sooner));
    }
}
