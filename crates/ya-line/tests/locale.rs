//! The Environment's locale (ticket 38), with the Stand-in on the Managed runtime in an X11 Bench,
//! whose own locale is `C.UTF-8`:
//!
//! - The Stand-in reports the Windows locale, user interface language and ANSI code page it runs
//!   with. Set to `ja_JP.UTF-8`, which the Host has (the Bench compiles it into a folder of its own
//!   and names that in `LOCPATH`, as `docs/bench.md` says), every Wine process of the Session runs
//!   in it from the next start, and the Stand-in reports Japanese, 0x0411 and code page 932, the
//!   conventions the Prefix's registry keeps after the stop say Japanese too, so no Wine process of
//!   the Session, its end among them, ran in another; every language draws as it drew before,
//!   Chinese, Japanese and Korean with nothing missing; with `system` again, all is as before.
//! - A locale the Bench lacks is compiled once into ya-line's data folder and found through
//!   `LOCPATH`: Doctor says it will be, the first start compiles it, the next uses it as it is, and
//!   Doctor then says it is there. Typing through an input method in such a locale is
//!   `tests/input.rs`'s.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`). Needs the built
//! Stand-in, the pinned Runtime's archive, and the C library's `locale`, `localedef` and locale
//! sources (the check container has them).

mod common;

use std::fs;
use std::path::PathBuf;

use bench::Kind;
use common::fixture::{Fixture, get};
use ya_line::records::Record;

/// The setting of the default Environment's locale.
const KEY: &str = "environment.default.locale";

/// What Windows reports to the Stand-in of its locale: the user's locale, the user interface's
/// language, and the ANSI code page.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Windows {
    locale: String,
    ui_language: u64,
    code_page: u64,
}

