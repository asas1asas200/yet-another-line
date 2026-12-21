//! Wine's file browser, `explorer`, as the Supervisor sees a program of the Session start it.
//! LINE's "Open folder" under a saved file starts a process whose Windows command line
//! is `explorer /select, C:\users\user\Downloads\photo.jpg`; Wine's explorer then shows the folder
//! in a window of its own, and nothing on the way passes through the registry or the shell's folder
//! verbs. This module reads such a process's command line as Wine's explorer reads it
//! (`programs/explorer/explorer.c`), and finds the Host path a Windows path names in a Prefix. What
//! the Supervisor does with it is in `handoff.rs`; see `docs/handoff.md`.

use std::fs;
use std::path::{Path, PathBuf};

/// What a command line of Wine's explorer asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The desktop process (`/desktop`): Wine's own, which shows the desktop and the tray, never a
    /// folder.
    Desktop,
    /// A folder to show, `root`, and an item to select in it, as Windows paths.
    Browse {
        /// The folder: `/root,` or `/cd,`, a bare path, or else the selected item's folder.
        root: String,
        /// The item `/select,` names.
        selection: Option<String>,
    },
    /// No folder: the command line names none, as for a bare `explorer`.
    Nothing,
    /// A command line that is not text, which the Unix side could not give in full.
    Unreadable,
}

/// What a process asks of Wine's explorer, from its command line as `/proc/<pid>/cmdline` gives it;
/// `None` when the process does not run Wine's explorer, or does not yet.
///
/// Wine sets a Windows program's command line to the Windows one, split into arguments as
/// `CommandLineToArgvW` splits it, quotes taken away; the program is what the line began with,
/// `explorer` as LINE starts it, `C:\windows\system32\explorer.exe` as Wine starts its desktop.
/// Until the program's start-up has set it, the line begins with Wine's own loaders, absolute Unix
/// paths, which are passed over. The arguments are joined again with one space between them and
/// read as Wine's explorer reads its line ([`parse`]): a run of spaces inside a path does not come
/// back, and such an item is not found.
pub fn read(cmdline: &[u8]) -> Option<Asked> {
    let mut parts: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
    // Wine pads the line with NULs where it moved the arguments up.
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    let mut parts = parts.into_iter().skip_while(|part| is_loader(part));
    let program = parts.next()?;
    let image = program
        .rsplit(|b| *b == b'\\' || *b == b'/')
        .next()
        .unwrap_or(program);
    if !image.eq_ignore_ascii_case(b"explorer") && !image.eq_ignore_ascii_case(b"explorer.exe") {
        return None;
    }
    let arguments: Result<Vec<&str>, _> = parts.map(std::str::from_utf8).collect();
    Some(arguments.map_or(Asked::Unreadable, |a| parse(&a.join(" "))))
}

/// Whether a part of a command line is one of Wine's loaders: an absolute Unix path to a file whose
/// name begins with `wine`, as `wine-preloader` and `wine` do. A Windows program's image is a
/// Windows path or a bare name, never one.
fn is_loader(part: &[u8]) -> bool {
    part.first() == Some(&b'/')
        && part
            .rsplit(|b| *b == b'/')
            .next()
            .is_some_and(|name| name.starts_with(b"wine"))
}

