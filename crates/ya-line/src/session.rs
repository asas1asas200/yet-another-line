//! A Session (spec, Session and Supervisor): the processes of an Environment's Prefix and the
//! application's windows, and how the application is started, asked to show itself and stopped.
//!
//! Membership is the process table's (`procs::members`): a process belongs to the Session when
//! its environment names exactly this Prefix. Windows are the X display's, attributed to the
//! Session by process id and to the application by process image, and classified by the App
//! profile. Only Structural signals are read (ADR 0006).

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use crate::childenv;
use crate::codes;
use crate::environment::Environment;
use crate::locale::Locale;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::procs::{self, Process, is_wines_own, is_wineserver};
use crate::profile::{Profile, Show, Stop, WindowClass, WindowFacts};
use crate::progress::{Progress, Step};
use crate::x11::{Display, SOON, Window};

/// The lock the live Supervisor of an Environment holds.
pub fn lock_path(paths: &Paths, name: &str) -> PathBuf {
    paths.runtime.join(format!("{name}.lock"))
}

/// The lock the live Supervisor of an Environment also holds in the Environment's directory, so
/// that a command whose runtime directory is another (one run without `XDG_RUNTIME_DIR`) still
/// finds the Environment supervised.
pub fn environment_lock_path(paths: &Paths, name: &str) -> PathBuf {
    paths.environment(name).join(".supervisor.lock")
}

/// Whether a Supervisor of the Environment is alive: its lock is held.
pub fn supervised(paths: &Paths, name: &str) -> bool {
    crate::environment::lock_held(&environment_lock_path(paths, name))
}

/// Whether the Session of `prefix` has a program, and not only what Wine keeps of it for some
/// seconds once the last one has ended. One whose processes cannot be told is taken to have one.
pub fn runs(prefix: &Path) -> bool {
    !procs::look(prefix).is_ok_and(|members| members.iter().all(is_wines_own))
}

/// How long [`await_end`] waits: the wine server stays three seconds for a next program, and then
/// gives Wine's own programs two more to end.
const LINGER_TIME: Duration = Duration::from_secs(10);

/// Waits for a Session whose last program has ended, as after its user quit the application, to end
/// whole: what Wine keeps of it goes within seconds, and its Supervisor lets go of the Environment
/// then. Returns at once when nothing is left, and when a program runs, which ends only when it is
/// stopped.
pub fn await_end(paths: &Paths, environment: &Environment, out: &mut Out) {
    let prefix = environment.prefix();
    if procs::members(&prefix).is_empty() || runs(&prefix) {
        return;
    }
    Progress::new(Step::Wait, 0).set(0, out);
    wait_within(&prefix, LINGER_TIME, |members| match members {
        [] => !supervised(paths, &environment.name),
        left => !left.iter().all(is_wines_own),
    });
}

/// The control socket of an Environment's Supervisor.
pub fn socket_path(paths: &Paths, name: &str) -> PathBuf {
    paths.runtime.join(format!("{name}.sock"))
}

/// The directory of an Environment's session logs.
pub fn log_dir(paths: &Paths, name: &str) -> PathBuf {
    paths.logs().join(name)
}

/// The application's mapped windows, counted by class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Windows {
    /// Main windows.
    pub main: usize,
    /// Popups.
    pub popup: usize,
    /// Shadow windows.
    pub shadow: usize,
    /// Anything else: dialogs, menus.
    pub other: usize,
}

impl Windows {
    /// Counts the mapped windows of the display that belong to the Session's members and to
    /// the application's own processes (Wine's helper programs in the same Prefix make windows
    /// too), each in the class the profile gives it.
    pub fn count(
        display: &Display,
        members: &[Process],
        profile: &Profile,
    ) -> Result<Self, String> {
        let mut counts = Self::default();
        for (_, class) in classified(display, members, profile, true)? {
            match class {
                WindowClass::Main => counts.main += 1,
                WindowClass::Popup => counts.popup += 1,
                WindowClass::Shadow => counts.shadow += 1,
                WindowClass::Other => counts.other += 1,
            }
        }
        Ok(counts)
    }
}

/// The application's mapped main windows, the ones [`Windows::count`] counts as such.
pub fn main_windows(
    display: &Display,
    members: &[Process],
    profile: &Profile,
) -> Result<Vec<u32>, String> {
    Ok(classified(display, members, profile, true)?
        .into_iter()
        .filter(|(_, class)| *class == WindowClass::Main)
        .map(|(window, _)| window)
        .collect())
}

/// The application's main windows, mapped or not: a window manager may keep one the application
/// asked to show from being mapped, as i3 does with a window it opens on a workspace not shown.
pub fn main_windows_mapped_or_not(
    display: &Display,
    members: &[Process],
    profile: &Profile,
) -> Result<Vec<u32>, String> {
    Ok(classified(display, members, profile, false)?
        .into_iter()
        .filter(|(_, class)| *class == WindowClass::Main)
        .map(|(window, _)| window)
        .collect())
}

/// The application's windows, the mapped ones only when `mapped`, each with the class the
/// profile gives it.
fn classified(
    display: &Display,
    members: &[Process],
    profile: &Profile,
    mapped: bool,
) -> Result<Vec<(u32, WindowClass)>, String> {
    let pids: HashSet<u32> = members.iter().map(|p| p.pid).collect();
    let mut application: HashMap<u32, Option<String>> = HashMap::new();
    let mut windows = Vec::new();
    for window in display.windows()? {
        if (mapped && !window.mapped) || !pids.contains(&window.pid) {
            continue;
        }
        let image = application.entry(window.pid).or_insert_with(|| {
            procs::image(window.pid).filter(|image| profile.is_application_image(image))
        });
        let Some(image) = image.clone() else {
            continue;
        };
        let facts = WindowFacts {
            override_redirect: window.override_redirect,
            transient: window.transient,
            width: window.width,
            height: window.height,
            image: Some(image),
        };
        windows.push((window.id, profile.classify(&facts)));
    }
    Ok(windows)
}

/// How long a launch tries for the Environment's Provisioning lock before it gives up.
const LAUNCH_LOCK_TIME: Duration = Duration::from_secs(1);

