//! LINE's capture sees the screen. The test runs the Stand-in on the recommended
//! Runtime. Its X11 driver copies the screen through the desktop's screenshot portal
//! (`org.freedesktop.portal.Screenshot`) where the X server's root window shows none of it, under
//! Xwayland, and draws a fullscreen window larger than its monitor where the window manager shows
//! it. The Stand-in's capture copies the screen as LINE's does: a window over the whole screen and
//! 50 pixels beyond it, topmost, layered and transparent, then sixteen parts copied from a thread
//! of its own.
//!
//! In a sway Bench that carries a fake portal (`bench::fakes::portal`):
//!
//! - The capture asks the portal once, not interactively, before the capture's window shows, where
//!   the window manager is wlroots', as sway's is: with the window that shows already, the main
//!   window, as its parent, though the Stand-in's Shadow windows lie above it in Windows' stacking,
//!   topmost as LINE's, as the window manager shows none of them. Each part holds what the portal's
//!   picture holds there.
//! - A copy as the capture's window closes, as LINE copies the part chosen, takes the same picture,
//!   the portal unasked.
//! - A picture twice the screen's size, as a desktop scaled to 200% gives, maps the same way.
//! - The picture's file is gone once read.
//! - Refused: the parts are what the root window shows, one question for the sixteen.
//! - Copies made over and over, as a screen shared in a call is copied, ask once, then read the
//!   root window. A capture after a pause asks again.
//!
//! In a sway Bench with sway's own portal (`bench::Options::desktop_portal`), whose
//! xdg-desktop-portal-wlr takes pictures with grim of what sway shows: the capture's window shows
//! over the others without sway, which would show it fullscreen, alone, over black. It stays where
//! it is, 50 pixels beyond the screen, and sway shows the Stand-in's maximized main window beneath
//! it, whose colour the parts over it hold; what the window draws is where it is and takes the
//! clicks there, and a key pressed on sway's own seat reaches it; and the picture's file is gone
//! once read. With the output away from the layout's origin, where Xwayland's root window begins
//! all the same, and the screen in more than one colour, each part holds what sway showed there,
//! and sway shows it still while the capture's window shows.
//!
//! In an X11 Bench with the same portal, the copy reads the root window as before and the portal
//! hears nothing; the window manager fits the capture's window to the screen, and what the window
//! draws shows where it is and takes the clicks there.
//!
//! In GNOME's own Bench, with the desktop's own portal (`xdg-desktop-portal-gnome`): the portal's
//! question shows over the capture's window. Shared, the parts over the Stand-in's maximized main
//! window hold its colour, which Xwayland's root window does not show, the window's mark shows
//! where it drew it, and no picture is left in the user's folders. In Xfce's and KDE Plasma's own
//! Benches, on X11, the portal is not asked: the root window holds what the desktop's compositor
//! shows, the screen under the transparent window, and its mark where it drew it.
//!
//! In every Bench, as the capture's window closes, no window of the Stand-in's but its main window is
//! the window manager's: a Shadow window that Wine activates then stays hidden.
//!
//! Needs the built Stand-in, the pinned Runtime's archive and its overlay.

use crate::common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use bench::fakes::portal::Choice;
use bench::{Fake, Kind, Options};
use common::fixture::Fixture;
use common::stand_in::eventually;
use common::virtual_pointer::{BTN_LEFT, VirtualPointer};
use serde_json::{Value, json};

/// The colours of the fake portal's picture, a quarter of the screen each.
const TOP_LEFT: u32 = 0x30_90_c0;
const TOP_RIGHT: u32 = 0x30_c0_30;
const BOTTOM_LEFT: u32 = 0x30_30_c0;
const BOTTOM_RIGHT: u32 = 0xc0_c0_30;

/// The Stand-in's mark: `#c03030` over the screen's part from 100 to 200 across and down.
const MARK: &str = "#c03030";
const MARK_AT: i64 = 100;
const MARK_SIZE: i64 = 100;
/// How far the capture's window reaches beyond the screen, as LINE's.
const MARGIN: i64 = 50;

/// How long a picture serves the copies after it, and how long the copies must stop for a run of
/// their own, with a margin: the driver's `SCREEN_KEEP` and `SCREEN_QUIET`.
const PAST_A_PICTURE: Duration = Duration::from_millis(2500);

