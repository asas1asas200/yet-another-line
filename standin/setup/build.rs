//! Puts the programs the installer carries into its build: `STANDIN_PAYLOAD` names the directory
//! that holds `stand-in.exe` and `stand-in-launcher.exe`. Without it the installer is built empty
//! and refuses to run, so that the workspace still builds and lints as a whole.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=STANDIN_PAYLOAD");
    println!("cargo::rustc-check-cfg=cfg(payload_missing)");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let payload = std::env::var_os("STANDIN_PAYLOAD").map(PathBuf::from);
    for name in ["stand-in.exe", "stand-in-launcher.exe"] {
        let target = out.join(name);
        match &payload {
            Some(dir) => {
                let source = dir.join(name);
                println!("cargo::rerun-if-changed={}", source.display());
                std::fs::copy(&source, &target)
                    .unwrap_or_else(|e| panic!("{}: {e}", source.display()));
            }
            None => std::fs::write(&target, b"").expect("an empty payload"),
        }
    }
    if payload.is_none() {
        println!("cargo::rustc-cfg=payload_missing");
    }
}
