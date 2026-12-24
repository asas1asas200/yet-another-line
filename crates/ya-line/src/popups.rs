//! The Popup watch: follows the windows the X display maps at its top level, and tells
//! its owner of each of the application's Popups as it maps, as the App profile's window rules
//! tell them apart, by Structural signals only: whether a window bypasses the window manager,
//! whether it belongs to another, and its size; never its title or its pixels (ADR 0006).
//!
//! While its owner says so, it hides each Popup as it maps, with every window the Popup owns, by
//! unmapping them. A Popup is override-redirect, so no window manager stands between its map and
//! the screen, and nothing can keep it from being mapped: it is unmapped as soon as the watch
//! hears of it, after two round trips to the display, for its facts and for the pointer. A Popup
//! hidden that maps again is hidden again and told of again: LINE shows its one Popup window anew
//! for each arrival. The maps of one arrival, as an application that moves its Popup may make,
//! fall within one burst of the Supervisor's, which sends one Native notification for a burst.
//! When its owner stops it hiding, it shows again the Popups it hid moments ago, which the
//! application may have open still ([`decide::STILL_OPEN`]).
//!
//! A window of a Popup's shape that maps with the pointer on it, or within a few pixels of it, is
//! a menu the user opened, and no Popup: a menu opens where the user just clicked,
//! LINE's "..." menu 6 pixels from the pointer, while a Popup comes on its own, and nothing else
//! the watch reads of the two tells them apart. Where the pointer is as the window maps is a
//! Structural signal, as the window's size and place are. A menu is neither hidden nor told of,
//! and one that maps again within a moment of hiding, as one the application moves while it is
//! open may, is the same menu still. A Popup that maps where the pointer happens to rest is taken
//! for a menu, and shows. The pointer counts while it is over a window of the display's, as it is
//! when the user clicks in one: under a Wayland compositor the display hears of it nowhere else,
//! goes on naming the place where it left, and has it over a window that maps there.
//!
//! While its owner asks, it hides each Shadow window of the application's as it maps, and those
//! that show as it begins: the frames the application draws around its windows would
//! otherwise hang above other windows, Wine stacking them above the windows the window manager
//! raises, and take the pointer meant for what lies beneath. A window is told again at each map and
//! as it changes size: one hidden that grows thicker out of the rule within a moment, as a menu the
//! application first made thin would, shows again, and one of the application's that shows and
//! turns into a Shadow window is hidden. A window that the App profile does not call a Shadow
//! window, such as a dialog or a menu, is left alone.
//!
//! On sway, while its owner asks, it also keeps each override-redirect window of the application's
//! from the keyboard's focus. sway gives an override-redirect window the keyboard's
//! focus as it shows unless one of its types is of a few (a menu, a tooltip, a notification, a
//! utility window and the like), and Wine marks every such window normal or dialog, so that each
//! Popup and Shadow window of the application's would take the keys from the window the user types
//! into. The watch adds `_NET_WM_WINDOW_TYPE_NOTIFICATION` to the window's types, as no X11 window
//! manager gives such a window the focus either; the window's own types stay first. It does so as
//! soon as the window is made, and again whenever Wine sets the window's types anew; a window the
//! application made before the watch began, as when a Supervisor started again takes the Session
//! over, it adds the type to as the watch begins. Wine makes a Popup's Shadow windows a millisecond
//! or two before it maps them, one after the other, so there is no time to ask the display whose
//! each is: the watch knows the application by its connection to the display, which every window's
//! id names ([`clients`]), and adds the type before it handles anything else that came meanwhile. A
//! window that maps before it has the type all the same, as a busy machine lets one, has the keys by
//! then: once it has the type, it is unmapped and mapped again, at which sway gives them back.
//!
//! While its owner asks, it also hides each main window of the application's that the
//! application minimized and the window manager shows all the same. On sway and i3, neither
//! minimizes a window, so a window Wine maps minimized, as LINE maps its main window when a message
//! arrives while it is in its tray, is shown and focused, and Wine, which waits for the window
//! manager to make it iconic, keeps the window minimized on its side, drawn as a small caption that
//! takes clicks at the wrong places. A main window, as the App profile tells it, that maps with
//! `WM_HINTS` that ask for the iconic state, as Wine maps a window the application shows
//! minimized, and that its window manager keeps in the normal state (`WM_STATE`), is asked to
//! close as the Tray bridge hides the application, with `WM_DELETE_WINDOW`, which an application
//! that lives in its tray takes as hiding there, and which brings Wine's state back in step. A
//! window the user minimizes while it shows needs nothing: i3 and sway refuse that, and Wine takes
//! the window back. Where the window manager minimizes windows, it hides such a window too, once
//! the window manager has gone on showing it for [`SHOWN_FOR`]: GNOME Shell 42 minimizes a window
//! Wine maps minimized and shows it a moment later, in the normal state, while Wine keeps it
//! minimized, and LINE's main window then showed black; a window the window manager says is hidden
//! (`_NET_WM_STATE_HIDDEN`) is minimized as asked, and one it shows later than [`MAPPED_FOR`] after
//! the map, the user showed. The watch follows every window made
//! at the top level for it, as Wine may make a window managed only as it first shows it, until
//! the window is known to be of another program; and, as it begins, the application's windows at
//! the top level and those the window manager lists as its clients. It keeps no record of what it
//! hid, so that nothing keeps when messages arrived.
//!
//! While its owner asks, as under GNOME Shell with Native notifications on, it also takes back the
//! attention the application asks for its windows (`_NET_WM_STATE_DEMANDS_ATTENTION`), which Wine
//! asks for a window the application flashes: GNOME Shell turns it into a banner of its own that
//! holds the Native notification back. It asks the window manager to remove the state, as a pager
//! may.
//!
//! On sway and i3, while its owner asks, it also has each managed window of the application's that
//! the App profile floats float at the size and place the application gives it. Both
//! tile a managed window owned by no window, which a window of a call plug-in, such as the Popup
//! for a call coming in, is under Wine as a main window is, and i3 tiled such a Popup where it did
//! not show. Both float a window of the utility type: the watch adds
//! `_NET_WM_WINDOW_TYPE_UTILITY` to the window's types as soon as the window is made, and again
//! whenever Wine sets the window's types anew or the window grows into the rule; the window's own
//! types stay first. Wine may map the window about a millisecond after it made it, and on a busy
//! machine the compositor may take it, and tile it, before the watch comes to it: as such a window
//! maps, the watch looks how the compositor holds it, and has it float when it is tiled, once a map,
//! as its user may tile it after. A window there as the watch begins has the type added then, which
//! counts from its next map.
//!
//! On sway and i3, while its owner asks, it also keeps the application's windows out of the full
//! screen Wine puts a window in when it covers its whole monitor, which hides every other window of
//! its workspace, a chat popped out into a window of its own and a call's Popup among them. i3
//! gives a window without a caption, which asks for no decorations, no frame, and tiles it alone on
//! a workspace over its whole output; sway gives it a title bar, but tells every X window it tiles
//! that it is maximized, and Wine maximizes a window without a caption over the whole monitor. The
//! watch has the compositor give each main window of the application's, as the App profile tells
//! them, that it shows without a frame a frame of a pixel as the window maps, and again when Wine
//! sets the window's motif hints anew, from which i3 takes its frame anew: at once, and once more
//! as the compositor resizes the window or a moment after.
//!
//! As a window maps, the compositor takes it before the watch can frame it, and Wine may ask for
//! full screen meanwhile, as it does every time on sway: one Wine asks for before the window shows
//! in the compositor's tree, or within two seconds after, the watch takes back, once a map. It does
//! the same within two seconds after i3 made the window larger without its frame, before the watch
//! framed it again, and after the application ended a full screen of its own; and for a call's
//! window the compositor tiled, which it has float. After a full screen it also looks whether sway
//! told the window the size of its tile, as sway may leave it at the whole output's, which has Wine
//! ask again, and has sway tell it.
//!
//! A window full screen as it maps, as the application asked before it showed it, is left so, and
//! so is one that turns full screen later, as a video player's does, also soon after it ended its
//! last one, and one its user had the compositor show full screen, which nothing asks for. A window
//! there as the watch begins is framed then, and left in full screen if it is. Dialogs, which both
//! float, a call's windows, which the profile floats, and Shadow windows, even one Wine has the
//! window manager manage, get no frame.
//!
//! On a busy machine the watch may come to an event some time after it came, and what the display
//! answers then is not how things were. So it goes by the events' order where that matters: it
//! knows a new window by the size it was made with, not by the one a compositor gave it since; it
//! does as a window maps also for one that mapped before the watch listened to it; and it tells
//! whose a full screen is by when the window manager was asked for it, which it hears as the window
//! manager does.
//!
//! While its owner asks, which is wherever the Shadow windows are hidden, it also gives each
//! managed window of the application's that draws its own frame and resizes, as Wine's motif hints
//! tell it (no decorations, resizing among its functions), but a main window it has the compositor
//! frame, whose frame resizes it, Resize zones ([`zones`]): input-only windows of its
//! own, children of the application's window, a few pixels thick along the inside of its edges,
//! which the application resizes the window from no more once its Shadow windows are hidden. A drag
//! with the first button from one, once the pointer moves with the button down, asks the window
//! manager to resize the window from that side or corner (`_NET_WM_MOVERESIZE`); a tap, whose press
//! and release come at once, asks nothing, as sway would begin the resize after the release and
//! leave the window to follow the pointer. The watch takes that button alone, by a grab
//! on the zone, and every other button and the wheel reach the application's window beneath. Which
//! sides have zones is the user's to say, a setting each, the top off at first ([`zones::Sides`]);
//! a corner has its zones when both its sides do. Window gravity keeps the zones at their sides as
//! the window is resized, and the watch places them anew as it hears of the new size; they hide
//! while the window is full screen or maximized both ways, and go back on top when something of the
//! application's is made, shown or stacked anew inside the window. A window there as the watch
//! begins gets its zones then; they go with the window, and with the watch's connection as it
//! stops.
//!
//! While its owner asks, as under wlroots' window manager, which is sway's, it also takes the shape
//! from each window of the application's that blends by its own alpha ([`shapes`]): what the shape
//! leaves out, the margin with the shadow of a menu, showed black there.
//!
//! What the watch decides about the Popups and the Shadow windows, and the notification type it
//! adds as a window maps, is set apart from where it reads and acts ([`decide`]): the
//! watch looks at a window, as a value of Structural signals, hands the look to the decisions, and
//! does what they say. With `YA_LINE_POPUP_WATCH_RECORDS` naming a file, it writes each look there,
//! a record a line, so that a run's decisions can be replayed without a display.

pub mod clients;
pub mod decide;
mod shapes;
pub mod zones;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::errors::ConnectionError;
use x11rb::protocol::Event;
use x11rb::protocol::xfixes::{ConnectionExt as _, Region};
use x11rb::protocol::xproto::{
    AtomEnum, ButtonIndex, ButtonPressEvent, ChangeWindowAttributesAux, ClientMessageEvent,
    ConfigureWindowAux, ConnectionExt as _, CreateNotifyEvent, CreateWindowAux, Cursor, EventMask,
    GrabMode, MAP_NOTIFY_EVENT, MapNotifyEvent, MapState, ModMask, PropMode, StackMode, Window,
    WindowClass as XClass,
};
use x11rb::wrapper::ConnectionExt as _;

use crate::compositor::{Change, Compositor, Framing};
use crate::procs;
use crate::profile::{Profile, WindowClass, WindowFacts};
use crate::records::Record;
use crate::scale::BASE_DPI;
use crate::x11;
use clients::Clients;
use decide::{Act, Decider, Look, Place, Rules, Seen};

/// The setting that switches the hiding of the application's Shadow windows on and off.
pub const SHADOWS_SETTING: &str = "shadows.hide";

/// The variable that names a file the watch writes each of its looks to, a record a line
/// ([`decide::Look::record`]), for a run's decisions to be replayed ([`decide::replay`]): Structural
/// signals only (ADR 0006).
pub const RECORDS_VAR: &str = "YA_LINE_POPUP_WATCH_RECORDS";

/// How far from a window of a Popup's shape the pointer may be as the window maps, in pixels at
/// 96 DPI, for the window to be a menu the user opened. A menu opened from a button opens beneath
/// or beside it, and the pointer is wherever on the button the user clicked: LINE's call menu
/// mapped 3 pixels below the pointer and its "..." menu 6 pixels beside it, their windows holding
/// a margin for their shadows, and a click anywhere on a button up to 32 pixels across opens a menu
/// beside it within this. A Popup comes on its own, and only one that maps while the pointer rests
/// this near is taken for a menu: the larger the margin, the likelier that is.
pub const MENU_MARGIN: u32 = 32;

/// How long after a window that maps first shows in the compositor's tree, or lost its frame, a full
/// screen the application asks for is taken for Wine's answer to the size the compositor gave the
/// window, which the watch takes back.
const FRAMING: Duration = Duration::from_secs(2);

/// How soon after Wine set a window's motif hints anew the watch looks at its frame, when the
/// compositor has not resized the window by then: i3 takes the frame from the hints as it reads
/// them, and sway keeps it.
const REFRAME: Duration = Duration::from_millis(300);

/// How long the watch asks the compositor nothing more about frames after a question it did not
/// answer.
const FRAME_QUIET: Duration = Duration::from_secs(10);

