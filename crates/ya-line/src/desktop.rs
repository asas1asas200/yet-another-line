//! The menu entry, its icon and start on login (`docs/desktop.md`).
//!
//! The Provisioning step [`crate::provision::DesktopStep`] writes a user-level desktop entry for the
//! default Environment in the desktop's folder of menu entries, which runs the AppImage ya-line was last
//! started from (`ya-line start`, which shows the application when it runs already) and names the window
//! class of the application's windows, so that a dock or a taskbar groups them under it. While
//! [`SETTING`] is on, the same entry, which starts the application hidden, is in the desktop's folder
//! of what starts on login. Beside the menu entry, hidden entries name the windows of the
//! application's other programs, as LINE's calls and its media viewer, and the Launcher window's, so
//! that a dock or a taskbar shows the application's name and icon for them, and ya-line's, in place
//! of their window class. The icon is ya-line's, kept in ya-line's data folder. Starting the AppImage
//! from another place points the files there ([`follow`]); Wipe removes them, and the folders ya-line
//! made for them ([`wipe`]).
//!
//! Each file of ya-line's in the desktop's folders carries [`MARK`], naming its Environment: a file
//! of the same name without it is not ya-line's, and nothing here changes or removes it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::appimage;
use crate::codes;
use crate::config::Config;
use crate::environment::Environment;
use crate::out::Failure;
use crate::paths::Paths;
use crate::profile::Profile;

/// The setting that starts the application on login, hidden, with the Launcher window closed.
pub const SETTING: &str = "general.start_on_login";

/// ya-line's icon, the Launcher window's own, which the menu entry shows.
pub const ICON: &[u8] = include_bytes!("../../../launcher/src-tauri/icons/128x128.png");

/// The key every file of ya-line's in the desktop's folders carries, naming its Environment.
pub const MARK: &str = "X-YaLine-Environment";

/// The argument of `ya-line start` that starts the application hidden.
pub const HIDDEN: &str = "--hidden";

/// The only Environment with a menu entry: ya-line's commands start the default one.
pub const ENVIRONMENT: &str = crate::environment::DEFAULT;

/// ya-line's file for the Environment `name` in either of the desktop's folders.
pub fn file_name(name: &str) -> String {
    format!("ya-line-{name}.desktop")
}

/// The window class of the Launcher window: GTK names an X window's instance after its program,
/// `ya-line-launcher` in the AppImage (`packaging/appimage/start-window`).
pub const LAUNCHER_CLASS: &str = "ya-line-launcher";

/// ya-line's hidden entry for the Launcher window: named as its class, which GNOME Shell also looks
/// for as a file of that name.
pub const LAUNCHER_FILE: &str = "ya-line-launcher.desktop";

/// ya-line's hidden entry in the desktop's folder of menu entries for the windows of `class`, a
/// program of the Environment `name`'s application other than its main one.
pub fn window_file_name(name: &str, class: &str) -> String {
    let program = class.strip_suffix(".exe").unwrap_or(class);
    format!("ya-line-{name}-{program}.desktop")
}

/// The menu entry of the Environment `name`.
pub fn entry_path(paths: &Paths, name: &str) -> PathBuf {
    paths.applications.join(file_name(name))
}

/// The file that starts the application of the Environment `name` on login.
pub fn autostart_path(paths: &Paths, name: &str) -> PathBuf {
    paths.autostart.join(file_name(name))
}

/// ya-line's folder for what the desktop's files refer to, in its data folder.
fn own_dir(paths: &Paths) -> PathBuf {
    paths.data.join("desktop")
}

/// The icon the menu entry shows: in ya-line's data folder, which Wipe removes.
pub fn icon_path(paths: &Paths) -> PathBuf {
    own_dir(paths).join("ya-line.png")
}

/// The record of the desktop's folders ya-line made for its files, one a line: Wipe removes each
/// again once it is empty, and no folder that was there before.
fn made_path(paths: &Paths) -> PathBuf {
    own_dir(paths).join("made")
}

/// The window class Wine gives the windows of the application's main program, the first of the
/// profile's process images: winex11 names an X window's class and instance after its process's
/// image name in lower case (`docs/research/wine11-integration.md`, 3.3).
pub fn window_class(profile: &Profile) -> Option<String> {
    profile.processes.first().map(|image| image.to_lowercase())
}

/// `arg` as one argument of an entry's `Exec` (Desktop Entry Specification): quoted, with `"`,
/// `` ` ``, `$` and `\` escaped in the quotes, and `%` doubled, which a field code would take
/// otherwise. `None` for an argument with a control character, which no entry holds.
fn exec_argument(arg: &str) -> Option<String> {
    if arg.chars().any(char::is_control) {
        return None;
    }
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    Some(quoted)
}

/// A value of the specification's string type: its backslashes doubled. The value holds no control
/// character, as every value here is checked for.
fn string(value: &str) -> String {
    value.replace('\\', "\\\\")
}

