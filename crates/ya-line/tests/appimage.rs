//! ya-line as the AppImage's entry point (`docs/appimage.md`): the image's `AppRun` is a copy of
//! ya-line, which the AppImage's runtime runs first. It passes on the environment the AppImage was
//! started with exactly, without the runtime's variables; it puts its copy into the data directory;
//! and then it runs the image's ya-line with its arguments, or, without any, the start of the
//! Launcher window. Each test lays out an image of its own, whose programs print what they were
//! given.

use crate::common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{TestDirs, copy_program, ya_line_binary};

/// A program that prints its environment, `NAME=value` a line, or ended by NUL bytes with `-0`.
const ENV: &str = "/usr/bin/env";
/// A variable the AppImage is started with, as a desktop would start it with any.
const MARKER: (&str, &str) = ("YA_LINE_TEST_LAUNCHED", "from-the-desktop");

type Environment = BTreeMap<OsString, OsString>;

/// An image at `dir/image`: its `AppRun` is the ya-line under test, and its ya-line and its
/// window's start are `ya-line` and `window`.
fn image(dirs: &TestDirs, ya_line: &Path, window: &Path) -> PathBuf {
    let root = dirs.path("image");
    fs::create_dir_all(root.join("usr/bin")).unwrap();
    fs::create_dir_all(root.join("usr/libexec/ya-line")).unwrap();
    copy_program(&ya_line_binary(), &root.join("AppRun"));
    symlink(ya_line, root.join("usr/bin/ya-line")).unwrap();
    symlink(window, root.join("usr/libexec/ya-line/start-window")).unwrap();
    root
}

/// The environment the AppImage is started with: the test's directories and the marker, and
/// nothing a shell would add, such as `PWD`.
fn started_with(dirs: &TestDirs) -> Environment {
    let mut command = dirs.ya_line();
    command.env(MARKER.0, MARKER.1);
    command
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
        .collect()
}

/// The variables the AppImage's runtime adds for an image mounted at `root`.
fn runtime_variables(root: &Path) -> Environment {
    [
        ("APPDIR", root.as_os_str().to_owned()),
        (
            "APPIMAGE",
            OsString::from("/home/someone/ya-line-x86_64.AppImage"),
        ),
        ("ARGV0", OsString::from("./ya-line-x86_64.AppImage")),
        ("OWD", OsString::from("/home/someone")),
    ]
    .into_iter()
    .map(|(name, value)| (OsString::from(name), value))
    .collect()
}

/// Runs the image's `AppRun` with `args` and exactly `env`, from the working directory.
fn run(dirs: &TestDirs, root: &Path, args: &[&str], env: &Environment) -> Output {
    Command::new(root.join("AppRun"))
        .args(args)
        .env_clear()
        .envs(env)
        .current_dir(dirs.path("cwd"))
        .output()
        .unwrap()
}

/// Reads `NAME=value` entries split by `separator`.
fn entries(bytes: &[u8], separator: u8) -> Environment {
    bytes
        .split(|b| *b == separator)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let at = entry.iter().position(|b| *b == b'=').expect("NAME=value");
            (
                OsString::from_vec(entry[..at].to_vec()),
                OsString::from_vec(entry[at + 1..].to_vec()),
            )
        })
        .collect()
}

/// The names of `YA_LINE_LAUNCH_ENVIRONMENT` and of the parts after it that `env` has, in order.
fn launch_variables(env: &Environment) -> Vec<OsString> {
    let mut names = vec![OsString::from("YA_LINE_LAUNCH_ENVIRONMENT")];
    while env.contains_key(&OsString::from(format!(
        "YA_LINE_LAUNCH_ENVIRONMENT_{}",
        names.len()
    ))) {
        names.push(OsString::from(format!(
            "YA_LINE_LAUNCH_ENVIRONMENT_{}",
            names.len()
        )));
    }
    names
}

/// The environment `YA_LINE_LAUNCH_ENVIRONMENT` and its parts pass on in `env`.
fn passed_on(env: &Environment) -> Environment {
    let mut hex = Vec::new();
    for name in launch_variables(env) {
        let part = env.get(&name).expect("YA_LINE_LAUNCH_ENVIRONMENT is set");
        assert!(
            part.len() <= 64 * 1024,
            "{name:?} is too long to start a program with"
        );
        hex.extend_from_slice(part.as_bytes());
    }
    let bytes: Vec<u8> = hex
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    entries(&bytes, 0)
}

/// `env` without the launch environment's variables.
fn without_launch_variables(env: &Environment) -> Environment {
    let mut env = env.clone();
    for name in launch_variables(&env) {
        env.remove(&name);
    }
    env
}

fn with(mut env: Environment, more: Environment) -> Environment {
    env.extend(more);
    env
}

