//! Resize zones: the Stand-in's main window without a frame, as LINE's is (`frameless`),
//! with its Shadow windows hidden, the default, where the window manager draws it no frame: on each
//! desktop's own Bench, GNOME Shell, Xfce and KDE Plasma, and on i3 and sway with ya-line's
//! Compositor rules off, so that ya-line has the compositor frame nothing and the window floats
//! there without a frame.
//!
//! - As the settings are at first, the top off: the session log says the zones are on, for the
//!   bottom, the left and the right, and the main window holds the seven input-only windows of those
//!   sides and of the two bottom corners, all shown. Two pixels inside each of those, the pointer
//!   shows that side's resize cursor, by the name XFixes gives the cursor under it, and a drag of
//!   the first button outward resizes the window from there by the drag's length, as X shows it and
//!   as Windows sees it. Two pixels inside the top, the pointer shows no resize cursor, and a drag
//!   resizes nothing; inside a top corner, which has no zone of its own, the side's zone, which
//!   runs the whole side, shows the side's cursor and resizes the window from that side alone.
//! - A press of the right button and a turn of the wheel two pixels inside the left edge reach the
//!   window, as the Stand-in counts them.
//! - Maximized both ways, the window shows none of its zones; restored, it shows them again. i3 and
//!   sway maximize no window: there, full screen and back.
//! - With the top switched on, and a Supervisor started again, the window holds twelve zones, and
//!   the top and its corners show their own cursors and resize it from there.
//!
//! i3 and sway float the Stand-in's windows from the start (`for_window`): a window sway tiled is
//! told it is maximized, and Wine keeps it so once sway floats it, which hides its zones.
//!
//! The pointer is the one a user's would be. On a session on X, X's (`xdotool`). On GNOME's Wayland
//! session, mutter's own, which X's input does not move: the test moves it through mutter's remote
//! desktop interface (`org.gnome.Mutter.RemoteDesktop`), from the top left corner it first pushes
//! it into. On sway, sway's own, through a virtual pointer device the test makes
//! (`common::virtual_pointer`). Where ya-line has the compositor frame the main window, on i3 and
//! sway with the Compositor rules on, it has no zones: `crates/ya-line/tests/compositor.rs` holds
//! that.
//!
//! The desktops' tests run in a desktop image: `scripts/check-desktop-suites DESKTOP`, as the Bench
//! kinds of a desktop's own come with a desktop installation, not with the check container. The
//! Stand-in comes installed, from the prepared Environment (`docs/checks.md`). Needs what
//! `crates/ya-line/tests/stand_in.rs` needs.

use crate::common;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bench::{Bench, Kind};
use common::fixture::Fixture;
use common::stand_in::eventually;
use common::virtual_pointer::VirtualPointer;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConnectionExt as _, EventMask, MapState, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

/// Where the test lays the main window out, away from every edge of the 1280 by 800 screen and of
/// the desktops' panels and docks, so that a drag reaches none: x, y, width, height.
const PLACE: (i32, i32, u32, u32) = (300, 200, 600, 360);

/// How far each drag goes, in pixels.
const DRAG: i32 = 40;

/// How long a drag waits, at most, for the window to follow it before the button is released.
const HOLD: Duration = Duration::from_secs(20);

/// How far inside an edge each press is, in pixels: within the zones, which are 5 pixels thick at
/// the Bench's 96 DPI.
const INSIDE: i32 = 2;

/// A side or corner of the window, as the steps a drag from it outward takes along each axis, with
/// the cursor its zone shows.
#[derive(Debug, Clone, Copy)]
struct Side {
    name: &'static str,
    /// The cursor's name, as the X cursor font and cursor themes give it.
    cursor: &'static str,
    /// -1 from the left edge, 1 from the right one, 0 from neither.
    dx: i32,
    /// -1 from the top edge, 1 from the bottom one, 0 from neither.
    dy: i32,
}

