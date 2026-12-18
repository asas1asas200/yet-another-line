//! Reading a Prefix's registry from the files the wine server writes (`system.reg`, `user.reg`),
//! without starting Wine: Provisioning checks must be quick and free of side effects. Only what
//! the wine server has written out is seen, which is what counts as applied (spec, Provisioning).

use std::collections::HashMap;
use std::path::Path;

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

/// One registry file, read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hive {
    /// The architecture line, `#arch=win64`, when present.
    pub arch: Option<String>,
    /// Keys by lowercased path with single backslashes; values by lowercased name (`""` for the
    /// default value).
    keys: HashMap<String, HashMap<String, Value>>,
}

impl Hive {
    /// Reads a registry file; a missing file is an empty hive.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Reads the text of a registry file.
    pub fn parse(text: &str) -> Self {
        let mut hive = Self::default();
        let mut current: Option<String> = None;
        for line in text.lines() {
            if let Some(arch) = line.strip_prefix("#arch=") {
                hive.arch = Some(arch.trim().to_owned());
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                // `[Software\\Wine\\Drivers] 1734213742`
                current = rest
                    .rfind(']')
                    .map(|end| unescape(&rest[..end]).to_lowercase());
                if let Some(key) = &current {
                    hive.keys.entry(key.clone()).or_default();
                }
                continue;
            }
            let Some(key) = &current else { continue };
            let Some((name, value)) = split_value(line) else {
                continue;
            };
            hive.keys
                .entry(key.clone())
                .or_default()
                .insert(name.to_lowercase(), value);
        }
        hive
    }

    /// A value, by key path (single backslashes) and name; both are matched without regard to
    /// case, as Windows does.
    pub fn value(&self, key: &str, name: &str) -> Option<&Value> {
        self.keys
            .get(&key.trim_matches('\\').to_lowercase())?
            .get(&name.to_lowercase())
    }

    /// Every value of a key, by lowercased name; none for a key the hive lacks.
    pub fn values(&self, key: &str) -> impl Iterator<Item = (&str, &Value)> {
        self.keys
            .get(&key.trim_matches('\\').to_lowercase())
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

/// Undoes the wine server's escapes: `\\`, `\"`, `\n`, `\r`, `\t`, `\0` and `\xHHHH`.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some('x') => {
                let mut hex = String::new();
                while hex.len() < 4 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                    hex.extend(chars.next());
                }
                let unit = u32::from_str_radix(&hex, 16).ok();
                out.extend(unit.and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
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
    fn a_missing_file_is_an_empty_hive() {
        let hive = Hive::read(Path::new("/nonexistent/user.reg")).unwrap();
        assert_eq!(hive, Hive::default());
    }
}
