//! Host handoff (ticket 26), with the Stand-in on the Managed runtime in an X11 Bench whose Host
//! opener is the Bench's fake `xdg-open`, which records its arguments and environment:
//!
//! - A web link the Stand-in opens reaches the opener exactly once and unchanged, in the
//!   environment ya-line was launched with: none of the variables ya-line, Wine or an AppImage set
//!   for themselves, and the desktop's own `XMODIFIERS` where ya-line gave Wine another. Wine hands
//!   its browser list a link in its canonical form, so the link is one: escaped spaces and quotes,
//!   an ampersand, and non-ASCII text in its query and fragment.
//! - ya-line's own leg, its handler of links as Wine's list runs it, passes on a link byte for
//!   byte, with raw spaces, quotes, `@@`, non-ASCII text and 32 KiB of it; one with a line break is
//!   refused.
//! - Mail and ftp links, which Wine hands its browser list too, are refused: the opener gets
//!   nothing, and the session log names their kind and holds nothing of them. Links Wine does not
//!   hand on (a file, a script, an application's own scheme) never reach the opener either.
//! - Doctor's opener check passes with the opener on `PATH`, and warns, with its remedy, without.
//!
//! The same from the built AppImage is in `launcher/src-tauri/tests/appimage.rs`.
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive.

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use bench::Kind;
use common::fixture::{Fixture, get};
use common::stand_in::{eventually, finish};

/// A web link with what needs care, as Wine hands it on.
const LINK: &str = "https://example.org/a%20b?q=%22quoted%22&s='single'&t=日本語#ไทย";

/// The variables ya-line, Wine and an AppImage set for themselves, none of which the opener may
/// get.
const OWN: &[&str] = &[
    "WINEPREFIX",
    "WINEDEBUG",
    "WINEDLLOVERRIDES",
    "WINELOADERNOEXEC",
    "WINESERVERSOCKET",
    "FONTCONFIG_FILE",
    "YA_LINE_LAUNCH_ENVIRONMENT",
    "YA_LINE_PROVISIONING",
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
];

/// The variables a shell sets for itself as it runs the fake opener's script.
const SHELL_OWN: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

/// The desktop's own `XMODIFIERS`, which ya-line replaces for Wine but which the opener must get
/// back.
const DESKTOP_XMODIFIERS: &str = "@im=desktop";

/// Starts a Session as a desktop with its own `XMODIFIERS` would, with the input method named as
/// none, so that Wine's processes get `@im=none` in place of the desktop's own, and gives the
/// environment that ya-line was launched with, as `NAME=value` entries.
fn start(f: &Fixture) -> BTreeSet<String> {
    f.succeed(&["config", "set", "input.method", "none"]);
    let mut command = f.bench.command(common::ya_line_binary());
    command
        .arg("start")
        .env("YA_LINE_ROOT", &f.root)
        .env("XMODIFIERS", DESKTOP_XMODIFIERS);
    // The Bench's command starts from an empty environment and sets every variable: these are
    // all of ya-line's launch environment.
    let launch: BTreeSet<String> = command
        .get_envs()
        .filter_map(|(name, value)| Some(format!("{}={}", name.to_str()?, value?.to_str()?)))
        .collect();
    let run = finish(command, Duration::from_secs(300));
    assert!(run.status.success(), "{}", run.stdout);
    f.main_until("shown");
    launch
}

/// The handoff events in the session log.
fn handoffs(f: &Fixture) -> Vec<String> {
    f.log()
        .lines()
        .filter(|line| line.contains("event=handoff"))
        .map(str::to_owned)
        .collect()
}

/// The Doctor finding of `code`, as `result`.
fn doctor_result(f: &Fixture, code: &str) -> String {
    let doctor = f.ya_line(&["doctor"]);
    doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == code)
        .map(|r| get(r, "result").to_owned())
        .unwrap_or_default()
}

/// Runs ya-line's handler of links as Wine's list would, in a Wine process's environment.
fn run_handler(f: &Fixture, link: &str) -> std::process::ExitStatus {
    let mut command = f.bench.command(f.root.join("data/bin/ya-line-open-url"));
    command
        .arg(link)
        .env("YA_LINE_ROOT", &f.root)
        .env("WINEPREFIX", f.prefix())
        .env("XMODIFIERS", "@im=none");
    finish(command, Duration::from_secs(30)).status
}

