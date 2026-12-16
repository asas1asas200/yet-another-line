//! Every word of yal's that the Launcher window shows by name has a translation in each of its
//! languages: the states `yal status` reports, the Provisioning steps and the states they report,
//! the steps progress is reported for, the levels of `yal stop`, the places of `yal paths` with
//! their states, and what the Compatibility list says of a version, its advice and what a fetch
//! came to. A word added to yal without its translations fails here, before a user sees it
//! untranslated. (Error codes are checked beside their registry.)

use std::path::Path;

use serde_json::Value;
use yal::compatibility::fetch::Outcome;
use yal::compatibility::{Advisory, Status};
use yal::input;
use yal::places;
use yal::progress;
use yal::provision;
use yal::session::Level;
use yal::status::state;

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
    let profile = yal::profile::Profile::built_in("line").expect("LINE's profile");
    let ids: Vec<&str> = provision::steps(&profile)
        .iter()
        .map(|step| step.id())
        .collect();
    assert!(!ids.is_empty());
    assert_translated(&["steps"], &ids);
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
    use yal::status::compatibility;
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
fn every_input_method_and_style_yal_names_has_a_translation() {
    assert_translated(
        &["settings", "input", "methods"],
        &input::METHOD_CHOICES[1..],
    );
    assert_translated(&["settings", "input", "styles"], &input::STYLE_CHOICES[1..]);
}
