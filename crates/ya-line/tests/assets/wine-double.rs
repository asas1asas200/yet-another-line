//! ya-line's double of Wine (piece 3): a program named `wine` that does, at once and
//! without running any Windows code, what ya-line asks of Wine while it provisions an Environment
//! of the Stand-in, so that tests of what ya-line does around Wine take a second, not a minute.
//! Tests build it with `rustc` (`tests/common/wine_double.rs`) and choose it as a user chooses a
//! Runtime, `ya-line runtime use PATH`: ya-line has no test mode. `tests/wine_double.rs` holds it to
//! the pinned Runtime on real Wine, and a test on it proves nothing about ya-line on Wine without
//! that test.
//!
//! It is named `wine` because ya-line counts a process as one of a Prefix's only when its
//! executable's name starts with `wine` (`procs::of_prefix`): a process of the double's is busy in
//! the Prefix and waited for as Wine's are. A Windows program it runs, the Stand-in's installer or
//! Notepad, it runs as a process of its own started with the program's Windows path first in its
//! command line, as Wine's processes have it, so that ya-line tells its image as it tells Wine's
//! (`procs::image`).
//!
//! - `--version` answers as Wine does.
//! - `wineboot --init` makes a bare 64-bit Prefix as the pinned Runtime makes one, in what ya-line
//!   reads of it: `system.reg`, holding the two keys through which Wine's shell lists the Host's
//!   root among its places, the classes of video messages the Runtime serves, and the classes Wine
//!   names for PDF and RTF files; `user.reg` and `userdef.reg`; drive C: with the folders of the
//!   user `USER` names and of the public profile; and `dosdevices/c:` and `z:`, the Host's root.
//!   Before all that it notes the time of the Runtime's `wine.inf` in `.update-timestamp`, as Wine
//!   does, and in a Prefix that holds this time already it makes nothing; `--update` makes what is
//!   missing in either. `wineboot --end-session` does nothing.
//! - `reg add` (`REG_SZ`, `REG_DWORD`), `reg query` and `reg import` (UTF-16 with its byte order
//!   mark or UTF-8; string and DWORD values, `"name"=-`, `[-KEY]`; a section makes its key, as
//!   Wine's import does) change and read the registry's files in the wine server's format, which
//!   ya-line reads (`src/registry.rs`), and at once: there is no wine server, and so nothing to wait
//!   for to write them out.
//! - The Stand-in's installer, told by its bytes and not by its name, does what `standin/setup`
//!   does: its exit statuses, `YA_LINE_STANDIN_SETUP_HOLD`, the four programs, the Uninstall key's
//!   values with `PendingVersion` removed, and two shortcuts. The programs' bytes are its own: it
//!   carries no Windows program. Any other Windows program it cannot run, and it ends with 1.
//! - `notepad` waits until it is stopped.
//!
//! Each value it sets or removes, and each key it removes, it writes a line to the file
//! `YA_LINE_WINE_DOUBLE_LOG` names, for the test that holds it to real Wine: `set`, `removed` or
//! `removed-key`, the root (`HKCU`, `HKLM`), the key and the value's name, by tabs.
//!
//! The standard library only, so that a test builds it with nothing but `rustc`.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::ops::Bound;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What it answers to `--version`: a Wine version, as Wine's first line holds it.
const VERSION: &str = "wine-11.21 (ya-line's double of Wine)";

/// The version the Stand-in's installer installs, `standin/Cargo.toml`'s, given as it is built.
const STANDIN_VERSION: &str = env!("YA_LINE_DOUBLE_STANDIN_VERSION");

/// The file each value set or removed is written to.
const LOG_VAR: &str = "YA_LINE_WINE_DOUBLE_LOG";

/// The Stand-in installer's wait before it writes anything (`docs/stand-in.md`), and its longest.
const HOLD_VAR: &str = "YA_LINE_STANDIN_SETUP_HOLD";
const MAX_HOLD: u64 = 60;

/// Where the Stand-in's installer records it, under `HKEY_CURRENT_USER`.
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\YaLineStandIn";

/// The keys through which Wine's shell lists the Host's root among its places, as Wine registers
/// them in a new Prefix.
const UNIX_ROOT_KEYS: [&str; 2] = [
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\Namespace\{9D20AAE8-0625-44B0-9CA7-71889C2254D9}",
    r"Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Explorer\Desktop\Namespace\{9D20AAE8-0625-44B0-9CA7-71889C2254D9}",
];

