# The Stand-in

The Stand-in is ya-line's own Windows test program. It shows a desktop what LINE shows it, so that
every part of ya-line can be developed and tested without LINE: in a Bench, on the Managed runtime,
through the same install and start paths LINE takes. Tests drive it through a control interface.
It carries no LINE name, artwork or behaviour beyond those desktop-visible shapes; its icons are
plain shapes drawn at run time.

Its App profile is `crates/ya-line/src/profile/stand-in.toml` (format: `docs/app-profile.md`).

## Building

```bash
scripts/build-stand-in
```

builds it from source inside the build container (`scripts/build-container` makes that image the
first time, and again when the Dockerfile or the certificate authority below changes). Behind an
intercepting proxy, set `YA_LINE_BUILD_EXTRA_CA` to the proxy's certificate authority (a PEM file):
the image trusts it, and so does the build's download of crates. `scripts/build-stand-in --here`
builds with this machine's Rust, which needs the `x86_64-pc-windows-gnu` target and MinGW-w64
(`rustup target add x86_64-pc-windows-gnu`, `gcc-mingw-w64-x86-64`); `scripts/check` does that.
Either way the results land in `target/stand-in/`:

| File | What it is |
|---|---|
| `stand-in-setup.exe` | The installer. It carries the other two programs, and installs the main program a second time as the viewer and a third time as the call program. |
| `stand-in.exe` | The main program. With `--fonts FILE` it writes what it sees of the fonts to FILE, as the three font commands below answer, and ends without a window or the single-instance check, so that a test can ask outside a Session. |
| `stand-in-launcher.exe` | Starts the main program beside it, with its own arguments, and ends. With `--helper PIPE` it is the main program's helper instead: it connects to that pipe, trying for ten seconds, and waits for one byte from it. |
| `stand-in-viewer.exe` | Installed only: the main program under another name, which started by that name is the viewer, a program of its own as LINE's media plug-in is. It writes to `%LOCALAPPDATA%\YaLineStandIn\viewer` whether it could load `msvcp140_2`, as `msvcp140_2=loaded` or `msvcp140_2=missing`, then shows one window, 602 by 762 like LINE's photo viewer, a popup with a sizing frame it draws no part of, owned by no window, which the window manager manages as resizable; it ends when that window closes. The Stand-in's App profile has Wine load no copy of `msvcp140_2` for it alone. |
| `stand-in-call.exe` | Installed only: the main program under another name, which started by that name is the call program, a program of its own as LINE's call plug-in, `LineCall.exe`, is. It shows one window, 318 by 575 like LineCall's call window, a popup with a system menu and a sizing frame it draws no part of, owned by no window, which the window manager manages as resizable. Asked to close it (`WM_CLOSE`), as its close button or the window manager's asks, it does what LineCall does: it asks "End this call?" first, in a message box that belongs to the call window, its default button OK. Confirmed, it hides the call window, and the call ends a second later, as a hang-up leaves for the other side; the program runs on, as LineCall runs from LINE's start to its end. It writes what becomes of its call to `%LOCALAPPDATA%\YaLineStandIn\call`, a word a line, each with the time it happened in milliseconds since 1970: `open` once it has shown the window; `close` when the window is asked to close; `confirmed` or `cancelled`, the answer; `ended` as the call has ended; and `end-session` when the end of a Windows session reaches it, after which it ends at once. Started with `--stay`, it asks nothing when its window is asked to close, and the call goes on. The Stand-in's App profile has a stop ask its windows to close first and confirm its confirmation (`docs/session.md`). |

The sources are the Rust workspace `standin/`, separate from ya-line's because it builds for
Windows: `common` (names, places, the registry), `app` (the main program), `launcher` and `setup`.

## Installing

