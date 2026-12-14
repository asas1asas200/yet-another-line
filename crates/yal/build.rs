//! Embeds the build identifier shown in `yal --version` and recorded in an Environment's stamp.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=YAL_BUILD_ID");
    let id = std::env::var("YAL_BUILD_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .or_else(git_id)
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=YAL_BUILD_ID={id}");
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
