//! The environment of every child process, Wine and Host programs alike, is built here and
//! nowhere else (spec, Session and Supervisor): it starts from the environment ya-line was launched
//! with and adds an explicit list of variables. ya-line never changes its own environment. Whatever
//! changes it before ya-line runs, as an AppImage's start-up does, passes the environment as it was
//! before in [`LAUNCH_ENVIRONMENT`], and children start from that instead. No child gets a file
//! descriptor ya-line inherited beyond its standard streams ([`withhold_inherited_descriptors`]).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::environment::WINDOWS_USER;
use crate::locale::Locale;

/// The environment ya-line was launched with, when something changed it before ya-line ran: its
/// `NAME=value` entries, each ended by a NUL byte, written as lowercase hexadecimal. A long one is
/// split: this variable holds the first [`PART`] digits, and `YA_LINE_LAUNCH_ENVIRONMENT_1`,
/// `YA_LINE_LAUNCH_ENVIRONMENT_2` and on hold the rest in order, since Linux refuses to start a
/// program with one variable longer than 128 KiB. None of them reaches a child itself.
pub const LAUNCH_ENVIRONMENT: &str = "YA_LINE_LAUNCH_ENVIRONMENT";

/// The most digits one variable of [`LAUNCH_ENVIRONMENT`] holds.
pub const PART: usize = 64 * 1024;

/// Whether `name` is [`LAUNCH_ENVIRONMENT`] or one of the variables that hold its further parts.
fn is_launch_environment(name: &OsStr) -> bool {
    let Some(rest) = name.as_bytes().strip_prefix(LAUNCH_ENVIRONMENT.as_bytes()) else {
        return false;
    };
    rest.is_empty()
        || rest
            .strip_prefix(b"_")
            .is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit))
}

/// Makes `command` pass on the environment that `hex` ([`encode`]) holds, in place of any this
/// process was given.
pub fn pass_launch_environment(command: &mut Command, hex: &str) {
    for (name, _) in std::env::vars_os() {
        if is_launch_environment(&name) {
            command.env_remove(name);
        }
    }
    for (i, part) in hex.as_bytes().chunks(PART).enumerate() {
        let name = match i {
            0 => LAUNCH_ENVIRONMENT.to_owned(),
            i => format!("{LAUNCH_ENVIRONMENT}_{i}"),
        };
        command.env(name, OsStr::from_bytes(part));
    }
}

