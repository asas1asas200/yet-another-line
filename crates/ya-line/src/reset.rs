//! Reset levels: a broken setup fixed at the cost it deserves. Repair applies every
//! Provisioning step again, forcing what it can, and removes nothing but what a plug-in download
//! that did not finish left; Reinstall replaces the
//! application's program files and keeps its data, so its user stays logged in; Wipe removes
//! everything ya-line put on the machine, the settings too when asked. Each is a `ya-line reset` level and a
//! button in the Launcher window's Maintenance tab, and each says beforehand what it keeps and what
//! it removes (`docs/reset.md`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::codes;
use crate::environment::Environment;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;

/// The record kind of `ya-line reset`.
pub const KIND: &str = "reset";

/// The Launcher window's own folders, by its identifier, beside ya-line's in the XDG base
/// directories.
pub const LAUNCHER_ID: &str = "app.ya-line.launcher";

/// A reset level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Every Provisioning step applied again; nothing removed.
    Repair,
    /// The application's program files replaced; its data kept.
    Reinstall,
    /// Everything ya-line put on the machine removed; the settings kept unless asked.
    Wipe,
}

impl Level {
    /// Its name on the command line and in records.
    pub fn name(self) -> &'static str {
        match self {
            Level::Repair => "repair",
            Level::Reinstall => "reinstall",
            Level::Wipe => "wipe",
        }
    }

    /// What the level keeps and what it removes, by the names `docs/reset.md` gives them, as its
    /// record says it before anything is done. The names do not overlap: `downloads` are the
    /// downloads but the kept installer, `environments` the Environments but the application's
    /// program files and data, which have names of their own.
    pub fn plan(self, settings: bool) -> (&'static str, &'static str) {
        const WIPED: &str = "environments,application,app-data,stale-plugins,installer,downloads,\
                             runtimes,ya-line-files,logs,runtime-files,window,desktop";
        match (self, settings) {
            (Level::Repair, _) => (
                "environments,application,app-data,installer,downloads,runtimes,ya-line-files,\
                 settings,logs,runtime-files,window,desktop",
                "stale-plugins",
            ),
            (Level::Reinstall, _) => (
                "environments,app-data,stale-plugins,downloads,runtimes,ya-line-files,settings,\
                 logs,\
                 runtime-files,window,desktop",
                "application,installer",
            ),
            (Level::Wipe, false) => ("settings", WIPED),
            (Level::Wipe, true) => (
                "",
                "environments,application,app-data,stale-plugins,installer,downloads,runtimes,\
                 ya-line-files,logs,runtime-files,window,desktop,settings",
            ),
        }
    }
}

/// `ya-line reset LEVEL`: refuses while the application runs, unless `stop`, which stops it first;
/// then does the level, and says what it keeps and removes before and that it is done after. A
/// reset that fails part-way leaves what the next Repair or install continues from. Repair and
/// Reinstall install, so before the first-run notice is acknowledged they refuse before anything,
/// the application's stop included; so does a Wipe that could remove what is not ya-line's
/// ([`check`]).
pub fn reset(
    paths: &Paths,
    name: &str,
    level: Level,
    stop: bool,
    settings: bool,
    out: &mut Out,
) -> Result<(), Failure> {
    if level != Level::Wipe {
        crate::notice::require(paths, out)?;
    }
    let (keeps, removes) = level.plan(settings);
    out.record(
        &Record::new(KIND)
            .field("level", level.name())
            .field("state", "started")
            .field("keeps", keeps)
            .field("removes", removes),
    );
    match level {
        Level::Repair | Level::Reinstall => {
            stop_or_refuse(paths, name, stop, out)?;
            if level == Level::Repair {
                crate::provision::repair(paths, name, out)?;
            } else {
                crate::provision::reinstall(paths, name, out)?;
            }
        }
        Level::Wipe => {
            check(paths, settings)?;
            for environment in environments(paths) {
                stop_or_refuse(paths, &environment.name, stop, out)?;
            }
            wipe(paths, settings, out)?;
        }
    }
    out.record(
        &Record::new(KIND)
            .field("level", level.name())
            .field("state", "done"),
    );
    Ok(())
}

