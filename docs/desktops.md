# Desktops

What ya-line is proven to do on each desktop, from its suites run on that desktop's own Bench.
The Benches of i3 and sway run in the check container with fakes for the tray and the
notification service (`docs/bench.md`); GNOME's runs in a desktop image with the desktop's own.

## The matrix

| Desktop | Session | Tray | Native notifications | Shadow windows hidden | Resize zones | Popups take no focus | Compositor rules |
|---|---|---|---|---|---|---|---|
| i3 4.23 (X11) | proven | docks natively or bridged by ya-line: natively in an XEmbed tray, bridged to a StatusNotifierItem host | proven | proven | proven, with the Compositor rules off and the window floating; with them on, ya-line's frame resizes the main window, which has none, and a call's window has its own | proven | proven |
| sway 1.9 | proven | docks natively or bridged by ya-line: natively in an XEmbed tray, bridged to a StatusNotifierItem host | proven | proven | proven, with the Compositor rules off and the window floating, through sway's own pointer, which the test moves with a virtual pointer device; with them on, the main window has none, as ya-line's frame resizes it, and a call's window has its own | proven | proven |
| GNOME Shell 42.9, Ubuntu 22.04.5, Ubuntu's session | proven | docks natively, in the AppIndicator extension's XEmbed tray (`tray=xembed`) | proven, to GNOME Shell's own service | proven, as X shows them | proven, on Wayland, through mutter's own pointer | proven, keys typed while Popups come all reach the focused window | none: ya-line gives GNOME no rules |
| GNOME Shell 42.9, Ubuntu 22.04.5, GNOME's own session | not verified | none (`tray=none`); the application is shown again from `ya-line show`, the Launcher window's Show or its menu entry, by the icon the Tray bridge keeps | not verified | not verified | not verified | not verified | none: ya-line gives GNOME no rules |
| KDE Plasma 5.24.7 (KWin 5.24.7, Frameworks 5.92), Kubuntu 22.04.5 | proven | docks natively, with xembedsniproxy, which holds the XEmbed tray selection and shows the icon in Plasma's system tray as a StatusNotifierItem (`tray=xembed`) | proven, to Plasma's shell | proven, as X shows them | proven | proven, keys typed while Popups come all reach the focused window | none: ya-line gives KDE Plasma no rules |
| Xfce 4.16 (panel 4.16.3, xfwm4 4.16.1), Xubuntu 22.04.5 | proven | docks natively, in the panel's status tray (`tray=xembed`) | proven, to xfce4-notifyd | proven, as X shows them | proven | proven, keys typed while Popups come all reach the focused window | none: ya-line gives Xfce no rules |
| Hyprland | not verified | not verified | not verified | not verified | not verified | not verified | told apart, not commanded |

The READMEs' tables of desktops, in `README.md`, `README.zh-TW.md` and `README.ja.md`, are made
from this matrix by `scripts/desktop-table --write`, and the quick check fails while one differs
from it. Each keeps every row, and of each cell but the Compositor rules' its verdict: the words
before its first comma, semicolon, colon or opening parenthesis, which a fixed list in the script
gives in Chinese and Japanese. So a cell begins with its verdict: proven, failed or not verified,
and for the tray docks natively, bridged by ya-line, docks natively or bridged by ya-line, or none.

"Proven" means the suite passed on that desktop's Bench on 2026-12-18: on i3 and sway in the whole
check (`scripts/check --whole`), on GNOME in `scripts/check-desktop-suites gnome`, on Xfce in
`scripts/check-desktop-suites xfce`, on KDE Plasma in `scripts/check-desktop-suites kde`. The Xfce
tests hold what the GNOME ones hold, each against Xfce's own service: the icon embedded in a socket
of the panel's status tray, the notification at xfce4-notifyd, and the Shadow windows hidden under
xfwm4. The KDE tests hold the same against Plasma's: the icon embedded in a window of
xembedsniproxy's, which Plasma's system tray shows as an item, the notification at Plasma's shell,
and the Shadow windows hidden under KWin. The GNOME tests that are proven:

- Session: each suite below starts a Session on the desktop's Bench and stops it. The Session
  suite (`crates/ya-line/tests/session.rs`: show, Adoption, the stop levels, the control socket)
  is the Supervisor's logic, which does not depend on the desktop: it runs whole on i3 in the
  whole check, and on sway the steps sway or XWayland can change; no longer on each
  desktop, where it passed on 2026-12-18.
- Tray (`crates/ya-line/tests/tray.rs`): `ya-line status` says `tray=xembed`, and the Stand-in's
  icon is embedded in a window of the tray's; the Tray bridge stays out of the way (ADR 0007).