const SIDES: [Side; 8] = [
    Side {
        name: "left",
        cursor: "left_side",
        dx: -1,
        dy: 0,
    },
    Side {
        name: "right",
        cursor: "right_side",
        dx: 1,
        dy: 0,
    },
    Side {
        name: "top",
        cursor: "top_side",
        dx: 0,
        dy: -1,
    },
    Side {
        name: "bottom",
        cursor: "bottom_side",
        dx: 0,
        dy: 1,
    },
    Side {
        name: "top left",
        cursor: "top_left_corner",
        dx: -1,
        dy: -1,
    },
    Side {
        name: "top right",
        cursor: "top_right_corner",
        dx: 1,
        dy: -1,
    },
    Side {
        name: "bottom left",
        cursor: "bottom_left_corner",
        dx: -1,
        dy: 1,
    },
    Side {
        name: "bottom right",
        cursor: "bottom_right_corner",
        dx: 1,
        dy: 1,
    },
];

impl Side {
    /// Whether it lies along the top, which has no zone as the settings are at first.
    fn top(self) -> bool {
        self.dy < 0
    }
}

/// The pointer a user's would be: X's on a session on X, mutter's own on GNOME's Wayland session,
/// sway's own on sway; with where the test last put it.
struct Pointer<'a> {
    driver: Driver<'a>,
    at: Cell<(i32, i32)>,
}

