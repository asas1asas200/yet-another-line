//! Folders the application opens, with the Stand-in on the Managed runtime in i3 and
//! sway Benches whose user shares Downloads with the Host and keeps Documents in the Prefix, with
//! the Bench's file manager on the session bus (`file-manager`) and its opener. The Stand-in starts
//! Wine's file browser as LINE's "Open folder" does (`explore`): `explorer /select, PATH`.
//!
//! - native, the default: a file the Stand-in saved into Downloads, ASCII or not, reaches the file
//!   manager as `ShowItems` of its Host path, a folder alone as `ShowFolders`; Wine's browser ends,
//!   and Wine's desktop, which holds the tray icon, goes on with the icon docked. The test prints
//!   how long Wine's browser lived and whether its window showed.
//! - A folder the Host does not share (Documents, the Prefix's own) stays with Wine's browser, which
//!   shows it; nothing reaches the file manager.
//! - wine: Wine's browser shows the folder, and nothing reaches the Host; the test prints how long
//!   its window took to show after the process came.
//! - command: the user's command gets the item where `%f` stands, in the environment ya-line was
//!   launched with.
//! - Without a file manager on the bus, the Host's opener gets the folder, never the file.
//! - The session log names the mode, what came of it and why, never a path or a file name.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive.

use crate::common;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bench::{Fake, Kind, Options};
use common::fixture::Fixture;
use common::stand_in::eventually;
use serde_json::Value;
use ya_line::explorer::{self, Asked};

/// The saved files, one of them named in a script that is not Latin.
const SAVED: &str = "photo 1.jpg";
const SAVED_CJK: &str = "照片.jpg";

/// Gives the Bench's user Downloads and Documents, as `user-dirs.dirs` names them, and keeps
/// Documents in the Prefix: Downloads is shared, Documents is not.
fn user_dirs(f: &Fixture) {
    let home = f.bench.home();
    fs::create_dir_all(home.join(".config")).expect("the configuration folder");
    fs::write(
        home.join(".config/user-dirs.dirs"),
        "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_DOCUMENTS_DIR=\"$HOME/Documents\"\n",
    )
    .expect("user-dirs.dirs");
    for name in ["Downloads", "Documents"] {
        fs::create_dir_all(home.join(name)).expect("a user directory");
    }
    f.succeed(&["config", "set", "folders.documents", "false"]);
}

fn start(f: &Fixture) {
    user_dirs(f);
    f.succeed(&["start"]);
    f.main_until("shown");
}

/// The Session's processes of Wine's explorer that show a folder, with their start times: the
/// desktop's is not one.
fn browsers(f: &Fixture) -> Vec<(u32, u64)> {
    f.members()
        .into_iter()
        .filter(|pid| {
            ya_line::procs::cmdline(*pid)
                .and_then(|c| explorer::read(&c))
                .is_some_and(|asked| asked != Asked::Desktop)
        })
        .filter_map(|pid| Some((pid, ya_line::procs::start_time(pid)?)))
        .collect()
}

/// The Session's process of Wine's desktop.
fn desktop(f: &Fixture) -> Option<u32> {
    f.members().into_iter().find(|pid| {
        ya_line::procs::cmdline(*pid).and_then(|c| explorer::read(&c)) == Some(Asked::Desktop)
    })
}

/// Whether a window of one of `pids` shows.
fn shows(f: &Fixture, pids: &[u32]) -> bool {
    f.bench
        .x11_windows()
        .unwrap_or_default()
        .iter()
        .any(|w| w.viewable && w.pid.is_some_and(|p| pids.contains(&p)))
}

/// What became of a browser of Wine's the Stand-in asked for, each time since it asked: when its
/// process was first seen, when a window of it first showed, and when it was gone.
#[derive(Debug, Default)]
struct Watched {
    seen: Option<Duration>,
    shown: Option<Duration>,
    gone: Option<Duration>,
    pids: Vec<u32>,
}

/// Asks the Stand-in `command` and watches the browser it starts, every few milliseconds, until
/// `enough` says so or `limit` has passed.
fn watch(
    f: &Fixture,
    command: &str,
    limit: Duration,
    enough: impl Fn(&Watched) -> bool,
) -> Watched {
    let before: Vec<u32> = browsers(f).iter().map(|(p, _)| *p).collect();
    let asked = Instant::now();
    f.ask(command);
    let mut watched = Watched::default();
    while asked.elapsed() < limit {
        let now: Vec<u32> = browsers(f)
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| !before.contains(p))
            .collect();
        for pid in &now {
            if !watched.pids.contains(pid) {
                watched.pids.push(*pid);
            }
        }
        if !now.is_empty() && watched.seen.is_none() {
            watched.seen = Some(asked.elapsed());
        }
        if watched.shown.is_none() && shows(f, &now) {
            watched.shown = Some(asked.elapsed());
        }
        if watched.seen.is_some() && now.is_empty() && watched.gone.is_none() {
            watched.gone = Some(asked.elapsed());
        }
        if enough(&watched) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    watched
}

