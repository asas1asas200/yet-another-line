//! The pinned Runtime, the one the built-in manifest recommends: installed by `ya-line runtime
//! update` from the Bench's local server, it starts a trivial Windows program in both Bench kinds,
//! as a 64-bit and as a 32-bit program. The 32-bit one runs through the new WoW64 mode, with no
//! 32-bit part on the Unix side, which is the reason this build was pinned. Its DirectWrite gives
//! the run a colour glyph starts with before the first `MoveNext`, as Windows 11 does (ticket 50):
//! a probe of ya-line's own asks it, for one glyph and for two, of Twemoji Mozilla. It has the
//! Windows Runtime classes LINE asks for to send a video as a video message (ticket 59): another
//! probe makes LINE's calls in LINE's order on a small H.264 video, as a 64-bit and as a 32-bit
//! program, and gets the file, the clip, its duration and the picture of the size asked, then reads
//! the picture with the decoder LINE asks for next: its pixels as they are, scaled and turned, and
//! as a bitmap, from the picture's stream and from a stream of another library's; then saves it, as
//! LINE asks after the decoder, as a JPEG and a PNG in a folder of its own through the folder, file
//! and encoder classes, and reads both back.
//!
//! Needs the archive in the test-asset directory (`scripts/fetch-test-assets` puts it there), and
//! `x86_64-w64-mingw32-gcc` and `i686-w64-mingw32-gcc` to build the program, Twemoji Mozilla among
//! the test assets for the DirectWrite probe, and `ffmpeg` to make the video and GStreamer's libav
//! plugin, through which Wine decodes it, for the video probe. No network is used.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::{Bench, Fake, Kind, Options};
use common::{Run, ya_line_binary};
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

/// A video of three seconds, 360 by 640 pixels at 25 frames a second, H.264 with AAC sound in MP4,
/// as a phone held upright records one, made with ffmpeg: red for the first half second, green until
/// two seconds, then blue, its top quarter white throughout, with one key frame, at the start, so
/// that a frame after it is decoded from there.
fn make_video(dir: &Path) -> PathBuf {
    let video = dir.join("clip.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", "color=c=red:s=360x640:r=25:d=0.5"])
        .args(["-f", "lavfi", "-i", "color=c=0x00ff00:s=360x640:r=25:d=1.5"])
        .args(["-f", "lavfi", "-i", "color=c=blue:s=360x640:r=25:d=1"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=3",
        ])
        .args([
            "-filter_complex",
            "[0:v][1:v][2:v]concat=n=3:v=1:a=0,drawbox=x=0:y=0:w=iw:h=ih/4:color=white:t=fill[v]",
        ])
        .args(["-map", "[v]", "-map", "3:a"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "75"])
        .args(["-c:a", "aac", "-b:a", "64k", "-movflags", "+faststart"])
        .arg(&video)
        .status()
        .unwrap_or_else(|e| panic!("ffmpeg makes the test video (install ffmpeg): {e}"));
    assert!(status.success(), "ffmpeg did not make the test video");
    video
}

/// What the video probe (`tests/assets/videoprobe.c`) prints in `bench` on `wine` for the video at
/// `video`, which it is given by its path on Wine's drive of the Host's root; it shows no window.
fn video_messages(bench: &Bench, wine: &Path, exe: &Path, video: &Path) -> String {
    let output = bench
        .command(wine)
        .arg(exe)
        .arg(format!("Z:{}", video.to_string_lossy().replace('/', "\\")))
        .env("WINEPREFIX", bench.dir().join("prefix"))
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("wine runs the video probe");
    let text = String::from_utf8_lossy(&output.stdout).replace('\r', "");
    assert!(output.status.success(), "the video probe failed: {text}");
    text
}

/// A number the probe printed after `name=` in `line`.
fn number_of(line: &str, name: &str) -> i64 {
    line.split_whitespace()
        .find_map(|field| field.strip_prefix(&format!("{name}=")))
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("no number {name} in: {line}"))
}

