//! The Compatibility list (spec, Compatibility list and LINE's version; `docs/compatibility.md`):
//! data the project publishes that says which versions of an application work with which
//! Runtimes, which Runtime ya-line recommends, and which ya-line is the newest.
//!
//! ya-line carries a copy, the repository's `compatibility/list.json`. A fetched copy (`fetch`) is
//! used instead while it is newer, of a schema this ya-line understands. `ya-line status` reports
//! the installed application's version as the list in use judges it with the selected Runtime, and
//! the newest ya-line it names; Doctor reports the same and the list's age.
//!
//! A list is JSON, described by the published schema `compatibility/schema.json`. ya-line reads it
//! as the schema says, refuses what the schema cannot express (a Runtime named that the list does
//! not list, a version named twice, a date that does not exist), and ignores fields it does not
//! know, which a later list of the same schema may add.

pub mod fetch;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Deserialize;

use crate::childenv;
use crate::codes;
use crate::config::Config;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;

/// The schema this ya-line reads.
pub const SCHEMA: u64 = 1;

/// The copy this build carries: the repository's `compatibility/list.json`.
pub const BUILT_IN: &str = include_str!("../../../../compatibility/list.json");

/// The address this build fetches the list from, as the build was configured
/// (`YA_LINE_COMPATIBILITY_URL`, read by `build.rs`); empty when it was given none.
const ADDRESS: &str = env!("YA_LINE_COMPATIBILITY_URL");

/// The address this build fetches the list from; `None` for a build that was given none, which
/// never fetches.
pub fn address() -> Option<&'static str> {
    (!ADDRESS.is_empty()).then_some(ADDRESS)
}

/// The setting that turns the fetch off.
pub const SETTING: &str = "compatibility.fetch";

/// A time, in whole seconds since 1970-01-01 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(pub u64);

impl Time {
    /// The time now, by the system's clock.
    pub fn now() -> Self {
        Self(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        )
    }

    /// Reads `YYYY-MM-DDTHH:MM:SSZ`, a time that exists, in UTC.
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || format!("{text:?} is not a time written as YYYY-MM-DDTHH:MM:SSZ");
        let b = text.as_bytes();
        let shape = b.len() == 20
            && b.iter().enumerate().all(|(i, c)| match i {
                4 | 7 => *c == b'-',
                10 => *c == b'T',
                13 | 16 => *c == b':',
                19 => *c == b'Z',
                _ => c.is_ascii_digit(),
            });
        if !shape {
            return Err(bad());
        }
        let number = |from: usize, to: usize| -> u64 { text[from..to].parse().unwrap_or(u64::MAX) };
        let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
        let (hour, minute, second) = (number(11, 13), number(14, 16), number(17, 19));
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return Err(bad()),
        };
        if year < 1970 || day == 0 || day > days_in_month || hour > 23 || minute > 59 || second > 59
        {
            return Err(bad());
        }
        let days = days_from_civil(year as i64, month as u32, day as u32) as u64;
        Ok(Self(days * 86_400 + hour * 3600 + minute * 60 + second))
    }

    /// The whole days from this time to `later`; none when `later` is not later.
    pub fn days_until(self, later: Time) -> u64 {
        later.0.saturating_sub(self.0) / 86_400
    }
}

impl std::fmt::Display for Time {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (year, month, day) = civil_from_days((self.0 / 86_400) as i64);
        let rest = self.0 % 86_400;
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            rest / 3600,
            rest % 3600 / 60,
            rest % 60
        )
    }
}

/// The days from 1970-01-01 to a date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day counted from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// How a version of an application fares with one Runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// It is known to work.
    Works,
    /// It is known not to work.
    Broken,
    /// Nobody has tried it, or the list does not name it.
    Untested,
}

impl Status {
    /// Every status.
    pub const ALL: [Status; 3] = [Status::Works, Status::Broken, Status::Untested];

    /// Its name, in the list and in records.
    pub fn name(self) -> &'static str {
        match self {
            Status::Works => "works",
            Status::Broken => "broken",
            Status::Untested => "untested",
        }
    }
}

