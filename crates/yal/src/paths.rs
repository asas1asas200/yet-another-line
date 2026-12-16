//! Where yal keeps things on the Host.
//!
//! Configuration, data, cache, state (logs) and runtime (control socket and lock) follow the XDG
//! base directory specification, each in a `yal` directory of its own. Setting [`ROOT_VAR`] moves
//! all five under one directory; tests rely on it.

use std::path::{Path, PathBuf};

use crate::codes;
use crate::out::Failure;

/// The variable that relocates every yal location under one directory.
pub const ROOT_VAR: &str = "YAL_ROOT";

/// The name of yal's own directory inside each XDG base directory.
const APP_DIR: &str = "yal";

/// yal's locations on the Host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Holds the one configuration file.
    pub config: PathBuf,
    /// Holds Environments, Managed runtimes and the copy of `yal` that long-lived processes run.
    pub data: PathBuf,
    /// Holds downloads.
    pub cache: PathBuf,
    /// Holds logs.
    pub state: PathBuf,
    /// Holds the control sockets and the Supervisors' locks.
    pub runtime: PathBuf,
    /// The one directory every location lies under, when [`ROOT_VAR`] names one; `None` in the
    /// XDG layout, where each location is a directory of yal's own name.
    pub root: Option<PathBuf>,
}

impl Paths {
    /// The locations for the current process environment.
    pub fn from_env() -> Result<Self, Failure> {
        Self::from_lookup(|name| std::env::var_os(name).map(PathBuf::from))
    }

    /// The locations given a way to read environment variables.
    ///
    /// Relative XDG values are ignored, as the XDG specification says. A relative [`ROOT_VAR`] is
    /// an error instead, because ignoring it would silently write into the real home.
    pub fn from_lookup(var: impl Fn(&str) -> Option<PathBuf>) -> Result<Self, Failure> {
        if let Some(root) = var(ROOT_VAR).filter(|p| !p.as_os_str().is_empty()) {
            if !root.is_absolute() {
                return Err(Failure::new(
                    codes::PATHS_RELATIVE_ROOT,
                    format!("{ROOT_VAR}={}", root.display()),
                ));
            }
            return Ok(Self::under(&root));
        }
        let absolute = |name: &str| var(name).filter(|p| p.is_absolute());
        let home = absolute("HOME").ok_or_else(|| {
            Failure::new(
                codes::PATHS_NO_HOME,
                "HOME is unset or not an absolute path",
            )
        })?;
        let base = |name: &str, fallback: &str| {
            absolute(name)
                .unwrap_or_else(|| home.join(fallback))
                .join(APP_DIR)
        };
        let state = base("XDG_STATE_HOME", ".local/state");
        let runtime =
            absolute("XDG_RUNTIME_DIR").map_or_else(|| state.join("run"), |dir| dir.join(APP_DIR));
        Ok(Self {
            config: base("XDG_CONFIG_HOME", ".config"),
            data: base("XDG_DATA_HOME", ".local/share"),
            cache: base("XDG_CACHE_HOME", ".cache"),
            state,
            runtime,
            root: None,
        })
    }

    /// Every location under one root.
    pub fn under(root: &Path) -> Self {
        Self {
            config: root.join("config"),
            data: root.join("data"),
            cache: root.join("cache"),
            state: root.join("state"),
            runtime: root.join("run"),
            root: Some(root.to_owned()),
        }
    }

    /// The one configuration file.
    pub fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    /// The directory of the Environment with the given name.
    pub fn environment(&self, name: &str) -> PathBuf {
        self.data.join("environments").join(name)
    }

    /// The directory that holds the Managed runtimes.
    pub fn runtimes(&self) -> PathBuf {
        self.data.join("runtimes")
    }

    /// The directory for downloads.
    pub fn downloads(&self) -> PathBuf {
        self.cache.join("downloads")
    }

    /// The directory for logs.
    pub fn logs(&self) -> PathBuf {
        self.state.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn paths(vars: &[(&str, &str)]) -> Result<Paths, Failure> {
        let vars: HashMap<String, PathBuf> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), PathBuf::from(v)))
            .collect();
        Paths::from_lookup(|name| vars.get(name).cloned())
    }

    #[test]
    fn the_root_variable_moves_everything_under_it() {
        let p = paths(&[
            ("YAL_ROOT", "/r"),
            ("HOME", "/home/u"),
            ("XDG_CONFIG_HOME", "/c"),
        ])
        .unwrap();
        assert_eq!(p, Paths::under(Path::new("/r")));
        for dir in [&p.config, &p.data, &p.cache, &p.state, &p.runtime] {
            assert!(dir.starts_with("/r"));
        }
    }

    #[test]
    fn xdg_variables_are_followed() {
        let p = paths(&[
            ("HOME", "/home/u"),
            ("XDG_CONFIG_HOME", "/c"),
            ("XDG_DATA_HOME", "/d"),
            ("XDG_CACHE_HOME", "/k"),
            ("XDG_STATE_HOME", "/s"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
        ])
        .unwrap();
        assert_eq!(p.config, Path::new("/c/yal"));
        assert_eq!(p.data, Path::new("/d/yal"));
        assert_eq!(p.cache, Path::new("/k/yal"));
        assert_eq!(p.state, Path::new("/s/yal"));
        assert_eq!(p.runtime, Path::new("/run/user/1/yal"));
    }

    #[test]
    fn home_supplies_the_defaults() {
        let p = paths(&[("HOME", "/home/u")]).unwrap();
        assert_eq!(p.config, Path::new("/home/u/.config/yal"));
        assert_eq!(p.data, Path::new("/home/u/.local/share/yal"));
        assert_eq!(p.cache, Path::new("/home/u/.cache/yal"));
        assert_eq!(p.state, Path::new("/home/u/.local/state/yal"));
        assert_eq!(p.runtime, Path::new("/home/u/.local/state/yal/run"));
    }

    #[test]
    fn relative_xdg_values_are_ignored_as_the_specification_says() {
        let p = paths(&[("HOME", "/home/u"), ("XDG_DATA_HOME", "relative")]).unwrap();
        assert_eq!(p.data, Path::new("/home/u/.local/share/yal"));
    }

    #[test]
    fn a_relative_root_is_an_error_not_a_fallback() {
        let err = paths(&[("HOME", "/home/u"), ("YAL_ROOT", "rel")]).unwrap_err();
        assert_eq!(err.code, codes::PATHS_RELATIVE_ROOT);
    }

    #[test]
    fn an_empty_root_counts_as_unset() {
        let p = paths(&[("HOME", "/home/u"), ("YAL_ROOT", "")]).unwrap();
        assert_eq!(p.data, Path::new("/home/u/.local/share/yal"));
    }

    #[test]
    fn without_home_there_is_an_error_code() {
        assert_eq!(paths(&[]).unwrap_err().code, codes::PATHS_NO_HOME);
    }
}