#[test]
fn the_window_starts_with_the_environment_the_appimage_was_started_with_passed_on() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new(ENV));
    let started = started_with(&dirs);
    let given = with(started.clone(), runtime_variables(&root));
    let out = run(&dirs, &root, &[], &given);
    assert!(out.status.success(), "{out:?}");
    let window = entries(&out.stdout, b'\n');
    // Passed on exactly as it was started with, without the runtime's variables.
    assert_eq!(passed_on(&window), started);
    // The window itself gets nothing else.
    assert_eq!(without_launch_variables(&window), given);
    // The copy for long-lived programs is in place before the window opens.
    assert_eq!(
        fs::read(dirs.root().join("data/bin/ya-line")).expect("the copy"),
        fs::read(root.join("AppRun")).unwrap()
    );
}

#[test]
fn a_command_through_the_appimage_runs_the_images_ya_line_with_the_environment_passed_on() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new("/nonexistent/window"));
    let started = started_with(&dirs);
    let given = with(started.clone(), runtime_variables(&root));
    // The image's ya-line here is `env`, which prints its environment for `-0`.
    let out = run(&dirs, &root, &["-0"], &given);
    assert!(out.status.success(), "{out:?}");
    let ya_line = entries(&out.stdout, 0);
    assert_eq!(passed_on(&ya_line), started);
    assert!(dirs.root().join("data/bin/ya-line").is_file(), "the copy");
}

#[test]
fn a_long_environment_reaches_the_window_whole() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new(ENV));
    let mut started = started_with(&dirs);
    started.insert(
        OsString::from("YA_LINE_TEST_LONG"),
        OsString::from("x".repeat(100 * 1024)),
    );
    let given = with(started.clone(), runtime_variables(&root));
    let out = run(&dirs, &root, &[], &given);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(passed_on(&entries(&out.stdout, b'\n')), started);
}

#[test]
fn what_names_the_mounted_image_is_not_passed_on() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new(ENV));
    let started = started_with(&dirs);
    // As a runtime of another release might add.
    let mut given = with(started.clone(), runtime_variables(&root));
    given.insert(
        OsString::from("APPIMAGE_EXTRA"),
        OsString::from(format!("{}/usr/share", root.display())),
    );
    let out = run(&dirs, &root, &[], &given);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(passed_on(&entries(&out.stdout, b'\n')), started);
}

#[test]
fn an_unpacked_image_started_directly_gives_the_window_its_directory() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new(ENV));
    // An unpacked image stays where it is, and the environment may name it.
    let mut started = started_with(&dirs);
    started.insert(
        OsString::from("YA_LINE_TEST_TOOLS"),
        OsString::from(format!("{}/usr/bin", root.display())),
    );
    let out = run(&dirs, &root, &[], &started);
    assert!(out.status.success(), "{out:?}");
    let window = entries(&out.stdout, b'\n');
    assert_eq!(passed_on(&window), started);
    assert_eq!(
        window.get(&OsString::from("APPDIR")),
        Some(&root.as_os_str().to_owned())
    );
}

#[test]
fn a_question_about_ya_line_through_the_appimage_sets_nothing_up() {
    let dirs = TestDirs::new();
    let root = image(&dirs, &ya_line_binary(), Path::new("/nonexistent/window"));
    let given = with(started_with(&dirs), runtime_variables(&root));
    let out = run(&dirs, &root, &["--version"], &given);
    assert!(out.status.success(), "{out:?}");
    let banner = String::from_utf8(out.stdout).unwrap();
    assert!(banner.starts_with("ya-line "), "{banner}");
    assert!(!dirs.root().join("data").exists(), "nothing is set up");
}

#[test]
fn an_appimage_started_without_any_environment_does_not_start() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new(ENV));
    let out = run(&dirs, &root, &[], &runtime_variables(&root));
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "the window did not start: {out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("without any environment"), "{said}");
}

/// The AppImage notes where its file is, for the programs that outlive it (the Supervisor opens
/// the Launcher window by running it), and notes it anew when the file has moved. An image
/// unpacked and started directly has no file, and notes nothing.
#[test]
fn the_appimage_notes_where_its_file_is() {
    let dirs = TestDirs::new();
    let root = image(&dirs, Path::new(ENV), Path::new(ENV));
    let record = dirs.root().join("data/appimage.path");
    let out = run(&dirs, &root, &[], &started_with(&dirs));
    assert!(out.status.success(), "{out:?}");
    assert!(!record.exists(), "an unpacked image noted a file");

    let given = with(started_with(&dirs), runtime_variables(&root));
    let out = run(&dirs, &root, &[], &given);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read(&record).unwrap(),
        b"/home/someone/ya-line-x86_64.AppImage"
    );

    let mut moved = given;
    moved.insert(
        OsString::from("APPIMAGE"),
        OsString::from("/home/someone/Applications/ya-line-x86_64.AppImage"),
    );
    let out = run(&dirs, &root, &["--help"], &moved);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read(&record).unwrap(),
        b"/home/someone/ya-line-x86_64.AppImage",
        "a question about ya-line notes nothing"
    );
    let out = run(&dirs, &root, &[], &moved);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read(&record).unwrap(),
        b"/home/someone/Applications/ya-line-x86_64.AppImage"
    );
    let left: Vec<String> = fs::read_dir(dirs.root().join("data"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("appimage.path."))
        .collect();
    assert!(left.is_empty(), "partial records were left: {left:?}");
}
