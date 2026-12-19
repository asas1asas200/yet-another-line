//! The release file: what a release of ya-line on the project's release page holds, signed with a
//! release key (`docs/update.md`). Every copy of ya-line reads this format for as long as it is in
//! use, so it changes only by adding keys.
//!
//! ```text
//! ya-line release 1
//! version 1.0.1
//! asset ya-line-x86_64.AppImage 83278328 9f2c…
//! asset ya-line-full-x86_64.AppImage 312345678 ab12…
//! signature 3f9a…
//! ```
//!
//! The first line names the format. Each line after it is a key, a space and the key's value; a
//! key this ya-line does not know is passed over, so that a later release can say more and still
//! be read by this one. The `signature` lines come last, each an Ed25519 signature, in
//! hexadecimal, of every byte before the first of them. Nothing in the file is believed before one
//! of them is found to be the signature of a key this build trusts. More than one lets a release be
//! signed with an old key and its successor while copies that trust either are in use.

use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};

use super::version::Version;

/// The file's name on the release page.
pub const NAME: &str = "ya-line-release.txt";

/// The first line: the format this ya-line reads.
pub const FORMAT: &str = "ya-line release 1";

/// The most a release file may be: more is no file of this format.
pub const LIMIT: usize = 64 * 1024;

/// The key that starts each signature line.
const SIGNATURE: &str = "signature";

/// An Ed25519 public key.
pub type Key = [u8; 32];

/// An AppImage a release holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Its file name on the release page.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256, lowercase hexadecimal.
    pub sha256: String,
}

/// A release, read from its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Its version.
    pub version: Version,
    /// The AppImages it holds.
    pub assets: Vec<Asset>,
}

impl Release {
    /// The AppImage it holds under `name`.
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Reads a release file, once one of its signatures is found to be of one of `keys`.
pub fn read(bytes: &[u8], keys: &[Key]) -> Result<Release, String> {
    if bytes.len() > LIMIT {
        return Err(format!("it is larger than {LIMIT} bytes"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())?;
    let first = text.split('\n').next().unwrap_or_default();
    if first != FORMAT {
        return Err(match first.strip_prefix("ya-line release ") {
            Some(other) => format!("its format, {other:?}, is not one this ya-line reads"),
            None => "it is not a release file of ya-line".to_owned(),
        });
    }
    let Some(start) = signatures_start(text) else {
        return Err("it carries no signature".into());
    };
    let (signed, tail) = text.split_at(start);
    let mut signatures = Vec::new();
    for line in tail.strip_suffix('\n').unwrap_or(tail).split('\n') {
        let signature = line
            .strip_prefix(SIGNATURE)
            .and_then(|rest| rest.strip_prefix(' '))
            .and_then(decode::<64>)
            .ok_or_else(|| {
                "after its first signature line comes a line that is no signature".to_owned()
            })?;
        signatures.push(signature);
    }
    let vouched = signatures.iter().any(|signature| {
        keys.iter().any(|key| {
            UnparsedPublicKey::new(&ED25519, key)
                .verify(signed.as_bytes(), signature)
                .is_ok()
        })
    });
    if !vouched {
        return Err("no signature on it is of a key this ya-line trusts".into());
    }
    // Signed by a trusted key: from here on, what it says is believed once it reads.
    let mut version = None;
    let mut assets: Vec<Asset> = Vec::new();
    // The signed part ends where a line ends: the signature lines start on lines of their own.
    let lines = signed.strip_suffix('\n').unwrap_or(signed);
    for (index, line) in lines.split('\n').enumerate().skip(1) {
        let number = index + 1;
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "" => return Err(format!("line {number} names no key")),
            "version" => {
                if version.is_some() {
                    return Err(format!("line {number} names the version a second time"));
                }
                version = Some(Version::parse(value).map_err(|e| format!("line {number}: {e}"))?);
            }
            "asset" => {
                let asset = asset(value).map_err(|e| format!("line {number}: {e}"))?;
                if assets.iter().any(|a| a.name == asset.name) {
                    return Err(format!("line {number} names {} a second time", asset.name));
                }
                assets.push(asset);
            }
            // A key of a later release: passed over.
            _ => {}
        }
    }
    let version = version.ok_or_else(|| "it names no version".to_owned())?;
    Ok(Release { version, assets })
}

/// Where the signature lines start: the first line that is one.
fn signatures_start(text: &str) -> Option<usize> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with(&format!("{SIGNATURE} ")) {
            return Some(at);
        }
        at += line.len();
    }
    None
}

