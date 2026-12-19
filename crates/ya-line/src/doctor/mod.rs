//! Doctor: the registry of checks that tell whether the Host, the Environment and the
//! application are in a working state (`docs/doctor.md`).
//!
//! A check has a stable code from the registry of codes (`crate::codes`), whose message is its
//! finding when it fails and whose remedy says what to do then; a severity; and a function that
//! looks at the Host or the Environment without changing anything. `ya-line doctor` runs every
//! check and prints one `check` record for each finding. `ya-line provision` runs the blocker
//! checks first and stops at a blocker that failed, before any long download. Later tickets add
//! their checks to [`CHECKS`].

pub mod distro;
mod environment;
mod host;

pub use host::XWAYLAND;

use std::cell::OnceCell;
use std::time::Duration;

use crate::codes::{self, Code};
use crate::config::Config;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::provision;
use crate::records::Record;
use distro::{Family, Package};

/// How much a failed check matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// ya-line cannot install or run the application while it fails: Provisioning stops.
    Blocker,
    /// Something does not work while it fails, such as notifications.
    Warning,
    /// For the user's information.
    Info,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Blocker => "blocker",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// What a check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    /// The check could not tell, such as an output's place without an X display.
    Unknown,
    /// The check does not apply here, such as XWayland's outside a Wayland session.
    Skipped,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::Failed => "failed",
            Outcome::Unknown => "unknown",
            Outcome::Skipped => "skipped",
        }
    }
}

/// One finding of a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub outcome: Outcome,
    /// One line about what was found: what passed, or what is wrong in this case.
    pub text: String,
    /// Packages that put it right, when installing something does.
    pub packages: Vec<Package>,
    /// What the finding is about, when a check has several, such as `step=prefix`.
    pub about: Vec<(&'static str, String)>,
}

impl Finding {
    pub fn passed(text: impl Into<String>) -> Self {
        Self::new(Outcome::Passed, text)
    }

    pub fn failed(text: impl Into<String>) -> Self {
        Self::new(Outcome::Failed, text)
    }

    pub fn unknown(text: impl Into<String>) -> Self {
        Self::new(Outcome::Unknown, text)
    }

    pub fn skipped(text: impl Into<String>) -> Self {
        Self::new(Outcome::Skipped, text)
    }

    fn new(outcome: Outcome, text: impl Into<String>) -> Self {
        Self {
            outcome,
            text: text.into(),
            packages: Vec::new(),
            about: Vec::new(),
        }
    }

    pub fn with_packages(mut self, packages: Vec<Package>) -> Self {
        self.packages = packages;
        self
    }

    pub fn about(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.about.push((key, value.into()));
        self
    }
}

/// One check of the registry.
pub struct Check {
    /// Its code; the code's message is the finding when it fails, its remedy the remedy.
    pub code: Code,
    pub severity: Severity,
    /// What it looks at, for the documentation.
    pub about: &'static str,
    /// The packages its remedy can name, for the documentation.
    pub packages: &'static [Package],
    run: fn(&Context) -> Vec<Finding>,
}

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Check")
            .field("code", &self.code.id())
            .field("severity", &self.severity)
            .finish_non_exhaustive()
    }
}

/// What the checks look at, each part found once and shared.
pub struct Context<'a> {
    pub paths: &'a Paths,
    pub environment: &'a str,
    family: OnceCell<Option<Family>>,
    display: OnceCell<Result<host::Display, String>>,
    bus: OnceCell<Result<zbus::blocking::Connection, String>>,
    survey: OnceCell<Result<provision::Context<'a>, Failure>>,
    input: OnceCell<(crate::input::Chosen, crate::input::Desktop)>,
}

impl std::fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("environment", &self.environment)
            .finish_non_exhaustive()
    }
}

impl<'a> Context<'a> {
    pub fn new(paths: &'a Paths, environment: &'a str) -> Self {
        Self {
            paths,
            environment,
            family: OnceCell::new(),
            display: OnceCell::new(),
            bus: OnceCell::new(),
            survey: OnceCell::new(),
            input: OnceCell::new(),
        }
    }