/// The Windows Runtime classes the pinned Runtime serves for video messages, which its `wineboot`
/// registers in a new Prefix for 64-bit programs and for 32-bit ones, served by this library.
const VIDEO_CLASSES: [&str; 10] = [
    "Windows.Storage.StorageFile",
    "Windows.Media.Editing.MediaClip",
    "Windows.Media.Editing.MediaComposition",
    "Windows.Graphics.Imaging.BitmapDecoder",
    "Windows.Graphics.Imaging.BitmapTransform",
    "Windows.Graphics.Imaging.SoftwareBitmap",
    "Windows.Storage.StorageFolder",
    "Windows.Graphics.Imaging.BitmapEncoder",
    "Windows.Graphics.Imaging.BitmapPropertySet",
    "Windows.Graphics.Imaging.BitmapTypedValue",
];
const CLASS_VIEWS: [&str; 2] = [
    r"Software\Microsoft\WindowsRuntime\ActivatableClassId",
    r"Software\Wow6432Node\Microsoft\WindowsRuntime\ActivatableClassId",
];
const CLASS_LIBRARY: &str = r"C:\windows\system32\windows.storage.dll";

/// The types of file a new Prefix names a class for, of those ya-line has open on the Host, as the
/// pinned Runtime names them.
const FILE_CLASSES: [(&str, &str); 2] = [("pdf", "pdffile"), ("rtf", "rtffile")];

/// Notepad, as Wine names its program.
const NOTEPAD: &str = r"C:\windows\system32\notepad.exe";

fn main() -> ExitCode {
    let mut args = std::env::args_os();
    let zeroth = args
        .next()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let rest: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
    // Started again as a Windows program, which its Windows path names.
    if is_windows_path(&zeroth) {
        return ExitCode::from(run_as(&zeroth, &rest));
    }
    let code = match rest.first().map(String::as_str) {
        Some("--version") => {
            println!("{VERSION}");
            0
        }
        Some("wineboot") => wineboot(&rest[1..]),
        Some("reg") => reg(&rest[1..]),
        Some(program) => start(program, &rest[1..]),
        None => {
            eprintln!("usage: wine PROGRAM [ARGUMENTS...]");
            1
        }
    };
    ExitCode::from(code)
}

/// Fails with `message`: the double does not do what it was asked.
fn refuse(message: impl std::fmt::Display) -> u8 {
    eprintln!("ya-line's double of Wine: {message}");
    1
}

/// The Prefix: `WINEPREFIX`, else `~/.wine`, as Wine takes it.
fn prefix() -> PathBuf {
    match std::env::var_os("WINEPREFIX") {
        Some(prefix) if !prefix.is_empty() => PathBuf::from(prefix),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".wine"),
    }
}

/// The Windows user's name: `USER`, as Wine names the user's profile after it.
fn user() -> String {
    std::env::var("USER")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| "user".to_owned())
}

/// The user's profile in the Prefix.
fn profile(prefix: &Path) -> PathBuf {
    prefix.join("drive_c/users").join(user())
}

/// Whether `text` is a Windows path: `C:\...`, or `\\?\...`.
fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with(r"\\") || (bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\')
}

/// The Host's place of a Windows path of the Prefix: a drive through `dosdevices`, as Wine finds
/// it, each part matched without regard to case; `\\?\unix\` paths are the Host's own. `None` when
/// it is on no drive the Prefix has.
fn host_path(prefix: &Path, windows: &str) -> Option<PathBuf> {
    if let Some(unix) = windows.strip_prefix(r"\\?\unix") {
        return Some(PathBuf::from(unix.replace('\\', "/")));
    }
    let windows = windows.strip_prefix(r"\\?\").unwrap_or(windows);
    let (drive, rest) = windows.split_once(':')?;
    let mut place = prefix
        .join("dosdevices")
        .join(format!("{}:", drive.to_ascii_lowercase()));
    for part in rest.split('\\').filter(|p| !p.is_empty()) {
        let exact = place.join(part);
        place = if exact.exists() {
            exact
        } else {
            fs::read_dir(&place)
                .ok()
                .and_then(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))
                        .map(|e| e.path())
                })
                .unwrap_or(exact)
        };
    }
    Some(place)
}

/// `wine PROGRAM ARGUMENTS...`: Notepad, or the Stand-in's installer, started again as that
/// program; anything else it cannot run.
fn start(program: &str, args: &[String]) -> u8 {
    let lower = program.to_ascii_lowercase();
    if lower == "notepad" || lower == "notepad.exe" {
        return become_program(NOTEPAD, args);
    }
    // A Host path reaches a program as a path on no drive, as Wine gives it.
    let windows = if program.starts_with('/') {
        format!(r"\\?\unix{}", program.replace('/', "\\"))
    } else if is_windows_path(program) {
        program.to_owned()
    } else {
        return refuse(format!("it runs no program {program:?}"));
    };
    let Some(file) = host_path(&prefix(), &windows) else {
        return refuse(format!("{windows} is on no drive of the Prefix"));
    };
    match fs::read(&file) {
        Ok(bytes) if is_standin_setup(&bytes) => become_program(&windows, args),
        Ok(_) => refuse(format!("{windows} is no program it can run")),
        Err(e) => refuse(format!("{windows}: {e}")),
    }
}