#[test]
fn links_reach_the_hosts_opener_in_the_launch_environment_and_only_web_links() {
    let f = Fixture::prepared(Kind::X11);
    assert_eq!(doctor_result(&f, "host/opener"), "passed");
    let launch = start(&f);

    // Wine's processes have the input method ya-line named, not the desktop's own.
    let wine_has_none = f.members().into_iter().any(|pid| {
        std::fs::read(format!("/proc/{pid}/environ"))
            .unwrap_or_default()
            .split(|b| *b == 0)
            .any(|e| e == b"XMODIFIERS=@im=none")
    });
    assert!(wine_has_none, "Wine's processes lack XMODIFIERS=@im=none");

    // A web link: once, unchanged, in the launch environment.
    f.ask(&format!("link {LINK}"));
    let opened = eventually("the link to reach the opener", || {
        let opened = f.bench.opened();
        (!opened.is_empty()).then_some(opened)
    });
    std::thread::sleep(Duration::from_secs(3));
    let count = f.bench.opened().len();
    assert_eq!(count, 1, "the opener was called {count} times");
    assert_eq!(opened[0].args, [LINK], "the link as the opener got it");
    for name in OWN {
        assert!(
            opened[0].var(name).is_none(),
            "the opener got {name}, which is not the launch environment's"
        );
    }
    assert_eq!(
        opened[0].var("XMODIFIERS"),
        Some(DESKTOP_XMODIFIERS),
        "the opener did not get the desktop's own XMODIFIERS back"
    );
    let got: BTreeSet<String> = opened[0]
        .env
        .iter()
        .filter(|entry| {
            let name = entry.split_once('=').map_or(entry.as_str(), |(n, _)| n);
            !SHELL_OWN.contains(&name)
        })
        .cloned()
        .collect();
    let missing: Vec<&String> = launch.difference(&got).collect();
    let added: Vec<&String> = got.difference(&launch).collect();
    assert!(
        missing.is_empty() && added.is_empty(),
        "the opener's environment is not the launch environment: missing {missing:?}, added \
         {added:?}"
    );
    let opened_events = handoffs(&f)
        .iter()
        .filter(|l| l.contains("scheme=https") && l.contains("result=opened"))
        .count();
    assert_eq!(opened_events, 1, "{}", f.log());

    // ya-line's own leg, byte for byte: what a shell would take apart, text that is not ASCII, and
    // a long link.
    let tricky = format!(
        "https://example.org/a%20b?q=\"quoted\"&s='single';t=$(id)`id`|\\*@@request#日本語-{}",
        "x".repeat(32 * 1024)
    );
    assert!(run_handler(&f, &tricky).success());
    let passed_on = eventually("the handler's link to reach the opener", || {
        let opened = f.bench.opened();
        (opened.len() == 2).then(|| opened[1].clone())
    });
    assert!(
        passed_on.args == [tricky.clone()],
        "the link changed on ya-line's leg"
    );
    assert!(
        passed_on.var("WINEPREFIX").is_none(),
        "the opener got Wine's environment"
    );
    // A space or a line break is in no link Wine hands on.
    assert!(!run_handler(&f, "https://example.org/one two").success());
    assert!(!run_handler(&f, "https://example.org/one\ntwo").success());

    // Mail and ftp links: refused, logged by their kind only. The others never reach ya-line.
    for (link, kind) in [
        ("mailto:someone@example.org?subject=secret", Some("mailto")),
        ("ftp://example.org/secret", Some("ftp")),
        ("file:///etc/hostname", None),
        ("javascript:alert('secret')", None),
        ("line://msg/text/secret", None),
    ] {
        let answer = f.try_ask(&format!("link {link}"));
        let Some(kind) = kind else {
            continue;
        };
        assert_eq!(answer["ok"], true, "{link}: {answer}");
        eventually("the refusal to be logged", || {
            handoffs(&f)
                .iter()
                .any(|l| l.contains(&format!("scheme={kind}")) && l.contains("result=refused"))
                .then_some(())
        });
    }
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        f.bench.opened().len(),
        2,
        "a link that is not a web link reached the opener"
    );
    let log = f.log();
    for secret in ["example.org", "secret", "hostname", "alert", "msg/text"] {
        assert!(
            !log.contains(secret),
            "the session log holds part of a link: {secret}"
        );
    }
    f.succeed(&["stop"]);

    // Without an opener on PATH, Doctor warns, with its remedy.
    let empty = f.bench.home().join("no-opener");
    std::fs::create_dir_all(&empty).expect("a directory");
    let mut command = f.bench.command(common::ya_line_binary());
    command
        .arg("doctor")
        .env("YA_LINE_ROOT", &f.root)
        .env("PATH", &empty);
    let finished = finish(command, Duration::from_secs(120));
    let run = common::Run::from(std::process::Output {
        status: finished.status,
        stdout: finished.stdout.into_bytes(),
        stderr: Vec::new(),
    });
    let finding = run
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "host/opener")
        .cloned()
        .expect("a host/opener finding");
    assert_eq!(get(&finding, "result"), "failed", "{}", run.stdout);
    assert_eq!(get(&finding, "severity"), "warning", "{}", run.stdout);
    assert!(!get(&finding, "remedy").is_empty(), "{}", run.stdout);
    f.bench.stop().expect("the Bench stops");
}

