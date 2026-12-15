//! Runtimes: the Wine builds applications run on (ADR 0005).
//!
//! A Managed runtime is named in the manifest by identifier, address and SHA-256. It is downloaded
//! into the cache directory, verified, unpacked with path checks into a partial directory under
//! the data directory and renamed to its identifier only when complete, with a stamp that says
//! what it is. The System runtime (the `wine` on the search path) or a Wine at a path the user
//! gives can be selected instead. The `runtime.selected` setting holds the choice.

pub mod download;
pub mod manifest;
pub mod unpack;

use std::fs;
use std::io::{Read as _, Seek as _};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use toml_edit::{DocumentMut, value};

use crate::codes;
use crate::config::Config;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;
use manifest::{Entry, Manifest};

/// The setting that selects the Runtime.
pub const SETTING: &str = "runtime.selected";
/// The setting's value for the manifest's recommended Runtime, and its default.
pub const RECOMMENDED: &str = "recommended";
/// The setting's value for the `wine` on the search path.
pub const SYSTEM: &str = "system";
/// The file in a Managed runtime's directory that records what it is. A directory without it is
/// not a Runtime.
pub const STAMP: &str = "yal-runtime.toml";
/// The record kind each Runtime is reported with.
pub const RECORD: &str = "runtime";

/// Directories being unpacked start with this; they are never a Runtime.
const PARTIAL: &str = ".partial-";
const REPLACED: &str = ".replaced-";
const LOCK: &str = ".lock";
/// How long `wine --version` may take.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a status stream keeps a failed version check before it asks again.
const RETRY_AFTER: Duration = Duration::from_secs(5);

/// Where a Runtime comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Downloaded by yal from the manifest.
    Managed,
    /// The `wine` on the search path.
    System,
    /// A Wine at a path the user gave.
    Path,
}

impl Source {
    /// The source's name in records.
    pub fn name(self) -> &'static str {
        match self {
            Source::Managed => "managed",
            Source::System => "system",
            Source::Path => "path",
        }
    }
}

/// What the setting selects, before looking at the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The manifest's recommended Runtime.
    Recommended,
    /// The `wine` on the search path.
    System,
    /// A Wine at a path: its `wine` loader, or a directory with `bin/wine`.
    Path(PathBuf),
    /// A Managed runtime by identifier.
    Managed(String),
}

impl Choice {
    /// Reads the setting's value.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            RECOMMENDED => Ok(Self::Recommended),
            SYSTEM => Ok(Self::System),
            _ if raw.starts_with('/') => Ok(Self::Path(PathBuf::from(raw))),
            _ if manifest::is_id(raw) => Ok(Self::Managed(raw.to_owned())),
            _ => Err(format!(
                "{SETTING} takes {RECOMMENDED}, {SYSTEM}, the identifier of a Managed runtime \
                 or the absolute path of a Wine"
            )),
        }
    }
}

/// A Runtime as it is on this Host now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    /// Its identifier: a Managed runtime's, `system`, or the path the user gave.
    pub id: String,
    /// Where it comes from.
    pub source: Source,
    /// Its `wine` loader, when it is present.
    pub wine: Option<PathBuf>,
}

/// Resolves a choice against the disk; `recommended` is the manifest's recommended identifier.
pub fn resolve(paths: &Paths, recommended: &str, choice: &Choice) -> Runtime {
    match choice {
        Choice::Recommended => managed(paths, recommended),
        Choice::Managed(id) => managed(paths, id),
        Choice::System => Runtime {
            id: SYSTEM.into(),
            source: Source::System,
            wine: system_wine(),
        },
        Choice::Path(path) => Runtime {
            id: path.display().to_string(),
            source: Source::Path,
            wine: wine_at(path),
        },
    }
}

/// The selected Runtime, from the configuration. The manifest is read only when the choice is
/// the recommended Runtime.
pub fn selected(paths: &Paths, config: &Config) -> Result<Runtime, Failure> {
    let choice = Choice::parse(&config.value(SETTING))
        .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
    let recommended = match choice {
        Choice::Recommended => Manifest::load()?.recommended,
        _ => String::new(),
    };
    Ok(resolve(paths, &recommended, &choice))
}

