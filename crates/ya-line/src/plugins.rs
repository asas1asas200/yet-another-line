//! What Repair clears of a plug-in download that did not finish (ticket 40). An application that
//! downloads plug-ins by itself, as LINE does its call and media plug-ins, records the version it
//! last ran of each in its settings file; a download that did not finish leaves the version
//! recorded with a folder that holds no file, and LINE then never fetches that plug-in again, so
//! that a call ends in "Unable to download plug in". Removing the record and the empty folder made
//! LINE fetch the plug-in again. Repair does that for each such plug-in, with the application
//! stopped, after a copy of the settings file is kept in the Environment's `backups` folder; a
//! plug-in whose folder holds a file, and every other byte of the settings file, are left as they
//! are (`docs/reset.md`).
//!
//! The settings file is read in the INI format Qt writes: `[section]` lines and `key=value` lines,
//! in ASCII or UTF-8, with `\n` or `\r\n` line ends. Only the keys of the profile's section that
//! begin with its prefix are read, and only their names and values are used: the other sections
//! hold the account's data, which is Content (ADR 0006) and is not looked at.

use std::fs;
use std::path::{Path, PathBuf};

use crate::codes;
use crate::environment::Environment;
use crate::out::{Failure, Out};
use crate::profile::{Plugins, Profile};
use crate::records::Record;

/// The folder of the Environment's directory where Repair keeps the copies of settings files it
/// changed.
pub const BACKUPS: &str = "backups";

/// A plug-in's version as the settings file records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// The plug-in's name: the rest of the key after the prefix.
    pub name: String,
    /// The version recorded, unquoted.
    pub version: String,
}

/// The settings file's lines, each with its line end.
fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split_inclusive(|b| *b == b'\n')
}

/// A line without its line end and the blanks around it, and without a UTF-8 byte order mark when
/// it is the file's first.
fn content(line: &[u8], first: bool) -> &[u8] {
    let line = if first {
        line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line)
    } else {
        line
    };
    line.trim_ascii()
}

/// The name of the section a `[section]` line opens.
fn section_of(content: &[u8]) -> Option<&[u8]> {
    content.strip_prefix(b"[")?.strip_suffix(b"]")
}

/// The plug-in a line of the profile's section records: its key begins with the prefix, without
/// regard to case as Windows reads INI files, and names a plug-in after it.
fn record_of(content: &[u8], prefix: &str) -> Option<Recorded> {
    let at = content.iter().position(|b| *b == b'=')?;
    let key = content[..at].trim_ascii();
    let value = content[at + 1..].trim_ascii();
    if key.len() <= prefix.len() || !key[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes()) {
        return None;
    }
    let value = value
        .strip_prefix(b"\"")
        .and_then(|v| v.strip_suffix(b"\""))
        .unwrap_or(value);
    Some(Recorded {
        name: String::from_utf8(key[prefix.len()..].to_vec()).ok()?,
        version: String::from_utf8(value.to_vec()).ok()?,
    })
}

/// Each line of the settings file with the plug-in it records, if it is a record of the section.
fn each_line<'a>(
    text: &'a [u8],
    plugins: &'a Plugins,
) -> impl Iterator<Item = (&'a [u8], Option<Recorded>)> + 'a {
    let mut inside = false;
    lines(text).enumerate().map(move |(n, line)| {
        let content = content(line, n == 0);
        if let Some(section) = section_of(content) {
            inside = section.eq_ignore_ascii_case(plugins.section.as_bytes());
            return (line, None);
        }
        let record = inside
            .then(|| record_of(content, &plugins.key_prefix))
            .flatten();
        (line, record)
    })
}

/// The plug-ins the settings file records in the profile's section.
pub fn recorded(text: &[u8], plugins: &Plugins) -> Vec<Recorded> {
    each_line(text, plugins)
        .filter_map(|(_, record)| record)
        .collect()
}

/// The settings file without the records of the plug-ins named, every other byte as it was.
pub fn without(text: &[u8], plugins: &Plugins, names: &[String]) -> Vec<u8> {
    each_line(text, plugins)
        .filter(|(_, record)| !record.as_ref().is_some_and(|r| names.contains(&r.name)))
        .flat_map(|(line, _)| line.iter().copied())
        .collect()
}

/// Whether a name read from the settings file can be one part of a Windows path: it is not empty,
/// not `.` or `..`, and holds no separator, drive mark or control character. A record that names
/// anything else is left alone, so that no folder outside the plug-ins' is ever looked at.
fn one_part(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '/' | ':'))
}

