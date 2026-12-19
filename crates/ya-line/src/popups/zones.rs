//! Resize zones (ticket 65, ADR 0011): what the Popup watch gives a window the application draws its
//! own frame for, so that it can be resized by its edge while its Shadow windows are hidden.
//!
//! LINE resizes such a window only from its Shadow windows, the frames it lays around it: a drag
//! from the window's own edge, its outermost pixel included, moves it. With the Shadow windows
//! hidden, nothing lies around the window to resize it by, and a window manager draws no frame for
//! a window that asks for no decorations. The watch lays zones a few pixels thick along the inside
//! of the window's edges, X windows of its own that take input and draw nothing (`InputOnly`),
//! children of the application's window, so that they move, stack and hide with it and cover no
//! other window. A press of the first button in one asks the window manager to resize the window
//! from that side or corner (`_NET_WM_MOVERESIZE`), as a toolkit does for a window it draws
//! without a frame; every other button, and the wheel, reach the application's window beneath, as
//! the watch takes the first button alone, by a grab of its own on the zone.
//!
//! Which sides have zones is the user's to say, a setting each (`resize.top`, `resize.bottom`,
//! `resize.left`, `resize.right`); a corner has its zones when both its sides do. The top is off by
//! default: a drag from the top of a window, as from a title bar, is the usual way to move it, and
//! LINE's own top edge moves its window.
//!
//! Here is what the zones are, apart from the display: their places, their sides, and which
//! windows have them when.

use x11rb::protocol::xproto::Gravity;

use crate::scale::BASE_DPI;

/// How thick a zone is, in pixels at 96 DPI: as thick as browsers make the band inside the edge of
/// a window they draw without a frame, which they resize it from.
pub const EDGE: u32 = 5;

/// How far a corner's zones reach along each side, in pixels at 96 DPI, as browsers make a corner.
pub const CORNER: u32 = 16;

/// The longest a side's zone may be: as long as X allows. The application's window clips it, so a
/// side's zone always reaches across the window, and window gravity alone keeps every zone at its
/// side as the window is resized, with nothing for the watch to do.
const SIDE: u16 = 32_767;

/// The setting that says whether a window has a zone inside its top edge, and its corners there.
pub const TOP_SETTING: &str = "resize.top";
/// The setting that says whether a window has a zone inside its bottom edge.
pub const BOTTOM_SETTING: &str = "resize.bottom";
/// The setting that says whether a window has a zone inside its left edge.
pub const LEFT_SETTING: &str = "resize.left";
/// The setting that says whether a window has a zone inside its right edge.
pub const RIGHT_SETTING: &str = "resize.right";

/// The sides of a window that have zones, as the settings say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sides {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl Sides {
    /// Whether any side has a zone.
    pub fn any(self) -> bool {
        self.top || self.bottom || self.left || self.right
    }

    /// Whether `edge` has zones: a side when it is on, a corner when both its sides are.
    pub fn has(self, edge: Edge) -> bool {
        match edge {
            Edge::Top => self.top,
            Edge::Bottom => self.bottom,
            Edge::Left => self.left,
            Edge::Right => self.right,
            Edge::TopLeft => self.top && self.left,
            Edge::TopRight => self.top && self.right,
            Edge::BottomLeft => self.bottom && self.left,
            Edge::BottomRight => self.bottom && self.right,
        }
    }

    /// The sides that are on, by name, for the session log: `left,right,bottom`, or `none`.
    pub fn names(self) -> String {
        let names: Vec<&str> = [
            (self.top, "top"),
            (self.bottom, "bottom"),
            (self.left, "left"),
            (self.right, "right"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(",")
        }
    }
}

/// The zones the watch gives a window: their size, and which sides have them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zoning {
    pub sizes: Sizes,
    pub sides: Sides,
}

/// The size of the zones, in the display's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sizes {
    /// How thick a zone is.
    pub edge: u16,
    /// How far a corner's zones reach along each side.
    pub corner: u16,
}

