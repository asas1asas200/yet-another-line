//! The environment of every child process, Wine and Host programs alike, is built here and
//! nowhere else (spec, Session and Supervisor): it starts from the environment yal was launched
//! with and adds an explicit list of variables. yal never changes its own environment. Whatever
//! changes it before yal runs, as an AppImage's start-up does, passes the environment as it was
//! before in [`LAUNCH_ENVIRONMENT`], and children start from that instead.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::{Command, Stdio};

/// The environment yal was launched with, when something changed it before yal ran: its
/// `NAME=value` entries, each ended by a NUL byte, written as lowercase hexadecimal. It reaches no
/// child itself.
pub const LAUNCH_ENVIRONMENT: &str = "YAL_LAUNCH_ENVIRONMENT";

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
    let passed = own
        .iter()
        .find(|(name, _)| name == LAUNCH_ENVIRONMENT)
        .and_then(|(_, value)| decode(value.as_bytes()));
    passed
        .unwrap_or(own)
        .into_iter()
        .filter(|(name, _)| name != LAUNCH_ENVIRONMENT)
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

/// Variables of the launch environment that would make Wine use files other than the Runtime's
/// own, or another architecture: Wine never gets them from the launch environment.
const NOT_PASSED_TO_WINE: &[&str] = &["WINEARCH", "WINELOADER", "WINESERVER", "WINEDLLPATH"];

/// The variables every Wine process of a Prefix gets: the Prefix, quiet debug output, and Wine's
/// menu builder off, so Wine writes no menu entries or file associations on the Host. `overrides`
/// are further DLL overrides (`name,name=` form), put before the menu builder's.
pub fn wine_variables(prefix: &Path, overrides: &str) -> Vec<(&'static str, OsString)> {
    let overrides = if overrides.is_empty() {
        "winemenubuilder.exe=d".to_owned()
    } else {
        format!("{overrides};winemenubuilder.exe=d")
    };
    vec![
        ("WINEPREFIX", prefix.as_os_str().to_owned()),
        ("WINEDEBUG", "-all".into()),
        ("WINEDLLOVERRIDES", overrides.into()),
    ]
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
