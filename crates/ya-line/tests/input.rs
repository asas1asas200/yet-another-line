//! Input methods, with the Stand-in on the Managed runtime, a Bench each: fcitx5 in both Bench kinds
//! and ibus with its panel on X11, each started by the test on the Bench's display, and ya-line
//! launched as from a desktop whose own `XMODIFIERS` names no input method. What no window manager
//! has a say in is looked at in an X11 Bench alone:
//!
//! - With no input method, `ya-line input` says none, Doctor says none runs, and Wine keeps the
//!   desktop's own `XMODIFIERS`; with none named in the settings, Wine gets `@im=none` although
//!   fcitx5 runs.
//! - fcitx5 running without its XIM frontend is found by its process on the display, and Doctor's
//!   XIM check fails.
//! - With fcitx5 or ibus running, `ya-line input` names it, its XIM server answers, and Doctor's
//!   checks pass; the input step of Provisioning wrote over-the-spot into the Prefix.
//! - Typed in pinyin into the Stand-in's text field, `nihao` and a space commit 你好, which the
//!   Stand-in reads back; while the input method composes, its window, the candidates, shows next
//!   to the text field.
//! - The application's Wine processes have `XMODIFIERS` naming the input method's XIM server; the
//!   Supervisor, which ya-line starts on the Host, keeps the desktop's own.
//! - Named in the settings, the root style reaches the Prefix and text still commits.
//! - ibus started without `--xim` fails Doctor's ibus check.
//! - Wine bug 60447, an input method that stops answering once an application's first window has
//!   closed: the Stand-in opens a first window and closes it before its main window, as an
//!   application that shows a login window first does, and text typed into the main window still
//!   commits, with the candidate window beside it: the pinned Runtime does not show the bug.
//! - With the application in a locale the Bench lacks, which ya-line compiled into its data folder,
//!   text still commits.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`). Needs the built
//! Stand-in, the pinned Runtime's archive, and fcitx5 and ibus with their pinyin engines (the check
//! container has them).

use crate::common;

use std::process::{Child, Stdio};
use std::time::Duration;

use bench::{Bench, Kind};
use common::fixture::{Fixture, get};
use common::stand_in::eventually;

/// fcitx5's profile: the keyboard's layout first, then pinyin, which `fcitx5-remote -o` turns on.
const FCITX5_PROFILE: &str = "[Groups/0]
Name=Default
Default Layout=us
DefaultIM=pinyin

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=pinyin
Layout=

[GroupOrder]
0=Default
";

/// fcitx5's own configuration: no popup naming the input method as it is turned on, which would
/// show in the same window as its candidates.
const FCITX5_CONFIG: &str = "[Behavior]
ShowInputMethodInformation=False
";

/// What pinyin makes of `nihao` and a space.
const NIHAO: &str = "你好";

/// The `XMODIFIERS` of the desktop ya-line is launched from in this test: one that names no input
/// method, so that what Wine gets can only be ya-line's, and what the Supervisor keeps the
/// desktop's.
const DESKTOP_XMODIFIERS: &str = "@im=desktop";

/// Starts fcitx5 on the Bench's display, with or without its XIM frontend.
fn start_fcitx5(bench: &Bench, xim: bool) -> Child {
    let dir = bench.home().join(".config/fcitx5");
    std::fs::create_dir_all(&dir).expect("fcitx5's configuration directory");
    std::fs::write(dir.join("profile"), FCITX5_PROFILE).expect("fcitx5's profile");
    std::fs::write(dir.join("config"), FCITX5_CONFIG).expect("fcitx5's configuration");
    let mut command = bench.command("fcitx5");
    command.arg("--replace");
    if !xim {
        command.args(["--disable", "xim"]);
    }
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("fcitx5 starts")
}

/// Starts ibus-daemon on the Bench's display, with or without its XIM server, with its own panel,
/// which shows the candidates.
fn start_ibus(bench: &Bench, xim: bool) -> Child {
    let mut command = bench.command("ibus-daemon");
    command.arg("--replace");
    if xim {
        command.arg("--xim");
    }
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("ibus-daemon starts")
}

