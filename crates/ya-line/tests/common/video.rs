//! The video probe (`tests/assets/videoprobe.c`), which makes the calls LINE makes to send a video
//! as a video message, in LINE's order (ticket 59), as a 64-bit and as a 32-bit program, and what it
//! must print: the file, a clip of it, a composition holding the clip, the clip's duration, and the
//! picture one second from the start, 500 by 280 pixels; the picture read with the decoder LINE asks
//! for next, as it is, scaled and turned, and as a bitmap, from the picture's stream and from a
//! stream of another library's; the picture saved, as LINE asks after the decoder, as a JPEG and a
//! PNG in a folder of its own through the folder, file and encoder classes, and both read back; and
//! the clip transcoded, as LINE asks next, into an MP4 of half its size, whose profile and duration
//! are read back, and whose sound is heard: the clip's two tones, one a channel at 44.1 kHz as a
//! phone records, both in the one channel at 48 kHz LINE asks for, at their pitch, as long as the
//! clip. `runtime_pinned` runs it on a Prefix made from nothing, the slow proof, and `video_classes`
//! on the prepared Environment's.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bench::Bench;

/// How long one run of the probe may take, its Prefix made already.
const PROBE_TIMEOUT: Duration = Duration::from_secs(180);

/// The tones of the clip's two channels, in Hz: two a resampling that kept the samples but not
/// their rate would move, by 48,000 / 44,100, to frequencies far from both.
pub const LEFT: u32 = 440;
pub const RIGHT: u32 = 660;

/// The probe's two builds: compiler, file name, and the width it reports.
pub const BUILDS: [(&str, &str, &str); 2] = [
    ("x86_64-w64-mingw32-gcc", "videoprobe64.exe", "bits=64"),
    ("i686-w64-mingw32-gcc", "videoprobe32.exe", "bits=32"),
];

/// A video of three seconds, 360 by 640 pixels at 25 frames a second, H.264 with AAC sound in MP4,
/// as a phone held upright records one, made with ffmpeg: red for the first half second, green until
/// two seconds, then blue, its top quarter white throughout, with one key frame, at the start, so
/// that a frame after it is decoded from there; its sound in two channels at 44.1 kHz, as a phone
/// records it, a tone of [`LEFT`] Hz on the left and one of [`RIGHT`] Hz on the right.
pub fn make_video(dir: &Path) -> PathBuf {
    let video = dir.join("clip.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", "color=c=red:s=360x640:r=25:d=0.5"])
        .args(["-f", "lavfi", "-i", "color=c=0x00ff00:s=360x640:r=25:d=1.5"])
        .args(["-f", "lavfi", "-i", "color=c=blue:s=360x640:r=25:d=1"])
        .arg("-f")
        .arg("lavfi")
        .arg("-i")
        .arg(format!(
            "sine=frequency={LEFT}:sample_rate=44100:duration=3"
        ))
        .arg("-f")
        .arg("lavfi")
        .arg("-i")
        .arg(format!(
            "sine=frequency={RIGHT}:sample_rate=44100:duration=3"
        ))
        .args([
            "-filter_complex",
            "[0:v][1:v][2:v]concat=n=3:v=1:a=0,drawbox=x=0:y=0:w=iw:h=ih/4:color=white:t=fill[v];\
             [3:a][4:a]amerge=inputs=2[a]",
        ])
        .args(["-map", "[v]", "-map", "[a]"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "75"])
        .args(["-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"])
        .arg(&video)
        .status()
        .unwrap_or_else(|e| panic!("ffmpeg makes the test video (install ffmpeg): {e}"));
    assert!(status.success(), "ffmpeg did not make the test video");
    video
}

/// Builds the probe into `dir` as `name` with `compiler`.
pub fn build(dir: &Path, compiler: &str, name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/assets/videoprobe.c");
    let exe = dir.join(name);
    let status = Command::new(compiler)
        .args(["-O1", "-municode", "-o"])
        .arg(&exe)
        .arg(&source)
        .arg("-lole32")
        .status()
        .unwrap_or_else(|e| panic!("{compiler} builds the video probe (install mingw-w64): {e}"));
    assert!(
        status.success(),
        "the video probe did not build with {compiler}"
    );
    exe
}

/// The Windows path of `path` in the Prefix `prefix`: on its drive C: when it is in the Prefix's
/// `drive_c`, else on Wine's drive of the Host's root, which a Prefix ya-line provisioned has not.
pub fn windows_path(prefix: &Path, path: &Path) -> String {
    match path.strip_prefix(prefix.join("drive_c")) {
        Ok(inside) => format!("C:\\{}", inside.to_string_lossy().replace('/', "\\")),
        Err(_) => format!("Z:{}", path.to_string_lossy().replace('/', "\\")),
    }
}

