//! Fonts, with the Stand-in on the Managed runtime in an X11 Bench, whose programs see the fonts
//! the tests know and no other (`known_fonts_alone` in `common/fixture.rs`): Noto CJK, DejaVu, the
//! colour emoji font Noto Color Emoji, the monochrome emoji font Symbola, and no font for Thai.
//!
//! - Before Provisioning, `ya-line fonts` and Doctor say Thai has no font, and which font shows the
//!   other languages and emoji.
//! - A Session's Provisioning writes ya-line's font configuration, which names one directory, of
//!   links to the fonts Wine is shown, and the replacements; the Stand-in's process gets the
//!   configuration, sees no colour font and no family without outline metrics, and draws Chinese,
//!   Japanese, Korean and emoji with no missing-glyph shape, Thai with nothing else.
//! - The Host's own programs still see the colour emoji font.
//! - The user's own fontconfig settings accept the colour font: Wine is still not shown it.
//! - A Thai font put among the Host's fonts, Provisioning again: Thai gets its replacement and
//!   draws; taken away again, the replacement goes.
//! - `ya-line fonts download` fetches the pinned Thai font from the Bench's server into the
//!   Environment, checked against its checksum, and nothing lands among the Host's fonts; the next
//!   Session draws Thai with it.
//! - Without ya-line's configuration, Wine sees the colour emoji font, and Windows gives no outline
//!   metrics for it: what crashes a Qt application. Wine keeps it registered, by a name the fonts
//!   step knows it by, and the next Provisioning has Wine forget it; but not with a fontconfig that
//!   shows Wine the Host's fonts whatever the configuration, as Ubuntu 22.04's does.
//! - Installing downloads Noto Sans Thai, the one font the Host's fonts leave to download, from
//!   the Bench's server, checked against its checksum, and the fonts step names it in the same run;
//!   an Environment made ready before asks for nothing again. With `fonts.download` off, nothing is
//!   asked of a server, which a unit test of `src/provision.rs` proves. The tests of the Host's
//!   fonts and of `ya-line fonts download` switch it off; the first finds Thai drawn with no font
//!   after the first Provisioning, as it would not be had the setting been passed over.
//! - With Symbola hidden by the user's own settings, the colour emoji font is the Host's only emoji
//!   font, and ya-line keeps it from Wine: emoji are covered by none, and ya-line offers Noto
//!   Emoji. Downloaded from the Bench's server, it stands in for Windows' emoji and symbol fonts,
//!   and the Stand-in draws its emoji with it.
//!
//! - The colour emoji font, downloaded and readied, is shown to Wine on the recommended
//!   Runtime, which draws it: it stands in for Windows' emoji font, the monochrome one for the
//!   symbol font, which emoji the colour one lacks fall back to. On the first patched revision,
//!   which does not draw it, Wine is not shown it again, and `ya-line fonts` says so.
//!
//! Needs the built Stand-in, the pinned Runtime's archive, and Noto Sans Thai, Noto Emoji and
//! Twemoji Mozilla among the test assets (`scripts/fetch-test-assets`), and the fonts named above on
//! the Host, as the check container has them.

use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use bench::{Fake, Kind};
use common::fixture::{Fixture, get};
use common::stand_in::{assets, finish};
use common::write_program;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ya_line::paths::Paths;
use ya_line::registry::{Hive, Value::Text};
use ya_line::runtime::Choice;
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

/// The Thai text the Stand-in draws, a character at a time.
const THAI_CHARACTERS: u64 = 7;

/// The families the Host's own programs see for `pattern`.
fn host_families(f: &Fixture, pattern: &str) -> Vec<String> {
    let out = f
        .bench
        .command("fc-list")
        .args([pattern, "family"])
        .output()
        .expect("fc-list runs");
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .flat_map(|line| line.split(','))
        .map(|family| family.trim().to_owned())
        .filter(|family| !family.is_empty())
        .collect()
}

/// `ya-line fonts`: for each language, whether it is covered and by what.
fn fonts(f: &Fixture) -> BTreeMap<String, (String, String)> {
    let run = f.succeed(&["fonts"]);
    run.of_kind("font")
        .into_iter()
        .map(|r| {
            (
                get(r, "language").to_owned(),
                (get(r, "covered").to_owned(), get(r, "family").to_owned()),
            )
        })
        .collect()
}

