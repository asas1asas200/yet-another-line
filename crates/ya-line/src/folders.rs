//! Shared folders and the tidy Prefix: which of the Host's folders the application
//! sees. Windows' personal folders of the Prefix's user, Desktop, Documents, Downloads, Pictures
//! and Videos, are links to the Host's user directories of the same purpose while they are shared,
//! as the Host's own user-directory settings (`user-dirs.dirs`) locate them, and folders inside the
//! Prefix while they are not. Further folders the user shares appear as drives. The Prefix keeps no
//! drive that exposes the Host's root, and Wine's shell lists no `/` among its places. This is
//! tidiness, not a security boundary: a Windows program can still reach any Host path through
//! Wine's `\\?\unix\` names. See `docs/folders.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::config::Config;

/// One of Windows' personal folders ya-line shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Personal {
    /// Its name in settings and records: `downloads`.
    pub id: &'static str,
    /// The folder's name in the Windows user's profile: `Downloads`.
    pub windows: &'static str,
    /// The key of the Host's directory in `user-dirs.dirs`: `XDG_DOWNLOAD_DIR`.
    pub xdg: &'static str,
}

/// The personal folders ya-line shares, in the order the Files tab lists them.
pub const PERSONAL: [Personal; 5] = [
    Personal {
        id: "desktop",
        windows: "Desktop",
        xdg: "XDG_DESKTOP_DIR",
    },
    Personal {
        id: "documents",
        windows: "Documents",
        xdg: "XDG_DOCUMENTS_DIR",
    },
    Personal {
        id: "downloads",
        windows: "Downloads",
        xdg: "XDG_DOWNLOAD_DIR",
    },
    Personal {
        id: "pictures",
        windows: "Pictures",
        xdg: "XDG_PICTURES_DIR",
    },
    Personal {
        id: "videos",
        windows: "Videos",
        xdg: "XDG_VIDEOS_DIR",
    },
];

/// The setting that says whether a personal folder is shared.
pub fn setting(personal: &Personal) -> String {
    format!("folders.{}", personal.id)
}

/// The setting of a folder shared as a drive; its `*` is the drive's letter.
pub const DRIVE_SETTING: &str = "folders.drive.*";

/// The letters a shared folder's drive may take: not `c`, the Prefix's own, nor `z`, which Wine
/// gives the Host's root, nor `a` and `b`.
pub const LETTERS: &str = "defghijklmnopqrstuvwxy";

/// The drive letter a `folders.drive.*` key's last part names: one of [`LETTERS`], alone.
pub fn drive_letter(name: &str) -> Option<char> {
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), None) if LETTERS.contains(letter) => Some(letter),
        _ => None,
    }
}

/// The keys under which Wine's shell lists the Host's root, `/`, among its places, in the Prefix's
/// machine-wide hive: for 64-bit programs, and for 32-bit ones, as LINE's installer is.
pub const UNIX_ROOT_KEYS: [&str; 2] = [
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\Namespace\{9D20AAE8-0625-44B0-9CA7-71889C2254D9}",
    r"Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Explorer\Desktop\Namespace\{9D20AAE8-0625-44B0-9CA7-71889C2254D9}",
];

/// The Host's user directories by their keys in `user-dirs.dirs` (`XDG_DOWNLOAD_DIR`), from the
/// file's text and the home directory `home`, read as GLib reads them: spaces around `=` are
/// allowed, what follows the closing quote is ignored, and a value is `$HOME` followed by a path, or
/// an absolute path. A value of the home directory itself is a directory switched off, as
/// `xdg-user-dirs-update` writes it, and is left out, and so is the Host's root; so is a line the
/// format does not allow.
pub fn parse_user_dirs(text: &str, home: &Path) -> BTreeMap<String, PathBuf> {
    let mut dirs = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(value) = value.trim_start().strip_prefix('"') else {
            continue;
        };
        // The format escapes `"`, `\`, `$` and backquotes with a backslash; the value ends at the
        // first quote that is not escaped.
        let mut unescaped = String::new();
        let mut chars = value.chars();
        let mut closed = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => unescaped.extend(chars.next()),
                '"' => {
                    closed = true;
                    break;
                }
                _ => unescaped.push(c),
            }
        }
        if !closed {
            continue;
        }
        let path = if let Some(rest) = unescaped.strip_prefix("$HOME") {
            if !(rest.is_empty() || rest.starts_with('/')) {
                continue;
            }
            home.join(rest.trim_start_matches('/'))
        } else if unescaped.starts_with('/') {
            PathBuf::from(&unescaped)
        } else {
            continue;
        };
        if path.components().eq(home.components())
            || path.components().eq(Path::new("/").components())
        {
            continue;
        }
        dirs.insert(key.trim().to_owned(), path);
    }
    dirs
}

/// The Host's user directory for each personal folder, by its id, as the launch environment's
/// `user-dirs.dirs` locates it; `None` where it does not.
pub fn host_dirs() -> BTreeMap<&'static str, Option<PathBuf>> {
    let launch = crate::childenv::launch_environment();
    host_dirs_with(|name| {
        launch
            .iter()
            .find(|(n, _)| n.as_os_str() == name)
            .map(|(_, v)| v.clone())
    })
}

/// [`host_dirs`] with the environment's variables given by `var`.
pub fn host_dirs_with(
    var: impl Fn(&str) -> Option<OsString>,
) -> BTreeMap<&'static str, Option<PathBuf>> {
    let home = var("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    let config = var("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.as_ref().map(|h| h.join(".config")));
    let dirs = match (&home, &config) {
        (Some(home), Some(config)) => fs::read_to_string(config.join("user-dirs.dirs"))
            .map(|text| parse_user_dirs(&text, home))
            .unwrap_or_default(),
        _ => BTreeMap::new(),
    };
    PERSONAL
        .iter()
        .map(|p| {
            // As GLib does, for programs from before user directories: a Desktop the settings do
            // not name is `$HOME/Desktop`.
            let fallback = (p.id == "desktop")
                .then(|| home.as_ref().map(|h| h.join("Desktop")))
                .flatten();
            (p.id, dirs.get(p.xdg).cloned().or(fallback))
        })
        .collect()
}

/// The folders shared as drives, by letter, as the settings name them: letters of [`LETTERS`]
/// with an absolute path.
pub fn drives(config: &Config) -> BTreeMap<char, PathBuf> {
    config
        .entries()
        .into_iter()
        .filter_map(|entry| {
            let letter = drive_letter(entry.key.strip_prefix("folders.drive.")?)?;
            if !entry.is_set || entry.value.is_empty() {
                return None;
            }
            let path = PathBuf::from(&entry.value);
            path.is_absolute().then_some((letter, path))
        })
        .collect()
}

/// The first letter a newly shared folder can take, given the drives the settings name and the
/// Prefix's drive links `links`: Wine makes drives of its own, for removable media, which a shared
/// folder must not take.
pub fn free_letter(
    taken: &BTreeMap<char, PathBuf>,
    links: &BTreeMap<char, PathBuf>,
) -> Option<char> {
    LETTERS
        .chars()
        .find(|l| !taken.contains_key(l) && !links.contains_key(l))
}

