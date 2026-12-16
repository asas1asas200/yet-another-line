use serde_json::Value;

use super::fetch::{self, Attempt, DAY, Outcome};
use super::*;
use crate::runtime::manifest::{self, Manifest};

/// The shared vectors: lists that the published schema and yal accept or refuse.
const VECTORS: &str = include_str!("../../tests/vectors/compatibility.json");

/// The base list of the vectors with a case's changes made.
fn changed(base: &Value, changes: &[Value]) -> Value {
    let mut list = base.clone();
    for change in changes {
        if let Some(pointer) = change["set"].as_str() {
            let to = change["to"].clone();
            if pointer.is_empty() {
                list = to;
                continue;
            }
            let (parent, key) = pointer.rsplit_once('/').expect("a pointer");
            match list.pointer_mut(parent).expect("the parent is there") {
                Value::Object(map) => {
                    map.insert(key.to_owned(), to);
                }
                Value::Array(items) => items[key.parse::<usize>().expect("an index")] = to,
                other => panic!("{pointer}: {other} has no members"),
            }
        } else {
            let pointer = change["remove"].as_str().expect("set or remove");
            let (parent, key) = pointer.rsplit_once('/').expect("a pointer");
            match list.pointer_mut(parent).expect("the parent is there") {
                Value::Object(map) => {
                    map.remove(key).expect("the member is there");
                }
                Value::Array(items) => {
                    items.remove(key.parse::<usize>().expect("an index"));
                }
                other => panic!("{pointer}: {other} has no members"),
            }
        }
    }
    list
}

#[test]
fn yal_reads_and_refuses_the_vectors_lists_as_they_say() {
    let vectors: Value = serde_json::from_str(VECTORS).expect("the vectors are JSON");
    let cases = vectors["cases"].as_array().expect("cases");
    assert!(cases.len() > 30, "{} cases", cases.len());
    for case in cases {
        let name = case["name"].as_str().expect("a name");
        let list = changed(
            &vectors["base"],
            case["changes"].as_array().expect("changes"),
        );
        let read = List::parse(&list.to_string());
        match &case["yal"] {
            Value::Bool(true) => {
                assert!(read.is_ok(), "{name}: refused: {}", read.unwrap_err());
            }
            Value::String(why) => {
                let refused = read.expect_err(&format!("{name}: read, though it should not be"));
                assert!(
                    refused.contains(why.as_str()),
                    "{name}: {refused:?} lacks {why:?}"
                );
            }
            other => panic!("{name}: yal is {other}"),
        }
    }
}

#[test]
fn the_base_list_of_the_vectors_reads_as_written() {
    let vectors: Value = serde_json::from_str(VECTORS).expect("the vectors are JSON");
    let list = List::parse(&vectors["base"].to_string()).expect("the base list reads");
    assert_eq!(list.published.to_string(), "2026-12-01T08:30:00Z");
    assert_eq!(list.recommended, "test-1.0");
    assert_eq!(list.runtimes.len(), 2);
    assert_eq!(list.runtimes[0].unpacked, Some(5000));
    assert_eq!(list.runtimes[1].unpacked, None);
    assert_eq!(
        list.yal,
        Some(Yal {
            version: "0.2.0".into(),
            download: "https://yal.example/download".into(),
        })
    );
    let line = &list.applications["line"];
    assert_eq!(line[1].advisory, Some(Advisory::SwitchRuntime));
    assert_eq!(line[1].status["test-2.0"], Status::Works);
}

#[test]
fn the_built_in_list_reads_and_names_the_runtimes_of_the_manifest_as_the_manifest_does() {
    let list = List::built_in();
    let manifest = Manifest::parse(manifest::BUILT_IN).expect("the built-in manifest");
    // Until the list replaces the manifest (ticket 29), the two must not tell different stories.
    assert_eq!(list.recommended, manifest.recommended);
    assert_eq!(list.runtimes.len(), manifest.runtimes.len());
    for runtime in &list.runtimes {
        let pinned = manifest.get(&runtime.id).expect("the manifest names it");
        assert_eq!(
            (
                &runtime.wine,
                &runtime.url,
                &runtime.sha256,
                runtime.size,
                runtime.unpacked,
                &runtime.root
            ),
            (
                &pinned.wine,
                &pinned.url,
                &pinned.sha256,
                pinned.size,
                pinned.unpacked,
                &pinned.root
            ),
            "{}",
            runtime.id
        );
    }
    // It names no yal newer than the build that carries it, which would say so to every user.
    if let Some(yal) = &list.yal {
        assert!(!newer_than_this(&yal.version), "{}", yal.version);
    }
    // It was not published after the day it is built: a later date would hide a fetched list.
    assert!(list.published <= Time::now(), "{}", list.published);
}

