//! The first-run notice at the command line, in disposable directories: before it is
//! acknowledged, a command that installs prints it and stops with `notice/unacknowledged`; with
//! `--acknowledge` it records the acknowledgement in the settings and goes on; `ya-line notice`
//! tells the notice and whether it is acknowledged; and a Wipe that removes the settings brings it
//! back.

use crate::common;

use std::io::{BufRead, BufReader};
use std::process::Stdio;

use bench::{Bench, Fake, Kind, Options};
use common::fixture::get;
use common::stand_in::eventually;
use common::{Run, TestDirs, ya_line_binary};

/// Whether a run printed the notice, whole, as text.
fn printed_the_notice(run: &common::Run) -> bool {
    run.stdout.lines().any(|line| line == ya_line::notice::TEXT)
}

#[test]
fn a_command_that_installs_prints_the_notice_and_stops_until_it_is_acknowledged() {
    let dirs = TestDirs::new();
    for args in [
        &["provision"][..],
        &["start"],
        &["reset", "repair"],
        &["reset", "reinstall"],
    ] {
        let run = dirs.run(args);
        run.assert_exit_matches_errors();
        assert_eq!(
            run.error_codes(),
            ["notice/unacknowledged"],
            "{args:?}: {}",
            run.stdout
        );
        assert!(printed_the_notice(&run), "{args:?}: {}", run.stdout);
    }
    // Nothing of ya-line's was made for them.
    let made: Vec<_> = std::fs::read_dir(dirs.root())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(made.is_empty(), "made before the acknowledgement: {made:?}");
    // The status says so, as the Launcher window reads it.
    assert_eq!(get(dirs.run(&["status"]).first("status"), "notice"), "no");
    let notice = dirs.run(&["notice"]);
    assert_eq!(notice.status, 0, "{}", notice.stdout);
    let record = notice.first("notice");
    assert_eq!(get(record, "acknowledged"), "no");
    assert_eq!(get(record, "version"), ya_line::notice::VERSION.to_string());
    assert_eq!(get(record, "terms"), ya_line::notice::TERMS);
    assert!(printed_the_notice(&notice), "{}", notice.stdout);

    // With the flag, it is recorded and the command goes on, past the notice, to what stops a
    // Provisioning next where no desktop session is: Doctor's blocker.
    let run = dirs.run(&["provision", "--acknowledge"]);
    run.assert_exit_matches_errors();
    assert_eq!(run.error_codes(), ["host/display"], "{}", run.stdout);
    assert!(!printed_the_notice(&run), "{}", run.stdout);
    let setting = dirs.run(&["config", "get", ya_line::notice::SETTING]);
    let entry = setting.first("config");
    assert_eq!(get(entry, "value"), ya_line::notice::VERSION.to_string());
    assert_eq!(get(entry, "set"), "yes");
    assert_eq!(
        get(dirs.run(&["notice"]).first("notice"), "acknowledged"),
        "yes"
    );
    assert_eq!(get(dirs.run(&["status"]).first("status"), "notice"), "yes");
    // Once acknowledged, the others go on too, without the flag.
    for args in [
        &["start"][..],
        &["reset", "repair"],
        &["reset", "reinstall"],
    ] {
        let run = dirs.run(args);
        assert_eq!(
            run.error_codes(),
            ["host/display"],
            "{args:?}: {}",
            run.stdout
        );
        assert!(!printed_the_notice(&run), "{args:?}: {}", run.stdout);
    }
}

#[test]
fn the_terms_open_in_the_language_asked_for_and_only_in_the_three_the_window_speaks() {
    let dirs = TestDirs::new();
    let usage = dirs.run(&["notice", "--open-terms", "de"]);
    assert_eq!(usage.error_codes(), ["cli/usage"], "{}", usage.stdout);
    // Without an opener on the search path, it says so, and opens nothing.
    let none = Run::from(
        dirs.ya_line()
            .args(["notice", "--open-terms", "ja"])
            .env("PATH", "/nonexistent")
            .output()
            .unwrap(),
    );
    assert_eq!(
        none.error_codes(),
        ["notice/open-failed"],
        "{}",
        none.stdout
    );
    // It names the page, for the user to open.
    let reason = none.first("error").get("reason").unwrap_or_default();
    assert!(
        reason.ends_with("the terms are at https://terms.line.me/line_terms?lang=ja"),
        "{reason}"
    );
}