fn managed(paths: &Paths, id: &str) -> Runtime {
    let dir = paths.runtimes().join(id);
    let wine = Some(dir.join("bin/wine")).filter(|w| dir.join(STAMP).is_file() && is_executable(w));
    Runtime {
        id: id.to_owned(),
        source: Source::Managed,
        wine,
    }
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The `wine` on the search path.
fn system_wine() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("wine"))
        .find(|wine| is_executable(wine))
}

/// The `wine` of a Wine at a path: the loader itself, or `bin/wine` in a directory.
fn wine_at(path: &Path) -> Option<PathBuf> {
    let wine = if path.is_dir() {
        path.join("bin/wine")
    } else {
        path.to_owned()
    };
    is_executable(&wine).then_some(wine)
}

/// Asks a `wine` for its version: `wine --version` answers `wine-11.21`, perhaps followed by more.
///
/// The answer goes to an anonymous file rather than a pipe, so a process the loader leaves behind
/// cannot hold the call open, and the loader runs in a process group of its own, which is ended
/// whole when it does not answer in time.
pub fn wine_version(wine: &Path) -> Result<String, String> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", wine.display());
    let answer: fs::File =
        rustix::fs::memfd_create("yal-wine-version", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|e| failed(&e))?
            .into();
    let mut child = crate::childenv::wine_tool_command(wine, [("WINEDEBUG", "-all")])
        .arg("--version")
        .stdout(answer.try_clone().map_err(|e| failed(&e))?)
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| failed(&e))?;
    let deadline = Instant::now() + VERSION_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
                    let _ =
                        rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} did not answer within {} seconds",
                    wine.display(),
                    VERSION_TIMEOUT.as_secs()
                ));
            }
            Err(e) => return Err(failed(&e)),
        }
    };
    let mut answer = answer;
    let mut text = String::new();
    answer.rewind().map_err(|e| failed(&e))?;
    let _ = answer.take(64 * 1024).read_to_string(&mut text);
    if !status.success() {
        return Err(format!("{} --version failed ({status})", wine.display()));
    }
    text.lines()
        .next()
        .and_then(|line| line.trim().strip_prefix("wine-"))
        .and_then(|rest| rest.split_whitespace().next())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("{} did not answer with a Wine version", wine.display()))
}

/// What a Managed runtime's stamp records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// The identifier it was installed as.
    pub id: String,
    /// The Wine version it reported when it was installed.
    pub wine: String,
    /// The SHA-256 of the archive it came from.
    pub sha256: String,
}

fn read_stamp(dir: &Path) -> Option<Stamp> {
    let doc: DocumentMut = fs::read_to_string(dir.join(STAMP)).ok()?.parse().ok()?;
    let text = |key: &str| doc.get(key).and_then(|i| i.as_str()).map(str::to_owned);
    Some(Stamp {
        id: text("id")?,
        wine: text("wine")?,
        sha256: text("sha256")?,
    })
}

fn write_stamp(dir: &Path, entry: &Entry, wine: &str) -> Result<(), Failure> {
    let mut doc = DocumentMut::new();
    doc.insert("id", value(entry.id.as_str()));
    doc.insert("wine", value(wine));
    doc.insert("sha256", value(entry.sha256.as_str()));
    doc.insert("url", value(entry.url.as_str()));
    let path = dir.join(STAMP);
    let unpack_failed = |e: std::io::Error| {
        Failure::new(
            codes::RUNTIME_UNPACK_FAILED,
            format!("{}: {e}", path.display()),
        )
    };
    let mut file = fs::File::create(&path).map_err(unpack_failed)?;
    std::io::Write::write_all(&mut file, doc.to_string().as_bytes()).map_err(unpack_failed)?;
    file.sync_all().map_err(unpack_failed)
}

/// The Managed runtimes that are installed: directories with a stamp naming them.
pub fn installed(paths: &Paths) -> Vec<(Stamp, PathBuf)> {
    let Ok(dir) = fs::read_dir(paths.runtimes()) else {
        return Vec::new();
    };
    let mut found: Vec<(Stamp, PathBuf)> = dir
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && manifest::is_id(&name)
        })
        .filter_map(|e| {
            let path = e.path();
            let stamp = read_stamp(&path)?;
            (stamp.id == e.file_name().to_string_lossy()).then_some((stamp, path))
        })
        .collect();
    found.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    found
}

