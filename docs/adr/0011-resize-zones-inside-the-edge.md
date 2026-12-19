# ya-line resizes LINE's windows from zones inside their edges, not from their Shadow windows

LINE draws its windows' frames itself, and Wine asks the window manager for no decorations for
them. On Windows such a window is resized from the frames LINE lays around it to draw its shadow:
the Shadow windows, eight thin windows along its edges and corners. Under Wine each is an X window
that bypasses the window manager, so ya-line hides them (ticket 21): they hung above the windows the
user raised over LINE and took their clicks, and sway draws such a window above every other.

With a test account, ticket 65 found that LINE resizes its windows from their Shadow windows alone.
A drag from the window's own edge, its outermost pixel included, moves the window, on i3, KDE Plasma
and GNOME alike; with the Shadow windows shown, a drag from 1 to 10 pixels outside the edge resizes
it, in each of the eight directions. With them hidden, nothing lies around the window to resize it
by, and a window manager draws no frame for a window that asks for no decorations: on GNOME, KDE
Plasma and Xfce, LINE's windows could not be resized by their edges at all.

**What ya-line does.** The Popup watch lays Resize zones inside the edges of each window of the
application's that asks for no decorations and lets itself be resized, as Wine's motif hints say:
input-only X windows of the Supervisor's, children of the application's window, 5 pixels thick at
96 DPI, enough to find with the pointer and little of what LINE draws at its edge, with each
corner's arms reaching 16 pixels along its sides, as Chromium's frames make a corner. A press of the
first button in one asks the window manager to resize the window from that side or corner, with
EWMH's `_NET_WM_MOVERESIZE`, the request a toolkit sends for a window it draws without a frame,
which every window manager the project tests honours, mutter for an X window on Wayland among them.
Being children of the window, the zones move, stack and hide with it, cover no other window, and
need no stacking of ya-line's; window gravity keeps them at their sides as the window is resized.
They hide while the window is full screen or maximized both ways.

**Which sides.** The user's to say, a setting each side (`resize.top`, `resize.bottom`,
`resize.left`, `resize.right`); a corner has its zones when both its sides do, and where one is off,
the other side's zone, which runs the whole side, resizes the window from that side alone. The top
is off at first: a drag from the top of a window, as from a title bar, is how users move a window,
and LINE's own top edge moves it, so a zone there would take the place most of them grab. The window
is then resized from its other sides and its bottom corners, and from the top once the user switches
it on.

**When it asks.** Since 2026-12-20 a zone asks the window manager for the resize as the pointer
first moves with the button down, not as the button goes down (ticket 68). With a touchpad's tap,
the press and the release come at once, and sway, which begins a resize a client asks for without
looking at the buttons, began it after the release and left the window to follow the pointer until
the next press. sway then resizes from where the pointer is as it begins, the other window managers
from the press: they differ by the first motion, a pixel under a hand.

**What it costs.** The zones lie inside the window, over the outermost 5 pixels of what LINE draws
there: a drag with the first button from there resizes the window instead of reaching LINE, and a
press there never reaches it, where it would have moved the window or pressed what lies at the edge,
such as part of a scroll bar along the right edge: LINE's chat scroll bar lies from 11 to 5 pixels
from the right edge, so the zone covers one column of it. The watch takes the first button alone, by
a grab on the zone and no selection of its input, so the other buttons and the wheel reach LINE
beneath. Where ya-line has the compositor frame LINE's main windows, on i3 and sway with the
Compositor rules on, the frame resizes them, and they get no zones, which would take the edge from a
window that tiles, where nothing resizes it from there; the windows the App profile floats there get
them.

Rejected:

- **Showing the Shadow windows again**, or keeping them for input only: they stay windows that
  bypass the window manager, which is what made them hang above other windows and take their clicks,
  and sway puts them above every window whatever X stacks.
- **Zones outside the window**, as Windows has them: an X window outside another is a window of its
  own, which bypasses the window manager and has the Shadow windows' trouble again, or which the
  window manager manages as one more window to place, frame and focus.
- **Moving LINE's Shadow windows inside its window**: LINE places them, and would place them back,
  and they would still bypass the window manager.
- **Asking the window manager for a border** in Wine's motif hints: GNOME's window manager gives a
  window decorations whole or none, title bar included, and LINE draws its own title bar.
- **Resizing from LINE's own edge pixels**: LINE answers there itself, and is sealed (ADR 0002).
