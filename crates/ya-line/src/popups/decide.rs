//! What the Popup watch decides about the application's Popups and Shadow windows, apart
//! from where it reads and acts: from what it saw, a [`Look`], and what it saw before, what to do, a
//! list of [`Act`]s, with no display in it. The watch looks, hands the look to a [`Decider`], and
//! does what comes back.
//!
//! A look holds Structural signals only (ADR 0006): a window's identifier, whether it bypasses the
//! window manager, whether it is the application's and by which program, the window it belongs to,
//! its place and size, whether its types hold the notification type, where the pointer is, and
//! whether the watch's owner asks it to hide the Popups; never a title or a pixel. The watch can
//! write each look down as a record ([`Look::record`], `YA_LINE_POPUP_WATCH_RECORDS`), one a line in
//! the format of `docs/records.md`, and [`replay`] decides again from such records: a test replays
//! them, in milliseconds, without Wine or a display, and holds what was decided.
//!
//! The decisions are the watch's as they were before they were set apart (`popups.rs`), but for a
//! Popup that maps again, announced again since 2026-12-19: a Popup
//! hidden as it maps while the owner asks, with the windows it owns, and announced; one that maps
//! again hidden again and announced again, as LINE shows its one Popup window anew for each
//! arrival, the Supervisor's burst rule keeping the maps of one arrival to one notification (one
//! that moves may map again); a window of a Popup's shape that maps at the pointer
//! a menu, left alone, and the same menu while it maps again within [`MENU_KEPT`]; a Shadow window
//! hidden as it maps, shown again when it grows out of the rule within [`OPENING`] of being hidden;
//! a window of the application's that shows and turns into a Shadow window hidden; and the Popups
//! hidden within [`STILL_OPEN`] shown again when the owner stops asking. And, since 2026-12-21, a
//! window that mapped before it had the notification type, and stays, unmapped and mapped again
//! once it has it, at which sway gives the window the user types into the keyboard back.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::profile::{Profile, WindowClass, WindowFacts};
use crate::records::Record;
use crate::scale::BASE_DPI;

/// How soon after a menu of the application's unmapped a map of the same window is the same menu,
/// as when the application hides and shows it again as it moves it while it is open. A later map
/// is told anew by the pointer, as a window the application shows again for something else is.
pub const MENU_KEPT: Duration = Duration::from_secs(2);

/// How soon after the watch hid a window as a Shadow window a growth out of the rule shows it
/// again: a menu that opens growing grows at once, while a window that grows later may have been
/// hidden by the application meanwhile, which X does not tell of a window already unmapped.
pub const OPENING: Duration = Duration::from_secs(2);

/// How long a Popup the watch hid is taken to be open, from when the application last showed it,
/// so that it shows again once the owner stops asking. X does not tell that the application hid a
/// window already unmapped, and a Popup shown after that would stay on the screen, as the
/// application takes it for hidden. A Native notification that cannot go is known within two
/// seconds of its Popup, and a notification service that went within some five.
pub const STILL_OPEN: Duration = Duration::from_secs(10);

/// What the decisions follow, as the watch was started: the App profile whose window rules tell a
/// Popup and a Shadow window, and the duties its owner gave it.
#[derive(Debug, Clone)]
pub struct Rules {
    /// The App profile.
    pub profile: Profile,
    /// Whether to keep each override-redirect window of the application's from the keyboard's
    /// focus, as sway would give it otherwise: here, by the notification type added as it maps,
    /// and by a map anew where it came too late.
    pub no_focus: bool,
    /// Whether to hide each Shadow window of the application's.
    pub hide_shadows: bool,
    /// How far from a window of a Popup's shape, in the display's pixels, the pointer may be as the
    /// window maps for it to be a menu the user opened.
    pub menu_margin: u32,
}

/// A window's rectangle on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Place {
    /// Whether `point` lies on the rectangle grown by `margin` pixels on every side.
    pub fn near(self, (x, y): (i32, i32), margin: u32) -> bool {
        let margin = i64::from(margin);
        let left = i64::from(self.x) - margin;
        let top = i64::from(self.y) - margin;
        let right = i64::from(self.x) + i64::from(self.width) + margin;
        let bottom = i64::from(self.y) + i64::from(self.height) + margin;
        (left..right).contains(&i64::from(x)) && (top..bottom).contains(&i64::from(y))
    }
}

/// What the watch read of a window at the top level: its Structural signals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Whether its process is one of the Session's and runs the application.
    pub app: bool,
    /// The image name of that process, as the App profile's rules name programs; `None` when it is
    /// not known.
    pub image: Option<String>,
    /// The window it belongs to (`WM_TRANSIENT_FOR`); `None` for none.
    pub owner: Option<u32>,
    /// Its place and size.
    pub place: Place,
    /// Whether its types (`_NET_WM_WINDOW_TYPE`) held the notification type as it mapped, or hold
    /// it as the watch begins.
    pub notification_type: bool,
}

/// One look of the watch's: what it saw, as a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// A window mapped at the top level, with whether the owner asks for the Popups to be hidden as
    /// it does. `seen` is `None` when the window was gone before it could be read, `pointer` when
    /// the pointer was over none of the windows of the watch's screen.
    Mapped {
        window: u32,
        override_redirect: bool,
        hide: bool,
        seen: Option<Seen>,
        pointer: Option<(i32, i32)>,
    },
    /// A window the watch follows changed its size or place.
    Configured {
        window: u32,
        override_redirect: bool,
        width: u32,
        height: u32,
    },
    /// A window the watch follows unmapped.
    Unmapped { window: u32 },
    /// A window the watch follows was destroyed.
    Destroyed { window: u32 },
    /// Whether the owner asks for the Popups to be hidden, as it is now: told when it changed, and
    /// while it does not ask and something of the Popups is hidden.
    Mode { hide: bool },
    /// A window at the top level that bypasses the window manager and shows as the watch begins, as
    /// when a Supervisor started again takes the Session over.
    There { window: u32, seen: Seen },
    /// The windows at the top level that show and belong to `popup`, a Popup the watch just hid:
    /// its Shadow windows, which the application may show before it.
    Owned { popup: u32, shown: Vec<u32> },
}