/// `ya-line folders share`: shares the Host folder `path` as a drive, under the first letter that
/// no setting and no drive of the default Environment's Prefix takes, and reports the setting. A
/// folder a drive shares already keeps its letter.
pub fn share(
    paths: &crate::paths::Paths,
    path: &str,
    out: &mut crate::out::Out,
) -> Result<(), crate::out::Failure> {
    let config = Config::load(paths)?;
    let shared = drives(&config);
    let key = |letter: char| format!("folders.drive.{letter}");
    if let Some(letter) = shared
        .iter()
        .find(|(_, host)| host.as_path() == Path::new(path))
        .map(|(letter, _)| *letter)
    {
        out.record(&crate::cli::config_record(&config.get(&key(letter))?));
        return Ok(());
    }
    let prefix = crate::environment::Environment::new(paths, crate::environment::DEFAULT).prefix();
    let letter = free_letter(&shared, &drive_links(&prefix)).ok_or_else(|| {
        crate::out::Failure::new(
            crate::codes::FOLDERS_NO_FREE_LETTER,
            "every letter from D to Y is taken",
        )
    })?;
    let entry = Config::edit(paths, &key(letter), path)?;
    out.record(&crate::cli::config_record(&entry));
    Ok(())
}

/// A Shared folder as the settings name it and the Host has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// A personal folder's id, or `drive`.
    pub kind: &'static str,
    /// A drive's letter.
    pub letter: Option<char>,
    /// The folder's name in the Prefix: `Downloads`, or `D:`.
    pub windows: String,
    /// Whether the settings share it; a drive is always shared.
    pub shared: bool,
    /// The Host's folder: the user directory or the drive's path; `None` for a personal folder the
    /// Host's settings do not locate.
    pub host: Option<PathBuf>,
    /// What the look at the Host's folder came to; `None` when it was not looked at, as one that is
    /// not shared is not.
    pub look: Option<Look>,
}

/// What a look at a folder came to ([`look`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// The folder is there.
    There,
    /// It is not there, or is no folder.
    Missing,
    /// Its file system gave no answer in time, as one on a server that is out of reach.
    NoAnswer,
}

/// How long a look waits for an answer: a disk that sleeps takes seconds to wake. Provisioning's
/// waits longer ([`folders_within`]).
const LOOK_LIMIT: Duration = Duration::from_secs(10);

/// How long a look waits before it sees again whether its programs have ended.
const LOOK_TICK: Duration = Duration::from_millis(5);

/// Looks at the folders `paths`, all at once, for at most `limit`. A folder of the Host's is
/// looked at here before anything else is asked of it: a file system that gives no answer holds
/// whoever asks it, and may not let them end even when they are killed. So a program of its own
/// asks for each folder, not a thread of ya-line's, which would keep ya-line itself from ending.
fn look(paths: &[PathBuf], limit: Duration) -> Vec<Look> {
    look_with(paths, limit, |path| {
        let mut asking = crate::childenv::command("/bin/sh", std::iter::empty::<(&str, &str)>());
        asking.args(["-c", r#"test -d "$1""#, "sh"]).arg(path);
        asking
    })
}

/// [`look`] for at most `limit`, each folder asked for by the program `asking` gives for it, which
/// ends with 0 when the folder is there and with 1 when it is not. Of one that does neither, as
/// when it cannot be started, ya-line looks itself: no folder is unshared for that.
fn look_with(paths: &[PathBuf], limit: Duration, asking: impl Fn(&Path) -> Command) -> Vec<Look> {
    let itself = |path: &Path| match path.is_dir() {
        true => Look::There,
        false => Look::Missing,
    };
    let deadline = Instant::now() + limit;
    let programs: Vec<_> = paths
        .iter()
        .map(|path| {
            let mut program = asking(path);
            program.stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        })
        .collect();
    let answers = programs.into_iter().zip(paths).map(|(program, path)| {
        let Ok(mut program) = program else {
            return itself(path);
        };
        loop {
            match program.try_wait() {
                Ok(None) if Instant::now() < deadline => std::thread::sleep(LOOK_TICK),
                Ok(None) => {
                    let _ = program.kill();
                    // It may end only once the file system answers, if ever.
                    std::thread::spawn(move || program.wait());
                    return Look::NoAnswer;
                }
                Ok(Some(status)) if status.success() => return Look::There,
                Ok(Some(status)) if status.code() == Some(1) => return Look::Missing,
                _ => return itself(path),
            }
        }
    });
    answers.collect()
}

/// The path of each of the folders `paths` with every link in it followed; `None` for one that is
/// not there or gives no answer within [`LOOK_LIMIT`] ([`look`]).
pub fn real_paths(paths: &[PathBuf]) -> Vec<Option<PathBuf>> {
    look(paths, LOOK_LIMIT)
        .into_iter()
        .zip(paths)
        .map(|(look, path)| {
            (look == Look::There)
                .then(|| fs::canonicalize(path).ok())
                .flatten()
        })
        .collect()
}

/// Why a Host folder that is there cannot be shared into the Prefix `prefix`, if it cannot: it
/// is the Host's root (`root`), which the step keeps out of the Prefix, so a drive of it would be
/// removed as soon as it was made; or it lies inside the Prefix itself (`prefix`), where a link to
/// it would lead to itself.
pub fn refusal(host: &Path, prefix: &Path) -> Option<&'static str> {
    let real = fs::canonicalize(host).ok()?;
    if real == Path::new("/") {
        return Some("root");
    }
    let inside = fs::canonicalize(prefix).is_ok_and(|prefix| real.starts_with(prefix));
    inside.then_some("prefix")
}

/// The profile folder of the Prefix's Windows user.
pub fn profile(prefix: &Path) -> PathBuf {
    prefix
        .join("drive_c/users")
        .join(crate::environment::WINDOWS_USER)
}

/// Whether the profile folder is a link, as in a Prefix someone made by hand around their home: its
/// folders are not the Prefix's, and are left as they are. A profile not made yet is not one.
pub fn profile_is_link(prefix: &Path) -> bool {
    fs::symlink_metadata(profile(prefix)).is_ok_and(|m| m.file_type().is_symlink())
}

impl Folder {
    /// Whether the Host's folder is there, as the look at it found.
    pub fn exists(&self) -> bool {
        self.look == Some(Look::There)
    }

    /// Whether the Prefix is to point at the Host's folder.
    pub fn linked(&self) -> bool {
        self.shared && self.exists()
    }
}

/// Every Shared folder: the five personal folders, shared or not, then the drives, those that are
/// shared looked at on the Host, for at most [`LOOK_LIMIT`]. One that is not is not looked at, so
/// that a folder that gives no answer holds nothing up once it is no longer shared. Settings that
/// cannot be read, `None`, are taken to say the defaults.
pub fn folders(
    config: Option<&Config>,
    host: &BTreeMap<&'static str, Option<PathBuf>>,
) -> Vec<Folder> {
    folders_within(LOOK_LIMIT, config, host)
}

/// [`folders`], with those that are shared looked at for at most `limit`.
pub fn folders_within(
    limit: Duration,
    config: Option<&Config>,
    host: &BTreeMap<&'static str, Option<PathBuf>>,
) -> Vec<Folder> {
    let mut all: Vec<Folder> = PERSONAL
        .iter()
        .map(|p| Folder {
            kind: p.id,
            letter: None,
            windows: p.windows.to_owned(),
            shared: config.is_none_or(|c| c.value(&setting(p)) == "true"),
            host: host.get(p.id).cloned().flatten(),
            look: None,
        })
        .collect();
    let drives = config.map(drives).unwrap_or_default();
    all.extend(drives.into_iter().map(|(letter, path)| Folder {
        kind: "drive",
        letter: Some(letter),
        windows: format!("{}:", letter.to_ascii_uppercase()),
        shared: true,
        host: Some(path),
        look: None,
    }));
    look_at(&mut all, limit, |folder| folder.shared);
    all
}

/// Looks at the Host's folder of each of `folders` that `wanted` names, for at most `limit`
/// ([`look`]).
fn look_at(folders: &mut [Folder], limit: Duration, wanted: impl Fn(&Folder) -> bool) {
    let (folders, paths): (Vec<&mut Folder>, Vec<PathBuf>) = folders
        .iter_mut()
        .filter(|folder| wanted(folder))
        .filter_map(|folder| folder.host.clone().map(|host| (folder, host)))
        .unzip();
    for (folder, look) in folders.into_iter().zip(look(&paths, limit)) {
        folder.look = Some(look);
    }
}

/// The Prefix's drive links, by lowercase letter, with what each points at as written.
pub fn drive_links(prefix: &Path) -> BTreeMap<char, PathBuf> {
    let Ok(entries) = fs::read_dir(prefix.join("dosdevices")) else {
        return BTreeMap::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let mut chars = name.chars();
            let (Some(letter), Some(':'), None) = (chars.next(), chars.next(), chars.next()) else {
                return None;
            };
            let target = fs::read_link(entry.path()).ok()?;
            letter.is_ascii_lowercase().then_some((letter, target))
        })
        .collect()
}

