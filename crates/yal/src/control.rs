//! The commands that control a Session: `yal start`, `show` and `stop`, and `yal status`. Each is
//! a client of the Supervisor's control socket (`supervisor.rs`). When a Session runs without a
//! Supervisor, the command starts one, which adopts the Session, instead of starting the
//! application again.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::childenv;
use crate::codes;
use crate::config::Config;
use crate::environment::Environment;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::procs;
use crate::provision;
use crate::records::{Record, kind};
use crate::runtime;
use crate::session;
use crate::status::{self, Probe};
use crate::supervisor::{self, REQUEST, SESSION, STOP};

/// How long a new Supervisor may take to open its control socket.
const SUPERVISOR_START: Duration = Duration::from_secs(15);
/// How long `stop` may take in all: every level with its limit, and a margin.
const STOP_TIME: Duration = Duration::from_secs(90);
/// How long `show` may take.
const SHOW_TIME: Duration = Duration::from_secs(45);
/// How long `yal status` waits for the Supervisor's status.
const CLIENT_WAIT: Duration = Duration::from_secs(10);

/// The copy of yal that long-lived processes run (ADR 0003).
pub fn copy_path(paths: &Paths) -> PathBuf {
    paths.data.join("bin/yal")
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

/// Puts a copy of the running yal into the data directory, unless the one there is the same, and
/// returns it. The copy is made beside it and renamed into place, so a Supervisor that runs the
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
    let tmp = dir.join(format!("yal.{}", std::process::id()));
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
/// yal in the data directory, with the clean child environment, in a process group of its own. A
/// signal to this command's group, such as the terminal's interrupt, does not reach it, and
/// neither does the end of the terminal or of the Launcher window: it outlives them.
pub fn spawn_supervisor(paths: &Paths, name: &str) -> Result<Child, Failure> {
    let copy = install_copy(paths)?;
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
    // A command that lives on, as `yal status --watch` does, collects it when it ends.
    std::thread::spawn(move || child.wait());
    found.map_err(|reason| Failure::new(codes::SESSION_SUPERVISOR_FAILED, reason))
}

/// Whether the application runs: the Environment's Session has a process.
fn session_runs(environment: &Environment) -> bool {
    !procs::members(&environment.prefix()).is_empty()
}

fn send(stream: &mut UnixStream, action: &str) -> Result<(), Failure> {
    let request = format!(
        "{}\n",
        Record::new(REQUEST).field("action", action).to_line()
    );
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
/// needs one and none runs. A Supervisor that was ending as the request came closes the
/// connection without a word, after it has let go of the Environment; the request then goes once
/// more, to a new Supervisor.
fn request(
    paths: &Paths,
    name: &str,
    action: &str,
    out: &mut Out,
    limit: Duration,
    done: &dyn Fn(&Record) -> bool,
) -> Result<Option<Record>, Failure> {
    let environment = Environment::new(paths, name);
    for _ in 0..2 {
        let mut stream = match connect(paths, name) {
            Some(stream) => stream,
            None if action == "start" || session_runs(&environment) => supervisor(paths, name)?,
            None => return Ok(None),
        };
        // A request the ending Supervisor could not take goes again too.
        if send(&mut stream, action).is_err() {
            continue;
        }
        if let Some(last) = relay(stream, out, limit, done)? {
            return Ok(Some(last));
        }
    }
    Ok(None)
}

fn is_event(record: &Record, events: &[&str]) -> bool {
    record.is(SESSION) && record.get("event").is_some_and(|e| events.contains(&e))
}

/// `yal start`: makes the Environment ready unless the application runs, starts it under a new
/// Supervisor, and returns once its first main window has been seen. An application that runs
/// already is asked to show its window instead.
pub fn start(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let environment = Environment::new(paths, name);
    // A Provisioning that runs, such as another start's, is waited for by this one; one that
    // finds the application running by then, started by another start, leaves it be.
    if !session_runs(&environment) {
        provision::provision_for_start(paths, name, out)?;
    }
    let timeout = supervisor::start_timeout(&Config::load(paths)?);
    // The Supervisor stops a start that sees no window in time, and then answers; this waits
    // for that.
    let started = |r: &Record| is_event(r, &["started", "shown"]);
    match request(paths, name, "start", out, timeout + STOP_TIME, &started)? {
        Some(record) if started(&record) || record.is(kind::ERROR) => Ok(()),
        // What the Supervisor left running is adopted by the next command.
        _ => Err(Failure::new(
            codes::SESSION_SUPERVISOR_FAILED,
            "it ended before the application showed a window",
        )),
    }
}

/// `yal show`: asks the running application to show its window.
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

/// `yal stop`: ends the Session by the gentlest level that works, through its Supervisor when one
/// runs, which then ends too; else, or when the Supervisor ends without finishing, here.
pub fn stop(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let done = |r: &Record| r.is(STOP) && r.get("state") == Some("done");
    if let Some(mut stream) = connect(paths, name) {
        send(&mut stream, "stop")?;
        if let Some(record) = relay(stream, out, STOP_TIME, &done)?
            && (done(&record) || record.is(kind::ERROR))
        {
            return Ok(());
        }
    }
    let wine = Config::load(paths)
        .ok()
        .and_then(|config| runtime::selected(paths, &config).ok())
        .and_then(|r| r.wine);
    let prefix = Environment::new(paths, name).prefix();
    let level = session::stop(wine.as_deref(), &prefix, &mut |level, processes| {
        out.record(
            &supervisor::stop_record(name, level.name(), "trying")
                .field("processes", processes.to_string()),
        );
    })?;
    out.record(&supervisor::stop_record(
        name,
        level.map_or("none", session::Level::name),
        "done",
    ));
    Ok(())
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

/// The status now: the Supervisor's, else read here. Alongside, the failure to start a Supervisor
/// for a Session that runs without one.
fn status_now(paths: &Paths, name: &str, probe: &mut Probe) -> (Record, Option<Failure>) {
    let failure = match subscription(paths, name, CLIENT_WAIT) {
        Ok(Some(mut records)) => {
            if let Ok(Next::Record(record)) = records.next()
                && record.is(kind::STATUS)
            {
                return (record, None);
            }
            None
        }
        Ok(None) => None,
        Err(failure) => Some(failure),
    };
    (status::snapshot(paths, name, probe), failure)
}

/// `yal status`.
pub fn status(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let (record, failure) = status_now(paths, name, &mut Probe::default());
    out.record(&record);
    failure.map_or(Ok(()), Err)
}

/// `yal status --watch`: the status now, then a new status record each time it changes: the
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
                        Ok(Next::Record(record)) if record.is(kind::STATUS) => show(record, out),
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
        show(status::snapshot(paths, name, &mut probe), out);
        if out.reader_gone() {
            return Ok(());
        }
        std::thread::sleep(status::WATCH_INTERVAL);
    }
}
