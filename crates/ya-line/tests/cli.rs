//! The command seam for the core: version, status, configuration and the exit-status rule, and what
//! the commands do with a Session, of Host programs in the place of Wine's ([`Program`]).

use crate::common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use common::stand_in::eventually;
use common::{Run, Silent, TestDirs, listing};
use ya_line::codes;
use ya_line::environment::{Environment, Outcome, Stamp};
use ya_line::paths::Paths;

#[test]
fn version_prints_the_version() {
    let run = TestDirs::new().run(&["--version"]);
    assert_eq!(run.status, 0);
    let expected = format!("ya-line {}+", env!("CARGO_PKG_VERSION"));
    assert!(run.stdout.starts_with(&expected), "{}", run.stdout);
}

#[test]
fn status_reports_not_installed_on_an_empty_machine() {
    let dirs = TestDirs::new();
    let run = dirs.run(&["status"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let status = run.first("status");
    assert_eq!(status.get("state"), Some("not-installed"));
    assert_eq!(status.get("installed"), Some("no"));
    assert_eq!(status.get("session"), Some("stopped"));
    assert_eq!(status.get("environment"), Some("default"));
    assert!(run.error_codes().is_empty());
}

#[test]
fn config_set_then_get_uses_one_file_with_a_schema_version() {
    let dirs = TestDirs::new();
    let set = dirs.run(&["config", "set", "general.language", "ja"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    assert_eq!(set.first("config").get("value"), Some("ja"));
    let get = dirs.run(&["config", "get", "general.language"]);
    assert_eq!(get.first("config").get("value"), Some("ja"));
    assert_eq!(get.first("config").get("set"), Some("yes"));
    let file = std::fs::read_to_string(dirs.root().join("config/config.toml")).unwrap();
    assert!(file.contains("schema = 1"), "{file}");
    assert!(file.contains("language = \"ja\""), "{file}");
    let all = dirs.run(&["config", "get"]);
    assert!(
        all.of_kind("config")
            .iter()
            .any(|r| r.get("key") == Some("general.language"))
    );
}

#[test]
fn an_unknown_key_is_rejected_with_an_error_code() {
    let dirs = TestDirs::new();
    for args in [
        &["config", "set", "no.such.key", "1"][..],
        &["config", "get", "no.such.key"],
    ] {
        let run = dirs.run(args);
        assert_ne!(run.status, 0);
        assert_eq!(run.error_codes(), ["config/unknown-key"]);
    }
    assert!(!dirs.root().join("config/config.toml").exists());
}

#[test]
fn a_value_outside_the_setting_is_rejected() {
    let run = TestDirs::new().run(&["config", "set", "general.language", "klingon"]);
    assert_eq!(run.error_codes(), ["config/invalid-value"]);
    assert_ne!(run.status, 0);
}

/// The Environment's locale takes `system` or a UTF-8 locale, stored as the C library
/// names it, reaches the application at its next start, and refuses a name that is no locale with
/// an error code: one of no locale's form, one of another codeset, and, on a Host with locale
/// sources, which can tell, one it has no source of.
#[test]
fn the_environments_locale_is_a_utf_8_locale_and_a_name_that_is_none_is_refused() {
    let dirs = TestDirs::new();
    let key = "environment.default.locale";
    let set = dirs.run(&["config", "set", key, "ja_jp.utf8"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    let record = set.first("config");
    assert_eq!(record.get("value"), Some("ja_JP.UTF-8"));
    assert_eq!(record.get("restart"), Some("yes"));
    let mut refused = vec!["klingon", "de_DE.ISO-8859-1", "C.UTF-8"];
    if std::path::Path::new("/usr/share/i18n/locales/ja_JP").is_file() {
        refused.push("xx_YY.UTF-8");
    }
    for bad in refused {
        let run = dirs.run(&["config", "set", key, bad]);
        assert_eq!(
            run.error_codes(),
            ["config/invalid-value"],
            "{bad}: {}",
            run.stdout
        );
        assert_ne!(run.status, 0, "{bad}");
    }
    let get = dirs.run(&["config", "get", key]);
    assert_eq!(get.first("config").get("value"), Some("ja_JP.UTF-8"));
    let back = dirs.run(&["config", "set", key, "system"]);
    assert_eq!(back.first("config").get("value"), Some("system"));
}

#[test]
fn a_usage_error_has_an_error_code() {
    let run = TestDirs::new().run(&["frobnicate"]);
    assert_eq!(run.error_codes(), ["cli/usage"]);
    assert_ne!(run.status, 0);
}

#[test]
fn every_command_exits_non_zero_exactly_when_it_emitted_an_error_code() {
    let dirs = TestDirs::new();
    let cases: &[&[&str]] = &[
        &["status"],
        &["--version"],
        &["--help"],
        &["codes"],
        &["config", "get"],
        &["config", "get", "general.language"],
        &["config", "get", "nope"],
        &["config", "set", "general.language", "en"],
        &["config", "set", "general.language", "nope"],
        &["config"],
        &[],
        &["status", "--bogus"],
        &["report"],
        &["logs"],
        &["logs", "--open"],
    ];
    for args in cases {
        dirs.run(args).assert_exit_matches_errors();
    }
}

#[test]
fn the_root_variable_keeps_every_write_under_it() {
    let dirs = TestDirs::new();
    for args in [
        &["config", "set", "general.language", "zh-TW"][..],
        &["config", "set", "general.start_on_login", "true"],
        &["config", "get"],
        &["status"],
        &["codes"],
        &["report"],
        &["logs"],
    ] {
        assert_eq!(dirs.run(args).status, 0);
    }
    for outside in [
        "home",
        "xdg-config",
        "xdg-data",
        "xdg-cache",
        "xdg-state",
        "xdg-run",
        "tmp",
    ] {
        assert_eq!(
            listing(&dirs.path(outside)),
            Vec::<String>::new(),
            "{outside} was written"
        );
    }
    assert!(listing(&dirs.root()).contains(&"config/config.toml".to_owned()));
}

#[test]
fn without_the_root_variable_xdg_locations_are_used() {
    let dirs = TestDirs::new();
    let run = Run::from(
        dirs.ya_line()
            .env_remove("YA_LINE_ROOT")
            .args(["config", "set", "general.language", "en"])
            .output()
            .unwrap(),
    );
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(dirs.path("xdg-config/ya-line/config.toml").is_file());
    assert_eq!(listing(&dirs.root()), Vec::<String>::new());
}

#[test]
fn a_relative_root_is_refused_rather_than_ignored() {
    let dirs = TestDirs::new();
    let run = Run::from(
        dirs.ya_line()
            .env("YA_LINE_ROOT", "relative/root")
            .args(["config", "set", "general.language", "en"])
            .output()
            .unwrap(),
    );
    assert_eq!(run.error_codes(), ["paths/relative-root"]);
    assert_eq!(listing(&dirs.path("xdg-config")), Vec::<String>::new());
    assert_eq!(listing(&dirs.path("cwd")), Vec::<String>::new());
}

#[test]
fn status_still_reports_with_a_damaged_configuration_file() {
    let dirs = TestDirs::new();
    std::fs::create_dir_all(dirs.root().join("config")).unwrap();
    std::fs::write(dirs.root().join("config/config.toml"), "this is [not toml").unwrap();
    let run = dirs.run(&["status"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let status = run.first("status");
    assert_eq!(status.get("state"), Some("not-installed"));
    assert_eq!(status.get("installed"), Some("no"));
    assert_eq!(status.get("stamp"), Some("unknown"));
    assert_eq!(status.get("application.profile"), Some(""));
    // With a Prefix, whether the application is installed depends on the unreadable profile.
    std::fs::create_dir_all(dirs.root().join("data/environments/default/prefix")).unwrap();
    let status = dirs.run(&["status"]);
    assert_eq!(status.first("status").get("state"), Some("unknown"));
    assert_eq!(status.first("status").get("installed"), Some("unknown"));
    let get = dirs.run(&["config", "get"]);
    assert_eq!(get.error_codes(), ["config/unreadable"]);
}

#[test]
fn an_internal_failure_still_reports_an_error_code() {
    let run = TestDirs::new().run(&["debug-panic"]);
    assert_eq!(run.error_codes(), ["internal/unexpected"]);
    assert_ne!(run.status, 0);
}

#[test]
fn a_reader_that_goes_away_is_not_a_failure() {
    use std::process::Stdio;
    let dirs = TestDirs::new();
    for args in [&["codes", "--markdown"][..], &["codes"]] {
        let mut child = dirs
            .ya_line()
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {:?} {stderr}", out.status);
        assert!(!stderr.contains("panicked"), "{stderr}");
    }
}

#[test]
fn an_echoed_command_line_cannot_forge_a_record() {
    let run = TestDirs::new().run(&["x\n@@status state=running reason=forged"]);
    assert!(run.of_kind("status").is_empty(), "{}", run.stdout);
    assert_eq!(run.error_codes(), ["cli/usage"]);
}

#[test]
fn a_missing_command_says_so() {
    let dirs = TestDirs::new();
    for args in [&[][..], &["config"]] {
        let run = dirs.run(args);
        assert_eq!(run.error_codes(), ["cli/usage"]);
        assert_eq!(
            run.first("error").get("reason"),
            Some("a command is missing")
        );
    }
}

/// A `ya-line status --watch` whose lines arrive on a channel, killed when dropped.
struct Watch {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
}

impl Watch {
    fn start(dirs: &TestDirs) -> Self {
        use std::io::{BufRead, BufReader};
        let mut child = dirs
            .ya_line()
            .args(["status", "--watch"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        Self { child, lines }
    }

    fn next(&self, within: std::time::Duration) -> Option<String> {
        self.lines.recv_timeout(within).ok()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn status_watch_reports_now_and_again_only_on_a_change() {
    use std::time::Duration;
    let dirs = TestDirs::new();
    let watch = Watch::start(&dirs);
    let first = watch.next(Duration::from_secs(10)).expect("a first status");
    assert!(first.contains("state=not-installed"), "{first}");
    // Nothing changes, so nothing more is reported.
    let quiet = ya_line::status::WATCH_INTERVAL * 3;
    assert_eq!(watch.next(quiet), None, "a record without a change");
    // Something changes: the application's entry point appears in the Environment's Prefix.
    let bin = dirs
        .root()
        .join("data/environments/default/prefix/drive_c/users")
        .join(ya_line::environment::WINDOWS_USER)
        .join("AppData/Local/YaLineStandIn/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("stand-in-launcher.exe"), "MZ").unwrap();
    let second = watch
        .next(Duration::from_secs(10))
        .expect("a status after the change");
    assert!(second.contains("state=stopped"), "{second}");
    assert_eq!(watch.next(quiet), None, "a record without a change");
}

#[test]
fn status_watch_ends_when_its_reader_goes_away() {
    use std::io::{BufRead, BufReader};
    use std::time::{Duration, Instant};
    let dirs = TestDirs::new();
    let mut child = dirs
        .ya_line()
        .args(["status", "--watch"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    // The reader goes away while nothing changes, so the watch writes nothing more.
    drop(reader);
    let deadline = Instant::now() + Duration::from_secs(5);
    let ended = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() > deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        ended.is_some_and(|s| s.success()),
        "the watch did not end: {ended:?}"
    );
}

/// A program of the default Environment's Session, in the place of one of Wine's: a copy of the
/// shell under the name of Wine's `executable`, which is what the process table tells of it. It
/// runs until it is dropped, or this test's process has ended.
struct Program(Child);

impl Program {
    fn start(dirs: &TestDirs, executable: &str) -> Self {
        let program = dirs.path(executable);
        common::copy_program(Path::new("/bin/sh"), &program);
        let child = Command::new(program)
            .args(["-c", "read line"])
            .env(
                "WINEPREFIX",
                dirs.root().join("data/environments/default/prefix"),
            )
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        Self(child)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The default Environment's Session as its Supervisor finds it once the application has ended:
/// what Wine keeps of it for some seconds is left, which ends when the test drops it.
fn application_has_ended(dirs: &TestDirs) -> Program {
    let server = Program::start(dirs, "wineserver");
    let _application = Program::start(dirs, "wine-preloader");
    // A Supervisor adopts the Session, and looks after it until nothing of it is left.
    let status = dirs.run(&["status"]);
    let supervisor = status.first("status").get("supervisor");
    assert_eq!(supervisor, Some("running"), "{}", status.stdout);
    server
}

/// Sends the default Environment's Supervisor `request`, and gives its answers as they come. It
/// says that it sends nothing more, as a client may that goes on reading.
fn ask(dirs: &TestDirs, request: &str) -> impl Iterator<Item = String> + use<> {
    let mut stream = UnixStream::connect(dirs.root().join("run/default.sock")).unwrap();
    writeln!(stream, "{request}").unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    BufReader::new(stream).lines().map_while(Result::ok)
}

/// The `ya-line` of these directories, run by the program that `through` names with its arguments.
fn ya_line_through(dirs: &TestDirs, through: &[&str]) -> Command {
    let ya_line = dirs.ya_line();
    let mut command = Command::new(through[0]);
    command
        .args(&through[1..])
        .arg(ya_line.get_program())
        .env_clear()
        .envs(ya_line.get_envs().filter_map(|(k, v)| Some((k, v?))));
    command
}

/// A Supervisor of the default Environment that is this test's own process, and may open `files`
/// files, with `variables` in its environment too. It is ended when it is dropped.
struct Supervisor(Child);

impl Supervisor {
    fn start(dirs: &TestDirs, files: u32, variables: &[(&str, &str)]) -> Self {
        let limited = format!("ulimit -n {files}; exec \"$0\" \"$@\"");
        let child = ya_line_through(dirs, &["sh", "-c", &limited])
            .args(["supervise", "--environment", "default"])
            .envs(variables.iter().copied())
            .spawn()
            .unwrap();
        let supervisor = Self(child);
        eventually("the Supervisor to listen", || {
            UnixStream::connect(dirs.root().join("run/default.sock")).ok()
        });
        supervisor
    }

    /// How many threads it runs, and how many files it has open.
    fn holds(&self) -> (usize, usize) {
        let count = |what| {
            let entries = std::fs::read_dir(format!("/proc/{}/{what}", self.0.id()));
            entries.unwrap().count()
        };
        (count("task"), count("fd"))
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const SUBSCRIBE: &str = "@@request action=subscribe";

/// Every `ya-line status` subscribes, reads one status and goes. The Supervisor lets go of such a
/// client, its thread and its connection, although nothing changes that it would tell it.
#[test]
fn a_client_that_has_gone_leaves_nothing_with_the_supervisor() {
    let dirs = TestDirs::new();
    let program = Program::start(&dirs, "wineserver");
    let supervisor = Supervisor::start(&dirs, 1024, &[]);
    let mut stays = ask(&dirs, SUBSCRIBE);
    stays.next().unwrap();
    let (threads, files) = supervisor.holds();
    for _ in 0..50 {
        ask(&dirs, SUBSCRIBE).next().unwrap();
    }
    eventually("the Supervisor to let go of the clients", || {
        let now = supervisor.holds();
        (now.0 <= threads + 3 && now.1 <= files + 3).then_some(())
    });
    // The one that stayed is told still.
    drop(program);
    assert!(stays.any(|status| status.contains("session=stopped")));
}

/// A Supervisor that finds no Session and is asked for none does not stay: the command that started it
/// may have been ended before it asked.
#[test]
fn a_supervisor_without_a_session_ends_by_itself() {
    let dirs = TestDirs::new();
    let mut supervisor = Supervisor::start(&dirs, 1024, &[]);
    let ended = eventually("the Supervisor to end", || supervisor.0.try_wait().unwrap());
    assert!(ended.success(), "{ended}");
}

/// A Supervisor that can open no more files, here as too many clients stay, cannot see what runs.
/// It does not take that for the end of the Session, and serves clients again once some have gone.
#[test]
fn a_supervisor_that_can_open_no_more_files_does_not_take_that_for_the_end() {
    let dirs = TestDirs::new();
    let _program = Program::start(&dirs, "wineserver");
    let _supervisor = Supervisor::start(&dirs, 64, &[]);
    let socket = dirs.root().join("run/default.sock");
    let mut clients = Vec::new();
    // Until one is not served for as long as the Supervisor takes for four looks.
    loop {
        let mut client = UnixStream::connect(&socket).unwrap();
        writeln!(client, "{SUBSCRIBE}").unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let served = client.read_exact(&mut [0]).is_ok();
        clients.push(client);
        if !served {
            break;
        }
        assert!(clients.len() < 64, "it opens more files than it may");
    }
    assert!(socket.exists(), "the Supervisor has ended");
    drop(clients);
    let status = ask(&dirs, SUBSCRIBE).next().unwrap();
    assert!(status.contains("processes=1"), "{status}");
}

/// The name of an X display that takes connections and never answers, as one that hangs does.
fn silent_display() -> String {
    format!("127.0.0.1:{}", Silent::display().port - 6000)
}

/// A display that never answers holds no stop up: LINE's call windows cannot be asked to close
/// then, and the stop goes on to the next level.
#[test]
fn a_stop_does_not_wait_for_a_display_that_never_answers() {
    let dirs = TestDirs::new();
    let mut program = Program::start(&dirs, "wineserver");
    let stop = ya_line_through(&dirs, &["timeout", "10"])
        .arg("stop")
        .env("DISPLAY", silent_display())
        .output()
        .unwrap();
    let stop = Run::from(stop);
    assert_eq!(stop.status, 0, "{}", stop.stdout);
    let last = stop.of_kind("stop").pop().unwrap();
    assert_eq!(last.get("level"), Some("wineserver"), "{}", stop.stdout);
    assert!(program.0.try_wait().unwrap().is_some());
}

/// Such a display holds no Supervisor up either, which says of the windows and the tray that it
/// cannot tell.
#[test]
fn a_supervisor_answers_while_its_display_does_not() {
    let dirs = TestDirs::new();
    let _program = Program::start(&dirs, "wineserver");
    let _supervisor = Supervisor::start(&dirs, 1024, &[("DISPLAY", &silent_display())]);
    let status = ask(&dirs, SUBSCRIBE).next().expect("an answer in time");
    assert!(status.contains("windows.main=unknown"), "{status}");
    assert!(status.contains("tray=unknown"), "{status}");
}

/// Nor does a session bus that never answers: the Supervisor cannot tell whether a notification
/// service serves it, and ends with its Session all the same.
#[test]
fn a_supervisor_answers_and_ends_while_its_session_bus_does_not_answer() {
    let dirs = TestDirs::new();
    let _program = Program::start(&dirs, "wineserver");
    let socket = dirs.path("bus");
    Silent::bus(&socket);
    let address = format!("unix:path={}", socket.display());
    let mut supervisor = Supervisor::start(&dirs, 1024, &[("DBUS_SESSION_BUS_ADDRESS", &address)]);
    let status = ask(&dirs, SUBSCRIBE).next().expect("an answer in time");
    assert!(status.contains("notifications=unknown"), "{status}");
    let stopped = ask(&dirs, "@@request action=stop").last();
    assert!(stopped.is_some_and(|last| last.contains("state=done")));
    eventually("the Supervisor to end", || supervisor.0.try_wait().unwrap());
}

/// A stop ends the Session through the Runtime it runs on, which the Environment's stamp names, and
/// not through one selected since: another Wine cannot talk to its wine server.
#[test]
fn a_stop_goes_through_the_runtime_the_session_runs_on() {
    let dirs = TestDirs::new();
    let _program = Program::start(&dirs, "wineserver");
    let asked = dirs.path("asked");
    // In the place of a Runtime's `wine`: it notes what it is asked for.
    let runtime = |name: &str| {
        let wine = dirs.path(name);
        let script = format!("#!/bin/sh\necho {name} \"$@\" >>'{}'\n", asked.display());
        common::write_program(&wine, script.as_bytes());
        wine.display().to_string()
    };
    let paths = Paths::under(&dirs.root());
    let environment = Environment::new(&paths, "default");
    std::fs::create_dir_all(&environment.dir).unwrap();
    let stamp = Stamp {
        ya_line: "1.0.0".into(),
        runtime: runtime("stamped"),
        wine: "11.0".into(),
        profile: "line".into(),
        outcome: Outcome::Fresh,
    };
    stamp.write(&environment).unwrap();
    let config = format!(
        "schema = 1\n[runtime]\nselected = {:?}\n",
        runtime("selected")
    );
    std::fs::create_dir_all(&paths.config).unwrap();
    std::fs::write(paths.config_file(), config).unwrap();
    let stop = dirs.run(&["stop"]);
    let last = stop.of_kind("stop").pop().unwrap();
    assert_eq!(last.get("level"), Some("end-session"), "{}", stop.stdout);
    let asked = std::fs::read_to_string(&asked).unwrap();
    assert_eq!(asked, "stamped wineboot --end-session --shutdown\n");
}

/// A stop that fails ends a restart, also when it fails with the Supervisor, whose answer says so:
/// the application, which runs on, is not asked to start.
#[test]
fn a_restart_whose_stop_fails_starts_nothing() {
    let dirs = TestDirs::new();
    let _application = Program::start(&dirs, "wine-preloader");
    // In the Supervisor's place: it answers every request with the failure of a stop.
    std::fs::create_dir_all(dirs.root().join("run")).unwrap();
    let listener = UnixListener::bind(dirs.root().join("run/default.sock")).unwrap();
    let (asked, requests) = channel();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let mut request = String::new();
            BufReader::new(&stream).read_line(&mut request).unwrap();
            asked.send(request).unwrap();
            let failure = codes::SESSION_STOP_FAILED.record(None);
            writeln!(stream, "{}", failure.to_line()).unwrap();
        }
    });
    let restart = dirs.run(&["restart"]);
    assert_eq!(restart.error_codes(), ["session/stop-failed"]);
    restart.assert_exit_matches_errors();
    let requests: Vec<String> = requests.try_iter().collect();
    assert_eq!(requests, ["@@request action=stop\n"]);
}

/// What Wine keeps of a Session whose application has ended is not the application: there is none
/// to show, and a start waits until Wine and the Supervisor have ended and makes the Environment
/// ready, as any start does.
#[test]
fn a_start_right_after_the_application_ended_waits_for_wine_to_end_and_provisions() {
    let dirs = TestDirs::new();
    common::acknowledge_notice(&dirs.root());
    let server = application_has_ended(&dirs);
    let show = dirs.run(&["show"]);
    assert_eq!(show.error_codes(), ["session/not-running"]);
    let mut start = dirs
        .ya_line()
        .args(["start", "--hidden"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let printed = BufReader::new(start.stdout.take().unwrap());
    let mut lines = printed.lines().map_while(Result::ok);
    let waits = lines.any(|line| line.contains("step=wait"));
    assert!(waits, "it did not wait for Wine");
    drop(server);
    let said = lines.collect::<Vec<_>>().join("\n");
    // Provisioning looks at the Host first, and there is no display.
    assert!(said.contains("@@error code=host/display"), "{said}");
    assert!(!start.wait().unwrap().success(), "{said}");
}

/// An application that ends as a start asks it to show its window leaves the start without an
/// answer: the start begins anew, with the Provisioning every start begins with.
#[test]
fn a_start_the_ending_application_left_without_an_answer_begins_anew() {
    let dirs = TestDirs::new();
    common::acknowledge_notice(&dirs.root());
    let application = Program::start(&dirs, "wine-preloader");
    // In the place of its Supervisor, which ends with it.
    let socket = dirs.root().join("run/default.sock");
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    let supervisor = UnixListener::bind(&socket).unwrap();
    let start = dirs
        .ya_line()
        .arg("start")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (request, _) = supervisor.accept().unwrap();
    let mut asked = String::new();
    BufReader::new(&request).read_line(&mut asked).unwrap();
    assert!(asked.contains("action=start"), "{asked}");
    drop(application);
    std::fs::remove_file(&socket).unwrap();
    drop((supervisor, request));
    let start = Run::from(start.wait_with_output().unwrap());
    // Provisioning looks at the Host first, and there is no display.
    assert_eq!(start.error_codes(), ["host/display"], "{}", start.stdout);
}

/// The Supervisor tells them apart too, for a request that reaches it then: it starts the
/// application, which fails here as there is no display, in place of saying that it runs.
#[test]
fn a_supervisor_left_with_what_wine_keeps_shows_nothing_and_starts_the_application() {
    let dirs = TestDirs::new();
    let server = application_has_ended(&dirs);
    let shown = ask(&dirs, "@@request action=show").next().unwrap();
    assert!(shown.contains("code=session/not-running"), "{shown}");
    let mut start = ask(&dirs, "@@request action=start hidden=yes");
    let log = dirs.root().join("state/logs/default/session.log");
    eventually("the Supervisor to start the application", || {
        let log = std::fs::read_to_string(&log).unwrap();
        log.contains("code=session/no-display").then_some(())
    });
    // It answers once it has let go of the Environment.
    drop(server);
    let started = start.next().unwrap();
    assert!(started.contains("code=session/no-display"), "{started}");
}