/// What a user of a broken version does about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Advisory {
    /// A newer ya-line works with it: update ya-line.
    UpdateYaLine,
    /// Another Runtime works with it: switch to the one ya-line recommends.
    SwitchRuntime,
    /// Nothing works with it yet: wait for a fix.
    Wait,
}

impl Advisory {
    /// Every advisory.
    pub const ALL: [Advisory; 3] = [
        Advisory::UpdateYaLine,
        Advisory::SwitchRuntime,
        Advisory::Wait,
    ];

    /// Its name, in the list and in records.
    pub fn name(self) -> &'static str {
        match self {
            Advisory::UpdateYaLine => "update-ya-line",
            Advisory::SwitchRuntime => "switch-runtime",
            Advisory::Wait => "wait",
        }
    }

    /// What it says, in English, for a finding.
    pub fn advice(self) -> &'static str {
        match self {
            Advisory::UpdateYaLine => "update ya-line",
            Advisory::SwitchRuntime => "select the Runtime ya-line recommends",
            Advisory::Wait => "wait for a fix",
        }
    }
}

/// One Runtime the list knows: a Managed runtime ya-line can install, named as the Runtime manifest
/// names one (`crate::runtime::manifest`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Runtime {
    /// Its identifier.
    pub id: String,
    /// The Wine version it carries.
    pub wine: String,
    /// Where its archive is downloaded from.
    pub url: String,
    /// The archive's SHA-256.
    pub sha256: String,
    /// The archive's size in bytes.
    pub size: u64,
    /// The size of the files it unpacks to, when known.
    #[serde(default)]
    pub unpacked: Option<u64>,
    /// The one directory at the top of the archive.
    pub root: String,
    /// Whether ya-line patches it (ADR 0009): a ya-line that does not carry its overlay does not
    /// install it, rather than installing the plain archive under its identifier.
    #[serde(default)]
    pub patched: bool,
}

/// One version of an application, as the list knows it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Version {
    /// The version, exactly as the App profile reads it.
    pub version: String,
    /// How it fares, by Runtime.
    pub status: BTreeMap<String, Status>,
    /// What a user does while it is broken.
    #[serde(default)]
    pub advisory: Option<Advisory>,
}

/// The newest ya-line.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YaLine {
    /// Its version, `MAJOR.MINOR.PATCH`.
    pub version: String,
    /// The page a user downloads it from.
    pub download: String,
}

/// A list, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// When it was published: of two lists, the one published later is the newer.
    pub published: Time,
    /// The Runtime ya-line recommends.
    pub recommended: String,
    /// The Runtimes it knows.
    pub runtimes: Vec<Runtime>,
    /// By App profile, the versions it knows.
    pub applications: BTreeMap<String, Vec<Version>>,
    /// The newest ya-line, when it names one.
    pub ya_line: Option<YaLine>,
}

/// A list as the schema lays it out.
#[derive(Deserialize)]
struct Layout {
    published: String,
    recommended: String,
    runtimes: Vec<Runtime>,
    applications: BTreeMap<String, Vec<Version>>,
    #[serde(default, rename = "ya-line")]
    ya_line: Option<YaLine>,
}

/// What a list's statement about one installed version comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    /// How the version fares with the Runtime.
    pub status: Status,
    /// What to do about it, while it is broken.
    pub advisory: Option<Advisory>,
    /// Whether the list names the version at all.
    pub named: bool,
}