/// How many times the watch looks again, `REFRAME` apart, for a mapped window the compositor does
/// not hold yet and has not resized, as sway takes an X window a moment after X maps it, or for the
/// size it asked for again.
const FRAME_LOOKS: u8 = 10;

/// How long a window manager that minimizes windows may go on showing a main window the
/// application minimized before the watch hides it: GNOME's reports the normal state for a moment
/// as it minimizes a window, by a remark in Wine's source (`dlls/winex11.drv/window.c`,
/// wine-11.21).
pub const SHOWN_FOR: Duration = Duration::from_millis(400);

/// How long after a main window mapped minimized a window manager that minimizes windows has to
/// show it for the watch to take that for its answer to the map: one it shows later, after it
/// minimized it, the user showed, from a dock or a taskbar.
const MAPPED_FOR: Duration = Duration::from_secs(2);

/// Whether, and when, the watch hides a main window of the application's that the application
/// minimized and the window manager shows all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideMinimized {
    /// Never.
    Off,
    /// As the window maps: sway and i3 minimize no window.
    AtOnce,
    /// Once the window manager, one that minimizes windows, has gone on showing it for
    /// [`SHOWN_FOR`]: GNOME Shell 42 shows a window Wine maps minimized a moment after it minimized
    /// it.
    Settled,
}

/// How long the watch's thread waits for the display between looks at whether it is to stop.
const TICK: Duration = Duration::from_millis(200);

/// What the watch is started with.
pub struct Options {
    /// The X display; `None` for the one `DISPLAY` names.
    pub display: Option<String>,
    /// Whether a window's process, named by its id, is one of the Session's and runs the
    /// application; asked of the override-redirect windows its duties concern, as they map or are
    /// made.
    pub accept: Box<dyn Fn(u32) -> bool + Send>,
    /// The App profile whose window rules tell a Popup and a Shadow window.
    pub profile: Profile,
    /// Whether to hide each Popup as it maps, with the windows it owns; its owner may change it
    /// at any time.
    pub hide: Arc<AtomicBool>,
    /// Told, from the watch's own thread, of each Popup as it first maps; it must not wait for
    /// anything. A menu the user opened is no Popup.
    pub popped: Box<dyn Fn() + Send>,
    /// How far from a window of a Popup's shape, in the display's pixels, the pointer may be as
    /// the window maps for it to be a menu the user opened: [`menu_margin`] of the DPI the
    /// application draws at.
    pub menu_margin: u32,
    /// Whether to keep each override-redirect window of the application's from the keyboard's
    /// focus, as sway would give it otherwise.
    pub no_focus: bool,
    /// Whether to hide each Shadow window of the application's.
    pub hide_shadows: bool,
    /// Whether, and when, to hide each main window of the application's that the application
    /// minimized and the window manager shows all the same: as sway and i3 do, and GNOME's at
    /// times.
    pub hide_minimized: HideMinimized,
    /// Whether to take back the attention the application asks for its windows
    /// (`_NET_WM_STATE_DEMANDS_ATTENTION`), as Wine asks for a window the application flashes:
    /// GNOME Shell shows a banner of its own for it, '"LINE" is ready', which holds the Native
    /// notifications back until the application is focused.
    pub clear_attention: bool,
    /// Whether to have each managed window of the application's that the App profile floats float
    /// at the size and place the application gives it, as sway and i3 would tile it.
    pub float: bool,
    /// The compositor to have frame each main window of the application's, as the App profile
    /// tells them, that it shows without a frame, and take back the full screen Wine puts such a
    /// window in as it maps, as sway and i3 let it cover its monitor; `None` for none.
    pub frame: Option<Compositor>,
    /// The Resize zones to give each managed window of the application's that draws its own frame
    /// and resizes, wherever its Shadow windows are hidden, but a main window the watch has the
    /// compositor frame: their size ([`zones::sizes`] of the DPI the application draws at) and the
    /// sides the settings switch on; `None` for none.
    pub zones: Option<zones::Zoning>,
    /// Whether to take the shape from each window of the application's that blends by its own
    /// alpha, where the window manager shows what a shape leaves out, as wlroots' does ([`shapes`]).
    pub take_shapes: bool,
    /// The file to write each look of the watch's to ([`RECORDS_VAR`]); `None` for none.
    pub records: Option<PathBuf>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("display", &self.display)
            .field("profile", &self.profile.id)
            .field("hide", &self.hide)
            .field("menu_margin", &self.menu_margin)
            .field("no_focus", &self.no_focus)
            .field("hide_shadows", &self.hide_shadows)
            .field("hide_minimized", &self.hide_minimized)
            .field("clear_attention", &self.clear_attention)
            .field("float", &self.float)
            .field("frame", &self.frame)
            .field("zones", &self.zones)
            .field("take_shapes", &self.take_shapes)
            .field("records", &self.records)
            .finish_non_exhaustive()
    }
}

/// A running Popup watch. Dropping it stops it.
pub struct Watch {
    stopping: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("the X display: {e}")
}

impl Watch {
    /// Starts the watch on its own connection to the display, listening before it returns. A
    /// display that does not answer fails it soon, as whoever starts it waits for it.
    pub fn start(options: Options) -> Result<Self, String> {
        let (conn, screen) =
            crate::x11::connect(options.display.as_deref(), crate::x11::SOON).map_err(failed)?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .map(|s| s.root)
            .ok_or("the X display has no such screen")?;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::ENTER_WINDOW | EventMask::LEAVE_WINDOW,
            ),
        )
        .map_err(failed)?
        .check()
        .map_err(failed)?;
        let pointer = conn.query_pointer(root).map_err(failed)?;
        let on_root = pointer.reply().map_err(failed)?.child == x11rb::NONE;
        let atom = |name: &[u8]| -> Result<u32, String> {
            Ok(conn
                .intern_atom(false, name)
                .map_err(failed)?
                .reply()
                .map_err(failed)?
                .atom)
        };
        let pid = atom(b"_NET_WM_PID")?;
        let window_type = atom(b"_NET_WM_WINDOW_TYPE")?;
        let notification = atom(b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?;
        let utility = atom(b"_NET_WM_WINDOW_TYPE_UTILITY")?;
        let wm_state = atom(b"WM_STATE")?;
        let protocols = atom(b"WM_PROTOCOLS")?;
        let delete = atom(b"WM_DELETE_WINDOW")?;
        let client_list = atom(b"_NET_CLIENT_LIST")?;
        let motif = atom(b"_MOTIF_WM_HINTS")?;
        let net_wm_state = atom(b"_NET_WM_STATE")?;
        let hidden = atom(b"_NET_WM_STATE_HIDDEN")?;
        let demands_attention = atom(b"_NET_WM_STATE_DEMANDS_ATTENTION")?;
        let full_screen = atom(b"_NET_WM_STATE_FULLSCREEN")?;
        let maximized_vertically = atom(b"_NET_WM_STATE_MAXIMIZED_VERT")?;
        let maximized_horizontally = atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")?;
        let moveresize = atom(b"_NET_WM_MOVERESIZE")?;
        let stopping = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let decider = Decider::new(Rules {
            profile: options.profile.clone(),
            no_focus: options.no_focus,
            hide_shadows: options.hide_shadows,
            menu_margin: options.menu_margin,
        });
        // A file that cannot be written leaves the watch without records, and nothing else.
        let records = options.records.as_ref().and_then(|path| {
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
        });
        let clients = Clients::new(conn.setup().resource_id_mask);
        let thread = {
            let (stopping, ended) = (Arc::clone(&stopping), Arc::clone(&ended));
            std::thread::spawn(move || {
                let mut watching = Watching {
                    conn,
                    screen,
                    root,
                    pid,
                    window_type,
                    notification,
                    utility,
                    wm_state,
                    protocols,
                    delete,
                    client_list,
                    motif,
                    net_wm_state,
                    hidden,
                    demands_attention,
                    full_screen,
                    maximized_vertically,
                    maximized_horizontally,
                    moveresize,
                    options,
                    decider,
                    records,
                    began: Instant::now(),
                    on_root,
                    hide_told: false,
                    waiting: VecDeque::new(),
                    followed: HashMap::new(),
                    clients,
                    managed: HashSet::new(),
                    closing: HashSet::new(),
                    awaiting: HashMap::new(),
                    settling: HashMap::new(),
                    floating: HashMap::new(),
                    frames: HashMap::new(),
                    frame_quiet: None,
                    zone_followed: HashSet::new(),
                    zoned: HashMap::new(),
                    zone_of: HashMap::new(),
                    cursors: None,
                    zone_press: None,
                    shapes: HashMap::new(),
                };
                watching.run(&stopping);
                ended.store(true, Ordering::SeqCst);
            })
        };
        Ok(Self {
            stopping,
            ended,
            thread: Some(thread),
        })
    }

    /// Whether the watch ended without being stopped: its display went away or failed.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the watch reads of a window as it maps.
struct Facts {
    pid: Option<u32>,
    /// The window it belongs to (`WM_TRANSIENT_FOR`); `None` for none, or none named.
    owner: Option<Window>,
    /// Its place in its parent, the screen for a window at the top level.
    x: i32,
    /// See `x`.
    y: i32,
    width: u32,
    height: u32,
    /// Its types (`_NET_WM_WINDOW_TYPE`), the preferred first.
    types: Vec<u32>,
    /// The number of the request that asked for its types.
    asked: u64,
}

/// [`MENU_MARGIN`] for an application that draws at `dpi`: as many of the display's pixels as it
/// makes of that many at 96 DPI, since its buttons and menus grow with its DPI.
pub fn menu_margin(dpi: u32) -> u32 {
    let pixels =
        (u64::from(MENU_MARGIN) * u64::from(dpi) + u64::from(BASE_DPI) / 2) / u64::from(BASE_DPI);
    u32::try_from(pixels).unwrap_or(u32::MAX)
}

/// What the watch reads of a window to tell whether the window manager shows it though the
/// application minimized it.
struct ManagedFacts {
    pid: Option<u32>,
    facts: WindowFacts,
    /// Whether it is mapped: the application shows it, whether or not the window manager shows its
    /// place.
    mapped: bool,
    /// Whether its `WM_HINTS` ask for the iconic state, as Wine keeps them while the window is
    /// minimized.
    minimized: bool,
    /// Whether its window manager keeps it in the normal state (`WM_STATE`), in which it shows it.
    normal: bool,
    /// Whether its window manager says it is hidden (`_NET_WM_STATE_HIDDEN`), as one that
    /// minimizes windows says of a minimized one.
    hidden: bool,
}

/// How an override-redirect window the watch follows stands with the type sway gives no focus, as
/// far as the display told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notification {
    /// The watch has not found it there, nor asked for it.
    Lacking,
    /// The watch asked the display to add it, and the display has not told that it did: a window
    /// that maps meanwhile mapped without it.
    Asked,
    /// It has it.
    Held,
}

struct Watching {
    conn: crate::x11::Conn,
    /// The screen of the display it watches, whose cursor theme the Resize zones take.
    screen: usize,
    root: Window,
    /// `_NET_WM_PID`.
    pid: u32,
    /// `_NET_WM_WINDOW_TYPE`.
    window_type: u32,
    /// `_NET_WM_WINDOW_TYPE_NOTIFICATION`.
    notification: u32,
    /// `_NET_WM_WINDOW_TYPE_UTILITY`.
    utility: u32,
    /// `WM_STATE`.
    wm_state: u32,
    /// `WM_PROTOCOLS`.
    protocols: u32,
    /// `WM_DELETE_WINDOW`.
    delete: u32,
    /// `_NET_CLIENT_LIST`.
    client_list: u32,
    /// `_MOTIF_WM_HINTS`.
    motif: u32,
    /// `_NET_WM_STATE`.
    net_wm_state: u32,
    /// `_NET_WM_STATE_HIDDEN`.
    hidden: u32,
    /// `_NET_WM_STATE_DEMANDS_ATTENTION`.
    demands_attention: u32,
    /// `_NET_WM_STATE_FULLSCREEN`.
    full_screen: u32,
    /// `_NET_WM_STATE_MAXIMIZED_VERT`.
    maximized_vertically: u32,
    /// `_NET_WM_STATE_MAXIMIZED_HORZ`.
    maximized_horizontally: u32,
    /// `_NET_WM_MOVERESIZE`.
    moveresize: u32,
    options: Options,
    /// What it decides about the Popups and the Shadow windows, with what it remembers of them.
    decider: Decider,
    /// Where it writes each look, when it does.
    records: Option<fs::File>,
    /// When it began, which its records count their times from.
    began: Instant,
    /// Whether the pointer is over none of the display's windows, as the display last told: the
    /// place it names then may be one the pointer left long ago.
    on_root: bool,
    /// Whether the owner asked for the Popups to be hidden, as the decisions were last told.
    hide_told: bool,
    /// What the display told that waits to be handled, the first first.
    waiting: VecDeque<Event>,
    /// The override-redirect windows whose properties it follows, to keep them from sway's
    /// focus: those not yet known to be of another program, while they last.
    followed: HashMap<Window, Notification>,
    /// The application's connections to the display, as its windows the watch follows tell them.
    clients: Clients,
    /// The windows whose map and state it follows, to hide a main window of the application's
    /// that the application minimized and the window manager shows: those not yet known to be of
    /// another program, while they last.
    managed: HashSet<Window>,
    /// The windows it asked to close as minimized and shown, until they unmap.
    closing: HashSet<Window>,
    /// The application's main windows that mapped minimized, looked at again as their window
    /// manager changes the state it keeps them in: on sway and i3 until it set one, and where the
    /// window manager minimizes windows until [`MAPPED_FOR`] after the map, each with that time.
    awaiting: HashMap<Window, Option<Instant>>,
    /// The application's main windows that mapped minimized and that a window manager which
    /// minimizes windows shows all the same, each with when the watch looks at it again: it is
    /// hidden then if it still shows.
    settling: HashMap<Window, Instant>,
    /// The managed windows whose properties and size it follows, to have them float: those not
    /// yet known to be of another program, while they last.
    floating: HashMap<Window, Floating>,
    /// The managed windows it keeps framed: those not yet known to be of another program, while
    /// they last.
    frames: HashMap<Window, Frame>,
    /// Until when it asks the compositor nothing about frames, after a question it did not answer.
    frame_quiet: Option<Instant>,
    /// The managed windows whose properties and map it follows, to give them Resize zones: those
    /// not yet known to be of another program, while they last.
    zone_followed: HashSet<Window>,
    /// Of those, the windows that have zones, with them.
    zoned: HashMap<Window, Zoned>,
    /// Each zone, with its window and the side it resizes from.
    zone_of: HashMap<Window, (Window, zones::Edge)>,
    /// The cursors the zones show, by side, once the first zones are made.
    cursors: Option<HashMap<zones::Edge, Cursor>>,
    /// A press of the first button in a zone whose pointer has not moved since, while the button
    /// stays down: a drag from it resizes, its release alone does nothing.
    zone_press: Option<ButtonPressEvent>,
    /// The shape it took from each window that blends by its own alpha, while the window lasts.
    shapes: HashMap<Window, Region>,
}

