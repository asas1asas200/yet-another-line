//! The environment of every child process, Wine and Host programs alike, is built here and
//! nowhere else (spec, Session and Supervisor): it starts from the environment yal was launched
//! with and adds an explicit list of variables. yal never changes its own environment. Whatever
//! changes it before yal runs, as an AppImage's start-up does, passes the environment as it was
//! before in [`LAUNCH_ENVIRONMENT`], and children start from that instead. No child gets a file
//! descriptor yal inherited beyond its standard streams ([`withhold_inherited_descriptors`]).

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::environment::WINDOWS_USER;

/// The environment yal was launched with, when something changed it before yal ran: its
/// `NAME=value` entries, each ended by a NUL byte, written as lowercase hexadecimal. A long one is
/// split: this variable holds the first [`PART`] digits, and `YAL_LAUNCH_ENVIRONMENT_1`,
/// `YAL_LAUNCH_ENVIRONMENT_2` and on hold the rest in order, since Linux refuses to start a
/// program with one variable longer than 128 KiB. None of them reaches a child itself.
pub const LAUNCH_ENVIRONMENT: &str = "YAL_LAUNCH_ENVIRONMENT";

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

/// Withholds from every program yal starts the file descriptors yal inherited beyond its standard
/// streams: each is marked to close when a program starts, and yal itself keeps it while it runs.
/// An AppImage's runtime passes a pipe and the image's directory on to what it starts, and keeps
/// the image mounted while any process holds that pipe (docs/appimage.md). So a command started
/// from the image, which may outlive the window, keeps the image until it ends, while the
/// Supervisor, Wine and the Host's programs, which outlive the command, hold nothing of it. It
/// does nothing unless yal runs a single thread, so call it first.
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

/// The environment a child starts from: the one [`LAUNCH_ENVIRONMENT`] holds, else yal's own.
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
/// such as the Supervisor or the application, never keeps the directory yal was started in busy.
pub fn command<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    extra: impl IntoIterator<Item = (K, V)>,
) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .envs(launch_environment())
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
/// all of it (ticket 30), and yal's font configuration once Provisioning has written it, so that no
/// colour or bitmap-only font reaches Wine (docs/fonts.md). `overrides` are further DLL overrides
/// (`name,name=` form), put before the menu builder's.
pub fn wine_variables(prefix: &Path, overrides: &str) -> Vec<(&'static str, OsString)> {
    wine_variables_with(prefix, overrides, &launch_environment())
}

/// [`wine_variables`] for a process whose launch environment is `launch`. A shader cache the user
/// placed there for every program (`MESA_SHADER_CACHE_DIR`, [`NVIDIA_CACHE`]) stays where they
/// placed it: what is written there is theirs, and yal leaves it.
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
/// without the variables that would pick other Wine files, plus [`wine_variables`].
pub fn wine_command(program: impl AsRef<OsStr>, prefix: &Path, overrides: &str) -> Command {
    wine_tool_command(program, wine_variables(prefix, overrides))
}

/// A command for a Wine program that needs no Prefix, such as `wine --version`: the launch
/// environment without the variables that would pick other Wine files, plus `extra`.
pub fn wine_tool_command<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    extra: impl IntoIterator<Item = (K, V)>,
) -> Command {
    let mut command = command(program, extra);
    for name in NOT_PASSED_TO_WINE {
        command.env_remove(name);
    }
    command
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
    fn children_start_from_the_environment_yal_was_launched_with() {
        let before = [("PATH", "/usr/bin"), ("LANG", "C.UTF-8"), ("EMPTY", "")];
        let own = vars(&[
            ("PATH", "/tmp/.mount_yal/usr/bin:/usr/bin"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_yal/usr/lib"),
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
                "YAL_LAUNCH_ENVIRONMENT",
                "YAL_LAUNCH_ENVIRONMENT_1",
                "YAL_LAUNCH_ENVIRONMENT_2",
                "YAL_LAUNCH_ENVIRONMENT_3",
                "YAL_LAUNCH_ENVIRONMENT_4",
                "YAL_LAUNCH_ENVIRONMENT_5",
                "YAL_LAUNCH_ENVIRONMENT_6",
            ]
        );
        assert!(passed.iter().all(|(_, value)| value.len() <= PART));
        assert_eq!(launch_environment_of(passed.into_iter()), entries);
    }

    #[test]
    fn the_parts_reach_no_child() {
        assert!(is_launch_environment(OsStr::new("YAL_LAUNCH_ENVIRONMENT")));
        assert!(is_launch_environment(OsStr::new(
            "YAL_LAUNCH_ENVIRONMENT_12"
        )));
        assert!(!is_launch_environment(OsStr::new(
            "YAL_LAUNCH_ENVIRONMENT_"
        )));
        assert!(!is_launch_environment(OsStr::new(
            "YAL_LAUNCH_ENVIRONMENTS"
        )));
        let own = vars(&[
            ("HOME", "/home/someone"),
            ("YAL_LAUNCH_ENVIRONMENT_1", "00"),
        ]);
        assert_eq!(
            launch_environment_of(own.into_iter()),
            vars(&[("HOME", "/home/someone")])
        );
    }

    #[test]
    fn without_a_passed_environment_children_start_from_yals_own() {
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
        let command = command("true", [("YAL_TEST_EXTRA", "1")]);
        let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("YAL_TEST_EXTRA"), Some(OsStr::new("1")))));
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
        let command = wine_command("wine", Path::new("/p"), "");
        let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        for name in ["USER", "LOGNAME"] {
            assert!(
                envs.contains(&(OsStr::new(name), Some(OsStr::new(WINDOWS_USER)))),
                "{name}"
            );
        }
    }

    #[test]
    fn wine_gets_yals_font_configuration_once_provisioning_wrote_it() {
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
        let in_prefix = wine_command("wine", Path::new("/p"), "");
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