/// The size of the zones for an application that draws at `dpi`: as many of the display's pixels
/// as it makes of [`EDGE`] and [`CORNER`] at 96 DPI, since its frame grows with its DPI.
pub fn sizes(dpi: u32) -> Sizes {
    let scale = |pixels: u32| {
        let scaled =
            (u64::from(pixels) * u64::from(dpi) + u64::from(BASE_DPI) / 2) / u64::from(BASE_DPI);
        u16::try_from(scaled.max(1)).unwrap_or(u16::MAX)
    };
    Sizes {
        edge: scale(EDGE),
        corner: scale(CORNER),
    }
}

/// A side or a corner of a window, which a zone resizes it from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl Edge {
    /// Every side and corner.
    pub const ALL: [Edge; 8] = [
        Edge::TopLeft,
        Edge::Top,
        Edge::TopRight,
        Edge::Right,
        Edge::BottomRight,
        Edge::Bottom,
        Edge::BottomLeft,
        Edge::Left,
    ];

    /// The direction `_NET_WM_MOVERESIZE` asks the window manager to resize from (EWMH:
    /// `_NET_WM_MOVERESIZE_SIZE_TOPLEFT` is 0, and so on clockwise to `_SIZE_LEFT`, 7).
    pub fn direction(self) -> u32 {
        match self {
            Edge::TopLeft => 0,
            Edge::Top => 1,
            Edge::TopRight => 2,
            Edge::Right => 3,
            Edge::BottomRight => 4,
            Edge::Bottom => 5,
            Edge::BottomLeft => 6,
            Edge::Left => 7,
        }
    }

    /// The cursor shown over its zone, by the name the X cursor font gives it, which cursor
    /// themes carry too.
    pub fn cursor(self) -> &'static str {
        match self {
            Edge::TopLeft => "top_left_corner",
            Edge::Top => "top_side",
            Edge::TopRight => "top_right_corner",
            Edge::Right => "right_side",
            Edge::BottomRight => "bottom_right_corner",
            Edge::Bottom => "bottom_side",
            Edge::BottomLeft => "bottom_left_corner",
            Edge::Left => "left_side",
        }
    }

    /// The window gravity that keeps a zone at this side as the window is resized: X moves a child
    /// with the side its gravity names.
    fn gravity(self) -> Gravity {
        match self {
            Edge::TopLeft | Edge::Top | Edge::Left => Gravity::NORTH_WEST,
            Edge::TopRight | Edge::Right => Gravity::NORTH_EAST,
            Edge::BottomLeft | Edge::Bottom => Gravity::SOUTH_WEST,
            Edge::BottomRight => Gravity::SOUTH_EAST,
        }
    }
}

/// One zone: the side it resizes from, its place and size in the window, and the window gravity
/// that keeps it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    pub edge: Edge,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub gravity: Gravity,
}

/// The zones of a window `width` by `height` on the sides `sides`, in the order they are to stack
/// from the bottom: the sides, then each corner's two arms above them, one along each side it meets.
pub fn layout(width: u16, height: u16, zoning: Zoning) -> Vec<Zone> {
    let (t, c) = (zoning.sizes.edge, zoning.sizes.corner);
    let right = clamp(i32::from(width) - i32::from(t));
    let bottom = clamp(i32::from(height) - i32::from(t));
    let right_arm = clamp(i32::from(width) - i32::from(c));
    let bottom_arm = clamp(i32::from(height) - i32::from(c));
    let zone = |edge: Edge, x: i16, y: i16, width: u16, height: u16| Zone {
        edge,
        x,
        y,
        width,
        height,
        gravity: edge.gravity(),
    };
    [
        zone(Edge::Top, 0, 0, SIDE, t),
        zone(Edge::Left, 0, 0, t, SIDE),
        zone(Edge::Bottom, 0, bottom, SIDE, t),
        zone(Edge::Right, right, 0, t, SIDE),
        zone(Edge::TopLeft, 0, 0, c, t),
        zone(Edge::TopLeft, 0, 0, t, c),
        zone(Edge::TopRight, right_arm, 0, c, t),
        zone(Edge::TopRight, right, 0, t, c),
        zone(Edge::BottomLeft, 0, bottom, c, t),
        zone(Edge::BottomLeft, 0, bottom_arm, t, c),
        zone(Edge::BottomRight, right_arm, bottom, c, t),
        zone(Edge::BottomRight, right, bottom_arm, t, c),
    ]
    .into_iter()
    .filter(|z| zoning.sides.has(z.edge))
    .collect()
}