/// Whether `path` is a folder that holds no file at any depth: a link counts as a file, and is not
/// followed.
fn holds_no_file(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_dir() {
        return false;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    entries
        .map(|entry| entry.map(|e| e.path()))
        .all(|entry| entry.is_ok_and(|path| holds_no_file(&path)))
}

/// Whether `path` is a folder itself, not a link to one.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// A plug-in Repair cleared: its record removed from the settings file, and its folders that held
/// no file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleared {
    /// The plug-in's name.
    pub name: String,
    /// Where the copy of the settings file from before is.
    pub backup: PathBuf,
}

/// Clears the plug-ins of the Environment's application whose download did not finish: for each
/// version the settings file records whose folder is not there or holds no file, the record goes
/// from the settings file, after a copy of it is kept in the Environment's [`BACKUPS`] folder, and
/// so do the version's folder and the plug-in's when they hold no file. Says what it cleared with a
/// `reset` record each. The application must not run. An application without plug-ins, a settings
/// file that is not there or not read as Qt writes it, and a plug-in whose folder holds a file are
/// left as they are; so are a settings file and plug-in folders reached through a link, so that
/// nothing outside the application's own folders is changed.
pub fn clear_stale(
    environment: &Environment,
    profile: &Profile,
    out: &mut Out,
) -> Result<Vec<Cleared>, Failure> {
    let Some(plugins) = &profile.plugins else {
        return Ok(Vec::new());
    };
    let Some(settings) = environment.host_path(&plugins.settings) else {
        return Ok(Vec::new());
    };
    if !fs::symlink_metadata(&settings).is_ok_and(|meta| meta.is_file()) {
        return Ok(Vec::new());
    }
    // A file in UTF-16, as some Windows programs write INI files, has no line the reading above
    // takes for a section, and so no record: it is left as it is.
    let Ok(text) = fs::read(&settings) else {
        return Ok(Vec::new());
    };
    let folder_of = |record: &Recorded, version: bool| {
        let mut path = format!(r"{}\{}", plugins.folder, record.name);
        if version {
            path.push('\\');
            path.push_str(&record.version);
        }
        path
    };
    // The plug-ins' folder, and each plug-in's, is a folder itself where it is there.
    let real = |windows: &str| {
        environment
            .host_path(windows)
            .is_none_or(|p| real_folder(&p))
    };
    if !real(&plugins.folder) {
        return Ok(Vec::new());
    }
    let stale: Vec<Recorded> = recorded(&text, plugins)
        .into_iter()
        .filter(|r| one_part(&r.name) && one_part(&r.version))
        .filter(|r| real(&folder_of(r, false)))
        .filter(|r| {
            environment
                .host_path(&folder_of(r, true))
                .is_none_or(|folder| holds_no_file(&folder))
        })
        .collect();
    if stale.is_empty() {
        return Ok(Vec::new());
    }
    let failed = |what: &str, e: std::io::Error| {
        Failure::new(codes::RESET_FAILED, format!("{what}: {}", e.kind()))
    };
    let backup = keep_copy(environment, &settings, &text)
        .map_err(|e| failed("a copy of the plug-ins' settings file", e))?;
    let names: Vec<String> = stale.iter().map(|r| r.name.clone()).collect();
    replace(&settings, &without(&text, plugins, &names))
        .map_err(|e| failed("the plug-ins' settings file", e))?;
    let mut cleared = Vec::new();
    for record in stale {
        for version in [true, false] {
            if let Some(folder) = environment.host_path(&folder_of(&record, version))
                && holds_no_file(&folder)
            {
                fs::remove_dir_all(&folder)
                    .map_err(|e| failed(&format!("the folder of {}", record.name), e))?;
            }
        }
        out.record(
            &Record::new(crate::reset::KIND)
                .field("level", "repair")
                .field("plugin", &record.name)
                .field("state", "cleared")
                .field("backup", backup.display().to_string()),
        );
        cleared.push(Cleared {
            name: record.name,
            backup: backup.clone(),
        });
    }
    Ok(cleared)
}

/// Keeps a copy of `text`, the settings file `settings` holds, in the Environment's [`BACKUPS`]
/// folder, under the file's name and the time, and a number when that is taken; returns its path.
fn keep_copy(environment: &Environment, settings: &Path, text: &[u8]) -> std::io::Result<PathBuf> {
    let stamp = crate::supervisor::utc_now().replace(':', "-");
    keep_copy_at(environment, settings, text, &stamp)
}