/// The letters of the Prefix's drives that expose the Host's root, but for the drives `ours`, which
/// ya-line made: none of those is looked at, as it stays only for a folder that is shared and not
/// the root.
pub fn root_drives(prefix: &Path, ours: &BTreeSet<char>) -> Vec<char> {
    let dosdevices = prefix.join("dosdevices");
    let (letters, targets): (Vec<char>, Vec<PathBuf>) = drive_links(prefix)
        .into_iter()
        .filter(|(letter, _)| !ours.contains(letter))
        .map(|(letter, target)| (letter, dosdevices.join(target)))
        .unzip();
    letters
        .into_iter()
        .zip(real_paths(&targets))
        .filter(|(_, real)| real.as_deref() == Some(Path::new("/")))
        .map(|(letter, _)| letter)
        .collect()
}

/// What a personal folder of the Prefix's user is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InPrefix {
    /// A link, to what it names.
    Link(PathBuf),
    /// A folder of the Prefix's own.
    Folder,
    /// Nothing, or something else.
    Missing,
}

/// What the personal folder `windows` of the profile `profile` is now.
pub fn in_prefix(profile: &Path, windows: &str) -> InPrefix {
    let path = profile.join(windows);
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::read_link(&path)
            .map(InPrefix::Link)
            .unwrap_or(InPrefix::Missing),
        Ok(meta) if meta.is_dir() => InPrefix::Folder,
        _ => InPrefix::Missing,
    }
}

/// The file in the Environment that records the drive letters ya-line made, so that it removes
/// those alone when they are no longer shared: Wine makes drives of its own, for removable media.
pub fn record_file(environment_dir: &Path) -> PathBuf {
    environment_dir.join("shared-drives")
}

/// The drive letters ya-line made, as recorded.
pub fn recorded(environment_dir: &Path) -> BTreeSet<char> {
    fs::read_to_string(record_file(environment_dir))
        .map(|text| {
            text.lines()
                .filter_map(|line| drive_letter(line.trim()))
                .collect()
        })
        .unwrap_or_default()
}

