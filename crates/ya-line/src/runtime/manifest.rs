//! The manifest: the Runtimes this build can install, by identifier, address and checksum, and
//! the one it recommends.
//!
//! ya-line embeds `manifest.toml`. `YA_LINE_RUNTIME_MANIFEST` names another file instead, for
//! trying a new pin before it is built in, and for tests.

use std::collections::BTreeSet;
use std::path::Path;

use toml_edit::{DocumentMut, Item};

use crate::codes;
use crate::out::Failure;

/// The variable that names a manifest to use instead of the built-in one.
pub const MANIFEST_VAR: &str = "YA_LINE_RUNTIME_MANIFEST";

/// The manifest this build carries.
pub const BUILT_IN: &str = include_str!("manifest.toml");

/// The schema version of the manifest format.
pub const SCHEMA: i64 = 1;

/// One Runtime the manifest names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its identifier, which is also its directory's name once installed.
    pub id: String,
    /// The Wine version it carries, as `wine --version` reports it without the `wine-` prefix.
    pub wine: String,
    /// Where its archive is downloaded from: HTTPS only.
    pub url: String,
    /// The archive's SHA-256, in lowercase hexadecimal.
    pub sha256: String,
    /// The archive's size in bytes: a download that grows past it is stopped.
    pub size: u64,
    /// The total size of the files it unpacks to, when known.
    pub unpacked: Option<u64>,
    /// The one directory at the top of the archive that holds the Runtime.
    pub root: String,
    /// The files ya-line puts in place of the archive's when it installs it, built from the Wine
    /// release's source with the patches the repository keeps (ADR 0009); none for a plain build,
    /// and none for a patched one this build does not carry.
    pub overlay: Option<Overlay>,
    /// Whether ya-line patches this Runtime: it has an overlay, or the list says it needs one. A
    /// patched Runtime is never installed without its overlay.
    pub patched: bool,
    /// What this Runtime does for the application that a plain Wine of its release does not, as
    /// this build's manifest declares it (`capabilities`); `None` for a Runtime only a fetched
    /// Compatibility list names, which this build cannot vouch for.
    pub capabilities: Option<BTreeSet<Capability>>,
}

/// Something a Runtime of ya-line's does for the application that Wine does not (ADR 0009): what a
/// person misses on a Runtime without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    /// Calls start: Wine answers the question the application asks of its call plug-in before it
    /// trusts it (information class 44, ticket 41).
    Calls,
    /// Emoji show in colour: Wine gives the first run of a colour glyph as Windows does (ticket
    /// 50).
    ColourEmoji,
    /// A video sent goes as a video message, with its picture: Wine has the Windows Runtime classes
    /// the application asks for a video's preview (`StorageFile`, `MediaClip`, `MediaComposition`,
    /// ticket 59).
    VideoMessages,
    /// A click reaches what is under the pointer on a desktop whose monitors do not begin at its
    /// top left corner: Wine maps the pointer and the windows by where the monitors are (ticket
    /// 68).
    MonitorLayouts,
    /// A window keeps its own size once a tiling window manager has tiled it: Wine does not
    /// maximize a window that draws its own frame for the maximized state such a window manager
    /// gives the windows it tiles (ticket 69).
    TiledWindows,
    /// A file dragged in from the file manager is sent from any folder: Wine names a dropped file
    /// that no drive reaches through a link on drive C:, where the application offers to send no
    /// file for Wine's `\\?\unix\` name (ticket 70).
    DroppedFiles,
    /// A window the application maximized stays maximized after a panel or a dock came or changed:
    /// Wine follows the work areas the window manager publishes (ticket 73).
    WorkArea,
    /// Files copied in the file manager are sent when pasted into a chat: Wine drops them where
    /// Ctrl+V would paste them, as the application sends dropped files and never pasted ones
    /// (ticket 74).
    PastedFiles,
    /// The application's file dialogs are the desktop's own file chooser, through its portal,
    /// where the desktop has one (ticket 72).
    FileChooser,
    /// The capture tool sees the screen on a Wayland desktop, through the desktop's screenshot
    /// portal, and what it draws lies under the pointer (ticket 71).
    ScreenCapture,
}