/// Ends the browsers of Wine's that a step left showing, which the test started.
fn end_browsers(f: &Fixture) {
    for (pid, start) in browsers(f) {
        ya_line::procs::end_if_same(pid, start);
    }
    eventually("Wine's browsers to end", || {
        browsers(f).is_empty().then_some(())
    });
}

fn calls(f: &Fixture) -> Vec<Value> {
    f.bench.recorded(Fake::FileManager)
}

fn folder_events(f: &Fixture) -> Vec<String> {
    f.log()
        .lines()
        .filter(|l| l.contains("event=open-folder"))
        .map(str::to_owned)
        .collect()
}

/// Waits for the session log's next folder event after the `known` first ones.
fn next_event(f: &Fixture, known: usize) -> String {
    eventually("the folder to be noted in the session log", || {
        folder_events(f).get(known).cloned()
    })
}

/// The Host path of a file the Stand-in saved, every link followed.
fn host(f: &Fixture, name: &str) -> PathBuf {
    fs::canonicalize(f.bench.home().join("Downloads").join(name)).expect("the saved file")
}

/// The windows the XEmbed tray docked and undocked so far.
fn tray_events(f: &Fixture, kind: &str) -> usize {
    f.bench
        .recorded(Fake::XEmbed)
        .iter()
        .filter(|e| e["event"] == kind)
        .count()
}

