//! Builds the Tauri context. A build that embeds the frontend (the `custom-protocol` feature, on by
//! default) refuses a built frontend older than its sources, so a window never ships, or is
//! tested, with a frontend that no longer matches the code.

use std::path::Path;
use std::time::SystemTime;

/// What the built frontend is made from, relative to `launcher/`.
const FRONTEND_SOURCES: &[&str] = &[
    "src",
    "index.html",
    "package.json",
    "package-lock.json",
    "vite.config.ts",
];

fn newest(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return meta.modified().ok();
    }
    std::fs::read_dir(path)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| newest(&entry.path()))
        .max()
}

fn main() {
    if std::env::var_os("CARGO_FEATURE_CUSTOM_PROTOCOL").is_some() {
        let launcher = Path::new("..");
        for source in FRONTEND_SOURCES {
            println!("cargo:rerun-if-changed=../{source}");
        }
        println!("cargo:rerun-if-changed=../dist");
        let built = std::fs::metadata(launcher.join("dist/index.html")).and_then(|m| m.modified());
        let sources = FRONTEND_SOURCES
            .iter()
            .filter_map(|s| newest(&launcher.join(s)))
            .max();
        match (built, sources) {
            (Err(_), _) => panic!(
                "the Launcher's frontend is not built: run `npm --prefix launcher run build` first"
            ),
            (Ok(built), Some(sources)) if built < sources => panic!(
                "the Launcher's built frontend is older than its sources: run \
                 `npm --prefix launcher run build` again"
            ),
            _ => {}
        }
    }
    tauri_build::build();
}
