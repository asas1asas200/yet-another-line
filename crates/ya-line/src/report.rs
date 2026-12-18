//! The Diagnostic report (ticket 31): what a maintainer needs to reproduce a problem, as plain text
//! a user can paste into a public bug tracker without giving themselves away. `ya-line report`
//! prints it, and the Launcher window's Maintenance tab shows the same text before the user copies
//! or saves it. It is built here, without asking any server anything, from what the commands that
//! report each part tell (`ya-line status`, `ya-line input`, `ya-line scale`, `ya-line doctor`,
//! `ya-line config get`) and the last lines of the logs; then the home path, the user's name and
//! the host's name are taken out of the whole of it (`redact`). Nothing in it comes from the
//! application's windows or messages (ADR 0006).

use std::fs;
use std::path::Path;

use crate::codes;
use crate::config::Config;
use crate::environment::Environment;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::{Line, Record};
use crate::redact::Redactor;

/// The report's first line: what it holds and what it leaves out.
pub const FIRST_LINE: &str = "ya-line's Diagnostic report: versions, the system, the desktop, the \
     input method, the scale, the graphics driver, Doctor's findings, the settings and the last \
     lines of the logs; the home folder, the user's name and the computer's name are replaced by \
     <home>, <user> and <host>, and no window's title and no message of the application is in it.";

/// How long the report waits for the X display to answer.
const DISPLAY_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// How many of a log's last lines the report quotes.
pub const LOG_LINES: usize = 100;

/// The report's sections, in their order, by their headings.
pub const SECTIONS: [&str; 10] = [
    "Versions",
    "System",
    "Desktop",
    "Input method",
    "Scale",
    "Graphics driver",
    "Doctor",
    "Settings",
    "Session log",
    "Provisioning log",
];

/// `ya-line report`: the report of the Environment `name`, as text.
pub fn report(paths: &Paths, name: &str, out: &mut Out) {
    out.text(&build(paths, name, &Redactor::current()));
}

/// The record kind of `ya-line logs`.
pub const LOGS: &str = "logs";

/// `ya-line logs`: where the Environment's session and Provisioning logs are, and whether the
/// folder is there, which nothing makes here: a folder of ya-line's made after a Wipe would be one
/// Wipe left. With `open`, the folder opened with the Host's opener, in the environment ya-line was
/// launched with, as a link of the application's is (`handoff`), never the Launcher window's own;
/// `logs/none` when there are no logs yet.
pub fn logs(paths: &Paths, name: &str, open: bool, out: &mut Out) -> Result<(), Failure> {
    let dir = crate::session::log_dir(paths, name);
    let there = dir.is_dir();
    let mut record = Record::new(LOGS)
        .field("path", dir.to_string_lossy())
        .field("exists", if there { "yes" } else { "no" });
    if open {
        if !there {
            return Err(Failure::new(
                codes::LOGS_NONE,
                "the Environment has no logs yet",
            ));
        }
        crate::handoff::open(&dir.to_string_lossy())
            .map_err(|why| Failure::new(codes::LOGS_OPEN_FAILED, why))?;
        record = record.field("opened", "yes");
    }
    out.record(&record);
    Ok(())
}

/// The report: its first line and its headings as they are, which are ya-line's own words, and what
/// each section tells, which is not, redacted. A name a user has that is also a word of ya-line's
/// own text, such as `user`, takes none of that text apart.
fn build(paths: &Paths, name: &str, redactor: &Redactor) -> String {
    let environment = Environment::new(paths, name);
    let config = Config::load(paths).ok();
    assemble(redactor, |heading| match heading {
        "Versions" => versions(paths, name, &environment, config.as_ref()),
        "System" => system(),
        "Desktop" => desktop(),
        "Input method" => fields(&crate::input::record(
            config.as_ref(),
            &crate::input::look_now(),
        )),
        "Scale" => scale(&environment, config.as_ref()),
        "Graphics driver" => graphics(Path::new("/sys/class/drm"), Path::new("/proc")),
        "Doctor" => doctor(paths, name),
        "Settings" => settings(config.as_ref()),
        "Session log" => tail(&crate::session::log_dir(paths, name).join("session.log")),
        "Provisioning log" => {
            tail(&crate::session::log_dir(paths, name).join(crate::provision::LOG_FILE))
        }
        _ => String::new(),
    })
}