/// A colour the probe printed after `name=`, as `(r,g,b)`.
fn colour_of(line: &str, name: &str) -> [i64; 3] {
    let field = line
        .split_whitespace()
        .find_map(|field| field.strip_prefix(&format!("{name}=(")))
        .unwrap_or_else(|| panic!("no colour {name} in: {line}"));
    let parts: Vec<i64> = field
        .trim_end_matches(')')
        .split(',')
        .map(|part| part.parse().expect("a colour's part"))
        .collect();
    [parts[0], parts[1], parts[2]]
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
    let lib = wine
        .parent()
        .and_then(Path::parent)
        .expect("the Runtime's directory")
        .join("lib/wine");
    assert!(lib.join("i386-windows").is_dir(), "{}", lib.display());
    assert!(!lib.join("i386-unix").exists(), "{}", lib.display());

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

    // The classes LINE asks for when it sends a video, in its order, with what it asks: the file,
    // a clip of it, a composition holding the clip, the clip's duration, and the picture one second
    // from the start, 500 by 280 pixels (ticket 59). The picture at one second is green below its
    // white top; the video's shape, upright, is narrower than the box's, so it is fitted in by its
    // height, and black is left at each side.
    let video = make_video(root.path());
    for (compiler, name, bits) in [
        ("x86_64-w64-mingw32-gcc", "videoprobe64.exe", "bits=64"),
        ("i686-w64-mingw32-gcc", "videoprobe32.exe", "bits=32"),
    ] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/assets/videoprobe.c");
        let exe = root.path().join(name);
        let status = Command::new(compiler)
            .args(["-O1", "-municode", "-o"])
            .arg(&exe)
            .arg(&source)
            .arg("-lole32")
            .status()
            .unwrap_or_else(|e| panic!("{compiler} builds the video probe: {e}"));
        assert!(
            status.success(),
            "the video probe did not build with {compiler}"
        );
        let output = video_messages(&x11, &wine, &exe, &video);
        assert!(output.contains(bits), "{output}");
        assert!(
            line_of(&output, "storage-file-statics").contains("hr=0x00000000"),
            "{output}"
        );
        assert!(
            line_of(&output, "get-file").contains("hr=0x00000000 status=1 name=clip.mp4 type=.mp4"),
            "{output}"
        );
        assert!(
            line_of(&output, "create-clip").contains("hr=0x00000000 status=1"),
            "{output}"
        );
        assert!(
            line_of(&output, "media-composition").contains("hr=0x00000000"),
            "{output}"
        );
        assert!(
            line_of(&output, "clips-append").contains("hr=0x00000000 size=1"),
            "{output}"
        );
        let duration = line_of(&output, "original-duration");
        assert!(duration.contains("hr=0x00000000"), "{output}");
        let original = number_of(duration, "value");
        // Three seconds, in 100-nanosecond units, give or take a tenth.
        assert!((original - 30_000_000).abs() <= 1_000_000, "{output}");
        assert_eq!(number_of(duration, "trimmed"), original, "{output}");
        assert_eq!(number_of(duration, "composition"), original, "{output}");
        let thumbnail = line_of(&output, "thumbnail");
        assert!(
            thumbnail.contains("hr=0x00000000 status=1")
                && thumbnail.contains("content-type=image/jpeg")
                && thumbnail.contains("image=500x280"),
            "{output}"
        );
        assert_eq!(
            number_of(thumbnail, "read"),
            number_of(thumbnail, "bytes"),
            "{output}"
        );
        let [r, g, b] = colour_of(thumbnail, "centre");
        assert!(r < 80 && g > 170 && b < 80, "not green: {output}");
        // Its top quarter is white: the picture is the right way up.
        let [r, g, b] = colour_of(thumbnail, "top");
        assert!(r > 200 && g > 200 && b > 200, "not white: {output}");
        let [r, g, b] = colour_of(thumbnail, "corner");
        assert!(r < 60 && g < 60 && b < 60, "not black: {output}");

        // The picture read with the decoder, as LINE asks next: one frame of 500 by 280, B G R A
        // with no alpha; its pixels as they are, half their size turned a quarter clockwise as
        // R G B A (the white top now at the right), and as a bitmap read through its buffer; and
        // the same picture through a stream the decoder does not know.
        let green = |[r, g, b]: [i64; 3]| r < 80 && g > 170 && b < 80;
        let white = |[r, g, b]: [i64; 3]| r > 200 && g > 200 && b > 200;
        let black = |[r, g, b]: [i64; 3]| r < 60 && g < 60 && b < 60;
        assert!(
            line_of(&output, "bitmap-decoder-statics").contains("hr=0x00000000"),
            "{output}"
        );
        assert!(
            line_of(&output, "create-decoder").contains(
                "hr=0x00000000 status=1 frames=1 format=87 alpha=2 dpi=96x96 size=500x280"
            ),
            "{output}"
        );
        assert!(
            line_of(&output, "get-frame")
                .contains("hr=0x00000000 status=1 size-hr=0x00000000 size=500x280"),
            "{output}"
        );
        let pixels = line_of(&output, "pixel-data");
        assert!(
            pixels.contains("hr=0x00000000 status=1 detach-hr=0x00000000"),
            "{output}"
        );
        assert_eq!(number_of(pixels, "bytes"), 500 * 280 * 4, "{output}");
        assert!(green(colour_of(pixels, "centre")), "{output}");
        assert!(white(colour_of(pixels, "top")), "{output}");
        assert!(black(colour_of(pixels, "corner")), "{output}");
        assert!(
            line_of(&output, "bitmap-transform").contains("hr=0x00000000"),
            "{output}"
        );
        let turned = line_of(&output, "transformed");
        assert!(
            turned.contains("hr=0x00000000 status=1 detach-hr=0x00000000")
                && turned.contains("size=140x250"),
            "{output}"
        );
        assert_eq!(number_of(turned, "bytes"), 140 * 250 * 4, "{output}");
        assert!(green(colour_of(turned, "centre")), "{output}");
        assert!(white(colour_of(turned, "right")), "{output}");
        assert!(black(colour_of(turned, "corner")), "{output}");
        let bitmap = line_of(&output, "software-bitmap");
        assert!(
            bitmap.contains(
                "hr=0x00000000 status=1 size=500x280 format=87 alpha=2 buffer-hr=0x00000000 \
                 plane=500x280 stride=2000 capacity=560000"
            ),
            "{output}"
        );
        assert!(green(colour_of(bitmap, "centre")), "{output}");
        assert!(
            line_of(&output, "foreign-stream").contains("hr=0x00000000 status=1 size=500x280"),
            "{output}"
        );

        // The picture saved, as LINE asks after the decoder: a folder made in the temporary one, the
        // JPEG the decoder's picture transcodes to and a PNG of half its size from its pixels, each
        // read back with its content type, its size and its green centre; a copy, renamed; and the
        // folder deleted, after which it is not found.
        for statics in ["storage-folder-statics", "bitmap-encoder-statics"] {
            assert!(
                line_of(&output, statics).contains("hr=0x00000000"),
                "{output}"
            );
        }
        for (step, rest) in [
            ("get-folder", ""),
            ("create-folder", " name=videoprobe"),
            ("jpeg-file", " name=picture.jpg"),
            ("jpeg-open", " can-read=1 can-write=1"),
            ("transcode", ""),
            ("png-file", " name=picture.png"),
            ("png-open", " can-read=1 can-write=1"),
            ("create-encoder", " set-pixel-data-hr=0x00000000"),
            ("saved-jpeg", " name=picture.jpg"),
            ("saved-png", " name=picture.png"),
            ("copy", " name=copy.jpg"),
            ("rename", " name=renamed.jpg"),
            ("delete", ""),
        ] {
            assert!(
                line_of(&output, step).contains(&format!("hr=0x00000000 status=1{rest}")),
                "{step}: {output}"
            );
        }
        for flush in ["jpeg-flush", "png-flush"] {
            let line = line_of(&output, flush);
            assert!(
                line.contains("hr=0x00000000 status=1") && number_of(line, "bytes") > 0,
                "{output}"
            );
        }
        let jpeg = line_of(&output, "read-jpeg");
        assert!(
            jpeg.contains("content-type=image/jpeg decode-hr=0x00000000 size=500x280 alpha=2"),
            "{output}"
        );
        assert!(green(colour_of(jpeg, "centre")), "{output}");
        let png = line_of(&output, "read-png");
        assert!(
            png.contains("content-type=image/png decode-hr=0x00000000 size=250x140 alpha=1"),
            "{output}"
        );
        assert!(green(colour_of(png, "centre")), "{output}");
        assert!(
            line_of(&output, "gone").contains("hr=0x80070002"),
            "{output}"
        );
        assert!(output.contains("\ndone\n"), "{output}");
    }
    x11.stop().expect("the X11 Bench stops");

    let sway = Bench::start(&Options::new(Kind::Sway).only(&[])).expect("a sway Bench");
    run_probes(&sway, &wine, &probes);
    sway.stop().expect("the sway Bench stops");
}
