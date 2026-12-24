//! The Supervisor (spec, Session and Supervisor): one per Environment, held by a lock that the live
//! process holds, started detached from the copy of ya-line in the data directory (ADR 0003). It
//! starts the application, or adopts a Session that runs without one; watches the process table
//! and the X display; runs the Tray bridge (ADR 0007), whose item shows or hides the application
//! and whose menu shows it, opens the Launcher window and quits it; answers clients on its control
//! socket in the record protocol; writes the session log; and ends when the Session has ended.
//!
//! The control socket takes one request per connection, a `request` record with an `action`:
//!
//! - `subscribe`: the current `status` record, then a new one each time it changes, until the
//!   client goes away or the Supervisor ends.
//! - `start`: starts the application unless it runs, then answers with the `status` record and
//!   `session event=started` once a main window has been seen (`event=shown` when it already ran);
//!   or with an error, after which nothing of the Session is left running. With `hidden=yes` it
//!   shows no window.
//! - `show`: asks the running application to show itself, and answers with the `status` record and
//!   `session event=shown` once a main window is seen.
//! - `stop`: ends the Session by the gentlest level that works, with a `stop` record as each level
//!   begins and one when it is done. The Supervisor ends with the Session, and lets go of the
//!   Environment before it sends that last record.
//! - `open-url`: hands `url`, a link or a file the application opened, to the Host, and answers
//!   with a `handoff` record or an error.
//!
//! A stop runs beside the Supervisor's loop, which goes on publishing the status meanwhile; a
//! `start` or `show` that comes during a stop waits for its end. A Supervisor that ends lets go of
//! the Environment first: it removes its socket and releases its locks, and only then answers and
//! closes the connections it has, so that a client whose request came too late can turn to a new
//! Supervisor at once.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::appimage;
use crate::codes::{self, Code};
use crate::compatibility;
use crate::compositor::{self, Ask, Compositor, Held, Means};
use crate::config::Config;
use crate::environment::Environment;
use crate::input;
use crate::locale::{self, Locale};
use crate::notify::{self, Mode, Notifier, Words};
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::popups;
use crate::procs;
use crate::profile::{IconImage, Profile, Show, Unread};
use crate::records::Record;
use crate::runtime;
use crate::session::{self, Level, Windows};
use crate::status::{self, Probe, SessionView};
use crate::tray::{self, Bridge, menu};
use crate::x11::{Display, SOON, TrayOwner};
use crate::zone;

/// The setting that limits how long starting may take before a main window is seen.
pub const START_TIMEOUT_SETTING: &str = "session.start_timeout";

/// The record kind of a client's request.
pub const REQUEST: &str = "request";
/// The record kind of a Session's events, in answers and in the session log.
pub const SESSION: &str = "session";
/// The record kind of `stop`'s levels.
pub const STOP: &str = "stop";

/// How often the Supervisor looks at the process table and the display.
const TICK: Duration = Duration::from_millis(250);
/// How long a Supervisor that has no Session waits for a `start` before it ends. The command that
/// starts a Supervisor sends its request as soon as the socket is there.
const IDLE_LIMIT: Duration = Duration::from_secs(10);
/// How long `show` waits for a main window.
const SHOW_TIME: Duration = Duration::from_secs(30);
/// How long a start waits for an application that has taken its tray icon away to end: LINE, which
/// its user has just quit, does within a second.
const ENDING_TIME: Duration = Duration::from_secs(15);
/// How long, after the programs a show request started have ended, its look waits for a main
/// window shown anew before it takes the first one the compositor held already for the one asked
/// for: the application shows none anew when its window was shown already, where the user does not
/// see it.
const SETTLE: Duration = Duration::from_secs(2);
/// How long after a show request its look waits at the most for the programs it started to end,
/// before it may take a window the compositor held already.
const SETTLE_AT_MOST: Duration = Duration::from_secs(10);
/// How long the Supervisor asks the compositor nothing more after a question it did not answer:
/// one that hangs takes a second a question.
const COMPOSITOR_QUIET: Duration = Duration::from_secs(10);
/// How long the X display may take to answer a new Supervisor that adopts a Session, whose
/// application runs on it: longer than at a look, as what the Supervisor does for the Session is
/// decided once, such as whether the Tray bridge runs.
const DISPLAY_START: Duration = Duration::from_secs(3);
/// How long the Supervisor leaves a display alone that it could not connect to: with one that
/// hangs, each try holds up whoever asks the Supervisor something.
const DISPLAY_QUIET: Duration = Duration::from_secs(10);
/// How long a client may take to send its request, and to read an answer.
const CLIENT_TIME: Duration = Duration::from_secs(10);
/// How often the thread that serves a client looks whether it has gone, while there is nothing to
/// tell it.
const CLIENT_LOOK: Duration = Duration::from_secs(2);
/// How long the control socket rests after a connection it could not take, as when no more files
/// can be opened: the connection stays, and would be tried again at once.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);
/// How often, and how far apart, a new Supervisor tries for a lock: a command that only looks
/// whether a lock is held holds it for that moment.
const LOCK_TRIES: u32 = 10;
const LOCK_PAUSE: Duration = Duration::from_millis(25);

/// The most one session log holds; a Session that writes more goes on in a new one.
const LOG_LIMIT: u64 = 4 << 20;
/// How many earlier session logs are kept beside the current one.
const KEPT_LOGS: usize = 9;

/// How long starting the application may take before its first main window is seen.
pub fn start_timeout(config: &Config) -> Duration {
    Duration::from_secs(
        config
            .value(START_TIMEOUT_SETTING)
            .parse::<u64>()
            .unwrap_or(120),
    )
}

/// The record of a Session event.
pub fn event(name: &str, event: &str) -> Record {
    Record::new(SESSION)
        .field("environment", name)
        .field("event", event)
}

/// The session log's record of what the watch for Zone marks told (`docs/session.md`).
fn zone_record(name: &str, report: &zone::Report) -> Record {
    let record = event(name, "zone-marks");
    match report {
        zone::Report::Watching {
            folders,
            capped,
            refused,
        } => {
            let mut record = record.field("watching", folders.to_string());
            if *capped {
                record = record.field("capped", "yes");
            }
            if *refused > 0 {
                record = record.field("refused", refused.to_string());
            }
            record
        }
        zone::Report::Unwatched(reason) => record.field("watching", "0").field("reason", reason),
        zone::Report::Deleted { count, found } => record
            .field("deleted", count.to_string())
            .field("found", found.name()),
    }
}

/// A `stop` record.
pub fn stop_record(name: &str, level: &str, state: &str) -> Record {
    Record::new(STOP)
        .field("environment", name)
        .field("level", level)
        .field("state", state)
}

/// The `stop` record of what a stop told as it went: a level that begins (`state=trying`), with
/// how many processes the Session had then; or what came of the close level's requests
/// (`state=asked`): how many windows it asked to close, how many confirmations it pressed Return
/// in, and how many of the windows asked still showed as it went on.
pub fn report_record(name: &str, report: session::Report) -> Record {
    match report {
        session::Report::Trying(level, processes) => {
            stop_record(name, level.name(), "trying").field("processes", processes.to_string())
        }
        session::Report::Asked {
            windows,
            confirmed,
            left,
        } => stop_record(name, Level::Close.name(), "asked")
            .field("windows", windows.to_string())
            .field("confirmed", confirmed.to_string())
            .field("left", left.to_string()),
    }
}

/// A request from a client, with the way back to it, or from the Tray bridge.
enum Request {
    /// A client to tell each status, and what the thread that serves it holds until it has gone.
    Subscribe(Sender<Record>, Weak<()>),
    /// A start; `true` for one that asks for no window, as start on login does.
    Start(Sender<Record>, bool),
    Show(Sender<Record>),
    Stop(Sender<Record>),
    /// A link the application opened, from ya-line's handler of links (`docs/handoff.md`).
    OpenUrl(String, Sender<Record>),
    /// What a StatusNotifierItem host did with the bridge's item.
    Tray(tray::Event),
    /// One of the application's Popups mapped.
    Popup,
    /// The user clicked one of the Supervisor's Native notifications.
    Notification,
    /// The user clicked the Native notification of a Runtime update, which opens the Launcher
    /// window.
    RuntimeNotification,
    /// A record for the session log from a thread of the Supervisor's own, such as what came of a
    /// folder handed to the Host.
    Note(Record),
    /// A browser of Wine's that asks for a folder, stopped by the watch (`browsers.rs`).
    Browser(crate::browsers::Found),
}

/// The session log of an Environment: `session.log`, and the earlier logs as `session.1.log` (the
/// last) to `session.9.log`. It holds records only, each with the time it was written, and only
/// Structural signals (ADR 0006): nothing in it comes from a window's title or a program's output.
#[derive(Debug)]
pub struct SessionLog {
    dir: PathBuf,
    name: String,
    file: Option<File>,
    written: u64,
    /// What every line goes through: the log holds no home path, user's name or host's name, as
    /// the Diagnostic report quotes it (`redact`).
    redactor: crate::redact::Redactor,
}

impl SessionLog {
    /// Opens the log of the Environment `name`'s Session: a new Session moves the earlier logs
    /// along first, an adopted one goes on writing its own. A log that cannot be written is left
    /// out without stopping the Session.
    pub fn open(dir: &Path, name: &str, new_session: bool) -> Self {
        let mut log = Self {
            dir: dir.to_owned(),
            name: name.to_owned(),
            file: None,
            written: 0,
            redactor: crate::redact::Redactor::current(),
        };
        log.reopen(new_session);
        log
    }

    fn reopen(&mut self, move_along: bool) {
        let current = self.dir.join("session.log");
        let opened = (|| {
            fs::create_dir_all(&self.dir)?;
            if move_along {
                for i in (1..KEPT_LOGS).rev() {
                    let _ = fs::rename(
                        self.dir.join(format!("session.{i}.log")),
                        self.dir.join(format!("session.{}.log", i + 1)),
                    );
                }
                let _ = fs::rename(&current, self.dir.join("session.1.log"));
            }
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&current)
        })();
        self.written = opened
            .as_ref()
            .ok()
            .and_then(|f| f.metadata().ok())
            .map_or(0, |m| m.len());
        self.file = opened.ok();
    }

    /// Writes one record, with the time. A log that would grow past its limit is moved along
    /// first, so that the newest records are the ones kept, and the new one says it goes on.
    pub fn write(&mut self, record: &Record) {
        let line = self
            .redactor
            .apply_record(&record.clone().field("time", utc_now()))
            .to_line();
        let line = format!("{line}\n");
        if self.file.is_some() && self.written + line.len() as u64 > LOG_LIMIT {
            self.reopen(true);
            let note = event(&self.name, "log-continued").field("time", utc_now());
            self.append(&format!("{}\n", note.to_line()));
        }
        self.append(&line);
    }

    fn append(&mut self, line: &str) {
        if let Some(file) = &mut self.file
            && file.write_all(line.as_bytes()).is_ok()
        {
            self.written += line.len() as u64;
        }
    }
}

/// Has each panic of this process noted in the session log in `dir`, before the hook set so far
/// reports it: that one writes to the standard output, which a Supervisor started for a Session has
/// not, and a Supervisor runs on without the thread that panicked.
fn note_panics(dir: PathBuf, name: &str) {
    let name = name.to_owned();
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        note_panic(&dir, &name, panic.location(), panic.payload());
        earlier(panic);
    }));
}

/// Notes in the session log in `dir` that this thread panicked at `place`, and what it `said` when
/// those are the program's own words: a message made as it panicked can hold a path or Content
/// (ADR 0006). It opens the log anew, as the thread may have the Supervisor's own in use.
fn note_panic(dir: &Path, name: &str, place: Option<&Location<'_>>, said: &dyn Any) {
    let place = place.map_or_else(String::new, |at| format!("{}:{}", at.file(), at.line()));
    let thread = std::thread::current();
    let mut reason = format!(
        "panic at {place} in the thread {}",
        thread.name().unwrap_or("without a name")
    );
    if let Some(words) = said.downcast_ref::<&'static str>() {
        reason.push_str(": ");
        reason.push_str(words);
    }
    SessionLog::open(dir, name, false).write(&codes::INTERNAL_UNEXPECTED.record(Some(&reason)));
}

/// The time now, as `2026-12-15T01:02:03Z`.
pub fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (year, month, day) = civil_from_days((secs / 86_400) as i64);
    let rest = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The date of a day counted from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The directory for locks and sockets, private to the user.
pub fn runtime_dir(paths: &Paths) -> Result<PathBuf, Failure> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&paths.runtime)
        .map_err(|e| {
            Failure::new(
                codes::SESSION_CONTROL_FAILED,
                format!("{}: {e}", paths.runtime.display()),
            )
        })?;
    Ok(paths.runtime.clone())
}

/// Takes a lock file, trying for a moment; `None` when another process holds it.
fn take_lock(path: &Path) -> Result<Option<File>, Failure> {
    let fail = |e: std::io::Error| {
        Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            format!("{}: {e}", path.display()),
        )
    };
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(fail)?;
    for _ in 0..LOCK_TRIES {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(LOCK_PAUSE),
            Err(fs::TryLockError::Error(e)) => return Err(fail(e)),
        }
    }
    Ok(None)
}

