# Sessions and the Supervisor

A Session is the application running in an Environment. Its processes are Wine's processes whose
environment names the Environment's Prefix in `WINEPREFIX`, exactly, and that Provisioning did not
start. Its Supervisor is a `ya-line` process that starts the application, watches it, answers the
commands that control it and writes its log. The code is `crates/ya-line/src/session.rs` (windows,
starting, showing, stopping), `crates/ya-line/src/procs.rs` (membership),
`crates/ya-line/src/supervisor.rs` (the Supervisor) and `crates/ya-line/src/control.rs` (the
commands).

## Membership

A process belongs to the Session when all three hold:

- its environment has `WINEPREFIX` equal to the Prefix's path, byte for byte (a Prefix whose path
  merely begins the same way is another Prefix);
- it runs one of Wine's own executables: a loader (`wine`, `wine64`, `wine-preloader` and the
  like) or a wine server. A shell where a person exported `WINEPREFIX`, ya-line itself, and Host
  programs the application started, such as the browser a link opened, are not the Session's:
  they are neither counted nor ended;
- it does not carry `YA_LINE_PROVISIONING`, which every Wine process Provisioning starts gets. What
  Provisioning runs, and what an interrupted run of it left, is never taken for a Session.

## The commands

```bash
ya-line start
```

Provisions the Environment unless the application runs (`docs/provisioning.md`), starts a
Supervisor and asks it to start the application. It returns once the application's first main
window has been seen, with the `status` record and a `session` record with `event=started`. When no
main window comes within `session.start_timeout` seconds (120 unless set), the Session is stopped,
nothing of it is left running, and the command fails with `session/no-window`; when stopping it
fails too, the command fails with `session/stop-failed` and the Supervisor goes on looking after
what is left. An application that ends before it shows a window fails it with
`session/exited-early`. A `ya-line start` while the application runs starts nothing and asks it to
show its window (`event=shown`). An application that has just ended, as when its user quit it, does
not run, although Wine keeps its server and its own programs for some seconds more: a start waits
for those and the Supervisor to end, ten seconds at most, and then provisions and starts it anew.
Wine's own programs are told by their names (`procs::WINES_OWN`), those of every service its setup
registers among them, as Wine starts one once a program asks for it: `lsass.exe` for LINE. An
application that is still ending runs, though it has no window to show: LINE's process goes on for
a moment once its windows and its tray icon have gone. A start that finds no icon to double-click
gives it fifteen seconds to end, and goes on then as after its end; an icon that comes back
meanwhile is double-clicked. `ya-line start --hidden`, which start on login runs
(`docs/desktop.md`), brings no window into view and closes the application's main windows once the
start is answered, as their close buttons would (`event=hide start=hidden windows=N` in the session
log); while the application runs it starts nothing and shows nothing. A start that asks for the
window, made while a hidden one is under way, makes it show the window instead. The Supervisor
starts the application only while no Provisioning and no reset holds the Environment's Provisioning
lock, which it holds itself for the moment the application starts: one that came between the start's
Provisioning and the Supervisor fails the start with `session/environment-busy`, and one that comes
after finds the application running (`docs/reset.md`).

```bash
ya-line show
```

Asks the running application to show its window, the way its App profile says (`show.method`): the
Stand-in by running its entry point again, which it answers by showing its window, and LINE, which a
second start does not show, by a double click on its tray icon. The command answers with the
`status` record and `event=shown` once a main window is seen, `session/show-failed` when none comes
within thirty seconds, and `session/not-running` when the application does not run.

```bash
ya-line stop
```

Ends the Session by the gentlest level that works, each with a time limit, and says which was
needed: a `stop` record with `state=trying` as each level begins, with `processes`, how many the
Session had then, one with `state=asked` as `close` ends (below), and one with `state=done` and the
`level` that ended it (`level=none` when nothing ran):

| Level | What happens | Time |
|---|---|---|
| `close` | The windows of the programs the App profile names in `stop.close_first` are asked to close, as their close buttons would (`WM_DELETE_WINDOW`), and the confirmation such a program asks for, when the profile says it asks for one (`stop.confirm`), gets Return, its default button. The stop then waits for the windows asked to go, and a moment more: a program that holds something another side waits on, as LINE's call plug-in, `LineCall.exe`, holds a call, gets to finish it before it is ended. | 5 s |
| `end-session` | `wineboot --end-session --shutdown`: every program is asked to end, as when Windows shuts down, and none that starts with Windows is started again. Once the last of them has ended, the wine server and Wine's own programs are ended as in the next level. | 30 s |
| `wineserver` | The wine server is ended (SIGTERM, on which it writes the registry out). Then the programs it served are killed: a program of Wine 11 that waits inside its own process does not notice that its server has gone. | 10 s |
| `force` | Every process of the Session is killed, again for any that starts meanwhile. | 5 s |

`close` asks those programs' windows that the window manager manages and that the application shows:
mapped, also on a workspace that is not shown, or minimized, which the window manager keeps iconic
(`WM_STATE`), and may unmap; a window the application hid is neither. It tells them by Structural
signals only. A window that bypasses the window manager, as a Shadow window or a menu does, has no
close button and is not asked, and neither is one of Wine's 1-by-1 helper windows, which no one
sees.

Asked so, LineCall keeps its call window and asks "End this call?" first, in a dialog whose default
button ends the call; Return in it ended the call on both sides within about a second (2026-12-19).
A confirmation, for the stop, is a window that such a program makes within two seconds of the
request, managed and shown, that belongs to a window asked (`WM_TRANSIENT_FOR`) and is of the same
process. The stop presses Return in it as the keyboard does (XTest), and only while the keyboard's
focus is in it: a program takes such a key for the user's, as it may not take one sent to its
window, and the key goes where the focus is. So a confirmation without the focus is first activated
through the window manager, as a pager asks for its user (`_NET_ACTIVE_WINDOW`): the focus is the
window manager's to give, on sway as on X11, and one a client set behind its back it may take back.
And the stop holds the X server (`GrabServer`) from its look at the focus to the key's release, so
that no other client, the window manager or one the user types into, can move the focus in between:
Return never reaches a window it was not meant for. A confirmation that does not get the focus is
not answered.

Once no window asked shows, gone or hidden, the stop waits two seconds more, for what the program
does then to leave, as a call's hang-up leaves for the other side; not when the program has ended,
which leaves nothing of it to finish. It does not wait for the program to end: LineCall runs from
LINE's start to its end. Windows that do not go, as when the program goes on with what it was doing
or its confirmation is not answered, are waited for until the level's time is up. Either way the
stop goes on to `end-session` then, unless nothing of the Session is left, and says what came of its
requests: `level=close state=asked`, with `windows`, how many it asked, `confirmed`, how many
confirmations it pressed Return in, and `left`, how many of the windows asked still showed. `close`
is skipped, and nothing is waited for, when the App profile names no such program, none of their
windows shows, no wine server runs to carry the programs' requests, or no X display can be reached:
a stop out of a call takes no longer than before. A display that takes the connection and answers
nothing, as one that hangs, is given two seconds.