/// What the probe `exe` prints in `bench` on `wine` in the Prefix `prefix` for the video at
/// `video`, which it is given by its Windows path; it shows no window.
pub fn run(bench: &Bench, wine: &Path, prefix: &Path, exe: &Path, video: &Path) -> String {
    let mut command = bench.command(wine);
    command
        .arg(exe)
        .arg(windows_path(prefix, video))
        .env("VIDEOPROBE_KEEP", windows_path(prefix, &kept(exe)))
        .env("WINEPREFIX", prefix)
        .env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winemenubuilder.exe=d")
        .stdin(std::process::Stdio::null());
    let finished = super::stand_in::finish(command, PROBE_TIMEOUT);
    let text = finished.stdout.replace('\r', "");
    assert!(finished.status.success(), "the video probe failed: {text}");
    text
}

/// Where the probe `exe` leaves a copy of the clip it transcoded: beside itself.
pub fn kept(exe: &Path) -> PathBuf {
    exe.with_extension("mp4")
}

/// Builds both probes into `dir`, runs each in `bench` on `wine` in the Prefix `prefix` on a video
/// made there, checks what each prints, and hears the sound of the clip each transcoded.
pub fn probe_both(bench: &Bench, wine: &Path, prefix: &Path, dir: &Path) {
    let video = make_video(dir);
    for (compiler, name, bits) in BUILDS {
        let exe = build(dir, compiler, name);
        let output = run(bench, wine, prefix, &exe, &video);
        check(&output, bits);
        assert!(
            line_of(&output, "mp4-kept").contains("copied=1"),
            "{output}"
        );
        check_sound(&kept(&exe), bits);
    }
}

/// The power of `frequency` in `samples` at `rate`, by Goertzel's algorithm, per sample squared.
fn power_at(samples: &[f64], rate: f64, frequency: f64) -> f64 {
    let coefficient = 2.0 * (2.0 * std::f64::consts::PI * frequency / rate).cos();
    let (mut previous, mut before) = (0.0, 0.0);
    for &sample in samples {
        let now = sample + coefficient * previous - before;
        before = previous;
        previous = now;
    }
    (previous * previous + before * before - coefficient * previous * before)
        / (samples.len() as f64).powi(2)
}

/// Hears the sound of the transcoded clip at `file`, decoded by ffmpeg as a partner's player would
/// decode it: one channel at 48 kHz, as LINE asked; sound for as long as the clip, three seconds;
/// and both of the clip's tones in it, each at its pitch, far above what lies between and beside
/// them. A sound the resampling sped up, a channel the downmix dropped, or silence fails it.
pub fn check_sound(file: &Path, bits: &str) {
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0"])
        .args(["-show_entries", "stream=codec_name,sample_rate,channels"])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(file)
        .output()
        .expect("ffprobe reads the transcoded clip");
    let streams = String::from_utf8_lossy(&probe.stdout);
    assert!(
        streams.contains("codec_name=aac")
            && streams.contains("sample_rate=48000")
            && streams.contains("channels=1"),
        "{bits}: the transcoded clip's sound: {streams}"
    );
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-map", "0:a:0", "-f", "s16le", "-acodec", "pcm_s16le", "-"])
        .output()
        .expect("ffmpeg decodes the transcoded clip's sound");
    assert!(
        decoded.status.success(),
        "{bits}: ffmpeg could not decode the sound"
    );
    let samples: Vec<f64> = decoded
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f64::from(i16::from_le_bytes(*pair)))
        .collect();
    let rate = 48_000.0;
    // Where there is sound, by windows of 20 ms.
    let window = 960;
    let loud: Vec<bool> = samples
        .chunks(window)
        .map(|chunk| (chunk.iter().map(|s| s * s).sum::<f64>() / chunk.len() as f64).sqrt() > 300.0)
        .collect();
    let seconds = loud.iter().filter(|&&l| l).count() as f64 * window as f64 / rate;
    assert!(
        (2.85..=3.15).contains(&seconds),
        "{bits}: {seconds:.2} s of sound in the transcoded clip, not the clip's 3"
    );
    // The middle two seconds, away from the edges the encoders pad.
    let start = samples.iter().position(|s| s.abs() > 300.0).unwrap_or(0) + (rate * 0.4) as usize;
    let middle = &samples[start..(start + (rate * 2.0) as usize).min(samples.len())];
    let tones = [f64::from(LEFT), f64::from(RIGHT)].map(|f| power_at(middle, rate, f));
    let others = [
        330.0,
        550.0,
        880.0,
        1000.0,
        f64::from(LEFT) * 48.0 / 44.1,
        f64::from(RIGHT) * 48.0 / 44.1,
    ]
    .map(|f| power_at(middle, rate, f));
    let loudest_other = others.iter().copied().fold(0.0, f64::max);
    assert!(
        tones.iter().all(|&tone| tone > 50.0 * loudest_other),
        "{bits}: the clip's tones in the transcoded sound: {LEFT} Hz {:.0}, {RIGHT} Hz {:.0}, \
         the loudest elsewhere {loudest_other:.0}",
        tones[0],
        tones[1]
    );
}