`stand-in-setup.exe /S` installs without asking, as an unattended install needs; without `/S` it
asks first. It writes both programs, the viewer and the call program to `%LOCALAPPDATA%\YaLineStandIn\bin`, records the install under
`HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Uninstall\YaLineStandIn`
(`DisplayName`, `DisplayVersion`, `Publisher`, `InstallLocation`, `DisplayIcon`), and saves a
shortcut to the launcher in the Start menu (`Programs\Stand-in\Stand-in.lnk`) and one on the
desktop, the way installers do: a shell link object saved to a file. Under Wine, saving a link
into one of those folders starts Wine's menu builder, which writes a menu entry on the Host unless
it is switched off; the shortcuts are there so that a test can tell. Exit status: 0 installed,
1 cancelled, 2 a file could not be written, 3 the registry could not be written, 4 the installer
was built without its programs, 5 a shortcut could not be made, 6 it was started by a path on no
drive, such as Wine's `\\?\unix\` name for a file outside the Prefix's drives, which LINE's
installer does not run from either (it ends with 2).

With `YA_LINE_STANDIN_SETUP_HOLD=SECONDS` in its environment (at most 60), the installer waits that
long before it writes anything, so that a test can act while it runs: without it, an install takes
well under a second, and a test that looks for the installer's process every so often can miss it.

ya-line's double of Wine (`crates/ya-line/tests/assets/wine-double.rs`, `docs/checks.md`) does what
the installer does when the tests of what ya-line does around Wine run it, without running it: it
tells the installer by its bytes and writes the same registry values, programs of the same names
(with bytes of its own) and the same shortcuts, with the same exit statuses and wait. A change to
what the installer does is made in the double too: `tests/wine_double.rs`, which holds the double to
the pinned Runtime, fails until it is.

The Stand-in downloads no plug-ins. Its App profile still says where it would keep them and record
their versions, as LINE does (`[plugins]`: `data\plugin` and `data\stand-in.ini`), so that tests
plant what a plug-in download that did not finish leaves and see Repair clear it
(`docs/reset.md`).

## What it shows

A window opens as much larger as the Prefix's DPI is higher than 96, as LINE's do: the sizes given
here are those at 96 DPI. What a window shows keeps its size.

- **A main window** with a text field, a link (`https://example.com/ya-line-stand-in`) that opens
  through the shell, a button that opens the file dialog, the chosen file's path appearing under
  it, and a More button that opens the More menu. Closing the window hides the Stand-in to its tray
  icon.
- **One instance.** Starting it again while it runs (through the launcher or directly) makes the
  running one show its window; the second process ends at once. A start while one is still
  starting waits for its window; a start while one is ending takes its place once its window is
  gone.
- **A helper it trusts as LINE trusts one.** At each start the main program serves a named pipe,
  starts its launcher as a helper that connects to it, and asks Windows whether the client of the
  pipe runs the launcher's file, `NtQueryInformationProcess` with `ProcessImageFileMapping`
  (information class 44), as LINE asks of its updater and its call plug-in before it trusts them,
  and asks again of another file, its own, which the answer must tell apart. Wine
  11.21 does not answer that question, and ya-line's overlay of the pinned Runtime does
  (`docs/runtime.md`, ADR 0009). What came of it is `helper` in the state, and is written to
  `%LOCALAPPDATA%\YaLineStandIn\helper`, which a start removes first, for a run that reads files.
- **A second top-level window** on request, closed by its close button.
- **Popups**: borderless windows at the bottom right of the work area, stacked upwards in the lowest
  free place, so one never covers another, on top, never activated, owned by nothing. Clicking one
  shows the main window and closes it. Under Wine's X11 driver they are override-redirect windows
  that keep the place they asked for.