/// The variables an AppImage's runtime adds to the environment the AppImage was started with
/// (docs/appimage.md). They name the image, which is gone once the AppImage's process ends.
pub const APPIMAGE_RUNTIME: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// Withholds from every program ya-line starts the file descriptors ya-line inherited beyond its
/// standard streams: each is marked to close when a program starts, and ya-line itself keeps it
/// while it runs. An AppImage's runtime passes a pipe and the image's directory on to what it
/// starts, and keeps the image mounted while any process holds that pipe (docs/appimage.md). So a
/// command started from the image, which may outlive the window, keeps the image until it ends,
/// while the Supervisor, Wine and the Host's programs, which outlive the command, hold nothing of
/// it. It does nothing unless ya-line runs a single thread, so call it first.
#[allow(unsafe_code)]
pub(crate) fn withhold_inherited_descriptors() {
    use rustix::fs::{Dir, Mode, OFlags};
    use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
    // Only a single thread can be sure that a descriptor it lists stays the one it lists.
    let threads = std::fs::read_dir("/proc/self/task").map(Iterator::count);
    if !matches!(threads, Ok(1)) {
        return;
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let Ok(listing) = rustix::fs::open("/proc/self/fd", flags, Mode::empty()) else {
        return;
    };
    let own = listing.as_raw_fd();
    let Ok(mut dir) = Dir::new(listing) else {
        return;
    };
    while let Some(Ok(entry)) = dir.read() {
        let Some(fd) = entry
            .file_name()
            .to_str()
            .ok()
            .and_then(|name| name.parse::<RawFd>().ok())
        else {
            continue;
        };
        if fd <= 2 || fd == own {
            continue;
        }
        // SAFETY: `fd` is listed as open while the listing, whose own descriptor is skipped, is
        // open, and this process runs a single thread, checked above, which opens and closes
        // nothing until the borrow ends with the call.
        let inherited = unsafe { BorrowedFd::borrow_raw(fd) };
        let _ = rustix::io::fcntl_setfd(inherited, rustix::io::FdFlags::CLOEXEC);
    }
}

/// The value of [`LAUNCH_ENVIRONMENT`] that passes `entries` on.
pub fn encode(entries: &[(OsString, OsString)]) -> String {
    let mut hex = String::new();
    for (name, value) in entries {
        let entry = [name.as_bytes(), b"=", value.as_bytes(), &[0]].concat();
        for byte in entry {
            hex.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
            hex.push(char::from_digit(u32::from(byte & 0xf), 16).unwrap_or('0'));
        }
    }
    hex
}

/// What the AppImage whose image is at `image` passes on in [`LAUNCH_ENVIRONMENT`] as it starts:
/// the environment it was started with, without its runtime's variables, and, when the runtime
/// mounted the image there (`APPDIR`), without any variable whose value names it, which nothing
/// could have set before. `None` when nothing is left, which no desktop starts a program with,
/// and which [`LAUNCH_ENVIRONMENT`] cannot pass on.
pub fn appimage_launch_environment(image: &Path) -> Option<String> {
    let mounted = std::env::var_os("APPDIR").is_some_and(|dir| Path::new(&dir) == image);
    let image = image.as_os_str().as_bytes();
    let names_image =
        |value: &OsString| mounted && value.as_bytes().windows(image.len()).any(|w| w == image);
    let entries: Vec<(OsString, OsString)> = launch_environment()
        .into_iter()
        .filter(|(name, value)| !APPIMAGE_RUNTIME.iter().any(|v| name == v) && !names_image(value))
        .collect();
    (!entries.is_empty()).then(|| encode(&entries))
}

/// The environment a child starts from: the one [`LAUNCH_ENVIRONMENT`] holds, else ya-line's own.
pub fn launch_environment() -> Vec<(OsString, OsString)> {
    launch_environment_of(std::env::vars_os())
}

/// [`launch_environment`] for a process whose environment is `own`. A value of
/// [`LAUNCH_ENVIRONMENT`] that cannot be read counts as not set, and so does an empty one: no
/// desktop program is launched with no environment at all, so it can only be a fault of whatever
/// wrote it.
fn launch_environment_of(
    own: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let own: Vec<(OsString, OsString)> = own.collect();
    let value = |name: &str| {
        own.iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_bytes())
    };
    let passed = value(LAUNCH_ENVIRONMENT).and_then(|first| {
        let mut hex = first.to_vec();
        let mut part = 1;
        while let Some(more) = value(&format!("{LAUNCH_ENVIRONMENT}_{part}")) {
            hex.extend_from_slice(more);
            part += 1;
        }
        decode(&hex)
    });
    passed
        .unwrap_or(own)
        .into_iter()
        .filter(|(name, _)| !is_launch_environment(name))
        .collect()
}

/// Reads the value of [`LAUNCH_ENVIRONMENT`]; `None` when it is not one.
fn decode(hex: &[u8]) -> Option<Vec<(OsString, OsString)>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let bytes: Vec<u8> = hex
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect::<Option<_>>()?;
    bytes
        .strip_suffix(&[0])?
        .split(|b| *b == 0)
        .map(|entry| {
            let at = entry.iter().position(|b| *b == b'=').filter(|at| *at > 0)?;
            Some((
                OsString::from_vec(entry[..at].to_vec()),
                OsString::from_vec(entry[at + 1..].to_vec()),
            ))
        })
        .collect()
}

/// A command for `program` whose environment is the launch environment plus `extra`, with no
/// standard input. It starts in the root directory, so that a child that outlives the command,
/// such as the Supervisor or the application, never keeps the directory ya-line was started in
/// busy.
pub fn command<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    extra: impl IntoIterator<Item = (K, V)>,
) -> Command {
    command_in(program, &launch_environment(), extra)
}

/// [`command`] for a process whose launch environment is `launch`.
pub(crate) fn command_in<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    launch: &[(OsString, OsString)],
    extra: impl IntoIterator<Item = (K, V)>,
) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .envs(launch.iter().map(|(name, value)| (name, value)))
        .envs(extra)
        .stdin(Stdio::null())
        .current_dir("/");
    command
}