/// The session log's notes of files the application opened.
fn file_notes(f: &Fixture) -> Vec<String> {
    f.log()
        .lines()
        .filter(|l| l.contains("event=open-file"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn files_the_application_opens_reach_the_hosts_opener_and_never_a_program() {
    use std::os::unix::fs::PermissionsExt as _;
    let f = Fixture::prepared(Kind::X11);
    start(&f);
    // Files of the Prefix's own, as LINE keeps a received file it opens.
    let temp = f.prefix().join("drive_c/users/user/AppData/Local/Temp");
    std::fs::create_dir_all(&temp).expect("the Prefix's temporary folder");
    let document = temp.join("note 1.docx");
    std::fs::write(&document, b"a document").expect("a document");
    let runnable = temp.join("tool.pdf");
    std::fs::write(&runnable, b"#!/bin/sh\n").expect("a program");
    std::fs::set_permissions(&runnable, std::fs::Permissions::from_mode(0o755)).expect("runnable");

    // A type Wine registers no program for opens on the Host, by its path there, every link
    // followed, in the launch environment.
    f.ask(r"link C:\users\user\AppData\Local\Temp\note 1.docx");
    let opened = eventually("the file to reach the opener", || {
        let opened = f.bench.opened();
        (!opened.is_empty()).then_some(opened)
    });
    let host_path = std::fs::canonicalize(&document).expect("the document");
    assert_eq!(opened[0].args, [host_path.display().to_string()]);
    assert!(
        opened[0].var("WINEPREFIX").is_none(),
        "the opener got Wine's environment"
    );
    eventually("the file to be noted", || {
        file_notes(&f)
            .iter()
            .any(|l| l.contains("mode=native") && l.contains("result=opened"))
            .then_some(())
    });

    // A program is never handed on, whatever its name.
    f.ask(r"link C:\users\user\AppData\Local\Temp\tool.pdf");
    eventually("the program to be refused", || {
        file_notes(&f)
            .iter()
            .any(|l| l.contains("result=refused") && l.contains("reason=program"))
            .then_some(())
    });
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(f.bench.opened().len(), 1, "a program reached the opener");
    let log = f.log();
    for secret in ["note 1", "tool", "docx", "Temp"] {
        assert!(
            !log.contains(secret),
            "the session log names the file: {secret}"
        );
    }
    f.succeed(&["stop"]);

    // As Wine opens them: ya-line's types are taken away again, and the document has no program.
    f.succeed(&["config", "set", "files.open_with", "wine"]);
    f.succeed(&["provision"]);
    start(&f);
    let answer = f.try_ask(r"link C:\users\user\AppData\Local\Temp\note 1.docx");
    assert_eq!(answer["ok"], false, "{answer}");
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        f.bench.opened().len(),
        1,
        "a file reached the opener with files opened by Wine"
    );
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}
