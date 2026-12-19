//! Updates of ya-line itself (`docs/update.md`, ADR 0010): ya-line looks on the project's release
//! page for a newer release, and, when the user asks, replaces the AppImage it runs from with that
//! release's AppImage ([`install`]). Nothing is replaced without that.
//!
//! A look is one HTTPS request for the release file ([`release`]) of the project's latest release,
//! at the address the release page keeps for the newest release not marked a pre-release: a release
//! candidate is never offered, and a file that names one is not kept. The Supervisor looks once a
//! day and the Launcher window each time it opens while no Session runs, unless `update.check` is
//! off; the user can look at any time (`ya-line update check`). The request carries nothing that
//! tells one user from another, as the Compatibility list's does not: no cookie, no query, and a
//! client name that is the same for every copy and version of ya-line ([`CLIENT`]). It follows the
//! release page's redirects to where the file is stored, HTTPS to HTTPS only.
//!
//! A release file is believed only when it is signed with a key this build trusts: one of the
//! project's release keys (`release-keys.txt`), or, for a file that a mirror on this machine serves
//! as the tests' local server does, the test key ([`TEST_KEY`]), which nothing published is signed
//! with. The release it names is kept in the cache; the status reports its version
//! (`ya-line.newest`) and whether it is newer than the ya-line that reports the status
//! (`ya-line.newer`).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use std::os::unix::process::CommandExt;

use toml_edit::{DocumentMut, value};

use crate::codes;
use crate::compatibility::Time;
use crate::config::Config;
use crate::http::{self, Redirects};
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;

pub mod install;
pub mod release;
pub mod version;

use release::{Key, Release};
use version::Version;

/// The record kind of `ya-line update`.
pub const KIND: &str = "update";

/// The setting that switches on or off the looks ya-line makes by itself: the daily one and the one
/// as the Launcher window opens.
pub const CHECK_SETTING: &str = "update.check";

/// The setting that names which AppImage an update downloads.
pub const VARIANT_SETTING: &str = "update.variant";

/// The values of [`VARIANT_SETTING`]: the kind that runs, the plain one that downloads the Runtime
/// as it installs, or the full one that carries it.
pub const VARIANTS: &[&str] = &["same", "plain", "full"];

/// The client name the requests carry: the same for every copy and version of ya-line.
pub const CLIENT: &str = crate::compatibility::fetch::CLIENT;

/// The public key of the test key, whose private key the tests hold. A release file signed with it
/// is believed only when a mirror on this machine served it, as the tests' local server does: one
/// who can name such a mirror to ya-line runs programs as the user already.
pub const TEST_KEY: Key = [
    0x5a, 0x04, 0x0f, 0x33, 0x88, 0x72, 0xae, 0xe1, 0x5d, 0x51, 0xae, 0xd0, 0x5e, 0x21, 0xa9, 0x84,
    0x85, 0xe2, 0x38, 0x51, 0xbf, 0x3d, 0xe7, 0xbe, 0x6f, 0x78, 0x35, 0x39, 0x3d, 0x1f, 0xd2, 0x10,
];

/// Where the build looks for releases: the project's release page, `https://github.com/OWNER/REPO/
/// releases` (`YA_LINE_RELEASES_URL`, read by `build.rs`); empty when it was given none.
const ADDRESS: &str = env!("YA_LINE_RELEASES_URL");

/// The project's release keys, one in hexadecimal on each line.
const RELEASE_KEYS: &str = include_str!("release-keys.txt");

/// How long a look may take in all.
const TIMEOUT: Duration = Duration::from_secs(30);

/// A day, in seconds: the daily look waits this long after an attempt.
const DAY: u64 = 86_400;

/// How often the Supervisor looks whether the daily look is due.
const LOOK_AGAIN: Duration = Duration::from_secs(3600);

/// The release page this build looks on, unless it was built without one.
pub fn address() -> Option<&'static str> {
    (!ADDRESS.is_empty()).then_some(ADDRESS)
}

/// The project's release keys this build trusts.
pub fn release_keys() -> Vec<Key> {
    release::keys(RELEASE_KEYS).expect("release-keys.txt is checked by its test")
}