/// The `file://` address of `path`, every byte but the unreserved ones and `/` percent-encoded.
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Writes a PNG picture of `width` by `height` pixels in four colours, a quarter each.
fn picture(path: &Path, width: u32, height: u32) {
    let mut data = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let colour = match (x < width / 2, y < height / 2) {
                (true, true) => TOP_LEFT,
                (false, true) => TOP_RIGHT,
                (true, false) => BOTTOM_LEFT,
                (false, false) => BOTTOM_RIGHT,
            };
            data.extend_from_slice(&colour.to_be_bytes()[1..]);
        }
    }
    let file = fs::File::create(path).expect("the picture's file");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("the picture's header");
    writer
        .write_image_data(&data)
        .expect("the picture's pixels");
}

/// The colour the picture holds over a part at `x`, `y` of `width` by `height`, by where its middle
/// lies on a screen of `size`.
fn colour_over(
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    (screen_width, screen_height): (u32, u32),
) -> String {
    let colour = match (
        x + width / 2 < i64::from(screen_width / 2),
        y + height / 2 < i64::from(screen_height / 2),
    ) {
        (true, true) => TOP_LEFT,
        (false, true) => TOP_RIGHT,
        (true, false) => BOTTOM_LEFT,
        (false, false) => BOTTOM_RIGHT,
    };
    format!("#{colour:06x}")
}

fn number(value: &Value, key: &str) -> i64 {
    value[key]
        .as_i64()
        .unwrap_or_else(|| panic!("no {key} in {value}"))
}

/// Starts a Session and waits for the Stand-in's main window.
fn start(f: &Fixture) {
    f.succeed(&["start"]);
    f.main_until("shown");
}

/// What the portal was asked, request by request.
fn requests(f: &Fixture) -> Vec<Value> {
    f.bench.recorded(Fake::Portal)
}

/// Opens the Stand-in's capture, with its mark when `mark`, and gives its window's X window.
fn begin_capture(f: &Fixture, mark: bool) -> u64 {
    f.ask(if mark { "capture mark" } else { "capture" });
    let capture = f.ask("capture-result")["capture"].clone();
    assert_eq!(capture["open"], true, "{capture}");
    let window = capture["x_window"].as_u64().unwrap_or_default();
    assert_ne!(window, 0, "the capture's window has no X window: {capture}");
    window
}

/// The capture once every part is copied.
fn copied(f: &Fixture) -> Value {
    let capture = eventually("the capture to copy every part", || {
        let capture = f.ask("capture-result")["capture"].clone();
        (capture["done"] == true).then_some(capture)
    });
    eprintln!("the capture: {capture}");
    let parts = capture["parts"].as_array().cloned().unwrap_or_default();
    assert_eq!(parts.len(), 16, "{capture}");
    for part in &parts {
        assert_eq!(part["copied"], true, "{part}");
    }
    capture
}

fn parts(capture: &Value) -> Vec<Value> {
    capture["parts"].as_array().cloned().unwrap_or_default()
}

/// Each part holds what the fake portal's picture holds there, and nothing else.
fn assert_parts_hold_the_picture(capture: &Value, size: (u32, u32)) {
    for part in parts(capture) {
        let (x, y) = (number(&part, "x"), number(&part, "y"));
        let (width, height) = (number(&part, "width"), number(&part, "height"));
        assert_eq!(
            part["common"],
            colour_over(x, y, width, height, size),
            "{part}"
        );
        assert_eq!(part["nonblack"].as_i64(), Some(width * height), "{part}");
    }
}

/// Ends the capture, closing its window, and checks that no window of the Stand-in's but its main
/// window is then the window manager's to show. The capture's window has the activation, and as it
/// closes, Wine activates the next window that shows, in Windows' stacking: the Stand-in's Shadow
/// windows lie above every other window of the application's, topmost, as LINE's do, and are
/// enabled. A window that shows already, bypassing the window manager, must not be handed to it as
/// it is activated: sway would float it in the middle of the screen, 75 by 50 at least.
fn end_capture(f: &Fixture) {
    let main = f.ask("state")["x_window"]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
        .expect("the main window's X window");
    f.ask("capture-end");
    std::thread::sleep(Duration::from_secs(2));
    let windows = f.bench.x11_windows().expect("the windows");
    let pid = windows.iter().find(|w| w.id == main).and_then(|w| w.pid);
    assert!(pid.is_some(), "the main window has no process: {windows:?}");
    let handed: Vec<_> = windows
        .iter()
        .filter(|w| w.pid == pid && w.id != main && w.viewable && !w.override_redirect)
        .collect();
    assert!(
        handed.is_empty(),
        "windows of the Stand-in's that the window manager shows, its main window aside: {handed:?}"
    );
}

