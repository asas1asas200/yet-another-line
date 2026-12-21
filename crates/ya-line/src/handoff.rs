//! Host handoff: a link the application opens reaches the user's default browser,
//! started in the clean child environment, unaffected by what ya-line or its AppImage set for
//! themselves. Wine opens a link with its `winebrowser`, which starts the first program of its
//! browser list (`HKCU\Software\Wine\WineBrowser`, `Browsers`, and `Mailers` for mail links) with
//! the link, in the Wine process's environment. Provisioning puts ya-line's handler there,
//! `<data>/bin/ya-line-open-url`, which hands the link to the Supervisor (`ya-line open-url`); the
//! Supervisor opens only `http` and `https` links, with the Host's `xdg-open`, in the environment
//! ya-line was launched with, and logs each one without what it holds.
//!
//! A folder the application opens goes to the Host's file manager in the same
//! environment, or to the user's command, when it is one of the folders shared with the Host: the
//! Supervisor sees Wine's file browser start ([`crate::explorer`]), ends it, and hands its folder
//! on. See `docs/handoff.md`.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::config::Config;
use crate::explorer::{self, Asked};
use crate::folders;
use crate::paths::Paths;

/// The Host's program that opens a link in the user's default browser.
pub const OPENER: &str = "xdg-open";

/// What a link is, by its scheme, as the session log may name it: the schemes ya-line knows, and
/// `other` for any else, so that the log holds nothing a link chose itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
    Mailto,
    File,
    Ftp,
    /// A path rather than a link, as Wine hands on a `file:` link.
    Path,
    Other,
}

impl Scheme {
    /// Its name in the session log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Mailto => "mailto",
            Self::File => "file",
            Self::Ftp => "ftp",
            Self::Path => "path",
            Self::Other => "other",
        }
    }

    /// Whether a link of it is handed to the Host.
    pub fn opened(self) -> bool {
        matches!(self, Self::Http | Self::Https)
    }
}

/// The scheme of `link`: the part before its first `:`, compared without regard to case with the
/// schemes ya-line knows; any other is `other`. A link with whitespace or a control character in it
/// is no link Wine would hand on: `other`.
pub fn scheme_of(link: &str) -> Scheme {
    if link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Scheme::Other;
    }
    if link.starts_with('/') {
        return Scheme::Path;
    }
    let Some((scheme, _)) = link.split_once(':') else {
        return Scheme::Other;
    };
    // A scheme ya-line does not know by name is other, however it is spelt.
    match scheme.to_ascii_lowercase().as_str() {
        "http" => Scheme::Http,
        "https" => Scheme::Https,
        "mailto" => Scheme::Mailto,
        "file" => Scheme::File,
        "ftp" => Scheme::Ftp,
        _ => Scheme::Other,
    }
}

/// ya-line's handler of links, which Wine's browser list names.
pub fn handler(paths: &Paths) -> PathBuf {
    paths.data.join("bin/ya-line-open-url")
}

/// A path quoted for a POSIX shell.
fn shell_quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// The text of ya-line's handler: it runs the Supervisor's copy of ya-line, `ya-line`, with the
/// link, which `--` keeps from being taken for an option.
pub fn handler_text(ya_line: &Path) -> String {
    format!(
        "#!/bin/sh\n\
         # ya-line's handler of the links the application opens (docs/handoff.md): Wine's browser\n\
         # list names it, and it hands each link to ya-line's Supervisor. Provisioning writes it.\n\
         exec {} open-url -- \"$@\"\n",
        shell_quoted(ya_line)
    )
}

/// The longest entry Wine's browser list holds: winebrowser reads the list into a buffer of 256
/// characters, and falls back to its own list, the Host's opener in Wine's environment, when it is
/// longer.
const LIST_LIMIT: usize = 255;

/// The handler as Wine's browser list names it: quoted, as winebrowser reads each entry as a
/// command line, so that a path with spaces stays one; `None` for a path the list cannot hold: one
/// with a comma, which separates the list's entries, a `"`, which no quoting carries, characters
/// that are not text, or one too long for winebrowser's buffer.
pub fn list_entry(handler: &Path) -> Option<String> {
    let path = handler.to_str()?;
    if path.contains(',') || path.contains('"') {
        return None;
    }
    let entry = format!("\"{path}\"");
    (entry.encode_utf16().count() <= LIST_LIMIT).then_some(entry)
}

/// The Host's opener as the launch environment's `PATH` finds it, or the system's own search path
/// without one, as starting it would; `None` when there is none.
pub fn opener(launch: &[(OsString, OsString)]) -> Option<PathBuf> {
    opener_in(launch, SYSTEM_PATH)
}

/// The search path a program is started with when its environment has no `PATH`.
const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// [`opener`], with `system` as the search path when the launch environment has no `PATH`.
fn opener_in(launch: &[(OsString, OsString)], system: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let path = launch
        .iter()
        .find(|(name, _)| name.as_os_str() == "PATH")
        .map_or_else(|| OsString::from(system), |(_, v)| v.clone());
    std::env::split_paths(&path)
        .map(|dir| dir.join(OPENER))
        .find(|candidate| {
            std::fs::metadata(candidate)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Opens `link` with the Host's opener, in the environment ya-line was launched with and nothing
/// else, and does not wait for it: the opener may hand the link to a browser that runs long after.
pub fn open(link: &str) -> Result<(), String> {
    start(OsStr::new(OPENER), &[OsString::from(link)])
}

/// Starts `program` with `args` in the environment ya-line was launched with and nothing else, and
/// does not wait for it.
fn start(program: &OsStr, args: &[OsString]) -> Result<(), String> {
    let name = Path::new(program)
        .file_name()
        .map_or_else(|| program.to_string_lossy(), OsStr::to_string_lossy)
        .into_owned();
    let mut command = crate::childenv::command(program, std::iter::empty::<(&str, &str)>());
    command
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("{name} is not installed")
        } else {
            format!("{name} did not start: {}", e.kind())
        }
    })?;
    // Reaped when it ends, so that it leaves no zombie behind.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// The setting that says how a folder the application opens is shown.
pub const FOLDERS_SETTING: &str = "folders.open_with";
/// The setting that names the command [`FolderMode::Command`] runs.
pub const FOLDERS_COMMAND_SETTING: &str = "folders.open_command";

/// How a folder the application opens is shown (`folders.open_with`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMode {
    /// In the Host's file manager, when it is one of the folders shared with the Host.
    Native,
    /// In Wine's own file browser, as Wine shows it.
    Wine,
    /// By the command `folders.open_command` names, when it is one of the shared folders.
    Command,
}

