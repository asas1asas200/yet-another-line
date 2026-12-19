//! Fetching the Compatibility list: one HTTPS GET of the address the build names, when the user
//! asks (`ya-line compatibility fetch`) and at most once a day from the Supervisor, unless the
//! `compatibility.fetch` setting is off. A build that names no address never fetches.
//!
//! The request carries nothing that tells one user from another: no cookie (ya-line keeps none), no
//! query, no conditional request whose tag a server could make unique, and a client name that is
//! the same for every copy and version of ya-line ([`CLIENT`]). It follows no redirect, so that it
//! is one request to the address and nowhere else. A mirror (`YA_LINE_DOWNLOAD_MIRROR`) is used
//! only when it is on this machine, as for installers: what the list says decides which Runtime
//! ya-line offers to install.
//!
//! A list it receives is kept, in the cache, only when it reads as the schema says and was
//! published later than the list in use; otherwise it is ignored, and the reason is reported to
//! whoever asked and noted with the attempt. Every attempt is noted as it begins, so that a fetch
//! cut short still counts for the day.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use toml_edit::{DocumentMut, value};

use super::{List, Time, in_use};
use crate::codes;
use crate::config::Config;
use crate::http::{self, Redirects};
use crate::out::Failure;
use crate::paths::Paths;

/// The client name the request carries: the same for every copy and version of ya-line.
pub const CLIENT: &str = "ya-line";

/// The most a list may be: more is no list of this format.
const LIMIT: u64 = 1 << 20;

/// How long the request may take in all.
const TIMEOUT: Duration = Duration::from_secs(30);

/// A day, in seconds: the daily fetch waits this long after an attempt.
pub const DAY: u64 = 86_400;

/// How often the Supervisor looks whether the daily fetch is due.
const LOOK_AGAIN: Duration = Duration::from_secs(3600);

/// When a fetch is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// The user asked for it: at once, whenever the last attempt was.
    Asked,
    /// The daily one: only when the last attempt began a day ago or more, and only when no other
    /// fetch runs.
    Daily,
}

/// What an attempt came to. A list that is not newer, or that cannot be used, is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A newer list was received and is now the one in use.
    Updated,
    /// A list was received that was not published later than the list in use: the one in use is
    /// as new as what the project publishes.
    NotNewer,
    /// A list was received that cannot be used: it does not read as the schema this ya-line
    /// understands says, or it is dated ahead of this computer's clock.
    Unusable,
    /// No list was received.
    Failed,
    /// A newer list was received but could not be kept in the cache: the one in use stays.
    Unkept,
}

impl Outcome {
    /// Every outcome.
    pub const ALL: [Outcome; 5] = [
        Outcome::Updated,
        Outcome::NotNewer,
        Outcome::Unusable,
        Outcome::Failed,
        Outcome::Unkept,
    ];

    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Updated => "updated",
            Outcome::NotNewer => "not-newer",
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
    /// Why it was ignored or failed.
    pub reason: String,
}

/// Why no request was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The build names no address.
    NoAddress,
    /// The setting is off.
    Off,
    /// The daily fetch is not due.
    NotDue,
    /// Another fetch runs, and the daily one leaves it to that.
    Busy,
    /// The setting cannot be read, or the cache cannot be written.
    Failure(Failure),
}