/// Starts fcitx5 as a desktop does, and waits until its XIM server answers.
fn answering_fcitx5(f: &Fixture) -> Child {
    let fcitx5 = start_fcitx5(&f.bench, true);
    input_when(f, "fcitx5's XIM server to answer", |r| {
        get(r, "xim") == "yes"
    });
    fcitx5
}

/// Ends an input method the test started, and waits until ya-line finds none.
fn stop(f: &Fixture, mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
    eventually("the input method to be gone", || {
        let run = f.ya_line(&["input"]);
        (get(run.first("input"), "found") == "none").then_some(())
    });
}

/// `ya-line input`'s record, once `ready` holds for it.
fn input_when(
    f: &Fixture,
    what: &str,
    ready: impl Fn(&ya_line::records::Record) -> bool,
) -> String {
    eventually(what, || {
        let run = f.ya_line(&["input"]);
        ready(run.first("input")).then_some(run.stdout)
    })
}

/// Starts a Session as a desktop whose own `XMODIFIERS` is [`DESKTOP_XMODIFIERS`] would, and waits
/// for the main window.
fn start(f: &Fixture) {
    let mut command = f.command(&["start"]);
    command.env("XMODIFIERS", DESKTOP_XMODIFIERS);
    let run = common::stand_in::finish(command, Duration::from_secs(300));
    assert!(run.status.success(), "{}", run.stdout);
    f.main_until("shown");
}

/// What Doctor finds of each of `codes`, as `result`.
fn doctor_results<const N: usize>(f: &Fixture, codes: [&str; N]) -> [String; N] {
    let doctor = f.ya_line(&["doctor"]);
    let checks = doctor.of_kind("check");
    codes.map(|code| {
        checks
            .iter()
            .find(|r| get(r, "code") == code)
            .map(|r| get(r, "result").to_owned())
            .unwrap_or_default()
    })
}

/// The Stand-in's text field, `[left, top, right, bottom]` on the screen.
fn edit_rect(f: &Fixture) -> [i64; 4] {
    let rect = f.ask("edit-rect")["edit"].clone();
    let edge = |i: usize| rect[i].as_i64().expect("an edge");
    [edge(0), edge(1), edge(2), edge(3)]
}

fn xdotool(bench: &Bench, args: &[&str]) {
    let out = bench
        .command("xdotool")
        .args(args)
        .output()
        .expect("xdotool runs");
    assert!(out.status.success(), "{out:?}");
}

/// The pid of a member of the Session whose image is the Stand-in's main program.
fn stand_in_pid(f: &Fixture) -> u32 {
    eventually("the Stand-in's process", || {
        f.members().into_iter().find(|pid| {
            ya_line::procs::image(*pid)
                .is_some_and(|image| image.eq_ignore_ascii_case("stand-in.exe"))
        })
    })
}

fn environ(pid: u32) -> Vec<String> {
    std::fs::read(format!("/proc/{pid}/environ"))
        .unwrap_or_default()
        .split(|b| *b == 0)
        .map(|entry| String::from_utf8_lossy(entry).into_owned())
        .collect()
}

/// The `XMODIFIERS` of the Stand-in's process, if it has one.
fn wine_xmodifiers(f: &Fixture) -> Option<String> {
    environ(stand_in_pid(f))
        .into_iter()
        .find_map(|e| e.strip_prefix("XMODIFIERS=").map(str::to_owned))
}

/// The input style the Prefix holds.
fn input_style(f: &Fixture) -> String {
    let user = std::fs::read_to_string(f.prefix().join("user.reg")).expect("user.reg");
    user.lines()
        .find_map(|line| line.strip_prefix("\"InputStyle\"="))
        .unwrap_or_default()
        .trim_matches('"')
        .to_owned()
}