impl FolderMode {
    /// Every mode's name, as the setting takes it.
    pub const NAMES: &'static [&'static str] = &["native", "wine", "command"];

    /// The mode a setting's value names; the default, native, for anything else.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "wine" => Self::Wine,
            "command" => Self::Command,
            _ => Self::Native,
        }
    }

    /// Its name, as the setting and the session log give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Wine => "wine",
            Self::Command => "command",
        }
    }
}

/// The setting that says whose file dialogs the application shows.
pub const DIALOGS_SETTING: &str = "folders.dialogs";

/// The variable that keeps the application's file dialogs Wine's own on a Runtime whose common
/// dialogs show the desktop's file chooser, at `builtin` (the overlay's eleventh patch).
pub const DIALOGS_VARIABLE: &str = "WINE_FILE_DIALOG";

/// Whose file dialogs the application shows (`folders.dialogs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogMode {
    /// The desktop's own file chooser, through its portal, where the Runtime and the desktop have
    /// it; Wine's own dialog elsewhere.
    Native,
    /// Wine's own dialog.
    Wine,
}

impl DialogMode {
    /// Every mode's name, as the setting takes it.
    pub const NAMES: &'static [&'static str] = &["native", "wine"];

    /// The mode a setting's value names; the default, native, for anything else.
    pub fn from_setting(value: &str) -> Self {
        if value == "wine" {
            Self::Wine
        } else {
            Self::Native
        }
    }

    /// The variables the application's Wine processes get for this mode.
    pub fn wine_variables(self) -> Vec<(&'static str, std::ffi::OsString)> {
        match self {
            Self::Native => Vec::new(),
            Self::Wine => vec![(DIALOGS_VARIABLE, "builtin".into())],
        }
    }
}

/// The setting that says how a file the application opens is opened.
pub const FILES_SETTING: &str = "files.open_with";

/// How a file the application opens is opened (`files.open_with`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMode {
    /// By the Host's default application for its type, through the Host's opener.
    Native,
    /// As Wine opens it: by the Windows program its type is registered for, if any.
    Wine,
}

impl FileMode {
    /// Every mode's name, as the setting takes it.
    pub const NAMES: &'static [&'static str] = &["native", "wine"];

    /// The mode a setting's value names; the default, native, for anything else.
    pub fn from_setting(value: &str) -> Self {
        if value == "wine" {
            Self::Wine
        } else {
            Self::Native
        }
    }

    /// Its name, as the setting and the session log give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Wine => "wine",
        }
    }
}

/// The types of file the Prefix hands to Wine's browser helper while files open natively, which
/// gives ya-line's handler a `file:` link: what people send in a chat. Wine registers a handful
/// itself (PDF and HTML among them, to its browser helper; text to Notepad), and these take their
/// place. A type left out still opens as Wine opens it, or says no program opens it.
pub const FILE_TYPES: &[&str] = &[
    // documents
    "pdf", "txt", "csv", "rtf", "md", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods",
    "odp", "epub", "key", "numbers", "pages", // pictures
    "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "heif", "tif", "tiff", "svg",
    // sound
    "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "wma", // video
    "mp4", "m4v", "mov", "avi", "mkv", "webm", "wmv", "3gp", "mpg", "mpeg", // archives
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz",
];

/// The class the Prefix's associations of [`FILE_TYPES`] name.
pub const FILE_CLASS: &str = "ya-line.HostFile";

/// The command that class opens a file with: Wine's browser helper, which turns the file's path into
/// a `file:` link to the file as the Host has it and hands it to Wine's browser list, ya-line's
/// handler.
pub const FILE_COMMAND: &str = r#""C:\windows\system32\winebrowser.exe" "%1""#;

/// Why a file the application asked to open was not handed to the Host, as the session log names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileRefused {
    /// The link names no file that is there, or something other than a file.
    Missing,
    /// The file is neither in the Prefix nor in a folder shared with the Host.
    Outside,
    /// The file is a program, or a type the Host runs: the Host would run it, outside ya-line.
    Program,
}

impl FileRefused {
    /// Its name in the session log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Outside => "outside",
            Self::Program => "program",
        }
    }
}

/// Types the Host runs rather than shows, which are never handed to its opener.
const PROGRAM_TYPES: &[&str] = &[
    "desktop", "sh", "bash", "zsh", "run", "bin", "appimage", "jar", "py", "pl", "rb", "exe",
    "com", "bat", "cmd", "msi", "lnk", "scr", "ps1", "vbs", "js", "wsf", "reg", "deb", "rpm",
    "flatpak", "snap",
];