/// What the files are to say: the AppImage they run, the icon, and the profile they are for.
#[derive(Clone)]
struct Facts<'a> {
    image: &'a str,
    icon: &'a str,
    name: &'a str,
    class: Option<String>,
    environment: &'a str,
}

/// The `[Desktop Entry]` group both files share, with `exec`, already an `Exec` value.
fn group(facts: &Facts<'_>, exec: &str) -> String {
    let name = facts.name;
    let mut text = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment={name} for Windows through ya-line, an unofficial launcher\n\
         Comment[ja]=非公式ランチャー ya-line で動く Windows 版 {name}\n\
         Comment[zh_TW]=透過非官方啟動器 ya-line 執行的 Windows 版 {name}\n\
         Exec={exec}\n\
         TryExec={image}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Network;InstantMessaging;\n\
         StartupNotify=false\n",
        name = string(name),
        exec = string(exec),
        image = string(facts.image),
        icon = string(facts.icon),
    );
    if let Some(class) = &facts.class {
        text.push_str(&format!("StartupWMClass={}\n", string(class)));
    }
    text
}

/// The menu entry: `ya-line start` from the AppImage, which shows the application when it runs, and
/// an action that opens the Launcher window.
fn entry_text(facts: &Facts<'_>, image: &str) -> String {
    let mut text = group(facts, &format!("{image} start"));
    text.push_str(&format!(
        "Actions=launcher;\n\
         {MARK}={environment}\n\
         \n\
         [Desktop Action launcher]\n\
         Name=Open ya-line\n\
         Name[ja]=ya-line を開く\n\
         Name[zh_TW]=開啟 ya-line\n\
         Exec={exec}\n",
        environment = facts.environment,
        exec = string(image),
    ));
    text
}

/// A hidden entry that names the windows of another program of the application's, whose class
/// `facts` names: a dock or a taskbar finds it by that class (`StartupWMClass`) and shows its name
/// and icon for them. It runs what the menu entry runs.
fn window_entry_text(facts: &Facts<'_>, image: &str) -> String {
    let mut text = group(facts, &format!("{image} start"));
    text.push_str(&format!("NoDisplay=true\n{MARK}={}\n", facts.environment));
    text
}

/// The hidden entry that names the Launcher window ya-line's, by its class, with ya-line's icon. It
/// runs the AppImage without arguments, which opens the window.
fn launcher_entry_text(facts: &Facts<'_>, image: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=ya-line\n\
         Comment=Unofficial launcher for {name} for Windows\n\
         Exec={exec}\n\
         TryExec={try_exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         StartupNotify=false\n\
         StartupWMClass={LAUNCHER_CLASS}\n\
         {MARK}={environment}\n",
        name = string(facts.name),
        exec = string(image),
        try_exec = string(facts.image),
        icon = string(facts.icon),
        environment = facts.environment,
    )
}

/// The file that starts the application on login: `ya-line start --hidden` from the AppImage, which
/// opens no Launcher window.
fn autostart_text(facts: &Facts<'_>, image: &str) -> String {
    let mut text = group(facts, &format!("{image} start {HIDDEN}"));
    text.push_str(&format!("{MARK}={}\n", facts.environment));
    text
}

/// What ya-line is to have in the desktop's folders for the Environment `name` now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// The menu entry.
    pub entry: String,
    /// The file that starts the application on login, while the setting is on.
    pub autostart: Option<String>,
    /// The hidden entries beside the menu entry, each by its file name in the desktop's folder of
    /// menu entries, with its text: one for each program of the application's after its main one,
    /// and the Launcher window's.
    pub windows: Vec<(String, String)>,
}

/// What ya-line is to have in the desktop's folders for the Environment `name`, given its `profile`
/// and the configuration: `None` for an Environment other than the default one, and while no
/// AppImage is known, or its path or the icon's cannot be written in an entry. The AppImage is the
/// one ya-line was last started from ([`appimage::recorded`]).
pub fn wanted(paths: &Paths, name: &str, profile: &Profile, config: &Config) -> Option<Wanted> {
    if name != ENVIRONMENT {
        return None;
    }
    let image = appimage::recorded(paths)?;
    let image = image.to_str()?;
    let icon = icon_path(paths);
    let icon = icon.to_str()?;
    let quoted = exec_argument(image)?;
    if icon.chars().any(char::is_control) {
        return None;
    }
    let facts = Facts {
        image,
        icon,
        name: &profile.name,
        class: window_class(profile),
        environment: name,
    };
    let on = config.value(SETTING) == "true";
    let mut windows: Vec<(String, String)> = profile
        .processes
        .iter()
        .skip(1)
        .map(|program| {
            let class = program.to_lowercase();
            let text = window_entry_text(
                &Facts {
                    class: Some(class.clone()),
                    ..facts.clone()
                },
                &quoted,
            );
            (window_file_name(name, &class), text)
        })
        .collect();
    windows.push((
        LAUNCHER_FILE.to_owned(),
        launcher_entry_text(&facts, &quoted),
    ));
    Some(Wanted {
        entry: entry_text(&facts, &quoted),
        autostart: on.then(|| autostart_text(&facts, &quoted)),
        windows,
    })
}