/// A place in a window, at least its left or top edge.
fn clamp(value: i32) -> i16 {
    i16::try_from(value.max(0)).unwrap_or(i16::MAX)
}

/// Whether a window's motif hints (`_MOTIF_WM_HINTS`, as their 32-bit values: flags, functions,
/// decorations, input mode, status) ask for no decorations and let the window be resized: what
/// Wine asks for a window the application draws its whole frame for and lets the user resize, as
/// LINE's windows. A window with decorations has the window manager's frame to resize it by, and
/// hints that name no decorations leave the window manager to decorate it.
pub fn frameless_resizable(hints: &[u32]) -> bool {
    const FUNCTIONS: u32 = 1 << 0;
    const DECORATIONS: u32 = 1 << 1;
    const FUNCTION_ALL: u32 = 1 << 0;
    const FUNCTION_RESIZE: u32 = 1 << 1;
    let (Some(&flags), Some(&functions), Some(&decorations)) =
        (hints.first(), hints.get(1), hints.get(2))
    else {
        return false;
    };
    if flags & DECORATIONS == 0 || decorations != 0 {
        return false;
    }
    if flags & FUNCTIONS == 0 {
        return true;
    }
    // With "all" among them, the functions named besides it are those taken away.
    if functions & FUNCTION_ALL != 0 {
        functions & FUNCTION_RESIZE == 0
    } else {
        functions & FUNCTION_RESIZE != 0
    }
}

/// What a window's state (`_NET_WM_STATE`) says of resizing it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    pub full_screen: bool,
    pub maximized_vertically: bool,
    pub maximized_horizontally: bool,
}

