//! The release file: what a release of ya-line on the project's release page holds, signed with the
//! release keys (`docs/update.md`). Every copy of ya-line reads this format for as long as it is in
//! use, so it changes only by additions.
//!
//! ```text
//! ya-line release 1
//! version 1.0.1
//! asset ya-line-x86_64.AppImage 83278328 9f2c…
//! asset ya-line-full-x86_64.AppImage 312345678 ab12…
//! signature ed25519 3f9a…
//! signature ml-dsa-65 c0de…
//! ```
//!
//! The first line names the format. Each line after it is a key, a space and the key's value; a
//! key this ya-line does not know is passed over, so that a later release can say more and still
//! be read by this one. The `signature` lines come last, each the name of an algorithm and a
//! signature, in hexadecimal, of every byte before the first of them. Nothing in the file is
//! believed before it carries, for each algorithm this ya-line requires, Ed25519 and ML-DSA-65
//! (FIPS 204, with an empty context), the signature of a key this build trusts: a forger must break
//! both. A signature of an algorithm this ya-line does not know is passed over, so that a later
//! release can add one. More than one of an algorithm lets a release be signed with an old key and
//! its successor while copies that trust either are in use.

use der::asn1::{AnyRef, ObjectIdentifier, OctetStringRef};
use der::{Decode, Sequence};
use ml_dsa::{EncodedVerifyingKey, Keypair as _, MlDsa65, Seed, Signature as MlDsaSignature};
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

/// The context ML-DSA signs and verifies with: none.
const CONTEXT: &[u8] = b"";

/// The algorithms of PKCS#8 private keys, by their object identifiers.
const ED25519_OID: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.112");
const ML_DSA_65_OID: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.3.18");

/// An algorithm a release file is signed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    /// Ed25519 (RFC 8032), as ring verifies it.
    Ed25519,
    /// ML-DSA-65 (FIPS 204), a signature that a quantum computer is not known to break.
    MlDsa65,
}

impl Algorithm {
    /// The algorithms a release file must be signed with, every one.
    pub const REQUIRED: [Algorithm; 2] = [Algorithm::Ed25519, Algorithm::MlDsa65];

    /// Its name in the release file and in the list of keys.
    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Ed25519 => "ed25519",
            Algorithm::MlDsa65 => "ml-dsa-65",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::REQUIRED.into_iter().find(|a| a.name() == name)
    }

    /// The size of its public keys, in bytes.
    fn key_size(self) -> usize {
        match self {
            Algorithm::Ed25519 => 32,
            Algorithm::MlDsa65 => 1952,
        }
    }

    /// The size of its signatures, in bytes.
    fn signature_size(self) -> usize {
        match self {
            Algorithm::Ed25519 => 64,
            Algorithm::MlDsa65 => 3309,
        }
    }
}

/// A public key a release file may be signed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// Its algorithm.
    pub algorithm: Algorithm,
    /// The key, encoded as its algorithm encodes it: 32 bytes for Ed25519, 1952 for ML-DSA-65.
    pub bytes: Vec<u8>,
}

impl Key {
    /// Whether `signature`, of this key's algorithm, is this key's signature of `message`.
    fn verifies(&self, message: &[u8], signature: &[u8]) -> bool {
        match self.algorithm {
            Algorithm::Ed25519 => UnparsedPublicKey::new(&ED25519, &self.bytes)
                .verify(message, signature)
                .is_ok(),
            Algorithm::MlDsa65 => {
                let Ok(encoded) = EncodedVerifyingKey::<MlDsa65>::try_from(self.bytes.as_slice())
                else {
                    return false;
                };
                let Ok(signature) = MlDsaSignature::<MlDsa65>::try_from(signature) else {
                    return false;
                };
                ml_dsa::VerifyingKey::<MlDsa65>::decode(&encoded)
                    .verify_with_context(message, CONTEXT, &signature)
            }
        }
    }

    /// The key as the list of keys names it: its algorithm and its bytes in hexadecimal.
    pub fn line(&self) -> String {
        format!("{} {}", self.algorithm.name(), hex(&self.bytes))
    }
}