/// Doctor's `host/fonts` findings, by the text each starts with: the language's name.
fn doctor_fonts(f: &Fixture) -> Vec<(String, String)> {
    let run = f.ya_line(&["doctor"]);
    run.of_kind("check")
        .into_iter()
        .filter(|r| get(r, "code") == "host/fonts")
        .map(|r| (get(r, "result").to_owned(), get(r, "finding").to_owned()))
        .collect()
}

/// The files the links to the fonts Wine is shown lead to.
fn linked(f: &Fixture) -> Vec<PathBuf> {
    let links = ya_line::fonts::wine_fonts(&environment(f));
    let mut targets = Vec::new();
    for folder in fs::read_dir(&links).expect("the directory of links") {
        for link in fs::read_dir(folder.expect("a folder").path()).expect("a folder of links") {
            targets.push(fs::read_link(link.expect("a link").path()).expect("a link's target"));
        }
    }
    targets
}

/// The Environment's directory.
fn environment(f: &Fixture) -> PathBuf {
    f.prefix().parent().expect("an Environment").to_owned()
}

/// The values of the Prefix's font replacements.
fn replacements(f: &Fixture) -> BTreeMap<String, String> {
    let user = fs::read_to_string(f.prefix().join("user.reg")).expect("user.reg");
    let mut values = BTreeMap::new();
    let mut inside = false;
    for line in user.lines() {
        if line.starts_with('[') {
            inside = line.starts_with(r"[Software\\Wine\\Fonts\\Replacements]");
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((name, data)) = line.split_once("\"=\"") {
            values.insert(
                name.trim_start_matches('"').to_owned(),
                data.trim_end_matches('"').to_owned(),
            );
        }
    }
    values
}

/// The pid of a member of the Session whose image is the Stand-in's main program.
fn stand_in_pid(f: &Fixture) -> u32 {
    common::stand_in::eventually("the Stand-in's process", || {
        f.members().into_iter().find(|pid| {
            ya_line::procs::image(*pid)
                .is_some_and(|image| image.eq_ignore_ascii_case("stand-in.exe"))
        })
    })
}

/// How many characters of each language the running Stand-in drew as missing.
fn missing(f: &Fixture) -> BTreeMap<String, u64> {
    let answer = f.ask("glyphs");
    answer["languages"]
        .as_object()
        .expect("languages")
        .iter()
        .map(|(language, drawn)| {
            (
                language.clone(),
                drawn["missing"].as_u64().expect("a count"),
            )
        })
        .collect()
}

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|n| n.as_str().expect("a name").to_owned())
        .collect()
}

/// Runs a Session, gives `check` the running Stand-in, then stops it.
fn in_a_session(f: &Fixture, check: impl FnOnce()) {
    f.succeed(&["start"]);
    f.main_until("shown");
    check();
    f.succeed(&["stop"]);
}

/// What the Stand-in sees of the fonts outside a Session, run by the Managed runtime in the Prefix
/// with the Bench's own environment only: without ya-line's font configuration.
fn stand_in_without_ya_line(f: &Fixture) -> Value {
    let paths = Paths::under(&f.root);
    let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    let runtime =
        ya_line::runtime::resolve(&paths, &manifest.recommended().id, &Choice::Recommended);
    let wine = runtime.wine.expect("the Managed runtime's wine");
    let environment = ya_line::environment::Environment::new(&paths, "default");
    let entry = environment
        .entry(&f.profile)
        .expect("the Stand-in's program");
    let mut command = f.bench.command(&wine);
    command
        .env("WINEPREFIX", f.prefix())
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "winemenubuilder.exe=d")
        // The Prefix's one Windows user, as every Wine process of it has.
        .env("USER", ya_line::environment::WINDOWS_USER)
        .env("LOGNAME", ya_line::environment::WINDOWS_USER)
        // Not a member of a Session.
        .env(ya_line::procs::PROVISIONING_MARK, "1")
        .env_remove("FONTCONFIG_FILE")
        .arg(&entry)
        .args(["--fonts", r"C:\ya-line-fonts.json"])
        .stdin(Stdio::null());
    let run = finish(command, Duration::from_secs(120));
    assert!(run.status.success(), "{}", run.stdout);
    // Its wine server ends before anything else uses the Prefix.
    common::stand_in::eventually("the Prefix's programs to end", || {
        ya_line::procs::of_prefix(&f.prefix())
            .is_empty()
            .then_some(())
    });
    let file = f.prefix().join("drive_c/ya-line-fonts.json");
    let report = fs::read_to_string(&file).expect("the Stand-in's report");
    fs::remove_file(&file).expect("removed");
    serde_json::from_str(&report).expect("JSON")
}