impl Capability {
    /// Every capability, in the order records list them.
    pub const ALL: [Capability; 10] = [
        Capability::Calls,
        Capability::ColourEmoji,
        Capability::VideoMessages,
        Capability::MonitorLayouts,
        Capability::TiledWindows,
        Capability::DroppedFiles,
        Capability::WorkArea,
        Capability::PastedFiles,
        Capability::FileChooser,
        Capability::ScreenCapture,
    ];

    /// Its name in the manifest and in records.
    pub fn name(self) -> &'static str {
        match self {
            Capability::Calls => "calls",
            Capability::ColourEmoji => "colour-emoji",
            Capability::VideoMessages => "video-messages",
            Capability::MonitorLayouts => "monitor-layouts",
            Capability::TiledWindows => "tiled-windows",
            Capability::DroppedFiles => "dropped-files",
            Capability::WorkArea => "work-area",
            Capability::PastedFiles => "pasted-files",
            Capability::FileChooser => "file-chooser",
            Capability::ScreenCapture => "screen-capture",
        }
    }

    /// The capability with this name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// How records name a Runtime's capabilities: their names joined by commas in [`Capability::ALL`]'s
/// order, `none` when it has none, and `unknown` when this build cannot tell.
pub fn capabilities_text(capabilities: Option<&BTreeSet<Capability>>) -> String {
    match capabilities {
        None => "unknown".into(),
        Some(set) if set.is_empty() => "none".into(),
        Some(set) => Capability::ALL
            .into_iter()
            .filter(|c| set.contains(c))
            .map(Capability::name)
            .collect::<Vec<_>>()
            .join(","),
    }
}

/// The fingerprint of the files a Runtime installs: the SHA-256, in lowercase hexadecimal, of a
/// line for its archive's SHA-256 and a line for each overlay file's path, SHA-256 and size, the files
/// in their paths' order. Its address, its capabilities and its overlay's source are not part of it:
/// they can change while the files stay the same. A frozen Runtime keeps its fingerprint
/// (`frozen.txt`).
pub fn fingerprint(entry: &Entry) -> String {
    use sha2::{Digest, Sha256};
    let mut text = format!("archive {}\n", entry.sha256);
    if let Some(overlay) = &entry.overlay {
        let mut files: Vec<&OverlayFile> = overlay.files.iter().collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        for file in files {
            text.push_str(&format!(
                "overlay {} {} {}\n",
                file.path, file.sha256, file.size
            ));
        }
    }
    crate::runtime::download::hex(&Sha256::digest(text.as_bytes()))
}

/// ya-line's overlay of a Runtime: the source it is built from, and its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlay {
    /// Where the Wine release's source is: HTTPS only.
    pub source: String,
    /// The source archive's SHA-256, in lowercase hexadecimal.
    pub source_sha256: String,
    /// The files, at least one.
    pub files: Vec<OverlayFile>,
}

/// One file of an overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayFile {
    /// Its place in the Runtime, relative to the Runtime's directory.
    pub path: String,
    /// Its SHA-256, in lowercase hexadecimal.
    pub sha256: String,
    /// Its size in bytes.
    pub size: u64,
}

/// The parsed manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// The identifier of the Runtime this build recommends.
    pub recommended: String,
    /// Every Runtime it names.
    pub runtimes: Vec<Entry>,
}

impl Manifest {
    /// The manifest in effect: the file `YA_LINE_RUNTIME_MANIFEST` names, else the built-in one.
    pub fn load() -> Result<Self, Failure> {
        match std::env::var_os(MANIFEST_VAR) {
            Some(path) => Self::read(Path::new(&path)),
            None => Self::parse(BUILT_IN).map_err(|e| {
                Failure::new(
                    codes::RUNTIME_BAD_MANIFEST,
                    format!("built-in manifest: {e}"),
                )
            }),
        }
    }