/// Where the last attempt is noted.
fn attempt_path(paths: &Paths) -> PathBuf {
    paths
        .cache
        .join("compatibility")
        .join(format!("fetch-{}.toml", super::SCHEMA))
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

/// Whether the daily fetch is due at `now`, after `last`: when nothing was tried yet, a day or
/// more after the last attempt began, or when the last attempt seems to lie more than a day
/// ahead, as after the clock was put back.
pub fn due(last: Option<&Attempt>, now: Time) -> bool {
    last.is_none_or(|last| now.0 >= last.began.0.saturating_add(DAY) || last.began.0 > now.0 + DAY)
}

/// Fetches the list, `when` says when, unless the build names no address or the setting is off:
/// then no request is made at all. A received list that is newer than the list in use and reads
/// as the schema says becomes the one in use. The attempt is noted as it begins and again as it
/// ends.
pub fn fetch(paths: &Paths, when: When) -> Result<Attempt, Refused> {
    let Some(address) = super::address() else {
        return Err(Refused::NoAddress);
    };
    let config = Config::load(paths).map_err(Refused::Failure)?;
    if config.value(super::SETTING) != "true" {
        return Err(Refused::Off);
    }
    let dir = paths.cache.join("compatibility");
    fs::create_dir_all(&dir).map_err(|e| Refused::Failure(cache_failed(&dir, &e)))?;
    let lock_path = dir.join(".lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| Refused::Failure(cache_failed(&lock_path, &e)))?;
    match when {
        When::Asked => lock
            .lock()
            .map_err(|e| Refused::Failure(cache_failed(&lock_path, &e)))?,
        When::Daily => match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Err(Refused::Busy),
            Err(fs::TryLockError::Error(e)) => {
                return Err(Refused::Failure(cache_failed(&lock_path, &e)));
            }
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
    let (outcome, reason) = match get(address) {
        Err(reason) => (Outcome::Failed, reason),
        Ok(bytes) => match judge(&bytes, paths, Time::now()) {
            Err(ignored) => ignored,
            Ok(()) => match write_whole(&super::kept_path(paths), &bytes) {
                Ok(()) => (Outcome::Updated, String::new()),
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

/// Whether a received list may become the one in use: it reads as the schema says, it was not
/// published more than a day ahead of this machine's clock (a list dated far ahead would stay the
/// newest for good), and it was published later than the list in use. Otherwise, how it is
/// ignored, and why.
fn judge(bytes: &[u8], paths: &Paths, now: Time) -> Result<(), (Outcome, String)> {
    let unusable = |why: String| (Outcome::Unusable, why);
    let text = std::str::from_utf8(bytes).map_err(|_| unusable("it is not UTF-8 text".into()))?;
    let received = List::parse(text).map_err(unusable)?;
    if received.published.0 > now.0 + DAY {
        return Err(unusable(format!(
            "it was published at {}, ahead of this computer's clock",
            received.published
        )));
    }
    let current = in_use(paths);
    if received.published <= current.list.published {
        return Err((
            Outcome::NotNewer,
            format!(
                "it was published at {}, not later than the list in use ({}, published at {})",
                received.published,
                current.source.name(),
                current.list.published
            ),
        ));
    }
    Ok(())
}

/// The one GET: its body, or why there is none. The reason names the kind of failure only:
/// a transport's own message can carry a proxy's address and its credentials.
fn get(address: &str) -> Result<Vec<u8>, String> {
    let url = url_for(address, http::mirror())?;
    // The agent itself is named as the request is, so that a proxy, told the client's name as
    // the tunnel is asked for, learns no more than the server.
    let agent = http::agent_as(&url, Redirects::Return, CLIENT)?;
    let response = match agent.get(&url).timeout(TIMEOUT).call() {
        Ok(response) => response,
        Err(ureq::Error::Status(code, _)) => return Err(format!("the server answered {code}")),
        Err(ureq::Error::Transport(transport)) => return Err(transport_reason(transport.kind())),
    };
    match response.status() {
        200 => {}
        code @ 300..=399 => {
            return Err(format!(
                "the server answered {code}, a redirect: the address must name the list itself"
            ));
        }
        code => return Err(format!("the server answered {code}")),
    }
    let mut body = Vec::new();
    response
        .into_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut body)
        .map_err(|e| format!("the transfer stopped: {}", e.kind()))?;
    if body.len() as u64 > LIMIT {
        return Err(format!("the list is larger than {LIMIT} bytes"));
    }
    Ok(body)
}

/// The address the GET goes to: the build's own, or a mirror's (`YA_LINE_DOWNLOAD_MIRROR`) when the
/// mirror is on this machine. Nothing checks what a mirror serves, and the list decides which
/// Runtime ya-line offers to install, so a mirror elsewhere is not used.
fn url_for(address: &str, mirror: Option<String>) -> Result<String, String> {
    http::mirrored(
        address,
        crate::installer::mirror_for_installers(mirror).as_deref(),
    )
}

/// What failed, by the kind of a transport's error.
pub(crate) fn transport_reason(kind: ureq::ErrorKind) -> String {
    use ureq::ErrorKind as K;
    match kind {
        K::Dns => "the server's name could not be resolved",
        K::ConnectionFailed => "the server could not be reached",
        K::Io => "the connection failed",
        K::InvalidProxyUrl | K::ProxyConnect | K::ProxyUnauthorized => {
            "the proxy could not be used"
        }
        K::InsecureRequestHttpsOnly => "the address is not HTTPS",
        K::TooManyRedirects => "the server redirected",
        K::InvalidUrl | K::UnknownScheme => "the address cannot be used",
        K::BadStatus | K::BadHeader | K::HTTP => "the server's answer could not be read",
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
    result.map_err(|e| cache_failed(path, &e))
}

/// The failure to write a file of the cache. Its reason names the kind of error only, never the
/// file: it goes into the note of the attempt, the session log and Doctor's finding, which hold no
/// path of the user's.
fn cache_failed(_path: &Path, e: &std::io::Error) -> Failure {
    Failure::new(
        codes::DOWNLOAD_CACHE_FAILED,
        format!("the list could not be kept in the cache: {}", e.kind()),
    )
}

/// The Supervisor's daily fetch: it looks whether one is due as it starts and every hour after,
/// and fetches on a thread of its own, so that a server that does not answer holds nothing up.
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
    /// A daily fetch that looks at once.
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
            let _ = done.send(fetch(&paths, When::Daily));
        });
        self.running = Some(running);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::url_for;

    #[test]
    fn only_a_mirror_on_this_machine_serves_the_list() {
        let address = "https://lists.example/compatibility-1.json";
        assert_eq!(url_for(address, None).unwrap(), address);
        assert_eq!(
            url_for(address, Some("http://127.0.0.1:8080".into())).unwrap(),
            "http://127.0.0.1:8080/lists.example/compatibility-1.json"
        );
        for elsewhere in ["https://mirror.example/m", "https://10.0.0.1/m"] {
            assert_eq!(url_for(address, Some(elsewhere.into())).unwrap(), address);
        }
    }
}