- **Shadow windows**: four borderless layered windows along the edges of the main window, of the
  second window and of each Popup, 12 pixels wide, owned by their window, taking the pointer as
  LINE's do to resize their window by its edge (Wine 11 lets the pointer through a window with
  `WS_EX_TRANSPARENT`, which LINE's have not), never activated by the Stand-in, drawn as a gradient
  that is darkest next to the window. Their styles are those of LINE's: popups with the child style
  too, `WS_EX_LAYERED`, `WS_EX_TOOLWINDOW` and `WS_EX_TOPMOST`, enabled, without
  `WS_EX_NOACTIVATE`. Topmost, they lie above every other window of the Stand-in's in Windows'
  stacking, and enabled, one of them is what Wine activates when a topmost window that had the
  activation closes, as the capture's window does. Activated, one has its window's Shadow windows
  drawn anew, itself among them, as LINE's are: Wine made one of LINE's that it had activated a
  managed window, which it does to the active window as its place or picture changes.
  They follow their window's rectangle as Windows sees it and hide with it. Under Wine's X11 driver
  they are override-redirect and transient for their window; Wine leaves one unmapped while it lies
  wholly off the screen. Under sway, Windows' rectangle of a tiled window can stay at its maximized
  size while sway shows it smaller, and the Shadow windows follow Windows' rectangle.
- **The strip**, on request: a borderless window the main window owns, in the middle of the main
  window, first 10 by 120 pixels, as thin as a Shadow window though it is none, as a menu that opens
  growing is at first, never activated and disabled, made larger or smaller, hidden and shown on
  request. Under Wine's X11 driver it is override-redirect and transient for the main window.
- **The More menu**, a menu of its own as LINE's "..." menu is: a click on the More
  button opens a borderless window of 124 by 205 pixels, the size of LINE's, beneath the button,
  its left edge at the pointer: a few pixels from the pointer, as LINE's opened 6 pixels from it.
  It is on top, never activated and owned by nothing, so that under Wine's X11 driver it bypasses
  the window manager in the shape of a Popup, as LINE's menus do. The next press of a mouse button
  on any of the Stand-in's windows, the menu's own included, closes it and does nothing else, and
  so do Escape and another program taking the activation.
- **The list**, on request: a menu whose own window holds its shadow, as those of LINE's drop-down
  lists and menus do: 200 by 160 pixels in dark grey, with a margin of 40 pixels around, its shadow
  in the inner half and the outer half wholly transparent. A layered window that blends by its own
  alpha, over the main window, on top, never activated and owned by nothing, so that under Wine's
  X11 driver it bypasses the window manager. Shown again, it is the same window.
- **A tray icon** with three looks: idle (a teal disc), unread (the disc with a red dot at the top
  right), and other (a grey disc, which no rule of its profile knows, as an icon an update changed). A left click shows the main window, and counts in `tray_clicks`. A right click opens the
  tray menu: Show, Open a second window, Exit. When the shell's tray is not there yet, it adds the
  icon again every second until it is, and again whenever the shell announces `TaskbarCreated`.
- **A version.** It reports the installed version (`DisplayVersion`); a control command schedules
  another version, which becomes the installed one at the next start, as a self-update does.
- It ends on Exit, on the control command `exit` (within three seconds, whatever dialog is open),
  and at the end of a Windows session (`WM_ENDSESSION`), removing its tray icon each time. Told to
  (`end-session refuse`), it refuses the end of a session instead, as a program with unsaved work
  does.
- Started with `YA_LINE_STANDIN_START_HIDDEN=1` in its environment, it shows only its tray icon, as
  an application started on login does; its main window comes when it is shown.
- Started with `YA_LINE_STANDIN_TRAY=double-click`, only a double click on its tray icon shows the
  main window, as LINE's does; a single click is counted and does nothing else. A double click
  counts in `tray_double_clicks` whatever the mode.

## The control interface

A TCP server on `127.0.0.1`, which Wine opens on the Host's loopback interface. Its port is
`YA_LINE_STANDIN_CONTROL_PORT` when that variable is set, else one the system chooses; either way
the port is written to `%LOCALAPPDATA%\YaLineStandIn\control.port`. Send one command per line: its
name, then, after one space, its argument, spaces included. Each gets one line back, a JSON object
with `"ok":true` and the command's values, or `"ok":false` and an `error`. Commands are carried out
on the window thread, in order, and answer once what they asked for has happened; one that cannot
get there within twenty seconds answers with an error. The queue between the server and the window
thread carries no pointers, so another program that posts its message only wakes the window thread.

