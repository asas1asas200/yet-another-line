//! An Environment: one Prefix that hosts one application per App profile, under a name, with the
//! stamp its last Provisioning left. v1 creates one, `default`; nothing here assumes it is the
//! only one.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use toml_edit::{DocumentMut, value};

use crate::config::Config;
use crate::out::Failure;
use crate::paths::Paths;
use crate::profile::Profile;
use crate::registry::{self, Hive};
use crate::scale;

/// The Environment v1 creates and uses.
pub const DEFAULT: &str = "default";
/// The setting that names an Environment's App profile; `*` is the Environment's name.
pub const PROFILE_SETTING: &str = "environment.*.profile";
/// The Windows user every Wine process of a Prefix runs as, whoever runs ya-line. Wine names the
/// user's profile (`C:\users\NAME`, with the application's data in it) after `USER`, so a Prefix
/// used under another Unix user name, moved to another account or started by another tool would
/// otherwise get a second, empty profile and seem to have lost the application's data.
pub const WINDOWS_USER: &str = "user";

/// The key of the profile setting for one Environment.
pub fn profile_key(name: &str) -> String {
    PROFILE_SETTING.replace('*', name)
}

/// One Environment's places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    /// Its name.
    pub name: String,
    /// Its directory.
    pub dir: PathBuf,
}

impl Environment {
    /// The Environment with this name; it need not exist yet.
    pub fn new(paths: &Paths, name: &str) -> Self {
        Self {
            name: name.to_owned(),
            dir: paths.environment(name),
        }
    }

    /// The Prefix: `WINEPREFIX` of every process of the Environment.
    pub fn prefix(&self) -> PathBuf {
        self.dir.join("prefix")
    }

    /// The file the last successful Provisioning wrote.
    pub fn stamp_file(&self) -> PathBuf {
        self.dir.join("stamp.toml")
    }

    /// The lock a Provisioning of the Environment holds while it runs.
    pub fn provision_lock(&self) -> PathBuf {
        self.dir.join(".provision.lock")
    }

    /// Whether a Provisioning of the Environment runs now.
    pub fn provisioning(&self) -> bool {
        lock_held(&self.provision_lock())
    }

    /// The App profile the configuration names for this Environment, for the DPI the Prefix has the
    /// application draw at.
    pub fn profile(&self, config: &Config) -> Profile {
        let id = config.value(&profile_key(&self.name));
        // The setting only takes built-in identifiers; an unreadable value gave way to the
        // default already.
        Profile::built_in(&id)
            .unwrap_or_else(|| panic!("no built-in profile {id:?}"))
            .drawn_at(scale::prefix_dpi(self).unwrap_or(scale::BASE_DPI))
    }

    /// The Prefix's registry hive of the user, as the wine server last wrote it.
    pub fn user_hive(&self) -> Arc<Hive> {
        registry::current(&self.prefix().join("user.reg"))
    }

    /// The Prefix's machine-wide registry hive, as the wine server last wrote it.
    pub fn system_hive(&self) -> Arc<Hive> {
        registry::current(&self.prefix().join("system.reg"))
    }

    /// The profile directory of the Windows user every Wine process of the Prefix runs as
    /// ([`WINDOWS_USER`]), when it exists. A profile under another name is never taken for it:
    /// Wine would not look there.
    fn user_profile(&self) -> Option<PathBuf> {
        let profile = self.prefix().join("drive_c/users").join(WINDOWS_USER);
        profile.is_dir().then_some(profile)
    }

    /// Where a Windows path of the Prefix lies on the Host. `%LOCALAPPDATA%`, `%APPDATA%` and
    /// `%USERPROFILE%` stand for the user's folders; `C:\` is the Prefix's `drive_c`. Each part is
    /// matched without regard to case, as Windows does. `None` when it does not exist.
    pub fn host_path(&self, windows: &str) -> Option<PathBuf> {
        let (base, rest) = self.windows_base(windows)?;
        windows_parts(rest).try_fold(base, |dir, part| find_ignore_case(&dir, part))
    }