- Native notifications (`crates/ya-line/tests/notifications.rs`): Popups mode sends none; native
  mode sends one for a burst of three Popups to GNOME Shell's service, as `dbus-monitor` hears the
  call (ya-line, Stand-in, "Something new has arrived.", no word of the Popup's), and the Popups
  stay hidden. GNOME Shell 42 serves the service from a process of its own, which relays each call
  to the shell: the monitor hears that as a second call, to a unique name, which is no second
  notification.
- Attention (`crates/ya-line/tests/notifications.rs`, passed on 2026-12-21): the Stand-in's main
  window, minimized, flashes as LINE's does when a message arrives, and Wine asks for attention for
  it; in Popups mode it goes on asking, and in native mode ya-line takes the attention back within a
  second, so that GNOME Shell's own banner ('"Stand-in" is ready') gives way to the Native
  notification (`docs/session.md`).
- A main window the application shows minimized (`crates/ya-line/tests/minimized.rs`, passed on
  2026-12-21, as on Xfce and KDE Plasma): the Stand-in, maximized and then hidden in its tray,
  shows its main window minimized and not activated, as LINE does when a message arrives. GNOME
  Shell 42 shows it in the normal state a moment later, while Windows keeps it minimized, which
  showed LINE's black; ya-line hides it within two seconds, and nothing shows it so after. `ya-line
  show` shows it again, not minimized. Minimized as it shows, as LINE's own button does, it stays
  minimized and ya-line leaves it alone; shown again by the window manager, as a click in the dock
  does, it stays shown.
- Shadow windows (`crates/ya-line/tests/shadows.rs`): the twelve Shadow windows of a main window, a
  second window and a Popup are hidden as they first show, and the Popup shows, as X shows them:
  what mutter composites is no X window's, so the test reads no pixel. On Xfce and KDE Plasma
  (passed on 2026-12-22), as the Stand-in's capture window closes, the Shadow window that Wine
  activates, topmost as LINE's are, stays hidden, and no window of the Stand-in's but its main
  window is the window manager's; on GNOME the capture asks the user through the portal, which the
  capture's suite answers.
- Resize zones (`crates/ya-line/tests/resize_zones.rs`, passed on 2026-12-19, as on Xfce,
  KDE Plasma, i3 and sway): as the settings are at first, the main window without a frame holds the
  seven zones of its bottom, left and right sides and bottom corners; two pixels inside each, the
  pointer shows that side's resize cursor and a drag resizes the window by the drag's length, as X
  shows it and as Windows sees it, while the top shows none and resizes nothing; with mutter's own
  pointer, which the test moves through mutter's remote desktop interface, since X's input moves no
  pointer of mutter's; the right button and the wheel reach the window there; maximized, it shows no
  zone, and every one again once restored; with the top switched on, twelve, and the top resizes
  it too.
- A window that draws its own frame maximized (`crates/ya-line/tests/x11_driver.rs`,
  passed on 2026-12-20, as on Xfce and KDE Plasma): the main window without a frame,
  maximized by the application, as LINE's maximize button does, and by the window manager, stays
  maximized for three seconds where X shows it, and restores; on the recommended Runtime, whose X11
  driver maximizes such a window for a window manager only where a maximized window goes. Then a
  panel 64 pixels high comes at the bottom: the Stand-in hears that the work area changed, and the
  application's maximize, after the window manager's restore, goes over the new work area and
  stays. The Session starts once the work area has settled, as GNOME's dock comes a moment after
  its session. GNOME's window manager now and then takes no notice of a pager's request to maximize
  or restore a window; the test asks again until its state shows the change.

The desktop's own file chooser (`crates/ya-line/tests/file_chooser.rs`, passed on
2026-12-20 on GNOME, Xfce and KDE Plasma): the Stand-in's item dialog, as Qt opens LINE's, shows the
desktop's own dialog, from the desktop's own portal (GNOME's, GTK's on Xfce, KDE Plasma's), over the
main window (`WM_TRANSIENT_FOR`); the path typed into it is the file the Stand-in gets, and the main
window is active again once it closed.

LINE's capture (`crates/ya-line/tests/screen_capture.rs`, passed on 2026-12-20 on GNOME,
Xfce and KDE Plasma): the Stand-in copies the screen as LINE's capture does, under a transparent
window over the whole screen and beyond it. On GNOME, under Xwayland, GNOME's portal asks whether
to share the picture, over that window, and once it is shared the copy holds the screen; on Xfce
and KDE Plasma, on X11, the copy holds what their compositor shows, the portal unasked. On each,
the window manager fits the window to the screen, and what the window draws shows where it is and
takes the clicks there. GNOME 42, Ubuntu 22.04's, asks each time a capture copies the screen.
On sway, with sway's own portal (passed on 2026-12-21 in a sway Bench,
`bench::Options::desktop_portal`), on the recommended Runtime's fifth revision, the capture window
shows over the other windows without sway, which would show it fullscreen and alone, black beneath
it; the copy holds the screen, the picture taken before the window shows, and the portal asks
nothing; what the window draws shows where it is and takes the clicks there, and a key pressed on
sway's seat reaches it, though sway keeps the keyboard's focus on the window that had it. With the
output away from the layout's origin, each part of the copy holds what sway showed there. On
`ya-line4` the copy held black, and so did the screen while the capture window showed. As the
capture window closes, the Shadow window that Wine activates stays hidden (passed on 2026-12-22 in
sway and i3 Benches, `crates/ya-line/tests/shadows.rs`), where before the Runtime's seventeenth
patch sway showed it, managed, in the middle of the screen, at least 75 by 50.
Without a compositor, on X11 (i3 with none), LINE's capture window shows black where it is
transparent, and its capture shows its own window.

Popups take no focus (`crates/ya-line/tests/focus.rs`) on GNOME, Xfce and KDE Plasma, whose window
managers ya-line gives no rules: a window of the test's own, made active as a pager asks
(`_NET_ACTIVE_WINDOW`), gets every key typed while the Stand-in raises six Popups, three of which
close on their own meanwhile, and the desktop still names it active afterwards.

GNOME's own session, as Fedora's and Arch Linux's GNOME run it, has no tray at all. Its Bench runs
GNOME's own session in Ubuntu's image (`Options::gnome_own_session`): there, a show request has the
Tray bridge keep the application's icon, and a double click on it then shows the application
(`crates/ya-line/tests/tray_double_click.rs`; `docs/session.md`). With LINE 26.7.0.4043, which a
double click on its icon shows, the same was run by hand in an i3 Bench with no tray at all: shown
within a second after it closed to the tray, four times in a row.

## Running the desktop suites

```bash
scripts/check-desktop-suites gnome                    # every test of the desktop's
scripts/check-desktop-suites gnome tray shadows       # those of two test files
scripts/check-desktop-suites gnome shadows::shadow_windows_stay_hidden_in_a_gnome_bench   # one test
scripts/check-desktop-suites --again gnome            # one that fails, once more and alone
```

ya-line's suite is built in the check container as a static program, and each of its tests whose
name ends in the desktop's Bench kind (`..._in_a_gnome_bench`), which `scripts/check` leaves out
(they are ignored there), runs in a new container of the desktop's image
(`container/desktop/images`), with the checkout mounted read-only at its own path. Up to four run
side by side, each once the machine has room for it, as the check's tests do (`docs/checks.md`);
`YA_LINE_CHECK_JOBS` sets how many. A line tells of each test as it ends, with the log of one that
failed; every test's log stays in `target/check-logs/_in_a_gnome_bench/`, named after the kind.

The test assets, which a worktree shares with its checkout, are mounted too. The run's containers
share a folder of the Host's, which each takes for the tests' target directory: the Managed runtime
the tests run on, which the first installs, and the prepared Environment (`docs/checks.md`), which
the first test that starts from it makes in the desktop's own image and Bench while the others wait
for it. A run starts from an empty folder and removes it as it ends. With
`YA_LINE_DESKTOP_RUNTIMES` naming a folder inside the checkout, its containers take that folder as
the store of Managed runtimes instead, so that runs of several desktops install the Runtime once
between them; the prepared Environment stays each desktop's own. ya-line installs into the store
under its install lock, a file lock that holds across containers, and each test links to the pinned
Runtime there from a root of its own, so that no run changes what another runs on. Wine needs
seccomp off, as in the check container. It is part of the release check (`docs/checks.md`), which
gives its three desktops' runs one store.

With `YA_LINE_DESKTOP_SHOTS` naming a folder inside the checkout, some of the tests save what the
desktop shows at their proof points there, for a person to look at, each as a picture named after
its Bench kind: `KIND-tray-docked.png`, `KIND-native-notification.png`, `KIND-shadows-hidden.png`,
`KIND-popups-no-focus.png` and `KIND-resize-zones.png`, and in GNOME's own session
`gnome-own-session-shown-with-no-tray.png`. GNOME Shell takes a screenshot for a caller that owns
one of a few names on the session bus, `org.gnome.Screenshot` among them, which the test takes
first. Only the Stand-in's windows are on screen.