/// [`keep_copy`] at the time `stamp`: a copy never takes the place of another.
fn keep_copy_at(
    environment: &Environment,
    settings: &Path,
    text: &[u8],
    stamp: &str,
) -> std::io::Result<PathBuf> {
    let dir = environment.dir.join(BACKUPS);
    fs::create_dir_all(&dir)?;
    let name = settings
        .file_name()
        .map_or_else(|| "settings".into(), |n| n.to_string_lossy().into_owned());
    for n in 0u32.. {
        let file = if n == 0 {
            dir.join(format!("{name}.{stamp}"))
        } else {
            dir.join(format!("{name}.{stamp}.{n}"))
        };
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
        {
            Ok(mut copy) => {
                use std::io::Write as _;
                copy.write_all(text)?;
                copy.sync_all()?;
                return Ok(file);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("a free name among every number")
}

/// Writes `text` over the file at `path` at once: to a file beside it, then put in its place, so
/// that a write cut short leaves the file as it was. The file keeps its permissions.
fn replace(path: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let name = path
        .file_name()
        .map_or_else(|| "settings".into(), |n| n.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(".{name}.ya-line-new"));
    let written = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text)?;
        file.set_permissions(fs::metadata(path)?.permissions())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_plugins() -> Plugins {
        Plugins {
            folder: r"%LOCALAPPDATA%\App\Data\plugin".into(),
            settings: r"%LOCALAPPDATA%\App\Data\App.ini".into(),
            section: "global".into(),
            key_prefix: "executed_plugin_version_".into(),
        }
    }

    fn record(name: &str, version: &str) -> Recorded {
        Recorded {
            name: name.into(),
            version: version.into(),
        }
    }

    #[test]
    fn records_are_read_from_the_section_alone_without_regard_to_case() {
        let text = b"[General]\nexecuted_plugin_version_Other=1\n\
                     [GLOBAL]\r\nexecuted_plugin_version_LineCall=1.0.0.940\r\n\
                     Executed_Plugin_Version_LineMediaPlayer = \"1.2.0.671\"\r\n\
                     unrelated=2\r\nexecuted_plugin_version_=3\r\n\
                     [account]\nexecuted_plugin_version_Hidden=4\n";
        assert_eq!(
            recorded(text, &line_plugins()),
            [
                record("LineCall", "1.0.0.940"),
                record("LineMediaPlayer", "1.2.0.671")
            ]
        );
    }

    #[test]
    fn a_byte_order_mark_and_a_last_line_without_its_end_are_read() {
        let text = b"\xEF\xBB\xBF[global]\nexecuted_plugin_version_A=1";
        assert_eq!(recorded(text, &line_plugins()), [record("A", "1")]);
    }

    #[test]
    fn without_removes_the_named_records_and_keeps_every_other_byte() {
        let text: &[u8] = b"\xEF\xBB\xBF[global]\r\nexecuted_plugin_version_A=1\r\n\
                            executed_plugin_version_B=2\r\nother=x\r\n\r\n\
                            [account]\nexecuted_plugin_version_A=keep\n";
        let left = without(text, &line_plugins(), &["A".to_owned()]);
        assert_eq!(
            left,
            b"\xEF\xBB\xBF[global]\r\nexecuted_plugin_version_B=2\r\nother=x\r\n\r\n\
              [account]\nexecuted_plugin_version_A=keep\n"
        );
        // Nothing named, or a section that is not there: the same bytes.
        assert_eq!(without(text, &line_plugins(), &[]), text);
        let mut elsewhere = line_plugins();
        elsewhere.section = "missing".into();
        assert_eq!(without(text, &elsewhere, &["A".to_owned()]), text);
        // The last line, without its end, goes as a whole.
        assert_eq!(
            without(
                b"[global]\nexecuted_plugin_version_A=1",
                &line_plugins(),
                &["A".to_owned()]
            ),
            b"[global]\n"
        );
    }

    #[test]
    fn a_name_is_one_part_of_a_path() {
        for good in ["LineCall", "1.0.0.940", "a b"] {
            assert!(one_part(good), "{good}");
        }
        for bad in ["", ".", "..", r"..\x", "a/b", "c:", "a\tb"] {
            assert!(!one_part(bad), "{bad}");
        }
    }

    /// What an [`Out`] writes, shared with the test.
    #[derive(Clone, Default)]
    struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// An Environment whose Prefix has the Stand-in's data folder, and that folder.
    fn stand_in_environment() -> (tempfile::TempDir, Environment, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::Paths::under(dir.path());
        let environment = Environment::new(&paths, "default");
        let data = environment
            .prefix()
            .join("drive_c/users")
            .join(crate::environment::WINDOWS_USER)
            .join("AppData/Local/YaLineStandIn/data");
        fs::create_dir_all(&data).unwrap();
        (dir, environment, data)
    }

    #[test]
    fn repair_clears_the_plugins_whose_folder_holds_no_file_and_keeps_a_copy_first() {
        let (_dir, environment, data) = stand_in_environment();
        let profile = Profile::built_in("stand-in").unwrap();
        let plugin = data.join("plugin");
        // A version folder that holds no file; one with a file; a recorded version whose folder
        // is not there, beside a plug-in folder that holds nothing; and one whose folder is not
        // there, beside an older version that holds a file.
        fs::create_dir_all(plugin.join("Call/1.0/empty")).unwrap();
        fs::create_dir_all(plugin.join("Media/2.0")).unwrap();
        fs::write(plugin.join("Media/2.0/media.dll"), "x").unwrap();
        fs::create_dir_all(plugin.join("Gone")).unwrap();
        fs::create_dir_all(plugin.join("Old/1.0")).unwrap();
        fs::write(plugin.join("Old/1.0/old.dll"), "x").unwrap();
        fs::write(plugin.join("plugin.bin"), "x").unwrap();
        let before: &[u8] = b"[global]\r\nexecuted_plugin_version_Call=1.0\r\n\
                              executed_plugin_version_Media=2.0\r\n\
                              executed_plugin_version_Gone=3.0\r\n\
                              executed_plugin_version_Old=2.0\r\n\
                              executed_plugin_version_..=1\r\n\
                              [account]\r\nexecuted_plugin_version_Call=keep\r\n";
        let settings = data.join("stand-in.ini");
        fs::write(&settings, before).unwrap();

        let buf = Shared::default();
        let mut out = Out::to(Box::new(buf.clone()));
        let cleared = clear_stale(&environment, &profile, &mut out).unwrap();
        let names: Vec<&str> = cleared.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Call", "Gone", "Old"]);
        assert_eq!(
            fs::read(&settings).unwrap(),
            b"[global]\r\nexecuted_plugin_version_Media=2.0\r\n\
              executed_plugin_version_..=1\r\n\
              [account]\r\nexecuted_plugin_version_Call=keep\r\n"
        );
        // The copy is of the file as it was, in the Environment's own folder.
        let backup = &cleared[0].backup;
        assert!(
            backup.starts_with(environment.dir.join(BACKUPS)),
            "{backup:?}"
        );
        assert_eq!(fs::read(backup).unwrap(), before);
        assert!(cleared.iter().all(|c| c.backup == *backup));
        // Folders that held no file are gone; every file is where it was.
        assert!(!plugin.join("Call").exists());
        assert!(!plugin.join("Gone").exists());
        assert!(plugin.join("Old/1.0/old.dll").is_file());
        assert!(plugin.join("Media/2.0/media.dll").is_file());
        assert!(plugin.join("plugin.bin").is_file());
        // Each is said, by its name, with where the copy is.
        let said = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert_eq!(
            said.matches("@@reset level=repair plugin=").count(),
            3,
            "{said}"
        );
        assert!(
            said.contains(&format!(
                "@@reset level=repair plugin=Call state=cleared backup={}",
                backup.display()
            )),
            "{said}"
        );

        // A second Repair finds nothing to clear, and keeps no copy.
        let again = clear_stale(&environment, &profile, &mut out).unwrap();
        assert!(again.is_empty());
        assert_eq!(
            fs::read_dir(environment.dir.join(BACKUPS)).unwrap().count(),
            1
        );
    }

    #[test]
    fn nothing_is_changed_without_a_stale_plugin_or_a_settings_file_read_as_qt_writes_it() {
        let (_dir, environment, data) = stand_in_environment();
        let profile = Profile::built_in("stand-in").unwrap();
        let mut out = Out::to(Box::new(std::io::sink()));
        // No settings file.
        assert!(
            clear_stale(&environment, &profile, &mut out)
                .unwrap()
                .is_empty()
        );
        // UTF-16, which is not read.
        let settings = data.join("stand-in.ini");
        let utf16: Vec<u8> = b"\xFF\xFE"
            .iter()
            .copied()
            .chain(
                "[global]\r\nexecuted_plugin_version_Call=1.0\r\n"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            )
            .collect();
        fs::write(&settings, &utf16).unwrap();
        assert!(
            clear_stale(&environment, &profile, &mut out)
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(&settings).unwrap(), utf16);
        // Every recorded plug-in has its files.
        fs::create_dir_all(data.join("plugin/Call/1.0")).unwrap();
        fs::write(data.join("plugin/Call/1.0/call.dll"), "x").unwrap();
        let text = b"[global]\nexecuted_plugin_version_Call=1.0\n";
        fs::write(&settings, text).unwrap();
        assert!(
            clear_stale(&environment, &profile, &mut out)
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(&settings).unwrap(), text);
        assert!(!environment.dir.join(BACKUPS).exists());
        // A plug-in folder, or a settings file, reached through a link.
        fs::write(&settings, b"[global]\nexecuted_plugin_version_Linked=1.0\n").unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        fs::create_dir_all(elsewhere.path().join("1.0")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), data.join("plugin/Linked")).unwrap();
        assert!(
            clear_stale(&environment, &profile, &mut out)
                .unwrap()
                .is_empty()
        );
        assert!(elsewhere.path().join("1.0").is_dir());
        fs::remove_file(data.join("plugin/Linked")).unwrap();
        let real_settings = elsewhere.path().join("real.ini");
        fs::write(
            &real_settings,
            b"[global]\nexecuted_plugin_version_Gone=1.0\n",
        )
        .unwrap();
        fs::remove_file(&settings).unwrap();
        std::os::unix::fs::symlink(&real_settings, &settings).unwrap();
        assert!(
            clear_stale(&environment, &profile, &mut out)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            fs::read(&real_settings).unwrap(),
            b"[global]\nexecuted_plugin_version_Gone=1.0\n"
        );
        fs::remove_file(&settings).unwrap();
        // The plug-ins' folder itself reached through a link.
        fs::write(&settings, b"[global]\nexecuted_plugin_version_Away=1.0\n").unwrap();
        fs::create_dir_all(elsewhere.path().join("plugin/Away/1.0")).unwrap();
        fs::rename(data.join("plugin"), data.join("plugin.real")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path().join("plugin"), data.join("plugin")).unwrap();
        assert!(
            clear_stale(&environment, &profile, &mut out)
                .unwrap()
                .is_empty()
        );
        assert!(elsewhere.path().join("plugin/Away/1.0").is_dir());
        assert_eq!(
            fs::read(&settings).unwrap(),
            b"[global]\nexecuted_plugin_version_Away=1.0\n"
        );
        // A profile without plug-ins.
        let mut plain = profile.clone();
        plain.plugins = None;
        fs::write(&settings, b"[global]\nexecuted_plugin_version_Gone=1.0\n").unwrap();
        assert!(
            clear_stale(&environment, &plain, &mut out)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn copies_kept_in_one_second_never_take_each_others_place() {
        let (_dir, environment, data) = stand_in_environment();
        let settings = data.join("stand-in.ini");
        let stamp = "2026-12-18T01-02-03Z";
        let first = keep_copy_at(&environment, &settings, b"one", stamp).unwrap();
        let second = keep_copy_at(&environment, &settings, b"two", stamp).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
        assert_eq!(
            first.file_name().unwrap(),
            "stand-in.ini.2026-12-18T01-02-03Z"
        );
    }

    #[test]
    fn a_folder_holds_no_file_only_when_nothing_below_it_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("plugin");
        fs::create_dir_all(root.join("A/1/empty")).unwrap();
        assert!(holds_no_file(&root.join("A")));
        fs::write(root.join("A/1/empty/file"), "x").unwrap();
        assert!(!holds_no_file(&root.join("A")));
        // A link is a file, and is not followed, even to a folder that holds nothing.
        fs::create_dir_all(root.join("B")).unwrap();
        fs::create_dir_all(dir.path().join("nothing")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("nothing"), root.join("B/link")).unwrap();
        assert!(!holds_no_file(&root.join("B")));
        assert!(!holds_no_file(&root.join("B/link")));
        // What is not there, or is a file, is no folder that holds no file.
        assert!(!holds_no_file(&root.join("missing")));
        assert!(!holds_no_file(&root.join("A/1/empty/file")));
    }
}