/// The report from what `body` tells of each section: the first line and the headings as they
/// are, each body redacted.
fn assemble(redactor: &Redactor, mut body: impl FnMut(&str) -> String) -> String {
    let mut text = String::new();
    text.push_str(FIRST_LINE);
    text.push('\n');
    for heading in SECTIONS {
        text.push_str(&format!("\n## {heading}\n"));
        text.push_str(&redactor.apply(&body(heading)));
    }
    text
}

/// A record's fields, one `key: value` line each.
fn fields(record: &Record) -> String {
    record
        .fields()
        .iter()
        .map(|(key, value)| format!("{key}: {}\n", shown(value)))
        .collect()
}

/// A value as the report shows it: an empty one as `(none)`.
fn shown(value: &str) -> &str {
    if value.is_empty() { "(none)" } else { value }
}

/// ya-line's version, the Runtime's and the application's, from the status ya-line reports.
fn versions(
    paths: &Paths,
    name: &str,
    environment: &Environment,
    config: Option<&Config>,
) -> String {
    let status = crate::control::status_as_found(paths, name, &mut crate::status::Probe::default());
    let get = |key: &str| {
        status
            .get(key)
            .filter(|v| !v.is_empty())
            .unwrap_or("unknown")
            .to_owned()
    };
    let profile = config.map(|config| environment.profile(config));
    let application = profile.as_ref().map_or_else(
        || "unknown".to_owned(),
        |p| format!("{} (App profile {})", p.name, p.id),
    );
    let installer = crate::provision::installed_sha256(environment);
    [
        ("ya-line", crate::version::VERSION.to_owned()),
        ("Runtime", get("runtime.id")),
        ("Runtime's source", get("runtime.source")),
        ("Runtime's state", get("runtime.state")),
        ("Wine", get("runtime.version")),
        ("Application", application),
        ("Application's state", get("state")),
        ("Application's version", get("application.version")),
        (
            "Installer's SHA-256",
            installer.unwrap_or_else(|| "none recorded".into()),
        ),
        ("Supervisor", get("supervisor")),
    ]
    .iter()
    .map(|(key, value)| format!("{key}: {value}\n"))
    .collect()
}

/// The distribution and the kernel.
fn system() -> String {
    let release = fs::read_to_string("/etc/os-release")
        .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
        .ok()
        .and_then(|text| os_release_name(&text))
        .unwrap_or_else(|| "unknown".into());
    let uname = rustix::system::uname();
    format!(
        "Distribution: {release}\nKernel: {} {}\n",
        uname.release().to_string_lossy(),
        uname.machine().to_string_lossy()
    )
}

/// The distribution's name as `os-release` gives it (`PRETTY_NAME`, else `NAME`).
fn os_release_name(text: &str) -> Option<String> {
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?.strip_prefix('=')?;
            Some(rest.trim().trim_matches('"').trim_matches('\'').to_owned())
        })
    };
    value("PRETTY_NAME")
        .or_else(|| value("NAME"))
        .filter(|name| !name.is_empty())
}

/// The desktop, its session type, the window manager and whether Wine's windows go through
/// XWayland.
fn desktop() -> String {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    // What the X display tells, asked in a thread of its own: a display that does not answer in
    // time is left to it, which ends with the process, and the report says so.
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let told = crate::x11::Display::open().ok().map(|display| {
            (
                display.window_manager(),
                display.root_text("I3_SOCKET_PATH"),
            )
        });
        let _ = answer.send(told);
    });
    let (display, window_manager, root_socket) = match answered.recv_timeout(DISPLAY_LIMIT) {
        Ok(Some((manager, socket))) => (true, manager.unwrap_or_else(|| "unknown".into()), socket),
        Ok(None) => (false, "unknown: no X display answers".into(), None),
        Err(_) => (
            false,
            format!(
                "unknown: the X display did not answer within {} seconds",
                DISPLAY_LIMIT.as_secs()
            ),
            None,
        ),
    };
    let compositor = crate::compositor::Compositor::detect(
        |name| std::env::var_os(name),
        root_socket.map(Into::into),
    )
    .map_or("none ya-line tells apart", |c| c.kind.name());
    let wayland = var("WAYLAND_DISPLAY").is_some();
    let x = var("DISPLAY").is_some();
    format!(
        "Desktop: {}\nSession type: {}\nWindow manager: {window_manager}\n\
         Compositor ya-line knows: \
         {compositor}\nX display: {}\nWayland display: {}\nXWayland: {}\n",
        var("XDG_CURRENT_DESKTOP").unwrap_or_else(|| "unknown".into()),
        var("XDG_SESSION_TYPE").unwrap_or_else(|| "unknown".into()),
        if x { "set" } else { "not set" },
        if wayland { "set" } else { "not set" },
        match (wayland, x, display) {
            (true, _, true) => "yes: the X display answers in a Wayland session",
            (true, _, false) => "no answer from an X display in a Wayland session",
            (false, _, _) => "not needed: an X11 session",
        }
    )
}