/// The Stand-in's copy of a part of the screen, from its window thread.
fn grab(f: &Fixture, x: i64, y: i64, width: i64, height: i64) -> Value {
    f.ask(&format!("grab {x} {y} {width} {height}"))
}

/// Runs `xdotool` in the Bench.
fn xdotool(f: &Fixture, args: &[&str]) {
    let out = f
        .bench
        .command("xdotool")
        .args(args)
        .output()
        .expect("xdotool runs");
    assert!(out.status.success(), "xdotool {args:?}: {out:?}");
}

#[test]
fn the_capture_copies_the_screen_through_the_portal_in_a_sway_bench() {
    let f = Fixture::prepared_with_options(&Options::new(Kind::Sway).with(Fake::Portal));
    start(&f);
    let portal = f.bench.portal().expect("the Bench's portal");
    let size = f.bench.screen_size().expect("the Bench's screen");
    let main = f.ask("state")["x_window"]
        .as_u64()
        .expect("the main window's X window");

    // The picture at the screen's size: one request for the sixteen parts, asked before the
    // capture's window shows, over the main window.
    let shot = f.bench.dir().join("screen at 100%.png");
    picture(&shot, size.0, size.1);
    portal.answer_with(Some(Choice::Picture {
        uri: file_uri(&shot),
    }));
    let before = requests(&f).len();
    begin_capture(&f, false);
    let capture = copied(&f);
    let asked = requests(&f);
    assert_eq!(asked.len(), before + 1, "{asked:?}");
    let request = &asked[before];
    assert_eq!(request["method"], "Screenshot", "{request}");
    assert_eq!(
        request["parent_window"],
        format!("x11:{main:x}"),
        "{request}"
    );
    assert_eq!(request["interactive"], false, "{request}");
    assert_eq!(request["modal"], true, "{request}");
    assert_parts_hold_the_picture(&capture, size);
    assert!(!shot.exists(), "the picture's file is left");

    // As the capture's window closes, past the moment the picture serves by itself, the copy of
    // the part chosen takes the same picture, the portal unasked.
    std::thread::sleep(Duration::from_millis(2000));
    f.ask("capture-end");
    let chosen = grab(&f, 20, 20, 100, 60);
    assert_eq!(
        chosen["common"],
        colour_over(20, 20, 100, 60, size),
        "{chosen}"
    );
    assert_eq!(requests(&f).len(), before + 1);

    // A picture twice the screen's size, as a desktop scaled to 200% gives.
    std::thread::sleep(PAST_A_PICTURE);
    let shot = f.bench.dir().join("screen at 200%.png");
    picture(&shot, size.0 * 2, size.1 * 2);
    portal.answer_with(Some(Choice::Picture {
        uri: file_uri(&shot),
    }));
    begin_capture(&f, false);
    let capture = copied(&f);
    assert_eq!(requests(&f).len(), before + 2);
    assert_parts_hold_the_picture(&capture, size);
    assert!(!shot.exists(), "the picture's file is left");
    f.ask("capture-end");

    // Refused: the root window, whatever it shows, and one question for the sixteen parts.
    std::thread::sleep(PAST_A_PICTURE);
    portal.answer_with(Some(Choice::Cancel));
    begin_capture(&f, false);
    let capture = copied(&f);
    assert_eq!(requests(&f).len(), before + 3);
    for part in parts(&capture) {
        let (x, y) = (number(&part, "x"), number(&part, "y"));
        let (width, height) = (number(&part, "width"), number(&part, "height"));
        assert_ne!(
            part["common"],
            colour_over(x, y, width, height, size),
            "{part}"
        );
    }
    end_capture(&f);

    // Copies made over and over for four seconds, as a screen shared in a call is copied: one
    // question, the picture while it serves, then the root window.
    std::thread::sleep(PAST_A_PICTURE);
    let shot = f.bench.dir().join("screen shared.png");
    picture(&shot, size.0, size.1);
    portal.answer_with(Some(Choice::Picture {
        uri: file_uri(&shot),
    }));
    let started = Instant::now();
    let mut copies = Vec::new();
    while started.elapsed() < Duration::from_secs(4) {
        copies.push(grab(&f, 20, 20, 100, 60));
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(
        requests(&f).len(),
        before + 4,
        "the copies asked more than once"
    );
    let over = colour_over(20, 20, 100, 60, size);
    assert_eq!(
        copies.first().expect("copies")["common"],
        over,
        "{copies:?}"
    );
    assert_ne!(copies.last().expect("copies")["common"], over, "{copies:?}");

    // After a pause the portal is asked again.
    std::thread::sleep(PAST_A_PICTURE);
    let shot = f.bench.dir().join("screen again.png");
    picture(&shot, size.0, size.1);
    portal.answer_with(Some(Choice::Picture {
        uri: file_uri(&shot),
    }));
    begin_capture(&f, false);
    let capture = copied(&f);
    assert_eq!(requests(&f).len(), before + 5);
    assert_parts_hold_the_picture(&capture, size);
    f.ask("capture-end");
    f.succeed(&["stop"]);
}

/// The capture's window, which reaches beyond the screen, stays where the Stand-in put it, its X
/// window fitted to the screen by the window manager; what it draws shows where it is (its mark, as
/// a copy of the screen has it), and a click there lands there.
fn assert_drawn_where_shown(f: &Fixture, capture: &Value, window: u64) {
    let size = f.bench.screen_size().expect("the Bench's screen");
    let (width, height) = (i64::from(size.0), i64::from(size.1));
    assert_eq!(
        capture["window"],
        json!([-MARGIN, -MARGIN, width + MARGIN, height + MARGIN]),
        "{capture}"
    );
    let shown = f
        .bench
        .x11_windows()
        .expect("the X windows")
        .into_iter()
        .find(|w| u64::from(w.id) == window)
        .expect("the capture's X window");
    assert_eq!(
        (shown.x, shown.y, shown.width, shown.height),
        (0, 0, size.0, size.1),
        "the window manager did not fit the capture's window to the screen"
    );
    // The capture's run copies the mark's part too, last, some thirty milliseconds after its window
    // opened, and a compositor draws a new window some frames after the X server has it: the part is
    // copied again until the mark shows there. A portal's picture has it from the first, as it is
    // taken once the user agreed.
    let mut mark = capture["mark"].clone();
    let until = Instant::now() + Duration::from_secs(10);
    while mark["common"] != MARK && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
        mark = grab(f, MARK_AT, MARK_AT, MARK_SIZE, MARK_SIZE);
    }
    assert_eq!(
        mark["common"], MARK,
        "the mark is not where the window drew it: {mark}"
    );
    assert_eq!(
        mark["nonblack"].as_i64(),
        Some(MARK_SIZE * MARK_SIZE),
        "{mark}"
    );
    let at = (MARK_AT + MARK_SIZE / 2).to_string();
    xdotool(f, &["mousemove", &at, &at, "click", "1"]);
    let clicks = eventually("the capture's window to hear the click", || {
        let capture = f.ask("capture-result")["capture"].clone();
        capture["clicks"]
            .as_array()
            .filter(|c| !c.is_empty())
            .cloned()
    });
    let at = MARK_AT + MARK_SIZE / 2;
    assert_eq!(clicks, vec![json!([at, at])], "the click landed elsewhere");
}