    /// The Host's distribution family, from its release information.
    pub fn family(&self) -> Option<Family> {
        *self.family.get_or_init(distro::host_family)
    }

    /// The X display ya-line's programs would use, or why there is none.
    fn display(&self) -> &Result<host::Display, String> {
        self.display.get_or_init(|| {
            let name = std::env::var("DISPLAY").unwrap_or_default();
            within(&format!("the X display {name}"), host::Display::open)
        })
    }

    /// ya-line's guess at the desktop's scale, from the display Doctor opened within its time
    /// limit, made once: the Environment's scale step, which Doctor checks too, takes the same one.
    pub fn scale_guess(&self) -> crate::scale::Guess {
        let guess = || crate::scale::guess(&crate::scale::facts(self.display_for_checks()));
        match self.survey() {
            Ok(survey) => *survey.scale_guess.get_or_init(guess),
            Err(_) => guess(),
        }
    }

    /// The X display Doctor opened within its time limit, for the checks that ask it more; `None`
    /// when it did not answer.
    pub fn display_for_checks(&self) -> Option<&crate::x11::Display> {
        self.display().as_ref().ok().map(|d| &d.display)
    }

    /// The input method ya-line sets Wine up for and the desktop it found it on, looked at once for
    /// every check, its XIM servers asked of the display only when that answered in time.
    pub fn input(&self) -> &(crate::input::Chosen, crate::input::Desktop) {
        self.input.get_or_init(|| {
            let display = self.display().as_ref().ok().map(|d| &d.display);
            let desktop = crate::input::look(display);
            let config = Config::load(self.paths).ok();
            (crate::input::chosen(config.as_ref(), &desktop), desktop)
        })
    }

    /// The Environment as Provisioning would find it now, or why that cannot be told.
    fn survey(&self) -> &Result<provision::Context<'a>, Failure> {
        self.survey
            .get_or_init(|| provision::context(self.paths, self.environment))
    }

    /// The session bus, found as D-Bus clients find it (`DBUS_SESSION_BUS_ADDRESS`, else the
    /// bus in the user's runtime directory), or why there is none. Every call on it has a
    /// deadline, so a bus that stops answering is reported, not waited for.
    fn bus(&self) -> &Result<zbus::blocking::Connection, String> {
        self.bus.get_or_init(|| {
            within("the session bus", || {
                zbus::blocking::connection::Builder::session()
                    .and_then(|builder| builder.method_timeout(PROBE_LIMIT).build())
                    .map_err(|e| e.to_string())
            })
        })
    }
}

/// How long a probe of the X display or the session bus may take: one that does not answer in
/// time is reported as not answering, so that neither `ya-line doctor` nor Provisioning hangs on
/// it.
const PROBE_LIMIT: Duration = Duration::from_secs(5);

/// Runs `probe` in a thread of its own and waits for its answer at most [`PROBE_LIMIT`]. A probe
/// that has not answered by then is left to end with the process.
fn within<T: Send + 'static>(
    what: &str,
    probe: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = answer.send(probe());
    });
    answered.recv_timeout(PROBE_LIMIT).unwrap_or_else(|_| {
        Err(format!(
            "{what} did not answer within {} seconds",
            PROBE_LIMIT.as_secs()
        ))
    })
}

