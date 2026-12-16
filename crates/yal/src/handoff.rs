//! Host handoff (ticket 26): a link the application opens reaches the user's default browser,
//! started in the clean child environment, unaffected by what yal or its AppImage set for
//! themselves. Wine opens a link with its `winebrowser`, which starts the first program of its
//! browser list (`HKCU\Software\Wine\WineBrowser`, `Browsers`, and `Mailers` for mail links) with
//! the link, in the Wine process's environment. Provisioning puts yal's handler there,
//! `<data>/bin/yal-open-url`, which hands the link to the Supervisor (`yal open-url`); the
//! Supervisor opens only `http` and `https` links, with the Host's `xdg-open`, in the environment
//! yal was launched with, and logs each one without what it holds. See `docs/handoff.md`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::paths::Paths;

/// The Host's program that opens a link in the user's default browser.
pub const OPENER: &str = "xdg-open";

/// What a link is, by its scheme, as the session log may name it: the schemes yal knows, and
/// `other` for any else, so that the log holds nothing a link chose itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
    Mailto,
    File,
    Ftp,
    /// A path rather than a link, as Wine hands on a `file:` link.
    Path,
    Other,
}

impl Scheme {
    /// Its name in the session log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Mailto => "mailto",
            Self::File => "file",
            Self::Ftp => "ftp",
            Self::Path => "path",
            Self::Other => "other",
        }
    }

    /// Whether a link of it is handed to the Host.
    pub fn opened(self) -> bool {
        matches!(self, Self::Http | Self::Https)
    }
}

/// The scheme of `link`: the part before its first `:`, compared without regard to case with the
/// schemes yal knows; any other is `other`. A link with whitespace or a control character in it is
/// no link Wine would hand on: `other`.
pub fn scheme_of(link: &str) -> Scheme {
    if link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Scheme::Other;
    }
    if link.starts_with('/') {
        return Scheme::Path;
    }
    let Some((scheme, _)) = link.split_once(':') else {
        return Scheme::Other;
    };
    // A scheme yal does not know by name is other, however it is spelt.
    match scheme.to_ascii_lowercase().as_str() {
        "http" => Scheme::Http,
        "https" => Scheme::Https,
        "mailto" => Scheme::Mailto,
        "file" => Scheme::File,
        "ftp" => Scheme::Ftp,
        _ => Scheme::Other,
    }
}

/// yal's handler of links, which Wine's browser list names.
pub fn handler(paths: &Paths) -> PathBuf {
    paths.data.join("bin/yal-open-url")
}

/// A path quoted for a POSIX shell.
fn shell_quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// The text of yal's handler: it runs the Supervisor's copy of yal, `yal`, with the link, which
/// `--` keeps from being taken for an option.
pub fn handler_text(yal: &Path) -> String {
    format!(
        "#!/bin/sh\n\
         # yal's handler of the links the application opens (docs/handoff.md): Wine's browser\n\
         # list names it, and it hands each link to yal's Supervisor. Provisioning writes it.\n\
         exec {} open-url -- \"$@\"\n",
        shell_quoted(yal)
    )
}

/// The longest entry Wine's browser list holds: winebrowser reads the list into a buffer of 256
/// characters, and falls back to its own list, the Host's opener in Wine's environment, when it is
/// longer.
const LIST_LIMIT: usize = 255;

/// The handler as Wine's browser list names it: quoted, as winebrowser reads each entry as a
/// command line, so that a path with spaces stays one; `None` for a path the list cannot hold: one
/// with a comma, which separates the list's entries, a `"`, which no quoting carries, characters
/// that are not text, or one too long for winebrowser's buffer.
pub fn list_entry(handler: &Path) -> Option<String> {
    let path = handler.to_str()?;
    if path.contains(',') || path.contains('"') {
        return None;
    }
    let entry = format!("\"{path}\"");
    (entry.encode_utf16().count() <= LIST_LIMIT).then_some(entry)
}

/// The Host's opener as the launch environment's `PATH` finds it, or the system's own search path
/// without one, as starting it would; `None` when there is none.
pub fn opener(launch: &[(OsString, OsString)]) -> Option<PathBuf> {
    opener_in(launch, SYSTEM_PATH)
}