/// The mirror on this machine that `YA_LINE_DOWNLOAD_MIRROR` names, if it names one there.
fn local_mirror() -> Option<String> {
    crate::installer::mirror_for_installers(http::mirror())
}

/// The keys a release file is believed with: the release keys, and the test key when a mirror on
/// this machine serves the file.
fn trusted(local: bool) -> Vec<Key> {
    let mut keys = release_keys();
    if local {
        keys.push(TEST_KEY);
    }
    keys
}

/// The address of the latest release's file.
pub fn latest_url(address: &str) -> String {
    format!(
        "{}/latest/download/{}",
        address.trim_end_matches('/'),
        release::NAME
    )
}

/// The address of a release's file `name`.
pub fn asset_url(address: &str, version: &Version, name: &str) -> String {
    format!(
        "{}/download/v{version}/{name}",
        address.trim_end_matches('/')
    )
}

/// The page of a release: what it changes, and its files.
pub fn page_url(address: &str, version: &Version) -> String {
    format!("{}/tag/v{version}", address.trim_end_matches('/'))
}

fn dir(paths: &Paths) -> PathBuf {
    paths.cache.join("update")
}

/// Where the release file of the last look that received one is kept, named by its format, as a
/// Supervisor of another version of ya-line may run beside this one.
fn kept_path(paths: &Paths) -> PathBuf {
    dir(paths).join("release-1.txt")
}

/// Where the last attempt is noted.
fn attempt_path(paths: &Paths) -> PathBuf {
    dir(paths).join("check-1.toml")
}

/// The release the last look received, while its file is kept and reads.
pub fn kept(paths: &Paths) -> Option<Release> {
    let bytes = fs::read(kept_path(paths)).ok()?;
    release::read(&bytes, &trusted(local_mirror().is_some())).ok()
}

/// The newest release the last look found.
pub fn newest(paths: &Paths) -> Option<Version> {
    kept(paths).map(|release| release.version)
}

/// Whether a ya-line of the version `newest` is newer than this one, as the status says it: `yes`,
/// `no`, or empty when `newest` is empty or no version.
pub fn newer_than_this(newest: &str) -> &'static str {
    match Version::parse(newest) {
        Ok(newest) if newest > Version::this() => "yes",
        Ok(_) => "no",
        Err(_) => "",
    }
}

/// What an attempt came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A release file signed with a trusted key was received and kept.
    Received,
    /// A file was received that cannot be used: it is no release file this ya-line reads, no
    /// trusted key signed it, or it names a pre-release.
    Unusable,
    /// No file was received.
    Failed,
    /// A release file was received but could not be kept in the cache.
    Unkept,
}

impl Outcome {
    /// Every outcome.
    pub const ALL: [Outcome; 4] = [
        Outcome::Received,
        Outcome::Unusable,
        Outcome::Failed,
        Outcome::Unkept,
    ];

    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Received => "received",
            Outcome::Unusable => "unusable",
            Outcome::Failed => "failed",
            Outcome::Unkept => "unkept",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.name() == name)
    }
}

/// The last attempt, as noted in the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// When it began.
    pub began: Time,
    /// What it came to; `None` while it runs, or when it was cut short.
    pub outcome: Option<Outcome>,
    /// Why it failed or was not used.
    pub reason: String,
}

/// Why no request was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The build names no release page.
    NoAddress,
    /// The looks ya-line makes by itself are switched off.
    Off,
    /// The daily look is not due.
    NotDue,
    /// Another look runs, and one ya-line makes by itself leaves it to that.
    Busy,
    /// The settings cannot be read, or the cache cannot be written.
    Failure(Failure),
}

/// When a look is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// The user asked for it: at once, and whatever the setting says.
    Asked,
    /// As the Launcher window opens while no Session runs: at once, unless the setting is off.
    Opening,
    /// The Supervisor's daily one: a day after the last attempt, unless the setting is off.
    Daily,
}

/// The last attempt, when one is noted and reads.
pub fn last_attempt(paths: &Paths) -> Option<Attempt> {
    let doc: DocumentMut = fs::read_to_string(attempt_path(paths)).ok()?.parse().ok()?;
    let text = |key: &str| doc.get(key).and_then(|i| i.as_str()).map(str::to_owned);
    Some(Attempt {
        began: Time::parse(&text("began")?).ok()?,
        outcome: text("outcome").and_then(|name| Outcome::from_name(&name)),
        reason: text("reason").unwrap_or_default(),
    })
}

