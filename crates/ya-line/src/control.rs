//! The commands that control a Session: `ya-line start`, `show` and `stop`, and `ya-line status`.
//! Each is a client of the Supervisor's control socket (`supervisor.rs`). When a Session runs
//! without a Supervisor, the command starts one, which adopts the Session, instead of starting the
//! application again.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use sha2::{Digest, Sha256};

use crate::childenv;
use crate::codes;
use crate::config::Config;
use crate::environment::Environment;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::provision;
use crate::records::{Record, kind};
use crate::runtime;
use crate::session;
use crate::status::{self, Probe};
use crate::supervisor::{self, REQUEST, SESSION, STOP};
use crate::version::VERSION;

/// How long a new Supervisor may take to open its control socket.
const SUPERVISOR_START: Duration = Duration::from_secs(15);
/// How long `stop` may take in all: every level with its limit, and a margin.
const STOP_TIME: Duration = Duration::from_secs(90);
/// How long `show` may take.
const SHOW_TIME: Duration = Duration::from_secs(45);
/// How long `ya-line status` waits for the Supervisor's status.
const CLIENT_WAIT: Duration = Duration::from_secs(10);
/// How long a Supervisor that was told to end may take to go.
const SUPERVISOR_END: Duration = Duration::from_secs(10);

/// The copy of ya-line that long-lived processes run (ADR 0003).
pub fn copy_path(paths: &Paths) -> PathBuf {
    paths.data.join("bin/ya-line")
}

fn sha256_of(path: &Path) -> Option<Vec<u8>> {
    let mut file = fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hasher.finalize().to_vec());
        }
        hasher.update(&buf[..n]);
    }
}

/// Puts a copy of the running ya-line into the data directory, unless the one there is the same,
/// and returns it. The copy is made beside it and renamed into place, so a Supervisor that runs the
/// old copy keeps running it.
pub fn install_copy(paths: &Paths) -> Result<PathBuf, Failure> {
    let fail = |path: &Path, e: std::io::Error| {
        Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            format!("{}: {e}", path.display()),
        )
    };
    let me = std::env::current_exe().map_err(|e| fail(Path::new("/proc/self/exe"), e))?;
    let copy = copy_path(paths);
    if fs::canonicalize(&me).ok() == fs::canonicalize(&copy).ok() {
        return Ok(copy);
    }
    let same = match (fs::metadata(&me), fs::metadata(&copy)) {
        (Ok(a), Ok(b)) if a.len() == b.len() => sha256_of(&me) == sha256_of(&copy),
        _ => false,
    };
    if same {
        return Ok(copy);
    }
    let dir = copy.parent().unwrap_or(&paths.data);
    fs::create_dir_all(dir).map_err(|e| fail(dir, e))?;
    let tmp = crate::environment::draft_beside(&copy);
    let result = fs::copy(&me, &tmp)
        .and_then(|_| fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)))
        .and_then(|()| fs::rename(&tmp, &copy));
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(fail(&copy, e));
    }
    Ok(copy)
}

