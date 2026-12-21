//! Reading a Prefix's registry from the files the wine server writes (`system.reg`, `user.reg`),
//! without starting Wine: Provisioning checks must be quick and free of side effects. Only what
//! the wine server has written out is seen, which is what counts as applied (spec, Provisioning).

use std::collections::HashMap;
use std::fs;
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

/// One value of a registry key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// `REG_SZ` (and `REG_EXPAND_SZ`, written `str(2):`).
    Text(String),
    /// `REG_DWORD`.
    Number(u32),
    /// Anything else (binary, multi-string), kept unread.
    Other,
}

/// One registry file, read: where each key stands in it, and the values of the keys that were asked
/// for, as a Prefix's `system.reg` has some 17,000 keys, of which a look wants a few.
#[derive(Debug, Clone, Default)]
pub struct Hive {
    /// The architecture line, `#arch=win64`, when present.
    pub arch: Option<String>,
    /// The file's text.
    file: String,
    /// Keys by lowercased path with single backslashes.
    keys: HashMap<String, Key>,
}

/// One key of a [`Hive`].
#[derive(Debug, Clone, Default)]
struct Key {
    /// Where the lines of its values stand in the file, once for each time the file names the key.
    lines: Vec<Range<usize>>,
    /// Its values by lowercased name (`""` for the default value), once one was asked for.
    values: OnceLock<HashMap<String, Value>>,
}

/// What tells a file apart from what was there before: its device, inode, change of content and
/// length.
pub(crate) type Identity = (u64, u64, i64, i64, u64);

/// The [`Identity`] of the file at `path`; `None` when there is no file.
pub(crate) fn identity(path: &Path) -> Option<Identity> {
    let meta = fs::metadata(path).ok()?;
    Some((
        meta.dev(),
        meta.ino(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.len(),
    ))
}

/// The registry file at `path` as it is now, an empty hive when it is missing or cannot be read. A
/// file is read once, however often it is asked for, until the wine server writes it anew: the
/// steps of a Provisioning, and Doctor's checks, each look at the same two.
pub fn current(path: &Path) -> Arc<Hive> {
    type Read = HashMap<PathBuf, (Identity, Arc<Hive>)>;
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Mutex::default);
    // Told apart before it is read: one written meanwhile is another one at the next look.
    let Some(now) = identity(path) else {
        return Arc::default();
    };
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((known, hive)) = read.get(path)
        && *known == now
    {
        return Arc::clone(hive);
    }
    let Ok(hive) = Hive::read(path).map(Arc::new) else {
        return Arc::default();
    };
    read.insert(path.to_owned(), (now, Arc::clone(&hive)));
    hive
}

impl Hive {
    /// Reads a registry file; a missing file is an empty hive.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => {
                Ok(Self::of(String::from_utf8(bytes).unwrap_or_else(|e| {
                    String::from_utf8_lossy(e.as_bytes()).into_owned()
                })))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Reads the text of a registry file.
    pub fn parse(text: &str) -> Self {
        Self::of(text.to_owned())
    }

    fn of(file: String) -> Self {
        let mut arch = None;
        let mut keys: HashMap<String, Key> = HashMap::new();
        // The key whose lines the loop is at, and where they began.
        let mut open: Option<(String, usize)> = None;
        let mut close = |open: Option<(String, usize)>, end: usize| {
            if let Some((key, start)) = open {
                keys.entry(key).or_default().lines.push(start..end);
            }
        };
        let mut start = 0;
        for line in file.split_inclusive('\n') {
            let end = start + line.len();
            if let Some(rest) = line.strip_prefix('[') {
                // `[Software\\Wine\\Drivers] 1734213742`
                let key = rest
                    .rfind(']')
                    .map(|bracket| unescape(&rest[..bracket]).to_lowercase());
                close(open.take(), start);
                open = key.map(|key| (key, end));
            } else if let Some(line) = line.strip_prefix("#arch=") {
                arch = Some(line.trim().to_owned());
            }
            start = end;
        }
        close(open, start);
        Self { arch, file, keys }
    }

    /// The values of a key, by its path (single backslashes), read from the file's text the first
    /// time; a value named twice is the later one.
    fn key(&self, key: &str) -> Option<&HashMap<String, Value>> {
        let key = self.keys.get(&key.trim_matches('\\').to_lowercase())?;
        Some(key.values.get_or_init(|| {
            key.lines
                .iter()
                .flat_map(|lines| self.file[lines.clone()].lines())
                .filter_map(split_value)
                .map(|(name, value)| (name.to_lowercase(), value))
                .collect()
        }))
    }

