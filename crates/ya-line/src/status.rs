//! `ya-line status`: the current truth about an Environment and its Session.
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
use crate::paths::Paths;
use crate::procs;
use crate::profile::Profile;
use crate::records::{Record, kind};
use crate::registry::Hive;
use crate::runtime;
use crate::session::{self, Windows};
use crate::x11::Display;

/// The overall states, as the `state` key reports them.
pub mod state {
    /// No application is installed in the Environment.
    pub const NOT_INSTALLED: &str = "not-installed";
    /// Installed, and no Session runs.
    pub const STOPPED: &str = "stopped";
    /// A Session runs.
    pub const RUNNING: &str = "running";
    /// A Provisioning runs; the Prefix's programs are its own, not a Session.
    pub const PROVISIONING: &str = "provisioning";
    /// No Session runs, and whether the application is installed cannot be told: there is a
    /// Prefix, but the configuration that names its App profile cannot be read.
    pub const UNKNOWN: &str = "unknown";
    /// Every state.
    pub const ALL: [&str; 5] = [NOT_INSTALLED, STOPPED, RUNNING, PROVISIONING, UNKNOWN];
}

/// Where the application's tray icon shows, as the `tray` key reports it (ADR 0007).
pub mod tray {
    use crate::x11::TrayOwner;

    /// In an XEmbed tray of the Host's, where Wine docks it.
    pub const XEMBED: &str = "xembed";
    /// At a StatusNotifierItem host, where the Tray bridge presents it.
    pub const STATUSNOTIFIER: &str = "statusnotifier";
    /// Nowhere: the desktop has neither, or a StatusNotifierItem host only and the Tray bridge is
    /// switched off.
    pub const NONE: &str = "none";
    /// It cannot be told: the X display or the session bus could not be asked.
    pub const UNKNOWN: &str = "unknown";
    /// Every value.
    pub const ALL: [&str; 4] = [XEMBED, STATUSNOTIFIER, NONE, UNKNOWN];

    /// The value for who holds the XEmbed tray selection, `None` when the display could not be
    /// asked, and whether the Tray bridge presents the icon at a StatusNotifierItem host, `None`
    /// when that could not be told.
    pub fn of(owner: Option<TrayOwner>, presented: Option<bool>) -> &'static str {
        match (owner, presented) {
            (Some(TrayOwner::Host), _) => XEMBED,
            (_, Some(true)) => STATUSNOTIFIER,
            (Some(_), Some(false)) => NONE,
            _ => UNKNOWN,
        }
    }
}

/// Whether Native notifications can show, as the `notifications` key reports it: whether a
/// notification service serves the session bus, running or started on demand.
pub mod notifications {
    use crate::bus::Served;

    /// A notification service runs, or the bus starts one when it is called.
    pub const SERVICE: &str = "service";
    /// Nothing serves notifications.
    pub const NONE: &str = "none";
    /// It cannot be told: the session bus could not be asked.
    pub const UNKNOWN: &str = "unknown";
    /// Every value.
    pub const ALL: [&str; 3] = [SERVICE, NONE, UNKNOWN];

    /// The value for how the notification service's name is served, `None` when that could not
    /// be told.
    pub fn of(served: Option<Served>) -> &'static str {
        match served {
            Some(Served::Owned | Served::OnDemand) => SERVICE,
            Some(Served::Not) => NONE,
            None => UNKNOWN,
        }
    }
}

/// The Unread indicator, as the `unread` key reports it: a yes or no, never a count, told by the
/// App profile's tray rules from the application's tray icon while the Tray bridge holds it
/// (ADR 0006, ADR 0007).
pub mod unread {
    use crate::profile::Unread;

    /// Something is unread.
    pub const YES: &str = "yes";
    /// Nothing is unread.
    pub const NO: &str = "no";
    /// It cannot be told: no Session, the icon not observed, or a picture no rule knows.
    pub const UNKNOWN: &str = "unknown";
    /// Every value.
    pub const ALL: [&str; 3] = [YES, NO, UNKNOWN];

