//! The Runtime the full AppImage carries (docs/appimage.md): the one the manifest recommends, read
//! from `crates/ya-line/src/runtime/manifest.toml` line by line, as these checks have no dependency
//! to read TOML with. The manifest's layout is ya-line's own: `key = value` lines, a `[[runtime]]`
//! line before each Runtime's, and a `[[runtime.overlay]]` line before each file of its overlay
//! (ADR 0009).

/// The manifest, from the checkout.
pub const MANIFEST: &str = "crates/ya-line/src/runtime/manifest.toml";

/// The recommended Runtime, as the build fetches and checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub id: String,
    pub wine: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// The files ya-line puts over the archive's, and the source they are built from.
    pub overlay: Option<Overlay>,
}

/// A Runtime's overlay, as the build checks what it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlay {
    pub source: String,
    pub source_sha256: String,
    /// Each file: its path in the Runtime, its SHA-256 and its size.
    pub files: Vec<(String, String, u64)>,
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit())
}

impl Pin {
    /// The archive's file name: its address's last part, which ya-line finds it by in the image.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
}

/// The Runtime the manifest `text` recommends.
pub fn recommended(text: &str) -> Result<Pin, String> {
    let (id, pins) = runtimes(text)?;
    pins.into_iter()
        .find(|pin| pin.id == id)
        .ok_or_else(|| format!("the manifest names no Runtime {id}"))
}

/// Each line's key and value.
type Fields = Vec<(String, String)>;

/// Every Runtime the manifest `text` names, in its order, each checked, and the identifier of the
/// one it recommends.
pub fn runtimes(text: &str) -> Result<(String, Vec<Pin>), String> {
    let mut recommended = None;
    // Each Runtime's own fields, and those of each file of its overlay.
    let mut entries: Vec<(Fields, Vec<Fields>)> = Vec::new();
    let mut in_overlay = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[runtime]]" {
            entries.push((Vec::new(), Vec::new()));
            in_overlay = false;
            continue;
        }
        if line == "[[runtime.overlay]]" {
            let entry = entries
                .last_mut()
                .ok_or("an overlay file comes before any Runtime")?;
            entry.1.push(Vec::new());
            in_overlay = true;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (
            key.trim().to_owned(),
            value.trim().trim_matches('"').to_owned(),
        );
        match entries.last_mut() {
            Some((_, files)) if in_overlay => {
                if let Some(file) = files.last_mut() {
                    file.push((key, value));
                }
            }
            Some((fields, _)) => fields.push((key, value)),
            None if key == "recommended" => recommended = Some(value),
            None => {}
        }
    }
    let id = recommended.ok_or("the manifest recommends no Runtime")?;
    let pins = entries
        .iter()
        .map(|(entry, files)| pin(entry, files))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((id, pins))
}