/// The search path a program is started with when its environment has no `PATH`.
const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// [`opener`], with `system` as the search path when the launch environment has no `PATH`.
fn opener_in(launch: &[(OsString, OsString)], system: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let path = launch
        .iter()
        .find(|(name, _)| name.as_os_str() == "PATH")
        .map_or_else(|| OsString::from(system), |(_, v)| v.clone());
    std::env::split_paths(&path)
        .map(|dir| dir.join(OPENER))
        .find(|candidate| {
            std::fs::metadata(candidate)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Opens `link` with the Host's opener, in the environment yal was launched with and nothing
/// else, and does not wait for it: the opener may hand the link to a browser that runs long after.
pub fn open(link: &str) -> Result<(), String> {
    let mut command = crate::childenv::command(OPENER, std::iter::empty::<(&str, &str)>());
    command
        .arg(link)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("{OPENER} is not installed")
        } else {
            format!("{OPENER} did not start: {}", e.kind())
        }
    })?;
    // Reaped when it ends, so that it leaves no zombie behind.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scheme_is_told_without_regard_to_case_and_unknown_ones_are_other() {
        assert_eq!(scheme_of("https://example.org/a%20b"), Scheme::Https);
        assert_eq!(scheme_of("HTTP://example.org"), Scheme::Http);
        assert_eq!(scheme_of("mailto:someone@example.org"), Scheme::Mailto);
        assert_eq!(scheme_of("file:///etc/hostname"), Scheme::File);
        assert_eq!(scheme_of("javascript:alert(1)"), Scheme::Other);
        assert_eq!(scheme_of("line://msg/text"), Scheme::Other);
        assert_eq!(scheme_of("/tmp/a.html"), Scheme::Path);
        assert_eq!(scheme_of("no scheme here"), Scheme::Other);
        assert_eq!(
            scheme_of("9p://x"),
            Scheme::Other,
            "a scheme starts with a letter"
        );
        assert_eq!(scheme_of("ht tp://x"), Scheme::Other);
        assert!(Scheme::Http.opened() && Scheme::Https.opened());
        assert!(!Scheme::Mailto.opened() && !Scheme::File.opened() && !Scheme::Other.opened());
    }

    #[test]
    fn the_handler_runs_the_supervisors_yal_with_the_link() {
        let text = handler_text(Path::new("/data/yal/bin/yal"));
        assert!(text.starts_with("#!/bin/sh\n"));
        assert!(
            text.ends_with("exec '/data/yal/bin/yal' open-url -- \"$@\"\n"),
            "{text}"
        );
        let odd = handler_text(Path::new("/da'ta/bin/yal"));
        assert!(
            odd.contains(r"exec '/da'\''ta/bin/yal' open-url --"),
            "{odd}"
        );
        assert_eq!(
            handler(&Paths::under(Path::new("/r"))),
            Path::new("/r/data/bin/yal-open-url")
        );
    }

    #[test]
    fn wines_browser_list_names_the_handler_quoted_unless_it_cannot() {
        assert_eq!(
            list_entry(Path::new(
                "/home/Jane Doe/.local/share/yal/bin/yal-open-url"
            ))
            .as_deref(),
            Some("\"/home/Jane Doe/.local/share/yal/bin/yal-open-url\"")
        );
        assert_eq!(
            list_entry(Path::new("/data/a,b/yal-open-url")),
            None,
            "a comma"
        );
        assert_eq!(
            list_entry(Path::new("/data/a\"b/yal-open-url")),
            None,
            "a quote"
        );
        let long = format!("/{}/yal-open-url", "d".repeat(250));
        assert_eq!(
            list_entry(Path::new(&long)),
            None,
            "too long for winebrowser"
        );
    }

    #[test]
    fn a_link_with_whitespace_or_control_characters_is_no_link() {
        assert_eq!(scheme_of("https://example.org/a b"), Scheme::Other);
        assert_eq!(scheme_of("https://example.org/\nmore"), Scheme::Other);
        // A control character that is no whitespace: a bell, an escape.
        assert_eq!(scheme_of("https://example.org/\u{7}"), Scheme::Other);
        assert_eq!(scheme_of("https://example.org/\u{1b}[31m"), Scheme::Other);
        assert_eq!(scheme_of("https://example.org/%20"), Scheme::Https);
    }

    #[test]
    fn the_opener_is_found_on_the_launch_environments_path() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("a directory");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).expect("bin");
        let launch = |path: &Path| vec![(OsString::from("PATH"), path.as_os_str().to_owned())];
        assert_eq!(opener(&launch(&bin)), None);
        let program = bin.join(OPENER);
        std::fs::write(&program, "#!/bin/sh\n").expect("written");
        assert_eq!(opener(&launch(&bin)), None, "not executable");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(opener(&launch(&bin)), Some(program.clone()));
        // Without PATH, the system's own search path, as starting it would use.
        let system = dir.path().join("system");
        std::fs::create_dir_all(&system).expect("a system folder");
        let at_system = system.join(OPENER);
        std::fs::copy(&program, &at_system).expect("copied");
        std::fs::set_permissions(&at_system, std::fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(
            opener_in(&[], &system.to_string_lossy()),
            Some(at_system.clone())
        );
        // With PATH, PATH alone.
        assert_eq!(
            opener_in(&launch(&bin), &system.to_string_lossy()),
            Some(program)
        );
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).expect("a folder");
        assert_eq!(
            opener_in(&launch(&elsewhere), &system.to_string_lossy()),
            None
        );
    }
}
