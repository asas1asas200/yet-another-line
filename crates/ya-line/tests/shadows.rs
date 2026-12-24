//! Shadow windows hidden from outside, with the Stand-in on the Managed runtime in both
//! Bench kinds, i3 on X11 and sway, one Bench each. The compositor floats the Stand-in's windows
//! from the start; the main window floats smaller than the screen, above a window of the test's
//! own, blue, that lies beneath its Shadow windows:
//!
//! - With `shadows.hide` on, the default, every Shadow window of the Session, as the App profile
//!   tells them, is unmapped within a moment of each map though Windows considers it shown, as
//!   another client of the display sees: those of the main window, of the second window and of a
//!   Popup, while the Popup shows, and again as the main window is hidden and shown again. A click just outside the main window's
//!   edge reaches the window beneath, though the test stacks the Shadow window there above it, and
//!   once the focus moves to that window the band where a Shadow window lies shows it, blue, by the
//!   screen's pixels: the root window's on X11, what sway shows on sway, and X stacks no Shadow
//!   window that shows above it. As a topmost window that has the activation closes, as LINE's
//!   capture window does, Wine activates a Shadow window of the main window's, topmost and enabled
//!   as LINE's are: it stays hidden, and no window of the Stand-in's but its main window is the
//!   window manager's, which would place it as its own. A file dialog of the Stand-in's, a window
//!   of the same class that is no Shadow window, shows. The strip, a window of the Stand-in's that
//!   bypasses the window manager and is as thin as a Shadow window, is hidden as it maps and shows
//!   once it grows thicker at once, as a menu that opens growing would; made as thin again while it
//!   shows, it is hidden, and stays so made smaller and as thin again; hidden by the Stand-in and
//!   grown later, it stays hidden, as the watch cannot tell that from a window the Stand-in shows;
//!   shown again by the Stand-in, it shows; shown a pixel small and grown into a Shadow window, it
//!   is hidden.
//!   The Shadow windows of another Prefix's Stand-in all show, and go on showing. A drag from the main window's edge outward
//!   is tried, and what it did is printed for the record.
//! - With it off, the Shadow windows show: the band is not blue once the focus has moved to the
//!   window beneath, as Wine stacks them above the windows the window manager raises, which on X11
//!   X's stacking shows too (sway raises the window it focuses above them in X, and draws them
//!   above it all the same); on X11 a click in the band does not reach the window beneath. (On sway it does: XWayland gives a click
//!   to the window X stacks topmost, which sway's focus raised.) Once the test stacks the Shadow
//!   window there above the window beneath, it does not in either kind: what the click with the
//!   Shadow windows hidden is weighed against. Switched on again, a Supervisor started again hides
//!   those that show, and the click reaches the window beneath again.
//!
//! A click that sway routes itself, as a user's pointer's would be, is not tried: the test's
//! clicks reach X alone. What sway shows at the band stands in for it.
//!
//! And the list, a menu that holds its shadow in a transparent margin of its own window, shown,
//! hidden and shown again in the same window: where the margin is wholly transparent, the screen
//! shows what lies beneath it, and the list does not take the pointer. sway shows what the shape Wine
//! gives such a window leaves out, so the window has none there; on X11 it keeps the shape.
//!
//! The Stand-in comes installed, from the prepared Environment (`docs/checks.md`).
//! Needs the built Stand-in and the pinned Runtime's archive, as the tray tests do.

use crate::common;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use bench::fakes::portal::Choice;
use bench::x11::XWindow;
use bench::{Bench, Fake, Kind, Options};
use common::fixture::Fixture;
use common::maps::{Maps, SHOWN_AT_MOST};
use common::stand_in::{SOON, StandIn, eventually, managed_runtime};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK};
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
    StackMode, WindowClass as XClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};
use ya_line::profile::{WindowClass, WindowFacts};
use ya_line::scale::log_pixels;

/// The window beneath's colour.
const BLUE: (u8, u8, u8) = (0, 0, 255);
/// The compositor floats every window of the Stand-in's from the start: a window it tiled and then
/// floated can keep, as Windows sees it, the place it had tiled, and its Shadow windows with it.
const FLOAT: &str = r#"for_window [class="stand-in"] floating enable"#;