    /// Where a Windows path of the Prefix lies on the Host, or will lie once it is made, for a
    /// folder a step makes: the parts that exist are matched as [`Self::host_path`] matches them,
    /// the first one that does not and those after it are taken as written. `None` when the path
    /// is not one of the Prefix's, or the user's folder it starts from cannot be told.
    pub fn host_place(&self, windows: &str) -> Option<PathBuf> {
        let (mut place, rest) = self.windows_base(windows)?;
        let mut exists = true;
        for part in windows_parts(rest) {
            let found = exists.then(|| find_ignore_case(&place, part)).flatten();
            exists = found.is_some();
            place = found.unwrap_or_else(|| place.join(part));
        }
        Some(place)
    }

    /// The Host folder a Windows path of the Prefix starts from, and the rest of the path.
    fn windows_base<'a>(&self, windows: &'a str) -> Option<(PathBuf, &'a str)> {
        if let Some(rest) = strip_prefix_ignore_case(windows, "%LOCALAPPDATA%") {
            Some((self.user_profile()?.join("AppData/Local"), rest))
        } else if let Some(rest) = strip_prefix_ignore_case(windows, "%APPDATA%") {
            Some((self.user_profile()?.join("AppData/Roaming"), rest))
        } else if let Some(rest) = strip_prefix_ignore_case(windows, "%USERPROFILE%") {
            Some((self.user_profile()?, rest))
        } else {
            let rest = strip_prefix_ignore_case(windows, "C:")?;
            Some((self.prefix().join("drive_c"), rest))
        }
    }

    /// The application's entry point on the Host, when it is installed.
    pub fn entry(&self, profile: &Profile) -> Option<PathBuf> {
        self.host_path(&profile.entry.path).filter(|p| p.is_file())
    }

    /// The installed application's version, read as the profile says.
    pub fn installed_version(&self, profile: &Profile) -> Option<String> {
        version_in(&self.user_hive(), profile)
    }
}

/// The application's version in a user hive, read as the profile says.
pub fn version_in(hive: &Hive, profile: &Profile) -> Option<String> {
    hive.text(
        &profile.version.registry_key,
        &profile.version.registry_value,
    )
    .filter(|v| !v.is_empty())
    .map(str::to_owned)
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// The parts of the rest of a Windows path, without empty ones.
fn windows_parts(rest: &str) -> impl Iterator<Item = &str> {
    rest.split('\\').filter(|part| !part.is_empty())
}

/// The entry of `dir` whose name matches `name` without regard to case; the exact name first.
pub(crate) fn find_ignore_case(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// Whether a process holds the lock file at `path`: another process, or this one through another
/// open file. A file that is not there is held by nobody, and is not made.
pub fn lock_held(path: &Path) -> bool {
    fs::File::open(path)
        .is_ok_and(|file| matches!(file.try_lock_shared(), Err(fs::TryLockError::WouldBlock)))
}

/// Takes the lock file at `path` for as long as the returned file lives, making it and its folder
/// when they are not there. While another holds it, `wait` waits on it, or gives up. Whoever held
/// it may have been a Wipe, which removes the file with its folder: the lock of a file that is no
/// longer the one at `path` keeps nobody away, so then it is taken anew. The file is opened without
/// truncating it, so that a run that changes nothing leaves even the lock untouched.
pub(crate) fn lock_file(
    path: &Path,
    mut wait: impl FnMut(&fs::File) -> std::io::Result<()>,
) -> std::io::Result<fs::File> {
    loop {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => wait(&file)?,
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
        if is_at(&file, path) {
            return Ok(file);
        }
    }
}

/// Whether the open `file` is the one at `path` now.
fn is_at(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let which = |meta: fs::Metadata| (meta.dev(), meta.ino());
    let there = fs::metadata(path).map(which);
    file.metadata()
        .map(which)
        .is_ok_and(|open| there.is_ok_and(|there| there == open))
}

/// Where a file is written before it is renamed to `path`, so that a reader never finds half of it:
/// `<name>.<pid>` beside it. What killed runs left there of the same file is removed first.
pub(crate) fn draft_beside(path: &Path) -> PathBuf {
    if let (Some(dir), Some(name)) = (path.parent(), path.file_name()) {
        remove_drafts(dir, |of| name == of);
    }
    let mut draft = path.as_os_str().to_owned();
    draft.push(format!(".{}", std::process::id()));
    PathBuf::from(draft)
}

/// Removes the drafts ([`draft_beside`]) in `dir` that killed runs left there, of each file whose
/// name `of` accepts: those whose process has ended.
pub(crate) fn remove_drafts(dir: &Path, of: impl Fn(&str) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let draft = entry.file_name().to_string_lossy().into_owned();
        let Some((name, pid)) = draft.rsplit_once('.') else {
            continue;
        };
        // An older ya-line put two dots after the name of a file without an extension.
        let name = name.strip_suffix('.').unwrap_or(name);
        let ended = pid.parse().is_ok_and(|pid| !crate::procs::alive(pid));
        if ended && of(name) && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Writes a file of the Environment whole or not at all: into a draft beside it
/// ([`draft_beside`]), synced, then renamed into place. A run killed meanwhile leaves the draft,
/// which the next Provisioning removes.
pub fn write_atomically(path: &Path, text: &str) -> Result<(), Failure> {
    let tmp = draft_beside(path);
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| {
        Failure::new(
            crate::codes::PROVISION_ENVIRONMENT_UNWRITABLE,
            format!("{}: {e}", path.display()),
        )
    })
}

/// What the last successful Provisioning of an Environment did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It made the Environment ready for the first time.
    Fresh,
    /// It applied steps to an Environment that had been ready before.
    Refreshed,
    /// It found an Environment another ya-line build or Runtime had made ready, and needed to apply
    /// nothing.
    Current,
}

impl Outcome {
    /// The outcome's name in the stamp and in records.
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Fresh => "fresh",
            Outcome::Refreshed => "refreshed",
            Outcome::Current => "current",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [Self::Fresh, Self::Refreshed, Self::Current]
            .into_iter()
            .find(|o| o.name() == name)
    }
}