/// What the watch is to do about a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    /// Unmap the window.
    Hide(u32),
    /// Map the window again.
    Show(u32),
    /// Tell the owner that a Popup came.
    Announce,
    /// Add the notification type to the window's types, which no window manager gives the keyboard's
    /// focus.
    AddNotificationType(u32),
    /// Look at the windows the Popup hidden owns that show, and hand the look back
    /// ([`Look::Owned`]).
    LookAtOwned(u32),
}

/// A Shadow window the watch hid: what it showed of itself then, and when.
#[derive(Debug, Clone)]
struct Hidden {
    facts: WindowFacts,
    at: Instant,
}

/// How thick a window is: its smaller side.
fn thickness(facts: &WindowFacts) -> u32 {
    facts.width.min(facts.height)
}

/// Whether a window the watch let show as a menu, which maps again at `now`, is still that menu:
/// `unmapped` is when it unmapped since, `None` when the watch heard of no unmap.
pub fn menu_kept(unmapped: Option<Instant>, now: Instant) -> bool {
    unmapped.is_none_or(|at| now.saturating_duration_since(at) < MENU_KEPT)
}

/// The decisions about the application's Popups and Shadow windows, with what they remember of the
/// looks before.
#[derive(Debug)]
pub struct Decider {
    rules: Rules,
    /// The Popups it hid, while they last, with when the application last showed each.
    hidden: HashMap<u32, Instant>,
    /// The windows it hid with them, while they last, with the Popup each belongs to.
    hidden_owned: HashMap<u32, u32>,
    /// The application's windows of a Popup's shape it let show as menus the user opened, while
    /// they last: `None` while one is mapped, and when it unmapped since.
    menus: HashMap<u32, Option<Instant>>,
    /// The Shadow windows it hid, while they last.
    hidden_shadows: HashMap<u32, Hidden>,
    /// The application's override-redirect windows that show, while it hides Shadow windows, with
    /// what each shows of itself: one that turns into a Shadow window as it changes size is hidden.
    shown_ors: HashMap<u32, WindowFacts>,
    /// The windows it mapped again as they had mapped without the notification type, until they map
    /// with it: once each, whatever becomes of the type.
    mapped_again: HashSet<u32>,
}