/// The path of a `file:` link, its escapes undone; `None` for any other link, or one that names no
/// absolute path.
fn path_of_file_link(link: &str) -> Option<PathBuf> {
    let (scheme, rest) = link.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    // `file:///path`, or `file://localhost/path`.
    let rest = rest.strip_prefix("//")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

/// The file a `file:` link the application opened names, as the Host has it, every link followed,
/// when ya-line may hand it to the Host's opener: a regular file in the Prefix whose directory is
/// `prefix` or in one of the shared folders, and no program. `roots` gives those folders
/// ([`shared_roots`]), and is asked for a file outside the Prefix alone, as they may give no answer.
pub fn file_to_open(
    link: &str,
    prefix: &Path,
    roots: impl FnOnce() -> Vec<PathBuf>,
) -> Result<PathBuf, FileRefused> {
    use std::os::unix::fs::PermissionsExt as _;
    let path = path_of_file_link(link).ok_or(FileRefused::Missing)?;
    let file = std::fs::canonicalize(&path).map_err(|_| FileRefused::Missing)?;
    let meta = std::fs::metadata(&file).map_err(|_| FileRefused::Missing)?;
    if !meta.is_file() {
        return Err(FileRefused::Missing);
    }
    let inside = |root: &Path| std::fs::canonicalize(root).is_ok_and(|root| file.starts_with(root));
    if !inside(prefix) && !roots().iter().any(|root| inside(root)) {
        return Err(FileRefused::Outside);
    }
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let runnable = meta.permissions().mode() & 0o111 != 0;
    if PROGRAM_TYPES.contains(&extension.as_str()) || runs(&file, runnable) {
        return Err(FileRefused::Program);
    }
    Ok(file)
}

/// Whether `file` is a program the Host would run, by its first bytes: a binary, a Windows program
/// or a Java archive, whatever its name and permissions, as some of the Host's openers go by what a
/// file holds; or a script, when it is `runnable`. A document can have an execute permission too, as
/// every file on a Windows partition has, and is not refused for it.
fn runs(file: &Path, runnable: bool) -> bool {
    use std::io::Read as _;
    // As far as the first header of a zip archive can reach, and the two bytes after it.
    let limit = 30 + u64::from(u16::MAX) + 2;
    let mut start = Vec::new();
    let _ = fs::File::open(file).and_then(|f| f.take(limit).read_to_end(&mut start));
    // A text can begin with the two letters of a Windows program, but holds no NUL.
    let windows = start.starts_with(b"MZ") && start.contains(&0);
    let script = runnable && start.starts_with(b"#!");
    start.starts_with(b"\x7fELF") || windows || script || java_archive(&start)
}

/// Whether what begins with `start` is a Java archive, as `file` tells one from any other zip
/// archive: its first entry is the manifest or the manifest's folder, or has Java's mark after its
/// name.
fn java_archive(start: &[u8]) -> bool {
    let Some(header) = start.get(..30).filter(|h| h.starts_with(b"PK\x03\x04")) else {
        return false;
    };
    let name_end = 30 + usize::from(u16::from_le_bytes([header[26], header[27]]));
    let name = start.get(30..name_end);
    matches!(name, Some(b"META-INF/" | b"META-INF/MANIFEST.MF"))
        || start.get(name_end..name_end + 2) == Some(b"\xfe\xca")
}

/// Opens `file` with the Host's opener, in the environment ya-line was launched with and nothing
/// else, and does not wait for it.
pub fn open_file(file: &Path) -> Result<(), String> {
    start(OsStr::new(OPENER), &[file.as_os_str().to_owned()])
}

/// What a folder the application opens comes to on the Host: the folder, and the item in it to
/// select, both as the Host has them, every link followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The folder.
    pub folder: PathBuf,
    /// The item to select in it, when the application named one.
    pub item: Option<PathBuf>,
}

/// Why a folder the application opens stays with Wine's file browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// The command line names no folder.
    NoFolder,
    /// The command line is not text.
    Unreadable,
    /// Neither the item nor the folder is there.
    NotFound,
    /// It names a file to open rather than a folder, which Wine's explorer opens with the file's
    /// program in the Prefix.
    NotAFolder,
    /// It lies outside the folders shared with the Host.
    NotShared,
}

impl Kept {
    /// Its name in the session log.
    pub fn name(self) -> &'static str {
        match self {
            Self::NoFolder => "no-folder",
            Self::Unreadable => "unreadable",
            Self::NotFound => "not-found",
            Self::NotAFolder => "not-a-folder",
            Self::NotShared => "not-shared",
        }
    }
}

/// The folders shared with the application as the Host has them, every link followed: the personal
/// folders the settings share and the Host has, and the folders shared as drives, but for one the
/// Prefix cannot have (the Host's root, or a folder inside the Prefix).
pub fn shared_roots(config: &Config, prefix: &Path) -> Vec<PathBuf> {
    roots_with(config, prefix, &folders::host_dirs())
}

/// [`shared_roots`] with the Host's user directories `host`.
fn roots_with(
    config: &Config,
    prefix: &Path,
    host: &std::collections::BTreeMap<&'static str, Option<PathBuf>>,
) -> Vec<PathBuf> {
    folders::folders(Some(config), host)
        .into_iter()
        .filter(folders::Folder::linked)
        .filter_map(|folder| folder.host)
        .filter(|host| folders::refusal(host, prefix).is_none())
        .filter_map(|host| fs::canonicalize(host).ok())
        .collect()
}

/// What to hand the Host for what Wine's explorer was asked in the Prefix `prefix`, given the
/// shared folders `roots` ([`shared_roots`]), or why Wine's browser keeps it: the item, selected in
/// its folder, when it is there and in a shared folder (a shared folder itself is shown as the
/// folder, so that nothing outside shows); else the folder, when it is there, is a folder and is
/// shared. A path that leads out of the shared folders by a link is outside them.
pub fn shown(prefix: &Path, asked: &Asked, roots: &[PathBuf]) -> Result<Shown, Kept> {
    let (root, selection) = match asked {
        Asked::Browse { root, selection } => (root, selection.as_deref()),
        Asked::Desktop | Asked::Nothing => return Err(Kept::NoFolder),
        Asked::Unreadable => return Err(Kept::Unreadable),
    };
    let within = |path: &Path| roots.iter().any(|root| path.starts_with(root));
    let real = |windows: &str| {
        explorer::host_path(prefix, windows).and_then(|path| fs::canonicalize(path).ok())
    };
    if let Some(item) = selection.and_then(real) {
        if !within(&item) {
            return Err(Kept::NotShared);
        }
        return Ok(match item.parent().filter(|folder| within(folder)) {
            Some(folder) => Shown {
                folder: folder.to_owned(),
                item: Some(item),
            },
            None => Shown {
                folder: item,
                item: None,
            },
        });
    }
    let folder = real(root).ok_or(Kept::NotFound)?;
    if !folder.is_dir() {
        return Err(Kept::NotAFolder);
    }
    if !within(&folder) {
        return Err(Kept::NotShared);
    }
    Ok(Shown { folder, item: None })
}