#[test]
fn every_application_the_built_in_list_names_has_a_profile() {
    for profile in List::built_in().applications.keys() {
        assert!(
            ["line"]
                .iter()
                .chain(crate::profile::IDS)
                .any(|id| id == profile),
            "{profile} is no App profile"
        );
    }
}

fn base() -> List {
    let vectors: Value = serde_json::from_str(VECTORS).expect("the vectors are JSON");
    List::parse(&vectors["base"].to_string()).expect("the base list reads")
}

#[test]
fn a_version_is_judged_by_its_entry_for_the_runtime_and_is_untested_where_the_list_says_nothing() {
    let list = base();
    let verdict = |profile, version, runtime| list.verdict(profile, version, runtime);
    assert_eq!(
        verdict("line", "9.4.2.3622", "test-1.0"),
        Verdict {
            status: Status::Works,
            advisory: None,
            named: true
        }
    );
    assert_eq!(
        verdict("line", "9.5.0.3700", "test-1.0"),
        Verdict {
            status: Status::Broken,
            advisory: Some(Advisory::SwitchRuntime),
            named: true
        }
    );
    // The advisory comes with the broken version only.
    assert_eq!(
        verdict("line", "9.5.0.3700", "test-2.0"),
        Verdict {
            status: Status::Works,
            advisory: None,
            named: true
        }
    );
    assert_eq!(
        verdict("line", "9.4.2.3622", "test-2.0").status,
        Status::Untested
    );
    // A Runtime the version's entry does not name, such as the System runtime or a path.
    for runtime in ["system", "/opt/wine", "test-3.0"] {
        assert_eq!(
            verdict("line", "9.4.2.3622", runtime),
            Verdict {
                status: Status::Untested,
                advisory: None,
                named: true
            },
            "{runtime}"
        );
    }
    // A version or an application the list does not name.
    for (profile, version) in [
        ("line", "9.6.0"),
        ("other", "1.0.0"),
        ("stand-in", "9.4.2.3622"),
    ] {
        assert_eq!(
            verdict(profile, version, "test-1.0"),
            Verdict {
                status: Status::Untested,
                advisory: None,
                named: false
            },
            "{profile} {version}"
        );
    }
    // Versions are matched exactly.
    assert!(!verdict("line", "9.4.2", "test-1.0").named);
}

#[test]
fn a_newer_yal_is_one_of_a_higher_version_by_number() {
    for (newest, ours, is) in [
        ("0.2.0", "0.1.0", true),
        ("0.1.1", "0.1.0", true),
        ("1.0.0", "0.99.99", true),
        ("0.10.0", "0.9.0", true),
        ("0.1.0", "0.1.0", false),
        ("0.0.9", "0.1.0", false),
        ("0.9.0", "0.10.0", false),
        // A build's own version may carry more after its number.
        ("0.2.0", "0.1.0-rc.1", true),
        ("0.1.0", "0.1.0+1a2b3c", false),
        // What does not read as a version is newer than nothing.
        ("", "0.1.0", false),
        ("0.2", "0.1.0", false),
        ("v0.2.0", "0.1.0", false),
        ("0.2.0", "", false),
    ] {
        assert_eq!(newer(newest, ours), is, "{newest} against {ours}");
    }
}