enum Driver<'a> {
    X(&'a Bench),
    /// A session of mutter's remote desktop interface, whose pointer moves by steps alone.
    Mutter(zbus::blocking::Proxy<'static>),
    /// A virtual pointer device on sway's seat.
    Sway(RefCell<VirtualPointer>),
}

/// The evdev codes of the buttons mutter's remote desktop interface takes.
const BTN_LEFT: i32 = 0x110;
const BTN_RIGHT: i32 = 0x111;

fn xdotool(bench: &Bench, args: &[&str]) {
    let out = bench
        .command("xdotool")
        .args(args)
        .output()
        .expect("xdotool runs");
    assert!(out.status.success(), "xdotool {args:?}: {out:?}");
}

impl<'a> Pointer<'a> {
    fn new(bench: &'a Bench, kind: Kind) -> Self {
        let driver = if kind == Kind::Gnome {
            let connection = zbus::blocking::connection::Builder::address(bench.bus())
                .and_then(zbus::blocking::connection::Builder::build)
                .expect("the session bus");
            let desktop = zbus::blocking::Proxy::new(
                &connection,
                "org.gnome.Mutter.RemoteDesktop",
                "/org/gnome/Mutter/RemoteDesktop",
                "org.gnome.Mutter.RemoteDesktop",
            )
            .expect("mutter's remote desktop interface");
            let path: zbus::zvariant::OwnedObjectPath = desktop
                .call("CreateSession", &())
                .expect("a remote desktop session");
            let session = zbus::blocking::Proxy::new(
                &connection,
                "org.gnome.Mutter.RemoteDesktop",
                path,
                "org.gnome.Mutter.RemoteDesktop.Session",
            )
            .expect("the session");
            session
                .call::<_, _, ()>("Start", &())
                .expect("the session starts");
            Driver::Mutter(session)
        } else if kind == Kind::Sway {
            let var = |name: &str| bench.var(name).map(PathBuf::from).unwrap_or_default();
            let socket = var("XDG_RUNTIME_DIR").join(var("WAYLAND_DISPLAY"));
            let (width, height) = bench.screen_size().expect("the screen's size");
            let pointer = VirtualPointer::connect(&socket, width, height)
                .unwrap_or_else(|e| panic!("a virtual pointer on sway's seat: {e}"));
            Driver::Sway(RefCell::new(pointer))
        } else {
            Driver::X(bench)
        };
        Self {
            driver,
            at: Cell::new((0, 0)),
        }
    }

    /// Calls a method of the remote desktop session.
    fn mutter<B>(session: &zbus::blocking::Proxy<'static>, method: &str, args: &B)
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        session
            .call::<_, _, ()>(method, args)
            .unwrap_or_else(|e| panic!("{method}: {e}"));
    }

    /// Moves the pointer by `dx`, `dy`.
    fn step(&self, dx: i32, dy: i32) {
        let (x, y) = self.at.get();
        let (x, y) = (x + dx, y + dy);
        match &self.driver {
            Driver::X(bench) => xdotool(bench, &["mousemove", &x.to_string(), &y.to_string()]),
            Driver::Mutter(session) => Self::mutter(
                session,
                "NotifyPointerMotionRelative",
                &(f64::from(dx), f64::from(dy)),
            ),
            Driver::Sway(pointer) => pointer.borrow_mut().put(x, y).expect("the pointer moves"),
        }
        self.at.set((x, y));
    }

    /// Puts the pointer at `x`, `y` at once, from wherever it was.
    fn put(&self, (x, y): (i32, i32)) {
        match &self.driver {
            Driver::X(bench) => xdotool(bench, &["mousemove", &x.to_string(), &y.to_string()]),
            Driver::Mutter(session) => {
                // Into the top left corner, which stops it, then to the place.
                Self::mutter(
                    session,
                    "NotifyPointerMotionRelative",
                    &(-20_000.0_f64, -20_000.0_f64),
                );
                Self::mutter(
                    session,
                    "NotifyPointerMotionRelative",
                    &(f64::from(x), f64::from(y)),
                );
            }
            Driver::Sway(pointer) => pointer.borrow_mut().put(x, y).expect("the pointer moves"),
        }
        self.at.set((x, y));
    }

    fn button(&self, button: u8, down: bool) {
        match &self.driver {
            Driver::X(bench) => xdotool(
                bench,
                &[
                    if down { "mousedown" } else { "mouseup" },
                    &button.to_string(),
                ],
            ),
            Driver::Mutter(session) => {
                let code = if button == 1 { BTN_LEFT } else { BTN_RIGHT };
                Self::mutter(session, "NotifyPointerButton", &(code, down));
            }
            Driver::Sway(pointer) => {
                let code = if button == 1 {
                    common::virtual_pointer::BTN_LEFT
                } else {
                    common::virtual_pointer::BTN_RIGHT
                };
                pointer.borrow_mut().button(code, down).expect("the button");
            }
        }
    }

    fn click(&self, button: u8) {
        self.button(button, true);
        std::thread::sleep(Duration::from_millis(100));
        self.button(button, false);
    }

    /// A tap of the first button: its press and release at once, as a touchpad's tap makes them.
    fn tap(&self) {
        self.button(1, true);
        self.button(1, false);
    }

    /// Turns the wheel a step down.
    fn wheel(&self) {
        match &self.driver {
            Driver::X(bench) => xdotool(bench, &["click", "5"]),
            Driver::Mutter(session) => {
                Self::mutter(session, "NotifyPointerAxisDiscrete", &(0_u32, 1_i32));
            }
            Driver::Sway(pointer) => pointer.borrow_mut().wheel().expect("the wheel"),
        }
    }

    /// Drags with the first button from `from` by `by`, as a hand would: a press, a moment, a pixel
    /// that begins the drag, five moves, and the release. A zone asks for the resize as the drag
    /// begins, and sway resizes from where the pointer is then, the others from the press:
    /// the pixel is the one the window managers may differ by.
    ///
    /// The hand holds on until the window `followed`, a while at most, and moves a pixel on and back
    /// meanwhile: on a busy computer the window follows the pointer late, and KWin leaves it a move
    /// short where it stands as the button is released.
    fn drag(&self, from: (i32, i32), by: (i32, i32), followed: impl Fn() -> bool) {
        const STEPS: i32 = 5;
        self.put(from);
        std::thread::sleep(Duration::from_millis(300));
        self.button(1, true);
        std::thread::sleep(Duration::from_millis(300));
        self.step(by.0.signum(), by.1.signum());
        std::thread::sleep(Duration::from_millis(200));
        for _ in 0..STEPS {
            self.step(by.0 / STEPS, by.1 / STEPS);
            std::thread::sleep(Duration::from_millis(60));
        }
        std::thread::sleep(Duration::from_millis(300));
        let held = Instant::now();
        while !followed() && held.elapsed() < HOLD {
            self.step(by.0.signum(), by.1.signum());
            std::thread::sleep(Duration::from_millis(100));
            self.step(-by.0.signum(), -by.1.signum());
            std::thread::sleep(Duration::from_millis(300));
        }
        self.button(1, false);
        std::thread::sleep(Duration::from_millis(500));
    }
}

impl Drop for Pointer<'_> {
    fn drop(&mut self) {
        if let Driver::Mutter(session) = &self.driver {
            let _ = session.call::<_, _, ()>("Stop", &());
        }
    }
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
                    && w.viewable
                    && w.transient_for.is_none()
                    && w.pid.is_some_and(|p| members.contains(&p))
                    && w.class.as_deref().is_some_and(|c| c.contains("stand-in"))
            })
            .map(|w| w.id)
    })
}