/// Starts itself again as the Windows program `windows`, with `args`, in place of this process: its
/// Windows path first in its command line, as a Wine process has it.
fn become_program(windows: &str, args: &[String]) -> u8 {
    let error = match std::env::current_exe() {
        Ok(exe) => Command::new(exe).arg0(windows).args(args).exec(),
        Err(error) => error,
    };
    refuse(format!("{windows} could not be started: {error}"))
}

/// Runs as the Windows program `windows` names, started again by [`become_program`].
fn run_as(windows: &str, args: &[String]) -> u8 {
    let name = windows
        .rsplit('\\')
        .next()
        .unwrap_or(windows)
        .to_ascii_lowercase();
    if name == "notepad.exe" {
        // Waits for its user, who never comes, until it is stopped.
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }
    let prefix = prefix();
    let bytes = host_path(&prefix, windows).and_then(|file| fs::read(file).ok());
    match bytes {
        Some(bytes) if is_standin_setup(&bytes) => install_standin(&prefix, windows, args, &bytes),
        _ => refuse(format!("{windows} is no program it can run")),
    }
}

/// Whether `bytes` are a part of `haystack`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// How many times `needle` is in `haystack`.
fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

/// Whether `bytes` are the Stand-in's installer: a Windows program that holds the name of its wait
/// and of the key it records the Stand-in under.
fn is_standin_setup(bytes: &[u8]) -> bool {
    bytes.starts_with(b"MZ")
        && contains(bytes, HOLD_VAR.as_bytes())
        && contains(bytes, UNINSTALL_KEY.as_bytes())
}

/// What `standin/setup` does, with its exit statuses: 0 installed, 1 cancelled, 2 a file could not
/// be written, 3 the registry could not be written, 4 built without the programs it carries, 5 a
/// shortcut could not be made, 6 started by a path on no drive.
fn install_standin(prefix: &Path, windows: &str, args: &[String], bytes: &[u8]) -> u8 {
    // A Windows program begins with the message DOS shows; one built with the programs it carries
    // holds theirs too.
    if count(bytes, b"This program cannot be run in DOS mode") < 3 {
        return 4;
    }
    if windows.starts_with(r"\\?\unix") {
        return 6;
    }
    // Without `/S` it asks first, and nobody answers.
    if !args.iter().any(|a| a.eq_ignore_ascii_case("/S")) {
        return 1;
    }
    if let Some(seconds) = std::env::var(HOLD_VAR)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_secs(seconds.min(MAX_HOLD)));
    }
    let profile = profile(prefix);
    let dir = profile.join("AppData/Local/YaLineStandIn/bin");
    if fs::create_dir_all(&dir).is_err() {
        return 2;
    }
    for name in [
        "stand-in.exe",
        "stand-in-launcher.exe",
        "stand-in-viewer.exe",
        "stand-in-call.exe",
    ] {
        let program = format!("{name}, as ya-line's double of Wine installs it\n");
        if fs::write(dir.join(name), program).is_err() {
            return 2;
        }
    }
    let location = format!(r"C:\users\{}\AppData\Local\YaLineStandIn\bin", user());
    let values = [
        ("DisplayName", Data::Text("Stand-in".to_owned())),
        ("DisplayVersion", Data::Text(STANDIN_VERSION.to_owned())),
        ("Publisher", Data::Text("ya-line".to_owned())),
        ("InstallLocation", Data::Text(location.clone())),
        (
            "DisplayIcon",
            Data::Text(format!(r"{location}\stand-in.exe")),
        ),
        ("NoModify", Data::Number(1)),
        ("NoRepair", Data::Number(1)),
    ];
    let recorded = Registry::open(prefix, Root::User).and_then(|mut hive| {
        for (name, data) in &values {
            hive.set(UNINSTALL_KEY, name, data);
        }
        hive.remove_value(UNINSTALL_KEY, "PendingVersion");
        hive.save()
    });
    if recorded.is_err() {
        return 3;
    }
    let link = format!(
        "a shortcut to {location}\\stand-in-launcher.exe, as ya-line's double of Wine makes it\n"
    );
    let menu = profile.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Stand-in");
    let desktop = profile.join("Desktop");
    for dir in [menu, desktop] {
        if fs::create_dir_all(&dir).is_err() || fs::write(dir.join("Stand-in.lnk"), &link).is_err()
        {
            return 5;
        }
    }
    0
}