#[test]
fn the_capture_reads_the_x_server_and_shows_where_it_draws_in_an_x11_bench() {
    let f = Fixture::prepared_with_options(&Options::new(Kind::X11).with(Fake::Portal));
    start(&f);
    let portal = f.bench.portal().expect("the Bench's portal");
    let shot = f.bench.dir().join("screen.png");
    let size = f.bench.screen_size().expect("the Bench's screen");
    picture(&shot, size.0, size.1);
    portal.answer_with(Some(Choice::Picture {
        uri: file_uri(&shot),
    }));
    let window = begin_capture(&f, true);
    let capture = copied(&f);
    assert_eq!(requests(&f), Vec::<Value>::new(), "the portal was asked");
    assert!(shot.exists(), "the picture's file is gone");
    assert_drawn_where_shown(&f, &capture, window);
    end_capture(&f);
    f.succeed(&["stop"]);
}

/// Where sway's own portal, xdg-desktop-portal-wlr, has grim write its picture: outside the Bench,
/// as the portal names no other place.
const WLR_PICTURE: &str = "/tmp/out.png";

/// A sway Bench with sway's own portal and the compositor's configuration ending with `lines`,
/// prepared.
fn with_sway_s_own_portal(lines: &[&str]) -> Fixture {
    Fixture::prepared_with_options(&Options::new(Kind::Sway).desktop_portal().compositor(lines))
}