/// A private key a release file is signed with.
pub enum Signer {
    /// An Ed25519 key pair.
    Ed25519(Ed25519KeyPair),
    /// An ML-DSA-65 signing key, from its seed.
    MlDsa65(Box<ml_dsa::SigningKey<MlDsa65>>),
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Signer({})", self.algorithm().name())
    }
}

impl Signer {
    /// An Ed25519 signer from its 32-byte seed.
    pub fn ed25519_from_seed(seed: &[u8; 32]) -> Self {
        Signer::Ed25519(Ed25519KeyPair::from_seed_unchecked(seed).expect("32 bytes are a seed"))
    }

    /// An ML-DSA-65 signer from its 32-byte seed (`ML-DSA.KeyGen_internal`).
    pub fn ml_dsa_65_from_seed(seed: &[u8; 32]) -> Self {
        Signer::MlDsa65(Box::new(ml_dsa::SigningKey::from_seed(&Seed::from(*seed))))
    }

    /// Its algorithm.
    pub fn algorithm(&self) -> Algorithm {
        match self {
            Signer::Ed25519(_) => Algorithm::Ed25519,
            Signer::MlDsa65(_) => Algorithm::MlDsa65,
        }
    }

    /// Its public key.
    pub fn public(&self) -> Key {
        let bytes = match self {
            Signer::Ed25519(pair) => pair.public_key().as_ref().to_vec(),
            Signer::MlDsa65(key) => key.verifying_key().encode().to_vec(),
        };
        Key {
            algorithm: self.algorithm(),
            bytes,
        }
    }

    /// Its signature of `message`: ML-DSA's deterministic variant, as a release is signed on one
    /// computer, from files that do not change.
    fn sign(&self, message: &[u8]) -> Vec<u8> {
        match self {
            Signer::Ed25519(pair) => pair.sign(message).as_ref().to_vec(),
            Signer::MlDsa65(key) => key
                .expanded_key()
                .sign_deterministic(message, CONTEXT)
                .expect("an empty context")
                .encode()
                .to_vec(),
        }
    }
}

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

/// Reads a release file, once it carries, for each algorithm ya-line requires, a signature of one
/// of `keys`.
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
        let Some(rest) = line
            .strip_prefix(SIGNATURE)
            .and_then(|rest| rest.strip_prefix(' '))
        else {
            return Err("after its first signature line comes a line that is no signature".into());
        };
        let Some((name, value)) = rest.split_once(' ') else {
            return Err(format!("the signature line {line:?} names no algorithm"));
        };
        // A signature of an algorithm a later release adds: passed over.
        let Some(algorithm) = Algorithm::from_name(name) else {
            continue;
        };
        let signature = decode(value)
            .filter(|s| s.len() == algorithm.signature_size())
            .ok_or_else(|| format!("an {name} signature on it does not read"))?;
        signatures.push((algorithm, signature));
    }
    for algorithm in Algorithm::REQUIRED {
        let name = algorithm.name();
        let trusted: Vec<&Key> = keys.iter().filter(|k| k.algorithm == algorithm).collect();
        if trusted.is_empty() {
            return Err(format!("this ya-line trusts no {name} key"));
        }
        let vouched = signatures
            .iter()
            .filter(|(a, _)| *a == algorithm)
            .any(|(_, signature)| {
                trusted
                    .iter()
                    .any(|k| k.verifies(signed.as_bytes(), signature))
            });
        if !vouched {
            return Err(format!(
                "no {name} signature on it is of a key this ya-line trusts"
            ));
        }
    }
    // Signed by trusted keys: from here on, what it says is believed once it reads.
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

/// Bytes from their hexadecimal, lowercase or not.
fn decode(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
}

/// The start of a long value, for a message that names it.
fn start_of(value: &str) -> &str {
    value.get(..16).unwrap_or(value)
}

