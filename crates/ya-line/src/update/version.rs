//! Versions of ya-line as releases name them, ordered as Semantic Versioning 2.0.0 orders them: a
//! release `MAJOR.MINOR.PATCH`, a release candidate before it such as `1.1.0-rc.1`, and a build's
//! own version, whose build metadata after `+` plays no part in the order.

use std::cmp::Ordering;
use std::fmt;

/// A version: `MAJOR.MINOR.PATCH`, then pre-release identifiers after `-` for a release candidate.
/// Build metadata is read past and not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    core: (u64, u64, u64),
    pre: Vec<Identifier>,
}

/// One pre-release identifier: a number, compared as one, or text, compared by its ASCII bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Identifier {
    Number(u64),
    Text(String),
}

/// The most digits a number of a version may have: more is no version a release names.
const DIGITS: usize = 18;

impl Version {
    /// Reads a version. Each number has no leading zero; identifiers are ASCII letters, digits and
    /// hyphens, none empty, and a numeric pre-release identifier has no leading zero either.
    pub fn parse(text: &str) -> Result<Self, String> {
        let wrong = || format!("{text:?} is not a version written as MAJOR.MINOR.PATCH");
        let (rest, build) = match text.split_once('+') {
            Some((rest, build)) => (rest, Some(build)),
            None => (text, None),
        };
        if let Some(build) = build
            && !build.split('.').all(is_identifier)
        {
            return Err(wrong());
        }
        let (core, pre) = match rest.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (rest, None),
        };
        let mut numbers = core.split('.').map(number);
        let (Some(Some(major)), Some(Some(minor)), Some(Some(patch)), None) = (
            numbers.next(),
            numbers.next(),
            numbers.next(),
            numbers.next(),
        ) else {
            return Err(wrong());
        };
        let mut identifiers = Vec::new();
        if let Some(pre) = pre {
            for part in pre.split('.') {
                if !is_identifier(part) {
                    return Err(wrong());
                }
                if part.bytes().all(|b| b.is_ascii_digit()) {
                    identifiers.push(Identifier::Number(number(part).ok_or_else(wrong)?));
                } else {
                    identifiers.push(Identifier::Text(part.to_owned()));
                }
            }
        }
        Ok(Self {
            core: (major, minor, patch),
            pre: identifiers,
        })
    }

    /// The version of this build of ya-line, without its build identifier.
    pub fn this() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("Cargo's version of ya-line is a version")
    }

    /// Whether it is a release, not a release candidate or another pre-release.
    pub fn is_release(&self) -> bool {
        self.pre.is_empty()
    }
}

/// A number of a version: digits without a leading zero, at most [`DIGITS`] of them.
fn number(text: &str) -> Option<u64> {
    let plain = !text.is_empty()
        && text.len() <= DIGITS
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain.then(|| text.parse().ok()).flatten()
}

/// An identifier of a pre-release or of build metadata: ASCII letters, digits and hyphens.
fn is_identifier(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A pre-release comes before the release of its version.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let order = match (a, b) {
                            (Identifier::Number(a), Identifier::Number(b)) => a.cmp(b),
                            (Identifier::Text(a), Identifier::Text(b)) => a.cmp(b),
                            (Identifier::Number(_), Identifier::Text(_)) => Ordering::Less,
                            (Identifier::Text(_), Identifier::Number(_)) => Ordering::Greater,
                        };
                        if order != Ordering::Equal {
                            return order;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (major, minor, patch) = self.core;
        write!(f, "{major}.{minor}.{patch}")?;
        for (i, identifier) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match identifier {
                Identifier::Number(n) => write!(f, "{n}")?,
                Identifier::Text(t) => f.write_str(t)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_are_read_as_releases_name_them() {
        assert_eq!(v("1.0.0").to_string(), "1.0.0");
        assert_eq!(v("1.10.0-rc.1").to_string(), "1.10.0-rc.1");
        assert_eq!(v("0.1.0+1a2b3c4d5e6f").to_string(), "0.1.0");
        assert_eq!(v("2.0.0-rc.2+abc.dirty").to_string(), "2.0.0-rc.2");
        assert!(v("1.0.0").is_release());
        assert!(!v("1.0.0-rc.1").is_release());
        for wrong in [
            "",
            "1",
            "1.0",
            "1.0.0.0",
            "01.0.0",
            "1.00.0",
            "1.0.0-",
            "1.0.0-rc..1",
            "1.0.0-rc.01",
            "1.0.0+",
            "1.0.0+a..b",
            "v1.0.0",
            "1.0.0 ",
            "1.0.0-rc_1",
            "1234567890123456789.0.0",
        ] {
            assert!(Version::parse(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn versions_are_ordered_as_semantic_versioning_orders_them() {
        // The example of the specification, each before the next.
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1",
            "1.1.0-rc.1",
            "1.1.0-rc.2",
            "1.1.0-rc.10",
            "1.1.0",
            "1.10.0",
            "2.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
            assert!(v(pair[1]) > v(pair[0]), "{} > {}", pair[1], pair[0]);
        }
        // Build metadata plays no part.
        assert_eq!(v("1.0.0+a").cmp(&v("1.0.0+b")), Ordering::Equal);
        assert_eq!(v("1.0.0"), v("1.0.0+anything"));
    }

    #[test]
    fn this_build_has_a_version() {
        assert_eq!(Version::this().to_string(), env!("CARGO_PKG_VERSION"));
    }
}