/// Polls `check` until it gives a value or `limit` has passed.
fn within<T>(limit: Duration, mut check: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = std::time::Instant::now() + limit;
    loop {
        if let Some(value) = check() {
            return Some(value);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// What typing `nihao` and a space came to.
struct Typed {
    /// What the text field held then.
    text: String,
    /// Whether a window of the input method's showed while it composed, and if so whether one lay
    /// next to the text field.
    candidates: Option<bool>,
}

/// Whether `window` is one of an input method's own: fcitx5's and ibus's panels name themselves
/// in their class.
fn of_an_input_method(window: &bench::x11::XWindow) -> bool {
    window
        .class
        .as_deref()
        .is_some_and(|c| c.to_lowercase().contains("fcitx") || c.to_lowercase().contains("ibus"))
}

/// What the Stand-in's text field holds.
fn text(f: &Fixture) -> String {
    f.ask("state")["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Types `nihao` and a space into the Stand-in's text field, the input method turned on by
/// `turn_on`, which says whether it did, and says what came of it, waiting a few seconds at most
/// for each part.
fn type_nihao(f: &Fixture, turn_on: impl Fn() -> bool) -> Typed {
    let rect = edit_rect(f);
    let (x, y) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    xdotool(
        &f.bench,
        &["mousemove", &x.to_string(), &y.to_string(), "click", "1"],
    );
    // An input method that has not taken the text field yet, as Wine gives it the keyboard once the
    // window has the focus, and one whose engine is still starting, let the keys through to the
    // field: it is turned on and they are typed again until it composes them.
    let candidates = eventually("the input method to take the keys", || {
        if !turn_on() {
            return None;
        }
        f.ask("set-text");
        xdotool(&f.bench, &["type", "--delay", "120", "nihao"]);
        // The input method's own window, shown while it composes: its candidates.
        let shown = within(Duration::from_secs(10), || {
            let shown: Vec<_> = f
                .bench
                .x11_windows()
                .ok()?
                .into_iter()
                .filter(|w| w.viewable && w.override_redirect && of_an_input_method(w))
                .collect();
            (!shown.is_empty() || !text(f).is_empty()).then_some(shown)
        });
        if !text(f).is_empty() {
            xdotool(&f.bench, &["key", "Escape"]);
            return None;
        }
        Some(shown)
    })
    .map(|shown| {
        eprintln!("the text field {rect:?}, the input method's windows {shown:?}");
        // Next to the field, or as much above it as sway's title bar: under load, the input
        // method can place its window from where the application's window was before the title
        // bar moved it down, 24 pixels higher than otherwise (2026-12-19). A window at
        // the application window's corner, as Wine bug 60447 puts it, stays out.
        shown.iter().any(|w| {
            let (wx, wy) = (i64::from(w.x), i64::from(w.y));
            wx >= rect[0] - 40 && wx <= rect[2] && wy >= rect[1] - 30 && wy <= rect[3] + 80
        })
    });
    xdotool(&f.bench, &["key", "space"]);
    let text = within(Duration::from_secs(10), || {
        Some(text(f)).filter(|text| !text.is_empty())
    })
    .unwrap_or_default();
    Typed { text, candidates }
}

/// Turns fcitx5's pinyin on for the focused text field; whether it came on within a few seconds.
fn fcitx5_on(f: &Fixture) -> bool {
    within(Duration::from_secs(10), || {
        let _ = f.bench.command("fcitx5-remote").arg("-o").output();
        let state = f.bench.command("fcitx5-remote").output().ok()?;
        (String::from_utf8_lossy(&state.stdout).trim() == "2").then_some(())
    })
    .is_some()
}

/// Turns ibus's pinyin on for every text field; whether it came on within a few seconds. Not once
/// for good as ibus starts: its panel turns on the first engine it knows, the keyboard's own
/// layout, as it comes up, maybe after pinyin was asked for. `ibus engine NAME` can end with 1
/// although it took the engine: what `ibus engine` says afterwards decides.
fn ibus_on(f: &Fixture) -> bool {
    within(Duration::from_secs(10), || {
        let ibus = |args: &[&str]| f.bench.command("ibus").args(args).output();
        let _ = ibus(&["engine", "libpinyin"]);
        let out = ibus(&["engine"]).ok()?;
        (String::from_utf8_lossy(&out.stdout).trim() == "libpinyin").then_some(())
    })
    .is_some()
}

#[test]
fn with_no_input_method_or_none_named_wine_opens_none() {
    let f = Fixture::prepared(Kind::X11);

    // No input method: none, and Doctor says none runs; Wine gets the desktop's own XMODIFIERS.
    let none = f.succeed(&["input"]);
    let record = none.first("input");
    assert_eq!(get(record, "found"), "none", "{}", none.stdout);
    assert_eq!(get(record, "method"), "none", "{}", none.stdout);
    assert_eq!(get(record, "xim"), "none", "{}", none.stdout);
    assert_eq!(get(record, "style"), "over-the-spot", "{}", none.stdout);
    assert_eq!(
        doctor_results(&f, ["host/input-method", "host/xim"]),
        ["failed", "skipped"]
    );
    start(&f);
    assert_eq!(wine_xmodifiers(&f).as_deref(), Some(DESKTOP_XMODIFIERS));
    f.succeed(&["stop"]);

    // None, named: Wine opens no input method, whatever runs and the desktop's XMODIFIERS says.
    let fcitx5 = answering_fcitx5(&f);
    f.succeed(&["config", "set", "input.method", "none"]);
    start(&f);
    assert_eq!(wine_xmodifiers(&f).as_deref(), Some("@im=none"));
    f.succeed(&["stop"]);
    stop(&f, fcitx5);
    f.bench.stop().expect("the Bench stops");
}

fn fcitx5_composes_beside_the_text(kind: Kind) {
    let f = Fixture::prepared(kind);

    // Without its XIM frontend: found by its process, and its XIM server does not answer.
    let fcitx5 = start_fcitx5(&f.bench, false);
    input_when(&f, "fcitx5's process to be found", |r| {
        get(r, "found") == "fcitx5" && get(r, "xim") == "no"
    });
    assert_eq!(
        doctor_results(&f, ["host/input-method", "host/xim"]),
        ["passed", "failed"]
    );
    stop(&f, fcitx5);

    // As a desktop starts it.
    let fcitx5 = start_fcitx5(&f.bench, true);
    let found = input_when(&f, "fcitx5's XIM server to answer", |r| {
        get(r, "xim") == "yes"
    });
    assert!(found.contains("found=fcitx5 method=fcitx5"), "{found}");
    assert!(found.contains("style=over-the-spot"), "{found}");
    assert_eq!(
        doctor_results(&f, ["host/input-method", "host/xim", "host/ibus-xim"]),
        ["passed", "passed", "skipped"]
    );

    start(&f);
    assert_eq!(
        input_style(&f),
        "overthespot",
        "the input style in the Prefix"
    );
    assert!(
        f.log()
            .contains("event=input found=fcitx5 method=fcitx5 detected=yes style=over-the-spot"),
        "{}",
        f.log()
    );
    // Wine's processes get ya-line's variable; the Supervisor keeps the desktop's own.
    assert_eq!(wine_xmodifiers(&f).as_deref(), Some("@im=fcitx"));
    let supervisor = environ(f.supervisor_pid());
    let expected = format!("XMODIFIERS={DESKTOP_XMODIFIERS}");
    assert!(
        supervisor.contains(&expected),
        "the Supervisor does not have the desktop's XMODIFIERS"
    );

    // Typed in pinyin: committed, read back, the candidates next to the text field.
    let typed = type_nihao(&f, || fcitx5_on(&f));
    assert_eq!(typed.text, NIHAO, "what the text field holds");
    assert_eq!(
        typed.candidates,
        Some(true),
        "fcitx5's candidates next to the text field"
    );
    f.succeed(&["stop"]);
    stop(&f, fcitx5);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn fcitx5_composes_beside_the_text_in_an_x11_bench() {
    fcitx5_composes_beside_the_text(Kind::X11);
}

#[test]
fn fcitx5_composes_beside_the_text_in_a_sway_bench() {
    fcitx5_composes_beside_the_text(Kind::Sway);
}

#[test]
fn text_commits_in_the_root_style() {
    let f = Fixture::prepared(Kind::X11);
    f.succeed(&["config", "set", "input.style", "root"]);
    let fcitx5 = answering_fcitx5(&f);
    start(&f);
    assert_eq!(input_style(&f), "root", "the input style in the Prefix");
    let typed = type_nihao(&f, || fcitx5_on(&f));
    assert_eq!(typed.text, NIHAO, "what the text field holds");
    f.succeed(&["stop"]);
    stop(&f, fcitx5);
    f.bench.stop().expect("the Bench stops");
}

/// ibus, on X11: without its XIM server Doctor says so; with it, it composes as fcitx5 does.
#[test]
fn ibus_composes_beside_the_text_in_an_x11_bench() {
    let f = Fixture::prepared(Kind::X11);
    let ibus = start_ibus(&f.bench, false);
    input_when(&f, "ibus to be found", |r| get(r, "found") == "ibus");
    assert_eq!(doctor_results(&f, ["host/ibus-xim"]), ["failed"]);
    stop(&f, ibus);

    let ibus = start_ibus(&f.bench, true);
    input_when(&f, "ibus's XIM server to answer", |r| {
        get(r, "found") == "ibus" && get(r, "xim") == "yes"
    });
    assert_eq!(
        doctor_results(&f, ["host/ibus-xim", "host/xim"]),
        ["passed", "passed"]
    );
    start(&f);
    assert_eq!(wine_xmodifiers(&f).as_deref(), Some("@im=ibus"));
    let typed = type_nihao(&f, || ibus_on(&f));
    assert_eq!(typed.text, NIHAO, "what the text field holds");
    assert_eq!(
        typed.candidates,
        Some(true),
        "ibus's candidates next to the text field"
    );
    f.succeed(&["stop"]);
    stop(&f, ibus);
    f.bench.stop().expect("the Bench stops");
}

/// Wine bug 60447: a first window opened and closed before the main window.
fn text_commits_after_a_first_window_closed(kind: Kind) {
    let f = Fixture::prepared(kind);
    f.next_start("login-first");
    let fcitx5 = answering_fcitx5(&f);
    start(&f);
    let typed = type_nihao(&f, || fcitx5_on(&f));
    assert_eq!(typed.text, NIHAO, "what the text field holds");
    assert_eq!(
        typed.candidates,
        Some(true),
        "fcitx5's candidates next to the text field"
    );
    f.succeed(&["stop"]);
    stop(&f, fcitx5);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn text_commits_after_a_first_window_closed_in_an_x11_bench() {
    text_commits_after_a_first_window_closed(Kind::X11);
}

#[test]
fn text_commits_after_a_first_window_closed_in_a_sway_bench() {
    text_commits_after_a_first_window_closed(Kind::Sway);
}

/// Text typed through fcitx5 commits with the application in the locale its settings name, one
/// the Bench lacks, which ya-line compiled into its data folder and names in `LOCPATH`:
/// Xlib supports the locale, and Wine opens the input method in it.
#[test]
fn text_commits_in_a_locale_ya_line_compiled() {
    const LOCALE: &str = "zh_CN.UTF-8";
    let f = Fixture::prepared(Kind::X11);
    let lacks = {
        let out = f
            .bench
            .command("locale")
            .arg("charmap")
            .env("LC_ALL", LOCALE)
            .output()
            .expect("locale runs");
        String::from_utf8_lossy(&out.stdout).trim() != "UTF-8"
    };
    f.succeed(&["config", "set", "environment.default.locale", LOCALE]);
    let fcitx5 = answering_fcitx5(&f);
    start(&f);
    let pid = stand_in_pid(&f);
    let var = |name: &str| {
        let prefix = format!("{name}=");
        environ(pid)
            .into_iter()
            .find_map(|e| e.strip_prefix(&prefix).map(str::to_owned))
    };
    assert_eq!(var("LC_ALL").as_deref(), Some(LOCALE));
    assert_eq!(wine_xmodifiers(&f).as_deref(), Some("@im=fcitx"));
    if lacks {
        let compiled = f.root.join("data/locales");
        assert_eq!(var("LOCPATH").as_deref(), compiled.to_str());
    }
    let typed = type_nihao(&f, || fcitx5_on(&f));
    assert_eq!(typed.text, NIHAO, "what the text field holds in {LOCALE}");
    assert_eq!(
        typed.candidates,
        Some(true),
        "fcitx5's candidates next to the text field in {LOCALE}"
    );
    f.succeed(&["stop"]);
    stop(&f, fcitx5);
    f.bench.stop().expect("the Bench stops");
}