fn windows_of(f: &Fixture) -> Windows {
    let state = f.ask("state");
    let number = |key: &str| {
        state[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{key}: {state}"))
    };
    Windows {
        locale: state["locale"].as_str().expect("a locale").to_owned(),
        ui_language: number("ui_language"),
        code_page: number("code_page"),
    }
}

/// Starts a Session and waits for the Stand-in's main window.
fn start(f: &Fixture) {
    f.succeed(&["start"]);
    f.main_until("shown");
}

/// The environment of a process, `NAME=value` entries.
fn environ(pid: u32) -> Vec<String> {
    fs::read(format!("/proc/{pid}/environ"))
        .unwrap_or_default()
        .split(|b| *b == 0)
        .map(|entry| String::from_utf8_lossy(entry).into_owned())
        .collect()
}

/// The value of `name` in a process's environment.
fn var(pid: u32, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    environ(pid)
        .into_iter()
        .find_map(|entry| entry.strip_prefix(&prefix).map(str::to_owned))
}

/// The Session's Wine processes, once its main window shows: the Stand-in's among them.
fn members(f: &Fixture) -> Vec<u32> {
    let members = f.members();
    assert!(!members.is_empty(), "the Session has no process");
    members
}

/// The `event=locale` record of the current Session's log.
fn locale_event(f: &Fixture) -> Record {
    let log = f.log();
    log.lines()
        .filter(|line| line.contains("event=locale"))
        .filter_map(|line| match ya_line::records::parse_line(line) {
            ya_line::records::Line::Record(record) => Some(record),
            _ => None,
        })
        .next_back()
        .unwrap_or_else(|| panic!("no event=locale in the session log:\n{log}"))
}

/// Doctor's finding of the Environment's locale.
fn doctor_locale(f: &Fixture) -> Record {
    let doctor = f.ya_line(&["doctor"]);
    doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/locale")
        .cloned()
        .unwrap_or_else(|| panic!("no environment/locale finding:\n{}", doctor.stdout))
}

/// The user's locale the Prefix's registry keeps the conventions of, as Wine wrote them out when
/// its server ended (`HKCU\Control Panel\International`, `LocaleName`).
fn registry_locale(f: &Fixture) -> String {
    let user = fs::read_to_string(f.prefix().join("user.reg")).expect("user.reg");
    let section = user
        .split("\n[")
        .find(|section| section.starts_with("Control Panel\\\\International]"))
        .expect("the International key");
    section
        .lines()
        .find_map(|line| line.strip_prefix("\"LocaleName\"="))
        .expect("LocaleName")
        .trim_matches('"')
        .to_owned()
}

/// For each language the Stand-in draws, the font Windows gave and how many characters drew as
/// missing.
fn glyphs(f: &Fixture) -> Vec<(String, String, u64)> {
    let answer = f.ask("glyphs");
    answer["languages"]
        .as_object()
        .expect("languages")
        .iter()
        .map(|(language, drawn)| {
            (
                language.clone(),
                drawn["face"].as_str().unwrap_or_default().to_owned(),
                drawn["missing"].as_u64().expect("a count"),
            )
        })
        .collect()
}

/// The Stand-in follows the setting through a Stop and a Start, and back to the Host's with
/// `system`; every Wine process of the Session runs in it.
#[test]
fn the_stand_in_follows_the_locale_through_a_stop_and_a_start_and_back_with_system() {
    let mut f = Fixture::prepared(Kind::X11);
    // The Host has Japanese: the Bench gives it as an installed locale is given.
    f.bench
        .add_locale("ja_JP.UTF-8")
        .expect("the Bench has Japanese");
    let bench_locpath = f
        .bench
        .var("LOCPATH")
        .map(|v| v.to_string_lossy().into_owned());

    // system: the launch environment's.
    let set = f.succeed(&["config", "get", KEY]);
    assert_eq!(get(set.first("config"), "value"), "system");
    start(&f);
    let host = windows_of(&f);
    eprintln!("in the Host's locale, Windows gives the Stand-in {host:?}");
    assert_ne!(host.locale, "ja-JP", "{host:?}");
    let host_glyphs = glyphs(&f);
    assert_eq!(get(&locale_event(&f), "source"), "launch");
    f.succeed(&["stop"]);
    let host_registry = registry_locale(&f);
    assert_eq!(host_registry, host.locale);

    // Japanese, from the next start: a running application would see it only then.
    let set = f.succeed(&["config", "set", KEY, "ja_JP.UTF-8"]);
    assert_eq!(get(set.first("config"), "restart"), "yes", "{}", set.stdout);
    let found = doctor_locale(&f);
    assert_eq!(
        (get(&found, "result"), get(&found, "source")),
        ("passed", "host"),
        "{found:?}"
    );
    start(&f);
    assert_eq!(
        windows_of(&f),
        Windows {
            locale: "ja-JP".into(),
            ui_language: 0x0411,
            code_page: 932,
        }
    );
    let event = locale_event(&f);
    assert_eq!(
        (
            get(&event, "setting"),
            get(&event, "locale"),
            get(&event, "source")
        ),
        ("ja_JP.UTF-8", "ja_JP.UTF-8", "host"),
        "{event:?}"
    );
    // Every Wine process of the Session: LANG and LC_ALL name the locale, no other category of the
    // launch environment's is passed, and LOCPATH stays the Host's, where the C library found it.
    for pid in members(&f) {
        assert_eq!(var(pid, "LC_ALL").as_deref(), Some("ja_JP.UTF-8"), "{pid}");
        assert_eq!(var(pid, "LANG").as_deref(), Some("ja_JP.UTF-8"), "{pid}");
        assert_eq!(var(pid, "LANGUAGE"), None, "{pid}");
        assert_eq!(var(pid, "LOCPATH"), bench_locpath, "{pid}");
    }
    // The locale changes no font: each language draws as it drew, Chinese, Japanese and Korean
    // with nothing missing. The faces are printed, as Windows may name them in the locale's
    // language.
    let drawn = glyphs(&f);
    eprintln!("in the Host's locale {host_glyphs:?}, in Japanese {drawn:?}");
    assert_eq!(
        drawn.iter().map(|(l, _, m)| (l, m)).collect::<Vec<_>>(),
        host_glyphs
            .iter()
            .map(|(l, _, m)| (l, m))
            .collect::<Vec<_>>()
    );
    for (language, face, missing) in &drawn {
        if matches!(language.as_str(), "zh-tw" | "zh-cn" | "ja" | "ko") {
            assert_eq!(*missing, 0, "{language} in {face}");
        }
    }
    f.succeed(&["stop"]);
    // What the Prefix's registry keeps after the stop: no Wine process of the Session, the end of
    // session's among them, wrote another locale's conventions over the Stand-in's.
    assert_eq!(registry_locale(&f), "ja-JP");

    // system again: as before.
    f.succeed(&["config", "set", KEY, "system"]);
    start(&f);
    assert_eq!(windows_of(&f), host);
    for pid in members(&f) {
        assert_eq!(var(pid, "LC_ALL"), None, "{pid}");
        assert_eq!(var(pid, "LANG").as_deref(), Some("C.UTF-8"), "{pid}");
    }
    f.succeed(&["stop"]);
    assert_eq!(registry_locale(&f), host_registry);
    f.bench.stop().expect("the Bench stops");
}

/// What Windows reports for each locale the test may find the Bench lacking.
const LACKING: &[(&str, &str, u64, u64)] = &[
    ("zh_TW.UTF-8", "zh-TW", 0x0404, 950),
    ("ko_KR.UTF-8", "ko-KR", 0x0412, 949),
    ("th_TH.UTF-8", "th-TH", 0x041E, 874),
    ("zh_CN.UTF-8", "zh-CN", 0x0804, 936),
    ("id_ID.UTF-8", "id-ID", 0x0421, 1252),
];

/// A locale the Host lacks is compiled once into ya-line's data folder and used afterwards.
#[test]
fn a_locale_the_host_lacks_is_compiled_once_into_the_data_folder_and_used_afterwards() {
    let f = Fixture::prepared(Kind::X11);
    // A locale the Bench's C library does not load.
    let lacks = |name: &str| {
        let out = f
            .bench
            .command("locale")
            .arg("charmap")
            .env("LC_ALL", name)
            .output()
            .expect("locale runs");
        String::from_utf8_lossy(&out.stdout).trim() != "UTF-8"
    };
    let &(name, windows_locale, ui_language, code_page) = LACKING
        .iter()
        .find(|(name, ..)| lacks(name))
        .expect("the Bench lacks one of the locales the test can use");
    eprintln!("the Bench lacks {name}");
    let compiled: PathBuf = f.root.join("data/locales").join(name);
    f.succeed(&["config", "set", KEY, name]);
    // Doctor compiles nothing: it says the next start will.
    let found = doctor_locale(&f);
    assert_eq!(
        (get(&found, "result"), get(&found, "source")),
        ("passed", "compile"),
        "{found:?}"
    );
    assert!(!compiled.exists());

    start(&f);
    assert_eq!(
        windows_of(&f),
        Windows {
            locale: windows_locale.into(),
            ui_language,
            code_page,
        }
    );
    // Compiled at this start: by the Supervisor, or before it by the start's Provisioning when a
    // step of it ran Wine, which the Supervisor then finds made.
    let source = get(&locale_event(&f), "source").to_owned();
    eprintln!("the first start's locale came from {source}");
    assert!(matches!(source.as_str(), "compiled" | "data"), "{source}");
    let ctype = compiled.join("LC_CTYPE");
    let made = fs::metadata(&ctype)
        .and_then(|m| m.modified())
        .expect("the compiled locale");
    let locpath = f.root.join("data/locales");
    for pid in members(&f) {
        assert_eq!(var(pid, "LC_ALL").as_deref(), Some(name), "{pid}");
        assert_eq!(
            var(pid, "LOCPATH").as_deref(),
            Some(locpath.to_str().expect("a path")),
            "{pid}"
        );
    }
    f.succeed(&["stop"]);

    // The next start uses it as it is.
    start(&f);
    assert_eq!(windows_of(&f).locale, windows_locale);
    assert_eq!(get(&locale_event(&f), "source"), "data");
    let kept = fs::metadata(&ctype)
        .and_then(|m| m.modified())
        .expect("the compiled locale");
    assert_eq!(kept, made, "compiled again");
    f.succeed(&["stop"]);
    let found = doctor_locale(&f);
    assert_eq!(
        (get(&found, "result"), get(&found, "source")),
        ("passed", "data"),
        "{found:?}"
    );
    // The finding names no path, as Doctor's go into Diagnostic reports.
    assert!(!get(&found, "finding").contains('/'), "{found:?}");
    f.bench.stop().expect("the Bench stops");
}