/// One change the Prefix needs for its Shared folders to be as the settings say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Remove the drive link of this letter, which exposes the Host's root.
    RemoveRootDrive(char),
    /// Make the personal folder a link to the Host's folder; a folder of the Prefix's own with
    /// files in it is first renamed, never emptied.
    Link(&'static str, PathBuf),
    /// Make the personal folder a folder of the Prefix's own, removing the link, never what it
    /// points at.
    Unlink(&'static str),
    /// Make the drive of this letter point at the Host's folder.
    AddDrive(char, PathBuf),
    /// Remove the drive of this letter, which ya-line made and no setting names any more.
    RemoveDrive(char),
}

/// The changes the Prefix `prefix` of the Environment `environment_dir` needs for the Shared
/// folders `folders`; none when it is as they say. A shared folder the Host lacks gets a folder of
/// the Prefix's own, or no drive, and Doctor says why.
pub fn changes(environment_dir: &Path, prefix: &Path, folders: &[Folder]) -> Vec<Change> {
    let ours = recorded(environment_dir);
    let mut changes: Vec<Change> = root_drives(prefix, &ours)
        .into_iter()
        .map(Change::RemoveRootDrive)
        .collect();
    let profile = profile(prefix);
    let personal_folders = folders
        .iter()
        .filter(|f| f.letter.is_none())
        .filter(|_| !profile_is_link(prefix));
    for folder in personal_folders {
        let Some(personal) = PERSONAL.iter().find(|p| p.id == folder.kind) else {
            continue;
        };
        let now = in_prefix(&profile, personal.windows);
        let host = folder
            .host
            .as_ref()
            .filter(|host| folder.linked() && refusal(host, prefix).is_none());
        match host {
            Some(host) => {
                if now != InPrefix::Link(host.clone()) {
                    changes.push(Change::Link(personal.id, host.clone()));
                }
            }
            None => {
                if now != InPrefix::Folder {
                    changes.push(Change::Unlink(personal.id));
                }
            }
        }
    }
    let links = drive_links(prefix);
    let mut wanted = BTreeSet::new();
    for folder in folders {
        let (Some(letter), Some(host)) = (folder.letter, &folder.host) else {
            continue;
        };
        if !folder.exists()
            || refusal(host, prefix).is_some()
            || held_by_another(prefix, letter, host, &ours)
        {
            continue;
        }
        wanted.insert(letter);
        if links.get(&letter) != Some(host) {
            changes.push(Change::AddDrive(letter, host.clone()));
        }
    }
    for letter in ours {
        if !wanted.contains(&letter) && links.contains_key(&letter) {
            changes.push(Change::RemoveDrive(letter));
        }
    }
    changes
}

/// Makes the changes, recording the drive letters ya-line makes before it makes them and the ones
/// it made after, so that a run cut short leaves no drive ya-line would not know as its own.
/// Nothing of the Host's folders is removed: a link is removed, never what it points at.
pub fn apply(
    environment_dir: &Path,
    prefix: &Path,
    folders: &[Folder],
    changes: &[Change],
) -> std::io::Result<()> {
    let dosdevices = prefix.join("dosdevices");
    let profile = profile(prefix);
    let drive = |letter: char| dosdevices.join(format!("{letter}:"));
    let record = |letters: &BTreeSet<char>| {
        let text: String = letters.iter().map(|l| format!("{l}\n")).collect();
        crate::environment::write_atomically(&record_file(environment_dir), &text)
            .map_err(|failure| std::io::Error::other(failure.reason))
    };
    let mut ahead = recorded(environment_dir);
    let before = ahead.len();
    ahead.extend(changes.iter().filter_map(|change| match change {
        Change::AddDrive(letter, _) => Some(*letter),
        _ => None,
    }));
    if ahead.len() > before {
        record(&ahead)?;
    }
    for change in changes {
        match change {
            Change::RemoveRootDrive(letter) | Change::RemoveDrive(letter) => {
                remove_link(&drive(*letter))?;
            }
            Change::AddDrive(letter, host) => {
                fs::create_dir_all(&dosdevices)?;
                let at = drive(*letter);
                if fs::symlink_metadata(&at).is_ok() {
                    remove_link(&at)?;
                }
                std::os::unix::fs::symlink(host, at)?;
            }
            Change::Link(id, host) => {
                let at = profile.join(windows_name(id));
                set_aside(&at)?;
                fs::create_dir_all(&profile)?;
                std::os::unix::fs::symlink(host, at)?;
            }
            Change::Unlink(id) => {
                let at = profile.join(windows_name(id));
                if let Ok(meta) = fs::symlink_metadata(&at) {
                    if meta.file_type().is_symlink() {
                        fs::remove_file(&at)?;
                    } else if !meta.is_dir() {
                        set_aside(&at)?;
                    }
                }
                fs::create_dir_all(&at)?;
            }
        }
    }
    let links = drive_links(prefix);
    let made: BTreeSet<char> = folders
        .iter()
        .filter_map(|f| Some((f.letter?, f.host.as_ref()?)))
        .filter(|(letter, host)| links.get(letter) == Some(host))
        .map(|(letter, _)| letter)
        .collect();
    record(&made)
}

/// Whether the drive `letter` of the Prefix is something ya-line did not make, and does not lead to
/// `host` already: a drive Wine made for a removable medium, say, which a shared folder does not
/// replace; Doctor says so.
pub fn held_by_another(prefix: &Path, letter: char, host: &Path, ours: &BTreeSet<char>) -> bool {
    let at = prefix.join("dosdevices").join(format!("{letter}:"));
    match fs::symlink_metadata(&at) {
        Err(_) => false,
        Ok(meta) if meta.file_type().is_symlink() => {
            !ours.contains(&letter) && fs::read_link(&at).ok().as_deref() != Some(host)
        }
        Ok(_) => true,
    }
}

impl std::fmt::Display for Change {
    /// The change in words that name places in the Prefix only, never the Host's paths, which can
    /// hold the user's name: a step's reason goes into Doctor's report.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let upper = |letter: &char| letter.to_ascii_uppercase();
        match self {
            Change::RemoveRootDrive(letter) => {
                write!(f, "drive {}: exposes the Host's root", upper(letter))
            }
            Change::Link(id, _) => {
                write!(f, "{} is to lead to the Host's folder", windows_name(id))
            }
            Change::Unlink(id) => {
                write!(
                    f,
                    "{} is to be a folder of the Prefix's own",
                    windows_name(id)
                )
            }
            Change::AddDrive(letter, _) => write!(f, "drive {}: is to be added", upper(letter)),
            Change::RemoveDrive(letter) => {
                write!(f, "drive {}: is no longer shared", upper(letter))
            }
        }
    }
}

/// A personal folder that leads to the Host's folder, made a folder of the Prefix's own while an
/// installer runs, and what it led to.
#[derive(Debug)]
pub struct Detached {
    windows: &'static str,
    host: PathBuf,
}

/// Makes each personal folder of the Prefix's user that leads to a Host folder a new, empty folder
/// of the Prefix's own, for an installer to run with: an installer writes a desktop
/// shortcut, as LINE's does, which on the Host's desktop is of no use to anyone. [`reattach`]
/// undoes it; a run cut short in between leaves folders of the Prefix's own, which the Shared
/// folders step links again at the next start.
pub fn detach(prefix: &Path) -> std::io::Result<Vec<Detached>> {
    let profile = profile(prefix);
    let mut detached = Vec::new();
    if profile_is_link(prefix) {
        return Ok(detached);
    }
    for personal in &PERSONAL {
        let at = profile.join(personal.windows);
        if let InPrefix::Link(host) = in_prefix(&profile, personal.windows) {
            fs::remove_file(&at)?;
            fs::create_dir(&at)?;
            detached.push(Detached {
                windows: personal.windows,
                host,
            });
        }
    }
    Ok(detached)
}

/// Links again the folders [`detach`] made the Prefix's own: the shortcuts the installer left in
/// one (`.lnk` files) are removed, with the folders it left empty; anything else it left is set
/// aside as `NAME (kept)`, in the Prefix.
pub fn reattach(prefix: &Path, detached: &[Detached]) -> std::io::Result<()> {
    let profile = profile(prefix);
    for folder in detached {
        let at = profile.join(folder.windows);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.is_dir()) {
            for entry in fs::read_dir(&at)?.filter_map(Result::ok) {
                let shortcut = entry.file_type().is_ok_and(|t| t.is_file())
                    && Path::new(&entry.file_name())
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
                if shortcut {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        set_aside(&at)?;
        std::os::unix::fs::symlink(&folder.host, &at)?;
    }
    Ok(())
}

/// The folders a personal folder's former contents were set aside in, by name: `Pictures (kept)`,
/// `Pictures (kept 2)` and on, in the profile.
pub fn kept_folders(prefix: &Path, windows: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(profile(prefix)) else {
        return Vec::new();
    };
    let mut kept: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            name.strip_prefix(windows)
                .and_then(|rest| rest.strip_prefix(" (kept"))
                .and_then(|rest| rest.strip_suffix(')'))
                .is_some_and(|n| n.is_empty() || n.trim_start().parse::<u32>().is_ok())
        })
        .collect();
    kept.sort();
    kept
}

/// The folder name of a personal folder's id.
fn windows_name(id: &str) -> &'static str {
    PERSONAL
        .iter()
        .find(|p| p.id == id)
        .map_or("", |p| p.windows)
}

