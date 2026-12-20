//! Release files for the tests of updates (`docs/update.md`), signed with the test keys, which a
//! development build believes when the Bench's local server serves them as a mirror on this
//! machine, and the places that server serves a development build's release page at.

use sha2::{Digest, Sha256};
use ya_line::update::release::{self, Asset, Signer};
use ya_line::update::version::Version;

/// The development build's release page (`crates/ya-line/build.rs`), as the Bench's server serves
/// it through the mirror.
pub const RELEASES: &str = "/releases.ya-line.invalid/ya-line/releases";

/// The test keys, an Ed25519 one and an ML-DSA-65 one. Each one's seed is the SHA-256 of a
/// sentence that says what it is for; their public halves are `ya_line::update::test_keys()`.
pub fn test_signers() -> [Signer; 2] {
    let seed = |sentence: &str| -> [u8; 32] { Sha256::digest(sentence).into() };
    [
        Signer::ed25519_from_seed(&seed(
            "ya-line test release key: trusted only through a mirror on this machine",
        )),
        Signer::ml_dsa_65_from_seed(&seed(
            "ya-line test release key, ML-DSA-65: trusted only through a mirror on this machine",
        )),
    ]
}

/// Keys of both algorithms no build trusts.
pub fn strangers() -> [Signer; 2] {
    [
        Signer::ed25519_from_seed(&[7; 32]),
        Signer::ml_dsa_65_from_seed(&[7; 32]),
    ]
}

/// Where the latest release's file is asked for.
pub fn latest_path() -> String {
    format!("{RELEASES}/latest/download/{}", release::NAME)
}

/// Where the file `name` of the release `version` is.
pub fn asset_path(version: &str, name: &str) -> String {
    format!("{RELEASES}/download/v{version}/{name}")
}

/// A release file of `version` that holds `assets`, each a name and its content, signed with
/// `signers`.
pub fn release_file(version: &str, assets: &[(&str, &[u8])], signers: &[Signer]) -> String {
    let assets: Vec<Asset> = assets
        .iter()
        .map(|(name, bytes)| Asset {
            name: (*name).to_owned(),
            size: bytes.len() as u64,
            sha256: release::hex(&Sha256::digest(bytes)),
        })
        .collect();
    release::signed(
        &release::body(&Version::parse(version).expect("a version"), &assets),
        &signers.iter().collect::<Vec<_>>(),
    )
}

/// An AppImage that stands in for a release's: a script that answers `--version` as ya-line does,
/// with `version`.
pub fn image(version: &str) -> Vec<u8> {
    format!("#!/bin/sh\necho 'ya-line {version}+000000000000'\n").into_bytes()
}