/// `wineboot`: `--init` and `--update` make the Prefix ready as Wine does; `--end-session` and
/// the rest do nothing.
fn wineboot(args: &[String]) -> u8 {
    let prefix = prefix();
    let init = args.iter().any(|a| a == "--init" || a == "-i");
    let update = args.iter().any(|a| a == "--update" || a == "-u");
    if !init && !update {
        return 0;
    }
    let made = note_time(&prefix).and_then(|due| {
        if due || update {
            make_prefix(&prefix)?;
        }
        Ok(())
    });
    match made {
        Ok(()) => 0,
        Err(e) => refuse(format!("the Prefix could not be made: {e}")),
    }
}

/// The time of the Runtime's `wine.inf`, beside the loader's `bin` directory in `share/wine`, in
/// whole seconds, as Wine notes it in a Prefix it brought up to the Runtime.
fn wine_inf_time() -> Option<u64> {
    let exe = fs::canonicalize("/proc/self/exe").ok()?;
    let inf = exe.parent()?.parent()?.join("share/wine/wine.inf");
    let modified = fs::metadata(inf).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// Notes the Prefix as brought up to this Runtime, as Wine does before it does the work, and says
/// whether the work is due: the Prefix did not hold the Runtime's time yet.
fn note_time(prefix: &Path) -> std::io::Result<bool> {
    let note = prefix.join(".update-timestamp");
    let Some(time) = wine_inf_time().map(|time| format!("{time}\n")) else {
        return Ok(true);
    };
    if fs::read_to_string(&note).is_ok_and(|noted| noted == time) {
        return Ok(false);
    }
    fs::create_dir_all(prefix)?;
    fs::write(note, time)?;
    Ok(true)
}

/// What `wineboot --init` makes, what is missing of it made.
fn make_prefix(prefix: &Path) -> std::io::Result<()> {
    let drive = prefix.join("drive_c");
    let profile = profile(prefix);
    let mut folders = vec![
        drive.join("ProgramData"),
        drive.join("Program Files"),
        drive.join("Program Files (x86)"),
        drive.join("windows/system32"),
        drive.join("windows/syswow64"),
        drive.join("windows/temp"),
        drive.join("windows/Fonts"),
    ];
    for public in ["Desktop", "Documents", "Music", "Pictures", "Videos"] {
        folders.push(drive.join("users/Public").join(public));
    }
    for own in [
        "AppData/Local",
        "AppData/LocalLow",
        "AppData/Roaming",
        "Contacts",
        "Desktop",
        "Documents",
        "Downloads",
        "Favorites",
        "Links",
        "Music",
        "Pictures",
        "Saved Games",
        "Searches",
        "Videos",
    ] {
        folders.push(profile.join(own));
    }
    for folder in folders {
        fs::create_dir_all(folder)?;
    }
    let dosdevices = prefix.join("dosdevices");
    fs::create_dir_all(&dosdevices)?;
    for (drive, target) in [("c:", "../drive_c"), ("z:", "/")] {
        let link = dosdevices.join(drive);
        if link.symlink_metadata().is_err() {
            std::os::unix::fs::symlink(target, link)?;
        }
    }
    for root in [Root::Machine, Root::User, Root::Default] {
        let file = prefix.join(root.file());
        if !file.is_file() {
            let mut hive = Registry::new(prefix, root);
            if root == Root::Machine {
                for key in UNIX_ROOT_KEYS {
                    hive.set(key, "", &Data::Text("/".to_owned()));
                }
                for view in CLASS_VIEWS {
                    for class in VIDEO_CLASSES {
                        let key = format!(r"{view}\{class}");
                        hive.set(&key, "DllPath", &Data::Text(CLASS_LIBRARY.to_owned()));
                    }
                }
                for (extension, class) in FILE_CLASSES {
                    let key = format!(r"Software\Classes\.{extension}");
                    hive.set(&key, "", &Data::Text(class.to_owned()));
                }
            }
            hive.save()?;
        }
    }
    Ok(())
}

/// `reg`: `add`, `query` and `import`.
fn reg(args: &[String]) -> u8 {
    let result = match args.first().map(|a| a.to_ascii_lowercase()) {
        Some(verb) if verb == "add" => reg_add(&args[1..]),
        Some(verb) if verb == "query" => reg_query(&args[1..]),
        Some(verb) if verb == "import" => reg_import(&args[1..]),
        _ => Err(format!("reg {args:?} is not one it does")),
    };
    match result {
        Ok(code) => code,
        Err(message) => refuse(message),
    }
}

/// The value of an option such as `/v NAME` among `args`.
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a.eq_ignore_ascii_case(name))
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// `reg add KEY [/v NAME | /ve] [/t REG_SZ | REG_DWORD] [/d DATA] [/f]`.
fn reg_add(args: &[String]) -> Result<u8, String> {
    let (root, key) = split_root(args.first().ok_or("reg add names no key")?)?;
    let name = if args.iter().any(|a| a.eq_ignore_ascii_case("/ve")) {
        ""
    } else {
        option(args, "/v").unwrap_or("")
    };
    let text = option(args, "/d").unwrap_or("");
    let data = match option(args, "/t").map(str::to_ascii_uppercase).as_deref() {
        None | Some("REG_SZ") => Data::Text(text.to_owned()),
        Some("REG_DWORD") => Data::Number(parse_number(text).ok_or("no such DWORD")?),
        Some(other) => return Err(format!("{other} is not a type it writes")),
    };
    let mut hive = Registry::open(&prefix(), root).map_err(|e| e.to_string())?;
    hive.set(&key, name, &data);
    hive.save().map_err(|e| e.to_string())?;
    Ok(0)
}