/// The scale ya-line chose and how it guessed.
fn scale(environment: &Environment, config: Option<&Config>) -> String {
    fields(&crate::scale::record(
        config.and_then(crate::scale::chosen),
        &crate::scale::guess_now(),
        crate::scale::prefix_dpi(environment),
    ))
}

/// The kernel driver of each graphics card, and the NVIDIA driver's version when it is loaded,
/// from `drm` (`/sys/class/drm`) and `proc`.
fn graphics(drm: &Path, proc: &Path) -> String {
    let mut cards: Vec<(String, String)> = fs::read_dir(drm)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let card = e.file_name().to_string_lossy().into_owned();
                    let is_card = card
                        .strip_prefix("card")
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
                    if !is_card {
                        return None;
                    }
                    let driver = fs::read_link(e.path().join("device/driver")).ok()?;
                    let driver = driver.file_name()?.to_string_lossy().into_owned();
                    Some((card, driver))
                })
                .collect()
        })
        .unwrap_or_default();
    cards.sort();
    let mut text: String = cards
        .iter()
        .map(|(card, driver)| format!("{card}: {driver}\n"))
        .collect();
    if cards.is_empty() {
        text.push_str("No graphics card the kernel names\n");
    }
    if let Some(version) = fs::read_to_string(proc.join("driver/nvidia/version"))
        .ok()
        .and_then(|v| nvidia_version(&v))
    {
        text.push_str(&format!("NVIDIA: {version}\n"));
    }
    text
}

/// The NVIDIA driver's version in `/proc/driver/nvidia/version`: the first word of its first line
/// made of digits and dots, such as `550.120`. Nothing else of the line, which can name the user
/// and the machine that built a module.
fn nvidia_version(text: &str) -> Option<String> {
    text.lines().next()?.split_whitespace().find_map(|word| {
        let version = word.chars().all(|c| c.is_ascii_digit() || c == '.')
            && word.contains('.')
            && word.starts_with(|c: char| c.is_ascii_digit());
        version.then(|| word.to_owned())
    })
}

/// Doctor's findings, each as `result code: finding`, with the facts it gives below it.
fn doctor(paths: &Paths, name: &str) -> String {
    let buffer = SharedBuffer::default();
    let mut out = Out::to(Box::new(buffer.clone()));
    crate::doctor::doctor(paths, name, &mut out);
    drop(out);
    let mut text = String::new();
    for line in buffer.text().lines() {
        let Line::Record(record) = crate::records::parse_line(line) else {
            continue;
        };
        if !record.is(crate::doctor::KIND) {
            continue;
        }
        let get = |key: &str| record.get(key).unwrap_or_default();
        text.push_str(&format!(
            "{} {}: {}\n",
            get("result"),
            get("code"),
            get("finding")
        ));
        for (key, value) in record.fields() {
            if !["code", "severity", "result", "finding", "remedy"].contains(&key.as_str()) {
                text.push_str(&format!("    {key}: {}\n", shown(value)));
            }
        }
    }
    text
}

/// Every setting with its value, and whether it is set or the default.
fn settings(config: Option<&Config>) -> String {
    let Some(config) = config else {
        return "The settings could not be read\n".into();
    };
    config
        .entries()
        .iter()
        .map(|entry| {
            format!(
                "{} = {} ({})\n",
                entry.key,
                shown(&entry.value),
                if entry.is_set { "set" } else { "default" }
            )
        })
        .collect()
}

/// The last [`LOG_LINES`] lines of the log at `path`, each indented, so that none reads as a
/// record; `(none)` when there is no log.
fn tail(path: &Path) -> String {
    let text = match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "(none)\n".into(),
        Err(e) => return format!("unknown: the log could not be read ({})\n", e.kind()),
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(LOG_LINES);
    if lines.is_empty() {
        return "(none)\n".into();
    }
    lines[start..]
        .iter()
        .map(|line| format!("    {line}\n"))
        .collect()
}