/// Every check of this build, Host checks first.
pub const CHECKS: &[Check] = &[
    Check {
        code: codes::HOST_ARCHITECTURE,
        severity: Severity::Blocker,
        about: "The processor architecture: ya-line and its Wine Runtime run on x86_64.",
        packages: &[],
        run: host::architecture,
    },
    Check {
        code: codes::HOST_C_LIBRARY,
        severity: Severity::Blocker,
        about: "The C library: glibc 2.35 or newer.",
        packages: &[],
        run: host::c_library,
    },
    Check {
        code: codes::HOST_DISPLAY,
        severity: Severity::Blocker,
        about: "Outside a Wayland session, an X display that answers, named by `DISPLAY`. On a Wayland session the X display is XWayland's, and `host/xwayland` checks it.",
        packages: &[],
        run: host::display,
    },
    Check {
        code: codes::HOST_XWAYLAND,
        severity: Severity::Blocker,
        about: "On a Wayland session, XWayland, whose X display answers: the application runs on it (ADR 0004).",
        packages: &[host::XWAYLAND],
        run: host::xwayland,
    },
    Check {
        code: codes::HOST_ORIGIN_OUTPUT,
        severity: Severity::Warning,
        about: "Outputs that begin at the X screen's origin, one at its left edge and one at its top edge, or a Runtime that places windows and the pointer where the outputs are (`monitor-layouts`, ticket 68). Wine 11.21 takes the virtual screen to begin at the X screen's origin, where Xwayland's screen begins whether or not an output is there: on a desktop whose outputs begin elsewhere, as a sway's can, every window and every click is off by the distance, so clicks land on another window or outside every window, and windows can open where no output shows them.",
        packages: &[],
        run: host::origin_output,
    },
    Check {
        code: codes::HOST_LIBRARIES,
        severity: Severity::Blocker,
        about: "The libraries Wine cannot run the application without: X11, its extensions, FreeType and GnuTLS.",
        packages: host::REQUIRED_PACKAGES,
        run: host::libraries,
    },
    Check {
        code: codes::HOST_OPTIONAL_LIBRARIES,
        severity: Severity::Warning,
        about: "The libraries Wine uses for fonts, input, displays, graphics and sound.",
        packages: host::OPTIONAL_PACKAGES,
        run: host::optional_libraries,
    },
    Check {
        code: codes::HOST_SESSION_BUS,
        severity: Severity::Warning,
        about: "A D-Bus session bus, which notifications and the tray use.",
        packages: &[],
        run: host::session_bus,
    },
    Check {
        code: codes::HOST_NOTIFICATIONS,
        severity: Severity::Warning,
        about: "A notification service on the session bus (`org.freedesktop.Notifications`), running or started on demand: Native notifications (`notifications.mode`) need one.",
        packages: &[],
        run: host::notifications,
    },
    Check {
        code: codes::HOST_TRAY,
        severity: Severity::Info,
        about: "A system tray: an XEmbed tray of the Host's on the X display (a Tray bridge that holds the selection is none), or, while the Tray bridge is on (`tray.bridge`), a StatusNotifierItem host registered with the watcher on the session bus.",
        packages: &[],
        run: host::tray,
    },
    Check {
        code: codes::HOST_INPUT_METHOD,
        severity: Severity::Info,
        about: "An input method of the desktop's, fcitx5 or ibus or one ya-line does not know, by its XIM server on the X display or its process there, or the one `input.method` names, running: the one ya-line sets Wine up for (`docs/input.md`).",
        packages: &[],
        run: host::input_method,
    },
    Check {
        code: codes::HOST_XIM,
        severity: Severity::Warning,
        about: "The XIM server of the input method ya-line sets Wine up for: its selection on the X display has an owner. Wine's X11 driver reaches input methods through XIM only. Unknown when the display does not answer in time.",
        packages: &[],
        run: host::xim,
    },
    Check {
        code: codes::HOST_IBUS_XIM,
        severity: Severity::Warning,
        about: "While ibus is the input method ya-line sets Wine up for: ibus-daemon was started with its XIM server (`--xim`).",
        packages: &[],
        run: host::ibus_xim,
    },
    Check {
        code: codes::HOST_OPENER,
        severity: Severity::Warning,
        about: "The Host's opener, `xdg-open` on the launch environment's `PATH`, which ya-line hands the web links the application opens to (`docs/handoff.md`).",
        packages: &[],
        run: host::opener,
    },
    Check {
        code: codes::HOST_MEDIA_DECODERS,
        severity: Severity::Warning,
        about: "The Host's GStreamer, which Wine plays video messages with, has a software decoder for H.264 video and one for AAC sound: libav's, or openh264 and faad or fdkaac, in GStreamer's plugin folders.",
        packages: &[host::GST_LIBAV],
        run: host::media_decoders,
    },
    Check {
        code: codes::HOST_MEDIA_ENCODERS,
        severity: Severity::Warning,
        about: "The Host's GStreamer, which Wine re-encodes a video with before the application sends it as a video message, has an H.264 encoder (x264's or openh264's), an AAC encoder (libav's, VisualOn's, faac's or fdk-aac's), H.264's parser (of its bad plugins) and the MP4 muxer (of its good plugins), in GStreamer's plugin folders.",
        packages: &[
            host::GST_PLUGINS_UGLY,
            host::GST_PLUGINS_BAD,
            host::GST_LIBAV,
        ],
        run: host::media_encoders,
    },
    Check {
        code: codes::HOST_SHARED_FOLDERS,
        severity: Severity::Warning,
        about: "Each Shared folder on the Host: Windows' personal folders the settings share, as the Host's user-directory settings locate them, and the folders shared as drives (`docs/folders.md`). It fails for one that is not there, is the Host's root or inside the Prefix, or whose letter the Prefix gives a drive of its own, naming each by its place in the Prefix; it also names the folders the application's own files were set aside in.",
        packages: &[],
        run: host::shared_folders,
    },
    Check {
        code: codes::HOST_SCALE,
        severity: Severity::Info,
        about: "The scale the application draws at: the one `display.scale` names, else ya-line's guess at what the desktop wants, from its declared DPI, a compositor that enlarges XWayland windows itself, the X server's declared DPI or the screens' physical density (`docs/scale.md`).",
        packages: &[],
        run: host::scale,
    },
    Check {
        code: codes::HOST_FONTS,
        severity: Severity::Warning,
        about: "A font for each language the application shows, Chinese, Japanese, Korean and Thai, among the fonts Wine's processes see: the Host's, but no colour or bitmap-only one, and those downloaded into the Environment (`docs/fonts.md`).",
        packages: &[],
        run: host::fonts,
    },
    Check {
        code: codes::HOST_DISK_SPACE,
        severity: Severity::Blocker,
        about: "Free disk space where ya-line keeps its data, for what Provisioning still has to download and install.",
        packages: &[],
        run: host::disk_space,
    },
    Check {
        code: codes::ENVIRONMENT_RUNTIME,
        severity: Severity::Warning,
        about: "The selected Runtime: present and answering with its version.",
        packages: &[],
        run: environment::runtime,
    },
    Check {
        code: codes::ENVIRONMENT_RUNTIME_FIXES,
        severity: Severity::Warning,
        about: "Whether the selected Runtime has ya-line's fixes for the application, as the manifest declares them for ya-line's Runtimes (`docs/runtime.md`): calls, which need information class 44, emoji in colour, and video messages, which need Windows Runtime classes Wine lacks. ya-line cannot tell for the System runtime or a Wine at a path.",
        packages: &[],
        run: environment::runtime_fixes,
    },
    Check {
        code: codes::ENVIRONMENT_RUNTIME_KNOWN,
        severity: Severity::Info,
        about: "Whether the Compatibility list in use knows the selected Runtime (`docs/runtime.md`): it fails for the System runtime, a Wine at a path, and a Managed runtime the list does not name, on which the application's version cannot be judged.",
        packages: &[],
        run: environment::runtime_known,
    },
    Check {
        code: codes::ENVIRONMENT_STAMP,
        severity: Severity::Info,
        about: "The Prefix stamp: which build of ya-line and which Runtime made the Environment ready (fresh, current, refreshed, foreign or unknown).",
        packages: &[],
        run: environment::stamp,
    },
    Check {
        code: codes::ENVIRONMENT_STEP,
        severity: Severity::Warning,
        about: "Each Provisioning step's check, one finding per step (`step`).",
        packages: &[],
        run: environment::steps,
    },
    Check {
        code: codes::ENVIRONMENT_APPLICATION,
        severity: Severity::Warning,
        about: "The application of the Environment's App profile: installed, and its version.",
        packages: &[],
        run: environment::application,
    },
    Check {
        code: codes::ENVIRONMENT_COMPATIBILITY,
        severity: Severity::Warning,
        about: "The installed application's version as the Compatibility list in use judges it with the selected Runtime (`docs/compatibility.md`): it fails for a version known not to work, with the list's advice; a version the list calls untested, or does not name, cannot be told.",
        packages: &[],
        run: environment::compatibility,
    },
    Check {
        code: codes::ENVIRONMENT_DESKTOP_ENTRY,
        severity: Severity::Warning,
        about: "The menu entry ya-line made, and the file that starts the application on login while that is on: each runs an AppImage that is there (`docs/desktop.md`). Skipped while ya-line made neither.",
        packages: &[],
        run: environment::desktop_entry,
    },
    Check {
        code: codes::ENVIRONMENT_LOCALE,
        severity: Severity::Warning,
        about: "The locale the application runs in (`environment.<name>.locale`, `docs/session.md`): system, the one ya-line was started in, or a locale the Host's C library has, that ya-line compiled into its data folder, or that it can compile there with `localedef` as the application starts next. It fails when the Host lacks the locale and `localedef`, the locale's source or the UTF-8 character map, naming the packages that give them; the application then runs in the locale ya-line was started in.",
        packages: &[crate::locale::LOCALE_SOURCES, crate::locale::LOCALEDEF],
        run: environment::locale,
    },
    Check {
        code: codes::ENVIRONMENT_COMPATIBILITY_LIST,
        severity: Severity::Info,
        about: "The Compatibility list in use: where it comes from, when it was published and how many days ago, and whether ya-line fetches it. It fails when the last fetch, with fetching on, received no list or one that cannot be used.",
        packages: &[],
        run: environment::compatibility_list,
    },
];