impl List {
    /// Reads and checks a list's text: JSON of the schema this ya-line reads, as `parse` explains.
    pub fn parse(text: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("it is not JSON: {e}"))?;
        // The schema first: a list of another one may be laid out otherwise.
        match value.get("schema").map(serde_json::Value::as_u64) {
            None if !value.is_object() => return Err("it is not a JSON object".into()),
            None => return Err("it names no schema".into()),
            Some(Some(SCHEMA)) => {}
            Some(Some(other)) => {
                return Err(format!(
                    "its schema, {other}, is not one this ya-line understands ({SCHEMA})"
                ));
            }
            Some(None) => return Err("its schema is not a whole number".into()),
        }
        let layout: Layout = serde_json::from_value(value).map_err(|e| e.to_string())?;
        let published =
            Time::parse(&layout.published).map_err(|why| format!("published: {why}"))?;
        if layout.runtimes.is_empty() {
            return Err("it lists no Runtime".into());
        }
        let mut ids = HashSet::new();
        for runtime in &layout.runtimes {
            check_runtime(runtime)?;
            if !ids.insert(runtime.id.as_str()) {
                return Err(format!("the Runtime {} is listed twice", runtime.id));
            }
        }
        if !ids.contains(layout.recommended.as_str()) {
            return Err(format!(
                "the recommended Runtime {:?} is not listed",
                layout.recommended
            ));
        }
        for (profile, versions) in &layout.applications {
            if !is_profile_id(profile) {
                return Err(format!(
                    "{profile:?} is not an App profile's identifier: lowercase letters, digits and dashes"
                ));
            }
            let mut seen = HashSet::new();
            for version in versions {
                if !is_version_text(&version.version) {
                    return Err(format!(
                        "{profile}: {:?} is not a version: letters, digits, dots, dashes, \
                         underscores and plus signs, starting with a letter or digit, at most 64",
                        version.version
                    ));
                }
                if !seen.insert(version.version.as_str()) {
                    return Err(format!(
                        "{profile}: the version {} is named twice",
                        version.version
                    ));
                }
                if let Some(other) = version.status.keys().find(|id| !ids.contains(id.as_str())) {
                    return Err(format!(
                        "{profile} {}: the Runtime {other:?} is not listed",
                        version.version
                    ));
                }
            }
        }
        if let Some(ya_line) = &layout.ya_line {
            if release(&ya_line.version).is_none() {
                return Err(format!(
                    "ya-line: {:?} is not a version written as MAJOR.MINOR.PATCH",
                    ya_line.version
                ));
            }
            if !is_https(&ya_line.download) {
                return Err(format!(
                    "ya-line: the download page {:?} is not an https:// address",
                    ya_line.download
                ));
            }
        }
        Ok(Self {
            published,
            recommended: layout.recommended,
            runtimes: layout.runtimes,
            applications: layout.applications,
            ya_line: layout.ya_line,
        })
    }

    /// The list this build carries.
    pub fn built_in() -> Self {
        Self::parse(BUILT_IN).expect("the built-in Compatibility list is checked by its tests")
    }

    /// How the version `version` of the application of the App profile `profile` fares with the
    /// Runtime `runtime`, by this list: untested where the list does not say, as for a version
    /// it does not name, a Runtime it does not know such as the System runtime, or an application
    /// it has no entry for. The advisory comes only with a broken version.
    pub fn verdict(&self, profile: &str, version: &str, runtime: &str) -> Verdict {
        let Some(entry) = self
            .applications
            .get(profile)
            .and_then(|versions| versions.iter().find(|v| v.version == version))
        else {
            return Verdict {
                status: Status::Untested,
                advisory: None,
                named: false,
            };
        };
        let status = entry
            .status
            .get(runtime)
            .copied()
            .unwrap_or(Status::Untested);
        Verdict {
            status,
            advisory: entry.advisory.filter(|_| status == Status::Broken),
            named: true,
        }
    }
}

/// Whether a ya-line of the version `newest` is newer than this one, whose version is `ours`; both
/// `MAJOR.MINOR.PATCH`, `ours` as a build's own version reads before any `-` or `+`. A version
/// that does not read so is newer than nothing.
pub fn newer(newest: &str, ours: &str) -> bool {
    let ours = ours.split(['-', '+']).next().unwrap_or(ours);
    match (release(newest), release(ours)) {
        (Some(theirs), Some(ours)) => theirs > ours,
        _ => false,
    }
}

/// Whether a ya-line of the version `newest` is newer than this one.
pub fn newer_than_this(newest: &str) -> bool {
    newer(newest, env!("CARGO_PKG_VERSION"))
}

