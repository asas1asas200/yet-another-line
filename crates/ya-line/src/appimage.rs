//! The AppImage's entry point (`docs/appimage.md`). The image's `AppRun` is a copy of `ya-line`, so
//! the AppImage's runtime runs ya-line before any other program of the image. ya-line then reads
//! the environment the AppImage was started with before anything, such as a shell, can add to it.
//! It passes that environment on in [`childenv::LAUNCH_ENVIRONMENT`], puts the copy of ya-line for
//! long-lived programs into the data directory, and notes there where the AppImage file is, for
//! those programs and for the menu entry, which it points there (`docs/desktop.md`). Then it runs
//! the image's ya-line with the arguments, or, without any, the start of the Launcher window, which
//! sets up the GTK and WebKit the image carries for the window alone.

use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use crate::childenv;
use crate::control;
use crate::paths::Paths;

/// The file name of an AppImage's entry point.
const ENTRY_POINT: &str = "AppRun";
/// The image's ya-line, which runs a command given to the AppImage.
const YA_LINE: &str = "usr/bin/ya-line";
/// The start of the Launcher window.
const WINDOW: &str = "usr/libexec/ya-line/start-window";
/// Arguments that ask about ya-line itself, for which nothing is set up.
const QUESTIONS: [&str; 4] = ["--version", "-V", "--help", "-h"];

/// The root of the tree the program at `exe` is in, when that tree is laid out as an AppImage is:
/// the program is the image's entry point at its root, or in `usr/bin` below it. Files of the image
/// beside the programs, such as the list of what it carries and the full variant's Runtime archive,
/// are found from there.
pub fn tree_of(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if exe.file_name()? == ENTRY_POINT {
        return Some(dir.to_owned());
    }
    let usr = dir.parent()?;
    if dir.file_name()? == "bin" && usr.file_name()? == "usr" {
        usr.parent().map(Path::to_owned)
    } else {
        None
    }
}

/// [`tree_of`] for this program.
pub fn tree() -> Option<PathBuf> {
    tree_of(&std::env::current_exe().ok()?)
}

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
    let ya_line = root.join(YA_LINE);
    if args
        .first()
        .is_some_and(|a| QUESTIONS.iter().any(|q| a == q))
    {
        return exec(Command::new(&ya_line).args(&args));
    }
    let Some(environment) = childenv::appimage_launch_environment(root) else {
        eprintln!(
            "ya-line: the AppImage was started without any environment; start it from a desktop or a shell"
        );
        return ExitCode::FAILURE;
    };
    // A copy that cannot be made now is made when a Supervisor starts, which says why it cannot;
    // here it is only said.
    let paths = Paths::from_env();
    if let Err(failure) = paths
        .as_ref()
        .map_err(Clone::clone)
        .and_then(control::install_copy)
    {
        eprintln!(
            "ya-line: the copy for long-lived programs was not made now ({}: {})",
            failure.code.id(),
            failure.reason
        );
    }
    // The runtime names the AppImage file when it mounted the image here; an image unpacked and
    // started directly has no file to name.
    let mounted = std::env::var_os("APPDIR").is_some_and(|dir| Path::new(&dir) == root);
    if let (Ok(paths), true, Some(image)) = (&paths, mounted, std::env::var_os("APPIMAGE")) {
        match note(paths, Path::new(&image)) {
            Ok(()) => crate::desktop::follow(paths),
            Err(e) => eprintln!("ya-line: where the AppImage is was not noted now ({e})"),
        }
    }
    let mut command = if args.is_empty() {
        // The window's start finds the image by `APPDIR`: the runtime sets it to the image's
        // root, and an image unpacked and started without the runtime gets it here.
        let mut window = Command::new(root.join(WINDOW));
        window.env("APPDIR", root);
        window
    } else {
        let mut command = Command::new(&ya_line);
        command.args(&args);
        command
    };
    childenv::pass_launch_environment(&mut command, &environment);
    exec(&mut command)
}

/// The file in the data directory that names the AppImage file ya-line was last started from. The
/// programs that outlive the AppImage's process run from the copy of ya-line in the data directory
/// and find the AppImage by it: the Supervisor opens the Launcher window by running it.
pub fn record_path(paths: &Paths) -> PathBuf {
    paths.data.join("appimage.path")
}