/// The main window's place and size on the screen, as X shows it.
fn geometry(f: &Fixture, main: u32) -> Option<(i32, i32, u32, u32)> {
    f.bench
        .x11_windows()
        .ok()?
        .into_iter()
        .find(|w| w.id == main)
        .map(|w| (w.x, w.y, w.width, w.height))
}

/// The main window's size as Windows sees it, from its rectangle.
fn windows_size(f: &Fixture) -> Option<(u32, u32)> {
    let rects = f.ask("rects");
    let rect: Vec<i64> = rects["main"]
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_i64)
        .collect();
    let [left, top, right, bottom] = rect[..] else {
        return None;
    };
    Some((
        u32::try_from(right - left).ok()?,
        u32::try_from(bottom - top).ok()?,
    ))
}

/// Has the window manager put the main window at `place`, and waits until X and Windows see it
/// there.
fn lay_out(f: &Fixture, kind: Kind, main: u32, (x, y, width, height): (i32, i32, u32, u32)) {
    if matches!(kind, Kind::X11 | Kind::Sway) {
        // Out of the full screen Wine puts a window without a frame in as the compositor tiles it
        // alone, which ya-line takes back only with the rules on.
        let command = format!(
            "[id={main}] fullscreen disable, floating enable, border none, \
             resize set {width} {height}, move position {x} {y}"
        );
        let out = f
            .bench
            .msg(&[&command])
            .expect("the compositor's message tool runs");
        assert!(out.status.success(), "{command}: {out:?}");
    } else {
        xdotool(
            &f.bench,
            &[
                "windowsize",
                &main.to_string(),
                &width.to_string(),
                &height.to_string(),
                "windowmove",
                &main.to_string(),
                &x.to_string(),
                &y.to_string(),
            ],
        );
    }
    eventually("the main window at its place", || {
        (geometry(f, main) == Some((x, y, width, height))
            && windows_size(f) == Some((width, height)))
        .then_some(())
    });
}

/// The input-only windows inside the main window, each with whether it is mapped.
fn zones(conn: &RustConnection, main: Window) -> Vec<(Window, bool)> {
    let children = conn
        .query_tree(main)
        .expect("the window's children")
        .reply()
        .expect("the window's children")
        .children;
    children
        .into_iter()
        .filter_map(|child| {
            let attributes = conn.get_window_attributes(child).ok()?.reply().ok()?;
            (attributes.class == WindowClass::INPUT_ONLY)
                .then_some((child, attributes.map_state != MapState::UNMAPPED))
        })
        .collect()
}

/// Asks the window manager to maximize the main window both ways, or to restore it, as a pager
/// does (EWMH `_NET_WM_STATE`); i3 and sway, which maximize no window, to have it full screen or
/// not.
fn maximize(f: &Fixture, kind: Kind, conn: &RustConnection, root: Window, main: Window, on: bool) {
    if matches!(kind, Kind::X11 | Kind::Sway) {
        let command = format!(
            "[id={main}] fullscreen {}",
            if on { "enable" } else { "disable" }
        );
        let out = f
            .bench
            .msg(&[&command])
            .expect("the compositor's message tool runs");
        assert!(out.status.success(), "{command}: {out:?}");
        return;
    }
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .expect("an atom")
            .reply()
            .expect("an atom")
            .atom
    };
    let message = ClientMessageEvent::new(
        32,
        main,
        atom("_NET_WM_STATE"),
        [
            u32::from(on),
            atom("_NET_WM_STATE_MAXIMIZED_VERT"),
            atom("_NET_WM_STATE_MAXIMIZED_HORZ"),
            1,
            0,
        ],
    );
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        message,
    )
    .expect("the request");
    conn.flush().expect("flushed");
}

