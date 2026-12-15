//! The settings dialog of the real Launcher window with the real `yal`, in a Bench of each kind:
//! the places as `yal paths` reports them for the window's root, each measured; and a language
//! chosen in General written with `yal config set` and shown at once.
//!
//! Needs what `window.rs` needs; see `docs/bench.md`.

mod common;

use std::fs;
use std::path::Path;

use bench::webdriver::{Driver, Window};
use bench::{Bench, Kind, Options};
use common::{
    WAIT, attribute_of, click, content_of, keep_evidence, launcher_binary, translated,
    translations, wait_for, wait_until, yal_binary,
};
use yal::records::{Line, parse_line};

/// The value `yal config get` reports for a setting under `root`.
fn setting(bench: &Bench, root: &Path, key: &str) -> String {
    let output = bench
        .command(yal_binary())
        .args(["config", "get", key])
        .env("YAL_ROOT", root)
        .output()
        .expect("yal config get runs");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 output");
    stdout
        .lines()
        .find_map(|line| match parse_line(line) {
            Line::Record(record) if record.kind() == "config" => {
                record.get("value").map(str::to_owned)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no value in the output of yal config get: {stdout}"))
}

/// Clicks the option of the open list whose text is `text`.
fn choose_option(window: &Window, text: &str) {
    let wanted = serde_json::to_string(text).expect("a string");
    let script = format!(
        "const o = [...document.querySelectorAll('[role=option]')]\
         .find((e) => e.textContent.trim() === {wanted}); if (o) o.click(); return !!o;"
    );
    let deadline = std::time::Instant::now() + WAIT;
    while std::time::Instant::now() < deadline {
        if window.execute(&script).ok().and_then(|v| v.as_bool()) == Some(true) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("no option {text:?}; {}", keep_evidence(window, "option"));
}

fn settings_in(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).only(&[])).expect("a Bench");
    let yal = yal_binary();
    let root = bench.dir().join("root");
    // Something to measure in the data directory; the cache stays empty.
    fs::create_dir_all(root.join("data")).expect("the data directory");
    fs::write(root.join("data/blob"), vec![1u8; 2_000_000]).expect("a file to measure");
    let driver = Driver::start(
        &bench,
        &[("YAL_BIN", yal.as_os_str()), ("YAL_ROOT", root.as_os_str())],
    )
    .expect("the WebDriver server");
    let window = driver.open(launcher_binary()).expect("the Launcher window");
    // The window follows the system's language, English in a Bench.
    let english = translations("en");
    let japanese = translations("ja");

    wait_for(&window, WAIT, "[data-testid=open-settings]:not([disabled])");
    click(&window, "[data-testid=open-settings]");
    wait_for(&window, WAIT, "[data-testid=settings]");

    for (name, path) in [
        ("config", root.join("config")),
        ("data", root.join("data")),
        ("cache", root.join("cache")),
        ("logs", root.join("state/logs")),
    ] {
        let row = format!("[data-testid=place-{name}]");
        wait_until(
            &window,
            &format!("{name}'s path"),
            &path.display().to_string(),
            |w| content_of(w, &format!("{row} [data-testid=place-path]")),
        );
        let state = if name == "data" { "measured" } else { "absent" };
        wait_until(&window, &format!("{name}'s state"), state, |w| {
            attribute_of(w, &row, "data-state")
        });
    }
    let size = content_of(&window, "[data-testid=place-data] [data-testid=place-size]")
        .unwrap_or_default();
    assert!(size.contains("MB"), "the data directory's size: {size:?}");

    // Japanese, chosen in General, is written through yal and shown at once.
    click(&window, "[data-testid=setting-language] .v-field");
    choose_option(
        &window,
        translated(&english, &["settings", "general", "languages", "ja"]),
    );
    wait_until(
        &window,
        "the dialog's title in Japanese",
        translated(&japanese, &["settings", "tabs", "general"]),
        |w| content_of(w, "[data-testid=tab-general]"),
    );
    wait_until(&window, "the page's language", "ja", |w| {
        attribute_of(w, "html", "lang")
    });
    assert_eq!(setting(&bench, &root, "general.language"), "ja");

    window.close().expect("the window closes");
    drop(driver);
    let teardown = bench.stop().expect("the Bench stops");
    assert!(teardown.left.is_empty(), "left behind: {:?}", teardown.left);
}

#[test]
fn the_settings_show_yals_places_and_change_the_language_in_an_x11_bench() {
    settings_in(Kind::X11);
}

#[test]
fn the_settings_show_yals_places_and_change_the_language_in_a_sway_bench() {
    settings_in(Kind::Sway);
}