/// A number the probe printed after `name=` in `line`.
pub fn number_of(line: &str, name: &str) -> i64 {
    line.split_whitespace()
        .find_map(|field| field.strip_prefix(&format!("{name}=")))
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("no number {name} in: {line}"))
}

/// A colour the probe printed after `name=`, as `(r,g,b)`.
pub fn colour_of(line: &str, name: &str) -> [i64; 3] {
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
pub fn line_of<'a>(output: &'a str, what: &str) -> &'a str {
    output
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(what))
        .unwrap_or_else(|| panic!("no {what:?} in: {output}"))
}

/// Checks what the probe printed, `bits` the width it must report. The picture at one second is
/// green below its white top; the video's shape, upright, is narrower than the box's, so it is
/// fitted in by its height, and black is left at each side.
pub fn check(output: &str, bits: &str) {
    assert!(output.contains(bits), "{output}");
    assert!(
        line_of(output, "storage-file-statics").contains("hr=0x00000000"),
        "{output}"
    );
    assert!(
        line_of(output, "get-file").contains("hr=0x00000000 status=1 name=clip.mp4 type=.mp4"),
        "{output}"
    );
    assert!(
        line_of(output, "create-clip").contains("hr=0x00000000 status=1"),
        "{output}"
    );
    assert!(
        line_of(output, "media-composition").contains("hr=0x00000000"),
        "{output}"
    );
    assert!(
        line_of(output, "clips-append").contains("hr=0x00000000 size=1"),
        "{output}"
    );
    let duration = line_of(output, "original-duration");
    assert!(duration.contains("hr=0x00000000"), "{output}");
    let original = number_of(duration, "value");
    // Three seconds, in 100-nanosecond units, give or take a tenth.
    assert!((original - 30_000_000).abs() <= 1_000_000, "{output}");
    assert_eq!(number_of(duration, "trimmed"), original, "{output}");
    assert_eq!(number_of(duration, "composition"), original, "{output}");
    let thumbnail = line_of(output, "thumbnail");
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
        line_of(output, "bitmap-decoder-statics").contains("hr=0x00000000"),
        "{output}"
    );
    assert!(
        line_of(output, "create-decoder")
            .contains("hr=0x00000000 status=1 frames=1 format=87 alpha=2 dpi=96x96 size=500x280"),
        "{output}"
    );
    assert!(
        line_of(output, "get-frame")
            .contains("hr=0x00000000 status=1 size-hr=0x00000000 size=500x280"),
        "{output}"
    );
    let pixels = line_of(output, "pixel-data");
    assert!(
        pixels.contains("hr=0x00000000 status=1 detach-hr=0x00000000"),
        "{output}"
    );
    assert_eq!(number_of(pixels, "bytes"), 500 * 280 * 4, "{output}");
    assert!(green(colour_of(pixels, "centre")), "{output}");
    assert!(white(colour_of(pixels, "top")), "{output}");
    assert!(black(colour_of(pixels, "corner")), "{output}");
    assert!(
        line_of(output, "bitmap-transform").contains("hr=0x00000000"),
        "{output}"
    );
    let turned = line_of(output, "transformed");
    assert!(
        turned.contains("hr=0x00000000 status=1 detach-hr=0x00000000")
            && turned.contains("size=140x250"),
        "{output}"
    );
    assert_eq!(number_of(turned, "bytes"), 140 * 250 * 4, "{output}");
    assert!(green(colour_of(turned, "centre")), "{output}");
    assert!(white(colour_of(turned, "right")), "{output}");
    assert!(black(colour_of(turned, "corner")), "{output}");
    let bitmap = line_of(output, "software-bitmap");
    assert!(
        bitmap.contains(
            "hr=0x00000000 status=1 size=500x280 format=87 alpha=2 buffer-hr=0x00000000 \
             plane=500x280 stride=2000 capacity=560000"
        ),
        "{output}"
    );
    assert!(green(colour_of(bitmap, "centre")), "{output}");
    assert!(
        line_of(output, "foreign-stream").contains("hr=0x00000000 status=1 size=500x280"),
        "{output}"
    );

    // The picture saved, as LINE asks after the decoder: a folder made in the temporary one, the
    // JPEG the decoder's picture transcodes to and a PNG of half its size from its pixels, each
    // read back with its content type, its size and its green centre; a copy, renamed; and the
    // folder deleted, after which it is not found.
    for statics in ["storage-folder-statics", "bitmap-encoder-statics"] {
        assert!(
            line_of(output, statics).contains("hr=0x00000000"),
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
            line_of(output, step).contains(&format!("hr=0x00000000 status=1{rest}")),
            "{step}: {output}"
        );
    }
    for flush in ["jpeg-flush", "png-flush"] {
        let line = line_of(output, flush);
        assert!(
            line.contains("hr=0x00000000 status=1") && number_of(line, "bytes") > 0,
            "{output}"
        );
    }
    let jpeg = line_of(output, "read-jpeg");
    assert!(
        jpeg.contains("content-type=image/jpeg decode-hr=0x00000000 size=500x280 alpha=2"),
        "{output}"
    );
    assert!(green(colour_of(jpeg, "centre")), "{output}");
    let png = line_of(output, "read-png");
    assert!(
        png.contains("content-type=image/png decode-hr=0x00000000 size=250x140 alpha=1"),
        "{output}"
    );
    assert!(green(colour_of(png, "centre")), "{output}");
    assert!(
        line_of(output, "gone").contains("hr=0x80070002"),
        "{output}"
    );
    // The clip transcoded, as LINE asks next: ApiInformation says MediaEncodingProfile's CreateMp4 is
    // there; the clip's own profile, its stored codecs; Vga's MP4 profile set as LINE sets its own,
    // half the clip's size, 24 frames a second and one channel; the transcode prepared and run, its
    // progress reported up to the whole; and the result read back, an MP4 of H.264 video of that
    // size and rate and AAC sound, as long as the clip; then its folder deleted.
    assert!(
        line_of(output, "api-information").contains("hr=0x00000000 create-mp4=1"),
        "{output}"
    );
    assert!(
        line_of(output, "encoding-profile-statics").contains("hr=0x00000000"),
        "{output}"
    );
    let clip = line_of(output, "profile-of-clip");
    assert!(
        clip.contains(
            "hr=0x00000000 status=1 container=MPEG4 video=H264 size=360x640 frame-rate=25/1"
        ) && clip.contains("audio=AAC rate=44100 channels=2"),
        "{output}"
    );
    assert!(
        line_of(output, "create-mp4").contains(
            "hr=0x00000000 container=MPEG4 video=H264 size=180x320 frame-rate=24/1 bitrate=300000 \
             audio=AAC rate=48000 channels=1"
        ),
        "{output}"
    );
    assert!(
        line_of(output, "mp4-file").contains("hr=0x00000000 status=1 name=transcoded.mp4"),
        "{output}"
    );
    assert!(
        line_of(output, "media-transcoder").contains("hr=0x00000000"),
        "{output}"
    );
    assert!(
        line_of(output, "prepare-transcode")
            .contains("hr=0x00000000 status=1 can-transcode=1 failure=0"),
        "{output}"
    );
    let transcode = line_of(output, "mp4-transcode");
    assert!(
        transcode.contains("hr=0x00000000 status=1")
            && number_of(transcode, "reports") > 1
            && number_of(transcode, "last") == 100,
        "{output}"
    );
    let result = line_of(output, "profile-of-result");
    assert!(
        result.contains(
            "hr=0x00000000 status=1 container=MPEG4 video=H264 size=180x320 frame-rate=24/1"
        ) && result.contains("audio=AAC rate=48000 channels=1"),
        "{output}"
    );
    let result_clip = line_of(output, "result-clip");
    assert!(result_clip.contains("hr=0x00000000 status=1"), "{output}");
    // As long as the clip, give or take a tenth of a second.
    assert!(
        (number_of(result_clip, "duration") - original).abs() <= 1_000_000,
        "{output}"
    );
    assert!(
        line_of(output, "mp4-delete").contains("hr=0x00000000 status=1"),
        "{output}"
    );
    assert!(output.contains("\ndone\n"), "{output}");
}