/// A DWORD as `reg add` takes it: decimal, or hexadecimal after `0x`.
fn parse_number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// `reg query KEY [/v NAME]`, answered as Wine's `reg` answers: 1 when the key or the value is not
/// there.
fn reg_query(args: &[String]) -> Result<u8, String> {
    let given = args.first().ok_or("reg query names no key")?;
    let (root, key) = split_root(given)?;
    let hive = Registry::open(&prefix(), root).map_err(|e| e.to_string())?;
    let Some(values) = hive.values_of(&key) else {
        eprintln!("reg: Unable to find the specified registry key");
        return Ok(1);
    };
    let wanted = option(args, "/v").map(str::to_ascii_lowercase);
    let mut out = format!("\n{given}\n");
    let mut found = false;
    for (name, line) in values {
        if wanted.as_ref().is_some_and(|w| w != name) {
            continue;
        }
        let (shown, data) = split_value(line).ok_or("a value it cannot read")?;
        let shown = if shown.is_empty() {
            "(Default)"
        } else {
            &shown
        };
        let (kind, data) = match data {
            Data::Text(text) => ("REG_SZ", text),
            Data::Number(number) => ("REG_DWORD", format!("0x{number:x}")),
        };
        out.push_str(&format!("    {shown}    {kind}    {data}\n"));
        found = true;
    }
    if wanted.is_some() && !found {
        eprintln!("reg: Unable to find the specified registry value");
        return Ok(1);
    }
    println!("{out}");
    Ok(0)
}

/// `reg import FILE`: the sections of a `.reg` file, each a key it makes, or removes with what is
/// under it, and the values it sets or removes.
fn reg_import(args: &[String]) -> Result<u8, String> {
    let given = args.first().ok_or("reg import names no file")?;
    let prefix = prefix();
    let file = if is_windows_path(given) {
        host_path(&prefix, given).ok_or("the file is on no drive of the Prefix")?
    } else {
        PathBuf::from(given)
    };
    let bytes = fs::read(&file).map_err(|e| format!("{given}: {e}"))?;
    let text = decode(&bytes);
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    match lines.find(|l| !l.trim().is_empty()).map(str::trim) {
        Some("Windows Registry Editor Version 5.00" | "REGEDIT4") => {}
        _ => return Err(format!("{given} is no registry file")),
    }
    let mut user = Registry::open(&prefix, Root::User).map_err(|e| e.to_string())?;
    let mut machine = Registry::open(&prefix, Root::Machine).map_err(|e| e.to_string())?;
    let mut current: Option<(Root, String)> = None;
    for line in lines {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[') {
            let section = section
                .strip_suffix(']')
                .ok_or_else(|| format!("{line} ends no section"))?;
            let (remove, path) = match section.strip_prefix('-') {
                Some(path) => (true, path),
                None => (false, section),
            };
            let (root, key) = split_root(path)?;
            let hive = if root == Root::User {
                &mut user
            } else {
                &mut machine
            };
            if remove {
                hive.remove_key(&key);
                current = None;
            } else {
                hive.make_key(&key);
                current = Some((root, key));
            }
            continue;
        }
        let Some((root, key)) = &current else {
            return Err(format!("{line} belongs to no section"));
        };
        let hive = if *root == Root::User {
            &mut user
        } else {
            &mut machine
        };
        let (name, rest) = split_name(line).ok_or_else(|| format!("{line} is no value"))?;
        let rest = rest
            .strip_prefix('=')
            .ok_or_else(|| format!("{line} is no value"))?;
        if rest == "-" {
            hive.remove_value(key, &name);
        } else if let Some(text) = rest.strip_prefix('"') {
            let end = closing_quote(text).ok_or_else(|| format!("{line} ends no string"))?;
            hive.set(key, &name, &Data::Text(unescape(&text[..end])));
        } else if let Some(hex) = rest.strip_prefix("dword:") {
            let number = u32::from_str_radix(hex.trim(), 16).map_err(|_| "no such DWORD")?;
            hive.set(key, &name, &Data::Number(number));
        } else {
            return Err(format!("{line} holds a value of a type it does not write"));
        }
    }
    user.save().map_err(|e| e.to_string())?;
    machine.save().map_err(|e| e.to_string())?;
    Ok(0)
}