/// Starts a Supervisor for the Environment, detached: without standard streams, from the copy of
/// ya-line in the data directory, with the clean child environment, in a process group of its own.
/// A signal to this command's group, such as the terminal's interrupt, does not reach it, and
/// neither does the end of the terminal or of the Launcher window: it outlives them.
pub fn spawn_supervisor(paths: &Paths, name: &str) -> Result<Child, Failure> {
    let copy = install_copy(paths)?;
    // The Supervisor opens the window from the tray by the AppImage noted, which a Wipe from the
    // window removed with ya-line's data folder.
    crate::appimage::note_running_image(paths);
    let mut command = childenv::command(&copy, std::iter::empty::<(&str, &str)>());
    command
        .args(["supervise", "--environment", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    spawn_written(&mut command).map_err(|e| {
        Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            format!("{}: {e}", copy.display()),
        )
    })
}

/// Starts a program that was written a moment ago. Until then it can be busy (`ETXTBSY`): a child
/// that another thread forked while the file was open for writing holds it open until it starts
/// its own program. That lasts a moment, so the start is tried again for a while.
pub fn spawn_written(command: &mut std::process::Command) -> std::io::Result<Child> {
    let mut attempts = 0;
    loop {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 50 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

/// A connection to the Environment's Supervisor, when one listens.
pub fn connect(paths: &Paths, name: &str) -> Option<UnixStream> {
    UnixStream::connect(session::socket_path(paths, name)).ok()
}

/// The Supervisor of the Environment: the one that runs, or a new one, which adopts a Session that
/// runs without one. It waits for a new one to listen, and stops waiting once it has ended while
/// no other holds the Environment, since none will listen then.
fn supervisor(paths: &Paths, name: &str) -> Result<UnixStream, Failure> {
    if let Some(stream) = connect(paths, name) {
        return Ok(stream);
    }
    let mut child = spawn_supervisor(paths, name)?;
    let deadline = Instant::now() + SUPERVISOR_START;
    let found = loop {
        if let Some(stream) = connect(paths, name) {
            break Ok(stream);
        }
        let ended = !matches!(child.try_wait(), Ok(None));
        if ended && !session::supervised(paths, name) {
            break Err("it ended before it opened its socket".to_owned());
        }
        if Instant::now() >= deadline {
            break Err(format!(
                "it did not open {} within {} seconds",
                session::socket_path(paths, name).display(),
                SUPERVISOR_START.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // A command that lives on, as `ya-line status --watch` does, collects it when it ends.
    std::thread::spawn(move || child.wait());
    found.map_err(|reason| Failure::new(codes::SESSION_SUPERVISOR_FAILED, reason))
}

/// Whether the application runs: the Environment's Session has a program.
fn session_runs(environment: &Environment) -> bool {
    session::runs(&environment.prefix())
}

fn send(stream: &mut UnixStream, action: &str) -> Result<(), Failure> {
    send_record(stream, &Record::new(REQUEST).field("action", action))
}

fn send_record(stream: &mut UnixStream, record: &Record) -> Result<(), Failure> {
    let request = format!("{}\n", record.to_line());
    stream.write_all(request.as_bytes()).map_err(|e| {
        Failure::new(
            codes::SESSION_CONTROL_FAILED,
            format!("the request could not be sent: {e}"),
        )
    })
}

/// Reads records from the Supervisor, one line at a time, waiting at most `wait` for each. A
/// line that comes in parts is kept until it is whole.
struct Records {
    reader: BufReader<UnixStream>,
    line: String,
}

/// What reading the next record found.
enum Next {
    Record(Record),
    /// Nothing within the wait.
    Nothing,
    /// The Supervisor closed the connection.
    Closed,
}

impl Records {
    fn new(stream: UnixStream, wait: Duration) -> Self {
        let _ = stream.set_read_timeout(Some(wait));
        Self {
            reader: BufReader::new(stream),
            line: String::new(),
        }
    }

    fn next(&mut self) -> Result<Next, Failure> {
        loop {
            match self.reader.read_line(&mut self.line) {
                Ok(0) => return Ok(Next::Closed),
                Ok(_) if !self.line.ends_with('\n') => return Ok(Next::Closed),
                Ok(_) => {
                    let record = Record::parse(self.line.trim_end());
                    self.line.clear();
                    if let Some(record) = record {
                        return Ok(Next::Record(record));
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(Next::Nothing);
                }
                // A Supervisor that was ending closed the connection under the request.
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::BrokenPipe
                    ) =>
                {
                    return Ok(Next::Closed);
                }
                Err(e) => {
                    return Err(Failure::new(
                        codes::SESSION_CONTROL_FAILED,
                        format!("the Supervisor's answer could not be read: {e}"),
                    ));
                }
            }
        }
    }
}

/// Passes the Supervisor's answers on until it closes the connection or `done` accepts one; an
/// error record ends them too. Fails when neither happens within `limit`. Returns the last record,
/// `None` when there was none.
fn relay(
    stream: UnixStream,
    out: &mut Out,
    limit: Duration,
    done: &dyn Fn(&Record) -> bool,
) -> Result<Option<Record>, Failure> {
    let deadline = Instant::now() + limit;
    let mut records = Records::new(stream, Duration::from_millis(500));
    let mut last = None;
    loop {
        match records.next()? {
            Next::Record(record) => {
                let record = reported(record, true);
                out.relay(&record);
                let finished = done(&record) || record.is(kind::ERROR);
                last = Some(record);
                if finished {
                    return Ok(last);
                }
            }
            Next::Closed => return Ok(last),
            Next::Nothing => {}
        }
        if Instant::now() >= deadline {
            return Err(Failure::new(
                codes::SESSION_SUPERVISOR_FAILED,
                format!("no answer within {} seconds", limit.as_secs()),
            ));
        }
    }
}

/// Sends one request to the Environment's Supervisor and passes its answers on until `done`
/// accepts one. When no Supervisor answers, a new one is started, unless only a running Session
/// needs one and none runs. `None` without an answer: a Supervisor that was ending as the request
/// came closes the connection without a word, after it has let go of the Environment.
fn ask(
    paths: &Paths,
    name: &str,
    record: &Record,
    out: &mut Out,
    limit: Duration,
    done: &dyn Fn(&Record) -> bool,
) -> Result<Option<Record>, Failure> {
    let start = record.get("action") == Some("start");
    let mut stream = match connect(paths, name) {
        Some(stream) => stream,
        None if start || session_runs(&Environment::new(paths, name)) => supervisor(paths, name)?,
        None => return Ok(None),
    };
    // An ending Supervisor may not have taken it.
    if send_record(&mut stream, record).is_err() {
        return Ok(None);
    }
    relay(stream, out, limit, done)
}

/// [`ask`] for an action alone. Left without an answer, the request goes once more, to a new
/// Supervisor.
fn request(
    paths: &Paths,
    name: &str,
    action: &str,
    out: &mut Out,
    limit: Duration,
    done: &dyn Fn(&Record) -> bool,
) -> Result<Option<Record>, Failure> {
    let record = Record::new(REQUEST).field("action", action);
    for _ in 0..2 {
        if let Some(last) = ask(paths, name, &record, out, limit, done)? {
            return Ok(Some(last));
        }
    }
    Ok(None)
}

fn is_event(record: &Record, events: &[&str]) -> bool {
    record.is(SESSION) && record.get("event").is_some_and(|e| events.contains(&e))
}

/// `ya-line start`: makes the Environment ready unless the application runs, starts it under a new
/// Supervisor, and returns once its first main window has been seen. An application that runs
/// already is asked to show its window instead. `hidden`, as start on login asks: the window is
/// closed once it has shown, as its close button would, and an application that runs already is
/// left as it is.
pub fn start(paths: &Paths, name: &str, hidden: bool, out: &mut Out) -> Result<(), Failure> {
    let environment = Environment::new(paths, name);
    let started = |r: &Record| is_event(r, &["started", "shown"]);
    let mut record = Record::new(REQUEST).field("action", "start");
    if hidden {
        record = record.field("hidden", "yes");
    }
    // An application that was ending as it was asked, as one its user has just quit, leaves no
    // answer: the start begins anew then, with what a start makes ready first.
    for _ in 0..2 {
        // A Provisioning that runs, such as another start's, is waited for by this one; one that
        // finds the application running by then, started by another start, leaves it be.
        if !session_runs(&environment) {
            provision::provision_for_start(paths, name, out)?;
        }
        // The Supervisor stops a start that sees no window in time, and then answers; this waits
        // for that.
        let limit = supervisor::start_timeout(&Config::load(paths)?) + STOP_TIME;
        match ask(paths, name, &record, out, limit, &started)? {
            Some(last) if started(&last) || last.is(kind::ERROR) => return Ok(()),
            Some(_) => break,
            None => {}
        }
    }
    // What the Supervisor left running is adopted by the next command.
    Err(Failure::new(
        codes::SESSION_SUPERVISOR_FAILED,
        "it ended before the application showed a window",
    ))
}

/// `ya-line open-url URL`: hands a link the application opened to the running Supervisor, which
/// opens a web link in the Host's default browser (`docs/handoff.md`). Without a Supervisor nothing
/// is opened.
pub fn open_url(paths: &Paths, name: &str, url: &str, out: &mut Out) -> Result<(), Failure> {
    // No Supervisor is started from here: this runs in a Wine process's environment, which a
    // Supervisor started now would pass on to the opener.
    let Some(mut stream) = connect(paths, name) else {
        return Err(Failure::bare(codes::SESSION_NOT_RUNNING));
    };
    send_record(
        &mut stream,
        &Record::new(REQUEST)
            .field("action", "open-url")
            .field("url", url),
    )?;
    let answered = |r: &Record| r.is("handoff") || r.is(kind::ERROR);
    match relay(stream, out, SHOW_TIME, &answered)? {
        Some(record) if answered(&record) => Ok(()),
        _ => Err(Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            "it ended without an answer",
        )),
    }
}

/// `ya-line show`: asks the running application to show its window.
pub fn show(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    if !session_runs(&Environment::new(paths, name)) {
        return Err(Failure::bare(codes::SESSION_NOT_RUNNING));
    }
    let shown = |r: &Record| is_event(r, &["shown"]);
    match request(paths, name, "show", out, SHOW_TIME, &shown)? {
        Some(record) if shown(&record) || record.is(kind::ERROR) => Ok(()),
        None => Err(Failure::bare(codes::SESSION_NOT_RUNNING)),
        Some(_) => Err(Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            "it ended without an answer",
        )),
    }
}

/// Has the Environment's Supervisor end the Session and passes its answers on, at most for
/// `limit`. Whether it said what came of it: one that hangs, or ends first, does not.
fn stopped_by_supervisor(paths: &Paths, name: &str, out: &mut Out, limit: Duration) -> bool {
    let over = |r: &Record| r.is(kind::ERROR) || r.is(STOP) && r.get("state") == Some("done");
    connect(paths, name).is_some_and(|mut stream| {
        send(&mut stream, "stop")
            .and_then(|()| relay(stream, out, limit, &over))
            .is_ok_and(|last| last.is_some_and(|record| over(&record)))
    })
}

/// `ya-line stop`: ends the Session by the gentlest level that works, through its Supervisor when
/// one runs, which then ends too; else, or when the Supervisor does not see it through, here.
pub fn stop(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    if stopped_by_supervisor(paths, name, out, STOP_TIME) {
        return Ok(());
    }
    let environment = Environment::new(paths, name);
    let config = Config::load(paths).ok();
    // The Runtime the Session runs on, as the Supervisor tells it.
    let wine = runtime::stamped(paths, &environment)
        .or_else(|| runtime::selected(paths, config.as_ref()?).ok())
        .and_then(|runtime| runtime.wine);
    // What the App profile has closed first; nothing without the configuration that names it.
    let rules = config
        .as_ref()
        .map(|config| environment.profile(config).stop)
        .unwrap_or_default();
    let prefix = environment.prefix();
    // The locale the Session's processes run in, which the end of session runs in too.
    let locale = crate::locale::of_session(&prefix).unwrap_or_default();
    let level = session::stop(wine.as_deref(), &prefix, &locale, &rules, &mut |report| {
        out.record(&supervisor::report_record(name, report));
    })?;
    out.record(&supervisor::stop_record(
        name,
        level.map_or("none", session::Level::name),
        "done",
    ));
    Ok(())
}

/// `ya-line restart`: ends the Session as `ya-line stop` does, then starts the application as
/// `ya-line start` does, so that it reads anew what a setting changed while it ran reaches only at
/// a start. An application that does not run is started. A stop that fails starts nothing.
pub fn restart(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    stop(paths, name, out)?;
    // Where the Supervisor's stop failed, its error record has been passed on already.
    if out.errored() {
        return Ok(());
    }
    start(paths, name, false, out)
}

/// The status as the Supervisor that runs publishes it, else read here, starting nothing: no
/// Supervisor for a Session that runs without one, which `ya-line status` would start. The
/// Diagnostic report tells what it finds, and a Supervisor it started could fetch the Compatibility
/// list.
pub(crate) fn status_as_found(paths: &Paths, name: &str, probe: &mut Probe) -> Record {
    if let Some(mut stream) = connect(paths, name)
        && send(&mut stream, "subscribe").is_ok()
        && let Ok(Next::Record(record)) = Records::new(stream, CLIENT_WAIT).next()
        && record.is(kind::STATUS)
    {
        return reported(record, true);
    }
    reported(status::snapshot(paths, name, probe), false)
}

/// A subscription to the status the Supervisor publishes: the Supervisor that runs, or a new one
/// that adopts a Session running without one. `None` when neither a Supervisor nor a Session
/// runs.
fn subscription(paths: &Paths, name: &str, wait: Duration) -> Result<Option<Records>, Failure> {
    let mut stream = match connect(paths, name) {
        Some(stream) => stream,
        None if session_runs(&Environment::new(paths, name)) => supervisor(paths, name)?,
        None => return Ok(None),
    };
    send(&mut stream, "subscribe")?;
    Ok(Some(Records::new(stream, wait)))
}

/// A status record as this ya-line reports it, with whether the Supervisor that runs is of this
/// ya-line's version (`supervisor.current`): `yes`, `no`, `unknown` when the record was read here
/// without its answer, or empty when none runs. A Supervisor too old to name its version is of
/// another one. And whether the newest release the last look on the release page found is newer
/// than this ya-line (`ya-line.newer`): `yes`, `no`, or empty when no look found one; this ya-line
/// tells, since the Supervisor may be of another version. Other records pass unchanged.
fn reported(mut record: Record, from_supervisor: bool) -> Record {
    if !record.is(kind::STATUS) {
        return record;
    }
    let newest = record.get("ya-line.newest").unwrap_or_default().to_owned();
    record.set("ya-line.newer", crate::update::newer_than_this(&newest));
    let runs = record.get("supervisor") == Some("running");
    let version = record
        .get("supervisor.version")
        .unwrap_or_default()
        .to_owned();
    let current = match (runs, from_supervisor) {
        (false, _) => "",
        (true, true) if version == VERSION => "yes",
        (true, true) => "no",
        (true, false) => "unknown",
    };
    record.set("supervisor.version", version);
    record.set("supervisor.current", current);
    record
}

/// The status now: the Supervisor's, else read here. Alongside, the failure to start a Supervisor
/// for a Session that runs without one.
fn status_now(paths: &Paths, name: &str, probe: &mut Probe) -> (Record, Option<Failure>) {
    let failure = match subscription(paths, name, CLIENT_WAIT) {
        Ok(Some(mut records)) => {
            if let Ok(Next::Record(record)) = records.next()
                && record.is(kind::STATUS)
            {
                return (reported(record, true), None);
            }
            None
        }
        Ok(None) => None,
        Err(failure) => Some(failure),
    };
    (
        reported(status::snapshot(paths, name, probe), false),
        failure,
    )
}

/// The application's version as a running Supervisor reports it, which it read through the wine
/// server as its Session started; `None` when none answers, or it names none.
pub fn running_version(paths: &Paths, name: &str) -> Option<String> {
    let Ok(Some(mut records)) = subscription(paths, name, CLIENT_WAIT) else {
        return None;
    };
    match records.next() {
        Ok(Next::Record(record)) if record.is(kind::STATUS) => record
            .get("application.version")
            .filter(|version| !version.is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

/// `ya-line status`.
pub fn status(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let (record, failure) = status_now(paths, name, &mut Probe::default());
    out.record(&record);
    failure.map_or(Ok(()), Err)
}

/// `ya-line status --watch`: the status now, then a new status record each time it changes: the
/// Supervisor's while one runs, else read here every [`status::WATCH_INTERVAL`]. It ends when its
/// reader goes away, which it notices within one interval even while nothing changes. Like any
/// watch, one whose output goes to a file or to `/dev/null` runs until it is stopped.
pub fn watch(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let mut last: Option<Record> = None;
    let mut failed: Option<Failure> = None;
    let mut probe = Probe::default();
    let mut show = |record: Record, out: &mut Out| {
        if last.as_ref() != Some(&record) {
            out.record(&record);
            last = Some(record);
        }
    };
    loop {
        match subscription(paths, name, status::WATCH_INTERVAL) {
            Ok(Some(mut records)) => {
                failed = None;
                loop {
                    match records.next() {
                        Ok(Next::Record(record)) if record.is(kind::STATUS) => {
                            show(reported(record, true), out);
                        }
                        Ok(Next::Record(_) | Next::Nothing) => {}
                        Ok(Next::Closed) | Err(_) => break,
                    }
                    if out.reader_gone() {
                        return Ok(());
                    }
                }
            }
            Ok(None) => {}
            Err(failure) => {
                if failed.as_ref() != Some(&failure) {
                    out.failure(&failure);
                    failed = Some(failure);
                }
            }
        }
        show(
            reported(status::snapshot(paths, name, &mut probe), false),
            out,
        );
        if out.reader_gone() {
            return Ok(());
        }
        std::thread::sleep(status::WATCH_INTERVAL);
    }
}

/// Whether the process held by `held` ends within `limit`.
fn ends_within(held: &rustix::fd::OwnedFd, limit: Duration) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let deadline = Instant::now() + limit;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let wait = Timespec {
            tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        let mut fds = [PollFd::new(held, PollFlags::IN)];
        match poll(&mut fds, Some(&wait)) {
            Ok(_) if fds[0].revents().contains(PollFlags::IN) => return true,
            Err(rustix::io::Errno::INTR) => {}
            // A wait that cannot be made tells nothing more when it is made again.
            Err(_) => return false,
            Ok(_) if Instant::now() >= deadline => return false,
            Ok(_) => {}
        }
    }
}

/// The version of the Supervisor at the other end of `stream`: empty for one that does not name
/// it, or that hangs and does not answer within `wait`, but still holds its end of the connection.
/// One that closed it has ended.
fn version_of(mut stream: UnixStream, wait: Duration) -> Result<String, Failure> {
    send(&mut stream, "subscribe")?;
    let mut records = Records::new(stream, wait);
    loop {
        match records.next()? {
            Next::Record(record) if record.is(kind::STATUS) => {
                let version = record.get("supervisor.version");
                return Ok(version.unwrap_or_default().to_owned());
            }
            Next::Record(_) => {}
            Next::Nothing => return Ok(String::new()),
            Next::Closed => {
                return Err(Failure::new(
                    codes::SESSION_SUPERVISOR_FAILED,
                    "the Supervisor did not answer",
                ));
            }
        }
    }
}

/// `ya-line restart-supervisor`: ends the Environment's Supervisor, whichever ya-line it runs,
/// without ending the Session, and starts one from this ya-line's copy, which adopts the Session
/// (docs/session.md). It is how a Supervisor of another version is replaced after ya-line was
/// updated, and one that hangs. The Supervisor is ended by SIGTERM, which no version of it handles,
/// so that it ends at once and leaves the Session as Adoption expects; it is found as the process
/// at the other end of its control socket, and is held while it still has that end open, so that no
/// other process that came to have its id is signalled. With no Session, no Supervisor is started.
pub fn restart_supervisor(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let control = |reason: String| Failure::new(codes::SESSION_CONTROL_FAILED, reason);
    let failed = |reason: String| Failure::new(codes::SESSION_SUPERVISOR_FAILED, reason);
    // A new Supervisor must be able to start before the one that runs is ended: this ya-line's copy
    // is put in place and run once, so that a data directory where none could start (full,
    // read-only or not allowed to run programs) leaves the running one be.
    let copy = install_copy(paths)?;
    if !runs(&copy) {
        return Err(failed(format!(
            "{} cannot run, so the Supervisor that runs was left running",
            copy.display()
        )));
    }
    let mut previous = None;
    if let Some(stream) = connect(paths, name) {
        let pid = rustix::net::sockopt::socket_peercred(&stream)
            .map_err(|e| control(format!("the Supervisor's process could not be told: {e}")))?
            .pid;
        let held = pidfd_open(pid, PidfdFlags::empty())
            .map_err(|e| control(format!("the Supervisor's process could not be held: {e}")))?;
        previous = Some(version_of(stream, CLIENT_WAIT)?);
        let fail = |e: rustix::io::Errno| {
            Failure::new(
                codes::SESSION_SUPERVISOR_FAILED,
                format!("the Supervisor could not be ended: {e}"),
            )
        };
        // A Supervisor that has ended by itself meanwhile is as good as ended.
        let signal = |signal| match pidfd_send_signal(&held, signal) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(e) => Err(fail(e)),
        };
        signal(Signal::TERM)?;
        if !ends_within(&held, SUPERVISOR_END) {
            signal(Signal::KILL)?;
            if !ends_within(&held, SUPERVISOR_END) {
                return Err(Failure::new(
                    codes::SESSION_SUPERVISOR_FAILED,
                    format!(
                        "the Supervisor did not end within {} seconds",
                        2 * SUPERVISOR_END.as_secs()
                    ),
                ));
            }
        }
    }
    let mut record = Record::new("supervisor").field("environment", name);
    if let Some(previous) = &previous {
        record.push("previous", previous);
    }
    if !session_runs(&Environment::new(paths, name)) {
        out.record(&record.field("state", "ended"));
        return Ok(());
    }
    let mut stream = supervisor(paths, name)?;
    send(&mut stream, "subscribe")?;
    let mut records = Records::new(stream, CLIENT_WAIT);
    let status = match records.next()? {
        Next::Record(record) if record.is(kind::STATUS) => reported(record, true),
        _ => {
            return Err(Failure::new(
                codes::SESSION_SUPERVISOR_FAILED,
                "the new Supervisor did not answer",
            ));
        }
    };
    let version = status
        .get("supervisor.version")
        .unwrap_or_default()
        .to_owned();
    out.record(&status);
    // Another ya-line can take the Session over at the same moment, such as the window of an older
    // AppImage, whose status stream adopts a Session that has no Supervisor.
    if status.get("supervisor.current") != Some("yes") {
        return Err(failed(format!(
            "a Supervisor of another version of ya-line ({version}) took the Session over"
        )));
    }
    out.record(&record.field("state", "restarted").field("version", version));
    Ok(())
}

/// Whether the program at `path`, a copy of ya-line, runs: it answers `--version`.
fn runs(path: &Path) -> bool {
    let mut command = childenv::command(path, std::iter::empty::<(&str, &str)>());
    command
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    spawn_written(&mut command)
        .and_then(|mut child| child.wait())
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(supervisor: &str, version: Option<&str>) -> Record {
        let mut record = Record::new(kind::STATUS).field("supervisor", supervisor);
        if let Some(version) = version {
            record.push("supervisor.version", version);
        }
        record
    }

    fn current(record: Record, from_supervisor: bool) -> (String, String) {
        let record = reported(record, from_supervisor);
        (
            record
                .get("supervisor.version")
                .unwrap_or("absent")
                .to_owned(),
            record
                .get("supervisor.current")
                .unwrap_or("absent")
                .to_owned(),
        )
    }

    #[test]
    fn a_supervisor_that_does_not_answer_leaves_the_stop_to_the_command() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        let socket = session::socket_path(&paths, "default");
        fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _hangs = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let mut out = Out::to(Box::new(std::io::sink()));
        let stopped = stopped_by_supervisor(&paths, "default", &mut out, Duration::ZERO);
        assert!(!stopped && !out.errored());
    }

    #[test]
    fn a_supervisor_that_does_not_answer_is_told_from_one_that_has_ended() {
        let moment = Duration::from_millis(100);
        let (stream, _hangs) = UnixStream::pair().unwrap();
        assert_eq!(version_of(stream, moment), Ok(String::new()));
        let (stream, ended) = UnixStream::pair().unwrap();
        ended.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(version_of(stream, moment).is_err());
    }

    #[test]
    fn the_status_says_whether_the_supervisor_is_of_this_version() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            current(status("running", Some(VERSION)), true),
            pair(VERSION, "yes")
        );
        assert_eq!(
            current(status("running", Some("0.0.9+000000000000")), true),
            pair("0.0.9+000000000000", "no")
        );
        // A Supervisor too old to name its version is of another.
        assert_eq!(current(status("running", None), true), pair("", "no"));
        // Read here, without its answer, it cannot be told.
        assert_eq!(
            current(status("running", Some("")), false),
            pair("", "unknown")
        );
        assert_eq!(current(status("none", Some("")), false), pair("", ""));
        // Each key once, in place.
        let line = reported(status("running", Some(VERSION)), true).to_line();
        assert_eq!(line.matches("supervisor.version=").count(), 1, "{line}");
        // Other records pass as they are.
        let other = Record::new("session").field("event", "started");
        assert_eq!(reported(other.clone(), true), other);
    }

    #[test]
    fn the_status_says_whether_the_newest_ya_line_is_newer_than_this_one() {
        let newer = |newest: Option<&str>, from_supervisor: bool| {
            let mut record = status("running", Some("0.0.1+000000000000"));
            if let Some(newest) = newest {
                record.push("ya-line.newest", newest);
            }
            reported(record, from_supervisor)
                .get("ya-line.newer")
                .unwrap_or("absent")
                .to_owned()
        };
        // This ya-line tells, whichever version the Supervisor that looked is of.
        for from_supervisor in [true, false] {
            assert_eq!(newer(Some("999.0.0"), from_supervisor), "yes");
            assert_eq!(
                newer(Some(env!("CARGO_PKG_VERSION")), from_supervisor),
                "no"
            );
            assert_eq!(newer(Some("0.0.0"), from_supervisor), "no");
            // No look found a release, or a record of a Supervisor too old to say.
            assert_eq!(newer(Some(""), from_supervisor), "");
            assert_eq!(newer(None, from_supervisor), "");
        }
    }
}