/// The `check` record of a finding.
pub fn record(check: &Check, finding: &Finding, family: Option<Family>) -> Record {
    let mut record = Record::new(KIND)
        .field("code", check.code.id())
        .field("severity", check.severity.name())
        .field("result", finding.outcome.name())
        .field("finding", &finding.text);
    for (key, value) in &finding.about {
        record = record.field(key, value);
    }
    // A check that could not tell has no remedy to offer: its finding says why it could not.
    if finding.outcome == Outcome::Failed {
        record = record.field("remedy", check.code.remedy());
        if !finding.packages.is_empty() {
            // The packages' names only for a family that is known; the command for every family
            // when it is not.
            if let Some(family) = family {
                record = record.field("family", family.name()).field(
                    "packages",
                    distro::names(family, &finding.packages).join(" "),
                );
            }
            record = record.field("install", distro::install_line(family, &finding.packages));
        }
    }
    record
}

/// The reason an error record gives for a failed blocker: the finding, and the command that
/// installs what is missing when that is the remedy.
fn reason(finding: &Finding, family: Option<Family>) -> String {
    if finding.packages.is_empty() {
        finding.text.clone()
    } else {
        format!(
            "{}; install with: {}",
            finding.text,
            distro::install_line(family, &finding.packages)
        )
    }
}

