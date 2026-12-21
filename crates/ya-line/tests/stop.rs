//! What a stop does before it ends any process, with the Stand-in on the Managed
//! runtime in both Bench kinds, i3 on X11 and sway, one Bench each. The Stand-in's App profile
//! names its call program, a program of its own as LINE's call plug-in is, as one whose windows a
//! stop asks to close first and which asks for a confirmation, as LineCall asks "End this call?":
//!
//! - Not in a call, no window of the call program shows: a stop asks nothing to close and waits for
//!   nothing, and the end of the session ends the Session, although the Stand-in is one of the
//!   programs that start with Windows: Wine starts none of them again after it.
//! - In a call, `ya-line stop` asks the call program's window to close (`level=close`), as its
//!   close button would. The call program asks for a confirmation, in a window that belongs to the
//!   call window; the stop presses Return in it, its default button, and the call program hides its
//!   call window and ends the call a second later, as a hang-up leaves for the other side, while it
//!   runs on, as LineCall does. The stop goes on to the end of the session the grace after the call
//!   window went, once the call has ended, and without waiting for the call program to end.
//! - A call program that asks nothing and goes on with the call is waited for as long as the
//!   level's time and no longer.
//!
//! After either, nothing of the Session is left. The end of the session ends the call program,
//! which runs on; on a machine kept busy on every core, Wine's end of session was seen to stall on
//! it, wineboot's dialog for a program that does not answer showing, until the stop ended the wine
//! server 30 seconds later, and the tests take either level for the one that ends the Session.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`). Needs the built
//! Stand-in and the pinned Runtime's archive, as the compositor tests do.

use crate::common;

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bench::Kind;
use common::fixture::{Fixture, get};
use common::stand_in::{SOON, eventually, finish};
use ya_line::records::Record;

/// The call program's image name.
const CALL: &str = "stand-in-call.exe";
/// How long the close level may take in all (`session.rs`).
const CLOSE_TIME: Duration = Duration::from_secs(5);
/// How long the close level waits once the windows it asked have gone (`session.rs`).
const GRACE: Duration = Duration::from_secs(2);
/// How much later than the other a record of the stop may come: the Supervisor passes each on at
/// its next look, four times a second, and later on a busy machine.
const RELAY: Duration = Duration::from_secs(1);

/// Milliseconds since 1970, as the call program writes its times.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The call file, where the call program writes what becomes of its call, as the Host sees it.
fn call_file(f: &Fixture) -> PathBuf {
    f.prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
        .join("AppData/Local/YaLineStandIn/call")
}

/// What the call program wrote, a word a line, each with when it happened, in milliseconds.
fn written(f: &Fixture) -> Vec<(String, u64)> {
    std::fs::read_to_string(call_file(f))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (word, at) = line.split_once(' ')?;
            Some((word.to_owned(), at.trim().parse().ok()?))
        })
        .collect()
}

/// The words alone.
fn words(f: &Fixture) -> Vec<String> {
    written(f).into_iter().map(|(word, _)| word).collect()
}

/// When the call program wrote `word`, in milliseconds since 1970.
fn at(f: &Fixture, word: &str) -> u64 {
    let written = written(f);
    written
        .iter()
        .find(|(w, _)| w == word)
        .map(|(_, at)| *at)
        .unwrap_or_else(|| panic!("no {word} in {written:?}"))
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

/// Has the Stand-in start with Windows, by a value of the user's `Run` key, as an application's own
/// setting does. ya-line starts the application itself, so only `wineboot` reads the key.
fn start_with_windows(f: &Fixture) {
    let list = f.succeed(&["runtime", "list"]);
    let runtimes = list.of_kind("runtime");
    let selected = runtimes.iter().find(|r| get(r, "selected") == "yes");
    let mut command = f
        .bench
        .command(get(selected.expect("a selected Runtime"), "path"));
    command
        .args(["reg", "add"])
        .arg(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run")
        .args(["/v", "Stand-in", "/d"])
        .arg(r"C:\users\user\AppData\Local\YaLineStandIn\bin\stand-in-launcher.exe")
        .arg("/f")
        .env("WINEPREFIX", f.prefix())
        .env("WINEDEBUG", "-all");
    let finished = finish(command, SOON);
    assert!(finished.status.success(), "reg add: {}", finished.stdout);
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
        (call_window_shown(f) && words(f) == ["open"]).then_some(())
    });
}