/// One Runtime, from its own fields and those of each file of its overlay.
fn pin(entry: &[(String, String)], files: &[Fields]) -> Result<Pin, String> {
    let id = entry
        .iter()
        .find(|(k, _)| k == "id")
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty())
        .ok_or("a Runtime of the manifest has no id")?;
    let field = |name: &str| {
        entry
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("Runtime {id} has no {name}"))
    };
    let overlay = if files.is_empty() {
        if entry.iter().any(|(k, _)| k.starts_with("overlay_source")) {
            return Err(format!(
                "Runtime {id}: an overlay source with no overlay file"
            ));
        }
        None
    } else {
        let source = field("overlay_source")?;
        let source_sha256 = field("overlay_source_sha256")?;
        if !source.starts_with("https://") || !is_sha256(&source_sha256) {
            return Err(format!(
                "Runtime {id}: its overlay's source is no address and SHA-256"
            ));
        }
        let mut list = Vec::new();
        for file in files {
            let value = |name: &str| {
                file.iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| format!("Runtime {id}: an overlay file has no {name}"))
            };
            let (path, sha256) = (value("path")?, value("sha256")?);
            let size = value("size")?.parse().map_err(|_| {
                format!("Runtime {id}: the overlay's {path} has no number for a size")
            })?;
            // An absolute path's first part is empty.
            if path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
                || !is_sha256(&sha256)
            {
                return Err(format!(
                    "Runtime {id}: the overlay's {path} is no path inside it and SHA-256"
                ));
            }
            list.push((path, sha256, size));
        }
        Some(Overlay {
            source,
            source_sha256,
            files: list,
        })
    };
    let pin = Pin {
        wine: field("wine")?,
        url: field("url")?,
        sha256: field("sha256")?,
        size: field("size")?
            .parse()
            .map_err(|_| format!("Runtime {id}: its size is no number"))?,
        id: id.clone(),
        overlay,
    };
    if !pin.url.starts_with("https://") || pin.file_name().is_empty() {
        return Err(format!("Runtime {id}: {} is no archive's address", pin.url));
    }
    if pin.sha256.len() != 64 || !pin.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Runtime {id}: {} is no SHA-256", pin.sha256));
    }
    Ok(pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recommended_runtime_is_read_from_this_checkouts_manifest() {
        let text = include_str!("../../../crates/ya-line/src/runtime/manifest.toml");
        let pin = recommended(text).unwrap();
        assert!(
            pin.url
                .starts_with("https://github.com/Kron4ek/Wine-Builds/releases/download/")
        );
        assert!(pin.file_name().ends_with(".tar.xz"), "{pin:?}");
        assert!(pin.size > 0);
    }

    #[test]
    fn the_recommended_one_of_several_is_read_and_a_broken_manifest_refused() {
        let sha = "a".repeat(64);
        let two = format!(
            "schema = 1\nrecommended = \"b\"\n\n[[runtime]]\nid = \"a\"\nwine = \"1\"\n\
             url = \"https://example.org/a.tar.xz\"\nsha256 = \"{sha}\"\nsize = 1\n\n\
             [[runtime]]\nid = \"b\"\nwine = \"2\"\nurl = \"https://example.org/x/b.tar.xz\"\n\
             sha256 = \"{sha}\"\nsize = 22\n"
        );
        let pin = recommended(&two).unwrap();
        assert_eq!(
            (
                pin.id.as_str(),
                pin.wine.as_str(),
                pin.file_name(),
                pin.size
            ),
            ("b", "2", "b.tar.xz", 22)
        );
        assert!(recommended("schema = 1\n").is_err());
        assert!(recommended(&two.replace("recommended = \"b\"", "recommended = \"c\"")).is_err());
        assert!(recommended(&two.replace("size = 22", "size = many")).is_err());
        assert!(recommended(&two.replace(&sha, "short")).is_err());
        assert!(
            recommended(&two.replace("https://example.org/x/", "http://example.org/x/")).is_err()
        );
        assert_eq!(pin.overlay, None);
    }

    #[test]
    fn an_overlay_is_read_with_its_source_and_checked() {
        let (sha, src, file) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        let text = format!(
            "schema = 1\nrecommended = \"p\"\n\n[[runtime]]\nid = \"p\"\nwine = \"11.21\"\n\
             url = \"https://example.org/w.tar.xz\"\nsha256 = \"{sha}\"\nsize = 5\n\
             overlay_source = \"https://example.org/wine-11.21.tar.xz\"\noverlay_source_sha256 = \"{src}\"\n\n\
             [[runtime.overlay]]\npath = \"lib/wine/x86_64-unix/ntdll.so\"\nsha256 = \"{file}\"\nsize = 9\n"
        );
        let pin = recommended(&text).unwrap();
        assert_eq!(
            (pin.sha256.as_str(), pin.size),
            (sha.as_str(), 5),
            "the overlay's fields are the Runtime's"
        );
        assert_eq!(
            pin.overlay,
            Some(Overlay {
                source: "https://example.org/wine-11.21.tar.xz".into(),
                source_sha256: src.clone(),
                files: vec![("lib/wine/x86_64-unix/ntdll.so".into(), file.clone(), 9)],
            })
        );
        for broken in [
            text.replace("lib/wine/x86_64-unix/ntdll.so", "../ntdll.so"),
            text.replace("lib/wine/x86_64-unix/ntdll.so", "/lib/ntdll.so"),
            text.replace("lib/wine/x86_64-unix/ntdll.so", "lib/./ntdll.so"),
            text.replace("size = 9", "size = nine"),
            text.replace(&file, "short"),
            text.replace("overlay_source = \"https://", "overlay_source = \"http://"),
            text.replace(&format!("overlay_source_sha256 = \"{src}\"\n"), ""),
            text.replace("[[runtime.overlay]]\n", "")
                .replace("path = ", "x = "),
        ] {
            assert!(recommended(&broken).is_err(), "taken: {broken}");
        }
    }
}
