//! A Session under its Supervisor, with the Stand-in on the Managed runtime. A test each, so that
//! they run side by side:
//!
//! - **The Session.** `ya-line start` answers once a main window is seen, and gives the application
//!   its clean launch environment; windows are counted by class in `ya-line status`; a second start
//!   shows the running application; an application closed to its tray is a running Session that
//!   `ya-line show` brings back; the control socket, and a stop over it, by an end of session; and a
//!   session log without the window's title.
//! - **In a sway Bench**, the steps whose outcome sway or XWayland can change, the windows the
//!   Session maps, hides, shows and counts through the display and what ya-line reads of sway's
//!   tree: the start that answers once a main window is seen, a Popup counted, the main window
//!   hidden and shown by a second start, closed to the tray and shown by `ya-line show`, Notepad's
//!   window not counted as the application's, and the window's title kept out of the session log.
//!   What no compositor changes, the X11 Bench alone proves: everything else here.
//! - **An interrupted Provisioning**, whose programs are no Session, and which `ya-line start`
//!   finishes.
//! - **What runs beside the Session**, the Stand-in in another Prefix and a program that is not
//!   Wine's, is neither counted with it nor ended by a stop: one test for each level a stop ends by,
//!   as two of them only come after what a program, or the wine server, that does not answer is
//!   given (`docs/session.md`). After those two the application starts again.
//! - **A killed Supervisor**, whose Session `ya-line status` and a start adopt; and two Supervisors
//!   at once, of which one stays.
//! - **A start that sees no window** fails, and a stop ends one that still waits for it.
//! - **A Supervisor of another version** is reported, kept, and replaced on request, and
//!   `ya-line restart`.
//!
//! All but the interrupted Provisioning start from the prepared Environment (`docs/checks.md`), as
//! they read nothing a first install leaves.
//!
//! None of it depends on the desktop: the desktops' own Benches (`docs/desktops.md`) run the
//! suites that do, each of which starts and stops a Session there.
//!
//! Needs the built Stand-in (`scripts/build-stand-in --here`) and the pinned Runtime's archive
//! (`scripts/fetch-test-assets`); `scripts/check` provides both.

use crate::common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use bench::Kind;
use common::fixture::{Fixture, LONG, get};
use common::prepared;
use common::stand_in::{SOON, built, eventually};
use common::{Run, copy_program, write_program, ya_line_binary};
use rustix::process::Signal;
use ya_line::records::Record;

/// A window title that no Structural signal contains.
const TITLE: &str = "Recognisable-Title-7f3a";
/// A variable only ya-line's own process has, as an AppImage's hook would add one.
const PLANTED: &str = "YA_LINE_TEST_PLANTED=leaked";

/// A command running in the background, its output in a file: the programs a Wine program
/// starts, and the wine server, inherit its output and outlive it, so a pipe would not end.
struct Running {
    command: String,
    child: Child,
    out: fs::File,
}

impl Running {
    fn start(mut command: Command) -> Self {
        let out = tempfile::tempfile().expect("a file for the output");
        let child = command
            .stdout(out.try_clone().expect("a second handle"))
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()
            .expect("the program starts");
        Self {
            command: format!("{command:?}"),
            child,
            out,
        }
    }

    /// Waits for the command's end, at most `limit`, and returns what it reported.
    fn finish(mut self, limit: Duration) -> Run {
        let deadline = Instant::now() + limit;
        let status = loop {
            if let Some(status) = self
                .child
                .try_wait()
                .expect("the program can be waited for")
            {
                break status;
            }
            if Instant::now() > deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!("{} did not end within {limit:?}", self.command);
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut stdout = Vec::new();
        self.out.seek(SeekFrom::Start(0)).expect("readable");
        self.out.read_to_end(&mut stdout).expect("readable");
        let run = Run::from(Output {
            status,
            stdout,
            stderr: Vec::new(),
        });
        run.assert_exit_matches_errors();
        run
    }
}

/// Runs a command to its end, at most `limit`.
fn finish(command: Command, limit: Duration) -> Run {
    Running::start(command).finish(limit)
}

/// Whether a run reported a Session event.
fn has_event(run: &Run, event: &str) -> bool {
    run.of_kind("session")
        .iter()
        .any(|r| get(r, "event") == event)
}

/// Whether a process has `entry` (`NAME=value`) in its environment.
fn environ_has(pid: u32, entry: &str) -> bool {
    ya_line::procs::environ_has(pid, entry.as_bytes())
}

/// Whether a process holds a descriptor of the file at `path`.
fn holds(pid: u32, path: &Path) -> bool {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .any(|fd| fs::read_link(fd.path()).is_ok_and(|target| target == path))
}

/// The processes whose command line's first two words are a program and `supervise`, with this
/// root in their environment, but for a program that one of them is starting.
fn supervisors(root: &Path) -> Vec<u32> {
    let wanted = format!("YA_LINE_ROOT={}", root.display());
    let mut found: Vec<u32> = fs::read_dir("/proc")
        .expect("/proc")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            cmdline.split(|b| *b == 0).nth(1) == Some(b"supervise".as_slice())
                && environ_has(*pid, &wanted)
        })
        .collect();
    found.sort_unstable();
    bench::procs::without_children(&found)
}