/// The Environment a file of the desktop's folders names by [`MARK`]: `None` for a file that is not
/// ya-line's, or cannot be read.
fn marked(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix(MARK)?.strip_prefix('='))
        .map(str::to_owned)
}

/// Why the desktop's folders do not hold what `wanted` says, the first thing found; `None` when
/// they do.
pub fn differs(paths: &Paths, name: &str, wanted: &Wanted) -> Option<String> {
    if fs::read(icon_path(paths)).ok().as_deref() != Some(ICON) {
        return Some("the menu entry's icon is missing or out of date".into());
    }
    let entry = entry_path(paths, name);
    if fs::read_to_string(&entry).ok().as_deref() != Some(wanted.entry.as_str()) {
        return Some(if entry.exists() {
            "the menu entry is out of date".into()
        } else {
            "there is no menu entry".into()
        });
    }
    for (file, text) in &wanted.windows {
        let path = paths.applications.join(file);
        if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            return Some(if path.exists() {
                "an entry that names the application's windows is out of date".into()
            } else {
                "an entry that names the application's windows is missing".into()
            });
        }
    }
    if !unwanted_windows(paths, name, wanted).is_empty() {
        return Some("an entry names windows the application no longer has".into());
    }
    let autostart = autostart_path(paths, name);
    match &wanted.autostart {
        Some(text) if fs::read_to_string(&autostart).ok().as_deref() != Some(text.as_str()) => Some(
            "start on login is on, and the file that starts the application is not as it is to be"
                .into(),
        ),
        None if marked(&autostart).as_deref() == Some(name) => {
            Some("start on login is off, and the file that starts the application is there".into())
        }
        _ => None,
    }
}

/// A failure to write one of the files, named by what it is: its path can hold the user's name.
fn unwritable(what: &str, e: &std::io::Error) -> Failure {
    Failure::new(
        codes::DESKTOP_UNWRITABLE,
        format!("{what} could not be written: {}", e.kind()),
    )
}

/// Makes `dir`, one of the desktop's folders, when it is not there, and notes it first in ya-line's
/// record of the folders it made, so that Wipe removes it again. Its parent, an XDG base folder, is
/// made as well when it is missing, but not noted: Wipe leaves the base folders (`docs/reset.md`).
fn make_dir(paths: &Paths, dir: &Path) -> Result<(), Failure> {
    if dir.is_dir() {
        return Ok(());
    }
    let record = made_path(paths);
    let mut made = fs::read_to_string(&record).unwrap_or_default();
    let line = dir.to_string_lossy();
    if !made.lines().any(|l| l == line) {
        made.push_str(&line);
        made.push('\n');
        fs::create_dir_all(own_dir(paths))
            .map_err(|e| unwritable("ya-line's record of folders", &e))?;
        fs::write(&record, made).map_err(|e| unwritable("ya-line's record of folders", &e))?;
    }
    fs::create_dir_all(dir).map_err(|e| unwritable("a folder of the desktop's", &e))
}

/// Writes `text` to `path` beside itself and renames it into place, so that a reader never finds
/// half of it.
fn write(path: &Path, text: &[u8], what: &str) -> Result<(), Failure> {
    let partial = crate::environment::draft_beside(path);
    let written = fs::write(&partial, text).and_then(|()| fs::rename(&partial, path));
    if let Err(e) = written {
        let _ = fs::remove_file(&partial);
        return Err(unwritable(what, &e));
    }
    Ok(())
}

/// Removes ya-line's file at `path`, one that names the Environment `name`; leaves a file that does
/// not.
fn remove_own(path: &Path, name: &str) -> Result<(), Failure> {
    if marked(path).as_deref() != Some(name) {
        return Ok(());
    }
    fs::remove_file(path).map_err(|e| {
        Failure::new(
            codes::DESKTOP_UNWRITABLE,
            format!(
                "the file that starts the application on login could not be removed: {}",
                e.kind()
            ),
        )
    })
}

/// Puts what `wanted` says in the desktop's folders: the icon, the entry, and the file that starts
/// the application on login, or none. A file of the same name that is not ya-line's is replaced
/// only when ya-line is to have one there.
pub fn put(paths: &Paths, name: &str, wanted: &Wanted) -> Result<(), Failure> {
    let icon = icon_path(paths);
    if fs::read(&icon).ok().as_deref() != Some(ICON) {
        fs::create_dir_all(own_dir(paths)).map_err(|e| unwritable("the menu entry's icon", &e))?;
        write(&icon, ICON, "the menu entry's icon")?;
    }
    let entry = entry_path(paths, name);
    if fs::read_to_string(&entry).ok().as_deref() != Some(wanted.entry.as_str()) {
        make_dir(paths, &paths.applications)?;
        write(&entry, wanted.entry.as_bytes(), "the menu entry")?;
    }
    put_windows(paths, wanted)?;
    for path in unwanted_windows(paths, name, wanted) {
        fs::remove_file(&path).map_err(|e| {
            Failure::new(
                codes::DESKTOP_UNWRITABLE,
                format!(
                    "an entry that names the application's windows could not be removed: {}",
                    e.kind()
                ),
            )
        })?;
    }
    let autostart = autostart_path(paths, name);
    match &wanted.autostart {
        Some(text) => {
            if fs::read_to_string(&autostart).ok().as_deref() != Some(text.as_str()) {
                make_dir(paths, &paths.autostart)?;
                write(
                    &autostart,
                    text.as_bytes(),
                    "the file that starts the application on login",
                )?;
            }
        }
        None => remove_own(&autostart, name)?,
    }
    Ok(())
}