/// What the main window shows of its zones, its state and its motif hints, by name and value: for
/// a failure to say what was seen.
fn about(conn: &RustConnection, main: Window) -> String {
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(0, |r| r.atom)
    };
    let name = |atom: u32| {
        conn.get_atom_name(atom)
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or_else(
                || atom.to_string(),
                |r| String::from_utf8_lossy(&r.name).into_owned(),
            )
    };
    let values = |property: u32| -> Vec<u32> {
        conn.get_property(
            false,
            main,
            property,
            x11rb::protocol::xproto::AtomEnum::ANY,
            0,
            32,
        )
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| Some(r.value32()?.collect()))
        .unwrap_or_default()
    };
    let zones = zones(conn, main);
    let mapped = zones.iter().filter(|(_, m)| *m).count();
    let state: Vec<String> = values(atom("_NET_WM_STATE"))
        .into_iter()
        .map(name)
        .collect();
    let hints = values(atom("_MOTIF_WM_HINTS"));
    format!(
        "{} zones, {mapped} mapped; state {state:?}; motif hints {hints:x?}",
        zones.len()
    )
}

/// Waits until `check` holds of the main window, and fails with what it showed last otherwise.
fn until(
    conn: &RustConnection,
    main: Window,
    what: &str,
    check: impl Fn(&[(Window, bool)]) -> bool,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        if check(&zones(conn, main)) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} did not happen within 30s: {}",
            about(conn, main)
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn number(f: &Fixture, key: &str) -> u64 {
    f.ask("state")[key].as_u64().unwrap_or(0)
}

/// The name of the cursor the pointer shows, as XFixes tells it.
fn cursor_name(conn: &RustConnection) -> String {
    use x11rb::protocol::xfixes::ConnectionExt as _;
    conn.xfixes_query_version(5, 0)
        .expect("XFixes")
        .reply()
        .expect("XFixes");
    let image = conn
        .xfixes_get_cursor_image_and_name()
        .expect("the cursor")
        .reply()
        .expect("the cursor");
    String::from_utf8_lossy(&image.name).into_owned()
}

/// The point `INSIDE` pixels inside the window at `place`, by `side`: in the middle of a side.
fn inside(side: Side, (x, y, width, height): (i32, i32, u32, u32)) -> (i32, i32) {
    let (width, height) = (
        i32::try_from(width).expect("a width"),
        i32::try_from(height).expect("a height"),
    );
    (
        match side.dx {
            -1 => x + INSIDE,
            1 => x + width - 1 - INSIDE,
            _ => x + width / 2,
        },
        match side.dy {
            -1 => y + INSIDE,
            1 => y + height - 1 - INSIDE,
            _ => y + height / 2,
        },
    )
}

/// What a press two pixels inside a side or corner does: resize from `zone` with its cursor, or
/// nothing where no zone lies (`None`).
type Press = (Side, Option<Side>);

/// The cursor two pixels inside each press's place: its zone's resize cursor, or no resize cursor
/// where no zone lies.
fn cursors(conn: &RustConnection, pointer: &Pointer, presses: &[Press]) {
    let resizing: Vec<&str> = SIDES.iter().map(|side| side.cursor).collect();
    for (at, zone) in presses {
        pointer.put(inside(*at, PLACE));
        if let Some(zone) = zone {
            eventually(&format!("the {} side's cursor", at.name), || {
                (cursor_name(conn) == zone.cursor).then_some(())
            });
        } else {
            std::thread::sleep(Duration::from_millis(500));
            let shown = cursor_name(conn);
            assert!(
                !resizing.contains(&shown.as_str()),
                "the {} side, where no zone lies, shows {shown:?}",
                at.name
            );
        }
    }
}

