//! The first-run notice (ticket 32): before anything is installed, a user is told in four short
//! sentences what ya-line is: an unofficial launcher, not affiliated with LINE's publisher, that
//! downloads LINE's official installer on their machine, for a setup the publisher does not
//! support, and that installing LINE means accepting the publisher's terms of use, as the silent
//! install skips LINE's own terms screen. They acknowledge it once; the acknowledgement is a setting
//! (`notice.acknowledged`), so a Wipe that removes the settings brings the notice back
//! (`docs/notice.md`).

use crate::codes;
use crate::config::Config;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;

/// The setting that holds the version of the notice the user acknowledged, 0 before they did.
pub const SETTING: &str = "notice.acknowledged";

/// The notice's version: a user who acknowledged an earlier one, whose words have changed since,
/// is asked again.
pub const VERSION: u32 = 1;

/// LY Corporation's terms of use, in English; `terms(LANGUAGE)` gives the page in another language.
pub const TERMS: &str = "https://terms.line.me/line_terms?lang=en";

/// The notice, in English, as the command line prints it; the Launcher window says it in its own
/// language.
pub const TEXT: &str = "ya-line is an unofficial launcher, not affiliated with LY Corporation, \
                        which \
     publishes LINE. It downloads LINE's official installer from LINE's servers and installs it on \
     this computer. LY Corporation does not support running LINE this way. Installing LINE means \
     you accept LY Corporation's terms of use: https://terms.line.me/line_terms?lang=en";

/// The terms of use in the Launcher window's language (`en`, `ja`, `zh-TW`), as LINE's page serves
/// them; English for any other.
pub fn terms(language: &str) -> &'static str {
    match language {
        "ja" => "https://terms.line.me/line_terms?lang=ja",
        "zh-TW" => "https://terms.line.me/line_terms?lang=zh-Hant",
        _ => TERMS,
    }
}

/// Whether the settings hold the acknowledgement of this notice.
pub fn acknowledged(config: &Config) -> bool {
    config
        .value(SETTING)
        .parse::<u32>()
        .is_ok_and(|version| version >= VERSION)
}

/// Records the acknowledgement of this notice in the settings.
pub fn acknowledge(paths: &Paths) -> Result<(), Failure> {
    Config::edit(paths, SETTING, &VERSION.to_string()).map(|_| ())
}

/// The record kind of `ya-line notice`.
pub const KIND: &str = "notice";

/// `ya-line notice`: the notice's version, whether it is acknowledged and the terms' address, with
/// the notice itself as text; with `acknowledge_it`, records the acknowledgement first; with
/// `open_terms`, opens the terms of use in that language with the Host's opener, in the environment
/// ya-line was launched with (`handoff`), and names the page it opened.
pub fn command(
    paths: &Paths,
    acknowledge_it: bool,
    open_terms: Option<&str>,
    out: &mut Out,
) -> Result<(), Failure> {
    if acknowledge_it {
        acknowledge(paths)?;
    }
    let config = Config::load(paths)?;
    let mut record = Record::new(KIND)
        .field("version", VERSION.to_string())
        .field(
            "acknowledged",
            if acknowledged(&config) { "yes" } else { "no" },
        )
        .field("terms", TERMS);
    if let Some(language) = open_terms {
        let page = terms(language);
        crate::handoff::open(page).map_err(|why| {
            Failure::new(
                codes::NOTICE_OPEN_FAILED,
                format!("{why}; the terms are at {page}"),
            )
        })?;
        record = record.field("opened", page);
    }
    out.record(&record);
    out.text(TEXT);
    Ok(())
}

/// Lets a Provisioning go on only once the notice is acknowledged; before, prints it and refuses
/// (`notice/unacknowledged`). Settings that cannot be read stop it with their own error, which
/// the Provisioning would meet next.
pub fn require(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    if acknowledged(&Config::load(paths)?) {
        return Ok(());
    }
    out.text(TEXT);
    Err(Failure::new(
        codes::NOTICE_UNACKNOWLEDGED,
        "the first-run notice above has not been acknowledged",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_has_four_short_sentences_and_names_the_terms() {
        let without_link = TEXT.trim_end_matches(TERMS);
        let sentences = without_link
            .split(['.', ':'])
            .filter(|s| !s.trim().is_empty())
            .count();
        assert_eq!(sentences, 4, "{TEXT}");
        assert!(TEXT.ends_with(TERMS));
        assert_eq!(terms("ja"), "https://terms.line.me/line_terms?lang=ja");
        assert_eq!(
            terms("zh-TW"),
            "https://terms.line.me/line_terms?lang=zh-Hant"
        );
        assert_eq!(terms("de"), TERMS);
    }

    #[test]
    fn the_acknowledgement_is_the_setting_of_this_notices_version() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        assert!(!acknowledged(&Config::load(&paths).unwrap()));
        let mut out = Out::to(Box::new(std::io::sink()));
        let err = require(&paths, &mut out).unwrap_err();
        assert_eq!(err.code, codes::NOTICE_UNACKNOWLEDGED);
        acknowledge(&paths).unwrap();
        assert!(acknowledged(&Config::load(&paths).unwrap()));
        require(&paths, &mut out).unwrap();
        // An earlier notice's acknowledgement is not this one's.
        Config::edit(&paths, SETTING, "0").unwrap();
        assert!(!acknowledged(&Config::load(&paths).unwrap()));
        // Every Provisioning asks first, before it makes anything.
        Config::edit(&paths, SETTING, "0").unwrap();
        let config = paths.config_file();
        for provision in [
            crate::provision::provision,
            crate::provision::repair,
            crate::provision::reinstall,
            crate::provision::provision_for_start,
        ] {
            let err = provision(&paths, crate::environment::DEFAULT, &mut out).unwrap_err();
            assert_eq!(err.code, codes::NOTICE_UNACKNOWLEDGED);
            let made: Vec<_> = std::fs::read_dir(dir.path().join("root"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| !config.starts_with(path))
                .collect();
            assert!(made.is_empty(), "made before the acknowledgement: {made:?}");
        }
        // Settings that cannot be read stop it with their own error.
        std::fs::write(paths.config_file(), "schema = \"x\"\n").unwrap();
        let err = require(&paths, &mut out).unwrap_err();
        assert_eq!(err.code, codes::CONFIG_UNREADABLE);
    }
}