/// Holds the Environment's Provisioning lock for the moment the application starts: a Provisioning
/// or a reset that holds it changes the Environment now, and the application does not start under
/// it; one that takes it after finds the application's first program running and leaves the
/// Environment alone (`provision.rs`, `reset.rs`). A `ya-line start` lets go of the lock before it
/// asks its Supervisor to start the application, so only a Provisioning that came in between holds
/// it.
fn hold_environment(environment: &Environment) -> Result<std::fs::File, Failure> {
    let busy = |why: String| Failure::new(codes::SESSION_ENVIRONMENT_BUSY, why);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(environment.provision_lock())
        .map_err(|e| busy(format!("the Environment's lock: {}", e.kind())))?;
    let deadline = Instant::now() + LAUNCH_LOCK_TIME;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(busy(
                    "a Provisioning or a reset is changing the Environment".into(),
                ));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(busy(format!("the Environment's lock: {}", e.kind())));
            }
        }
    }
}

/// Starts the application's entry point under the Runtime's Wine, with the clean child
/// environment in the Session's `locale` and `extra`, which Wine's processes alone get
/// (the input method's), and no standard streams: its output is not the Session's log,
/// which holds Structural signals only. It starts only while it holds the Environment
/// ([`hold_environment`]); once started, its first program is in the process table, where a
/// Provisioning or a reset looks. The caller reaps the returned process. A failure names no path:
/// it goes into the session log.
pub fn launch(
    wine: &Path,
    environment: &Environment,
    profile: &Profile,
    locale: &Locale,
    extra: &[(&'static str, OsString)],
) -> Result<Child, Failure> {
    let _held = hold_environment(environment)?;
    // Wine's processes keep their caches there (`childenv::CACHE`); a driver that does not make
    // its folder itself finds it.
    let _ = std::fs::create_dir_all(environment.dir.join(childenv::CACHE));
    let entry = environment.entry(profile).ok_or_else(|| {
        Failure::new(
            codes::SESSION_START_FAILED,
            format!("the entry point {} is not installed", profile.entry.path),
        )
    })?;
    let mut command = childenv::wine_command(wine, &environment.prefix(), locale, "");
    command
        .envs(extra.iter().map(|(name, value)| (name, value)))
        .arg(&entry)
        .args(&profile.entry.arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // It starts where its program is, as a Windows shortcut would start it.
    if let Some(dir) = entry.parent() {
        command.current_dir(dir);
    }
    command.spawn().map_err(|e| {
        Failure::new(
            codes::SESSION_START_FAILED,
            format!("the Runtime's Wine could not be started: {}", e.kind()),
        )
    })
}

/// How long a read of the application's version through the wine server may take.
const VERSION_TIME: Duration = Duration::from_secs(10);

/// The installed application's version as the wine server of a running Session holds it, which
/// the Prefix's registry files show only once the server writes them out: an application that
/// updates itself as it starts, as LINE does, changes it in the server first. Wine's own
/// `reg query` asks for it, from outside the application's processes (ADR 0002), in the Session's
/// `locale`, marked as ya-line's own so that it is never taken for a member of the Session; its
/// answer goes to an anonymous file, and it runs in a process group of its own that is ended whole
/// when it does not answer in time. `None` when the value is not there. A failure says what failed
/// in words of its own, without a path: it goes into the session log.
pub fn read_version(
    wine: &Path,
    prefix: &Path,
    locale: &Locale,
    probe: &crate::profile::VersionProbe,
) -> Result<Option<String>, String> {
    use std::io::{Read, Seek};
    use std::os::unix::process::CommandExt;

    let answer: std::fs::File =
        rustix::fs::memfd_create("ya-line-version", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|e| format!("no file for the answer: {}", e.kind()))?
            .into();
    let mut command = childenv::wine_command(wine, prefix, locale, "");
    command
        .args(["reg", "query"])
        .arg(format!("HKCU\\{}", probe.registry_key))
        .args(["/v", &probe.registry_value])
        .env(procs::PROVISIONING_MARK, "1")
        .stdout(
            answer
                .try_clone()
                .map_err(|e| format!("no file for the answer: {}", e.kind()))?,
        )
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Wine could not be started: {}", e.kind()))?;
    let deadline = Instant::now() + VERSION_TIME;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) | Err(_) => {
                if let Some(group) = Pid::from_raw(child.id() as i32) {
                    let _ = rustix::process::kill_process_group(group, Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "reg query did not answer within {} seconds",
                    VERSION_TIME.as_secs()
                ));
            }
        }
    };
    let mut answer = answer;
    let mut text = String::new();
    answer
        .rewind()
        .map_err(|e| format!("the answer could not be read: {}", e.kind()))?;
    let _ = answer.take(64 * 1024).read_to_string(&mut text);
    match status.code() {
        Some(0) => Ok(value_in_answer(&text, &probe.registry_value)),
        // `reg query` fails with 1 when the key or the value is not there.
        Some(1) => Ok(None),
        _ => Err(format!("reg query failed ({status})")),
    }
}

/// The data of the text value `name` in what `reg query` printed: a line of the value's name,
/// its type and its data, apart by spaces. Empty data is no value.
fn value_in_answer(answer: &str, name: &str) -> Option<String> {
    answer.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.get(name.len()..)?;
        if !line[..name.len()].eq_ignore_ascii_case(name) || !rest.starts_with([' ', '\t']) {
            return None;
        }
        let rest = rest.trim_start();
        let data = rest
            .strip_prefix("REG_SZ")
            .or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))?;
        if !data.is_empty() && !data.starts_with([' ', '\t']) {
            return None;
        }
        Some(data.trim().to_owned()).filter(|v| !v.is_empty())
    })
}

/// How the running application was asked to show its window.
#[derive(Debug)]
pub enum Asked {
    /// By a program ya-line started, as a second start of the application.
    Program(Child),
    /// By a double click on its tray icon.
    Clicked,
}