/// An in-memory writer another `Out` writes to, whose text is read after.
#[derive(Clone, Default)]
struct SharedBuffer(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl SharedBuffer {
    fn text(&self) -> String {
        let bytes = self.0.lock().map(|b| b.clone()).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl std::io::Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Ok(mut bytes) = self.0.lock() {
            bytes.extend_from_slice(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distribution_is_named_as_os_release_names_it() {
        assert_eq!(
            os_release_name("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 22.04.5 LTS\"\n").as_deref(),
            Some("Ubuntu 22.04.5 LTS")
        );
        assert_eq!(
            os_release_name("NAME=Arch Linux\n").as_deref(),
            Some("Arch Linux")
        );
        assert_eq!(os_release_name("ID=x\n"), None);
    }

    #[test]
    fn what_the_sections_tell_is_redacted_and_ya_lines_own_words_are_not() {
        // A user named as a word of the headings, whose home is where the bodies name it.
        let redactor = Redactor::with(
            &["/home/log".to_owned()],
            &["log".to_owned()],
            &["qzhost".to_owned()],
        );
        let text = assemble(&redactor, |heading| {
            format!("{heading}: /home/log/projects on qzhost for log\n")
        });
        assert!(text.starts_with(&format!("{FIRST_LINE}\n")), "{text}");
        for heading in SECTIONS {
            assert!(
                text.contains(&format!("\n## {heading}\n")),
                "{heading}: {text}"
            );
        }
        assert!(
            !text.contains("qzhost") && !text.contains("/home/log"),
            "{text}"
        );
        assert!(
            text.contains("\nSession <user>: <home>/projects on <host> for <user>\n"),
            "{text}"
        );
    }

    #[test]
    fn opening_the_logs_before_there_are_any_says_so_and_opens_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let mut out = Out::to(Box::new(std::io::sink()));
        let failure = logs(&paths, crate::environment::DEFAULT, true, &mut out).unwrap_err();
        assert_eq!(failure.code, codes::LOGS_NONE);
        assert!(!crate::session::log_dir(&paths, crate::environment::DEFAULT).exists());
    }

    #[test]
    fn each_card_is_named_with_its_kernel_driver() {
        let dir = tempfile::tempdir().unwrap();
        let drm = dir.path().join("drm");
        for (card, driver) in [("card1", "amdgpu"), ("card0", "i915")] {
            let device = drm.join(card).join("device");
            fs::create_dir_all(&device).unwrap();
            std::os::unix::fs::symlink(
                format!("../../bus/pci/drivers/{driver}"),
                device.join("driver"),
            )
            .unwrap();
        }
        // A connector is no card.
        fs::create_dir_all(drm.join("card0-HDMI-A-1")).unwrap();
        let proc = dir.path().join("proc");
        fs::create_dir_all(proc.join("driver/nvidia")).unwrap();
        fs::write(
            proc.join("driver/nvidia/version"),
            "NVRM version: NVIDIA UNIX x86_64 Kernel Module  550.120\nGCC version: x\n",
        )
        .unwrap();
        assert_eq!(
            graphics(&drm, &proc),
            "card0: i915\ncard1: amdgpu\nNVIDIA: 550.120\n"
        );
        // A module someone built names them: only the version is taken.
        assert_eq!(
            nvidia_version(
                "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  595.71.05  Release Build  (qzalice@qzlaptop)  Thu\n"
            )
            .as_deref(),
            Some("595.71.05")
        );
        assert_eq!(
            graphics(&dir.path().join("none"), &dir.path().join("none")),
            "No graphics card the kernel names\n"
        );
        // Only a word of digits and dots with a dot in it is a version.
        assert_eq!(
            nvidia_version("NVRM version: NVIDIA UNIX 64 bit 2nd Kernel Module 550.120\n")
                .as_deref(),
            Some("550.120")
        );
        assert_eq!(nvidia_version("NVRM version: NVIDIA 64\n"), None);
        assert_eq!(nvidia_version(""), None);
    }

    #[test]
    fn a_log_is_quoted_by_its_last_lines_and_none_reads_as_a_record() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("session.log");
        let lines: Vec<String> = (0..150).map(|i| format!("@@session n={i}")).collect();
        fs::write(&log, lines.join("\n")).unwrap();
        let quoted = tail(&log);
        assert_eq!(quoted.lines().count(), LOG_LINES);
        assert!(quoted.starts_with("    @@session n=50\n"), "{quoted}");
        assert!(
            quoted
                .lines()
                .all(|l| !l.starts_with(crate::records::MARKER))
        );
        assert_eq!(tail(&dir.path().join("missing.log")), "(none)\n");
        // One that is there but cannot be read is not taken for none.
        assert!(
            tail(dir.path()).starts_with("unknown: the log could not be read ("),
            "{}",
            tail(dir.path())
        );
    }
}