The wine server would stay some seconds after the last program, for a next one, and a stop does not
wait for it: ended by SIGTERM it writes the same registry as when it ends by itself. As long as
another program is left, the stop waits for it, until the level's time is up: one that refuses to
end, as while it asks its user about unsaved work, one that does not answer, and one without a
window, which `wineboot` does not ask. A `wineboot` that cannot be started, or that does not run to
its end, has asked nothing, and the next level follows at once.

A stop that ends the Session also ends a `ya-line start` or `ya-line show` still waiting for the
application's window: each fails with `session/stopped`, and nothing starts the application again.
`end-session` is skipped when no wine server runs or the Runtime the Session runs on
(`docs/runtime.md`) has no `wine`, and `wineserver` when no wine server runs. What remains after
`force` is reported as `session/stop-failed`, and so is a process table that cannot be read, as it
does not say what is left. A process is signalled only while it is still the Session's, through a
process file descriptor, so a process id the system gave to another program meanwhile is never
signalled. The Supervisor ends with the Session, and answers only after it has let go of the
Environment, so a command run after `ya-line stop` returns never meets it. When it has not answered
after 90 seconds, longer than the levels take together, the command ends the Session itself, as it
does when none runs.

```bash
ya-line restart
```

Ends the Session as `ya-line stop` does, with its records, then starts the application as
`ya-line start` does, with its records, and returns once a main window has been seen again: the
application reads anew what a setting changed while it ran reaches only at a start (`restart=yes`
in `ya-line config`'s records, `docs/records.md`). The Launcher's Restart now, in its notice of the
settings that wait for a restart, runs it (`docs/launcher.md`). An application that does not run is
started; a stop that fails starts nothing, and the command fails with the stop's error.

`ya-line status` reports the Session (below). A Session that runs without a Supervisor, because its
Supervisor was killed, is adopted by the next `ya-line start`, `ya-line show` or `ya-line status`: a
new Supervisor takes it over, and the application is not started again.

`ya-line provision` does not change an Environment while its application runs: it fails with
`provision/prefix-busy` at once. While a Provisioning runs, `ya-line status` reports
`state=provisioning`, and a `ya-line start` waits for it to end.

## The Supervisor

One Supervisor per Environment, enforced by locks that the live process holds:
`<runtime>/<environment>.lock`, beside its socket, where `<runtime>` is `$XDG_RUNTIME_DIR/ya-line`,
or `$XDG_STATE_HOME/ya-line/run` without `XDG_RUNTIME_DIR` (`<root>/run` under `YA_LINE_ROOT`); and
`.supervisor.lock` in the Environment's directory, so that a command run with another runtime
directory still finds the Environment supervised. A second Supervisor finds a lock taken, reports
`supervisor state=elsewhere` and ends. A Supervisor that cannot read the configuration or the
Runtime it needs ends before it opens its socket, so that no client waits on it.

It runs from the copy of `ya-line` in the data directory (`<data>/bin/ya-line`, ADR 0003), without
standard streams, in the root directory, and in a process group of its own, so it outlives the
command, the terminal and the Launcher window that started it, and keeps no directory busy. The
application starts in its entry point's directory, as a Windows shortcut would start it. The
Supervisor ends when the Session has ended: when no process of the Session remains and no program
it started is still on its way to becoming one. A Supervisor that finds no Session waits ten
seconds for a `start`, then ends.

It looks at the process table and the X display four times a second. A process table that it cannot
read, as while it has as many files open as it may, is not taken for a Session that has ended: the
next look decides. Windows are the display's mapped windows that name a process (`_NET_WM_PID`) of
the Session, made by one of the application's own programs (`processes.images` in the App profile,
so that Wine's helpers do not count), and classified by the profile's window rules. A window counts
while it is mapped, also on a workspace that is not shown, as one i3 hid with its workspace; i3 does
not map a window it opens on such a workspace, which a start and a show request count all the same
(Compositor rules). Only Structural signals are read (ADR 0006).

An X display that hangs, and takes a connection without ever answering, holds neither the Supervisor
nor a command up for long. The Supervisor waits two seconds for a connection to it, tries again only
every ten seconds, and tells the windows and the tray as `unknown` meanwhile; one it is connected to
gets five seconds for an answer. As it starts, it waits longer, as it decides then what it does for
the Session: ten seconds for a start, as at a login the display may only come up, and three for a
Session it adopts. When the display does not answer by then, the Supervisor runs without the Tray
bridge (`event=tray bridge=failed`), and starts the Popup watch once the display answers. A session
bus that hangs is given two seconds for a connection too, and `notifications` is `unknown` until it
answers.

A watch of its own stops each Wine file browser that a program of the Session starts, as LINE's
"Open folder" starts one, as soon as it starts, and the Supervisor hands the folder it was started
for to the Host's file manager when `folders.open_with` says so, or lets it go on
(`docs/handoff.md`).

A stop runs beside the Supervisor's loop, which goes on publishing the status meanwhile; a `start`
or `show` that comes during a stop waits for its end, and what the tray asks for during a stop is
dropped. As it ends, the Supervisor removes its socket and releases its locks before it answers and
closes the connections it has: a client whose request came too late gets no answer at all, and sends
the request once more, to a new Supervisor.

### The application's version and the Compatibility list

The Supervisor reads the installed application's version at every Session's start and end
(`docs/compatibility.md`): from the Prefix's registry files as it starts; through the wine server,
with Wine's own `reg query`, once a start's first main window shows, or at once for a Session it
adopts, since an application that updates itself as it starts, as LINE does, changes the value in
the wine server long before the files show it; and from the files again as the Session ends, when
the wine server has written them out. A start is answered once that read is done, so that its
status and the next tell the version the Session runs; the start's time limit stops counting when
its first main window shows. The read runs on a thread of its own, at most ten seconds, marked as
ya-line's own like Provisioning's programs, so that it is never a member of the Session. Each change
of the version is noted in the session log with what the Compatibility list in use says of the new
one (`event=version read=start|end version=... previous=... compatibility=... advisory=...`), and
the status the Supervisor publishes carries the version it read last; a read that failed is noted
too (`event=version read=start failed=...`), without a path.

As it starts, the Supervisor notes whether it fetches the Compatibility list (`event=compatibility
fetch=on|off|unavailable`), and it fetches it at most once a day, as it starts and, while the
Session runs, whenever an hour has passed and a day has passed since the last attempt began, on a
thread of its own; it reads the `compatibility.fetch` setting each time. What each attempt came to
is noted (`event=compatibility outcome=updated|not-newer|unusable|failed|unkept reason=...`); the
status then tells what the new list says.

When the status offers a Runtime update, as a list that recommends another Runtime than the one in
use does (`runtime.update`, `docs/runtime.md`), the Supervisor tells of it in one Native
notification, whatever `notifications.mode` says, through the Host's notification service: from
ya-line, under ya-line's name and icon, a sentence in the Launcher window's language that names the
Runtime by its Wine version and revision (`Wine 11.21 (ya-line5)`), and an action, Open ya-line,
which a click takes: it opens the Launcher window as the tray's Open ya-line does, whose main view
offers the update. It tells of each Runtime once: the file `runtime-update.told` in ya-line's data
directory names the last one told of, so that a Session started again says nothing more, and a list
that recommends another Runtime later, as it is fetched while the Session runs, has that one told
of. It tells only while a notification service serves the session bus, and tries once in a Session
for each Runtime; the session log notes what came of it, by the Runtime's identifier
(`event=runtime update=... told=yes|no reason=...`), and each click (`event=notification
action=open`, with `failed` when the window could not be opened).

### The Tray bridge

Unless the `tray.bridge` setting is `false`, the Supervisor starts the Tray bridge before it starts
the application (ADR 0007): where no XEmbed tray of the Host's holds the display's tray selection
and a StatusNotifierItem host shows items, the bridge holds the selection, and presents the
application's tray icon as a StatusNotifierItem. It holds only icons of the Session's processes,
and takes the selection over from a bridge of the same Environment, as a Supervisor that replaces
another finds one; another Environment's bridge, and a tray of the Host's, are never taken from.
Where an XEmbed tray of the Host's holds the selection, Wine docks the icon there and the bridge
presents nothing. When that tray goes, the bridge leaves the selection to it for two seconds, so
that a panel that starts again gets it back, also one that would not take it from an owner; then
it takes it if a StatusNotifierItem host shows items. Without a host it leaves the selection free:
the icon could show nowhere, and the selection held would only keep a panel's tray from it. Once
it holds the selection, it keeps it until it ends or a tray takes it; a tray that takes it gets
the icon.

The item's title is the application's name and its id `ya-line-<profile>`, the same in every
Session; its picture is the icon's, the one part of the application's windows ya-line reads (ADR
0006), and the App profile's tray rules tell what it shows (below). Activating it hides the
application when a main window is shown, by asking each main window to close, as its close button
does, which an application that lives in the tray takes as hiding there; otherwise it shows the
application as `ya-line show` does. A window in a modal state ignores the request, as it ignores its
close button, and stays shown. A main window on a workspace that is not shown counts as shown. Its
menu offers three entries, in the Launcher window's language (`general.language`, or the Host's from
`LC_ALL`, `LC_MESSAGES`, `LANG` and `LANGUAGE` for `system`): Show, as `ya-line show`; Open ya-line,
which runs the AppImage ya-line was last started from (`docs/appimage.md`) to open the Launcher
window, and does nothing but say so in the session log when no AppImage is known; and Quit, which
ends the Session as `ya-line stop` does. The item registers again with a StatusNotifierItem watcher
that starts again, as a panel that restarts brings one, and goes with the Session: the Supervisor
stops the bridge as it ends, before it answers the stop.