/// Asks the running application to show its window, the way its profile says. A double click
/// goes to the tray icon of one of `members`, the Prefix's processes, on `display`; a start goes
/// in the Session's `locale`.
pub fn ask_to_show(
    wine: &Path,
    environment: &Environment,
    profile: &Profile,
    display: Option<&Display>,
    members: &[u32],
    locale: &Locale,
    extra: &[(&'static str, OsString)],
) -> Result<Asked, Failure> {
    match profile.show {
        Show::StartAgain => launch(wine, environment, profile, locale, extra).map(Asked::Program),
        Show::TrayDoubleClick => {
            let failed = |reason: String| Failure::new(codes::SESSION_SHOW_FAILED, reason);
            let display = display.ok_or_else(|| failed("there is no X display".into()))?;
            let icons = display.tray_icons(members).map_err(failed)?;
            let icon = icons
                .first()
                .ok_or_else(|| failed("the application's tray icon is in no tray".into()))?;
            display.double_click(icon).map_err(failed)?;
            Ok(Asked::Clicked)
        }
    }
}

/// The levels of `stop`, from the gentlest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The windows of the programs the App profile has closed first (`[stop]`) are asked to close,
    /// as their close buttons would, the confirmation they ask for is confirmed, and they are given
    /// a moment for what they do then: a call plug-in hangs up, which tells the other side.
    Close,
    /// A Windows-style end of session: every program is asked to end, as when Windows shuts
    /// down, and Wine's own programs follow once the last one has gone.
    EndSession,
    /// The wine server is ended, which writes the registry out, and then every Wine program it
    /// served.
    Wineserver,
    /// Every process of the Prefix is killed.
    Force,
}

impl Level {
    /// Every level, gentlest first.
    pub const ALL: [Level; 4] = [
        Level::Close,
        Level::EndSession,
        Level::Wineserver,
        Level::Force,
    ];

    /// The level's name in records.
    pub fn name(self) -> &'static str {
        match self {
            Level::Close => "close",
            Level::EndSession => "end-session",
            Level::Wineserver => "wineserver",
            Level::Force => "force",
        }
    }
}

/// How long each level of `stop` may take before the next is tried.
const CLOSE_TIME: Duration = Duration::from_secs(5);
const END_SESSION_TIME: Duration = Duration::from_secs(30);
const WINESERVER_TIME: Duration = Duration::from_secs(10);
const FORCE_TIME: Duration = Duration::from_secs(5);
/// How long Wine's programs may take to end after their wine server has.
const SERVER_FOLLOWERS_TIME: Duration = Duration::from_secs(2);

/// Waits until no process of the Session remains, or the time is up.
fn ended_within(prefix: &Path, time: Duration) -> bool {
    wait_within(prefix, time, |members| members.is_empty())
}

/// The processes of the Session for a stop, which cannot go on without knowing them.
fn members_to_stop(prefix: &Path) -> Result<Vec<Process>, Failure> {
    procs::look(prefix).map_err(|e| {
        Failure::new(
            codes::SESSION_STOP_FAILED,
            format!("the process table cannot be read: {e}"),
        )
    })
}

/// Waits until `done` holds for the processes of the Session, or the time is up; says whether
/// it held.
fn wait_within(prefix: &Path, time: Duration, done: impl Fn(&[Process]) -> bool) -> bool {
    let deadline = Instant::now() + time;
    loop {
        if procs::look(prefix).is_ok_and(|members| done(&members)) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Sends a signal to each process that is still a member of the Session. Each is held by a
/// process file descriptor while it is checked, so that a process id the system gave to another
/// program meanwhile is never signalled.
fn signal_members(prefix: &Path, processes: &[Process], signal: Signal) {
    for process in processes {
        let Some(pid) = Pid::from_raw(process.pid as i32) else {
            continue;
        };
        let Ok(held) = pidfd_open(pid, PidfdFlags::empty()) else {
            continue;
        };
        if procs::members(prefix).iter().any(|m| m.pid == process.pid) {
            let _ = pidfd_send_signal(&held, signal);
        }
    }
}

/// The windows a stop asks to close before it ends anything, of the display's `windows`: those the
/// window manager manages, as a window whose close button a person could press (one that bypasses
/// it, as a Shadow window or a menu does, has none, and no one sees Wine's 1-by-1 helper windows),
/// made by a process of `members` whose image (`image` tells it) is one `rules` closes first, and
/// that the application shows: mapped, or minimized, which the window manager keeps iconic
/// (`iconic` tells it), as a window the user minimized during a call is on a desktop that
/// minimizes. A window the application hid is neither.
fn to_close_first(
    windows: &[Window],
    members: &[Process],
    rules: &Stop,
    image: impl Fn(u32) -> Option<String>,
    iconic: impl Fn(u32) -> bool,
) -> Vec<Window> {
    let pids: HashSet<u32> = members.iter().map(|p| p.pid).collect();
    let mut closes: HashMap<u32, bool> = HashMap::new();
    windows
        .iter()
        .filter(|w| !w.override_redirect && w.width.min(w.height) >= 2 && pids.contains(&w.pid))
        .filter(|w| {
            *closes
                .entry(w.pid)
                .or_insert_with(|| image(w.pid).is_some_and(|i| rules.closes_first(&i)))
        })
        .filter(|w| w.mapped || iconic(w.id))
        .copied()
        .collect()
}

/// What the close level does on the X display, and sees of it and of the Session's processes while
/// it waits: a trait, so that the wait is tested without a display.
trait Closing {
    /// The display's windows now.
    fn windows(&self) -> Vec<Window>;
    /// Whether the window manager keeps `window` iconic: minimized.
    fn iconic(&self, window: u32) -> bool;
    /// Whether the keyboard's input focus is in `window`.
    fn focused(&self, window: u32) -> bool;
    /// Asks the window manager to activate `window`, which gives it the focus.
    fn activate(&self, window: u32);
    /// Presses Return in `window` while the focus is in it, and only then; whether it did.
    fn press_return(&self, window: u32) -> bool;
    /// Whether one of the processes `pids` still runs in the Session.
    fn running(&self, pids: &HashSet<u32>) -> bool;
}

/// The close level on the X display `DISPLAY` names, for the Session of `prefix`.
struct OnDisplay<'a> {
    display: Display,
    prefix: &'a Path,
}

impl Closing for OnDisplay<'_> {
    fn windows(&self) -> Vec<Window> {
        self.display.windows().unwrap_or_default()
    }

    fn iconic(&self, window: u32) -> bool {
        self.display.iconic(window)
    }

    fn focused(&self, window: u32) -> bool {
        self.display.focused(window)
    }

    fn activate(&self, window: u32) {
        let _ = self.display.activate(window);
    }

    fn press_return(&self, window: u32) -> bool {
        self.display.press_return(window).unwrap_or(false)
    }

    fn running(&self, pids: &HashSet<u32>) -> bool {
        procs::members(self.prefix)
            .iter()
            .any(|m| pids.contains(&m.pid))
    }
}

/// How long the close level's parts may take.
#[derive(Debug, Clone, Copy)]
struct Times {
    /// The whole level, at most.
    limit: Duration,
    /// How long after the close request a confirmation is looked for.
    confirm: Duration,
    /// How long the level waits once the windows asked have gone, for what their program does then
    /// to leave it, as a call plug-in's hang-up leaves for the other side.
    grace: Duration,
    /// How often it looks.
    look: Duration,
}