fn note(paths: &Paths, attempt: &Attempt) -> Result<(), Failure> {
    let mut doc = DocumentMut::new();
    doc.insert("began", value(attempt.began.to_string()));
    if let Some(outcome) = attempt.outcome {
        doc.insert("outcome", value(outcome.name()));
    }
    if !attempt.reason.is_empty() {
        doc.insert("reason", value(attempt.reason.as_str()));
    }
    write_whole(&attempt_path(paths), doc.to_string().as_bytes())
}

/// Whether the daily look is due at `now`, after `last`: when nothing was tried yet, a day or more
/// after the last attempt began, or when the last attempt seems to lie more than a day ahead, as
/// after the clock was put back.
pub fn due(last: Option<&Attempt>, now: Time) -> bool {
    last.is_none_or(|last| now.0 >= last.began.0.saturating_add(DAY) || last.began.0 > now.0 + DAY)
}

/// Looks for the latest release, `when` says when, unless the build names no release page or, for
/// a look ya-line makes by itself, the setting is off: then no request is made at all. A release
/// file signed with a trusted key that names a release is kept. The attempt is noted as it begins
/// and again as it ends.
pub fn check(paths: &Paths, when: When) -> Result<Attempt, Refused> {
    let Some(address) = address() else {
        return Err(Refused::NoAddress);
    };
    if when != When::Asked {
        let config = Config::load(paths).map_err(Refused::Failure)?;
        if config.value(CHECK_SETTING) != "true" {
            return Err(Refused::Off);
        }
    }
    let dir = dir(paths);
    fs::create_dir_all(&dir).map_err(|e| Refused::Failure(cache_failed(&e)))?;
    let lock_path = dir.join(".lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| Refused::Failure(cache_failed(&e)))?;
    match when {
        When::Asked => lock
            .lock()
            .map_err(|e| Refused::Failure(cache_failed(&e)))?,
        When::Opening | When::Daily => match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Err(Refused::Busy),
            Err(fs::TryLockError::Error(e)) => return Err(Refused::Failure(cache_failed(&e))),
        },
    }
    // Under the lock: one that waited may find another's attempt just made.
    let began = Time::now();
    if when == When::Daily && !due(last_attempt(paths).as_ref(), began) {
        return Err(Refused::NotDue);
    }
    let mut attempt = Attempt {
        began,
        outcome: None,
        reason: String::new(),
    };
    note(paths, &attempt).map_err(Refused::Failure)?;
    let local = local_mirror();
    let (outcome, reason) = match get(&latest_url(address), local.as_deref()) {
        Err(reason) => (Outcome::Failed, reason),
        Ok(bytes) => match release::read(&bytes, &trusted(local.is_some())) {
            Err(why) => (Outcome::Unusable, why),
            Ok(release) if !release.version.is_release() => (
                Outcome::Unusable,
                format!(
                    "it names {}, a pre-release, which is never offered",
                    release.version
                ),
            ),
            Ok(_) => match write_whole(&kept_path(paths), &bytes) {
                Ok(()) => (Outcome::Received, String::new()),
                Err(failure) => (Outcome::Unkept, failure.reason),
            },
        },
    };
    attempt.outcome = Some(outcome);
    attempt.reason = reason;
    note(paths, &attempt).map_err(Refused::Failure)?;
    drop(lock);
    Ok(attempt)
}

/// One GET of a release file: its body, or why there is none. The reason names the kind of failure
/// only: a transport's own message can carry a proxy's address and its credentials.
fn get(address: &str, local: Option<&str>) -> Result<Vec<u8>, String> {
    let url = http::mirrored(address, local)?;
    // The agent itself is named as the request is, so that a proxy, told the client's name as the
    // tunnel is asked for, learns no more than the server.
    let agent = http::agent_as(&url, Redirects::Follow, CLIENT)?;
    let response = match agent.get(&url).timeout(TIMEOUT).call() {
        Ok(response) => response,
        Err(ureq::Error::Status(code, _)) => {
            return Err(http::refused(code, &status_text(code), address, local));
        }
        Err(ureq::Error::Transport(transport)) => {
            return Err(crate::compatibility::fetch::transport_reason(
                transport.kind(),
            ));
        }
    };
    let mut body = Vec::new();
    response
        .into_reader()
        .take(release::LIMIT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|e| format!("the transfer stopped: {}", e.kind()))?;
    if body.len() > release::LIMIT {
        return Err(format!("the file is larger than {} bytes", release::LIMIT));
    }
    Ok(body)
}

