//! The installation guide in the real window (ticket 37, `docs/launcher.md`), through
//! `tauri-driver` in an X11 Bench with the Stand-in: on a first start the window shows the guide,
//! and I understand and Next alone, page after page, install the Stand-in, the font the Host lacks
//! downloaded as a step of its own, and start it; a window closed on the fourth page opens on it
//! again; once started, the main view shows, and the guide's place says done.
//!
//! Needs `tauri-driver`, WebKitWebDriver and Xvfb, the built Stand-in, the pinned Runtime's
//! archive and the fonts ya-line offers among the test assets (`scripts/fetch-test-assets`), and
//! the check container's fonts, which have none for Thai.

mod common;

use std::time::{Duration, Instant};

use bench::webdriver::{Driver, Window};
use bench::{Bench, Kind, Options};
use common::{
    WAIT, attribute_of, click, launcher_binary, serve_stand_in, wait_for, wait_until, wait_within,
    ya_line_binary,
};

/// How long the installation may take.
const LONG: Duration = Duration::from_secs(300);

/// The page the guide shows, by its name.
fn page_of(window: &Window) -> Option<String> {
    attribute_of(window, "[data-testid=guide]", "data-page")
}

/// Presses `css` on the page `from` until the guide shows `to`. On a busy machine a page's content
/// can arrive after the button looked steady and move it, and the press then lands beside the
/// button and presses nothing, as in ticket 49. These buttons change the page at once, so the
/// button is pressed again only while the page is still `from` some seconds after a press.
fn press_to(window: &Window, css: &str, from: &str, to: &str) {
    let what = format!("the page after {from}");
    let deadline = Instant::now() + WAIT;
    loop {
        click(window, css);
        let again = Instant::now() + Duration::from_secs(5);
        while Instant::now() < again {
            let page = page_of(window);
            if page.as_deref() == Some(to) {
                return;
            }
            if page.as_deref() != Some(from) {
                wait_until(window, &what, to, page_of);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if Instant::now() > deadline {
            wait_within(window, Duration::from_secs(1), &what, to, page_of);
            return;
        }
        eprintln!("{what}: still {from} after a press; pressing again");
    }
}

/// Waits until `ya-line config get KEY` under `root` reports `want`: the window shows a page as
/// it asks for the step to be written, so the write may land a moment after the page shows.
fn wait_setting(bench: &Bench, root: &std::path::Path, key: &str, want: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        let seen = setting(bench, root, key);
        if seen == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{key}: wanted {want:?}, last saw {seen:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What `ya-line config get KEY` reports under `root`.
fn setting(bench: &Bench, root: &std::path::Path, key: &str) -> String {
    let output = bench
        .command(ya_line_binary())
        .args(["config", "get", key])
        .env("YA_LINE_ROOT", root)
        .output()
        .expect("ya-line config get runs");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.lines()
        .find_map(|line| match ya_line::records::parse_line(line) {
            ya_line::records::Line::Record(record) if record.kind() == "config" => {
                record.get("value").map(str::to_owned)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no value of {key}: {text}"))
}

#[test]
fn next_alone_installs_and_starts_the_stand_in_and_a_closed_window_opens_on_its_page() {
    let bench = Bench::start(&Options::new(Kind::X11)).expect("a Bench");
    let ya_line = ya_line_binary();
    let root = serve_stand_in(&bench, &ya_line);
    // A first run: the notice not acknowledged yet, and nothing of the guide kept.
    let unset = bench
        .command(&ya_line)
        .args(["config", "set", "notice.acknowledged", "0"])
        .env("YA_LINE_ROOT", &root)
        .output()
        .expect("ya-line config set runs");
    assert!(unset.status.success(), "{unset:?}");
    let driver = Driver::start(
        &bench,
        &[
            ("YA_LINE_BIN", ya_line.as_os_str()),
            ("YA_LINE_ROOT", root.as_os_str()),
        ],
    )
    .expect("tauri-driver starts");

    let window = driver.open(launcher_binary()).expect("the window opens");
    wait_until(&window, "the guide's first page", "welcome", page_of);
    assert!(
        window.find("[data-testid=action-primary]").is_none(),
        "the main view's Install shows beside the guide"
    );
    click(&window, "[data-testid=notice-acknowledge]");
    wait_until(&window, "Your computer", "computer", page_of);
    for (from, to) in [("computer", "languages"), ("languages", "typing")] {
        press_to(&window, "[data-testid=guide-next]", from, to);
    }
    wait_setting(&bench, &root, "guide.step", "typing");

    // Closed on the fourth page, the window opens on it again.
    window.close().expect("the window closes");
    let window = driver
        .open(launcher_binary())
        .expect("the window opens again");
    wait_until(
        &window,
        "the page the window was closed on",
        "typing",
        page_of,
    );

    for (from, to) in [
        ("typing", "display"),
        ("display", "folders"),
        ("folders", "login"),
    ] {
        press_to(&window, "[data-testid=guide-next]", from, to);
    }
    press_to(&window, "[data-testid=guide-install]", "login", "install");
    // The font the Host lacks is downloaded as a step of its own.
    wait_for(
        &window,
        LONG,
        "[data-testid=step][data-step=font-downloads][data-state=applied]",
    );
    wait_within(&window, LONG, "Done", "finish", page_of);
    click(&window, "[data-testid=guide-start]");
    wait_within(
        &window,
        LONG,
        "the main view's Show once the Stand-in runs",
        "show",
        |w| attribute_of(w, "[data-testid=action-primary]", "data-action"),
    );
    assert!(window.find("[data-testid=guide]").is_none());
    wait_setting(&bench, &root, "guide.step", "done");

    let stopped = bench
        .command(&ya_line)
        .arg("stop")
        .env("YA_LINE_ROOT", &root)
        .output()
        .expect("ya-line stop runs");
    assert!(stopped.status.success(), "{stopped:?}");
    window.close().expect("the window closes");
    drop(driver);
    let teardown = bench.stop().expect("the Bench stops");
    assert!(
        teardown.left.is_empty(),
        "left running: {:?}",
        teardown.left
    );
}