/// A file's text: UTF-16 after its byte order mark, as Windows' registry editor writes it, else
/// UTF-8.
fn decode(bytes: &[u8]) -> String {
    if let Some(wide) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = wide
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// A key's root and its path below it: `HKEY_CURRENT_USER\Software\Wine`.
fn split_root(path: &str) -> Result<(Root, String), String> {
    let (root, key) = path.split_once('\\').unwrap_or((path, ""));
    let root = match root.to_ascii_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => Root::User,
        "HKLM" | "HKEY_LOCAL_MACHINE" => Root::Machine,
        other => return Err(format!("{other} is not a root it keeps")),
    };
    Ok((root, key.trim_matches('\\').to_owned()))
}

/// One of the Prefix's registry files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    Machine,
    User,
    Default,
}

impl Root {
    fn file(self) -> &'static str {
        match self {
            Root::Machine => "system.reg",
            Root::User => "user.reg",
            Root::Default => "userdef.reg",
        }
    }

    /// Its name in the log.
    fn name(self) -> &'static str {
        match self {
            Root::Machine => "HKLM",
            Root::User => "HKCU",
            Root::Default => "HKU\\.Default",
        }
    }

    /// The line the wine server's file starts its keys from.
    fn relative_to(self) -> &'static str {
        match self {
            Root::Machine => r";; All keys relative to REGISTRY\\Machine",
            Root::User => r";; All keys relative to REGISTRY\\User\\S-1-5-21-0-0-0-1000",
            Root::Default => r";; All keys relative to REGISTRY\\User\\.Default",
        }
    }
}

/// The data of a value it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Data {
    /// `REG_SZ`.
    Text(String),
    /// `REG_DWORD`.
    Number(u32),
}

/// One key of a registry file.
#[derive(Debug, Default)]
struct Key {
    /// Its path, as it was first given.
    path: String,
    /// What follows the key's line: when it last changed, in seconds.
    stamp: String,
    /// Its lines that begin with `#`, such as `#time=`.
    meta: Vec<String>,
    /// Its values by lowercased name, each as its lines are written.
    values: BTreeMap<String, String>,
}

impl Key {
    /// A key made now, at `path`.
    fn made(path: String) -> Self {
        let mut key = Key {
            path,
            ..Key::default()
        };
        touch(&mut key);
        key
    }
}

/// A registry file as the wine server writes it, to be changed and written whole again, as the
/// wine server writes it: into a file beside it that then takes its place.
struct Registry {
    file: PathBuf,
    root: Root,
    /// The lines before its first key: the format, what its keys are relative to, `#arch=`.
    head: Vec<String>,
    /// Its keys by their lowercased parts, in the wine server's order. A key holds its own entry
    /// as long as it is in the registry: those above a key, made with it, and those a file names.
    keys: BTreeMap<Vec<String>, Key>,
}

/// A key's path as the parts its order is by.
fn parts(path: &str) -> Vec<String> {
    path.split('\\')
        .filter(|p| !p.is_empty())
        .map(str::to_lowercase)
        .collect()
}

impl Registry {
    /// An empty file of `root`'s in the Prefix, 64-bit unless `WINEARCH` says otherwise.
    fn new(prefix: &Path, root: Root) -> Self {
        let arch = match std::env::var("WINEARCH").as_deref() {
            Ok("win32") => "win32",
            _ => "win64",
        };
        Self {
            file: prefix.join(root.file()),
            root,
            head: vec![
                "WINE REGISTRY Version 2".to_owned(),
                root.relative_to().to_owned(),
                String::new(),
                format!("#arch={arch}"),
            ],
            keys: BTreeMap::new(),
        }
    }