/// Begins the capture, marked, in a Bench with sway's own portal, and waits until it holds the
/// portal's picture, which the driver removes once it read it. The capture's window and the
/// capture. The tests that do take turns: each portal writes its picture at the one place,
/// [`WLR_PICTURE`], where a test found the picture of another one running beside it, or none.
fn capture_through_sway_s_own_portal(f: &Fixture) -> (u64, Value) {
    let turn = std::fs::File::create(format!("{WLR_PICTURE}.ya-line-test-lock"))
        .expect("the lock of the portal's picture");
    turn.lock().expect("a turn with the portal's picture");
    let window = begin_capture(f, true);
    let capture = copied(f);
    assert!(
        !Path::new(WLR_PICTURE).exists(),
        "the portal's picture is left"
    );
    (window, capture)
}

/// The colour of a pixel of `pixels` at `x`, `y`, as `#rrggbb`.
fn colour_at(pixels: &bench::x11::Pixels, x: i64, y: i64) -> String {
    let index = usize::try_from(y * i64::from(pixels.width) + x).expect("a pixel inside");
    let (r, g, b) = pixels.rgb[index];
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A picture of what sway shows, as grim takes it: its size, and its pixels, `0xRRGGBB` each.
struct Shown {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

impl Shown {
    /// The most common colour over the part at `x`, `y` of `width` by `height`, as `#rrggbb`, and
    /// the share of the part it covers.
    fn common(&self, x: i64, y: i64, width: i64, height: i64) -> (String, f64) {
        let mut counts = std::collections::HashMap::new();
        for row in y..y + height {
            for col in x..x + width {
                let index =
                    usize::try_from(row * i64::from(self.width) + col).expect("a pixel inside");
                *counts.entry(self.pixels[index]).or_insert(0_u32) += 1;
            }
        }
        let (colour, count) = counts
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .expect("a part of some size");
        (
            format!("#{colour:06x}"),
            f64::from(count) / (width * height) as f64,
        )
    }
}

/// What sway shows, taken with grim in the Bench, into the file `name` there.
fn sway_picture(f: &Fixture, name: &str) -> Shown {
    let path = f.bench.dir().join(name);
    let out = f
        .bench
        .command("grim")
        .arg(&path)
        .output()
        .expect("grim runs");
    assert!(out.status.success(), "grim: {out:?}");
    let file = fs::File::open(&path).expect("grim's picture");
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .expect("grim's picture's header");
    let mut data = vec![0; reader.output_buffer_size().expect("the picture's size")];
    let frame = reader
        .next_frame(&mut data)
        .expect("grim's picture's pixels");
    assert_eq!(frame.bit_depth, png::BitDepth::Eight, "grim's picture");
    let channels = match frame.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => panic!("grim's picture is {other:?}"),
    };
    data.truncate(frame.buffer_size());
    let pixels = data
        .chunks_exact(channels)
        .map(|p| u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
        .collect();
    Shown {
        width: frame.width,
        height: frame.height,
        pixels,
    }
}

/// Waits for the X window `window` to show, and for the compositor to draw it.
fn until_shown(f: &Fixture, window: u64) {
    eventually("the capture's window to show", || {
        f.bench
            .x11_windows()
            .unwrap_or_default()
            .into_iter()
            .any(|w| u64::from(w.id) == window && w.viewable)
            .then_some(())
    });
    std::thread::sleep(Duration::from_secs(1));
}

#[test]
fn the_capture_sees_the_screen_through_sway_s_own_portal() {
    let f = with_sway_s_own_portal(&[]);
    start(&f);
    f.ask("maximize");
    std::thread::sleep(Duration::from_secs(2));
    let main = f.ask("state")["x_window"]
        .as_u64()
        .expect("the main window's X window") as u32;
    let windows = f.bench.x11_windows().expect("the X windows");
    let shown = windows
        .iter()
        .find(|w| w.id == main)
        .expect("the main window among the X windows")
        .clone();
    eprintln!("the main window: {shown:?}");
    let before = pictures_under(&f.bench.home());

    // The picture is sway's, taken before the capture's window showed: the main window's white. And
    // while the capture's window shows, over the others, sway shows the main window beneath it.
    let (window, capture) = capture_through_sway_s_own_portal(&f);
    until_shown(&f, window);
    let during = sway_picture(&f, "during the capture.png");
    let inside: Vec<Value> = parts(&capture)
        .into_iter()
        .filter(|p| {
            let (x, y) = (number(p, "x"), number(p, "y"));
            let (w, h) = (number(p, "width"), number(p, "height"));
            x >= i64::from(shown.x)
                && y >= i64::from(shown.y)
                && x + w <= i64::from(shown.x) + i64::from(shown.width)
                && y + h <= i64::from(shown.y) + i64::from(shown.height)
        })
        .collect();
    assert!(
        inside.len() >= 4,
        "too few parts over the main window: {capture}"
    );
    for part in inside {
        assert_eq!(part["common"], "#ffffff", "{part}");
        let (x, y) = (number(&part, "x"), number(&part, "y"));
        let (w, h) = (number(&part, "width"), number(&part, "height"));
        let (seen, _) = during.common(x, y, w, h);
        assert_eq!(
            seen, "#ffffff",
            "while the capture's window shows, sway does not show the main window beneath it at \
             {x},{y}"
        );
    }

    // The capture's window keeps its rectangle, 50 pixels beyond the screen, and so does its X
    // window, which sway does not manage: it holds the mark where the window drew it on the screen,
    // and nothing where the window's corner would put it.
    let size = f.bench.screen_size().expect("the Bench's screen");
    assert_eq!(
        capture["window"],
        json!([
            -MARGIN,
            -MARGIN,
            i64::from(size.0) + MARGIN,
            i64::from(size.1) + MARGIN
        ]),
        "{capture}"
    );
    let placed = f
        .bench
        .x11_windows()
        .expect("the X windows")
        .into_iter()
        .find(|w| u64::from(w.id) == window)
        .expect("the capture's X window");
    eprintln!("the capture's X window: {placed:?}");
    assert_eq!(
        (placed.x, placed.y, placed.width, placed.height),
        (
            -MARGIN as i32,
            -MARGIN as i32,
            size.0 + 2 * MARGIN as u32,
            size.1 + 2 * MARGIN as u32
        ),
        "the capture's X window is not where the window is"
    );
    let pixels = f
        .bench
        .pixels(placed.id)
        .expect("the capture's window's pixels");
    let (left, top) = (i64::from(placed.x), i64::from(placed.y));
    for (x, y) in [
        (MARK_AT, MARK_AT),
        (MARK_AT + MARK_SIZE / 2, MARK_AT + MARK_SIZE / 2),
        (MARK_AT + MARK_SIZE - 1, MARK_AT + MARK_SIZE - 1),
    ] {
        assert_eq!(
            colour_at(&pixels, x - left, y - top),
            MARK,
            "the mark is not where the window drew it, at {x},{y}"
        );
    }
    let off = MARK_AT + MARK_SIZE + MARGIN / 2;
    assert_ne!(
        colour_at(&pixels, off - left, off - top),
        MARK,
        "the mark is drawn from the X window's corner"
    );

    // A press on the mark, through sway's own pointer, lands on it.
    let var = |name: &str| {
        f.bench
            .var(name)
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
    };
    let socket = var("XDG_RUNTIME_DIR").join(var("WAYLAND_DISPLAY"));
    let mut pointer = VirtualPointer::connect(&socket, size.0, size.1)
        .unwrap_or_else(|e| panic!("a virtual pointer on sway's seat: {e}"));
    let at = MARK_AT + MARK_SIZE / 2;
    pointer
        .put(at as i32, at as i32)
        .expect("the pointer moves");
    std::thread::sleep(Duration::from_millis(300));
    pointer.button(BTN_LEFT, true).expect("the press");
    std::thread::sleep(Duration::from_millis(100));
    pointer.button(BTN_LEFT, false).expect("the release");
    let clicks = eventually("the capture's window to hear the click", || {
        let capture = f.ask("capture-result")["capture"].clone();
        capture["clicks"]
            .as_array()
            .filter(|c| !c.is_empty())
            .cloned()
    });
    assert_eq!(clicks, vec![json!([at, at])], "the click landed elsewhere");

    // A key pressed on sway's own seat reaches the capture's window, as LINE's capture closes on
    // Escape: the window has the keyboard, though sway gives the keyboard's focus to no window it
    // does not manage that ya-line marks a notification. sway now and then loses the first key a
    // new virtual keyboard sends: a Shift first. wtype sends its keys with a keymap of its own, and
    // the window hears another key than the one sent: any key it hears is one that reached it.
    let typed = f
        .bench
        .command("wtype")
        .args(["-k", "Shift_L", "-s", "200", "-k", "Escape"])
        .output()
        .expect("wtype runs");
    assert!(typed.status.success(), "{typed:?}");
    eventually("the capture's window to hear the key", || {
        let capture = f.ask("capture-result")["capture"].clone();
        capture["keys"]
            .as_array()
            .filter(|keys| !keys.is_empty())
            .map(|_| ())
    });

    // The picture was read and removed.
    assert_eq!(pictures_under(&f.bench.home()), before, "a picture is left");
    end_capture(&f);
    f.succeed(&["stop"]);
}

/// Where the next test's sway puts its output on its layout: away from the layout's origin, where
/// Xwayland's root window begins all the same, as a configuration places an output right of and
/// below another one that is not connected.
const OUTPUT_AT: (i64, i64) = (1600, 600);

/// The gaps sway leaves around a workspace's windows, where its black background shows: the screen
/// is not one colour, and a part copied from another place of it does not match.
const GAPS: i64 = 200;

/// With the output away from the layout's origin, and the screen in more than one colour.
#[test]
fn the_capture_sees_the_screen_through_sway_s_own_portal_where_the_output_is_off_the_origin() {
    let position = format!("output HEADLESS-1 position {} {}", OUTPUT_AT.0, OUTPUT_AT.1);
    let gaps = format!("gaps outer {GAPS}");
    let f = with_sway_s_own_portal(&[&position, &gaps, "default_border none"]);
    start(&f);
    std::thread::sleep(Duration::from_secs(2));
    // grim's picture is the portal's: the output, which is the whole screen, from its corner.
    let before = sway_picture(&f, "before the capture.png");
    let (width, height) = (i64::from(before.width), i64::from(before.height));

    // With the mark: a window with every pixel transparent never shows under sway, and hides
    // nothing either; with the mark, the capture's window is one that shows.
    let (window, capture) = capture_through_sway_s_own_portal(&f);
    assert_eq!(
        capture["window"],
        json!([-MARGIN, -MARGIN, width + MARGIN, height + MARGIN]),
        "{capture}"
    );
    until_shown(&f, window);
    let during = sway_picture(&f, "during the capture.png");

    // Each part holds what sway showed there before the capture, and sway shows it still while the
    // capture's window shows over it, transparent but for its mark: where the screen shows one
    // colour over the part, as the mark does not over its own.
    let mut wrong = Vec::new();
    let mut colours = std::collections::BTreeSet::new();
    for part in parts(&capture) {
        let (x, y) = (number(&part, "x"), number(&part, "y"));
        let (w, h) = (number(&part, "width"), number(&part, "height"));
        let (colour, share) = before.common(x, y, w, h);
        if share < 0.9 {
            continue;
        }
        colours.insert(colour.clone());
        if part["common"] != colour.as_str() {
            wrong.push(format!(
                "the part at {x},{y} holds {}, where sway showed {colour}",
                part["common"]
            ));
        }
        let (seen, _) = during.common(x, y, w, h);
        if seen != colour {
            wrong.push(format!(
                "while the capture's window shows, sway shows {seen} at {x},{y}, where it showed \
                 {colour}"
            ));
        }
    }
    assert!(
        colours.len() >= 2,
        "the screen shows too few colours to tell parts apart: {colours:?}; the capture: {capture}"
    );
    assert!(wrong.is_empty(), "{wrong:#?}\nthe capture: {capture}");
    end_capture(&f);
    f.succeed(&["stop"]);
}

/// The PNG files in `dir` and the folders under it.
fn pictures_under(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let kind = entry.file_type().ok();
            if kind.is_some_and(|t| t.is_dir() && !t.is_symlink()) {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "png") {
                found.push(path.display().to_string());
            }
        }
    }
    found
}