/// A Host path as a `file:` URI, each byte other than a letter, a digit, `-`, `.`, `_`, `~` and
/// `/` percent-encoded (RFC 3986), as a file manager reads it back byte for byte.
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(char::from(*byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// The Host's file manager on the session bus, which shows a folder or selects an item in it.
pub const FILE_MANAGER: &str = "org.freedesktop.FileManager1";
/// The object it serves.
const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
/// How long a question to the bus about the file manager may take.
const BUS_TIMEOUT: Duration = Duration::from_secs(2);
/// How long the file manager may take to show a folder: the bus may start it first, and gives up
/// on that itself after 25 seconds.
const SHOW_TIMEOUT: Duration = Duration::from_secs(30);

/// A connection to the session bus at `bus`, the one the environment names for `None`.
fn session_bus(bus: Option<&str>, timeout: Duration) -> Result<zbus::blocking::Connection, String> {
    let failed = |e: zbus::Error| format!("the session bus: {e}");
    match bus {
        Some(address) => zbus::blocking::connection::Builder::address(address),
        None => zbus::blocking::connection::Builder::session(),
    }
    .and_then(|builder| builder.method_timeout(timeout).build())
    .map_err(failed)
}

/// Whether the session bus at `bus` has the Host's file manager: running, or one it starts when
/// asked.
pub fn file_manager_present(bus: Option<&str>) -> bool {
    let Ok(connection) = session_bus(bus, BUS_TIMEOUT) else {
        return false;
    };
    let Ok(proxy) = zbus::blocking::fdo::DBusProxy::new(&connection) else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(FILE_MANAGER) else {
        return false;
    };
    proxy.name_has_owner(name).unwrap_or(false)
        || proxy
            .list_activatable_names()
            .is_ok_and(|names| names.iter().any(|n| n.as_str() == FILE_MANAGER))
}

/// Asks the Host's file manager on the session bus at `bus` to show `shown`: its item selected in
/// its folder (`ShowItems`), or the folder (`ShowFolders`).
pub fn show_in_file_manager(bus: Option<&str>, shown: &Shown) -> Result<(), String> {
    let connection = session_bus(bus, SHOW_TIMEOUT)?;
    let failed = |e: zbus::Error| format!("the file manager: {e}");
    let proxy =
        zbus::blocking::Proxy::new(&connection, FILE_MANAGER, FILE_MANAGER_PATH, FILE_MANAGER)
            .map_err(failed)?;
    let (method, path) = match &shown.item {
        Some(item) => ("ShowItems", item),
        None => ("ShowFolders", &shown.folder),
    };
    let uris = vec![file_uri(path)];
    proxy
        .call_method(method, &(uris, ""))
        .map(|_| ())
        .map_err(failed)
}

/// Opens the folder `folder` with the Host's opener, never a file, in the environment ya-line was
/// launched with.
pub fn open_folder(folder: &Path) -> Result<(), String> {
    start(OsStr::new(OPENER), &[folder.as_os_str().to_owned()])
}

/// How a folder was handed to the Host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// The file manager on the session bus.
    FileManager,
    /// The Host's opener.
    Opener,
    /// The user's command.
    Command,
}

impl Via {
    /// Its name in the session log.
    pub fn name(self) -> &'static str {
        match self {
            Self::FileManager => "file-manager",
            Self::Opener => "opener",
            Self::Command => "command",
        }
    }
}

/// Shows `shown` natively: by the file manager on the session bus at `bus` when it has one, else,
/// or when it fails, by opening the folder with the Host's opener.
pub fn show_natively(bus: Option<&str>, shown: &Shown) -> Result<Via, String> {
    let asked = if file_manager_present(bus) {
        match show_in_file_manager(bus, shown) {
            Ok(()) => return Ok(Via::FileManager),
            Err(reason) => Some(reason),
        }
    } else {
        None
    };
    open_folder(&shown.folder)
        .map(|()| Via::Opener)
        .map_err(|reason| match asked {
            Some(asked) => format!("{asked}; {reason}"),
            None => reason,
        })
}

/// The words of a command line, as a shell splits a simple command and nothing more: unquoted
/// spaces and tabs separate words; single quotes keep everything up to the next one; double quotes
/// keep everything up to the next one but `\"`, `\\`, `\$` and `` \` ``, which keep the character
/// after the backslash; a backslash outside quotes keeps the next character. No variable, glob or
/// other expansion happens.
pub fn command_words(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => word.push(c),
                        None => return Err("a single quote is not closed".into()),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => word.push(c),
                            Some(c) => {
                                word.push('\\');
                                word.push(c);
                            }
                            None => return Err("a double quote is not closed".into()),
                        },
                        Some(c) => word.push(c),
                        None => return Err("a double quote is not closed".into()),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some(c) => word.push(c),
                    None => return Err("a backslash ends the line".into()),
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// Checks the command of `folders.open_command`: words a shell would split it into ([`command_words`]),
/// with `d`, `f` or `%` alone after a `%`, wherever it stands, quoted or not, and a program first
/// that is not the folder or the item. An empty one is none.
pub fn check_command(line: &str) -> Result<(), String> {
    let words = command_words(line)?;
    for word in &words {
        let mut chars = word.chars();
        while let Some(c) = chars.next() {
            if c == '%' && !matches!(chars.next(), Some('d' | 'f' | '%')) {
                return Err(
                    "% is followed by d (the folder), f (the item) or % (a percent sign)".into(),
                );
            }
        }
    }
    if words
        .first()
        .is_some_and(|program| program.replace("%%", "").contains('%'))
    {
        return Err("the program comes first, before %d or %f".into());
    }
    Ok(())
}