    /// Reads a manifest file.
    pub fn read(path: &Path) -> Result<Self, Failure> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            Failure::new(
                codes::RUNTIME_BAD_MANIFEST,
                format!("{}: {e}", path.display()),
            )
        })?;
        Self::parse(&text).map_err(|e| {
            Failure::new(
                codes::RUNTIME_BAD_MANIFEST,
                format!("{}: {e}", path.display()),
            )
        })
    }

    /// Parses a manifest's text.
    pub fn parse(text: &str) -> Result<Self, String> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| e.message().to_owned())?;
        match doc.get("schema").and_then(Item::as_integer) {
            Some(SCHEMA) => {}
            Some(other) => return Err(format!("schema {other} is not {SCHEMA}")),
            None => return Err("no schema".into()),
        }
        let recommended = string(doc.as_item(), "recommended")?;
        let mut runtimes = Vec::new();
        if let Some(list) = doc.get("runtime") {
            let tables = list
                .as_array_of_tables()
                .ok_or("runtime must be an array of tables")?;
            for table in tables {
                runtimes.push(entry(&Item::Table(table.clone()))?);
            }
        }
        let mut seen = std::collections::HashSet::new();
        for runtime in &runtimes {
            if !seen.insert(runtime.id.as_str()) {
                return Err(format!("{} is named twice", runtime.id));
            }
        }
        if !runtimes.iter().any(|r| r.id == recommended) {
            return Err(format!(
                "the recommended Runtime {recommended} is not named"
            ));
        }
        Ok(Self {
            recommended,
            runtimes,
        })
    }

    /// The Runtimes a Compatibility list names, and the one it recommends, as a manifest: the list
    /// checked them as [`Manifest::parse`] checks its own when it read them (D123). An overlay is
    /// this build's: a Runtime the list names by the identifier and archive checksum this build's
    /// manifest gives it has that manifest's overlay, whatever address the list gives the archive;
    /// one the list says is patched and this build has no overlay for is patched without one, which
    /// stops its install (D217).
    pub fn from_list(list: &crate::compatibility::List) -> Self {
        let own = Self::load().ok();
        Self {
            recommended: list.recommended.clone(),
            runtimes: list
                .runtimes
                .iter()
                .map(|r| {
                    let overlay = own
                        .as_ref()
                        .and_then(|m| m.get(&r.id))
                        .filter(|e| e.sha256 == r.sha256)
                        .and_then(|e| e.overlay.clone());
                    // What a Runtime does is this build's to say, of the archive it names.
                    let capabilities = own
                        .as_ref()
                        .and_then(|m| m.get(&r.id))
                        .filter(|e| e.sha256 == r.sha256)
                        .and_then(|e| e.capabilities.clone());
                    Entry {
                        id: r.id.clone(),
                        wine: r.wine.clone(),
                        url: r.url.clone(),
                        sha256: r.sha256.clone(),
                        size: r.size,
                        unpacked: r.unpacked,
                        root: r.root.clone(),
                        patched: r.patched || overlay.is_some(),
                        overlay,
                        capabilities,
                    }
                })
                .collect(),
        }
    }

    /// The entry with this identifier.
    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.runtimes.iter().find(|r| r.id == id)
    }

    /// The recommended entry.
    pub fn recommended(&self) -> &Entry {
        self.get(&self.recommended)
            .expect("parse checks that the recommended Runtime is named")
    }
}

fn string(item: &Item, key: &str) -> Result<String, String> {
    item.get(key)
        .and_then(Item::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{key} is missing or not text"))
}

fn size(item: &Item, key: &str) -> Result<Option<u64>, String> {
    match item.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_integer()
            .and_then(|n| u64::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| format!("{key} must be a number of bytes")),
    }
}