#[test]
fn every_command_that_installs_takes_the_acknowledgement_and_goes_on() {
    for args in [
        &["start", "--acknowledge"][..],
        &["reset", "repair", "--acknowledge"],
        &["reset", "reinstall", "--acknowledge"],
    ] {
        let dirs = TestDirs::new();
        let run = dirs.run(args);
        assert_eq!(
            run.error_codes(),
            ["host/display"],
            "{args:?}: {}",
            run.stdout
        );
        assert!(!printed_the_notice(&run), "{args:?}: {}", run.stdout);
        let notice = dirs.run(&["notice"]);
        assert_eq!(
            get(notice.first("notice"), "acknowledged"),
            "yes",
            "{args:?}"
        );
    }
}

#[test]
fn the_notice_comes_back_after_a_wipe_that_removes_the_settings() {
    let dirs = TestDirs::new();
    assert_eq!(dirs.run(&["notice", "--acknowledge"]).status, 0);
    // A Wipe that keeps the settings keeps the acknowledgement.
    assert_eq!(dirs.run(&["reset", "wipe"]).status, 0);
    assert_eq!(
        get(dirs.run(&["notice"]).first("notice"), "acknowledged"),
        "yes"
    );
    assert_eq!(dirs.run(&["reset", "wipe", "--settings"]).status, 0);
    assert_eq!(
        get(dirs.run(&["notice"]).first("notice"), "acknowledged"),
        "no"
    );
    assert_eq!(get(dirs.run(&["status"]).first("status"), "notice"), "no");
    // Settings that cannot be read leave it unknown.
    std::fs::create_dir_all(dirs.root().join("config")).unwrap();
    std::fs::write(dirs.root().join("config/config.toml"), "schema = \"x\"\n").unwrap();
    assert_eq!(
        get(dirs.run(&["status"]).first("status"), "notice"),
        "unknown"
    );
    std::fs::remove_file(dirs.root().join("config/config.toml")).unwrap();
    let run = dirs.run(&["provision"]);
    assert_eq!(
        run.error_codes(),
        ["notice/unacknowledged"],
        "{}",
        run.stdout
    );
}

#[test]
fn an_install_that_waited_for_a_wipe_of_the_settings_asks_for_the_notice_again() {
    let dirs = TestDirs::new();
    assert_eq!(dirs.run(&["notice", "--acknowledge"]).status, 0);
    // The test stands for the Wipe: it holds the Environment's lock until everything is removed,
    // the lock's file and the settings too.
    let environment = dirs.root().join("data/environments/default");
    std::fs::create_dir_all(&environment).unwrap();
    let wipe = std::fs::File::create(environment.join(".provision.lock")).unwrap();
    wipe.lock().unwrap();
    let mut install = dirs
        .ya_line()
        .arg("provision")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(install.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok);
    let first = lines.next().unwrap_or_default();
    assert!(first.contains("step=wait"), "it did not wait: {first}");
    for place in ["config", "data"] {
        std::fs::remove_dir_all(dirs.root().join(place)).unwrap();
    }
    drop(wipe);
    let rest: Vec<String> = lines.collect();
    install.wait().unwrap();
    assert!(
        rest.iter().any(|l| l.contains("notice/unacknowledged")),
        "{rest:?}"
    );
}

#[test]
fn the_terms_open_with_the_hosts_opener_in_the_window_languages() {
    let bench = Bench::start(&Options::new(Kind::X11).only(&[Fake::Opener])).expect("a Bench");
    let root = bench.dir().join("ya-line-root");
    let pages = [
        ("en", "https://terms.line.me/line_terms?lang=en"),
        ("ja", "https://terms.line.me/line_terms?lang=ja"),
        ("zh-TW", "https://terms.line.me/line_terms?lang=zh-Hant"),
    ];
    for (count, (language, page)) in pages.into_iter().enumerate() {
        let mut command: std::process::Command = bench.command(ya_line_binary());
        let output = command
            .args(["notice", "--open-terms", language])
            .env("YA_LINE_ROOT", &root)
            .output()
            .expect("ya-line runs");
        let run = Run::from(output);
        assert_eq!(run.status, 0, "{}", run.stdout);
        let record = run.first("notice");
        assert_eq!(get(record, "opened"), page);
        // Opening the terms is no acknowledgement.
        assert_eq!(get(record, "acknowledged"), "no");
        let opened = eventually("the opener to be called", || {
            let opened = bench.opened();
            (opened.len() > count).then_some(opened)
        });
        assert_eq!(opened.len(), count + 1, "{opened:?}");
        assert_eq!(opened[count].args, [page]);
    }
}