/// Has the compositor do `command`, once it can: a window that X shows already, the compositor
/// takes a moment later.
fn msg(bench: &Bench, command: &str) {
    let deadline = Instant::now() + SOON;
    loop {
        let out = bench
            .msg(&[command])
            .expect("the compositor's message tool runs");
        let text = String::from_utf8_lossy(&out.stdout);
        if out.status.success() && !text.contains("false") {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{command}: {text}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Has the compositor float `window` at `x`, `y`, `width` by `height`, as it lets it.
fn float(bench: &Bench, window: u32, (x, y, width, height): (i32, i32, u32, u32)) {
    msg(
        bench,
        &format!(
            "[id={window}] floating enable, resize set {width} {height}, move position {x} {y}"
        ),
    );
}

/// The X window of the Session's main window.
fn main_window(f: &Fixture) -> u32 {
    eventually("the Session's main window", || {
        let members = f.members();
        f.bench
            .x11_windows()
            .ok()?
            .into_iter()
            .find(|w| {
                !w.override_redirect
                    && w.transient_for.is_none()
                    && w.pid.is_some_and(|p| members.contains(&p))
                    && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
            })
            .map(|w| w.id)
    })
}

/// The Shadow windows, as the App profile tells them, of the processes `pick` picks.
fn shadows(f: &Fixture, pick: impl Fn(u32) -> bool) -> Vec<XWindow> {
    f.bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            w.pid.is_some_and(|pid| {
                pick(pid)
                    && ya_line::procs::image(pid)
                        .is_some_and(|image| f.profile.is_application_image(&image))
            }) && f.profile.classify(&WindowFacts {
                override_redirect: w.override_redirect,
                transient: w.transient_for.is_some(),
                width: w.width,
                height: w.height,
                image: None,
            }) == WindowClass::Shadow
        })
        .collect()
}

/// The Session's Shadow windows that show.
fn shown_shadows(f: &Fixture) -> Vec<XWindow> {
    let members = f.members();
    shadows(f, |pid| members.contains(&pid))
        .into_iter()
        .filter(|w| w.viewable)
        .collect()
}

/// The Session's Shadow window, shown or hidden, whose place holds `point`.
fn shadow_at(f: &Fixture, (x, y): (i32, i32)) -> u32 {
    let members = f.members();
    let at: Vec<u32> = shadows(f, |pid| members.contains(&pid))
        .into_iter()
        .filter(|w| {
            let (width, height) = (
                i32::try_from(w.width).expect("i32"),
                i32::try_from(w.height).expect("i32"),
            );
            (w.x..w.x + width).contains(&x) && (w.y..w.y + height).contains(&y)
        })
        .map(|w| w.id)
        .collect();
    assert_eq!(at.len(), 1, "one Shadow window lies at {x},{y}: {at:?}");
    at[0]
}

/// Stacks `window` above every other at the top level, as X stacks them: then a click at its place
/// reaches it whenever it shows, in both kinds; on sway the focus raised the window beneath above
/// the Shadow windows.
fn raise(bench: &Bench, window: u32) {
    let (conn, _) = x11rb::connect(Some(bench.display())).expect("the display");
    conn.configure_window(
        window,
        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
    )
    .expect("asked")
    .check()
    .expect("stacked");
}

/// The Session's Shadow windows that show and that X stacks above the window at the top level that
/// holds `window`: the window manager's frame around it, if any.
fn shadows_above(f: &Fixture, window: u32) -> Vec<u32> {
    let (conn, screen) = x11rb::connect(Some(f.bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let mut top = window;
    loop {
        let tree = conn
            .query_tree(top)
            .expect("asked")
            .reply()
            .expect("the tree");
        if tree.parent == root || tree.parent == x11rb::NONE {
            break;
        }
        top = tree.parent;
    }
    // From the bottom up.
    let order = conn
        .query_tree(root)
        .expect("asked")
        .reply()
        .expect("the tree")
        .children;
    let at = order
        .iter()
        .position(|w| *w == top)
        .expect("at the top level");
    let shown: HashSet<u32> = shown_shadows(f).into_iter().map(|w| w.id).collect();
    order[at + 1..]
        .iter()
        .copied()
        .filter(|w| shown.contains(w))
        .collect()
}

/// The strip's X window: the Session's window that bypasses the window manager at the strip's
/// place as Windows sees it.
fn strip_window(f: &Fixture) -> XWindow {
    let rect = f.ask("rects")["strip"].clone();
    let edge = |i: usize| i32::try_from(rect[i].as_i64().expect("an edge")).expect("i32");
    let members = f.members();
    eventually("the strip's window", || {
        f.bench.x11_windows().ok()?.into_iter().find(|w| {
            w.override_redirect
                && w.x == edge(0)
                && w.y == edge(1)
                && w.pid.is_some_and(|pid| members.contains(&pid))
        })
    })
}

/// The X window `id`, as it is now.
fn window(f: &Fixture, id: u32) -> XWindow {
    f.bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .find(|w| w.id == id)
        .expect("the window is there")
}

/// Whether `window` lies at least in part on a screen of `width` by `height` pixels.
fn meets_screen(window: &XWindow, width: u32, height: u32) -> bool {
    let (right, bottom) = (
        i64::from(window.x) + i64::from(window.width),
        i64::from(window.y) + i64::from(window.height),
    );
    i64::from(window.x) < i64::from(width)
        && i64::from(window.y) < i64::from(height)
        && right > 0
        && bottom > 0
}

/// That the Shadow windows `ids` that mapped since `maps` last cleared were each unmapped within
/// a moment, and that at least `least` maps were heard.
fn hidden_at_once(kind: Kind, maps: &Maps, ids: &HashSet<u32>, least: usize, what: &str) {
    let (hidden, mapped) = maps.shown_of(|w| ids.contains(&w));
    assert!(
        mapped >= least,
        "{what}: only {mapped} maps of Shadow windows"
    );
    assert_eq!(hidden.len(), mapped, "{what}: Shadow windows stayed mapped");
    assert!(
        hidden[0] < SHOWN_AT_MOST,
        "{what}: Shadow windows stayed mapped for {hidden:?}"
    );
    eprintln!(
        "{kind:?}: {what}: the longest a Shadow window stayed mapped: {:?}",
        hidden[0]
    );
}

/// A point in the band where the main window's left Shadow window lies, as Windows places it.
fn band(f: &Fixture) -> (i32, i32) {
    let rects = f.ask("rects");
    let edge = |i: usize| i32::try_from(rects["main"][i].as_i64().expect("an edge")).expect("i32");
    (edge(0) - 6, edge(1) + 100)
}

/// A window of the test's own, blue, that counts the clicks it gets.
struct Beneath {
    conn: RustConnection,
    window: u32,
}

impl Beneath {
    fn open(bench: &Bench) -> Self {
        let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().expect("an id");
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1000,
            700,
            0,
            XClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(0x0000_00ff)
                .event_mask(EventMask::BUTTON_PRESS),
        )
        .expect("the window");
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"beneath\0beneath\0",
        )
        .expect("its class");
        conn.map_window(window).expect("mapped");
        conn.flush().expect("flushed");
        Self { conn, window }
    }

    /// The clicks it got since it was last asked.
    fn clicks(&self) -> usize {
        let mut clicks = 0;
        while let Some(event) = self.conn.poll_for_event().expect("events") {
            if let Event::ButtonPress(ev) = event
                && ev.event == self.window
            {
                clicks += 1;
            }
        }
        clicks
    }
}

fn click(bench: &Bench, (x, y): (i32, i32)) {
    let out = bench
        .command("xdotool")
        .args(["mousemove", &x.to_string(), &y.to_string(), "click", "1"])
        .output()
        .expect("xdotool runs");
    assert!(out.status.success(), "{out:?}");
    std::thread::sleep(Duration::from_millis(500));
}

/// Starts the Session and lays the windows out: the window beneath, and the main window floating
/// above it with the focus. Gives the main window and the window beneath.
fn lay_out(f: &Fixture) -> (u32, Beneath) {
    f.succeed(&["start"]);
    f.main_until("shown");
    let main = main_window(f);
    let beneath = Beneath::open(&f.bench);
    eventually("the window beneath to be taken", || {
        f.bench
            .x11_windows()
            .ok()?
            .into_iter()
            .any(|w| w.id == beneath.window && w.viewable)
            .then_some(())
    });
    float(&f.bench, beneath.window, (100, 50, 1000, 700));
    float(&f.bench, main, (300, 200, 600, 400));
    msg(&f.bench, &format!("[id={main}] focus"));
    // Windows learns where the main window floats a moment later.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let rects = f.ask("rects");
        if rects["main"][0].as_i64().is_some_and(|left| left > 200) {
            break;
        }
        let placed = f
            .bench
            .x11_windows()
            .ok()
            .and_then(|all| all.into_iter().find(|w| w.id == main));
        assert!(
            Instant::now() < deadline,
            "Windows did not place the main window where it floats: {rects}; the X window: \
             {placed:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(1));
    beneath.clicks();
    (main, beneath)
}

/// A topmost window that has the activation closes, as LINE's capture window does: Wine activates
/// the first window below it that shows and is enabled, a Shadow window of the main window's,
/// topmost as LINE's are. It stays hidden, bypassing the window manager, which would place it as its
/// own: no window of the Stand-in's but its main window, `main`, is the window manager's.
fn capture_closes(f: &Fixture, kind: Kind, main: u32) {
    f.ask("capture");
    eventually("the capture's window to have the activation", || {
        (f.ask("state")["active"] == "capture").then_some(())
    });
    f.ask("capture-end");
    std::thread::sleep(Duration::from_secs(2));
    eprintln!(
        "{kind:?}: the window active once the capture's window closed: {}",
        f.ask("state")["active"]
    );
    let shown = shown_shadows(f);
    assert!(shown.is_empty(), "Shadow windows show: {shown:?}");
    let members = f.members();
    let handed: Vec<XWindow> = f
        .bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            w.viewable
                && !w.override_redirect
                && w.id != main
                && w.pid.is_some_and(|p| members.contains(&p))
                && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
        })
        .collect();
    assert!(
        handed.is_empty(),
        "windows of the Stand-in's that the window manager shows, its main window aside: {handed:?}"
    );
}