/// An `asset` line's value: its name, size and SHA-256.
fn asset(value: &str) -> Result<Asset, String> {
    let mut parts = value.split(' ');
    let (Some(name), Some(size), Some(sha256), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("an asset is a name, a size and a SHA-256".into());
    };
    if !is_file_name(name) {
        return Err(format!("{name:?} is not a file name a release holds"));
    }
    let plain = !size.starts_with('0') && size.bytes().all(|b| b.is_ascii_digit());
    let size = plain
        .then(|| size.parse::<u64>().ok())
        .flatten()
        .ok_or_else(|| format!("{size:?} is not the size of a file"))?;
    if sha256.len() != 64
        || !sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(format!(
            "{sha256:?} is not a SHA-256 in lowercase hexadecimal"
        ));
    }
    Ok(Asset {
        name: name.to_owned(),
        size,
        sha256: sha256.to_owned(),
    })
}

/// A file name of a release: ASCII letters, digits, dots, hyphens and underscores, not starting
/// with a dot, so that it stays one segment of an address and of a path.
pub fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// `N` bytes from their hexadecimal, lowercase or not.
fn decode<const N: usize>(hex: &str) -> Option<[u8; N]> {
    if hex.len() != 2 * N {
        return None;
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(bytes)
}

/// A key from its hexadecimal.
pub fn key(hex: &str) -> Option<Key> {
    decode::<32>(hex)
}

/// The keys a list names, one in hexadecimal on each line; empty lines and lines that start with
/// `#` say nothing.
pub fn keys(list: &str) -> Result<Vec<Key>, String> {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            key(line).ok_or_else(|| format!("{line:?} is not an Ed25519 public key in hexadecimal"))
        })
        .collect()
}

/// The text of a release file before its signatures: what a key signs.
pub fn body(version: &Version, assets: &[Asset]) -> String {
    let mut text = format!("{FORMAT}\nversion {version}\n");
    for asset in assets {
        text.push_str(&format!(
            "asset {} {} {}\n",
            asset.name, asset.size, asset.sha256
        ));
    }
    text
}

/// A release file: `body`, then a signature of it by each key pair.
pub fn signed(body: &str, pairs: &[&Ed25519KeyPair]) -> String {
    let mut text = body.to_owned();
    for pair in pairs {
        let signature = pair.sign(body.as_bytes());
        text.push_str(&format!("{SIGNATURE} {}\n", hex(signature.as_ref())));
    }
    text
}

/// A key pair from a private key as `openssl genpkey -algorithm ed25519` writes it: PKCS#8 in
/// PEM.
pub fn key_pair(pem: &str) -> Result<Ed25519KeyPair, String> {
    let (label, der) = der::pem::decode_vec(pem.trim().as_bytes())
        .map_err(|e| format!("the key is not in PEM: {e}"))?;
    if label != "PRIVATE KEY" {
        return Err(format!("the PEM holds a {label}, not a PRIVATE KEY"));
    }
    Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der)
        .map_err(|e| format!("the key is not an Ed25519 private key: {e}"))
}