/// The `stop` records of one `ya-line stop`, each with when it came, in milliseconds since 1970;
/// the stop succeeds, and leaves nothing of the Session. With them, for a test that fails, what
/// showed while the stop was slow: windows by their programs' names (`WM_CLASS`), never their
/// titles, and the Session's programs.
struct Stopped {
    records: Vec<(Record, u64)>,
    slow: Vec<String>,
}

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
                if lines.send((line, now_ms())).is_err() {
                    return;
                }
            }
        });
        let started = Instant::now();
        let deadline = started + Duration::from_secs(120);
        let mut printed = String::new();
        let mut records = Vec::new();
        let mut slow = Vec::new();
        loop {
            // Longer than the close level and an end of session that goes well.
            if slow.is_empty() && started.elapsed() > Duration::from_secs(15) {
                slow = f
                    .bench
                    .x11_windows()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|w| w.viewable)
                    .map(|w| format!("{} {}x{}", w.class.unwrap_or_default(), w.width, w.height))
                    .chain(f.members().into_iter().map(|pid| {
                        format!("process {}", ya_line::procs::image(pid).unwrap_or_default())
                    }))
                    .collect();
            }
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(1));
            match received.recv_timeout(wait) {
                Ok((line, at)) => {
                    if let Some(record) = Record::parse(&line).filter(|r| r.is("stop")) {
                        records.push((record, at));
                    }
                    printed.push_str(&line);
                    printed.push('\n');
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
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
        Self { records, slow }
    }

    /// The records, each with when it came after the first, and what showed while it was slow.
    fn describe(&self) -> String {
        let first = self.records.first().map_or(0, |(_, at)| *at);
        let mut text = String::new();
        for (record, at) in &self.records {
            text.push_str(&format!("{:>6} ms  {}\n", at - first, record.to_line()));
        }
        if !self.slow.is_empty() {
            text.push_str(&format!("while it was slow: {:?}\n", self.slow));
        }
        text
    }

    /// The levels of the records in `state`, in order.
    fn levels(&self, state: &str) -> Vec<&str> {
        self.records
            .iter()
            .filter(|(r, _)| get(r, "state") == state)
            .map(|(r, _)| get(r, "level"))
            .collect()
    }

    /// What came of the close level's requests: the windows it asked, the confirmations it
    /// pressed Return in, and the windows asked left showing.
    fn asked(&self) -> (&str, &str, &str) {
        let (record, _) = self
            .records
            .iter()
            .find(|(r, _)| get(r, "state") == "asked")
            .unwrap_or_else(|| panic!("no close level's result in {:?}", self.levels("trying")));
        (
            get(record, "windows"),
            get(record, "confirmed"),
            get(record, "left"),
        )
    }

    /// When `level` began, in milliseconds since 1970: when its record came.
    fn began(&self, level: &str) -> u64 {
        self.records
            .iter()
            .find(|(r, _)| get(r, "state") == "trying" && get(r, "level") == level)
            .map(|(_, at)| *at)
            .unwrap_or_else(|| panic!("no {level} in {:?}", self.levels("trying")))
    }

    /// How long after the close began the end of the session began.
    fn closing(&self) -> Duration {
        Duration::from_millis(self.began("end-session") - self.began("close"))
    }
}

/// What a test that fails shows of a stop: its records, what the call program wrote, and the end of
/// the session log.
fn seen(f: &Fixture, stopped: &Stopped) -> String {
    let log = f.log();
    let lines: Vec<&str> = log.lines().collect();
    format!(
        "\nthe stop:\n{}the call program: {:?}\nthe session log's end:\n{}",
        stopped.describe(),
        written(f),
        lines[lines.len().saturating_sub(30)..].join("\n")
    )
}

/// Whether a stop that began with the close level went on to the end of the session, which ended
/// the Session, or, when that stalled on the call program, to the wine server.
fn closed_then_ended(stopped: &Stopped) -> bool {
    let trying = stopped.levels("trying");
    let done = stopped.levels("done");
    trying.starts_with(&["close", "end-session"])
        && matches!(
            (&trying[2..], &done[..]),
            ([], ["end-session"]) | (["wineserver"], ["wineserver"])
        )
}

/// Whether the words the call program wrote are `first`, and then at most that the end of the
/// session reached it.
fn wrote(f: &Fixture, first: &[&str]) -> bool {
    let words = words(f);
    words.len() >= first.len()
        && words.len() <= first.len() + 1
        && words.iter().zip(first).all(|(word, want)| word == want)
        && words[first.len()..].iter().all(|w| w == "end-session")
}

fn exercise(kind: Kind) {
    let f = Fixture::prepared(kind);

    // Not in a call: nothing is asked to close, and nothing waited for. The end of the session does
    // not start the programs that start with Windows.
    f.succeed(&["start"]);
    f.main_until("shown");
    start_with_windows(&f);
    let stopped = Stopped::run(&f);
    let what = seen(&f, &stopped);
    assert_eq!(stopped.levels("trying"), ["end-session"], "{what}");
    assert_eq!(stopped.levels("done"), ["end-session"], "{what}");
    assert!(stopped.levels("asked").is_empty(), "{what}");

    // In a call: the call program's window is asked to close, its confirmation confirmed with
    // Return, and the call ends before the end of the session, which begins the grace after the
    // call window went: not when the call program ends, as it runs on.
    start_a_call(&f, false);
    let stopped = Stopped::run(&f);
    let what = seen(&f, &stopped);
    assert!(closed_then_ended(&stopped), "{what}");
    assert_eq!(stopped.asked(), ("1", "1", "0"), "{what}");
    assert!(
        wrote(&f, &["open", "close", "confirmed", "ended"]),
        "{what}"
    );
    let began = stopped.began("end-session");
    assert!(
        began >= at(&f, "confirmed") + GRACE.as_millis() as u64 && began > at(&f, "ended"),
        "the end of the session began before the grace after the confirmation{what}"
    );
    let closing = stopped.closing();
    assert!(
        closing < CLOSE_TIME,
        "the end of the session began {closing:?} after the close{what}"
    );
    let log = f.log();
    assert!(log.contains("level=close state=trying"), "{log}");
    assert!(log.contains("level=close state=asked"), "{log}");

    // A call program that asks nothing and goes on with the call: waited for until the level's time
    // is up, and then ended with the rest.
    start_a_call(&f, true);
    let stopped = Stopped::run(&f);
    let what = seen(&f, &stopped);
    assert!(closed_then_ended(&stopped), "{what}");
    assert_eq!(stopped.asked(), ("1", "0", "1"), "{what}");
    assert!(wrote(&f, &["open", "close"]), "{what}");
    let closing = stopped.closing();
    assert!(
        closing >= CLOSE_TIME - RELAY && closing < CLOSE_TIME * 2,
        "the end of the session began {closing:?} after the close{what}"
    );

    f.bench.stop().expect("the Bench stops");
}

#[test]
fn a_stop_confirms_the_end_of_a_call_before_it_ends_anything_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn a_stop_confirms_the_end_of_a_call_before_it_ends_anything_in_a_sway_bench() {
    exercise(Kind::Sway);
}