/// The question GNOME's portal asks before it shares a picture, once it shows: an X window of
/// `xdg-desktop-portal-gnome`'s. Says what showed and what the capture got if it does not.
fn portal_question(f: &Fixture) -> bench::x11::XWindow {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let windows = f.bench.x11_windows().unwrap_or_default();
        if let Some(question) = windows
            .iter()
            .find(|w| w.viewable && w.class.as_deref() == Some("xdg-desktop-portal-gnome"))
        {
            eprintln!("the portal's question: {question:?}");
            return question.clone();
        }
        assert!(
            Instant::now() < until,
            "the portal asked nothing within 30 seconds; the capture: {}; the windows: {windows:#?}",
            f.ask("capture-result")["capture"]
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn the_capture_sees_the_screen(kind: Kind) {
    let f = Fixture::prepared(kind);
    start(&f);
    f.ask("maximize");
    std::thread::sleep(Duration::from_secs(2));
    let main = f.ask("state")["x_window"]
        .as_u64()
        .expect("the main window's X window") as u32;
    let shown = f
        .bench
        .x11_windows()
        .expect("the X windows")
        .into_iter()
        .find(|w| w.id == main)
        .expect("the main window among the X windows");
    eprintln!("the main window: {shown:?}");
    let before = pictures_under(&f.bench.home());
    let window = begin_capture(&f, true);
    if kind == Kind::Gnome {
        let question = portal_question(&f);
        assert_eq!(
            u64::from(question.transient_for.unwrap_or_default()),
            window,
            "the portal's question does not show over the capture's window"
        );
        // As a person does: the picture shared. The question's Cancel has the focus, and its Share
        // is two Tabs on, past Options.
        xdotool(&f, &["windowactivate", "--sync", &question.id.to_string()]);
        std::thread::sleep(Duration::from_secs(1));
        xdotool(&f, &["key", "--delay", "300", "Tab", "Tab", "Return"]);
    }
    let capture = copied(&f);
    let inside: Vec<Value> = parts(&capture)
        .into_iter()
        .filter(|p| {
            let (x, y) = (number(p, "x"), number(p, "y"));
            let (w, h) = (number(p, "width"), number(p, "height"));
            x >= i64::from(shown.x)
                && y >= i64::from(shown.y)
                && x + w <= i64::from(shown.x) + i64::from(shown.width)
                && y + h <= i64::from(shown.y) + i64::from(shown.height)
        })
        .collect();
    assert!(
        inside.len() >= 4,
        "too few parts over the main window: {capture}"
    );
    for part in inside {
        assert_eq!(part["common"], "#ffffff", "{part}");
    }
    assert_drawn_where_shown(&f, &capture, window);
    assert_eq!(pictures_under(&f.bench.home()), before, "a picture is left");
    end_capture(&f);
    f.succeed(&["stop"]);
}

/// In GNOME, with its portal. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn the_capture_sees_the_screen_through_the_portal_in_a_gnome_bench() {
    the_capture_sees_the_screen(Kind::Gnome);
}

/// In Xfce, with its compositor. Runs in a desktop image: `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn the_capture_sees_the_screen_through_the_compositor_in_an_xfce_bench() {
    the_capture_sees_the_screen(Kind::Xfce);
}

/// In KDE Plasma, with its compositor. Runs in a desktop image: `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn the_capture_sees_the_screen_through_the_compositor_in_a_kde_bench() {
    the_capture_sees_the_screen(Kind::Kde);
}
