//! The Popup watch (ticket 19): follows the windows the X display maps at its top level, and tells
//! its owner of each of the application's Popups as it maps, as the App profile's window rules
//! tell them apart, by Structural signals only: whether a window bypasses the window manager,
//! whether it belongs to another, and its size; never its title or its pixels (ADR 0006).
//!
//! While its owner says so, it hides each Popup as it maps, with every window the Popup owns, by
//! unmapping them. A Popup is override-redirect, so no window manager stands between its map and
//! the screen, and nothing can keep it from being mapped: it is unmapped as soon as the watch
//! hears of it, after two round trips to the display, for its facts and for the pointer. A Popup
//! hidden that maps again, as one the application moves may, is hidden again and is no new Popup.
//! When its owner stops it hiding, it shows again what it hid that is still there.
//!
//! A window of a Popup's shape that maps with the pointer on it, or within a few pixels of it, is
//! a menu the user opened, and no Popup (ticket 62): a menu opens where the user just clicked,
//! LINE's "..." menu 6 pixels from the pointer, while a Popup comes on its own, and nothing else
//! the watch reads of the two tells them apart. Where the pointer is as the window maps is a
//! Structural signal, as the window's size and place are. A menu is neither hidden nor told of,
//! and one that maps again within a moment of hiding, as one the application moves while it is
//! open may, is the same menu still. A Popup that maps where the pointer happens to rest is taken
//! for a menu, and shows.
//!
//! While its owner asks, it hides each Shadow window of the application's as it maps, and those
//! that show as it begins (ticket 21): the frames the application draws around its windows would
//! otherwise hang above other windows, Wine stacking them above the windows the window manager
//! raises, and take the pointer meant for what lies beneath. A window is told again at each map and
//! as it changes size: one hidden that grows thicker out of the rule within a moment, as a menu the
//! application first made thin would, shows again, and one of the application's that shows and
//! turns into a Shadow window is hidden. A window that the App profile does not call a Shadow
//! window, such as a dialog or a menu, is left alone.
//!
//! On sway, while its owner asks, it also keeps each override-redirect window of the application's
//! from the keyboard's focus (ticket 20). sway gives an override-redirect window the keyboard's
//! focus as it shows unless one of its types is of a few (a menu, a tooltip, a notification, a
//! utility window and the like), and Wine marks every such window normal or dialog, so that each
//! Popup and Shadow window of the application's would take the keys from the window the user types
//! into. The watch adds `_NET_WM_WINDOW_TYPE_NOTIFICATION` to the window's types, as no X11 window
//! manager gives such a window the focus either; the window's own types stay first. It does so as
//! soon as the window is made, which Wine does well before it maps it, and again whenever Wine sets
//! the window's types anew; a window the application made before the watch began, as when a
//! Supervisor started again takes the Session over, it adds the type to as the watch begins. A
//! window that the application made and showed at once may still take the keys before the type
//! comes, which no Bench has shown.
//!
//! On sway and i3, while its owner asks, it also hides each main window of the application's that
//! the application minimized and the window manager shows all the same: neither minimizes a
//! window, so a window Wine maps minimized, as LINE maps its main window when a message arrives
//! while it is in its tray, is shown and focused, and Wine, which waits for the window manager to
//! make it iconic, keeps the window minimized on its side, drawn as a small caption that takes
//! clicks at the wrong places. A main window, as the App profile tells it, that maps with
//! `WM_HINTS` that ask for the iconic state, as Wine maps a window the application shows
//! minimized, and that its window manager keeps in the normal state (`WM_STATE`), is asked to
//! close as the Tray bridge hides the application, with `WM_DELETE_WINDOW`, which an application
//! that lives in its tray takes as hiding there, and which brings Wine's state back in step. A
//! window the user minimizes while it shows needs nothing: i3 and sway refuse that, and Wine takes
//! the window back. The watch follows every window made
//! at the top level for it, as Wine may make a window managed only as it first shows it, until
//! the window is known to be of another program; and, as it begins, the application's windows at
//! the top level and those the window manager lists as its clients. It keeps no record of what it
//! hid, so that nothing keeps when messages arrived.
//!
//! On sway and i3, while its owner asks, it also has each managed window of the application's that
//! the App profile floats float at the size and place the application gives it (ticket 44). Both
//! tile a managed window owned by no window, which a window of a call plug-in, such as the Popup
//! for a call coming in, is under Wine as a main window is, and i3 tiled such a Popup where it did
//! not show. Both float a window of the utility type: the watch adds
//! `_NET_WM_WINDOW_TYPE_UTILITY` to the window's types as soon as the window is made, which Wine
//! does well before it maps it, and again whenever Wine sets the window's types anew or the window
//! grows into the rule; the window's own types stay first. A window there as the watch begins has
//! the type added then, which counts from its next map.
//!
//! On sway and i3, while its owner asks, it also keeps the application's windows out of the full
//! screen Wine puts a window in when it covers its whole monitor (ticket 48), which hides every
//! other window of its workspace, a chat popped out into a window of its own and a call's Popup
//! among them. i3 gives a window without a caption, which asks for no decorations, no frame, and
//! tiles it alone on a workspace over its whole output; sway gives it a title bar, but tells every
//! X window it tiles that it is maximized, and Wine maximizes a window without a caption over the
//! whole monitor. The watch has the compositor give each main window of the application's, as the
//! App profile tells them, that it shows without a frame a frame of a pixel as the window maps, and
//! again when Wine sets the window's motif hints anew, from which i3 takes its frame anew: at once,
//! and once more as the compositor resizes the window or a moment after. As a window maps, the
//! compositor takes it before the watch can frame it, and Wine may put it in full screen meanwhile,
//! as it does every time on sway: a full screen that comes before the window shows in the
//! compositor's tree, or within two seconds after, the watch takes back, once a map. A window full
//! screen as it maps, as the application asked before it showed it, is left so, and so is one that
//! turns full screen later, as a video player's does. A window there as the watch begins is framed
//! then, and left in full screen if it is. Dialogs, which both float, a call's windows, which the
//! profile floats, and Shadow windows, even one Wine has the window manager manage, are left as
//! they are.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConfigureNotifyEvent, ConnectionExt as _, EventMask,
    MapState, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::compositor::Compositor;