/// A version `MAJOR.MINOR.PATCH`, each a number without leading zeros of at most nine digits.
fn release(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.split('.');
    let mut number = || {
        let part = parts.next()?;
        let plain = !part.is_empty()
            && part.len() <= 9
            && part.bytes().all(|b| b.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'));
        plain.then(|| part.parse().ok()).flatten()
    };
    let version = (number()?, number()?, number()?);
    parts.next().is_none().then_some(version)
}

fn check_runtime(runtime: &Runtime) -> Result<(), String> {
    let id = &runtime.id;
    if !crate::runtime::manifest::is_id(id) {
        return Err(format!(
            "{id:?} is not a Runtime's identifier: lowercase letters, digits, dots and dashes"
        ));
    }
    if !is_version_text(&runtime.wine) || runtime.wine.len() > 32 {
        return Err(format!("{id}: {:?} is not a Wine version", runtime.wine));
    }
    if !is_https(&runtime.url) {
        return Err(format!("{id}: the address must be an https:// address"));
    }
    if runtime.sha256.len() != 64
        || !runtime
            .sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(format!(
            "{id}: sha256 must be 64 lowercase hexadecimal digits"
        ));
    }
    if runtime.size == 0 {
        return Err(format!("{id}: size must be the archive's size in bytes"));
    }
    let root = &runtime.root;
    let plain = !root.is_empty()
        && root.len() <= 128
        && root
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'));
    if !plain || root == "." || root == ".." {
        return Err(format!("{id}: root must be one directory's name"));
    }
    Ok(())
}

/// Whether `id` can name an App profile: lowercase letters, digits and dashes, at most 64.
fn is_profile_id(id: &str) -> bool {
    id.len() <= 64 && crate::config::is_name(id)
}

/// Whether `text` can be a version: letters, digits, `.`, `_`, `+` and `-`, starting with a
/// letter or digit, at most 64 characters.
fn is_version_text(text: &str) -> bool {
    text.len() <= 64
        && text
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

/// Whether `text` is an `https://` address without whitespace, control characters or the
/// characters an address leaves out (`"<>\^` and the like), of at most 2048 characters.
pub fn is_https(text: &str) -> bool {
    text.len() <= 2048
        && text.len() > "https://".len()
        && text.starts_with("https://")
        && !text.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}')
        })
}

/// Where a list came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The copy this build carries.
    BuiltIn,
    /// A copy fetched from the address and kept in the cache.
    Fetched,
}

impl Source {
    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Source::BuiltIn => "built-in",
            Source::Fetched => "fetched",
        }
    }
}

/// The list ya-line goes by: the fetched copy while it is newer than the built-in one, else the
/// built-in one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    /// The list.
    pub list: List,
    /// Where it came from.
    pub source: Source,
}

/// Where the fetched copy is kept.
pub fn kept_path(paths: &Paths) -> PathBuf {
    // Named by its schema, as a Supervisor of an older ya-line may run beside a newer one (ADR
    // 0003).
    paths
        .cache
        .join("compatibility")
        .join(format!("list-{SCHEMA}.json"))
}

/// The fetched copy, when one is kept and still reads; a file that no longer reads is passed
/// over, and the built-in list goes on.
pub fn kept(paths: &Paths) -> Option<List> {
    read(&kept_path(paths))
}

fn read(path: &Path) -> Option<List> {
    List::parse(&fs::read_to_string(path).ok()?).ok()
}

/// The list in use now.
pub fn in_use(paths: &Paths) -> InUse {
    choose(List::built_in(), kept(paths))
}

/// Of the built-in list and the fetched one, the newer: the fetched one only when it was
/// published later.
fn choose(built_in: List, fetched: Option<List>) -> InUse {
    match fetched {
        Some(fetched) if fetched.published > built_in.published => InUse {
            list: fetched,
            source: Source::Fetched,
        },
        _ => InUse {
            list: built_in,
            source: Source::BuiltIn,
        },
    }
}

/// The record kind of `ya-line compatibility`.
pub const KIND: &str = "compatibility";

/// Whether this ya-line fetches the list, as records say it: `on`, `off` (the setting is off),
/// `unavailable` (the build names no address) or `unknown` (the setting cannot be read).
pub fn fetching(paths: &Paths) -> &'static str {
    if address().is_none() {
        return "unavailable";
    }
    match Config::load(paths) {
        Ok(config) if config.value(SETTING) == "true" => "on",
        Ok(_) => "off",
        Err(_) => "unknown",
    }
}