fn entry(item: &Item) -> Result<Entry, String> {
    let id = string(item, "id")?;
    if !is_id(&id) {
        return Err(format!(
            "{id:?} is not an identifier: lowercase letters, digits, dots and dashes"
        ));
    }
    let url = string(item, "url")?;
    if !url.starts_with("https://") {
        return Err(format!("{id}: the address must start with https://"));
    }
    let sha256 = string(item, "sha256")?;
    if !is_sha256(&sha256) {
        return Err(format!(
            "{id}: sha256 must be 64 lowercase hexadecimal digits"
        ));
    }
    let root = string(item, "root")?;
    if root.is_empty() || root.contains('/') || root == "." || root == ".." {
        return Err(format!("{id}: root must be one directory name"));
    }
    let overlay = overlay(item, &id)?;
    let capabilities = capabilities(item, &id)?;
    Ok(Entry {
        wine: string(item, "wine")?,
        size: size(item, "size")?.ok_or("size is missing: the archive's size in bytes")?,
        unpacked: size(item, "unpacked")?,
        patched: overlay.is_some(),
        overlay,
        capabilities: Some(capabilities),
        id,
        url,
        sha256,
        root,
    })
}

/// An entry's `capabilities`: a list of the names of [`Capability`], each once; none when it has
/// no such key.
fn capabilities(item: &Item, id: &str) -> Result<BTreeSet<Capability>, String> {
    let Some(value) = item.get("capabilities") else {
        return Ok(BTreeSet::new());
    };
    let list = value
        .as_array()
        .ok_or_else(|| format!("{id}: capabilities must be a list of names"))?;
    let mut set = BTreeSet::new();
    for name in list {
        let name = name
            .as_str()
            .ok_or_else(|| format!("{id}: capabilities must be a list of names"))?;
        let capability = Capability::named(name).ok_or_else(|| {
            let known: Vec<&str> = Capability::ALL.into_iter().map(Capability::name).collect();
            format!(
                "{id}: {name:?} is no capability: {} are",
                known.join(" and ")
            )
        })?;
        if !set.insert(capability) {
            return Err(format!("{id}: the capability {name} is named twice"));
        }
    }
    Ok(set)
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An entry's overlay: its files (`[[runtime.overlay]]`) and the source they are built from
/// (`overlay_source`, `overlay_source_sha256`), which go together.
fn overlay(item: &Item, id: &str) -> Result<Option<Overlay>, String> {
    let mut files: Vec<OverlayFile> = Vec::new();
    if let Some(list) = item.get("overlay") {
        let tables = list
            .as_array_of_tables()
            .ok_or_else(|| format!("{id}: overlay must be an array of tables"))?;
        for table in tables {
            let file = overlay_file(&Item::Table(table.clone()), id)?;
            if files.iter().any(|f| f.path == file.path) {
                return Err(format!("{id}: the overlay names {} twice", file.path));
            }
            files.push(file);
        }
    }
    let named = item.get("overlay_source").is_some() || item.get("overlay_source_sha256").is_some();
    match (files.is_empty(), named) {
        (true, false) => Ok(None),
        (true, true) => Err(format!("{id}: an overlay source with no overlay file")),
        (false, false) => Err(format!(
            "{id}: an overlay with no overlay_source: its source must be named"
        )),
        (false, true) => {
            let source = string(item, "overlay_source")?;
            if !source.starts_with("https://") {
                return Err(format!(
                    "{id}: the overlay's source must start with https://"
                ));
            }
            let source_sha256 = string(item, "overlay_source_sha256")?;
            if !is_sha256(&source_sha256) {
                return Err(format!(
                    "{id}: overlay_source_sha256 must be 64 lowercase hexadecimal digits"
                ));
            }
            Ok(Some(Overlay {
                source,
                source_sha256,
                files,
            }))
        }
    }
}

fn overlay_file(item: &Item, id: &str) -> Result<OverlayFile, String> {
    let path = string(item, "path")?;
    let parts: Vec<&str> = path.split('/').collect();
    // An absolute path's first part is empty.
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(format!(
            "{id}: the overlay's path {path:?} must lead inside the Runtime"
        ));
    }
    let sha256 = string(item, "sha256")?;
    if !is_sha256(&sha256) {
        return Err(format!(
            "{id}: the overlay's sha256 for {path} must be 64 lowercase hexadecimal digits"
        ));
    }
    let size = size(item, "size")?
        .ok_or_else(|| format!("{id}: the overlay's size for {path} is missing"))?;
    Ok(OverlayFile { path, sha256, size })
}