/// Drags from two pixels inside each press's place outward, the way the zone there resizes, or the
/// way out of the place where no zone lies: the window resizes from the zone by the drag's length,
/// or stays as it is. A side's zone at a corner is dragged along the side alone: i3 resizes a
/// floating window from the corner nearest the pointer, whichever side the request names.
fn drags(f: &Fixture, kind: Kind, pointer: &Pointer, main: u32, presses: &[Press]) {
    let (x, y, width, height) = PLACE;
    for (at, zone) in presses {
        let way = zone.unwrap_or(*at);
        let from = inside(*at, PLACE);
        let by = (way.dx * DRAG, way.dy * DRAG);
        let Some(zone) = zone else {
            pointer.drag(from, by, || true);
            std::thread::sleep(Duration::from_secs(1));
            assert_eq!(
                geometry(f, main),
                Some(PLACE),
                "a drag from the {} side, where no zone lies, resized the window",
                at.name
            );
            continue;
        };
        let grown = |d: i32| u32::try_from(DRAG * d.abs()).expect("a length");
        let expected = (
            if zone.dx < 0 { x - DRAG } else { x },
            if zone.dy < 0 { y - DRAG } else { y },
            width + grown(zone.dx),
            height + grown(zone.dy),
        );
        // Within the pixel that begins the drag, which only some window managers count.
        let near = |a: i64, b: i64| (a - b).abs() <= 1;
        let resized = || {
            let now = geometry(f, main)?;
            (near(now.0.into(), expected.0.into())
                && near(now.1.into(), expected.1.into())
                && near(now.2.into(), expected.2.into())
                && near(now.3.into(), expected.3.into()))
            .then_some(now)
        };
        pointer.drag(from, by, || resized().is_some());
        let seen = eventually(
            &format!("the window resized from its {} side", at.name),
            resized,
        );
        eventually(
            &format!("Windows to see the size from the {} side", at.name),
            || (windows_size(f) == Some((seen.2, seen.3))).then_some(()),
        );
        lay_out(f, kind, main, PLACE);
    }
}

/// The side or corner of `SIDES` named `name`.
fn side(name: &str) -> Side {
    *SIDES.iter().find(|side| side.name == name).expect("a side")
}

/// i3 and sway float every window of the Stand-in's from the start.
const FLOAT: &str = r#"for_window [class="stand-in"] floating enable"#;