/// The keys a list names, one on each line: its algorithm's name, a space and the key in
/// hexadecimal; empty lines and lines that start with `#` say nothing.
pub fn keys(list: &str) -> Result<Vec<Key>, String> {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let Some((name, value)) = line.split_once(' ') else {
                return Err(format!("{:?}… names no algorithm", start_of(line)));
            };
            let algorithm = Algorithm::from_name(name)
                .ok_or_else(|| format!("{name:?} is not an algorithm of release keys"))?;
            let bytes = decode(value)
                .filter(|b| b.len() == algorithm.key_size())
                .ok_or_else(|| {
                    format!(
                        "{:?}… is not an {name} public key in hexadecimal",
                        start_of(value)
                    )
                })?;
            Ok(Key { algorithm, bytes })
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

/// A release file: `body`, then a signature of it by each signer.
pub fn signed(body: &str, signers: &[&Signer]) -> String {
    let mut text = body.to_owned();
    for signer in signers {
        let signature = signer.sign(body.as_bytes());
        text.push_str(&format!(
            "{SIGNATURE} {} {}\n",
            signer.algorithm().name(),
            hex(&signature)
        ));
    }
    text
}

/// ML-DSA's private key with its seed and its expanded key, as OpenSSL writes it unless told
/// otherwise (the `both` form of the private key in draft-ietf-lamps-dilithium-certificates).
#[derive(Sequence)]
struct MlDsaBoth<'a> {
    seed: OctetStringRef<'a>,
    expanded_key: OctetStringRef<'a>,
}

/// The seed of an ML-DSA-65 private key, the content of PKCS#8's `privateKey`: the seed alone, or
/// the seed with the expanded key, which must be the seed's. The expanded key alone holds no seed.
fn ml_dsa_seed(private_key: &[u8]) -> Result<[u8; 32], String> {
    let seed: [u8; 32] = match private_key.first() {
        // seed [0] IMPLICIT OCTET STRING (SIZE (32))
        Some(0x80) => private_key
            .get(2..)
            .filter(|_| private_key.get(1) == Some(&32))
            .and_then(|seed| seed.try_into().ok())
            .ok_or("the ML-DSA-65 key's seed is not 32 bytes")?,
        Some(0x30) => {
            let both = MlDsaBoth::from_der(private_key)
                .map_err(|e| format!("the ML-DSA-65 key does not read: {e}"))?;
            let seed: [u8; 32] = both
                .seed
                .as_bytes()
                .try_into()
                .map_err(|_| "the ML-DSA-65 key's seed is not 32 bytes")?;
            let key = ml_dsa::SigningKey::<MlDsa65>::from_seed(&Seed::from(seed));
            // The crate keeps keys as seeds and deprecates their expanded form, which is all
            // this compares.
            #[allow(deprecated)]
            let expanded = key.expanded_key().to_expanded();
            if expanded.as_slice() != both.expanded_key.as_bytes() {
                return Err("the ML-DSA-65 key's expanded key is not its seed's".into());
            }
            seed
        }
        Some(0x04) => {
            return Err(
                "the ML-DSA-65 key holds its expanded key alone, without the seed it \
                        is made from: write it with its seed (openssl pkey -provparam \
                        ml-dsa.output_formats=seed-priv)"
                    .into(),
            );
        }
        _ => return Err("the ML-DSA-65 key does not read".into()),
    };
    Ok(seed)
}

/// The algorithm of a PKCS#8 private key and its `privateKey` (RFC 5958), whatever follows it.
fn private_key_info(der: &[u8]) -> Result<(ObjectIdentifier, &[u8]), String> {
    use der::{Reader, SliceReader};
    let read = || -> der::Result<(ObjectIdentifier, &[u8])> {
        let mut reader = SliceReader::new(der)?;
        let info = reader.sequence(|r| {
            let _version: u8 = r.decode()?;
            let algorithm = r.sequence(|a| {
                let oid: ObjectIdentifier = a.decode()?;
                let _parameters: Option<AnyRef<'_>> = a.decode()?;
                Ok(oid)
            })?;
            let private_key: OctetStringRef<'_> = r.decode()?;
            // Attributes and a public key, which say nothing a release key needs.
            while !r.is_finished() {
                let _: AnyRef<'_> = r.decode()?;
            }
            Ok((algorithm, private_key.as_bytes()))
        })?;
        reader.finish(info)
    };
    read().map_err(|e| format!("the key is not a PKCS#8 private key: {e}"))
}

