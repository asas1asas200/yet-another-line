//! Embeds the build identifier shown in `ya-line --version` and recorded in an Environment's stamp,
//! the address the build fetches the Compatibility list from (`docs/compatibility.md`), and the
//! release page it looks for newer versions on (`docs/update.md`).

use std::process::Command;

/// The address a development build (Cargo's `debug` profile) fetches the Compatibility list from
/// when the build names none: a host under `.invalid`, which no network resolves, so that only a
/// mirror on the same machine answers it, as a Bench's local server does for the tests. A release
/// build that names none has no address and never fetches.
const DEVELOPMENT_ADDRESS: &str = "https://compatibility.ya-line.invalid/compatibility-1.json";

/// The release page a development build looks for newer versions on when the build names none:
/// under `.invalid` too, for the tests' local server alone. A release build that names none never
/// looks.
const DEVELOPMENT_RELEASES: &str = "https://releases.ya-line.invalid/ya-line/releases";

fn main() {
    println!("cargo:rerun-if-env-changed=YA_LINE_BUILD_ID");
    let id = std::env::var("YA_LINE_BUILD_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .or_else(git_id)
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=YA_LINE_BUILD_ID={id}");

    // Set, even to nothing, the variable decides; unset, the profile does.
    println!("cargo:rerun-if-env-changed=YA_LINE_COMPATIBILITY_URL");
    let address = match std::env::var("YA_LINE_COMPATIBILITY_URL") {
        Ok(address) => address,
        Err(_) if std::env::var("PROFILE").as_deref() == Ok("debug") => {
            DEVELOPMENT_ADDRESS.to_owned()
        }
        Err(_) => String::new(),
    };
    assert!(
        usable(&address),
        "YA_LINE_COMPATIBILITY_URL must be empty or an https:// address, not {address:?}"
    );
    println!("cargo:rustc-env=YA_LINE_COMPATIBILITY_URL={address}");

    println!("cargo:rerun-if-env-changed=YA_LINE_RELEASES_URL");
    let releases = match std::env::var("YA_LINE_RELEASES_URL") {
        Ok(releases) => releases,
        Err(_) if std::env::var("PROFILE").as_deref() == Ok("debug") => {
            DEVELOPMENT_RELEASES.to_owned()
        }
        Err(_) => String::new(),
    };
    assert!(
        usable(&releases),
        "YA_LINE_RELEASES_URL must be empty or an https:// address, not {releases:?}"
    );
    println!("cargo:rustc-env=YA_LINE_RELEASES_URL={releases}");

    // The App profile an Environment uses unless the configuration names another
    // (`docs/app-profile.md`): LINE's in the AppImage, which `scripts/build-appimage` builds with
    // `YA_LINE_DEFAULT_PROFILE=line`, and the Stand-in's in every other build, so that development
    // and the tests run against the Stand-in unless they name LINE.
    println!("cargo:rerun-if-env-changed=YA_LINE_DEFAULT_PROFILE");
    let profile = std::env::var("YA_LINE_DEFAULT_PROFILE")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "stand-in".to_owned());
    assert!(
        ["stand-in", "line"].contains(&profile.as_str()),
        "YA_LINE_DEFAULT_PROFILE must name a built-in App profile, stand-in or line, not {profile:?}"
    );
    println!("cargo:rustc-env=YA_LINE_DEFAULT_PROFILE={profile}");
}

/// Whether an address can be embedded: none, or HTTPS without spaces or control characters.
fn usable(address: &str) -> bool {
    address.is_empty()
        || (address.starts_with("https://")
            && address.len() > "https://".len()
            && !address.chars().any(|c| c.is_whitespace() || c.is_control()))
}

/// The checkout's commit, with `.dirty` when the working tree has changes. The value is
/// recomputed when HEAD, the index or the refs change; an unstaged edit made after the last build
/// script run keeps the earlier value. Release builds start from a clean checkout, where this
/// does not arise.
fn git_id() -> Option<String> {
    let top = run(&["rev-parse", "--show-toplevel"])?;
    for watched in [".git/HEAD", ".git/index", ".git/refs"] {
        println!("cargo:rerun-if-changed={top}/{watched}");
    }
    let commit = run(&["rev-parse", "--short=12", "HEAD"])?;
    let dirty = Command::new("git")
        .args(["diff-index", "--quiet", "HEAD", "--"])
        .status()
        .map(|s| !s.success())
        .unwrap_or(false);
    Some(if dirty {
        format!("{commit}.dirty")
    } else {
        commit
    })
}

fn run(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}
