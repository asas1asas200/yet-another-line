//! Release files for the tests of updates (`docs/update.md`), signed with the test key, which a
//! development build believes when the Bench's local server serves them as a mirror on this
//! machine, and the places that server serves a development build's release page at.

use ring::signature::Ed25519KeyPair;
use sha2::{Digest, Sha256};
use ya_line::update::release::{self, Asset};
use ya_line::update::version::Version;

/// The development build's release page (`crates/ya-line/build.rs`), as the Bench's server serves
/// it through the mirror.
pub const RELEASES: &str = "/releases.ya-line.invalid/ya-line/releases";

/// The test key pair. Its seed is the SHA-256 of a sentence that says what it is for; its public
/// half is `ya_line::update::TEST_KEY`.
pub fn test_pair() -> Ed25519KeyPair {
    let seed =
        Sha256::digest("ya-line test release key: trusted only through a mirror on this machine");
    Ed25519KeyPair::from_seed_unchecked(&seed).expect("a key pair")
}

/// A key pair no build trusts.
pub fn stranger() -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[7; 32]).expect("a key pair")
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
/// `pair`.
pub fn release_file(version: &str, assets: &[(&str, &[u8])], pair: &Ed25519KeyPair) -> String {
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
        &[pair],
    )
}

/// An AppImage that stands in for a release's: a script that answers `--version` as ya-line does,
/// with `version`.
pub fn image(version: &str) -> Vec<u8> {
    format!("#!/bin/sh\necho 'ya-line {version}+000000000000'\n").into_bytes()
}