/// The public key of a key pair.
pub fn public(pair: &Ed25519KeyPair) -> Key {
    let mut key = [0; 32];
    key.copy_from_slice(pair.public_key().as_ref());
    key
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    crate::runtime::download::hex(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(seed: u8) -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
    }

    fn assets() -> Vec<Asset> {
        vec![
            Asset {
                name: "ya-line-x86_64.AppImage".into(),
                size: 83_278_328,
                sha256: "a".repeat(64),
            },
            Asset {
                name: "ya-line-full-x86_64.AppImage".into(),
                size: 312_345_678,
                sha256: "b".repeat(64),
            },
        ]
    }

    fn file(version: &str, signers: &[&Ed25519KeyPair]) -> String {
        signed(&body(&Version::parse(version).unwrap(), &assets()), signers)
    }

    #[test]
    fn a_release_file_signed_with_a_trusted_key_is_read() {
        let (one, two) = (pair(1), pair(2));
        let text = file("1.0.1", &[&one]);
        assert!(text.starts_with(
            "ya-line release 1\nversion 1.0.1\nasset ya-line-x86_64.AppImage 83278328 "
        ));
        let release = read(text.as_bytes(), &[public(&two), public(&one)]).unwrap();
        assert_eq!(release.version.to_string(), "1.0.1");
        assert_eq!(release.assets, assets());
        assert_eq!(
            release
                .asset("ya-line-full-x86_64.AppImage")
                .map(|a| a.size),
            Some(312_345_678)
        );
        assert_eq!(release.asset("ya-line-aarch64.AppImage"), None);
        // Signed with an old key and its successor, it is read by copies that trust either.
        let both = file("1.0.2", &[&one, &two]);
        assert!(read(both.as_bytes(), &[public(&one)]).is_ok());
        assert!(read(both.as_bytes(), &[public(&two)]).is_ok());
    }

    #[test]
    fn a_release_file_is_believed_only_with_a_trusted_signature() {
        let (one, two) = (pair(1), pair(2));
        let text = file("1.0.1", &[&one]);
        let refused = read(text.as_bytes(), &[public(&two)]).unwrap_err();
        assert!(refused.contains("trusts"), "{refused}");
        assert!(read(text.as_bytes(), &[]).is_err());
        // A byte changed anywhere the signature covers.
        let changed = text.replacen("1.0.1", "9.0.1", 1);
        assert!(
            read(changed.as_bytes(), &[public(&one)])
                .unwrap_err()
                .contains("trusts")
        );
        let swapped = text.replacen(&"a".repeat(64), &"c".repeat(64), 1);
        assert!(read(swapped.as_bytes(), &[public(&one)]).is_err());
        // A line slipped in after the signature is refused, not passed over.
        let appended = format!("{text}version 9.0.0\n");
        let refused = read(appended.as_bytes(), &[public(&one)]).unwrap_err();
        assert!(refused.contains("no signature"), "{refused}");
        let unsigned = body(&Version::parse("1.0.1").unwrap(), &assets());
        assert_eq!(
            read(unsigned.as_bytes(), &[public(&one)]).unwrap_err(),
            "it carries no signature"
        );
        let garbled = text.replace("signature ", "signature zz");
        assert!(read(garbled.as_bytes(), &[public(&one)]).is_err());
    }

    #[test]
    fn other_formats_and_other_files_are_not_read() {
        let one = pair(1);
        let later = file("1.0.1", &[&one]).replacen("ya-line release 1", "ya-line release 2", 1);
        assert_eq!(
            read(later.as_bytes(), &[public(&one)]).unwrap_err(),
            "its format, \"2\", is not one this ya-line reads"
        );
        assert_eq!(
            read(b"<html>Not Found</html>", &[public(&one)]).unwrap_err(),
            "it is not a release file of ya-line"
        );
        assert!(read(&[0xff, 0xfe], &[public(&one)]).is_err());
        let huge = format!("{FORMAT}\nx {}\n", "y".repeat(LIMIT));
        assert!(
            read(huge.as_bytes(), &[public(&one)])
                .unwrap_err()
                .contains("larger")
        );
    }

    #[test]
    fn keys_a_later_release_adds_are_passed_over_and_known_ones_must_read() {
        let one = pair(1);
        let check = |body: &str| read(signed(body, &[&one]).as_bytes(), &[public(&one)]);
        let later = format!(
            "{FORMAT}\nversion 1.2.0\nnotes https://example.org/notes\nasset a.AppImage 10 {}\nminimum 1.0.0\n",
            "d".repeat(64)
        );
        let release = check(&later).unwrap();
        assert_eq!(release.version.to_string(), "1.2.0");
        assert_eq!(release.assets.len(), 1);
        for (body, why) in [
            (format!("{FORMAT}\n"), "it names no version"),
            (
                format!("{FORMAT}\nversion 1.0\n"),
                "line 2: \"1.0\" is not a version",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\nversion 1.0.1\n"),
                "line 3 names the version a second time",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\n\n"),
                "line 3 names no key",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\nasset a.AppImage 10\n"),
                "line 3: an asset is a name",
            ),
            (
                format!(
                    "{FORMAT}\nversion 1.0.0\nasset ../a 10 {}\n",
                    "d".repeat(64)
                ),
                "line 3: \"../a\" is not a file name",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\nasset .a 10 {}\n", "d".repeat(64)),
                "is not a file name",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\nasset a 0 {}\n", "d".repeat(64)),
                "\"0\" is not the size",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\nasset a 010 {}\n", "d".repeat(64)),
                "\"010\" is not the size",
            ),
            (
                format!("{FORMAT}\nversion 1.0.0\nasset a 10 {}\n", "D".repeat(64)),
                "is not a SHA-256",
            ),
            (
                format!(
                    "{FORMAT}\nversion 1.0.0\nasset a 1 {0}\nasset a 2 {0}\n",
                    "d".repeat(64)
                ),
                "line 4 names a a second time",
            ),
        ] {
            let refused = check(&body).unwrap_err();
            assert!(
                refused.starts_with(why) || refused.contains(why),
                "{body:?}: {refused}"
            );
        }
    }

    #[test]
    fn keys_are_listed_one_on_a_line_in_hexadecimal() {
        let one = pair(1);
        let list = format!("# The project's release keys.\n\n{}\n", hex(&public(&one)));
        assert_eq!(keys(&list).unwrap(), vec![public(&one)]);
        assert!(keys("# none yet\n").unwrap().is_empty());
        assert!(keys("abcd\n").is_err());
    }

    #[test]
    fn a_private_key_in_pem_as_openssl_writes_it_is_read() {
        // `openssl genpkey -algorithm ed25519`, of a key made for this test alone.
        let pem = "-----BEGIN PRIVATE KEY-----\n\
                   MC4CAQAwBQYDK2VwBCIEIAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE\n\
                   -----END PRIVATE KEY-----\n";
        let pair = key_pair(pem).unwrap();
        assert_eq!(
            public(&pair),
            public(&Ed25519KeyPair::from_seed_unchecked(&[4; 32]).unwrap())
        );
        assert!(
            key_pair("-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEA\n-----END PUBLIC KEY-----\n")
                .is_err()
        );
        assert!(key_pair("not a key").is_err());
    }
}
