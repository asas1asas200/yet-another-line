//! `ya-line-package`: the checks the AppImage's build runs.
//!
//! ```text
//! ya-line-package inputs CHECKOUT   lists every place the build fetches from, and fails when one
//!                                   is not allowed or is LINE's
//! ya-line-package appdir APPDIR [--forbid PATH]...
//!                                   fails when a file needs a glibc newer than 2.35, is a library
//!                                   of the Host's graphics stack, or is not for every user; when a
//!                                   link leads out of the AppDir; or when a file or link names a
//!                                   PATH, a path of the machine that builds it
//! ya-line-package excludes          prints the graphics stack's file name patterns, one a line,
//!                                   for linuxdeploy's --exclude-library
//! ya-line-package host-libraries APPDIR
//!                                   prints the libraries the AppDir takes from the Host, one a
//!                                   line
//! ya-line-package runtime CHECKOUT  prints the Runtime the manifest recommends, which the full
//!                                   AppImage carries: its identifier, Wine version, address,
//!                                   SHA-256, size and file name, separated by tabs
//! ```
//!
//! Exit status 1 means a check failed, 2 that it could not run.

use std::path::Path;
use std::process::ExitCode;

use package::{appdir, inputs, runtime};

const USAGE: &str = "usage: ya-line-package inputs CHECKOUT | appdir APPDIR [--forbid PATH]... \
                     | excludes | host-libraries APPDIR | runtime CHECKOUT | overlay CHECKOUT";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["inputs", checkout] => check_inputs(Path::new(checkout)),
        ["appdir", dir, rest @ ..] => match forbidden(rest) {
            Some(machine) => check_appdir(Path::new(dir), &machine),
            None => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        },
        ["host-libraries", dir] => match appdir::host_libraries(Path::new(dir)) {
            Ok(libraries) => {
                for library in libraries {
                    println!("{library}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ya-line-package: cannot read {dir}: {e}");
                ExitCode::from(2)
            }
        },
        ["runtime", checkout] => {
            let path = Path::new(checkout).join(runtime::MANIFEST);
            match std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))
                .and_then(|text| runtime::recommended(&text))
            {
                Ok(pin) => {
                    println!(
                        "{}\t{}\t{}\t{}\t{}\t{}",
                        pin.id,
                        pin.wine,
                        pin.url,
                        pin.sha256,
                        pin.size,
                        pin.file_name()
                    );
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("ya-line-package: {why}");
                    ExitCode::from(2)
                }
            }
        }
        ["overlay", checkout] => {
            // The overlay of each Runtime the manifest names that ya-line patches (ADR 0009), for
            // the build to fetch its source and check what each image carries: `source ID URL
            // SHA256`, then `file ID PATH SHA256 SIZE` for each of its files.
            let path = Path::new(checkout).join(runtime::MANIFEST);
            match std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))
                .and_then(|text| runtime::runtimes(&text))
            {
                Ok((_, pins)) => {
                    for pin in pins {
                        let Some(overlay) = pin.overlay else {
                            continue;
                        };
                        let id = pin.id;
                        println!(
                            "source\t{id}\t{}\t{}",
                            overlay.source, overlay.source_sha256
                        );
                        for (file, sha256, size) in overlay.files {
                            println!("file\t{id}\t{file}\t{sha256}\t{size}");
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("ya-line-package: {why}");
                    ExitCode::from(2)
                }
            }
        }
        ["excludes"] => {
            for pattern in appdir::GRAPHICS_STACK {
                println!("{pattern}");
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn check_inputs(checkout: &Path) -> ExitCode {
    let found = match inputs::read(checkout) {
        Ok(found) => found,
        Err(e) => {
            eprintln!("ya-line-package: cannot read what the build fetches: {e}");
            return ExitCode::from(2);
        }
    };
    print!("{found}");
    let refused = found.refused();
    if refused.is_empty() {
        println!("Every place is allowed, and none is LINE's.");
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "ya-line-package: the build would fetch from {}",
            refused.join(", ")
        );
        ExitCode::from(1)
    }
}

/// The paths `--forbid PATH` arguments name; `None` for other arguments, or a path that is empty
/// or the root, which every path would contain.
fn forbidden(args: &[&str]) -> Option<Vec<String>> {
    let mut paths = Vec::new();
    for pair in args.chunks(2) {
        match pair {
            ["--forbid", path] if !path.is_empty() && *path != "/" => {
                paths.push((*path).to_owned())
            }
            _ => return None,
        }
    }
    Some(paths)
}

fn check_appdir(dir: &Path, machine: &[String]) -> ExitCode {
    let rules = appdir::Rules {
        floor: appdir::GLIBC_FLOOR,
        machine,
    };
    let problems = match appdir::check(dir, &rules) {
        Ok(problems) => problems,
        Err(e) => {
            eprintln!("ya-line-package: cannot read {}: {e}", dir.display());
            return ExitCode::from(2);
        }
    };
    let (major, minor) = appdir::GLIBC_FLOOR;
    if problems.is_empty() {
        println!(
            "No file needs a glibc newer than {major}.{minor} or is of the Host's graphics stack, \
             nothing names {} path{} of the machine that built it, no link leads out, and \
             everything is for every user.",
            machine.len(),
            if machine.len() == 1 { "" } else { "s" }
        );
        return ExitCode::SUCCESS;
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    eprintln!(
        "ya-line-package: {} problems in {}",
        problems.len(),
        dir.display()
    );
    ExitCode::from(1)
}