    /// The file of `root`'s in the Prefix as it is: one there is none of is empty.
    fn open(prefix: &Path, root: Root) -> std::io::Result<Self> {
        let mut registry = Self::new(prefix, root);
        let text = match fs::read(&registry.file) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(registry),
            Err(e) => return Err(e),
        };
        registry.head.clear();
        let mut current: Option<Vec<String>> = None;
        let mut last_value: Option<String> = None;
        for line in text.lines() {
            if let Some(header) = line.strip_prefix('[') {
                let end = closing(header, ']').unwrap_or(header.len());
                let path = unescape(&header[..end]);
                let stamp = header.get(end + 1..).unwrap_or("").trim().to_owned();
                let key = registry.make_key(&path);
                key.stamp = stamp;
                key.meta.clear();
                current = Some(parts(&path));
                last_value = None;
                continue;
            }
            let Some(at) = &current else {
                registry.head.push(line.to_owned());
                continue;
            };
            let key = registry.keys.get_mut(at).expect("made above");
            if let Some(name) = last_value.as_ref().filter(|_| !line.is_empty()) {
                let value = key.values.get_mut(name).expect("read above");
                if value.ends_with('\\') {
                    value.push('\n');
                    value.push_str(line);
                    continue;
                }
            }
            if line.starts_with('#') {
                key.meta.push(line.to_owned());
            } else if let Some((name, _)) = split_name(line) {
                let name = name.to_lowercase();
                key.values.insert(name.clone(), line.to_owned());
                last_value = Some(name);
            }
        }
        while registry.head.last().is_some_and(String::is_empty) {
            registry.head.pop();
        }
        Ok(registry)
    }

    /// The key at `path`, made with every key above it when it is not there.
    fn make_key(&mut self, path: &str) -> &mut Key {
        let all = parts(path);
        let given: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
        for depth in 1..all.len() {
            self.keys
                .entry(all[..depth].to_vec())
                .or_insert_with(|| Key::made(given[..depth].join("\\")));
        }
        self.keys
            .entry(all)
            .or_insert_with(|| Key::made(given.join("\\")))
    }

    /// The values of the key at `path`, by lowercased name; `None` when it is not there.
    fn values_of(&self, path: &str) -> Option<&BTreeMap<String, String>> {
        self.keys.get(&parts(path)).map(|key| &key.values)
    }

    /// Sets the value `name` of the key at `path`, making the key.
    fn set(&mut self, path: &str, name: &str, data: &Data) {
        let line = format_value(name, data);
        let key = self.make_key(path);
        key.values.insert(name.to_lowercase(), line);
        touch(key);
        let root = self.root;
        log(&["set", root.name(), path, name]);
    }

    /// Removes the value `name` of the key at `path`, when it is there.
    fn remove_value(&mut self, path: &str, name: &str) {
        let root = self.root;
        if let Some(key) = self.keys.get_mut(&parts(path))
            && key.values.remove(&name.to_lowercase()).is_some()
        {
            touch(key);
            log(&["removed", root.name(), path, name]);
        }
    }

    /// Removes the key at `path` with every key under it.
    fn remove_key(&mut self, path: &str) {
        let wanted = parts(path);
        let doomed: Vec<Vec<String>> = self
            .keys
            .range(wanted.clone()..)
            .take_while(|(at, _)| at.starts_with(&wanted))
            .map(|(at, _)| at.clone())
            .collect();
        for at in &doomed {
            self.keys.remove(at);
        }
        if !doomed.is_empty() {
            log(&["removed-key", self.root.name(), path]);
        }
    }

    /// Whether the key at `at` has a key under it.
    fn has_subkeys(&self, at: &[String]) -> bool {
        self.keys
            .range::<[String], _>((Bound::Excluded(at), Bound::Unbounded))
            .next()
            .is_some_and(|(next, _)| next.len() > at.len() && next.starts_with(at))
    }

    /// Writes the file whole: each key that has values or no key under it, as the wine server
    /// writes them, into a file beside it that then takes its place.
    fn save(&self) -> std::io::Result<()> {
        let mut text = String::new();
        for line in &self.head {
            text.push_str(line);
            text.push('\n');
        }
        text.push('\n');
        for (at, key) in &self.keys {
            if key.values.is_empty() && self.has_subkeys(at) {
                continue;
            }
            text.push_str(&format!("[{}] {}\n", escape(&key.path, ']'), key.stamp));
            for line in &key.meta {
                text.push_str(line);
                text.push('\n');
            }
            for line in key.values.values() {
                text.push_str(line);
                text.push('\n');
            }
            text.push('\n');
        }
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let draft = self
            .file
            .with_extension(format!("reg.{}", std::process::id()));
        fs::write(&draft, text)?;
        fs::rename(&draft, &self.file)
    }
}