/// The `compatibility` record: the list in use, whether and from where ya-line fetches it, the last
/// attempt, and the newest ya-line it names.
pub fn record(paths: &Paths) -> Record {
    let now = Time::now();
    let in_use = in_use(paths);
    let attempt = fetch::last_attempt(paths);
    let ya_line = in_use.list.ya_line.as_ref();
    Record::new(KIND)
        .field("source", in_use.source.name())
        .field("published", in_use.list.published.to_string())
        .field("age", in_use.list.published.days_until(now).to_string())
        .field("address", address().unwrap_or_default())
        .field("fetch", fetching(paths))
        .field(
            "checked",
            attempt
                .as_ref()
                .map(|a| a.began.to_string())
                .unwrap_or_default(),
        )
        .field(
            "outcome",
            attempt
                .as_ref()
                .and_then(|a| a.outcome)
                .map_or("", fetch::Outcome::name),
        )
        .field(
            "reason",
            attempt
                .as_ref()
                .map(|a| a.reason.as_str())
                .unwrap_or_default(),
        )
        .field(
            "newest",
            ya_line.map(|y| y.version.as_str()).unwrap_or_default(),
        )
        .field(
            "newer",
            match ya_line {
                Some(ya_line) if newer_than_this(&ya_line.version) => "yes",
                Some(_) => "no",
                None => "",
            },
        )
        .field(
            "download",
            ya_line.map(|y| y.download.as_str()).unwrap_or_default(),
        )
}

/// `ya-line compatibility`: the list in use and its fetching.
pub fn report(paths: &Paths, out: &mut Out) {
    out.record(&record(paths));
}

/// `ya-line compatibility fetch`: fetches the list now, then reports as `ya-line compatibility`
/// does. Fails without a request when the build names no address or the setting is off, and when no
/// list was received; a list received and ignored is no failure, and the record says why.
pub fn fetch_now(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let attempt = match fetch::fetch(paths, fetch::When::Asked) {
        Ok(attempt) => attempt,
        Err(fetch::Refused::NoAddress) => {
            return Err(Failure::new(
                codes::COMPATIBILITY_NO_ADDRESS,
                "this build was made without YA_LINE_COMPATIBILITY_URL",
            ));
        }
        Err(fetch::Refused::Off) => {
            return Err(Failure::new(
                codes::COMPATIBILITY_FETCH_OFF,
                format!("{SETTING} is false"),
            ));
        }
        // Not for a fetch the user asked for, which waits for another and is always due.
        Err(fetch::Refused::NotDue | fetch::Refused::Busy) => {
            return Err(Failure::new(
                codes::INTERNAL_UNEXPECTED,
                "a fetch asked for was taken for the daily one",
            ));
        }
        Err(fetch::Refused::Failure(failure)) => return Err(failure),
    };
    out.record(&record(paths));
    match attempt.outcome {
        Some(fetch::Outcome::Failed) => Err(Failure::new(
            codes::COMPATIBILITY_FETCH_FAILED,
            attempt.reason,
        )),
        Some(fetch::Outcome::Unkept) => {
            Err(Failure::new(codes::DOWNLOAD_CACHE_FAILED, attempt.reason))
        }
        _ => Ok(()),
    }
}

/// `ya-line compatibility open-download-page`: opens the download page of the newest ya-line the
/// list in use names, through the Host's opener (`xdg-open`) with the clean child environment, and
/// does not wait for it. Nothing is downloaded: the user downloads from the page.
pub fn open_download_page(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let Some(ya_line) = in_use(paths).list.ya_line else {
        return Err(Failure::new(
            codes::COMPATIBILITY_OPEN_FAILED,
            "the Compatibility list in use names no download page",
        ));
    };
    let mut command = childenv::command("xdg-open", std::iter::empty::<(&str, &str)>());
    command
        .arg(&ya_line.download)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn().map_err(|e| {
        Failure::new(
            codes::COMPATIBILITY_OPEN_FAILED,
            format!(
                "xdg-open could not be started ({e}); the page is {}",
                ya_line.download
            ),
        )
    })?;
    // The opener may run for as long as the browser it started; it is left to itself, and a
    // thread reaps it should this command still run when it ends.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    out.record(&Record::new(KIND).field("opened", &ya_line.download));
    Ok(())
}

#[cfg(test)]
mod tests;