    /// The value for what each icon observed says, `None` for a picture no rule knows: yes when
    /// one says so, no when every one says so, and unknown otherwise, also with no icon at all.
    pub fn of(icons: impl IntoIterator<Item = Option<Unread>>) -> &'static str {
        let mut all_no = None;
        for unread in icons {
            match unread {
                Some(Unread::Yes) => return YES,
                Some(Unread::No) => all_no = Some(all_no.unwrap_or(true)),
                Some(Unread::Unknown) | None => all_no = Some(false),
            }
        }
        if all_no == Some(true) { NO } else { UNKNOWN }
    }
}

/// What the Compatibility list says of the installed application's version, as the
/// `application.compatibility` key reports it: the list's statuses, `unknown` when the version
/// cannot be read, or nothing while the application is not installed.
pub mod compatibility {
    /// The version cannot be read, or the configuration that names the App profile.
    pub const UNKNOWN: &str = "unknown";
    /// Every value but none: the list's statuses, and unknown.
    pub const ALL: [&str; 4] = ["works", "broken", "untested", UNKNOWN];
}

/// What a status stream remembers between looks, so it neither runs Wine nor reads the registry
/// each time it looks: the Runtime's version by its loader's identity, the user hive by its
/// file's, and the Compatibility list in use by the fetched copy's; and the connections to the X
/// display and the session bus through which it asks after the tray.
#[derive(Debug, Default)]
pub struct Probe {
    runtime: runtime::Probe,
    hive: Option<(Identity, Hive)>,
    list: Option<(Option<Identity>, crate::compatibility::InUse)>,
    display: Option<Display>,
    bus: Option<zbus::blocking::Connection>,
    /// The `notifications` key's value, and when it was told: it is asked again only after
    /// [`NOTIFICATIONS_AGAIN`], since a Supervisor looks four times a second.
    notifications: Option<(std::time::Instant, &'static str)>,
}

/// How long the `notifications` key's value is kept before the session bus is asked again.
const NOTIFICATIONS_AGAIN: Duration = Duration::from_secs(2);

type Identity = (u64, u64, i64, i64, u64);

/// What tells a file apart from what was there before: its device, inode, change of content and
/// length. `None` when there is no file.
fn identity(path: &Path) -> Option<Identity> {
    let meta = fs::metadata(path).ok()?;
    Some((
        meta.dev(),
        meta.ino(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.len(),
    ))
}

impl Probe {
    /// The Compatibility list in use, read again only when the fetched copy has changed.
    fn list(&mut self, paths: &Paths) -> &crate::compatibility::InUse {
        let now = identity(&crate::compatibility::kept_path(paths));
        if self.list.as_ref().is_none_or(|(known, _)| *known != now) {
            self.list = Some((now, crate::compatibility::in_use(paths)));
        }
        &self.list.as_ref().expect("read just now").1
    }

    fn user_hive(&mut self, path: &Path) -> Option<&Hive> {
        let identity = identity(path)?;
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

    /// The `tray` key's value as a command without a Supervisor tells it: from the display, and
    /// with the Tray bridge switched on (`bridge`), from the session bus. A connection that fails
    /// is made anew at the next look.
    fn tray(&mut self, bridge: bool) -> &'static str {
        if self.display.is_none() {
            self.display = within(Display::open);
        }
        let owner = self.display.as_ref().map(Display::tray_owner);
        if matches!(owner, Some(Err(_))) {
            self.display = None;
        }
        let presented = if bridge {
            if self.bus.is_none() {
                self.bus = within(crate::tray::session_bus);
            }
            let host = self.bus.as_ref().map(crate::tray::host_registered);
            if matches!(host, Some(Err(_))) {
                self.bus = None;
            }
            host.and_then(Result::ok)
        } else {
            Some(false)
        };
        tray::of(owner.and_then(Result::ok), presented)
    }

    /// The `notifications` key's value: from the session bus, asked at most once in
    /// [`NOTIFICATIONS_AGAIN`]. A connection that fails is made anew at the next look.
    fn notifications(&mut self) -> &'static str {
        if let Some((told, value)) = self.notifications
            && told.elapsed() < NOTIFICATIONS_AGAIN
        {
            return value;
        }
        if self.bus.is_none() {
            self.bus = within(crate::tray::session_bus);
        }
        let served = self
            .bus
            .as_ref()
            .map(|bus| crate::bus::served(bus, crate::notify::NAME));
        if matches!(served, Some(Err(_))) {
            self.bus = None;
        }
        let value = notifications::of(served.and_then(Result::ok));
        self.notifications = Some((std::time::Instant::now(), value));
        value
    }
}

/// How long a status may wait for a connection to the X display or the session bus.
const CONNECT_LIMIT: Duration = Duration::from_secs(2);

/// What `connect` gives, unless it fails or takes longer than [`CONNECT_LIMIT`]: a display or bus
/// that does not answer must not hold a status up. One that answers too late is left to its
/// thread.
fn within<T: Send + 'static>(connect: fn() -> Result<T, String>) -> Option<T> {
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = answer.send(connect());
    });
    answered.recv_timeout(CONNECT_LIMIT).ok()?.ok()
}