#[test]
fn times_read_and_write_as_written_and_only_when_they_exist() {
    for text in [
        "1970-01-01T00:00:00Z",
        "2026-12-16T09:05:01Z",
        "2024-02-29T23:59:59Z",
        "2000-02-29T00:00:00Z",
    ] {
        assert_eq!(Time::parse(text).expect(text).to_string(), text);
    }
    assert_eq!(Time::parse("1970-01-02T00:00:01Z"), Ok(Time(86_401)));
    for bad in [
        "2026-12-16",
        "2026-12-16 09:05:01Z",
        "2026-12-16T09:05:01",
        "2026-12-16T09:05:01+00:00",
        "2026-02-29T00:00:00Z",
        "1900-02-29T00:00:00Z",
        "2026-04-31T00:00:00Z",
        "2026-00-10T00:00:00Z",
        "2026-12-00T00:00:00Z",
        "2026-12-16T24:00:00Z",
        "2026-12-16T23:60:00Z",
        "2026-12-16T23:59:60Z",
        "1969-12-31T23:59:59Z",
        "２026-12-16T09:05:01Z",
    ] {
        assert!(Time::parse(bad).is_err(), "{bad}");
    }
    let day = Time::parse("2026-12-10T12:00:00Z").unwrap();
    assert_eq!(
        day.days_until(Time::parse("2026-12-16T11:59:59Z").unwrap()),
        5
    );
    assert_eq!(
        day.days_until(Time::parse("2026-12-16T12:00:00Z").unwrap()),
        6
    );
    assert_eq!(
        day.days_until(Time::parse("2026-12-01T00:00:00Z").unwrap()),
        0
    );
}

#[test]
fn a_fetched_list_is_used_only_while_it_was_published_later_than_the_built_in_one() {
    let built_in = base();
    let at = |text: &str| List {
        published: Time::parse(text).unwrap(),
        ..built_in.clone()
    };
    let later = at("2026-12-02T00:00:00Z");
    let chosen = choose(built_in.clone(), Some(later.clone()));
    assert_eq!((chosen.source, chosen.list), (Source::Fetched, later));
    for fetched in [
        Some(at("2026-12-01T08:30:00Z")),
        Some(at("2026-11-30T00:00:00Z")),
        None,
    ] {
        let chosen = choose(built_in.clone(), fetched);
        assert_eq!(chosen.source, Source::BuiltIn);
        assert_eq!(chosen.list, built_in);
    }
}

#[test]
fn the_daily_fetch_is_due_a_day_after_the_last_attempt_began() {
    let now = Time::parse("2026-12-16T12:00:00Z").unwrap();
    let began = |seconds_ago: i64| Attempt {
        began: Time(now.0.checked_add_signed(-seconds_ago).unwrap()),
        outcome: Some(Outcome::Failed),
        reason: String::new(),
    };
    assert!(fetch::due(None, now));
    assert!(!fetch::due(Some(&began(0)), now));
    assert!(!fetch::due(Some(&began(DAY as i64 - 1)), now));
    assert!(fetch::due(Some(&began(DAY as i64)), now));
    assert!(fetch::due(Some(&began(3 * DAY as i64)), now));
    // An attempt cut short counts as one.
    let cut = Attempt {
        outcome: None,
        ..began(60)
    };
    assert!(!fetch::due(Some(&cut), now));
    // A clock put back a little waits; one that seems to lie more than a day ahead does not hold
    // the fetch back for good.
    assert!(!fetch::due(Some(&began(-3600)), now));
    assert!(!fetch::due(Some(&began(-(DAY as i64))), now));
    assert!(fetch::due(Some(&began(-(DAY as i64) - 1)), now));
}

#[test]
fn the_names_in_records_are_the_names_in_the_list() {
    let names: Vec<&str> = Status::ALL.iter().map(|s| s.name()).collect();
    assert_eq!(names, ["works", "broken", "untested"]);
    let names: Vec<&str> = Advisory::ALL.iter().map(|a| a.name()).collect();
    assert_eq!(names, ["update-yal", "switch-runtime", "wait"]);
    // Each reads back from its own name, as the list writes it.
    for status in Status::ALL {
        let read: Status = serde_json::from_value(Value::from(status.name())).unwrap();
        assert_eq!(read, status);
    }
    for advisory in Advisory::ALL {
        let read: Advisory = serde_json::from_value(Value::from(advisory.name())).unwrap();
        assert_eq!(read, advisory);
    }
}

#[test]
fn addresses_are_https_without_what_an_address_leaves_out() {
    for good in [
        "https://yal.example/download",
        "https://yal.example/a?b=c#d",
        "https://[::1]:8443/x",
    ] {
        assert!(is_https(good), "{good}");
    }
    for bad in [
        "http://yal.example/",
        "https://",
        "ftp://yal.example/",
        "https://yal.example/a b",
        "https://yal.example/\u{7}",
        "https://yal.example/<x>",
        "https://yal.example/\"",
        &format!("https://yal.example/{}", "a".repeat(2048)),
    ] {
        assert!(!is_https(bad), "{bad}");
    }
}
