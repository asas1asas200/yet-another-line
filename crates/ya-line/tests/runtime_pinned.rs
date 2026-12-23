//! The pinned Runtime, the one the built-in manifest recommends: installed by `ya-line runtime
//! update` from the Bench's local server, it starts a trivial Windows program in both Bench kinds,
//! as a 64-bit and as a 32-bit program. The 32-bit one runs through the new WoW64 mode, with no
//! 32-bit part on the Unix side, which is the reason this build was pinned. Its DirectWrite gives
//! the run a colour glyph starts with before the first `MoveNext`, as Windows 11 does:
//! a probe of ya-line's own asks it, for one glyph and for two, of Twemoji Mozilla. It has the
//! Windows Runtime classes LINE asks for to send a video as a video message: another
//! probe makes LINE's calls in LINE's order on a small H.264 video, as a 64-bit and as a 32-bit
//! program, and gets the file, the clip, its duration and the picture of the size asked, then reads
//! the picture with the decoder LINE asks for next: its pixels as they are, scaled and turned, and
//! as a bitmap, from the picture's stream and from a stream of another library's; then saves it, as
//! LINE asks after the decoder, as a JPEG and a PNG in a folder of its own through the folder, file
//! and encoder classes, and reads both back; and transcodes the clip, as LINE asks next, into an MP4
//! of half its size, whose profile and duration it reads back (`tests/common/video.rs`, which
//! `video_classes` runs on the prepared Environment, in seconds).
//!
//! Needs the archive in the test-asset directory (`scripts/fetch-test-assets` puts it there), and
//! `x86_64-w64-mingw32-gcc` and `i686-w64-mingw32-gcc` to build the program, Twemoji Mozilla among
//! the test assets for the DirectWrite probe, and `ffmpeg` to make the video and GStreamer's libav,
//! x264 and video parser plugins, through which Wine decodes and encodes it, for the video probe. No
//! network is used.

use crate::common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::{Bench, Fake, Kind, Options};
use common::{Run, ya_line_binary};
use ya_line::procs::WINES_OWN;
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

/// How long a fresh prefix and the program may take.
const PROGRAM_TIMEOUT: Duration = Duration::from_secs(240);

/// The directory `scripts/fetch-test-assets` fills: `YA_LINE_TEST_ASSETS`, else `test-assets` in
/// Cargo's target directory.
fn assets() -> PathBuf {
    if let Some(dir) = std::env::var_os("YA_LINE_TEST_ASSETS") {
        return dir.into();
    }
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
        .join("test-assets")
}

/// The probe's two builds: compiler, file name, and the width it reports.
const PROBES: [(&str, &str, &str); 2] = [
    ("x86_64-w64-mingw32-gcc", "hello64.exe", "bits=64"),
    ("i686-w64-mingw32-gcc", "hello32.exe", "bits=32"),
];

/// Builds the probe program into `dir` with `compiler`.
fn build_probe(dir: &Path, compiler: &str, name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/assets/hello.c");
    let exe = dir.join(name);
    let status = Command::new(compiler)
        .args(["-O2", "-o"])
        .arg(&exe)
        .arg(&source)
        .status()
        .unwrap_or_else(|e| panic!("{compiler} builds the probe (install mingw-w64): {e}"));
    assert!(status.success(), "the probe did not build with {compiler}");
    exe
}

