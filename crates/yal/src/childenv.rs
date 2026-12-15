//! The environment of every child process, Wine and Host programs alike, is built here and
//! nowhere else (spec, Session and Supervisor): it starts from the environment yal was launched
//! with and adds an explicit list of variables. yal never changes its own environment, so the
//! environment it was launched with is the one it has.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Stdio};

/// Variables that describe yal's own process and must not reach a child.
const NEVER_PASSED: &[&str] = &[];

/// The environment a child starts from.
pub fn launch_environment() -> Vec<(OsString, OsString)> {
    std::env::vars_os()
        .filter(|(name, _)| !NEVER_PASSED.iter().any(|n| OsStr::new(n) == name))
        .collect()
}

/// A command for `program` whose environment is the launch environment plus `extra`, with no
/// standard input.
pub fn command<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    extra: impl IntoIterator<Item = (K, V)>,
) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .envs(launch_environment())
        .envs(extra)
        .stdin(Stdio::null());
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