/// `ya-line supervise`: becomes the Environment's Supervisor, unless another is; then supervises
/// until the Session has ended.
pub fn supervise(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    // What it needs first: one that cannot supervise leaves no socket behind for clients to wait
    // on.
    let config = Config::load(paths)?;
    let environment = Environment::new(paths, name);
    let profile = environment.profile(&config);
    // The selected Runtime when there is no stamp, or its Runtime is gone.
    let runtime = match runtime::stamped(paths, &environment) {
        Some(runtime) => runtime,
        None => runtime::selected(paths, &config)?,
    };
    let (wine, runtime_id) = (runtime.wine, runtime.id);
    let timeout = start_timeout(&config);
    runtime_dir(paths)?;
    fs::create_dir_all(&environment.dir).map_err(|e| {
        Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            format!("{}: {e}", environment.dir.display()),
        )
    })?;
    // The lock in the runtime directory, beside the socket, and one in the Environment's
    // directory: a command run without XDG_RUNTIME_DIR looks for the socket elsewhere, and must
    // still find the Environment supervised.
    let elsewhere = |out: &mut Out| {
        out.record(
            &Record::new("supervisor")
                .field("environment", name)
                .field("state", "elsewhere"),
        );
        Ok(())
    };
    let Some(lock) = take_lock(&session::lock_path(paths, name))? else {
        return elsewhere(out);
    };
    let Some(environment_lock) = take_lock(&session::environment_lock_path(paths, name))? else {
        return elsewhere(out);
    };
    // From here this process is the Environment's Supervisor; a socket another one left is stale.
    let socket = session::socket_path(paths, name);
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(|e| {
        Failure::new(
            codes::SESSION_CONTROL_FAILED,
            format!("{}: {e}", socket.display()),
        )
    })?;
    let _ = fs::set_permissions(&socket, fs::Permissions::from_mode(0o600));
    let (requests, incoming) = mpsc::channel();
    let to_self = requests.clone();
    let from_tray = requests.clone();
    let from_notifications = requests.clone();
    let serving = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&serving);
    std::thread::spawn(move || accept(&listener, &requests, &counted));

    let adopted = !procs::members(&environment.prefix()).is_empty();
    let logs = session::log_dir(paths, name);
    let mut log = SessionLog::open(&logs, name, !adopted);
    note_panics(logs, name);
    log.write(
        &event(name, "supervisor")
            .field("pid", std::process::id().to_string())
            .field("adopted", if adopted { "yes" } else { "no" }),
    );
    // Before whatever else connects to it, so that one that does not answer is waited for once. A
    // Supervisor that adopts nothing is there for a start, which waits longer: at a login the
    // display may only come up.
    let display = if adopted {
        Display::open_within(DISPLAY_START)
    } else {
        Display::open()
    };
    // Before the application starts, so that Wine finds a tray for its icon: without one it
    // would keep the icon hidden.
    let bridge = start_bridge(
        &config,
        &environment,
        &profile,
        &display,
        from_tray,
        &mut log,
    );
    let (compositor, rules) = start_compositor(&config, display.as_ref().ok(), name, &mut log);
    // On sway, the Popup watch keeps the application's override-redirect windows from the
    // keyboard's focus while the rules are on.
    let no_focus = rules
        && compositor
            .as_ref()
            .is_some_and(|c| c.kind == compositor::Kind::Sway);
    // The Popup watch hides the application's Shadow windows unless the setting says not to.
    let hide_shadows = config.value(popups::SHADOWS_SETTING) == "true";
    log.write(&event(name, "shadows").field("hide", if hide_shadows { "on" } else { "off" }));
    // The Popup watch hides a main window the application minimized and the window manager shows
    // all the same: on sway and i3, which minimize nothing, as it maps, while the rules are on;
    // elsewhere once the window manager has gone on showing it for a moment, as GNOME's does.
    let tiling = compositor
        .as_ref()
        .is_some_and(compositor::Compositor::asked);
    let hide_minimized = match (tiling, rules) {
        (true, true) => popups::HideMinimized::AtOnce,
        (true, false) => popups::HideMinimized::Off,
        (false, _) => popups::HideMinimized::Settled,
    };
    log.write(&event(name, "minimized").field(
        "hide",
        if hide_minimized == popups::HideMinimized::Off {
            "off"
        } else {
            "on"
        },
    ));
    // On sway and i3, which tile what they manage, the Popup watch has the windows the App profile
    // floats float while the rules are on.
    let float = tiling && rules;
    log.write(&event(name, "float").field("windows", if float { "on" } else { "off" }));
    // On sway and i3, which let a window cover its monitor, i3 one it tiles alone without a frame
    // and sway one it tells that it is maximized, where Wine puts it in full screen, the Popup
    // watch has the compositor frame the application's windows it shows without a frame, and takes
    // back the full screen they get as they map, while the rules are on.
    let frame = compositor.clone().filter(|c| rules && c.asked());
    log.write(&event(name, "frame").field("windows", if frame.is_some() { "on" } else { "off" }));
    // With the Shadow windows hidden, a window the application draws its own frame for has no edge
    // left to resize it by, as LINE resizes its windows from their Shadow windows alone, and a
    // window manager draws no frame for a window that asks for no decorations: the Popup watch lays
    // Resize zones inside the edges of each such window, but a main window it has the compositor
    // frame, whose frame resizes it.
    // Which sides have zones is the user's to say; the top is off unless they say otherwise, as a
    // drag from a window's top moves it.
    let sides = popups::zones::Sides {
        top: config.value(popups::zones::TOP_SETTING) == "true",
        bottom: config.value(popups::zones::BOTTOM_SETTING) == "true",
        left: config.value(popups::zones::LEFT_SETTING) == "true",
        right: config.value(popups::zones::RIGHT_SETTING) == "true",
    };
    let zones = (hide_shadows && sides.any()).then_some(sides);
    log.write(
        &event(name, "resize")
            .field("zones", if zones.is_some() { "on" } else { "off" })
            .field("sides", sides.names()),
    );
    // With Native notifications on, under GNOME Shell, the Popup watch takes back the attention the
    // application asks for its windows: GNOME Shell shows a banner of its own for it, which holds
    // the Native notification back until the application is focused.
    let clear_attention = Mode::from_setting(&config.value(notify::SETTING)).native()
        && display
            .as_ref()
            .ok()
            .and_then(Display::window_manager)
            .is_some_and(|wm| wm == GNOME_SHELL);
    log.write(&event(name, "attention").field("clear", if clear_attention { "on" } else { "off" }));
    // wlroots' window manager, which is sway's, shows what a window's shape leaves out, where a menu
    // that opens again is black: the Popup watch takes the shape from the application's windows that
    // blend by their own alpha.
    let take_shapes = display
        .as_ref()
        .ok()
        .and_then(Display::window_manager)
        .is_some_and(|wm| wm == WLROOTS);
    log.write(&event(name, "shapes").field("take", if take_shapes { "on" } else { "off" }));
    let notifications = start_notifications(
        &config,
        &environment,
        &profile,
        &display,
        &from_notifications,
        Duties {
            no_focus,
            hide_shadows,
            hide_minimized,
            clear_attention,
            float,
            frame,
            zones,
            take_shapes,
        },
        &mut log,
    );
    drop(from_notifications);
    // Wine's file browsers that programs of the Session start, each stopped as it starts and handed
    // to the Supervisor.
    let to_browsers = to_self.clone();
    crate::browsers::watch(environment.prefix(), move |found| {
        let _ = to_browsers.send(Request::Browser(found));
    });
    // Whether the daily fetch of the Compatibility list runs, as the setting is now; the fetch
    // reads the setting again each time it looks.
    log.write(&event(name, "compatibility").field("fetch", compatibility::fetching(paths)));
    // And whether the daily look for a newer version of ya-line runs, as its setting is now.
    log.write(&event(name, "update").field("check", crate::update::checking(paths)));
    // The version as the registry files hold it now, as the last Session left it; an adopted
    // Session's is read through its wine server at once.
    let version = Version {
        known: environment.installed_version(&profile),
        reading: None,
        read: false,
        due: adopted,
    };
    // The input method Wine is set up for: its variables go to Wine's processes alone.
    let desktop = input::look(display.as_ref().ok());
    let input = input::chosen(Some(&config), &desktop);
    log.write(
        &event(name, "input")
            .field("found", desktop.found().name())
            .field("method", input.method.name())
            .field("detected", if input.method_detected { "yes" } else { "no" })
            .field("style", input.style.name()),
    );
    // The locale every Wine process of the Prefix runs in.
    let locale = session_locale(paths, &config, name, &environment, adopted, &mut log);
    // The Zone marks the application's saves leave beside them are deleted while the Supervisor
    // runs, in the folders the application saves into (`docs/folders.md`).
    let zone = zone::Watch::start(zone::roots(&environment.prefix(), &environment.dir));
    let mut supervisor = Supervisor {
        locks: Some((lock, environment_lock)),
        socket,
        paths: paths.clone(),
        name: name.to_owned(),
        environment,
        profile,
        wine,
        runtime_id,
        timeout,
        display_quiet: display.is_err().then(|| Instant::now() + DISPLAY_QUIET),
        display: display.ok(),
        log,
        subscribers: Vec::new(),
        last: None,
        probe: Probe::default(),
        children: Vec::new(),
        starting: None,
        showing: Vec::new(),
        awaiting_icon: Vec::new(),
        icon_kept: false,
        stopping: None,
        deferred: Vec::new(),
        seen_main: false,
        ever_members: adopted,
        idle_since: Instant::now(),
        farewell: Vec::new(),
        bridge,
        tray_noted: 0,
        unrecognised: false,
        logged: None,
        notifications,
        arrivals: Arrivals::default(),
        last_unread: status::unread::UNKNOWN,
        compositor,
        rules,
        bringing: None,
        compositor_quiet: None,
        version,
        daily: compatibility::fetch::Daily::new(),
        looks: crate::update::Daily::new(),
        runtime_notice: RuntimeNotice {
            language: menu::language(&config.value("general.language"), |variable| {
                std::env::var(variable).ok()
            }),
            notifier: None,
            asked: None,
        },
        wine_input: input::wine_variables(&input),
        locale,
        zone: Some(zone),
        requests: to_self,
    };
    supervisor.run(&incoming);
    // Whatever still waits for an answer gets none now, and requests that came too late go
    // unanswered: their connections close, and their clients turn to a new Supervisor.
    drop(supervisor);
    drop(incoming);
    // The last answers are on their way to their clients; the process waits for them to be
    // written, since its end would cut them off.
    let deadline = Instant::now() + CLIENT_TIME;
    while serving.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// The locale the Session's Wine processes run in: an adopted Session's, as its processes
/// have it, which the setting changed since reaches only once the application starts again; else the
/// one the setting names, made available once, compiled into the data directory when the Host lacks
/// it; else, when the Host can give it neither way, the launch environment's. The session log notes
/// the setting, the locale and where it came from (`event=locale`), and why the setting's could not
/// be had, under Doctor's code for it.
fn session_locale(
    paths: &Paths,
    config: &Config,
    name: &str,
    environment: &Environment,
    adopted: bool,
    log: &mut SessionLog,
) -> Locale {
    let setting = config.value(&locale::key(name));
    let running = if adopted {
        locale::of_session(&environment.prefix())
    } else {
        None
    };
    let (chosen, source, lack) = match running {
        Some(running) => (running, locale::Source::Session.name(), None),
        None => match locale::provide(paths, &setting) {
            Ok((chosen, source)) => (chosen, source.name(), None),
            Err(lack) => (Locale::Launch, "unavailable", Some(lack)),
        },
    };
    let mut note = event(name, "locale")
        .field("setting", &setting)
        .field("locale", chosen.name())
        .field("source", source);
    if let Some(lack) = lack {
        note = note
            .field("code", codes::ENVIRONMENT_LOCALE.id())
            .field("reason", lack.reason());
    }
    log.write(&note);
    chosen
}

/// What a picture of the application's tray icon shows by `profile`'s tray rules: the state whose
/// rule holds first, and whether the item asks for attention, as it does while something is
/// unread. The picture goes nowhere else.
fn looks_by(profile: Profile) -> tray::LooksOf {
    Arc::new(move |side, argb| {
        let image = IconImage::from_argb(u32::from(side), u32::from(side), argb);
        let state = profile.tray_state(&image);
        tray::Looks {
            state: state.map(|s| s.state.clone()),
            attention: state.is_some_and(|s| s.unread == Unread::Yes),
        }
    })
}