/// Whether `id` can name a Managed runtime: it becomes a directory name.
pub fn is_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 64
        && matches!(chars.next(), Some('a'..='z' | '0'..='9'))
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '.' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The frozen Runtimes, each with its fingerprint, as `frozen.txt` lists them.
    fn frozen() -> Vec<(String, String)> {
        include_str!("frozen.txt")
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let (id, fingerprint) = line
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("{line:?} is no identifier and fingerprint"));
                (id.to_owned(), fingerprint.to_owned())
            })
            .collect()
    }

    #[test]
    fn a_frozen_runtime_installs_the_files_it_was_frozen_with() {
        let manifest = Manifest::parse(BUILT_IN).unwrap();
        let frozen = frozen();
        assert!(!frozen.is_empty());
        let mut seen = BTreeSet::new();
        for (id, kept) in &frozen {
            assert!(seen.insert(id), "{id} is frozen twice");
            assert!(
                kept.len() == 64 && kept.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "{id}: {kept:?} is not a fingerprint"
            );
            // A frozen Runtime the manifest no longer names is no longer offered, and keeps its
            // identifier all the same.
            let Some(entry) = manifest.get(id) else {
                continue;
            };
            assert_eq!(
                &fingerprint(entry),
                kept,
                "{id} is frozen: a release carries it, so the files it installs do not change. \
                 Give the change a new identifier (docs/runtime.md, ADR 0009)."
            );
        }
    }

    #[test]
    #[ignore = "scripts/publish-release runs it: a release carries frozen Runtimes alone"]
    fn every_runtime_a_release_carries_is_frozen() {
        let manifest = Manifest::parse(BUILT_IN).unwrap();
        let frozen: BTreeMap<String, String> = frozen().into_iter().collect();
        let missing: Vec<String> = manifest
            .runtimes
            .iter()
            .filter(|entry| !frozen.contains_key(&entry.id))
            .map(|entry| format!("{} {}", entry.id, fingerprint(entry)))
            .collect();
        assert!(
            missing.is_empty(),
            "the manifest names Runtimes no release has frozen; these lines freeze them:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn a_fingerprint_follows_the_files_alone() {
        let one = Manifest::parse(GOOD).unwrap().runtimes.remove(0);
        let mut moved = one.clone();
        moved.url = "https://example.net/elsewhere.tar.xz".into();
        moved.capabilities = Some(BTreeSet::from([Capability::Calls]));
        assert_eq!(fingerprint(&one), fingerprint(&moved));
        let mut other = one.clone();
        other.sha256 = "1".repeat(64);
        assert_ne!(fingerprint(&one), fingerprint(&other));
        let file = |path: &str, sha256: char| OverlayFile {
            path: path.into(),
            sha256: sha256.to_string().repeat(64),
            size: 10,
        };
        let overlaid = |files: Vec<OverlayFile>| Entry {
            overlay: Some(Overlay {
                source: "https://example.org/source.tar.xz".into(),
                source_sha256: "2".repeat(64),
                files,
            }),
            ..one.clone()
        };
        let both = overlaid(vec![file("lib/a.so", 'a'), file("lib/b.so", 'b')]);
        assert_ne!(fingerprint(&both), fingerprint(&one));
        // The files' order in the manifest says nothing; a file's content or size does.
        assert_eq!(
            fingerprint(&both),
            fingerprint(&overlaid(vec![
                file("lib/b.so", 'b'),
                file("lib/a.so", 'a')
            ]))
        );
        assert_ne!(
            fingerprint(&both),
            fingerprint(&overlaid(vec![
                file("lib/a.so", 'a'),
                file("lib/b.so", 'c')
            ]))
        );
        let mut grown = both.clone();
        grown.overlay.as_mut().unwrap().files[0].size = 11;
        assert_ne!(fingerprint(&both), fingerprint(&grown));
    }

    const GOOD: &str = r#"
schema = 1
recommended = "a-1.0"

[[runtime]]
id = "a-1.0"
wine = "1.0"
url = "https://example.org/a.tar.xz"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
size = 1000
root = "a"
"#;

    #[test]
    fn the_built_in_manifest_parses_and_pins_one_runtime() {
        let manifest = Manifest::parse(BUILT_IN).unwrap();
        let pin = manifest.recommended();
        assert!(pin.url.starts_with("https://"));
        assert_eq!(pin.sha256.len(), 64);
        assert!(pin.size > 0 && pin.unpacked.is_some());
        // The recommended one is the plain build's archive with ya-line's ntdll.so over it, built
        // from that Wine release's source (ADR 0009).
        let plain = manifest.get("kron4ek-11.21-wow64").unwrap();
        assert_eq!(
            (&pin.url, &pin.sha256, &pin.root),
            (&plain.url, &plain.sha256, &plain.root)
        );
        assert_eq!(plain.overlay, None);
        let overlay = pin.overlay.as_ref().unwrap();
        assert_eq!(
            overlay.source,
            format!(
                "https://dl.winehq.org/wine/source/11.x/wine-{}.tar.xz",
                pin.wine
            )
        );
        let files: Vec<&str> = overlay.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            files,
            [
                "lib/wine/x86_64-unix/ntdll.so",
                "lib/wine/x86_64-windows/dwrite.dll",
                "lib/wine/i386-windows/dwrite.dll",
                "lib/wine/x86_64-windows/windows.storage.dll",
                "lib/wine/i386-windows/windows.storage.dll",
                "lib/wine/x86_64-windows/windows.media.dll",
                "lib/wine/i386-windows/windows.media.dll",
                "lib/wine/x86_64-windows/wintypes.dll",
                "lib/wine/i386-windows/wintypes.dll",
                "lib/wine/x86_64-windows/winegstreamer.dll",
                "lib/wine/i386-windows/winegstreamer.dll",
                "lib/wine/x86_64-unix/winegstreamer.so",
                "lib/wine/x86_64-unix/winex11.so",
                "lib/wine/x86_64-windows/comdlg32.dll",
                "lib/wine/x86_64-unix/comdlg32.so"
            ]
        );
        // What each of ya-line's Runtimes does that the plain build does not (`docs/runtime.md`).
        let capabilities = |id: &str| manifest.get(id).unwrap().capabilities.clone().unwrap();
        assert_eq!(capabilities("kron4ek-11.21-wow64"), BTreeSet::new());
        assert_eq!(
            capabilities("kron4ek-11.21-wow64-ya-line1"),
            [Capability::Calls].into()
        );
        assert_eq!(
            capabilities("kron4ek-11.21-wow64-ya-line2"),
            [Capability::Calls, Capability::ColourEmoji].into()
        );
        assert_eq!(
            capabilities("kron4ek-11.21-wow64-ya-line3"),
            [
                Capability::Calls,
                Capability::ColourEmoji,
                Capability::VideoMessages
            ]
            .into()
        );
        assert_eq!(capabilities(&pin.id), Capability::ALL.into());
        // Its earlier revisions keep their overlays, so that an Environment on one can roll back to
        // it, and each later one carries the files of the one before.
        let first = manifest.get("kron4ek-11.21-wow64-ya-line1").unwrap();
        assert_eq!(
            first.overlay.as_ref().unwrap().files[..],
            overlay.files[..1],
            "the same ntdll.so"
        );
        let second = manifest.get("kron4ek-11.21-wow64-ya-line2").unwrap();
        assert_eq!(
            second.overlay.as_ref().unwrap().files[..],
            overlay.files[..3],
            "the same ntdll.so and dwrite.dll"
        );
        let third = manifest.get("kron4ek-11.21-wow64-ya-line3").unwrap();
        assert_eq!(
            third.overlay.as_ref().unwrap().files[..],
            overlay.files[..12],
            "the same libraries of video messages"
        );
    }

    #[test]
    fn capabilities_are_names_of_known_ones_each_once() {
        let with = |list: &str| Manifest::parse(&format!("{GOOD}capabilities = {list}\n"));
        assert_eq!(
            with("[\"calls\", \"colour-emoji\"]")
                .unwrap()
                .recommended()
                .capabilities,
            Some([Capability::Calls, Capability::ColourEmoji].into())
        );
        assert_eq!(
            with("[]").unwrap().recommended().capabilities,
            Some(BTreeSet::new())
        );
        assert_eq!(
            Manifest::parse(GOOD).unwrap().recommended().capabilities,
            Some(BTreeSet::new())
        );
        for (list, why) in [
            ("[\"video\"]", "no capability"),
            ("[\"calls\", \"calls\"]", "named twice"),
            ("\"calls\"", "list of names"),
            ("[1]", "list of names"),
        ] {
            let error = with(list).unwrap_err();
            assert!(error.contains(why), "{list}: {error}");
        }
        assert_eq!(
            capabilities_text(Some(&[Capability::ColourEmoji, Capability::Calls].into())),
            "calls,colour-emoji"
        );
        assert_eq!(capabilities_text(Some(&BTreeSet::new())), "none");
        assert_eq!(capabilities_text(None), "unknown");
        for capability in Capability::ALL {
            assert_eq!(Capability::named(capability.name()), Some(capability));
        }
    }

    /// A list fetched from the project names no overlay: its Runtime gets the built-in manifest's,
    /// only when it is that Runtime, by identifier, address and checksum.
    #[test]
    fn a_listed_runtime_gets_the_overlay_of_the_one_the_built_in_manifest_patches() {
        let list = crate::compatibility::List::built_in();
        let manifest = Manifest::from_list(&list);
        let patched = manifest.recommended();
        assert!(patched.overlay.is_some(), "{patched:?}");
        assert_eq!(manifest.get("kron4ek-11.21-wow64").unwrap().overlay, None);
        // Another address for the same archive, a mirror's, keeps the overlay.
        let mut mirrored = list.clone();
        let entry = mirrored
            .runtimes
            .iter_mut()
            .find(|r| r.id == patched.id)
            .unwrap();
        entry.url = "https://mirror.example/wine.tar.xz".into();
        assert_eq!(
            Manifest::from_list(&mirrored)
                .get(&patched.id)
                .unwrap()
                .overlay,
            patched.overlay
        );
        // Another archive under its identifier, or its archive under another, gets none; the list
        // says each is patched, so neither is installed plain.
        let changes: [fn(&mut crate::compatibility::Runtime); 2] =
            [|r| r.sha256 = "0".repeat(64), |r| r.id = "another".into()];
        for change in changes {
            let mut list = list.clone();
            let entry = list
                .runtimes
                .iter_mut()
                .find(|r| r.id == patched.id)
                .unwrap();
            change(entry);
            let id = entry.id.clone();
            let got = Manifest::from_list(&list);
            let got = got.get(&id).unwrap();
            assert_eq!((got.overlay.is_none(), got.patched), (true, true), "{id}");
            // Nor can this build vouch for what it does.
            assert_eq!(got.capabilities, None, "{id}");
        }
        // The one this build patches keeps what its manifest declares.
        assert_eq!(
            manifest.get(&patched.id).unwrap().capabilities,
            Manifest::load()
                .unwrap()
                .get(&patched.id)
                .unwrap()
                .capabilities
        );
    }

    /// GOOD with an overlay of one file.
    fn with_overlay(extra: &str) -> String {
        format!(
            "{GOOD}overlay_source = \"https://example.org/wine-1.0.tar.xz\"\noverlay_source_sha256 = \"{}\"\n\n[[runtime.overlay]]\npath = \"lib/wine/x86_64-unix/ntdll.so\"\nsha256 = \"{}\"\nsize = 10\n{extra}",
            "1".repeat(64),
            "2".repeat(64)
        )
    }

    #[test]
    fn an_overlay_names_its_files_and_their_source() {
        let manifest = Manifest::parse(&with_overlay("")).unwrap();
        let overlay = manifest.recommended().overlay.clone().unwrap();
        assert_eq!(overlay.source, "https://example.org/wine-1.0.tar.xz");
        assert_eq!(overlay.source_sha256, "1".repeat(64));
        assert_eq!(
            overlay.files,
            [OverlayFile {
                path: "lib/wine/x86_64-unix/ntdll.so".into(),
                sha256: "2".repeat(64),
                size: 10,
            }]
        );
        assert_eq!(Manifest::parse(GOOD).unwrap().recommended().overlay, None);
    }

    #[test]
    fn a_bad_overlay_is_refused_with_a_reason() {
        let file = |path: &str| {
            format!(
                "\n[[runtime.overlay]]\npath = \"{path}\"\nsha256 = \"{}\"\nsize = 1\n",
                "3".repeat(64)
            )
        };
        let cases = [
            (with_overlay(&file("../escape")), "inside the Runtime"),
            (with_overlay(&file("/abs/x")), "inside the Runtime"),
            (with_overlay(&file("lib//x")), "inside the Runtime"),
            (with_overlay(&file("lib/./x")), "inside the Runtime"),
            (
                with_overlay(&file("lib/wine/x86_64-unix/ntdll.so")),
                "twice",
            ),
            (
                with_overlay("")
                    .replace("overlay_source = \"https://", "overlay_source = \"http://"),
                "source must start",
            ),
            (
                with_overlay("").replace(&"1".repeat(64), "zz"),
                "overlay_source_sha256",
            ),
            (
                with_overlay("").replace(&"2".repeat(64), "zz"),
                "overlay's sha256",
            ),
            (
                with_overlay("").replace(&"2".repeat(64), "abc"),
                "overlay's sha256",
            ),
            (with_overlay("").replace("size = 10\n", ""), "size for"),
            (
                with_overlay("")
                    .lines()
                    .filter(|l| !l.starts_with("overlay_source"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                "no overlay_source",
            ),
            (
                format!("{GOOD}overlay_source = \"https://example.org/w.tar.xz\"\n"),
                "no overlay file",
            ),
        ];
        for (text, want) in cases {
            let err = Manifest::parse(&text).unwrap_err();
            assert!(err.contains(want), "{want:?} not in {err:?}");
        }
    }

    #[test]
    fn a_good_manifest_parses() {
        let manifest = Manifest::parse(GOOD).unwrap();
        assert_eq!(manifest.recommended().root, "a");
        assert_eq!(manifest.recommended().size, 1000);
        assert_eq!(manifest.recommended().unpacked, None);
    }

    #[test]
    fn bad_manifests_are_refused_with_a_reason() {
        let cases = [
            (GOOD.replace("schema = 1", "schema = 2"), "schema 2"),
            (GOOD.replace("https://", "http://"), "https://"),
            (GOOD.replace("\"0000", "\"zz00"), "sha256"),
            (
                GOOD.replace("id = \"a-1.0\"", "id = \"../a\""),
                "identifier",
            ),
            (GOOD.replace("root = \"a\"", "root = \"a/b\""), "root"),
            (GOOD.replace("size = 1000\n", ""), "size is missing"),
            (GOOD.replace("size = 1000", "size = -1"), "number of bytes"),
            (
                GOOD.replace("recommended = \"a-1.0\"", "recommended = \"b\""),
                "not named",
            ),
            (
                format!(
                    "{GOOD}\n[[runtime]]\nid = \"a-1.0\"\nwine = \"1\"\nurl = \"https://e/a\"\nsha256 = \"{}\"\nsize = 1\nroot = \"a\"\n",
                    "0".repeat(64)
                ),
                "twice",
            ),
        ];
        for (text, want) in cases {
            let err = Manifest::parse(&text).unwrap_err();
            assert!(err.contains(want), "{err} lacks {want}");
        }
    }

    #[test]
    fn identifiers_are_safe_directory_names() {
        for good in ["kron4ek-11.21-wow64", "a", "0.1"] {
            assert!(is_id(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            ".hidden",
            "A",
            "a/b",
            "a b",
            "-a",
            &"a".repeat(65),
        ] {
            assert!(!is_id(bad), "{bad}");
        }
    }
}