/// The program and arguments `folders.open_command` runs for `shown`: in each word `%d` becomes the
/// folder, `%f` the item (the folder when there is none) and `%%` a percent sign; with neither
/// `%d` nor `%f`, the folder comes last. `None` for no command.
pub fn command_for(line: &str, shown: &Shown) -> Result<Option<Vec<OsString>>, String> {
    check_command(line)?;
    let words = command_words(line)?;
    if words.is_empty() {
        return Ok(None);
    }
    let folder = shown.folder.as_os_str().as_bytes();
    let item = shown
        .item
        .as_ref()
        .unwrap_or(&shown.folder)
        .as_os_str()
        .as_bytes();
    let mut named = false;
    let mut out: Vec<OsString> = words
        .iter()
        .map(|word| {
            let mut bytes = Vec::new();
            let mut chars = word.chars();
            while let Some(c) = chars.next() {
                match (c, (c == '%').then(|| chars.next()).flatten()) {
                    ('%', Some('d')) => {
                        named = true;
                        bytes.extend_from_slice(folder);
                    }
                    ('%', Some('f')) => {
                        named = true;
                        bytes.extend_from_slice(item);
                    }
                    ('%', _) => bytes.push(b'%'),
                    (c, _) => {
                        let mut buffer = [0; 4];
                        bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                    }
                }
            }
            OsString::from_vec(bytes)
        })
        .collect();
    if !named {
        out.push(shown.folder.as_os_str().to_owned());
    }
    Ok(Some(out))
}

/// The program a command names, as starting it would find it: a path when it has a slash, else the
/// first executable file of that name on the launch environment's `PATH` (the system's search path
/// without one); `None` when there is none.
pub fn program_of(program: &OsStr, launch: &[(OsString, OsString)]) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let executable = |candidate: &Path| {
        fs::metadata(candidate).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if program.as_bytes().contains(&b'/') {
        let path = PathBuf::from(program);
        return executable(&path).then_some(path);
    }
    let path = launch
        .iter()
        .find(|(name, _)| name.as_os_str() == "PATH")
        .map_or_else(|| OsString::from(SYSTEM_PATH), |(_, v)| v.clone());
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| executable(candidate))
}