use crate::procs;
use crate::profile::{Profile, WindowClass, WindowFacts};
use crate::scale::BASE_DPI;

/// The setting that switches the hiding of the application's Shadow windows on and off.
pub const SHADOWS_SETTING: &str = "shadows.hide";

/// How far from a window of a Popup's shape the pointer may be as the window maps, in pixels at
/// 96 DPI, for the window to be a menu the user opened. A menu opened from a button opens beneath
/// or beside it, and the pointer is wherever on the button the user clicked: LINE's call menu
/// mapped 3 pixels below the pointer and its "..." menu 6 pixels beside it, their windows holding
/// a margin for their shadows, and a click anywhere on a button up to 32 pixels across opens a menu
/// beside it within this. A Popup comes on its own, and only one that maps while the pointer rests
/// this near is taken for a menu: the larger the margin, the likelier that is.
pub const MENU_MARGIN: u32 = 32;

/// How soon after a menu of the application's unmapped a map of the same window is the same menu,
/// as when the application hides and shows it again as it moves it while it is open. A later map
/// is told anew by the pointer, as a window the application shows again for something else is.
const MENU_KEPT: Duration = Duration::from_secs(2);

/// How soon after the watch hid a window as a Shadow window a growth out of the rule shows it
/// again: a menu that opens growing grows at once, while a window that grows later may have been
/// hidden by the application meanwhile, which X does not tell of a window already unmapped.
const OPENING: Duration = Duration::from_secs(2);

/// How long after a window that maps first shows in the compositor's tree a turn to full screen is
/// taken for Wine's answer to the compositor's taking the window, which the watch takes back.
const FRAMING: Duration = Duration::from_secs(2);

/// How soon after Wine set a window's motif hints anew the watch looks at its frame, when the
/// compositor has not resized the window by then: i3 takes the frame from the hints as it reads
/// them, and sway keeps it.
const REFRAME: Duration = Duration::from_millis(300);

/// How long the watch asks the compositor nothing more about frames after a question it did not
/// answer.
const FRAME_QUIET: Duration = Duration::from_secs(10);

/// How many times the watch looks again, `REFRAME` apart, for a mapped window the compositor does
/// not hold yet and has not resized: sway takes an X window a moment after X maps it.
const FRAME_LOOKS: u8 = 10;