/// Removes the link `at`; anything else there is left, and is an error.
fn remove_link(at: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(at) {
        Ok(meta) if meta.file_type().is_symlink() => fs::remove_file(at),
        Ok(_) => Err(std::io::Error::other(format!(
            "{} is not a link",
            at.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Removes the folders under `dir` that hold nothing but empty folders, deepest first, and `dir`
/// itself when it is left empty; never a file, and never through a link. Whether `dir` is gone.
fn remove_empty_folders(dir: &Path) -> bool {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty_folders(&entry.path());
            }
        }
    }
    fs::remove_dir(dir).is_ok()
}

/// Clears the place `at` for a link: a link there is removed, a folder that holds only empty
/// folders too (as `Pictures/Screenshots`, which Wine makes with a Prefix); a folder with files in
/// it, or a file, is renamed to `NAME (kept)`, or `NAME (kept 2)` and on, so that nothing the
/// application saved there is lost, and the `folder` record and Doctor name it.
fn set_aside(at: &Path) -> std::io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(at) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        return fs::remove_file(at);
    }
    if meta.is_dir() && remove_empty_folders(at) {
        return Ok(());
    }
    let name = at
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    for n in 1.. {
        let kept = if n == 1 {
            format!("{name} (kept)")
        } else {
            format!("{name} (kept {n})")
        };
        let place = at.with_file_name(kept);
        if fs::symlink_metadata(&place).is_err() {
            return fs::rename(at, place);
        }
    }
    Ok(())
}