/// What is known of the Session when a status record is built: the Supervisor knows it; a command
/// without one looks for itself ([`look`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionView {
    /// How many processes the Session has.
    pub members: usize,
    /// The application's mapped windows by class; `None` when they could not be counted.
    pub windows: Option<Windows>,
    /// Whether a Supervisor looks after the Environment.
    pub supervisor: bool,
    /// The version of the Supervisor that looks after it, when that is known: the Supervisor
    /// knows its own; a command without its answer cannot tell.
    pub supervisor_version: Option<&'static str>,
    /// Where the application's tray icon shows ([`tray`]), when the Supervisor tells it from its
    /// Tray bridge; a command without a Supervisor asks for itself.
    pub tray: Option<&'static str>,
    /// The Unread indicator ([`unread`]), which only the Supervisor can tell, from its Tray
    /// bridge; unknown without one.
    pub unread: Option<&'static str>,
    /// Whether a notification service serves the session bus ([`notifications`]), when the
    /// Supervisor tells it from a thread of its own; a command without a Supervisor asks itself.
    pub notifications: Option<&'static str>,
    /// The installed application's version as the Supervisor read it as the Session started or
    /// ended, `Some(None)` when it could not; `None` when no Supervisor tells it, and the version
    /// is read from the registry the wine server last wrote.
    pub version: Option<Option<String>>,
}

/// The Session as a command without a Supervisor sees it: from the process table and, while it
/// has processes, the X display.
pub fn look(paths: &Paths, name: &str) -> SessionView {
    let environment = Environment::new(paths, name);
    let supervisor = session::supervised(paths, name);
    let members = procs::members(&environment.prefix());
    let windows = if members.is_empty() {
        Some(Windows::default())
    } else {
        Config::load(paths).ok().and_then(|config| {
            let display = Display::open().ok()?;
            Windows::count(&display, &members, &environment.profile(&config)).ok()
        })
    };
    SessionView {
        members: members.len(),
        windows,
        supervisor,
        supervisor_version: None,
        tray: None,
        unread: None,
        notifications: None,
        version: None,
    }
}

/// Builds the status record of one Environment and the Runtime it would run on, looking at the
/// Session itself.
pub fn snapshot(paths: &Paths, name: &str, probe: &mut Probe) -> Record {
    snapshot_with(paths, name, probe, &look(paths, name))
}