    /// A value, by key path (single backslashes) and name; both are matched without regard to
    /// case, as Windows does.
    pub fn value(&self, key: &str, name: &str) -> Option<&Value> {
        self.key(key)?.get(&name.to_lowercase())
    }

    /// Every value of a key, by lowercased name; none for a key the hive lacks.
    pub fn values(&self, key: &str) -> impl Iterator<Item = (&str, &Value)> {
        self.key(key)
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.as_str(), value))
    }

    /// Whether the hive has the key, by path (single backslashes), matched without regard to case.
    /// Wine writes out only keys with values of their own (a key with subkeys alone is not in the
    /// file), so a key that holds nothing but subkeys reads as absent.
    pub fn has_key(&self, key: &str) -> bool {
        self.keys
            .contains_key(&key.trim_matches('\\').to_lowercase())
    }

    /// A text value.
    pub fn text(&self, key: &str, name: &str) -> Option<&str> {
        match self.value(key, name)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// Splits `"Name"="value"`, `@="value"` or `"Name"=dword:00000001` into its name and value.
fn split_value(line: &str) -> Option<(String, Value)> {
    let (name, rest) = if let Some(rest) = line.strip_prefix('@') {
        (String::new(), rest)
    } else {
        let rest = line.strip_prefix('"')?;
        let end = closing_quote(rest)?;
        (unescape(&rest[..end]), &rest[end + 1..])
    };
    let data = rest.strip_prefix('=')?;
    let value = if let Some(text) = data
        .strip_prefix("str(2):")
        .or(Some(data))
        .and_then(|d| d.strip_prefix('"'))
    {
        let end = closing_quote(text)?;
        Value::Text(unescape(&text[..end]))
    } else if let Some(hex) = data.strip_prefix("dword:") {
        u32::from_str_radix(hex.trim(), 16).map_or(Value::Other, Value::Number)
    } else {
        Value::Other
    };
    Some((name, value))
}

/// The index of the quote that ends a quoted string, skipping escaped characters.
fn closing_quote(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(i),
            _ => {}
        }
    }
    None
}