/// Starts the user's command, `words` from [`command_for`], with its program as `program_of` found
/// it, in the environment ya-line was launched with, and does not wait for it.
pub fn run_command(program: &Path, words: &[OsString]) -> Result<(), String> {
    start(program.as_os_str(), words.get(1..).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_link_is_opened_only_for_a_file_in_the_prefix_or_a_shared_folder_and_no_program() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("a directory");
        let prefix = dir.path().join("prefix");
        let shared = dir.path().join("home/Downloads");
        let elsewhere = dir.path().join("elsewhere");
        for folder in [&prefix.join("drive_c/users/user"), &shared, &elsewhere] {
            fs::create_dir_all(folder).expect("a folder");
        }
        // The Prefix's Downloads is a link to the shared folder, as Wine names the file through it.
        std::os::unix::fs::symlink(&shared, prefix.join("drive_c/users/user/Downloads"))
            .expect("a link");
        let write = |path: &Path| fs::write(path, b"x").expect("a file");
        let cached = prefix.join("drive_c/users/user/clip 1.mp4");
        write(&cached);
        write(&shared.join("報告 2.pdf"));
        write(&elsewhere.join("other.pdf"));
        write(&shared.join("start.desktop"));
        fs::write(shared.join("tool"), b"#!/bin/sh\n").expect("a script");
        fs::set_permissions(shared.join("tool"), fs::Permissions::from_mode(0o755))
            .expect("runnable");
        // A document with an execute permission, as on a Windows partition, is no program.
        write(&shared.join("notes.txt"));
        fs::set_permissions(shared.join("notes.txt"), fs::Permissions::from_mode(0o777))
            .expect("runnable");
        let roots = || vec![shared.clone()];
        let link = |path: &Path| {
            let mut uri = String::from("file://");
            for byte in path.as_os_str().as_bytes() {
                if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
                    uri.push(char::from(*byte));
                } else {
                    uri.push_str(&format!("%{byte:02X}"));
                }
            }
            uri
        };
        // In the Prefix, its escapes undone, and without a look at the shared folders.
        assert_eq!(
            file_to_open(&link(&cached), &prefix, || panic!(
                "the folders are asked for"
            )),
            Ok(fs::canonicalize(&cached).expect("the file"))
        );
        // Through the Prefix's link into the shared folder: the file as the Host has it.
        let through = prefix.join("drive_c/users/user/Downloads/報告 2.pdf");
        assert_eq!(
            file_to_open(&link(&through), &prefix, roots),
            Ok(fs::canonicalize(shared.join("報告 2.pdf")).expect("the file"))
        );
        assert_eq!(
            file_to_open(&link(&elsewhere.join("other.pdf")), &prefix, roots),
            Err(FileRefused::Outside)
        );
        assert!(file_to_open(&link(&shared.join("notes.txt")), &prefix, roots).is_ok());
        for program in ["start.desktop", "tool"] {
            assert_eq!(
                file_to_open(&link(&shared.join(program)), &prefix, roots),
                Err(FileRefused::Program),
                "{program}"
            );
        }
        for missing in [
            link(&shared.join("gone.pdf")),
            link(&shared),
            "https://example.com/a.pdf".into(),
            "file:relative.pdf".into(),
            "file:///bad%zz".into(),
        ] {
            assert_eq!(
                file_to_open(&missing, &prefix, roots),
                Err(FileRefused::Missing),
                "{missing}"
            );
        }
        // `file://localhost/` names the same file.
        let local = link(&cached).replacen("file://", "file://localhost", 1);
        assert!(file_to_open(&local, &prefix, roots).is_ok());
    }

    #[test]
    fn files_open_natively_unless_the_setting_says_wine() {
        assert_eq!(FileMode::from_setting("wine"), FileMode::Wine);
        for value in ["native", "", "command", "anything"] {
            assert_eq!(FileMode::from_setting(value), FileMode::Native, "{value}");
        }
        for mode in [FileMode::Native, FileMode::Wine] {
            assert_eq!(FileMode::from_setting(mode.name()), mode);
            assert!(FileMode::NAMES.contains(&mode.name()));
        }
        // No type ya-line hands to the Host is one it refuses as a program.
        for extension in FILE_TYPES {
            assert!(!PROGRAM_TYPES.contains(extension), "{extension}");
        }
    }

    /// A Prefix whose drive C: is its own and whose Downloads leads to a Host folder, as a shared
    /// one does, beside a Host folder that is not shared; and the shared folders as
    /// [`shared_roots`] gives them.
    struct Layout {
        _dir: tempfile::TempDir,
        prefix: PathBuf,
        downloads: PathBuf,
        elsewhere: PathBuf,
        roots: Vec<PathBuf>,
    }

    fn layout() -> Layout {
        let dir = tempfile::tempdir().expect("a directory");
        let base = fs::canonicalize(dir.path()).expect("its real path");
        let prefix = base.join("prefix");
        let profile = prefix.join("drive_c/users/user");
        fs::create_dir_all(prefix.join("dosdevices")).expect("dosdevices");
        fs::create_dir_all(profile.join("Documents")).expect("a folder of the Prefix's own");
        fs::write(profile.join("Documents/own.txt"), b"x").expect("a file");
        std::os::unix::fs::symlink("../drive_c", prefix.join("dosdevices/c:")).expect("C:");
        let downloads = base.join("home/Téléchargements");
        fs::create_dir_all(downloads.join("Album")).expect("the Host's Downloads");
        fs::write(downloads.join("photo 1.jpg"), b"x").expect("a saved file");
        std::os::unix::fs::symlink(&downloads, profile.join("Downloads")).expect("shared");
        let elsewhere = base.join("home/private");
        fs::create_dir_all(&elsewhere).expect("a folder that is not shared");
        fs::write(elsewhere.join("secret.txt"), b"x").expect("a file");
        // A link inside the shared folder that leads out of it.
        std::os::unix::fs::symlink(&elsewhere, downloads.join("way-out")).expect("a link");
        let roots = vec![downloads.clone()];
        Layout {
            _dir: dir,
            prefix,
            downloads,
            elsewhere,
            roots,
        }
    }

    fn asked(root: &str, selection: Option<&str>) -> Asked {
        Asked::Browse {
            root: root.to_owned(),
            selection: selection.map(str::to_owned),
        }
    }

    #[test]
    fn a_program_is_told_by_its_first_bytes_whatever_its_name_and_mode() {
        let l = layout();
        // A zip archive's first header, which tells a Java archive from any other.
        let zip = |name: &str, extra: &[u8]| {
            let mut bytes = b"PK\x03\x04".to_vec();
            bytes.extend([0; 22]);
            for length in [name.len(), extra.len()] {
                bytes.extend(u16::try_from(length).expect("a short one").to_le_bytes());
            }
            [&bytes, name.as_bytes(), extra].concat()
        };
        for (name, holds, opens) in [
            ("album.zip", zip("photo 1.jpg", b""), true),
            ("book.epub", zip("META-INF/container.xml", b""), true),
            ("photos.zip", zip("META-INF/", b""), false),
            ("scans.zip", zip("META-INF/MANIFEST.MF", b""), false),
            ("report.docx", zip("a.class", b"\xfe\xca\0\0"), false),
            ("cut.zip", b"PK\x03\x04".to_vec(), true),
            ("list.txt", b"MZ 1, MZ 2\n".to_vec(), true),
            ("photo.jpg", b"MZ\x90\0\x03\0".to_vec(), false),
            ("clip.mp4", b"\x7fELF".to_vec(), false),
            ("script.txt", b"#!/bin/sh\n".to_vec(), true),
        ] {
            let file = l.downloads.join(name);
            fs::write(&file, holds).expect("a file");
            let judged = file_to_open(&file_uri(&file), &l.prefix, || l.roots.clone());
            let expected = if opens {
                Ok(file)
            } else {
                Err(FileRefused::Program)
            };
            assert_eq!(judged, expected, "{name}");
        }
    }

    #[test]
    fn an_item_in_a_shared_folder_is_shown_selected_in_its_folder() {
        let l = layout();
        let shown = shown(
            &l.prefix,
            &asked(
                r"C:\users\user\Downloads",
                Some(r"C:\users\user\Downloads\photo 1.jpg"),
            ),
            &l.roots,
        );
        assert_eq!(
            shown,
            Ok(Shown {
                folder: l.downloads.clone(),
                item: Some(l.downloads.join("photo 1.jpg")),
            })
        );
        // A folder in it, selected in turn; the shared folder itself, shown as the folder, so
        // that its own folder, outside the shared ones, does not show.
        assert_eq!(
            shown_of(&l, Some(r"C:\users\user\downloads\ALBUM")),
            Ok(Shown {
                folder: l.downloads.clone(),
                item: Some(l.downloads.join("Album")),
            })
        );
        assert_eq!(
            shown_of(&l, Some(r"C:\users\user\Downloads")),
            Ok(Shown {
                folder: l.downloads.clone(),
                item: None,
            })
        );
    }

    fn shown_of(l: &Layout, selection: Option<&str>) -> Result<Shown, Kept> {
        let root = selection.map_or("", |s| s.rsplit_once('\\').map_or("", |(r, _)| r));
        shown(&l.prefix, &asked(root, selection), &l.roots)
    }

    #[test]
    fn an_item_that_is_gone_leaves_its_folder_and_what_is_not_shared_stays_with_wine() {
        let l = layout();
        assert_eq!(
            shown_of(&l, Some(r"C:\users\user\Downloads\gone.txt")),
            Ok(Shown {
                folder: l.downloads.clone(),
                item: None,
            })
        );
        assert_eq!(
            shown(
                &l.prefix,
                &asked(r"C:\users\user\Downloads\", None),
                &l.roots
            ),
            Ok(Shown {
                folder: l.downloads.clone(),
                item: None,
            }),
            "a folder alone"
        );
        // A folder of the Prefix's own, the Prefix's drive, a link out of the shared folder, and
        // the item behind it: none is the Host's to show.
        for selection in [
            r"C:\users\user\Documents\own.txt",
            r"C:\users\user\Downloads\way-out\secret.txt",
            r"C:\users\user\Downloads\way-out",
        ] {
            assert_eq!(
                shown_of(&l, Some(selection)),
                Err(Kept::NotShared),
                "{selection}"
            );
        }
        for root in [
            r"C:\users\user\Documents",
            r"C:\",
            r"C:\users\user\Downloads\way-out",
        ] {
            assert_eq!(
                shown(&l.prefix, &asked(root, None), &l.roots),
                Err(Kept::NotShared),
                "{root}"
            );
        }
        assert!(!l.elsewhere.starts_with(&l.downloads));
        // A file to open rather than a folder, which Wine's explorer opens in the Prefix.
        assert_eq!(
            shown(
                &l.prefix,
                &asked(r"C:\users\user\Downloads\photo 1.jpg", None),
                &l.roots
            ),
            Err(Kept::NotAFolder)
        );
        // Nothing there, nothing named, a line that is not text, Wine's desktop.
        assert_eq!(
            shown_of(&l, Some(r"C:\users\user\Gone\x.txt")),
            Err(Kept::NotFound)
        );
        assert_eq!(shown_of(&l, Some("x.txt")), Err(Kept::NotFound));
        assert_eq!(
            shown(&l.prefix, &Asked::Nothing, &l.roots),
            Err(Kept::NoFolder)
        );
        assert_eq!(
            shown(&l.prefix, &Asked::Desktop, &l.roots),
            Err(Kept::NoFolder)
        );
        assert_eq!(
            shown(&l.prefix, &Asked::Unreadable, &l.roots),
            Err(Kept::Unreadable)
        );
        // With no shared folder at all, nothing is the Host's.
        assert_eq!(
            shown(
                &l.prefix,
                &asked(
                    r"C:\users\user\Downloads",
                    Some(r"C:\users\user\Downloads\photo 1.jpg")
                ),
                &[]
            ),
            Err(Kept::NotShared)
        );
    }

    #[test]
    fn a_shared_folder_is_one_the_settings_share_and_the_host_has() {
        let dir = tempfile::tempdir().expect("a directory");
        let base = fs::canonicalize(dir.path()).expect("its real path");
        let home = base.join("home");
        let projects = base.join("projects");
        for folder in ["Downloads", "Documents", "Pictures"] {
            fs::create_dir_all(home.join(folder)).expect("a user directory");
        }
        fs::create_dir_all(&projects).expect("a folder shared as a drive");
        let config_dir = home.join(".config");
        fs::create_dir_all(&config_dir).expect("the configuration folder");
        fs::write(
            config_dir.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_DOCUMENTS_DIR=\"$HOME/Documents\"\nXDG_PICTURES_DIR=\"$HOME/Pictures\"\n",
        )
        .expect("user-dirs.dirs");
        let paths = Paths::under(&base.join("ya-line"));
        let mut config = Config::load(&paths).expect("a configuration");
        config.set("folders.pictures", "false").expect("set");
        config
            .set("folders.drive.d", &projects.to_string_lossy())
            .expect("set");
        config
            .set("folders.drive.e", &base.join("gone").to_string_lossy())
            .expect("set");
        let host = folders::host_dirs_with(|name| match name {
            "HOME" => Some(home.clone().into_os_string()),
            _ => None,
        });
        let roots = roots_with(&config, &base.join("prefix"), &host);
        assert_eq!(
            roots,
            vec![home.join("Documents"), home.join("Downloads"), projects],
            "Pictures is not shared, the Desktop and the drive e are not there"
        );
    }

    #[test]
    fn a_path_becomes_a_file_uri_byte_for_byte() {
        assert_eq!(
            file_uri(Path::new("/home/someone/Téléchargements/photo 1 #2%.jpg")),
            "file:///home/someone/T%C3%A9l%C3%A9chargements/photo%201%20%232%25.jpg"
        );
        assert_eq!(file_uri(Path::new("/a-b_c.d~e/")), "file:///a-b_c.d~e/");
        assert_eq!(
            file_uri(Path::new(std::ffi::OsStr::from_bytes(b"/x\xff?&'\""))),
            "file:///x%FF%3F%26%27%22"
        );
    }

    #[test]
    fn a_command_is_split_as_a_shell_splits_it_and_expands_nothing_else() {
        let words = |line: &str| command_words(line).expect(line);
        assert_eq!(words("  fm   --a  "), ["fm", "--a"]);
        assert_eq!(
            words("fm\t--a\t\tb"),
            ["fm", "--a", "b"],
            "tabs separate as spaces do"
        );
        assert_eq!(
            words("'/opt/My Files/fm' \"a b\" c\\ d"),
            ["/opt/My Files/fm", "a b", "c d"]
        );
        assert_eq!(
            words(r#"fm "\"q\" \\ \$HOME \x" '$HOME' $HOME"#),
            ["fm", r#""q" \ $HOME \x"#, "$HOME", "$HOME"]
        );
        assert_eq!(words("fm '' \"\""), ["fm", "", ""]);
        assert_eq!(words("fm a'b'\"c\"d"), ["fm", "abcd"]);
        assert!(words("").is_empty());
        assert!(command_words("fm 'x").is_err());
        assert!(command_words("fm \"x").is_err());
        assert!(command_words("fm x\\").is_err());
    }

    #[test]
    fn a_command_gets_the_folder_and_the_item_where_it_names_them() {
        let selected = Shown {
            folder: PathBuf::from("/home/someone/Downloads"),
            item: Some(PathBuf::from("/home/someone/Downloads/photo 1.jpg")),
        };
        let folder = Shown {
            folder: PathBuf::from("/home/someone/Downloads"),
            item: None,
        };
        let run = |line: &str, shown: &Shown| -> Vec<String> {
            command_for(line, shown)
                .expect(line)
                .expect("a command")
                .iter()
                .map(|w| w.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            run("dolphin --select %f", &selected),
            ["dolphin", "--select", "/home/someone/Downloads/photo 1.jpg"]
        );
        assert_eq!(
            run("dolphin --select %f", &folder),
            ["dolphin", "--select", "/home/someone/Downloads"],
            "the folder when nothing is selected"
        );
        assert_eq!(
            run("fm --in=%d 100%% '%f'", &selected),
            [
                "fm",
                "--in=/home/someone/Downloads",
                "100%",
                "/home/someone/Downloads/photo 1.jpg"
            ]
        );
        assert_eq!(
            run("thunar", &selected),
            ["thunar", "/home/someone/Downloads"],
            "the folder comes last when the command names neither"
        );
        assert_eq!(command_for("", &selected), Ok(None));
        assert!(command_for("fm %x", &selected).is_err());
        // A path that is not text passes through as its bytes.
        let odd = Shown {
            folder: PathBuf::from(std::ffi::OsStr::from_bytes(b"/home/\xff")),
            item: None,
        };
        assert_eq!(
            command_for("fm %d", &odd).unwrap().unwrap()[1].as_bytes(),
            b"/home/\xff"
        );
    }

    #[test]
    fn a_commands_program_is_found_as_starting_it_would() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("a directory");
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).expect("bin");
        let program = bin.join("fm");
        fs::write(&program, "#!/bin/sh\n").expect("written");
        let launch = vec![(OsString::from("PATH"), bin.clone().into_os_string())];
        assert_eq!(
            program_of(OsStr::new("fm"), &launch),
            None,
            "not executable"
        );
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(program_of(OsStr::new("fm"), &launch), Some(program.clone()));
        assert_eq!(
            program_of(program.as_os_str(), &[]),
            Some(program.clone()),
            "a path is itself"
        );
        assert_eq!(program_of(OsStr::new("./fm"), &launch), None);
        assert_eq!(program_of(OsStr::new("other"), &launch), None);
        assert_eq!(program_of(bin.as_os_str(), &launch), None, "a folder");
    }

    #[test]
    fn folder_modes_are_read_from_the_setting() {
        assert_eq!(FolderMode::from_setting("native"), FolderMode::Native);
        assert_eq!(FolderMode::from_setting("wine"), FolderMode::Wine);
        assert_eq!(FolderMode::from_setting("command"), FolderMode::Command);
        assert_eq!(FolderMode::from_setting(""), FolderMode::Native);
        for name in FolderMode::NAMES {
            assert_eq!(FolderMode::from_setting(name).name(), *name);
        }
    }

    #[test]
    fn a_scheme_is_told_without_regard_to_case_and_unknown_ones_are_other() {
        assert_eq!(scheme_of("https://example.org/a%20b"), Scheme::Https);
        assert_eq!(scheme_of("HTTP://example.org"), Scheme::Http);
        assert_eq!(scheme_of("mailto:someone@example.org"), Scheme::Mailto);
        assert_eq!(scheme_of("file:///etc/hostname"), Scheme::File);
        assert_eq!(scheme_of("javascript:alert(1)"), Scheme::Other);
        assert_eq!(scheme_of("line://msg/text"), Scheme::Other);
        assert_eq!(scheme_of("/tmp/a.html"), Scheme::Path);
        assert_eq!(scheme_of("no scheme here"), Scheme::Other);
        assert_eq!(
            scheme_of("9p://x"),
            Scheme::Other,
            "a scheme starts with a letter"
        );
        assert_eq!(scheme_of("ht tp://x"), Scheme::Other);
        assert!(Scheme::Http.opened() && Scheme::Https.opened());
        assert!(!Scheme::Mailto.opened() && !Scheme::File.opened() && !Scheme::Other.opened());
    }

    #[test]
    fn the_handler_runs_the_supervisors_ya_line_with_the_link() {
        let text = handler_text(Path::new("/data/ya-line/bin/ya-line"));
        assert!(text.starts_with("#!/bin/sh\n"));
        assert!(
            text.ends_with("exec '/data/ya-line/bin/ya-line' open-url -- \"$@\"\n"),
            "{text}"
        );
        let odd = handler_text(Path::new("/da'ta/bin/ya-line"));
        assert!(
            odd.contains(r"exec '/da'\''ta/bin/ya-line' open-url --"),
            "{odd}"
        );
        assert_eq!(
            handler(&Paths::under(Path::new("/r"))),
            Path::new("/r/data/bin/ya-line-open-url")
        );
    }

    #[test]
    fn wines_browser_list_names_the_handler_quoted_unless_it_cannot() {
        assert_eq!(
            list_entry(Path::new(
                "/home/Jane Doe/.local/share/ya-line/bin/ya-line-open-url"
            ))
            .as_deref(),
            Some("\"/home/Jane Doe/.local/share/ya-line/bin/ya-line-open-url\"")
        );
        assert_eq!(
            list_entry(Path::new("/data/a,b/ya-line-open-url")),
            None,
            "a comma"
        );
        assert_eq!(
            list_entry(Path::new("/data/a\"b/ya-line-open-url")),
            None,
            "a quote"
        );
        let long = format!("/{}/ya-line-open-url", "d".repeat(250));
        assert_eq!(
            list_entry(Path::new(&long)),
            None,
            "too long for winebrowser"
        );
    }

    #[test]
    fn a_link_with_whitespace_or_control_characters_is_no_link() {
        assert_eq!(scheme_of("https://example.org/a b"), Scheme::Other);
        assert_eq!(scheme_of("https://example.org/\nmore"), Scheme::Other);
        // A control character that is no whitespace: a bell, an escape.
        assert_eq!(scheme_of("https://example.org/\u{7}"), Scheme::Other);
        assert_eq!(scheme_of("https://example.org/\u{1b}[31m"), Scheme::Other);
        assert_eq!(scheme_of("https://example.org/%20"), Scheme::Https);
    }

    #[test]
    fn the_opener_is_found_on_the_launch_environments_path() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("a directory");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).expect("bin");
        let launch = |path: &Path| vec![(OsString::from("PATH"), path.as_os_str().to_owned())];
        assert_eq!(opener(&launch(&bin)), None);
        let program = bin.join(OPENER);
        std::fs::write(&program, "#!/bin/sh\n").expect("written");
        assert_eq!(opener(&launch(&bin)), None, "not executable");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(opener(&launch(&bin)), Some(program.clone()));
        // Without PATH, the system's own search path, as starting it would use.
        let system = dir.path().join("system");
        std::fs::create_dir_all(&system).expect("a system folder");
        let at_system = system.join(OPENER);
        std::fs::copy(&program, &at_system).expect("copied");
        std::fs::set_permissions(&at_system, std::fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(
            opener_in(&[], &system.to_string_lossy()),
            Some(at_system.clone())
        );
        // With PATH, PATH alone.
        assert_eq!(
            opener_in(&launch(&bin), &system.to_string_lossy()),
            Some(program)
        );
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).expect("a folder");
        assert_eq!(
            opener_in(&launch(&elsewhere), &system.to_string_lossy()),
            None
        );
    }
}
