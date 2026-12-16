//! A Session (spec, Session and Supervisor): the processes of an Environment's Prefix and the
//! application's windows, and how the application is started, asked to show itself and stopped.
//!
//! Membership is the process table's (`procs::members`): a process belongs to the Session when
//! its environment names exactly this Prefix. Windows are the X display's, attributed to the
//! Session by process id and to the application by process image, and classified by the App
//! profile. Only Structural signals are read (ADR 0006).

use std::collections::{HashMap, HashSet};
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
    let mut application: HashMap<u32, bool> = HashMap::new();
    let mut windows = Vec::new();
    for window in display.windows()? {
        if (mapped && !window.mapped) || !pids.contains(&window.pid) {
            continue;
        }
        let ours = *application.entry(window.pid).or_insert_with(|| {
            procs::image(window.pid).is_some_and(|image| profile.is_application_image(&image))
        });
        if !ours {
            continue;
        }
        let facts = WindowFacts {
            override_redirect: window.override_redirect,
            transient: window.transient,
            width: window.width,
            height: window.height,
        };
        windows.push((window.id, profile.classify(&facts)));
    }
    Ok(windows)
}

/// Starts the application's entry point under the Runtime's Wine, with the clean child
/// environment and no standard streams: its output is not the Session's log, which holds
/// Structural signals only. The caller reaps the returned process.
pub fn launch(wine: &Path, environment: &Environment, profile: &Profile) -> Result<Child, Failure> {
    let entry = environment.entry(profile).ok_or_else(|| {
        Failure::new(
            codes::SESSION_START_FAILED,
            format!("the entry point {} is not installed", profile.entry.path),
        )
    })?;
    let mut command = childenv::wine_command(wine, &environment.prefix(), "");
    command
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
            format!("{}: {e}", wine.display()),
        )
    })
}

/// Asks the running application to show its window, the way its profile says.
pub fn ask_to_show(
    wine: &Path,
    environment: &Environment,
    profile: &Profile,
) -> Result<Child, Failure> {
    match profile.show {
        Show::StartAgain => launch(wine, environment, profile),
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
                format!(
                    "{} processes of {} are still running",
                    left.len(),
                    prefix.display()
                ),
            ));
        }
        signal_members(prefix, &left, Signal::KILL);
        std::thread::sleep(Duration::from_millis(100));
    }
}