/// Starts what `notifications.mode` asks for: the watch of the notification service,
/// in every mode; in native and both modes, a connection to the service, whose clicked
/// notifications come back as requests, and the Popup watch, which tells of each Popup as a
/// request and hides it while the Supervisor says so. The Popup watch runs as well for its other
/// `duties`: to keep the application's override-redirect windows from the keyboard's focus,
/// to hide its Shadow windows, and to hide a main window it minimized
/// that the window manager shows all the same. What cannot start is noted in the
/// session log, and the Session goes on without it.
fn start_notifications(
    config: &Config,
    environment: &Environment,
    profile: &Profile,
    display: &Result<Display, String>,
    requests: &Sender<Request>,
    duties: Duties,
    log: &mut SessionLog,
) -> Notifications {
    let name = &environment.name;
    let mode = Mode::from_setting(&config.value(notify::SETTING));
    let language = menu::language(&config.value("general.language"), |variable| {
        std::env::var(variable).ok()
    });
    let service = notify::ServiceWatch::start(None);
    let noted_service = service.now();
    let mut notifications = Notifications {
        mode,
        words: notify::words(language, &profile.name),
        notifier: None,
        service,
        delivery: Delivery::new(noted_service),
        watch: None,
        start_watch: None,
        retry: Retry::new(Instant::now()),
        hide: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let mode_name = match mode {
        Mode::Popups => "popups",
        Mode::Native => "native",
        Mode::Both => "both",
    };
    log.write(
        &event(name, "notifications")
            .field("mode", mode_name)
            .field("service", noted_service),
    );
    if !mode.native()
        && !duties.no_focus
        && !duties.hide_shadows
        && duties.hide_minimized == popups::HideMinimized::Off
        && !duties.clear_attention
        && !duties.float
        && duties.frame.is_none()
        && duties.zones.is_none()
        && !duties.take_shapes
    {
        return notifications;
    }
    if mode.native() {
        let clicked = requests.clone();
        match Notifier::start(
            None,
            Arc::new(move || {
                let _ = clicked.send(Request::Notification);
            }),
        ) {
            Ok(notifier) => notifications.notifier = Some(notifier),
            Err(reason) => log.write(
                &event(name, "notifications")
                    .field("state", "failed")
                    .field("reason", reason),
            ),
        }
    }
    // A process of the Prefix that runs the application, told by that process alone: the
    // watch asks as an override-redirect window maps or is made, and must not hold it back.
    let prefix = environment.prefix().into_os_string().into_vec();
    let application = profile.clone();
    let popped = requests.clone();
    let hide = Arc::clone(&notifications.hide);
    // A menu the user opened is told from a Popup by the pointer's nearness, in the pixels the
    // application draws its buttons and menus in: the Prefix's DPI sets their size, and the size of
    // the frame it draws, which the Resize zones lie in, as it does the sizes in the App profile's
    // window rules.
    let menu_margin = popups::menu_margin(profile.dpi);
    let zones = duties.zones.map(|sides| popups::zones::Zoning {
        sizes: popups::zones::sizes(profile.dpi),
        sides,
    });
    let start_watch = move || {
        let (prefix, popped) = (prefix.clone(), popped.clone());
        let ours = application.clone();
        popups::Watch::start(popups::Options {
            display: None,
            accept: Box::new(move |pid| {
                procs::environ_var(pid, "WINEPREFIX").is_some_and(|p| p == prefix)
                    && procs::image(pid).is_some_and(|image| ours.is_application_image(&image))
            }),
            profile: application.clone(),
            hide: Arc::clone(&hide),
            popped: Box::new(move || {
                let _ = popped.send(Request::Popup);
            }),
            menu_margin,
            no_focus: duties.no_focus,
            hide_shadows: duties.hide_shadows,
            hide_minimized: duties.hide_minimized,
            clear_attention: duties.clear_attention,
            float: duties.float,
            frame: duties.frame.clone(),
            zones,
            take_shapes: duties.take_shapes,
            records: std::env::var_os(popups::RECORDS_VAR).map(std::path::PathBuf::from),
        })
    };
    match on_display(display, &start_watch) {
        Ok(watch) => {
            notifications.watch = Some(watch);
            notifications.retry.tried(true, Instant::now());
        }
        Err(reason) => {
            if let Some(note) = notifications.retry.tried(false, Instant::now()) {
                log.write(
                    &event(name, "popups")
                        .field("watch", note)
                        .field("reason", reason),
                );
            }
        }
    }
    notifications.start_watch = Some(Box::new(start_watch));
    notifications
}

/// What `start` gives, which connects to the display itself. It does not start on one that could
/// not be reached, which it would wait for again.
fn on_display<T>(
    display: &Result<Display, String>,
    start: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    display.as_ref().map_err(Clone::clone)?;
    start()
}

/// Starts the Tray bridge unless it is switched off (ADR 0007). It holds the icons of this
/// Session's processes only, presents them under the application's name with a menu in the
/// Launcher window's language, takes the tray selection over from a bridge of this Environment's
/// earlier Supervisor, and passes what a StatusNotifierItem host does with the item on to the
/// Supervisor as requests. One that cannot start is noted in the session log, and the Session
/// goes on without it.
fn start_bridge(
    config: &Config,
    environment: &Environment,
    profile: &Profile,
    display: &Result<Display, String>,
    requests: Sender<Request>,
    log: &mut SessionLog,
) -> Option<Bridge> {
    let name = &environment.name;
    if config.value(tray::SETTING) != "true" {
        log.write(&event(name, "tray").field("bridge", "off"));
        return None;
    }
    let language = menu::language(&config.value("general.language"), |variable| {
        std::env::var(variable).ok()
    });
    let prefix = environment.prefix();
    let options = tray::Options {
        display: None,
        bus: None,
        id: format!("ya-line-{}", profile.id),
        title: profile.name.clone(),
        accept: Box::new(move |pid| {
            pid.is_some_and(|pid| procs::members(&prefix).iter().any(|p| p.pid == pid))
        }),
        take_over: true,
        environment: name.to_owned(),
        menu: menu::labels(language, &profile.name),
        events: Some(Arc::new(move |happened| {
            let _ = requests.send(Request::Tray(happened));
        })),
        looks: Some(looks_by(profile.clone())),
    };
    match on_display(display, || Bridge::start(options)) {
        Ok(bridge) => {
            log.write(&event(name, "tray").field("bridge", "started"));
            Some(bridge)
        }
        Err(reason) => {
            log.write(
                &event(name, "tray")
                    .field("bridge", "failed")
                    .field("reason", reason),
            );
            None
        }
    }
}

/// Takes connections for as long as the process lives, each in a thread of its own; `serving`
/// counts the threads that have not finished.
fn accept(listener: &UnixListener, requests: &Sender<Request>, serving: &Arc<AtomicUsize>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(ACCEPT_PAUSE);
            continue;
        };
        let requests = requests.clone();
        serving.fetch_add(1, Ordering::SeqCst);
        let counted = Arc::clone(serving);
        let served = std::thread::Builder::new().spawn(move || {
            serve(stream, &requests);
            counted.fetch_sub(1, Ordering::SeqCst);
        });
        // No thread can be made: the connection has closed with what was to serve it.
        if served.is_err() {
            serving.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Reads one request from a client, hands it to the Supervisor, and writes back what comes for
/// it until the Supervisor has nothing more or the client is gone.
fn serve(mut stream: UnixStream, requests: &Sender<Request>) {
    let _ = stream.set_read_timeout(Some(CLIENT_TIME));
    let _ = stream.set_write_timeout(Some(CLIENT_TIME));
    let mut line = String::new();
    if BufReader::new(&stream).read_line(&mut line).is_err() {
        return;
    }
    let (answers, answer) = mpsc::channel();
    let served = Arc::new(());
    let request = match Record::parse(line.trim_end()) {
        Some(record) if record.is(REQUEST) => match record.get("action") {
            Some("subscribe") => Some(Request::Subscribe(answers, Arc::downgrade(&served))),
            Some("start") => Some(Request::Start(answers, record.get("hidden") == Some("yes"))),
            Some("show") => Some(Request::Show(answers)),
            Some("stop") => Some(Request::Stop(answers)),
            Some("open-url") => record
                .get("url")
                .map(|url| Request::OpenUrl(url.to_owned(), answers)),
            _ => None,
        },
        _ => None,
    };
    let Some(request) = request else {
        let refusal = codes::SESSION_BAD_REQUEST.record(Some(line.trim_end()));
        let _ = write_record(&mut stream, &refusal);
        return;
    };
    if requests.send(request).is_err() {
        return;
    }
    loop {
        match answer.recv_timeout(CLIENT_LOOK) {
            Ok(record) if write_record(&mut stream, &record).is_ok() => {}
            Err(RecvTimeoutError::Timeout) if !has_gone(&stream) => {}
            _ => return,
        }
    }
}

/// Whether a client has closed its connection. One that only sends nothing more has not.
fn has_gone(stream: &UnixStream) -> bool {
    let mut polled = [PollFd::new(stream, PollFlags::empty())];
    let now = Timespec::default();
    poll(&mut polled, Some(&now)).is_ok_and(|told| told > 0)
}

/// Writes one record as one line, in one piece.
fn write_record(stream: &mut UnixStream, record: &Record) -> std::io::Result<()> {
    stream.write_all(format!("{}\n", record.to_line()).as_bytes())
}

/// Hands the folder a file browser of Wine's was started for to the Host, as `folders.open_with`
/// says, when it is one of the shared folders and the Host has a way to show it: ends the browser,
/// which the watch stopped as it started, then shows the folder. Otherwise the browser goes on, and
/// Wine shows the folder. Gives `note` with the mode, what came of it and why, never a path
/// (ADR 0006), for the session log.
fn hand_on(
    found: &crate::browsers::Found,
    config: Option<&Config>,
    prefix: &Path,
    note: Record,
) -> Record {
    use crate::handoff::{self, FolderMode, Via};
    let mode = config.map_or(FolderMode::Native, |c| {
        FolderMode::from_setting(&c.value(handoff::FOLDERS_SETTING))
    });
    let note = note.field("mode", mode.name());
    // Wine's browser goes on and shows the folder itself.
    let kept = |reason: &str| {
        procs::resume_if_same(found.pid, found.start);
        note.clone().field("result", "kept").field("reason", reason)
    };
    if mode == FolderMode::Wine {
        return kept("setting");
    }
    let roots = config
        .map(|c| handoff::shared_roots(c, prefix))
        .unwrap_or_default();
    let shown = match handoff::shown(prefix, &found.asked, &roots) {
        Ok(shown) => shown,
        Err(why) => return kept(why.name()),
    };
    let launch = crate::childenv::launch_environment();
    // How the folder will be shown, made sure of before Wine's browser is ended.
    let command = if mode == FolderMode::Command {
        let line = config
            .map(|c| c.value(handoff::FOLDERS_COMMAND_SETTING))
            .unwrap_or_default();
        let words = match handoff::command_for(&line, &shown) {
            Ok(Some(words)) => words,
            Ok(None) => return kept("no-command"),
            Err(_) => return kept("bad-command"),
        };
        match handoff::program_of(&words[0], &launch) {
            Some(program) => Some((program, words)),
            None => return kept("no-program"),
        }
    } else {
        if handoff::opener(&launch).is_none() && !handoff::file_manager_present(None) {
            return kept("no-file-manager");
        }
        None
    };
    if !procs::end_if_same(found.pid, found.start) {
        // It ended meanwhile: nothing shows, and nothing is handed on.
        return kept("ended");
    }
    // What failed is named by what ya-line tried, never by what it said, which may hold a path.
    let outcome = match &command {
        Some((program, words)) => handoff::run_command(program, words)
            .map(|()| Via::Command)
            .map_err(|_| "command"),
        None => handoff::show_natively(None, &shown).map_err(|_| "opener"),
    };
    match outcome {
        Ok(Via::FileManager) => note.field("result", "shown").field("via", "file-manager"),
        Ok(via) => note.field("result", "opened").field("via", via.name()),
        Err(tried) => note.field("result", "failed").field("reason", tried),
    }
}

/// A start that waits for its first main window.
struct Starting {
    since: Instant,
    waiters: Vec<Sender<Record>>,
    /// Whether its main window was seen: it is answered once the application's version has been
    /// read through the wine server, and its time limit no longer counts.
    seen: bool,
    /// Whether every start it answers asked for no window, as start on login does: its main
    /// windows are closed when it is answered, as their close buttons would.
    hidden: bool,
}

/// The installed application's version as the Supervisor knows it, read at every Session start and
/// end (spec, Compatibility list and LINE's version): from the registry files as the Supervisor
/// starts, as the last Session left them; through the wine server once a start's first main window
/// shows, by when an application that updates itself as it starts, as LINE does, has done so, or
/// at once for an adopted Session; and from the files again as the Session ends, when the wine
/// server has written them out. Each change is noted in the session log with what the
/// Compatibility list in use says of the new version.
struct Version {
    /// The version last read; `None` when it could not be read or nothing is installed.
    known: Option<String>,
    /// A read through the wine server under way.
    reading: Option<Receiver<Result<Option<String>, String>>>,
    /// Whether the Session's start was read.
    read: bool,
    /// Whether the start is to be read now, without waiting for a main window: for an adopted
    /// Session.
    due: bool,
}

/// What the thread that runs a stop reports.
enum StopEvent {
    /// A level begins, or what came of the close level's requests.
    Told(session::Report),
    /// The stop is over.
    Done(Result<Option<Level>, Failure>),
}

/// A stop under way, on a thread of its own.
struct Stopping {
    events: Receiver<StopEvent>,
    /// The clients that asked for it.
    requesters: Vec<Sender<Record>>,
    /// The records of the levels begun so far, for a client that asks while it runs.
    begun: Vec<Record>,
    /// When a start that saw no main window in time began it: why, and the starts to answer.
    no_window: Option<(String, Vec<Sender<Record>>)>,
}

/// Whether the Supervisor goes on.
#[derive(Debug, PartialEq, Eq)]
enum Flow {
    Continue,
    End,
}

struct Supervisor {
    /// The Environment's locks, held while this process is its Supervisor.
    locks: Option<(File, File)>,
    /// The control socket.
    socket: PathBuf,
    paths: Paths,
    name: String,
    environment: Environment,
    profile: Profile,
    wine: Option<PathBuf>,
    /// The selected Runtime's identifier, by which the Compatibility list judges a version.
    runtime_id: String,
    timeout: Duration,
    display: Option<Display>,
    /// Until when the Supervisor leaves alone a display it could not connect to.
    display_quiet: Option<Instant>,
    log: SessionLog,
    /// The clients that are told each new status ([`Request::Subscribe`]).
    subscribers: Vec<(Sender<Record>, Weak<()>)>,
    last: Option<Record>,
    probe: Probe,
    /// The programs this Supervisor started that have not ended yet.
    children: Vec<Child>,
    starting: Option<Starting>,
    showing: Vec<(Instant, Sender<Record>)>,
    /// Requests that wait for the tray icon, to double-click it: those made since the Tray bridge
    /// was asked to keep it, and starts that found none, as the application may be ending. Each
    /// with its deadline and what was noted before it.
    awaiting_icon: Vec<(Instant, Sender<Record>, Option<Before>)>,
    /// Whether the Tray bridge was asked to keep the tray icon ([`Supervisor::keep_icon`]).
    icon_kept: bool,
    stopping: Option<Stopping>,
    /// Starts and shows that came during a stop, for after it.
    deferred: Vec<Request>,
    seen_main: bool,
    ever_members: bool,
    idle_since: Instant,
    /// Answers sent once the Supervisor has let go of the Environment.
    farewell: Vec<(Sender<Record>, Record)>,
    /// The Tray bridge, while it runs.
    bridge: Option<Bridge>,
    /// How many of the bridge's events the session log has.
    tray_noted: u64,
    /// Whether a picture of the icon no tray rule knows was seen in the Session, which the
    /// session log says once.
    unrecognised: bool,
    /// The status record the session log holds last: without `unread`.
    logged: Option<Record>,
    /// What `notifications.mode` asked for, as it started.
    notifications: Notifications,
    /// The arrivals, as the burst rule counts them: a Popup, or the Unread indicator turning to yes.
    arrivals: Arrivals,
    /// The Unread indicator at the last look.
    last_unread: &'static str,
    /// The tiling compositor of the session, which the Supervisor asks what it holds, and, while
    /// `compositor.rules` is on, asks for its Compositor rules.
    compositor: Option<Compositor>,
    /// Whether `compositor.rules` is on.
    rules: bool,
    /// The look for the main window a start or a show request asked for, while
    /// `compositor.rules` is on.
    bringing: Option<Look>,
    /// Until when the Supervisor asks the compositor nothing, after a question it did not answer.
    compositor_quiet: Option<Instant>,
    /// The application's version as read at the Session's start and end.
    version: Version,
    /// The daily fetch of the Compatibility list.
    daily: compatibility::fetch::Daily,
    /// The daily look for a newer version of ya-line.
    looks: crate::update::Daily,
    /// The Native notification of a Runtime update.
    runtime_notice: RuntimeNotice,
    /// The variables of the input method Wine is set up for, which Wine's processes alone get.
    wine_input: Vec<(&'static str, std::ffi::OsString)>,
    /// The locale every Wine process of the Session runs in ([`session_locale`]).
    locale: Locale,
    /// The watch that deletes the Zone marks the application's saves leave, until the end.
    zone: Option<zone::Watch>,
    /// The way to the Supervisor's own requests, for its threads.
    requests: Sender<Request>,
}

/// The moment before a request, as a look takes it: the workspace that had the focus, where the
/// user asked from; the Session's processes, so that a program the request started, and every
/// program that one started in turn, counts as started after it, however soon it came; and the
/// main windows the compositor held, each with whether it was urgent. Noted after the request, a
/// program started at once would count as one that was there, and the look would take a window
/// that was there for the one asked for (seen with a program slow to tell the running one).
struct Before {
    from: Option<String>,
    members: Vec<procs::Process>,
    windows: HashMap<u32, bool>,
}

/// A look for the main window a start or a show request asked for, to bring it into view, once,
/// when the compositor holds it where it does not show it.
struct Look {
    /// Until when it looks.
    until: Instant,
    /// The workspace that had the focus when it began: where the user asked from.
    from: Option<String>,
    /// The main windows the compositor held as it began, each with whether it was urgent. The
    /// window asked for is one the compositor takes after, or one the application asks since to
    /// be shown, which the compositor marks urgent: not another of its windows that was there.
    before: HashMap<u32, bool>,
    /// For a show request, when the first window the compositor held already is taken for the
    /// one asked for, when the application showed none anew.
    settle: Option<Settling>,
}

/// When a show request's look may take a window the compositor held already for the one asked
/// for: not while a program the request started runs, as the application started again, which
/// tells the running one to show itself (as LINE's launcher starts LINE, and ends, and LINE ends
/// once it told), and a moment after the last of them ended; at the most a while after the
/// request.
#[derive(Debug)]
struct Settling {
    /// The Session's processes as the request came, but the one it started.
    before: HashSet<u32>,
    /// When the look may take such a window, once no program the request started runs.
    at: Option<Instant>,
    /// When it may in any case.
    at_most: Instant,
}

impl Settling {
    fn new(members: &[procs::Process], started: u32, now: Instant) -> Self {
        Self {
            before: members
                .iter()
                .map(|p| p.pid)
                .filter(|pid| *pid != started)
                .collect(),
            at: None,
            at_most: now + SETTLE_AT_MOST,
        }
    }

    /// Whether the look may take a window the compositor held already, with the Session's
    /// processes `members` now: a program that started after the request and runs puts it off.
    fn settled(&mut self, members: &[procs::Process], now: Instant) -> bool {
        if members.iter().any(|p| !self.before.contains(&p.pid)) {
            self.at = None;
        } else if self.at.is_none() {
            self.at = Some(now + SETTLE);
        }
        self.at.is_some_and(|at| now >= at) || now >= self.at_most
    }
}

/// The compositor of the Host's session, and whether `compositor.rules` is on, as the session log
/// notes them. i3 names its IPC socket on the display's root window too, for a Supervisor started
/// where `I3SOCK` is not set.
fn start_compositor(
    config: &Config,
    display: Option<&Display>,
    name: &str,
    log: &mut SessionLog,
) -> (Option<Compositor>, bool) {
    let on = config.value(compositor::SETTING) == "true";
    let root_socket = display
        .and_then(|display| display.root_text("I3_SOCKET_PATH"))
        .map(std::path::PathBuf::from);
    let found = Compositor::detect(|variable| std::env::var_os(variable), root_socket);
    log.write(
        &event(name, "compositor")
            .field("kind", found.as_ref().map_or("none", |c| c.kind.name()))
            .field("rules", if on { "on" } else { "off" }),
    );
    (found, on)
}

/// The name GNOME Shell gives itself as the window manager (`_NET_WM_NAME` of the window the root
/// window's `_NET_SUPPORTING_WM_CHECK` names), Ubuntu's session's and GNOME's own.
const GNOME_SHELL: &str = "GNOME Shell";

/// The name wlroots' window manager for X windows gives itself, sway's and that of the other
/// compositors made with wlroots.
const WLROOTS: &str = "wlroots wm";

/// What the Popup watch does besides telling of Popups, as the Supervisor started.
#[derive(Debug, Clone)]
struct Duties {
    /// Keep the application's override-redirect windows from sway's keyboard focus.
    no_focus: bool,
    /// Hide the application's Shadow windows.
    hide_shadows: bool,
    /// Hide a main window the application minimized and the window manager shows all the same, as
    /// sway and i3 do, and GNOME's at times.
    hide_minimized: popups::HideMinimized,
    /// Take back the attention the application asks for its windows, which GNOME Shell turns into
    /// a banner of its own that holds the Native notifications back.
    clear_attention: bool,
    /// Have the windows the App profile floats float, as sway and i3 would tile them.
    float: bool,
    /// Have this compositor frame the application's windows it shows without a frame, and take
    /// back the full screen Wine puts them in as they map, as sway and i3 let them cover their
    /// monitor.
    frame: Option<Compositor>,
    /// Lay Resize zones on these sides inside the edges of each window the application draws its own
    /// frame for, whose Shadow windows no longer resize it, but a main window the compositor frames;
    /// `None` for none.
    zones: Option<popups::zones::Sides>,
    /// Take the shape from the application's windows that blend by their own alpha, as wlroots'
    /// window manager shows what a shape leaves out, and shows it black.
    take_shapes: bool,
}

/// The Native notification of a Runtime update: the Supervisor tells, once, of the Runtime the
/// Compatibility list recommends in place of the one in use, which the Launcher window offers to
/// update to, whatever `notifications.mode` says, as the Launcher window may not be open
/// (`docs/session.md`).
struct RuntimeNotice {
    /// The language the notification speaks, the Launcher window's.
    language: menu::Language,
    /// The connection to the notification service it goes through, made once it is first wanted.
    notifier: Option<Notifier>,
    /// The Runtime it was last asked to tell of in this Session: one attempt for each.
    asked: Option<String>,
}

impl std::fmt::Debug for RuntimeNotice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeNotice")
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}

/// What `notifications.mode` asks of the Supervisor, as it started, and what serves it.
struct Notifications {
    mode: Mode,
    /// What a Native notification says, in the Launcher window's language.
    words: Words,
    /// The connection to the notification service, in native and both modes.
    notifier: Option<Notifier>,
    /// Whether a notification service serves the session bus, asked on a thread of its own: the
    /// status's `notifications`, in every mode.
    service: notify::ServiceWatch,
    delivery: Delivery,
    /// The Popup watch, in native and both modes, while the Shadow windows are hidden, and on sway
    /// with the Compositor rules on; and how to start it again, there when it is wanted.
    watch: Option<popups::Watch>,
    start_watch: Option<Box<dyn Fn() -> Result<popups::Watch, String>>>,
    /// When the watch is started again.
    retry: Retry,
    /// Whether the watch hides the Popups: in native mode, while Native notifications can go in
    /// their place.
    hide: Arc<std::sync::atomic::AtomicBool>,
}

impl std::fmt::Debug for Notifications {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notifications")
            .field("mode", &self.mode)
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

/// Whether Native notifications can go in the Popups' place.
#[derive(Debug)]
struct Delivery {
    /// The notification service, as the session log noted it last.
    service: &'static str,
    /// Whether the last notification could not be sent, unless the service changed since.
    failed: bool,
}

impl Delivery {
    fn new(service: &'static str) -> Self {
        Self {
            service,
            failed: false,
        }
    }

    /// Notes the service as it is now, and tells whether it changed.
    fn follow(&mut self, service: &'static str) -> bool {
        let changed = service != self.service;
        if changed {
            *self = Self::new(service);
        }
        changed
    }

    /// Notes whether a notification went.
    fn tried(&mut self, went: bool) {
        self.failed = !went;
    }

    /// Whether the next notification is taken to go: a service is there, and the last one went.
    fn works(&self) -> bool {
        self.service == status::notifications::SERVICE && !self.failed
    }
}

/// How long a Popup watch that ended, or could not start, waits before it is started again.
const WATCH_AGAIN: Duration = Duration::from_secs(5);

/// When a Popup watch that ended, or could not start, is started again, and what the session log
/// notes of the tries: a failure once until a start succeeds, and that start.
#[derive(Debug)]
struct Retry {
    /// When the watch was last started, or tried.
    tried: Instant,
    /// Whether the last try failed.
    failed: bool,
}

impl Retry {
    fn new(now: Instant) -> Self {
        Self {
            tried: now,
            failed: false,
        }
    }

    /// Whether to try now: the watch does not run (it never started, could not, or ended) and
    /// [`WATCH_AGAIN`] has passed since the last try.
    fn due(&self, running: bool, now: Instant) -> bool {
        !running && now.saturating_duration_since(self.tried) >= WATCH_AGAIN
    }

    /// Notes a try at `now` that `succeeded`, and gives what the session log notes of it: `failed`
    /// for the first failure after a start, `started` for the first start after a failure.
    fn tried(&mut self, succeeded: bool, now: Instant) -> Option<&'static str> {
        self.tried = now;
        let note = match (succeeded, self.failed) {
            (false, false) => Some("failed"),
            (true, true) => Some("started"),
            _ => None,
        };
        self.failed = !succeeded;
        note
    }
}

/// How long a burst of arrivals lasts past its latest: one Native notification goes for each.
const BURST: Duration = Duration::from_secs(10);

/// The burst rule: one Native notification goes for the first arrival of a burst, which lasts
/// while arrivals come less than [`BURST`] apart.
#[derive(Debug, Default)]
pub struct Arrivals {
    /// When the latest arrival came.
    last: Option<Instant>,
}

impl Arrivals {
    /// Notes an arrival at `now`, and tells whether a Native notification goes for it: whether it
    /// begins a burst.
    pub fn notifies(&mut self, now: Instant) -> bool {
        let burst = self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < BURST);
        self.last = Some(now);
        !burst
    }
}

impl Supervisor {
    fn run(&mut self, incoming: &Receiver<Request>) {
        let mut next_tick = Instant::now();
        loop {
            let wait = next_tick.saturating_duration_since(Instant::now());
            match incoming.recv_timeout(wait) {
                Ok(request) => {
                    if self.handle(request) == Flow::End {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                // No more connections can come; the Session is still looked after.
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(wait),
            }
            // Requests that keep coming do not hold the look at the Session back.
            if Instant::now() >= next_tick {
                next_tick = Instant::now() + TICK;
                if self.tick() == Flow::End {
                    break;
                }
            }
        }
        self.end();
    }

    /// Connects to the display when the Supervisor has no connection to it, unless it could not
    /// connect a moment ago.
    fn reach_display(&mut self) {
        let quiet = self
            .display_quiet
            .is_some_and(|until| Instant::now() < until);
        if self.display.is_some() || quiet {
            return;
        }
        self.display = Display::open_within(SOON).ok();
        if self.display.is_none() {
            self.display_quiet = Some(Instant::now() + DISPLAY_QUIET);
        }
    }

    /// The Session now: its processes, and its application's windows when they can be counted.
    /// `None` when the process table cannot be read, as while too many clients are connected: that
    /// says nothing of the Session.
    fn look(&mut self) -> Option<(Vec<procs::Process>, Option<Windows>)> {
        let members = procs::look(&self.environment.prefix()).ok()?;
        if members.is_empty() {
            return Some((members, Some(Windows::default())));
        }
        self.reach_display();
        let windows = match &self.display {
            Some(display) => match Windows::count(display, &members, &self.profile) {
                Ok(windows) => Some(windows),
                Err(_) => {
                    // The display went away; the next look tries to reach it again.
                    self.display = None;
                    None
                }
            },
            None => None,
        };
        Some((members, windows))
    }

    /// The status now, as subscribers and the log see it, when the Session can be told.
    fn status(&mut self) -> Option<(Record, Vec<procs::Process>, Option<Windows>)> {
        let (members, windows) = self.look()?;
        let (tray, unread) = self.tray();
        let view = SessionView {
            members: members.len(),
            windows,
            supervisor: self.locks.is_some(),
            supervisor_version: self.locks.is_some().then_some(crate::version::VERSION),
            tray: Some(tray),
            unread: Some(unread),
            notifications: Some(self.notifications.service.now()),
            version: Some(self.version.known.clone()),
        };
        let record = status::snapshot_with(&self.paths, &self.name, &mut self.probe, &view);
        Some((record, members, windows))
    }

    /// Where the application's tray icon shows: in an XEmbed tray of the Host's, which the display
    /// tells, or at a StatusNotifierItem host, which the bridge tells; and the Unread indicator,
    /// which the bridge tells while it holds the icon.
    fn tray(&mut self) -> (&'static str, &'static str) {
        self.reach_display();
        let owner = self.display.as_ref().map(Display::tray_owner);
        if matches!(owner, Some(Err(_))) {
            self.display = None;
        }
        let mut presented = Some(false);
        let mut unread = status::unread::UNKNOWN;
        if let Some(bridge) = &self.bridge {
            let state = bridge.state();
            // Another Environment's bridge that holds the selection leaves this Session's icon
            // undocked.
            presented = Some(state.host && state.manager);
            self.log_bridge(&state);
            // Observed only while the bridge holds the selection, and with it the icon.
            if state.manager {
                unread = self.unread(&state.looks);
            }
        }
        // Nothing was unread, and something is: it arrived, whether a Popup showed or not.
        if self.last_unread == status::unread::NO && unread == status::unread::YES {
            self.arrived();
        }
        self.last_unread = unread;
        (
            status::tray::of(owner.and_then(Result::ok), presented),
            unread,
        )
    }

    /// The Unread indicator by what the pictures of the icons the bridge holds show; unknown
    /// while it holds none. The first picture no tray rule knows in the Session is noted in the
    /// session log, by its state alone: an icon that blinks into such a picture would otherwise
    /// write a line with each blink.
    fn unread(&mut self, looks: &[(u32, tray::Looks)]) -> &'static str {
        if !self.unrecognised && looks.iter().any(|(_, looks)| looks.state.is_none()) {
            self.unrecognised = true;
            self.log
                .write(&event(&self.name, "icon").field("state", "unrecognised"));
        }
        let profile = &self.profile;
        status::unread::of(looks.iter().map(|(_, looks)| {
            let state = looks.state.as_deref()?;
            profile
                .tray
                .iter()
                .find(|known| known.state == state)
                .map(|known| known.unread)
        }))
    }

    /// Writes what the bridge did since the last time into the session log; it is Structural
    /// signals only.
    fn log_bridge(&mut self, state: &tray::State) {
        let new = usize::try_from(state.noted.saturating_sub(self.tray_noted))
            .unwrap_or(usize::MAX)
            .min(state.events.len());
        for note in &state.events[state.events.len() - new..] {
            self.log
                .write(&event(&self.name, "tray").field("note", note.as_str()));
        }
        self.tray_noted = state.noted;
    }

    /// Notes in the session log what the watch for Zone marks told: counts and kinds, never a
    /// file's name.
    fn follow_zone(&mut self) {
        let told = self
            .zone
            .as_ref()
            .map(zone::Watch::reports)
            .unwrap_or_default();
        for report in &told {
            self.log.write(&zone_record(&self.name, report));
        }
    }

    fn publish(&mut self, record: &Record) {
        if self.last.as_ref() == Some(record) {
            return;
        }
        self.subscribers
            .retain(|(subscriber, _)| subscriber.send(record.clone()).is_ok());
        // The session log keeps neither the Unread indicator nor the counts of Popups and Shadow
        // windows, so that it does not keep when messages arrived: it goes into Diagnostic
        // reports.
        let logged = record
            .clone()
            .without("unread")
            .without("windows.popup")
            .without("windows.shadow");
        if self.logged.as_ref() != Some(&logged) {
            self.log.write(&logged);
            self.logged = Some(logged);
        }
        self.last = Some(record.clone());
    }

    fn tick(&mut self) -> Flow {
        if self.follow_stop() == Flow::End {
            return Flow::End;
        }
        self.children
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        self.follow_notifications();
        self.follow_version();
        self.follow_zone();
        if let Some(attempt) = self.daily.tick(&self.paths) {
            self.log.write(
                &event(&self.name, "compatibility")
                    .field("outcome", attempt.outcome.map_or("", |o| o.name()))
                    .field("reason", attempt.reason),
            );
        }
        if let Some(attempt) = self.looks.tick(&self.paths) {
            self.log.write(
                &event(&self.name, "update")
                    .field("outcome", attempt.outcome.map_or("", |o| o.name()))
                    .field("reason", attempt.reason),
            );
        }
        if !self.awaiting_icon.is_empty() {
            self.click_awaited_icon();
        }
        // A look that cannot tell the Session decides nothing: the next one may.
        let Some((record, members, windows)) = self.status() else {
            return Flow::Continue;
        };
        self.publish(&record);
        self.tell_runtime_update(&record);

        let unmapped = windows.is_some_and(|w| w.main == 0);
        let waiting = self.starting.is_some() || !self.showing.is_empty();
        // One look at the compositor's tree a tick, and only when something asks for it.
        let held = if self.bringing.is_some() || (waiting && unmapped) {
            self.held_main_windows(&members)
        } else {
            Ok(Vec::new())
        };
        self.bring_first_window(&held, &members);
        // A start or a show request counts a main window the compositor holds, unmapped, where it
        // does not show it, as i3 does with one it opens on a workspace not shown: the
        // application showed it. One it holds where it shows it, it is about to map, as i3 maps a
        // window a moment after it takes it: the start waits for that, so that what it answers
        // and the status agree.
        let held =
            waiting && unmapped && held.is_ok_and(|held| held.iter().any(|window| !window.shown));
        let shown = windows.is_some_and(|w| w.main > 0) || held;
        if let Some(starting) = &mut self.starting {
            starting.seen |= shown;
        }
        // The Session's start is read once its first main window has shown, and the start is
        // answered once it has been, whether the window still shows then or not, so that its
        // status and the next one tell the version the Session runs.
        let seen = self.starting.as_ref().is_some_and(|s| s.seen);
        if (self.version.due || seen) && !self.version.read && self.version.reading.is_none() {
            self.read_version();
        }
        if shown && !self.seen_main {
            self.seen_main = true;
            self.log.write(&event(&self.name, "window"));
        }
        if seen
            && self.version.reading.is_none()
            && let Some(starting) = self.starting.take()
        {
            if starting.hidden {
                self.hide_after_start();
            }
            self.log.write(&event(&self.name, "started"));
            for waiter in starting.waiters {
                let _ = waiter.send(record.clone());
                let _ = waiter.send(event(&self.name, "started"));
            }
        }
        if shown {
            for (_, waiter) in self.showing.drain(..) {
                let _ = waiter.send(record.clone());
                let _ = waiter.send(event(&self.name, "shown"));
            }
        }
        let now = Instant::now();
        self.showing.retain(|(deadline, waiter)| {
            if now < *deadline {
                return true;
            }
            let _ = waiter.send(codes::SESSION_SHOW_FAILED.record(Some(&format!(
                "no main window within {} seconds",
                SHOW_TIME.as_secs()
            ))));
            false
        });
        if !members.is_empty() {
            self.ever_members = true;
        }
        // A stop under way decides the end itself.
        if self.stopping.is_some() {
            return Flow::Continue;
        }
        // A program this Supervisor started that has not ended may be about to become the
        // Session, between one program and the next it runs.
        let gone = members.is_empty() && self.children.is_empty();
        if let Some(starting) = &self.starting {
            if gone {
                self.fail_start(
                    codes::SESSION_EXITED_EARLY,
                    "no program of it runs any more",
                );
                return Flow::End;
            }
            if !starting.seen && starting.since.elapsed() >= self.timeout {
                let reason = format!(
                    "no main window within {} seconds ({START_TIMEOUT_SETTING})",
                    self.timeout.as_secs()
                );
                let waiters = self.starting.take().map(|s| s.waiters).unwrap_or_default();
                self.begin_stop(Vec::new(), Some((reason, waiters)));
            }
            return Flow::Continue;
        }
        if gone {
            if self.ever_members {
                self.log.write(&event(&self.name, "ended"));
                return Flow::End;
            }
            if self.idle_since.elapsed() >= IDLE_LIMIT {
                return Flow::End;
            }
        }
        Flow::Continue
    }

    /// Answers every waiting start with an error, once the Supervisor has let go of the
    /// Environment.
    fn fail_start(&mut self, code: Code, reason: &str) {
        let error = code.record(Some(reason));
        self.log.write(&error);
        if let Some(starting) = self.starting.take() {
            for waiter in starting.waiters {
                self.farewell.push((waiter, error.clone()));
            }
        }
    }

    fn handle(&mut self, request: Request) -> Flow {
        if let Some(stopping) = &mut self.stopping {
            match request {
                Request::Subscribe(subscriber, served) => self.subscribe(subscriber, served),
                Request::Stop(waiter) => {
                    for record in &stopping.begun {
                        let _ = waiter.send(record.clone());
                    }
                    stopping.requesters.push(waiter);
                }
                Request::OpenUrl(url, waiter) => self.open_url(&url, &waiter),
                Request::Note(record) => self.log.write(&record),
                // The Session is ending: a browser it started goes on, and is ended with it.
                Request::Browser(found) => {
                    procs::resume_if_same(found.pid, found.start);
                }
                // The Session is ending: what the tray asked of it is moot, and so is what
                // arrives.
                Request::Tray(_)
                | Request::Popup
                | Request::Notification
                | Request::RuntimeNotification => {}
                other => self.deferred.push(other),
            }
            return Flow::Continue;
        }
        match request {
            Request::Subscribe(subscriber, served) => {
                self.subscribe(subscriber, served);
                Flow::Continue
            }
            Request::Start(waiter, hidden) => self.start(waiter, hidden),
            Request::Show(waiter) => {
                self.show(waiter);
                Flow::Continue
            }
            Request::Stop(waiter) => {
                self.begin_stop(vec![waiter], None);
                Flow::Continue
            }
            Request::OpenUrl(url, waiter) => {
                self.open_url(&url, &waiter);
                Flow::Continue
            }
            Request::Tray(happened) => {
                self.act_on_tray(happened);
                Flow::Continue
            }
            Request::Popup => {
                self.arrived();
                Flow::Continue
            }
            Request::Notification => {
                self.log
                    .write(&event(&self.name, "notification").field("action", "show"));
                self.show_from_tray();
                Flow::Continue
            }
            Request::RuntimeNotification => {
                let mut record = event(&self.name, "notification").field("action", "open");
                if let Err(reason) = appimage::open_window(&self.paths) {
                    record = record.field("failed", reason);
                }
                self.log.write(&record);
                Flow::Continue
            }
            Request::Note(record) => {
                self.log.write(&record);
                Flow::Continue
            }
            Request::Browser(found) => {
                self.hand_on_folder(found);
                Flow::Continue
            }
        }
    }

    /// Opens a link the application opened, when it is a web link, with the Host's opener in the
    /// launch environment (`docs/handoff.md`). The session log notes what kind of link it was and
    /// what came of it, never the link.
    fn open_url(&mut self, url: &str, waiter: &Sender<Record>) {
        let scheme = crate::handoff::scheme_of(url);
        if scheme == crate::handoff::Scheme::File {
            self.open_file(url, waiter);
            return;
        }
        let logged = event(&self.name, "handoff").field("scheme", scheme.name());
        if !scheme.opened() {
            self.log.write(&logged.field("result", "refused"));
            let _ = waiter.send(codes::HANDOFF_REFUSED.record(Some(&format!(
                "a link of the kind {} is not handed to the Host",
                scheme.name()
            ))));
            return;
        }
        match crate::handoff::open(url) {
            Ok(()) => {
                self.log.write(&logged.field("result", "opened"));
                let _ = waiter.send(Record::new("handoff").field("result", "opened"));
            }
            Err(reason) => {
                self.log
                    .write(&logged.field("result", "failed").field("reason", &reason));
                let _ = waiter.send(codes::HANDOFF_FAILED.record(Some(&reason)));
            }
        }
    }

    /// What the application's Wine processes get besides the Prefix's variables: the input
    /// method's, and what `folders.dialogs` says, read at each start, so
    /// that a change reaches the application when it starts again.
    fn wine_extra(&self) -> Vec<(&'static str, std::ffi::OsString)> {
        use crate::handoff::{DIALOGS_SETTING, DialogMode};
        let mode = Config::load(&self.paths).map_or(DialogMode::Native, |c| {
            DialogMode::from_setting(&c.value(DIALOGS_SETTING))
        });
        let mut extra = self.wine_input.clone();
        extra.extend(mode.wine_variables());
        extra
    }

    /// Opens a file the application opened, which Wine's browser helper hands on as a `file:` link,
    /// with the Host's opener, as `files.open_with` says: only a file in the Prefix or in a
    /// shared folder, and never a program. The session log notes the mode and what came of it,
    /// never the file (ADR 0006). It is looked at on a thread of its own, as a shared folder may
    /// give no answer.
    fn open_file(&mut self, url: &str, waiter: &Sender<Record>) {
        use crate::handoff::{self, FileMode};
        let config = Config::load(&self.paths).ok();
        let mode = config.as_ref().map_or(FileMode::Native, |c| {
            FileMode::from_setting(&c.value(handoff::FILES_SETTING))
        });
        let note = event(&self.name, "open-file").field("mode", mode.name());
        let prefix = self.environment.prefix();
        let (url, waiter, requests) = (url.to_owned(), waiter.clone(), self.requests.clone());
        std::thread::spawn(move || {
            let file = if mode == FileMode::Wine {
                Err("setting")
            } else {
                let roots = || config.map_or_else(Vec::new, |c| handoff::shared_roots(&c, &prefix));
                handoff::file_to_open(&url, &prefix, roots).map_err(handoff::FileRefused::name)
            };
            let (note, answer) = match file.map(|file| handoff::open_file(&file)) {
                Ok(Ok(())) => (
                    note.field("result", "opened"),
                    Record::new("handoff").field("result", "opened"),
                ),
                Ok(Err(reason)) => (
                    note.field("result", "failed").field("reason", &reason),
                    codes::HANDOFF_FAILED.record(Some(&reason)),
                ),
                Err(reason) => (
                    note.field("result", "refused").field("reason", reason),
                    codes::HANDOFF_REFUSED.record(Some(&format!(
                        "the file is not handed to the Host: {reason}"
                    ))),
                ),
            };
            let _ = requests.send(Request::Note(note));
            let _ = waiter.send(answer);
        });
    }

    /// Hands the folder a file browser of Wine's was started for to the Host ([`hand_on`]), on a
    /// thread of its own, as a shared folder may give no answer and a file manager may take a while
    /// to start.
    fn hand_on_folder(&mut self, found: crate::browsers::Found) {
        let config = Config::load(&self.paths).ok();
        let prefix = self.environment.prefix();
        let note = event(&self.name, "open-folder");
        let requests = self.requests.clone();
        std::thread::spawn(move || {
            let note = hand_on(&found, config.as_ref(), &prefix, note);
            let _ = requests.send(Request::Note(note));
        });
    }

    /// Tells of the Runtime the status offers to update to (`runtime.update`), in one Native
    /// notification whose click opens the Launcher window: once for each Runtime the Compatibility
    /// list recommends, as the file the update told of names it ([`runtime::told`]), and once a
    /// notification service serves the session bus. A notification that cannot go is not tried
    /// again in the Session; the session log notes what came of it, by the Runtime's identifier.
    fn tell_runtime_update(&mut self, record: &Record) {
        let Some(id) = record.get("runtime.update").filter(|id| !id.is_empty()) else {
            return;
        };
        if self.runtime_notice.asked.as_deref() == Some(id) {
            return;
        }
        if runtime::told(&self.paths).as_deref() == Some(id) {
            self.runtime_notice.asked = Some(id.to_owned());
            return;
        }
        if self.notifications.service.now() != status::notifications::SERVICE {
            return;
        }
        self.runtime_notice.asked = Some(id.to_owned());
        let wine = record.get("runtime.update.version").unwrap_or_default();
        let words = notify::runtime_words(
            self.runtime_notice.language,
            &notify::runtime_name(self.runtime_notice.language, id, wine),
        );
        if self.runtime_notice.notifier.is_none() {
            let clicked = self.requests.clone();
            match Notifier::start(
                None,
                Arc::new(move || {
                    let _ = clicked.send(Request::RuntimeNotification);
                }),
            ) {
                Ok(notifier) => self.runtime_notice.notifier = Some(notifier),
                Err(reason) => {
                    self.log.write(
                        &event(&self.name, "runtime")
                            .field("update", id)
                            .field("told", "no")
                            .field("reason", reason),
                    );
                    return;
                }
            }
        }
        let Some(notifier) = &self.runtime_notice.notifier else {
            return;
        };
        let mut note = event(&self.name, "runtime").field("update", id);
        match notifier.send(&words) {
            Ok(_) => {
                note = note.field("told", "yes");
                if let Err(e) = runtime::note_told(&self.paths, id) {
                    note = note.field("reason", format!("not noted: {}", e.kind()));
                }
            }
            Err(reason) => note = note.field("told", "no").field("reason", reason),
        }
        self.log.write(&note);
    }

    /// Something arrived: a Popup mapped, or the Unread indicator turned from no to yes. In
    /// native and both modes the first arrival of a burst sends one Native notification, which
    /// says only that something arrived; a burst lasts while arrivals come less than [`BURST`]
    /// apart. The session log keeps none of it, nor a notification that could not be sent, so that
    /// it does not keep when messages arrived.
    fn arrived(&mut self) {
        if !self.arrivals.notifies(Instant::now()) {
            return;
        }
        let Some(notifier) = &self.notifications.notifier else {
            return;
        };
        // A notification that cannot go stops the hiding at once, so that the Popups show until
        // one goes again.
        let went = notifier.send(&self.notifications.words).is_ok();
        self.notifications.delivery.tried(went);
        if !went {
            self.follow_notifications();
        }
    }

    /// Where the compositor holds the Session's main windows, mapped or not: none without a
    /// compositor ya-line asks or a display, while the compositor is left alone after a question it
    /// did not answer, or when the display could not tell the windows, which it may at the next
    /// look.
    fn held_main_windows(&mut self, members: &[procs::Process]) -> Result<Vec<Held>, String> {
        let (Some(compositor), Some(display)) = (self.compositor_to_ask(), &self.display) else {
            return Ok(Vec::new());
        };
        let Ok(windows) = session::main_windows_mapped_or_not(display, members, &self.profile)
        else {
            return Ok(Vec::new());
        };
        let held = compositor.holding(&windows);
        if held.is_err() {
            self.compositor_quiet = Some(Instant::now() + COMPOSITOR_QUIET);
        }
        held
    }

    /// The compositor ya-line asks: none for one it does not, or while the compositor is left alone
    /// after a question it did not answer.
    fn compositor_to_ask(&self) -> Option<&Compositor> {
        let quiet = self
            .compositor_quiet
            .is_some_and(|until| Instant::now() < until);
        self.compositor.as_ref().filter(|c| c.asked() && !quiet)
    }

    /// What a look notes of the moment before its request, while `compositor.rules` is on and
    /// ya-line asks the compositor: none otherwise.
    fn note_before(&mut self) -> Option<Before> {
        if !self.rules {
            return None;
        }
        let compositor = self.compositor_to_ask()?;
        let from = compositor.focused_workspace().ok().flatten();
        let members = procs::members(&self.environment.prefix());
        let windows = self
            .held_main_windows(&members)
            .unwrap_or_default()
            .into_iter()
            .map(|held| (held.window, held.urgent))
            .collect();
        Some(Before {
            from,
            members,
            windows,
        })
    }

    /// Begins a look for the main window a start or a show request asks for, until `until`,
    /// from what was noted before the request (`before`), or, for a start, now. For a show
    /// request, `asking` is the program it started to ask the application to show itself.
    fn begin_look(&mut self, until: Instant, before: Option<Before>, asking: Option<u32>) {
        let Some(before) = before.or_else(|| self.note_before()) else {
            return;
        };
        self.bringing = Some(Look {
            until,
            from: before.from,
            before: before.windows,
            settle: asking.map(|started| Settling::new(&before.members, started, Instant::now())),
        });
    }

    /// While a look is under way, brings the main window its request asked for into view when
    /// the compositor holds it where it does not show it, such as on a workspace not shown. That
    /// window is the first the compositor took after the request, or that the application asked
    /// since to be shown, which the compositor marks urgent; for a show request after which the
    /// application showed none anew, a moment after the programs the request started ended, the
    /// first it held already (`compositor::asked_for`, `Settling`). While the user is
    /// still on the workspace they asked from, it focuses the window, which shows its workspace;
    /// otherwise it marks it urgent, rather than take them from where they went. A window the
    /// compositor shows, or keeps in its scratchpad where its user put it, ends the look with
    /// nothing asked; one it does not hold yet is looked for again at the next tick, as i3 does
    /// not map a window it opens where it is not shown. A question the compositor does not
    /// answer ends the look, and the session log says so.
    fn bring_first_window(&mut self, held: &Result<Vec<Held>, String>, members: &[procs::Process]) {
        let Some(look) = &mut self.bringing else {
            return;
        };
        let now = Instant::now();
        if now > look.until {
            self.bringing = None;
            return;
        }
        let settled = look
            .settle
            .as_mut()
            .is_some_and(|settle| settle.settled(members, now));
        let held = match held {
            Ok(held) => held,
            Err(reason) => {
                self.bringing = None;
                self.log.write(
                    &event(&self.name, "compositor")
                        .field("action", "query")
                        .field("failed", reason.clone()),
                );
                return;
            }
        };
        let Some(look) = &self.bringing else {
            return;
        };
        let Some(first) = compositor::asked_for(held, &look.before, settled).cloned() else {
            return;
        };
        let (Some(look), Some(compositor)) = (self.bringing.take(), &self.compositor) else {
            return;
        };
        let Some(ask) = Ask::for_window(&first, look.from.as_deref(), || {
            compositor.focused_workspace().ok().flatten()
        }) else {
            return;
        };
        let done = match compositor.means(ask, first.window) {
            Means::Command(command) => compositor.run(&command),
            Means::DemandAttention => match &self.display {
                Some(display) => display.demand_attention(first.window),
                None => Err("no X display".into()),
            },
        };
        let mut record = event(&self.name, "compositor").field("action", ask.name());
        if let Err(reason) = done {
            record = record.field("failed", reason);
        }
        self.log.write(&record);
    }

    /// Follows what serves notifications: notes a change of the service in the session log,
    /// has the Popup watch hide the Popups only while Native notifications can go in their place
    /// (native mode, a connection to the service, the service there and the last notification
    /// gone), and starts a watch that ended, as when its display failed, or that could not start,
    /// again while the display can be reached.
    fn follow_notifications(&mut self) {
        let service = self.notifications.service.now();
        if self.notifications.delivery.follow(service) {
            self.log
                .write(&event(&self.name, "notifications").field("service", service));
        }
        let hide = self.notifications.mode == Mode::Native
            && self.notifications.notifier.is_some()
            && self.notifications.delivery.works();
        self.notifications
            .hide
            .store(hide, std::sync::atomic::Ordering::SeqCst);
        let running = self
            .notifications
            .watch
            .as_ref()
            .is_some_and(|watch| !watch.ended());
        let now = Instant::now();
        if let Some(start_watch) = &self.notifications.start_watch
            && self.display.is_some()
            && self.notifications.retry.due(running, now)
        {
            if self.notifications.watch.is_some() {
                self.log
                    .write(&event(&self.name, "popups").field("watch", "ended"));
            }
            let (watch, reason) = match start_watch() {
                Ok(watch) => (Some(watch), None),
                Err(reason) => (None, Some(reason)),
            };
            let note = self.notifications.retry.tried(watch.is_some(), now);
            self.notifications.watch = watch;
            if let Some(note) = note {
                let mut record = event(&self.name, "popups").field("watch", note);
                if let Some(reason) = reason {
                    record = record.field("reason", reason);
                }
                self.log.write(&record);
            }
        }
    }

    /// Does what the bridge's item was asked: an activation shows the application when it is
    /// hidden and hides it when it is shown; the menu shows it, opens the Launcher window, or
    /// ends the Session as `ya-line stop` does.
    fn act_on_tray(&mut self, happened: tray::Event) {
        let entry = match happened {
            tray::Event::Activated(_) => None,
            tray::Event::Chosen(index) => match menu::Entry::at(index) {
                Some(entry) => Some(entry),
                None => return,
            },
        };
        let action = match entry {
            None => "activate",
            Some(menu::Entry::Show) => "show",
            Some(menu::Entry::Open) => "open",
            Some(menu::Entry::Quit) => "quit",
        };
        self.log
            .write(&event(&self.name, "tray").field("action", action));
        match entry {
            None => self.toggle(),
            Some(menu::Entry::Show) => self.show_from_tray(),
            Some(menu::Entry::Open) => {
                if let Err(reason) = appimage::open_window(&self.paths) {
                    self.log.write(
                        &event(&self.name, "tray")
                            .field("action", "open")
                            .field("failed", reason),
                    );
                }
            }
            Some(menu::Entry::Quit) => {
                if !procs::members(&self.environment.prefix()).is_empty() {
                    self.begin_stop(Vec::new(), None);
                }
            }
        }
    }

    /// Closes the main windows of a start that asked for none, as start on login does, once it has
    /// shown them: as their close buttons do, which an application that lives in the tray takes as
    /// hiding there. Those a compositor holds without showing them are closed too.
    fn hide_after_start(&mut self) {
        let Some(display) = &self.display else {
            return;
        };
        let members = procs::members(&self.environment.prefix());
        let windows = session::main_windows_mapped_or_not(display, &members, &self.profile)
            .unwrap_or_default();
        self.log.write(
            &event(&self.name, "hide")
                .field("start", "hidden")
                .field("windows", windows.len().to_string()),
        );
        for window in windows {
            let _ = display.close(window);
        }
    }

    /// Hides the application's main windows when any is shown, as their close buttons do, which
    /// an application that lives in the tray takes as hiding there; shows the application
    /// otherwise. On sway and i3 a main window on a workspace not shown is mapped, and out of
    /// sight: it is not shown, and the application is shown, as a hidden one is. One in the
    /// scratchpad, where its user put it, counts as shown, and is hidden.
    fn toggle(&mut self) {
        let members = procs::members(&self.environment.prefix());
        if members.is_empty() {
            return;
        }
        let shown = self.display.as_ref().map(|display| {
            let mapped =
                session::main_windows(display, &members, &self.profile).unwrap_or_default();
            match self.compositor_to_ask().map(|c| c.holding(&mapped)) {
                Some(Ok(held)) => mapped
                    .into_iter()
                    .filter(|window| {
                        held.iter()
                            .find(|h| h.window == *window)
                            .is_none_or(|h| h.shown || h.workspace.is_none())
                    })
                    .collect(),
                _ => mapped,
            }
        });
        match (shown, &self.display) {
            (Some(shown), Some(display)) if !shown.is_empty() => {
                self.log.write(&event(&self.name, "hide"));
                for window in shown {
                    let _ = display.close(window);
                }
            }
            _ => self.show_from_tray(),
        }
    }

    /// Shows the application as `ya-line show` does, with nobody waiting for the answer.
    fn show_from_tray(&mut self) {
        let (nobody, _) = mpsc::channel();
        self.show(nobody);
    }

    /// Tells a client the status, and then each new one ([`Supervisor::publish`]). The ones that
    /// have gone are let go here too, as the status may stay the same for days.
    fn subscribe(&mut self, subscriber: Sender<Record>, served: Weak<()>) {
        self.subscribers
            .retain(|(_, served)| served.strong_count() > 0);
        let now = match &self.last {
            Some(last) => Some(last.clone()),
            None => self.status().map(|(record, ..)| record),
        };
        if let Some(now) = now {
            let _ = subscriber.send(now);
        }
        self.subscribers.push((subscriber, served));
    }

    fn show(&mut self, waiter: Sender<Record>) {
        // A start under way shows the window by itself.
        if self.starting.is_some() {
            self.showing.push((Instant::now() + SHOW_TIME, waiter));
            return;
        }
        if !session::runs(&self.environment.prefix()) {
            let _ = waiter.send(codes::SESSION_NOT_RUNNING.record(None));
            return;
        }
        self.ask_to_show(waiter, false);
    }

    /// Asks the running application to show its window, for a show request or, as `starts` says,
    /// for a start.
    fn ask_to_show(&mut self, waiter: Sender<Record>, starts: bool) {
        let Some(wine) = self.wine.clone() else {
            let _ = waiter.send(codes::RUNTIME_NOT_FOUND.record(Some("the Runtime is not there")));
            return;
        };
        self.log.write(&event(&self.name, "show"));
        let before = self.note_before();
        // Where no tray holds the selection, Wine docks the tray icon nowhere: the bridge keeps it
        // from now on.
        if self.keep_icon() {
            self.icon_kept = true;
        }
        let members: Vec<u32> = procs::members(&self.environment.prefix())
            .iter()
            .map(|p| p.pid)
            .collect();
        let asked = session::ask_to_show(
            &wine,
            &self.environment,
            &self.profile,
            self.display.as_ref(),
            &members,
            &self.locale,
            &self.wine_extra(),
        );
        match asked {
            Ok(session::Asked::Program(child)) => {
                let asking = child.id();
                self.children.push(child);
                self.showing.push((Instant::now() + SHOW_TIME, waiter));
                self.begin_look(Instant::now() + SHOW_TIME, before, Some(asking));
            }
            Ok(session::Asked::Clicked) => {
                self.showing.push((Instant::now() + SHOW_TIME, waiter));
                self.begin_look(Instant::now() + SHOW_TIME, before, None);
            }
            // The icon the bridge keeps is not docked with it yet: the double click waits for it.
            Err(_) if self.icon_kept && self.profile.show == Show::TrayDoubleClick => {
                self.awaiting_icon
                    .push((Instant::now() + SHOW_TIME, waiter, before));
            }
            // An application whose user has just quit it takes its icon away a moment before its
            // programs have ended: a start waits for that.
            Err(failure) if starts && failure.reason == session::NO_ICON => {
                self.awaiting_icon
                    .push((Instant::now() + ENDING_TIME, waiter, before));
            }
            Err(failure) => {
                let _ = waiter.send(failure.code.record(Some(&failure.reason)));
            }
        }
    }

    /// Has the Tray bridge keep the application's tray icon where no tray holds the XEmbed
    /// selection, as on a desktop with no tray at all: Wine docks the icon nowhere then, and
    /// with the bridge's selection it docks it there. Whether the bridge was asked.
    fn keep_icon(&mut self) -> bool {
        let (Some(bridge), Some(display)) = (&self.bridge, &self.display) else {
            return false;
        };
        if display.tray_owner() != Ok(TrayOwner::Nobody) {
            return false;
        }
        bridge.keep();
        self.log
            .write(&event(&self.name, "tray").field("bridge", "keep"));
        true
    }

    /// Double-clicks the tray icon for the requests that wait for it, once it is in a tray; one the
    /// bridge keeps, once the bridge has read its picture, and so holds a window that stays. A
    /// request whose time is up fails. When the application has ended meanwhile, there is nothing
    /// left to show: the requests are let go without an answer, on which a start's client begins
    /// anew, and a show's finds that it does not run.
    fn click_awaited_icon(&mut self) {
        if !session::runs(&self.environment.prefix()) {
            self.awaiting_icon.clear();
            return;
        }
        let docked = !self.icon_kept
            || self.bridge.as_ref().is_some_and(|bridge| {
                let state = bridge.state();
                state.manager
                    && state
                        .looks
                        .iter()
                        .any(|(window, _)| state.icons.contains(window))
            });
        let mut clicked = false;
        if docked && let Some(wine) = self.wine.clone() {
            let members: Vec<u32> = procs::members(&self.environment.prefix())
                .iter()
                .map(|p| p.pid)
                .collect();
            clicked = matches!(
                session::ask_to_show(
                    &wine,
                    &self.environment,
                    &self.profile,
                    self.display.as_ref(),
                    &members,
                    &self.locale,
                    &self.wine_extra(),
                ),
                Ok(session::Asked::Clicked)
            );
        }
        let now = Instant::now();
        for (deadline, waiter, before) in std::mem::take(&mut self.awaiting_icon) {
            if clicked {
                self.showing.push((deadline, waiter));
                self.begin_look(deadline, before, None);
            } else if now < deadline {
                self.awaiting_icon.push((deadline, waiter, before));
            } else {
                let _ = waiter.send(codes::SESSION_SHOW_FAILED.record(Some(session::NO_ICON)));
            }
        }
    }

    fn start(&mut self, waiter: Sender<Record>, hidden: bool) -> Flow {
        // A start under way answers this one too: its window is the one asked for. One that asks
        // for the window makes a start that was to close it show it instead.
        if let Some(starting) = &mut self.starting {
            starting.waiters.push(waiter);
            let shows_now = starting.hidden && !hidden;
            starting.hidden &= hidden;
            if shows_now {
                self.begin_look(Instant::now() + self.timeout, None, None);
            }
            return Flow::Continue;
        }
        // What Wine keeps of a Session whose application has ended serves the next one.
        if session::runs(&self.environment.prefix()) {
            if hidden {
                // It runs: a start on login leaves it as it is.
                let _ = waiter.send(event(&self.name, "started"));
                return Flow::Continue;
            }
            // It runs: starting it again shows it.
            self.ask_to_show(waiter, true);
            return Flow::Continue;
        }
        // A start is worth a try, whatever came of the last one.
        self.display_quiet = None;
        self.reach_display();
        let launched = if self.display.is_none() {
            Err(Failure::new(
                codes::SESSION_NO_DISPLAY,
                format!("DISPLAY={}", std::env::var("DISPLAY").unwrap_or_default()),
            ))
        } else if let Some(wine) = self.wine.clone() {
            session::launch(
                &wine,
                &self.environment,
                &self.profile,
                &self.locale,
                &self.wine_extra(),
            )
        } else {
            Err(Failure::new(
                codes::RUNTIME_NOT_FOUND,
                "the Runtime is not there",
            ))
        };
        match launched {
            Ok(child) => {
                self.children.push(child);
                self.log.write(&event(&self.name, "launched"));
                self.ever_members = true;
                // A start's first window, and the one a show request asks for: an adopted
                // Session's other windows stay where their user left them. A start that closes
                // its window brings none into view.
                if !hidden {
                    self.begin_look(Instant::now() + self.timeout, None, None);
                }
                self.starting = Some(Starting {
                    since: Instant::now(),
                    waiters: vec![waiter],
                    seen: false,
                    hidden,
                });
                self.version.read = false;
                Flow::Continue
            }
            Err(failure) => {
                let error = failure.code.record(Some(&failure.reason));
                self.log.write(&error);
                self.farewell.push((waiter, error));
                // A Supervisor that looks after no Session has nothing more to do.
                if self.ever_members {
                    Flow::Continue
                } else {
                    Flow::End
                }
            }
        }
    }

    /// Begins ending the Session on a thread of its own; the loop goes on meanwhile and follows
    /// it (`follow_stop`).
    fn begin_stop(
        &mut self,
        requesters: Vec<Sender<Record>>,
        no_window: Option<(String, Vec<Sender<Record>>)>,
    ) {
        self.log.write(&event(&self.name, "stop"));
        let (events, received) = mpsc::channel();
        let wine = self.wine.clone();
        let prefix = self.environment.prefix();
        let locale = self.locale.clone();
        let rules = self.profile.stop.clone();
        std::thread::spawn(move || {
            let result = session::stop(wine.as_deref(), &prefix, &locale, &rules, &mut |report| {
                let _ = events.send(StopEvent::Told(report));
            });
            let _ = events.send(StopEvent::Done(result));
        });
        self.stopping = Some(Stopping {
            events: received,
            requesters,
            begun: Vec::new(),
            no_window,
        });
    }

    /// Passes on what the stop under way reports, and settles it once it is over.
    fn follow_stop(&mut self) -> Flow {
        let Some(stopping) = &mut self.stopping else {
            return Flow::Continue;
        };
        let mut result = None;
        loop {
            match stopping.events.try_recv() {
                Ok(StopEvent::Told(report)) => {
                    let record = report_record(&self.name, report);
                    self.log.write(&record);
                    for requester in &stopping.requesters {
                        let _ = requester.send(record.clone());
                    }
                    stopping.begun.push(record);
                }
                Ok(StopEvent::Done(done)) => {
                    result = Some(done);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    result = Some(Err(Failure::new(
                        codes::INTERNAL_UNEXPECTED,
                        "the stop ended without a result",
                    )));
                    break;
                }
            }
        }
        let Some(result) = result else {
            return Flow::Continue;
        };
        let Some(stopping) = self.stopping.take() else {
            return Flow::Continue;
        };
        match result {
            Ok(level) => {
                let done = stop_record(&self.name, level.map_or("none", Level::name), "done");
                self.log.write(&done);
                if let Some((reason, waiters)) = stopping.no_window {
                    let error = codes::SESSION_NO_WINDOW.record(Some(&reason));
                    self.log.write(&error);
                    for waiter in waiters {
                        self.farewell.push((waiter, error.clone()));
                    }
                }
                // A start or a show still waiting for the window is over: what it waited for has
                // been stopped. Answered, its client does not send it again, to a new Supervisor
                // that would start the application once more.
                let stopped = codes::SESSION_STOPPED
                    .record(Some("the Session was stopped before a main window showed"));
                let waiting: Vec<Sender<Record>> = self
                    .starting
                    .take()
                    .map(|starting| starting.waiters)
                    .unwrap_or_default()
                    .into_iter()
                    .chain(self.showing.drain(..).map(|(_, waiter)| waiter))
                    .chain(self.awaiting_icon.drain(..).map(|(_, waiter, _)| waiter))
                    .collect();
                if !waiting.is_empty() {
                    self.log.write(&stopped);
                }
                for waiter in waiting {
                    self.farewell.push((waiter, stopped.clone()));
                }
                self.log.write(&event(&self.name, "ended"));
                for requester in stopping.requesters {
                    self.farewell.push((requester, done.clone()));
                }
                Flow::End
            }
            Err(failure) => {
                // Programs of the Session are left: the Supervisor goes on looking after them.
                let error = match stopping.no_window {
                    Some((reason, waiters)) => {
                        let error = codes::SESSION_STOP_FAILED.record(Some(&format!(
                            "the application showed {reason}, and stopping it failed: {}",
                            failure.reason
                        )));
                        for waiter in waiters {
                            let _ = waiter.send(error.clone());
                        }
                        error
                    }
                    None => failure.code.record(Some(&failure.reason)),
                };
                self.log.write(&error);
                for requester in stopping.requesters {
                    let _ = requester.send(error.clone());
                }
                for request in std::mem::take(&mut self.deferred) {
                    if self.handle(request) == Flow::End {
                        return Flow::End;
                    }
                }
                Flow::Continue
            }
        }
    }

    /// Reads the application's version through the wine server, on a thread of its own: Wine
    /// takes a moment to answer, and the loop goes on meanwhile.
    fn read_version(&mut self) {
        self.version.due = false;
        let Some(wine) = self.wine.clone() else {
            self.version.read = true;
            return;
        };
        let (answer, reading) = mpsc::channel();
        let prefix = self.environment.prefix();
        let locale = self.locale.clone();
        let probe = self.profile.version.clone();
        std::thread::spawn(move || {
            let _ = answer.send(session::read_version(&wine, &prefix, &locale, &probe));
        });
        self.version.reading = Some(reading);
    }

    /// Takes the answer of a read through the wine server, once it has come.
    fn follow_version(&mut self) {
        let Some(reading) = &self.version.reading else {
            return;
        };
        let answer = match reading.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("the read ended without an answer".into()),
        };
        self.version.reading = None;
        self.version.read = true;
        match answer {
            Ok(version) => self.note_version(version, "start"),
            Err(why) => self.log.write(
                &event(&self.name, "version")
                    .field("read", "start")
                    .field("failed", why),
            ),
        }
    }

    /// Takes the version read at the Session's start or end (`read`): a change is noted in the
    /// session log, with what the Compatibility list in use says of the new version, and the next
    /// status tells it.
    fn note_version(&mut self, version: Option<String>, read: &str) {
        if version == self.version.known {
            return;
        }
        let previous = std::mem::replace(&mut self.version.known, version);
        let mut record = event(&self.name, "version")
            .field("read", read)
            .field("version", self.version.known.as_deref().unwrap_or_default())
            .field("previous", previous.as_deref().unwrap_or_default());
        if let Some(version) = &self.version.known {
            let verdict = compatibility::in_use(&self.paths).list.verdict(
                &self.profile.id,
                version,
                &self.runtime_id,
            );
            record = record
                .field("compatibility", verdict.status.name())
                .field("advisory", verdict.advisory.map_or("", |a| a.name()));
        }
        self.log.write(&record);
    }

    /// Lets go of the Environment, then sends the last status to every subscriber and the answers
    /// that wait for the end, and closes the log.
    fn end(&mut self) {
        // Its item goes with the Session, before the clients waiting for the end are answered.
        if let Some(bridge) = self.bridge.take() {
            let last = bridge.stop();
            self.log_bridge(&last);
        }
        // The last look through the folders for Zone marks, now that the application saves
        // nothing more, before another Supervisor may start.
        if let Some(watch) = self.zone.take() {
            for report in watch.stop() {
                self.log.write(&zone_record(&self.name, &report));
            }
        }
        let _ = fs::remove_file(&self.socket);
        self.locks = None;
        // The Session has ended, and its wine server has written the registry out.
        let version = self.environment.installed_version(&self.profile);
        self.note_version(version, "end");
        if let Some((last, ..)) = self.status() {
            self.publish(&last);
        }
        self.log.write(&event(&self.name, "supervisor-end"));
        self.subscribers.clear();
        for (waiter, answer) in self.farewell.drain(..) {
            let _ = waiter.send(answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_log_tells_of_zone_marks_by_counts_and_kinds() {
        let line = |report| zone_record("default", &report).to_line();
        assert_eq!(
            line(zone::Report::Watching {
                folders: 12,
                capped: false,
                refused: 0
            }),
            "@@session environment=default event=zone-marks watching=12"
        );
        assert_eq!(
            line(zone::Report::Watching {
                folders: 1024,
                capped: true,
                refused: 3
            }),
            "@@session environment=default event=zone-marks watching=1024 capped=yes refused=3"
        );
        assert_eq!(
            line(zone::Report::Unwatched("Too many open files".to_owned())),
            "@@session environment=default event=zone-marks watching=0 \
             reason=\"Too many open files\""
        );
        for (found, name) in [
            (zone::Found::Start, "start"),
            (zone::Found::Watch, "watch"),
            (zone::Found::Sweep, "sweep"),
            (zone::Found::End, "end"),
        ] {
            assert_eq!(
                line(zone::Report::Deleted { count: 2, found }),
                format!("@@session environment=default event=zone-marks deleted=2 found={name}")
            );
        }
    }

    /// `docs/records.md` names every event the Supervisor writes and every request it takes; the
    /// remedy for a request it does not take names those too.
    #[test]
    fn the_documents_name_every_event_and_request() {
        let (code, _) = include_str!("supervisor.rs")
            .split_once("\nmod tests {")
            .unwrap();
        let events: Vec<&str> = code
            .split("event(")
            .skip(1)
            .filter_map(|call| call.split(')').next()?.split('"').nth(1))
            .collect();
        let (_, serve) = code.split_once("\nfn serve(").unwrap();
        let (serve, _) = serve.split_once("\n}\n").unwrap();
        let requests: Vec<&str> = serve
            .split("Some(\"")
            .filter_map(|arm| Some(arm.split_once("\") =>")?.0))
            .collect();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/records.md");
        let records = fs::read_to_string(path).unwrap();
        for (kind, names) in [(SESSION, events), (REQUEST, requests.clone())] {
            assert!(names.len() > 3, "{kind}: {names:?}");
            let row = records
                .lines()
                .find(|row| row.starts_with(&format!("| `{kind}` |")))
                .unwrap();
            // The fields of an event stand in parentheses after its name.
            let row: String = row
                .split('(')
                .filter_map(|part| part.split(')').next_back())
                .collect();
            let unnamed: Vec<&str> = names
                .into_iter()
                .filter(|name| !row.contains(&format!("`{name}`")))
                .collect();
            assert!(unnamed.is_empty(), "{kind}: {unnamed:?}");
        }
        let remedy = codes::SESSION_BAD_REQUEST.remedy();
        for request in requests {
            assert!(remedy.contains(request), "{request}");
        }
    }

    /// A panic is noted in the log that is there, with its place, its thread and what it said, but
    /// nothing that was put into the words.
    #[test]
    fn a_panic_is_noted_in_the_session_log_without_what_its_message_was_made_of() {
        let dir = tempfile::tempdir().unwrap();
        SessionLog::open(dir.path(), "default", true).write(&event("default", "supervisor"));
        let place = Location::caller();
        let path = "no such file: /srv/photo.jpg".to_owned();
        let said: [&dyn Any; 2] = [&"the list is empty", &path];
        for said in said {
            note_panic(dir.path(), "default", Some(place), said);
        }
        let text = fs::read_to_string(dir.path().join("session.log")).unwrap();
        let noted: Vec<Record> = text.lines().skip(1).filter_map(Record::parse).collect();
        let codes: Vec<_> = noted.iter().map(|error| error.get("code")).collect();
        assert_eq!(codes, [Some("internal/unexpected"); 2], "{text}");
        let thread = std::thread::current();
        let at = format!(
            "panic at {}:{} in the thread {}",
            place.file(),
            place.line(),
            thread.name().unwrap()
        );
        let reasons: Vec<_> = noted.iter().map(|error| error.get("reason")).collect();
        assert_eq!(
            reasons,
            [Some(&*format!("{at}: the list is empty")), Some(&*at)]
        );
        assert!(!dir.path().join("session.1.log").exists());
    }

    #[test]
    fn a_session_log_holds_no_name_and_every_line_stays_a_record() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = SessionLog::open(dir.path(), "default", true);
        // A user named as a key is, whose name must not take the keys apart.
        log.redactor = crate::redact::Redactor::with(
            &["/home/qzalice".into()],
            &["time".into()],
            &["qzbox".into()],
        );
        log.write(
            &Record::new("session")
                .field("event", "test")
                .field("reason", "/home/qzalice/x on qzbox for time"),
        );
        let text = fs::read_to_string(dir.path().join("session.log")).unwrap();
        let line = text.lines().last().unwrap();
        let record = Record::parse(line).unwrap_or_else(|| panic!("not a record: {line}"));
        assert_eq!(
            record.get("reason"),
            Some("<home>/x on <host> for <user>"),
            "{line}"
        );
        assert!(record.get("time").is_some(), "{line}");
    }

    #[test]
    fn popups_are_hidden_again_after_a_failed_notification_once_one_goes_or_a_service_comes() {
        use status::notifications::{NONE, SERVICE};
        let mut delivery = Delivery::new(SERVICE);
        assert!(delivery.works());
        delivery.tried(false);
        // A service the bus starts when it is called is there as before.
        assert!(!delivery.follow(SERVICE));
        assert!(!delivery.works());
        delivery.tried(true);
        assert!(delivery.works(), "a notification went");
        delivery.tried(false);
        assert!(delivery.follow(NONE));
        assert!(!delivery.works());
        assert!(delivery.follow(SERVICE));
        assert!(delivery.works(), "a service came");
    }

    #[test]
    fn a_popup_watch_that_does_not_run_is_tried_again_every_few_seconds() {
        let start = Instant::now();
        let mut retry = Retry::new(start);
        assert!(
            !retry.due(true, start + WATCH_AGAIN * 3),
            "a watch that runs"
        );
        assert!(!retry.due(false, start + WATCH_AGAIN / 2), "too soon");
        assert!(retry.due(false, start + WATCH_AGAIN));
        retry.tried(false, start + WATCH_AGAIN);
        assert!(!retry.due(false, start + WATCH_AGAIN + WATCH_AGAIN / 2));
        assert!(retry.due(false, start + WATCH_AGAIN * 2));
    }

    #[test]
    fn the_session_log_notes_a_failure_once_and_the_start_after_it() {
        let start = Instant::now();
        let mut retry = Retry::new(start);
        assert_eq!(retry.tried(true, start), None, "a first start");
        assert_eq!(retry.tried(false, start), Some("failed"));
        assert_eq!(retry.tried(false, start), None, "a failure again");
        assert_eq!(retry.tried(false, start), None, "and again");
        assert_eq!(retry.tried(true, start), Some("started"));
        assert_eq!(retry.tried(true, start), None, "a start again");
        assert_eq!(
            retry.tried(false, start),
            Some("failed"),
            "a new run of failures"
        );
    }

    #[test]
    fn a_show_request_settles_after_the_programs_it_started_end() {
        let process = |pid: u32| procs::Process {
            pid,
            comm: "stand-in.exe".into(),
            provisioning: false,
        };
        let t0 = Instant::now();
        // Process 7 is the program the request started, 8 another it starts in turn.
        let mut settling = Settling::new(&[process(1), process(7)], 7, t0);
        assert!(!settling.settled(&[process(1), process(7)], t0));
        // The first ended before the other began: a moment, but not yet settled.
        assert!(!settling.settled(&[process(1)], t0 + Duration::from_millis(100)));
        assert!(!settling.settled(&[process(1), process(8)], t0 + Duration::from_millis(200)));
        // The other runs on, past the moment that had begun.
        assert!(!settling.settled(
            &[process(1), process(8)],
            t0 + SETTLE + Duration::from_secs(1)
        ));
        let ended = t0 + SETTLE + Duration::from_secs(2);
        assert!(!settling.settled(&[process(1)], ended));
        assert!(settling.settled(&[process(1)], ended + SETTLE));
        // One that never ends is waited for no longer than at most.
        let mut stuck = Settling::new(&[process(1)], 7, t0);
        assert!(!stuck.settled(
            &[process(1), process(9)],
            t0 + SETTLE_AT_MOST - Duration::from_millis(1)
        ));
        assert!(stuck.settled(&[process(1), process(9)], t0 + SETTLE_AT_MOST));
    }

    #[test]
    fn days_are_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_802), (2026, 12, 15));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        // A leap day.
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn a_new_session_moves_the_earlier_logs_along() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = SessionLog::open(dir.path(), "default", true);
        log.write(&Record::new(SESSION).field("event", "first"));
        drop(log);
        // An adopted Session goes on in the same log.
        let mut log = SessionLog::open(dir.path(), "default", false);
        log.write(&Record::new(SESSION).field("event", "adopted"));
        drop(log);
        let current = fs::read_to_string(dir.path().join("session.log")).unwrap();
        assert!(current.contains("event=first") && current.contains("event=adopted"));
        assert!(current.lines().all(|l| l.contains(" time=")), "{current}");
        for _ in 0..KEPT_LOGS + 3 {
            SessionLog::open(dir.path(), "default", true).write(&Record::new(SESSION));
        }
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), KEPT_LOGS + 1, "{names:?}");
        assert!(names.contains(&"session.9.log".to_owned()));
        assert!(!names.contains(&"session.10.log".to_owned()));
    }

    #[test]
    fn a_full_log_goes_on_in_a_new_one_and_keeps_the_newest_records() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = SessionLog::open(dir.path(), "default", true);
        let big = Record::new(SESSION).field("filler", "x".repeat(64 * 1024));
        let lines = LOG_LIMIT / (64 * 1024) + 8;
        for _ in 0..lines {
            log.write(&big);
        }
        log.write(&Record::new(SESSION).field("event", "last"));
        drop(log);
        let current = fs::read_to_string(dir.path().join("session.log")).unwrap();
        let earlier = fs::read_to_string(dir.path().join("session.1.log")).unwrap();
        assert!(current.len() as u64 <= LOG_LIMIT && earlier.len() as u64 <= LOG_LIMIT);
        assert!(
            current.starts_with("@@session environment=default event=log-continued "),
            "{}",
            &current[..80]
        );
        assert!(current.contains("event=last"));
        let written = current.lines().count() + earlier.lines().count();
        assert_eq!(written as u64, lines + 2);
    }
}