/// What the arguments of Wine's explorer ask for, read as its `parse_command_line` reads them:
/// `/n` (with or without a comma), `/e,`, `/cd,` and `/root,` with a folder, `/select,` with an
/// item, whose folder becomes the root when none was named, `/desktop`, and a bare path, which
/// ends the line. A path is a quoted string, or else what comes before the next option or path,
/// without a trailing backslash. Where Wine's explorer would lose what came before, three things
/// are read otherwise: a comma in an unquoted path is part of a name, as the process table has no
/// quotes; and, as Windows' own explorer reads them, a comma between two options separates them,
/// and spaces at the end end the line.
pub fn parse(arguments: &str) -> Asked {
    let mut root = String::new();
    let mut selection: Option<String> = None;
    let mut rest = arguments;
    loop {
        rest = rest.trim_start_matches(is_space);
        if rest.is_empty() {
            break;
        }
        if strip_prefix_ci(rest, "/desktop").is_some()
            || strip_prefix_ci(rest, "\"/desktop").is_some()
        {
            return Asked::Desktop;
        }
        if let Some(after) = strip_prefix_ci(rest, "/select,") {
            let (path, after) = path_string(after);
            if root.is_empty() {
                root = parent(&path).to_owned();
            }
            selection = Some(path);
            rest = after;
        } else if let Some(after) =
            strip_prefix_ci(rest, "/root,").or_else(|| strip_prefix_ci(rest, "/cd,"))
        {
            let (path, after) = path_string(after);
            root = path;
            rest = after;
        } else if let Some(after) = strip_prefix_ci(rest, "/e,") {
            rest = after;
        } else if let Some(after) = strip_prefix_ci(rest, "/n") {
            // Its comma, when it has one, is a comma between options.
            rest = after;
        } else if let Some(after) = rest.strip_prefix(',') {
            rest = after;
        } else {
            // What is left is the path to be opened.
            let (path, _) = path_string(rest);
            root = path;
            break;
        }
    }
    let selection = selection.filter(|s| !s.is_empty());
    if root.is_empty() && selection.is_none() {
        return Asked::Nothing;
    }
    Asked::Browse { root, selection }
}

/// Whether a character is a space as `iswspace` tells.
fn is_space(c: char) -> bool {
    c.is_whitespace()
}

/// `text` after `prefix`, compared without regard to ASCII case, as `wcsnicmp` compares.
fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// One path at the start of `text`, as Wine's `copy_path_string` takes it, and what follows it:
/// spaces before it skipped; a quoted string, the quote after it taken too; or else everything up
/// to the comma before the next option or path, which stays; then without a trailing backslash
/// unless it is a drive's root.
fn path_string(text: &str) -> (String, &str) {
    let text = text.trim_start_matches(is_space);
    let (path, rest) = if let Some(quoted) = text.strip_prefix('"') {
        match quoted.find('"') {
            Some(end) => (&quoted[..end], &quoted[end + 1..]),
            None => (quoted, ""),
        }
    } else {
        text.split_at(unquoted_end(text))
    };
    (without_trailing_backslash(path).to_owned(), rest)
}

/// Where the unquoted path at the start of `text` ends: at the first comma that an option or a path
/// on a drive follows, as no name holds a `/` or a `:`, or else with the line.
fn unquoted_end(text: &str) -> usize {
    text.match_indices(',')
        .map(|(at, _)| at)
        .find(|at| {
            let next = text[at + 1..].trim_start_matches(is_space);
            next.starts_with('/') || is_drive(next)
        })
        .unwrap_or(text.len())
}

/// A path without its trailing backslash, as `PathRemoveBackslashW` leaves it: a drive's root
/// (`C:\`) and a lone backslash keep theirs.
fn without_trailing_backslash(path: &str) -> &str {
    let is_root = path == "\\" || (path.len() == 3 && is_drive(path) && path.ends_with('\\'));
    if is_root {
        return path;
    }
    path.strip_suffix('\\').unwrap_or(path)
}

/// Whether `path` begins with a drive, a letter and a colon.
fn is_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// The folder of a path, as Wine's `copy_path_root` takes it: what comes before its last
/// backslash, or nothing when it has none.
fn parent(path: &str) -> &str {
    path.rfind('\\').map_or("", |at| &path[..at])
}

/// The Host path the Windows path `windows` names in the Prefix `prefix`: its drive through the
/// Prefix's drive link (`dosdevices/c:`), then its parts one by one, each the entry of that name or
/// else the one whose name differs only in case, as Wine finds a file. `None` for a path that is
/// not on a drive (a network path, a `\\?\` name, a relative path), that has `.` or `..` among its
/// parts, or that does not exist.
pub fn host_path(prefix: &Path, windows: &str) -> Option<PathBuf> {
    if !is_drive(windows) {
        return None;
    }
    let letter = windows.as_bytes()[0].to_ascii_lowercase() as char;
    let rest = &windows[2..];
    if !(rest.is_empty() || rest.starts_with(['\\', '/'])) {
        // `C:folder` is relative to the drive's current folder.
        return None;
    }
    let mut path = prefix.join("dosdevices").join(format!("{letter}:"));
    fs::metadata(&path).ok()?;
    for part in rest.split(['\\', '/']).filter(|p| !p.is_empty()) {
        if part == "." || part == ".." {
            return None;
        }
        path = entry(&path, part)?;
    }
    Some(path)
}