/// Notes that `key` changed now, as the wine server stamps a key: in seconds since 1970 on its line,
/// and as a Windows file time in `#time=`.
fn touch(key: &mut Key) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    key.stamp = now.as_secs().to_string();
    // Windows counts hundreds of nanoseconds since 1601.
    let filetime =
        (now.as_secs() + 11_644_473_600) * 10_000_000 + u64::from(now.subsec_nanos()) / 100;
    key.meta.retain(|line| !line.starts_with("#time="));
    key.meta.insert(0, format!("#time={filetime:x}"));
}

/// A value's line as the wine server writes it.
fn format_value(name: &str, data: &Data) -> String {
    let name = if name.is_empty() {
        "@".to_owned()
    } else {
        format!("\"{}\"", escape(name, '"'))
    };
    match data {
        Data::Text(text) => format!("{name}=\"{}\"", escape(text, '"')),
        Data::Number(number) => format!("{name}=dword:{number:08x}"),
    }
}

/// A value's name and its data, from its line; `None` for a line that is no value, or a value of a
/// type it does not write.
fn split_value(line: &str) -> Option<(String, Data)> {
    let (name, rest) = split_name(line)?;
    let data = rest.strip_prefix('=')?;
    if let Some(text) = data
        .strip_prefix("str(2):")
        .unwrap_or(data)
        .strip_prefix('"')
    {
        let end = closing_quote(text)?;
        return Some((name, Data::Text(unescape(&text[..end]))));
    }
    let hex = data.strip_prefix("dword:")?;
    Some((
        name,
        Data::Number(u32::from_str_radix(hex.trim(), 16).ok()?),
    ))
}

/// A value's name, unescaped, and what follows it: `"Name"=...` or `@=...`.
fn split_name(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line.strip_prefix('@') {
        return Some((String::new(), rest));
    }
    let rest = line.strip_prefix('"')?;
    let end = closing_quote(rest)?;
    Some((unescape(&rest[..end]), &rest[end + 1..]))
}

/// The index of the quote that ends a quoted string.
fn closing_quote(text: &str) -> Option<usize> {
    closing(text, '"')
}

/// The index of the unescaped `delimiter` that ends `text`'s first part.
fn closing(text: &str, delimiter: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == delimiter => return Some(i),
            _ => {}
        }
    }
    None
}

/// `text` with the wine server's escapes: a backslash and the delimiter after a backslash, control
/// characters by their letters or in octal, and every character beyond ASCII as `\x` and four
/// hexadecimal digits of each of its UTF-16 units.
fn escape(text: &str, delimiter: char) -> String {
    let mut out = String::with_capacity(text.len());
    for unit in text.encode_utf16() {
        match unit {
            0x80.. => out.push_str(&format!("\\x{unit:04x}")),
            7 => out.push_str("\\a"),
            8 => out.push_str("\\b"),
            9 => out.push_str("\\t"),
            10 => out.push_str("\\n"),
            11 => out.push_str("\\v"),
            12 => out.push_str("\\f"),
            13 => out.push_str("\\r"),
            27 => out.push_str("\\e"),
            0..32 => out.push_str(&format!("\\{unit:03o}")),
            _ => {
                let c = char::from(unit as u8);
                if c == '\\' || c == delimiter {
                    out.push('\\');
                }
                out.push(c);
            }
        }
    }
    out
}

/// Undoes the escapes of the wine server and of `.reg` files.
fn unescape(text: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buffer = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buffer));
            continue;
        }
        let unit = match chars.next() {
            Some('a') => 7,
            Some('b') => 8,
            Some('t') => 9,
            Some('n') => 10,
            Some('v') => 11,
            Some('f') => 12,
            Some('r') => 13,
            Some('e') => 27,
            Some('x') => {
                let mut hex = String::new();
                while hex.len() < 4 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                    hex.extend(chars.next());
                }
                u16::from_str_radix(&hex, 16).unwrap_or(0)
            }
            Some(digit @ '0'..='7') => {
                let mut octal = String::from(digit);
                while octal.len() < 3 && chars.peek().is_some_and(|c| ('0'..='7').contains(c)) {
                    octal.extend(chars.next());
                }
                u16::from_str_radix(&octal, 8).unwrap_or(0)
            }
            Some(other) => {
                let mut buffer = [0u16; 2];
                units.extend_from_slice(other.encode_utf16(&mut buffer));
                continue;
            }
            None => u16::from(b'\\'),
        };
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

/// Writes one line of the log `YA_LINE_WINE_DOUBLE_LOG` names, its fields by tabs.
fn log(fields: &[&str]) {
    let Some(file) = std::env::var_os(LOG_VAR).filter(|f| !f.is_empty()) else {
        return;
    };
    let line = format!("{}\n", fields.join("\t"));
    if let Ok(mut log) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = log.write_all(line.as_bytes());
    }
}
