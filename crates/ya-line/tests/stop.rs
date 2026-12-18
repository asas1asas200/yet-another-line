//! What a stop does before it ends any process (ticket 61), with the Stand-in on the Managed runtime
//! in both Bench kinds, i3 on X11 and sway, one Bench each. The Stand-in's App profile names its
//! call program, a program of its own as LINE's call plug-in is, as one whose windows a stop asks to
//! close first:
//!
//! - Not in a call, no window of the call program shows: a stop asks nothing to close and waits for
//!   nothing, and the end of the session ends the Session.
//! - In a call, `ya-line stop` asks the call program's window to close (`level=close`), as its close
//!   button would. The call program writes that it was asked, hides its window and ends two seconds
//!   later, as a call plug-in that tells the other side; the stop goes on to the end of the session
//!   once it has ended, and not before: had the stop gone on at once, the end of the session would
//!   have reached the call program before it ended.
//! - A call program that goes on running once asked, as a call plug-in that runs from its
//!   application's start may, is waited for as long as the level's time and no longer; the end of
//!   the session ends it, and nothing of the Session is left.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive, as the compositor tests do.

mod common;

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use bench::Kind;
use common::fixture::{Fixture, get};
use common::stand_in::eventually;
use ya_line::records::Record;

/// The call program's image name.
const CALL: &str = "stand-in-call.exe";
/// How long a stop waits for the programs whose windows it asked to close (`session.rs`).
const CLOSE_TIME: Duration = Duration::from_secs(5);
/// How long the call program takes to end once asked to close (`standin/app/src/call_program.rs`).
const HANG_UP: Duration = Duration::from_secs(2);
/// How much later than the other a record of the stop may come: the Supervisor passes each on at
/// its next look, four times a second, and later on a busy machine.
const RELAY: Duration = Duration::from_secs(1);

/// The call file, where the call program writes what becomes of its call, as the Host sees it.
fn call_file(f: &Fixture) -> PathBuf {
    f.prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
        .join("AppData/Local/YaLineStandIn/call")
}

/// What the call program wrote, a word a line.
fn written(f: &Fixture) -> Vec<String> {
    std::fs::read_to_string(call_file(f))
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Whether a window of the call program shows on X: one the window manager manages, mapped.
fn call_window_shown(f: &Fixture) -> bool {
    let members = f.members();
    f.bench.x11_windows().expect("the windows").iter().any(|w| {
        w.viewable
            && !w.override_redirect
            && w.pid.is_some_and(|pid| {
                members.contains(&pid)
                    && ya_line::procs::image(pid).is_some_and(|i| i.eq_ignore_ascii_case(CALL))
            })
    })
}

/// Starts the Stand-in and its call program, `stay` passed on when asked, and waits until the call
/// program shows its window.
fn start_a_call(f: &Fixture, stay: bool) {
    f.succeed(&["start"]);
    f.main_until("shown");
    f.ask(if stay {
        "call-program stay"
    } else {
        "call-program"
    });
    eventually("the call program to show its window", || {
        (call_window_shown(f) && written(f) == ["open"]).then_some(())
    });
}

/// The `stop` records of one `ya-line stop`, each with when it came; the stop succeeds, and leaves
/// nothing of the Session.
struct Stopped(Vec<(Record, Instant)>);

impl Stopped {
    fn run(f: &Fixture) -> Self {
        let mut command = f.bench.command(common::ya_line_binary());
        command
            .arg("stop")
            .env("YA_LINE_ROOT", &f.root)
            .env(ya_line::runtime::OVERLAY_VAR, common::runtime_overlay())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().expect("ya-line stop starts");
        let stdout = child.stdout.take().expect("its output");
        let (lines, received) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if lines.send((line, Instant::now())).is_err() {
                    return;
                }
            }
        });
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut printed = String::new();
        let mut records = Vec::new();
        loop {
            match received.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok((line, at)) => {
                    if let Some(record) = Record::parse(&line).filter(|r| r.is("stop")) {
                        records.push((record, at));
                    }
                    printed.push_str(&line);
                    printed.push('\n');
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("ya-line stop did not end within two minutes:\n{printed}");
                }
            }
        }
        let status = child.wait().expect("ya-line stop ends");
        assert!(status.success(), "{status}:\n{printed}");
        assert!(
            f.members().is_empty(),
            "a program of the Session outlived the stop: {:?}\n{printed}",
            f.members()
        );
        Self(records)
    }

    /// The levels of the records in `state`, in order.
    fn levels(&self, state: &str) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(r, _)| get(r, "state") == state)
            .map(|(r, _)| get(r, "level"))
            .collect()
    }

    /// How long after the close began the end of the session began.
    fn closing(&self) -> Duration {
        let begun = |level: &str| {
            self.0
                .iter()
                .find(|(r, _)| get(r, "state") == "trying" && get(r, "level") == level)
                .map(|(_, at)| *at)
                .unwrap_or_else(|| panic!("no {level} in {:?}", self.levels("trying")))
        };
        begun("end-session") - begun("close")
    }
}

fn exercise(kind: Kind) {
    let f = Fixture::prepared(kind);

    // Not in a call: nothing is asked to close, and nothing waited for.
    f.succeed(&["start"]);
    f.main_until("shown");
    let stopped = Stopped::run(&f);
    assert_eq!(stopped.levels("trying"), ["end-session"]);
    assert_eq!(stopped.levels("done"), ["end-session"]);

    // In a call: the call program's window is asked to close first, and the call program is given
    // the time it takes to end by itself, before the end of the session; no more.
    start_a_call(&f, false);
    let stopped = Stopped::run(&f);
    assert_eq!(stopped.levels("trying"), ["close", "end-session"]);
    assert_eq!(stopped.levels("done"), ["end-session"]);
    assert_eq!(written(&f), ["open", "close", "ended"]);
    let closing = stopped.closing();
    assert!(
        closing >= HANG_UP - RELAY && closing < CLOSE_TIME,
        "the end of the session began {closing:?} after the close"
    );
    let log = f.log();
    assert!(log.contains("level=close state=trying"), "{log}");

    // A call program that goes on running once asked: waited for until the level's time is up, and
    // then ended with the rest.
    start_a_call(&f, true);
    let stopped = Stopped::run(&f);
    assert_eq!(stopped.levels("trying"), ["close", "end-session"]);
    assert_eq!(stopped.levels("done"), ["end-session"]);
    assert_eq!(written(&f), ["open", "close", "end-session"]);
    let closing = stopped.closing();
    assert!(
        closing >= CLOSE_TIME - RELAY && closing < CLOSE_TIME * 2,
        "the end of the session began {closing:?} after the close"
    );

    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_stop_closes_the_call_programs_window_first_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn a_stop_closes_the_call_programs_window_first_in_a_sway_bench() {
    exercise(Kind::Sway);
}