/// The folder in the Environment that Wine's processes keep their caches in, as their
/// `XDG_CACHE_HOME`: the graphics drivers' shader caches (Mesa's, for all of its OpenGL and Vulkan
/// drivers, and NVIDIA's), GStreamer's registry, and whatever else a library of theirs caches there.
pub const CACHE: &str = "cache";

/// Where NVIDIA's driver keeps its shader cache: older drivers keep it in the home whatever
/// `XDG_CACHE_HOME` says, so it is named as well.
const NVIDIA_CACHE: &str = "__GL_SHADER_DISK_CACHE_PATH";

/// Variables of the launch environment that would make Wine use files other than the Runtime's
/// own, or another architecture: Wine never gets them from the launch environment.
const NOT_PASSED_TO_WINE: &[&str] = &["WINEARCH", "WINELOADER", "WINESERVER", "WINEDLLPATH"];

/// The variables every Wine process of a Prefix gets: the Prefix, quiet debug output, Wine's menu
/// builder off, so Wine writes no menu entries or file associations on the Host, one Windows user
/// ([`WINDOWS_USER`]), so that every process uses the same profile whoever starts it, its caches in
/// the Environment ([`CACHE`]), so that nothing of Wine's lands in the user's home and Wipe takes
/// all of it (ticket 30), and ya-line's font configuration once Provisioning has written it, so
/// that no colour or bitmap-only font reaches Wine (docs/fonts.md). `overrides` are further DLL
/// overrides (`name,name=` form), put before the menu builder's.
pub fn wine_variables(prefix: &Path, overrides: &str) -> Vec<(&'static str, OsString)> {
    wine_variables_with(prefix, overrides, &launch_environment())
}

/// [`wine_variables`] for a process whose launch environment is `launch`. A shader cache the user
/// placed there for every program (`MESA_SHADER_CACHE_DIR`, [`NVIDIA_CACHE`]) stays where they
/// placed it: what is written there is theirs, and ya-line leaves it.
fn wine_variables_with(
    prefix: &Path,
    overrides: &str,
    launch: &[(OsString, OsString)],
) -> Vec<(&'static str, OsString)> {
    let overrides = if overrides.is_empty() {
        "winemenubuilder.exe=d".to_owned()
    } else {
        format!("{overrides};winemenubuilder.exe=d")
    };
    let mut variables = vec![
        ("WINEPREFIX", prefix.as_os_str().to_owned()),
        ("WINEDEBUG", "-all".into()),
        ("WINEDLLOVERRIDES", overrides.into()),
        ("USER", WINDOWS_USER.into()),
        ("LOGNAME", WINDOWS_USER.into()),
    ];
    if let Some(environment) = prefix.parent() {
        let cache = environment.join(CACHE).into_os_string();
        variables.push(("XDG_CACHE_HOME", cache.clone()));
        // Mesa's follows `XDG_CACHE_HOME` unless the user placed it.
        if !launch.iter().any(|(name, _)| name == NVIDIA_CACHE) {
            variables.push((NVIDIA_CACHE, cache));
        }
    }
    if let Some(scope) = crate::fonts::scope_for(prefix) {
        variables.push(("FONTCONFIG_FILE", scope.into_os_string()));
    }
    variables
}

/// A command for a Wine program (`wine`, `wineserver`) in `prefix`: the launch environment
/// without the variables that would pick other Wine files, plus [`wine_variables`], in `locale`,
/// the locale of the Environment's Wine processes, every one of which must run in the same
/// ([`crate::locale`], [`set_locale`]).
pub fn wine_command(
    program: impl AsRef<OsStr>,
    prefix: &Path,
    locale: &Locale,
    overrides: &str,
) -> Command {
    let mut command = wine_tool_command(program, wine_variables(prefix, overrides));
    set_locale(&mut command, locale);
    command
}

/// The variables of the C library's locale, which `LC_ALL` overrides but a program may read for
/// itself, and gettext's list of languages, which it reads before `LC_MESSAGES`.
const LOCALE_VARIABLES: &[&str] = &[
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_ADDRESS",
    "LC_COLLATE",
    "LC_CTYPE",
    "LC_IDENTIFICATION",
    "LC_MEASUREMENT",
    "LC_MESSAGES",
    "LC_MONETARY",
    "LC_NAME",
    "LC_NUMERIC",
    "LC_PAPER",
    "LC_TELEPHONE",
    "LC_TIME",
];

