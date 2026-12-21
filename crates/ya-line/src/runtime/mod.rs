//! Runtimes: the Wine builds applications run on (ADR 0005).
//!
//! A Managed runtime is named in the manifest by identifier, address and SHA-256. It is downloaded
//! into the cache directory, verified, unpacked with path checks into a partial directory under
//! the data directory and renamed to its identifier only when complete, with a stamp that says
//! what it is. The System runtime (the `wine` on the search path) or a Wine at a path the user
//! gives can be selected instead. The `runtime.selected` setting holds the choice.
//!
//! The Compatibility list in use says which Managed runtime the project recommends today
//! ([`offered`]); the one applications run on moves to it only when the user agrees to the update.
//! Until then the setting's `recommended` stands for the Current runtime ya-line
//! keeps, with the Previous one beside it for a Rollback (`kept`).

pub mod download;
pub mod kept;
pub mod manifest;
pub mod seal;
pub mod unpack;

use std::collections::BTreeSet;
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
use kept::Kept;
use manifest::Capability;
use manifest::{Entry, Manifest};

/// The setting that selects the Runtime.
pub const SETTING: &str = "runtime.selected";
/// The setting's value for the recommended Runtime, the Current one ya-line keeps, and its default.
pub const RECOMMENDED: &str = "recommended";
/// The setting's value for the `wine` on the search path.
pub const SYSTEM: &str = "system";
/// The file in a Managed runtime's directory that records what it is. A directory without it is
/// not a Runtime.
pub const STAMP: &str = "ya-line-runtime.toml";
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
    /// Downloaded by ya-line, as the Runtimes ya-line can install name it.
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
    /// The recommended Runtime: the Current one ya-line keeps ([`recommended_id`]).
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

impl Runtime {
    /// How reports name the Runtime: a Managed runtime by its identifier, the System runtime as
    /// `system`, and a Wine at a path as `path`, never by its path, which can hold the user's name:
    /// Doctor's report goes into Diagnostic reports.
    pub fn report_name(&self) -> &str {
        match self.source {
            Source::Managed => &self.id,
            Source::System => SYSTEM,
            Source::Path => "path",
        }
    }
}

/// [`Runtime::report_name`] for an identifier as a stamp records it.
pub fn report_name_of(id: &str) -> &str {
    if id.starts_with('/') { "path" } else { id }
}

/// Resolves a choice against the disk; `recommended` is the identifier the setting's
/// `recommended` stands for ([`recommended_id`]).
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

/// The selected Runtime, from the configuration. What is recommended is read only when the choice
/// is the recommended Runtime.
pub fn selected(paths: &Paths, config: &Config) -> Result<Runtime, Failure> {
    let choice = Choice::parse(&config.value(SETTING))
        .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
    let recommended = match choice {
        Choice::Recommended => recommended_id(paths)?,
        _ => String::new(),
    };
    Ok(resolve(paths, &recommended, &choice))
}

/// The Runtime Provisioning made the Environment ready with, as its stamp names it, while that
/// Runtime is there. A Session runs on it until it ends: an update, a Rollback or a selection made
/// since does not reach it, on a Prefix that was not brought up to another Wine.
pub fn stamped(paths: &Paths, environment: &crate::environment::Environment) -> Option<Runtime> {
    let stamp = crate::environment::Stamp::read(environment)?;
    let choice = Choice::parse(&stamp.runtime).ok()?;
    Some(resolve(paths, "", &choice)).filter(|runtime| runtime.wine.is_some())
}

/// The Runtimes ya-line can install now and the one the project recommends: those of
/// the Compatibility list in use while it is a fetched copy, newer than this build's, each as this
/// build's manifest names it where it does ([`Manifest::from_list`]); otherwise this build's
/// manifest, which a unit test keeps equal to its built-in list, or the file
/// `YA_LINE_RUNTIME_MANIFEST` names in its place.
pub fn offered(paths: &Paths) -> Result<Manifest, Failure> {
    let in_use = crate::compatibility::in_use(paths);
    match in_use.source {
        crate::compatibility::Source::Fetched => Ok(Manifest::from_list(&in_use.list)),
        crate::compatibility::Source::BuiltIn => Manifest::load(),
    }
}

/// How to install the Managed runtime `id`: as the Runtimes ya-line can install now name it, else
/// as this build's manifest does.
pub fn entry_for(paths: &Paths, id: &str) -> Option<Entry> {
    offered(paths)
        .ok()
        .and_then(|m| m.get(id).cloned())
        .or_else(|| Manifest::load().ok().and_then(|m| m.get(id).cloned()))
}

/// The Managed runtime the setting's `recommended` stands for: the Current runtime
/// ya-line keeps, while it is installed or can be installed again; with none, the recommended one
/// of [`offered`] when it is installed, else the Managed runtime installed last, else that
/// recommended one, which Provisioning installs. A recommendation that moves on never makes ya-line
/// download by itself: [`update`] does, when the user asks.
pub fn recommended_id(paths: &Paths) -> Result<String, Failure> {
    recommended_from(paths, offered(paths))
}

/// [`recommended_id`] given what [`offered`] gives now.
fn recommended_from(paths: &Paths, offered: Result<Manifest, Failure>) -> Result<String, Failure> {
    if let Some(current) = Kept::read(paths).current {
        let installable = offered.as_ref().is_ok_and(|m| m.get(&current).is_some())
            || Manifest::load().is_ok_and(|m| m.get(&current).is_some());
        if managed(paths, &current).wine.is_some() || installable {
            return Ok(current);
        }
    }
    let offered = offered?;
    if managed(paths, &offered.recommended).wine.is_some() {
        return Ok(offered.recommended);
    }
    Ok(latest_installed(paths).unwrap_or(offered.recommended))
}

/// The Managed runtime installed last, by its stamp's time.
fn latest_installed(paths: &Paths) -> Option<String> {
    installed(paths)
        .into_iter()
        .filter_map(|(stamp, dir)| {
            let time = fs::metadata(dir.join(STAMP))
                .and_then(|m| m.modified())
                .ok()?;
            Some((time, stamp.id))
        })
        .max()
        .map(|(_, id)| id)
}

/// Records the Runtime the setting's `recommended` stands for as the Current one, once it is
/// installed, while no Current one is recorded that is installed or can be installed again: so
/// that a list that recommends another one later offers it as an update instead of replacing it.
/// It reads the record again under the install lock, so that an update or a Rollback made since
/// the Runtime was resolved is never undone.
pub fn keep_current(paths: &Paths, choice: &Choice, runtime: &Runtime) -> Result<(), Failure> {
    if *choice != Choice::Recommended || runtime.source != Source::Managed || runtime.wine.is_none()
    {
        return Ok(());
    }
    let _lock = install_lock(paths)?;
    let kept = Kept::read(paths);
    let usable = kept.current.as_ref().is_some_and(|current| {
        managed(paths, current).wine.is_some() || entry_for(paths, current).is_some()
    });
    if usable {
        return Ok(());
    }
    Kept {
        current: Some(runtime.id.clone()),
        previous: kept.previous.filter(|p| *p != runtime.id),
    }
    .write(paths)
}