impl State {
    /// Whether a window in this state shows its zones: not while it is full screen, nor while it is
    /// maximized both ways, which no side can resize.
    pub fn shows_zones(self) -> bool {
        !self.full_screen && !(self.maximized_vertically && self.maximized_horizontally)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT_96: Sizes = Sizes {
        edge: 5,
        corner: 16,
    };
    const ALL: Sides = Sides {
        top: true,
        bottom: true,
        left: true,
        right: true,
    };
    const EVERY: Zoning = Zoning {
        sizes: AT_96,
        sides: ALL,
    };

    #[test]
    fn the_zones_grow_with_the_dpi_the_application_draws_at() {
        assert_eq!(sizes(96), AT_96);
        assert_eq!(
            sizes(192),
            Sizes {
                edge: 10,
                corner: 32
            }
        );
        assert_eq!(
            sizes(144),
            Sizes {
                edge: 8,
                corner: 24
            }
        );
        assert_eq!(sizes(1).edge, 1, "never thinner than a pixel");
    }

    #[test]
    fn each_side_and_corner_has_its_direction_and_cursor() {
        let directions: Vec<u32> = Edge::ALL.iter().map(|e| e.direction()).collect();
        assert_eq!(directions, (0..8).collect::<Vec<_>>());
        assert_eq!(Edge::Left.cursor(), "left_side");
        assert_eq!(Edge::BottomRight.cursor(), "bottom_right_corner");
    }

    #[test]
    fn zones_lie_along_the_inside_of_the_edges_sides_first() {
        let zones = layout(800, 520, EVERY);
        assert_eq!(zones.len(), 12);
        let sides: Vec<Edge> = zones[..4].iter().map(|z| z.edge).collect();
        assert_eq!(sides, [Edge::Top, Edge::Left, Edge::Bottom, Edge::Right]);
        // Every corner's arms above the sides they lie on.
        assert!(
            zones[4..]
                .iter()
                .all(|z| !matches!(z.edge, Edge::Top | Edge::Left | Edge::Bottom | Edge::Right))
        );
        let right = zones.iter().find(|z| z.edge == Edge::Right).unwrap();
        assert_eq!((right.x, right.y, right.width), (795, 0, 5));
        let bottom = zones.iter().find(|z| z.edge == Edge::Bottom).unwrap();
        assert_eq!((bottom.x, bottom.y, bottom.height), (0, 515, 5));
        let arms: Vec<(i16, i16, u16, u16)> = zones
            .iter()
            .filter(|z| z.edge == Edge::BottomRight)
            .map(|z| (z.x, z.y, z.width, z.height))
            .collect();
        assert_eq!(arms, [(784, 515, 16, 5), (795, 504, 5, 16)]);
    }

    #[test]
    fn gravity_keeps_each_zone_at_its_side() {
        for zone in layout(800, 520, EVERY) {
            let expected = match zone.edge {
                Edge::TopLeft | Edge::Top | Edge::Left => Gravity::NORTH_WEST,
                Edge::TopRight | Edge::Right => Gravity::NORTH_EAST,
                Edge::BottomLeft | Edge::Bottom => Gravity::SOUTH_WEST,
                Edge::BottomRight => Gravity::SOUTH_EAST,
            };
            assert_eq!(zone.gravity, expected, "{zone:?}");
        }
    }

    #[test]
    fn a_window_smaller_than_its_zones_keeps_them_inside() {
        for zone in layout(3, 3, EVERY) {
            assert!(zone.x >= 0 && zone.y >= 0, "{zone:?}");
        }
    }

    #[test]
    fn a_side_that_is_off_has_no_zone_nor_its_corners() {
        // The default: the top off, which a drag from moves the window.
        let sides = Sides { top: false, ..ALL };
        let zones = layout(
            800,
            520,
            Zoning {
                sizes: AT_96,
                sides,
            },
        );
        let edges: Vec<Edge> = zones.iter().map(|z| z.edge).collect();
        assert_eq!(
            edges,
            [
                Edge::Left,
                Edge::Bottom,
                Edge::Right,
                Edge::BottomLeft,
                Edge::BottomLeft,
                Edge::BottomRight,
                Edge::BottomRight
            ]
        );
        assert!(
            zones.iter().all(|z| z.y > 0 || z.height > AT_96.edge),
            "nothing lies along the top alone"
        );
        let none = Sides {
            top: false,
            bottom: false,
            left: false,
            right: false,
        };
        assert!(
            layout(
                800,
                520,
                Zoning {
                    sizes: AT_96,
                    sides: none
                }
            )
            .is_empty()
        );
        assert!(!none.any());
        assert_eq!(none.names(), "none");
        assert_eq!(sides.names(), "bottom,left,right");
        assert!(sides.has(Edge::BottomRight) && !sides.has(Edge::TopRight));
    }

    #[test]
    fn only_a_window_without_decorations_that_resizes_has_zones() {
        // Wine's hints for LINE's main window: functions and decorations named; move, resize,
        // minimize, maximize and close; no decorations.
        assert!(frameless_resizable(&[0x3, 0x3e, 0x0, 0x0, 0x0]));
        // A window of a fixed size: no resize among its functions.
        assert!(!frameless_resizable(&[0x3, 0x3c, 0x0, 0x0, 0x0]));
        // Decorated: the window manager's frame resizes it.
        assert!(!frameless_resizable(&[0x3, 0x3e, 0x2, 0x0, 0x0]));
        // Decorations not named: the window manager decorates it.
        assert!(!frameless_resizable(&[0x1, 0x3e, 0x0, 0x0, 0x0]));
        // Functions not named: every function, resizing among them.
        assert!(frameless_resizable(&[0x2, 0x0, 0x0, 0x0, 0x0]));
        // "All" but resizing, and "all" alone.
        assert!(!frameless_resizable(&[0x3, 0x3, 0x0, 0x0, 0x0]));
        assert!(frameless_resizable(&[0x3, 0x1, 0x0, 0x0, 0x0]));
        // No hints, or too few values.
        assert!(!frameless_resizable(&[]));
        assert!(!frameless_resizable(&[0x3, 0x3e]));
    }

    #[test]
    fn zones_hide_while_full_screen_or_maximized_both_ways() {
        assert!(State::default().shows_zones());
        let vertically = State {
            maximized_vertically: true,
            ..State::default()
        };
        assert!(vertically.shows_zones(), "its sides still resize it");
        let both = State {
            maximized_vertically: true,
            maximized_horizontally: true,
            ..State::default()
        };
        assert!(!both.shows_zones());
        let full = State {
            full_screen: true,
            ..State::default()
        };
        assert!(!full.shows_zones());
    }
}
