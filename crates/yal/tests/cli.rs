//! The command seam for the core: version, status, configuration and the exit-status rule.

mod common;

use common::{Run, TestDirs, listing};

#[test]
fn version_prints_the_version() {
    let run = TestDirs::new().run(&["--version"]);
    assert_eq!(run.status, 0);
    let expected = format!("yal {}+", env!("CARGO_PKG_VERSION"));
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
        &["config", "get"],
        &["status"],
        &["codes"],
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
        dirs.yal()
            .env_remove("YAL_ROOT")
            .args(["config", "set", "general.language", "en"])
            .output()
            .unwrap(),
    );
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(dirs.path("xdg-config/yal/config.toml").is_file());
    assert_eq!(listing(&dirs.root()), Vec::<String>::new());
}

#[test]
fn a_relative_root_is_refused_rather_than_ignored() {
    let dirs = TestDirs::new();
    let run = Run::from(
        dirs.yal()
            .env("YAL_ROOT", "relative/root")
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
    assert_eq!(run.first("status").get("state"), Some("not-installed"));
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
            .yal()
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
