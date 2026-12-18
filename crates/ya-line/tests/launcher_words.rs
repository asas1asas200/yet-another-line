//! Every word of ya-line's that the Launcher window shows by name has a translation in each of its
//! languages: the states `ya-line status` reports, the Provisioning steps and the states they
//! report, the steps progress is reported for, the levels of `ya-line stop`, the places of `ya-line
//! paths` with their states, what the Compatibility list says of a version, its advice and what a
//! fetch came to, and the name of each of Doctor's checks, which the installation guide shows. A
//! word added to ya-line without its translations fails here, before a user sees it untranslated.
//! (Error codes, whose messages and remedies are also what a failed check says, are checked beside
//! their registry.)

use std::path::Path;

use serde_json::Value;
use ya_line::compatibility::fetch::Outcome;
use ya_line::compatibility::{Advisory, Status};
use ya_line::input;
use ya_line::places;
use ya_line::progress;
use ya_line::provision;
use ya_line::session::Level;
use ya_line::status::state;

const LANGUAGES: [&str; 3] = ["en", "ja", "zh-TW"];

fn catalogue(language: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../launcher/src/i18n")
        .join(format!("{language}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every word under `group`, as the window looks it up: `<group>.<word>`.
fn assert_translated(group: &[&str], words: &[&str]) {
    for language in LANGUAGES {
        let catalogue = catalogue(language);
        let entries = group.iter().fold(&catalogue, |value, key| &value[*key]);
        for word in words {
            assert!(
                entries[*word]
                    .as_str()
                    .is_some_and(|t| !t.trim().is_empty()),
                "{language}: no translation for {}.{word}",
                group.join(".")
            );
        }
    }
}

#[test]
fn every_state_has_a_translation() {
    assert_translated(&["status", "state"], &state::ALL);
}

#[test]
fn every_provisioning_step_has_a_translation() {
    // LINE's profile has every step, the maintainer-supplied one included.
    let profile = ya_line::profile::Profile::built_in("line").expect("LINE's profile");
    let ids: Vec<&str> = provision::steps(&profile)
        .iter()
        .map(|step| step.id())
        .collect();
    assert!(!ids.is_empty());
    assert_translated(&["steps"], &ids);
}

#[test]
fn every_check_of_doctor_has_a_name() {
    let codes: Vec<&str> = ya_line::doctor::CHECKS
        .iter()
        .map(|c| c.code.id())
        .collect();
    assert!(!codes.is_empty());
    for code in &codes {
        assert_translated(&["doctor", code], &["name"]);
    }
    // And no name stays for a check that is gone.
    for language in LANGUAGES {
        let named: Vec<String> = catalogue(language)["doctor"]
            .as_object()
            .expect("doctor's words")
            .keys()
            .cloned()
            .collect();
        for code in &named {
            assert!(
                codes.contains(&code.as_str()),
                "{language}: doctor.{code} names no check"
            );
        }
    }
}

#[test]
fn every_page_of_the_installation_guide_has_a_title() {
    let pages: Vec<&str> = ya_line::config::GUIDE_PAGES
        .iter()
        .copied()
        .filter(|page| *page != "done")
        .collect();
    assert_eq!(
        pages.len(),
        ya_line::config::GUIDE_PAGES.len() - 1,
        "done is the last"
    );
    for page in &pages {
        assert_translated(&["guide", page], &["title"]);
    }
    // The window's pages are the setting's, in the same order (`composables/guide.ts`).
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../launcher/src/composables/guide.ts");
    let source =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let list = source
        .split_once("export const PAGES = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .expect("the window's list of pages");
    let window: Vec<&str> = list
        .split(',')
        .map(|item| item.trim().trim_matches('\''))
        .filter(|item| !item.is_empty())
        .collect();
    assert_eq!(window, pages);
}

#[test]
fn every_state_of_a_provisioning_step_has_a_translation() {
    assert_translated(&["stepState"], &provision::state::ALL);
}

#[test]
fn every_progress_step_has_a_translation() {
    let names: Vec<&str> = progress::Step::ALL.iter().map(|s| s.name()).collect();
    assert_translated(&["progress", "step"], &names);
}

#[test]
fn every_stop_level_has_a_translation() {
    let names: Vec<&str> = Level::ALL.iter().map(|l| l.name()).collect();
    assert_translated(&["stop"], &names);
}

#[test]
fn every_place_has_a_translation() {
    assert_translated(&["settings", "general", "places"], &places::NAMES);
}

/// A measured place shows its size; every other state is shown in words.
#[test]
fn every_state_of_a_place_but_measured_has_a_translation() {
    use places::state::{ABSENT, ALL, MEASURED, MEASURING, UNKNOWN};
    assert_eq!(
        ALL,
        [MEASURING, MEASURED, ABSENT, UNKNOWN],
        "a new state needs its words"
    );
    assert_translated(&["settings", "general", "size"], &[MEASURING, ABSENT]);
    assert_translated(&["settings"], &[UNKNOWN]);
}

#[test]
fn what_the_compatibility_list_says_of_a_version_has_a_translation() {
    use ya_line::status::compatibility;
    let names: Vec<&str> = Status::ALL.iter().map(|s| s.name()).collect();
    for name in &names {
        assert!(
            compatibility::ALL.contains(name),
            "{name} is no status value"
        );
    }
    assert_translated(&["status", "compatibility"], &compatibility::ALL);
}

#[test]
fn every_advice_of_the_compatibility_list_has_a_translation() {
    let names: Vec<&str> = Advisory::ALL.iter().map(|a| a.name()).collect();
    assert_translated(&["status", "advisory"], &names);
}

/// A fetch that received no list, or a newer list it could not keep, fails with its code, whose
/// message the window shows; every other outcome is said in words.
#[test]
fn every_outcome_of_a_fetch_that_does_not_fail_has_a_translation() {
    let names: Vec<&str> = Outcome::ALL
        .iter()
        .filter(|o| !matches!(o, Outcome::Failed | Outcome::Unkept))
        .map(|o| o.name())
        .collect();
    assert_eq!(names, ["updated", "not-newer", "unusable"]);
    assert_translated(&["settings", "general", "compatibilityOutcome"], &names);
}

#[test]
fn every_input_method_and_style_ya_line_names_has_a_translation() {
    assert_translated(
        &["settings", "input", "methods"],
        &input::METHOD_CHOICES[1..],
    );
    assert_translated(&["settings", "input", "styles"], &input::STYLE_CHOICES[1..]);
}