/// How long the watch's thread waits for the display between looks at whether it is to stop.
const TICK: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};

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
    /// Whether to hide each main window of the application's that the application minimized and
    /// the window manager shows all the same, as sway and i3 do.
    pub hide_minimized: bool,
    /// Whether to have each managed window of the application's that the App profile floats float
    /// at the size and place the application gives it, as sway and i3 would tile it.
    pub float: bool,
    /// The compositor to have frame each main window of the application's, as the App profile
    /// tells them, that it shows without a frame, and take back the full screen Wine puts such a
    /// window in as it maps, as sway and i3 let it cover its monitor; `None` for none.
    pub frame: Option<Compositor>,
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
            .field("float", &self.float)
            .field("frame", &self.frame)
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
    /// Starts the watch on its own connection to the display, listening before it returns.
    pub fn start(options: Options) -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(options.display.as_deref()).map_err(failed)?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .map(|s| s.root)
            .ok_or("the X display has no such screen")?;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .map_err(failed)?
        .check()
        .map_err(failed)?;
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
        let full_screen = atom(b"_NET_WM_STATE_FULLSCREEN")?;
        let stopping = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let thread = {
            let (stopping, ended) = (Arc::clone(&stopping), Arc::clone(&ended));
            std::thread::spawn(move || {
                let mut watching = Watching {
                    conn,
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
                    full_screen,
                    options,
                    hidden: HashSet::new(),
                    hidden_owned: HashSet::new(),
                    menus: HashMap::new(),
                    followed: HashSet::new(),
                    hidden_shadows: HashMap::new(),
                    shown_ors: HashMap::new(),
                    managed: HashSet::new(),
                    closing: HashSet::new(),
                    awaiting: HashSet::new(),
                    floating: HashSet::new(),
                    floated: HashSet::new(),
                    frames: HashMap::new(),
                    frame_quiet: None,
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
}

/// A window's rectangle on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Place {
    /// Whether `point` lies on the rectangle grown by `margin` pixels on every side.
    fn near(self, (x, y): (i32, i32), margin: u32) -> bool {
        let margin = i64::from(margin);
        let left = i64::from(self.x) - margin;
        let top = i64::from(self.y) - margin;
        let right = i64::from(self.x) + i64::from(self.width) + margin;
        let bottom = i64::from(self.y) + i64::from(self.height) + margin;
        (left..right).contains(&i64::from(x)) && (top..bottom).contains(&i64::from(y))
    }
}

/// [`MENU_MARGIN`] for an application that draws at `dpi`: as many of the display's pixels as it
/// makes of that many at 96 DPI, since its buttons and menus grow with its DPI.
pub fn menu_margin(dpi: u32) -> u32 {
    let pixels =
        (u64::from(MENU_MARGIN) * u64::from(dpi) + u64::from(BASE_DPI) / 2) / u64::from(BASE_DPI);
    u32::try_from(pixels).unwrap_or(u32::MAX)
}

/// Whether a window the watch let show as a menu, which maps again at `now`, is still that menu:
/// `unmapped` is when it unmapped since, `None` when the watch heard of no unmap.
fn menu_kept(unmapped: Option<Instant>, now: Instant) -> bool {
    unmapped.is_none_or(|at| now.saturating_duration_since(at) < MENU_KEPT)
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
}

struct Watching {
    conn: RustConnection,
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
    /// `_NET_WM_STATE_FULLSCREEN`.
    full_screen: u32,
    options: Options,
    /// The Popups it hid, while they last.
    hidden: HashSet<Window>,
    /// The windows it hid with them, while they last.
    hidden_owned: HashSet<Window>,
    /// The application's windows of a Popup's shape it let show as menus the user opened, while
    /// they last: `None` while one is mapped, and when it unmapped since.
    menus: HashMap<Window, Option<Instant>>,
    /// The override-redirect windows whose properties it follows, to keep them from sway's
    /// focus: those not yet known to be of another program, while they last.
    followed: HashSet<Window>,
    /// The Shadow windows it hid, while they last.
    hidden_shadows: HashMap<Window, Hidden>,
    /// The application's override-redirect windows that show, while it hides Shadow windows, with
    /// what each shows of itself: one that turns into a Shadow window as it changes size is hidden.
    shown_ors: HashMap<Window, WindowFacts>,
    /// The windows whose map and state it follows, to hide a main window of the application's
    /// that the application minimized and the window manager shows: those not yet known to be of
    /// another program, while they last.
    managed: HashSet<Window>,
    /// The windows it asked to close as minimized and shown, until they unmap.
    closing: HashSet<Window>,
    /// The application's main windows that mapped minimized before their window manager set the
    /// state it keeps them in, until it does or they unmap.
    awaiting: HashSet<Window>,
    /// The managed windows whose properties and size it follows, to have them float: those not
    /// yet known to be of another program, while they last.
    floating: HashSet<Window>,
    /// Of those, the ones it gave the utility type at its last look.
    floated: HashSet<Window>,
    /// The managed windows it keeps framed: those not yet known to be of another program, while
    /// they last.
    frames: HashMap<Window, Frame>,
    /// Until when it asks the compositor nothing about frames, after a question it did not answer.
    frame_quiet: Option<Instant>,
}

/// A managed window the watch keeps framed. As it maps, the compositor takes it before the watch
/// can frame it: i3 over its whole output without a frame where it is alone, and sway, which tells
/// a window it tiles that it is maximized, has Wine maximize a window without a caption over the
/// whole monitor. Either way Wine puts it in full screen, which the watch takes back until shortly
/// after the window first shows held. When Wine sets its motif hints anew, from which i3 takes its
/// frame anew, the watch frames it again; a full screen that comes then, past that while, it leaves
/// alone: it may be the application's own, as a window that changes its styles to go full screen
/// has Wine set its hints anew.
#[derive(Debug, Default)]
struct Frame {
    /// Whether it is mapped, as the watch last heard.
    mapped: bool,
    /// Whether the compositor holds it with a frame, as the watch last saw or gave it: not from
    /// its map, nor from Wine's setting its motif hints anew, until the watch looks.
    framed: bool,
    /// Whether the frame it holds is the one the watch gave it since it mapped.
    given: bool,
    /// Whether it is full screen, as the watch last heard.
    full: bool,
    /// Whether it was full screen as it mapped: as the application asked, which the watch leaves.
    was_full: bool,
    /// Until when a turn to full screen is taken back.
    taking_back: TakingBack,
    /// Whether the watch took a full screen back since it mapped: once, as a frame that does not
    /// keep the window from covering its output, such as one a compositor hides on a window
    /// alone, would have Wine ask again at once.
    taken_back: bool,
    /// When to look at its frame again: a while after Wine set its motif hints anew, whatever
    /// looks came between, and while the compositor does not hold it yet.
    look_at: Option<Instant>,
    /// How many times the watch looked for it in the compositor's tree in vain since it mapped.
    missed: u8,
}

/// Until when the watch takes back a full screen a window turns to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum TakingBack {
    /// Not since it mapped, or never: it is not mapped.
    #[default]
    Over,
    /// From its map until it first shows held.
    UntilHeld,
    /// Until then, once it showed held.
    Until(Instant),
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

    /// The frame of a window that is not mapped, full screen as it was or not.
    fn unmapped(full: bool) -> Self {
        Self {
            full,
            ..Self::default()
        }
    }

    /// Whether a full screen it has at `now` is to be taken back: one that came since it mapped,
    /// before it showed held or shortly after it first did, and once.
    fn exposed(&self, now: Instant) -> bool {
        let taking_back = match self.taking_back {
            TakingBack::Over => false,
            TakingBack::UntilHeld => true,
            TakingBack::Until(until) => now < until,
        };
        self.mapped && taking_back && !self.was_full && !self.taken_back
    }
}

/// A Shadow window the watch hid: what it showed of itself then, and when.
struct Hidden {
    facts: WindowFacts,
    at: Instant,
}

/// How thick a window is: its smaller side.
fn thickness(facts: &WindowFacts) -> u32 {
    facts.width.min(facts.height)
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
        self.follow_those_there();
        self.hide_shadows_there();
        self.follow_managed_there();
        self.float_those_there();
        self.frame_those_there();
        while !stopping.load(Ordering::SeqCst) {
            loop {
                match self.conn.poll_for_event() {
                    Ok(Some(event)) => self.handle(&event),
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            if !self.options.hide.load(Ordering::SeqCst) {
                self.show_hidden();
            }
            self.look_at_frames_due();
            if self.conn.flush().is_err() {
                return;
            }
            let mut fds = [PollFd::new(self.conn.stream(), PollFlags::IN)];
            let _ = poll(&mut fds, Some(&TICK));
        }
    }

    fn handle(&mut self, event: &Event) {
        if self.options.frame.is_some() {
            self.frame_event(event);
        }
        // Before the duties below, which a window followed for both shares an event with.
        match event {
            Event::PropertyNotify(ev)
                if self.floating.contains(&ev.window)
                    && (ev.atom == self.pid || ev.atom == self.window_type) =>
            {
                self.float_if_ours(ev.window);
            }
            // A window that grows into the rule floats from its next map.
            Event::ConfigureNotify(ev)
                if ev.event == self.root
                    && self.floating.contains(&ev.window)
                    && !self.floated.contains(&ev.window) =>
            {
                self.float_if_ours(ev.window);
            }
            _ => {}
        }
        match event {
            Event::CreateNotify(ev) if ev.parent == self.root => {
                if self.options.no_focus && ev.override_redirect {
                    self.follow(ev.window);
                }
                if self.options.float && !ev.override_redirect {
                    self.follow_float(ev.window);
                }
                if self.options.hide_minimized {
                    // Asked at once, so that a window that names another program is let go.
                    self.follow_managed(ev.window);
                    let _ = self.ours_managed(ev.window);
                }
            }
            Event::PropertyNotify(ev)
                if self.followed.contains(&ev.window)
                    && (ev.atom == self.pid || ev.atom == self.window_type) =>
            {
                self.keep_from_focus(ev.window);
                if self.managed.contains(&ev.window) && ev.atom == self.pid {
                    let _ = self.ours_managed(ev.window);
                }
            }
            Event::PropertyNotify(ev)
                if self.managed.contains(&ev.window) && ev.atom == self.pid =>
            {
                let _ = self.ours_managed(ev.window);
            }
            Event::PropertyNotify(ev)
                if self.awaiting.contains(&ev.window) && ev.atom == self.wm_state =>
            {
                self.mapped_managed(ev.window);
            }
            Event::MapNotify(ev) if ev.event == self.root => {
                self.mapped(ev.window, ev.override_redirect);
            }
            // Heard from the window itself, wherever the window manager put it.
            Event::MapNotify(ev)
                if ev.event == ev.window
                    && !ev.override_redirect
                    && self.managed.contains(&ev.window) =>
            {
                self.mapped_managed(ev.window);
            }
            Event::ConfigureNotify(ev) if ev.event == self.root => {
                self.configured(ev);
            }
            Event::UnmapNotify(ev) if ev.event == self.root || ev.event == ev.window => {
                self.shown_ors.remove(&ev.window);
                self.closing.remove(&ev.window);
                self.awaiting.remove(&ev.window);
                if let Some(unmapped) = self.menus.get_mut(&ev.window) {
                    unmapped.get_or_insert_with(Instant::now);
                }
            }
            Event::DestroyNotify(ev) => {
                self.hidden.remove(&ev.window);
                self.hidden_owned.remove(&ev.window);
                self.menus.remove(&ev.window);
                self.followed.remove(&ev.window);
                self.hidden_shadows.remove(&ev.window);
                self.shown_ors.remove(&ev.window);
                self.managed.remove(&ev.window);
                self.closing.remove(&ev.window);
                self.awaiting.remove(&ev.window);
                self.floating.remove(&ev.window);
                self.floated.remove(&ev.window);
            }
            _ => {}
        }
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

    /// A window at the top level changed its size or place. A Shadow window it hid that grows
    /// thicker out of the App profile's rule within [`OPENING`] of being hidden, as a menu the
    /// application first made thin would, shows again; one that grows later stays hidden, as the
    /// application may have hidden it meanwhile; one made smaller stays hidden, so that it does
    /// not show as it grows back. A window of the application's that shows and turns into a
    /// Shadow window is hidden.
    fn configured(&mut self, ev: &ConfigureNotifyEvent) {
        let now = |was: &WindowFacts| WindowFacts {
            override_redirect: ev.override_redirect,
            transient: was.transient,
            width: u32::from(ev.width),
            height: u32::from(ev.height),
            image: was.image.clone(),
        };
        if let Some(hidden) = self.hidden_shadows.get(&ev.window) {
            let now = now(&hidden.facts);
            if thickness(&now) > thickness(&hidden.facts)
                && hidden.at.elapsed() < OPENING
                && self.options.profile.classify(&now) != WindowClass::Shadow
            {
                self.hidden_shadows.remove(&ev.window);
                let _ = self.conn.map_window(ev.window);
                let _ = self.conn.flush();
                self.shown_ors.insert(ev.window, now);
            }
            return;
        }
        if let Some(seen) = self.shown_ors.get(&ev.window) {
            let now = now(seen);
            if self.options.profile.classify(&now) == WindowClass::Shadow {
                self.hide_shadow(ev.window, now);
            } else {
                self.shown_ors.insert(ev.window, now);
            }
        }
    }

    /// Hides `window`, a Shadow window of the application's that shows, keeping what it showed of
    /// itself and when.
    fn hide_shadow(&mut self, window: Window, seen: WindowFacts) {
        self.unmap(window);
        self.shown_ors.remove(&window);
        self.hidden_shadows.insert(
            window,
            Hidden {
                facts: seen,
                at: Instant::now(),
            },
        );
    }

    /// Hides the Shadow windows of the application's that show as the watch begins, as when a
    /// Supervisor started again takes the Session over, and follows its other override-redirect
    /// windows that show.
    fn hide_shadows_there(&mut self) {
        if !self.options.hide_shadows {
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
            if !facts.pid.is_some_and(|pid| (self.options.accept)(pid)) {
                continue;
            }
            let seen = WindowFacts {
                override_redirect: true,
                transient: facts.owner.is_some(),
                width: facts.width,
                height: facts.height,
                image: facts.pid.and_then(procs::image),
            };
            if self.options.profile.classify(&seen) == WindowClass::Shadow {
                self.hide_shadow(window, seen);
            } else {
                self.shown_ors.insert(window, seen);
            }
        }
    }

    /// Follows the properties of an override-redirect window, and keeps it from sway's focus when
    /// it is of the application's.
    fn follow(&mut self, window: Window) {
        self.followed.insert(window);
        if self.listen(window) {
            self.keep_from_focus(window);
        } else {
            self.followed.remove(&window);
        }
    }

    /// Asks of `window` the events its duties need, as the sets it is in say: its properties
    /// while it is followed for any duty, and its own map while it is followed as managed.
    fn listen(&self, window: Window) -> bool {
        let mut mask = EventMask::NO_EVENT;
        if self.followed.contains(&window)
            || self.managed.contains(&window)
            || self.floating.contains(&window)
            || self.frames.contains_key(&window)
        {
            mask |= EventMask::PROPERTY_CHANGE;
        }
        if self.managed.contains(&window) || self.frames.contains_key(&window) {
            mask |= EventMask::STRUCTURE_NOTIFY;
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
        if !(self.options.accept)(pid) {
            self.followed.remove(&window);
            let _ = self.listen(window);
            let _ = self.conn.flush();
            return;
        }
        if !types.contains(&self.notification) {
            self.add_notification_type(window);
        }
    }

    fn add_notification_type(&self, window: Window) {
        let _ = self.conn.change_property32(
            PropMode::APPEND,
            window,
            self.window_type,
            AtomEnum::ATOM,
            &[self.notification],
        );
        let _ = self.conn.flush();
    }

    /// Follows `window`, made at the top level and managed, to have it float should the App
    /// profile float it.
    fn follow_float(&mut self, window: Window) {
        self.floating.insert(window);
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
            self.floated.remove(&window);
            let _ = self.listen(window);
            let _ = self.conn.flush();
            return;
        }
        let seen = WindowFacts {
            override_redirect: false,
            transient: facts.owner.is_some(),
            width: facts.width,
            height: facts.height,
            image: procs::image(pid),
        };
        if !self.options.profile.floats(&seen) {
            self.floated.remove(&window);
            return;
        }
        if !facts.types.contains(&self.utility) {
            let _ = self.conn.change_property32(
                PropMode::APPEND,
                window,
                self.window_type,
                AtomEnum::ATOM,
                &[self.utility],
            );
            let _ = self.conn.flush();
        }
        self.floated.insert(window);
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
            let ours = managed
                && self
                    .facts(window)
                    .and_then(|facts| facts.pid)
                    .is_some_and(|pid| (self.options.accept)(pid));
            if ours {
                self.follow_float(window);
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
                self.frame_mapped(ev.window);
            }
            Event::UnmapNotify(ev) if ev.event == ev.window => {
                if let Some(frame) = self.frames.get_mut(&ev.window) {
                    *frame = Frame::unmapped(frame.full);
                }
            }
            // The compositor took it, or resized it as it took its frame away: looked at while it
            // has none, and until the look after Wine set its motif hints anew, as one before i3
            // read them would see the frame i3 is about to take away.
            Event::ConfigureNotify(ev) if ev.event == ev.window => {
                if self
                    .frames
                    .get(&ev.window)
                    .is_some_and(|frame| frame.mapped && (!frame.framed || frame.look_at.is_some()))
                {
                    self.look_at_frame(ev.window);
                }
            }
            Event::PropertyNotify(ev) if ev.atom == self.motif => {
                self.hints_set(ev.window);
            }
            Event::PropertyNotify(ev) if ev.atom == self.net_wm_state => {
                self.full_screen_changed(ev.window);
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
        frame.framed = false;
        frame.look_at = Some(Instant::now() + REFRAME);
        let given = frame.given;
        let quiet = self.frame_quiet.is_some_and(|until| Instant::now() < until);
        if let (true, false, Some(compositor)) = (given, quiet, &self.options.frame) {
            let _ = compositor.frame(window, true, false);
        }
    }

    /// A window it keeps framed mapped: one of another program's is let go; the application's is
    /// framed, and whether it is full screen as it maps is noted.
    fn frame_mapped(&mut self, window: Window) {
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
        let full = self.is_full_screen(window);
        if let Some(frame) = self.frames.get_mut(&window) {
            *frame = Frame::mapped(full);
        }
        self.look_at_frame(window);
    }

    /// A window it keeps framed may have turned full screen: one that did since it mapped, before
    /// it showed held or shortly after, has its full screen taken back.
    fn full_screen_changed(&mut self, window: Window) {
        // Not before it maps, as the float duty races the window manager then: its map tells.
        if !self.frames.get(&window).is_some_and(|frame| frame.mapped) {
            return;
        }
        let full = self.is_full_screen(window);
        let Some(frame) = self.frames.get_mut(&window) else {
            return;
        };
        let turned = full && !frame.full;
        frame.full = full;
        if turned && frame.exposed(Instant::now()) {
            self.look_at_frame(window);
        }
    }

    /// Whether `window`, a managed window of the application's, is a main window as the App profile
    /// tells: owned by no window and not thin, which the compositor tiles and which may cover its
    /// output. A dialog floats, as a call's window the profile floats does, and a Shadow window,
    /// even one Wine has the window manager manage, is no business of the frame duty's.
    fn is_main(&self, window: Window) -> bool {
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

    /// Asks the compositor how it holds `window`, a mapped window it keeps framed, when it is a
    /// main window, and has it give the window a frame when it shows it without one, and take
    /// back a full screen the window turned to since it mapped, before it showed held or shortly
    /// after. A window the compositor does not hold yet is looked at again as the compositor
    /// resizes it, and a few times a while apart.
    fn look_at_frame(&mut self, window: Window) {
        let now = Instant::now();
        if self.frame_quiet.is_some_and(|until| now < until) {
            return;
        }
        if !self.frames.get(&window).is_some_and(|frame| frame.mapped) || !self.is_main(window) {
            return;
        }
        let (Some(compositor), Some(frame)) = (&self.options.frame, self.frames.get(&window))
        else {
            return;
        };
        let held = match compositor.framing(window) {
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
            Err(_) => {
                self.frame_quiet = Some(now + FRAME_QUIET);
                return;
            }
        };
        let take_back = held.full_screen && frame.exposed(now);
        // A frame of the compositor's own, such as sway's title bar, stays.
        if compositor.frame(window, !held.framed, take_back).is_err() {
            self.frame_quiet = Some(now + FRAME_QUIET);
            return;
        }
        if let Some(frame) = self.frames.get_mut(&window) {
            if frame.taking_back == TakingBack::UntilHeld {
                frame.taking_back = TakingBack::Until(now + FRAMING);
            }
            frame.framed = true;
            frame.given |= !held.framed;
            frame.taken_back |= take_back;
        }
    }

    /// Looks at the frames of the windows whose motif hints Wine set anew a while ago, and that the
    /// compositor has not resized since.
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
        }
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
            let ours = self
                .facts(window)
                .and_then(|facts| facts.pid)
                .is_some_and(|pid| (self.options.accept)(pid));
            if !ours {
                continue;
            }
            let full = self.is_full_screen(window);
            let frame = if attributes.map_state == MapState::UNMAPPED {
                Frame::unmapped(full)
            } else {
                Frame::mapped(full)
            };
            self.frames.insert(window, frame);
            if !self.listen(window) {
                self.frames.remove(&window);
                continue;
            }
            self.look_at_frame(window);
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
        if !self.options.hide_minimized {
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
            }
        }
    }

    /// The facts of `window`, a window it follows as managed, when it is of the application's;
    /// `None` while it names no process, and when it is gone. A window of another program is let
    /// go.
    fn ours_managed(&mut self, window: Window) -> Option<ManagedFacts> {
        let seen = self.managed_facts(window)?;
        // A window that names no process yet may name one soon.
        let pid = seen.pid?;
        if (self.options.accept)(pid) {
            return Some(seen);
        }
        self.managed.remove(&window);
        self.awaiting.remove(&window);
        let _ = self.listen(window);
        let _ = self.conn.flush();
        None
    }

    /// A window it follows as managed mapped, or its window manager set the state it keeps it in
    /// after it mapped minimized. A main window of the application's that is minimized, as Wine
    /// maps a window the application shows minimized, and that the window manager keeps in the
    /// normal state, which shows it, is asked to close, as the Tray bridge hides the application;
    /// once while it stays mapped. One whose window manager has not set its state yet is looked at
    /// again when it does. A window minimized while it shows is never looked at here: i3 and sway
    /// refuse that, and Wine takes the window back.
    fn mapped_managed(&mut self, window: Window) {
        if self.closing.contains(&window) {
            return;
        }
        let Some(seen) = self.ours_managed(window) else {
            return;
        };
        let main = self.options.profile.classify(&seen.facts) == WindowClass::Main;
        if !(seen.mapped && seen.minimized && main) {
            self.awaiting.remove(&window);
            return;
        }
        if !seen.normal {
            self.awaiting.insert(window);
            return;
        }
        self.awaiting.remove(&window);
        let request = crate::x11::close_request(self.protocols, self.delete, window);
        let _ = self
            .conn
            .send_event(false, window, EventMask::NO_EVENT, request);
        let _ = self.conn.flush();
        self.closing.insert(window);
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
        })
    }

    /// A window mapped at the top level: a Popup of the application's is told of, and hidden
    /// while the watch hides them; a window a hidden Popup owns is hidden with it. A window of a
    /// Popup's shape that is a menu the user opened is neither.
    fn mapped(&mut self, window: Window, override_redirect: bool) {
        let hide = self.options.hide.load(Ordering::SeqCst);
        if !override_redirect {
            // A window the window manager manages is no Popup and no Shadow window, and the only
            // duty there is for one, hiding what a hidden Popup owns, is for while Popups are.
            self.hidden_shadows.remove(&window);
            self.shown_ors.remove(&window);
            if !hide {
                return;
            }
        }
        if self.hidden.contains(&window) {
            // Mapped again, as an application that moves its Popup may have Wine do.
            if hide {
                self.unmap(window);
            }
            return;
        }
        let Some(facts) = self.facts(window) else {
            return;
        };
        let seen = WindowFacts {
            override_redirect,
            transient: facts.owner.is_some(),
            width: facts.width,
            height: facts.height,
            image: facts.pid.and_then(procs::image),
        };
        let class = self.options.profile.classify(&seen);
        // Whether it is the application's, asked only of an override-redirect window a duty
        // concerns.
        let concerned =
            self.options.no_focus || self.options.hide_shadows || class == WindowClass::Popup;
        let ours = override_redirect
            && concerned
            && facts.pid.is_some_and(|pid| (self.options.accept)(pid));
        // First of all: a window that maps without the type, too late for this map, has it for
        // the next.
        if self.options.no_focus && ours && !facts.types.contains(&self.notification) {
            self.add_notification_type(window);
        }
        // Told again at each map, as Wine maps a Shadow window again when its window shows again.
        if self.options.hide_shadows && ours && class == WindowClass::Shadow {
            self.hide_shadow(window, seen);
            return;
        }
        self.hidden_shadows.remove(&window);
        if hide
            && facts
                .owner
                .is_some_and(|owner| self.hidden.contains(&owner))
        {
            self.unmap(window);
            self.hidden_owned.insert(window);
            return;
        }
        if class == WindowClass::Popup && ours {
            let place = Place {
                x: facts.x,
                y: facts.y,
                width: facts.width,
                height: facts.height,
            };
            if self.is_menu(window, place) {
                self.menus.insert(window, None);
            } else {
                if hide {
                    self.unmap(window);
                    self.hidden.insert(window);
                    self.hide_owned(window);
                    let _ = self.conn.flush();
                }
                (self.options.popped)();
                if hide {
                    return;
                }
            }
        }
        // Followed while it shows, so that it is hidden should it turn into a Shadow window.
        if self.options.hide_shadows && ours {
            self.shown_ors.insert(window, seen);
        }
    }

    /// Whether `window`, a window of the application's of a Popup's shape that maps at `place`, is
    /// a menu the user opened: one that maps with the pointer on it or within the margin of it, as
    /// a menu opens where the user just clicked, or a menu that maps again within [`MENU_KEPT`] of
    /// unmapping, as one the application moves while it is open may.
    fn is_menu(&mut self, window: Window, place: Place) -> bool {
        let kept = self
            .menus
            .remove(&window)
            .is_some_and(|unmapped| menu_kept(unmapped, Instant::now()));
        kept || self
            .pointer()
            .is_some_and(|pointer| place.near(pointer, self.options.menu_margin))
    }

    /// Where the pointer is on the screen, when it is on the watch's screen.
    fn pointer(&self) -> Option<(i32, i32)> {
        let reply = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        reply
            .same_screen
            .then_some((i32::from(reply.root_x), i32::from(reply.root_y)))
    }

    fn unmap(&self, window: Window) {
        let _ = self.conn.unmap_window(window);
        let _ = self.conn.flush();
    }

    /// Maps again what it hid and is still there, the Popups first: its owner stopped it hiding,
    /// as when no notification can be sent in their place.
    fn show_hidden(&mut self) {
        for window in self.hidden.drain().chain(self.hidden_owned.drain()) {
            // A Shadow window stays hidden while Shadow windows are.
            if !self.hidden_shadows.contains_key(&window) {
                let _ = self.conn.map_window(window);
            }
        }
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
        })
    }

    /// Unmaps the windows at the top level that belong to `popup` and are mapped already: its
    /// Shadow windows, which the application may show before it.
    fn hide_owned(&mut self, popup: Window) {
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
        for (child, owner, attributes) in asked {
            let owner = owner
                .and_then(|c| c.reply().ok())
                .and_then(|r| r.value32()?.next());
            let shown = attributes
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| a.map_state != MapState::UNMAPPED);
            if owner == Some(popup) && shown {
                let _ = self.conn.unmap_window(child);
                self.hidden_owned.insert(child);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_full_screen_is_taken_back_only_after_a_map_and_once() {
        let now = Instant::now();
        // Mapped, not full screen as it did: until it shows held.
        let mapped = Frame::mapped(false);
        assert!(mapped.exposed(now));
        // Shown held, framed by the watch or by the compositor itself: for a while after, also
        // while the watch frames it again after Wine set its motif hints anew.
        let held = Frame {
            framed: true,
            taking_back: TakingBack::Until(now + FRAMING),
            ..Frame::mapped(false)
        };
        assert!(held.exposed(now));
        assert!(
            Frame {
                framed: false,
                ..held
            }
            .exposed(now)
        );
        assert!(!held.exposed(now + FRAMING));
        // After that, not even while it has no frame.
        let later = Frame {
            framed: false,
            ..held
        };
        assert!(!later.exposed(now + FRAMING));
        // Full screen as it mapped, as the application asked.
        assert!(!Frame::mapped(true).exposed(now));
        // Once.
        let taken = Frame {
            taken_back: true,
            ..Frame::mapped(false)
        };
        assert!(!taken.exposed(now));
        // Not while unmapped.
        assert!(!Frame::unmapped(false).exposed(now));
    }

    #[test]
    fn the_pointer_is_near_a_window_on_it_or_within_the_margin_of_it() {
        // LINE's windows as they mapped on a sway Bench's 1280 by 800 screen (ticket 62). A chat's
        // call menu, 3 pixels below the pointer that had just clicked its button.
        let call_menu = Place {
            x: 1140,
            y: 83,
            width: 139,
            height: 96,
        };
        assert!(call_menu.near((1202, 80), MENU_MARGIN));
        assert!(call_menu.near((1202, 80), 3));
        assert!(!call_menu.near((1202, 80), 2));
        // The "..." menu, which opened above its button, 6 pixels to the right of the pointer.
        let more_menu = Place {
            x: 37,
            y: 561,
            width: 124,
            height: 205,
        };
        assert!(more_menu.near((31, 765), MENU_MARGIN));
        assert!(more_menu.near((31, 765), 6));
        assert!(!more_menu.near((31, 765), 5));
        // A message's Popup, mapped at the screen's bottom right with 3 of its rows on the screen,
        // to slide up from there: near only a pointer in the screen's bottom strip beside it.
        let popup = Place {
            x: 1033,
            y: 797,
            width: 246,
            height: 60,
        };
        assert!(popup.near((1200, 799), MENU_MARGIN));
        assert!(popup.near((1200, 765), MENU_MARGIN));
        assert!(!popup.near((1200, 764), MENU_MARGIN));
        assert!(!popup.near((1000, 799), MENU_MARGIN));
        assert!(!popup.near((640, 400), MENU_MARGIN));
        assert!(!popup.near((31, 765), MENU_MARGIN));
        assert!(!popup.near((1202, 80), MENU_MARGIN));
        // A menu's place, invented, at the edges.
        let menu = Place {
            x: 1000,
            y: 86,
            width: 124,
            height: 205,
        };
        // On it, to its last pixel on each side, and no farther.
        assert!(menu.near((1000, 86), 0));
        assert!(menu.near((1123, 290), 0));
        assert!(!menu.near((1124, 290), 0));
        assert!(!menu.near((1123, 291), 0));
        assert!(!menu.near((999, 150), 0));
        assert!(!menu.near((1050, 85), 0));
        // Within the margin on each side, and no farther.
        assert!(menu.near((968, 150), 32));
        assert!(!menu.near((967, 150), 32));
        assert!(menu.near((1155, 150), 32));
        assert!(!menu.near((1156, 150), 32));
        assert!(menu.near((1050, 54), 32));
        assert!(!menu.near((1050, 53), 32));
        assert!(menu.near((1050, 322), 32));
        assert!(!menu.near((1050, 323), 32));
        // Beyond a corner: near while within the margin on both axes.
        assert!(menu.near((968, 54), 32));
        assert!(!menu.near((967, 54), 32));
        assert!(!menu.near((968, 53), 32));
        // Partly off the screen to its left and top.
        let off = Place {
            x: -100,
            y: -50,
            width: 120,
            height: 80,
        };
        assert!(off.near((0, 0), 0));
        assert!(off.near((19, 29), 0));
        assert!(!off.near((20, 29), 0));
        assert!(!off.near((19, 30), 0));
        // A window of no size is near nothing but within a margin.
        let none = Place {
            x: 10,
            y: 10,
            width: 0,
            height: 0,
        };
        assert!(!none.near((10, 10), 0));
        assert!(none.near((10, 10), 1));
        // At the ends of the numbers, without overflowing: the largest margin reaches from the
        // last place to the first, and one less does not.
        let far = Place {
            x: i32::MAX,
            y: i32::MAX,
            width: u32::MAX,
            height: u32::MAX,
        };
        assert!(far.near((i32::MAX, i32::MAX), 0));
        assert!(far.near((i32::MIN, i32::MIN), u32::MAX));
        assert!(!far.near((i32::MIN, i32::MIN), u32::MAX - 1));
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

    #[test]
    fn a_menu_that_maps_again_soon_after_it_unmapped_is_still_that_menu() {
        let now = Instant::now();
        // No unmap heard between: it never stopped showing.
        assert!(menu_kept(None, now));
        assert!(menu_kept(Some(now), now));
        assert!(menu_kept(
            Some(now),
            now + MENU_KEPT - Duration::from_millis(1)
        ));
        // Later, it is told anew.
        assert!(!menu_kept(Some(now), now + MENU_KEPT));
        assert!(!menu_kept(Some(now), now + Duration::from_secs(60)));
        // An unmap heard after the map in hand is no gap at all.
        assert!(menu_kept(Some(now + Duration::from_secs(1)), now));
    }
}
