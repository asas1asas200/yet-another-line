//! Display scale (ticket 24), with the Stand-in on the Managed runtime:
//!
//! - In an X11 Bench whose X server declares 192 DPI, Automatic guesses 200 percent from it;
//!   Provisioning sets the Prefix's DPI, and the Stand-in sees 192. With `Xft.dpi` of 144 in the
//!   display's resources, the desktop's declared DPI comes first: 150 percent. A percentage the
//!   settings name, 300, reaches the Stand-in as its DPI; that each of the others has its DPI and
//!   is read from the settings is a unit test of `src/scale.rs`, as the way from the setting to the
//!   Stand-in is the same for each. Doctor reports the scale as information.
//! - In the sway Bench with an output scale of 2, sway enlarges XWayland windows itself, so
//!   Automatic stays at 100 percent and the Stand-in sees 96.
//! - In the sway Bench without a scale, whose headless output reports no physical size, nothing
//!   can be told: Automatic is 100 percent, `ya-line scale` says the guess came from nothing, and
//!   Doctor says the scale could not be detected.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`): the tests read
//! the scale ya-line guesses, Doctor's finding and the DPI the Stand-in is given, which the scale
//! step of every Provisioning sets, and nothing a first install leaves. The template is made in a
//! Bench of the X server's default DPI and the copy's first Provisioning gives it the Bench's own,
//! as `tests/prepared.rs` holds for an X11 Bench of 192 DPI.
//!
//! Needs the built Stand-in, the pinned Runtime's archive, and xrdb (the check container has it).

mod common;

use std::io::Write as _;
use std::process::Stdio;

use bench::{Kind, Options};
use common::fixture::{Fixture, get};
use ya_line::scale::log_pixels;

/// `ya-line scale`'s record: the scale in use, the guess, its DPI and where it came from.
fn scale(f: &Fixture) -> (String, String, String, String) {
    let run = f.succeed(&["scale"]);
    let record = run.first("scale");
    (
        get(record, "percent").to_owned(),
        get(record, "guess").to_owned(),
        get(record, "guess.dpi").to_owned(),
        get(record, "guess.source").to_owned(),
    )
}

/// Doctor's `host/scale` finding, information only: its result and its text.
fn doctor_scale(f: &Fixture) -> (String, String) {
    let run = f.ya_line(&["doctor"]);
    let record = run
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "host/scale")
        .expect("a host/scale finding");
    assert_eq!(get(record, "severity"), "info", "{}", run.stdout);
    (
        get(record, "result").to_owned(),
        get(record, "finding").to_owned(),
    )
}

/// The DPI the Stand-in sees in a Session started now.
fn stand_in_dpi(f: &Fixture) -> u64 {
    f.succeed(&["start"]);
    f.main_until("shown");
    let dpi = f.ask("dpi")["dpi"].as_u64().expect("a DPI");
    f.succeed(&["stop"]);
    dpi
}

#[test]
fn the_scale_in_an_x11_bench_whose_x_server_declares_its_dpi() {
    // A copy of the prepared Environment, made at the X server's default DPI: its first
    // Provisioning sets the DPI of this Bench, as each Provisioning sets the one the scale calls
    // for, and nothing here reads what a first install leaves.
    let f = Fixture::prepared_with_options(&Options::new(Kind::X11).dpi(192));
    assert_eq!(
        scale(&f),
        ("200".into(), "200".into(), "192".into(), "screen".into())
    );
    let (result, text) = doctor_scale(&f);
    assert_eq!(result, "passed", "{text}");
    assert!(text.contains("200%"), "{text}");
    assert_eq!(stand_in_dpi(&f), 192);

    // The desktop's declared DPI comes first.
    let mut xrdb = f
        .bench
        .command("xrdb")
        .arg("-merge")
        .stdin(Stdio::piped())
        .spawn()
        .expect("xrdb runs");
    xrdb.stdin
        .take()
        .expect("its input")
        .write_all(b"Xft.dpi: 144\n")
        .expect("written");
    assert!(xrdb.wait().expect("xrdb ends").success());
    assert_eq!(
        scale(&f),
        ("150".into(), "150".into(), "144".into(), "xft-dpi".into())
    );
    assert_eq!(stand_in_dpi(&f), 144);

    // A percentage the settings name, the largest.
    f.succeed(&["config", "set", "display.scale", "300"]);
    let (in_use, guess, _, _) = scale(&f);
    assert_eq!((in_use.as_str(), guess.as_str()), ("300", "150"));
    assert_eq!(stand_in_dpi(&f), u64::from(log_pixels(300)));
    let (result, text) = doctor_scale(&f);
    assert_eq!(result, "passed", "{text}");
    assert!(text.contains("300%, as display.scale says"), "{text}");
    f.succeed(&["config", "set", "display.scale", "auto"]);
    f.bench.stop().expect("the Bench stops");
}

#[test]
fn the_scale_in_a_sway_bench_with_and_without_an_output_scale() {
    // Each Fixture is a copy of the prepared Environment, made ready by Provisioning, which sets
    // the DPI the scale calls for; nothing here reads what a first install leaves.
    //
    // sway enlarges XWayland windows by the output's scale: not a second time.
    let f =
        Fixture::prepared_with_options(&Options::new(Kind::Sway).compositor(&["output * scale 2"]));
    let (in_use, guess, dpi, source) = scale(&f);
    assert_eq!((in_use.as_str(), guess.as_str()), ("100", "100"));
    assert_eq!((dpi.as_str(), source.as_str()), ("", "compositor"));
    assert_eq!(stand_in_dpi(&f), 96);
    f.bench.stop().expect("the Bench stops");

    // A headless output reports no physical size: nothing to tell.
    let f = Fixture::prepared(Kind::Sway);
    let (in_use, _, _, source) = scale(&f);
    assert_eq!((in_use.as_str(), source.as_str()), ("100", "none"));
    let (result, text) = doctor_scale(&f);
    assert_eq!(result, "unknown", "{text}");
    assert_eq!(stand_in_dpi(&f), 96);
    f.bench.stop().expect("the Bench stops");
}