/// Refuses a choice that is absent or does not run. The recommended Runtime is always allowed:
/// it is installed when it is needed.
pub fn check_choice(paths: &Paths, raw: &str) -> Result<(), Failure> {
    let choice =
        Choice::parse(raw).map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
    if choice == Choice::Recommended {
        return Ok(());
    }
    let runtime = resolve(paths, "", &choice);
    let wine = runtime.wine.ok_or_else(|| {
        let why = match runtime.source {
            Source::Managed => format!("{} is not installed", runtime.id),
            Source::System => "there is no wine on the search path".to_owned(),
            Source::Path => format!("there is no Wine at {}", runtime.id),
        };
        Failure::new(codes::RUNTIME_NOT_FOUND, why)
    })?;
    wine_version(&wine).map_err(|why| Failure::new(codes::RUNTIME_NOT_RUNNABLE, why))?;
    Ok(())
}

/// The record that reports one Runtime; `selected` is `yes`, `no` or `unknown`.
fn record(runtime: &Runtime, selected: &str, recommended: bool, version: Option<&str>) -> Record {
    let yes = |b: bool| if b { "yes" } else { "no" };
    Record::new(RECORD)
        .field("id", &runtime.id)
        .field("source", runtime.source.name())
        .field("installed", yes(runtime.wine.is_some()))
        .field("selected", selected)
        .field("recommended", yes(recommended))
        .field("version", version.unwrap_or_default())
        .field(
            "path",
            runtime
                .wine
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        )
}

/// The selected Runtime when the configuration can be read; commands that only report use this,
/// so a damaged file does not hide what is installed.
fn selected_if_known(paths: &Paths) -> Option<Runtime> {
    Config::load(paths)
        .and_then(|config| selected(paths, &config))
        .ok()
}

/// The `selected` field of a Runtime's record: `unknown` when the selection cannot be read.
fn is_selected(runtime: &Runtime, chosen: Option<&Runtime>) -> &'static str {
    match chosen {
        None => "unknown",
        Some(c) if c.id == runtime.id && c.source == runtime.source => "yes",
        Some(_) => "no",
    }
}

/// `yal runtime list`: every installed Managed runtime, the recommended one, the System runtime
/// when there is one, and the selected one, each with its Wine version as it answers now.
pub fn list(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let manifest = Manifest::load()?;
    let chosen = selected_if_known(paths);
    let mut runtimes: Vec<Runtime> = installed(paths)
        .into_iter()
        .map(|(stamp, _)| managed(paths, &stamp.id))
        .collect();
    for candidate in [
        Some(managed(paths, &manifest.recommended)),
        chosen.clone(),
        system_wine().map(|wine| Runtime {
            id: SYSTEM.into(),
            source: Source::System,
            wine: Some(wine),
        }),
    ]
    .into_iter()
    .flatten()
    {
        if !runtimes
            .iter()
            .any(|r| r.id == candidate.id && r.source == candidate.source)
        {
            runtimes.push(candidate);
        }
    }
    for runtime in &runtimes {
        let version = runtime.wine.as_deref().and_then(|w| wine_version(w).ok());
        let is_recommended =
            runtime.source == Source::Managed && runtime.id == manifest.recommended;
        out.record(&record(
            runtime,
            is_selected(runtime, chosen.as_ref()),
            is_recommended,
            version.as_deref(),
        ));
    }
    Ok(())
}

/// `yal runtime manifest`: one `manifest` record for each Runtime the manifest names, for build
/// and test tools that fetch the same archives.
pub fn print_manifest(out: &mut Out) -> Result<(), Failure> {
    let manifest = Manifest::load()?;
    for entry in &manifest.runtimes {
        let size = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
        let size_of_archive = entry.size.to_string();
        out.record(
            &Record::new("manifest")
                .field("id", &entry.id)
                .field("wine", &entry.wine)
                .field("url", &entry.url)
                .field("sha256", &entry.sha256)
                .field("size", size_of_archive)
                .field("unpacked", size(entry.unpacked))
                .field(
                    "recommended",
                    if entry.id == manifest.recommended {
                        "yes"
                    } else {
                        "no"
                    },
                ),
        );
    }
    Ok(())
}

