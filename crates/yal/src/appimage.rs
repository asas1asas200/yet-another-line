//! The AppImage's entry point (`docs/appimage.md`). The image's `AppRun` is a copy of `yal`, so the
//! AppImage's runtime runs yal before any other program of the image. yal then reads the
//! environment the AppImage was started with before anything, such as a shell, can add to it. It
//! passes that environment on in [`childenv::LAUNCH_ENVIRONMENT`] and puts the copy of yal for
//! long-lived programs into the data directory. Then it runs the image's yal with the arguments,
//! or, without any, the start of the Launcher window, which sets up the GTK and WebKit the image
//! carries for the window alone.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::childenv;
use crate::control;
use crate::paths::Paths;

/// The file name of an AppImage's entry point.
const ENTRY_POINT: &str = "AppRun";
/// The image's yal, which runs a command given to the AppImage.
const YAL: &str = "usr/bin/yal";
/// The start of the Launcher window.
const WINDOW: &str = "usr/libexec/yal/start-window";
/// Arguments that ask about yal itself, for which nothing is set up.
const QUESTIONS: [&str; 4] = ["--version", "-V", "--help", "-h"];

/// The image's root directory, when this program is the image's entry point.
pub fn entry_point() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if exe.file_name()? != ENTRY_POINT {
        return None;
    }
    exe.parent().map(Path::to_owned)
}

/// Runs as the entry point of the image at `root`, with this process's arguments. Returns only
/// when what it runs cannot start, or when the AppImage was started without any environment: an
/// empty one cannot be passed on, and the children would get the window's instead.
pub fn start(root: &Path) -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let yal = root.join(YAL);
    if args
        .first()
        .is_some_and(|a| QUESTIONS.iter().any(|q| a == q))
    {
        return exec(Command::new(&yal).args(&args));
    }
    let Some(environment) = childenv::appimage_launch_environment(root) else {
        eprintln!(
            "yal: the AppImage was started without any environment; start it from a desktop or a shell"
        );
        return ExitCode::FAILURE;
    };
    // A copy that cannot be made now is made when a Supervisor starts, which says why it cannot;
    // here it is only said.
    if let Err(failure) = Paths::from_env().and_then(|paths| control::install_copy(&paths)) {
        eprintln!(
            "yal: the copy for long-lived programs was not made now ({}: {})",
            failure.code.id(),
            failure.reason
        );
    }
    let mut command = if args.is_empty() {
        // The window's start finds the image by `APPDIR`: the runtime sets it to the image's
        // root, and an image unpacked and started without the runtime gets it here.
        let mut window = Command::new(root.join(WINDOW));
        window.env("APPDIR", root);
        window
    } else {
        let mut command = Command::new(&yal);
        command.args(&args);
        command
    };
    childenv::pass_launch_environment(&mut command, &environment);
    exec(&mut command)
}

/// Replaces this process by `command`; returns only when that fails.
fn exec(command: &mut Command) -> ExitCode {
    let error = command.exec();
    eprintln!(
        "yal: cannot run {}: {error}",
        Path::new(command.get_program()).display()
    );
    ExitCode::from(127)
}