/// The record kind of a finding.
pub const KIND: &str = "check";

/// `ya-line doctor`: every check, one record per finding, and an error record for each blocker that
/// failed.
pub fn doctor(paths: &Paths, name: &str, out: &mut Out) {
    let cx = Context::new(paths, name);
    let family = cx.family();
    let mut failed = Vec::new();
    // Each check's records are printed as soon as it has run, so a reader sees them come.
    for check in CHECKS {
        for finding in (check.run)(&cx) {
            out.record(&record(check, &finding, family));
            if check.severity == Severity::Blocker && finding.outcome == Outcome::Failed {
                failed.push((check.code, reason(&finding, family)));
            }
        }
    }
    for (code, reason) in failed {
        out.error(code, &reason);
    }
}

/// The blocker checks Provisioning runs first: each blocker that failed is reported as its
/// `check` record, and the first one stops Provisioning with its code.
pub fn blockers(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let cx = Context::new(paths, name);
    let family = cx.family();
    let mut first = None;
    for check in CHECKS.iter().filter(|c| c.severity == Severity::Blocker) {
        for finding in (check.run)(&cx) {
            if finding.outcome == Outcome::Failed {
                out.record(&record(check, &finding, family));
                first.get_or_insert_with(|| Failure::new(check.code, reason(&finding, family)));
            }
        }
    }
    first.map_or(Ok(()), Err)
}

