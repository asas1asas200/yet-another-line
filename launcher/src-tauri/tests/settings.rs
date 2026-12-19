//! The settings dialog of the real Launcher window with the real `ya-line`, in a Bench of each
//! kind: the places as `ya-line paths` reports them for the window's root, each measured; and a
//! language chosen in General written with `ya-line config set` and shown at once.
//!
//! Needs what `window.rs` needs; see `docs/bench.md`.

mod common;

use std::fs;
use std::path::Path;

use bench::webdriver::{Driver, Window};
use bench::{Bench, Kind, Options};
use common::{
    WAIT, attribute_of, click, click_found, content_of, launcher_binary, quiet_updates, translated,
    translations, wait_for, wait_until, ya_line_binary,
};
use ya_line::records::{Line, parse_line};

/// The value `ya-line config get` reports for a setting under `root`.
fn setting(bench: &Bench, root: &Path, key: &str) -> String {
    let output = bench
        .command(ya_line_binary())
        .args(["config", "get", key])
        .env("YA_LINE_ROOT", root)
        .output()
        .expect("ya-line config get runs");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 output");
    stdout
        .lines()
        .find_map(|line| match parse_line(line) {
            Line::Record(record) if record.kind() == "config" => {
                record.get("value").map(str::to_owned)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no value in the output of ya-line config get: {stdout}"))
}

/// Clicks the option of the open list whose text is `text`, as a person would.
fn choose_option(window: &Window, text: &str) {
    let wanted = serde_json::to_string(text).expect("a string");
    click_found(
        window,
        &format!("the option {text}"),
        &format!(
            "[...document.querySelectorAll('[role=option]')]\
             .find((e) => e.textContent.trim() === {wanted})"
        ),
    );
}

fn settings_in(kind: Kind) {
    let bench = Bench::start(&Options::new(kind).only(&[])).expect("a Bench");
    let ya_line = ya_line_binary();
    let root = bench.dir().join("root");
    // Something to measure in the data directory. The looks for a newer ya-line, which would keep a
    // note in the cache as the window opens, are switched off, which writes the configuration; the
    // cache and the logs stay empty.
    fs::create_dir_all(root.join("data")).expect("the data directory");
    fs::write(root.join("data/blob"), vec![1u8; 2_000_000]).expect("a file to measure");
    quiet_updates(&bench, &ya_line, &root);
    let driver = Driver::start(
        &bench,
        &[
            ("YA_LINE_BIN", ya_line.as_os_str()),
            ("YA_LINE_ROOT", root.as_os_str()),
        ],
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
        let state = if matches!(name, "data" | "config") {
            "measured"
        } else {
            "absent"
        };
        wait_until(&window, &format!("{name}'s state"), state, |w| {
            attribute_of(w, &row, "data-state")
        });
    }
    let size = content_of(&window, "[data-testid=place-data] [data-testid=place-size]")
        .unwrap_or_default();
    assert!(size.contains("MB"), "the data directory's size: {size:?}");

    // Japanese, chosen in General, is written through ya-line and shown at once.
    click(&window, "[data-testid=setting-language] .v-field");
    choose_option(
        &window,
        translated(&english, &["settings", "general", "languages", "ja"]),
    );
    // The field's own label, which differs in each of the three languages.
    wait_until(
        &window,
        "the language field's label in Japanese",
        translated(&japanese, &["settings", "general", "language"]),
        |w| content_of(w, "[data-testid=setting-language] .v-field label"),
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
fn the_settings_show_ya_lines_places_and_change_the_language_in_an_x11_bench() {
    settings_in(Kind::X11);
}

#[test]
fn the_settings_show_ya_lines_places_and_change_the_language_in_a_sway_bench() {
    settings_in(Kind::Sway);
}