/// Undoes the wine server's escapes: `\\`, `\"`, `\n`, `\r`, `\t`, `\0` and `\xHHHH`, which is one
/// UTF-16 unit: a character outside the Basic Multilingual Plane comes as two of them in a row, and
/// half of such a pair alone is read as U+FFFD.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(escape) = rest.find('\\') {
        out.push_str(&rest[..escape]);
        let mut after = rest[escape + 1..].chars();
        match after.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some('x') => {
                let mut units = Vec::new();
                let mut next = Some(after.as_str());
                while let Some(text) = next {
                    let digits = text.bytes().take(4).take_while(u8::is_ascii_hexdigit);
                    let (hex, left) = text.split_at(digits.count());
                    units.extend(u16::from_str_radix(hex, 16).ok());
                    after = left.chars();
                    next = left.strip_prefix(r"\x");
                }
                out.push_str(&String::from_utf16_lossy(&units));
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
        rest = after.as_str();
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER_REG: &str = r#"WINE REGISTRY Version 2
;; All keys relative to \\User\\S-1-5-21-0-0-0-1000

#arch=win64

[Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\YaLineStandIn] 1734213742
#time=1db4e2d3a1b2c3d
"DisplayName"="Stand-in"
"DisplayVersion"="1.0.0"
"InstallLocation"="C:\\users\\tester\\AppData\\Local\\YaLineStandIn\\bin"
"NoModify"=dword:00000001

[Software\\Wine\\DllOverrides] 1734213742
#time=1db4e2d3a1b2c3d
"winemenubuilder.exe"=""

[Software\\Wine\\Drivers] 1734213742
#time=1db4e2d3a1b2c3d
"Graphics"="x11"
@="default \"quoted\""
"Path"=str(2):"%SystemRoot%\\x"
"Wide"="caf\xe9 \x4e2d"
"Blob"=hex:01,02,\
  03
"#;

    #[test]
    fn values_are_read_by_key_and_name_in_any_case() {
        let hive = Hive::parse(USER_REG);
        assert_eq!(hive.arch.as_deref(), Some("win64"));
        let uninstall = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\YaLineStandIn";
        assert_eq!(hive.text(uninstall, "DisplayVersion"), Some("1.0.0"));
        assert_eq!(
            hive.text(&uninstall.to_uppercase(), "displayversion"),
            Some("1.0.0")
        );
        assert_eq!(
            hive.text(uninstall, "InstallLocation"),
            Some(r"C:\users\tester\AppData\Local\YaLineStandIn\bin")
        );
        assert_eq!(hive.value(uninstall, "NoModify"), Some(&Value::Number(1)));
        assert_eq!(
            hive.text(r"Software\Wine\DllOverrides", "winemenubuilder.exe"),
            Some("")
        );
        let drivers = r"\Software\Wine\Drivers\";
        assert_eq!(hive.text(drivers, "Graphics"), Some("x11"));
        assert_eq!(hive.text(drivers, ""), Some("default \"quoted\""));
        assert_eq!(hive.text(drivers, "Path"), Some(r"%SystemRoot%\x"));
        assert_eq!(hive.text(drivers, "Wide"), Some("café 中"));
        assert_eq!(hive.value(drivers, "Blob"), Some(&Value::Other));
        assert_eq!(hive.value(drivers, "Missing"), None);
        assert_eq!(hive.value(r"Software\Nowhere", "Graphics"), None);
    }

    #[test]
    fn a_key_the_file_names_twice_has_the_values_of_both_and_the_later_of_one_named_twice() {
        let hive = Hive::parse(
            "[Software\\\\Twice] 1\n\"First\"=\"1\"\n\"Both\"=\"1\"\n\n\
             [Software\\\\Empty] 1\n\n[no bracket\n\"Nowhere\"=\"1\"\n\n\
             [SOFTWARE\\\\twice] 2\n\"both\"=\"2\"\n\"Last\"=\"2\"",
        );
        let mut values: Vec<_> = hive.values(r"Software\Twice").collect();
        values.sort_by_key(|(name, _)| *name);
        let text = |text: &str| Value::Text(text.to_owned());
        assert_eq!(
            values,
            [
                ("both", &text("2")),
                ("first", &text("1")),
                ("last", &text("2"))
            ]
        );
        assert!(hive.has_key(r"software\empty"));
        assert_eq!(hive.values(r"Software\Empty").count(), 0);
        assert_eq!(hive.keys.len(), 2, "{:?}", hive.keys);
    }

    #[test]
    fn a_character_the_server_writes_as_two_units_is_read_as_one() {
        let hive = Hive::parse(
            r#"[Software\\\xd842\xdfb7\x7530] 1734213742
"\xd842\xdfb7\x7530"="Z:\\home\\\xd842\xdfb7\x7530\\bin"
"Half"="\xd842."
"#,
        );
        let key = "Software\\\u{20bb7}\u{7530}";
        assert_eq!(
            hive.text(key, "\u{20bb7}\u{7530}"),
            Some("Z:\\home\\\u{20bb7}\u{7530}\\bin")
        );
        // Windows allows half a character in a name.
        assert_eq!(hive.text(key, "Half"), Some("\u{fffd}."));
    }

    #[test]
    fn a_missing_file_is_an_empty_hive() {
        let missing = Path::new("/nonexistent/user.reg");
        for hive in [&Hive::read(missing).unwrap(), &*current(missing)] {
            assert_eq!(hive.arch, None);
            assert!(hive.keys.is_empty());
        }
    }

    #[test]
    fn a_file_is_read_again_once_it_was_written_anew_and_not_before() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.reg");
        // As the wine server writes it: a new file, put in the old one's place.
        let write = |version: &str| {
            let text = USER_REG.replace("1.0.0", version);
            fs::write(dir.path().join("new"), text).unwrap();
            fs::rename(dir.path().join("new"), &path).unwrap();
        };
        let version = |hive: &Hive| {
            let uninstall = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\YaLineStandIn";
            hive.text(uninstall, "DisplayVersion").map(str::to_owned)
        };
        write("1.0.0");
        let first = current(&path);
        assert_eq!(version(&first).as_deref(), Some("1.0.0"));
        assert!(Arc::ptr_eq(&first, &current(&path)), "read again");
        write("2.0.0");
        assert_eq!(version(&current(&path)).as_deref(), Some("2.0.0"));
        assert_eq!(version(&first).as_deref(), Some("1.0.0"));
        fs::remove_file(&path).unwrap();
        assert_eq!(version(&current(&path)), None);
    }
}