/// A managed window the watch has float, should the App profile float it.
#[derive(Debug, Clone, Copy)]
struct Floating {
    /// Its size at the top level, as the display last told it: the application's own, by which the
    /// App profile's rules know the window. A watch that is late would read of the display the size
    /// a compositor that tiled the window gave it.
    size: (u32, u32),
    /// Whether the App profile floats it, as the watch last looked.
    floats: bool,
    /// The number of the watch's request by which it had the utility type: the one that gave it,
    /// or the first that found it there.
    typed: Option<u64>,
}

/// The Resize zones of a window.
#[derive(Debug)]
struct Zoned {
    /// Each zone, with the side it resizes from, in the order they stack from the bottom, which is
    /// [`zones::layout`]'s.
    zones: Vec<(Window, zones::Edge)>,
    /// Whether they are mapped.
    shown: bool,
    /// The window's size as they were last placed for it.
    size: (u16, u16),
}

/// A managed window the watch keeps framed. As it maps, the compositor takes it before the watch
/// can frame it: i3 over its whole output without a frame where it is alone, and a compositor that
/// tells a window it tiles that it is maximized, as sway does, has Wine maximize a window without a
/// caption over the whole monitor. Either way Wine asks for full screen, which the watch takes back
/// until shortly after the window first shows held. When Wine sets its motif hints anew, from which
/// i3 takes its frame anew, the watch frames it again; when i3 has made the window larger without
/// its frame by then, or the application's own full screen ended meanwhile, a full screen asked for
/// shortly after is taken back as well. Any other the watch leaves alone, as the application's own:
/// a window that changes its styles to go full screen has Wine set its hints anew too, but asks
/// for full screen before i3 makes it larger for that, also when it does so soon after it ended the
/// last one.
///
/// Whose a full screen is, the watch tells by when the window manager was asked for it, among the
/// events the display sends in their order: a client message to its root window, which Wine sends
/// for a window that is mapped. One that nothing asked for is the user's, or a rule's of theirs.
#[derive(Debug, Default)]
struct Frame {
    /// Whether it is mapped, as the watch last heard.
    mapped: bool,
    /// Whether the compositor holds it with a frame, as the watch last saw or gave it: not from
    /// its map, nor from Wine's setting its motif hints anew, until the watch looks.
    framed: bool,
    /// Whether the frame it holds is the one the watch gave it since it mapped.
    given: bool,
    /// Whether it may have lost the frame it had: Wine set its motif hints anew since the watch last
    /// saw it framed.
    lost: bool,
    /// Whether it is full screen, as the watch last heard.
    full: bool,
    /// Whether it was full screen as it mapped: as the application asked, which the watch leaves.
    was_full: bool,
    /// What the window manager was last asked for it, to show it full screen or no more, until the
    /// watch is told that it is not.
    asked: Option<bool>,
    /// Whether the full screen last asked for is Wine's own, asked for while the watch takes one
    /// back.
    wines: bool,
    /// Its size, as the watch last heard.
    size: (u32, u32),
    /// Until when a full screen asked for is Wine's own, and taken back.
    taking_back: TakingBack,
    /// Whether the watch took a full screen back since it mapped or lost its frame: once, as a frame
    /// that does not keep the window from covering its output, such as one a compositor hides on a
    /// window alone, would have Wine ask again at once.
    taken_back: bool,
    /// When to look at its frame again: a while after Wine set its motif hints anew or its full
    /// screen ended, whatever looks came between, while the compositor does not hold it yet or the
    /// display tells another size than its, and once a compositor that did not answer is asked
    /// again.
    look_at: Option<Instant>,
    /// How many times the watch looked in vain since it mapped, or since its full screen ended: for
    /// it in the compositor's tree, or for the size it has there.
    missed: u8,
    /// Whether the App profile floats it and the compositor may have taken it before it had the
    /// utility type: until the watch saw how the compositor holds it, and had it float if tiled.
    float_late: bool,
}

/// Until when the watch takes back a full screen asked for a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum TakingBack {
    /// Not since it mapped, or never: it is not mapped, or the compositor floated it at its own size.
    #[default]
    Over,
    /// From its map until it first shows held.
    UntilHeld,
    /// Until then, once it showed held.
    Until(Instant),
    /// Until then, once it lost its frame and may cover its output; over once Wine sets its motif
    /// hints anew after the watch saw it framed again.
    Bare(Instant),
    /// Until then, once the application ended a full screen of its own, after which it may cover its
    /// output still; over once Wine sets its motif hints anew, as it does before it asks for the
    /// application's next one.
    Ended(Instant),
}

impl Frame {
    /// The frame of a window that maps, or is mapped as the watch begins, full screen or not.
    fn mapped(full: bool) -> Self {
        Self {
            mapped: true,
            full,
            was_full: full,
            taking_back: TakingBack::UntilHeld,
            ..Self::default()
        }
    }

    /// Wine set its motif hints anew, at `now`: it may lose the frame it had. Until it does, a full
    /// screen asked for is the application's own, also when one ended a moment ago.
    fn hinted(&mut self, now: Instant) {
        let over = match self.taking_back {
            TakingBack::Bare(_) => self.framed,
            TakingBack::Ended(_) => true,
            _ => false,
        };
        if over {
            self.taking_back = TakingBack::Over;
        }
        self.lost |= self.framed;
        self.framed = false;
        self.look_at = Some(now + REFRAME);
    }

    /// The compositor gave it the size `size`, at `now`. Larger than before while it may have lost
    /// its frame, it lost it, be that a title bar alone, and may cover its output now: the full
    /// screen Wine asks for then is to be taken back, as after its map.
    fn resized(&mut self, size: (u32, u32), now: Instant) {
        let grew = size != self.size && size.0 >= self.size.0 && size.1 >= self.size.1;
        self.size = size;
        if self.lost && !self.full && grew {
            self.covers(TakingBack::Bare(now + FRAMING));
        }
    }

    /// The window manager was asked at `now` to show it full screen (`full`), by Wine of its own
    /// accord while the watch takes that back and by the application at any other time, or no more.
    /// Either way the full screen before is over: Wine asks for one only for a window that is not
    /// full screen. By the time the watch is told so, it may be full screen again.
    fn asked(&mut self, full: bool, now: Instant) {
        if !full || self.full || self.asked == Some(true) {
            self.ended(now);
        }
        self.asked = Some(full);
        if full {
            self.wines = self.exposed(now);
        }
    }

    /// It is full screen now, or no more, as the watch is told at `now`.
    fn turned(&mut self, full: bool, now: Instant) {
        if !full && (self.full || self.asked.is_some()) {
            self.ended(now);
        }
        self.full = full;
    }

    /// Its full screen is over, as the watch hears at `now`. After the application's own it may
    /// cover its output still, without a frame, or as the compositor has yet to give it its tile's
    /// size.
    fn ended(&mut self, now: Instant) {
        self.full = false;
        self.asked = None;
        self.look_at = Some(now + REFRAME);
        self.missed = 0;
        if !self.wines {
            self.covers(TakingBack::Ended(now + FRAMING));
        }
    }

    /// It may cover its output from now on: the full screen Wine asks for then is taken back, once
    /// more whatever was taken back before, for as long as `taking_back` tells.
    fn covers(&mut self, taking_back: TakingBack) {
        self.taking_back = taking_back;
        self.taken_back = false;
        self.was_full = false;
    }

    /// Whether a full screen asked for at `now` is Wine's own, to be taken back: one that came since
    /// it mapped, before it showed held or shortly after it first did, or shortly after it lost its
    /// frame or the application ended its own, and once.
    fn exposed(&self, now: Instant) -> bool {
        let taking_back = match self.taking_back {
            TakingBack::Over => false,
            TakingBack::UntilHeld => true,
            TakingBack::Until(until) | TakingBack::Bare(until) | TakingBack::Ended(until) => {
                now < until
            }
        };
        self.mapped && taking_back && !self.was_full && !self.taken_back
    }

    /// Whether the full screen it is in at `now` is to be taken back.
    fn takes_back(&self, now: Instant) -> bool {
        self.wines && self.exposed(now)
    }

    /// The compositor held it as `held` tells at `now`, and has made `changes` to that since: a
    /// window the App profile floats when `floats`, and else a main one.
    fn seen(&mut self, held: Framing, changes: &[Change], floats: bool, now: Instant) {
        if self.taking_back == TakingBack::UntilHeld {
            // One the compositor floated of its own accord has its own size, and covers nothing.
            self.taking_back = if floats && !held.tiled {
                TakingBack::Over
            } else {
                TakingBack::Until(now + FRAMING)
            };
        }
        self.float_late = false;
        if !floats {
            self.framed = true;
            self.lost = false;
            self.given |= changes.contains(&Change::Frame);
        }
        self.taken_back |= changes.contains(&Change::OutOfFullScreen);
    }
}

/// Whether the event numbered `event` came after the display carried out the watch's request
/// numbered `request`: an event has the number of the last request of its client that the display had
/// carried out, of which it tells the low 16 bits.
fn came_after(event: u16, request: u64) -> bool {
    let low = (request & 0xffff) as u16;
    event.wrapping_sub(low) < 0x8000
}

/// Whether `WM_HINTS`, as their 32-bit values, ask for the iconic state (ICCCM: the flags, then
/// the input hint, then the initial state, which counts when the flags have `StateHint`). Wine
/// keeps a window's initial state iconic while the window is minimized.
fn hints_iconic(hints: &[u32]) -> bool {
    const STATE_HINT: u32 = 1 << 1;
    const ICONIC: u32 = 3;
    hints.first().is_some_and(|flags| flags & STATE_HINT != 0) && hints.get(2) == Some(&ICONIC)
}

/// Whether `WM_STATE`, as its 32-bit values, is the normal state, in which a window manager shows
/// a window (ICCCM: the state, then the icon window).
fn state_normal(state: &[u32]) -> bool {
    const NORMAL: u32 = 1;
    state.first() == Some(&NORMAL)
}