/// The file that names the Runtime update the Supervisor last told of in a Native notification,
/// so that it tells of each once (`docs/session.md`).
fn told_path(paths: &Paths) -> PathBuf {
    paths.data.join("runtime-update.told")
}

/// The Runtime update the Supervisor last told of, by the identifier of the Runtime it offered; none
/// when it told of none, or the file cannot be read.
pub fn told(paths: &Paths) -> Option<String> {
    let text = fs::read_to_string(told_path(paths)).ok()?;
    Some(text.trim().to_owned()).filter(|id| !id.is_empty())
}

/// Notes that the Supervisor told of the update to the Runtime `id`: written beside the file and
/// renamed into place, so that a reader never finds half of it.
pub fn note_told(paths: &Paths, id: &str) -> std::io::Result<()> {
    let path = told_path(paths);
    fs::create_dir_all(&paths.data)?;
    let partial = path.with_extension("told.new");
    fs::write(&partial, format!("{id}\n"))?;
    fs::rename(&partial, &path)
}

/// The Runtime the list in use recommends, when the selection would move to it with an update: the
/// selection is the recommended Runtime or a Managed one, and that one is another.
pub fn update_offer(paths: &Paths, config: &Config) -> Option<Entry> {
    let choice = Choice::parse(&config.value(SETTING)).ok()?;
    let offered = offered(paths);
    let in_use = match &choice {
        Choice::Recommended => recommended_from(paths, offered.clone()).ok()?,
        _ => String::new(),
    };
    offer_from(&choice, &in_use, &offered.ok()?)
}

/// [`update_offer`] given the choice, the identifier `recommended` stands for (for that choice)
/// and what [`offered`] gives now. A patched Runtime whose overlay this build does not carry is not
/// offered, as its install would be refused (`runtime/overlay-missing`): a list fetched from the
/// project can recommend a revision only a newer ya-line carries, which that ya-line offers.
fn offer_from(choice: &Choice, recommended: &str, offered: &Manifest) -> Option<Entry> {
    let in_use = match choice {
        Choice::Recommended => recommended,
        Choice::Managed(id) => id.as_str(),
        Choice::System | Choice::Path(_) => return None,
    };
    let offer = offered.recommended();
    let installable = !offer.patched || offer.overlay.is_some();
    (offered.recommended != in_use && installable).then(|| offer.clone())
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
    wine_version_within(wine, VERSION_TIMEOUT)
}

/// [`wine_version`], for a `wine` that answers within `limit`.
fn wine_version_within(wine: &Path, limit: Duration) -> Result<String, String> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", wine.display());
    let answer: fs::File =
        rustix::fs::memfd_create("ya-line-wine-version", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|e| failed(&e))?
            .into();
    let mut child = crate::childenv::wine_tool_command(wine, [("WINEDEBUG", "-all")])
        .arg("--version")
        .stdout(answer.try_clone().map_err(|e| failed(&e))?)
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| failed(&e))?;
    let deadline = Instant::now() + limit;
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
                    limit.as_secs()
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
    /// ya-line's overlay as it went in (ADR 0009), each file as `PATH SHA256`; none for a plain
    /// one.
    pub overlay: Vec<String>,
}

/// An entry's overlay as a stamp records it.
fn overlay_lines(entry: &Entry) -> Vec<String> {
    entry
        .overlay
        .iter()
        .flat_map(|o| &o.files)
        .map(|f| format!("{} {}", f.path, f.sha256))
        .collect()
}

/// Whether a Runtime installed as `stamp` records is `entry` as this build installs it: the same
/// archive and, when this build carries the Runtime's overlay, that overlay as it went in. A patched
/// one this build does not carry is taken as an earlier ya-line installed it, overlay and all, and a
/// plain one never passes for it.
fn installed_as(stamp: &Stamp, entry: &Entry) -> bool {
    stamp.id == entry.id
        && stamp.sha256 == entry.sha256
        && match (&entry.overlay, entry.patched) {
            (Some(_), _) => stamp.overlay == overlay_lines(entry),
            (None, true) => !stamp.overlay.is_empty(),
            (None, false) => true,
        }
}

/// Whether the Managed runtime `id` is installed with other files than this build's manifest names
/// for it, as its stamp records them: another archive, or another overlay, as an earlier build put
/// in under an identifier whose files changed before a release froze them (`docs/runtime.md`). Not
/// for one that is not installed, nor for one only a fetched list names, whatever the list says of
/// it now. Provisioning installs such a Runtime again ([`install`]), and nothing is claimed of its
/// fixes meanwhile ([`capabilities`]).
pub fn installed_otherwise(paths: &Paths, id: &str) -> bool {
    let Some(stamp) = read_stamp(&paths.runtimes().join(id)) else {
        return false;
    };
    Manifest::load().is_ok_and(|m| m.get(id).is_some_and(|entry| !installed_as(&stamp, entry)))
}

/// What `entry` declares its Managed runtime does, unless the Runtime is installed, as `stamp`
/// records it, with other files than the entry names ([`installed_as`]): of those nothing is
/// claimed.
fn declared(entry: Option<Entry>, stamp: Option<&Stamp>) -> Option<BTreeSet<Capability>> {
    entry
        .filter(|entry| stamp.is_none_or(|stamp| installed_as(stamp, entry)))
        .and_then(|entry| entry.capabilities)
}