fn resize_from_the_edges(kind: Kind) {
    let f = if matches!(kind, Kind::X11 | Kind::Sway) {
        Fixture::prepared_with_options(&bench::Options::new(kind).compositor(&[FLOAT]))
    } else {
        Fixture::prepared(kind)
    };
    if matches!(kind, Kind::X11 | Kind::Sway) {
        // So that ya-line has the compositor frame nothing: the window floats without a frame.
        f.succeed(&["config", "set", "compositor.rules", "false"]);
    }
    f.next_start("frameless");
    f.succeed(&["start"]);
    f.main_until("shown");
    let log = f.log();
    assert!(log.contains("event=shadows hide=on"), "{log}");
    assert!(
        log.contains("event=resize zones=on sides=bottom,left,right"),
        "{log}"
    );
    let main = main_window(&f);
    lay_out(&f, kind, main, PLACE);

    let (conn, screen) = x11rb::connect(Some(f.bench.display())).expect("the display");
    let root = conn.setup().roots[screen].root;
    let shown = |count: usize| {
        move |zones: &[(Window, bool)]| {
            zones.len() == count && zones.iter().all(|(_, mapped)| *mapped)
        }
    };
    // The top off: its side and its two corners have no zone, and a top corner is the side's.
    until(
        &conn,
        main,
        "the main window's seven zones to show",
        shown(7),
    );
    let at_first: Vec<Press> = SIDES
        .iter()
        .map(|at| {
            let zone = match at.name {
                "top" => None,
                "top left" => Some(side("left")),
                "top right" => Some(side("right")),
                _ => Some(*at),
            };
            (*at, zone)
        })
        .collect();
    let top: Vec<Press> = SIDES
        .iter()
        .filter(|at| at.top())
        .map(|at| (*at, Some(*at)))
        .collect();
    let pointer = Pointer::new(&f.bench, kind);
    let middle = inside(
        Side {
            name: "middle",
            cursor: "",
            dx: 0,
            dy: 0,
        },
        PLACE,
    );
    pointer.put(middle);
    std::thread::sleep(Duration::from_millis(500));
    let plain = cursor_name(&conn);
    assert!(
        SIDES.iter().all(|side| side.cursor != plain),
        "the middle of the window shows {plain:?}"
    );
    cursors(&conn, &pointer, &at_first);
    drags(&f, kind, &pointer, main, &at_first);

    // The right button and the wheel reach the window through its left edge's zone.
    let (clicks, turns) = (number(&f, "right_clicks"), number(&f, "wheel_turns"));
    pointer.put(inside(SIDES[0], PLACE));
    std::thread::sleep(Duration::from_millis(300));
    pointer.click(3);
    pointer.wheel();
    eventually("the right button and the wheel to reach the window", || {
        (number(&f, "right_clicks") == clicks + 1 && number(&f, "wheel_turns") == turns + 1)
            .then_some(())
    });
    assert_eq!(
        geometry(&f, main),
        Some(PLACE),
        "a press other than the first button's resized"
    );

    // A tap in a zone, its press and release at once, resizes nothing, nor leaves the window to
    // follow the pointer once the button is up, as sway does when a resize is asked of it after
    // the release.
    for name in ["right", "bottom right"] {
        let at = side(name);
        pointer.put(inside(at, PLACE));
        std::thread::sleep(Duration::from_millis(300));
        pointer.tap();
        std::thread::sleep(Duration::from_millis(300));
        for _ in 0..5 {
            pointer.step(at.dx * DRAG / 5, at.dy * DRAG / 5);
            std::thread::sleep(Duration::from_millis(60));
        }
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(
            geometry(&f, main),
            Some(PLACE),
            "after a tap in the {name} zone, the window followed the pointer"
        );
    }

    // No zone shows while the window is maximized both ways, and every one again once it is not.
    maximize(&f, kind, &conn, root, main, true);
    until(
        &conn,
        main,
        "the zones to hide as the window is maximized",
        |zones| zones.iter().all(|(_, mapped)| !*mapped),
    );
    maximize(&f, kind, &conn, root, main, false);
    until(
        &conn,
        main,
        "the zones to show as the window is restored",
        shown(7),
    );
    lay_out(&f, kind, main, PLACE);

    // The top switched on, which a Supervisor started again takes: twelve zones, and the top and
    // its corners resize too.
    f.succeed(&["config", "set", "resize.top", "true"]);
    f.succeed(&["restart-supervisor"]);
    eventually("the Supervisor started again to say every side", || {
        f.log()
            .contains("event=resize zones=on sides=top,bottom,left,right")
            .then_some(())
    });
    until(
        &conn,
        main,
        "the main window's twelve zones to show",
        shown(12),
    );
    cursors(&conn, &pointer, &top);
    drags(&f, kind, &pointer, main, &top);
    f.shot(&format!("{}-resize-zones", kind.name()));
    drop(pointer);
    f.succeed(&["stop"]);
    f.bench.stop().expect("the Bench stops");
}

/// On i3 with the Compositor rules off, the window floating. Runs with the other Wine tests.
#[test]
fn resize_zones_in_an_x11_bench() {
    resize_from_the_edges(Kind::X11);
}

/// On sway with the Compositor rules off, the window floating, with sway's own pointer. Runs with
/// the other Wine tests.
#[test]
fn resize_zones_in_a_sway_bench() {
    resize_from_the_edges(Kind::Sway);
}

/// In GNOME's own session, on Wayland. Runs in a desktop image: `scripts/check-desktop-suites
/// gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn resize_zones_in_a_gnome_bench() {
    resize_from_the_edges(Kind::Gnome);
}

/// In Xfce. Runs in a desktop image: `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn resize_zones_in_an_xfce_bench() {
    resize_from_the_edges(Kind::Xfce);
}

/// In KDE Plasma. Runs in a desktop image: `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn resize_zones_in_a_kde_bench() {
    resize_from_the_edges(Kind::Kde);
}