| Command | Does | Answers with |
|---|---|---|
| `ping` | nothing | |
| `version` | | `version` |
| `end-session refuse` / `end-session accept` | refuses or accepts the end of a Windows session from now on (it accepts at first) | |
| `state` | | everything below at once |
| `show` | shows the main window, as starting again does | |
| `second-start-delay SECONDS` | a Stand-in started again while this one runs waits SECONDS before it asks this one to show its window, as a program that is slow to start may; 0 for none | |
| `hide` | hides the main window | |
| `close` | closes the main window, as its close button does (it hides) | |
| `login-first on` / `login-first off` | from the next start on, or no more, the Stand-in opens a first window and closes it before it makes its main window, as an application that shows a login window first does | |
| `frameless on` / `frameless off` | from the next start on, or no more, the main window has no frame, as LINE's has none: a popup with a system menu, the buttons to minimize and maximize it, and a sizing frame it draws no part of, which Wine has the window manager manage as resizable and asks no decorations for; maximized, it covers its monitor's work area, as LINE's does, not the whole monitor | |
| `minimize` | shows the main window minimized and not activated, as X saw LINE's main window when a message arrived while LINE was in its tray | |
| `grab X Y WIDTH HEIGHT` | grabs that part of the screen as Qt's `QScreen::grabWindow(0)` does, LINE's capture tool among its users: `BitBlt` from the screen's DC with `CAPTUREBLT` | `copied`, whether the copy succeeded; `lines`, the lines GetDIBits read; `nonblack`, its pixels that are not black; `common`, its most common colour as `#rrggbb` |
| `capture [mark]` | captures the screen as LINE's capture tool does: a window over the whole screen and 50 pixels beyond it on every side, topmost, layered and transparent, with `mark` an opaque `#c03030` square over the screen's part from 100 to 200 across and down; then the screen copied as `grab` copies it, in four by four parts, and with `mark` the mark's part, from a thread of its own; the window thread goes on meanwhile | nothing |
| `capture-result` | how far the capture got | `capture`: `open`, whether its window shows; `x_window`, that window's X window; `window`, where the window is; `clicks`, where it was clicked, on the screen; `keys`, the virtual-key codes of the keys it heard pressed; `done`, whether every part is copied; `took_ms`; `parts`, each with its place and size and what `grab` tells of it; `mark`, what `grab` tells of the mark's part, or null |
| `capture-end` | closes the capture's window | nothing |
| `flash` | flashes the main window until it comes to the foreground, as an application does for something new: Wine asks the window manager for attention for it | |
| `maximize` / `restore` | maximizes the main window, as the application's own maximize button does (LINE's draws its own), or restores it | |
| `full-screen on` / `full-screen off` | turns the main window full screen, or back, as an application does of its own accord, such as a video player: a popup without any frame over its whole monitor; fails when it is so already | |
| `second` | opens the second window, or shows it | |
| `close-second` | closes the second window | |
| `call X Y` | opens the call window at `X`, `Y`: a 304 by 66 popup with a system menu and a sizing frame it draws no part of, a topmost tool window shown without activation, owned by no window, as a call plug-in's Popup for a call coming in is under Wine; the window manager manages it as resizable | |
| `close-call` | closes the call window | |
| `viewer` | starts the viewer, `stand-in-viewer.exe`, as LINE starts its media plug-in, after removing the file the viewer writes | `pid`, its Windows process identifier |
| `close-viewer` | asks the viewer's window to close, as its close button would; fails when there is none | |
| `call-program [stay]` | starts the call program, `stand-in-call.exe`, as LINE runs its call plug-in, after removing the file the call program writes; with `stay`, one that asks nothing and goes on with the call when its window is asked to close | `pid`, its Windows process identifier |
| `library NAME` | loads the library `NAME.dll` in the main program and frees it again | `library`: `loaded`, or `missing` when Wine loads no copy of it |
| `popup [SECONDS [TEXT]]` | raises a Popup that shows TEXT, or its number without one, closed after SECONDS when that is given and not 0; fails when it cannot be made | `popups`, the number open |
| `popup-move` | hides every open Popup, moves it 8 pixels up and shows it again, as an application that stacks its Popups anew may | `popups` |
| `close-popups` | closes every Popup | `popups` |
| `more-menu-move` | hides the open More menu, moves it 8 pixels down and shows it again, as an application that moves its open menu may; fails when it is not open | |
| `list` / `list-hide` | shows the list, in the window it had before when there is one, or hides it | |
| `strip` | opens the strip: a window the main window owns that bypasses the window manager, in the middle of the main window, 10 by 120 pixels, as thin as a Shadow window though it is none, as a menu that opens growing is at first | |
| `strip-size <width> <height>` | makes the strip that size, its top left corner where it was | |
| `strip-hide` / `strip-show` | hides the strip, or shows it again, not activated | |
| `strip-close` | closes the strip | |
| `tray idle` / `tray unread` / `tray other` | sets the tray icon's look: a teal disc, the disc with a red dot, or a grey disc that no rule of the Stand-in's profile knows; fails while there is no icon, which then shows that look when it comes | |
| `tray-click` | does what a left click on the tray icon does, without counting as a click | |
| `menu` | opens the tray menu, as a right click does; answers once it shows | |
| `menu-choose show\|second\|exit` | chooses an item of the open tray menu; answers once the menu has closed and the item has run | `menu_last` |
| `menu-close` | closes the tray menu; answers once it has closed | `menu_last` |
| `set-text TEXT` | puts TEXT in the text field | |
| `text` | | `text`, the field's content |
| `link [URL]` | acts as a click on the link, or opens URL through the shell instead | `links`, how many times one opened |
| `file-dialog` | opens the file dialog, as the button does; answers once it shows | |
| `file-dialog-choose PATH` | types PATH (a Windows path) into the open dialog and confirms; answers once the dialog has closed with the choice, or fails when the dialog refuses the path, after closing its message box | `chosen` |
| `file-dialog-cancel` | cancels the open dialog, closing its message box first if it shows one; answers once the dialog has closed | |
| `file-dialog-places` | | `places`: the places the open dialog's "Look in" box lists, by their names |
| `item-dialog open\|save\|folder[\|OPTION...]` | opens the Common Item Dialog (`IFileOpenDialog`, `IFileSaveDialog`) modal to the main window, as Qt opens LINE's, after answering; the options, each after a `\|`: `multiple`, `folder=PATH` (a Windows path to start in), `name=NAME`, `title=TITLE`, `ok=LABEL`, `type=NAME:PATTERNS` (each file type in its order), `index=N` (the type shown first, from 1) and `refuse-first` (the first `OnFileOk` refuses the choice) | |
| `item-dialog-result` | | `dialog`: `open`, whether it shows, and `result`, how the last one ended: `hr` (what `Show` gave, `0x800704c7` when cancelled), `paths` (what `GetResults` or `GetResult` gave), `type_index`, `folder`, `file_ok_calls` and `file_ok_paths` (what `GetResults` gave when `OnFileOk` came, as Qt keeps it); and `wines_dialog`, whether a dialog of Wine's shows |
| `item-dialog-cancel` | cancels Wine's own item dialog, as its Cancel button does | |
| `write-file PATH` | writes a file at PATH, a Windows path, as an application writes the file a save dialog named | |
| `folders` | | `folders`: `drives`, the drive letters Windows lists (`["C:"]`), and `known`, the Windows paths of Desktop, Documents, Downloads, Pictures and Videos |
| `save-download NAME` | writes a file named NAME into the Downloads folder, as an application saves a file it received | `path`, its Windows path |
| `save-marked PATH` | writes a file at PATH, a Windows path, then its zone information, `[ZoneTransfer]` and `ZoneId=3`, to `PATH:Zone.Identifier` through CreateFileW, as LINE marks a file it saves; Wine makes that a file of its own beside it | `path`, its Windows path |
| `open PATH` | | `opens`: whether the file at the Windows path PATH opens for reading |
| `explore select PATH`, `explore folder PATH` | starts Wine's file browser as LINE's "Open folder" does: `CreateProcessW` with the command line `explorer /select, PATH` (or `explorer PATH`), the program a bare name found on the search path, the path unquoted | `process`, its Windows process id |
| `dropped` | | `paths`: the files dropped onto the main window from the Host since the last time, as Windows handed them over; the main window takes drops |
| `title TEXT` | sets the main window's title | |
| `edit-rect` | | `edit`: the text field's rectangle as Windows sees it, `[left, top, right, bottom]` in screen coordinates |
| `rects` | | `main`, `second`, `strip`, `more_menu`, `list` and `popups`: each window's rectangle as Windows sees it, frame included, `[left, top, right, bottom]` in screen coordinates (`second`, `strip`, `more_menu` and `list` are `null` without one); and `more`, the More button's |
| `dpi` | | `dpi`, the vertical DPI the Stand-in sees |
| `fonts` | | `families`: the font families Windows lists, by name, vertical variants left out |
| `outline-failures` | | `families`: the families Qt takes for outline fonts, TrueType ones and any with a `cmap` table, as Qt's Windows font engine decides, for which Windows gives no outline metrics: what a Qt application such as LINE crashes on (Wine bug 53795). A colour emoji font made of bitmaps is one: Windows calls it a raster font |
| `glyphs` | draws a text in Chinese (Traditional and Simplified), Japanese, Korean, Thai and emoji, each in the Windows font an application of the language asks for (`Microsoft JhengHei UI`, `Microsoft YaHei UI`, `Yu Gothic UI`, `Malgun Gothic`, `Leelawadee UI`, `Segoe UI Emoji`), a character at a time, without smoothing | `languages`: for each, `face`, the font Windows gave, and `missing`, how many characters drew as that font's missing-glyph shape (an unassigned code point drawn in it) or as nothing |
| `update VERSION` | schedules VERSION for the next start | `pending` |
| `exit [SECONDS]` | ends the Stand-in after answering, within three seconds; with SECONDS, its windows and its tray icon go at once, and its process that much later, as LINE's process ends a moment after its windows have gone | |