fn kill(pid: u32) {
    signal(pid, Signal::KILL);
}

fn signal(pid: u32, signal: Signal) {
    if let Some(pid) = rustix::process::Pid::from_raw(pid as i32) {
        let _ = rustix::process::kill_process(pid, signal);
    }
}

/// Runs a command until it prints a line that begins with `marker` and then `ready` holds, then
/// kills it; returns what it printed.
fn kill_at(mut command: Command, marker: &str, ready: impl FnMut() -> Option<()>) -> String {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .expect("the command starts");
    let stdout = child.stdout.take().expect("its output");
    let mut printed = String::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.expect("a line");
        printed.push_str(&line);
        printed.push('\n');
        if line.starts_with(marker) {
            eventually("the moment to kill it", ready);
            let _ = child.kill();
            break;
        }
    }
    let _ = child.wait();
    printed
}

/// The hexadecimal form `YA_LINE_LAUNCH_ENVIRONMENT` takes: `NAME=value` entries, each ended by a
/// NUL.
fn encode_environment(command: &Command) -> String {
    let mut bytes = Vec::new();
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            bytes.extend_from_slice(name.as_encoded_bytes());
            bytes.push(b'=');
            bytes.extend_from_slice(value.as_encoded_bytes());
            bytes.push(0);
        }
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Waits until no Supervisor of the Environment is alive, as ya-line tells it: none holds the
/// Environment's lock. A killed one is out of the process table's count as soon as its command
/// line is gone, but holds its lock and its control socket until its last thread has ended: a
/// command meanwhile reaches the socket, and no status comes.
fn supervisor_ended(f: &Fixture, what: &str) {
    let paths = ya_line::paths::Paths::under(&f.root);
    eventually(what, || {
        (supervisors(&f.root).is_empty() && !ya_line::session::supervised(&paths, "default"))
            .then_some(())
    });
}

/// The running `stand-in.exe` processes of the Session.
fn stand_in(f: &Fixture) -> Vec<u32> {
    f.members()
        .into_iter()
        .filter(|pid| runs(*pid, "stand-in.exe"))
        .collect()
}

/// Whether a process runs the Windows program `image`.
fn runs(pid: u32, image: &str) -> bool {
    ya_line::procs::image(pid).is_some_and(|i| i.eq_ignore_ascii_case(image))
}