/// The stamp an Environment's last successful Provisioning wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// The ya-line build, as `ya-line --version` names it.
    pub ya_line: String,
    /// The Runtime's identifier.
    pub runtime: String,
    /// The Runtime's Wine version.
    pub wine: String,
    /// The App profile's identifier.
    pub profile: String,
    /// What that Provisioning did.
    pub outcome: Outcome,
}

/// The state of an Environment's stamp, as `ya-line status` reports it in `stamp`.
pub mod stamp_state {
    /// This build made the Environment ready for the first time.
    pub const FRESH: &str = "fresh";
    /// This build made ready again an Environment that had been ready.
    pub const REFRESHED: &str = "refreshed";
    /// This build found nothing to do in an Environment another build or Runtime made ready.
    pub const CURRENT: &str = "current";
    /// Another ya-line build, another Runtime or Wine version, or another App profile provisioned
    /// it last.
    pub const FOREIGN: &str = "foreign";
    /// There is no stamp, it cannot be read, or the selected Runtime or the profile cannot be
    /// told.
    pub const UNKNOWN: &str = "unknown";
}

/// What would provision an Environment now: the selected Runtime, the Wine version it answers
/// with, and the App profile. A stamp written with anything else is foreign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection<'a> {
    /// The Runtime's identifier.
    pub runtime: &'a str,
    /// Its Wine version.
    pub wine: &'a str,
    /// The App profile's identifier.
    pub profile: &'a str,
}

impl Stamp {
    /// Reads an Environment's stamp.
    pub fn read(environment: &Environment) -> Option<Self> {
        let doc: DocumentMut = fs::read_to_string(environment.stamp_file())
            .ok()?
            .parse()
            .ok()?;
        let text = |key: &str| doc.get(key).and_then(|i| i.as_str()).map(str::to_owned);
        Some(Self {
            ya_line: text("ya-line")?,
            runtime: text("runtime")?,
            wine: text("wine")?,
            profile: text("profile")?,
            outcome: Outcome::from_name(&text("outcome")?)?,
        })
    }

    /// Writes the stamp atomically.
    pub fn write(&self, environment: &Environment) -> Result<(), Failure> {
        let mut doc = DocumentMut::new();
        doc.insert("ya-line", value(self.ya_line.as_str()));
        doc.insert("runtime", value(self.runtime.as_str()));
        doc.insert("wine", value(self.wine.as_str()));
        doc.insert("profile", value(self.profile.as_str()));
        doc.insert("outcome", value(self.outcome.name()));
        write_atomically(&environment.stamp_file(), &doc.to_string())
    }