/// The usual words for a status code a release page answers with.
fn status_text(code: u16) -> String {
    match code {
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "",
    }
    .to_owned()
}

/// Writes a file whole or not at all: beside it under another name, synced, then renamed.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let tmp = path.with_extension(format!("part.{}", std::process::id()));
    let result = (|| {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| cache_failed(&e))
}

/// The failure to write a file of the cache. Its reason names the kind of error only, never the
/// file: it goes into the note of the attempt and the session log, which hold no path of the
/// user's.
fn cache_failed(e: &std::io::Error) -> Failure {
    Failure::new(
        codes::DOWNLOAD_CACHE_FAILED,
        format!(
            "what the look found could not be kept in the cache: {}",
            e.kind()
        ),
    )
}

/// Whether this ya-line looks by itself, as records say it: `on`, `off` (the setting is off),
/// `unavailable` (the build names no release page) or `unknown` (the setting cannot be read).
pub fn checking(paths: &Paths) -> &'static str {
    if address().is_none() {
        return "unavailable";
    }
    match Config::load(paths) {
        Ok(config) if config.value(CHECK_SETTING) == "true" => "on",
        Ok(_) => "off",
        Err(_) => "unknown",
    }
}

/// The `update` record: where and whether ya-line looks, the last attempt, the newest release it
/// found, and what an update would download and replace here.
pub fn record(paths: &Paths) -> Record {
    let attempt = last_attempt(paths);
    let release = kept(paths);
    let newest = release.as_ref().map(|r| r.version.to_string());
    let plan = install::plan(paths, release.as_ref());
    let mut record = Record::new(KIND)
        .field("address", address().unwrap_or_default())
        .field("check", checking(paths))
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
                .map_or("", Outcome::name),
        )
        .field(
            "reason",
            attempt
                .as_ref()
                .map(|a| a.reason.as_str())
                .unwrap_or_default(),
        )
        .field("newest", newest.as_deref().unwrap_or_default())
        .field(
            "newer",
            newer_than_this(newest.as_deref().unwrap_or_default()),
        )
        .field(
            "page",
            match (address(), &release) {
                (Some(address), Some(release)) => page_url(address, &release.version),
                _ => String::new(),
            },
        )
        .field("runs-as", plan.runs_as.map_or("", install::Variant::name))
        .field(
            "download",
            plan.asset.as_ref().map_or("", |a| a.name.as_str()),
        )
        .field(
            "size",
            plan.asset
                .as_ref()
                .map(|a| a.size.to_string())
                .unwrap_or_default(),
        );
    match &plan.replaceable {
        Ok(_) => record.push("replaceable", "yes"),
        Err(why) => {
            record.push("replaceable", why.name());
            record.push("why", why.reason());
        }
    }
    record
}

/// `ya-line update`: whether and where ya-line looks, and what it found.
pub fn report(paths: &Paths, out: &mut Out) {
    out.record(&record(paths));
}