/// Writes each hidden entry `wanted` names that is not as it is to be.
fn put_windows(paths: &Paths, wanted: &Wanted) -> Result<(), Failure> {
    for (file, text) in &wanted.windows {
        let path = paths.applications.join(file);
        if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            make_dir(paths, &paths.applications)?;
            write(
                &path,
                text.as_bytes(),
                "an entry that names the application's windows",
            )?;
        }
    }
    Ok(())
}

/// ya-line's files in the desktop's folder of menu entries that name the Environment `name` and
/// that it is not to have: hidden entries of programs its application no longer has.
fn unwanted_windows(paths: &Paths, name: &str, wanted: &Wanted) -> Vec<PathBuf> {
    let menu_entry = entry_path(paths, name);
    own_files(paths)
        .into_iter()
        .filter(|(path, of)| {
            of == name
                && path.parent() == Some(paths.applications.as_path())
                && *path != menu_entry
                && !wanted
                    .windows
                    .iter()
                    .any(|(file, _)| path.file_name() == Some(std::ffi::OsStr::new(file)))
        })
        .map(|(path, _)| path)
        .collect()
}

/// Whether ya-line gives its files in the desktop's folders names such as `file`.
fn own_name(file: &str) -> bool {
    file.starts_with("ya-line-") && file.ends_with(".desktop")
}

/// The files of the desktop's folders [`MARK`] names as ya-line's, of any Environment.
fn own_files(paths: &Paths) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for dir in [&paths.applications, &paths.autostart] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let file = entry.file_name();
            let file = file.to_string_lossy();
            if !own_name(&file) {
                continue;
            }
            if let Some(name) = marked(&entry.path()) {
                found.push((entry.path(), name));
            }
        }
    }
    found
}

/// Points ya-line's files in the desktop's folders at the AppImage ya-line was started from now,
/// after it noted it: the files that are there are written again as they are to be, and none is
/// added. What cannot be done now is left to the next Provisioning, which says why.
pub fn follow(paths: &Paths) {
    let Ok(config) = Config::load(paths) else {
        return;
    };
    let name = ENVIRONMENT;
    let entry = entry_path(paths, name);
    let autostart = autostart_path(paths, name);
    let has_entry = marked(&entry).as_deref() == Some(name);
    let has_autostart = marked(&autostart).as_deref() == Some(name);
    if !has_entry && !has_autostart {
        return;
    }
    let profile = Environment::new(paths, name).profile(&config);
    let Some(wanted) = wanted(paths, name, &profile, &config) else {
        return;
    };
    if has_entry && fs::read_to_string(&entry).ok().as_deref() != Some(wanted.entry.as_str()) {
        let _ = write(&entry, wanted.entry.as_bytes(), "the menu entry");
    }
    // The hidden entries go with the menu entry.
    if has_entry {
        let _ = put_windows(paths, &wanted);
    }
    if has_autostart
        && let Some(text) = &wanted.autostart
        && fs::read_to_string(&autostart).ok().as_deref() != Some(text.as_str())
    {
        let _ = write(
            &autostart,
            text.as_bytes(),
            "the file that starts the application on login",
        );
    }
}

/// Turns start on login on or off as [`SETTING`] says now, at once, for the default Environment
/// once its application is installed and an AppImage is known; before that the setting waits for
/// the Provisioning that installs it. The menu entry and its icon are put in place as well.
pub fn settle(paths: &Paths) -> Result<(), Failure> {
    let config = Config::load(paths)?;
    let name = ENVIRONMENT;
    let environment = Environment::new(paths, name);
    let profile = environment.profile(&config);
    if config.value(SETTING) != "true" {
        return remove_own(&autostart_path(paths, name), name);
    }
    if environment.entry(&profile).is_none() {
        return Ok(());
    }
    match wanted(paths, name, &profile, &config) {
        Some(wanted) => put(paths, name, &wanted),
        None => Ok(()),
    }
}