impl Watching {
    fn run(&mut self, stopping: &AtomicBool) {
        let began = decide::watch_record(self.decider.rules());
        self.write_record(&began);
        self.follow_those_there();
        self.hide_shadows_there();
        self.follow_managed_there();
        self.float_those_there();
        self.frame_those_there();
        self.zone_those_there();
        self.take_shapes_there();
        while !stopping.load(Ordering::SeqCst) {
            loop {
                match self.next_event() {
                    Ok(Some(event)) => self.handle(&event),
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            // Told as it changes, and while it does not ask and something of the Popups is hidden,
            // which then shows again.
            let hide = self.options.hide.load(Ordering::SeqCst);
            if hide != self.hide_told || (!hide && self.decider.hiding_popups()) {
                self.hide_told = hide;
                self.look(Look::Mode { hide });
            }
            self.look_at_frames_due();
            self.look_at_minimized_due();
            match x11::wait(&self.conn, &[], Some(TICK)) {
                Ok(Some(event)) => self.heard(event),
                Ok(None) => {}
                Err(_) => return,
            }
        }
    }

    /// The next event to handle, the display's in their order, once what cannot wait is done about
    /// each that came meanwhile.
    fn next_event(&mut self) -> Result<Option<Event>, ConnectionError> {
        while let Some(event) = self.conn.poll_for_event()? {
            self.heard(event);
        }
        Ok(self.waiting.pop_front())
    }

    /// An event the display sent: it waits for its turn, but for what cannot wait. Handling the
    /// events before it asks the display several things each, and Wine maps a Popup's Shadow window
    /// a millisecond or two after it made it, before a handful of others.
    fn heard(&mut self, event: Event) {
        match &event {
            Event::CreateNotify(ev)
                if self.options.no_focus
                    && ev.override_redirect
                    && ev.parent == self.root
                    && self.clients.knows(ev.window) =>
            {
                self.follow_known(ev.window);
            }
            // In the events' order, as a window made after it may be another program's.
            Event::DestroyNotify(ev) => self.clients.forget(ev.window),
            _ => {}
        }
        // Before Wine gives it a shape.
        if self.options.take_shapes
            && let Event::CreateNotify(ev) = &event
            && ev.parent == self.root
        {
            self.follow_shape(ev.window);
        }
        self.waiting.push_back(event);
    }

    fn handle(&mut self, event: &Event) {
        if self.options.frame.is_some() {
            self.frame_event(event);
        }
        // Before the duties below, which a window followed for both shares an event with.
        match event {
            Event::PropertyNotify(ev)
                if self.floating.contains_key(&ev.window)
                    && (ev.atom == self.pid || ev.atom == self.window_type) =>
            {
                self.float_if_ours(ev.window);
            }
            // A window that grows into the rule floats from its next map.
            Event::ConfigureNotify(ev) if ev.event == self.root => {
                self.float_resized(ev.window, (ev.width.into(), ev.height.into()));
            }
            // The window manager gives it back to the top level at the size it had there.
            Event::UnmapNotify(ev) if ev.event == ev.window => self.float_unmapped(ev.window),
            _ => {}
        }
        match event {
            Event::CreateNotify(ev) if ev.parent == self.root => {
                if self.options.no_focus
                    && ev.override_redirect
                    && !self.followed.contains_key(&ev.window)
                {
                    self.follow(ev.window);
                }
                if self.options.float && !ev.override_redirect {
                    self.follow_float(ev.window, (ev.width.into(), ev.height.into()));
                }
                if self.follows_managed() {
                    self.follow_managed(ev.window);
                    self.let_go_of_others(ev.window);
                }
            }
            Event::PropertyNotify(ev)
                if self.followed.contains_key(&ev.window)
                    && (ev.atom == self.pid || ev.atom == self.window_type) =>
            {
                self.types_told(ev.window, ev.atom);
                if self.managed.contains(&ev.window) && ev.atom == self.pid {
                    self.let_go_of_others(ev.window);
                }
            }
            Event::PropertyNotify(ev)
                if self.managed.contains(&ev.window) && ev.atom == self.pid =>
            {
                self.let_go_of_others(ev.window);
            }
            Event::PropertyNotify(ev)
                if self.awaiting.contains_key(&ev.window)
                    && (ev.atom == self.wm_state || ev.atom == self.net_wm_state) =>
            {
                self.look_at_managed(ev.window, false);
            }
            Event::EnterNotify(ev) if ev.event == self.root => {
                self.on_root = ev.child == x11rb::NONE;
            }
            Event::LeaveNotify(ev) if ev.event == self.root => self.on_root = false,
            Event::MapNotify(ev) if ev.event == self.root => {
                self.look_at_mapped(ev.window, ev.override_redirect);
            }
            // Heard from the window itself, wherever the window manager put it.
            Event::MapNotify(ev)
                if ev.event == ev.window
                    && !ev.override_redirect
                    && self.managed.contains(&ev.window) =>
            {
                self.mapped_managed(ev.window);
            }
            Event::ConfigureNotify(ev)
                if ev.event == self.root && self.decider.follows(ev.window) =>
            {
                self.look(Look::Configured {
                    window: ev.window,
                    override_redirect: ev.override_redirect,
                    width: u32::from(ev.width),
                    height: u32::from(ev.height),
                });
            }
            Event::UnmapNotify(ev) if ev.event == self.root || ev.event == ev.window => {
                self.closing.remove(&ev.window);
                self.awaiting.remove(&ev.window);
                self.settling.remove(&ev.window);
                if self.decider.follows(ev.window) {
                    self.look(Look::Unmapped { window: ev.window });
                }
            }
            Event::DestroyNotify(ev) => {
                if self.decider.follows(ev.window) {
                    self.look(Look::Destroyed { window: ev.window });
                }
                self.followed.remove(&ev.window);
                self.managed.remove(&ev.window);
                self.closing.remove(&ev.window);
                self.awaiting.remove(&ev.window);
                self.settling.remove(&ev.window);
                self.floating.remove(&ev.window);
            }
            _ => {}
        }
        if self.options.clear_attention
            && let Event::PropertyNotify(ev) = event
            && ev.atom == self.net_wm_state
            && self.managed.contains(&ev.window)
        {
            self.take_back_attention(ev.window);
        }
        if self.options.take_shapes {
            self.shape_event(event);
        }
        // Last: a window's float and frame must come before it maps, and its zones can wait.
        if self.options.zones.is_some() {
            self.zones_event(event);
        }
        if let Event::CreateNotify(ev) = event
            && !ev.override_redirect
            && (self.frames.contains_key(&ev.window) || self.managed.contains(&ev.window))
        {
            self.tell_missed_map(ev);
        }
    }

    /// Hears every event that came, and leaves them to wait: once the display answered a question,
    /// all that happened up to its answer is among them.
    fn hear_all(&mut self) {
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            self.heard(event);
        }
    }

    /// The window that `event` asks the window manager to show full screen, or no more, if any, and
    /// which: a client message to the root window, by which an application asks that for a window
    /// that is mapped (EWMH).
    fn full_screen_asked_for(&self, event: &Event) -> Option<(Window, bool)> {
        /// The actions that take a state away and that add it; the third toggles it.
        const REMOVE: u32 = 0;
        const ADD: u32 = 1;
        let Event::ClientMessage(ev) = event else {
            return None;
        };
        let [action, first, second, ..] = ev.data.as_data32();
        let asked = ev.type_ == self.net_wm_state
            && ev.format == 32
            && [first, second].contains(&self.full_screen);
        let full = match action {
            REMOVE => false,
            ADD => true,
            _ => !self.frames.get(&ev.window).is_some_and(|frame| frame.full),
        };
        asked.then_some((ev.window, full))
    }

    /// Whether an event that waits asks the window manager to show `window` full screen. Once the
    /// display or the compositor told that the window is full screen, this tells whether that came
    /// of a request the watch has yet to handle.
    fn full_screen_asked_since(&mut self, window: Window) -> bool {
        self.hear_all();
        self.waiting
            .iter()
            .any(|event| self.full_screen_asked_for(event) == Some((window, true)))
    }

    /// Puts the map of a managed window among the events that wait, when the window the event
    /// `made` tells of mapped before the watch listened to it: a watch that is behind would never
    /// hear of it. It goes where the window manager took the window, so that what the application did
    /// to the window until then comes first.
    fn tell_missed_map(&mut self, made: &CreateNotifyEvent) {
        let window = made.window;
        let mapped = self
            .conn
            .get_window_attributes(window)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|a| !a.override_redirect && a.map_state != MapState::UNMAPPED);
        if !mapped {
            return;
        }
        self.hear_all();
        // Its own map, not that of a window inside it.
        let heard = self.waiting.iter().any(|event| {
            matches!(event, Event::MapNotify(ev) if ev.event == window && ev.window == window)
        });
        if heard {
            return;
        }
        let taken = self.waiting.iter().position(|event| match event {
            Event::MapNotify(ev) => ev.window == window,
            Event::ReparentNotify(ev) => ev.window == window && ev.parent != self.root,
            _ => false,
        });
        self.waiting.insert(
            taken.map_or(self.waiting.len(), |at| at + 1),
            Event::MapNotify(MapNotifyEvent {
                response_type: MAP_NOTIFY_EVENT,
                // As of before any request about the window.
                sequence: made.sequence,
                event: window,
                window,
                override_redirect: false,
            }),
        );
    }