/// `ya-line update check`: looks for the latest release now, then reports as `ya-line update`
/// does. With `opening`, it is the look the Launcher window makes as it opens: none when the
/// setting is off or another look runs, which is no failure. Fails without a request when the build
/// names no release page, and when no release file was received or the one received cannot be
/// used.
pub fn check_now(paths: &Paths, opening: bool, out: &mut Out) -> Result<(), Failure> {
    let when = if opening { When::Opening } else { When::Asked };
    let attempt = match check(paths, when) {
        Ok(attempt) => attempt,
        Err(Refused::NoAddress) => {
            return Err(Failure::new(
                codes::UPDATE_NO_ADDRESS,
                "this build was made without YA_LINE_RELEASES_URL",
            ));
        }
        Err(Refused::Off | Refused::Busy) if opening => {
            out.record(&record(paths));
            return Ok(());
        }
        Err(Refused::Off | Refused::NotDue | Refused::Busy) => {
            return Err(Failure::new(
                codes::INTERNAL_UNEXPECTED,
                "a look asked for was taken for one ya-line makes by itself",
            ));
        }
        Err(Refused::Failure(failure)) => return Err(failure),
    };
    out.record(&record(paths));
    match attempt.outcome {
        Some(Outcome::Failed) => Err(Failure::new(codes::UPDATE_CHECK_FAILED, attempt.reason)),
        Some(Outcome::Unusable) => Err(Failure::new(codes::UPDATE_UNUSABLE, attempt.reason)),
        Some(Outcome::Unkept) => Err(Failure::new(codes::DOWNLOAD_CACHE_FAILED, attempt.reason)),
        Some(Outcome::Received) | None => Ok(()),
    }
}

/// `ya-line update open-page`: opens the page of the newest release the last look found, or the
/// release page when it found none, through the Host's opener (`xdg-open`) with the clean child
/// environment, and does not wait for it.
pub fn open_page(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let Some(address) = address() else {
        return Err(Failure::new(
            codes::UPDATE_NO_ADDRESS,
            "this build was made without YA_LINE_RELEASES_URL",
        ));
    };
    let page = match kept(paths) {
        Some(release) => page_url(address, &release.version),
        None => address.to_owned(),
    };
    let mut command = crate::childenv::command("xdg-open", std::iter::empty::<(&str, &str)>());
    command
        .arg(&page)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn().map_err(|e| {
        Failure::new(
            codes::UPDATE_OPEN_FAILED,
            format!("xdg-open could not be started ({e}); the page is {page}"),
        )
    })?;
    // The opener may run for as long as the browser it started; it is left to itself, and a thread
    // reaps it should this command still run when it ends.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    out.record(&Record::new(KIND).field("opened", &page));
    Ok(())
}

/// `ya-line update relaunch`: opens the Launcher window from the AppImage ya-line was last started
/// from, as the tray does, without waiting for it: after an update, that is the new version. The
/// window that asks closes itself once this succeeds.
pub fn relaunch(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    crate::appimage::open_window(paths)
        .map_err(|reason| Failure::new(codes::UPDATE_RELAUNCH_FAILED, reason))?;
    out.record(&Record::new(KIND).field("relaunched", "yes"));
    Ok(())
}

/// The Supervisor's daily look: it looks whether one is due as it starts and every hour after, and
/// looks on a thread of its own, so that a server that does not answer holds nothing up.
#[derive(Debug)]
pub struct Daily {
    next: Instant,
    running: Option<Receiver<Result<Attempt, Refused>>>,
}

impl Default for Daily {
    fn default() -> Self {
        Self::new()
    }
}

impl Daily {
    /// A daily look that looks at once.
    pub fn new() -> Self {
        Self {
            next: Instant::now(),
            running: None,
        }
    }

    /// Starts a look when it is time and none runs; gives what an attempt that ended came to.
    /// Looks that made no request give nothing.
    pub fn tick(&mut self, paths: &Paths) -> Option<Attempt> {
        if let Some(running) = &self.running {
            return match running.try_recv() {
                Ok(result) => {
                    self.running = None;
                    result.ok()
                }
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.running = None;
                    None
                }
            };
        }
        if Instant::now() < self.next {
            return None;
        }
        self.next = Instant::now() + LOOK_AGAIN;
        let (done, running) = mpsc::channel();
        let paths = paths.clone();
        std::thread::spawn(move || {
            let _ = done.send(check(&paths, When::Daily));
        });
        self.running = Some(running);
        None
    }
}