/// Stops the application of the Environment `name` when it runs and `stop` says so; refuses
/// otherwise. What a level then does looks again, holding the Environment's Provisioning lock.
fn stop_or_refuse(paths: &Paths, name: &str, stop: bool, out: &mut Out) -> Result<(), Failure> {
    // What is left of a Session whose application has ended goes by itself.
    crate::session::await_end(paths, &Environment::new(paths, name), out);
    if !runs(paths, name) {
        return Ok(());
    }
    if !stop {
        return Err(Failure::new(
            codes::RESET_APPLICATION_RUNS,
            "the application runs",
        ));
    }
    crate::control::stop(paths, name, out)?;
    if runs(paths, name) {
        return Err(Failure::new(
            codes::RESET_APPLICATION_RUNS,
            "the application still runs after it was asked to stop",
        ));
    }
    Ok(())
}

/// Whether the Environment's application runs: a Supervisor holds the Environment, or the
/// Session's programs run in its Prefix. A Provisioning's programs are not the application's: a
/// Provisioning that runs is waited for, through its lock.
fn runs(paths: &Paths, name: &str) -> bool {
    crate::session::supervised(paths, name)
        || !crate::procs::members(&Environment::new(paths, name).prefix()).is_empty()
}

/// The Environments, by their folders (a link to a folder too, which [`check`] refuses).
fn environments(paths: &Paths) -> Vec<Environment> {
    let Ok(entries) = fs::read_dir(paths.data.join("environments")) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| fs::metadata(e.path()).is_ok_and(|m| m.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && !name.contains(".wiped-"))
        .map(|name| Environment::new(paths, &name))
        .collect()
}

/// A place Wipe removes, named as `docs/reset.md` names it: never by its path, which can hold the
/// user's name, as a failure's reason goes into logs and reports.
struct Place {
    name: &'static str,
    path: PathBuf,
}

/// The places Wipe removes, in its order: the Environments first, so that nothing claims to be
/// ready once one is gone; what unfinished updates left before the data folder, which says where
/// the AppImage is; the settings last, and only when asked. The Launcher window keeps its own data
/// and cache where the XDG base directories put them, beside ya-line's folders, whatever
/// [`Paths::root`] says: they are Wipe's in the XDG layout only, as only there are they beside.
fn places(paths: &Paths, settings: bool) -> Vec<Place> {
    let place = |name: &'static str, path: PathBuf| Place { name, path };
    let mut all = vec![
        place("environments", paths.data.join("environments")),
        place("runtimes", paths.runtimes()),
    ];
    let unfinished = unfinished_updates(paths).into_iter();
    all.extend(unfinished.map(|file| place("unfinished update", file)));
    all.extend([
        place("data folder", paths.data.clone()),
        place("cache", paths.cache.clone()),
        place("logs", paths.state.clone()),
        place("runtime folder", paths.runtime.clone()),
    ]);
    // Under a root, the desktop's folders are ya-line's own too; in the XDG layout they are the
    // desktop's, and only ya-line's files go from them ([`crate::desktop::wipe`]).
    if let Some(root) = &paths.root {
        all.push(place("desktop folders", root.join("desktop")));
    }
    if paths.root.is_none() {
        let beside = |dir: &Path| dir.parent().map(|base| base.join(LAUNCHER_ID));
        all.extend(beside(&paths.data).map(|p| place("window's data", p)));
        all.extend(beside(&paths.cache).map(|p| place("window's cache", p)));
    }
    if settings {
        all.push(place("settings", paths.config.clone()));
    }
    all
}

/// What updates that did not finish left beside the AppImage ya-line was last started from.
fn unfinished_updates(paths: &Paths) -> Vec<PathBuf> {
    crate::appimage::recorded(paths)
        .map(|image| crate::update::install::unfinished(&image))
        .unwrap_or_default()
}