impl Decider {
    /// Decisions by `rules` that remember nothing yet, as a watch's as it begins.
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            hidden: HashMap::new(),
            hidden_owned: HashMap::new(),
            menus: HashMap::new(),
            hidden_shadows: HashMap::new(),
            shown_ors: HashMap::new(),
            mapped_again: HashSet::new(),
        }
    }

    /// The rules it decides by.
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Whether a look at `window`, other than its map, can change a decision: it is one the
    /// decisions remember.
    pub fn follows(&self, window: u32) -> bool {
        self.hidden.contains_key(&window)
            || self.hidden_owned.contains_key(&window)
            || self.menus.contains_key(&window)
            || self.hidden_shadows.contains_key(&window)
            || self.shown_ors.contains_key(&window)
            || self.mapped_again.contains(&window)
    }

    /// Whether it remembers something of the Popups as hidden, for when the owner stops asking.
    pub fn hiding_popups(&self) -> bool {
        !self.hidden.is_empty() || !self.hidden_owned.is_empty()
    }

    /// What to do about `look`, taken at `now`.
    pub fn decide(&mut self, look: &Look, now: Instant) -> Vec<Act> {
        match look {
            Look::Mapped {
                window,
                override_redirect,
                hide,
                seen,
                pointer,
            } => self.mapped(
                *window,
                *override_redirect,
                *hide,
                seen.as_ref(),
                *pointer,
                now,
            ),
            Look::Configured {
                window,
                override_redirect,
                width,
                height,
            } => self.configured(*window, *override_redirect, *width, *height, now),
            Look::Unmapped { window } => {
                self.shown_ors.remove(window);
                if let Some(unmapped) = self.menus.get_mut(window) {
                    unmapped.get_or_insert(now);
                }
                Vec::new()
            }
            Look::Destroyed { window } => {
                self.hidden.remove(window);
                self.hidden_owned.remove(window);
                self.menus.remove(window);
                self.hidden_shadows.remove(window);
                self.shown_ors.remove(window);
                self.mapped_again.remove(window);
                Vec::new()
            }
            Look::Mode { hide } => self.mode(*hide, now),
            Look::There { window, seen } => self.there(*window, seen, now),
            Look::Owned { popup, shown } => {
                if !self.hidden.contains_key(popup) {
                    return Vec::new();
                }
                shown
                    .iter()
                    .map(|window| {
                        self.hidden_owned.insert(*window, *popup);
                        Act::Hide(*window)
                    })
                    .collect()
            }
        }
    }

    /// What a window of `seen`'s shows of itself to the App profile's rules.
    fn facts(override_redirect: bool, seen: &Seen) -> WindowFacts {
        WindowFacts {
            override_redirect,
            transient: seen.owner.is_some(),
            width: seen.place.width,
            height: seen.place.height,
            image: seen.image.clone(),
        }
    }

    /// A window mapped at the top level: a Popup of the application's is announced, and hidden
    /// while the owner asks; a window a hidden Popup owns is hidden with it; a Shadow window is
    /// hidden; a window of a Popup's shape that is a menu the user opened is neither hidden nor
    /// announced. One that stays, and that mapped before it had the type that keeps it from the
    /// keyboard's focus, has it by now, and is mapped again without it.
    fn mapped(
        &mut self,
        window: u32,
        override_redirect: bool,
        hide: bool,
        seen: Option<&Seen>,
        pointer: Option<(i32, i32)>,
        now: Instant,
    ) -> Vec<Act> {
        let mut acts = Vec::new();
        if !override_redirect {
            // A window the window manager manages is no Popup and no Shadow window, and the only
            // duty there is for one, hiding what a hidden Popup owns, is for while Popups are.
            self.hidden_shadows.remove(&window);
            self.shown_ors.remove(&window);
            if !hide {
                return acts;
            }
        }
        if let Some(shown) = self.hidden.get_mut(&window) {
            // Mapped again: LINE shows its one Popup window anew for each arrival, so it is
            // announced again. The maps of one arrival, as an application that moves its Popup may
            // have Wine make, come within the Supervisor's burst, which sends one notification.
            *shown = now;
            if hide {
                acts.push(Act::Hide(window));
            }
            acts.push(Act::Announce);
            return acts;
        }
        let Some(seen) = seen else {
            return acts;
        };
        let facts = Self::facts(override_redirect, seen);
        let class = self.rules.profile.classify(&facts);
        // Whether it is the application's, as far as a duty concerns an override-redirect window.
        let concerned =
            self.rules.no_focus || self.rules.hide_shadows || class == WindowClass::Popup;
        let ours = override_redirect && concerned && seen.app;
        // First of all: a window that maps without the type, too late for this map, has it for the
        // next.
        let late = self.rules.no_focus && ours && !seen.notification_type;
        if late {
            acts.push(Act::AddNotificationType(window));
        } else {
            self.mapped_again.remove(&window);
        }
        // Told again at each map, as Wine maps a Shadow window again when its window shows again.
        if self.rules.hide_shadows && ours && class == WindowClass::Shadow {
            acts.push(self.hide_shadow(window, facts, now));
            return acts;
        }
        self.hidden_shadows.remove(&window);
        if hide && let Some(popup) = seen.owner.filter(|owner| self.hidden.contains_key(owner)) {
            self.hidden_owned.insert(window, popup);
            acts.push(Act::Hide(window));
            return acts;
        }
        if class == WindowClass::Popup && ours {
            if self.is_menu(window, seen.place, pointer, now) {
                self.menus.insert(window, None);
            } else {
                if hide {
                    self.hidden.insert(window, now);
                    acts.push(Act::Hide(window));
                    acts.push(Act::LookAtOwned(window));
                }
                acts.push(Act::Announce);
                if hide {
                    return acts;
                }
            }
        }
        // Followed while it shows, so that it is hidden should it turn into a Shadow window.
        if self.rules.hide_shadows && ours {
            self.shown_ors.insert(window, facts);
        }
        // The next map: sway gave the window the keyboard's focus as it mapped, and gives it back
        // as the window unmaps.
        if late && self.mapped_again.insert(window) {
            acts.extend([Act::Hide(window), Act::Show(window)]);
        }
        acts
    }

    /// Whether `window`, a window of the application's of a Popup's shape that maps at `place`, is
    /// a menu the user opened: one that maps with the pointer on it or within the margin of it, as
    /// a menu opens where the user just clicked, or a menu that maps again within [`MENU_KEPT`] of
    /// unmapping, as one the application moves while it is open may.
    fn is_menu(
        &mut self,
        window: u32,
        place: Place,
        pointer: Option<(i32, i32)>,
        now: Instant,
    ) -> bool {
        let kept = self
            .menus
            .remove(&window)
            .is_some_and(|unmapped| menu_kept(unmapped, now));
        kept || pointer.is_some_and(|pointer| place.near(pointer, self.rules.menu_margin))
    }

    /// Hides `window`, a Shadow window of the application's that shows, keeping what it showed of
    /// itself and when.
    fn hide_shadow(&mut self, window: u32, facts: WindowFacts, now: Instant) -> Act {
        self.shown_ors.remove(&window);
        self.hidden_shadows
            .insert(window, Hidden { facts, at: now });
        Act::Hide(window)
    }

    /// A window at the top level changed its size or place. A Shadow window it hid that grows
    /// thicker out of the App profile's rule within [`OPENING`] of being hidden, as a menu the
    /// application first made thin would, shows again; one that grows later stays hidden, as the
    /// application may have hidden it meanwhile; one made smaller stays hidden, so that it does
    /// not show as it grows back. A window of the application's that shows and turns into a
    /// Shadow window is hidden.
    fn configured(
        &mut self,
        window: u32,
        override_redirect: bool,
        width: u32,
        height: u32,
        now: Instant,
    ) -> Vec<Act> {
        let grown = |was: &WindowFacts| WindowFacts {
            override_redirect,
            transient: was.transient,
            width,
            height,
            image: was.image.clone(),
        };
        if let Some(hidden) = self.hidden_shadows.get(&window) {
            let facts = grown(&hidden.facts);
            if thickness(&facts) > thickness(&hidden.facts)
                && now.saturating_duration_since(hidden.at) < OPENING
                && self.rules.profile.classify(&facts) != WindowClass::Shadow
            {
                self.hidden_shadows.remove(&window);
                self.shown_ors.insert(window, facts);
                return vec![Act::Show(window)];
            }
            return Vec::new();
        }
        if let Some(seen) = self.shown_ors.get(&window) {
            let facts = grown(seen);
            if self.rules.profile.classify(&facts) == WindowClass::Shadow {
                return vec![self.hide_shadow(window, facts, now)];
            }
            self.shown_ors.insert(window, facts);
        }
        Vec::new()
    }

    /// The owner asks, or no longer asks, for the Popups to be hidden: once it no longer does, the
    /// Popups the application showed within [`STILL_OPEN`] show again, and after them the windows
    /// hidden with them, but a Shadow window, which stays hidden while Shadow windows are. The
    /// others stay as they are, and are forgotten.
    fn mode(&mut self, hide: bool, now: Instant) -> Vec<Act> {
        if hide {
            return Vec::new();
        }
        let mut popups = std::mem::take(&mut self.hidden);
        popups.retain(|_, shown| now.saturating_duration_since(*shown) < STILL_OPEN);
        let mut owned = std::mem::take(&mut self.hidden_owned);
        owned.retain(|_, popup| popups.contains_key(popup));
        popups
            .into_keys()
            .chain(owned.into_keys())
            .filter(|window| !self.hidden_shadows.contains_key(window))
            .map(Act::Show)
            .collect()
    }

    /// A window that shows as the watch begins: a Shadow window of the application's is hidden, and
    /// the application's other override-redirect windows are followed, while Shadow windows are
    /// hidden.
    fn there(&mut self, window: u32, seen: &Seen, now: Instant) -> Vec<Act> {
        if !self.rules.hide_shadows || !seen.app {
            return Vec::new();
        }
        let facts = Self::facts(true, seen);
        if self.rules.profile.classify(&facts) == WindowClass::Shadow {
            return vec![self.hide_shadow(window, facts, now)];
        }
        self.shown_ors.insert(window, facts);
        Vec::new()
    }
}

/// The record kind that begins a watch's records, with the rules it decides by.
pub const WATCH_RECORD: &str = "watch";

/// The record of a watch that begins with `rules`, `at` the time it began.
pub fn watch_record(rules: &Rules) -> Record {
    Record::new(WATCH_RECORD)
        .field("at", "0")
        .field("profile", &rules.profile.id)
        .field("no-focus", yes(rules.no_focus))
        .field("hide-shadows", yes(rules.hide_shadows))
        .field("menu-margin", rules.menu_margin.to_string())
        .field("dpi", rules.profile.dpi.to_string())
}