    /// The stamp's state for this ya-line build and what is selected now (`None` when that cannot
    /// be told, which leaves the state unknown).
    pub fn state(stamp: Option<&Self>, now: Option<Selection<'_>>) -> &'static str {
        let (Some(stamp), Some(now)) = (stamp, now) else {
            return stamp_state::UNKNOWN;
        };
        if stamp.ya_line != crate::version::VERSION
            || stamp.runtime != now.runtime
            || stamp.wine != now.wine
            || stamp.profile != now.profile
        {
            return stamp_state::FOREIGN;
        }
        match stamp.outcome {
            Outcome::Fresh => stamp_state::FRESH,
            Outcome::Refreshed => stamp_state::REFRESHED,
            Outcome::Current => stamp_state::CURRENT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment() -> (tempfile::TempDir, Environment) {
        let dir = tempfile::tempdir().unwrap();
        let env = Environment {
            name: "default".into(),
            dir: dir.path().to_owned(),
        };
        (dir, env)
    }

    #[test]
    fn windows_paths_are_found_on_the_host_without_regard_to_case() {
        let (_dir, env) = environment();
        let local = env
            .prefix()
            .join("drive_c/users")
            .join(WINDOWS_USER)
            .join("AppData/Local/YaLineStandIn/bin");
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join("stand-in-launcher.exe"), b"MZ").unwrap();
        fs::create_dir_all(env.prefix().join("drive_c/users/Public")).unwrap();
        let found = env
            .host_path(r"%LOCALAPPDATA%\yalinestandin\BIN\Stand-In-Launcher.exe")
            .unwrap();
        assert_eq!(found, local.join("stand-in-launcher.exe"));
        assert_eq!(
            env.host_path(r"c:\users").unwrap(),
            env.prefix().join("drive_c/users")
        );
        assert_eq!(env.host_path(r"%LOCALAPPDATA%\Missing\x.exe"), None);
        assert_eq!(env.host_path(r"D:\x"), None);
    }

    #[test]
    fn the_profile_is_the_fixed_windows_users_and_no_other() {
        let (_dir, env) = environment();
        let users = env.prefix().join("drive_c/users");
        // A profile under another name, as a Wine run under another user name left it, is not
        // taken for the one Wine uses now.
        fs::create_dir_all(users.join("someone/AppData/Local/LINE/bin")).unwrap();
        fs::create_dir_all(users.join("Public")).unwrap();
        assert_eq!(env.host_path(r"%LOCALAPPDATA%\LINE\bin"), None);
        assert_eq!(env.host_place(r"%LOCALAPPDATA%\LINE\Data"), None);
        fs::create_dir_all(users.join(WINDOWS_USER).join("AppData/Local/LINE/bin")).unwrap();
        assert_eq!(
            env.host_path(r"%LOCALAPPDATA%\LINE\bin").unwrap(),
            users.join(WINDOWS_USER).join("AppData/Local/LINE/bin")
        );
    }

    #[test]
    fn the_app_profile_is_for_the_dpi_the_prefix_holds() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::under(root.path());
        let config = Config::load(&paths).unwrap();
        let env = Environment::new(&paths, DEFAULT);
        assert_eq!(env.profile(&config).dpi, 96);
        fs::create_dir_all(env.prefix()).unwrap();
        fs::write(
            env.prefix().join("user.reg"),
            "WINE REGISTRY Version 2\n#arch=win64\n\n\
             [Control Panel\\\\Desktop] 1\n\"LogPixels\"=dword:00000078\n",
        )
        .unwrap();
        assert_eq!(env.profile(&config).dpi, 120);
    }

    #[test]
    fn a_lock_whose_file_a_wipe_removed_meanwhile_is_taken_anew() {
        let (dir, env) = environment();
        let path = env.dir.join("default/.provision.lock");
        let wipe = lock_file(&path, fs::File::lock).unwrap();
        let (says, waits) = std::sync::mpsc::channel();
        let there = path.clone();
        let waiting = std::thread::spawn(move || {
            lock_file(&there, |file| {
                says.send(()).unwrap();
                file.lock()
            })
        });
        waits.recv().unwrap();
        fs::remove_dir_all(dir.path().join("default")).unwrap();
        drop(wipe);
        let held = waiting.join().unwrap().unwrap();
        // The next one finds it held, not a file of its own that nobody holds.
        assert!(lock_held(&path));
        drop(held);
        assert!(!lock_held(&path));
    }

    #[test]
    fn what_killed_runs_left_of_the_files_they_wrote_is_removed() {
        let (_dir, env) = environment();
        let left = || -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&env.dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        let draft_of = |name: &str, pid: u32| format!("{name}.{pid}");
        // No process has an id above 2^22; the test's own runs.
        let (ended, runs) = (4_194_305, std::process::id());
        for draft in [
            draft_of("shared-drives", ended),
            // As an older ya-line named the draft of a file without an extension.
            draft_of("shared-drives.", ended),
            draft_of("stamp.toml", ended),
            draft_of("installed.toml", runs),
        ] {
            fs::write(env.dir.join(draft), "half").unwrap();
        }
        // A folder is no draft, whatever its name.
        fs::create_dir(env.dir.join(draft_of("prefix", ended))).unwrap();
        // The next write of a file removes what was left of it.
        write_atomically(&env.dir.join("shared-drives"), "D: /mnt").unwrap();
        let kept = [draft_of("installed.toml", runs), draft_of("prefix", ended)];
        let [running, folder] = &kept;
        assert_eq!(
            left(),
            [
                running,
                folder,
                "shared-drives",
                &draft_of("stamp.toml", ended)
            ]
        );
        // Provisioning removes what was left of any.
        remove_drafts(&env.dir, |_| true);
        assert_eq!(left(), [running, folder, "shared-drives"]);
    }

    #[test]
    fn a_path_still_to_be_made_is_placed_after_the_parts_that_exist() {
        let (_dir, env) = environment();
        let local = env
            .prefix()
            .join("drive_c/users")
            .join(WINDOWS_USER)
            .join("AppData/Local");
        fs::create_dir_all(local.join("line")).unwrap();
        assert_eq!(env.host_path(r"%LOCALAPPDATA%\LINE\Data"), None);
        assert_eq!(
            env.host_place(r"%LOCALAPPDATA%\LINE\Data").unwrap(),
            local.join("line/Data")
        );
        assert_eq!(
            env.host_place(r"%LOCALAPPDATA%\New\Deeper").unwrap(),
            local.join("New/Deeper")
        );
        fs::create_dir_all(local.join("line/data")).unwrap();
        assert_eq!(
            env.host_place(r"%LOCALAPPDATA%\LINE\Data").unwrap(),
            local.join("line/data")
        );
        assert_eq!(env.host_place(r"D:\x"), None);
    }

    #[test]
    fn no_place_is_given_in_a_user_folder_that_cannot_be_told() {
        let (_dir, env) = environment();
        assert_eq!(env.host_place(r"%LOCALAPPDATA%\LINE\Data"), None);
        assert_eq!(
            env.host_place(r"C:\windows").unwrap(),
            env.prefix().join("drive_c/windows")
        );
    }

    #[test]
    fn the_stamp_state_follows_the_build_the_runtime_and_the_profile() {
        let (_dir, env) = environment();
        let now = Selection {
            runtime: "rt",
            wine: "11.21",
            profile: "stand-in",
        };
        assert_eq!(Stamp::state(None, Some(now)), stamp_state::UNKNOWN);
        let stamp = Stamp {
            ya_line: crate::version::VERSION.to_owned(),
            runtime: "rt".into(),
            wine: "11.21".into(),
            profile: "stand-in".into(),
            outcome: Outcome::Fresh,
        };
        stamp.write(&env).unwrap();
        let read = Stamp::read(&env).unwrap();
        assert_eq!(read, stamp);
        assert_eq!(Stamp::state(Some(&read), Some(now)), stamp_state::FRESH);
        // Another Runtime, another Wine under the same Runtime (a System runtime the
        // distribution upgraded), another profile: each is foreign.
        for other in [
            Selection {
                runtime: "other",
                ..now
            },
            Selection {
                wine: "10.0",
                ..now
            },
            Selection {
                profile: "line",
                ..now
            },
        ] {
            assert_eq!(Stamp::state(Some(&read), Some(other)), stamp_state::FOREIGN);
        }
        assert_eq!(Stamp::state(Some(&read), None), stamp_state::UNKNOWN);
        let older = Stamp {
            ya_line: "0.0.1+000000000000".into(),
            ..stamp.clone()
        };
        assert_eq!(Stamp::state(Some(&older), Some(now)), stamp_state::FOREIGN);
        fs::write(env.stamp_file(), "not = = toml").unwrap();
        assert_eq!(Stamp::read(&env), None);
    }
}