/// Builds the status record of one Environment and the Runtime it would run on, with what is
/// known of its Session.
pub fn snapshot_with(paths: &Paths, name: &str, probe: &mut Probe, view: &SessionView) -> Record {
    let environment = Environment::new(paths, name);
    let config = Config::load(paths).ok();
    let profile = config.as_ref().map(|config| environment.profile(config));
    let tray = view.tray.unwrap_or_else(|| {
        let bridge = config
            .as_ref()
            .is_none_or(|config| config.value(crate::tray::SETTING) == "true");
        probe.tray(bridge)
    });
    // Without a Prefix nothing is installed, whatever the configuration says.
    let installed = if environment.prefix().is_dir() {
        profile.as_ref().map(|p| environment.entry(p).is_some())
    } else {
        Some(false)
    };
    let runs = view.members > 0;
    let session = if runs { "running" } else { "stopped" };
    let provisioning = !runs && environment.provisioning();
    let state = match (runs, installed) {
        _ if provisioning => state::PROVISIONING,
        (true, _) => state::RUNNING,
        (false, Some(true)) => state::STOPPED,
        (false, Some(false)) => state::NOT_INSTALLED,
        (false, None) => state::UNKNOWN,
    };
    // The Supervisor tells the version it read as the Session started or ended; without one,
    // it is read from the registry as the wine server last wrote it.
    let version = if installed != Some(true) {
        None
    } else if let Some(told) = &view.version {
        told.clone()
    } else {
        profile
            .as_ref()
            .and_then(|profile| probe.version(&environment, profile))
    };
    let sha256 = if installed == Some(true) {
        crate::provision::installed_sha256(&environment)
    } else {
        None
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
        .field(
            "supervisor",
            if view.supervisor { "running" } else { "none" },
        )
        .field(
            "supervisor.version",
            view.supervisor_version.unwrap_or_default(),
        )
        .field("processes", view.members.to_string());
    for (class, count) in [
        ("windows.main", view.windows.map(|w| w.main)),
        ("windows.popup", view.windows.map(|w| w.popup)),
        ("windows.shadow", view.windows.map(|w| w.shadow)),
        ("windows.other", view.windows.map(|w| w.other)),
    ] {
        record = record.field(class, count.map_or("unknown".to_owned(), |n| n.to_string()));
    }
    record = record
        .field("tray", tray)
        .field("unread", view.unread.unwrap_or(unread::UNKNOWN))
        .field(
            "notifications",
            view.notifications.unwrap_or_else(|| probe.notifications()),
        );
    // The installed version as the Compatibility list in use judges it with the selected
    // Runtime; nothing while nothing is installed.
    let list = probe.list(paths);
    let (judged, advisory) = match (&profile, installed, &version) {
        (_, Some(false), _) => ("", ""),
        (Some(profile), Some(true), Some(version)) => {
            let verdict = list.list.verdict(
                &profile.id,
                version,
                field("runtime.id").unwrap_or_default(),
            );
            (
                verdict.status.name(),
                verdict.advisory.map_or("", |a| a.name()),
            )
        }
        _ => (compatibility::UNKNOWN, ""),
    };
    // The newest release the last look on the release page found.
    let newest = crate::update::newest(paths).map(|v| v.to_string());
    record = record
        .field("stamp", stamp)
        .field(
            "application.profile",
            profile.as_ref().map_or("", |p| p.id.as_str()),
        )
        .field("application.version", version.unwrap_or_default())
        .field("application.sha256", sha256.unwrap_or_default())
        .field("application.compatibility", judged)
        .field("application.advisory", advisory)
        .field("ya-line.newest", newest.unwrap_or_default())
        .field(
            "notice",
            match &config {
                Some(config) if crate::notice::acknowledged(config) => "yes",
                Some(_) => "no",
                None => "unknown",
            },
        );
    for (key, value) in runtime {
        record = record.field(key, value);
    }
    record
}

/// How often `ya-line status --watch` looks again.
pub const WATCH_INTERVAL: Duration = Duration::from_millis(500);

#[cfg(test)]
mod tests {
    use super::unread;
    use crate::profile::Unread;

    #[test]
    fn the_unread_indicator_is_yes_when_one_icon_says_so_and_no_only_when_all_do() {
        assert_eq!(unread::of(std::iter::empty()), unread::UNKNOWN);
        assert_eq!(unread::of([Some(Unread::No)]), unread::NO);
        assert_eq!(unread::of([Some(Unread::Yes)]), unread::YES);
        assert_eq!(unread::of([Some(Unread::No), Some(Unread::No)]), unread::NO);
        // A picture no rule knows, or a state that says nothing either way, tells nothing.
        assert_eq!(unread::of([None]), unread::UNKNOWN);
        assert_eq!(unread::of([Some(Unread::Unknown)]), unread::UNKNOWN);
        assert_eq!(unread::of([Some(Unread::No), None]), unread::UNKNOWN);
        // Something unread is unread whatever another icon shows.
        assert_eq!(unread::of([None, Some(Unread::Yes)]), unread::YES);
        assert_eq!(
            unread::of([Some(Unread::No), Some(Unread::Yes)]),
            unread::YES
        );
    }
}