/// A signer from a private key as OpenSSL writes it, PKCS#8 in PEM: an Ed25519 key
/// (`openssl genpkey -algorithm ed25519`) or an ML-DSA-65 key with its seed (`openssl genpkey
/// -algorithm ML-DSA-65`, OpenSSL 3.5 or later).
pub fn signer(pem: &str) -> Result<Signer, String> {
    let (label, der) = der::pem::decode_vec(pem.trim().as_bytes())
        .map_err(|e| format!("the key is not in PEM: {e}"))?;
    if label != "PRIVATE KEY" {
        return Err(format!("the PEM holds a {label}, not a PRIVATE KEY"));
    }
    let (algorithm, private_key) = private_key_info(&der)?;
    if algorithm == ED25519_OID {
        Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der)
            .map(Signer::Ed25519)
            .map_err(|e| format!("the key is not an Ed25519 private key: {e}"))
    } else if algorithm == ML_DSA_65_OID {
        Ok(Signer::ml_dsa_65_from_seed(&ml_dsa_seed(private_key)?))
    } else {
        Err(format!(
            "the key's algorithm, {algorithm}, is neither Ed25519 nor ML-DSA-65"
        ))
    }
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    crate::runtime::download::hex(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Ed25519 signer and an ML-DSA-65 signer, both from `seed`.
    fn pair(seed: u8) -> [Signer; 2] {
        [
            Signer::ed25519_from_seed(&[seed; 32]),
            Signer::ml_dsa_65_from_seed(&[seed; 32]),
        ]
    }

    fn publics(signers: &[Signer]) -> Vec<Key> {
        signers.iter().map(Signer::public).collect()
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

    fn file(version: &str, signers: &[&Signer]) -> String {
        signed(&body(&Version::parse(version).unwrap(), &assets()), signers)
    }

    #[test]
    fn a_release_file_signed_with_trusted_keys_of_both_algorithms_is_read() {
        let [one_ed, one_ml] = pair(1);
        let [two_ed, two_ml] = pair(2);
        let text = file("1.0.1", &[&one_ed, &one_ml]);
        assert!(text.starts_with(
            "ya-line release 1\nversion 1.0.1\nasset ya-line-x86_64.AppImage 83278328 "
        ));
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[lines.len() - 2].starts_with("signature ed25519 "));
        assert!(lines[lines.len() - 1].starts_with("signature ml-dsa-65 "));
        let trusted = [
            two_ed.public(),
            one_ed.public(),
            two_ml.public(),
            one_ml.public(),
        ];
        let release = read(text.as_bytes(), &trusted).unwrap();
        assert_eq!(release.version.to_string(), "1.0.1");
        assert_eq!(release.assets, assets());
        assert_eq!(
            release
                .asset("ya-line-full-x86_64.AppImage")
                .map(|a| a.size),
            Some(312_345_678)
        );
        assert_eq!(release.asset("ya-line-aarch64.AppImage"), None);
        // Signed with old keys and their successors, it is read by copies that trust either.
        let both = file("1.0.2", &[&one_ed, &two_ed, &one_ml, &two_ml]);
        assert!(read(both.as_bytes(), &publics(&pair(1))).is_ok());
        assert!(read(both.as_bytes(), &publics(&pair(2))).is_ok());
        // An old key of one algorithm and the successor of the other.
        assert!(read(both.as_bytes(), &[one_ed.public(), two_ml.public()]).is_ok());
    }

    #[test]
    fn a_release_file_is_believed_only_with_both_signatures_of_trusted_keys() {
        let [one_ed, one_ml] = pair(1);
        let [two_ed, two_ml] = pair(2);
        let trusted = publics(&pair(1));
        // One algorithm's signature alone, whichever.
        let refused = read(file("1.0.1", &[&one_ed]).as_bytes(), &trusted).unwrap_err();
        assert_eq!(
            refused,
            "no ml-dsa-65 signature on it is of a key this ya-line trusts"
        );
        let refused = read(file("1.0.1", &[&one_ml]).as_bytes(), &trusted).unwrap_err();
        assert_eq!(
            refused,
            "no ed25519 signature on it is of a key this ya-line trusts"
        );
        // Both, one of them by a key not trusted.
        let text = file("1.0.1", &[&one_ed, &two_ml]);
        assert!(
            read(text.as_bytes(), &trusted)
                .unwrap_err()
                .contains("ml-dsa-65")
        );
        let text = file("1.0.1", &[&two_ed, &one_ml]);
        assert!(
            read(text.as_bytes(), &trusted)
                .unwrap_err()
                .contains("ed25519")
        );
        // A ya-line that trusts no key of an algorithm believes nothing.
        let text = file("1.0.1", &[&one_ed, &one_ml]);
        assert_eq!(
            read(text.as_bytes(), &[one_ed.public()]).unwrap_err(),
            "this ya-line trusts no ml-dsa-65 key"
        );
        assert!(read(text.as_bytes(), &[]).is_err());
        // A byte changed anywhere the signatures cover.
        let changed = text.replacen("1.0.1", "9.0.1", 1);
        assert!(
            read(changed.as_bytes(), &trusted)
                .unwrap_err()
                .contains("trusts")
        );
        let swapped = text.replacen(&"a".repeat(64), &"c".repeat(64), 1);
        assert!(read(swapped.as_bytes(), &trusted).is_err());
        // An ML-DSA-65 signature with one byte changed.
        let start = text.find("signature ml-dsa-65 ").unwrap() + "signature ml-dsa-65 ".len();
        let mut flipped = text.clone().into_bytes();
        flipped[start + 100] = if flipped[start + 100] == b'0' {
            b'1'
        } else {
            b'0'
        };
        assert!(read(&flipped, &trusted).unwrap_err().contains("ml-dsa-65"));
        // A line slipped in after the signatures is refused, not passed over.
        let appended = format!("{text}version 9.0.0\n");
        let refused = read(appended.as_bytes(), &trusted).unwrap_err();
        assert!(refused.contains("no signature"), "{refused}");
        let unsigned = body(&Version::parse("1.0.1").unwrap(), &assets());
        assert_eq!(
            read(unsigned.as_bytes(), &trusted).unwrap_err(),
            "it carries no signature"
        );
        let garbled = text.replace("signature ed25519 ", "signature ed25519 zz");
        assert_eq!(
            read(garbled.as_bytes(), &trusted).unwrap_err(),
            "an ed25519 signature on it does not read"
        );
        let unnamed = text.replace("signature ed25519 ", "signature ");
        assert!(read(unnamed.as_bytes(), &trusted).is_err());
    }

    #[test]
    fn a_signature_of_an_algorithm_a_later_release_adds_is_passed_over() {
        let [one_ed, one_ml] = pair(1);
        let text = file("1.0.1", &[&one_ed, &one_ml]);
        let later = format!("{text}signature slh-dsa-shake-128s 0123abcd\n");
        assert!(read(later.as_bytes(), &publics(&pair(1))).is_ok());
        // It does not stand in for one this ya-line requires.
        let alone = format!(
            "{}signature slh-dsa-shake-128s 0123abcd\n",
            file("1.0.1", &[&one_ed])
        );
        assert!(read(alone.as_bytes(), &publics(&pair(1))).is_err());
    }

    #[test]
    fn other_formats_and_other_files_are_not_read() {
        let [one_ed, one_ml] = pair(1);
        let trusted = publics(&pair(1));
        let later = file("1.0.1", &[&one_ed, &one_ml]).replacen(
            "ya-line release 1",
            "ya-line release 2",
            1,
        );
        assert_eq!(
            read(later.as_bytes(), &trusted).unwrap_err(),
            "its format, \"2\", is not one this ya-line reads"
        );
        assert_eq!(
            read(b"<html>Not Found</html>", &trusted).unwrap_err(),
            "it is not a release file of ya-line"
        );
        assert!(read(&[0xff, 0xfe], &trusted).is_err());
        let huge = format!("{FORMAT}\nx {}\n", "y".repeat(LIMIT));
        assert!(
            read(huge.as_bytes(), &trusted)
                .unwrap_err()
                .contains("larger")
        );
    }

    #[test]
    fn keys_a_later_release_adds_are_passed_over_and_known_ones_must_read() {
        let [one_ed, one_ml] = pair(1);
        let trusted = publics(&pair(1));
        let check = |body: &str| read(signed(body, &[&one_ed, &one_ml]).as_bytes(), &trusted);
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
    fn keys_are_listed_one_on_a_line_with_their_algorithm() {
        let [one_ed, one_ml] = pair(1);
        let list = format!(
            "# The project's release keys.\n\n{}\n{}\n",
            one_ed.public().line(),
            one_ml.public().line()
        );
        assert_eq!(keys(&list).unwrap(), vec![one_ed.public(), one_ml.public()]);
        assert!(keys("# none yet\n").unwrap().is_empty());
        assert!(keys("abcd\n").is_err());
        assert!(keys(&format!("rsa {}\n", "ab".repeat(32))).is_err());
        // A key of the wrong size for its algorithm.
        assert!(keys(&format!("ml-dsa-65 {}\n", "ab".repeat(32))).is_err());
        assert!(keys(&format!("ed25519 {}\n", hex(&one_ml.public().bytes))).is_err());
    }

    #[test]
    fn an_ed25519_private_key_in_pem_as_openssl_writes_it_is_read() {
        // `openssl genpkey -algorithm ed25519`, of a key made for this test alone.
        let pem = "-----BEGIN PRIVATE KEY-----\n\
                   MC4CAQAwBQYDK2VwBCIEIAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE\n\
                   -----END PRIVATE KEY-----\n";
        let signer = signer(pem).unwrap();
        assert_eq!(
            signer.public(),
            Signer::ed25519_from_seed(&[4; 32]).public()
        );
        assert!(
            super::signer(
                "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEA\n-----END PUBLIC KEY-----\n"
            )
            .is_err()
        );
        assert!(super::signer("not a key").is_err());
    }

    /// An ML-DSA-65 key made with OpenSSL 3.6 for these tests alone, in the forms OpenSSL writes
    /// (`testdata/`): with its seed and its expanded key, as `openssl genpkey -algorithm ML-DSA-65`
    /// writes it, with its seed alone, and with its expanded key alone; its public key as `openssl
    /// pkey -pubout` gives it; and OpenSSL's signature (`openssl pkeyutl -sign -rawin`) of a message.
    const SEED_PRIV: &str = include_str!("testdata/ml-dsa-65-seed-priv.pem");
    const SEED: &str = include_str!("testdata/ml-dsa-65-seed.pem");
    const PRIV_ONLY: &str = include_str!("testdata/ml-dsa-65-priv-only.pem");
    const PUBLIC: &str = include_str!("testdata/ml-dsa-65-public.hex");
    const OPENSSL_SIGNATURE: &str = include_str!("testdata/ml-dsa-65-openssl-signature.hex");
    const SIGNED_BY_OPENSSL: &[u8] = b"ya-line release 1\nversion 1.0.1\n";

    #[test]
    fn an_ml_dsa_private_key_in_pem_as_openssl_writes_it_is_read_and_signs_as_openssl_verifies() {
        let public = Key {
            algorithm: Algorithm::MlDsa65,
            bytes: decode(PUBLIC.trim()).unwrap(),
        };
        let with_both = signer(SEED_PRIV).unwrap();
        assert_eq!(with_both.algorithm(), Algorithm::MlDsa65);
        assert_eq!(with_both.public(), public);
        assert_eq!(signer(SEED).unwrap().public(), public);
        let refused = signer(PRIV_ONLY).unwrap_err();
        assert!(refused.contains("expanded key alone"), "{refused}");
        // OpenSSL's signature is one ya-line believes, and ya-line's one OpenSSL's key checks.
        let theirs = decode(OPENSSL_SIGNATURE.trim()).unwrap();
        assert!(public.verifies(SIGNED_BY_OPENSSL, &theirs));
        assert!(!public.verifies(b"ya-line release 1\nversion 9.0.1\n", &theirs));
        let ours = with_both.sign(SIGNED_BY_OPENSSL);
        assert_eq!(ours.len(), Algorithm::MlDsa65.signature_size());
        assert!(public.verifies(SIGNED_BY_OPENSSL, &ours));
        // The expanded key must be the seed's.
        let (_, der) = der::pem::decode_vec(SEED_PRIV.trim().as_bytes()).unwrap();
        let mut changed = der.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        let (_, private_key) = private_key_info(&changed).unwrap();
        assert!(
            ml_dsa_seed(private_key)
                .unwrap_err()
                .contains("not its seed's")
        );
    }
}