/// Notes `image` as the AppImage file ya-line was started from, unless the record names it already.
/// It is written beside the record and renamed into place, so a reader never finds half of it.
fn note(paths: &Paths, image: &Path) -> std::io::Result<()> {
    if !image.is_absolute() {
        return Err(std::io::Error::other(format!(
            "{} is not an absolute path",
            image.display()
        )));
    }
    let record = record_path(paths);
    if fs::read(&record).ok().as_deref() == Some(image.as_os_str().as_bytes()) {
        return Ok(());
    }
    fs::create_dir_all(&paths.data)?;
    let partial = paths
        .data
        .join(format!("appimage.path.{}", std::process::id()));
    let written = fs::write(&partial, image.as_os_str().as_bytes())
        .and_then(|()| fs::rename(&partial, &record));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

/// Notes the AppImage this ya-line runs from, when it runs from a mounted image, as the commands
/// the Launcher window runs do: the image's runtime names the file (`APPIMAGE`) and where it
/// mounted the image (`APPDIR`), and this program lies inside it. A Wipe from the window removes
/// the note with ya-line's data folder; the next Supervisor's start, from the same window, makes it
/// again, so that the tray can open the window. Nothing is said when it cannot be noted: the next
/// start from the AppImage notes it.
pub fn note_running_image(paths: &Paths) {
    let (Some(dir), Some(image), Ok(exe)) = (
        std::env::var_os("APPDIR"),
        std::env::var_os("APPIMAGE"),
        std::env::current_exe(),
    ) else {
        return;
    };
    if runs_from(&exe, Path::new(&dir)) && note(paths, Path::new(&image)).is_ok() {
        crate::desktop::follow(paths);
    }
}

/// Whether the program at `exe` lies inside the image mounted at `dir`.
fn runs_from(exe: &Path, dir: &Path) -> bool {
    dir.is_absolute() && exe.starts_with(dir) && exe != dir
}

/// The AppImage file ya-line was last started from, while a file is there.
pub fn recorded(paths: &Paths) -> Option<PathBuf> {
    let path = PathBuf::from(OsString::from_vec(fs::read(record_path(paths)).ok()?));
    (path.is_absolute() && path.is_file()).then_some(path)
}

/// Opens the Launcher window as a desktop does: runs the AppImage ya-line was last started from,
/// without arguments, from the clean child environment, without standard streams and in a
/// process group of its own. A thread waits for it to end.
pub fn open_window(paths: &Paths) -> Result<(), String> {
    let image = recorded(paths).ok_or_else(|| {
        format!(
            "no AppImage is known: {} names none that is there",
            record_path(paths).display()
        )
    })?;
    let mut command = childenv::command(&image, std::iter::empty::<(&str, &str)>());
    command
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child =
        control::spawn_written(&mut command).map_err(|e| format!("{}: {e}", image.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Replaces this process by `command`; returns only when that fails.
fn exec(command: &mut Command) -> ExitCode {
    let error = command.exec();
    eprintln!(
        "ya-line: cannot run {}: {error}",
        Path::new(command.get_program()).display()
    );
    ExitCode::from(127)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_inside_the_mounted_image_notes_it_and_one_outside_does_not() {
        let mount = Path::new("/tmp/.mount_ya-lineAbC");
        assert!(runs_from(&mount.join("usr/bin/ya-line"), mount));
        assert!(!runs_from(
            Path::new("/home/someone/.local/share/ya-line/bin/ya-line"),
            mount
        ));
        assert!(!runs_from(mount, mount));
        assert!(!runs_from(Path::new("usr/bin/ya-line"), Path::new("usr")));

        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let image = dir.path().join("Downloads/ya-line.AppImage");
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(&image, "").unwrap();
        // A Wipe removed the data folder: the note is made again, folder and all.
        note(&paths, &image).unwrap();
        assert_eq!(recorded(&paths).as_deref(), Some(image.as_path()));
        assert!(note(&paths, Path::new("relative.AppImage")).is_err());
    }
}
