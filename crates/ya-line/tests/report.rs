//! The Diagnostic report with the Stand-in in an X11 Bench, on the pinned Runtime but for the logs'
//! folder, whose test runs on ya-line's double of Wine:
//!
//! - Built where the host's name, the user's name, as `USER`, `LOGNAME` and the user database give
//!   it, and the home path are recognisable strings, in namespaces of its own (`unshare`) that keep
//!   the user's ID, with the Stand-in's window titled with a recognisable string, a setting holding
//!   the home path and a log line holding all three, the report holds none of the four, and holds
//!   the placeholders where the three stood.
//! - It has its sections, in order, starts with the line that says what it holds and leaves out,
//!   and makes no request of the Bench's server.
//! - `ya-line logs` names the folder of the logs without making it; `ya-line logs --open` refuses
//!   while there are none, hands the folder to the Host's opener in the environment ya-line was
//!   launched with, and says when no opener starts.
//!
//! Needs the built Stand-in and the pinned Runtime's archive.

use crate::common;

use std::fs;

use bench::{Fake, Kind};
use common::fixture::{Fixture, get};

/// What the user and the machine are called here: strings ya-line's own text never holds.
const HOST: &str = "qzhostq";
const USER: &str = "qzuserq";
const HOME: &str = "home-qzhomeq";
const TITLE: &str = "qztitleq";

/// How many requests the Bench's server has had.
fn requests(f: &Fixture) -> usize {
    f.bench.recorded(Fake::Http).len()
}

