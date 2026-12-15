//! `yal status`: the current truth about an Environment and its Session.
//!
//! Every value is derived from what can be checked now: the Environment's files and the process
//! table. Nothing is read from a file a previous run left behind to describe itself; the stamp is
//! a record of which build provisioned the Environment, and is reported as such.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use crate::config::Config;
use crate::environment::{self, Environment, Selection, Stamp};
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::procs;
use crate::profile::Profile;
use crate::records::{Record, kind};
use crate::registry::Hive;
use crate::runtime;

/// The overall states, as the `state` key reports them.
pub mod state {
    /// No application is installed in the Environment.
    pub const NOT_INSTALLED: &str = "not-installed";
    /// Installed, and no Session runs.
    pub const STOPPED: &str = "stopped";
    /// A Session runs.
    pub const RUNNING: &str = "running";
    /// No Session runs, and whether the application is installed cannot be told: there is a
    /// Prefix, but the configuration that names its App profile cannot be read.
    pub const UNKNOWN: &str = "unknown";
}

/// What a status stream remembers between looks, so it neither runs Wine nor reads the registry
/// each time it looks: the Runtime's version by its loader's identity, and the user hive by its
/// file's.
#[derive(Debug, Default)]
pub struct Probe {
    runtime: runtime::Probe,
    hive: Option<(Identity, Hive)>,
}

type Identity = (u64, u64, i64, i64, u64);

impl Probe {
    fn user_hive(&mut self, path: &Path) -> Option<&Hive> {
        let meta = fs::metadata(path).ok()?;
        let identity = (
            meta.dev(),
            meta.ino(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.len(),
        );
        if self.hive.as_ref().map(|(known, _)| *known) != Some(identity) {
            let hive = Hive::read(path).ok()?;
            self.hive = Some((identity, hive));
        }
        self.hive.as_ref().map(|(_, hive)| hive)
    }

    fn version(&mut self, environment: &Environment, profile: &Profile) -> Option<String> {
        let hive = self.user_hive(&environment.prefix().join("user.reg"))?;
        environment::version_in(hive, profile)
    }
}

/// Builds the status record of one Environment and the Runtime it would run on.
pub fn snapshot(paths: &Paths, name: &str, probe: &mut Probe) -> Record {
    let environment = Environment::new(paths, name);
    let profile = Config::load(paths)
        .ok()
        .map(|config| environment.profile(&config));
    // Without a Prefix nothing is installed, whatever the configuration says.
    let installed = if environment.prefix().is_dir() {
        profile.as_ref().map(|p| environment.entry(p).is_some())
    } else {
        Some(false)
    };
    let members = procs::members(&environment.prefix());
    let session = if members.is_empty() {
        "stopped"
    } else {
        "running"
    };
    let state = match (members.is_empty(), installed) {
        (false, _) => state::RUNNING,
        (true, Some(true)) => state::STOPPED,
        (true, Some(false)) => state::NOT_INSTALLED,
        (true, None) => state::UNKNOWN,
    };
    let version = match (&profile, installed) {
        (Some(profile), Some(true)) => probe.version(&environment, profile),
        _ => None,
    };
    let runtime = probe.runtime.fields(paths);
    let field = |name: &str| {
        runtime
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    };
    // The stamp can be judged only against a Runtime that answers with its version.
    let selection = match (field("runtime.state"), field("runtime.id"), &profile) {
        (Some(runtime::state::READY), Some(id), Some(profile)) => Some(Selection {
            runtime: id,
            wine: field("runtime.version").unwrap_or_default(),
            profile: &profile.id,
        }),
        _ => None,
    };
    let stamp = Stamp::state(Stamp::read(&environment).as_ref(), selection);
    let mut record = Record::new(kind::STATUS)
        .field("environment", name)
        .field("state", state)
        .field(
            "installed",
            match installed {
                Some(true) => "yes",
                Some(false) => "no",
                None => "unknown",
            },
        )
        .field("session", session)
        .field("stamp", stamp)
        .field(
            "application.profile",
            profile.as_ref().map_or("", |p| p.id.as_str()),
        )
        .field("application.version", version.unwrap_or_default());
    for (key, value) in runtime {
        record = record.field(key, value);
    }
    record
}

/// `yal status`. A damaged configuration file cannot hide the state: only the keys that depend on
/// a setting become unknown.
pub fn run(paths: &Paths, environment: &str, out: &mut Out) -> Result<(), Failure> {
    out.record(&snapshot(paths, environment, &mut Probe::default()));
    Ok(())
}

/// How often `yal status --watch` looks again.
pub const WATCH_INTERVAL: Duration = Duration::from_millis(500);

/// `yal status --watch`: the status now, then a new status record each time it changes. It ends
/// when its reader goes away, which it notices within one interval even while nothing changes.
/// Like any watch, one whose output goes to a file or to `/dev/null` runs until it is stopped.
pub fn watch(paths: &Paths, environment: &str, out: &mut Out) -> Result<(), Failure> {
    let mut last: Option<Record> = None;
    let mut probe = Probe::default();
    loop {
        let now = snapshot(paths, environment, &mut probe);
        if last.as_ref() != Some(&now) {
            out.record(&now);
            last = Some(now);
        }
        if out.reader_gone() {
            return Ok(());
        }
        std::thread::sleep(WATCH_INTERVAL);
    }
}
