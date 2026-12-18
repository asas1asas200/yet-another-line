//! `ya-line about` (ticket 32): ya-line's version and licence, and the components it ships with,
//! each with its version and licence, as the build that made the AppImage listed them
//! (`packaging/appimage/components.mjs`, `docs/appimage.md`). The list is a file of the image,
//! beside the programs; a ya-line that runs from no image, such as a development build, has none
//! and says so.

use std::path::Path;

use crate::out::{Failure, Out};
use crate::records::Record;

/// The record kind of `ya-line about`.
pub const KIND: &str = "about";
/// The record kind of one component.
pub const COMPONENT: &str = "component";
/// The record kind of the credit a font ya-line offers asks for (`docs/fonts.md`).
pub const ATTRIBUTION: &str = "attribution";
/// Where the list is, from the root of the tree the programs are in.
pub const LIST: &str = "usr/share/ya-line/components.tsv";
/// Where the licence texts of the components are, from the same root.
pub const TEXTS: &str = "usr/share/ya-line/licences";
/// ya-line's licence, by its SPDX name.
pub const LICENCE: &str = "MIT";
/// ya-line's licence text.
pub const LICENCE_TEXT: &str = include_str!("../../../LICENSE");

/// One component the image carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// What it is part of: `ya-line`, `window`, `frontend`, `library` or `image`.
    pub group: String,
    pub name: String,
    pub version: String,
    pub licence: String,
    /// Where the source of the build is, for a component that says (the Runtime the full variant
    /// carries); empty for others.
    pub source: String,
}

/// What became of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum List {
    /// This ya-line runs from no tree that carries one.
    None,
    /// The components, in the list's order.
    Read(Vec<Component>),
    /// There is one, but it cannot be read, or a line of it is no component: why.
    Unreadable(String),
}

/// The list of the tree the program at `exe` is in.
pub fn list_for(exe: &Path) -> List {
    let Some(file) = crate::appimage::tree_of(exe).map(|root| root.join(LIST)) else {
        return List::None;
    };
    match std::fs::read_to_string(&file) {
        Ok(text) => parse(&text).map_or_else(List::Unreadable, List::Read),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => List::None,
        Err(e) => List::Unreadable(format!("{LIST}: {}", e.kind())),
    }
}

/// The components of a list: one a line, its group, name, version and licence separated by tabs,
/// and where its source is when it says, none of them empty.
pub fn parse(text: &str) -> Result<Vec<Component>, String> {
    let mut list = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let whole = fields.iter().all(|field| !field.trim().is_empty());
        match fields.as_slice() {
            [group, name, version, licence, rest @ ..] if whole && rest.len() <= 1 => {
                list.push(Component {
                    group: (*group).to_owned(),
                    name: (*name).to_owned(),
                    version: (*version).to_owned(),
                    licence: (*licence).to_owned(),
                    source: rest.first().map(|s| (*s).to_owned()).unwrap_or_default(),
                });
            }
            _ => return Err(format!("{LIST}, line {}: no component", number + 1)),
        }
    }
    Ok(list)
}