/// The user documentation of every check, as Markdown.
pub fn markdown() -> String {
    let mut out = String::from(
        "# Doctor's checks\n\n\
         Generated from the registry in `crates/ya-line/src/doctor/mod.rs` by `ya-line doctor \
         --markdown`. \
         Do not edit by hand.\n\n\
         `ya-line doctor` runs every check and prints one `check` record for each finding as soon \
         as \
         the check has run: its `code`, its `severity`, its `result` (`passed`, `failed`, \
         `unknown` when the check could not tell, or `skipped` when it does not apply here), a \
         one-line `finding` and, when it failed, the `remedy`. When the remedy is to install \
         something, the record also carries the command that installs it (`install`) for the \
         Host's distribution family, and the family (`family`) and the packages' names there \
         (`packages`); when the family cannot be told, `install` gives the command for each \
         family instead. A blocker that fails makes `ya-line doctor` fail with its code. `ya-line \
         provision`, and `ya-line start` when it provisions, run the blockers first and stop at \
         one \
         that failed, before they download or install anything.\n",
    );
    for check in CHECKS {
        out.push_str(&format!(
            "\n## `{}`\n\n{}\n\n- **Severity:** {}\n- **When it fails:** {}\n- **What to do:** {}\n",
            check.code.id(),
            check.about,
            check.severity.name(),
            check.code.message(),
            check.code.remedy(),
        ));
        if !check.packages.is_empty() {
            out.push_str("\n| Debian and Ubuntu | Fedora | Arch | openSUSE |\n|---|---|---|---|\n");
            for p in check.packages {
                out.push_str(&format!(
                    "| `{}` | `{}` | `{}` | `{}` |\n",
                    p.debian, p.fedora, p.arch, p.suse
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_check_has_its_own_code_and_says_what_it_looks_at() {
        let mut seen = HashSet::new();
        for check in CHECKS {
            assert!(seen.insert(check.code.id()), "{} twice", check.code.id());
            assert!(
                matches!(check.code.area(), "host" | "environment"),
                "{}: a Doctor code is host/ or environment/",
                check.code.id()
            );
            assert!(check.about.ends_with('.'), "{}", check.code.id());
        }
    }

    #[test]
    fn the_documentation_is_generated_from_the_registry() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/doctor.md");
        let current = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            current == markdown(),
            "docs/doctor.md is out of date: run `cargo run -q -p ya-line -- doctor --markdown > docs/doctor.md`"
        );
    }

    #[test]
    fn a_failed_finding_carries_the_remedy_and_the_packages_for_the_family() {
        let check = &CHECKS
            .iter()
            .find(|c| c.code == codes::HOST_LIBRARIES)
            .expect("the libraries check");
        let finding =
            Finding::failed("missing: libX11.so.6").with_packages(vec![host::REQUIRED_PACKAGES[0]]);
        let r = record(check, &finding, Some(Family::Fedora));
        assert_eq!(r.get("result"), Some("failed"));
        assert_eq!(r.get("severity"), Some("blocker"));
        assert_eq!(r.get("remedy"), Some(check.code.remedy()));
        assert_eq!(r.get("family"), Some("fedora"));
        assert_eq!(r.get("packages"), Some("libX11"));
        assert_eq!(r.get("install"), Some("sudo dnf install libX11"));
        let passed = record(check, &Finding::passed("all found"), Some(Family::Fedora));
        assert_eq!(passed.get("remedy"), None);
        assert_eq!(passed.get("packages"), None);
        // A family that cannot be told: the command for every family, and no package names.
        let r = record(check, &finding, None);
        assert_eq!(r.get("family"), None);
        assert_eq!(r.get("packages"), None);
        let install = r.get("install").unwrap_or_default();
        for family in Family::ALL {
            assert!(install.contains(family.installer()), "{install}");
        }
        // The error's reason carries the command, for readers that show only the error.
        assert_eq!(
            reason(&finding, Some(Family::Fedora)),
            "missing: libX11.so.6; install with: sudo dnf install libX11"
        );
        assert_eq!(
            reason(&Finding::failed("DISPLAY is not set"), None),
            "DISPLAY is not set"
        );
        // A finding that could not tell carries no remedy.
        let unknown = record(check, &Finding::unknown("cannot tell"), None);
        assert_eq!(unknown.get("remedy"), None);
    }
}