/// Has `command` run in `locale`: for a named one, `LANG` and `LC_ALL` name it and no other of
/// [`LOCALE_VARIABLES`] is passed, so that no category of the launch environment's overrides it,
/// with `LOCPATH` where the locale says one; the launch environment's variables for
/// [`Locale::Launch`].
fn set_locale(command: &mut Command, locale: &Locale) {
    let Locale::Named { name, locpath } = locale else {
        return;
    };
    for variable in LOCALE_VARIABLES {
        command.env_remove(variable);
    }
    command.env("LANG", name).env("LC_ALL", name);
    if let Some(locpath) = locpath {
        command.env("LOCPATH", locpath);
    }
}

/// A command for a Wine program that needs no Prefix, such as `wine --version`: the launch
/// environment without the variables that would pick other Wine files, plus `extra`, with `TZ`
/// as [`wine_tz`] says.
pub fn wine_tool_command<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    extra: impl IntoIterator<Item = (K, V)>,
) -> Command {
    let mut command = command(program, extra);
    for name in NOT_PASSED_TO_WINE {
        command.env_remove(name);
    }
    let launch = launch_environment();
    let value = |wanted: &str| {
        launch
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, value)| value.as_os_str())
    };
    let zoneinfo = value("TZDIR").map_or_else(|| PathBuf::from(ZONEINFO), PathBuf::from);
    match wine_tz(value("TZ"), &zoneinfo, Path::new(LOCALTIME)) {
        Tz::Keep => {}
        Tz::Remove => {
            command.env_remove("TZ");
        }
        Tz::Set(rule) => {
            command.env("TZ", rule);
        }
    }
    command
}

/// The system's time zone, as the C library reads it when `TZ` is not set.
const LOCALTIME: &str = "/etc/localtime";
/// Where the C library looks for a zone `TZ` names, unless `TZDIR` says otherwise.
const ZONEINFO: &str = "/usr/share/zoneinfo";

/// What a Wine process gets for `TZ`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tz {
    /// What the launch environment has, or nothing.
    Keep,
    /// Nothing: the zone is the system's, which Wine finds in [`LOCALTIME`] by itself.
    Remove,
    /// This rule in place of the zone's name.
    Set(OsString),
}

/// What Wine's processes get for `TZ` (ticket 45). Wine reads the zone through the C library of
/// the Host, and also hands `TZ` to Windows programs as it is, where the Windows C library reads
/// it in its own form, a name and an offset (`JST-9`): a zone named the Host's way (`Asia/Taipei`,
/// `:Asia/Taipei`, a path) left a Windows program's local time at UTC, and LINE showed every time
/// in UTC. As the Host's C library does, `TZ` counts as a zone when a zone file of that name is
/// there, and as a rule otherwise, which both read alike. A zone that is the system's, the same
/// file as [`LOCALTIME`], is left out, and Wine follows the system's zone with all its rules; any
/// other is replaced by the rule its file ends with, which both read, though the Windows C library
/// keeps its own dates for summer time; a zone whose file cannot be read is left out.
fn wine_tz(tz: Option<&OsStr>, zoneinfo: &Path, localtime: &Path) -> Tz {
    let Some(tz) = tz else { return Tz::Keep };
    let name = tz.as_bytes();
    let name = OsStr::from_bytes(name.strip_prefix(b":").unwrap_or(name));
    let file = if name.as_bytes().starts_with(b"/") {
        PathBuf::from(name)
    } else {
        zoneinfo.join(name)
    };
    let zone = match fs::read(&file) {
        Ok(zone) if zone.starts_with(b"TZif") => zone,
        // A rule, which both C libraries read: `CST-8`, `EST5EDT`, or an empty value. `:` alone, a
        // name for the system's zone, is left out below.
        _ if !tz.as_bytes().starts_with(b":") && !name.as_bytes().contains(&b'/') => {
            return Tz::Keep;
        }
        _ => return Tz::Remove,
    };
    if fs::read(localtime).is_ok_and(|system| system == zone) {
        return Tz::Remove;
    }
    posix_rule(&zone).map_or(Tz::Remove, Tz::Set)
}