/// Whether ya-line makes an entry of this name directly in `place`, one of its places under
/// [`Paths::root`]; `None` for a place whose entries are not looked at. A place there that holds
/// anything else is not taken for ya-line's own.
fn known(paths: &Paths, place: &Path, name: &str) -> Option<bool> {
    let names: &[&str] = if place == paths.config {
        &["config.toml"]
    } else if place == paths.data {
        &[
            "environments",
            "runtimes",
            "runtime-update.told",
            "bin",
            "appimage.path",
            "line-signing",
            "locales",
            "desktop",
        ]
    } else if place == paths.cache {
        &["downloads", "compatibility", "update"]
    } else if place == paths.state {
        &["logs"]
    } else if place == paths.runtime {
        // The Supervisors' sockets and locks, by their Environments' names.
        return Some(
            name.starts_with('.')
                || name.ends_with(".sock")
                || name.ends_with(".lock")
                || name.contains(".wiped-"),
        );
    } else {
        return None;
    };
    Some(known_name(name, names))
}

/// The names ya-line puts directly in [`Paths::root`].
const ROOT_NAMES: [&str; 6] = ["config", "data", "cache", "state", "run", "desktop"];

/// Whether `name` is one of `names`, a name starting with a dot (a lock or a record of ya-line's),
/// or one of `names` with a further extension (a temporary file, or a place a Wipe set aside).
fn known_name(name: &str, names: &[&str]) -> bool {
    name.starts_with('.')
        || names.iter().any(|known| {
            name == *known
                || name
                    .strip_prefix(known)
                    .is_some_and(|rest| rest.starts_with('.'))
        })
}

/// Refuses a Wipe that could remove what is not ya-line's, before anything is removed: under a root
/// of ya-line's places (`YA_LINE_ROOT`), a root or a place that holds names ya-line does not make,
/// as a root shared with other files would; a place, an Environment, or the Runtimes that are links
/// to another place, whose contents Wipe would not reach while saying it removed them; and settings
/// that share a folder with a place Wipe removes, unless they go too.
fn check(paths: &Paths, settings: bool) -> Result<(), Failure> {
    let refused = |why: String| Failure::new(codes::RESET_FAILED, why);
    let all = places(paths, settings);
    if let Some(root) = &paths.root {
        let foreign = |dir: &Path, ya_lines: &dyn Fn(&str) -> bool| {
            fs::read_dir(dir).ok().is_some_and(|entries| {
                entries
                    .filter_map(Result::ok)
                    .any(|e| !ya_lines(&e.file_name().to_string_lossy()))
            })
        };
        if foreign(root, &|name| known_name(name, &ROOT_NAMES)) {
            return Err(refused(
                "the folder YA_LINE_ROOT names holds files that are not ya-line's, so nothing was \
                 removed"
                    .into(),
            ));
        }
        for place in &all {
            let ya_lines = |name: &str| known(paths, &place.path, name).unwrap_or(true);
            if foreign(&place.path, &ya_lines) {
                return Err(refused(format!(
                    "the {} holds files that are not ya-line's, so nothing was removed",
                    place.name
                )));
            }
        }
    }
    let mut linked: Vec<(&str, PathBuf)> = all.iter().map(|p| (p.name, p.path.clone())).collect();
    linked.extend(
        environments(paths)
            .into_iter()
            .map(|e| ("environments", e.dir)),
    );
    for (name, path) in linked {
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(refused(format!(
                "the {name} is a link to another place, which Wipe does not follow: move it back, \
                 or remove it and the link yourself, then wipe again"
            )));
        }
    }
    if !settings {
        for place in &all {
            let shares = paths.config == place.path
                || paths.config.starts_with(&place.path)
                || place.path.starts_with(&paths.config);
            if shares {
                return Err(refused(format!(
                    "the settings share a folder with the {}: wipe with --settings, or keep them \
                     apart",
                    place.name
                )));
            }
        }
    }
    Ok(())
}