    /// Follows the override-redirect windows at the top level that are there as the watch begins,
    /// as when a Supervisor started again takes the Session over: the application made them before
    /// any watch followed them, or before one kept them from sway's focus.
    fn follow_those_there(&mut self) {
        if !self.options.no_focus {
            return;
        }
        let Some(tree) = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return;
        };
        // Every question first, then every answer: one round trip for all the windows.
        let asked: Vec<_> = tree
            .children
            .iter()
            .map(|child| (*child, self.conn.get_window_attributes(*child).ok()))
            .collect();
        let bypassing: Vec<Window> = asked
            .into_iter()
            .filter_map(|(child, attributes)| {
                let bypasses = attributes
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.override_redirect);
                bypasses.then_some(child)
            })
            .collect();
        for window in bypassing {
            self.follow(window);
        }
    }

    /// Hides the Shadow windows of the application's that show as the watch begins, as when a
    /// Supervisor started again takes the Session over, and follows its other override-redirect
    /// windows that show: each such window is a look of its own ([`Look::There`]).
    fn hide_shadows_there(&mut self) {
        if !self.decider.rules().hide_shadows {
            return;
        }
        let Some(tree) = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return;
        };
        // Every question first, then every answer: one round trip for all the windows.
        let asked: Vec<_> = tree
            .children
            .iter()
            .map(|child| (*child, self.conn.get_window_attributes(*child).ok()))
            .collect();
        let shown: Vec<Window> = asked
            .into_iter()
            .filter_map(|(child, attributes)| {
                let shown = attributes
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.override_redirect && a.map_state != MapState::UNMAPPED);
                shown.then_some(child)
            })
            .collect();
        for window in shown {
            let Some(facts) = self.facts(window) else {
                continue;
            };
            let seen = self.seen(window, &facts);
            self.look(Look::There { window, seen });
        }
    }

    /// Follows the properties of an override-redirect window, and keeps it from sway's focus when
    /// it is of the application's.
    fn follow(&mut self, window: Window) {
        self.followed.insert(window, Notification::Lacking);
        if self.listen(window) {
            self.keep_from_focus(window);
        } else {
            self.followed.remove(&window);
        }
    }

    /// Follows an override-redirect window a connection of the application's just made, and keeps
    /// it from sway's focus, with nothing asked of the display.
    fn follow_known(&mut self, window: Window) {
        self.followed.insert(window, Notification::Lacking);
        if self.listen(window) {
            self.clients.learn(window, || None);
            self.add_notification_type(window);
        } else {
            self.followed.remove(&window);
        }
    }

    /// Whether `window`, which names the process `pid`, is of the application's: at once when a
    /// window of the same connection was. Asked only of a window whose end the watch hears of:
    /// one at the top level that bypasses the window manager, or one it follows as managed.
    fn ours(&mut self, window: Window, pid: u32) -> bool {
        let ours = self.clients.knows(window) || (self.options.accept)(pid);
        if ours {
            self.clients.learn(window, || procs::image(pid));
        }
        ours
    }

    /// A property of a followed window's was set that tells whose it is, or its types. The first
    /// change of the types after the watch asked for its own is that one, as it listens to the
    /// window before it asks; at any other Wine may have set them anew, without it.
    fn types_told(&mut self, window: Window, atom: u32) {
        let known = self.clients.knows(window);
        match self.followed.get_mut(&window) {
            Some(stands @ Notification::Asked) if atom == self.window_type => {
                *stands = Notification::Held;
            }
            // Which process it is of makes no difference any more.
            Some(Notification::Asked | Notification::Held) if atom == self.pid && known => {}
            _ => self.keep_from_focus(window),
        }
    }

    /// Asks of `window` the events its duties need, as the sets it is in say: its properties
    /// while it is followed for any duty; its own map while it is followed as managed, framed or
    /// for zones, and its own end then and while it is kept from sway's focus, wherever it is put
    /// meanwhile; and what happens inside it while it has zones.
    fn listen(&self, window: Window) -> bool {
        let mut mask = EventMask::NO_EVENT;
        let zoning = self.zone_followed.contains(&window) || self.zoned.contains_key(&window);
        if self.followed.contains_key(&window)
            || self.managed.contains(&window)
            || self.floating.contains_key(&window)
            || self.frames.contains_key(&window)
            || zoning
        {
            mask |= EventMask::PROPERTY_CHANGE;
        }
        if self.followed.contains_key(&window)
            || self.managed.contains(&window)
            || self.frames.contains_key(&window)
            || zoning
        {
            mask |= EventMask::STRUCTURE_NOTIFY;
        }
        // What is made, shown and stacked inside a window with zones, which go back on top.
        if self.zoned.contains_key(&window) {
            mask |= EventMask::SUBSTRUCTURE_NOTIFY;
        }
        self.conn
            .change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(mask))
            .is_ok()
    }

    /// Adds the type sway does not focus to a followed window's types, when it is of the
    /// application's and its types lack it; stops following a window of another program.
    fn keep_from_focus(&mut self, window: Window) {
        let pid = self
            .conn
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok();
        let types = self
            .conn
            .get_property(false, window, self.window_type, AtomEnum::ATOM, 0, 32)
            .ok();
        let pid = pid
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next());
        let types: Vec<u32> = types
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        // A window that names no process yet may name one soon.
        let Some(pid) = pid else { return };
        if !self.ours(window, pid) {
            self.followed.remove(&window);
            let _ = self.listen(window);
            let _ = self.conn.flush();
            return;
        }
        // One the watch asked for, and that the display has not told of, counts from when it does.
        let asked = self.followed.get(&window) == Some(&Notification::Asked);
        if types.contains(&self.notification) && !asked {
            self.followed.insert(window, Notification::Held);
        } else {
            self.add_notification_type(window);
        }
    }

    /// Asks the display to add the type sway does not focus to the types of `window`, which the
    /// watch follows, unless it asked already and the display has not told that it did.
    fn add_notification_type(&mut self, window: Window) {
        if self.followed.insert(window, Notification::Asked) == Some(Notification::Asked) {
            return;
        }
        let _ = self.conn.change_property32(
            PropMode::APPEND,
            window,
            self.window_type,
            AtomEnum::ATOM,
            &[self.notification],
        );
        let _ = self.conn.flush();
    }

    /// Follows `window`, managed and of the size `size` at the top level, to have it float should
    /// the App profile float it.
    fn follow_float(&mut self, window: Window, size: (u32, u32)) {
        self.floating.insert(
            window,
            Floating {
                size,
                floats: false,
                typed: None,
            },
        );
        if self.listen(window) {
            self.float_if_ours(window);
        } else {
            self.floating.remove(&window);
        }
    }

    /// Adds the type sway and i3 float to a followed window's types, when it is of the
    /// application's, the App profile floats it and its types lack it; stops following a window
    /// of another program.
    fn float_if_ours(&mut self, window: Window) {
        let Some(facts) = self.facts(window) else {
            return;
        };
        // A window that names no process yet may name one soon.
        let Some(pid) = facts.pid else { return };
        if !(self.options.accept)(pid) {
            self.floating.remove(&window);
            let _ = self.listen(window);
            let _ = self.conn.flush();
            return;
        }
        let Some(floating) = self.floating.get_mut(&window) else {
            return;
        };
        let seen = WindowFacts {
            override_redirect: false,
            transient: facts.owner.is_some(),
            width: floating.size.0,
            height: floating.size.1,
            image: procs::image(pid),
        };
        floating.floats = self.options.profile.floats(&seen);
        if facts.types.contains(&self.utility) {
            floating.typed = floating.typed.or(Some(facts.asked));
        } else if floating.floats {
            let asked = self.conn.change_property32(
                PropMode::APPEND,
                window,
                self.window_type,
                AtomEnum::ATOM,
                &[self.utility],
            );
            floating.typed = asked.ok().map(|cookie| cookie.sequence_number());
            let _ = self.conn.flush();
        }
    }

    /// A window at the top level has the size `size` now: one the App profile did not float at its
    /// last size it may float now.
    fn float_resized(&mut self, window: Window, size: (u32, u32)) {
        let Some(floating) = self.floating.get_mut(&window) else {
            return;
        };
        if floating.size != size {
            floating.size = size;
            if !floating.floats {
                self.float_if_ours(window);
            }
        }
    }

    /// A window the watch follows to have it float unmapped: it goes back to the top level with the
    /// size its window manager gave it, which is the application's until it maps again.
    fn float_unmapped(&mut self, window: Window) {
        if !self.floating.contains_key(&window) {
            return;
        }
        let geometry = self
            .conn
            .get_geometry(window)
            .ok()
            .and_then(|c| c.reply().ok());
        if let Some(geometry) = geometry {
            self.float_resized(window, (geometry.width.into(), geometry.height.into()));
        }
    }

    /// Whether the App profile floats `window` and the compositor may have taken it, as it mapped
    /// with the event numbered `mapped`, before it had the type a compositor floats a window for:
    /// one that takes a window before the display maps it may have, whatever the event tells.
    fn floats_late(&self, window: Window, mapped: u16) -> bool {
        let Some(floating) = self.floating.get(&window).filter(|f| f.floats) else {
            return false;
        };
        let typed_as_it_mapped = floating
            .typed
            .is_some_and(|typed| came_after(mapped, typed));
        let takes_mapped = self
            .options
            .frame
            .as_ref()
            .is_some_and(Compositor::takes_mapped);
        !(typed_as_it_mapped && takes_mapped)
    }

    /// Follows the application's managed windows at the top level and those the window manager
    /// lists as its clients as the watch begins, as when a Supervisor started again takes the
    /// Session over: one the App profile floats has the type from its next map.
    fn float_those_there(&mut self) {
        if !self.options.float {
            return;
        }
        let tree = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok());
        let clients = self
            .conn
            .get_property(
                false,
                self.root,
                self.client_list,
                AtomEnum::WINDOW,
                0,
                4096,
            )
            .ok()
            .and_then(|c| c.reply().ok());
        let mut windows: Vec<Window> = tree.map(|t| t.children).unwrap_or_default();
        windows.extend(
            clients
                .and_then(|r| Some(r.value32()?.collect::<Vec<_>>()))
                .unwrap_or_default(),
        );
        windows.sort_unstable();
        windows.dedup();
        for window in windows {
            let managed = self
                .conn
                .get_window_attributes(window)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| !a.override_redirect);
            if !managed {
                continue;
            }
            let Some(facts) = self.facts(window) else {
                continue;
            };
            if facts.pid.is_some_and(|pid| (self.options.accept)(pid)) {
                self.follow_float(window, (facts.width, facts.height));
            }
        }
    }

    /// What the frame duty makes of `event`: a managed window made at the top level is followed,
    /// framed as it maps and when Wine sets its motif hints anew, and a full screen it turns to as
    /// it maps is taken back.
    fn frame_event(&mut self, event: &Event) {
        match event {
            Event::CreateNotify(ev) if ev.parent == self.root && !ev.override_redirect => {
                self.frames.insert(ev.window, Frame::default());
                if !self.listen(ev.window) {
                    self.frames.remove(&ev.window);
                }
            }
            // Heard from the window itself, wherever the window manager put it.
            Event::MapNotify(ev)
                if ev.event == ev.window && self.frames.contains_key(&ev.window) =>
            {
                self.frame_mapped(ev.window, ev.sequence);
            }
            Event::UnmapNotify(ev) if ev.event == ev.window => {
                if let Some(frame) = self.frames.get_mut(&ev.window) {
                    *frame = Frame {
                        size: frame.size,
                        ..Frame::default()
                    };
                }
            }
            // The compositor took it, or resized it as it took its frame away: looked at while it
            // has none, and until the look after Wine set its motif hints anew, as one before i3
            // read them would see the frame i3 is about to take away.
            Event::ConfigureNotify(ev) if ev.event == ev.window => {
                let Some(frame) = self.frames.get_mut(&ev.window) else {
                    return;
                };
                frame.resized((ev.width.into(), ev.height.into()), Instant::now());
                if frame.mapped && (!frame.framed || frame.look_at.is_some()) {
                    self.look_at_frame(ev.window);
                }
            }
            Event::PropertyNotify(ev) if ev.atom == self.motif => {
                self.hints_set(ev.window);
            }
            Event::PropertyNotify(ev) if ev.atom == self.net_wm_state => {
                self.full_screen_changed(ev.window);
            }
            Event::ClientMessage(_) => {
                if let Some((window, full)) = self.full_screen_asked_for(event) {
                    self.full_screen_asked(window, full);
                }
            }
            Event::DestroyNotify(ev) => {
                self.frames.remove(&ev.window);
            }
            _ => {}
        }
    }

    /// Wine set the motif hints of a window it keeps framed anew. i3 takes the frame of a window
    /// from them anew, which for a window the watch framed is none: the watch frames it again at
    /// once, which comes too early when i3 has not read them yet, and looks again as the
    /// compositor resizes it, or a while after.
    fn hints_set(&mut self, window: Window) {
        let Some(frame) = self.frames.get_mut(&window).filter(|f| f.mapped) else {
            return;
        };
        let now = Instant::now();
        frame.hinted(now);
        if frame.given {
            let _ = self.change(window, &[Change::Frame], now);
        }
    }

    /// A window it keeps framed mapped, as the event numbered `sequence` tells: one of another
    /// program's is let go; the application's is framed, or has the compositor float it, and
    /// whether it is full screen as it maps is noted.
    fn frame_mapped(&mut self, window: Window, sequence: u16) {
        let ours = self
            .facts(window)
            .and_then(|facts| facts.pid)
            .is_some_and(|pid| (self.options.accept)(pid));
        if !ours {
            self.frames.remove(&window);
            let _ = self.listen(window);
            let _ = self.conn.flush();
            return;
        }
        // One asked for since the map, as Wine asks some milliseconds after it, is not of the map.
        let was_full = self.is_full_screen(window) && !self.full_screen_asked_since(window);
        let floats = self.floats(window);
        let float_late = self.floats_late(window, sequence);
        if let Some(frame) = self.frames.get_mut(&window) {
            *frame = Frame {
                size: frame.size,
                float_late,
                ..Frame::mapped(was_full)
            };
            // Floated in time, at its own size, it covers nothing.
            if floats && !float_late {
                frame.taking_back = TakingBack::Over;
            }
        }
        self.look_at_frame(window);
    }

    /// The window manager was asked to show a window it keeps framed full screen, or no more.
    fn full_screen_asked(&mut self, window: Window, full: bool) {
        let Some(frame) = self.frames.get_mut(&window).filter(|frame| frame.mapped) else {
            return;
        };
        frame.asked(full, Instant::now());
        // It may be so already: the watch would not hear of that again, had it come before the watch
        // listened to the window.
        if full && self.is_full_screen(window) {
            self.full_screen_changed(window);
        }
    }

    /// A window it keeps framed may have turned full screen, or ended that: Wine's own full screen
    /// is taken back.
    fn full_screen_changed(&mut self, window: Window) {
        // Not before it maps, as the float duty races the window manager then: its map tells.
        if !self.frames.get(&window).is_some_and(|frame| frame.mapped) {
            return;
        }
        let full = self.is_full_screen(window);
        // The display tells how it is now: a full screen asked for since is told of in its own place
        // among the events.
        if full && self.full_screen_asked_since(window) {
            return;
        }
        let now = Instant::now();
        let Some(frame) = self.frames.get_mut(&window) else {
            return;
        };
        frame.turned(full, now);
        if full && frame.takes_back(now) {
            self.look_at_frame(window);
        }
    }

    /// Whether the App profile floats `window`, by the size the application gave it and not one a
    /// compositor that tiled it gave it.
    fn floats(&self, window: Window) -> bool {
        self.floating.get(&window).is_some_and(|f| f.floats)
    }

    /// Whether `window`, a managed window of the application's, is a main window as the App profile
    /// tells: owned by no window and not thin, which the compositor tiles and which may cover its
    /// output. A dialog floats, as a call's window the profile floats does, and a Shadow window,
    /// even one Wine has the window manager manage, is no business of the frame duty's.
    fn is_main(&self, window: Window) -> bool {
        if self.floats(window) {
            return false;
        }
        let Some(facts) = self.facts(window) else {
            return false;
        };
        let seen = WindowFacts {
            override_redirect: false,
            transient: facts.owner.is_some(),
            width: facts.width,
            height: facts.height,
            image: facts.pid.and_then(procs::image),
        };
        self.options.profile.classify(&seen) == WindowClass::Main
    }

    /// Whether the window manager shows `window` full screen, by its `_NET_WM_STATE`.
    fn is_full_screen(&self, window: Window) -> bool {
        self.conn
            .get_property(false, window, self.net_wm_state, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.any(|atom| atom == self.full_screen)))
            .unwrap_or(false)
    }

    /// Asks the compositor how it holds `window`, a mapped window it keeps framed, and has it change
    /// that: Wine's own full screen is taken back, a main window it shows without a frame gets one,
    /// and one the App profile floats and the compositor may have taken for a window to tile
    /// floats, once a map, as its user may tile it after. A window the compositor does not hold yet
    /// is looked at again as the compositor resizes it, and a few times a while apart; one it did
    /// not answer about, once it is asked again.
    fn look_at_frame(&mut self, window: Window) {
        let now = Instant::now();
        let Some(frame) = self.frames.get(&window).filter(|frame| frame.mapped) else {
            return;
        };
        let floats = self.floats(window);
        let wanted = if floats {
            frame.float_late || frame.takes_back(now)
        } else {
            self.is_main(window)
        };
        if !wanted {
            return;
        }
        let held = match self.framing(window, now) {
            Ok(Some(held)) => held,
            Ok(None) => {
                if let Some(frame) = self.frames.get_mut(&window)
                    && frame.missed < FRAME_LOOKS
                {
                    frame.missed += 1;
                    frame.look_at = Some(now + REFRAME);
                }
                return;
            }
            Err(until) => return self.look_again(window, until),
        };
        // Also one the watch has yet to hear Wine ask for.
        let asked = held.full_screen && self.full_screen_asked_since(window);
        let Some(frame) = self.frames.get_mut(&window) else {
            return;
        };
        frame.wines |= asked && frame.exposed(now);
        // Out of full screen first: sway gives a window that floated in full screen the size it had
        // tiled as it leaves that.
        let changes: Vec<Change> = [
            (
                Change::OutOfFullScreen,
                held.full_screen && frame.takes_back(now),
            ),
            (Change::Float, frame.float_late && held.tiled),
            // A frame of the compositor's own, such as sway's title bar, stays.
            (Change::Frame, !floats && !held.framed),
        ]
        .into_iter()
        .filter_map(|(change, asked)| asked.then_some(change))
        .collect();
        match self.change(window, &changes, now) {
            Ok(()) => {
                if let Some(frame) = self.frames.get_mut(&window) {
                    frame.seen(held, &changes, floats, now);
                }
            }
            Err(until) => self.look_again(window, until),
        }
    }

    /// How the compositor holds `window`, as it answers at `now`; until when it is asked nothing,
    /// when it did not answer, or did not a while ago.
    fn framing(&mut self, window: Window, now: Instant) -> Result<Option<Framing>, Instant> {
        self.ask_compositor(now, |compositor| compositor.framing(window))
    }

    /// Has the compositor make `changes` to how it holds `window`; as [`Self::framing`] otherwise.
    fn change(&mut self, window: Window, changes: &[Change], now: Instant) -> Result<(), Instant> {
        self.ask_compositor(now, |compositor| compositor.change(window, changes))
    }

    /// Asks the compositor something about a window's frame, unless it did not answer such a
    /// question within [`FRAME_QUIET`] before `now`; until when it is asked nothing then.
    fn ask_compositor<T>(
        &mut self,
        now: Instant,
        ask: impl FnOnce(&Compositor) -> Result<T, String>,
    ) -> Result<T, Instant> {
        if let Some(until) = self.frame_quiet.filter(|until| now < *until) {
            return Err(until);
        }
        let until = now + FRAME_QUIET;
        let compositor = self.options.frame.as_ref().ok_or(until)?;
        ask(compositor).map_err(|_| *self.frame_quiet.insert(until))
    }

    /// Looks at `window` again at `until`.
    fn look_again(&mut self, window: Window, until: Instant) {
        if let Some(frame) = self.frames.get_mut(&window) {
            frame.look_at = Some(until);
        }
    }

    /// Looks at the frames of the windows whose next look is due ([`Frame::look_at`]).
    fn look_at_frames_due(&mut self) {
        let now = Instant::now();
        let due: Vec<Window> = self
            .frames
            .iter()
            .filter(|(_, frame)| frame.look_at.is_some_and(|at| at <= now))
            .map(|(window, _)| *window)
            .collect();
        for window in due {
            if let Some(frame) = self.frames.get_mut(&window) {
                frame.look_at = None;
            }
            self.look_at_frame(window);
            self.hold_to_tile(window);
        }
    }

    /// Has the display tell `window`, a main window, the size the compositor tiled it at, when it
    /// told another one last. As a full screen ends Wine asks for the size its application wants,
    /// and sway answers with the one it still shows, the whole output's, when it is not done with
    /// the change, and tells the tile's no more. Wine would take the window for one that covers its
    /// monitor, and ask for full screen again with the next change of its. The window manager
    /// answers whoever asks for a size, with the one it holds a tiled window at.
    fn hold_to_tile(&mut self, window: Window) {
        let now = Instant::now();
        let looked_for = |frame: &Frame| frame.mapped && frame.framed && frame.missed < FRAME_LOOKS;
        if !self.frames.get(&window).is_some_and(looked_for) {
            return;
        }
        let Ok(Some(held)) = self.framing(window, now) else {
            return;
        };
        let Some(size) = held.size.filter(|_| held.tiled && !held.full_screen) else {
            return;
        };
        let Some(frame) = self.frames.get_mut(&window).filter(|f| f.size != size) else {
            return;
        };
        frame.missed += 1;
        frame.look_at = Some(now + REFRAME);
        let size = ConfigureWindowAux::new().width(size.0).height(size.1);
        let _ = self.conn.configure_window(window, &size);
        let _ = self.conn.flush();
    }

    /// Follows the application's managed windows at the top level and those the window manager
    /// lists as its clients as the watch begins, as when a Supervisor started again takes the
    /// Session over: one that is mapped is framed, and left in full screen if it is.
    fn frame_those_there(&mut self) {
        if self.options.frame.is_none() {
            return;
        }
        for window in self.windows_there() {
            let attributes = self
                .conn
                .get_window_attributes(window)
                .ok()
                .and_then(|c| c.reply().ok());
            let Some(attributes) = attributes.filter(|a| !a.override_redirect) else {
                continue;
            };
            let Some(facts) = self.facts(window) else {
                continue;
            };
            if !facts.pid.is_some_and(|pid| (self.options.accept)(pid)) {
                continue;
            }
            let mut frame = Frame::default();
            if attributes.map_state != MapState::UNMAPPED {
                frame = Frame::mapped(self.is_full_screen(window));
                // Its type floats it, or its user had it tile: no business of the watch's.
                if self.floats(window) {
                    frame.taking_back = TakingBack::Over;
                }
            }
            let size = (facts.width, facts.height);
            self.frames.insert(window, Frame { size, ..frame });
            if !self.listen(window) {
                self.frames.remove(&window);
                continue;
            }
            self.look_at_frame(window);
        }
    }

    /// What the zones duty makes of `event`: a managed window made at the top level is
    /// followed; one of the application's that draws its own frame and resizes gets Resize zones
    /// as it maps or as Wine sets its motif hints anew, and loses them when it no longer does; they
    /// show while its state lets it be resized, keep their places as it is resized, and go back on
    /// top when something is made, shown or stacked anew inside it; a drag from a zone asks the
    /// window manager to resize the window, once the pointer moves with the button down.
    fn zones_event(&mut self, event: &Event) {
        match event {
            Event::CreateNotify(ev) if ev.parent == self.root && !ev.override_redirect => {
                self.follow_zones(ev.window);
            }
            // Heard from the window itself, wherever the window manager put it.
            Event::MapNotify(ev)
                if ev.event == ev.window && self.zone_followed.contains(&ev.window) =>
            {
                self.zone_if_ours(ev.window);
            }
            Event::PropertyNotify(ev)
                if self.zone_followed.contains(&ev.window)
                    && (ev.atom == self.pid || ev.atom == self.motif) =>
            {
                self.zone_if_ours(ev.window);
            }
            Event::PropertyNotify(ev)
                if ev.atom == self.net_wm_state && self.zoned.contains_key(&ev.window) =>
            {
                self.show_zones(ev.window);
            }
            Event::ConfigureNotify(ev)
                if ev.event == ev.window && self.zoned.contains_key(&ev.window) =>
            {
                self.place_zones(ev.window, (ev.width, ev.height));
            }
            // Kept until the pointer moves with the button down: a tap, whose press and release come
            // at once, asks for no resize, which sway would begin after the release.
            Event::ButtonPress(ev) if self.zone_of.contains_key(&ev.event) => {
                self.zone_press = Some(*ev);
            }
            Event::MotionNotify(ev) if self.zone_of.contains_key(&ev.event) => {
                if let Some(press) = self.zone_press.take() {
                    self.resize_from(&press, ev.time);
                }
            }
            Event::ButtonRelease(ev) if self.zone_of.contains_key(&ev.event) => {
                self.zone_press = None;
            }
            // Something of the application's made, shown or stacked anew inside a window with
            // zones, as Wine's window for drawing with OpenGL may be: the zones go back on top.
            Event::CreateNotify(ev)
                if self.zoned.contains_key(&ev.parent)
                    && !self.zone_of.contains_key(&ev.window) =>
            {
                self.raise_zones(ev.parent);
            }
            Event::MapNotify(ev)
                if ev.event != ev.window
                    && self.zoned.contains_key(&ev.event)
                    && !self.zone_of.contains_key(&ev.window) =>
            {
                self.raise_zones(ev.event);
            }
            Event::ConfigureNotify(ev)
                if ev.event != ev.window
                    && self.zoned.contains_key(&ev.event)
                    && !self.zone_of.contains_key(&ev.window) =>
            {
                self.raise_zones(ev.event);
            }
            // The window's zones go with it.
            Event::DestroyNotify(ev) => {
                self.zone_followed.remove(&ev.window);
                self.zone_of.remove(&ev.window);
                if let Some(zoned) = self.zoned.remove(&ev.window) {
                    for (zone, _) in zoned.zones {
                        self.zone_of.remove(&zone);
                    }
                }
            }
            _ => {}
        }
    }

    /// Follows `window`, made at the top level and managed, to give it zones should it be of the
    /// application's and draw its own frame.
    fn follow_zones(&mut self, window: Window) {
        self.zone_followed.insert(window);
        if self.listen(window) {
            self.zone_if_ours(window);
        } else {
            self.zone_followed.remove(&window);
        }
    }

    /// Gives a followed window zones when it is of the application's, its motif hints ask for no
    /// decorations and let it be resized, and it is no main window the watch has the compositor
    /// frame, whose frame resizes it; takes them away when that no longer holds; stops following a
    /// window of another program.
    fn zone_if_ours(&mut self, window: Window) {
        // Both questions first, then both answers: one round trip.
        let pid = self
            .conn
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok();
        let hints = self
            .conn
            .get_property(false, window, self.motif, AtomEnum::ANY, 0, 5)
            .ok();
        let pid = pid
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next());
        let hints: Vec<u32> = hints
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        // A window that names no process yet may name one soon.
        let Some(pid) = pid else { return };
        if !(self.options.accept)(pid) {
            self.zone_followed.remove(&window);
            let _ = self.listen(window);
            let _ = self.conn.flush();
            return;
        }
        let framed = self.options.frame.is_some() && self.is_main(window);
        if zones::frameless_resizable(&hints) && !framed {
            if !self.zoned.contains_key(&window) {
                self.make_zones(window);
            }
        } else if let Some(zoned) = self.zoned.remove(&window) {
            for (zone, _) in zoned.zones {
                self.zone_of.remove(&zone);
                let _ = self.conn.destroy_window(zone);
            }
            let _ = self.listen(window);
            let _ = self.conn.flush();
        }
    }

    /// Lays the zones inside `window`'s edges, each with the cursor of its side and a grab of the
    /// first button, then shows them as the window's state lets it be resized.
    fn make_zones(&mut self, window: Window) {
        let Some(zoning) = self.options.zones else {
            return;
        };
        let Some(geometry) = self
            .conn
            .get_geometry(window)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return;
        };
        let cursors = self.cursors();
        let mut made = Vec::new();
        for zone in zones::layout(geometry.width, geometry.height, zoning) {
            let Ok(id) = self.conn.generate_id() else {
                break;
            };
            let aux = CreateWindowAux::new()
                .win_gravity(zone.gravity)
                .cursor(cursors.get(&zone.edge).copied().unwrap_or(x11rb::NONE));
            let created = self.conn.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                id,
                window,
                zone.x,
                zone.y,
                zone.width,
                zone.height,
                0,
                XClass::INPUT_ONLY,
                x11rb::COPY_FROM_PARENT,
                &aux,
            );
            if created.is_err() {
                break;
            }
            // The first button alone, whatever the modifiers: every other button and the wheel,
            // which no client asks of the zone, reach the window beneath. A window manager's grab
            // on its frame comes first, and lets the press go on to the zone.
            let _ = self.conn.grab_button(
                false,
                id,
                EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::BUTTON_MOTION,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
                x11rb::NONE,
                x11rb::NONE,
                ButtonIndex::M1,
                ModMask::ANY,
            );
            made.push((id, zone.edge));
        }
        for (zone, edge) in &made {
            self.zone_of.insert(*zone, (window, *edge));
        }
        self.zoned.insert(
            window,
            Zoned {
                zones: made,
                shown: false,
                size: (geometry.width, geometry.height),
            },
        );
        let _ = self.listen(window);
        self.show_zones(window);
    }

    /// The cursor of each side, from the display's cursor theme, or the X cursor font when it has
    /// none; loaded once, and named as the theme names it, as libXcursor names a cursor it loads,
    /// so that a client that asks XFixes for the cursor under the pointer can tell which it is. A
    /// cursor that cannot be loaded leaves the zone with the window's own.
    fn cursors(&mut self) -> HashMap<zones::Edge, Cursor> {
        if let Some(cursors) = &self.cursors {
            return cursors.clone();
        }
        let mut cursors = HashMap::new();
        // XFixes takes no request of a client that has not said which version it speaks.
        let named = self
            .conn
            .xfixes_query_version(5, 0)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some();
        let handle = x11rb::resource_manager::new_from_default(&self.conn)
            .ok()
            .and_then(|database| {
                x11rb::cursor::Handle::new(&self.conn, self.screen, &database)
                    .ok()?
                    .reply()
                    .ok()
            });
        if let Some(handle) = handle {
            for edge in zones::Edge::ALL {
                let Ok(cursor) = handle.load_cursor(&self.conn, edge.cursor()) else {
                    continue;
                };
                if cursor == x11rb::NONE {
                    continue;
                }
                if named {
                    let _ = self
                        .conn
                        .xfixes_set_cursor_name(cursor, edge.cursor().as_bytes());
                }
                cursors.insert(edge, cursor);
            }
        }
        self.cursors = Some(cursors.clone());
        cursors
    }

    /// Maps `window`'s zones when its state lets it be resized, and unmaps them when it does not:
    /// while it is full screen or maximized both ways.
    fn show_zones(&mut self, window: Window) {
        let state: Vec<u32> = self
            .conn
            .get_property(false, window, self.net_wm_state, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        let state = zones::State {
            full_screen: state.contains(&self.full_screen),
            maximized_vertically: state.contains(&self.maximized_vertically),
            maximized_horizontally: state.contains(&self.maximized_horizontally),
        };
        let show = state.shows_zones();
        let Some(zoned) = self.zoned.get_mut(&window) else {
            return;
        };
        if zoned.shown == show {
            return;
        }
        zoned.shown = show;
        for (zone, _) in &zoned.zones {
            let _ = if show {
                self.conn.map_window(*zone)
            } else {
                self.conn.unmap_window(*zone)
            };
        }
        if show {
            self.raise_zones(window);
        }
        let _ = self.conn.flush();
    }

    /// Places `window`'s zones for its new size, where window gravity has already kept them at
    /// their sides but for a window that was smaller than its zones.
    fn place_zones(&mut self, window: Window, size: (u16, u16)) {
        let Some(zoning) = self.options.zones else {
            return;
        };
        let Some(zoned) = self.zoned.get_mut(&window) else {
            return;
        };
        if zoned.size == size {
            return;
        }
        zoned.size = size;
        for ((zone, _), place) in zoned
            .zones
            .iter()
            .zip(zones::layout(size.0, size.1, zoning))
        {
            let _ = self.conn.configure_window(
                *zone,
                &ConfigureWindowAux::new()
                    .x(i32::from(place.x))
                    .y(i32::from(place.y))
                    .width(u32::from(place.width))
                    .height(u32::from(place.height)),
            );
        }
        let _ = self.conn.flush();
    }

    /// Stacks `window`'s zones above everything else inside it, in their order.
    fn raise_zones(&self, window: Window) {
        let Some(zoned) = self.zoned.get(&window) else {
            return;
        };
        for (zone, _) in &zoned.zones {
            let _ = self.conn.configure_window(
                *zone,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
        }
        let _ = self.conn.flush();
    }

    /// A drag from a zone, the pointer moved at `time` with the button down since `press`: lets
    /// the pointer go and asks the window manager to resize the zone's window from its side, from
    /// where the press was, by the button pressed (EWMH `_NET_WM_MOVERESIZE`, from an application,
    /// as its last value says).
    fn resize_from(&self, press: &ButtonPressEvent, time: u32) {
        let Some(&(window, edge)) = self.zone_of.get(&press.event) else {
            return;
        };
        let _ = self.conn.ungrab_pointer(time);
        let root_x = u32::from_ne_bytes(i32::from(press.root_x).to_ne_bytes());
        let root_y = u32::from_ne_bytes(i32::from(press.root_y).to_ne_bytes());
        let message = ClientMessageEvent::new(
            32,
            window,
            self.moveresize,
            [root_x, root_y, edge.direction(), u32::from(press.detail), 1],
        );
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            message,
        );
        let _ = self.conn.flush();
    }

    /// Loads the zones' cursors, then follows the application's managed windows that are there as
    /// the watch begins, as when a Supervisor started again takes the Session over, and gives zones
    /// to those that draw their own frame: those at the top level, and those the window manager
    /// lists as its clients, which may sit in its frames.
    fn zone_those_there(&mut self) {
        if self.options.zones.is_none() {
            return;
        }
        // The cursors now, which reading the cursor theme makes slow, rather than as the first
        // window that wants zones is made, while other duties wait on its events.
        self.cursors();
        for window in self.windows_there() {
            let managed = self
                .conn
                .get_window_attributes(window)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| !a.override_redirect);
            let ours = managed
                && self
                    .facts(window)
                    .and_then(|facts| facts.pid)
                    .is_some_and(|pid| (self.options.accept)(pid));
            if ours {
                self.follow_zones(window);
            }
        }
    }

    /// The windows at the top level and those the window manager lists as its clients, which
    /// may sit in its frames.
    fn windows_there(&self) -> Vec<Window> {
        let tree = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok());
        let clients = self
            .conn
            .get_property(
                false,
                self.root,
                self.client_list,
                AtomEnum::WINDOW,
                0,
                4096,
            )
            .ok()
            .and_then(|c| c.reply().ok());
        let mut windows: Vec<Window> = tree.map(|t| t.children).unwrap_or_default();
        windows.extend(
            clients
                .and_then(|r| Some(r.value32()?.collect::<Vec<_>>()))
                .unwrap_or_default(),
        );
        windows.sort_unstable();
        windows.dedup();
        windows
    }

    /// Follows `window`, made at the top level, as a window the window manager may manage: its own
    /// map, wherever the window manager puts it, and the properties that tell whether it is
    /// minimized and shown.
    fn follow_managed(&mut self, window: Window) {
        self.managed.insert(window);
        if !self.listen(window) {
            self.managed.remove(&window);
        }
    }

    /// Follows the application's windows that are there as the watch begins, as when a Supervisor
    /// started again takes the Session over: those at the top level, which a window manager does
    /// not manage while they are hidden, and those it lists as its clients, which may sit in its
    /// frames. One that mapped minimized and shows is asked to close at once.
    fn follow_managed_there(&mut self) {
        if !self.follows_managed() {
            return;
        }
        let tree = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok());
        let clients = self
            .conn
            .get_property(
                false,
                self.root,
                self.client_list,
                AtomEnum::WINDOW,
                0,
                4096,
            )
            .ok()
            .and_then(|c| c.reply().ok());
        let mut windows: Vec<Window> = tree.map(|t| t.children).unwrap_or_default();
        windows.extend(
            clients
                .and_then(|r| Some(r.value32()?.collect::<Vec<_>>()))
                .unwrap_or_default(),
        );
        windows.sort_unstable();
        windows.dedup();
        for window in windows {
            let ours = self
                .managed_facts(window)
                .and_then(|seen| seen.pid)
                .is_some_and(|pid| (self.options.accept)(pid));
            if ours {
                self.follow_managed(window);
                self.mapped_managed(window);
                if self.options.clear_attention {
                    self.take_back_attention(window);
                }
            }
        }
    }

    /// Lets go of `window`, a window it follows as managed, once the window names another program,
    /// which is asked as it is made and as it names one: of a connection known to be the
    /// application's there is nothing to ask.
    fn let_go_of_others(&mut self, window: Window) {
        if !self.clients.knows(window) {
            let _ = self.ours_managed(window);
        }
    }

    /// The facts of `window`, a window it follows as managed, when it is of the application's;
    /// `None` while it names no process, and when it is gone. A window of another program is let
    /// go.
    fn ours_managed(&mut self, window: Window) -> Option<ManagedFacts> {
        let seen = self.managed_facts(window)?;
        // A window that names no process yet may name one soon.
        let pid = seen.pid?;
        if self.ours(window, pid) {
            return Some(seen);
        }
        self.managed.remove(&window);
        self.awaiting.remove(&window);
        let _ = self.listen(window);
        let _ = self.conn.flush();
        None
    }

    /// A window it follows as managed mapped: looked at anew.
    fn mapped_managed(&mut self, window: Window) {
        self.awaiting.remove(&window);
        self.settling.remove(&window);
        self.look_at_managed(window, true);
    }

    /// Looks at a window it follows as managed, as it maps (`mapped`), or as its window manager
    /// changes the state it keeps it in after it mapped minimized. A main window of the
    /// application's that is minimized, as Wine maps a window the application shows minimized,
    /// and that the window manager keeps in the normal state, which shows it, is asked to close, as
    /// the Tray bridge hides the application; once while it stays mapped. On sway and i3 that is
    /// at once, and a window whose state is not set yet is looked at again when it is. A window
    /// manager that minimizes windows, which says so of each (`_NET_WM_STATE_HIDDEN`), has
    /// [`SHOWN_FOR`] first, as GNOME's reports the normal state for a moment as it minimizes a
    /// window, and the window is looked at again then; it is looked at as its state changes for
    /// [`MAPPED_FOR`] after the map, since GNOME's minimizes a window first and shows it after. A
    /// window minimized while it shows is never looked at here: i3 and sway refuse that, and Wine
    /// takes the window back; a window manager that minimizes windows minimizes it, and a window
    /// the user shows from its dock later is the user's.
    fn look_at_managed(&mut self, window: Window, mapped: bool) {
        if self.options.hide_minimized == HideMinimized::Off || self.closing.contains(&window) {
            return;
        }
        if !mapped
            && self
                .awaiting
                .get(&window)
                .copied()
                .flatten()
                .is_some_and(|until| until <= Instant::now())
        {
            self.awaiting.remove(&window);
            return;
        }
        let Some(seen) = self.ours_managed(window) else {
            return;
        };
        let main = self.options.profile.classify(&seen.facts) == WindowClass::Main;
        if !(seen.mapped && seen.minimized && main) {
            self.awaiting.remove(&window);
            self.settling.remove(&window);
            return;
        }
        let settled = self.options.hide_minimized == HideMinimized::Settled;
        if mapped {
            let until = settled.then(|| Instant::now() + MAPPED_FOR);
            self.awaiting.insert(window, until);
        }
        if !self.minimized_and_shown(&seen) {
            self.settling.remove(&window);
            return;
        }
        if settled {
            self.settling
                .entry(window)
                .or_insert_with(|| Instant::now() + SHOWN_FOR);
            return;
        }
        self.close_minimized(window);
    }

    /// Whether it follows the windows a window manager may manage: for the minimized windows it
    /// hides, or for the attention it takes back.
    fn follows_managed(&self) -> bool {
        self.options.hide_minimized != HideMinimized::Off || self.options.clear_attention
    }

    /// Takes back the attention `window`, a window of the application's, asks for, when the window
    /// manager says it does (`_NET_WM_STATE_DEMANDS_ATTENTION`): asks the window manager to remove
    /// the state, as a pager may (EWMH). GNOME Shell then takes its banner away.
    fn take_back_attention(&mut self, window: Window) {
        if self.ours_managed(window).is_none() {
            return;
        }
        let states: Vec<u32> = self
            .conn
            .get_property(false, window, self.net_wm_state, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        if !states.contains(&self.demands_attention) {
            return;
        }
        // `_NET_WM_STATE_REMOVE`, the state, no second one, and a pager as the source.
        const REMOVE: u32 = 0;
        const PAGER: u32 = 2;
        let request = ClientMessageEvent::new(
            32,
            window,
            self.net_wm_state,
            [REMOVE, self.demands_attention, 0, PAGER, 0],
        );
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            request,
        );
        let _ = self.conn.flush();
    }

    /// Whether `seen` is a main window of the application's that the application minimized and
    /// that the window manager shows: mapped, with `WM_HINTS` that ask for the iconic state, in the
    /// normal state, and, where the window manager minimizes windows, not hidden.
    fn minimized_and_shown(&self, seen: &ManagedFacts) -> bool {
        let main = self.options.profile.classify(&seen.facts) == WindowClass::Main;
        let hidden = self.options.hide_minimized == HideMinimized::Settled && seen.hidden;
        main && seen.mapped && seen.minimized && seen.normal && !hidden
    }

    /// Asks `window`, a main window of the application's that the application minimized and the
    /// window manager shows, to close, as the Tray bridge hides the application.
    fn close_minimized(&mut self, window: Window) {
        self.awaiting.remove(&window);
        self.settling.remove(&window);
        let request = crate::x11::close_request(self.protocols, self.delete, window);
        let _ = self
            .conn
            .send_event(false, window, EventMask::NO_EVENT, request);
        let _ = self.conn.flush();
        self.closing.insert(window);
    }

    /// Looks again at each window the watch gave [`SHOWN_FOR`] whose time is up: one that still is
    /// a main window the application minimized and the window manager shows is asked to close.
    fn look_at_minimized_due(&mut self) {
        let now = Instant::now();
        self.awaiting
            .retain(|_, until| until.is_none_or(|until| until > now));
        if self.settling.is_empty() {
            return;
        }
        let due: Vec<Window> = self
            .settling
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(window, _)| *window)
            .collect();
        for window in due {
            self.settling.remove(&window);
            if self.closing.contains(&window) {
                continue;
            }
            let shown = self
                .ours_managed(window)
                .is_some_and(|seen| self.minimized_and_shown(&seen));
            if shown {
                self.close_minimized(window);
            }
        }
    }

    /// What the watch reads of `window` to tell whether it is minimized and shown, asked in one
    /// round trip; `None` when it is gone.
    fn managed_facts(&self, window: Window) -> Option<ManagedFacts> {
        let property = |name: u32, length: u32| {
            self.conn
                .get_property(false, window, name, AtomEnum::ANY, 0, length)
                .ok()
        };
        let attributes = self.conn.get_window_attributes(window).ok()?;
        let geometry = self.conn.get_geometry(window).ok()?;
        let pid = property(self.pid, 1)?;
        let owner = property(u32::from(AtomEnum::WM_TRANSIENT_FOR), 1)?;
        let hints = property(u32::from(AtomEnum::WM_HINTS), 9)?;
        let state = property(self.wm_state, 2)?;
        let net_state = property(self.net_wm_state, 32)?;
        let attributes = attributes.reply().ok()?;
        let geometry = geometry.reply().ok()?;
        let values = |reply: Option<x11rb::protocol::xproto::GetPropertyReply>| -> Vec<u32> {
            reply
                .and_then(|r| Some(r.value32()?.collect()))
                .unwrap_or_default()
        };
        let pid = values(pid.reply().ok()).first().copied();
        let owner = values(owner.reply().ok())
            .first()
            .copied()
            .filter(|w| *w != 0);
        let hints = values(hints.reply().ok());
        let state = values(state.reply().ok());
        let net_state = values(net_state.reply().ok());
        Some(ManagedFacts {
            pid,
            facts: WindowFacts {
                override_redirect: attributes.override_redirect,
                transient: owner.is_some(),
                width: u32::from(geometry.width),
                height: u32::from(geometry.height),
                image: pid.and_then(procs::image),
            },
            mapped: attributes.map_state != MapState::UNMAPPED,
            minimized: hints_iconic(&hints),
            normal: state_normal(&state),
            hidden: net_state.contains(&self.hidden),
        })
    }

    /// A window mapped at the top level: a look at it, its facts and where the pointer is read in
    /// one round trip, which the decisions take.
    fn look_at_mapped(&mut self, window: Window, override_redirect: bool) {
        let hide = self.options.hide.load(Ordering::SeqCst);
        let pointer = self.conn.query_pointer(self.root).ok();
        let facts = self.facts(window);
        // The display tells of a map before it tells that the pointer is over the window that
        // mapped, so that `on_root` is how the pointer was as it mapped.
        let pointer = pointer.and_then(|c| c.reply().ok()).and_then(|r| {
            let over_no_other = r.child == x11rb::NONE || r.child == window;
            let left = self.on_root && over_no_other;
            (r.same_screen && !left).then_some((i32::from(r.root_x), i32::from(r.root_y)))
        });
        let seen = facts.map(|facts| {
            let mut seen = self.seen(window, &facts);
            // As it mapped: a type the display has not told of yet came after.
            seen.notification_type &= self.followed.get(&window) != Some(&Notification::Asked);
            seen
        });
        self.look(Look::Mapped {
            window,
            override_redirect,
            hide,
            seen,
            pointer,
        });
    }

    /// What a window's facts show of it as Structural signals: whether it is the application's and
    /// by which program, the window it belongs to, its place, and whether its types hold the
    /// notification type.
    fn seen(&self, window: Window, facts: &Facts) -> Seen {
        let known = self.clients.knows(window);
        Seen {
            app: facts
                .pid
                .is_some_and(|pid| known || (self.options.accept)(pid)),
            image: match self.clients.image(window) {
                Some(image) => Some(image.to_owned()),
                None => facts.pid.and_then(procs::image),
            },
            owner: facts.owner,
            place: Place {
                x: facts.x,
                y: facts.y,
                width: facts.width,
                height: facts.height,
            },
            notification_type: facts.types.contains(&self.notification),
        }
    }

    /// Hands `look` to the decisions, writes it down when the watch writes its looks, and does what
    /// the decisions say.
    fn look(&mut self, look: Look) {
        let now = Instant::now();
        let record = look.record(now.saturating_duration_since(self.began));
        self.write_record(&record);
        for act in self.decider.decide(&look, now) {
            self.act(act);
        }
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Hide(window) => self.unmap(window),
            Act::Show(window) => {
                let _ = self.conn.map_window(window);
                let _ = self.conn.flush();
            }
            Act::Announce => (self.options.popped)(),
            Act::AddNotificationType(window) if self.followed.contains_key(&window) => {
                self.add_notification_type(window);
            }
            Act::AddNotificationType(window) => self.follow(window),
            Act::LookAtOwned(popup) => {
                let shown = self.owned_shown(popup);
                self.look(Look::Owned { popup, shown });
            }
        }
    }

    /// Writes `record` where the watch writes its looks; a write that fails ends the records.
    fn write_record(&mut self, record: &Record) {
        use std::io::Write as _;
        if let Some(file) = &mut self.records
            && writeln!(file, "{}", record.to_line()).is_err()
        {
            self.records = None;
        }
    }

    fn unmap(&self, window: Window) {
        let _ = self.conn.unmap_window(window);
        let _ = self.conn.flush();
    }

    /// The facts of `window`, asked in one round trip; `None` when it is gone.
    fn facts(&self, window: Window) -> Option<Facts> {
        let pid = self
            .conn
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok()?;
        let owner = self
            .conn
            .get_property(
                false,
                window,
                AtomEnum::WM_TRANSIENT_FOR,
                AtomEnum::WINDOW,
                0,
                1,
            )
            .ok()?;
        let geometry = self.conn.get_geometry(window).ok()?;
        let types = self
            .conn
            .get_property(false, window, self.window_type, AtomEnum::ATOM, 0, 32)
            .ok()?;
        let asked = types.sequence_number();
        let pid = pid.reply().ok().and_then(|r| r.value32()?.next());
        let owner = owner
            .reply()
            .ok()
            .and_then(|r| r.value32()?.next())
            .filter(|w| *w != 0);
        let geometry = geometry.reply().ok()?;
        let types = types
            .reply()
            .ok()
            .and_then(|r| Some(r.value32()?.collect()))
            .unwrap_or_default();
        Some(Facts {
            pid,
            owner,
            x: i32::from(geometry.x),
            y: i32::from(geometry.y),
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
            types,
            asked,
        })
    }

    /// The windows at the top level that belong to `popup` and are mapped already: its Shadow
    /// windows, which the application may show before it.
    fn owned_shown(&self, popup: Window) -> Vec<Window> {
        let Some(tree) = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return Vec::new();
        };
        // Every question first, then every answer: one round trip for all the windows.
        let asked: Vec<_> = tree
            .children
            .iter()
            .map(|child| {
                (
                    *child,
                    self.conn
                        .get_property(
                            false,
                            *child,
                            AtomEnum::WM_TRANSIENT_FOR,
                            AtomEnum::WINDOW,
                            0,
                            1,
                        )
                        .ok(),
                    self.conn.get_window_attributes(*child).ok(),
                )
            })
            .collect();
        asked
            .into_iter()
            .filter_map(|(child, owner, attributes)| {
                let owner = owner
                    .and_then(|c| c.reply().ok())
                    .and_then(|r| r.value32()?.next());
                let shown = attributes
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.map_state != MapState::UNMAPPED);
                (owner == Some(popup) && shown).then_some(child)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_tells_whether_a_request_was_carried_out_before_it() {
        assert!(came_after(12, 12), "the request it names is carried out");
        assert!(came_after(13, 12));
        assert!(!came_after(11, 12));
        // The low 16 bits begin again from 0.
        assert!(came_after(2, 0x1_fffe));
        assert!(!came_after(0xfffe, 0x2_0002));
        assert!(came_after(5, 0x7_0005));
    }

    #[test]
    fn hints_ask_for_the_iconic_state_only_with_the_state_hint_and_the_iconic_value() {
        // Wine's hints: input, state and window group, the state iconic while minimized.
        let flags = 1 | (1 << 1) | (1 << 6);
        assert!(hints_iconic(&[flags, 1, 3, 0, 0, 0, 0, 0, 7]));
        assert!(!hints_iconic(&[flags, 1, 1, 0, 0, 0, 0, 0, 7]));
        // The initial state counts only with StateHint.
        assert!(!hints_iconic(&[1 | (1 << 6), 1, 3, 0, 0, 0, 0, 0, 7]));
        // No hints, or hints cut short before the initial state.
        assert!(!hints_iconic(&[]));
        assert!(!hints_iconic(&[flags, 1]));
    }

    #[test]
    fn the_window_manager_shows_a_window_in_the_normal_state_only() {
        assert!(state_normal(&[1, 0]));
        assert!(!state_normal(&[3, 0]));
        assert!(!state_normal(&[0, 0]));
        assert!(!state_normal(&[]));
    }

    /// How a compositor holds a window: with a frame when `framed`, tiled when `tiled`.
    fn held(framed: bool, tiled: bool) -> Framing {
        Framing {
            framed,
            full_screen: false,
            tiled,
            size: None,
        }
    }

    #[test]
    fn a_full_screen_asked_for_is_wines_only_after_a_map_and_once() {
        let now = Instant::now();
        // Mapped, not full screen as it did: until it shows held.
        let mapped = || Frame::mapped(false);
        assert!(mapped().exposed(now));
        // Shown held, framed by the watch or by the compositor itself: for a while after, also
        // while the watch frames it again after Wine set its motif hints anew.
        let shown = || {
            let mut frame = mapped();
            frame.seen(held(false, true), &[Change::Frame], false, now);
            frame
        };
        assert!(shown().framed && shown().given);
        assert!(shown().exposed(now));
        assert!(
            Frame {
                framed: false,
                ..shown()
            }
            .exposed(now)
        );
        assert!(!shown().exposed(now + FRAMING));
        // Full screen as it mapped, as the application asked.
        assert!(!Frame::mapped(true).exposed(now));
        // Once.
        let mut taken = shown();
        taken.seen(held(true, true), &[Change::OutOfFullScreen], false, now);
        assert!(!taken.exposed(now));
        // Not while unmapped.
        assert!(!Frame::default().exposed(now));
        // Taken back only when Wine asked for it: another's comes with no request, or at a time that
        // tells it is the application's.
        assert!(!shown().takes_back(now));
        assert!(
            Frame {
                wines: true,
                ..shown()
            }
            .takes_back(now)
        );
    }

    #[test]
    fn a_full_screen_is_taken_back_from_a_floating_window_only_when_the_compositor_tiled_it() {
        let now = Instant::now();
        let late = || Frame {
            float_late: true,
            ..Frame::mapped(false)
        };
        let mut tiled = late();
        tiled.seen(held(false, true), &[Change::Float], true, now);
        assert!(!tiled.float_late);
        assert!(tiled.exposed(now) && !tiled.exposed(now + FRAMING));
        // It gets no frame of the watch's.
        assert!(!tiled.framed && !tiled.given);
        let mut in_time = late();
        in_time.seen(held(true, false), &[], true, now);
        assert!(!in_time.float_late);
        assert!(!in_time.exposed(now));
    }

    #[test]
    fn a_full_screen_that_comes_as_the_window_lost_its_frame_is_taken_back() {
        let now = Instant::now();
        // Framed, by the watch or by a rule of the user's, and shown held long ago, with Wine's own
        // full screen taken back.
        let framed = || Frame {
            framed: true,
            taking_back: TakingBack::Until(now),
            taken_back: true,
            size: (1278, 798),
            ..Frame::mapped(false)
        };
        let hinted = |mut frame: Frame| {
            frame.hinted(now);
            frame
        };
        // Wine set its motif hints anew.
        let lost = || hinted(framed());
        assert!(lost().lost && !lost().framed);
        let after = |mut frame: Frame, size: (u32, u32)| {
            frame.resized(size, now);
            frame
        };
        // i3 made it larger as it took the frame away.
        let larger = || after(lost(), (1280, 800));
        assert!(larger().exposed(now));
        assert!(!larger().exposed(now + FRAMING));
        // Also when Wine's own full screen was taken back a moment ago.
        let soon = hinted(Frame {
            taking_back: TakingBack::Until(now + FRAMING),
            ..framed()
        });
        assert!(!soon.exposed(now));
        assert!(after(soon, (1280, 800)).exposed(now));
        // Once, until Wine sets the hints anew again: with a frame a compositor hides on a window
        // alone, it covers its output still, and Wine asks again at once.
        let mut taken = larger();
        let changes = [Change::OutOfFullScreen, Change::Frame];
        taken.seen(held(false, true), &changes, false, now);
        assert!(!after(after(taken, (1278, 798)), (1280, 800)).exposed(now));
        // Also when its frame was a title bar alone, but not as it grows with its frame, nor as it
        // is laid out anew.
        assert!(after(lost(), (1278, 800)).exposed(now));
        assert!(!after(framed(), (1280, 800)).exposed(now));
        assert!(!after(lost(), (1280, 400)).exposed(now));
        assert!(!after(lost(), (1278, 798)).exposed(now));
        // Nor as the application turned it full screen, which is told before the size.
        let own = || {
            let mut frame = lost();
            frame.turned(true, now);
            after(frame, (1280, 800))
        };
        assert!(!own().exposed(now));
        // Once the application ends that, it may cover its output still, at the same size.
        let ended = |mut frame: Frame| {
            frame.turned(false, now);
            frame
        };
        assert!(ended(own()).exposed(now));
        // The watch looks at it again then, whoever's it was.
        assert_eq!(ended(own()).look_at, Some(now + REFRAME));
        // The application's next one it may ask for at once: Wine sets the hints anew for it, and
        // asks before the window loses its frame. Also when the watch, late, has yet to see the
        // window framed again.
        assert!(!hinted(ended(own())).exposed(now));
        let mut again = ended(own());
        again.seen(held(false, true), &[Change::Frame], false, now);
        assert!(again.exposed(now));
        assert!(!hinted(again).exposed(now));
        // Of a window that lost its frame only then: a dialog has Wine set the hints anew twice.
        assert!(hinted(larger()).exposed(now));
        let mut framed_again = larger();
        framed_again.seen(held(false, true), &[Change::Frame], false, now);
        assert!(!hinted(framed_again).exposed(now));
        // Also when its frame is not lost: the compositor may have yet to give it its tile's size.
        assert!(
            ended(Frame {
                lost: false,
                ..own()
            })
            .exposed(now)
        );
        // So it is for a watch that is late, and finds the window full screen again when it is told
        // of the end, or no more when it is told of the application's own full screen, or hears of
        // neither: the application asks for the end before, and Wine for a full screen only then.
        let asked = |mut frame: Frame, full: bool| {
            frame.asked(full, now);
            frame
        };
        let asks = |frame: Frame| asked(frame, true);
        assert!(!asks(lost()).wines);
        assert!(asks(asked(own(), false)).wines);
        assert!(asks(own()).wines);
        assert!(asks(ended(asks(lost()))).wines);
        assert!(asks(asks(lost())).wines);
        // And for the application's next one, whenever the watch is told how the window is.
        assert!(!asks(hinted(asked(own(), false))).wines);
        assert!(!asks(hinted(ended(asked(own(), false)))).wines);
        // Not as the watch took Wine's own back.
        assert!(
            !ended(Frame {
                wines: true,
                ..own()
            })
            .exposed(now)
        );
    }

    #[test]
    fn the_menu_margin_grows_with_the_dpi_the_application_draws_at() {
        assert_eq!(menu_margin(96), MENU_MARGIN);
        assert_eq!(menu_margin(120), 40);
        assert_eq!(menu_margin(144), 48);
        assert_eq!(menu_margin(192), 64);
        assert_eq!(menu_margin(288), 96);
        // To the nearest pixel.
        assert_eq!(menu_margin(100), 33);
        assert_eq!(menu_margin(98), 33);
        assert_eq!(menu_margin(97), 32);
        assert_eq!(menu_margin(0), 0);
        assert_eq!(menu_margin(u32::MAX), 1_431_655_765);
    }
}
