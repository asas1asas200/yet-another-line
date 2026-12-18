//! The Managed runtimes ya-line keeps (ticket 29): the one the setting's `recommended` stands for
//! on this Host, and the one before it, as `.kept.toml` in the Runtimes directory names them. Every
//! change to the file is made holding the Runtimes' install lock, reading it again first, so that
//! an update, a Rollback and a Provisioning never undo one another's.
//!
//! The Compatibility list in use names the Runtime the project recommends today; the Runtime
//! ya-line runs applications on moves to it only when the user agrees to the update. Until then
//! `recommended` stands for the Current runtime this file names. The Previous runtime is the one
//! the last update or Rollback moved away from: it stays installed, so that Rollback needs no
//! download. A Host without the file has had no Runtime installed as recommended yet, and the
//! list's recommended Runtime is the one to install.

use std::collections::BTreeSet;
use std::fs;

use toml_edit::{DocumentMut, value};

use crate::codes;
use crate::environment::write_atomically;
use crate::out::Failure;
use crate::paths::Paths;

use super::manifest;

/// The file's name in the Runtimes directory: no Runtime's identifier starts with a dot.
pub const FILE: &str = ".kept.toml";

/// The Current and the Previous runtime, by identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The Managed runtime `recommended` stands for.
    pub current: Option<String>,
    /// The one the last update or Rollback moved away from.
    pub previous: Option<String>,
}

impl Kept {
    /// Reads the file; one that is not there, or that does not read as one, is empty, and
    /// an identifier that is not one is left out.
    pub fn read(paths: &Paths) -> Self {
        let Ok(text) = fs::read_to_string(paths.runtimes().join(FILE)) else {
            return Self::default();
        };
        Self::parse(&text)
    }

    /// Reads the file's text, as [`Kept::read`] does.
    pub fn parse(text: &str) -> Self {
        let Ok(doc) = text.parse::<DocumentMut>() else {
            return Self::default();
        };
        let id = |key: &str| {
            doc.get(key)
                .and_then(|item| item.as_str())
                .filter(|id| manifest::is_id(id))
                .map(str::to_owned)
        };
        let current = id("current");
        let previous = id("previous").filter(|p| Some(p) != current.as_ref());
        Self { current, previous }
    }

    /// The file's text.
    pub fn text(&self) -> String {
        let mut doc = DocumentMut::new();
        if let Some(current) = &self.current {
            doc.insert("current", value(current.as_str()));
        }
        if let Some(previous) = &self.previous {
            doc.insert("previous", value(previous.as_str()));
        }
        doc.to_string()
    }

    /// Writes the file whole or not at all. The caller holds the install lock.
    pub fn write(&self, paths: &Paths) -> Result<(), Failure> {
        let dir = paths.runtimes();
        let unwritable = |e: std::io::Error| {
            Failure::new(codes::RUNTIME_UNWRITABLE, format!("{FILE}: {}", e.kind()))
        };
        fs::create_dir_all(&dir).map_err(unwritable)?;
        write_atomically(&dir.join(FILE), &self.text())
            .map_err(|_| unwritable(std::io::ErrorKind::Other.into()))
    }

    /// What is kept after an update to `new`, moving away from `from`, the Managed runtime in use
    /// before it, if any: `new` is the Current runtime, and the one before it the Previous, which
    /// is `from`, or the Current one when `from` is none or `new` itself. An update to the Current
    /// runtime changes nothing.
    pub fn updated(&self, new: &str, from: Option<&str>) -> Self {
        if self.current.as_deref() == Some(new) {
            return self.clone();
        }
        let previous = from
            .filter(|from| *from != new)
            .map(str::to_owned)
            .or_else(|| self.current.clone())
            .filter(|p| p != new);
        Self {
            current: Some(new.to_owned()),
            previous,
        }
    }

    /// What is kept after a Rollback: the Previous runtime becomes the Current one, and the
    /// Current one the Previous; `None` when there is no Previous runtime.
    pub fn rolled_back(&self) -> Option<Self> {
        let previous = self.previous.clone()?;
        Some(Self {
            current: Some(previous),
            previous: self.current.clone(),
        })
    }
}

/// The installed Managed runtimes to remove, given those to keep: every other one.
pub fn to_remove(installed: &[String], keep: &BTreeSet<String>) -> Vec<String> {
    installed
        .iter()
        .filter(|id| !keep.contains(*id))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(current: Option<&str>, previous: Option<&str>) -> Kept {
        Kept {
            current: current.map(str::to_owned),
            previous: previous.map(str::to_owned),
        }
    }

    #[test]
    fn the_file_reads_back_as_it_was_written() {
        for s in [
            kept(None, None),
            kept(Some("wine-a"), None),
            kept(Some("wine-b"), Some("wine-a")),
        ] {
            assert_eq!(Kept::parse(&s.text()), s);
        }
    }

    #[test]
    fn what_does_not_read_is_nothing_kept() {
        assert_eq!(Kept::parse("not toml ["), Kept::default());
        assert_eq!(Kept::parse("current = 3"), Kept::default());
        assert_eq!(
            Kept::parse("current = \"../x\"\nprevious = \"wine-a\""),
            kept(None, Some("wine-a"))
        );
        // A Previous runtime that is the Current one is none.
        assert_eq!(
            Kept::parse("current = \"wine-a\"\nprevious = \"wine-a\""),
            kept(Some("wine-a"), None)
        );
    }

    #[test]
    fn an_update_keeps_the_runtime_it_moves_away_from() {
        let first = Kept::default().updated("wine-a", None);
        assert_eq!(first, kept(Some("wine-a"), None));
        let second = first.updated("wine-b", Some("wine-a"));
        assert_eq!(second, kept(Some("wine-b"), Some("wine-a")));
        // From an explicitly selected Runtime, that one is the Previous.
        assert_eq!(
            second.updated("wine-c", Some("wine-x")),
            kept(Some("wine-c"), Some("wine-x"))
        );
        // From the System runtime or a path (no Managed runtime in use), the Current one is.
        assert_eq!(
            second.updated("wine-c", None),
            kept(Some("wine-c"), Some("wine-b"))
        );
        // An update to the Current runtime changes nothing.
        assert_eq!(second.updated("wine-b", Some("wine-b")), second);
        assert_eq!(second.updated("wine-b", None), second);
        // One to a Runtime that is in use but not yet the Current one makes it the Current one: as
        // with nothing recorded and the recommended Runtime installed already, or a Runtime
        // selected by identifier that the list now recommends.
        assert_eq!(
            Kept::default().updated("wine-b", Some("wine-b")),
            kept(Some("wine-b"), None)
        );
        assert_eq!(
            kept(Some("wine-a"), None).updated("wine-b", Some("wine-b")),
            kept(Some("wine-b"), Some("wine-a"))
        );
    }

    #[test]
    fn a_rollback_swaps_the_current_and_the_previous_runtime() {
        let s = kept(Some("wine-b"), Some("wine-a"));
        let back = s.rolled_back().expect("a Previous runtime");
        assert_eq!(back, kept(Some("wine-a"), Some("wine-b")));
        assert_eq!(back.rolled_back(), Some(s));
        assert_eq!(kept(Some("wine-a"), None).rolled_back(), None);
    }

    #[test]
    fn every_runtime_not_kept_is_removed() {
        let installed: Vec<String> = ["wine-a", "wine-b", "wine-c"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let keep: BTreeSet<String> = ["wine-b", "wine-c", "wine-z"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(to_remove(&installed, &keep), vec!["wine-a".to_owned()]);
        assert!(to_remove(&installed, &installed.iter().cloned().collect()).is_empty());
    }
}