fn exercise(kind: Kind) {
    // The fake portal answers the capture's question, which the Runtime asks under sway.
    let f =
        Fixture::prepared_with_options(&Options::new(kind).compositor(&[FLOAT]).with(Fake::Portal));

    // Hidden, the default.
    let maps = Maps::start(&f.bench);
    let (main, beneath) = lay_out(&f);
    assert!(f.log().contains("event=shadows hide=on"), "{}", f.log());
    f.ask("second");
    f.ask("popup 0 a Popup");
    // Windows considers every Shadow window shown; none maps for long.
    eventually(
        "Windows to show the Shadow windows of three windows",
        || (f.ask("state")["shadows"] == 12).then_some(()),
    );
    let looked = Instant::now();
    while looked.elapsed() < Duration::from_secs(2) {
        let shown = shown_shadows(&f);
        assert!(shown.is_empty(), "Shadow windows show: {shown:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let members = f.members();
    let ids: HashSet<u32> = shadows(&f, |pid| members.contains(&pid))
        .into_iter()
        .map(|w| w.id)
        .collect();
    assert_eq!(ids.len(), 12, "the Shadow windows are there, hidden");
    hidden_at_once(kind, &maps, &ids, 12, "as they first showed");
    // The Popup they lay around shows: only Shadow windows are hidden.
    let popups = f
        .bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            w.viewable
                && w.pid.is_some_and(|pid| members.contains(&pid))
                && f.profile.classify(&WindowFacts {
                    override_redirect: w.override_redirect,
                    transient: w.transient_for.is_some(),
                    width: w.width,
                    height: w.height,
                    image: None,
                }) == WindowClass::Popup
        })
        .count();
    assert_eq!(popups, 1, "the Popup does not show");
    // The main window alone above the window beneath, as the second window would cover both.
    f.ask("close-second");
    f.ask("close-popups");
    msg(&f.bench, &format!("[id={main}] focus"));
    std::thread::sleep(Duration::from_secs(1));
    beneath.clicks();
    // A click just outside the main window's edge reaches the window beneath, though the Shadow
    // window there is stacked above it: hidden, it takes no click.
    let point = band(&f);
    raise(&f.bench, shadow_at(&f, point));
    click(&f.bench, point);
    assert_eq!(
        beneath.clicks(),
        1,
        "the click did not reach the window beneath"
    );
    // With the focus on the window beneath, no part of a Shadow window shows above it.
    msg(&f.bench, &format!("[id={}] focus", beneath.window));
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(common::screen(&f.bench, kind, point.0, point.1), BLUE);
    let above = shadows_above(&f, beneath.window);
    assert!(above.is_empty(), "Shadow windows stacked above: {above:?}");
    msg(&f.bench, &format!("[id={main}] focus"));
    std::thread::sleep(Duration::from_secs(1));
    f.bench
        .portal()
        .expect("the Bench's portal")
        .answer_with(Some(Choice::Cancel));
    capture_closes(&f, kind, main);
    // A window of the same class that is no Shadow window shows: the file dialog.
    f.ask("file-dialog");
    let dialog = eventually("the file dialog", || {
        let members = f.members();
        f.bench.x11_windows().ok()?.into_iter().find(|w| {
            !w.override_redirect
                && w.id != main
                && w.transient_for.is_some()
                && w.pid.is_some_and(|p| members.contains(&p))
        })
    });
    let shown_dialog = eventually("the file dialog to show", || {
        f.bench
            .x11_windows()
            .ok()?
            .into_iter()
            .find(|w| w.id == dialog.id && w.viewable)
    });
    assert!(
        shown_dialog.width > 12 && shown_dialog.height > 12,
        "{shown_dialog:?}"
    );
    f.ask("file-dialog-cancel");
    // The strip, as thin as a Shadow window, is hidden as it maps.
    maps.clear();
    f.ask("strip");
    let strip = strip_window(&f).id;
    eventually("the strip to map and be hidden", || {
        let (hidden, _) = maps.shown_of(|w| w == strip);
        (!hidden.is_empty()).then_some(())
    });
    // That it comes to show, or not, at that size, and stays so.
    let shows = |what: &str, size: (u32, u32), shown: bool| {
        let now = eventually(what, || {
            let now = window(&f, strip);
            (now.viewable == shown && (now.width, now.height) == size).then_some(now)
        });
        std::thread::sleep(Duration::from_millis(700));
        let still = window(&f, strip);
        assert!(
            still.viewable == shown && (still.width, still.height) == size,
            "{what}: {still:?}"
        );
        now
    };
    // Grown thicker at once, as a menu that opens growing, it shows.
    f.ask("strip-size 200 150");
    let grown = shows("the strip grown at once to show", (200, 150), true);
    eprintln!("{kind:?}: the strip grown: {grown:?}");
    // Made as thin again while it shows, it is hidden; made smaller and as thin again, it stays so.
    f.ask("strip-size 10 120");
    shows("the strip made thin again to be hidden", (10, 120), false);
    f.ask("strip-size 1 1");
    shows("the strip made a pixel to stay hidden", (1, 1), false);
    f.ask("strip-size 10 120");
    shows("the strip as thin again to stay hidden", (10, 120), false);
    // Past the moment in which a growth shows it again: hidden by the Stand-in, which X does not
    // tell, and grown, it stays hidden.
    std::thread::sleep(Duration::from_secs(3));
    f.ask("strip-hide");
    f.ask("strip-size 200 150");
    std::thread::sleep(Duration::from_secs(1));
    let now = window(&f, strip);
    eprintln!("{kind:?}: the strip hidden by the Stand-in and grown: {now:?}");
    assert!(!now.viewable, "the strip the Stand-in hid shows: {now:?}");
    // Shown by the Stand-in, it shows.
    f.ask("strip-show");
    shows("the strip shown by the Stand-in to show", (200, 150), true);
    // Shown a pixel small, and grown into a Shadow window: hidden.
    f.ask("strip-hide");
    f.ask("strip-size 1 1");
    f.ask("strip-show");
    shows("the strip shown a pixel small to show", (1, 1), true);
    f.ask("strip-size 10 120");
    shows(
        "the strip grown into a Shadow window to be hidden",
        (10, 120),
        false,
    );
    f.ask("strip-close");
    // Another Prefix's Stand-in keeps its Shadow windows, all four, and they go on showing.
    let mut other = StandIn::prepared(
        &f.bench,
        managed_runtime(&f.bench),
        f.bench.dir().join("other-prefix"),
    );
    other.start();
    let theirs = eventually("the other Stand-in's main window", || {
        let members = f.members();
        f.bench.x11_windows().ok()?.into_iter().find(|w| {
            !w.override_redirect
                && w.transient_for.is_none()
                && w.pid.is_some_and(|p| !members.contains(&p))
                && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
        })
    });
    float(&f.bench, theirs.id, (700, 300, 400, 300));
    let theirs_shown = || {
        let members = f.members();
        shadows(&f, |pid| !members.contains(&pid))
            .into_iter()
            .filter(|w| w.viewable)
            .count()
    };
    eventually("the other Stand-in's Shadow windows to show", || {
        (theirs_shown() == 4).then_some(())
    });
    let looked = Instant::now();
    while looked.elapsed() < Duration::from_secs(2) {
        assert_eq!(theirs_shown(), 4, "the other Stand-in's Shadow windows");
        std::thread::sleep(Duration::from_millis(100));
    }
    other.ask("exit");
    // A drag from the main window's left edge outward, as one that resizes a window by its edge.
    msg(&f.bench, &format!("[id={main}] focus"));
    std::thread::sleep(Duration::from_millis(500));
    let before = f.ask("rects")["main"].clone();
    let (x, y) = band(&f);
    let dragged = f
        .bench
        .command("xdotool")
        .args([
            "mousemove",
            &(x + 8).to_string(),
            &y.to_string(),
            "mousedown",
            "1",
            "mousemove",
            &(x - 40).to_string(),
            &y.to_string(),
            "mouseup",
            "1",
        ])
        .output()
        .expect("xdotool runs");
    assert!(dragged.status.success(), "{dragged:?}");
    std::thread::sleep(Duration::from_secs(1));
    let after = f.ask("rects")["main"].clone();
    eprintln!("{kind:?}: a drag from the main window's edge: from {before} to {after}");
    // The main window hidden and shown again: Wine maps its Shadow windows again, and they are
    // hidden again.
    maps.clear();
    f.ask("hide");
    f.main_until("hidden");
    f.ask("show");
    f.main_until("shown");
    std::thread::sleep(Duration::from_secs(1));
    let members = f.members();
    let ids: HashSet<u32> = shadows(&f, |pid| members.contains(&pid))
        .into_iter()
        .map(|w| w.id)
        .collect();
    hidden_at_once(kind, &maps, &ids, 4, "shown again");
    assert!(shown_shadows(&f).is_empty(), "{:?}", shown_shadows(&f));
    drop(maps);
    drop(beneath);
    f.succeed(&["stop"]);

    // Switched off: the Shadow windows show, above the window the focus moved to.
    f.succeed(&["config", "set", "shadows.hide", "false"]);
    let (_, beneath) = lay_out(&f);
    assert!(f.log().contains("event=shadows hide=off"), "{}", f.log());
    eventually("the Shadow windows to show", || {
        (!shown_shadows(&f).is_empty()).then_some(())
    });
    let point = band(&f);
    // As Wine and the window manager stack them: on X11 the Shadow window takes the click.
    click(&f.bench, point);
    let clicks = beneath.clicks();
    if kind == Kind::X11 {
        assert_eq!(clicks, 0, "a click went through a Shadow window");
    }
    // Stacked above the window beneath, a Shadow window that shows takes the click in both kinds:
    // what the click with the Shadow windows hidden is weighed against.
    raise(&f.bench, shadow_at(&f, point));
    click(&f.bench, point);
    assert_eq!(
        beneath.clicks(),
        0,
        "a click went through a Shadow window stacked above the window beneath"
    );
    msg(&f.bench, &format!("[id={}] focus", beneath.window));
    std::thread::sleep(Duration::from_secs(1));
    assert_ne!(
        common::screen(&f.bench, kind, point.0, point.1),
        BLUE,
        "no Shadow window showed above the window beneath"
    );
    if kind == Kind::X11 {
        assert!(
            !shadows_above(&f, beneath.window).is_empty(),
            "no Shadow window stacked above the window beneath"
        );
    }
    // Switched on again, and taken over by a Supervisor started again: the Shadow windows that show
    // as it begins are hidden.
    f.succeed(&["config", "set", "shadows.hide", "true"]);
    f.succeed(&["restart-supervisor"]);
    eventually("the Shadow windows that showed to be hidden", || {
        shown_shadows(&f).is_empty().then_some(())
    });
    assert_eq!(common::screen(&f.bench, kind, point.0, point.1), BLUE);
    raise(&f.bench, shadow_at(&f, point));
    click(&f.bench, point);
    assert_eq!(
        beneath.clicks(),
        1,
        "the click did not reach the window beneath"
    );
    drop(beneath);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// Shows the list twice, in the same window, and looks each time at what the screen shows where its
/// margin is wholly transparent, and at the window's shapes.
fn list_shows_through(kind: Kind) {
    /// What the Stand-in paints the list with.
    const LIST: (u8, u8, u8) = (0x40, 0x40, 0x40);
    let f = Fixture::prepared_with_options(&Options::new(kind).compositor(&[FLOAT]));
    lay_out(&f);
    let taken = if kind == Kind::Sway { "on" } else { "off" };
    let noted = format!("event=shapes take={taken}");
    assert!(f.log().contains(&noted), "{}", f.log());
    let (conn, _) = x11rb::connect(Some(f.bench.display())).expect("the display");
    // Over the main window, from its corner: in the transparent part of the margin, and in the list.
    let corner = |window: &str| {
        let rect = f.ask("rects")[window].clone();
        [0, 1].map(|i| i32::try_from(rect[i].as_i64().expect("an edge")).expect("i32"))
    };
    let main = corner("main");
    let [margin, inside] = [10, 100].map(|within| main.map(|edge| edge + 40 + within));
    let screen = |at: [i32; 2]| common::screen(&f.bench, kind, at[0], at[1]);
    let beneath = screen(margin);
    let mut seen = Vec::new();
    for time in ["first", "again"] {
        f.ask("list");
        eventually("the list on the screen", || {
            (screen(inside) == LIST).then_some(())
        });
        let [x, y] = corner("list");
        let members = f.members();
        let list = (f.bench.x11_windows().expect("the windows").into_iter())
            .find(|w| {
                w.override_redirect
                    && (w.x, w.y) == (x, y)
                    && w.pid.is_some_and(|pid| members.contains(&pid))
            })
            .expect("the list's window")
            .id;
        // The part of the window `kind` of shape leaves in at a point of it.
        let holds = |of: SK, at: i16| {
            let asked = conn.shape_get_rectangles(list, of).expect("a request");
            let shape = asked.reply().expect("the list's shape").rectangles;
            shape.iter().any(|r| {
                let [right, bottom] = [(r.x, r.width), (r.y, r.height)]
                    .map(|(from, size)| i32::from(from) + i32::from(size));
                r.x <= at && r.y <= at && i32::from(at) < right.min(bottom)
            })
        };
        let shaped = || {
            let asked = conn.shape_query_extents(list).expect("a request");
            asked.reply().expect("the list's shape").bounding_shaped
        };
        eventually("the list's shape", || {
            let of = if kind == Kind::Sway {
                SK::INPUT
            } else {
                SK::BOUNDING
            };
            let where_it_is = (shaped(), holds(of, 10), holds(of, 100));
            eprintln!(
                "DEBUG {list:x} {where_it_is:?} {:?} {:?}",
                conn.shape_get_rectangles(list, SK::INPUT)
                    .unwrap()
                    .reply()
                    .unwrap()
                    .rectangles,
                f.bench
                    .x11_windows()
                    .unwrap()
                    .into_iter()
                    .filter(|w| w.id == list)
                    .collect::<Vec<_>>()
            );
            (where_it_is == (kind != Kind::Sway, false, true)).then_some(())
        });
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(screen(margin), beneath, "{time}: the list's margin");
        seen.push(list);
        f.ask("list-hide");
        eventually("the list to go", || (screen(inside) != LIST).then_some(()));
    }
    assert_eq!(
        seen[0], seen[1],
        "the list was shown again in another window"
    );
}

#[test]
fn a_list_shows_what_lies_beneath_its_margin_in_an_x11_bench() {
    list_shows_through(Kind::X11);
}

#[test]
fn a_list_shows_what_lies_beneath_its_margin_in_a_sway_bench() {
    list_shows_through(Kind::Sway);
}

#[test]
fn shadow_windows_in_an_x11_bench() {
    exercise(Kind::X11);
}

#[test]
fn shadow_windows_in_a_sway_bench() {
    exercise(Kind::Sway);
}

/// On a desktop's own Bench, and in the other two at a Display scale of `percent`: the Shadow
/// windows of the main window, a second window and a Popup are hidden as they show, and the Popup
/// they lay around shows. In Xfce and KDE Plasma, on X11, as the capture's window closes, the
/// Shadow window Wine activates stays hidden and no window of the Stand-in's but its main window is
/// the window manager's. As X shows it: what the desktop's compositor makes of the screen is no X
/// window's, so no pixel of it is asked.
fn shadow_windows_stay_hidden(kind: Kind, percent: u32) {
    let desktop = !matches!(kind, Kind::X11 | Kind::Sway);
    let mut f = if desktop {
        Fixture::prepared(kind)
    } else {
        Fixture::prepared_with_options(&Options::new(kind).compositor(&[FLOAT]))
    };
    let dpi = log_pixels(percent);
    f.profile = f.profile.clone().drawn_at(dpi);
    if percent != 100 {
        f.succeed(&["config", "set", "display.scale", &percent.to_string()]);
    }
    let maps = Maps::start(&f.bench);
    f.succeed(&["start"]);
    f.main_until("shown");
    assert_eq!(f.ask("dpi")["dpi"], dpi);
    assert!(f.log().contains("event=shadows hide=on"), "{}", f.log());
    f.ask("second");
    f.ask("popup 0 a Popup");
    eventually(
        "Windows to show the Shadow windows of three windows",
        || (f.ask("state")["shadows"] == 12).then_some(()),
    );
    let looked = Instant::now();
    while looked.elapsed() < Duration::from_secs(2) {
        let shown = shown_shadows(&f);
        assert!(shown.is_empty(), "Shadow windows show: {shown:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let members = f.members();
    let ids: HashSet<u32> = shadows(&f, |pid| members.contains(&pid))
        .into_iter()
        .map(|w| w.id)
        .collect();
    assert_eq!(ids.len(), 12, "the Shadow windows are there, hidden");
    let thickness: HashSet<u32> = shadows(&f, |pid| members.contains(&pid))
        .into_iter()
        .map(|w| w.width.min(w.height))
        .collect();
    assert_eq!(
        thickness,
        HashSet::from([12 * percent / 100]),
        "the Shadow windows are as thick as the scale makes them"
    );
    // Wine maps no window that lies wholly off the screen. Where the window manager places a
    // window at the screen's top left corner, as KWin does on an empty screen, the window's left and
    // top Shadow windows lie there and never map, and so never show; each of the others maps and
    // must be hidden at once.
    let (width, height) = f.bench.screen_size().expect("the screen's size");
    let off_screen: Vec<XWindow> = shadows(&f, |pid| members.contains(&pid))
        .into_iter()
        .filter(|w| !meets_screen(w, width, height))
        .collect();
    for w in &off_screen {
        assert_eq!(
            maps.shown_of(|x| x == w.id).1,
            0,
            "{w:?} mapped off the screen"
        );
    }
    let on_screen = ids.len() - off_screen.len();
    hidden_at_once(kind, &maps, &ids, on_screen, "as they first showed");
    let popups = f
        .bench
        .x11_windows()
        .expect("the windows")
        .into_iter()
        .filter(|w| {
            w.viewable
                && w.pid.is_some_and(|pid| members.contains(&pid))
                && f.profile.classify(&WindowFacts {
                    override_redirect: w.override_redirect,
                    transient: w.transient_for.is_some(),
                    width: w.width,
                    height: w.height,
                    image: None,
                }) == WindowClass::Popup
        })
        .count();
    assert_eq!(popups, 1, "the Popup does not show");
    f.shot(&format!("{}-shadows-hidden", kind.name()));
    f.ask("close-second");
    f.ask("close-popups");
    // Where the capture copies the root window, asking no portal: on X11. GNOME's portal asks the
    // user under Xwayland, as `screen_capture` answers it. The other two Benches' own tests, above,
    // have it.
    if desktop && !matches!(kind, Kind::Gnome) {
        capture_closes(&f, kind, main_window(&f));
    }
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// At 125 percent the Stand-in draws its Shadow windows a quarter thicker than its App profile says
/// at 96 DPI, as LINE does.
#[test]
fn shadow_windows_stay_hidden_at_a_larger_scale_in_an_x11_bench() {
    shadow_windows_stay_hidden(Kind::X11, 125);
}

/// As in the X11 Bench. A user on sway saw those of LINE's photo viewer stay above other windows.
#[test]
fn shadow_windows_stay_hidden_at_a_larger_scale_in_a_sway_bench() {
    shadow_windows_stay_hidden(Kind::Sway, 125);
}

/// In GNOME's own session. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn shadow_windows_stay_hidden_in_a_gnome_bench() {
    shadow_windows_stay_hidden(Kind::Gnome, 100);
}

/// In Xfce. Runs in a desktop image: `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn shadow_windows_stay_hidden_in_an_xfce_bench() {
    shadow_windows_stay_hidden(Kind::Xfce, 100);
}

/// In KDE Plasma. Runs in a desktop image: `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn shadow_windows_stay_hidden_in_a_kde_bench() {
    shadow_windows_stay_hidden(Kind::Kde, 100);
}
