//! ya-line's double of Wine (`tests/assets/wine-double.rs`, ticket 55): built with `rustc` into the
//! target directory, once for its source, the Stand-in's version and the compiler, and chosen as a
//! user chooses a Wine at a path (`ya-line runtime use PATH`). `tests/wine_double.rs` holds it to
//! the pinned Runtime on real Wine.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

/// The file the double writes each value it sets or removes to, a line each, while this variable
/// names one.
pub const LOG_VAR: &str = "YA_LINE_WINE_DOUBLE_LOG";

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
}

/// The version the Stand-in's installer installs: `standin/Cargo.toml`'s `[workspace.package]`.
pub fn standin_version() -> String {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../standin/Cargo.toml");
    let text = fs::read_to_string(&manifest).expect("the Stand-in's manifest");
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
        } else if in_package && let Some(value) = line.strip_prefix("version") {
            let value = value.trim_start().trim_start_matches('=').trim();
            return value.trim_matches('"').to_owned();
        }
    }
    panic!("{} names no version", manifest.display());
}

/// The double as a Wine at a path: a directory with `bin/wine`, and `share/wine/wine.inf`, whose
/// time a Prefix it makes is noted as brought up to, as Wine notes a Runtime's. Built at the first
/// call of a test program, unless a build for the same source, version and compiler is there.
pub fn runtime() -> PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(build).clone()
}

fn build() -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/assets/wine-double.rs");
    let code = fs::read(&source).expect("the double's source");
    let version = standin_version();
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let compiler = Command::new(&rustc)
        .arg("-vV")
        .output()
        .unwrap_or_else(|e| panic!("rustc runs, to build the double of Wine: {e}"));
    let mut hash = Sha256::new();
    for part in [&code[..], version.as_bytes(), &compiler.stdout] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    let key: String = hash
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let store = target_dir().join("wine-double");
    let dir = store.join(&key);
    if dir.join("bin/wine").is_file() {
        return dir;
    }
    // Built beside its place and moved into it whole, so that another test program building it at
    // the same moment never runs half of one.
    let partial = store.join(format!("{key}.partial-{}", std::process::id()));
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(partial.join("bin")).expect("the double's directory");
    fs::create_dir_all(partial.join("share/wine")).expect("the double's directory");
    fs::write(partial.join("share/wine/wine.inf"), "").expect("the double's wine.inf");
    let built = Command::new(&rustc)
        .args(["--edition", "2024", "--crate-type", "bin", "--crate-name"])
        .arg("wine_double")
        .args(["-C", "debuginfo=0", "-o"])
        .arg(partial.join("bin/wine"))
        .arg(&source)
        .env("YA_LINE_DOUBLE_STANDIN_VERSION", &version)
        .output()
        .expect("rustc runs");
    assert!(
        built.status.success(),
        "the double of Wine did not build: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    if fs::rename(&partial, &dir).is_err() {
        // Another test program put its build there first.
        let _ = fs::remove_dir_all(&partial);
        assert!(
            dir.join("bin/wine").is_file(),
            "no double at {}",
            dir.display()
        );
    }
    dir
}

/// A value the double's log names as set or removed: its root (`HKCU`, `HKLM`), key and name.
pub type LoggedValue = (String, String, String);

/// A key the double's log names as removed: its root and path.
pub type LoggedKey = (String, String);

/// What the double's log at `path` names: each value set or removed, and each key removed.
pub fn logged(path: &Path) -> (Vec<LoggedValue>, Vec<LoggedKey>) {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut values = Vec::new();
    let mut keys = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["set" | "removed", root, key, name] => {
                values.push(((*root).to_owned(), (*key).to_owned(), (*name).to_owned()));
            }
            ["removed-key", root, key] => keys.push(((*root).to_owned(), (*key).to_owned())),
            _ => panic!("a line the double does not write: {line:?}"),
        }
    }
    (values, keys)
}