/// What ya-line's file at `path`, one naming the Environment `name`, runs, for Doctor: the AppImage
/// its `TryExec` names. `None` when the file is not ya-line's.
pub fn runs(path: &Path, name: &str) -> Option<PathBuf> {
    if marked(path).as_deref() != Some(name) {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .take_while(|line| !line.starts_with("[Desktop Action"))
        .find_map(|line| line.strip_prefix("TryExec="))
        .map(|value| PathBuf::from(value.replace("\\\\", "\\")))
}

/// Wipe's part: removes ya-line's files from the desktop's folders, then each folder ya-line made
/// for them that is empty now. The icon and the record go with ya-line's data folder.
pub fn wipe(paths: &Paths) -> Result<(), Failure> {
    let failed = |what: &str, e: std::io::Error| {
        Failure::new(
            codes::RESET_FAILED,
            format!("the {what} could not be removed: {}", e.kind()),
        )
    };
    for (path, _) in own_files(paths) {
        fs::remove_file(&path).map_err(|e| failed("menu entry or start on login", e))?;
    }
    for dir in [&paths.applications, &paths.autostart] {
        crate::environment::remove_drafts(dir, own_name);
    }
    let made = fs::read_to_string(made_path(paths)).unwrap_or_default();
    for line in made.lines() {
        let dir = Path::new(line);
        // Only the desktop's two folders are ever noted, and only while empty are they removed.
        if dir != paths.applications && dir != paths.autostart {
            continue;
        }
        let empty = fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none());
        if empty {
            fs::remove_dir(dir).map_err(|e| failed("folder of the desktop's", e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn profile() -> Profile {
        Profile::built_in("stand-in").unwrap()
    }

    /// The XDG layout under a home of the test's own.
    fn paths_in(home: &Path) -> Paths {
        let home = home.to_owned();
        Paths::from_lookup(|name| (name == "HOME").then(|| home.clone())).unwrap()
    }

    /// Notes `image` as the AppImage ya-line was started from, and makes it a file.
    fn started_from(paths: &Paths, image: &Path) {
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(image, "").unwrap();
        fs::create_dir_all(&paths.data).unwrap();
        fs::write(
            appimage::record_path(paths),
            image.as_os_str().as_encoded_bytes(),
        )
        .unwrap();
    }

    fn config_with(paths: &Paths, on: bool) -> Config {
        if on {
            Config::edit(paths, SETTING, "true").unwrap();
        }
        Config::load(paths).unwrap()
    }

    /// Every file under `dir`, by its path below it, with its bytes; folders as `None`.
    fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut todo = vec![dir.to_owned()];
        while let Some(at) = todo.pop() {
            let Ok(entries) = fs::read_dir(&at) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                let below = path.strip_prefix(dir).unwrap().to_owned();
                if path.is_dir() {
                    found.insert(below, None);
                    todo.push(path);
                } else {
                    found.insert(below, Some(fs::read(&path).unwrap()));
                }
            }
        }
        found
    }

    #[test]
    fn an_argument_is_quoted_as_the_specification_says() {
        assert_eq!(
            exec_argument("/home/a b/ya-line.AppImage").unwrap(),
            r#""/home/a b/ya-line.AppImage""#
        );
        assert_eq!(
            exec_argument(r#"/x/"q"`b`$v\w%u"#).unwrap(),
            r#""/x/\"q\"\`b\`\$v\\w%%u""#
        );
        assert_eq!(exec_argument("/x/a\nb"), None);
        assert_eq!(exec_argument("/x/a\tb"), None);
        // The string type's escape comes on top: a backslash in the quotes is four in the file.
        assert_eq!(string(&exec_argument(r"/x\y").unwrap()), r#""/x\\\\y""#);
    }

    #[test]
    fn the_window_class_is_the_main_programs_image_in_lower_case() {
        assert_eq!(window_class(&profile()).as_deref(), Some("stand-in.exe"));
        let line = Profile::built_in("line").unwrap();
        assert_eq!(window_class(&line).as_deref(), Some("line.exe"));
    }

    #[test]
    fn the_entry_runs_the_appimage_names_the_class_and_opens_the_window_as_its_action() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        let image = dir.path().join("Apps/my apps/ya-line.AppImage");
        started_from(&paths, &image);
        let wanted = wanted(&paths, "default", &profile(), &config_with(&paths, false)).unwrap();
        let image = image.to_str().unwrap();
        let lines: Vec<&str> = wanted.entry.lines().collect();
        assert_eq!(lines[0], "[Desktop Entry]");
        assert!(lines.contains(&"Type=Application"));
        assert!(lines.contains(&"Name=Stand-in"));
        assert!(lines.contains(&format!("Exec=\"{image}\" start").as_str()));
        assert!(lines.contains(&format!("TryExec={image}").as_str()));
        let icon = icon_path(&paths);
        assert!(lines.contains(&format!("Icon={}", icon.display()).as_str()));
        assert!(lines.contains(&"StartupWMClass=stand-in.exe"));
        assert!(lines.contains(&"StartupNotify=false"));
        assert!(lines.contains(&"X-YaLine-Environment=default"));
        let action = lines
            .iter()
            .position(|l| *l == "[Desktop Action launcher]")
            .unwrap();
        assert!(lines.contains(&"Actions=launcher;"));
        assert_eq!(
            lines[action + 1..]
                .iter()
                .filter(|l| l.starts_with("Exec="))
                .count(),
            1
        );
        assert!(lines[action..].contains(&format!("Exec=\"{image}\"").as_str()));
        assert_eq!(wanted.autostart, None);
        // Only the default Environment has one, and only once an AppImage is known.
        assert_eq!(
            super::wanted(&paths, "other", &profile(), &config_with(&paths, false)),
            None
        );
        fs::remove_file(appimage::record_path(&paths)).unwrap();
        assert_eq!(
            super::wanted(&paths, "default", &profile(), &config_with(&paths, false)),
            None
        );
    }

    #[test]
    fn start_on_login_starts_it_hidden_and_opens_no_window() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        let image = dir.path().join("ya-line.AppImage");
        started_from(&paths, &image);
        let wanted = wanted(&paths, "default", &profile(), &config_with(&paths, true)).unwrap();
        let autostart = wanted.autostart.unwrap();
        let exec: Vec<&str> = autostart
            .lines()
            .filter(|l| l.starts_with("Exec="))
            .collect();
        assert_eq!(
            exec,
            [format!("Exec=\"{}\" start --hidden", image.display()).as_str()]
        );
        assert!(!autostart.contains("[Desktop Action"));
        assert!(autostart.contains("\nX-YaLine-Environment=default\n"));
        assert!(autostart.contains("\nStartupWMClass=stand-in.exe\n"));
    }

    #[test]
    fn put_writes_what_is_wanted_and_differs_tells_what_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        started_from(&paths, &dir.path().join("ya-line.AppImage"));
        let on = wanted(&paths, "default", &profile(), &config_with(&paths, true)).unwrap();
        assert_eq!(
            differs(&paths, "default", &on).as_deref(),
            Some("the menu entry's icon is missing or out of date")
        );
        put(&paths, "default", &on).unwrap();
        assert_eq!(differs(&paths, "default", &on), None);
        assert_eq!(fs::read(icon_path(&paths)).unwrap(), ICON);
        assert_eq!(
            fs::read_to_string(entry_path(&paths, "default")).unwrap(),
            on.entry
        );
        assert_eq!(
            fs::read_to_string(autostart_path(&paths, "default")).unwrap(),
            on.autostart.clone().unwrap()
        );
        // Off: the file that starts it goes, and nothing else.
        let off = Wanted {
            autostart: None,
            ..on.clone()
        };
        assert!(differs(&paths, "default", &off).unwrap().contains("off"));
        put(&paths, "default", &off).unwrap();
        assert!(!autostart_path(&paths, "default").exists());
        assert!(entry_path(&paths, "default").exists());
        assert_eq!(differs(&paths, "default", &off), None);
        // An entry changed by hand, or gone, is needed again.
        fs::write(entry_path(&paths, "default"), "[Desktop Entry]\n").unwrap();
        assert_eq!(
            differs(&paths, "default", &off).as_deref(),
            Some("the menu entry is out of date")
        );
        fs::remove_file(entry_path(&paths, "default")).unwrap();
        assert_eq!(
            differs(&paths, "default", &off).as_deref(),
            Some("there is no menu entry")
        );
    }

    #[test]
    fn a_file_of_the_same_name_that_is_not_ya_lines_is_left_unless_ya_line_is_to_have_one_there() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        started_from(&paths, &dir.path().join("ya-line.AppImage"));
        let off = wanted(&paths, "default", &profile(), &config_with(&paths, false)).unwrap();
        fs::create_dir_all(&paths.autostart).unwrap();
        let theirs = "[Desktop Entry]\nName=someone else's\n";
        fs::write(autostart_path(&paths, "default"), theirs).unwrap();
        put(&paths, "default", &off).unwrap();
        assert_eq!(
            fs::read_to_string(autostart_path(&paths, "default")).unwrap(),
            theirs
        );
        assert_eq!(differs(&paths, "default", &off), None);
        wipe(&paths).unwrap();
        assert_eq!(
            fs::read_to_string(autostart_path(&paths, "default")).unwrap(),
            theirs
        );
    }

    #[test]
    fn follow_points_the_files_that_are_there_at_the_new_place_and_adds_none() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        // Nothing there: nothing is added.
        started_from(&paths, &dir.path().join("old/ya-line.AppImage"));
        config_with(&paths, true);
        follow(&paths);
        assert!(!entry_path(&paths, "default").exists());
        assert!(!autostart_path(&paths, "default").exists());
        let config = Config::load(&paths).unwrap();
        let old = wanted(&paths, "default", &profile(), &config).unwrap();
        put(&paths, "default", &old).unwrap();
        let new = dir.path().join("new place/ya-line.AppImage");
        started_from(&paths, &new);
        follow(&paths);
        let entry = fs::read_to_string(entry_path(&paths, "default")).unwrap();
        assert!(
            entry.contains(&format!("Exec=\"{}\" start\n", new.display())),
            "{entry}"
        );
        assert!(!entry.contains("/old/"));
        let autostart = fs::read_to_string(autostart_path(&paths, "default")).unwrap();
        assert!(autostart.contains(&format!("Exec=\"{}\" start --hidden\n", new.display())));
        assert_eq!(
            runs(&entry_path(&paths, "default"), "default").as_deref(),
            Some(new.as_path())
        );
        assert_eq!(
            runs(&autostart_path(&paths, "default"), "default").as_deref(),
            Some(new.as_path())
        );
        // Start on login alone stays alone: a menu entry its user removed does not come back.
        fs::remove_file(entry_path(&paths, "default")).unwrap();
        started_from(&paths, &dir.path().join("fourth/ya-line.AppImage"));
        follow(&paths);
        assert!(!entry_path(&paths, "default").exists());
        assert!(
            runs(&autostart_path(&paths, "default"), "default")
                .unwrap()
                .starts_with(dir.path().join("fourth"))
        );
        put(
            &paths,
            "default",
            &wanted(&paths, "default", &profile(), &config).unwrap(),
        )
        .unwrap();
        // An entry alone stays alone.
        fs::remove_file(autostart_path(&paths, "default")).unwrap();
        started_from(&paths, &dir.path().join("third/ya-line.AppImage"));
        follow(&paths);
        assert!(!autostart_path(&paths, "default").exists());
        assert!(
            runs(&entry_path(&paths, "default"), "default")
                .unwrap()
                .starts_with(dir.path().join("third"))
        );
    }

    #[test]
    fn a_path_with_a_backslash_reads_back_as_it_was_written() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        // One backslash and a dollar sign, which the entry escapes twice: as an argument, then as a
        // string.
        let image = dir.path().join(r"odd\name $HOME/ya-line.AppImage");
        started_from(&paths, &image);
        let wanted = wanted(&paths, "default", &profile(), &config_with(&paths, false)).unwrap();
        put(&paths, "default", &wanted).unwrap();
        assert_eq!(
            runs(&entry_path(&paths, "default"), "default").as_deref(),
            Some(image.as_path())
        );
        let exec = wanted
            .entry
            .lines()
            .find(|l| l.starts_with("Exec="))
            .unwrap();
        assert!(exec.contains(r"odd\\\\name \\$HOME"), "{exec}");
    }

    #[test]
    fn wipe_leaves_the_desktops_folders_as_they_were_before() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let paths = paths_in(&home);
        // Another program's entry was there, and no folder for what starts on login.
        fs::create_dir_all(&paths.applications).unwrap();
        fs::write(
            paths.applications.join("other.desktop"),
            "[Desktop Entry]\n",
        )
        .unwrap();
        let before = (tree(&paths.applications), paths.autostart.exists());
        started_from(&paths, &dir.path().join("ya-line.AppImage"));
        let on = wanted(&paths, "default", &profile(), &config_with(&paths, true)).unwrap();
        put(&paths, "default", &on).unwrap();
        assert!(autostart_path(&paths, "default").is_file());
        // What a run killed while it wrote that file left: no process has an id above 2^22.
        let draft = paths.autostart.join("ya-line-default.desktop.4194305");
        fs::write(draft, "[Desktop Entry]\n").unwrap();
        wipe(&paths).unwrap();
        assert_eq!(
            (tree(&paths.applications), paths.autostart.exists()),
            before
        );
        // A folder ya-line made that holds another program's file by then is left.
        put(&paths, "default", &on).unwrap();
        fs::write(paths.autostart.join("theirs.desktop"), "x").unwrap();
        wipe(&paths).unwrap();
        assert_eq!(
            tree(&paths.autostart).keys().cloned().collect::<Vec<_>>(),
            [PathBuf::from("theirs.desktop")]
        );
    }

    #[test]
    fn settle_follows_the_setting_once_the_application_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        started_from(&paths, &dir.path().join("ya-line.AppImage"));
        config_with(&paths, true);
        // Not installed: nothing yet.
        settle(&paths).unwrap();
        assert!(!autostart_path(&paths, "default").exists());
        // Installed: the Stand-in's entry point is in the Prefix.
        let environment = Environment::new(&paths, "default");
        let profile = profile();
        let launcher = environment
            .prefix()
            .join("drive_c/users/user/AppData/Local/YaLineStandIn/bin/stand-in-launcher.exe");
        fs::create_dir_all(launcher.parent().unwrap()).unwrap();
        fs::write(&launcher, "").unwrap();
        assert!(environment.entry(&profile).is_some());
        settle(&paths).unwrap();
        assert!(autostart_path(&paths, "default").is_file());
        assert!(entry_path(&paths, "default").is_file());
        Config::edit(&paths, SETTING, "false").unwrap();
        settle(&paths).unwrap();
        assert!(!autostart_path(&paths, "default").exists());
        assert!(entry_path(&paths, "default").is_file());
    }

    #[test]
    fn hidden_entries_name_the_other_programs_windows_and_the_launcher_window() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        let image = dir.path().join("ya-line.AppImage");
        started_from(&paths, &image);
        let wanted = wanted(&paths, "default", &profile(), &config_with(&paths, false)).unwrap();
        let files: Vec<&str> = wanted.windows.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            files,
            [
                "ya-line-default-stand-in-launcher.desktop",
                "ya-line-default-stand-in-viewer.desktop",
                "ya-line-default-stand-in-call.desktop",
                "ya-line-launcher.desktop",
            ]
        );
        let image = image.to_str().unwrap();
        for ((_, text), class) in wanted.windows.iter().zip([
            "stand-in-launcher.exe",
            "stand-in-viewer.exe",
            "stand-in-call.exe",
        ]) {
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines[0], "[Desktop Entry]");
            assert!(lines.contains(&"Name=Stand-in"), "{text}");
            assert!(
                lines.contains(&format!("StartupWMClass={class}").as_str()),
                "{text}"
            );
            assert!(lines.contains(&"NoDisplay=true"), "{text}");
            assert!(
                lines.contains(&format!("Exec=\"{image}\" start").as_str()),
                "{text}"
            );
            assert!(lines.contains(&"X-YaLine-Environment=default"), "{text}");
            assert!(!text.contains("[Desktop Action"), "{text}");
        }
        let launcher: Vec<&str> = wanted.windows[3].1.lines().collect();
        assert!(launcher.contains(&"Name=ya-line"));
        assert!(launcher.contains(&"StartupWMClass=ya-line-launcher"));
        assert!(launcher.contains(&"NoDisplay=true"));
        assert!(launcher.contains(&format!("Exec=\"{image}\"").as_str()));
        assert!(launcher.contains(&format!("TryExec={image}").as_str()));
        assert!(launcher.contains(&"X-YaLine-Environment=default"));
    }

    #[test]
    fn put_writes_the_hidden_entries_and_removes_those_no_longer_wanted() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        started_from(&paths, &dir.path().join("ya-line.AppImage"));
        let wanted = wanted(&paths, "default", &profile(), &config_with(&paths, false)).unwrap();
        put(&paths, "default", &wanted).unwrap();
        assert_eq!(differs(&paths, "default", &wanted), None);
        for (file, text) in &wanted.windows {
            assert_eq!(
                &fs::read_to_string(paths.applications.join(file)).unwrap(),
                text
            );
        }
        // One gone, or changed: needed again.
        let viewer = paths
            .applications
            .join("ya-line-default-stand-in-viewer.desktop");
        fs::remove_file(&viewer).unwrap();
        assert_eq!(
            differs(&paths, "default", &wanted).as_deref(),
            Some("an entry that names the application's windows is missing")
        );
        fs::write(&viewer, "[Desktop Entry]\n").unwrap();
        assert_eq!(
            differs(&paths, "default", &wanted).as_deref(),
            Some("an entry that names the application's windows is out of date")
        );
        put(&paths, "default", &wanted).unwrap();
        assert_eq!(differs(&paths, "default", &wanted), None);
        // One of ya-line's for a program the application no longer has goes; another program's file
        // stays.
        let old = paths.applications.join("ya-line-default-gone.desktop");
        fs::write(&old, "[Desktop Entry]\nX-YaLine-Environment=default\n").unwrap();
        let theirs = paths.applications.join("ya-line-theirs.desktop");
        fs::write(&theirs, "[Desktop Entry]\nName=someone else's\n").unwrap();
        assert_eq!(
            differs(&paths, "default", &wanted).as_deref(),
            Some("an entry names windows the application no longer has")
        );
        put(&paths, "default", &wanted).unwrap();
        assert!(!old.exists());
        assert!(theirs.is_file());
        assert_eq!(differs(&paths, "default", &wanted), None);
        // Wipe takes every one of ya-line's, and leaves the other program's.
        wipe(&paths).unwrap();
        let left: Vec<PathBuf> = tree(&paths.applications).into_keys().collect();
        assert_eq!(left, [PathBuf::from("ya-line-theirs.desktop")]);
    }

    #[test]
    fn follow_points_the_hidden_entries_at_the_new_place_with_the_menu_entry() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("home"));
        started_from(&paths, &dir.path().join("old/ya-line.AppImage"));
        let config = config_with(&paths, false);
        put(
            &paths,
            "default",
            &wanted(&paths, "default", &profile(), &config).unwrap(),
        )
        .unwrap();
        let new = dir.path().join("new/ya-line.AppImage");
        started_from(&paths, &new);
        follow(&paths);
        let now = wanted(&paths, "default", &profile(), &config).unwrap();
        assert_eq!(differs(&paths, "default", &now), None);
        let launcher = fs::read_to_string(paths.applications.join(LAUNCHER_FILE)).unwrap();
        assert!(
            launcher.contains(&format!("Exec=\"{}\"\n", new.display())),
            "{launcher}"
        );
    }
}
