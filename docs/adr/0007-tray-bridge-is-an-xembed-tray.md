# The Tray bridge is an XEmbed tray of the Supervisor's, shown again as a StatusNotifierItem

Wine 11.21 docks a tray icon only with an XEmbed tray on the X display, and otherwise puts it in
a stand-alone window of its own, while most Wayland panels show StatusNotifierItems only (see
`docs/research/wine11-integration.md`, section 3). So where nobody holds the display's XEmbed tray
selection, the Supervisor takes it. Wine then docks the application's icon with the Supervisor,
which holds it in a window off the screen, reads its picture whenever it changes, and presents it
as a StatusNotifierItem; activating the item sends the icon a click. Where a tray holds the
selection, the Supervisor stays out of the way, and takes the selection when that tray goes.
Provisioning is to turn Wine's stand-alone tray window off in the Prefix (`ShowSystray`), so that
it never shows, whatever the timing; the tests turn it off as Provisioning will. This was proven
with the Stand-in on Wine 11.21, the pinned Runtime, in both Bench kinds:
`crates/yal/tests/tray_bridge.rs` drives the prototype in `crates/yal/src/tray`.

The rejected way was a helper program in the Prefix that takes over the shell's tray window and
receives the icon's data on the Windows side (sections 5 and 8). It has to win a window lookup
against the tray window that Wine's shell always creates; it has to read the shell's private
message format, which changed in Wine 9.19, so it would follow Wine's versions; it has to do all
that the shell does with each request, down to the callbacks; and it puts a Windows program of
ours in every Prefix, with a channel to the Supervisor. The XEmbed way speaks published X11
protocols only, from outside the Prefix (ADR 0002). It still rests on how Wine's X11 driver
behaves with a tray, which no protocol promises: where it places a synthetic click, when it docks
an icon again, when it makes an icon's window anew (below). The tests in `tray_bridge.rs` click
the icon and make the tray change hands in each way, and must pass again with every new Runtime;
what they cannot hold, because it did not happen every time, is said so below.

## Consequences

- The X server must offer Composite, Damage and XFixes, as Xorg, Xvfb and XWayland do.
- The selection belongs to the display: while the Supervisor holds it, other programs' XEmbed
  icons ask it to dock them as well. It docks only its own Session's icons, told by the process
  that made the icon's window, and leaves the others undocked. Wine counts an icon as docked once
  it has asked, so a refused icon shows nowhere, not even in Wine's stand-alone window: while a
  Supervisor holds the selection, the icons of other XEmbed programs and of another Prefix's
  Session do not show.
- It docks only windows that carry `_XEMBED_INFO`, as an XEmbed client's do before they ask:
  named in a request, any other window of the Session's, such as the application's own, would be
  moved off the screen and its pixels read and published (ADR 0006).
- It answers a request to dock only while it holds the selection, since a request sent before a
  tray took the selection over would take the icon from that tray. It gives the selection up with
  the time it took it at (ICCCM), and gives back only the icons still in its window, so that a
  bridge that stops a moment after a successor took over leaves the successor's selection and
  icons alone.
- The bridge holds every icon in one window off the screen, each in a place of its own, from its
  start to its end. That window carries a window type, since sway gives the keyboard to an
  override-redirect window of no type when it maps (read in the sources of sway 1.9 and wlroots
  0.17; a Bench's seat has no keyboard to see it with). It is one window rather than one for each
  icon because, in a Bench, sway 1.9 with wlroots 0.17.1 ended when as few as ten X windows were
  mapped and destroyed within a few milliseconds, and every time with thirty, managed or
  override-redirect alike; a window for each icon would be mapped and destroyed with each icon,
  and Wine replaces icons' windows as it docks them (next point).
- Wine makes an icon's window anew twice each time it docks the icon again with a tray whose visual
  has alpha: once for the default visual, when hiding the icon drops its layered style, and once
  for the tray's visual, when docking it. It can so destroy the window it asked to dock a moment
  after asking, and the bridge listens for the window's end before it reads anything of it. Done
  the other way round, it held windows that were gone; the Bench's fake tray had the same fault.
- The click is a synthetic event that names no root window, so Wine places it relative to where
  Windows believes the icon is: on the screen, since Wine does not follow a window off it. By root
  coordinates the click lay off the screen, and Wine moved it to the nearest point of the screen,
  which was the icon only by chance: with the icon held beyond the top left it arrived, beyond the
  bottom right it was lost.
- When a tray takes the selection, Wine docks its icons there at once, and a real click on the
  docked icon reaches the application. When the tray goes, the X server puts the icon back on the
  root window, where i3 showed it as a window of its own until Wine docked it again. Wine tries to
  dock it again at once, possibly before the bridge holds the selection; the icon then goes into
  the stand-alone window until the bridge announces itself, and that window shows unless the
  Prefix turns it off. With that window turned off and no bridge, the icon stays hidden, and on
  X11 Wine did not dock it again with a tray that came back.
- A Supervisor that replaces another takes the selection over from the running bridge, and the
  icon goes to it with its clicks. A bridge that stops, or ends as a killed Supervisor's does,
  leaves the icon to Wine, which docks it with the next bridge. But with no tray in between, the
  next bridge's clicks on the icon no longer reached the application: each of the eight times
  after a kill, and some of the times after a stop, in both kinds. A Supervisor that restarts
  therefore hands over rather than stopping first.
- A killed bridge cannot give its icons back, so they are in its save-set: the X server puts them
  on the root window instead of destroying them with the bridge's window. Destroyed, an icon was
  never docked again, in both kinds. The bridge uses XFixes' save-set, which puts them back
  unmapped, as the bridge gives them back itself. With the core save-set they were mapped there, a
  window for the window manager to take on until Wine destroyed it a moment later; sway once ended,
  by signal 11, in the test that kills a bridge, and whether that was why is not known.
- After a tray went once, a real click on the icon docked in a later tray no longer reaches the
  application, as WineHQ bug 60515 reports. This happened with the bridge in between in both kinds,
  and without it on X11. The bridge's own clicks still arrive.
- The item registers when the icon's picture is first read. A StatusNotifierItem host that starts
  later, or restarts, does not see it until the bridge registers it again, which the prototype
  does not do.

## Unproven until checked with LINE

- LINE's icon as the bridge receives it: its size, its pictures, and whether they change the way
  its App profile's tray rules expect (ticket 36). The Stand-in's icon is 16 by 16 pixels in a
  window of 20 by 20 at 96 DPI.
- That LINE takes the bridge's single left click as it takes a click in a Windows tray; it may act
  on a double click or the right button instead, which the bridge does not send.
- What Windows' cursor, left at the icon's place by the click until the pointer next moves over a
  window of the Prefix, does to LINE. With the Stand-in no tooltip showed, but the tests hide its
  window again soon after the click; a longer wait was not tried.
- Whether LINE adds its icon again when the tray changes; Wine docks it again in any case.
- The balloons and tooltips LINE may show, which Wine draws as windows of its shell.
- An icon that blinks by drawing nothing: a picture with nothing on it is taken for a moment of
  Wine's drawing and not shown, so the item keeps its last picture.
- StatusNotifierItem hosts other than the Bench's: waybar, KDE Plasma and GNOME's AppIndicator
  extension were not tried.