fn sha256_of(path: &Path) -> String {
    let bytes = fs::read(path).expect("the file");
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn fonts_in_an_x11_bench() {
    let f = Fixture::new(Kind::X11);
    // What the Host's fonts show, and the download asked for: installing downloads nothing here.
    f.succeed(&["config", "set", ya_line::fonts::DOWNLOAD_SETTING, "false"]);
    // What this test relies on.
    let colour = host_families(&f, ":color=true");
    assert!(
        colour.iter().any(|family| family == "Noto Color Emoji"),
        "this test needs the colour emoji font Noto Color Emoji (fonts-noto-color-emoji): {colour:?}"
    );
    assert!(
        host_families(&f, ":family=Symbola").contains(&"Symbola".to_owned()),
        "this test needs Symbola (fonts-symbola)"
    );
    assert!(
        host_families(&f, ":lang=th").is_empty(),
        "one of the fonts the tests know shows Thai"
    );

    // Before Provisioning.
    let before = fonts(&f);
    assert_eq!(before["zh-tw"], ("yes".into(), "Noto Sans CJK TC".into()));
    assert_eq!(before["ja"], ("yes".into(), "Noto Sans CJK JP".into()));
    assert_eq!(before["th"], ("no".into(), String::new()));
    assert_eq!(before["emoji"], ("yes".into(), "Symbola".into()));
    let doctor = doctor_fonts(&f);
    // One for each language, and one for the fonts kept from Wine.
    assert_eq!(
        doctor.len(),
        ya_line::fonts::LANGUAGES.len() + 1,
        "{doctor:?}"
    );
    for (result, text) in &doctor {
        let expected = if text.contains("Thai") {
            "failed"
        } else {
            "passed"
        };
        assert_eq!(result, expected, "{text}");
    }

    // A Session: ya-line's configuration and the replacements.
    in_a_session(&f, || {
        let scope = environment(&f).join("fonts.conf");
        let text = fs::read_to_string(&scope).expect("ya-line's font configuration");
        assert!(text.contains("<rejectfont>"), "{text}");
        assert!(text.contains("<reset-dirs/>"), "{text}");
        let targets = linked(&f);
        let named = |part: &str| {
            targets
                .iter()
                .any(|t| t.to_string_lossy().to_lowercase().contains(part))
        };
        assert!(named("symbola"), "{targets:?}");
        assert!(named("notosanscjk"), "{targets:?}");
        assert!(!named("coloremoji"), "{targets:?}");
        let wine = fs::read(format!("/proc/{}/environ", stand_in_pid(&f))).expect("environ");
        let expected = format!("FONTCONFIG_FILE={}", scope.display());
        assert!(
            wine.split(|b| *b == 0).any(|e| e == expected.as_bytes()),
            "the Stand-in has no FONTCONFIG_FILE naming ya-line's configuration"
        );
        let values = replacements(&f);
        assert_eq!(values["Microsoft JhengHei UI"], "Noto Sans CJK TC");
        assert_eq!(values["Microsoft YaHei UI"], "Noto Sans CJK SC");
        assert_eq!(values["Meiryo"], "Noto Sans CJK JP");
        assert_eq!(values["Malgun Gothic"], "Noto Sans CJK KR");
        assert_eq!(values["Segoe UI Emoji"], "Symbola");
        // No family that may stand in for Segoe UI is shown in the Bench: Wine's own choice stands.
        assert!(!values.contains_key("Segoe UI"), "{values:?}");
        assert!(!values.contains_key("Leelawadee UI"), "{values:?}");
        let families = names(&f.ask("fonts")["families"]);
        assert!(
            !families.iter().any(|n| n == "Noto Color Emoji"),
            "{families:?}"
        );
        assert!(families.iter().any(|n| n == "Symbola"), "{families:?}");
        assert_eq!(
            names(&f.ask("outline-failures")["families"]),
            Vec::<String>::new()
        );
        let missing = missing(&f);
        for language in ["zh-tw", "zh-cn", "ja", "ko", "emoji"] {
            assert_eq!(missing[language], 0, "{language}: {missing:?}");
        }
        assert_eq!(missing["th"], THAI_CHARACTERS, "{missing:?}");
        // Windows found a font of the name asked: the Windows font's own name, or the one that
        // stands in for it, never some other default.
        let glyphs = f.ask("glyphs");
        for (language, asked, standing_in) in [
            ("zh-tw", "Microsoft JhengHei UI", "Noto Sans CJK TC"),
            ("ja", "Yu Gothic UI", "Noto Sans CJK JP"),
            ("ko", "Malgun Gothic", "Noto Sans CJK KR"),
            ("emoji", "Segoe UI Emoji", "Symbola"),
        ] {
            let face = glyphs["languages"][language]["face"]
                .as_str()
                .unwrap_or_default();
            assert!(
                face == asked || face == standing_in,
                "{language}: Windows gave {face:?} for {asked:?}"
            );
        }
    });
    // The Host's own programs still see the colour font; ya-line's configuration hides it.
    assert!(host_families(&f, ":color=true").contains(&"Noto Color Emoji".to_owned()));
    let scoped = f
        .bench
        .command("fc-list")
        .env("FONTCONFIG_FILE", environment(&f).join("fonts.conf"))
        .args([":color=true", "family"])
        .output()
        .expect("fc-list runs");
    assert!(
        scoped.status.success(),
        "fc-list with ya-line's configuration: {scoped:?}"
    );
    assert_eq!(String::from_utf8_lossy(&scoped.stdout).trim(), "");

    // The user's own settings accept the colour font, which wins over a rule that rejects it:
    // ya-line still keeps it from Wine, and says so.
    let user_config = f.bench.home().join(".config/fontconfig/fonts.conf");
    fs::create_dir_all(user_config.parent().expect("a folder")).expect("the user's folder");
    fs::write(
        &user_config,
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <selectfont>
    <acceptfont>
      <pattern><patelt name="family"><string>Noto Color Emoji</string></patelt></pattern>
    </acceptfont>
  </selectfont>
</fontconfig>
"#,
    )
    .expect("the user's settings");
    f.succeed(&["provision"]);
    assert!(
        !linked(&f)
            .iter()
            .any(|t| t.to_string_lossy().to_lowercase().contains("coloremoji"))
    );
    assert_eq!(replacements(&f)["Segoe UI Emoji"], "Symbola");
    assert_eq!(fonts(&f)["emoji"], ("yes".into(), "Symbola".into()));
    let kept = doctor_fonts(&f)
        .into_iter()
        .find(|(_, text)| text.contains("colour"))
        .expect("the finding of the fonts kept from Wine");
    assert_eq!(kept.0, "passed", "{}", kept.1);
    in_a_session(&f, || {
        let families = names(&f.ask("fonts")["families"]);
        assert!(
            !families.iter().any(|n| n == "Noto Color Emoji"),
            "{families:?}"
        );
    });
    fs::remove_file(&user_config).expect("removed");

    // The Host's fonts change: a Thai font in the user's own font folder.
    let thai = assets().join("NotoSansThai-Regular.ttf");
    assert!(
        thai.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        thai.display()
    );
    let user_fonts = f.bench.home().join(".local/share/fonts");
    fs::create_dir_all(&user_fonts).expect("the user's font folder");
    fs::copy(&thai, user_fonts.join("NotoSansThai-Regular.ttf")).expect("copied");
    f.succeed(&["provision"]);
    assert_eq!(replacements(&f)["Leelawadee UI"], "Noto Sans Thai");
    assert_eq!(fonts(&f)["th"], ("yes".into(), "Noto Sans Thai".into()));
    assert!(
        doctor_fonts(&f)
            .iter()
            .all(|(result, _)| result == "passed")
    );
    in_a_session(&f, || {
        let missing = missing(&f);
        assert!(missing.values().all(|n| *n == 0), "{missing:?}");
    });
    // And taken away again: the replacement goes.
    fs::remove_file(user_fonts.join("NotoSansThai-Regular.ttf")).expect("removed");
    f.succeed(&["provision"]);
    assert!(!replacements(&f).contains_key("Leelawadee UI"));
    assert_eq!(fonts(&f)["th"], ("no".into(), String::new()));

    // The download, from the Bench's server into the Environment.
    let offer = ya_line::fonts::offer("noto-sans-thai").expect("the Thai offer");
    let served = f.bench.www().join(offer.url.trim_start_matches("https://"));
    fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    // A file that is not the pinned one is refused, and nothing lands in the Environment.
    fs::write(&served, b"not the font ya-line pins").expect("served");
    let refused = f.ya_line(&["fonts", "download", "noto-sans-thai"]);
    assert_eq!(
        refused.error_codes(),
        ["fonts/download-failed"],
        "{}",
        refused.stdout
    );
    assert!(!environment(&f).join("fonts/noto-sans-thai.ttf").exists());
    // Nothing of it is kept to be resumed: the next download starts from the beginning.
    let kept: Vec<String> = fs::read_dir(f.root.join("cache/downloads/fonts"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(kept.is_empty(), "{kept:?}");
    fs::copy(&thai, &served).expect("served");
    let run = f.succeed(&["fonts", "download", "noto-sans-thai"]);
    let downloaded = run.first("font-downloaded");
    assert_eq!(get(downloaded, "id"), "noto-sans-thai");
    let placed = environment(&f).join("fonts/noto-sans-thai.ttf");
    assert_eq!(sha256_of(&placed), offer.sha256);
    for folder in [user_fonts.clone(), f.bench.home().join(".fonts")] {
        assert!(
            fs::read_dir(&folder).map_or(true, |mut entries| entries.next().is_none()),
            "something landed among the Host's fonts in {}",
            folder.display()
        );
    }
    let path = format!("/{}", offer.url.trim_start_matches("https://"));
    let requests = f
        .bench
        .recorded(Fake::Http)
        .into_iter()
        .filter(|r| r["path"] == path.as_str())
        .count();
    // The refused file and the pinned one.
    assert_eq!(requests, 2, "the font was asked for {requests} times");
    // A second download asks for nothing: the font is there.
    let again = f.succeed(&["fonts", "download", "noto-sans-thai"]);
    assert_eq!(get(again.first("font-downloaded"), "id"), "noto-sans-thai");
    let after = f
        .bench
        .recorded(Fake::Http)
        .into_iter()
        .filter(|r| r["path"] == path.as_str())
        .count();
    assert_eq!(after, 2, "a second download asked again");
    let offers = run.of_kind("font-offer");
    let thai_offer = offers
        .iter()
        .find(|r| get(r, "id") == "noto-sans-thai")
        .expect("the Thai offer");
    assert_eq!(get(thai_offer, "downloaded"), "yes");
    assert_eq!(fonts(&f)["th"], ("yes".into(), "Noto Sans Thai".into()));
    in_a_session(&f, || {
        assert_eq!(replacements(&f)["Leelawadee UI"], "Noto Sans Thai");
        let missing = missing(&f);
        assert!(missing.values().all(|n| *n == 0), "{missing:?}");
    });

    // Without ya-line's configuration: the colour font, and no outline metrics for it.
    let without = stand_in_without_ya_line(&f);
    let families = names(&without["families"]);
    assert!(
        families.iter().any(|n| n == "Noto Color Emoji"),
        "{families:?}"
    );
    let failures = names(&without["outline_failures"]);
    assert!(
        failures.iter().any(|n| n == "Noto Color Emoji"),
        "{failures:?}"
    );
    let registered = || {
        let hive = Hive::read(&f.prefix().join("user.reg")).expect("user.reg");
        match hive.value(r"Software\Wine\Fonts\External Fonts", "Noto Color Emoji") {
            Some(Text(font)) => Some(font.clone()),
            _ => None,
        }
    };
    let links = ya_line::fonts::wine_fonts(&environment(&f));
    let font = registered().expect("the colour font is registered");
    assert!(ya_line::fonts::is_hidden(&font, &links), "{font}");
    let fonts_step = || {
        let run = f.succeed(&["provision"]);
        let steps = run.of_kind("step");
        let ours = steps.into_iter().filter(|r| get(r, "id") == "fonts");
        ours.map(|r| get(r, "state").to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(fonts_step(), ["needed", "applying", "applied"]);
    assert_eq!(registered(), None);

    // A fontconfig that passes `<reset-dirs/>` over shows Wine the Host's directories whatever the
    // configuration, and Wine registers their fonts at every start: they are left, and hold up no
    // start.
    let _ = stand_in_without_ya_line(&f);
    write_program(
        &f.bench.dir().join("bin/fc-list"),
        b"#!/bin/sh\n\
         older=$(mktemp)\n\
         sed 's|<reset-dirs/>||' \"$FONTCONFIG_FILE\" > \"$older\"\n\
         FONTCONFIG_FILE=$older /usr/bin/fc-list \"$@\"\n",
    );
    assert_eq!(fonts_step(), ["satisfied"]);
    assert_eq!(registered(), Some(font));
    f.bench.stop().expect("the Bench stops");
}

/// The user's own fontconfig settings, hiding Symbola: the check container's only emoji font in one
/// colour, as most desktops have none.
const WITHOUT_SYMBOLA: &str = r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <selectfont>
    <rejectfont>
      <pattern><patelt name="family"><string>Symbola</string></patelt></pattern>
    </rejectfont>
  </selectfont>
</fontconfig>
"#;

#[test]
fn the_offered_emoji_font_shows_emoji_in_an_x11_bench() {
    let f = Fixture::new(Kind::X11);
    // The download asked for: installing downloads nothing here.
    f.succeed(&["config", "set", ya_line::fonts::DOWNLOAD_SETTING, "false"]);
    let user_config = f.bench.home().join(".config/fontconfig/fonts.conf");
    fs::create_dir_all(user_config.parent().expect("a folder")).expect("the user's folder");
    fs::write(&user_config, WITHOUT_SYMBOLA).expect("the user's settings");

    // The colour emoji font is kept from Wine, and no other covers emoji: ya-line offers Noto
    // Emoji.
    let report = f.succeed(&["fonts"]);
    let emoji = report
        .of_kind("font")
        .into_iter()
        .find(|r| get(r, "language") == "emoji")
        .expect("the emoji record");
    assert_eq!(get(emoji, "covered"), "no", "{}", report.stdout);
    assert_eq!(get(emoji, "offer"), ya_line::fonts::EMOJI_OFFER);
    let offered = report
        .of_kind("font-offer")
        .into_iter()
        .find(|r| get(r, "id") == ya_line::fonts::EMOJI_OFFER)
        .expect("the emoji offer");
    assert_eq!(get(offered, "languages"), "emoji");
    assert_eq!(get(offered, "downloaded"), "no");

    // The download, from the Bench's server, which serves the path it is asked for decoded.
    let offer = ya_line::fonts::offer(ya_line::fonts::EMOJI_OFFER).expect("the emoji offer");
    let asset = assets().join(offer.url.rsplit('/').next().expect("a file name"));
    assert!(
        asset.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        asset.display()
    );
    let path = offer
        .url
        .trim_start_matches("https://")
        .replace("%5B", "[")
        .replace("%5D", "]");
    let served = f.bench.www().join(path);
    fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    fs::copy(&asset, &served).expect("served");
    let run = f.succeed(&["fonts", "download", ya_line::fonts::EMOJI_OFFER]);
    assert_eq!(
        get(run.first("font-downloaded"), "id"),
        ya_line::fonts::EMOJI_OFFER
    );
    let placed = environment(&f).join("fonts/noto-emoji.ttf");
    assert_eq!(sha256_of(&placed), offer.sha256);
    assert_eq!(fonts(&f)["emoji"], ("yes".into(), "Noto Emoji".into()));

    // It stands in for Windows' emoji and symbol fonts, and the Stand-in draws its emoji with it.
    f.succeed(&["provision"]);
    let values = replacements(&f);
    assert_eq!(values["Segoe UI Emoji"], "Noto Emoji", "{values:?}");
    assert_eq!(values["Segoe UI Symbol"], "Noto Emoji", "{values:?}");
    in_a_session(&f, || {
        let missing = missing(&f);
        assert_eq!(missing["emoji"], 0, "{missing:?}");
        let glyphs = f.ask("glyphs");
        let face = glyphs["languages"]["emoji"]["face"]
            .as_str()
            .unwrap_or_default();
        assert!(
            face == "Segoe UI Emoji" || face == "Noto Emoji",
            "Windows gave {face:?} for emoji"
        );
    });
    f.bench.stop().expect("the Bench stops");
}

/// The requests the Bench's server had for the fonts ya-line offers, by path.
fn font_requests(f: &Fixture) -> Vec<String> {
    let paths: Vec<String> = ya_line::fonts::OFFERS
        .iter()
        .map(|offer| format!("/{}", offer.url.trim_start_matches("https://")))
        .collect();
    f.bench
        .recorded(Fake::Http)
        .into_iter()
        .filter_map(|r| r["path"].as_str().map(str::to_owned))
        .filter(|path| {
            paths.contains(path) || paths.contains(&path.replace('[', "%5B").replace(']', "%5D"))
        })
        .collect()
}

/// The states the font downloads step reported, in order, each with its reason.
fn font_downloads(run: &common::Run) -> Vec<(String, String)> {
    run.of_kind("step")
        .into_iter()
        .filter(|r| get(r, "id") == "font-downloads")
        .map(|r| (get(r, "state").to_owned(), get(r, "reason").to_owned()))
        .collect()
}

#[test]
fn installing_downloads_the_font_for_a_language_no_font_covers_once() {
    let f = Fixture::new(Kind::X11);
    assert!(
        host_families(&f, ":lang=th").is_empty(),
        "one of the fonts the tests know shows Thai"
    );
    let run = f.succeed(&["provision"]);
    let states = font_downloads(&run);
    // Thai, which no font of the Host's covers, and emoji in colour, which the recommended Runtime
    // draws and no font of the Host's gives Wine.
    assert_eq!(
        states.first(),
        Some(&(
            "needed".to_owned(),
            "Noto Sans Thai, Twemoji Mozilla to download".to_owned()
        )),
        "{states:?}"
    );
    assert_eq!(
        states.last().map(|(s, _)| s.as_str()),
        Some("applied"),
        "{states:?}"
    );
    let offer = ya_line::fonts::offer("noto-sans-thai").expect("the Thai offer");
    assert_eq!(
        sha256_of(&environment(&f).join("fonts/noto-sans-thai.ttf")),
        offer.sha256
    );
    let colour =
        ya_line::fonts::offer(ya_line::fonts::COLOUR_EMOJI_OFFER).expect("the colour emoji offer");
    assert_eq!(
        sha256_of(&environment(&f).join("fonts").join(colour.file_name())),
        colour.kept.expect("a kept file").sha256
    );
    // Only what the Host's fonts leave uncovered was asked for, once.
    let thai = format!("/{}", offer.url.trim_start_matches("https://"));
    let twemoji = format!("/{}", colour.url.trim_start_matches("https://"));
    assert_eq!(font_requests(&f), [thai.clone(), twemoji.clone()]);
    // The fonts step names them in the same run.
    let values = replacements(&f);
    assert_eq!(values["Leelawadee UI"], "Noto Sans Thai");
    assert_eq!(values["Segoe UI Emoji"], "Twemoji Mozilla");
    let shown = fonts(&f);
    assert_eq!(shown["th"], ("yes".into(), "Noto Sans Thai".into()));
    assert_eq!(
        shown[ya_line::fonts::COLOUR_EMOJI],
        ("yes".into(), "Twemoji Mozilla".into())
    );

    // An Environment made ready before asks for nothing at a start, even for a font it lost.
    fs::remove_file(environment(&f).join("fonts/noto-sans-thai.ttf")).expect("removed");
    let again = f.succeed(&["provision"]);
    assert_eq!(
        font_downloads(&again),
        [("satisfied".to_owned(), String::new())],
        "{}",
        again.stdout
    );
    assert_eq!(font_requests(&f), [thai, twemoji]);
}

/// Serves the file of the offer `id` from the test assets at its address on the Bench's server.
fn serve_offer(f: &Fixture, id: &str) -> PathBuf {
    let offer = ya_line::fonts::offer(id).expect("the offer");
    let asset = assets().join(offer.url.rsplit('/').next().expect("a file name"));
    assert!(
        asset.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        asset.display()
    );
    let path = offer
        .url
        .trim_start_matches("https://")
        .replace("%5B", "[")
        .replace("%5D", "]");
    let served = f.bench.www().join(path);
    fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    fs::copy(&asset, &served).expect("served");
    asset
}

/// Whether the font file `file` has a glyph for the code point `point`, as fontconfig sees it.
fn has_code_point(f: &Fixture, file: &Path, point: u32) -> bool {
    let out = f
        .bench
        .command("fc-query")
        .args(["--format", "%{charset}\n"])
        .arg(file)
        .output()
        .expect("fc-query runs");
    assert!(out.status.success(), "{out:?}");
    let charset = String::from_utf8_lossy(&out.stdout);
    charset.split_whitespace().any(|range| {
        let (low, high) = range.split_once('-').unwrap_or((range, range));
        let low = u32::from_str_radix(low, 16).unwrap_or(u32::MAX);
        let high = u32::from_str_radix(high, 16).unwrap_or(0);
        (low..=high).contains(&point)
    })
}

/// fontconfig's `color` and `outline` of the font file `file`.
fn colour_and_outline(f: &Fixture, file: &Path) -> String {
    let out = f
        .bench
        .command("fc-query")
        .args(["--format", "%{color} %{outline}\n"])
        .arg(file)
        .output()
        .expect("fc-query runs");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn the_colour_emoji_font_reaches_wine_only_on_a_runtime_that_draws_it_in_an_x11_bench() {
    let f = Fixture::new(Kind::X11);
    // Symbola hidden, so that the monochrome emoji font is the one ya-line offers, as on a desktop
    // with a colour emoji font alone.
    let user_config = f.bench.home().join(".config/fontconfig/fonts.conf");
    fs::create_dir_all(user_config.parent().expect("a folder")).expect("the user's folder");
    fs::write(&user_config, WITHOUT_SYMBOLA).expect("the user's settings");
    let colour = ya_line::fonts::COLOUR_EMOJI;

    // The recommended Runtime draws emoji in colour: the colour font is offered, not yet there.
    let before = fonts(&f);
    assert_eq!(before[colour].0, "no", "{before:?}");
    let report = f.succeed(&["fonts"]);
    let offered = report
        .of_kind("font-offer")
        .into_iter()
        .find(|r| get(r, "id") == ya_line::fonts::COLOUR_EMOJI_OFFER)
        .expect("the colour emoji offer");
    assert_eq!(get(offered, "languages"), colour);
    assert!(get(offered, "attribution").contains("CC BY 4.0"));

    // Both emoji fonts downloaded from the Bench's server; the colour one readied and kept as the
    // offer pins it, not as it was downloaded.
    let stock = serve_offer(&f, ya_line::fonts::COLOUR_EMOJI_OFFER);
    serve_offer(&f, ya_line::fonts::EMOJI_OFFER);
    f.succeed(&["fonts", "download", ya_line::fonts::COLOUR_EMOJI_OFFER]);
    f.succeed(&["fonts", "download", ya_line::fonts::EMOJI_OFFER]);
    let offer = ya_line::fonts::offer(ya_line::fonts::COLOUR_EMOJI_OFFER).expect("the offer");
    let kept = offer.kept.expect("a kept file");
    let placed = environment(&f).join("fonts").join(offer.file_name());
    assert_eq!(sha256_of(&stock), offer.sha256);
    assert_eq!(sha256_of(&placed), kept.sha256);
    assert_eq!(fs::metadata(&placed).expect("the font").len(), kept.size);
    // A colour font with outlines throughout, as Qt needs, which lacks an emoji of Emoji 15 that
    // the monochrome one has: that one falls back to the monochrome font.
    assert_eq!(colour_and_outline(&f, &placed), "True True");
    let noto = environment(&f).join("fonts/noto-emoji.ttf");
    assert!(has_code_point(&f, &placed, 0x1F600));
    assert!(has_code_point(&f, &noto, 0x1F600));
    assert!(
        !has_code_point(&f, &placed, 0x1FAE8),
        "U+1FAE8 in the colour font"
    );
    assert!(
        has_code_point(&f, &noto, 0x1FAE8),
        "U+1FAE8 not in Noto Emoji"
    );

    let after = fonts(&f);
    assert_eq!(
        after[colour],
        ("yes".into(), "Twemoji Mozilla".into()),
        "{after:?}"
    );
    assert_eq!(
        after["emoji"],
        ("yes".into(), "Noto Emoji".into()),
        "{after:?}"
    );

    // Provisioning shows Wine the colour font, and no other colour font; it stands in for Windows'
    // emoji font, and the monochrome one for the symbol font.
    f.succeed(&["provision"]);
    let values = replacements(&f);
    assert_eq!(values["Segoe UI Emoji"], "Twemoji Mozilla", "{values:?}");
    assert_eq!(values["Segoe UI Symbol"], "Noto Emoji", "{values:?}");
    let shown = linked(&f);
    assert!(shown.contains(&placed), "{shown:?}");
    assert!(
        !shown
            .iter()
            .any(|file| file.to_string_lossy().contains("NotoColorEmoji")),
        "{shown:?}"
    );
    let doctor = doctor_fonts(&f);
    assert!(
        doctor
            .iter()
            .any(|(result, finding)| result == "passed" && finding.contains("no colour")),
        "{doctor:?}"
    );

    // A Wine named by its path is one ya-line knows no fixes of, so it cannot tell that it draws
    // emoji in colour: here the same Wine, the recommended Runtime's. Wine is not shown the font
    // again, and emoji take the monochrome one.
    let recommended = f.root.join("data/runtimes").join(
        ya_line::runtime::manifest::Manifest::load()
            .expect("the manifest")
            .recommended()
            .id
            .as_str(),
    );
    assert!(
        recommended.join("bin/wine").exists(),
        "{}",
        recommended.display()
    );
    f.succeed(&["runtime", "use", &recommended.display().to_string()]);
    assert_eq!(fonts(&f)[colour].0, "unavailable");
    f.succeed(&["provision"]);
    let values = replacements(&f);
    assert_eq!(values["Segoe UI Emoji"], "Noto Emoji", "{values:?}");
    assert_eq!(values["Segoe UI Symbol"], "Noto Emoji", "{values:?}");
    assert!(!linked(&f).contains(&placed));
    f.bench.stop().expect("the Bench stops");
}