/// Wipe: checks that everything it removes is ya-line's ([`check`]); holds each Environment's
/// Provisioning lock, waiting for a Provisioning that runs, the Runtimes' install lock and, when an
/// update's files are beside the AppImage, the lock updates run under, waiting for one that runs,
/// with no application running in any Environment; ends what an interrupted Provisioning left
/// running in a Prefix, made or half made, and removes the folders Wine kept the Prefixes' servers
/// in; then removes each place in turn. A place is first renamed aside, beside itself, so that one
/// cut short leaves nothing under ya-line's names that claims to be what it was, and the next Wipe
/// removes what was set aside. Links are removed, never what they lead to, as the Shared folders'
/// are. An application cannot start while the locks are held (`session::launch`).
pub fn wipe(paths: &Paths, settings: bool, out: &mut Out) -> Result<(), Failure> {
    check(paths, settings)?;
    let environments = environments(paths);
    let mut locks = Vec::new();
    for environment in &environments {
        locks.push(crate::provision::lock(environment, out)?);
        if runs(paths, &environment.name) {
            return Err(Failure::new(
                codes::RESET_APPLICATION_RUNS,
                "the application runs",
            ));
        }
    }
    if fs::symlink_metadata(paths.runtimes()).is_ok() {
        locks.push(crate::runtime::install_lock(paths)?);
    }
    if !unfinished_updates(paths).is_empty() {
        locks.push(crate::update::install::lock(paths, out)?);
    }
    for environment in &environments {
        crate::provision::end_processes(&environment.prefix());
        crate::provision::remove_server_folder(&environment.prefix());
        crate::provision::remove_partial_prefixes(environment);
    }
    let failed = |name: &str, e: std::io::Error| {
        Failure::new(
            codes::RESET_FAILED,
            format!("the {name} could not be removed: {}", e.kind()),
        )
    };
    // ya-line's files in the desktop's folders, while ya-line's record of the folders it made for
    // them is still in its data folder.
    crate::desktop::wipe(paths)?;
    // What an earlier Wipe cut short left goes first, the settings' too: it is no one's now.
    for place in places(paths, true) {
        remove_set_aside(&place.path).map_err(|e| failed(place.name, e))?;
    }
    for place in places(paths, settings) {
        let Ok(meta) = fs::symlink_metadata(&place.path) else {
            continue;
        };
        let aside = set_aside_name(&place.path);
        let removed = fs::rename(&place.path, &aside).and_then(|()| {
            if meta.is_dir() {
                fs::remove_dir_all(&aside)
            } else {
                fs::remove_file(&aside)
            }
        });
        removed.map_err(|e| failed(place.name, e))?;
    }
    drop(locks);
    Ok(())
}

/// The name a place is renamed to before it is removed.
fn set_aside_name(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    path.with_file_name(format!("{name}.wiped-{}", std::process::id()))
}

