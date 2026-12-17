//! The Runtime the full AppImage carries (docs/appimage.md): the one the manifest recommends, read
//! from `crates/yal/src/runtime/manifest.toml` line by line, as these checks have no dependency to
//! read TOML with. The manifest's layout is yal's own: `key = value` lines, a `[[runtime]]` line
//! before each Runtime's.

/// The manifest, from the checkout.
pub const MANIFEST: &str = "crates/yal/src/runtime/manifest.toml";

/// The recommended Runtime, as the build fetches and checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub id: String,
    pub wine: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

impl Pin {
    /// The archive's file name: its address's last part, which yal finds it by in the image.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
}

/// The Runtime the manifest `text` recommends.
pub fn recommended(text: &str) -> Result<Pin, String> {
    let mut recommended = None;
    let mut entries: Vec<Vec<(String, String)>> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[runtime]]" {
            entries.push(Vec::new());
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
            Some(entry) => entry.push((key, value)),
            None if key == "recommended" => recommended = Some(value),
            None => {}
        }
    }
    let id = recommended.ok_or("the manifest recommends no Runtime")?;
    let entry = entries
        .iter()
        .find(|entry| entry.iter().any(|(k, v)| k == "id" && *v == id))
        .ok_or_else(|| format!("the manifest names no Runtime {id}"))?;
    let field = |name: &str| {
        entry
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("Runtime {id} has no {name}"))
    };
    let pin = Pin {
        wine: field("wine")?,
        url: field("url")?,
        sha256: field("sha256")?,
        size: field("size")?
            .parse()
            .map_err(|_| format!("Runtime {id}: its size is no number"))?,
        id: id.clone(),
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
        let text = include_str!("../../../crates/yal/src/runtime/manifest.toml");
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
    }
}