/// Runs the probe on `wine` in `bench` and returns its output once it has exited, failing unless
/// its window appeared on the Bench's display meanwhile.
fn run_probe(bench: &Bench, wine: &Path, exe: &Path) -> String {
    let mut child = bench
        .command(wine)
        .arg(exe)
        .env("WINEPREFIX", bench.dir().join("prefix"))
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("wine starts");
    let deadline = Instant::now() + PROGRAM_TIMEOUT;
    let mut seen = false;
    let class = format!(
        "(\"{}\"",
        exe.file_name().expect("a file name").to_string_lossy()
    );
    let status = loop {
        if !seen {
            // Wine names the X11 class of a program's windows after its executable.
            let tree = bench
                .command("xwininfo")
                .args(["-root", "-tree"])
                .output()
                .expect("xwininfo runs");
            seen = String::from_utf8_lossy(&tree.stdout).contains(&class);
        }
        if let Some(status) = child.try_wait().expect("the probe can be waited for") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the probe did not finish within {PROGRAM_TIMEOUT:?}");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut output = String::new();
    child
        .stdout
        .take()
        .expect("piped output")
        .read_to_string(&mut output)
        .expect("readable output");
    assert!(status.success(), "the probe failed ({status}): {output}");
    assert!(
        seen,
        "the window of {} never appeared on {}",
        exe.display(),
        bench.display()
    );
    output
}

/// What DirectWrite answers in `bench` on `wine` for the font file `font`, case by case, as the
/// DirectWrite probe (`tests/assets/dwprobe.c`) prints it; the probe shows no window.
fn directwrite(bench: &Bench, wine: &Path, exe: &Path, font: &Path, case: &str) -> String {
    let output = bench
        .command(wine)
        .arg(exe)
        .arg("--file")
        .arg(format!("Z:{}", font.to_string_lossy().replace('/', "\\")))
        .arg(case)
        .env("WINEPREFIX", bench.dir().join("prefix"))
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("wine runs the DirectWrite probe");
    let text = String::from_utf8_lossy(&output.stdout).replace('\r', "");
    assert!(
        output.status.success(),
        "the DirectWrite probe failed: {text}"
    );
    text
}

/// Holds ya-line's list of the programs Wine runs of its own accord ([`WINES_OWN`]) to what this
/// Runtime's setup registers as a service in `system32` (`%11%`): one left out passes for the
/// application's, which then still runs for ya-line some seconds after it has ended. All but the
/// Windows Installer's, `msiexec.exe`, which does the work of an installer the user runs.
fn every_service_is_wines_own(runtime: &Path) {
    let setup = std::fs::read(runtime.join("share/wine/wine.inf")).expect("the Runtime's wine.inf");
    let setup = String::from_utf8_lossy(&setup);
    let services: Vec<&str> = setup
        .lines()
        .filter_map(|line| line.trim().strip_prefix(r#"ServiceBinary="%11%\"#))
        .filter_map(|command| command.split([' ', '"']).next())
        .collect();
    assert!(services.contains(&"rpcss.exe"), "{services:?}");
    let unknown: Vec<&&str> = services
        .iter()
        .filter(|program| **program != "msiexec.exe" && !WINES_OWN.contains(*program))
        .collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

/// The line of the probe's output that `what` starts, without its padding.
fn line_of<'a>(output: &'a str, what: &str) -> &'a str {
    output
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(what))
        .unwrap_or_else(|| panic!("no {what:?} in: {output}"))
}

/// Runs every probe in `bench`, checking that each reports its own width.
fn run_probes(bench: &Bench, wine: &Path, probes: &[(PathBuf, &str)]) {
    for (exe, bits) in probes {
        let output = run_probe(bench, wine, exe);
        assert!(
            output.contains("window-shown") && output.contains(bits) && output.contains("done"),
            "{}: {output}",
            exe.display()
        );
    }
}

#[test]
fn the_pinned_runtime_starts_a_windows_program_in_both_bench_kinds() {
    let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    let pin = manifest.recommended();
    let file = pin.url.rsplit('/').next().expect("a file name");
    let archive = assets().join(file);
    assert!(
        archive.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        archive.display()
    );
    let root = tempfile::Builder::new()
        .prefix("ya-line-pinned-")
        .tempdir()
        .expect("a root");
    let x11 = Bench::start(&Options::new(Kind::X11).only(&[Fake::Http])).expect("an X11 Bench");
    // The mirror serves `https://HOST/PATH` from `www/HOST/PATH`.
    let served = x11.www().join(pin.url.trim_start_matches("https://"));
    std::fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
    std::os::unix::fs::symlink(&archive, &served).expect("the archive is served");

    let ya_line = |bench: &Bench, args: &[&str]| {
        let run = Run::from(
            bench
                .command(ya_line_binary())
                .args(args)
                .env("YA_LINE_ROOT", root.path())
                .env(ya_line::runtime::OVERLAY_VAR, common::runtime_overlay())
                .output()
                .expect("ya-line runs"),
        );
        run.assert_exit_matches_errors();
        run
    };
    let update = ya_line(&x11, &["runtime", "update"]);
    assert_eq!(update.status, 0, "{}", update.stdout);
    let installed = update.first("runtime");
    assert_eq!(installed.get("id"), Some(pin.id.as_str()));
    assert_eq!(installed.get("version"), Some(pin.wine.as_str()));
    let status = ya_line(&x11, &["status"]);
    let status = status.first("status");
    assert_eq!(status.get("runtime.state"), Some("ready"));
    assert_eq!(status.get("runtime.version"), Some(pin.wine.as_str()));
    let wine = PathBuf::from(installed.get("path").expect("the Runtime's wine"));
    // The new WoW64 mode: 32-bit Windows code, but no 32-bit Unix side that would need 32-bit
    // libraries on the Host.
    let runtime = wine
        .parent()
        .and_then(Path::parent)
        .expect("the Runtime's directory");
    let lib = runtime.join("lib/wine");
    assert!(lib.join("i386-windows").is_dir(), "{}", lib.display());
    assert!(!lib.join("i386-unix").exists(), "{}", lib.display());
    every_service_is_wines_own(runtime);

    let probes: Vec<(PathBuf, &str)> = PROBES
        .iter()
        .map(|(compiler, name, bits)| (build_probe(root.path(), compiler, name), *bits))
        .collect();
    run_probes(&x11, &wine, &probes);

    // The run a colour glyph starts with, before the first MoveNext: what Windows 11 gives (the
    // base glyphs as translated, in the face's outline format, transparent), where Wine 11.21
    // refuses with E_NOT_VALID_STATE; the layers after it as before.
    let font = assets().join("Twemoji.Mozilla.ttf");
    assert!(
        font.is_file(),
        "{} is missing: run scripts/fetch-test-assets",
        font.display()
    );
    let dwprobe = {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/assets/dwprobe.c");
        let exe = root.path().join("dwprobe.exe");
        let status = Command::new("x86_64-w64-mingw32-gcc")
            .args(["-O1", "-municode", "-o"])
            .arg(&exe)
            .arg(&source)
            .arg("-ldwrite")
            .status()
            .expect("mingw-w64 builds the DirectWrite probe");
        assert!(status.success(), "the DirectWrite probe did not build");
        exe
    };
    let one = directwrite(&x11, &wine, &dwprobe, &font, "qt");
    let before = line_of(&one, "GetCurrentRun before MoveNext");
    assert!(
        before.contains("hr=0x00000000 glyphs=1 g0=884 adv=0.00 off=(0.0,0.0) origin=(0.00,0.00) palette=0 rgba=(0.00,0.00,0.00,0.00)")
            && before.contains("format=0x1"),
        "{one}"
    );
    assert!(
        line_of(&one, "plain GetCurrentRun before").contains("same-pointer=1"),
        "{one}"
    );
    assert!(
        line_of(&one, "GetCurrentRun after #1").contains("g0=3150 "),
        "{one}"
    );
    assert!(
        line_of(&one, "GetCurrentRun at the end").contains("hr=0x8007139f"),
        "{one}"
    );
    let two = directwrite(&x11, &wine, &dwprobe, &font, "two");
    assert!(
        line_of(&two, "GetCurrentRun before MoveNext").contains(
            "hr=0x00000000 glyphs=2 g0=884 g1=167 adv=30.00,40.00 off=(1.0,2.0),(3.0,4.0) origin=(10.00,20.00)"
        ),
        "{two}"
    );
    let measured = directwrite(&x11, &wine, &dwprobe, &font, "twonull");
    assert!(
        line_of(&measured, "GetCurrentRun before MoveNext").contains("glyphs=2 g0=884 g1=167")
            && line_of(&measured, "GetCurrentRun before MoveNext").contains("off=NULL"),
        "{measured}"
    );

    // The classes LINE asks for when it sends a video, in its order, on a Prefix made
    // from nothing: `tests/common/video.rs` says what the probe does and what it must print.
    common::video::probe_both(&x11, &wine, &x11.dir().join("prefix"), root.path());
    x11.stop().expect("the X11 Bench stops");

    let sway = Bench::start(&Options::new(Kind::Sway).only(&[])).expect("a sway Bench");
    run_probes(&sway, &wine, &probes);
    sway.stop().expect("the sway Bench stops");
}