/// `ya-line about`: a record of ya-line's version and licence and of how many components the list
/// names (`none` when this ya-line has no list, `unreadable` with the reason when it cannot be
/// read), a record for each component, one for the credit each font ya-line offers asks for, and
/// ya-line's licence text.
pub fn about(out: &mut Out) -> Result<(), Failure> {
    let list = std::env::current_exe().map_or(List::None, |exe| list_for(&exe));
    let mut record = Record::new(KIND)
        .field("version", crate::version::VERSION)
        .field("licence", LICENCE);
    record = match &list {
        List::None => record.field("components", "none"),
        List::Read(components) => record
            .field("components", components.len().to_string())
            .field("texts", TEXTS),
        List::Unreadable(why) => record
            .field("components", "unreadable")
            .field("reason", why.as_str()),
    };
    out.record(&record);
    if let List::Read(components) = &list {
        for component in components {
            let mut record = Record::new(COMPONENT)
                .field("group", component.group.as_str())
                .field("name", component.name.as_str())
                .field("version", component.version.as_str())
                .field("licence", component.licence.as_str());
            if !component.source.is_empty() {
                record = record.field("source", component.source.as_str());
            }
            out.record(&record);
        }
    }
    // The fonts ya-line downloads are no part of the image, and their licences may ask for credit.
    for offer in crate::fonts::OFFERS {
        if let Some(text) = offer.attribution {
            out.record(
                &Record::new(ATTRIBUTION)
                    .field("name", offer.name)
                    .field("licence", offer.licence)
                    .field("licence.url", offer.licence_url)
                    .field("text", text),
            );
        }
    }
    out.text(LICENCE_TEXT.trim_end());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_found_beside_the_images_programs_and_nowhere_else() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ya-line.AppDir");
        std::fs::create_dir_all(root.join("usr/share/ya-line")).unwrap();
        std::fs::write(
            root.join(LIST),
            "ya-line\tya-line\t0.1.0\tMIT\nlibrary\tlibgtk-3-0\t3.24\tLGPL-2+, LGPL-2.1+\n",
        )
        .unwrap();
        for exe in ["AppRun", "usr/bin/ya-line"] {
            let List::Read(list) = list_for(&root.join(exe)) else {
                panic!("{exe}: no list");
            };
            assert_eq!(list.len(), 2);
            assert_eq!(list[1].name, "libgtk-3-0");
            assert_eq!(list[1].licence, "LGPL-2+, LGPL-2.1+");
        }
        // A program elsewhere in the tree, or in a tree laid out otherwise, has none.
        for exe in [
            "usr/libexec/ya-line/ya-line",
            "bin/ya-line",
            "usr/lib/ya-line",
        ] {
            assert_eq!(list_for(&root.join(exe)), List::None, "{exe}");
        }
        assert_eq!(list_for(Path::new("/ya-line")), List::None);
        // A program in a `bin` folder that is not under `usr` is in no image's tree, whatever lies
        // above it.
        let other = dir.path().join("other");
        std::fs::create_dir_all(other.join("usr/share/ya-line")).unwrap();
        std::fs::write(other.join(LIST), "ya-line\tya-line\t0.1.0\tMIT\n").unwrap();
        assert_eq!(list_for(&other.join("x/bin/ya-line")), List::None);
        // A tree laid out so, without a list, has none.
        let bare = dir.path().join("bare.AppDir");
        std::fs::create_dir_all(bare.join("usr/bin")).unwrap();
        assert_eq!(list_for(&bare.join("usr/bin/ya-line")), List::None);
    }

    #[test]
    fn a_list_with_a_line_that_is_no_component_is_unreadable() {
        assert!(parse("").unwrap().is_empty());
        let one = parse("frontend\tvue\t3.5.47\tMIT\n").unwrap();
        assert_eq!(one[0].group, "frontend");
        assert_eq!(one[0].source, "");
        let sourced =
            parse("runtime\tWine\t11.21\tLGPL-2.1-or-later\thttps://example.org/wine\n").unwrap();
        assert_eq!(sourced[0].source, "https://example.org/wine");
        for bad in [
            "ya-line\tya-line\t0.1.0\n",
            "ya-line\tya-line\t0.1.0\tMIT\tsource\textra\n",
            "ya-line\tya-line\t0.1.0\tMIT\t\n",
            "ya-line\t\t0.1.0\tMIT\n",
            "ya-line\tya-line\t0.1.0\t \n",
            "ya-line\tya-line\t0.1.0\tMIT\n\n",
        ] {
            let why = parse(bad).unwrap_err();
            assert!(why.starts_with(LIST), "{bad:?}: {why}");
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("usr/bin")).unwrap();
        std::fs::create_dir_all(dir.path().join(LIST)).unwrap();
        assert!(matches!(
            list_for(&dir.path().join("usr/bin/ya-line")),
            List::Unreadable(_)
        ));
    }

    #[test]
    fn the_licence_text_is_ya_lines() {
        assert!(LICENCE_TEXT.starts_with("MIT License"));
    }
}