const TIMES: Times = Times {
    limit: CLOSE_TIME,
    confirm: Duration::from_secs(2),
    grace: Duration::from_secs(2),
    look: Duration::from_millis(100),
};

/// What came of asking windows to close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Closed {
    /// The confirmations it pressed Return in.
    confirmed: usize,
    /// The windows asked that still showed as the level ended.
    left: usize,
}

/// The confirmations a program asks for, of `windows`: those it made since it was asked to close
/// its windows (not in `before`), shown and managed, as a dialog is, and more than one of Wine's
/// 1-by-1 helper windows, that belong to a window asked (`WM_TRANSIENT_FOR`, of `asked`), made by
/// the process that made that window.
fn confirmations(windows: &[Window], before: &HashSet<u32>, asked: &[Window]) -> Vec<u32> {
    windows
        .iter()
        .filter(|w| {
            w.mapped
                && !w.override_redirect
                && w.width.min(w.height) >= 2
                && !before.contains(&w.id)
        })
        .filter(|w| {
            asked
                .iter()
                .any(|a| w.owner == Some(a.id) && w.pid == a.pid)
        })
        .map(|w| w.id)
        .collect()
}

/// Waits for the windows `asked` to go, once they were asked to close. A program that confirms
/// first (`confirm`) gets Return pressed in each confirmation it shows within `times.confirm`, its
/// default button, once the confirmation has the focus: it is activated when it has not. Once no
/// window asked shows, the level waits `times.grace` more, for what the program does then to leave
/// it, unless the program has ended; it waits `times.limit` in all at most. `before` are the
/// windows that were there before the request.
fn await_closing(
    screen: &dyn Closing,
    asked: &[Window],
    before: &HashSet<u32>,
    confirm: bool,
    times: Times,
) -> Closed {
    let start = Instant::now();
    let programs: HashSet<u32> = asked.iter().map(|w| w.pid).collect();
    let mut found: HashSet<u32> = HashSet::new();
    let mut activated: HashSet<u32> = HashSet::new();
    let mut pressed: HashSet<u32> = HashSet::new();
    let mut gone_since: Option<Instant> = None;
    loop {
        let windows = screen.windows();
        if confirm {
            for dialog in confirmations(&windows, before, asked) {
                if start.elapsed() <= times.confirm {
                    found.insert(dialog);
                }
                if !found.contains(&dialog) || pressed.contains(&dialog) {
                    continue;
                }
                if screen.focused(dialog) {
                    if screen.press_return(dialog) {
                        pressed.insert(dialog);
                    }
                } else if activated.insert(dialog) {
                    screen.activate(dialog);
                }
            }
        }
        let left = asked
            .iter()
            .filter(|a| {
                windows
                    .iter()
                    .any(|w| w.id == a.id && (w.mapped || screen.iconic(w.id)))
            })
            .count();
        let closed = Closed {
            confirmed: pressed.len(),
            left,
        };
        if left == 0 {
            let since = *gone_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= times.grace || !screen.running(&programs) {
                return closed;
            }
        } else {
            gone_since = None;
        }
        if start.elapsed() >= times.limit {
            return closed;
        }
        std::thread::sleep(times.look);
    }
}

/// Asks the windows of the programs `rules` closes first to close, as their close buttons would,
/// presses Return in the confirmations they ask for when `rules` says they do, and waits for the
/// windows to go, then a moment more for what the programs do then to leave, at most
/// [`CLOSE_TIME`] in all: a call plug-in that hangs up tells the other side, which it cannot once
/// it has been ended. Says whether it asked a window. Without an X display (`DISPLAY`) that
/// answers, or without such a window, nothing is asked and nothing waited for. `report` hears of
/// the level once there is a window to ask, and of what came of it.
fn close_first(
    prefix: &Path,
    members: &[Process],
    rules: &Stop,
    report: &mut dyn FnMut(Report),
) -> bool {
    if rules.close_first.is_empty() {
        return false;
    }
    let Ok(display) = Display::open_within(SOON) else {
        return false;
    };
    let windows = display.windows().unwrap_or_default();
    let asked = to_close_first(&windows, members, rules, procs::image, |window| {
        display.iconic(window)
    });
    if asked.is_empty() {
        return false;
    }
    report(Report::Trying(Level::Close, members.len()));
    for window in &asked {
        let _ = display.close(window.id);
    }
    let before: HashSet<u32> = windows.iter().map(|w| w.id).collect();
    let screen = OnDisplay { display, prefix };
    let closed = await_closing(&screen, &asked, &before, rules.confirm, TIMES);
    report(Report::Asked {
        windows: asked.len(),
        confirmed: closed.confirmed,
        left: closed.left,
    });
    true
}

/// What `stop` tells as it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    /// A level begins, with how many processes the Session has then.
    Trying(Level, usize),
    /// The close level is over: how many windows it asked to close, how many confirmations it
    /// pressed Return in, and how many of the windows asked still showed as it went on.
    Asked {
        windows: usize,
        confirmed: usize,
        left: usize,
    },
}

