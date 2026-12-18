//! Embeds the build identifier shown in `ya-line --version` and recorded in an Environment's stamp,
//! and the address the build fetches the Compatibility list from (`docs/compatibility.md`).

use std::process::Command;

/// The address a development build (Cargo's `debug` profile) fetches the Compatibility list from
/// when the build names none: a host under `.invalid`, which no network resolves, so that only a
/// mirror on the same machine answers it, as a Bench's local server does for the tests. A release
/// build that names none has no address and never fetches.
const DEVELOPMENT_ADDRESS: &str = "https://compatibility.ya-line.invalid/compatibility-1.json";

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
    let usable = address.is_empty()
        || (address.starts_with("https://")
            && address.len() > "https://".len()
            && !address.chars().any(|c| c.is_whitespace() || c.is_control()));
    assert!(
        usable,
        "YA_LINE_COMPATIBILITY_URL must be empty or an https:// address, not {address:?}"
    );
    println!("cargo:rustc-env=YA_LINE_COMPATIBILITY_URL={address}");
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