fn yes(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn window_id(window: u32) -> String {
    format!("{window:#x}")
}

/// Adds a window's Structural signals to `record`.
fn with_seen(mut record: Record, seen: &Seen) -> Record {
    record.push("app", yes(seen.app));
    if let Some(image) = &seen.image {
        record.push("image", image);
    }
    if let Some(owner) = seen.owner {
        record.push("owner", window_id(owner));
    }
    record.push("x", seen.place.x.to_string());
    record.push("y", seen.place.y.to_string());
    record.push("width", seen.place.width.to_string());
    record.push("height", seen.place.height.to_string());
    record.push("notification-type", yes(seen.notification_type));
    record
}

impl Look {
    /// The look as a record, `at` milliseconds after the watch began: its kind, and its values,
    /// Structural signals only.
    pub fn record(&self, at: Duration) -> Record {
        let at = at.as_millis().to_string();
        match self {
            Look::Mapped {
                window,
                override_redirect,
                hide,
                seen,
                pointer,
            } => {
                let mut record = Record::new("mapped")
                    .field("at", at)
                    .field("window", window_id(*window))
                    .field("override-redirect", yes(*override_redirect))
                    .field("hide", yes(*hide));
                match seen {
                    Some(seen) => record = with_seen(record, seen),
                    None => record.push("gone", "yes"),
                }
                if let Some((x, y)) = pointer {
                    record.push("pointer", format!("{x},{y}"));
                }
                record
            }
            Look::Configured {
                window,
                override_redirect,
                width,
                height,
            } => Record::new("configured")
                .field("at", at)
                .field("window", window_id(*window))
                .field("override-redirect", yes(*override_redirect))
                .field("width", width.to_string())
                .field("height", height.to_string()),
            Look::Unmapped { window } => Record::new("unmapped")
                .field("at", at)
                .field("window", window_id(*window)),
            Look::Destroyed { window } => Record::new("destroyed")
                .field("at", at)
                .field("window", window_id(*window)),
            Look::Mode { hide } => Record::new("mode")
                .field("at", at)
                .field("hide", yes(*hide)),
            Look::There { window, seen } => with_seen(
                Record::new("there")
                    .field("at", at)
                    .field("window", window_id(*window)),
                seen,
            ),
            Look::Owned { popup, shown } => Record::new("owned")
                .field("at", at)
                .field("popup", window_id(*popup))
                .field(
                    "shown",
                    shown
                        .iter()
                        .map(|w| window_id(*w))
                        .collect::<Vec<_>>()
                        .join(","),
                ),
        }
    }

    /// The look a record holds, and when it was taken, after the watch began; `None` for a record
    /// of another kind, or one that is not whole.
    pub fn from_record(record: &Record) -> Option<(Duration, Look)> {
        let at = Duration::from_millis(record.get("at")?.parse().ok()?);
        let window = || parse_window(record.get("window")?);
        let flag = |key: &str| match record.get(key)? {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        };
        let number = |key: &str| record.get(key)?.parse::<u32>().ok();
        let look = match record.kind() {
            "mapped" => Look::Mapped {
                window: window()?,
                override_redirect: flag("override-redirect")?,
                hide: flag("hide")?,
                seen: if record.get("gone") == Some("yes") {
                    None
                } else {
                    Some(seen_in(record)?)
                },
                pointer: match record.get("pointer") {
                    None => None,
                    Some(text) => {
                        let (x, y) = text.split_once(',')?;
                        Some((x.parse().ok()?, y.parse().ok()?))
                    }
                },
            },
            "configured" => Look::Configured {
                window: window()?,
                override_redirect: flag("override-redirect")?,
                width: number("width")?,
                height: number("height")?,
            },
            "unmapped" => Look::Unmapped { window: window()? },
            "destroyed" => Look::Destroyed { window: window()? },
            "mode" => Look::Mode {
                hide: flag("hide")?,
            },
            "there" => Look::There {
                window: window()?,
                seen: seen_in(record)?,
            },
            "owned" => Look::Owned {
                popup: parse_window(record.get("popup")?)?,
                shown: record
                    .get("shown")?
                    .split(',')
                    .filter(|w| !w.is_empty())
                    .map(parse_window)
                    .collect::<Option<_>>()?,
            },
            _ => return None,
        };
        Some((at, look))
    }
}

/// A window's identifier as a record writes it: hexadecimal after `0x`, or decimal.
fn parse_window(text: &str) -> Option<u32> {
    match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// A window's Structural signals as `record` holds them.
fn seen_in(record: &Record) -> Option<Seen> {
    let number = |key: &str| record.get(key)?.parse::<i64>().ok();
    Some(Seen {
        app: record.get("app")? == "yes",
        image: record.get("image").map(str::to_owned),
        owner: match record.get("owner") {
            None => None,
            Some(owner) => Some(parse_window(owner)?),
        },
        place: Place {
            x: i32::try_from(number("x")?).ok()?,
            y: i32::try_from(number("y")?).ok()?,
            width: u32::try_from(number("width")?).ok()?,
            height: u32::try_from(number("height")?).ok()?,
        },
        notification_type: record.get("notification-type")? == "yes",
    })
}

/// One decision of a replay: the look, when it was taken after its watch began, and what was
/// decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decided {
    pub at: Duration,
    pub look: Look,
    pub acts: Vec<Act>,
}

/// Decides again from the records a watch wrote (`text`, a record a line): each `watch` record
/// begins anew with its rules, and each look after it is decided in order, at the time it was
/// taken. Lines that are no records are passed over; a record of a look before any `watch` record,
/// or one that is not whole, fails.
pub fn replay(text: &str) -> Result<Vec<Decided>, String> {
    let base = Instant::now();
    let mut decider: Option<Decider> = None;
    let mut decided = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let crate::records::Line::Record(record) = crate::records::parse_line(line) else {
            continue;
        };
        if record.is(WATCH_RECORD) {
            decider = Some(Decider::new(rules_in(&record).ok_or_else(|| {
                format!("line {}: a watch record without its rules", number + 1)
            })?));
            continue;
        }
        let (at, look) = Look::from_record(&record)
            .ok_or_else(|| format!("line {}: no look: {line}", number + 1))?;
        let decider = decider
            .as_mut()
            .ok_or_else(|| format!("line {}: a look before any watch began", number + 1))?;
        let acts = decider.decide(&look, base + at);
        decided.push(Decided { at, look, acts });
    }
    Ok(decided)
}