/// `yal runtime use`: selects a Runtime after checking that it is there and runs.
pub fn select(paths: &Paths, raw: &str, out: &mut Out) -> Result<(), Failure> {
    let entry = Config::edit(paths, SETTING, raw)?;
    out.record(&crate::cli::config_record(&entry));
    let config = Config::load(paths)?;
    let chosen = selected(paths, &config)?;
    let version = chosen.wine.as_deref().and_then(|w| wine_version(w).ok());
    let recommended = chosen.source == Source::Managed
        && Manifest::load().is_ok_and(|m| m.recommended == chosen.id);
    out.record(&record(&chosen, "yes", recommended, version.as_deref()));
    Ok(())
}

/// `yal runtime update`: installs the recommended Runtime unless it is installed and answers
/// already. The record reports the version it answers with now.
pub fn update(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let manifest = Manifest::load()?;
    let entry = manifest.recommended().clone();
    install(paths, &entry, out)?;
    let runtime = managed(paths, &entry.id);
    let version = runtime.wine.as_deref().and_then(|w| wine_version(w).ok());
    let chosen = selected_if_known(paths);
    out.record(&record(
        &runtime,
        is_selected(&runtime, chosen.as_ref()),
        true,
        version.as_deref(),
    ));
    Ok(())
}

fn unpack_failed(path: &Path, e: &std::io::Error) -> Failure {
    Failure::new(
        codes::RUNTIME_UNPACK_FAILED,
        format!("{}: {e}", path.display()),
    )
}

/// Installs a Managed runtime unless it is installed and answers already, and returns its
/// directory. A Runtime that is installed but no longer answers (a file of it was removed, say)
/// is installed again. One install runs at a time; another reports that it waits, and waits.
pub fn install(paths: &Paths, entry: &Entry, out: &mut Out) -> Result<PathBuf, Failure> {
    let runtimes = paths.runtimes();
    fs::create_dir_all(&runtimes).map_err(|e| unpack_failed(&runtimes, &e))?;
    let lock_path = runtimes.join(LOCK);
    // Opened without truncating, so an update that changes nothing leaves even the lock untouched.
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| unpack_failed(&lock_path, &e))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            crate::progress::Progress::new(crate::progress::Step::Wait, 0).set(0, out);
            lock.lock().map_err(|e| unpack_failed(&lock_path, &e))?;
        }
        Err(fs::TryLockError::Error(e)) => return Err(unpack_failed(&lock_path, &e)),
    }
    // Holding the lock, no other install is under way: what is partial was interrupted.
    remove_leftovers(&runtimes);
    let dir = runtimes.join(&entry.id);
    let answers = || {
        let wine = dir.join("bin/wine");
        is_executable(&wine) && wine_version(&wine).is_ok()
    };
    if read_stamp(&dir).is_some_and(|s| s.id == entry.id && s.sha256 == entry.sha256) && answers() {
        return Ok(dir);
    }
    let archive = download::fetch(
        &download::Download {
            url: &entry.url,
            sha256: &entry.sha256,
            size: entry.size,
        },
        &paths.downloads(),
        out,
    )?;
    let partial = runtimes.join(format!("{PARTIAL}{}-{}", entry.id, std::process::id()));
    let result = unpack_into(&archive, entry, &partial, &dir, out);
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result?;
    // The Runtime is complete; its archive is no longer needed.
    let _ = fs::remove_file(&archive);
    Ok(dir)
}