/// A Wine command in `prefix`, outside ya-line, as a person would run one, on the Runtime the
/// Environment runs on.
fn wine_in(f: &Fixture, prefix: &Path) -> Command {
    let list = f.succeed(&["runtime", "list"]);
    let selected = list
        .of_kind("runtime")
        .into_iter()
        .find(|r| get(r, "selected") == "yes")
        .expect("a selected Runtime");
    let mut command = f.bench.command(get(selected, "path"));
    command
        .env("WINEPREFIX", prefix)
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Whether a program with this image in `prefix` shows a window on the Bench's display.
fn window_of(f: &Fixture, prefix: &Path, image: &str) -> Option<()> {
    let windows = f.bench.x11_windows().ok()?;
    windows
        .iter()
        .any(|w| {
            w.viewable
                && w.pid.is_some_and(|pid| {
                    runs(pid, image)
                        && ya_line::procs::environ_var(pid, "WINEPREFIX").as_deref()
                            == Some(prefix.as_os_str().as_encoded_bytes())
                })
        })
        .then_some(())
}

/// Asks for a stop on the control socket, as a client of it does, and checks that the Session
/// ended by `level`.
fn stop_over_socket(f: &Fixture, level: &str) {
    let socket = f.root.join("run/default.sock");
    let mut stream = UnixStream::connect(&socket).expect("the control socket");
    writeln!(stream, "@@request action=stop").expect("sent");
    stream
        .set_read_timeout(Some(Duration::from_secs(90)))
        .expect("a timeout");
    let mut seen = Vec::new();
    for line in BufReader::new(stream).lines() {
        let line = line.expect("a line");
        let record = Record::parse(&line).unwrap_or_else(|| panic!("not a record: {line:?}"));
        seen.push(line);
        assert!(!record.is("error"), "{seen:?}");
        if record.is("stop") && get(&record, "state") == "done" {
            assert_eq!(get(&record, "level"), level, "{seen:?}");
            assert!(f.members().is_empty(), "the Prefix still has programs");
            return;
        }
    }
    panic!("the Supervisor closed the connection without finishing: {seen:?}");
}

/// Runs `ya-line stop` and checks that it ended the Session by `level`.
fn stop_by(f: &Fixture, level: &str) {
    let run = f.succeed(&["stop"]);
    assert!(f.members().is_empty(), "the Prefix still has programs");
    let done = run
        .of_kind("stop")
        .into_iter()
        .find(|r| get(r, "state") == "done")
        .unwrap_or_else(|| panic!("no stop record in {}", run.stdout));
    assert_eq!(get(done, "level"), level, "{}", run.stdout);
}

/// What a start that answers once a main window is seen leaves: a running Session under one
/// Supervisor, its main window counted, one Stand-in. Gives the Stand-in's processes and the
/// Supervisor's.
fn assert_started(f: &Fixture, started: &Run) -> (Vec<u32>, Vec<u32>) {
    assert_eq!(started.status, 0, "{}", started.stdout);
    assert!(has_event(started, "started"), "{}", started.stdout);
    let status = f.status();
    assert_eq!(get(&status, "state"), "running", "{status:?}");
    assert_eq!(get(&status, "supervisor"), "running", "{status:?}");
    assert_eq!(get(&status, "windows.main"), "1", "{status:?}");
    let application = stand_in(f);
    assert_eq!(application.len(), 1, "{application:?}");
    let supervisor = supervisors(&f.root);
    assert_eq!(supervisor.len(), 1, "{supervisor:?}");
    (application, supervisor)
}

/// Windows are counted by class: a Popup, and its going.
fn popup_counted(f: &Fixture) {
    f.ask("popup");
    f.status_until("windows.popup", "1");
    f.ask("close-popups");
    f.status_until("windows.popup", "0");
}

/// A second start starts nothing and shows the hidden window: started again, the Stand-in hands
/// over to the running one, `application`, and ends, and no Supervisor runs but `supervisor`.
fn shown_by_a_second_start(f: &Fixture, application: &[u32], supervisor: &[u32]) {
    f.ask("hide");
    f.status_until("windows.main", "0");
    let again = f.succeed(&["start"]);
    assert!(has_event(&again, "shown"), "{}", again.stdout);
    assert_eq!(f.main(), "shown");
    eventually("the second Stand-in to hand over and end", || {
        (stand_in(f) == application).then_some(())
    });
    assert_eq!(supervisors(&f.root), supervisor, "a second Supervisor runs");
}

/// Closed to its tray, the application is a running Session, and `ya-line show` brings it back.
fn shown_from_the_tray(f: &Fixture) {
    f.ask("close");
    let hidden = f.status_until("windows.main", "0");
    assert_eq!(get(&hidden, "state"), "running", "{hidden:?}");
    let shown = f.ya_line(&["show"]);
    assert_eq!(shown.status, 0, "{}", shown.stdout);
    assert!(has_event(&shown, "shown"), "{}", shown.stdout);
    assert_eq!(f.main(), "shown");
}

/// Waits until `ya-line status` counts the Session's own processes and no other, and gives it.
fn its_own_counted(f: &Fixture) -> Record {
    eventually("the Session's own processes to be counted", || {
        let status = f.status();
        (get(&status, "processes") == f.members().len().to_string()).then_some(status)
    })
}

/// A program of the Session's Prefix that is not the application's: its process is the Session's,
/// its window is not the application's.
fn notepad_is_no_window_of_the_applications(f: &Fixture) {
    let mut helper = wine_in(f, &f.prefix())
        .arg("notepad")
        .spawn()
        .expect("Notepad starts");
    eventually("Notepad's window in the Session's Prefix", || {
        window_of(f, &f.prefix(), "notepad.exe")
    });
    let with_helper = its_own_counted(f);
    assert_eq!(get(&with_helper, "windows.main"), "1", "{with_helper:?}");
    for process in ya_line::procs::members(&f.prefix()) {
        if runs(process.pid, "notepad.exe") {
            kill(process.pid);
        }
    }
    let _ = helper.wait();
}

/// The session log of a Session that ended: records only, Structural signals only, and the title
/// the Stand-in's window was given nowhere.
fn log_without_the_title(f: &Fixture) {
    let log = f.log();
    assert!(
        !log.contains(TITLE),
        "the window's title is in the session log"
    );
    assert!(log.contains("event=started"), "{log}");
    assert!(log.contains("@@stop "), "{log}");
    assert!(log.lines().all(|l| l.starts_with("@@")), "{log}");
}

/// What runs beside a Session and is none of it: the Stand-in itself in a Prefix whose path begins
/// with the Session's Prefix's, so that only an exact match tells them apart; and a program that is
/// not Wine's with the Session's Prefix in its environment, as a shell where a person exported
/// `WINEPREFIX`.
struct Beside {
    prefix: PathBuf,
    /// The other Stand-in and its wine server.
    programs: Vec<u32>,
    stand_in: Child,
    exported: Child,
}

impl Beside {
    fn start(f: &Fixture) -> Self {
        let mut prefix = f.prefix().into_os_string();
        prefix.push("-other");
        let prefix = PathBuf::from(prefix);
        prepared::prefix_alone(&f.bench, &prefix);
        let stand_in = wine_in(f, &prefix)
            .arg(built("stand-in.exe"))
            .spawn()
            .expect("the other Stand-in starts");
        eventually("the other Stand-in's window", || {
            window_of(f, &prefix, "stand-in.exe")
        });
        let programs: Vec<u32> = ya_line::procs::of_prefix(&prefix)
            .iter()
            .filter(|p| p.comm.starts_with("wineserver") || runs(p.pid, "stand-in.exe"))
            .map(|p| p.pid)
            .collect();
        assert_eq!(programs.len(), 2, "the other Stand-in and its wine server");
        let exported = f
            .bench
            .command("sleep")
            .arg("900")
            .env("WINEPREFIX", f.prefix())
            .spawn()
            .expect("a program with the Prefix exported starts");
        Self {
            prefix,
            programs,
            stand_in,
            exported,
        }
    }

    /// Neither is counted: not among the Session's processes, nor among its windows.
    fn not_counted(&self, f: &Fixture) {
        let status = its_own_counted(f);
        assert_eq!(get(&status, "windows.main"), "1", "{status:?}");
        assert_eq!(get(&status, "windows.popup"), "0", "{status:?}");
        assert!(
            f.members()
                .iter()
                .all(|pid| !self.programs.contains(pid) && *pid != self.exported.id()),
            "a process beside the Session is counted as the Session's"
        );
    }

    /// The Session's stop ended neither; they are ended here.
    fn untouched(mut self) {
        for pid in &self.programs {
            assert!(
                ya_line::procs::alive(*pid),
                "the other Prefix's process {pid} was ended"
            );
        }
        assert!(
            self.exported.try_wait().expect("waitable").is_none(),
            "the program with the Prefix exported was ended"
        );
        let _ = self.exported.kill();
        let _ = self.exported.wait();
        for process in ya_line::procs::of_prefix(&self.prefix) {
            kill(process.pid);
        }
        let _ = self.stand_in.wait();
    }
}

#[test]
fn a_session_runs_under_its_supervisor_in_an_x11_bench() {
    let f = Fixture::prepared(Kind::X11);

    // `ya-line start` starts a detached Supervisor and answers once the first main window is seen.
    // Its launch environment is the one YA_LINE_LAUNCH_ENVIRONMENT holds, as the AppImage passes it;
    // a variable only ya-line's own process has reaches nothing, and neither does a descriptor it
    // inherited, as an AppImage's runtime passes some on.
    let mut command = f.command(&["start"]);
    let launch = encode_environment(&command);
    let (name, value) = PLANTED.split_once('=').expect("NAME=value");
    command
        .env(name, value)
        .env("YA_LINE_LAUNCH_ENVIRONMENT", launch);
    let marker = f.bench.dir().join("inherited");
    fs::write(&marker, b"").expect("a file to hold");
    let inherited = rustix::fs::open(
        &marker,
        rustix::fs::OFlags::RDONLY,
        rustix::fs::Mode::empty(),
    )
    .expect("opened without close-on-exec");
    let started = finish(command, LONG);
    drop(inherited);
    let (application, supervisor) = assert_started(&f, &started);
    for pid in f.members().into_iter().chain(supervisor.iter().copied()) {
        assert!(
            !environ_has(pid, PLANTED),
            "process {pid} got the planted variable"
        );
        assert!(
            !holds(pid, &marker),
            "process {pid} holds a descriptor ya-line inherited"
        );
    }
    // A Host program the application starts: the opener, through Wine.
    f.ask("link");
    let opened = eventually("the opener to be called", || {
        f.bench.opened().into_iter().next()
    });
    assert!(
        !opened.env.iter().any(|e| e == PLANTED),
        "the opener got it"
    );
    f.ask(&format!("title {TITLE}"));

    popup_counted(&f);
    shown_by_a_second_start(&f, &application, &supervisor);
    shown_from_the_tray(&f);

    // The control socket speaks the record protocol: a subscription gets the status and each
    // change; a request it does not know is refused with a code.
    let socket = f.root.join("run/default.sock");
    let mut subscription = UnixStream::connect(&socket).expect("the control socket");
    writeln!(subscription, "@@request action=subscribe").expect("sent");
    subscription
        .set_read_timeout(Some(SOON))
        .expect("a timeout");
    let mut reader = BufReader::new(subscription.try_clone().expect("a second handle"));
    let mut next = || {
        let mut line = String::new();
        reader.read_line(&mut line).expect("a record");
        Record::parse(line.trim_end()).unwrap_or_else(|| panic!("not a record: {line:?}"))
    };
    let first = next();
    assert!(first.is("status"), "{first:?}");
    f.ask("popup");
    let deadline = Instant::now() + SOON;
    while get(&next(), "windows.popup") != "1" {
        assert!(Instant::now() < deadline, "no status with the Popup");
    }
    f.ask("close-popups");
    drop(subscription);
    let mut bad = UnixStream::connect(&socket).expect("the control socket");
    writeln!(bad, "@@request action=dance").expect("sent");
    let mut line = String::new();
    BufReader::new(bad).read_line(&mut line).expect("an answer");
    let refusal = Record::parse(line.trim_end()).expect("a record");
    assert_eq!(get(&refusal, "code"), "session/bad-request", "{line}");

    notepad_is_no_window_of_the_applications(&f);

    // A stop asked for there ends the Session by an end of session.
    stop_over_socket(&f, "end-session");
    log_without_the_title(&f);
    f.bench.stop().expect("the Bench stops");
}

/// In a sway Bench, the steps whose outcome sway or XWayland can change; the X11 Bench's tests
/// prove the rest (the module's comment names both).
#[test]
fn a_session_runs_under_its_supervisor_in_a_sway_bench() {
    let f = Fixture::prepared(Kind::Sway);
    let (application, supervisor) = assert_started(&f, &f.succeed(&["start"]));
    f.ask(&format!("title {TITLE}"));
    popup_counted(&f);
    shown_by_a_second_start(&f, &application, &supervisor);
    shown_from_the_tray(&f);
    notepad_is_no_window_of_the_applications(&f);
    // Which level ends the Session, the X11 Bench's tests prove.
    f.succeed(&["stop"]);
    assert!(f.members().is_empty(), "the Prefix still has programs");
    log_without_the_title(&f);
    f.bench.stop().expect("the Bench stops");
}

/// A Provisioning interrupted while its installer runs leaves programs in the Prefix for a while.
/// They are Provisioning's, not a Session: `ya-line status` neither counts nor adopts them. `ya-line
/// start` then finishes the Provisioning and starts the application.
#[test]
fn a_start_finishes_an_interrupted_provisioning_whose_programs_are_no_session() {
    let f = Fixture::new(Kind::X11);
    let installer_runs = || {
        ya_line::procs::of_prefix(&f.prefix())
            .iter()
            .any(|p| runs(p.pid, "stand-in-setup.exe"))
            .then_some(())
    };
    // The installer waits before it installs (docs/stand-in.md): an install takes well under a
    // second, and looking for its process every so often could miss it.
    let mut provision = f.command(&["provision"]);
    provision.env("YA_LINE_STANDIN_SETUP_HOLD", "5");
    let interrupted = kill_at(provision, "@@progress step=install", installer_runs);
    assert!(
        interrupted.contains("@@progress step=install"),
        "{interrupted}"
    );
    let leftovers = eventually("the interrupted run's programs", || {
        let left = ya_line::procs::of_prefix(&f.prefix());
        (!left.is_empty()).then_some(left)
    });
    assert!(leftovers.iter().all(|p| p.provisioning), "{leftovers:?}");
    let status = f.status();
    assert_eq!(get(&status, "session"), "stopped", "{status:?}");
    assert_eq!(get(&status, "supervisor"), "none", "{status:?}");
    assert_eq!(get(&status, "processes"), "0", "{status:?}");
    assert!(
        !ya_line::procs::of_prefix(&f.prefix()).is_empty(),
        "the leftovers ended before the status was taken"
    );
    assert!(
        supervisors(&f.root).is_empty(),
        "a Supervisor adopted Provisioning's programs"
    );

    let started = f.succeed(&["start"]);
    assert!(
        !started.of_kind("step").is_empty(),
        "start did not provision"
    );
    assert_started(&f, &started);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// By an end of session, on which every program of the Session ends by itself.
#[test]
fn what_runs_beside_a_session_is_not_counted_and_outlives_an_end_of_session() {
    let f = Fixture::prepared(Kind::X11);
    f.succeed(&["start"]);
    let beside = Beside::start(&f);
    beside.not_counted(&f);
    stop_by(&f, "end-session");
    beside.untouched();
    f.bench.stop().expect("the Bench stops");
}

/// An application that refuses the end of the session is ended with the wine server. It starts again
/// after that, as after any stop.
#[test]
fn what_runs_beside_a_session_outlives_the_end_of_its_wine_server() {
    let f = Fixture::prepared(Kind::X11);
    f.succeed(&["start"]);
    let beside = Beside::start(&f);
    f.ask("end-session refuse");
    stop_by(&f, "wineserver");
    beside.untouched();
    assert_started(&f, &f.succeed(&["start"]));
    f.bench.stop().expect("the Bench stops");
}

/// With a wine server that does not answer, the Session is ended by force. The application starts
/// again after that too.
#[test]
fn what_runs_beside_a_session_outlives_its_end_by_force() {
    let f = Fixture::prepared(Kind::X11);
    f.succeed(&["start"]);
    let beside = Beside::start(&f);
    let server = ya_line::procs::members(&f.prefix())
        .into_iter()
        .find(|p| p.comm.starts_with("wineserver"))
        .expect("the Session's wine server");
    signal(server.pid, Signal::STOP);
    stop_by(&f, "force");
    beside.untouched();
    assert_started(&f, &f.succeed(&["start"]));
    f.bench.stop().expect("the Bench stops");
}

/// A killed Supervisor leaves the application running, and the next command that looks for its
/// Session adopts it. Of two Supervisors at once, exactly one stays.
#[test]
fn a_session_whose_supervisor_was_killed_is_adopted_and_two_supervisors_leave_one() {
    let f = Fixture::prepared(Kind::X11);
    let (application, supervisor) = assert_started(&f, &f.succeed(&["start"]));

    // `ya-line status` adopts the Session.
    kill(supervisor[0]);
    supervisor_ended(&f, "the Supervisor to end");
    assert_eq!(
        stand_in(&f),
        application,
        "the application ended with its Supervisor"
    );
    let adopted = f.status();
    assert_eq!(get(&adopted, "supervisor"), "running", "{adopted:?}");
    assert_eq!(get(&adopted, "state"), "running", "{adopted:?}");
    let adopter = supervisors(&f.root);
    assert_eq!(adopter.len(), 1, "{adopter:?}");
    assert_ne!(adopter, supervisor);
    assert_eq!(
        stand_in(&f),
        application,
        "adoption started the application again"
    );
    let log = f.log();
    assert!(log.contains("adopted=yes"), "{log}");

    // So does `ya-line start`: it shows the window and starts nothing.
    kill(adopter[0]);
    supervisor_ended(&f, "the Supervisor to end");
    let restarted = f.succeed(&["start"]);
    assert!(has_event(&restarted, "shown"), "{}", restarted.stdout);
    eventually("the second Stand-in to hand over and end", || {
        (stand_in(&f) == application).then_some(())
    });
    let by_start = supervisors(&f.root);
    assert_eq!(by_start.len(), 1, "{by_start:?}");
    assert_ne!(by_start, adopter);

    // Two Supervisors started at once: exactly one survives.
    kill(by_start[0]);
    supervisor_ended(&f, "the Supervisor to end");
    let spawn = || -> Child {
        f.command(&["supervise", "--environment", "default"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()
            .expect("a Supervisor starts")
    };
    let mut pair = [spawn(), spawn()];
    let ended = eventually("one of the two to end", || {
        pair.iter_mut()
            .position(|c| matches!(c.try_wait(), Ok(Some(_))))
    });
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(supervisors(&f.root).len(), 1, "not exactly one survived");
    assert!(
        pair[1 - ended].try_wait().expect("waitable").is_none(),
        "the other ended too"
    );
    assert_eq!(get(&f.status(), "supervisor"), "running");

    stop_by(&f, "end-session");
    for one in &mut pair {
        let _ = one.wait();
    }
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_start_that_sees_no_window_fails_and_a_stop_ends_one_that_waits_for_it() {
    let f = Fixture::prepared(Kind::X11);
    let hidden = || {
        let mut command = f.command(&["start"]);
        command.env("YA_LINE_STANDIN_START_HIDDEN", "1");
        command
    };

    // A start that sees no main window in time fails and leaves nothing running.
    f.succeed(&["config", "set", "session.start_timeout", "5"]);
    let failed = finish(hidden(), LONG);
    assert_ne!(failed.status, 0, "{}", failed.stdout);
    assert_eq!(get(failed.first("error"), "code"), "session/no-window");
    assert!(
        f.members().is_empty(),
        "the failed start left programs running"
    );
    supervisor_ended(&f, "the Supervisor to end");

    // A stop while a start waits for the application's window ends that start too: the start
    // fails with `session/stopped`, and nothing starts the application again.
    f.succeed(&["config", "set", "session.start_timeout", "120"]);
    let starting = Running::start(hidden());
    eventually("the hidden Stand-in to run", || {
        (!stand_in(&f).is_empty()).then_some(())
    });
    assert!(
        f.root.join("state/logs/default/session.1.log").is_file(),
        "a new Session moves the earlier one's log along"
    );
    // Which level ends a Stand-in that is still starting does not matter here.
    f.succeed(&["stop"]);
    assert!(f.members().is_empty(), "the Prefix still has programs");
    let stopped = starting.finish(SOON);
    assert_ne!(stopped.status, 0, "{}", stopped.stdout);
    assert_eq!(
        get(stopped.first("error"), "code"),
        "session/stopped",
        "{}",
        stopped.stdout
    );
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        f.members().is_empty(),
        "the stopped start was started again"
    );
    supervisor_ended(&f, "the Supervisor to end");
    f.bench.stop().expect("the Bench stops");
}

/// What `ya-line --version` prints after `ya-line `, such as `0.1.0+1a2b3c4d5e6f`.
fn version_of(ya_line: &Path) -> String {
    let out = Command::new(ya_line)
        .arg("--version")
        .output()
        .expect("ya-line --version runs");
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .strip_prefix("ya-line ")
        .expect("ya-line's banner")
        .to_owned()
}

/// A copy of this ya-line that is of another version: the build identifier in its version written
/// over with zeros, as a ya-line built from another commit would carry another. Returns the copy
/// and its version.
fn ya_line_of_another_version(dir: &Path) -> (PathBuf, String) {
    let ya_line = ya_line_binary();
    let version = version_of(&ya_line);
    let (release, build) = version.split_once('+').expect("a build identifier");
    let other = format!("{release}+{}", "0".repeat(build.len()));
    let bytes = fs::read(&ya_line).expect("ya-line");
    let mut patched = Vec::with_capacity(bytes.len());
    let mut rest = bytes.as_slice();
    while let Some(at) = rest
        .windows(version.len())
        .position(|w| w == version.as_bytes())
    {
        patched.extend_from_slice(&rest[..at]);
        patched.extend_from_slice(other.as_bytes());
        rest = &rest[at + version.len()..];
    }
    patched.extend_from_slice(rest);
    assert_ne!(patched, bytes, "the version is in ya-line's program");
    let path = dir.join("ya-line-of-another-version");
    write_program(&path, &patched);
    assert_eq!(version_of(&path), other);
    (path, other)
}

/// A Supervisor of another version, such as the one an AppImage that was since replaced started,
/// is reported as such, is left running by this ya-line's start and by the AppImage's own start,
/// and is replaced only on request, by one of this version that takes the Session over: the
/// application's processes go on as they were (ADR 0003). `ya-line restart` then ends the
/// application and starts it again.
#[test]
fn a_supervisor_of_another_version_is_reported_kept_and_restarted_without_ending_the_session() {
    // Made ready by this ya-line: the other version's start then finds every step satisfied.
    let f = Fixture::prepared(Kind::X11);
    let this = version_of(&ya_line_binary());
    let (other_ya_line, other) = ya_line_of_another_version(f.bench.dir());
    let mut start = f.bench.command(&other_ya_line);
    start.arg("start").env("YA_LINE_ROOT", &f.root);
    let run = finish(start, LONG);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let [old] = supervisors(&f.root)[..] else {
        panic!("one Supervisor runs");
    };
    let application = stand_in(&f);
    assert!(!application.is_empty(), "the application runs");

    let status = f.status();
    assert_eq!(get(&status, "supervisor"), "running");
    assert_eq!(get(&status, "supervisor.version"), other);
    assert_eq!(get(&status, "supervisor.current"), "no");
    let watched = kill_at(f.command(&["status", "--watch"]), "@@status", || Some(()));
    assert!(watched.contains(" supervisor.current=no"), "{watched}");

    // A restart that could not start a new Supervisor, here because this ya-line's copy cannot be
    // written, leaves the one that runs be.
    let bin = f.root.join("data/bin");
    let set_mode = |mode| {
        fs::set_permissions(&bin, std::os::unix::fs::PermissionsExt::from_mode(mode))
            .expect("the copy's directory");
    };
    set_mode(0o555);
    let refused = f.ya_line(&["restart-supervisor"]);
    set_mode(0o755);
    assert_ne!(refused.status, 0, "{}", refused.stdout);
    assert_eq!(
        refused.error_codes(),
        ["session/supervisor-failed"],
        "{}",
        refused.stdout
    );
    assert_eq!(supervisors(&f.root), [old], "the Supervisor runs on");
    assert_eq!(stand_in(&f), application);

    // The AppImage's start puts this ya-line's copy in place of the other; neither it nor a start
    // touches the Supervisor that runs. The AppImage's entry point is a copy of ya-line named
    // `AppRun`, which runs the image's ya-line with the arguments.
    let image = f.bench.dir().join("image");
    fs::create_dir_all(image.join("usr/bin")).expect("the image's directories");
    copy_program(&ya_line_binary(), &image.join("AppRun"));
    copy_program(&ya_line_binary(), &image.join("usr/bin/ya-line"));
    let mut through_image = f.bench.command(image.join("AppRun"));
    through_image.arg("status").env("YA_LINE_ROOT", &f.root);
    let run = finish(through_image, SOON);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(
        fs::read(f.root.join("data/bin/ya-line")).expect("the copy"),
        fs::read(ya_line_binary()).expect("ya-line"),
    );
    let run = f.succeed(&["start"]);
    assert!(has_event(&run, "shown"), "{}", run.stdout);
    assert_eq!(supervisors(&f.root), [old]);
    assert_eq!(get(&f.status(), "supervisor.version"), other);

    let run = f.succeed(&["restart-supervisor"]);
    let record = run.first("supervisor");
    assert_eq!(get(record, "state"), "restarted", "{}", run.stdout);
    assert_eq!(get(record, "previous"), other);
    assert_eq!(get(record, "version"), this);
    assert_eq!(get(run.first("status"), "supervisor.current"), "yes");
    let [new] = supervisors(&f.root)[..] else {
        panic!("one Supervisor runs: {:?}", supervisors(&f.root));
    };
    assert_ne!(new, old);
    // The program by which the start above asked it to show itself may still be ending.
    eventually("the application to go on as it was", || {
        (stand_in(&f) == application).then_some(())
    });
    assert!(!f.main().is_empty(), "the application answers");
    let status = f.status();
    assert_eq!(get(&status, "state"), "running");
    assert_eq!(get(&status, "supervisor.version"), this);
    assert_eq!(get(&status, "supervisor.current"), "yes");

    // A restart, as the Launcher's notice of settings that wait for one asks for, ends the Session
    // as a stop does and starts the application again, under a Supervisor of its own.
    let run = f.succeed(&["restart"]);
    let done = run
        .of_kind("stop")
        .into_iter()
        .filter(|r| get(r, "state") == "done")
        .count();
    assert_eq!(done, 1, "one stop, done: {}", run.stdout);
    assert!(has_event(&run, "started"), "{}", run.stdout);
    let restarted = stand_in(&f);
    assert!(!restarted.is_empty(), "the application runs again");
    assert!(
        restarted.iter().all(|pid| !application.contains(pid)),
        "{restarted:?} are not {application:?}"
    );
    let [again] = supervisors(&f.root)[..] else {
        panic!("one Supervisor runs: {:?}", supervisors(&f.root));
    };
    assert_ne!(again, new);
    assert_eq!(get(&f.status(), "state"), "running");

    // Without a Session no Supervisor is started again.
    stop_by(&f, "end-session");
    supervisor_ended(&f, "the Supervisor to end with the Session");
    let run = f.succeed(&["restart-supervisor"]);
    let record = run.first("supervisor");
    assert_eq!(get(record, "state"), "ended", "{}", run.stdout);
    assert_eq!(record.get("previous"), None, "{}", run.stdout);
    assert!(supervisors(&f.root).is_empty());
    assert_eq!(get(&f.status(), "supervisor.current"), "");

    f.bench.stop().expect("the Bench stops");
}