/// The rules a `watch` record holds. One without a DPI was written before the record had it: 96.
fn rules_in(record: &Record) -> Option<Rules> {
    let flag = |key: &str| match record.get(key)? {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    };
    let dpi = match record.get("dpi") {
        None => BASE_DPI,
        Some(dpi) => dpi.parse().ok()?,
    };
    Some(Rules {
        profile: Profile::built_in(record.get("profile")?)?.drawn_at(dpi),
        no_focus: flag("no-focus")?,
        hide_shadows: flag("hide-shadows")?,
        menu_margin: record.get("menu-margin")?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::popups::MENU_MARGIN;
    use crate::supervisor::Arrivals;

    /// The decisions a replay of `records` makes, one a look.
    fn replayed(records: &str) -> Vec<Decided> {
        replay(records).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The decisions of each look, in order.
    fn acts(decided: &[Decided]) -> Vec<Vec<Act>> {
        decided.iter().map(|d| d.acts.clone()).collect()
    }

    /// How many Native notifications the announcements of `decided` bring by the burst rule.
    fn notifications(decided: &[Decided]) -> usize {
        let base = Instant::now();
        let mut arrivals = Arrivals::default();
        decided
            .iter()
            .filter(|d| d.acts.contains(&Act::Announce))
            .filter(|d| arrivals.notifies(base + d.at))
            .count()
    }

    #[test]
    fn a_message_popup_is_hidden_and_announced_in_native_mode() {
        // LINE's message Popup as it slid up from the screen's bottom right on a sway Bench of 1280
        // by 800, with the pointer elsewhere, in native mode; its two Shadow windows
        // showed before it.
        let decided = replayed(
            "@@watch at=0 profile=line no-focus=yes hide-shadows=yes menu-margin=32\n\
             @@mode at=5 hide=yes\n\
             @@mapped at=1000 window=0x1a00021 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=1033 y=797 width=246 height=60 notification-type=no pointer=640,400\n\
             @@owned at=1001 popup=0x1a00021 shown=0x1a00022,0x1a00023\n\
             @@configured at=1100 window=0x1a00021 override-redirect=yes width=246 height=60\n\
             @@unmapped at=1101 window=0x1a00021\n",
        );
        assert_eq!(
            acts(&decided),
            [
                vec![],
                vec![
                    Act::AddNotificationType(0x1a00021),
                    Act::Hide(0x1a00021),
                    Act::LookAtOwned(0x1a00021),
                    Act::Announce,
                ],
                vec![Act::Hide(0x1a00022), Act::Hide(0x1a00023)],
                vec![],
                vec![],
            ]
        );
        assert_eq!(notifications(&decided), 1);
    }

    #[test]
    fn a_window_that_mapped_before_it_had_the_type_sway_gives_no_focus_is_mapped_again_once() {
        // A Popup left to show, and one of its Shadow windows, left to show as well, on sway: each
        // mapped before the type came, and with it as it was mapped again. A second Shadow window
        // had it in time, and a third never holds it, whatever is asked.
        let mapped = |at: u32, window: &str, size: &str, held: &str| {
            format!(
                "@@mapped at={at} window={window} override-redirect=yes hide=no app=yes \
                 image=LINE.exe {size} notification-type={held} pointer=640,400\n"
            )
        };
        let popup = "x=1033 y=740 width=246 height=60";
        let shadow = "owner=0x1a00021 x=1021 y=740 width=12 height=60";
        let decided = replayed(&format!(
            "@@watch at=0 profile=line no-focus=yes hide-shadows=no menu-margin=32\n\
             {}@@unmapped at=1001 window=0x1a00021\n{}{}@@unmapped at=1003 window=0x1a00022\n\
             {}{}{}{}@@destroyed at=1009 window=0x1a00024\n{}",
            mapped(1000, "0x1a00021", popup, "no"),
            mapped(1001, "0x1a00021", popup, "yes"),
            mapped(1002, "0x1a00022", shadow, "no"),
            mapped(1003, "0x1a00022", shadow, "yes"),
            mapped(1004, "0x1a00023", shadow, "yes"),
            mapped(1005, "0x1a00024", shadow, "no"),
            mapped(1006, "0x1a00024", shadow, "no"),
            mapped(1010, "0x1a00024", shadow, "no"),
        ));
        let again = |window: u32| {
            vec![
                Act::AddNotificationType(window),
                Act::Hide(window),
                Act::Show(window),
            ]
        };
        assert_eq!(
            acts(&decided),
            [
                vec![
                    Act::AddNotificationType(0x1a00021),
                    Act::Announce,
                    Act::Hide(0x1a00021),
                    Act::Show(0x1a00021),
                ],
                vec![],
                vec![Act::Announce],
                again(0x1a00022),
                vec![],
                vec![],
                vec![],
                again(0x1a00024),
                vec![Act::AddNotificationType(0x1a00024)],
                vec![],
                again(0x1a00024),
            ]
        );
        // One arrival, for all that it mapped twice.
        assert_eq!(notifications(&decided), 1);
    }

    #[test]
    fn a_menu_at_the_pointer_is_left_alone_and_a_popup_away_from_it_is_not() {
        // LINE's windows of a Popup's shape on a sway Bench of 1280 by 800, in native
        // mode: the "..." menu, which opened above its button 6 pixels beside the pointer; a chat's
        // call menu, 3 pixels below it; and a message's Popup, with the pointer elsewhere.
        let decided = replayed(
            "@@watch at=0 profile=line no-focus=no hide-shadows=yes menu-margin=32\n\
             @@mapped at=1000 window=0x2a00010 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=36 y=562 width=124 height=205 notification-type=no pointer=30,766\n\
             @@mapped at=5000 window=0x2a00030 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=1140 y=83 width=139 height=96 notification-type=no pointer=1202,80\n\
             @@mapped at=9000 window=0x2a00050 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=1033 y=797 width=246 height=60 notification-type=no pointer=640,400\n",
        );
        assert_eq!(
            acts(&decided),
            [
                vec![],
                vec![],
                vec![
                    Act::Hide(0x2a00050),
                    Act::LookAtOwned(0x2a00050),
                    Act::Announce
                ],
            ]
        );
        assert_eq!(notifications(&decided), 1);
    }

    #[test]
    fn a_menu_that_maps_again_soon_is_the_same_menu_and_later_is_told_anew() {
        // The "..." menu, moved by the application while it is open: hidden and shown again with
        // the pointer away within two seconds, it is the menu still; shown again later, with the
        // pointer away, it is a Popup.
        let decided = replayed(
            "@@watch at=0 profile=line no-focus=no hide-shadows=yes menu-margin=32\n\
             @@mapped at=1000 window=0x2a00010 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=36 y=562 width=124 height=205 notification-type=no pointer=30,766\n\
             @@unmapped at=1500 window=0x2a00010\n\
             @@mapped at=3499 window=0x2a00010 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=44 y=562 width=124 height=205 notification-type=no pointer=640,400\n\
             @@unmapped at=4000 window=0x2a00010\n\
             @@mapped at=6000 window=0x2a00010 override-redirect=yes hide=yes app=yes \
             image=LINE.exe x=44 y=562 width=124 height=205 notification-type=no pointer=640,400\n",
        );
        assert_eq!(
            acts(&decided),
            [
                vec![],
                vec![],
                vec![],
                vec![],
                vec![
                    Act::Hide(0x2a00010),
                    Act::LookAtOwned(0x2a00010),
                    Act::Announce
                ],
            ]
        );
    }

    #[test]
    fn shadow_windows_are_hidden_and_one_that_thickens_out_of_the_rule_shows_again() {
        // The Stand-in's Shadow windows, 12 pixels wide and owned by their window, and its strip,
        // a window as thin as one that grows as a menu opening would (`tests/shadows.rs`).
        let decided = replayed(
            "@@watch at=0 profile=stand-in no-focus=no hide-shadows=yes menu-margin=32\n\
             @@mapped at=100 window=0x3000011 override-redirect=yes hide=no app=yes \
             image=stand-in.exe owner=0x3000010 x=88 y=88 width=12 height=500 \
             notification-type=no pointer=640,400\n\
             @@mapped at=200 window=0x3000020 override-redirect=yes hide=no app=yes \
             image=stand-in.exe owner=0x3000010 x=300 y=300 width=200 height=12 \
             notification-type=no pointer=640,400\n\
             @@configured at=900 window=0x3000020 override-redirect=yes width=200 height=120\n\
             @@configured at=1000 window=0x3000020 override-redirect=yes width=200 height=12\n\
             @@configured at=1100 window=0x3000020 override-redirect=yes width=100 height=8\n\
             @@configured at=1200 window=0x3000020 override-redirect=yes width=200 height=12\n\
             @@configured at=5000 window=0x3000011 override-redirect=yes width=124 height=500\n\
             @@mapped at=6000 window=0x3000011 override-redirect=yes hide=no app=yes \
             image=stand-in.exe owner=0x3000010 x=88 y=88 width=12 height=500 \
             notification-type=no pointer=640,400\n\
             @@mapped at=7000 window=0x3000040 override-redirect=yes hide=no app=no \
             image=stand-in.exe owner=0x3000030 x=88 y=88 width=12 height=500 \
             notification-type=no pointer=640,400\n",
        );
        assert_eq!(
            acts(&decided),
            [
                // A Shadow window, hidden as it maps.
                vec![Act::Hide(0x3000011)],
                // The strip, hidden as it maps, shown as it grows thicker at once, hidden as it
                // turns as thin again; made smaller, it stays hidden, and so it does as it grows
                // back.
                vec![Act::Hide(0x3000020)],
                vec![Act::Show(0x3000020)],
                vec![Act::Hide(0x3000020)],
                vec![],
                vec![],
                // Grown later than a moment after it was hidden: hidden still.
                vec![],
                // Mapped again as its window shows again: hidden again.
                vec![Act::Hide(0x3000011)],
                // Another program's: left alone.
                vec![],
            ]
        );
    }

    #[test]
    fn a_hidden_popup_mapped_again_is_hidden_again_and_announced_within_its_burst() {
        let decided = replayed(
            "@@watch at=0 profile=stand-in no-focus=no hide-shadows=yes menu-margin=32\n\
             @@mapped at=1000 window=0x4000010 override-redirect=yes hide=yes app=yes \
             image=stand-in.exe x=1000 y=700 width=300 height=80 notification-type=yes \
             pointer=640,400\n\
             @@owned at=1001 popup=0x4000010 shown=\"\"\n\
             @@unmapped at=1002 window=0x4000010\n\
             @@mapped at=1500 window=0x4000010 override-redirect=yes hide=yes app=yes \
             image=stand-in.exe x=1008 y=700 width=300 height=80 notification-type=yes \
             pointer=640,400\n\
             @@mapped at=1600 window=0x4000011 override-redirect=no hide=yes app=yes \
             image=stand-in.exe owner=0x4000010 x=1008 y=600 width=300 height=80 \
             notification-type=no pointer=640,400\n\
             @@mode at=2000 hide=no\n\
             @@mapped at=3000 window=0x4000010 override-redirect=yes hide=no app=yes \
             image=stand-in.exe x=1008 y=700 width=300 height=80 notification-type=yes \
             pointer=640,400\n",
        );
        let shown: HashSet<Act> = decided[5].acts.iter().copied().collect();
        assert_eq!(
            acts(&decided)[..5],
            [
                vec![
                    Act::Hide(0x4000010),
                    Act::LookAtOwned(0x4000010),
                    Act::Announce
                ],
                vec![],
                vec![],
                // Mapped again, as an application that moves its Popup may have Wine do: announced,
                // within the burst of its first map.
                vec![Act::Hide(0x4000010), Act::Announce],
                // A window the hidden Popup owns, hidden with it.
                vec![Act::Hide(0x4000011)],
            ]
        );
        // The owner stops asking: what was hidden shows again, and a Popup that maps then is
        // announced and shows.
        assert_eq!(
            shown,
            HashSet::from([Act::Show(0x4000010), Act::Show(0x4000011)])
        );
        assert_eq!(decided[6].acts, [Act::Announce]);
        assert_eq!(notifications(&decided), 1);
    }

    #[test]
    fn a_hidden_popup_shows_again_only_while_the_application_may_have_it_open() {
        // One Popup window for every arrival, as LINE has it, here for one at 1 second and one at
        // 60, with a window it owns; the owner stops asking at `at`, and is told twice.
        let shown = |at: u32| {
            let decided = replayed(&format!(
                "@@watch at=0 profile=stand-in no-focus=no hide-shadows=no menu-margin=32\n\
                 @@mapped at=1000 window=0x4200010 override-redirect=yes hide=yes app=yes \
                 image=stand-in.exe x=1000 y=700 width=300 height=80 notification-type=yes \
                 pointer=640,400\n\
                 @@owned at=1001 popup=0x4200010 shown=0x4200011\n\
                 @@mapped at=60000 window=0x4200010 override-redirect=yes hide=yes app=yes \
                 image=stand-in.exe x=1000 y=700 width=300 height=80 notification-type=yes \
                 pointer=640,400\n\
                 @@mode at={at} hide=no\n\
                 @@mode at={} hide=no\n",
                at + 200
            ));
            assert!(decided[4].acts.is_empty(), "{decided:?}");
            decided[3].acts.iter().copied().collect::<HashSet<Act>>()
        };
        // Moments after it came last, as when its notification fails: the Popup and its window.
        assert_eq!(
            shown(62_000),
            HashSet::from([Act::Show(0x4200010), Act::Show(0x4200011)])
        );
        // An hour later the application has long closed it, which X tells of no hidden window.
        assert_eq!(shown(3_600_000), HashSet::new());
    }

    #[test]
    fn a_popup_window_shown_again_for_a_later_arrival_brings_another_notification() {
        // As LINE does (2026-12-19): one Popup window for every arrival, hidden as it maps, mapped
        // again for the next message twenty seconds later, and once more within that burst.
        let popup = |at: u32| {
            format!(
                "@@mapped at={at} window=0x4100010 override-redirect=yes hide=yes app=yes \
                 image=stand-in.exe x=1000 y=700 width=300 height=80 notification-type=yes \
                 pointer=640,400\n"
            )
        };
        let mut records = String::from(
            "@@watch at=0 profile=stand-in no-focus=no hide-shadows=yes menu-margin=32\n",
        );
        records.push_str(&popup(1000));
        records.push_str("@@owned at=1001 popup=0x4100010 shown=\"\"\n");
        records.push_str("@@unmapped at=1002 window=0x4100010\n");
        records.push_str(&popup(21_000));
        records.push_str("@@unmapped at=21001 window=0x4100010\n");
        records.push_str(&popup(24_000));
        let decided = replayed(&records);
        assert_eq!(
            acts(&decided),
            [
                vec![
                    Act::Hide(0x4100010),
                    Act::LookAtOwned(0x4100010),
                    Act::Announce
                ],
                vec![],
                vec![],
                vec![Act::Hide(0x4100010), Act::Announce],
                vec![],
                vec![Act::Hide(0x4100010), Act::Announce],
            ]
        );
        assert_eq!(notifications(&decided), 2);
    }

    #[test]
    fn a_burst_of_popups_brings_one_notification_and_a_popup_after_it_another() {
        // Five Popups less than ten seconds apart, then one ten seconds after the last: a burst
        // lasts while arrivals come less than ten seconds apart.
        let popup = |at: u32, window: u32| {
            format!(
                "@@mapped at={at} window={window:#x} override-redirect=yes hide=yes app=yes \
                 image=stand-in.exe x=1000 y=700 width=300 height=80 notification-type=yes \
                 pointer=640,400\n"
            )
        };
        let mut records = String::from(
            "@@watch at=0 profile=stand-in no-focus=no hide-shadows=yes menu-margin=32\n",
        );
        for (i, at) in [1000, 2000, 10_999, 20_000, 29_999].into_iter().enumerate() {
            records.push_str(&popup(at, 0x5000010 + i as u32));
        }
        records.push_str(&popup(39_999, 0x5000020));
        let decided = replayed(&records);
        assert!(decided.iter().all(|d| d.acts.contains(&Act::Announce)));
        assert_eq!(notifications(&decided), 2);
    }

    #[test]
    fn in_both_modes_a_popup_shows_announced_and_a_menu_at_the_pointer_is_not_announced() {
        // `both`: the owner does not ask for the Popups to be hidden. The Stand-in's More menu,
        // opened by a click 14 pixels above it (`tests/notifications.rs`), and a Popup with the
        // pointer away.
        let decided = replayed(
            "@@watch at=0 profile=stand-in no-focus=no hide-shadows=yes menu-margin=32\n\
             @@mapped at=1000 window=0x6000020 override-redirect=yes hide=no app=yes \
             image=stand-in.exe x=40 y=120 width=124 height=205 notification-type=yes \
             pointer=60,106\n\
             @@mapped at=2000 window=0x6000010 override-redirect=yes hide=no app=yes \
             image=stand-in.exe x=1000 y=700 width=300 height=80 notification-type=yes \
             pointer=640,400\n",
        );
        assert_eq!(acts(&decided), [vec![], vec![Act::Announce]]);
        assert_eq!(notifications(&decided), 1);
    }

    #[test]
    fn a_shadow_window_there_as_the_watch_begins_is_hidden() {
        let decided = replayed(
            "@@watch at=0 profile=stand-in no-focus=no hide-shadows=yes menu-margin=32\n\
             @@there at=1 window=0x7000011 app=yes image=stand-in.exe owner=0x7000010 x=88 y=88 \
             width=12 height=500 notification-type=no\n\
             @@there at=2 window=0x7000012 app=yes image=stand-in.exe owner=0x7000010 x=300 \
             y=300 width=300 height=80 notification-type=no\n\
             @@there at=3 window=0x7000021 app=no image=stand-in.exe owner=0x7000020 x=88 y=88 \
             width=12 height=500 notification-type=no\n\
             @@configured at=50 window=0x7000012 override-redirect=yes width=300 height=12\n",
        );
        assert_eq!(
            acts(&decided),
            [
                vec![Act::Hide(0x7000011)],
                vec![],
                vec![],
                vec![Act::Hide(0x7000012)]
            ]
        );
    }

    #[test]
    fn a_bench_runs_records_replay_to_its_popups_hidden_and_its_menus_left_alone() {
        // What the watch saw in `tests/notifications.rs`'s X11 Bench in native mode, as it wrote it
        // (2026-12-19, `YA_LINE_TEST_WATCH_RECORDS`), from its start to the Session's end: the
        // Stand-in's More menu opened by a click 14 pixels above it, moved with the pointer away,
        // and opened again; five Popups, four in a burst, each with the four Shadow windows it
        // owns, all moved once; and other programs' windows.
        let decided = replayed(include_str!("records/notifications-native-x11.records"));
        let menus = [0x1400010, 0x1400011];
        let popups = [0x1400012, 0x140001f, 0x140002c, 0x1400039, 0x1400046];
        let mut announced = Vec::new();
        for d in &decided {
            let Look::Mapped {
                window,
                seen: Some(seen),
                ..
            } = &d.look
            else {
                continue;
            };
            if d.acts.contains(&Act::Announce) {
                announced.push(*window);
            }
            if menus.contains(window) || !seen.app {
                assert!(d.acts.is_empty(), "{d:?}");
            } else if popups.contains(window) {
                assert!(d.acts.contains(&Act::Hide(*window)), "{d:?}");
            } else if seen.owner.is_some_and(|owner| popups.contains(&owner)) {
                assert_eq!(d.acts, [Act::Hide(*window)], "{d:?}");
            } else {
                assert!(d.acts.is_empty(), "{d:?}");
            }
        }
        // Each Popup announced as it first mapped, and the four the Stand-in moved again as they
        // mapped again; two Native notifications by the burst rule: one for the four and their
        // maps again, one for the fifth, thirteen seconds after those.
        let mut first = Vec::new();
        for window in &announced {
            if !first.contains(window) {
                first.push(*window);
            }
        }
        assert_eq!(first, popups);
        assert_eq!(announced.len(), popups.len() + 4);
        assert_eq!(notifications(&decided), 2);
    }

    #[test]
    fn each_look_reads_back_from_its_record() {
        let seen = Seen {
            app: true,
            image: Some("LINE.exe".to_owned()),
            owner: Some(0x1a00001),
            place: Place {
                x: -4,
                y: 797,
                width: 246,
                height: 60,
            },
            notification_type: false,
        };
        let looks = [
            Look::Mapped {
                window: 0x1a00021,
                override_redirect: true,
                hide: true,
                seen: Some(seen.clone()),
                pointer: Some((640, -1)),
            },
            Look::Mapped {
                window: 7,
                override_redirect: false,
                hide: false,
                seen: None,
                pointer: None,
            },
            Look::Mapped {
                window: 8,
                override_redirect: true,
                hide: false,
                seen: Some(Seen {
                    app: false,
                    image: None,
                    owner: None,
                    ..seen.clone()
                }),
                pointer: None,
            },
            Look::Configured {
                window: 9,
                override_redirect: true,
                width: 12,
                height: 500,
            },
            Look::Unmapped { window: 10 },
            Look::Destroyed { window: 11 },
            Look::Mode { hide: true },
            Look::There { window: 12, seen },
            Look::Owned {
                popup: 13,
                shown: vec![14, 15],
            },
            Look::Owned {
                popup: 16,
                shown: vec![],
            },
        ];
        for (i, look) in looks.iter().enumerate() {
            let at = Duration::from_millis(1234 + i as u64);
            let line = look.record(at).to_line();
            let crate::records::Line::Record(record) = crate::records::parse_line(&line) else {
                panic!("no record: {line}");
            };
            assert_eq!(
                Look::from_record(&record),
                Some((at, look.clone())),
                "{line}"
            );
        }
        // What a record holds: Structural signals, and nothing else.
        assert_eq!(
            looks[0].record(Duration::from_millis(1500)).to_line(),
            "@@mapped at=1500 window=0x1a00021 override-redirect=yes hide=yes app=yes \
             image=LINE.exe owner=0x1a00001 x=-4 y=797 width=246 height=60 \
             notification-type=no pointer=640,-1"
        );
    }

    #[test]
    fn the_shadow_windows_of_a_larger_display_scale_are_hidden_too() {
        // Those of a dialog of the photo viewer's at 125 percent, an edge and a corner, a quarter
        // thicker than the 20 pixels the App profile says at 96 DPI; by a record without the DPI,
        // they are none.
        let decided = |dpi: &str| {
            acts(&replayed(&format!(
                "@@watch at=0 profile=line no-focus=no hide-shadows=yes menu-margin=40{dpi}\n\
                 @@mapped at=100 window=0x4000011 override-redirect=yes hide=no app=yes \
                 image=LineMediaPlayer.exe owner=0x4000010 x=627 y=302 width=350 height=25 \
                 notification-type=yes pointer=640,400\n\
                 @@mapped at=101 window=0x4000012 override-redirect=yes hide=no app=yes \
                 image=LineMediaPlayer.exe owner=0x4000010 x=602 y=302 width=25 height=25 \
                 notification-type=yes pointer=640,400\n"
            )))
        };
        assert_eq!(
            decided(" dpi=120"),
            [vec![Act::Hide(0x4000011)], vec![Act::Hide(0x4000012)]]
        );
        assert_eq!(decided(""), [vec![], vec![]]);
    }

    #[test]
    fn a_watchs_record_holds_the_rules_it_decides_by() {
        let rules = Rules {
            profile: Profile::built_in("line").unwrap().drawn_at(120),
            no_focus: true,
            hide_shadows: true,
            menu_margin: 40,
        };
        let line = watch_record(&rules).to_line();
        assert_eq!(
            line,
            "@@watch at=0 profile=line no-focus=yes hide-shadows=yes menu-margin=40 dpi=120"
        );
        let crate::records::Line::Record(record) = crate::records::parse_line(&line) else {
            panic!("no record: {line}");
        };
        let read = rules_in(&record).expect("the rules");
        assert_eq!(read.profile, rules.profile);
        assert_eq!(
            (read.no_focus, read.hide_shadows, read.menu_margin),
            (true, true, 40)
        );
    }

    #[test]
    fn a_replay_refuses_a_look_before_any_watch_began_or_one_not_whole() {
        assert!(replay("@@mode at=1 hide=yes\n").is_err());
        assert!(
            replay(
                "@@watch at=0 profile=line no-focus=no hide-shadows=yes menu-margin=32\n\
                 @@mapped at=1 window=0x1\n"
            )
            .is_err()
        );
        assert!(replay("@@watch at=0 profile=nobody no-focus=no\n").is_err());
        // Text that is no record is passed over.
        assert_eq!(replay("a line for a person\n"), Ok(Vec::new()));
    }
    #[test]
    fn the_pointer_is_near_a_window_on_it_or_within_the_margin_of_it() {
        // LINE's windows as they mapped on a sway Bench's 1280 by 800 screen. A chat's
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