fn unpack_into(
    archive: &Path,
    entry: &Entry,
    partial: &Path,
    dir: &Path,
    out: &mut Out,
) -> Result<(), Failure> {
    fs::create_dir(partial).map_err(|e| unpack_failed(partial, &e))?;
    unpack::unpack(archive, &entry.root, partial, entry.unpacked, out)?;
    let wine = partial.join("bin/wine");
    if !is_executable(&wine) {
        return Err(Failure::new(
            codes::RUNTIME_UNPACK_FAILED,
            format!("the archive of {} has no bin/wine", entry.id),
        ));
    }
    let version =
        wine_version(&wine).map_err(|why| Failure::new(codes::RUNTIME_NOT_RUNNABLE, why))?;
    write_stamp(partial, entry, &version)?;
    // Everything is on disk before the Runtime appears under its name.
    if let Ok(dir_handle) = fs::File::open(partial) {
        let _ = rustix::fs::syncfs(&dir_handle);
    }
    if dir.symlink_metadata().is_err() {
        return fs::rename(partial, dir).map_err(|e| unpack_failed(dir, &e));
    }
    // An older install under the same identifier gives way. The two change places in one step,
    // so there is no moment without a Runtime under the name, and the old one is removed after.
    let cwd = rustix::fs::CWD;
    match rustix::fs::renameat_with(cwd, partial, cwd, dir, rustix::fs::RenameFlags::EXCHANGE) {
        Ok(()) => {
            let _ = fs::remove_dir_all(partial);
            Ok(())
        }
        Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP) => {
            // A file system that cannot exchange: move the old one aside first.
            let aside =
                partial.with_file_name(format!("{REPLACED}{}-{}", entry.id, std::process::id()));
            fs::rename(dir, &aside).map_err(|e| unpack_failed(dir, &e))?;
            fs::rename(partial, dir).map_err(|e| unpack_failed(dir, &e))?;
            let _ = fs::remove_dir_all(&aside);
            Ok(())
        }
        Err(e) => Err(unpack_failed(dir, &e.into())),
    }
}

/// Removes what interrupted installs left behind.
fn remove_leftovers(runtimes: &Path) {
    let Ok(dir) = fs::read_dir(runtimes) else {
        return;
    };
    for entry in dir.filter_map(Result::ok) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(PARTIAL) || name.starts_with(REPLACED) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The states of the selected Runtime, as the `runtime.state` status key reports them.
pub mod state {
    /// Present and answering with its version.
    pub const READY: &str = "ready";
    /// Not present: not installed, or nothing at the path.
    pub const MISSING: &str = "missing";
    /// Present but not answering with a version.
    pub const BROKEN: &str = "broken";
    /// The selection cannot be read.
    pub const UNKNOWN: &str = "unknown";
}

/// Status keys about the selected Runtime. It remembers versions by the loader's identity, so a
/// status stream does not run Wine every time it looks.
#[derive(Debug, Default)]
pub struct Probe {
    known: Option<Known>,
}

/// A loader's answer, with what identifies the file it came from (device, inode and change time)
/// and when it was asked. A version is kept while the file stays the same; a failure only for a
/// moment, since what made it fail may pass.
#[derive(Debug)]
struct Known {
    wine: PathBuf,
    identity: (u64, u64, i64, i64),
    version: Option<String>,
    asked: Instant,
}

impl Probe {
    /// The keys `runtime.id`, `runtime.source`, `runtime.state` and `runtime.version`, every one
    /// present in every record so a merging reader never keeps a stale value.
    pub fn fields(&mut self, paths: &Paths) -> [(&'static str, String); 4] {
        let chosen = Config::load(paths).and_then(|config| selected(paths, &config));
        let Ok(runtime) = chosen else {
            return [
                ("runtime.id", String::new()),
                ("runtime.source", String::new()),
                ("runtime.state", state::UNKNOWN.into()),
                ("runtime.version", String::new()),
            ];
        };
        let (state, version) = match &runtime.wine {
            None => (state::MISSING, None),
            Some(wine) => match self.version(wine) {
                Some(version) => (state::READY, Some(version)),
                None => (state::BROKEN, None),
            },
        };
        [
            ("runtime.id", runtime.id),
            ("runtime.source", runtime.source.name().into()),
            ("runtime.state", state.into()),
            ("runtime.version", version.unwrap_or_default()),
        ]
    }

    fn version(&mut self, wine: &Path) -> Option<String> {
        let meta = fs::metadata(wine).ok()?;
        let identity = (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec());
        if let Some(known) = &self.known
            && known.wine == wine
            && known.identity == identity
            && (known.version.is_some() || known.asked.elapsed() < RETRY_AFTER)
        {
            return known.version.clone();
        }
        let version = wine_version(wine).ok();
        self.known = Some(Known {
            wine: wine.to_owned(),
            identity,
            version: version.clone(),
            asked: Instant::now(),
        });
        version
    }
}