`state` answers with `version`, `main` (`shown` or `hidden`), `active` (which of its windows has
the activation: `main`, `second`, `shadow`, `capture`, `other`, or `none`), `minimized` (whether
Windows considers the main window minimized, shown or not), `maximized` (whether it considers it
maximized), `second` (`none`, `shown` or `hidden`), `popups`, `shadows` (how many Shadow windows
Windows considers visible), `tray` (`idle`, `unread` or `other`), `tray_icon` (whether the icon is in the shell's
tray), `tray_clicks` (clicks that reached the icon through the tray), `tray_double_clicks` (double
clicks that did), `right_clicks` and `wheel_turns` (presses of the right button and turns of the
wheel that reached the main window), `work_area_changes` (how many times Windows told the main window
that the screen's work area changed), `menu` (whether the tray menu is open), `menu_last` (the last
item chosen), `more_menu` (whether the More menu shows), `file_dialog` (whether it is open),
`main_enabled` (whether the main window takes input: not while a modal dialog shows), `x_window`
(the main window's X window, as Wine's X11 driver names it on the window),
`chosen` (the last file chosen), `text`, `title`, `links` and `helper` (`waiting` until the helper's
exchange ends, then `authenticated` when the answer is yes for the launcher's file and no for the
other, `refused:STATUS` with the first answer's status in hexadecimal, `lenient` when the other file
is taken for the client's image too, or `failed:STEP` when the exchange itself did not happen, as
`failed:connect` for a helper that does not connect within 15 seconds), `viewer` (what the last
viewer started wrote, `msvcp140_2=loaded` or `msvcp140_2=missing`, empty until it wrote it),
`call_program` (what the last call program started wrote, its words apart by spaces without their
times, as `open close confirmed ended`; empty until it wrote one), and the locale it runs with, as
Windows reports it: `locale`, the user's locale (`GetUserDefaultLocaleName`, such as
`ja-JP`), `ui_language`, the user interface's language (`GetUserDefaultUILanguage`, a language
identifier as a number: 1041, 0x0411, for Japanese), and `code_page`, the ANSI code page of programs
that are not Unicode (`GetACP`: 932 for Japanese).

