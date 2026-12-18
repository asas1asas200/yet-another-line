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
use crate::out::Failure;
use crate::paths::Paths;
use crate::procs::{self, Process};
use crate::profile::{Profile, Show, WindowClass, WindowFacts};
use crate::x11::Display;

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
/// environment and `extra`, which Wine's processes alone get (the input method's, ticket 22), and
/// no standard streams: its output is not the Session's log, which holds Structural signals only.
/// It starts only while it holds the Environment ([`hold_environment`]); once started, its first
/// program is in the process table, where a Provisioning or a reset looks. The caller reaps the
/// returned process. A failure names no path: it goes into the session log.
pub fn launch(
    wine: &Path,
    environment: &Environment,
    profile: &Profile,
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
    let mut command = childenv::wine_command(wine, &environment.prefix(), "");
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
/// `reg query` asks for it, from outside the application's processes (ADR 0002), marked as
/// ya-line's own so that it is never taken for a member of the Session; its answer goes to an
/// anonymous file, and it runs in a process group of its own that is ended whole when it does not
/// answer in time. `None` when the value is not there. A failure says what failed in words of its
/// own, without a path: it goes into the session log.
pub fn read_version(
    wine: &Path,
    prefix: &Path,
    probe: &crate::profile::VersionProbe,
) -> Result<Option<String>, String> {
    use std::io::{Read, Seek};
    use std::os::unix::process::CommandExt;

    let answer: std::fs::File =
        rustix::fs::memfd_create("ya-line-version", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|e| format!("no file for the answer: {}", e.kind()))?
            .into();
    let mut command = childenv::wine_command(wine, prefix, "");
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
/// goes to the tray icon of one of `members`, the Prefix's processes, on `display`.
pub fn ask_to_show(
    wine: &Path,
    environment: &Environment,
    profile: &Profile,
    display: Option<&Display>,
    members: &[u32],
    extra: &[(&'static str, OsString)],
) -> Result<Asked, Failure> {
    match profile.show {
        Show::StartAgain => launch(wine, environment, profile, extra).map(Asked::Program),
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
    pub const ALL: [Level; 3] = [Level::EndSession, Level::Wineserver, Level::Force];

    /// The level's name in records.
    pub fn name(self) -> &'static str {
        match self {
            Level::EndSession => "end-session",
            Level::Wineserver => "wineserver",
            Level::Force => "force",
        }
    }
}

/// How long each level of `stop` may take before the next is tried.
const END_SESSION_TIME: Duration = Duration::from_secs(30);
const WINESERVER_TIME: Duration = Duration::from_secs(10);
const FORCE_TIME: Duration = Duration::from_secs(5);
/// How long Wine's programs may take to end after their wine server has.
const SERVER_FOLLOWERS_TIME: Duration = Duration::from_secs(2);

/// Whether a process is a wine server: `wineserver`, or `wineserver64` as some distributions
/// name it.
fn is_wineserver(process: &Process) -> bool {
    process.comm.starts_with("wineserver")
}

/// Waits until no process of the Session remains, or the time is up.
fn ended_within(prefix: &Path, time: Duration) -> bool {
    wait_within(prefix, time, |members| members.is_empty())
}

/// Waits until `done` holds for the processes of the Session, or the time is up; says whether
/// it held.
fn wait_within(prefix: &Path, time: Duration, done: impl Fn(&[Process]) -> bool) -> bool {
    let deadline = Instant::now() + time;
    loop {
        if done(&procs::members(prefix)) {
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

/// Ends the Session by the gentlest level that works, each with its time limit: an end of
/// session through `wineboot`, then ending the wine server and the programs it served, then
/// killing what is left. `wine` is the Runtime's loader; without one, or without a wine server
/// running, the end of session is skipped. `starting` hears of each level as it begins, with how
/// many processes the Session has then. Returns the level that ended the Session, or `None` when
/// nothing ran. Processes that are not the Session's, such as Provisioning's, are not touched.
pub fn stop(
    wine: Option<&Path>,
    prefix: &Path,
    starting: &mut dyn FnMut(Level, usize),
) -> Result<Option<Level>, Failure> {
    let members = procs::members(prefix);
    if members.is_empty() {
        return Ok(None);
    }
    let server_runs = members.iter().any(is_wineserver);
    if let (Some(wine), true) = (wine, server_runs) {
        starting(Level::EndSession, members.len());
        let mut command = childenv::wine_command(wine, prefix, "");
        command
            .args(["wineboot", "--end-session"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = command.spawn();
        // Once the wine server has gone, the end of session has done what it can; Wine's
        // programs end with their server, a moment after it.
        let server_gone = wait_within(prefix, END_SESSION_TIME, |members| {
            !members.iter().any(is_wineserver)
        });
        let ended = server_gone && ended_within(prefix, SERVER_FOLLOWERS_TIME);
        if let Ok(mut child) = child {
            if !server_gone {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        if ended {
            return Ok(Some(Level::EndSession));
        }
    }
    let members = procs::members(prefix);
    let servers: Vec<Process> = members
        .iter()
        .filter(|p| is_wineserver(p))
        .cloned()
        .collect();
    if !servers.is_empty() {
        starting(Level::Wineserver, members.len());
        // A wine server writes the registry out and ends on SIGTERM, whichever Runtime started
        // it. The programs it served do not always end with it: one that waits inside its own
        // process, as Wine 11's do, does not notice that its server has gone. With the registry
        // written, they are ended.
        signal_members(prefix, &servers, Signal::TERM);
        let server_gone = wait_within(prefix, WINESERVER_TIME, |members| {
            !members.iter().any(is_wineserver)
        });
        if server_gone {
            signal_members(prefix, &procs::members(prefix), Signal::KILL);
            if ended_within(prefix, SERVER_FOLLOWERS_TIME) {
                return Ok(Some(Level::Wineserver));
            }
        }
    }
    starting(Level::Force, procs::members(prefix).len());
    // Again for whatever starts meanwhile, until nothing is left or the time is up.
    let deadline = Instant::now() + FORCE_TIME;
    loop {
        let left = procs::members(prefix);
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
    use super::value_in_answer;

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