On a desktop with no tray at all, neither an XEmbed tray nor a StatusNotifierItem host, Wine docks
the application's icon nowhere, and an application that a double click on its icon shows, as LINE,
could not be shown again once hidden. So a show request that finds no tray holding the selection,
whether from `ya-line show`, the Launcher window's Show or a second start, has the bridge keep the
icon from then on: it takes the selection as it does for a host, Wine docks the icon with it, and
the double click waits until the bridge has read the icon's picture, within the show's time. Nothing
shows of it, and `tray` stays `none`; but the icon is observed from then on, and `unread` follows it
(ADR 0007).

The session log holds what the tray did: `event=tray` with `bridge=started`, `off` or `failed`
(and why), or `bridge=keep` when a show had it keep the icon; with `note`, what the bridge did, in Structural signals only (window and process ids);
with `action=activate`, `show`, `open` or `quit` as the item is used; and `event=hide` when the
application's windows are asked to close. `ya-line status` says where the icon shows (`tray`,
`docs/records.md`), and so does Doctor (`host/tray`).

While the bridge holds the icon, the App profile's tray rules read each new picture of it, in the
Supervisor's process, and tell its state (`docs/app-profile.md`): the Unread indicator, which
`ya-line status` reports as `unread` within a second of the picture's change. While the state is one
the rules say is unread, the item asks the StatusNotifierItem host for attention (its status is
`NeedsAttention`, and `Active` otherwise; the host is told of each change). Where the bridge does
not hold the icon, as while an XEmbed tray of the Host's holds it or the icon asks to be hidden,
the icon is not observed and `unread` is `unknown`; so it is for a picture no rule knows, as an
application's icon after an update may be, of which the session log notes the first in the
Session, by its state alone: `event=icon state=unrecognised`. Neither the picture nor any part of
it is written anywhere, and the session log's status records leave `unread` out.

### Notifications

The `notifications.mode` setting says how new messages announce themselves; the Supervisor reads
it as it starts. With `popups`, the default, the application's own Popups show as it shows them,
and ya-line sends nothing. With `native` and `both`, the Supervisor watches the windows the X
display maps at its top level and tells the application's Popups apart by the App profile's window
rules, by Structural signals only (whether a window bypasses the window manager, whether it belongs
to another, and its size). A window of a Popup's shape that maps with the pointer on it, or within
32 pixels of it, is a menu the user opened, and no Popup: a menu opens beside or beneath
the button the user just clicked, LINE's call menu 3 pixels below the pointer and its "..." menu 6
pixels to its right, while a Popup comes on its own, and LINE's menus are like its Popups in all the
rules see: override-redirect, owned by no window, and as thick. The margin grows with the DPI the
Prefix has the application draw at (`docs/scale.md`), to 64 pixels at 200 percent, as the
application's buttons and menus do. The Supervisor asks the display where the pointer is as such a
window maps, as it asks the window's size and place: Structural signals, never the window's pixels
(ADR 0006). The pointer counts while it is over a window of the display's, as it is when the user
clicks in one. Under a Wayland compositor the display hears of it nowhere else, and goes on naming
the place where it left: a Popup that maps there is no menu. A menu is never hidden, and nothing
arrives with it, in any mode. One the application shows again within two seconds of hiding it, as
when it moves it while it is open, is the same menu wherever the pointer is by then; a later map is
told anew. So a Popup that maps while the pointer rests on its place, or that near, over a window of
the display's, as when the pointer is in the corner of the screen where Popups slide in, shows as
the application's own Popup, and nothing arrives; and a menu that opens farther from the pointer, as
one opened from the keyboard may, is taken for a Popup. Something arrives when a Popup maps or when
the Unread indicator turns
from no to yes; the first arrival of a burst, which lasts while arrivals come less than ten seconds
apart, sends one Native notification through the Host's notification service
(`org.freedesktop.Notifications`): the application's name, one fixed sentence in the Launcher
window's language that says only that something arrived (ADR 0006), and ya-line's icon. Clicking it
shows the application as `ya-line show` does; a click the notification service reports for another
program's notification, or from another sender, shows nothing. With `native`, each Popup is unmapped
the moment it maps, with every window it owns, and stays so when the application moves it or shows
it again: a Popup is override-redirect, so nothing comes between its map and the screen, and the
application goes on counting it open and closes it as it would. The Popups are hidden only while
Native notifications can go in their place: while a notification service serves the session bus,
which a thread of the Supervisor's asks every two seconds, and the last notification went. Once they
cannot, the Popups of the last ten seconds show again, which the application may have open still; an
earlier one stays hidden, as the display does not tell whether the application closed it since. The
next ones are not hidden until a notification goes again or a service comes. A Popup watch that
ended, as when its display failed, or that could not start, is started again every five seconds
until it runs. The Popup watch runs in every mode while the Shadow windows are hidden (the default),
and on sway while the Compositor rules are on, which keep the application's override-redirect
windows from the keyboard's focus there.