/// `ya-line report`, run as a user whose host, name and home are the recognisable ones: in a user,
/// UTS and mount namespace of its own, which keeps the user's own ID, so that the session bus takes
/// it as the user it is, with the host's name set, a user database bound over `/etc/passwd` that
/// names the user and the home for that ID, and `USER`, `LOGNAME` and `HOME` set to them.
fn report_as_someone(f: &Fixture, home: &std::path::Path) -> String {
    let passwd = f.bench.dir().join("passwd");
    let script = r#"hostname "$1" &&
printf '%s:x:%s:%s::%s:/bin/sh\n' "$2" "$(id -u)" "$(id -g)" "$3" > "$4" &&
mount --bind "$4" /etc/passwd &&
exec env USER="$2" LOGNAME="$2" HOME="$3" "$5" report"#;
    let mut command = f.bench.command("unshare");
    command
        .args([
            "--user",
            "--map-current-user",
            "--keep-caps",
            "--uts",
            "--mount",
        ])
        .args(["sh", "-c", script, "sh"])
        .arg(HOST)
        .arg(USER)
        .arg(home)
        .arg(&passwd)
        .arg(common::ya_line_binary())
        .env("YA_LINE_ROOT", &f.root);
    let output = command.output().expect("unshare runs");
    assert!(
        output.status.success(),
        "ya-line report: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("the report is text")
}

#[test]
fn a_report_holds_no_name_of_the_user_or_the_machine_nor_a_window_title_and_asks_no_server() {
    let f = Fixture::prepared(Kind::X11);
    let home = f.bench.dir().join(HOME);
    fs::create_dir_all(home.join("projects")).expect("a home");
    f.succeed(&["start"]);
    f.main_until("shown");
    f.ask(&format!("title {TITLE}"));
    // The Stand-in, which is the project's own, says the title is on its window.
    assert_eq!(f.ask("state")["title"], TITLE);
    // The home path in a setting's value, and all three in a line of the session log, as a reason
    // could hold them.
    f.succeed(&["folders", "share", &home.join("projects").to_string_lossy()]);
    let log = f.root.join("state/logs/default/session.log");
    let mut text = fs::read_to_string(&log).expect("the session log");
    text.push_str(&format!(
        "@@session event=test reason=\"{}/projects on {HOST} for {USER}\"\n",
        home.display()
    ));
    fs::write(&log, text).expect("the session log written");

    let asked = requests(&f);
    let report = report_as_someone(&f, &home);
    assert_eq!(requests(&f), asked, "the report asked the server");

    for name in [HOST, USER, HOME, TITLE] {
        assert!(!report.contains(name), "{name} is in the report:\n{report}");
    }
    // Where each stood: the setting's value, and the log line's.
    for placed in [
        "folders.drive.d = <home>/projects (set)",
        "<home>/projects on <host> for <user>",
    ] {
        assert!(
            report.contains(placed),
            "{placed} is not in the report:\n{report}"
        );
    }
    assert!(report.starts_with(ya_line::report::FIRST_LINE), "{report}");
    let mut at = 0;
    for heading in ya_line::report::SECTIONS {
        let found = report[at..]
            .find(&format!("\n## {heading}\n"))
            .unwrap_or_else(|| panic!("{heading} is missing or out of order:\n{report}"));
        at += found + 1;
    }
    assert!(
        report.lines().all(|line| !line.starts_with("@@")),
        "a line reads as a record:\n{report}"
    );
    // The Session's Supervisor as the report finds it, and the bus taking the user as who they are.
    assert!(report.contains("Supervisor: running"), "{report}");
    assert!(report.contains("passed host/session-bus"), "{report}");
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// The environment `entries` as `YA_LINE_LAUNCH_ENVIRONMENT` carries it (`docs/session.md`).
fn launch_environment(entries: &[(String, String)]) -> String {
    entries
        .iter()
        .flat_map(|(name, value)| format!("{name}={value}\0").into_bytes())
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn the_logs_folder_is_named_and_opened_with_the_hosts_opener() {
    let f = Fixture::on_double(Kind::X11);
    let folder = f.root.join("state/logs/default");
    // No logs yet: the folder is named, not made, and nothing is opened.
    let run = f.succeed(&["logs"]);
    assert_eq!(get(run.first("logs"), "path"), folder.to_string_lossy());
    assert_eq!(get(run.first("logs"), "exists"), "no");
    assert!(!folder.exists(), "the folder was made");
    let refused = f.ya_line(&["logs", "--open"]);
    assert_eq!(refused.error_codes(), ["logs/none"], "{}", refused.stdout);
    assert!(f.bench.opened().is_empty());

    f.succeed(&["provision"]);
    assert!(folder.is_dir(), "a Provisioning left no logs");
    // Launched as an AppImage launches it: the opener gets the environment ya-line was launched
    // with, the Bench's own with one more, not the one this ya-line runs in.
    let mut launch: Vec<(String, String)> = f
        .bench
        .env()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect();
    launch.push(("QZ_LAUNCHED_WITH".into(), "yes".into()));
    let mut command = f.bench.command(common::ya_line_binary());
    command
        .args(["logs", "--open"])
        .env("YA_LINE_ROOT", &f.root)
        .env("YA_LINE_LAUNCH_ENVIRONMENT", launch_environment(&launch))
        .env("QZ_ONLY_HERE", "yes");
    let output = command.output().expect("ya-line runs");
    let open = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{open}");
    assert!(open.contains("opened=yes"), "{open}");
    // The opener runs on after ya-line has handed it the folder: it is waited for.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let opened = loop {
        let opened = f.bench.opened();
        if !opened.is_empty() || std::time::Instant::now() > deadline {
            break opened;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!(opened[0].args, [folder.to_string_lossy().into_owned()]);
    assert_eq!(opened[0].var("QZ_LAUNCHED_WITH"), Some("yes"));
    assert!(
        opened[0].var("QZ_ONLY_HERE").is_none(),
        "ya-line's own environment reached the opener"
    );

    // No opener on the path: said, with its code.
    let mut command = f.bench.command(common::ya_line_binary());
    command
        .args(["logs", "--open"])
        .env("YA_LINE_ROOT", &f.root)
        .env("PATH", "/nonexistent");
    let output = command.output().expect("ya-line runs");
    let failed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(!output.status.success(), "{failed}");
    assert!(failed.contains("code=logs/open-failed"), "{failed}");
    f.bench.stop().expect("the Bench stops");
}