/// Removes what an earlier Wipe cut short set aside beside `path`.
fn remove_set_aside(path: &Path) -> std::io::Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Ok(());
    };
    let start = format!("{}.wiped-", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.filter_map(Result::ok) {
        if entry.file_name().to_string_lossy().starts_with(&start) {
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            } else {
                fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn quiet() -> Out {
        Out::to(Box::new(std::io::sink()))
    }

    /// A `program` that sleeps in `prefix`, once the process table shows it there, or after five
    /// seconds whatever it shows.
    fn sleeps_in(prefix: &Path, program: &Path) -> std::process::Child {
        let mut command = std::process::Command::new(program);
        command.arg("120").env("WINEPREFIX", prefix);
        let child = crate::control::spawn_written(&mut command).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let shown = || {
            crate::procs::members_of_prefixes_starting(prefix)
                .iter()
                .any(|p| p.pid == child.id())
        };
        while !shown() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }

    #[test]
    fn wipe_removes_ya_lines_places_but_never_what_their_links_lead_to() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let host = dir.path().join("host/Downloads");
        fs::create_dir_all(&host).unwrap();
        fs::write(host.join("kept.txt"), "x").unwrap();
        let profile = paths
            .environment("default")
            .join("prefix/drive_c/users/user");
        fs::create_dir_all(&profile).unwrap();
        std::os::unix::fs::symlink(&host, profile.join("Downloads")).unwrap();
        fs::create_dir_all(paths.downloads()).unwrap();
        fs::create_dir_all(paths.logs()).unwrap();
        fs::create_dir_all(&paths.config).unwrap();
        fs::write(paths.config_file(), "schema = 1\n").unwrap();
        wipe(&paths, false, &mut quiet()).unwrap();
        assert!(!paths.data.exists() && !paths.cache.exists() && !paths.state.exists());
        // Removed, not only set aside.
        let left: Vec<String> = fs::read_dir(dir.path().join("root"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".wiped-"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(paths.config_file().is_file(), "the settings are kept");
        assert_eq!(fs::read_to_string(host.join("kept.txt")).unwrap(), "x");
        wipe(&paths, true, &mut quiet()).unwrap();
        assert!(!paths.config.exists());
        // Nothing to remove: nothing fails.
        wipe(&paths, true, &mut quiet()).unwrap();
    }

    #[test]
    fn wipe_waits_for_an_update_and_removes_what_unfinished_ones_left_beside_the_appimage() {
        use std::io::BufRead as _;
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let paths = Paths::from_lookup(|name| (name == "HOME").then(|| home.clone())).unwrap();
        let folder = home.join("Applications");
        let image = folder.join("ya-line-x86_64.AppImage");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&paths.data).unwrap();
        let noted = image.as_os_str().as_encoded_bytes();
        fs::write(crate::appimage::record_path(&paths), noted).unwrap();
        let stay = [".ya-line-x86_64.AppImage.prev", "ya-line-x86_64.AppImage"];
        let go = [
            ".ya-line-x86_64.AppImage.update",
            ".ya-line-x86_64.AppImage.update.0123456789abcdef.part",
            ".ya-line-x86_64.AppImage.update.part",
        ];
        for name in stay.iter().chain(&go) {
            fs::write(folder.join(name), "").unwrap();
        }
        let there = || go.iter().filter(|name| folder.join(name).exists()).count();
        // An update is under way.
        let update = crate::update::install::lock(&paths, &mut quiet()).unwrap();
        let (said, says) = std::io::pipe().unwrap();
        let wiped = {
            let paths = paths.clone();
            std::thread::spawn(move || wipe(&paths, false, &mut Out::to(Box::new(says))))
        };
        let mut line = String::new();
        std::io::BufReader::new(said).read_line(&mut line).unwrap();
        assert!(line.starts_with("@@progress step=wait"), "{line:?}");
        assert_eq!(there(), go.len());
        drop(update);
        assert_eq!(wiped.join().unwrap(), Ok(()));
        assert_eq!(there(), 0);
        assert!(stay.iter().all(|name| folder.join(name).is_file()));
        assert!(!paths.data.exists() && !paths.cache.exists());
    }

    #[test]
    fn under_a_root_wipe_removes_the_desktop_folders_ya_line_made_there() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        fs::create_dir_all(&paths.applications).unwrap();
        fs::create_dir_all(&paths.autostart).unwrap();
        let entry = "[Desktop Entry]\nX-YaLine-Environment=default\n";
        fs::write(paths.applications.join("ya-line-default.desktop"), entry).unwrap();
        fs::write(paths.autostart.join("ya-line-default.desktop"), entry).unwrap();
        fs::create_dir_all(paths.data.join("desktop")).unwrap();
        fs::write(paths.data.join("desktop/ya-line.png"), crate::desktop::ICON).unwrap();
        wipe(&paths, true, &mut quiet()).unwrap();
        let left: Vec<String> = fs::read_dir(dir.path().join("root"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn what_a_wipe_cut_short_set_aside_goes_at_the_next_the_settings_too() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let cache = dir.path().join("root/cache.wiped-1");
        let settings = dir.path().join("root/config.wiped-2");
        fs::create_dir_all(cache.join("downloads")).unwrap();
        fs::create_dir_all(&settings).unwrap();
        fs::create_dir_all(&paths.cache).unwrap();
        wipe(&paths, false, &mut quiet()).unwrap();
        assert!(!cache.exists() && !settings.exists() && !paths.cache.exists());
    }

    #[test]
    fn under_a_root_that_holds_files_not_ya_lines_nothing_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("home");
        let paths = Paths::under(&root);
        fs::create_dir_all(paths.downloads()).unwrap();
        // The user's own files beside ya-line's: YA_LINE_ROOT pointed at a home.
        fs::create_dir_all(root.join("Documents")).unwrap();
        let err = wipe(&paths, true, &mut quiet()).unwrap_err();
        assert_eq!(err.code, codes::RESET_FAILED);
        assert!(paths.downloads().is_dir(), "something was removed");
        fs::remove_dir(root.join("Documents")).unwrap();
        // A place of a generic name that holds the user's own files.
        fs::create_dir_all(&paths.data).unwrap();
        fs::write(paths.data.join("thesis.odt"), "years of work").unwrap();
        let err = wipe(&paths, true, &mut quiet()).unwrap_err();
        assert!(err.reason.contains("data folder"), "{}", err.reason);
        assert!(paths.data.join("thesis.odt").is_file());
        assert!(paths.downloads().is_dir());
    }

    #[test]
    fn under_a_root_wipe_removes_every_place_ya_line_makes_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let paths = Paths::under(&root);
        // Each named by the function that makes it: a name `known` lacks makes every Wipe refuse.
        let folders = [
            paths.environment("default"),
            paths.runtimes(),
            crate::line_signing::cert_dir(&paths.data),
            crate::locale::compiled_dir(&paths),
            paths.downloads(),
            crate::update::dir(&paths),
            crate::session::log_dir(&paths, "default"),
        ];
        let files = [
            paths.config_file(),
            crate::control::copy_path(&paths),
            crate::handoff::handler(&paths),
            crate::appimage::record_path(&paths),
            crate::desktop::icon_path(&paths),
            crate::compatibility::kept_path(&paths),
            crate::session::lock_path(&paths, "default"),
            crate::session::socket_path(&paths, "default"),
        ];
        for folder in &folders {
            fs::create_dir_all(folder).unwrap();
        }
        for file in &files {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        crate::runtime::note_told(&paths, "some-runtime").unwrap();
        wipe(&paths, true, &mut quiet()).unwrap();
        let left = fs::read_dir(&root).unwrap().count();
        assert_eq!(left, 0, "something is left in the root");
    }

    #[test]
    fn under_a_root_the_runtime_folder_holds_only_sockets_and_locks() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        fs::create_dir_all(&paths.runtime).unwrap();
        fs::write(paths.runtime.join("default.sock"), "").unwrap();
        fs::write(paths.runtime.join("default.lock"), "").unwrap();
        fs::create_dir_all(paths.downloads()).unwrap();
        fs::write(paths.runtime.join("notes.txt"), "mine").unwrap();
        let err = wipe(&paths, false, &mut quiet()).unwrap_err();
        assert!(err.reason.contains("runtime folder"), "{}", err.reason);
        assert!(paths.downloads().is_dir());
        fs::remove_file(paths.runtime.join("notes.txt")).unwrap();
        wipe(&paths, false, &mut quiet()).unwrap();
        assert!(!paths.runtime.exists() && !paths.cache.exists());
    }

    #[test]
    fn the_windows_folders_are_wipes_in_the_xdg_layout_alone() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let lookup = |name: &str| match name {
            "HOME" => Some(home.clone()),
            _ => None,
        };
        let xdg = Paths::from_lookup(lookup).unwrap();
        let names = |paths: &Paths| -> Vec<PathBuf> {
            places(paths, false).into_iter().map(|p| p.path).collect()
        };
        let window_data = home.join(".local/share").join(LAUNCHER_ID);
        let window_cache = home.join(".cache").join(LAUNCHER_ID);
        assert!(names(&xdg).contains(&window_data), "{:?}", names(&xdg));
        assert!(names(&xdg).contains(&window_cache), "{:?}", names(&xdg));
        let rooted = Paths::under(&dir.path().join("root"));
        assert!(
            !names(&rooted).iter().any(|p| p.ends_with(LAUNCHER_ID)),
            "{:?}",
            names(&rooted)
        );
    }

    #[test]
    fn a_file_among_the_environments_is_no_environment() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        fs::create_dir_all(paths.environment("default")).unwrap();
        fs::write(paths.data.join("environments/stray"), "").unwrap();
        let found: Vec<String> = environments(&paths).into_iter().map(|e| e.name).collect();
        assert_eq!(found, ["default"]);
        wipe(&paths, false, &mut quiet()).unwrap();
        assert!(!paths.data.exists());
    }

    #[test]
    fn wipe_ends_the_programs_of_a_prefix_an_interrupted_run_was_making() {
        use std::os::unix::fs::DirBuilderExt as _;
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let partial = paths.environment("default").join("prefix.partial-999999");
        fs::create_dir_all(partial.join("drive_c")).unwrap();
        // The folder of its server, as Wine makes it and leaves it once the server was killed.
        let server = crate::provision::server_folder(&partial).unwrap();
        let mut made = fs::DirBuilder::new();
        made.recursive(true).mode(0o700).create(&server).unwrap();
        fs::write(server.join("lock"), "").unwrap();
        let mut left = sleeps_in(&partial, Path::new("sleep"));
        let wiped = wipe(&paths, false, &mut quiet());
        let (ended, server_there) = (left.try_wait().unwrap(), server.exists());
        // The test leaves neither, whatever the Wipe did.
        let _ = left.kill();
        let _ = left.wait();
        let _ = fs::remove_dir_all(&server);
        wiped.unwrap();
        assert!(ended.is_some(), "a program of the half-made Prefix runs on");
        assert!(!server_there, "the folder of its server is left in /tmp");
        assert!(!paths.data.exists());
    }

    #[test]
    fn a_place_that_is_a_link_is_refused_and_nothing_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let elsewhere = dir.path().join("other-disk/cache");
        fs::create_dir_all(elsewhere.join("downloads")).unwrap();
        fs::create_dir_all(dir.path().join("root")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &paths.cache).unwrap();
        fs::create_dir_all(paths.logs()).unwrap();
        let err = wipe(&paths, false, &mut quiet()).unwrap_err();
        assert!(
            err.reason.contains("cache") && err.reason.contains("link"),
            "{}",
            err.reason
        );
        assert!(!err.reason.contains('/'), "a path in {}", err.reason);
        assert!(paths.logs().is_dir() && elsewhere.join("downloads").is_dir());
    }

    #[test]
    fn a_wipe_that_is_refused_has_not_stopped_the_application() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let prefix = paths.environment("default").join("prefix");
        fs::create_dir_all(&prefix).unwrap();
        fs::write(dir.path().join("root/notes.txt"), "x").unwrap();
        // A program of the Session is one that an executable of Wine's runs.
        let wine = dir.path().join("wine-preloader");
        fs::copy("/usr/bin/sleep", &wine).unwrap();
        let mut application = sleeps_in(&prefix, &wine);
        let ran = runs(&paths, "default");
        let refused = reset(&paths, "default", Level::Wipe, true, false, &mut quiet());
        let ended = application.try_wait().unwrap();
        let _ = application.kill();
        let _ = application.wait();
        assert!(ran, "the program was not taken for the application");
        assert_eq!(refused.unwrap_err().code, codes::RESET_FAILED);
        assert!(ended.is_none(), "the application was stopped for nothing");
    }

    #[test]
    fn settings_that_share_a_folder_with_a_place_are_not_removed_unasked() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::under(&dir.path().join("root"));
        paths.config = paths.data.clone();
        fs::create_dir_all(&paths.data).unwrap();
        fs::write(paths.data.join("config.toml"), "schema = 1\n").unwrap();
        let err = wipe(&paths, false, &mut quiet()).unwrap_err();
        assert!(err.reason.contains("settings share"), "{}", err.reason);
        assert!(paths.data.join("config.toml").is_file());
        wipe(&paths, true, &mut quiet()).unwrap();
        assert!(!paths.data.exists());
    }

    #[test]
    fn each_level_says_exactly_what_it_keeps_and_removes() {
        let names = |list: &str| -> Vec<String> {
            let mut names: Vec<String> = list
                .split(',')
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .collect();
            names.sort();
            names
        };
        let every = names(
            "environments,application,app-data,stale-plugins,installer,downloads,runtimes,\
             ya-line-files,settings,logs,runtime-files,window,desktop",
        );
        for level in [Level::Repair, Level::Reinstall, Level::Wipe] {
            for settings in [false, true] {
                let (keeps, removes) = level.plan(settings);
                // Every part is named once, as kept or as removed.
                let mut both = names(keeps);
                both.extend(names(removes));
                both.sort();
                assert_eq!(both, every, "{level:?} {settings}");
            }
        }
        assert_eq!(names(Level::Repair.plan(false).1), ["stale-plugins"]);
        assert_eq!(
            names(Level::Reinstall.plan(false).1),
            ["application", "installer"]
        );
        assert_eq!(names(Level::Wipe.plan(false).0), ["settings"]);
        assert_eq!(names(Level::Wipe.plan(true).0), Vec::<String>::new());
    }
}