/// Has `wineboot` end the Session as Windows ends one when it shuts down, within `limit`; whether
/// nothing of the Session is left. `wineboot` asks each program that has a window, waits for it to
/// end, and ends with status 0 once all have, or with 1 when one refuses, as one that asks its user
/// about unsaved work: that one, and a program without a window, may still end within the limit. A
/// `wineboot` that ended any other way, or could not be started, has not asked them, and there is
/// nothing to wait for. The wine server would stay some seconds more for a next program, and Wine's
/// own programs with it: once nothing else is left, they are ended.
fn end_session(
    wine: &Path,
    prefix: &Path,
    locale: &Locale,
    limit: Duration,
) -> Result<bool, Failure> {
    let mut command = childenv::wine_command(wine, prefix, locale, "");
    // Without `--shutdown`, `wineboot` goes on once every program has ended, as when Windows
    // starts again: with the programs that start with Windows.
    command
        .args(["wineboot", "--end-session", "--shutdown"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut wineboot) = command.spawn() else {
        return Ok(false);
    };
    let deadline = Instant::now() + limit;
    let ended = loop {
        let status = wineboot.try_wait().ok().flatten();
        let members = match members_to_stop(prefix) {
            Ok(members) => members,
            Err(failure) => break Err(failure),
        };
        if !members.iter().any(is_wineserver) {
            // Wine's programs end with their server, a moment after it.
            break Ok(ended_within(prefix, SERVER_FOLLOWERS_TIME));
        }
        match status.map(|status| status.code()) {
            Some(Some(0)) if members.iter().all(is_wines_own) => break end_wineserver(prefix),
            None | Some(Some(0 | 1)) if Instant::now() < deadline => {}
            _ => break Ok(false),
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let _ = wineboot.kill();
    let _ = wineboot.wait();
    ended
}

/// Ends the wine server, and then the programs it served; whether nothing of the Session is left.
/// A wine server writes the registry out and ends on SIGTERM, whichever Runtime started it. The
/// programs it served do not always end with it: one that waits inside its own process, as Wine
/// 11's do, does not notice that its server has gone. With the registry written, they are killed.
fn end_wineserver(prefix: &Path) -> Result<bool, Failure> {
    let servers: Vec<Process> = members_to_stop(prefix)?
        .into_iter()
        .filter(is_wineserver)
        .collect();
    signal_members(prefix, &servers, Signal::TERM);
    let server_gone = wait_within(prefix, WINESERVER_TIME, |members| {
        !members.iter().any(is_wineserver)
    });
    if !server_gone {
        return Ok(false);
    }
    signal_members(prefix, &members_to_stop(prefix)?, Signal::KILL);
    Ok(ended_within(prefix, SERVER_FOLLOWERS_TIME))
}

/// Ends the Session by the gentlest level that works, each with its time limit: the windows of the
/// programs `rules` closes first asked to close, their confirmations confirmed when `rules` says
/// they ask for one, with a moment for what they do then, then an end of session through
/// `wineboot`, in the Session's `locale`, then ending the wine server and the programs it served,
/// then killing what is left. `wine` is the Runtime's loader; without one, or without a wine server
/// running, the end of session is skipped, and without a wine server, which carries a program's
/// requests, so are the windows' close requests. `report` hears of each level as it begins, with
/// how many processes the Session has then, and of what came of the close requests. Returns the
/// level that ended the Session, or `None` when nothing ran. Processes that are not the Session's,
/// such as Provisioning's, are not touched.
pub fn stop(
    wine: Option<&Path>,
    prefix: &Path,
    locale: &Locale,
    rules: &Stop,
    report: &mut dyn FnMut(Report),
) -> Result<Option<Level>, Failure> {
    let members = members_to_stop(prefix)?;
    if members.is_empty() {
        return Ok(None);
    }
    if members.iter().any(is_wineserver)
        && close_first(prefix, &members, rules, report)
        && members_to_stop(prefix)?.is_empty()
    {
        return Ok(Some(Level::Close));
    }
    let members = members_to_stop(prefix)?;
    if let (Some(wine), true) = (wine, members.iter().any(is_wineserver)) {
        report(Report::Trying(Level::EndSession, members.len()));
        if end_session(wine, prefix, locale, END_SESSION_TIME)? {
            return Ok(Some(Level::EndSession));
        }
    }
    let members = members_to_stop(prefix)?;
    if members.iter().any(is_wineserver) {
        report(Report::Trying(Level::Wineserver, members.len()));
        if end_wineserver(prefix)? {
            return Ok(Some(Level::Wineserver));
        }
    }
    report(Report::Trying(Level::Force, members_to_stop(prefix)?.len()));
    // Again for whatever starts meanwhile, until nothing is left or the time is up.
    let deadline = Instant::now() + FORCE_TIME;
    loop {
        let left = members_to_stop(prefix)?;
        if left.is_empty() {
            return Ok(Some(Level::Force));
        }
        if Instant::now() >= deadline {
            return Err(Failure::new(
                codes::SESSION_STOP_FAILED,
                format!("{} processes of the Session are still running", left.len()),
            ));
        }
        signal_members(prefix, &left, Signal::KILL);
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::{Level, Report, value_in_answer};
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::io::Read as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::process::CommandExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use crate::locale::Locale;
    use crate::procs::Process;
    use crate::profile::{Profile, Stop};
    use crate::x11::Window;

    /// A window of the process `pid`, 318 by 575 as LineCall's call window.
    fn window(id: u32, pid: u32, mapped: bool, override_redirect: bool) -> Window {
        Window {
            id,
            pid,
            override_redirect,
            transient: false,
            owner: None,
            mapped,
            x: 0,
            y: 0,
            width: 318,
            height: 575,
        }
    }

    fn member(pid: u32) -> Process {
        Process {
            pid,
            comm: "wine-preloader".into(),
            provisioning: false,
        }
    }

    /// The windows a stop asks to close first: those whose close button a person could press, of
    /// the programs the profile names, in the Session.
    #[test]
    fn the_windows_closed_first_are_the_managed_shown_ones_of_the_programs_named() {
        let rules = Profile::built_in("line").unwrap().stop;
        let images: HashMap<u32, &str> = [
            (10, r"C:\users\user\AppData\Local\LINE\bin\LINE.exe"),
            (11, r"C:\users\user\AppData\Local\LINE\bin\LineCall.exe"),
            (12, r"c:\users\user\appdata\local\line\bin\linecall.exe"),
            (13, r"C:\windows\system32\explorer.exe"),
            // Another Prefix's call plug-in.
            (99, r"C:\users\user\AppData\Local\LINE\bin\LineCall.exe"),
        ]
        .into_iter()
        .collect();
        let image = |pid: u32| images.get(&pid).map(|i| (*i).to_owned());
        let members: Vec<Process> = [10, 11, 12, 13].into_iter().map(member).collect();
        let mut dialog = window(7, 11, true, false);
        dialog.transient = true;
        let mut helper = window(9, 11, true, false);
        (helper.width, helper.height) = (1, 1);
        let windows = [
            // The call window, and a dialog of the call plug-in's, which have close buttons.
            window(1, 11, true, false),
            dialog,
            // Its Shadow windows and menus bypass the window manager: no close button.
            window(2, 11, true, true),
            // A window it hid, and one the user minimized, which the window manager keeps iconic.
            window(3, 11, false, false),
            window(10, 11, false, false),
            // A 1-by-1 helper window of Wine's, which no one sees.
            helper,
            // LINE's main window, shown and minimized, Wine's own program's window, and another
            // Prefix's call window.
            window(4, 10, true, false),
            window(11, 10, false, false),
            window(5, 13, true, false),
            window(6, 99, true, false),
            // A second process of the plug-in, its name in another case.
            window(8, 12, true, false),
        ];
        let iconic = |window: u32| window == 10 || window == 11;
        let ids = |rules: &Stop| -> Vec<u32> {
            super::to_close_first(&windows, &members, rules, image, iconic)
                .iter()
                .map(|w| w.id)
                .collect()
        };
        assert_eq!(ids(&rules), [1, 7, 10, 8]);
        // A profile that names no such program has none closed first.
        assert!(ids(&Stop::default()).is_empty());
        // The image of each process is asked once, however many windows it has, and the window
        // manager is asked only of the program's windows that are not mapped.
        let asked = std::cell::RefCell::new(Vec::new());
        let counted = |pid: u32| {
            asked.borrow_mut().push(pid);
            image(pid)
        };
        let looked = std::cell::RefCell::new(Vec::new());
        let looked_at = |window: u32| {
            looked.borrow_mut().push(window);
            iconic(window)
        };
        super::to_close_first(&windows, &members, &rules, counted, looked_at);
        let mut asked = asked.into_inner();
        asked.sort_unstable();
        assert_eq!(asked, [10, 11, 12, 13]);
        assert_eq!(looked.into_inner(), [3, 10]);
    }

    /// A display and a Session as a test scripts them: the windows each look sees, by the time
    /// since the close request, and what the close level does.
    struct Scripted {
        start: Instant,
        /// From each time on, the windows a look sees, the latest first that has begun.
        scenes: Vec<(Duration, Vec<Window>)>,
        /// The window that has the focus, from each time on, and from activation.
        focus: std::cell::RefCell<Option<u32>>,
        /// Whether an activated window gets the focus.
        activation_focuses: bool,
        /// From when the programs have ended, if they do.
        ends_at: Option<Duration>,
        activated: std::cell::RefCell<Vec<u32>>,
        pressed: std::cell::RefCell<Vec<(u32, Duration)>>,
    }

    impl Scripted {
        fn new(scenes: Vec<(Duration, Vec<Window>)>) -> Self {
            Self {
                start: Instant::now(),
                scenes,
                focus: std::cell::RefCell::new(None),
                activation_focuses: true,
                ends_at: None,
                activated: std::cell::RefCell::new(Vec::new()),
                pressed: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl super::Closing for Scripted {
        fn windows(&self) -> Vec<Window> {
            let now = self.start.elapsed();
            self.scenes
                .iter()
                .rev()
                .find(|(from, _)| *from <= now)
                .map(|(_, windows)| windows.clone())
                .unwrap_or_default()
        }

        fn iconic(&self, _window: u32) -> bool {
            false
        }

        fn focused(&self, window: u32) -> bool {
            *self.focus.borrow() == Some(window)
        }

        fn activate(&self, window: u32) {
            self.activated.borrow_mut().push(window);
            if self.activation_focuses {
                *self.focus.borrow_mut() = Some(window);
            }
        }

        fn press_return(&self, window: u32) -> bool {
            if !self.focused(window) {
                return false;
            }
            self.pressed
                .borrow_mut()
                .push((window, self.start.elapsed()));
            true
        }

        fn running(&self, _pids: &HashSet<u32>) -> bool {
            self.ends_at.is_none_or(|at| self.start.elapsed() < at)
        }
    }

    /// Short times, so that each case takes well under a second.
    const QUICK: super::Times = super::Times {
        limit: Duration::from_millis(900),
        confirm: Duration::from_millis(300),
        grace: Duration::from_millis(200),
        look: Duration::from_millis(10),
    };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The call window, 1, of LineCall, 11, and a confirmation, 2, of the same process that
    /// belongs to it.
    fn call_and_confirmation() -> (Window, Window) {
        let call = window(1, 11, true, false);
        let mut dialog = window(2, 11, true, false);
        dialog.transient = true;
        dialog.owner = Some(1);
        (dialog.width, dialog.height) = (280, 128);
        (call, dialog)
    }

    /// LineCall's way: asked to close, its call window stays and a confirmation shows; Return in
    /// it, which has the focus, ends the call, and both windows go. The level then waits its grace,
    /// and no longer: the program runs on.
    #[test]
    fn a_confirmation_that_has_the_focus_is_confirmed_and_the_grace_follows_the_windows() {
        let (call, dialog) = call_and_confirmation();
        // The windows go once Return was pressed: the script does not follow the press, so it
        // lets them go a moment after the confirmation came.
        let screen = Scripted::new(vec![
            (ms(0), vec![call]),
            (ms(50), vec![call, dialog]),
            (ms(150), vec![]),
        ]);
        *screen.focus.borrow_mut() = Some(dialog.id);
        let before = HashSet::from([call.id]);
        let started = Instant::now();
        let closed = super::await_closing(&screen, &[call], &before, true, QUICK);
        let took = started.elapsed();
        assert_eq!(
            closed,
            super::Closed {
                confirmed: 1,
                left: 0
            }
        );
        let pressed = screen.pressed.borrow();
        assert_eq!(pressed.len(), 1, "{pressed:?}");
        assert_eq!(pressed[0].0, dialog.id);
        assert!(screen.activated.borrow().is_empty(), "it had the focus");
        // Gone at 150 ms, then the grace of 200: not the level's whole time.
        assert!(took >= ms(350) && took < QUICK.limit, "{took:?}");
    }

    /// A confirmation without the focus is activated first, and Return pressed only once it has
    /// the focus; one that never gets it is never pressed, and the level ends at its time with the
    /// call window left.
    #[test]
    fn a_confirmation_gets_return_only_once_it_has_the_focus() {
        let (call, dialog) = call_and_confirmation();
        let scenes = vec![(ms(0), vec![call]), (ms(50), vec![call, dialog])];
        let before = HashSet::from([call.id]);
        let screen = Scripted::new(scenes.clone());
        let closed = super::await_closing(&screen, &[call], &before, true, QUICK);
        assert_eq!(*screen.activated.borrow(), [dialog.id]);
        assert_eq!(screen.pressed.borrow().len(), 1);
        assert_eq!(closed.confirmed, 1);
        let screen = Scripted {
            activation_focuses: false,
            ..Scripted::new(scenes)
        };
        let started = Instant::now();
        let closed = super::await_closing(&screen, &[call], &before, true, QUICK);
        assert!(started.elapsed() >= QUICK.limit);
        assert_eq!(*screen.activated.borrow(), [dialog.id], "asked once");
        assert!(screen.pressed.borrow().is_empty());
        assert_eq!(
            closed,
            super::Closed {
                confirmed: 0,
                left: 1
            }
        );
    }

    /// Only a window the program made since it was asked, that belongs to a window asked, of the
    /// same process, is taken for its confirmation; none at all when the profile says the program
    /// asks for none, and none that comes after the time to look for one.
    #[test]
    fn only_a_new_window_of_the_program_that_belongs_to_a_window_asked_is_confirmed() {
        let (call, dialog) = call_and_confirmation();
        let mut other_owner = dialog;
        (other_owner.id, other_owner.owner) = (3, Some(4));
        let mut other_process = dialog;
        (other_process.id, other_process.pid) = (5, 12);
        let mut unowned = dialog;
        (unowned.id, unowned.owner, unowned.transient) = (6, None, false);
        let mut bypassing = dialog;
        (bypassing.id, bypassing.override_redirect) = (7, true);
        let mut helper = dialog;
        (helper.id, helper.width, helper.height) = (8, 1, 1);
        let not_confirmations = [other_owner, other_process, unowned, bypassing, helper];
        let mut scene = vec![call];
        scene.extend(not_confirmations);
        let before = HashSet::from([call.id]);
        let screen = Scripted::new(vec![(ms(0), scene.clone())]);
        *screen.focus.borrow_mut() = Some(other_owner.id);
        super::await_closing(&screen, &[call], &before, true, QUICK);
        assert!(screen.pressed.borrow().is_empty());
        assert!(screen.activated.borrow().is_empty());
        // One that was there before the request is none either.
        let screen = Scripted::new(vec![(ms(0), vec![call, dialog])]);
        *screen.focus.borrow_mut() = Some(dialog.id);
        let before_too = HashSet::from([call.id, dialog.id]);
        super::await_closing(&screen, &[call], &before_too, true, QUICK);
        assert!(screen.pressed.borrow().is_empty());
        // A program the profile says confirms nothing.
        let screen = Scripted::new(vec![(ms(0), vec![call, dialog])]);
        *screen.focus.borrow_mut() = Some(dialog.id);
        super::await_closing(&screen, &[call], &before, false, QUICK);
        assert!(screen.pressed.borrow().is_empty());
        // One that comes after the time to look for one.
        let screen = Scripted::new(vec![(ms(0), vec![call]), (ms(500), vec![call, dialog])]);
        *screen.focus.borrow_mut() = Some(dialog.id);
        super::await_closing(&screen, &[call], &before, true, QUICK);
        assert!(screen.pressed.borrow().is_empty());
    }

    /// Windows that go without a confirmation end the wait after the grace; a program that has
    /// ended ends it at once, as nothing of it is left to finish; windows hidden count as gone.
    #[test]
    fn the_wait_ends_a_grace_after_the_windows_go_or_at_once_when_the_program_ended() {
        let call = window(1, 11, true, false);
        let mut hidden = call;
        hidden.mapped = false;
        let before = HashSet::from([call.id]);
        let screen = Scripted::new(vec![(ms(0), vec![call]), (ms(100), vec![hidden])]);
        let started = Instant::now();
        let closed = super::await_closing(&screen, &[call], &before, true, QUICK);
        let took = started.elapsed();
        assert_eq!(closed.left, 0);
        assert!(took >= ms(300) && took < QUICK.limit, "{took:?}");
        let screen = Scripted {
            ends_at: Some(ms(100)),
            ..Scripted::new(vec![(ms(0), vec![call]), (ms(100), vec![])])
        };
        let started = Instant::now();
        super::await_closing(&screen, &[call], &before, true, QUICK);
        assert!(started.elapsed() < ms(250), "{:?}", started.elapsed());
        // Windows that do not go are waited for until the level's time is up.
        let screen = Scripted::new(vec![(ms(0), vec![call])]);
        let started = Instant::now();
        let closed = super::await_closing(&screen, &[call], &before, true, QUICK);
        assert!(started.elapsed() >= QUICK.limit);
        assert_eq!(closed.left, 1);
    }

    /// A Session of Host programs in the place of Wine's: copies of the shell under the names of
    /// Wine's executables, which is what the process table tells of them.
    struct Programs {
        dir: tempfile::TempDir,
        running: Vec<Child>,
    }

    impl Programs {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
                running: Vec::new(),
            }
        }

        fn prefix(&self) -> PathBuf {
            self.dir.path().join("prefix")
        }

        /// The program `name`, a copy of `file`. `cp` makes it: a descriptor this process had open
        /// on it for writing, passed on to a program that another test starts at that moment, would
        /// keep it from being started.
        fn program(&self, name: &str, file: &Path) -> PathBuf {
            let program = self.dir.path().join(name);
            if !program.exists() {
                let copied = Command::new("cp").arg(file).arg(&program).status().unwrap();
                assert!(copied.success());
            }
            program
        }

        /// Starts the shell's `script` in the Prefix as Wine's `executable`, whose command line
        /// begins with `image`, and waits until it says that it runs, by a line. Returns its
        /// process id.
        fn start(&mut self, executable: &str, image: &str, script: &str) -> u32 {
            let mut child = Command::new(self.program(executable, Path::new("/bin/sh")))
                .arg0(image)
                .args(["-c", script])
                .env("WINEPREFIX", self.prefix())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut line = [0];
            child
                .stdout
                .as_mut()
                .unwrap()
                .read_exact(&mut line)
                .unwrap();
            self.running.push(child);
            self.running.last().unwrap().id()
        }

        /// The Runtime's `wine`: the script `text`.
        fn wine(&self, text: &str) -> PathBuf {
            let file = self.dir.path().join("text");
            fs::write(&file, text).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            self.program("wine", &file)
        }

        /// Ends the Session with the script `wine` as the Runtime's: the level that ended it, and
        /// those tried.
        fn stop(&self, wine: &str) -> (Option<Level>, Vec<Level>) {
            let mut tried = Vec::new();
            let ended = super::stop(
                Some(&self.wine(wine)),
                &self.prefix(),
                &Locale::default(),
                &Stop::default(),
                &mut |report| {
                    if let Report::Trying(level, _) = report {
                        tried.push(level);
                    }
                },
            );
            (ended.unwrap(), tried)
        }
    }

    impl Drop for Programs {
        fn drop(&mut self) {
            for child in &mut self.running {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// What a program of a Session does that runs until it is ended, or this process has: it waits
    /// for its input to close.
    const RUNS_ON: &str = "echo; read line";

    #[test]
    fn the_end_of_session_asks_wineboot_to_start_nothing_after_it() {
        let mut session = Programs::new();
        let server = session.start("wineserver", "wineserver", RUNS_ON);
        let asked = session.dir.path().join("asked");
        let wine = format!(
            "#!/bin/sh\necho \"$*\" > {}\nkill {server}\n",
            asked.display()
        );
        let ended = session.stop(&wine);
        assert_eq!(ended, (Some(Level::EndSession), vec![Level::EndSession]));
        assert_eq!(
            fs::read_to_string(asked).unwrap(),
            "wineboot --end-session --shutdown\n"
        );
    }

    /// A `wineboot` that could not be started, or that a signal ended, asked no program to end:
    /// the next level follows at once.
    #[test]
    fn a_wineboot_that_did_not_run_is_not_waited_for() {
        for wine in ["#!/nowhere/sh\n", "#!/bin/sh\nkill -KILL $$\n"] {
            let mut session = Programs::new();
            session.start("wineserver", "wineserver", RUNS_ON);
            let started = Instant::now();
            let ended = session.stop(wine);
            let levels = vec![Level::EndSession, Level::Wineserver];
            assert_eq!(ended, (Some(Level::Wineserver), levels), "{wine:?}");
            let took = started.elapsed();
            assert!(took < Duration::from_secs(5), "{wine:?}: {took:?}");
        }
    }

    /// Wine's server stays for seconds after the last program, and this one for ever: it is ended
    /// once only Wine's own programs are left, and writes the registry out then.
    #[test]
    fn the_wine_server_is_ended_once_only_wines_own_programs_are_left() {
        let mut session = Programs::new();
        let registry = session.dir.path().join("registry");
        let server = format!("trap 'echo > {}; exit' TERM; {RUNS_ON}", registry.display());
        session.start("wineserver", "wineserver", &server);
        session.start(
            "wine-preloader",
            r"C:\windows\system32\services.exe",
            RUNS_ON,
        );
        let program = session.start("wine-preloader", r"C:\App\app.exe", RUNS_ON);
        let ended = session.stop(&format!("#!/bin/sh\nkill {program}\n"));
        assert_eq!(ended, (Some(Level::EndSession), vec![Level::EndSession]));
        assert!(registry.exists(), "the registry was not written out");
    }

    /// A program `wineboot` did not ask, as one without a window, gets to end while the wine
    /// server runs.
    #[test]
    fn a_program_wineboot_did_not_ask_keeps_the_wine_server() {
        let mut session = Programs::new();
        session.start("wineserver", "wineserver", RUNS_ON);
        let finished = session.dir.path().join("finished");
        let program = format!("echo; sleep 0.5; echo > {}", finished.display());
        session.start("wine-preloader", r"C:\App\app.exe", &program);
        let ended = session.stop("#!/bin/sh\n");
        assert_eq!(ended, (Some(Level::EndSession), vec![Level::EndSession]));
        assert!(
            finished.exists(),
            "the program was ended before it finished"
        );
    }

    /// A program that refuses, by which `wineboot` ends with status 1, and one that does not
    /// answer, for which it stays, have the level's time.
    #[test]
    fn a_program_that_refuses_the_end_of_the_session_keeps_its_time() {
        for wine in ["#!/bin/sh\nexit 1\n", "#!/bin/sh\nexec sleep 20\n"] {
            let mut session = Programs::new();
            session.start("wineserver", "wineserver", RUNS_ON);
            session.start("wine-preloader", r"C:\App\app.exe", RUNS_ON);
            let wine = session.wine(wine);
            let started = Instant::now();
            let ended =
                super::end_session(&wine, &session.prefix(), &Locale::default(), ms(300)).unwrap();
            let took = started.elapsed();
            assert!(!ended);
            assert!(took >= ms(300) && took < ms(5000), "{took:?}");
            assert_eq!(crate::procs::members(&session.prefix()).len(), 2);
        }
    }

    /// Nor is a `wineboot` waited for once the wine server has gone.
    #[test]
    fn a_wineboot_that_outlives_the_wine_server_is_ended() {
        let mut session = Programs::new();
        let server = session.start("wineserver", "wineserver", RUNS_ON);
        let started = Instant::now();
        let ended = session.stop(&format!("#!/bin/sh\nkill {server}\nexec sleep 20\n"));
        assert_eq!(ended, (Some(Level::EndSession), vec![Level::EndSession]));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn the_application_does_not_start_while_a_provisioning_or_a_reset_holds_the_environment() {
        use crate::environment::Environment;
        let dir = tempfile::tempdir().unwrap();
        let environment = Environment {
            name: "default".into(),
            dir: dir.path().to_owned(),
        };
        let held = std::fs::File::create(environment.provision_lock()).unwrap();
        held.lock().unwrap();
        let start = std::time::Instant::now();
        let err = super::hold_environment(&environment).unwrap_err();
        assert_eq!(err.code, crate::codes::SESSION_ENVIRONMENT_BUSY);
        assert!(!err.reason.contains('/'), "a path in {}", err.reason);
        // It tried for a moment, and no longer.
        assert!(
            start.elapsed() >= super::LAUNCH_LOCK_TIME,
            "{:?}",
            start.elapsed()
        );
        assert!(
            start.elapsed() < super::LAUNCH_LOCK_TIME * 3,
            "{:?}",
            start.elapsed()
        );
        drop(held);
        let mine = super::hold_environment(&environment).unwrap();
        // Held while the application starts: a Provisioning that comes now waits.
        assert!(crate::environment::lock_held(&environment.provision_lock()));
        drop(mine);
        assert!(!crate::environment::lock_held(
            &environment.provision_lock()
        ));
    }

    #[test]
    fn the_version_is_read_from_what_reg_query_prints() {
        // As Wine's `reg query` prints a value, lines ended by a carriage return.
        let answer = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\YaLineStandIn\r\n    DisplayVersion    REG_SZ    1.2.3\r\n\r\n";
        assert_eq!(
            value_in_answer(answer, "DisplayVersion").as_deref(),
            Some("1.2.3")
        );
        // The name as Windows matches it, without regard to case; data with spaces whole.
        assert_eq!(
            value_in_answer(
                "    displayversion\tREG_EXPAND_SZ\t9.4 beta 2\r\n",
                "DisplayVersion"
            )
            .as_deref(),
            Some("9.4 beta 2")
        );
        // Another value whose name begins the same, another type, empty data, nothing at all.
        for other in [
            "    DisplayVersionOld    REG_SZ    1.0.0\r\n",
            "    DisplayVersion    REG_DWORD    0x1\r\n",
            "    DisplayVersion    REG_SZ\r\n",
            "    DisplayVersion    REG_SZX    1.0.0\r\n",
            "",
        ] {
            assert_eq!(value_in_answer(other, "DisplayVersion"), None, "{other:?}");
        }
    }
}