Under GNOME Shell, while Native notifications are on (`native` or `both`), the Popup watch also
takes back the attention the application asks for its windows. Wine asks the window manager for
attention (`_NET_WM_STATE_DEMANDS_ATTENTION`) for a window the application flashes, as LINE flashes
its main window when a message arrives, and GNOME Shell shows a banner of its own for it ('"LINE"
is ready'), which stays until the user is active again or the application is focused, and holds the
Native notification back behind it meanwhile. The watch asks the window manager to remove the state,
as a pager may (EWMH), as soon as the window manager sets it, and GNOME Shell takes its banner away.
The other desktops show the attention in their taskbars, as Windows' taskbar does, and keep it; so
does GNOME Shell with the Popups alone. The window manager is told by the name it gives itself
(`GNOME Shell`). The session log notes the duty as the Supervisor starts (`event=attention
clear=on|off`).

The session log notes the mode and the service as the Supervisor starts (`event=notifications
mode=... service=...`), each change of the service (`event=notifications service=...`), a Popup
watch that could not start, once until it starts again (`event=popups watch=failed`, then
`watch=started`), or that ended (`watch=ended`), and each click on a notification
(`event=notification action=show`, or `action=open` for a Runtime update's); not the notifications
of arrivals sent, nor one that failed, and its status
records leave out the counts of Popups and Shadow windows, so that it does not keep when messages
arrived. `ya-line status` says whether a notification service serves the session bus
(`notifications`), and Doctor warns when none does while the setting asks for Native notifications,
and skips the check otherwise (`host/notifications`).

What the Popup watch decides about Popups, menus and Shadow windows, and the notification type it
adds as a window maps, is decided apart from where it reads the display and acts on it
(`crates/ya-line/src/popups/decide.rs`): the watch looks at a window, hands the look to
the decisions as a value, and does what they say. With `YA_LINE_POPUP_WATCH_RECORDS` naming a file
in the Supervisor's environment, the watch writes each look there, a record a line in the format of
`docs/records.md`: a window's identifier, whether it bypasses the window manager, whether it is the
application's and by which program, the window it belongs to, its place and size, whether its types
hold the notification type, where the pointer is, and whether the Popups are to be hidden; never a
title or a pixel (ADR 0006). A test replays such records and holds the decisions, without Wine or a
display; a Bench run writes them while `YA_LINE_TEST_WATCH_RECORDS` names a folder
(`docs/checks.md`).

### Compositor rules

The Supervisor tells the compositor of the Host's session as it starts. sway and i3 by the first
IPC socket that answers, of the one i3 names on the display's root window (`I3_SOCKET_PATH`),
`SWAYSOCK` and `I3SOCK`, so that a variable another session left behind names nothing; Hyprland by
`HYPRLAND_INSTANCE_SIGNATURE`, which ya-line tells apart but gives no command. Any other desktop is
none of them.

On sway and i3, unless the `compositor.rules` setting is `false`, the main window a start or a show
request asks for (`ya-line start`, `ya-line show`, the tray's Show, a click on a Native
notification) is brought into view when the compositor holds it where it does not show it, such as
on a workspace that is not shown. That window is the first the compositor takes after the request,
or that the application asks since to be shown, which the compositor marks urgent, and not another
of the application's windows that was there already; when the application shows none anew after a
show request, as when its window was shown already where the user does not see it, it is, two
seconds after the program that asks the application to show itself has ended, the first main window
the compositor holds. While the user is still on the workspace they asked from, the Supervisor asks
the compositor to focus the window, which shows its workspace; when they have moved to another
since, it has the window marked urgent instead, rather than take them back. It looks from the
request until its time is up (a start's, or a show request's thirty seconds), at main windows mapped
or not, since i3 does not map a window it opens where it is not shown. A window the compositor
shows, or keeps in its scratchpad where its user put it, is left where it is, and so are an adopted
Session's windows until a show request asks for one. Whatever the setting, a start and a show
request count a main window the compositor holds, unmapped, where it does not show it as one the
application showed (one it holds on a workspace it shows, it maps a moment later, and that is waited
for), and activating the application's tray item takes a main window the compositor holds where it
does not show it for a hidden one, and shows the application rather than hide it; one in the
scratchpad counts as shown.

On sway, unless the setting is `false`, the Supervisor also keeps the application's
override-redirect windows from the keyboard's focus: sway gives such a window the focus as it
shows unless one of its types is of a few (a menu, a tooltip, a notification, a utility window and
the like), and Wine marks every one of them normal or dialog, so that each of the application's
Popups and Shadow windows would take the keys from the window the user types into, X11 or native
Wayland. As each such window of the application's is made, and whenever Wine sets its types anew,
the Popup watch adds `_NET_WM_WINDOW_TYPE_NOTIFICATION` to them, as no X11 window manager gives an
override-redirect window the focus either; the window's own types stay first. To the windows the
application made before the Popup watch began, as when a Supervisor started again takes the
Session over, the watch adds the type as it begins.

The type has to be there as the window maps. Wine makes a Popup some milliseconds before it maps
it, but makes each of a Popup's four Shadow windows anew just before: a millisecond or two, seen
in a sway Bench on 2026-12-21, in which one marked half a millisecond late held the keyboard until
its Popup closed. So the watch adds the type before it handles anything else, and knows whose the
window is by the connection that made it, which the window's id names, without asking. A window
that maps before it has the type all the same, as when the machine is busy or the window is the
first of its connection, is unmapped once it has it, at which sway gives the keyboard back to the
window the user types into, and mapped again: the keys of a moment are lost, and the Popup may
flicker.

On sway and i3, unless the setting is `false`, the Supervisor also hides a main window of the
application's that the application minimized. Neither compositor minimizes a window: one that Wine
maps minimized, as LINE maps its main window when a message arrives while it is in its tray, is
shown and focused, and Wine, which waits for the window manager to make it iconic, keeps it
minimized on its side, drawn as a small caption that takes clicks at the wrong places, until the
application starts again. A main window, as the App profile tells it, that maps
with `WM_HINTS` that ask for the iconic state, as Wine maps a window the application shows
minimized, and that the window manager keeps in the normal state (`WM_STATE`), is asked to close
as the Tray bridge hides the application, with `WM_DELETE_WINDOW`: an application that lives in its
tray hides its window there, and Wine's state is in step again, so that a show request shows the
window as it should be. A window the user minimizes while it shows is left alone: i3 and sway
refuse that, and Wine takes the window back.
The compositor gives the focus back to the window that had it. The Popup watch follows every window
made at the top level for this, as Wine may make a window managed only as it first shows it, until
the window is known to be of another program, and as it begins, as when a Supervisor started again
takes the Session over, the application's windows at the top level and those the window manager
lists as its clients: one minimized and shown then is hidden at once. The session log notes the
duty as the Supervisor starts (`event=minimized hide=on|off`), and nothing each time it hides a
window, so that it does not keep when messages arrived.

On the other desktops, whose window managers minimize windows, the Supervisor hides such a window
as well, whatever the setting, once the window manager has gone on showing it for 400
milliseconds. GNOME Shell 42, Ubuntu 22.04's, minimizes a window Wine maps minimized and shows it a
moment later, in the normal state, while Wine keeps it minimized: LINE's main window, maximized,
showed black over the work area when a message arrived while LINE was in its tray, until its tray
icon was double-clicked, and lacked its window buttons after. The window manager's answer at the map
alone does not tell enough there: GNOME's reports the normal state for a moment as it minimizes a
window, by a remark in Wine's source (`dlls/winex11.drv/window.c`, wine-11.21), and says of a window
it minimized that it is hidden (`_NET_WM_STATE_HIDDEN`). So the Popup watch takes a main window that
mapped with `WM_HINTS` that ask for the iconic state, and that the window manager shows in the
normal state and does not say is hidden, for one to close only if it still shows so after the 400
milliseconds, and looks at it again as the window manager changes its state for two seconds after
the map. A window the window manager keeps minimized stays minimized; one it shows later, after it
minimized it, the user showed, from a dock or a taskbar, and it stays shown; a window the user
minimizes while it shows is the window manager's, and is left alone. The session log notes the duty
(`event=minimized hide=on`).

On sway and i3, unless the setting is `false`, the Popup watch also has each managed window of the
application's that the App profile floats (`float = true`, `docs/app-profile.md`) float at the size
and place the application gives it. Both tile a managed window owned by no window, which a window of
a call plug-in is under Wine, as a main window is: i3 tiled LINE's Popup for a call coming in, from
LineCall.exe, where it did not show. The viewer of LINE's media plug-in, LineMediaPlayer.exe, in
which a photo opens, is another such window: when i3 tiled it beside LINE's main window and so
halved that, LINE ended the viewer about a second later, and a float asked once the viewer had
mapped came too late. Both float a window of the utility type, so the watch adds
`_NET_WM_WINDOW_TYPE_UTILITY` to the window's types as soon as the window is made, and again
whenever Wine sets the window's types anew or the window grows into the rule; the window's own types
stay first. The Stand-in's call window maps about a millisecond after Wine made it, so on a busy
machine the compositor may take a window, and tile it, before the watch comes to it. As a window the
App profile floats maps, the watch therefore looks how the compositor holds it, on sway only when
the type came after the map, and has it float when it is tiled (`[id=N] floating enable`): once a
map, so that a user can tile it after. A rule of the user's that keeps such a window tiled (i3's
`for_window […] floating disable`) i3 tells only when the type came in time and the rule had
something to undo: on a busy machine the window may float against it. i3 puts the floating window at
the place the application gives it; sway centres a floating window of X's on its output, and takes
the place the application moves it to after. A window of a fixed size floats on both without this,
as i3 and sway float such windows of their own accord. The session log notes the duty as the
Supervisor starts (`event=float windows=on|off`). A window that floats stays under a full-screen
window (`docs/known-issues.md`).

On sway and i3, unless the setting is `false`, the Popup watch also keeps the application's windows
out of the full screen Wine puts a window in when it covers its whole monitor. A full-screen window
hides every other window of its workspace: LINE's main window, which has no caption, hid a chat
popped out into a window of its own, Wine's file browser and a call's Popup that way. i3 gives a
window without a caption, which asks for no decorations, no frame, and tiles it alone on an output
without a bar or gaps over the whole output; sway gives it a title bar, but tells every X window it
tiles that it is maximized, and Wine 11.21 maximizes a window without a caption over the whole
monitor; ya-line's recommended Runtime, since its fourth revision, maximizes it only when the tile
is the monitor's work area (`tiled-windows`). So the watch has the compositor give each main window
of the application's, as the App profile tells them (owned by no window, and not thin), that it
shows without a frame a frame of a pixel (`[id=N] border pixel 1`), and leaves a window it shows
with a frame of its own, a title bar or a border, as it is; dialogs, which both float, a call's
windows, which the profile floats, and Shadow windows, even one Wine has the window manager manage,
are left alone; sway 1.9 takes a window shown again after it was hidden without a frame, unlike the
first time, and the watch frames it then. It does so as the window maps, and again when Wine sets
the window's motif hints anew, as when the application disables the window for a dialog, since i3
takes a window's frame from them anew: at once, and once more as the compositor resizes the window
or a moment after.

As a window maps, the compositor takes it before the watch can frame it, and Wine may ask for full
screen meanwhile, as Wine 11.21 does every time on sway: one Wine asks for before the window shows
in the compositor's tree, or within two seconds after, the watch takes back (`[id=N] fullscreen
disable`), once a map. Framed, or with sway's title bar, the window then stays out of full screen,
alone on its workspace and beside others. A call's window that the compositor tiled leaves full
screen the same way as the watch has it float.

The watch hears each request for full screen as the window manager does (EWMH's `_NET_WM_STATE`, a
client message to the root window), and tells whose a full screen is by the request's place among
the display's events, however late it comes to them. It leaves alone:

- a window full screen as it maps, as the application asked before it showed it;
- a full screen asked for past those two seconds, as the application's own is, a video player's;
- one that nothing asked for, which its user has by the compositor's key or a rule.

The two seconds begin anew when the window lost its frame: when the compositor makes it larger after
Wine set its hints anew, as when a dialog closes on a busy machine; and when the application ends a
full screen of its own. The application's own full screen has Wine set the hints anew too, as it
changes the window's styles, but it is asked for before the compositor makes the window larger, and
is left alone, also soon after the last one.

As a full screen ends, sway may leave the window at the whole output's size in its tile: Wine asks
for the size the application wants, and sway answers with the one it still shows, as it does on a
busy machine, and tells the tile's no more. Wine would take the window for one that covers its
monitor, and ask for full screen again with the next change of its. So the watch looks again a
moment after, and asks for the tile's size when the display told another, as any client may; the
window manager answers with the size it holds the window at.

The frame goes with the window: the compositor forgets it as the window unmaps. As the watch begins,
as when a Supervisor started again takes the Session over, it frames the application's windows that
show without a frame, and leaves one in full screen as it is: it cannot tell Wine's full screen from
the application's. The session log notes the duty as the Supervisor starts (`event=frame
windows=on|off`). A compositor that hides the frame of a window alone on its workspace lets the
window cover its output again (`docs/known-issues.md`).

ya-line never writes a compositor's configuration and adds no rule: what it asks of a compositor is
for one window of the Session's, and goes with the window. Both take commands (`[id=N] focus`,
`[id=N] border pixel 1`, `[id=N] fullscreen disable`, `[id=N] floating enable`, and on sway
`[id=N] urgent enable`); i3 takes urgency, for which it has no command, as EWMH's
`_NET_WM_STATE_DEMANDS_ATTENTION`, which a client other than the window's may ask a window manager
for. Of the compositor's tree ya-line reads the kinds of its nodes, their ids, windows, urgency,
borders, full-screen modes and whether they float, never a window's title (ADR 0006). The session log
notes the compositor and the setting as the Supervisor starts
(`event=compositor kind=sway|i3|hyprland|none rules=on|off`), each window brought into view or
marked urgent (`event=compositor action=bring` or `action=urgent`, and `failed` with why), and a
question the compositor did not answer while a look ran (`action=query failed=...`). After a
question it did not answer, the compositor is asked nothing more for ten seconds. No record names a
socket's path, which can hold a user's name.

The Stand-in's Popups need no rule of the compositor's: Wine makes them override-redirect, so
neither compositor tiles them, and with the rules on, keys typed into another window while they
come and go arrive there: all of them in an X window, in both kinds, and in a native Wayland window
on sway all but the few of a moment in which a window had to be mapped again (above). Whether
LINE's own Popups are override-redirect, and whether an input method's candidate window needs a
rule, is not known yet.

Seen with the Stand-in on i3, and not of ya-line's doing:

- A user who moves to another workspace just as the focus falls to a window of the application's,
  as when the window that had it closes, can be taken back: i3 follows the focus request Wine makes
  then.
- A window the application hides while i3 shows another workspace stays in i3's tree.
- A main window hidden and shown again may float: once i3 tiled it, Wine gives the window size
  hints of that one size, and i3 floats a window of a fixed size.

### Shadow windows

The application draws a shadow around each of its windows with thin borderless windows of its own
along the window's edges (Shadow windows), as an application that draws its own frame does on
Windows. Under Wine each is an X window that bypasses the window manager: on i3 they stay above a
window the user moves the focus to, where Wine stacks them, and they take the clicks meant for what
lies beneath them; sway draws them above every window. Unless the `shadows.hide` setting is
`false`, the Popup watch hides each Shadow window of the application's, as the App profile tells
them by Structural signals only (they bypass the window manager, belong to another window and are a
few pixels thick, more where the Prefix's DPI has the application draw larger,
`docs/app-profile.md`), by unmapping it as it maps, and again whenever Wine maps it again; and those
that show as the watch begins, as when a Supervisor started again takes the Session over. A window
is told again at each map and as it changes size: one hidden that grows thicker out of the
profile's rule within two seconds, as a menu the application first made thin would, shows again,
while one that grows later stays hidden until the application shows it anew, since X does not tell
when the application hides a window already unmapped; and a window of the application's that shows
and turns into a Shadow window is hidden. The application goes on drawing them, as Windows still
shows them. Any other window of the application's, a dialog or a menu, is left alone, and so are
the Shadow windows of another Prefix's programs. A Shadow window that Wine made managed would be
left alone too, as the rule asks for one that bypasses the window manager. Wine activates one when
a topmost window that had the activation closes, as LINE's capture window does: LINE's Shadow
windows are topmost tool windows it leaves enabled, the first windows Wine finds below it. On
`ya-line4` and earlier Runtimes, Wine then hands it to the window manager, which places it as its
own: sway shows it in the middle of the screen, at least 75 by 50. `ya-line5` keeps a window that
shows already override-redirect when Wine activates it (`docs/runtime.md`, the seventeenth patch),
and the Stand-in's Shadow windows, made as LINE's are, stay hidden as its capture's window closes.
The session log notes the setting as the Supervisor starts (`event=shadows hide=on|off`), and a
Popup watch that could not start as above; `windows.shadow` counts the Shadow windows that show,
none while they are hidden. Switched off, the setting reaches a Supervisor started again, and the
Shadow windows the one before it hid show again as the application shows their windows anew.

A drag from just outside the window's edge reaches what lies beneath once the Shadow windows are
hidden. LINE resizes its windows from their Shadow windows alone, so the Resize zones
below take their place; the Stand-in's Shadow windows resize nothing.

### Transparent margins

LINE's menus and drop-down lists have their shadow in a margin of their own window, which blends by
its own alpha. Wine gives such a window the shape of what is not wholly transparent, and paints that
alone; a desktop that knows the shapes of X windows leaves out the rest. wlroots' window manager,
which is sway's and names itself `wlroots wm`, knows none, and shows the rest as the X server began
the window. That is transparent when the window maps without a shape, as the server paints its
background there then. But a list that opens a second time is the same window, and has its shape as
it maps: with sway 1.12 and Xwayland 24.1, which begins a window as a copy of the black root window
where it draws with the GPU, it showed in a black frame. With Xwayland 26.1 it did not, nor where
Xwayland draws without the GPU, as in a Bench.

Under that window manager the Popup watch takes the shape from each window of the application's that
has an alpha of its own, whenever Wine gives it one. The X server paints the window's background
where the shape left it out, and the window maps without a shape the next time. The shape goes to
the window's input, so that a click where the window is transparent reaches what lies beneath, as
on Windows, and again whenever Wine has the window take input everywhere, as it does each time it
shows it. A window that is wholly transparent keeps its empty shape, and one Wine lets take no input
takes none after either. Windows are left alone everywhere else: a desktop that knows shapes needs
them, and so does X11 without a compositor. The session log notes the duty as the Supervisor starts
(`event=shapes take=on|off`).

### Resize zones

With the Shadow windows hidden, a window the application draws its own frame for has nothing left to
resize it by: a drag from LINE's own edge, its outermost pixel included, moves the window, and a
window manager draws no frame for a window that asks for no decorations. So, while `shadows.hide` is
on, the Popup watch lays Resize zones inside the edges of each managed window of the application's
that asks for no decorations and lets itself be resized, as Wine's motif hints say (ADR 0011):
twelve input-only windows of the Supervisor's, children of the application's window, 5 pixels thick
at 96 DPI and thicker with the Prefix's DPI, one along each side and two for each corner, reaching
16 pixels along its sides, with the resize cursors of the desktop's cursor theme. A drag with the
first button from one asks the window manager to resize the window from that side or corner (EWMH
`_NET_WM_MOVERESIZE`) as soon as the pointer moves with the button down, and the window manager
resizes it as it would by its own frame. A tap, whose press and release come at once, as a
touchpad's do, asks nothing: sway begins a resize asked of it after the release all the same, and
leaves the window to follow the pointer until the next press. The watch grabs the first
button alone on each zone and asks no input of it, so the other buttons and the wheel reach the
application's window beneath. Window gravity keeps the zones at their sides as the window is
resized, and the watch places them anew for the window's new size; they hide while the window is
full screen or maximized both ways, and show again after; they go back on top when the application
makes, shows or stacks something anew inside the window. A window whose motif hints stop asking for
that loses its zones, and one whose hints come to ask for it gets them; a window there as the watch
begins gets them then. They go with the window, and with the watch's connection to the display as
the Supervisor ends.

Which sides have zones is the user's to say, a setting each: `resize.top`, `resize.bottom`,
`resize.left` and `resize.right`, which reach a Supervisor started again; a corner has its zones
when both its sides do; where one of them is off, the other side's zone, which runs the whole side,
reaches the corner and resizes the window from that side alone. The top is off unless the user
switches it on: a drag from the top of a window, as from a title bar, is how users move a window,
and LINE's own top edge moves it. As the settings are at first, a window has seven zones: the
bottom, the left and the right, and the bottom corners. With every side off, the watch lays none.
The zones show the name of their side's cursor to XFixes, as libXcursor names a cursor it loads.

On i3 and sway with the Compositor rules on, ya-line has the compositor frame the application's
main windows (above), and the frame resizes them, so they get no zones: a tiled window, which
nothing resizes from its edge, keeps its whole edge for the application. The windows the App
profile floats there, a call's and the media viewer's, get theirs. The session log notes the duty as
the Supervisor starts, with the sides that have zones (`event=resize zones=on|off
sides=bottom,left,right`).

### Zone marks

From its start to its end, the Supervisor deletes the Zone marks the application's saves leave
beside them, the `NAME:Zone.Identifier` files Wine writes for Windows' zone information, in the
folders the application saves into and the folders inside them, on a thread of its own: it looks
through them as it starts, watches them while it runs and looks through them once more as it ends
(`docs/folders.md`, which says what is deleted and where). An end waits at most five seconds for
that last look, which a folder on a file system that does not answer could hold back. The session
log holds `zone-marks` records of counts and kinds, never a file's name: after the look as the
Supervisor starts, `watching`, how many folders the watch holds, with `capped=yes` when more were
left out at 1,024 and `refused`, how many the kernel did not watch, as at its limit of watches; or
`watching=0` with a `reason` when the kernel gave no watch at all. Then, each time marks were
deleted, `deleted`, how many, and `found`: `start` in the look as the Supervisor starts, `watch` as
they were written, `sweep` in a look again (after folders came, went or moved, after the kernel
dropped events, or every ten seconds while it does not watch them all), and `end` in the last look.

### Another version's Supervisor

A Supervisor keeps running the `ya-line` it started from while a newer one replaces the copy in the
data directory (the AppImage's start does, `docs/appimage.md`): a Supervisor is never replaced
underneath a running Session. Its status names its version (`supervisor.version`), and the `ya-line`
that reports the status says whether it is its own (`supervisor.current`, `docs/records.md`); the
Launcher window then says so and offers a restart.

```bash
ya-line restart-supervisor
```

Ends the Supervisor that runs, whichever version of `ya-line` it is, and starts one from this
`ya-line`'s copy, which adopts the Session: the application goes on running, its processes
untouched. First it puts this `ya-line`'s copy in place and runs it once (`--version`): when no new
Supervisor could start, as from a full or read-only data directory, it fails with
`session/supervisor-failed` and leaves the running one be. The Supervisor is found as the process at
the other end of its control socket, held by a process file descriptor while it still has that end
open, and ended with SIGTERM, which no version of it handles, so it ends at once and leaves its
locks and the Session as Adoption expects. One that hangs is ended the same way, once it has not
answered for ten seconds. It prints the new Supervisor's status and `supervisor state=restarted
previous=VERSION version=VERSION`; with no Session running it starts none (`state=ended`). When the
Supervisor that takes the Session over is not of this `ya-line`, as when an older AppImage's window
adopted it at the same moment, it fails with `session/supervisor-failed`.

A start or a stop under way when it is run is cut short with its Supervisor: the start fails,
though the application runs on under the new Supervisor, and the stop goes on without one. The
Launcher window offers the restart only while none of its own actions is under way; the status
does not say whether another client's is.

## The control socket

`<runtime>/<environment>.sock`, readable by the user only. A client sends one request per
connection, a record of kind `request` with an `action`, and reads records back:

| Action | Answer |
|---|---|
| `subscribe` | The current `status` record, then a new one each time it changes, until the client goes away or the Supervisor ends. |
| `start` | Starts the application unless it runs, then the `status` record and `session event=started` once a main window is seen (`event=shown` when it ran already), or an error. With `hidden=yes`, as `ya-line start --hidden` sends it, the start shows no window, and an application that ran already is left as it is (`event=started` alone). |
| `show` | The `status` record and `session event=shown` once a main window is seen, or an error. |
| `stop` | A `stop` record with `state=trying` as each level begins, and one with `state=done` once the Supervisor has let go of the Environment, or an error. |
| `open-url` | With `url`, a link the application opened (`docs/handoff.md`): a `handoff` record once the Host's opener has it, or `handoff/refused` for a link that is not a web link, or `handoff/failed`. A `file:` link is a file the application opened, which goes to the Host as `files.open_with` says or is refused. The session log notes a link as `event=handoff`, by its kind only, and a file as `event=open-file`, by what came of it only. |

A request it does not understand is answered with `session/bad-request`. `ya-line status --watch`
follows a subscription while a Supervisor runs, and reads the status itself while none does.

## The environment of child processes

Every process ya-line starts, the Supervisor, Wine's programs and Host programs alike, gets an
environment built in one place (`crates/ya-line/src/childenv.rs`): the environment ya-line was
launched with, plus an explicit list of variables. When something changes ya-line's environment
before ya-line runs, as an AppImage's start-up does, it passes the environment as it was before in
`YA_LINE_LAUNCH_ENVIRONMENT`: the `NAME=value` entries, each ended by a NUL byte, written as
lowercase hexadecimal. A long one is split into parts of at most 65536 digits, the first in
`YA_LINE_LAUNCH_ENVIRONMENT` and the rest in `YA_LINE_LAUNCH_ENVIRONMENT_1`,
`YA_LINE_LAUNCH_ENVIRONMENT_2` and on, since Linux refuses to start a program with one variable
longer than 128 KiB. ya-line then starts from that instead of its own, so nothing added for ya-line
itself reaches its children; the variables themselves reach none of them either. A value that cannot
be read, or an empty one, counts as not set. Nor does any child get a file descriptor ya-line
inherited beyond its standard streams: ya-line marks each to close when it starts a program
(`docs/appimage.md`).

Wine's programs get the variables that pick the Prefix and quiet Wine, ya-line's font configuration
(`FONTCONFIG_FILE`, once Provisioning has written it; `docs/fonts.md`), the Environment's cache
folder as their cache home (`XDG_CACHE_HOME`, `<environment>/cache`), where the graphics drivers
keep their shader caches and GStreamer its registry, and NVIDIA's shader cache there too
(`__GL_SHADER_DISK_CACHE_PATH`, which older NVIDIA drivers read instead), unless the launch
environment places it, so that nothing of theirs lands in the home and Wipe takes all of it
(`docs/reset.md`); a Mesa shader cache the user placed for every program
(`MESA_SHADER_CACHE_DIR`) stays where they placed it. Every Wine process of a Prefix runs in the
Environment's locale (below). The application's Wine processes, as the Supervisor starts the
application, get the input method's `XMODIFIERS` as well (`docs/input.md`). Host programs ya-line
starts get none of them, and so does the web browser a link of the application's opens: ya-line
hands the link to the Host itself (`docs/handoff.md`).

### The Environment's locale

The application runs in the language and regional conventions `environment.<name>.locale` names,
whatever the Host's locale: the language of its interface, the code page of programs
that are not Unicode, how it writes dates and numbers. Wine takes a process's Windows locale from
the C library's locale of the process: the user's locale and the language of the user interface
from `LC_MESSAGES`, the system's locale, and with it the code pages, from `LC_CTYPE`. A process whose
user locale is not the one the Prefix's registry names writes its own conventions there
(`HKCU\Control Panel\International`), and the others read them, so every Wine process of a Prefix
runs in the same locale: the application's, Provisioning's, the read of the application's version
and the end of session of a stop alike.

- `system`, the default, leaves Wine's processes the locale of the environment ya-line was launched
  in, as before the setting existed.
- A locale name such as `ja_JP.UTF-8`, `zh_TW.UTF-8` or `en_US.UTF-8`: Wine's processes get it in
  `LANG` and `LC_ALL`, and no other `LC_*` variable and no `LANGUAGE` of the launch environment's,
  so that no category of the Host's overrides it. The setting takes a language of two or three
  letters, a territory and a modifier as the C library writes them, in either case, and UTF-8 alone,
  however it is spelled; it is stored as the C library names it (`ja_jp.utf8` becomes
  `ja_JP.UTF-8`). A name that is no locale is refused with `config/invalid-value`: one not of that
  form, one of another codeset, and, on a Host with locale sources, one it has neither installed
  nor a source of.

The C library must have the locale. When the launch environment's C library loads it (`locale
charmap` with `LC_ALL` naming it answers `UTF-8`), Wine's processes take it from there, with the
launch environment's `LOCPATH`, if any. Otherwise ya-line compiles it once with the Host's
`localedef` into `<data>/locales/<name>`, beside its place and moved there whole, under a lock, and
Wine's processes find it through `LOCPATH`, ya-line's folder first and the launch environment's after
it; each later start uses it as it is, and compiles it again only when the C library no longer
loads it. With `LOCPATH` set, the C library reads no locale archive: Wine's processes have the
chosen locale, the built-in `C.UTF-8` and the locales installed as directories, which `LC_ALL` makes
no matter, and a Host program one of them starts runs in the chosen locale too. Compiling needs no
administrator: `localedef`, the locale's source and the UTF-8 character map (`/usr/share/i18n`, and
`I18NPATH`'s folders before it). Where the Host lacks one of them, the application runs in the
launch environment's locale, and Doctor's `environment/locale` says what is missing and which
packages give it (`docs/doctor.md`). Wipe takes the compiled locales with the data folder.

The setting reaches the application at its next start (`restart=yes`). LINE takes its interface's
language from the locale at its first start and keeps it in its data folder, so a locale chosen
after that changes dates, numbers and the code page, not LINE's language (`docs/known-issues.md`):
the installation guide offers the choice before that start (`docs/launcher.md`). The Supervisor
chooses the locale as it starts the Session and keeps it until the Session ends; one that adopts a
running Session keeps that Session's, as its processes have it (`LC_ALL` and `LOCPATH`), and so does
a stop made without a Supervisor. The session log notes it as the Supervisor starts: `event=locale
setting=... locale=... source=...`, the source being `launch` for `system`, `host`, `data` for a
locale ya-line compiled before, `compiled` for one it compiled now, `session` for an adopted
Session's, or `unavailable`, with `code=environment/locale` and the reason, when the Host can give
it neither way.

Fonts are chosen by language, not by locale (`docs/fonts.md`): the locale changes no font ya-line
names, and the fonts it offers cover Chinese, Japanese, Korean and Thai whatever the locale. Input
methods reach Wine through XIM, which needs a locale Xlib supports (`docs/input.md`).

## The session log

`<state>/logs/<environment>/session.log`, where `<state>` is `$XDG_STATE_HOME/ya-line`: the records
of the current Session, each with the time it was written (`time`), and nothing else. A new Session
moves the earlier logs along (`session.1.log` is the last, `session.9.log` the oldest kept); an
adopted Session goes on in its log. It holds the Session's events (the `session` records of
`docs/records.md`), its status records as they change, without `unread`, so that the log does not
keep when messages arrived, `stop` records and errors: Structural signals only, never a window's
title or a program's output (ADR 0006). A panic in one of the Supervisor's threads, which need not
end the Supervisor, is in it too (`internal/unexpected`), with the place in ya-line's code, the
thread's name, and the message only when nothing was put into its words. One log holds at most 4
MiB: a Session that writes more moves the logs along and goes on in a new one that begins with
`event=log-continued`, so the newest records are the ones kept. Every record's values are read
before it is written, and the home path, the user's name and the host's name are replaced by
`<home>`, `<user>` and `<host>` wherever they occur, its kind and keys left as they are, as in the
Diagnostic report that quotes the log (`docs/report.md`). The Provisioning logs are kept beside it
(`provision.log`).
