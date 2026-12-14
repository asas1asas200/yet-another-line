//! `yal status`: the current truth about an Environment and its Session.
//!
//! Every value is derived from what can be checked now: the Environment's files and the process
//! table. Nothing is read from a file a previous run left behind to describe itself.

use std::time::Duration;

use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::procs;
use crate::records::{Record, kind};
use crate::runtime::Probe;

/// The overall states, as the `state` key reports them.
pub mod state {
    /// No application is installed in the Environment.
    pub const NOT_INSTALLED: &str = "not-installed";
    /// Installed, and no Session runs.
    pub const STOPPED: &str = "stopped";
    /// A Session runs.
    pub const RUNNING: &str = "running";
}

/// Builds the status record of one Environment and the Runtime it would run on.
pub fn snapshot(paths: &Paths, environment: &str, probe: &mut Probe) -> Record {
    let dir = paths.environment(environment);
    let installed = dir.join("stamp.toml").is_file();
    let members = procs::members(&dir.join("prefix"));
    let session = if members.is_empty() {
        "stopped"
    } else {
        "running"
    };
    let state = if !members.is_empty() {
        state::RUNNING
    } else if installed {
        state::STOPPED
    } else {
        state::NOT_INSTALLED
    };
    let mut record = Record::new(kind::STATUS)
        .field("environment", environment)
        .field("state", state)
        .field("installed", if installed { "yes" } else { "no" })
        .field("session", session);
    for (key, value) in probe.fields(paths) {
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