/// `ya-line release-file`, for the tools that publish a release: writes the release file of this
/// version of ya-line and the AppImages at `images` to standard output, signed with the private key
/// read from `key` (`-` for standard input), which must be one this build trusts. Nothing else is
/// written to standard output.
pub fn write_release_file(images: &[PathBuf], key: &Path) -> Result<String, Failure> {
    let failed = |reason: String| Failure::new(codes::UPDATE_RELEASE_FILE_FAILED, reason);
    let pem = if key == Path::new("-") {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| failed(format!("the key could not be read: {e}")))?;
        text
    } else {
        fs::read_to_string(key).map_err(|e| failed(format!("{}: {e}", key.display())))?
    };
    let pair = release::key_pair(&pem).map_err(failed)?;
    if !release_keys().contains(&release::public(&pair)) {
        return Err(failed(format!(
            "the key's public half, {}, is not in release-keys.txt: copies of this build would not \
             believe the file",
            release::hex(&release::public(&pair))
        )));
    }
    let mut assets = Vec::new();
    for image in images {
        let name = image
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| release::is_file_name(n))
            .ok_or_else(|| {
                failed(format!(
                    "{} is not a file name a release holds",
                    image.display()
                ))
            })?
            .to_owned();
        let size = fs::metadata(image)
            .map_err(|e| failed(format!("{}: {e}", image.display())))?
            .len();
        let sha256 =
            install::sha256_of(image).map_err(|e| failed(format!("{}: {e}", image.display())))?;
        assets.push(release::Asset { name, size, sha256 });
    }
    let body = release::body(&Version::this(), &assets);
    let text = release::signed(&body, &[&pair]);
    // What was written must read as every copy will read it.
    release::read(text.as_bytes(), &release_keys()).map_err(failed)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    /// The seed of the test key: the SHA-256 of a sentence that says what it is for.
    fn test_pair() -> Ed25519KeyPair {
        use sha2::Digest;
        let seed = sha2::Sha256::digest(
            "ya-line test release key: trusted only through a mirror on this machine",
        );
        Ed25519KeyPair::from_seed_unchecked(&seed).unwrap()
    }

    #[test]
    fn the_test_key_is_the_public_half_of_the_tests_seed() {
        assert_eq!(test_pair().public_key().as_ref(), TEST_KEY);
    }

    #[test]
    fn the_release_keys_read_and_never_include_the_test_key() {
        let keys = release_keys();
        assert!(!keys.contains(&TEST_KEY));
        assert!(trusted(false).iter().all(|k| *k != TEST_KEY));
        assert!(trusted(true).contains(&TEST_KEY));
    }

    #[test]
    fn addresses_are_those_of_the_release_page() {
        let address = "https://github.com/owner/repo/releases/";
        let version = Version::parse("1.0.1").unwrap();
        assert_eq!(
            latest_url(address),
            "https://github.com/owner/repo/releases/latest/download/ya-line-release.txt"
        );
        assert_eq!(
            asset_url(address, &version, "ya-line-x86_64.AppImage"),
            "https://github.com/owner/repo/releases/download/v1.0.1/ya-line-x86_64.AppImage"
        );
        assert_eq!(
            page_url(address, &version),
            "https://github.com/owner/repo/releases/tag/v1.0.1"
        );
    }

    #[test]
    fn the_daily_look_is_due_a_day_after_the_last() {
        let at = |text: &str| Time::parse(text).unwrap();
        let last = Attempt {
            began: at("2026-12-19T10:00:00Z"),
            outcome: Some(Outcome::Received),
            reason: String::new(),
        };
        assert!(due(None, at("2026-12-19T10:00:00Z")));
        assert!(!due(Some(&last), at("2026-12-20T09:59:59Z")));
        assert!(due(Some(&last), at("2026-12-20T10:00:00Z")));
        // The clock was put back by more than a day.
        assert!(due(Some(&last), at("2026-12-18T09:59:59Z")));
        assert!(!due(Some(&last), at("2026-12-18T10:00:01Z")));
    }

    #[test]
    fn whether_a_version_is_newer_is_said_as_the_status_says_it() {
        assert_eq!(newer_than_this("999.0.0"), "yes");
        assert_eq!(newer_than_this("0.0.1"), "no");
        assert_eq!(newer_than_this(env!("CARGO_PKG_VERSION")), "no");
        assert_eq!(newer_than_this(""), "");
        assert_eq!(newer_than_this("next"), "");
    }

    #[test]
    fn outcomes_have_names_that_read_back() {
        for outcome in Outcome::ALL {
            assert_eq!(Outcome::from_name(outcome.name()), Some(outcome));
        }
    }
}