/// The rule a zone file of version 2 or later ends with, between its last two newlines, for times
/// after its table (RFC 8536): `JST-9`, `CET-1CEST,M3.5.0,M10.5.0/3`.
fn posix_rule(zone: &[u8]) -> Option<OsString> {
    if !zone.starts_with(b"TZif") || zone.get(4).is_none_or(|version| *version < b'2') {
        return None;
    }
    let body = zone.strip_suffix(b"\n")?;
    let start = body.iter().rposition(|b| *b == b'\n')? + 1;
    let rule = &body[start..];
    (!rule.is_empty() && rule.iter().all(u8::is_ascii_graphic))
        .then(|| OsString::from_vec(rule.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(entries: &[(&str, &str)]) -> OsString {
        let mut bytes = Vec::new();
        for (name, value) in entries {
            bytes.extend_from_slice(format!("{name}={value}").as_bytes());
            bytes.push(0);
        }
        bytes
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            .into()
    }

    fn vars(entries: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        entries
            .iter()
            .map(|(n, v)| (OsString::from(n), OsString::from(v)))
            .collect()
    }

    #[test]
    fn children_start_from_the_environment_ya_line_was_launched_with() {
        let before = [("PATH", "/usr/bin"), ("LANG", "C.UTF-8"), ("EMPTY", "")];
        let own = vars(&[
            ("PATH", "/tmp/.mount_ya-line/usr/bin:/usr/bin"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_ya-line/usr/lib"),
            (LAUNCH_ENVIRONMENT, encode(&before).to_str().unwrap()),
        ]);
        assert_eq!(launch_environment_of(own.into_iter()), vars(&before));
    }

    #[test]
    fn what_is_encoded_is_read_back_as_it_was() {
        let entries = vars(&[
            ("PATH", "/usr/bin"),
            ("A", "b=c"),
            ("EMPTY", ""),
            ("U", "日本"),
        ]);
        let passed = vars(&[(LAUNCH_ENVIRONMENT, &super::encode(&entries))]);
        assert_eq!(launch_environment_of(passed.into_iter()), entries);
        // The format is the one the tests write by hand.
        assert_eq!(
            super::encode(&vars(&[("A", "b")])),
            encode(&[("A", "b")]).to_str().unwrap()
        );
    }

    #[test]
    fn a_long_environment_is_passed_on_in_parts_and_read_back_whole() {
        let long = "x".repeat(200 * 1024);
        let entries = vars(&[("PATH", "/usr/bin"), ("LONG", &long)]);
        let mut command = Command::new("true");
        pass_launch_environment(&mut command, &super::encode(&entries));
        let passed: Vec<(OsString, OsString)> = command
            .get_envs()
            .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
            .collect();
        let names: Vec<&OsStr> = passed.iter().map(|(name, _)| name.as_os_str()).collect();
        assert_eq!(
            names,
            [
                "YA_LINE_LAUNCH_ENVIRONMENT",
                "YA_LINE_LAUNCH_ENVIRONMENT_1",
                "YA_LINE_LAUNCH_ENVIRONMENT_2",
                "YA_LINE_LAUNCH_ENVIRONMENT_3",
                "YA_LINE_LAUNCH_ENVIRONMENT_4",
                "YA_LINE_LAUNCH_ENVIRONMENT_5",
                "YA_LINE_LAUNCH_ENVIRONMENT_6",
            ]
        );
        assert!(passed.iter().all(|(_, value)| value.len() <= PART));
        assert_eq!(launch_environment_of(passed.into_iter()), entries);
    }

    #[test]
    fn the_parts_reach_no_child() {
        assert!(is_launch_environment(OsStr::new(
            "YA_LINE_LAUNCH_ENVIRONMENT"
        )));
        assert!(is_launch_environment(OsStr::new(
            "YA_LINE_LAUNCH_ENVIRONMENT_12"
        )));
        assert!(!is_launch_environment(OsStr::new(
            "YA_LINE_LAUNCH_ENVIRONMENT_"
        )));
        assert!(!is_launch_environment(OsStr::new(
            "YA_LINE_LAUNCH_ENVIRONMENTS"
        )));
        let own = vars(&[
            ("HOME", "/home/someone"),
            ("YA_LINE_LAUNCH_ENVIRONMENT_1", "00"),
        ]);
        assert_eq!(
            launch_environment_of(own.into_iter()),
            vars(&[("HOME", "/home/someone")])
        );
    }

    #[test]
    fn without_a_passed_environment_children_start_from_ya_lines_own() {
        let own = vars(&[("PATH", "/usr/bin"), ("HOME", "/home/someone")]);
        assert_eq!(launch_environment_of(own.clone().into_iter()), own);
    }

    #[test]
    fn a_passed_environment_that_cannot_be_read_counts_as_not_set_and_reaches_no_child() {
        for bad in ["zz", "414", "41", "3d3100"] {
            let own = vars(&[("PATH", "/usr/bin"), (LAUNCH_ENVIRONMENT, bad)]);
            assert_eq!(
                launch_environment_of(own.into_iter()),
                vars(&[("PATH", "/usr/bin")]),
                "{bad}"
            );
        }
        // An empty one too.
        let own = vars(&[("PATH", "/usr/bin"), (LAUNCH_ENVIRONMENT, "")]);
        assert_eq!(
            launch_environment_of(own.into_iter()),
            vars(&[("PATH", "/usr/bin")])
        );
        // A value with `=` in it, and the variable itself passed inside, which is dropped.
        let inner = encode(&[("A", "b=c"), (LAUNCH_ENVIRONMENT, "00")]);
        let own = vars(&[(LAUNCH_ENVIRONMENT, inner.to_str().unwrap())]);
        assert_eq!(
            launch_environment_of(own.into_iter()),
            vars(&[("A", "b=c")])
        );
    }

    #[test]
    fn a_command_carries_the_launch_environment_and_the_extra_variables() {
        let command = command("true", [("YA_LINE_TEST_EXTRA", "1")]);
        let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("YA_LINE_TEST_EXTRA"), Some(OsStr::new("1")))));
        let path = std::env::var_os("PATH").unwrap();
        assert!(envs.contains(&(OsStr::new("PATH"), Some(path.as_os_str()))));
    }

    #[test]
    fn wine_keeps_its_caches_in_the_environment_unless_the_user_placed_the_shader_caches() {
        let prefix = Path::new("/data/environments/default/prefix");
        let cache: OsString = "/data/environments/default/cache".into();
        let got = wine_variables_with(prefix, "", &vars(&[("HOME", "/home/someone")]));
        assert!(got.contains(&("XDG_CACHE_HOME", cache.clone())), "{got:?}");
        assert!(got.contains(&(NVIDIA_CACHE, cache.clone())), "{got:?}");
        assert!(
            !got.iter().any(|(n, _)| *n == "MESA_SHADER_CACHE_DIR"),
            "{got:?}"
        );
        // A cache the user placed for every program stays there: Mesa's, which the launch
        // environment passes on, and NVIDIA's.
        for placed in ["MESA_SHADER_CACHE_DIR", NVIDIA_CACHE] {
            let got = wine_variables_with(prefix, "", &vars(&[(placed, "/elsewhere")]));
            assert!(got.contains(&("XDG_CACHE_HOME", cache.clone())), "{got:?}");
            assert!(!got.iter().any(|(n, _)| *n == placed), "{placed}: {got:?}");
        }
        let mesa_placed = wine_variables_with(
            prefix,
            "",
            &vars(&[("MESA_SHADER_CACHE_DIR", "/elsewhere")]),
        );
        assert!(
            mesa_placed.contains(&(NVIDIA_CACHE, cache)),
            "{mesa_placed:?}"
        );
    }

    #[test]
    fn a_zone_that_is_the_systems_is_left_out_another_becomes_its_rule_a_rule_stays() {
        let dir = std::env::temp_dir().join(format!("ya-line-tz-{}", std::process::id()));
        fs::create_dir_all(dir.join("zoneinfo/Asia")).unwrap();
        // Zone files as far as `wine_tz` reads them: the magic, a version, a table, the rule.
        let zone = |rule: &str| format!("TZif2\0\0table\n{rule}\n").into_bytes();
        fs::write(dir.join("zoneinfo/Asia/Taipei"), zone("CST-8")).unwrap();
        fs::write(dir.join("zoneinfo/Asia/Tokyo"), zone("JST-9")).unwrap();
        fs::write(dir.join("zoneinfo/Japan"), zone("JST-9")).unwrap();
        fs::write(dir.join("zoneinfo/Old"), b"TZif\0\0table only").unwrap();
        fs::write(dir.join("zoneinfo/zone.tab"), b"# not a zone\n").unwrap();
        fs::write(dir.join("localtime"), zone("CST-8")).unwrap();
        let zoneinfo = dir.join("zoneinfo");
        let localtime = dir.join("localtime");
        let tz = |value: &str| wine_tz(Some(OsStr::new(value)), &zoneinfo, &localtime);
        assert_eq!(wine_tz(None, &zoneinfo, &localtime), Tz::Keep);
        // The system's zone, however it is named.
        assert_eq!(tz("Asia/Taipei"), Tz::Remove);
        assert_eq!(tz(":Asia/Taipei"), Tz::Remove);
        let absolute = zoneinfo.join("Asia/Taipei");
        assert_eq!(tz(absolute.to_str().unwrap()), Tz::Remove);
        // Another zone: its rule, a name with no slash among them.
        assert_eq!(tz("Asia/Tokyo"), Tz::Set("JST-9".into()));
        assert_eq!(tz("Japan"), Tz::Set("JST-9".into()));
        // A rule stays, and so does an empty value.
        assert_eq!(tz("CST-8"), Tz::Keep);
        assert_eq!(tz("EST5EDT"), Tz::Keep);
        assert_eq!(tz(""), Tz::Keep);
        // A file there that is no zone does not make its name one.
        assert_eq!(tz("zone.tab"), Tz::Keep);
        // `:` alone is the system's zone, which Wine follows by itself.
        assert_eq!(tz(":"), Tz::Remove);
        // A zone that is not there, or whose file has no rule: Wine follows the system's zone.
        assert_eq!(tz("Asia/Nowhere"), Tz::Remove);
        assert_eq!(tz(":Nowhere"), Tz::Remove);
        assert_eq!(tz("Old"), Tz::Remove);
        // Without a system zone to compare, a zone becomes its rule.
        assert_eq!(
            wine_tz(
                Some(OsStr::new("Asia/Taipei")),
                &zoneinfo,
                &dir.join("none")
            ),
            Tz::Set("CST-8".into())
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_zone_files_rule_is_its_last_line_from_version_2_on() {
        assert_eq!(
            posix_rule(b"TZif2\0table\nCET-1CEST,M3.5.0,M10.5.0/3\n"),
            Some("CET-1CEST,M3.5.0,M10.5.0/3".into())
        );
        assert_eq!(
            posix_rule(b"TZif3\0table\n<+08>-8\n"),
            Some("<+08>-8".into())
        );
        assert_eq!(
            posix_rule(b"TZif\0\0table\nJST-9\n"),
            None,
            "version 1 has none"
        );
        assert_eq!(posix_rule(b"TZif2\0table\n\n"), None);
        assert_eq!(posix_rule(b"TZif2\0table\nJST-9"), None);
        assert_eq!(posix_rule(b"TZif2\0table\nJ S T\n"), None);
        assert_eq!(posix_rule(b"not a zone\nJST-9\n"), None);
    }

    #[test]
    fn wine_gets_its_prefix_and_no_menu_builder() {
        let vars = wine_variables(Path::new("/data/environments/default/prefix"), "");
        assert!(vars.contains(&("WINEPREFIX", "/data/environments/default/prefix".into())));
        assert!(vars.contains(&("WINEDLLOVERRIDES", "winemenubuilder.exe=d".into())));
        let more = wine_variables(Path::new("/p"), "mscoree,mshtml=");
        assert!(more.contains(&(
            "WINEDLLOVERRIDES",
            "mscoree,mshtml=;winemenubuilder.exe=d".into()
        )));
    }

    #[test]
    fn every_wine_process_of_a_prefix_runs_as_the_same_windows_user() {
        let vars = wine_variables(Path::new("/p"), "");
        assert!(vars.contains(&("USER", WINDOWS_USER.into())));
        assert!(vars.contains(&("LOGNAME", WINDOWS_USER.into())));
        // Whoever starts it, the command names the same user: Wine names the profile after it.
        let command = wine_command("wine", Path::new("/p"), &Locale::Launch, "");
        let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        for name in ["USER", "LOGNAME"] {
            assert!(
                envs.contains(&(OsStr::new(name), Some(OsStr::new(WINDOWS_USER)))),
                "{name}"
            );
        }
    }

    #[test]
    fn every_wine_process_of_a_prefix_runs_in_the_environments_locale_and_nothing_overrides_it() {
        let launch = vars(&[
            ("PATH", "/usr/bin"),
            ("LANG", "de_DE.UTF-8"),
            ("LC_TIME", "en_GB.UTF-8"),
            ("LC_MESSAGES", "fr_FR.UTF-8"),
            ("LANGUAGE", "de:en"),
            ("LOCPATH", "/theirs"),
        ]);
        let in_locale = |locale: &Locale| {
            let mut command = command_in("wine", &launch, [("WINEPREFIX", "/p")]);
            set_locale(&mut command, locale);
            command
                .get_envs()
                .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
                .collect::<Vec<(OsString, OsString)>>()
        };
        // A locale ya-line compiled: LANG and LC_ALL name it, its LOCPATH replaces the launch
        // environment's, and no other variable of the C library's locale, nor gettext's list of
        // languages, is passed.
        let compiled = in_locale(&Locale::Named {
            name: "ja_JP.UTF-8".into(),
            locpath: Some("/data/locales:/theirs".into()),
        });
        assert_eq!(
            compiled,
            vars(&[
                ("LANG", "ja_JP.UTF-8"),
                ("LC_ALL", "ja_JP.UTF-8"),
                ("LOCPATH", "/data/locales:/theirs"),
                ("PATH", "/usr/bin"),
                ("WINEPREFIX", "/p"),
            ])
        );
        // One the Host has: the launch environment's LOCPATH stays, where the C library found it.
        let hosts = in_locale(&Locale::Named {
            name: "zh_TW.UTF-8".into(),
            locpath: None,
        });
        assert!(hosts.contains(&(OsString::from("LOCPATH"), OsString::from("/theirs"))));
        assert!(hosts.contains(&(OsString::from("LC_ALL"), OsString::from("zh_TW.UTF-8"))));
        // The setting's system: the launch environment's, as it is.
        let mut launched = in_locale(&Locale::Launch);
        launched.retain(|(name, _)| name != "WINEPREFIX");
        let mut expected = launch.clone();
        expected.sort();
        assert_eq!(launched, expected);
        // Every command for a Wine program of a Prefix gets it.
        let command = wine_command(
            "wine",
            Path::new("/p"),
            &Locale::Named {
                name: "ko_KR.UTF-8".into(),
                locpath: None,
            },
            "",
        );
        let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        for name in ["LANG", "LC_ALL"] {
            assert!(
                envs.contains(&(OsStr::new(name), Some(OsStr::new("ko_KR.UTF-8")))),
                "{name}"
            );
        }
        for name in LOCALE_VARIABLES
            .iter()
            .filter(|name| !matches!(**name, "LANG" | "LC_ALL"))
        {
            assert!(
                !envs
                    .iter()
                    .any(|(n, v)| *n == OsStr::new(name) && v.is_some()),
                "{name}"
            );
        }
    }

    #[test]
    fn wine_gets_ya_lines_font_configuration_once_provisioning_wrote_it() {
        let dir = tempfile::tempdir().expect("a directory");
        let prefix = dir.path().join("prefix");
        let has_scope =
            |vars: &[(&'static str, OsString)]| vars.iter().any(|(n, _)| *n == "FONTCONFIG_FILE");
        assert!(!has_scope(&wine_variables(&prefix, "")));
        std::fs::write(dir.path().join("fonts.conf"), "<fontconfig/>").expect("the file");
        let vars = wine_variables(&prefix, "");
        assert!(vars.contains(&("FONTCONFIG_FILE", dir.path().join("fonts.conf").into())));
        // A Prefix still being made, beside the Prefix, gets it too.
        assert!(has_scope(&wine_variables(
            &dir.path().join("prefix.partial-1"),
            ""
        )));
    }

    #[test]
    fn wine_does_not_inherit_variables_that_pick_other_wine_files() {
        let in_prefix = wine_command("wine", Path::new("/p"), &Locale::Launch, "");
        let tool = wine_tool_command("wine", [("WINEDEBUG", "-all")]);
        for command in [&in_prefix, &tool] {
            let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
            for name in NOT_PASSED_TO_WINE {
                // Whatever the launch environment holds, the command does not pass it.
                assert!(
                    !envs
                        .iter()
                        .any(|(k, v)| *k == OsStr::new(name) && v.is_some()),
                    "{name}"
                );
            }
        }
        let envs: Vec<(&OsStr, Option<&OsStr>)> = in_prefix.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("WINEPREFIX"), Some(OsStr::new("/p")))));
    }
}