/// The entry of `dir` named `name`, or else the one whose name equals it without regard to case.
fn entry(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if fs::symlink_metadata(&exact).is_ok() {
        return Some(exact);
    }
    let wanted = name.to_lowercase();
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_str().map(str::to_lowercase).as_ref() == Some(&wanted))
        .map(|e| dir.join(e.file_name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browse(root: &str, selection: Option<&str>) -> Asked {
        Asked::Browse {
            root: root.to_owned(),
            selection: selection.map(str::to_owned),
        }
    }

    #[test]
    fn the_command_line_traced_with_line_is_read_as_wines_explorer_reads_it() {
        // As LINE 26.7 starts it: a bare `explorer`, a space after the comma, no quotes; Wine pads
        // the line with NULs.
        let traced = b"explorer\0/select,\0C:\\users\\user\\Downloads\\vm-file-test.txt\0\0\0\0";
        assert_eq!(
            read(traced),
            Some(browse(
                r"C:\users\user\Downloads",
                Some(r"C:\users\user\Downloads\vm-file-test.txt")
            ))
        );
        // Wine's desktop, as Wine starts it.
        assert_eq!(
            read(b"C:\\windows\\system32\\explorer.exe\0/desktop\0"),
            Some(Asked::Desktop)
        );
    }

    #[test]
    fn only_wines_explorer_is_read_and_its_loaders_are_passed_over() {
        let starting =
            b"/opt/wine/bin/wine-preloader\0/opt/wine/bin/wine\0explorer\0/select,\0C:\\a\\b.txt\0";
        assert_eq!(read(starting), Some(browse(r"C:\a", Some(r"C:\a\b.txt"))));
        assert_eq!(
            read(b"C:\\WINDOWS\\EXPLORER.EXE\0C:\\a\0"),
            Some(browse(r"C:\a", None))
        );
        assert_eq!(
            read(b"explorer\0/select,\0C:\\a b\\c.txt\0"),
            Some(browse(r"C:\a b", Some(r"C:\a b\c.txt"))),
            "a quoted path that Wine split back into one argument with its space"
        );
        assert_eq!(read(b"explorer\0"), Some(Asked::Nothing));
        // Not the explorer: another program, one whose name only begins so, Wine's own programs
        // whose names begin with `wine`, a loader alone, nothing.
        assert_eq!(read(b"C:\\a\\LINE.exe\0run\0"), None);
        assert_eq!(read(b"explorer2.exe\0C:\\a\0"), None);
        assert_eq!(read(b"C:\\windows\\system32\\winecfg.exe\0"), None);
        assert_eq!(read(b"/usr/bin/wine-preloader\0/usr/bin/wine\0"), None);
        assert_eq!(read(b""), None);
        // A line that is not text.
        assert_eq!(
            read(b"explorer\0/select,\0C:\\\xff.txt\0"),
            Some(Asked::Unreadable)
        );
    }

    #[test]
    fn options_and_paths_are_read_as_wines_explorer_reads_them() {
        assert_eq!(
            parse(r"/select,C:\a\b.txt"),
            browse(r"C:\a", Some(r"C:\a\b.txt"))
        );
        assert_eq!(
            parse(r#"/select,"C:\a b\c, d.txt""#),
            browse(r"C:\a b", Some(r"C:\a b\c, d.txt")),
            "a quoted path keeps its spaces and commas"
        );
        assert_eq!(
            parse(r"/SELECT,C:\a\b.txt"),
            browse(r"C:\a", Some(r"C:\a\b.txt")),
            "options are told without regard to case"
        );
        assert_eq!(
            parse(r"/n,/e,/select,C:\a\b.txt"),
            browse(r"C:\a", Some(r"C:\a\b.txt"))
        );
        assert_eq!(
            parse(r"/root,C:\r,/select,C:\a\b.txt"),
            browse(r"C:\r", Some(r"C:\a\b.txt")),
            "a root named first stays"
        );
        assert_eq!(parse(r"/cd,C:\r\"), browse(r"C:\r", None));
        assert_eq!(parse(r"/e,C:\Users\user\"), browse(r"C:\Users\user", None));
        assert_eq!(
            parse(r"C:\a\"),
            browse(r"C:\a", None),
            "a trailing backslash goes"
        );
        assert_eq!(
            parse(r"C:\"),
            browse(r"C:\", None),
            "a drive's root keeps its own"
        );
        assert_eq!(parse(r"/select,C:\x.txt"), browse("C:", Some(r"C:\x.txt")));
        assert_eq!(
            parse(r"/select,x.txt"),
            browse("", Some("x.txt")),
            "an item without a folder names no root"
        );
        assert_eq!(parse(r#""/desktop""#), Asked::Desktop);
        assert_eq!(parse("/desktop=shell,1024x768"), Asked::Desktop);
        assert_eq!(parse(""), Asked::Nothing);
        assert_eq!(parse("  /n  "), Asked::Nothing);
        assert_eq!(parse("/select,"), Asked::Nothing);
    }

    #[test]
    fn a_comma_in_an_unquoted_path_is_part_of_its_name() {
        for (line, folder, item) in [
            (
                &b"explorer\0/select,\0C:\\users\\user\\Downloads\\1,000.xlsx\0"[..],
                r"C:\users\user\Downloads",
                r"C:\users\user\Downloads\1,000.xlsx",
            ),
            (
                b"explorer\0/select,\0C:\\users\\user\\Downloads\\Report,\0final.pdf\0",
                r"C:\users\user\Downloads",
                r"C:\users\user\Downloads\Report, final.pdf",
            ),
            (
                b"explorer\0/select,\0C:\\a\\2026,\0invoices\\1.pdf\0",
                r"C:\a\2026, invoices",
                r"C:\a\2026, invoices\1.pdf",
            ),
        ] {
            assert_eq!(read(line), Some(browse(folder, Some(item))));
        }
        assert_eq!(parse(r"C:\a,b"), browse(r"C:\a,b", None));
        // The path ends where the next option or path begins, which no name can hold.
        assert_eq!(
            parse(r"/select,C:\a\b,c.txt, /e,"),
            browse(r"C:\a", Some(r"C:\a\b,c.txt"))
        );
        assert_eq!(parse(r"/root,C:\r,s, C:\a"), browse(r"C:\a", None));
    }

    #[test]
    fn a_windows_path_leads_through_the_drive_links_without_regard_to_case() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        let profile = prefix.join("drive_c/users/user");
        fs::create_dir_all(profile.join("Downloads")).unwrap();
        fs::write(profile.join("Downloads/Photo 1.JPG"), b"x").unwrap();
        fs::write(profile.join("Downloads/照片.jpg"), b"x").unwrap();
        fs::create_dir_all(prefix.join("dosdevices")).unwrap();
        std::os::unix::fs::symlink("../drive_c", prefix.join("dosdevices/c:")).unwrap();
        let host = dir.path().join("host");
        fs::create_dir_all(&host).unwrap();
        std::os::unix::fs::symlink(&host, prefix.join("dosdevices/d:")).unwrap();

        let c = prefix.join("dosdevices/c:");
        assert_eq!(
            host_path(&prefix, r"C:\users\user\Downloads\Photo 1.JPG"),
            Some(c.join("users/user/Downloads/Photo 1.JPG"))
        );
        assert_eq!(
            host_path(&prefix, r"c:\USERS\User\downloads\photo 1.jpg"),
            Some(c.join("users/user/Downloads/Photo 1.JPG")),
            "case does not count"
        );
        assert_eq!(
            host_path(&prefix, r"C:/users/user/Downloads/照片.jpg"),
            Some(c.join("users/user/Downloads/照片.jpg"))
        );
        assert_eq!(host_path(&prefix, "C:"), Some(c.clone()));
        assert_eq!(host_path(&prefix, r"C:\"), Some(c.clone()));
        assert_eq!(
            host_path(&prefix, r"D:\"),
            Some(prefix.join("dosdevices/d:"))
        );
        for nowhere in [
            r"C:\users\user\Downloads\missing.txt",
            r"E:\a",
            r"C:\users\..\users\user",
            r"C:\users\.\user",
            r"\\server\share\a",
            r"\\?\unix\etc",
            r"\\?\C:\users",
            r"users\user",
            r"C:users",
            "",
        ] {
            assert_eq!(host_path(&prefix, nowhere), None, "{nowhere}");
        }
    }
}