/// A `folder` record for each Shared folder (`docs/records.md`): its kind, a drive's letter, its
/// name in the Prefix, whether it is shared, the Host's folder, whether it is there and gives an
/// answer, and what the Prefix `prefix` has for it now. Those that are not shared are looked at
/// here, as nothing else asks whether they are there.
pub fn records(prefix: &Path, folders: &[Folder]) -> Vec<crate::records::Record> {
    let profile = profile(prefix);
    let links = drive_links(prefix);
    let mut folders = folders.to_vec();
    look_at(&mut folders, LOOK_LIMIT, |folder| !folder.shared);
    folders
        .iter()
        .map(|folder| {
            let in_prefix = match folder.letter {
                Some(letter) => match links.get(&letter) {
                    Some(target) if Some(target) == folder.host.as_ref() => "link",
                    Some(_) => "other-link",
                    None => "missing",
                },
                None => match in_prefix(&profile, &folder.windows) {
                    InPrefix::Link(target) if Some(&target) == folder.host.as_ref() => "link",
                    InPrefix::Link(_) => "other-link",
                    InPrefix::Folder => "folder",
                    InPrefix::Missing => "missing",
                },
            };
            let mut record = crate::records::Record::new("folder")
                .field("kind", folder.kind)
                .field("windows", &folder.windows)
                .field("shared", if folder.shared { "yes" } else { "no" })
                .field(
                    "host",
                    folder
                        .host
                        .as_ref()
                        .map_or_else(String::new, |h| h.display().to_string()),
                )
                .field("exists", if folder.exists() { "yes" } else { "no" })
                .field(
                    "answers",
                    match folder.look {
                        Some(Look::NoAnswer) => "no",
                        _ => "yes",
                    },
                )
                .field("prefix", in_prefix)
                .field(
                    "refused",
                    folder
                        .host
                        .as_ref()
                        .filter(|_| folder.exists())
                        .and_then(|host| refusal(host, prefix))
                        .unwrap_or_default(),
                )
                .field(
                    "kept",
                    if folder.letter.is_none() {
                        kept_folders(prefix, &folder.windows).join(", ")
                    } else {
                        String::new()
                    },
                );
            if let Some(letter) = folder.letter {
                record = record.field("letter", letter.to_string());
            }
            record
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_dirs_are_read_as_xdg_user_dirs_writes_them() {
        let home = Path::new("/home/someone");
        let text = "# This file is written by xdg-user-dirs-update\n\
                    XDG_DESKTOP_DIR=\"$HOME/Desktop\"\n\
                    XDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n\
                    XDG_DOCUMENTS_DIR=\"/data/docs\"\n\
                    XDG_PICTURES_DIR=\"$HOME\"\n\
                    XDG_VIDEOS_DIR=\"$HOME/My \\\"Videos\\\"\"\n\
                    XDG_MUSIC_DIR=$HOME/Music\n\
                    XDG_TEMPLATES_DIR=\"$HOMEX/t\"\n\
                    XDG_PUBLICSHARE_DIR=\"relative\"\n";
        let dirs = parse_user_dirs(text, home);
        assert_eq!(dirs["XDG_DESKTOP_DIR"], home.join("Desktop"));
        assert_eq!(dirs["XDG_DOWNLOAD_DIR"], home.join("Téléchargements"));
        assert_eq!(dirs["XDG_DOCUMENTS_DIR"], PathBuf::from("/data/docs"));
        assert_eq!(dirs["XDG_VIDEOS_DIR"], home.join("My \"Videos\""));
        // Switched off, unquoted, not under $HOME, relative: none.
        for key in [
            "XDG_PICTURES_DIR",
            "XDG_MUSIC_DIR",
            "XDG_TEMPLATES_DIR",
            "XDG_PUBLICSHARE_DIR",
        ] {
            assert!(!dirs.contains_key(key), "{key}: {dirs:?}");
        }
    }

    #[test]
    fn the_host_dirs_come_from_the_config_home_or_the_home() {
        let dir = tempfile::tempdir().expect("a directory");
        let home = dir.path().join("home");
        let config = home.join(".config");
        fs::create_dir_all(&config).expect("a folder");
        fs::write(
            config.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n",
        )
        .expect("the file");
        let var = |name: &str| (name == "HOME").then(|| home.clone().into_os_string());
        let dirs = host_dirs_with(var);
        assert_eq!(dirs["downloads"], Some(home.join("Downloads")));
        // A Desktop the file does not name is `$HOME/Desktop`, as GLib takes it; the others none.
        assert_eq!(dirs["desktop"], Some(home.join("Desktop")));
        assert_eq!(dirs["videos"], None);
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).expect("a folder");
        fs::write(
            elsewhere.join("user-dirs.dirs"),
            "XDG_DESKTOP_DIR=\"$HOME/Bureau\"\n",
        )
        .expect("the file");
        let var = |name: &str| match name {
            "HOME" => Some(home.clone().into_os_string()),
            "XDG_CONFIG_HOME" => Some(elsewhere.clone().into_os_string()),
            _ => None,
        };
        let dirs = host_dirs_with(var);
        assert_eq!(dirs["desktop"], Some(home.join("Bureau")));
        assert_eq!(dirs["downloads"], None);
    }

    fn folder(kind: &'static str, shared: bool, host: Option<PathBuf>) -> Folder {
        let personal = PERSONAL.iter().find(|p| p.id == kind);
        looked_at(Folder {
            kind,
            letter: None,
            windows: personal.map_or_else(String::new, |p| p.windows.to_owned()),
            shared,
            host,
            look: None,
        })
    }

    fn drive(letter: char, host: PathBuf) -> Folder {
        looked_at(Folder {
            kind: "drive",
            letter: Some(letter),
            windows: format!("{}:", letter.to_ascii_uppercase()),
            shared: true,
            host: Some(host),
            look: None,
        })
    }

    /// `folder` as [`folders`] gives it.
    fn looked_at(mut folder: Folder) -> Folder {
        look_at(std::slice::from_mut(&mut folder), LOOK_LIMIT, |f| f.shared);
        folder
    }

    #[test]
    fn the_prefix_is_made_as_the_shared_folders_say_and_nothing_of_the_host_is_removed() {
        let dir = tempfile::tempdir().expect("a directory");
        let env = dir.path().join("env");
        let prefix = env.join("prefix");
        let profile = prefix
            .join("drive_c/users")
            .join(crate::environment::WINDOWS_USER);
        let dosdevices = prefix.join("dosdevices");
        let host = dir.path().join("host");
        for name in ["Downloads", "Pictures", "Projects"] {
            fs::create_dir_all(host.join(name)).expect("a host folder");
        }
        fs::write(host.join("Downloads/kept.txt"), "x").expect("a host file");
        fs::create_dir_all(&dosdevices).expect("dosdevices");
        std::os::unix::fs::symlink("../drive_c", dosdevices.join("c:")).expect("c:");
        std::os::unix::fs::symlink("/", dosdevices.join("z:")).expect("z:");
        for name in ["Desktop", "Documents", "Downloads", "Pictures", "Videos"] {
            fs::create_dir_all(profile.join(name)).expect("a profile folder");
        }
        // Something the application saved in the Prefix's own Pictures.
        fs::write(profile.join("Pictures/saved.png"), "png").expect("a saved file");

        let folders = vec![
            folder("desktop", true, None),
            folder("documents", false, Some(host.join("Documents"))),
            folder("downloads", true, Some(host.join("Downloads"))),
            folder("pictures", true, Some(host.join("Pictures"))),
            folder("videos", true, Some(host.join("Missing"))),
            drive('d', host.join("Projects")),
            drive('e', host.join("Gone")),
        ];
        let first = changes(&env, &prefix, &folders);
        assert!(first.contains(&Change::RemoveRootDrive('z')), "{first:?}");
        assert!(first.contains(&Change::Link("downloads", host.join("Downloads"))));
        assert!(first.contains(&Change::AddDrive('d', host.join("Projects"))));
        assert!(
            !first.iter().any(|c| matches!(c, Change::AddDrive('e', _))),
            "{first:?}"
        );
        apply(&env, &prefix, &folders, &first).expect("applied");
        assert!(changes(&env, &prefix, &folders).is_empty());
        assert!(
            !dosdevices.join("z:").exists() && fs::symlink_metadata(dosdevices.join("z:")).is_err()
        );
        assert_eq!(
            fs::read_link(profile.join("Downloads")).expect("a link"),
            host.join("Downloads")
        );
        assert_eq!(
            fs::read_link(dosdevices.join("d:")).expect("a link"),
            host.join("Projects")
        );
        // The Prefix's own Pictures, with a file in it, set aside rather than emptied, and named.
        assert_eq!(
            fs::read_to_string(profile.join("Pictures (kept)/saved.png")).expect("kept"),
            "png"
        );
        assert_eq!(kept_folders(&prefix, "Pictures"), ["Pictures (kept)"]);
        // Only `(kept)` and `(kept N)` are; names that only look alike are not.
        for name in [
            "Pictures (kept 2)",
            "Pictures (kepty)",
            "Pictures (kept x)",
            "Pictures2 (kept)",
        ] {
            fs::create_dir_all(profile.join(name)).expect("a folder");
        }
        assert_eq!(
            kept_folders(&prefix, "Pictures"),
            ["Pictures (kept 2)", "Pictures (kept)"]
        );
        // A shared folder the Host lacks, and one the Host's settings do not locate: folders of
        // the Prefix's own.
        assert_eq!(in_prefix(&profile, "Videos"), InPrefix::Folder);
        assert_eq!(in_prefix(&profile, "Desktop"), InPrefix::Folder);
        assert_eq!(recorded(&env), BTreeSet::from(['d']));

        // Unshared, and the drive removed: the links go, the Host's folders and files stay.
        let folders = vec![
            folder("desktop", true, None),
            folder("documents", false, Some(host.join("Documents"))),
            folder("downloads", false, Some(host.join("Downloads"))),
            folder("pictures", true, Some(host.join("Pictures"))),
            folder("videos", true, Some(host.join("Missing"))),
        ];
        let second = changes(&env, &prefix, &folders);
        assert!(second.contains(&Change::Unlink("downloads")), "{second:?}");
        assert!(second.contains(&Change::RemoveDrive('d')), "{second:?}");
        apply(&env, &prefix, &folders, &second).expect("applied");
        assert!(changes(&env, &prefix, &folders).is_empty());
        assert_eq!(in_prefix(&profile, "Downloads"), InPrefix::Folder);
        assert_eq!(
            fs::read_to_string(host.join("Downloads/kept.txt")).expect("kept"),
            "x"
        );
        assert!(host.join("Projects").is_dir());
        assert!(fs::symlink_metadata(dosdevices.join("d:")).is_err());
        assert!(recorded(&env).is_empty());
        // A drive Wine made, for a removable medium, is not ya-line's to remove.
        std::os::unix::fs::symlink(host.join("Projects"), dosdevices.join("f:")).expect("f:");
        assert!(changes(&env, &prefix, &folders).is_empty());
    }

    #[test]
    fn a_new_drive_takes_the_first_letter_no_setting_and_no_drive_of_the_prefix_takes() {
        let none = BTreeMap::new();
        let mut taken = BTreeMap::new();
        assert_eq!(free_letter(&taken, &none), Some('d'));
        taken.insert('d', PathBuf::from("/a"));
        taken.insert('f', PathBuf::from("/b"));
        assert_eq!(free_letter(&taken, &none), Some('e'));
        // A drive Wine made, for a removable medium, takes its letter too.
        let links = BTreeMap::from([('e', PathBuf::from("/media/usb"))]);
        assert_eq!(free_letter(&taken, &links), Some('g'));
        let all: BTreeMap<char, PathBuf> =
            LETTERS.chars().map(|l| (l, PathBuf::from("/x"))).collect();
        assert_eq!(free_letter(&all, &none), None);
    }

    #[test]
    fn a_drive_letter_is_one_letter_from_d_to_y() {
        for (name, letter) in [("d", Some('d')), ("y", Some('y')), ("m", Some('m'))] {
            assert_eq!(drive_letter(name), letter, "{name}");
        }
        for name in ["c", "z", "a", "b", "dd", "", "D", "1", "é"] {
            assert_eq!(drive_letter(name), None, "{name:?}");
        }
    }

    #[test]
    fn user_dirs_are_read_as_glib_reads_them() {
        let home = Path::new("/home/someone");
        let text = "XDG_DESKTOP_DIR = \"$HOME/Bureau\"\n\
                    XDG_DOWNLOAD_DIR=\"$HOME/Downloads\" # a comment after the value\n\
                    XDG_DOCUMENTS_DIR=\"/\"\n\
                    XDG_PICTURES_DIR=\"$HOME/Unclosed\n\
                    XDG_VIDEOS_DIR=\"$HOME/\"\n";
        let dirs = parse_user_dirs(text, home);
        assert_eq!(dirs["XDG_DESKTOP_DIR"], home.join("Bureau"));
        assert_eq!(dirs["XDG_DOWNLOAD_DIR"], home.join("Downloads"));
        // The root, an unclosed value and the home directory itself: none.
        for key in ["XDG_DOCUMENTS_DIR", "XDG_PICTURES_DIR", "XDG_VIDEOS_DIR"] {
            assert!(!dirs.contains_key(key), "{key}: {dirs:?}");
        }
    }

    #[test]
    fn a_change_is_worded_by_places_in_the_prefix_never_by_host_paths() {
        let host = PathBuf::from("/home/someone-recognisable/Downloads");
        for change in [
            Change::RemoveRootDrive('z'),
            Change::Link("downloads", host.clone()),
            Change::Unlink("downloads"),
            Change::AddDrive('e', host.clone()),
            Change::RemoveDrive('e'),
        ] {
            let text = change.to_string();
            assert!(!text.contains('/'), "{text}");
            assert!(!text.contains("someone"), "{text}");
            assert!(
                text.contains("Downloads") || text.contains("drive"),
                "{text}"
            );
        }
    }

    /// A Prefix with drive C:, Wine's Z: to the root, and the profile's five folders of its own.
    fn prefix_in(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let env = dir.join("env");
        let prefix = env.join("prefix");
        let dosdevices = prefix.join("dosdevices");
        fs::create_dir_all(&dosdevices).expect("dosdevices");
        std::os::unix::fs::symlink("../drive_c", dosdevices.join("c:")).expect("c:");
        std::os::unix::fs::symlink("/", dosdevices.join("z:")).expect("z:");
        for name in ["Desktop", "Documents", "Downloads", "Pictures", "Videos"] {
            fs::create_dir_all(profile(&prefix).join(name)).expect("a profile folder");
        }
        (env, prefix, dosdevices)
    }

    #[test]
    fn a_run_cut_short_between_two_drives_leaves_none_ya_line_does_not_know() {
        let dir = tempfile::tempdir().expect("a directory");
        let (env, prefix, dosdevices) = prefix_in(dir.path());
        let host = dir.path().join("host");
        for name in ["one", "two"] {
            fs::create_dir_all(host.join(name)).expect("a host folder");
        }
        // Something that is not a link holds E:, so the second drive fails after the first.
        fs::create_dir_all(dosdevices.join("e:")).expect("not a link");
        let folders = vec![drive('d', host.join("one")), drive('f', host.join("two"))];
        let changes = vec![
            Change::AddDrive('d', host.join("one")),
            Change::AddDrive('e', host.join("two")),
        ];
        assert!(apply(&env, &prefix, &folders, &changes).is_err());
        assert!(fs::read_link(dosdevices.join("d:")).is_ok(), "D: was made");
        assert!(recorded(&env).contains(&'d'), "{:?}", recorded(&env));
        // Unshared, D: is ya-line's to remove.
        let after = changes_of(&env, &prefix, &[]);
        assert!(after.contains(&Change::RemoveDrive('d')), "{after:?}");
    }

    fn changes_of(env: &Path, prefix: &Path, folders: &[Folder]) -> Vec<Change> {
        changes(env, prefix, folders)
    }

    #[test]
    fn folders_wine_made_empty_are_removed_and_nothing_is_set_aside_for_them() {
        let dir = tempfile::tempdir().expect("a directory");
        let (env, prefix, _) = prefix_in(dir.path());
        let host = dir.path().join("host/Pictures");
        fs::create_dir_all(&host).expect("a host folder");
        fs::create_dir_all(profile(&prefix).join("Pictures/Screenshots/empty")).expect("empty");
        let folders = vec![folder("pictures", true, Some(host.clone()))];
        let first = changes(&env, &prefix, &folders);
        apply(&env, &prefix, &folders, &first).expect("applied");
        assert_eq!(
            fs::read_link(profile(&prefix).join("Pictures")).expect("a link"),
            host
        );
        assert!(kept_folders(&prefix, "Pictures").is_empty());
    }

    #[test]
    fn the_root_and_folders_inside_the_prefix_are_not_shared() {
        let dir = tempfile::tempdir().expect("a directory");
        let (env, prefix, dosdevices) = prefix_in(dir.path());
        let to_root = dir.path().join("to-root");
        std::os::unix::fs::symlink("/", &to_root).expect("a link to the root");
        let inside = profile(&prefix).join("Documents/Stuff");
        fs::create_dir_all(&inside).expect("a folder inside the Prefix");
        assert_eq!(refusal(&to_root, &prefix), Some("root"));
        assert_eq!(refusal(&inside, &prefix), Some("prefix"));
        assert_eq!(refusal(dir.path(), &prefix), None);
        let folders = vec![
            folder("downloads", true, Some(to_root.clone())),
            folder("pictures", true, Some(inside.clone())),
            drive('d', to_root.clone()),
            drive('e', inside.clone()),
        ];
        let first = changes(&env, &prefix, &folders);
        assert!(
            !first
                .iter()
                .any(|c| matches!(c, Change::Link(..) | Change::AddDrive(..))),
            "{first:?}"
        );
        apply(&env, &prefix, &folders, &first).expect("applied");
        // Applied once, nothing is left to do: no start stops on it.
        assert!(changes(&env, &prefix, &folders).is_empty());
        assert!(fs::symlink_metadata(dosdevices.join("d:")).is_err());
        assert_eq!(in_prefix(&profile(&prefix), "Downloads"), InPrefix::Folder);
    }

    #[test]
    fn a_profile_that_is_a_link_is_left_as_it_is() {
        let dir = tempfile::tempdir().expect("a directory");
        let env = dir.path().join("env");
        let prefix = env.join("prefix");
        let elsewhere = dir.path().join("someones-home");
        fs::create_dir_all(elsewhere.join("Downloads")).expect("a home");
        fs::create_dir_all(prefix.join("drive_c/users")).expect("users");
        std::os::unix::fs::symlink(&elsewhere, profile(&prefix)).expect("a linked profile");
        let host = dir.path().join("host/Downloads");
        fs::create_dir_all(&host).expect("a host folder");
        let folders = vec![folder("downloads", true, Some(host))];
        assert!(profile_is_link(&prefix));
        assert!(changes(&env, &prefix, &folders).is_empty());
        assert!(detach(&prefix).expect("detached").is_empty());
        assert!(elsewhere.join("Downloads").is_dir());
        // A profile not made yet is no link: everything is still to do in it.
        fs::remove_file(profile(&prefix)).expect("the link goes");
        assert!(!profile_is_link(&prefix));
        let host = dir.path().join("host/Downloads");
        assert_eq!(
            changes(
                &env,
                &prefix,
                &[folder("downloads", true, Some(host.clone()))]
            ),
            [Change::Link("downloads", host)]
        );
    }

    #[test]
    fn a_folder_that_gives_no_answer_is_given_up_at_the_limit() {
        let dir = tempfile::tempdir().expect("a directory");
        let (there, file) = (dir.path().join("there"), dir.path().join("file"));
        fs::create_dir(&there).expect("a folder");
        fs::write(&file, "x").expect("a file");
        let paths = [there, file, dir.path().join("gone")];
        let looks = [Look::There, Look::Missing, Look::Missing];
        assert_eq!(look(&paths, LOOK_LIMIT), looks);
        // A program that sleeps gives no answer, as one held by a file system does.
        let begun = Instant::now();
        let sleeping = |_: &Path| {
            let mut program = Command::new("sleep");
            program.arg("60");
            program
        };
        assert_eq!(
            look_with(&paths, Duration::from_millis(100), sleeping),
            [Look::NoAnswer; 3]
        );
        assert!(begun.elapsed() < Duration::from_secs(30), "waited for it");
        // No program to ask: ya-line looks itself.
        let none = |_: &Path| Command::new("/nonexistent/program");
        assert_eq!(look_with(&paths, LOOK_LIMIT, none), looks);
    }

    #[test]
    fn a_shared_folder_that_gives_no_answer_is_left_out_as_one_that_is_not_there() {
        let dir = tempfile::tempdir().expect("a directory");
        let (env, prefix, _) = prefix_in(dir.path());
        let host = dir.path().join("host");
        fs::create_dir_all(&host).expect("a host folder");
        let mut folders = vec![
            folder("downloads", true, Some(host.clone())),
            drive('d', host),
        ];
        let first = changes(&env, &prefix, &folders);
        apply(&env, &prefix, &folders, &first).expect("applied");
        for folder in &mut folders {
            folder.look = Some(Look::NoAnswer);
        }
        assert_eq!(
            changes(&env, &prefix, &folders),
            [Change::Unlink("downloads"), Change::RemoveDrive('d')]
        );
        for record in records(&prefix, &folders) {
            assert_eq!(record.get("exists"), Some("no"));
            assert_eq!(record.get("answers"), Some("no"));
        }
    }

    #[test]
    fn a_folder_no_longer_shared_is_looked_at_for_its_record_alone() {
        let dir = tempfile::tempdir().expect("a directory");
        let paths = crate::paths::Paths::under(&dir.path().join("root"));
        Config::edit(&paths, "folders.downloads", "false").expect("set");
        Config::edit(&paths, "folders.drive.d", "/nonexistent/folder").expect("set");
        let config = Config::load(&paths).expect("the settings");
        let host = BTreeMap::from(PERSONAL.map(|p| (p.id, Some(dir.path().to_owned()))));
        let folders = folders(Some(&config), &host);
        for folder in &folders {
            let look = match folder.windows.as_str() {
                "Downloads" => None,
                "D:" => Some(Look::Missing),
                _ => Some(Look::There),
            };
            assert_eq!(folder.look, look, "{}", folder.windows);
        }
        for record in records(&dir.path().join("prefix"), &folders) {
            let there = record.get("windows") != Some("D:");
            assert_eq!(record.get("exists"), Some(if there { "yes" } else { "no" }));
            assert_eq!(record.get("answers"), Some("yes"));
        }
        // Nor is the drive ya-line made of a folder it no longer shares, for where it leads.
        let (_, prefix, dosdevices) = prefix_in(dir.path());
        std::os::unix::fs::symlink("/", dosdevices.join("e:")).expect("e:");
        assert_eq!(root_drives(&prefix, &BTreeSet::new()), ['e', 'z']);
        assert_eq!(root_drives(&prefix, &BTreeSet::from(['e'])), ['z']);
    }

    #[test]
    fn a_drive_wine_made_is_neither_replaced_nor_removed() {
        let dir = tempfile::tempdir().expect("a directory");
        let (env, prefix, dosdevices) = prefix_in(dir.path());
        let medium = dir.path().join("medium");
        let projects = dir.path().join("projects");
        fs::create_dir_all(&medium).expect("a medium");
        fs::create_dir_all(&projects).expect("a folder");
        std::os::unix::fs::symlink(&medium, dosdevices.join("d:")).expect("Wine's D:");
        let folders = vec![drive('d', projects.clone())];
        assert!(held_by_another(&prefix, 'd', &projects, &recorded(&env)));
        let first = changes(&env, &prefix, &folders);
        assert!(
            !first.iter().any(|c| matches!(c, Change::AddDrive('d', _))),
            "{first:?}"
        );
        apply(&env, &prefix, &folders, &first).expect("applied");
        assert_eq!(fs::read_link(dosdevices.join("d:")).expect("D:"), medium);
        assert!(changes(&env, &prefix, &[]).is_empty());
        assert_eq!(fs::read_link(dosdevices.join("d:")).expect("D:"), medium);
    }

    #[test]
    fn an_installer_runs_with_folders_of_the_prefix_and_its_shortcuts_go() {
        let dir = tempfile::tempdir().expect("a directory");
        let (env, prefix, _) = prefix_in(dir.path());
        let host = dir.path().join("host");
        for name in ["Desktop", "Documents"] {
            fs::create_dir_all(host.join(name)).expect("a host folder");
        }
        let folders = vec![
            folder("desktop", true, Some(host.join("Desktop"))),
            folder("documents", true, Some(host.join("Documents"))),
        ];
        let first = changes(&env, &prefix, &folders);
        apply(&env, &prefix, &folders, &first).expect("applied");
        let detached = detach(&prefix).expect("detached");
        assert_eq!(detached.len(), 2);
        let profile = profile(&prefix);
        assert_eq!(in_prefix(&profile, "Desktop"), InPrefix::Folder);
        // What an installer leaves: a shortcut on the desktop, a folder of its own in Documents.
        fs::write(profile.join("Desktop/App.LNK"), "shortcut").expect("a shortcut");
        fs::create_dir_all(profile.join("Documents/App")).expect("a folder");
        fs::write(profile.join("Documents/App/readme.txt"), "x").expect("a file");
        reattach(&prefix, &detached).expect("reattached");
        assert_eq!(
            in_prefix(&profile, "Desktop"),
            InPrefix::Link(host.join("Desktop"))
        );
        assert_eq!(
            in_prefix(&profile, "Documents"),
            InPrefix::Link(host.join("Documents"))
        );
        assert!(
            fs::read_dir(host.join("Desktop"))
                .expect("desktop")
                .next()
                .is_none()
        );
        assert!(
            fs::read_dir(host.join("Documents"))
                .expect("documents")
                .next()
                .is_none()
        );
        assert!(kept_folders(&prefix, "Desktop").is_empty());
        assert_eq!(kept_folders(&prefix, "Documents"), ["Documents (kept)"]);
        assert!(profile.join("Documents (kept)/App/readme.txt").is_file());
        assert!(changes(&env, &prefix, &folders).is_empty());
    }
}