fn folders_open_as_the_setting_says(kind: Kind) {
    let f = Fixture::prepared(kind);
    start(&f);
    eventually("the tray icon to dock", || {
        (tray_events(&f, "dock") > 0).then_some(())
    });
    let desktop_before = desktop(&f).expect("Wine's desktop");
    let saved = f.ask(&format!("save-download {SAVED}"))["path"]
        .as_str()
        .expect("a path")
        .to_owned();
    let saved_cjk = f.ask(&format!("save-download {SAVED_CJK}"))["path"]
        .as_str()
        .expect("a path")
        .to_owned();
    let downloads = fs::canonicalize(f.bench.home().join("Downloads")).expect("Downloads");

    // native, the default: selected in the Host's file manager, and Wine's browser ends, stopped
    // as it starts, often before the test can see it at all; its window never shows.
    let watched = watch(
        &f,
        &format!("explore select {saved}"),
        Duration::from_secs(20),
        |w| !calls(&f).is_empty() && (w.seen.is_none() || w.gone.is_some()),
    );
    eprintln!("{kind:?} native: {watched:?}");
    assert!(
        watched.shown.is_none(),
        "Wine's browser showed: {watched:?}"
    );
    let event = next_event(&f, 0);
    assert!(
        event.contains("mode=native") && event.contains("result=shown"),
        "{event}"
    );
    assert!(event.contains("via=file-manager"), "{event}");
    let recorded = eventually("the file manager to be asked", || {
        (!calls(&f).is_empty()).then(|| calls(&f))
    });
    assert_eq!(recorded[0]["method"], "ShowItems", "{recorded:?}");
    assert_eq!(
        recorded[0]["uris"],
        serde_json::json!([ya_line::handoff::file_uri(&host(&f, SAVED))]),
    );
    eventually("Wine's browser to end", || {
        browsers(&f).is_empty().then_some(())
    });
    // Wine's desktop, which holds the tray icon, goes on, and so does the icon.
    assert_eq!(desktop(&f), Some(desktop_before), "Wine's desktop changed");
    assert_eq!(tray_events(&f, "undock"), 0, "the tray icon left the tray");

    // A name in another script, and a folder alone.
    f.ask(&format!("explore select {saved_cjk}"));
    let event = next_event(&f, 1);
    assert!(event.contains("result=shown"), "{event}");
    f.ask(r"explore folder C:\users\user\Downloads");
    let event = next_event(&f, 2);
    assert!(event.contains("result=shown"), "{event}");
    let recorded = calls(&f);
    assert_eq!(recorded.len(), 3, "{recorded:?}");
    assert_eq!(
        recorded[1]["uris"],
        serde_json::json!([ya_line::handoff::file_uri(&host(&f, SAVED_CJK))])
    );
    assert_eq!(recorded[2]["method"], "ShowFolders");
    assert_eq!(
        recorded[2]["uris"],
        serde_json::json!([ya_line::handoff::file_uri(&downloads)])
    );
    eventually("Wine's browsers to end", || {
        browsers(&f).is_empty().then_some(())
    });

    // A folder the Host does not share stays with Wine's browser, which shows it.
    let watched = watch(
        &f,
        r"explore folder C:\users\user\Documents",
        Duration::from_secs(30),
        |w| w.shown.is_some(),
    );
    assert!(
        watched.shown.is_some(),
        "Wine's browser did not show: {watched:?}"
    );
    let event = next_event(&f, 3);
    assert!(
        event.contains("result=kept") && event.contains("reason=not-shared"),
        "{event}"
    );
    end_browsers(&f);

    // wine: Wine's browser shows the shared folder too, and nothing reaches the Host.
    f.succeed(&["config", "set", "folders.open_with", "wine"]);
    let watched = watch(
        &f,
        &format!("explore select {saved}"),
        Duration::from_secs(30),
        |w| w.shown.is_some(),
    );
    eprintln!("{kind:?} wine: {watched:?}");
    let (seen, shown) = (watched.seen.expect("seen"), watched.shown.expect("shown"));
    eprintln!(
        "{kind:?}: Wine's browser showed its window {:?} after its process was first seen",
        shown.saturating_sub(seen)
    );
    let event = next_event(&f, 4);
    assert!(
        event.contains("mode=wine")
            && event.contains("result=kept")
            && event.contains("reason=setting"),
        "{event}"
    );
    end_browsers(&f);

    // command: the user's command gets the item, in the launch environment. It records them under
    // another name and moves the record into place, so that one found is complete.
    let script = f.bench.home().join("record-folder");
    let out = f.bench.home().join("folder-call.txt");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\n{{ for a in \"$@\"; do printf '%s\\n' \"$a\"; done; env; }} > '{0}.part' && \
             mv '{0}.part' '{0}'\n",
            out.display()
        ),
    )
    .expect("the command");
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("executable");
    f.succeed(&[
        "config",
        "set",
        "folders.open_command",
        &format!("'{}' --select %f", script.display()),
    ]);
    f.succeed(&["config", "set", "folders.open_with", "command"]);
    f.ask(&format!("explore select {saved}"));
    let event = next_event(&f, 5);
    assert!(
        event.contains("mode=command")
            && event.contains("result=opened")
            && event.contains("via=command"),
        "{event}"
    );
    let call = eventually("the command to run", || fs::read_to_string(&out).ok());
    let mut lines = call.lines();
    assert_eq!(lines.next(), Some("--select"));
    assert_eq!(lines.next(), Some(host(&f, SAVED).to_str().expect("text")));
    assert!(
        call.lines().any(|line| line.starts_with("HOME=")),
        "the record holds no environment"
    );
    assert!(
        !call.contains("WINEPREFIX="),
        "the command got Wine's environment"
    );
    eventually("Wine's browsers to end", || {
        browsers(&f).is_empty().then_some(())
    });

    // Nothing more reached the file manager, and the log holds no path and no name.
    assert_eq!(calls(&f).len(), 3);
    let log = f.log();
    let home = f.bench.home().display().to_string();
    for secret in ["photo", "照片", "record-folder", home.as_str()] {
        assert!(
            !log.contains(secret),
            "the session log holds {secret}:\n{log}"
        );
    }
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn folders_open_as_the_setting_says_on_i3() {
    folders_open_as_the_setting_says(Kind::X11);
}

#[test]
fn folders_open_as_the_setting_says_on_sway() {
    folders_open_as_the_setting_says(Kind::Sway);
}

#[test]
fn without_a_file_manager_the_hosts_opener_gets_the_folder() {
    let f = Fixture::prepared_with_options(&Options::new(Kind::X11).without(Fake::FileManager));
    start(&f);
    let saved = f.ask(&format!("save-download {SAVED}"))["path"]
        .as_str()
        .expect("a path")
        .to_owned();
    f.ask(&format!("explore select {saved}"));
    let event = next_event(&f, 0);
    assert!(
        event.contains("result=opened") && event.contains("via=opener"),
        "{event}"
    );
    let opened = eventually("the opener to be called", || {
        let opened = f.bench.opened();
        (!opened.is_empty()).then_some(opened)
    });
    let downloads = fs::canonicalize(f.bench.home().join("Downloads")).expect("Downloads");
    assert_eq!(opened[0].args, [downloads.to_str().expect("text")]);
    assert!(opened[0].var("WINEPREFIX").is_none());
    eventually("Wine's browser to end", || {
        browsers(&f).is_empty().then_some(())
    });
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}