The menu and the file dialog are modal, and the other commands keep working while they are open.
The file dialog refuses a path that does not exist with a message box of its own; the Stand-in
closes that box before it tells the dialog anything else, because pressing a dialog's button while
its message box runs leaves the program stuck under Wine. The Stand-in is DPI-aware for the system
DPI, so `dpi` reports the DPI the Prefix is set to.

## What it imitates, and what it cannot

The Stand-in imitates what LINE shows a desktop, as far as it is known before it is confirmed
against LINE itself:

| LINE does | The Stand-in |
|---|---|
| installs per user into the local application data with its own unattended installer, and records its version in the registry | the same, with `/S` |
| its installer ends at once, with exit status 2, when it is started by a path on no drive | the same, with exit status 6 |
| starts through a small launcher program that starts the main program | the same |
| trusts a helper that connects to its pipe only when Windows says it runs the expected file (information class 44) | the same, with its launcher as the helper |
| puts shortcuts in the Start menu and on the desktop, as Windows installers do (not yet checked against LINE's installer) | the same, as shell links |
| keeps one instance: starting it again shows the running one's window | the same, by a named mutex and a registered window message |
| hides to its tray icon when its window is closed | the same |
| draws its main window's frame itself, so that Wine asks the window manager for none | the same when told (`frameless on`); with a frame otherwise |
| opens further top-level windows (chats) | one second window |
| shows notifications as windows it draws itself, without taking the focus | Popups |
| places borderless layered windows around its windows to draw shadows | four Shadow windows around each window, Popups included |
| shows a tray icon whose picture changes when something is unread, and a menu on it | three looks and a three-item menu |
| opens menus of its own beside the button clicked, borderless windows owned by no window | the More menu |
| draws the shadow of its menus and drop-down lists in a transparent margin of their own window, and shows a list again in the same window | the list, on request |
| has text fields, opens links in the browser through the shell, and opens files through the file dialog | one of each |
| updates itself, the new version taking effect at the next start | `update VERSION` and a restart |
| runs its call plug-in, `LineCall.exe`, as a program of its own, which shows a call's window | the call program, on request |

What it cannot reproduce belongs to the real-LINE layer:

- anything of LINE's own UI toolkit: how it draws text and emoji, its own input fields and how
  they talk to an input method, how what its windows show scales, and its defects under Wine;
- the exact window styles, sizes and placement of LINE's Popups, the sizes, number and placement
  of its Shadow windows (LINE draws a window's shadow with eight, one along each side and one at
  each corner), its tray icon's pictures and any states beyond idle and unread, and its menu's
  items, until they are confirmed against LINE itself, as the styles of its Shadow windows were,
  from their structure alone;
- login, the network, LINE's content, calls, media and its embedded browser;
- LINE's real updater, which downloads and replaces files, and its installer's own checks;
- whatever makes real LINE exit at startup before the maintainer-supplied step is in place.