fn read_stamp(dir: &Path) -> Option<Stamp> {
    let doc: DocumentMut = fs::read_to_string(dir.join(STAMP)).ok()?.parse().ok()?;
    let text = |key: &str| doc.get(key).and_then(|i| i.as_str()).map(str::to_owned);
    Some(Stamp {
        overlay: doc
            .get("overlay")
            .and_then(|i| i.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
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
    let overlay = overlay_lines(entry);
    if !overlay.is_empty() {
        doc.insert(
            "overlay",
            value(overlay.iter().collect::<toml_edit::Array>()),
        );
    }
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
fn record(
    paths: &Paths,
    runtime: &Runtime,
    selected: &str,
    recommended: bool,
    version: Option<&str>,
) -> Record {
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
        .field(
            "capabilities",
            manifest::capabilities_text(capabilities(paths, runtime).as_ref()),
        )
}

/// What `runtime` does for the application that a plain Wine does not, as far as this build can
/// tell: a Managed runtime as the manifest declares it, whatever a fetched list says of it; `None`
/// for one only a fetched list names, for one installed with other files than the manifest names for
/// it ([`installed_otherwise`]), for the System runtime and for a Wine at a path, which ya-line does
/// not look into (`docs/runtime.md`).
pub fn capabilities(paths: &Paths, runtime: &Runtime) -> Option<BTreeSet<Capability>> {
    match runtime.source {
        Source::Managed => declared(
            entry_for(paths, &runtime.id),
            read_stamp(&paths.runtimes().join(&runtime.id)).as_ref(),
        ),
        Source::System | Source::Path => None,
    }
}

/// What a person misses on a Runtime that lacks a capability.
fn symptom(capability: Capability) -> &'static str {
    match capability {
        Capability::Calls => "calls do not start",
        Capability::ColourEmoji => "emoji show in one colour",
        Capability::VideoMessages => "videos are sent as files",
        Capability::MonitorLayouts => {
            "clicks miss when the screens do not begin at the top-left corner of the desktop"
        }
        Capability::TiledWindows => {
            "windows grow over the screen once a tiling window manager has tiled them"
        }
        Capability::DroppedFiles => "files dragged in from outside the shared folders are not sent",
        Capability::WorkArea => {
            "a maximized window does not stay maximized once a panel or a dock has changed"
        }
        Capability::PastedFiles => "files copied in a file manager cannot be pasted into a chat",
        Capability::FileChooser => "the file dialogs are Wine's own, not the desktop's",
        Capability::ScreenCapture => {
            "the capture tool sees no screen on Wayland, and what it draws lies off the pointer"
        }
    }
}

/// One sentence on what does not work on a Runtime with these capabilities, `None` when it has
/// them all: what it lacks, or, when ya-line cannot tell, what a Wine without ya-line's fixes
/// lacks.
pub fn lacking(capabilities: Option<&BTreeSet<Capability>>) -> Option<String> {
    let join = |missing: Vec<&str>| match missing.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    };
    match capabilities {
        None => Some(format!(
            "ya-line cannot tell whether this Wine has ya-line's fixes for the application: without them \
             {}.",
            join(Capability::ALL.into_iter().map(symptom).collect())
        )),
        Some(has) => {
            let missing: Vec<&str> = Capability::ALL
                .into_iter()
                .filter(|c| !has.contains(c))
                .map(symptom)
                .collect();
            (!missing.is_empty()).then(|| {
                format!(
                    "This Runtime lacks ya-line's fixes for the application: {}.",
                    join(missing)
                )
            })
        }
    }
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

/// `ya-line runtime list`: every installed Managed runtime, the recommended one, the System runtime
/// when there is one, and the selected one, each with its Wine version as it answers now; a
/// Managed runtime also with what ya-line keeps it as and the space it takes.
pub fn list(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let manifest = offered(paths)?;
    let kept = Kept::read(paths);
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
        let managed = runtime.source == Source::Managed;
        let is_recommended = managed && runtime.id == manifest.recommended;
        let kept_as = match () {
            () if !managed => "",
            () if kept.current.as_deref() == Some(runtime.id.as_str()) => "current",
            () if kept.previous.as_deref() == Some(runtime.id.as_str()) => "previous",
            () => "",
        };
        let size = if managed && runtime.wine.is_some() {
            crate::places::measure(&paths.runtimes().join(&runtime.id))
                .ok()
                .flatten()
                .map(|bytes| bytes.to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        out.record(
            &record(
                paths,
                runtime,
                is_selected(runtime, chosen.as_ref()),
                is_recommended,
                version.as_deref(),
            )
            .field("kept", kept_as)
            .field("size", size),
        );
    }
    Ok(())
}

/// `ya-line runtime manifest`: one `manifest` record for each Runtime the manifest names, for build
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
                    "overlay_source",
                    entry
                        .overlay
                        .as_ref()
                        .map(|o| o.source.as_str())
                        .unwrap_or(""),
                )
                .field(
                    "overlay_source_sha256",
                    entry
                        .overlay
                        .as_ref()
                        .map(|o| o.source_sha256.as_str())
                        .unwrap_or(""),
                )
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

/// `ya-line runtime use`: selects a Runtime after checking that it is there and runs.
pub fn select(paths: &Paths, raw: &str, out: &mut Out) -> Result<(), Failure> {
    let entry = Config::edit(paths, SETTING, raw)?;
    out.record(&crate::cli::config_record(&entry));
    let config = Config::load(paths)?;
    let chosen = selected(paths, &config)?;
    let version = chosen.wine.as_deref().and_then(|w| wine_version(w).ok());
    let recommended = chosen.source == Source::Managed
        && offered(paths).is_ok_and(|m| m.recommended == chosen.id);
    out.record(&record(
        paths,
        &chosen,
        "yes",
        recommended,
        version.as_deref(),
    ));
    // What the application misses on it, for the person who chose it.
    if let Some(sentence) = lacking(capabilities(paths, &chosen).as_ref()) {
        out.text(&sentence);
    }
    Ok(())
}

/// `ya-line runtime update`: installs the Runtime the list in use recommends, unless it is
/// installed and answers already, and makes it the Current runtime, keeping the one it moves away
/// from as the Previous one. A Session may run meanwhile: the new Runtime is a
/// directory of its own, and it takes effect at the next start. A selection of a Managed runtime by
/// identifier becomes `recommended` again; the System runtime or a path stays selected. Then the
/// Managed runtimes no longer kept are removed. The record reports the new Runtime as it answers
/// now.
pub fn update(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    // Settings that cannot be read hide the selection, not the Runtimes: the update goes on, and
    // the record says the selection is unknown.
    let choice = Config::load(paths)
        .ok()
        .and_then(|config| Choice::parse(&config.value(SETTING)).ok());
    // The Managed runtime in use before the update, read before the new one is installed: once it
    // is, the recommended Runtime may already resolve to it.
    let from = match &choice {
        Some(Choice::Recommended) => recommended_id(paths)
            .ok()
            .filter(|id| managed(paths, id).wine.is_some()),
        Some(Choice::Managed(id)) => Some(id.clone()),
        Some(Choice::System | Choice::Path(_)) | None => None,
    };
    let entry = offered(paths)?.recommended().clone();
    install(paths, &entry, out)?;
    if matches!(choice, Some(Choice::Managed(_))) {
        let edited = Config::edit(paths, SETTING, RECOMMENDED)?;
        out.record(&crate::cli::config_record(&edited));
    }
    {
        let _lock = install_lock(paths)?;
        let kept = Kept::read(paths).updated(&entry.id, from.as_deref());
        kept.write(paths)?;
        // Settings that cannot be read may select a Runtime by identifier: nothing is removed.
        if choice.is_some() {
            remove_unkept(paths, &kept, &entry.id);
        }
    }
    let runtime = managed(paths, &entry.id);
    let version = runtime.wine.as_deref().and_then(|w| wine_version(w).ok());
    let chosen = selected_if_known(paths);
    out.record(&record(
        paths,
        &runtime,
        is_selected(&runtime, chosen.as_ref()),
        true,
        version.as_deref(),
    ));
    Ok(())
}

/// `ya-line runtime rollback`: makes the Previous runtime the Current one again, and the Current
/// one the Previous, so that the next start runs on the one from before the last update;
/// another selection becomes `recommended`. Refused when no Runtime was kept from before, or
/// when it no longer answers. The record reports the Runtime now selected.
pub fn rollback(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let lock = install_lock(paths)?;
    let back = Kept::read(paths).rolled_back().ok_or_else(|| {
        Failure::new(
            codes::RUNTIME_NO_PREVIOUS,
            "no Runtime was kept from before an update",
        )
    })?;
    let id = back
        .current
        .clone()
        .expect("what is kept after a Rollback has a Current runtime");
    let runtime = managed(paths, &id);
    let wine = runtime.wine.clone().ok_or_else(|| {
        Failure::new(
            codes::RUNTIME_NOT_FOUND,
            format!("{id}, kept from before the last update, is no longer installed"),
        )
    })?;
    let version =
        wine_version(&wine).map_err(|why| Failure::new(codes::RUNTIME_NOT_RUNNABLE, why))?;
    // The setting first and the record last, so that a Rollback cut short between the two is done
    // again, not undone, when it is asked for again. Settings that cannot be read are left as they
    // are, and the record says the selection is unknown.
    if Config::load(paths).is_ok_and(|config| config.value(SETTING) != RECOMMENDED) {
        let edited = Config::edit(paths, SETTING, RECOMMENDED)?;
        out.record(&crate::cli::config_record(&edited));
    }
    back.write(paths)?;
    drop(lock);
    let recommended = offered(paths).is_ok_and(|m| m.recommended == id);
    let chosen = selected_if_known(paths);
    out.record(&record(
        paths,
        &runtime,
        is_selected(&runtime, chosen.as_ref()),
        recommended,
        Some(&version),
    ));
    Ok(())
}

/// The Environments by name.
fn environments(paths: &Paths) -> Vec<crate::environment::Environment> {
    let Ok(dir) = fs::read_dir(paths.data.join("environments")) else {
        return Vec::new();
    };
    dir.filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .map(|name| crate::environment::Environment::new(paths, &name))
        .collect()
}

/// The Managed runtimes the Sessions that run now were started on, by their Environments' stamps:
/// a Session with a Supervisor, or one whose programs run without one.
fn used_by_sessions(paths: &Paths) -> BTreeSet<String> {
    environments(paths)
        .into_iter()
        .filter(|env| {
            crate::session::supervised(paths, &env.name)
                || !crate::procs::members(&env.prefix()).is_empty()
        })
        .filter_map(|env| crate::environment::Stamp::read(&env))
        .map(|stamp| stamp.runtime)
        .collect()
}

/// Removes the Managed runtimes ya-line no longer keeps: every one but the Current and the Previous
/// runtime, `installed` (the one an update just installed), the one the settings select, and any a
/// running Session was started on. Nothing is removed while a Provisioning runs, or when the
/// settings cannot be read; a Runtime it cannot remove stays until the next update, and nothing
/// fails for it. The caller holds the install lock.
fn remove_unkept(paths: &Paths, kept: &Kept, installed_now: &str) {
    let runtimes = paths.runtimes();
    if environments(paths)
        .iter()
        .any(|env| crate::environment::lock_held(&env.provision_lock()))
    {
        return;
    }
    let Ok(config) = Config::load(paths) else {
        return;
    };
    let mut keep: BTreeSet<String> = kept.current.iter().chain(&kept.previous).cloned().collect();
    keep.insert(installed_now.to_owned());
    if let Ok(selected) = selected(paths, &config)
        && selected.source == Source::Managed
    {
        keep.insert(selected.id);
    }
    keep.extend(used_by_sessions(paths));
    let ids: Vec<String> = installed(paths).into_iter().map(|(s, _)| s.id).collect();
    for id in kept::to_remove(&ids, &keep) {
        // Renamed first, so that a removal cut short leaves no half Runtime under its name: what
        // starts with this is removed by the next install.
        let aside = runtimes.join(format!("{REPLACED}{id}-{}", std::process::id()));
        if fs::rename(runtimes.join(&id), &aside).is_ok() {
            let _ = fs::remove_dir_all(&aside);
        }
    }
}

/// Holds the Runtimes' install lock, waiting for another holder, for as long as the file lives:
/// installs, removals and every change to the kept record take it.
pub(crate) fn install_lock(paths: &Paths) -> Result<fs::File, Failure> {
    install_lock_with(paths, fs::File::lock)
}

/// [`install_lock`], with `wait` waiting for another holder.
fn install_lock_with(
    paths: &Paths,
    wait: impl FnMut(&fs::File) -> std::io::Result<()>,
) -> Result<fs::File, Failure> {
    let path = paths.runtimes().join(LOCK);
    crate::environment::lock_file(&path, wait).map_err(|e| unpack_failed(&path, &e))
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
    install_with(paths, entry, out, false)
}

/// Installs a Managed runtime again, whether or not it answers: Repair's, for a Runtime that is
/// not the tree ya-line installed ([`seal::verify`]). The new one takes the old one's place in one
/// step, as an update's does.
pub fn reinstall(paths: &Paths, entry: &Entry, out: &mut Out) -> Result<PathBuf, Failure> {
    install_with(paths, entry, out, true)
}

/// Records a Managed runtime's tree as it is now ([`seal::seal`]), after the LINE step signed its
/// libraries; nothing for a Runtime ya-line did not install.
pub fn reseal(paths: &Paths, runtime: &Runtime) -> Result<(), Failure> {
    if runtime.source != Source::Managed {
        return Ok(());
    }
    let dir = paths.runtimes().join(&runtime.id);
    if !dir.join(STAMP).is_file() {
        return Ok(());
    }
    seal::seal(&dir).map_err(|e| {
        Failure::new(
            codes::RUNTIME_UNPACK_FAILED,
            format!("the record of the Runtime's files: {}", e.kind()),
        )
    })
}

fn install_with(
    paths: &Paths,
    entry: &Entry,
    out: &mut Out,
    again: bool,
) -> Result<PathBuf, Failure> {
    let runtimes = paths.runtimes();
    let _lock = download::one_at_a_time(&runtimes.join(LOCK), codes::RUNTIME_UNPACK_FAILED, out)?;
    // Holding the lock, no other install is under way: what is partial was interrupted.
    remove_leftovers(&runtimes);
    let dir = runtimes.join(&entry.id);
    let answers = || {
        let wine = dir.join("bin/wine");
        is_executable(&wine) && wine_version(&wine).is_ok()
    };
    // Installed already, as this build installs it ([`installed_as`]), and it answers.
    if !again && read_stamp(&dir).is_some_and(|s| installed_as(&s, entry)) && answers() {
        return Ok(dir);
    }
    let download = download::Download {
        url: &entry.url,
        sha256: &entry.sha256,
        size: entry.size,
    };
    // The full AppImage carries an archive: one that is the archive the Runtimes' list names is
    // unpacked from there, and nothing is downloaded; one that is not, or cannot be read, is no use,
    // and says so before the download.
    let carried = carried_archive(entry).and_then(|path| {
        let (used, reason) = match download::verified(&download, &path, out) {
            Ok(true) => (true, ""),
            Ok(false) => (false, "it is not the archive the list names"),
            Err(_) => (false, "it cannot be read"),
        };
        let mut record = Record::new(CARRIED_KIND)
            .field("runtime", entry.id.as_str())
            .field("used", if used { "yes" } else { "no" });
        if !used {
            record = record.field("reason", reason);
        }
        out.record(&record);
        used.then_some(path)
    });
    let archive = match &carried {
        Some(path) => path.clone(),
        None => download::fetch(&download, &paths.downloads(), out)?,
    };
    let partial = runtimes.join(format!("{PARTIAL}{}-{}", entry.id, std::process::id()));
    let result = unpack_into(&archive, entry, &partial, &dir, out);
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result?;
    // The Runtime is complete; a downloaded archive is no longer needed. A carried one is the
    // image's.
    if carried.is_none() {
        let _ = fs::remove_file(&archive);
    }
    Ok(dir)
}

/// Where the full AppImage carries a Managed runtime's archive, from the root of its tree
/// (`docs/appimage.md`): under the file name of its address.
pub const CARRIED: &str = "usr/share/ya-line/runtimes";

/// Where the AppImage carries the overlay of each Runtime that has one, under its identifier
/// (ADR 0009).
pub const OVERLAY: &str = "usr/share/ya-line/runtime-overlay";

/// The variable that names a directory holding each Runtime's overlay under its identifier, for a
/// ya-line that runs from no image, as tests and builds from a checkout do.
pub const OVERLAY_VAR: &str = "YA_LINE_RUNTIME_OVERLAY";

/// Where the files of `id`'s overlay are: under `YA_LINE_RUNTIME_OVERLAY`, else in the image
/// ya-line runs from; none for a ya-line that runs from no image.
fn overlay_dir(id: &str) -> Option<PathBuf> {
    let base = match std::env::var_os(OVERLAY_VAR) {
        Some(dir) => PathBuf::from(dir),
        None => crate::appimage::tree()?.join(OVERLAY),
    };
    Some(base.join(id))
}

/// Puts each file of the entry's overlay in place of the archive's in the unpacked Runtime
/// `partial`: copied beside its place, checked there against the manifest's SHA-256, given the
/// archive's permissions, and renamed into place, so that nothing unchecked ever stands there and
/// a link of the archive's in its place is replaced, not written through.
fn apply_overlay(entry: &Entry, partial: &Path) -> Result<(), Failure> {
    apply_overlay_from(entry, partial, overlay_dir(&entry.id))
}

/// [`apply_overlay`] with the overlay's files in `dir`.
fn apply_overlay_from(entry: &Entry, partial: &Path, dir: Option<PathBuf>) -> Result<(), Failure> {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(overlay) = &entry.overlay else {
        return Ok(());
    };
    let dir = dir.ok_or_else(|| {
        Failure::new(
            codes::RUNTIME_OVERLAY_MISSING,
            format!(
                "{} is patched by ya-line, and only the AppImage carries its overlay",
                entry.id
            ),
        )
    })?;
    for file in &overlay.files {
        let to = partial.join(&file.path);
        let mode = to
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file())
            .map_or(0o755, |m| m.permissions().mode() & 0o7777);
        let parent = to.parent().unwrap_or(partial);
        fs::create_dir_all(parent).map_err(|e| unpack_failed(parent, &e))?;
        let mut source = fs::File::open(dir.join(&file.path)).map_err(|e| {
            Failure::new(
                codes::RUNTIME_OVERLAY_MISSING,
                format!("the overlay's {} for {}: {}", file.path, entry.id, e.kind()),
            )
        })?;
        let copy = parent.join(format!(".ya-line-overlay-{}", std::process::id()));
        fs::File::create(&copy)
            .and_then(|mut written| std::io::copy(&mut source, &mut written))
            .map_err(|e| unpack_failed(&copy, &e))?;
        if seal::digest(&copy).ok().as_deref() != Some(file.sha256.as_str()) {
            let _ = fs::remove_file(&copy);
            return Err(Failure::new(
                codes::RUNTIME_OVERLAY_MISMATCH,
                format!(
                    "the overlay's {} for {} is not the one this version names",
                    file.path, entry.id
                ),
            ));
        }
        fs::set_permissions(&copy, fs::Permissions::from_mode(mode))
            .map_err(|e| unpack_failed(&copy, &e))?;
        fs::rename(&copy, &to).map_err(|e| unpack_failed(&to, &e))?;
    }
    Ok(())
}

/// The record kind that tells whether the archive the full AppImage carries was used.
pub const CARRIED_KIND: &str = "carried";

/// The archive of `entry` that the tree this ya-line runs in carries, if it carries one by that
/// name.
pub fn carried_archive(entry: &Entry) -> Option<PathBuf> {
    let name = entry
        .url
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())?;
    let path = crate::appimage::tree()?.join(CARRIED).join(name);
    path.is_file().then_some(path)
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
    // ya-line's overlay goes in before the Runtime is asked its version and sealed (ADR 0009); a
    // patched Runtime whose overlay this build does not carry is not installed plain.
    if entry.patched && entry.overlay.is_none() {
        return Err(Failure::new(
            codes::RUNTIME_OVERLAY_MISSING,
            format!(
                "{} is patched by ya-line, and this ya-line does not carry its overlay",
                entry.id
            ),
        ));
    }
    apply_overlay(entry, partial)?;
    let version =
        wine_version(&wine).map_err(|why| Failure::new(codes::RUNTIME_NOT_RUNNABLE, why))?;
    // What the Runtime holds, file by file, for Repair to compare it with.
    seal::seal(partial).map_err(|e| {
        Failure::new(
            codes::RUNTIME_UNPACK_FAILED,
            format!("the record of the Runtime's files: {}", e.kind()),
        )
    })?;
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

/// Removes what interrupted installs left behind, unless an install is under way, for which it
/// does not wait. Where no Runtime was ever installed, it makes nothing.
pub(crate) fn remove_interrupted(paths: &Paths) {
    let runtimes = paths.runtimes();
    let under_way = |_: &fs::File| Err(std::io::ErrorKind::WouldBlock.into());
    if runtimes.join(LOCK).is_file()
        && let Ok(_lock) = install_lock_with(paths, under_way)
    {
        remove_leftovers(&runtimes);
    }
}

/// Removes what interrupted installs left behind; the caller holds the install lock.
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
        // The kept record's temporary file, which a write cut short leaves.
        let temporary = name
            .strip_prefix(kept::FILE)
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
        if temporary {
            let _ = fs::remove_file(entry.path());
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
    offered: Option<(OfferedFrom, Result<Manifest, Failure>)>,
}

/// What the Runtimes ya-line can install are read from: the fetched list's and the manifest file's
/// identities, and the manifest variable; they are read again only when one of these changes.
type OfferedFrom = (
    Option<FileIdentity>,
    Option<FileIdentity>,
    Option<std::ffi::OsString>,
);

/// What tells a file apart from what was there before: its device, inode, change of content and
/// length.
type FileIdentity = (u64, u64, i64, i64, u64);

fn file_identity(path: &Path) -> Option<FileIdentity> {
    let meta = fs::metadata(path).ok()?;
    Some((
        meta.dev(),
        meta.ino(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.len(),
    ))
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
    /// The keys `runtime.id`, `runtime.source`, `runtime.state`, `runtime.version` and
    /// `runtime.capabilities` (as [`capabilities`] tells them), and those of the update the list in
    /// use offers (`runtime.update`, `runtime.update.version`, `runtime.update.size`) and of the
    /// Previous runtime (`runtime.previous`), every one present in every record so a merging
    /// reader never keeps a stale value.
    pub fn fields(&mut self, paths: &Paths) -> [(&'static str, String); 9] {
        let offered = self.offered(paths);
        let choice = Config::load(paths).and_then(|config| {
            Choice::parse(&config.value(SETTING))
                .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))
        });
        let recommended = match &choice {
            Ok(Choice::Recommended) => recommended_from(paths, offered.clone()),
            _ => Ok(String::new()),
        };
        let (Ok(choice), Ok(recommended)) = (choice, recommended) else {
            return [
                ("runtime.id", String::new()),
                ("runtime.source", String::new()),
                ("runtime.state", state::UNKNOWN.into()),
                ("runtime.version", String::new()),
                ("runtime.capabilities", manifest::capabilities_text(None)),
                ("runtime.update", String::new()),
                ("runtime.update.version", String::new()),
                ("runtime.update.size", String::new()),
                ("runtime.previous", String::new()),
            ];
        };
        let runtime = resolve(paths, &recommended, &choice);
        // As [`capabilities`] tells them, from what was read already.
        let capabilities = match runtime.source {
            Source::Managed => declared(
                offered
                    .as_ref()
                    .ok()
                    .and_then(|m| m.get(&runtime.id).cloned())
                    .or_else(|| {
                        Manifest::load()
                            .ok()
                            .and_then(|m| m.get(&runtime.id).cloned())
                    }),
                read_stamp(&paths.runtimes().join(&runtime.id)).as_ref(),
            ),
            Source::System | Source::Path => None,
        };
        let offer = offered
            .as_ref()
            .ok()
            .and_then(|offered| offer_from(&choice, &recommended, offered));
        let previous = Kept::read(paths)
            .previous
            .filter(|id| managed(paths, id).wine.is_some())
            .unwrap_or_default();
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
            (
                "runtime.capabilities",
                manifest::capabilities_text(capabilities.as_ref()),
            ),
            (
                "runtime.update",
                offer.as_ref().map(|e| e.id.clone()).unwrap_or_default(),
            ),
            (
                "runtime.update.version",
                offer.as_ref().map(|e| e.wine.clone()).unwrap_or_default(),
            ),
            // What the update downloads: nothing when that Runtime is kept already, or carried
            // by the full AppImage this ya-line runs from.
            (
                "runtime.update.size",
                offer
                    .as_ref()
                    .map(|e| {
                        if managed(paths, &e.id).wine.is_some() || carried_archive(e).is_some() {
                            "0".to_owned()
                        } else {
                            e.size.to_string()
                        }
                    })
                    .unwrap_or_default(),
            ),
            ("runtime.previous", previous),
        ]
    }

    /// What [`offered`] gives now, read again only when what it is read from has changed.
    fn offered(&mut self, paths: &Paths) -> Result<Manifest, Failure> {
        let from = (
            file_identity(&crate::compatibility::kept_path(paths)),
            std::env::var_os(manifest::MANIFEST_VAR).and_then(|f| file_identity(Path::new(&f))),
            std::env::var_os(manifest::MANIFEST_VAR),
        );
        if self
            .offered
            .as_ref()
            .is_none_or(|(known, _)| *known != from)
        {
            self.offered = Some((from, offered(paths)));
        }
        self.offered.as_ref().expect("read just now").1.clone()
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

#[cfg(test)]
mod tests {

    /// An entry whose overlay is the one file `lib/x.so` with `content`'s SHA-256.
    fn overlaid(content: &[u8]) -> Entry {
        use sha2::{Digest, Sha256};
        Entry {
            id: "o-1".into(),
            wine: "1".into(),
            url: "https://example.org/o.tar.xz".into(),
            sha256: "0".repeat(64),
            size: 1,
            unpacked: None,
            root: "o".into(),
            patched: true,
            capabilities: Some(std::collections::BTreeSet::new()),
            overlay: Some(manifest::Overlay {
                source: "https://example.org/wine-1.tar.xz".into(),
                source_sha256: "1".repeat(64),
                files: vec![manifest::OverlayFile {
                    path: "lib/x.so".into(),
                    sha256: format!("{:x}", Sha256::digest(content)),
                    size: content.len() as u64,
                }],
            }),
        }
    }

    #[test]
    fn the_overlay_replaces_the_archive_s_file_keeping_its_mode_and_never_writes_through_a_link() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, partial) = (tmp.path().join("overlay"), tmp.path().join("partial"));
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::write(dir.join("lib/x.so"), b"patched").unwrap();
        fs::create_dir_all(partial.join("lib")).unwrap();
        fs::write(partial.join("lib/x.so"), b"plain").unwrap();
        // Neither the mode a new file gets nor the overlay's own.
        fs::set_permissions(partial.join("lib/x.so"), fs::Permissions::from_mode(0o750)).unwrap();
        fs::set_permissions(dir.join("lib/x.so"), fs::Permissions::from_mode(0o600)).unwrap();
        apply_overlay_from(&overlaid(b"patched"), &partial, Some(dir.clone())).unwrap();
        assert_eq!(fs::read(partial.join("lib/x.so")).unwrap(), b"patched");
        let mode = fs::metadata(partial.join("lib/x.so"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o750);
        // Nothing of the copy is left beside it.
        assert_eq!(fs::read_dir(partial.join("lib")).unwrap().count(), 1);
        // A link in the archive's place is replaced; what it led to stays as it was.
        let target = tmp.path().join("elsewhere");
        fs::write(&target, b"theirs").unwrap();
        fs::remove_file(partial.join("lib/x.so")).unwrap();
        std::os::unix::fs::symlink(&target, partial.join("lib/x.so")).unwrap();
        apply_overlay_from(&overlaid(b"patched"), &partial, Some(dir)).unwrap();
        assert!(
            fs::symlink_metadata(partial.join("lib/x.so"))
                .unwrap()
                .is_file()
        );
        assert_eq!(fs::read(partial.join("lib/x.so")).unwrap(), b"patched");
        assert_eq!(fs::read(&target).unwrap(), b"theirs");
    }

    #[test]
    fn a_wine_that_never_answers_is_given_up_after_the_limit_with_all_it_started() {
        let tmp = tempfile::tempdir().unwrap();
        let (wine, pid) = (tmp.path().join("wine"), tmp.path().join("pid"));
        let script = format!(
            "#!/bin/sh\nsleep 300 &\necho $! > {}\nwait\n",
            pid.display()
        );
        fs::write(&wine, script).unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
        let answer = wine_version_within(&wine, Duration::from_secs(1)).unwrap_err();
        assert!(
            answer.ends_with("did not answer within 1 seconds"),
            "{answer}"
        );
        // A process told to end runs until it gets the processor to end, and stays a zombie until
        // whoever took it in waits for it. One nothing ended sleeps on.
        let pid = fs::read_to_string(&pid).unwrap().trim().to_owned();
        let lives = || {
            fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
                let state = stat.rsplit(')').next().unwrap_or_default().trim();
                !state.starts_with(['Z', 'X'])
            })
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while lives() {
            assert!(
                Instant::now() < deadline,
                "what the hanging wine started still runs"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn an_overlay_that_is_not_there_or_not_the_one_named_stops_the_install() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, partial) = (tmp.path().join("overlay"), tmp.path().join("partial"));
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::write(dir.join("lib/x.so"), b"something else").unwrap();
        fs::create_dir_all(partial.join("lib")).unwrap();
        fs::write(partial.join("lib/x.so"), b"plain").unwrap();
        let err =
            apply_overlay_from(&overlaid(b"patched"), &partial, Some(dir.clone())).unwrap_err();
        assert_eq!(err.code, codes::RUNTIME_OVERLAY_MISMATCH);
        assert_eq!(
            fs::read(partial.join("lib/x.so")).unwrap(),
            b"plain",
            "the archive's file changed"
        );
        assert_eq!(
            fs::read_dir(partial.join("lib")).unwrap().count(),
            1,
            "a copy was left"
        );
        let err = apply_overlay_from(&overlaid(b"patched"), &partial, None).unwrap_err();
        assert_eq!(err.code, codes::RUNTIME_OVERLAY_MISSING);
        let err = apply_overlay_from(
            &overlaid(b"patched"),
            &partial,
            Some(tmp.path().join("none")),
        )
        .unwrap_err();
        assert_eq!(err.code, codes::RUNTIME_OVERLAY_MISSING);
        // A Runtime with no overlay is left as unpacked.
        let mut plain = overlaid(b"patched");
        plain.overlay = None;
        apply_overlay_from(&plain, &partial, None).unwrap();
        assert_eq!(fs::read(partial.join("lib/x.so")).unwrap(), b"plain");
    }
    use super::*;
    use crate::compatibility::{List, Time};

    /// A Managed runtime installed under `paths` as `id`: its stamp and a `wine` that answers.
    fn install_fake(paths: &Paths, id: &str) {
        let dir = paths.runtimes().join(id);
        fs::create_dir_all(dir.join("bin")).unwrap();
        let wine = dir.join("bin/wine");
        fs::write(&wine, "#!/bin/sh\necho wine-9.99\n").unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(
            dir.join(STAMP),
            format!(
                "id = \"{id}\"\nwine = \"9.99\"\nsha256 = \"{}\"\n",
                "0".repeat(64)
            ),
        )
        .unwrap();
    }

    /// Keeps a fetched list, newer than the built-in one, that names the built-in list's first
    /// Runtime under each of `ids` and recommends the first of them.
    fn fetched(paths: &Paths, ids: &[&str]) {
        let built_in = List::built_in();
        let pin = &built_in.runtimes[0];
        let runtimes: Vec<serde_json::Value> = ids
            .iter()
            .map(|id| {
                serde_json::json!({
                    "id": id, "wine": pin.wine, "url": pin.url, "sha256": pin.sha256,
                    "size": pin.size, "unpacked": pin.unpacked, "root": pin.root,
                })
            })
            .collect();
        let list = serde_json::json!({
            "schema": 1,
            "published": Time(built_in.published.0 + 60).to_string(),
            "recommended": ids[0],
            "runtimes": runtimes,
            "applications": {},
        });
        let path = crate::compatibility::kept_path(paths);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, list.to_string()).unwrap();
    }

    fn config(paths: &Paths, selected: &str) -> Config {
        fs::create_dir_all(&paths.config).unwrap();
        fs::write(
            paths.config_file(),
            format!("schema = 1\n\n[runtime]\nselected = \"{selected}\"\n"),
        )
        .unwrap();
        Config::load(paths).unwrap()
    }

    fn kept(current: Option<&str>, previous: Option<&str>) -> Kept {
        Kept {
            current: current.map(str::to_owned),
            previous: previous.map(str::to_owned),
        }
    }

    #[test]
    fn recommended_stands_for_the_current_runtime_and_the_list_offers_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        fetched(&paths, &["wine-b", "wine-a"]);
        install_fake(&paths, "wine-a");
        kept(Some("wine-a"), None).write(&paths).unwrap();
        assert_eq!(offered(&paths).unwrap().recommended, "wine-b");
        assert_eq!(recommended_id(&paths).unwrap(), "wine-a");
        let config = config(&paths, RECOMMENDED);
        assert_eq!(
            update_offer(&paths, &config).map(|e| e.id),
            Some("wine-b".into())
        );
        // Once the Current runtime is the recommended one, nothing is offered.
        kept(Some("wine-b"), Some("wine-a")).write(&paths).unwrap();
        install_fake(&paths, "wine-b");
        assert_eq!(recommended_id(&paths).unwrap(), "wine-b");
        assert_eq!(update_offer(&paths, &config), None);
    }

    /// Dates a fake Runtime's installation, by its stamp's time.
    fn installed_at(paths: &Paths, id: &str, seconds: u64) {
        let stamp = fs::File::options()
            .write(true)
            .open(paths.runtimes().join(id).join(STAMP))
            .unwrap();
        stamp
            .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
    }

    #[test]
    fn with_nothing_kept_an_installed_runtime_is_used_before_one_is_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        fetched(&paths, &["wine-c", "wine-a", "wine-b"]);
        // Nothing installed: the recommended one, which Provisioning installs.
        assert_eq!(recommended_id(&paths).unwrap(), "wine-c");
        // Others installed, as by a ya-line from before the Runtimes were kept: the one installed
        // last.
        install_fake(&paths, "wine-a");
        installed_at(&paths, "wine-a", 2_000);
        install_fake(&paths, "wine-b");
        installed_at(&paths, "wine-b", 1_000);
        assert_eq!(recommended_id(&paths).unwrap(), "wine-a");
        // The recommended one installed too, before the others: it.
        install_fake(&paths, "wine-c");
        installed_at(&paths, "wine-c", 500);
        assert_eq!(recommended_id(&paths).unwrap(), "wine-c");
        // A Current runtime that is gone and that no list names is passed over.
        kept(Some("wine-gone"), None).write(&paths).unwrap();
        assert_eq!(recommended_id(&paths).unwrap(), "wine-c");
        // One that is gone but can be installed again stays the Current runtime.
        kept(Some("wine-a"), None).write(&paths).unwrap();
        fs::remove_dir_all(paths.runtimes().join("wine-a")).unwrap();
        assert_eq!(recommended_id(&paths).unwrap(), "wine-a");
    }

    #[test]
    fn the_runtime_in_use_becomes_the_current_one_only_while_no_usable_one_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        install_fake(&paths, "wine-a");
        let a = managed(&paths, "wine-a");
        keep_current(&paths, &Choice::Recommended, &a).unwrap();
        assert_eq!(Kept::read(&paths), kept(Some("wine-a"), None));
        // A start that resolved its Runtime before an update was made never undoes the update.
        kept(Some("wine-a"), Some("wine-z")).write(&paths).unwrap();
        install_fake(&paths, "wine-b");
        let b = managed(&paths, "wine-b");
        keep_current(&paths, &Choice::Recommended, &b).unwrap();
        assert_eq!(Kept::read(&paths), kept(Some("wine-a"), Some("wine-z")));
        // A Current runtime that is gone, and that no list names, gives way.
        kept(Some("wine-gone"), Some("wine-z"))
            .write(&paths)
            .unwrap();
        keep_current(&paths, &Choice::Recommended, &b).unwrap();
        assert_eq!(Kept::read(&paths), kept(Some("wine-b"), Some("wine-z")));
        // A Runtime selected by identifier, or one that is not installed, is not recorded.
        Kept::default().write(&paths).unwrap();
        keep_current(&paths, &Choice::Managed("wine-a".into()), &a).unwrap();
        keep_current(&paths, &Choice::Recommended, &managed(&paths, "wine-c")).unwrap();
        assert_eq!(Kept::read(&paths), Kept::default());
    }

    #[test]
    fn a_fetched_list_never_has_an_installed_runtime_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        let own = Manifest::load().unwrap().recommended().clone();
        install_fake(&paths, &own.id);
        write_stamp(&paths.runtimes().join(&own.id), &own, "9.99").unwrap();
        install_fake(&paths, "wine-b");
        // The list gives both Runtimes an archive that is not the one either was installed from.
        fetched(&paths, &[&own.id, "wine-b"]);
        let list = crate::compatibility::kept_path(&paths);
        let another = "a".repeat(64);
        let text = fs::read_to_string(&list).unwrap();
        let text = text.replace(&List::built_in().runtimes[0].sha256, &another);
        fs::write(&list, text).unwrap();
        let archive = |id: &str| entry_for(&paths, id).unwrap().sha256;
        assert_eq!(archive("wine-b"), another);
        // This build's manifest stands for the one it names, and what only a list says of the other
        // is no reason to install it again.
        assert_eq!(archive(&own.id), own.sha256);
        assert!(!installed_otherwise(&paths, &own.id));
        assert!(!installed_otherwise(&paths, "wine-b"));
    }

    #[test]
    fn nothing_is_offered_for_the_system_runtime_or_a_path_and_a_managed_choice_is_compared() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        fetched(&paths, &["wine-b", "wine-a"]);
        assert_eq!(update_offer(&paths, &config(&paths, SYSTEM)), None);
        assert_eq!(update_offer(&paths, &config(&paths, "/opt/wine")), None);
        assert_eq!(
            update_offer(&paths, &config(&paths, "wine-a")).map(|e| e.id),
            Some("wine-b".into())
        );
        assert_eq!(update_offer(&paths, &config(&paths, "wine-b")), None);
    }

    #[test]
    fn a_patched_runtime_this_build_has_no_overlay_for_is_not_offered() {
        let runtime = |id: &str, digit: &str| {
            format!(
                "\n[[runtime]]\nid = \"{id}\"\nwine = \"1.0\"\nurl = \"https://downloads.example/{id}.tar.xz\"\n\
                 sha256 = \"{}\"\nsize = 1000\nroot = \"{id}\"\n",
                digit.repeat(64)
            )
        };
        let manifest = Manifest::parse(&format!(
            "schema = 1\nrecommended = \"wine-b\"\n{}{}",
            runtime("wine-a", "0"),
            runtime("wine-b", "1")
        ))
        .unwrap();
        let a = Choice::Managed("wine-a".into());
        assert_eq!(
            offer_from(&a, "", &manifest).map(|e| e.id),
            Some("wine-b".into())
        );
        // As a list fetched from the project names a revision only a newer ya-line carries.
        let mut patched = manifest.clone();
        for entry in patched.runtimes.iter_mut().filter(|e| e.id == "wine-b") {
            entry.patched = true;
        }
        assert_eq!(offer_from(&a, "", &patched), None);
    }

    #[test]
    fn what_a_runtime_lacks_is_said_in_one_sentence_and_nothing_for_one_with_every_fix() {
        // Each fix's symptom, in the order of Capability::ALL.
        const SYMPTOMS: [&str; 10] = [
            "calls do not start",
            "emoji show in one colour",
            "videos are sent as files",
            "clicks miss when the screens do not begin at the top-left corner of the desktop",
            "windows grow over the screen once a tiling window manager has tiled them",
            "files dragged in from outside the shared folders are not sent",
            "a maximized window does not stay maximized once a panel or a dock has changed",
            "files copied in a file manager cannot be pasted into a chat",
            "the file dialogs are Wine's own, not the desktop's",
            "the capture tool sees no screen on Wayland, and what it draws lies off the pointer",
        ];
        let listed = |from: usize| {
            let (last, first) = SYMPTOMS[from..].split_last().unwrap();
            format!("{}, and {last}", first.join(", "))
        };
        let all: BTreeSet<Capability> = Capability::ALL.into();
        assert_eq!(lacking(Some(&all)), None);
        assert_eq!(
            lacking(Some(&BTreeSet::new())),
            Some(format!(
                "This Runtime lacks ya-line's fixes for the application: {}.",
                listed(0)
            ))
        );
        assert_eq!(
            lacking(Some(&[Capability::Calls].into())),
            Some(format!(
                "This Runtime lacks ya-line's fixes for the application: {}.",
                listed(1)
            ))
        );
        // The third revision of ya-line's Runtime, before the X11 driver's fixes.
        let third: BTreeSet<Capability> = Capability::ALL[..3].iter().copied().collect();
        assert_eq!(
            lacking(Some(&third)),
            Some(format!(
                "This Runtime lacks ya-line's fixes for the application: {}.",
                listed(3)
            ))
        );
        // A Runtime with the first five fixes alone lacks the files, the work area, the dialogs and
        // the capture.
        let five: BTreeSet<Capability> = Capability::ALL[..5].iter().copied().collect();
        assert_eq!(
            lacking(Some(&five)),
            Some(format!(
                "This Runtime lacks ya-line's fixes for the application: {}.",
                listed(5)
            ))
        );
        let all_but_calls: BTreeSet<Capability> = Capability::ALL
            .into_iter()
            .filter(|c| *c != Capability::Calls)
            .collect();
        assert_eq!(
            lacking(Some(&all_but_calls)).as_deref(),
            Some("This Runtime lacks ya-line's fixes for the application: calls do not start.")
        );
        assert_eq!(
            lacking(None),
            Some(format!(
                "ya-line cannot tell whether this Wine has ya-line's fixes for the application: \
                 without them {}.",
                listed(0)
            ))
        );
    }
}
