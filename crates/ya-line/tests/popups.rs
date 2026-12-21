//! The Popup watch on the X display of a Wayland compositor, without Wine: in a sway Bench, the
//! watch runs in the test's own process and hides the Popups, and the windows are the test's own,
//! as large as LINE's and where LINE's come.
//!
//! X hears of the pointer only while it is over a window of X's. Once it is over another program's,
//! or over none, X goes on naming the place where it left, and has it over a window that maps
//! there. A Popup that maps at that place is hidden and told of, as one anywhere else is; a menu
//! that opens at the pointer, over a window of X's again, is neither.
//!
//! sway gives a window that bypasses the window manager the keyboard as it maps, unless its types
//! say otherwise, which the watch adds. A window that maps as soon as it is made has none in time:
//! the keyboard goes back to the window the user types into, a native Wayland terminal, while the
//! window stays.

use crate::common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bench::{Bench, Kind, Options};
use common::stand_in::eventually;
use common::terminal::Terminal;
use common::virtual_pointer::VirtualPointer;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, MapState, PropMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use ya_line::popups::{self, HideMinimized, Watch};
use ya_line::profile::Profile;

/// A window's place and size: x, y, width, height.
type Place = (i16, i16, u16, u16);

/// A Popup's, in the corner of the Bench's screen of 1280 by 800.
const POPUP: Place = (1033, 740, 246, 60);

/// The Bench's X display, with the windows the test maps there.
struct Display {
    conn: RustConnection,
    root: Window,
}

impl Display {
    fn of(bench: &Bench) -> Self {
        let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
        let root = conn.setup().roots[screen].root;
        Self { conn, root }
    }

    /// Maps a window of the test's own at `place`, which bypasses the window manager, as a Popup
    /// and a menu do, or does not, as a main window.
    fn map(&self, (x, y, width, height): Place, override_redirect: bool) -> Window {
        let window = self.conn.generate_id().expect("an identifier");
        // Its background is what sway shows of it: a window with nothing drawn never shows there.
        let look = CreateWindowAux::new()
            .override_redirect(u32::from(override_redirect))
            .background_pixel(0x0080_8080);
        self.conn
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                self.root,
                x,
                y,
                width,
                height,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &look,
            )
            .expect("a window");
        let pid = self
            .conn
            .intern_atom(false, b"_NET_WM_PID")
            .expect("a request")
            .reply()
            .expect("an atom")
            .atom;
        let own = [std::process::id()];
        self.conn
            .change_property32(PropMode::REPLACE, window, pid, AtomEnum::CARDINAL, &own)
            .expect("its process");
        self.conn.map_window(window).expect("its map");
        self.conn.flush().expect("the display");
        window
    }

    fn shown(&self, window: Window) -> bool {
        let attributes = self.conn.get_window_attributes(window).expect("a request");
        attributes.reply().expect("its attributes").map_state == MapState::VIEWABLE
    }

    /// Whether X says that the pointer is at `place`, and over a window or over none.
    fn pointer_is(&self, place: (i16, i16), over_a_window: bool) -> bool {
        let pointer = self.conn.query_pointer(self.root).expect("a request");
        let pointer = pointer.reply().expect("where the pointer is");
        (pointer.root_x, pointer.root_y) == place && (pointer.child != x11rb::NONE) == over_a_window
    }
}

/// A watch of the Bench's display with no duty but to count the Popups in `told`, to which every
/// window is the application's.
fn only_popups(bench: &Bench, told: &Arc<AtomicUsize>) -> popups::Options {
    let told = Arc::clone(told);
    popups::Options {
        display: Some(bench.display().to_owned()),
        accept: Box::new(|_| true),
        profile: Profile::built_in("stand-in").expect("the Stand-in's profile"),
        hide: Arc::new(AtomicBool::new(false)),
        popped: Box::new(move || {
            told.fetch_add(1, Ordering::SeqCst);
        }),
        menu_margin: popups::MENU_MARGIN,
        no_focus: false,
        hide_shadows: false,
        hide_minimized: HideMinimized::Off,
        clear_attention: false,
        float: false,
        frame: None,
        zones: None,
        records: None,
    }
}

#[test]
fn a_popup_where_the_pointer_left_x_is_hidden_and_a_menu_at_the_pointer_is_not_in_a_sway_bench() {
    let bench = Bench::start(&Options::new(Kind::Sway).only(&[])).expect("a Bench");
    let display = Display::of(&bench);
    let told = Arc::new(AtomicUsize::new(0));
    let _watch = Watch::start(popups::Options {
        hide: Arc::new(AtomicBool::new(true)),
        ..only_popups(&bench, &told)
    })
    .expect("the watch");
    let hidden_and_told_of = |popup: Window, times: usize| {
        eventually("a Popup hidden and told of", || {
            (!display.shown(popup) && told.load(Ordering::SeqCst) == times).then_some(())
        });
    };

    // sway's pointer, over the corner of a main window that covers the screen.
    let var = |name: &str| bench.var(name).map(PathBuf::from).unwrap_or_default();
    let socket = var("XDG_RUNTIME_DIR").join(var("WAYLAND_DISPLAY"));
    let mut pointer = VirtualPointer::connect(&socket, 1280, 800).expect("a pointer of sway's");
    display.map((0, 0, 1280, 800), false);
    eventually("X hearing of the pointer over the main window", || {
        // Again each time: X counts the place from where the window is, which sway moves into its
        // tile meanwhile.
        pointer.put(1100, 760).expect("the pointer moves");
        display.pointer_is((1100, 760), true).then_some(())
    });

    // On an empty workspace it is over no window of X's, and moves away unheard: a Popup over the
    // place where it left, and one beside it.
    bench.msg(&["workspace", "2"]).expect("another workspace");
    eventually("X losing the pointer", || {
        display.pointer_is((1100, 760), false).then_some(())
    });
    pointer.put(200, 200).expect("the pointer moves");
    hidden_and_told_of(display.map(POPUP, true), 1);
    hidden_and_told_of(display.map((1033, 770, 246, 60), true), 2);

    // Back over the main window: a menu beside the pointer and one beneath it, and then a Popup
    // away from it, by whose hiding the watch has looked at both menus.
    bench.msg(&["workspace", "1"]).expect("the first workspace");
    eventually("X hearing of the pointer again", || {
        display.pointer_is((200, 200), true).then_some(())
    });
    let menus = [(206, 203, 124, 205), (190, 190, 124, 205)].map(|place| display.map(place, true));
    hidden_and_told_of(display.map(POPUP, true), 3);
    for menu in menus {
        assert!(display.shown(menu), "a menu at the pointer was hidden");
    }
}

#[test]
fn a_window_that_maps_as_soon_as_it_is_made_gives_the_keyboard_back_in_a_sway_bench() {
    let bench = Bench::start(&Options::new(Kind::Sway).only(&[])).expect("a Bench");
    let display = Display::of(&bench);
    let told = Arc::new(AtomicUsize::new(0));
    let _watch = Watch::start(popups::Options {
        no_focus: true,
        ..only_popups(&bench, &told)
    })
    .expect("the watch");
    let mut terminal = Terminal::open(&bench);
    // One the watch has to ask whose it is, and one of a connection it knows by then.
    let first = display.map(POPUP, true);
    terminal.hears(&bench);
    let second = display.map((1033, 670, 246, 60), true);
    terminal.hears(&bench);
    for window in [first, second] {
        assert!(display.shown(window), "a Popup left to show was hidden");
    }
    assert!(told.load(Ordering::SeqCst) >= 2, "a Popup was not told of");
}
