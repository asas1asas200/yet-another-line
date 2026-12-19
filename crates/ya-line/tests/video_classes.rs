//! The Windows Runtime classes the pinned Runtime has for LINE to send a video as a video message
//! (ticket 59), quickly: the video probe of `tests/common/video.rs`, as a 64-bit and as a 32-bit
//! program, in the prepared Environment's Prefix, which the `winrt-classes` step registered them
//! in, and which no run makes from nothing. It checks what `runtime_pinned` checks of the probe on a
//! Prefix made from nothing, which stays the slow proof; this is the loop of a person changing the
//! overlay's libraries: `scripts/check --test video_classes`.
//!
//! Needs what the prepared Environment needs (the built Stand-in, the pinned Runtime's archive and
//! ya-line's overlay of it), `x86_64-w64-mingw32-gcc` and `i686-w64-mingw32-gcc`, `ffmpeg`, and
//! GStreamer's libav, x264 and video parser plugins, with which Wine decodes and encodes the video.

mod common;

use std::time::Instant;

use bench::Kind;
use common::fixture::Fixture;

#[test]
fn the_video_probe_passes_in_the_prepared_environment() {
    let started = Instant::now();
    let f = Fixture::prepared(Kind::X11);
    let prepared = started.elapsed();
    let wine = common::stand_in::managed_runtime(&f.bench);
    // In the Prefix's drive C:, as Provisioning leaves no drive of the Host's root.
    let dir = f.prefix().join("drive_c/videoprobe");
    std::fs::create_dir_all(&dir).expect("the probe's folder");
    common::video::probe_both(&f.bench, &wine, &f.prefix(), &dir);
    // How long each part took, for a person timing the loop.
    eprintln!(
        "prepared in {:.1} s, probed in {:.1} s",
        prepared.as_secs_f64(),
        (started.elapsed() - prepared).as_secs_f64()
    );
    f.bench.stop().expect("the Bench stops");
}
