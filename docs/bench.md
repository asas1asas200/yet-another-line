# Benches, for contributors

A Bench is an isolated desktop session for tests: its own home, XDG directories, session bus and
display, invisible to the desktop you work in. GUI and Wine tests run in a Bench, never on your
own session.

## Kinds

| Kind | Display | Window manager | Notes |
|---|---|---|---|
| `x11` | `Xvfb` (`Xvnc` with VNC) | i3 | X11 clients run directly. |
| `sway` | sway's XWayland | headless sway (`WLR_BACKENDS=headless`, pixman renderer) | `wayvnc` with VNC. |
| `gnome` | GNOME Shell's Xwayland | headless GNOME Shell (`--headless --virtual-monitor`), in the distribution's own session | The desktop's own notification service and tray, not the fakes; no VNC (see below). |
| `xfce` | `Xvfb` (`Xvnc` with VNC) | xfwm4, with Xfce's settings daemon and panel | The desktop's own notification service and tray, not the fakes (see below). |
| `kde` | `Xvfb` (`Xvnc` with VNC) | KWin (`kwin_x11`), with the KDE daemon, Plasma's shell and xembedsniproxy | The desktop's own notification service and trays, not the fakes (see below). |

Packages needed on Debian and Ubuntu: `xvfb tigervnc-standalone-server i3-wm sway xwayland wayvnc
dbus systemd x11-utils xdotool curl locales` (`systemd` provides `busctl`, `x11-utils` provides
`xwininfo` and `xmessage`). Driving the Launcher window also needs `webkit2gtk-driver` and
`tauri-driver` (`cargo install tauri-driver --locked`); typing through input methods
(`tests/input.rs`) needs `fcitx5 fcitx5-chinese-addons ibus ibus-libpinyin`; sway's own desktop
portal (below) needs `xdg-desktop-portal xdg-desktop-portal-wlr xdg-desktop-portal-gtk pipewire
grim`. A GNOME, Xfce or KDE
Bench needs its desktop as a desktop installation brings it, so it runs in a desktop image
(`docs/fresh-install.md`) rather than in the check container.

## Fakes

Each Bench carries fakes that record what they receive; each can be switched off. A GNOME Bench
carries only `opener`, `http` and `file-manager`: its desktop has the real notification service and
tray, and it refuses the fakes of those (`Kind::desktop_services`). The `portal` is carried only
when asked, `--with portal` from a shell, `.with(Fake::Portal)` from a test, so that elsewhere an
application's file dialogs stay Wine's own.

| Fake | Stands in for | Recording |
|---|---|---|
| `notifications` | `org.freedesktop.Notifications` | every `Notify` call, a picture hint (`image-data`) as its fields and its pixels' SHA-256; tests can invoke an action as a click, and stop the service as a notification daemon that exits would |
| `sni` | a StatusNotifierItem host (`org.kde.StatusNotifierWatcher`); it can be stopped and started again, or started as a watcher that no host has registered with; tests can activate an item as a click on it does, and choose an entry of its menu | registrations, each item's properties after every change, its pictures and its menu's labels among them, with the signal that told of the change and its string argument (`signal`, `signal_argument`), removals |
| `xembed` | an XEmbed tray (`_NET_SYSTEM_TRAY_S0`) | docked and undocked icon windows; it can be stopped and started again, or, once stopped, started taking the selection from the tray that holds it |
| `opener` | the Host's `xdg-open` | arguments and the full environment of each call |
| `file-manager` | the Host's file manager on the session bus (`org.freedesktop.FileManager1`), as Nautilus, Dolphin, Nemo and Thunar serve it; it shows nothing | each `ShowFolders`, `ShowItems` and `ShowItemProperties` call: the method, its URIs and its startup id |
| `portal` | the desktop's portal on the session bus (`org.freedesktop.portal.Desktop`) with its file chooser (`org.freedesktop.portal.FileChooser`, version 4) and its screenshots (`org.freedesktop.portal.Screenshot`, version 2); it shows nothing, and answers each `OpenFile`, `SaveFile` and `Screenshot` through the request's object as the portal does (`Response`), with files, with a picture's address or cancelled, at once or when a test says (`Portal::answer_with`, `Portal::answer`) | each request: the method, the parent window, the title, its options (`multiple`, `directory`, `modal`, `accept_label`, the file types and the one shown first, `current_name`, `current_folder`; for a screenshot `interactive` and `modal`) and their names |
| `http` | every download server | each request with its headers; it serves byte ranges and can be told to fail, redirect, cut a transfer, ignore ranges or send slowly enough that a download can be watched |

Recordings live in the Bench's `rec` directory as JSON lines; `bench::fakes::sni::pictures` decodes
the pictures of a recorded item. The HTTP server serves the Bench's `www` directory; inside the
Bench, `YA_LINE_DOWNLOAD_MIRROR` points at it, and ya-line fetches `https://HOST/PATH` from
`MIRROR/HOST/PATH` instead. So a Bench that is to download from the real network, as a run with
real LINE does, starts without it: `--without http` from a shell, `.without(Fake::Http)` from a
test; otherwise every download fails with 404 from the local server.

## Running one

From a test, with the `bench` library:

```rust
let bench = bench::Bench::start(&bench::Options::new(bench::Kind::Sway))?;
let output = bench.command("ya-line").arg("status").output()?;
let notifications = bench.recorded(bench::Fake::Notifications);
bench.stop()?;
```

`Options` chooses the fakes (`only`, `without`), the screen's size and VNC, the DPI the X server of
an X11 Bench declares (`dpi`), and can add lines to the end of the compositor's configuration before
it starts (`compositor`), for a test that needs a rule the compositor takes only from its
configuration, such as i3's `assign` or sway's `output * scale 2`. For a sway Bench,
`desktop_portal` (`--desktop-portal` from a shell) runs sway's own desktop portal in place of none,
as a sway session runs it: PipeWire, the permission store, GTK's portal, `xdg-desktop-portal-wlr`
and the portal's front end, with sway's choice of them from the Bench's own copy of its
configuration (screenshots and screen casts from wlr, the rest from GTK); it is refused with the
fake portal. wlr's portal has grim write each picture to `/tmp/out.png`, outside the Bench's
directory, as it names no other place. Each Bench a process starts has
an id and a directory of its own, so tests may start Benches on several threads at once.

From a shell, with the `ya-line-bench` program. The command runs in your working directory, with the
Bench's environment; the exit status is the command's, and 125 when `ya-line-bench` itself failed (a
usage error, a Bench that did not start, or processes left after teardown):

```bash
cargo run -p ya-line-bench -- run --kind x11 -- xwininfo -root
```

To watch or take over a Bench, start it with VNC and no command. It prints the port to attach to
and stays up until you press Enter at the terminal, or until it is interrupted (SIGINT or
SIGTERM); the end of its input alone does not stop it, so it can run in the background. The VNC
server listens on the loopback interface only and asks for no password:

```bash
cargo run -p ya-line-bench -- run --kind sway --vnc
```

`--vnc-on ADDRESS:PORT` serves VNC there instead, such as `--vnc-on 0.0.0.0:5900` in a container
whose port 5900 is published (`docs/fresh-install.md`): on that address and port only, every
interface when the address is `0.0.0.0`, and still without a password.

A program that is killed leaves its Bench running, as a test run ended by force does. The next Bench
that starts stops and removes it; `cargo run -p ya-line-bench -- clean` does so at once.

## Watching a test run

With `YA_LINE_BENCH_VNC` set and not empty, every Bench that a test run starts can be watched: it
starts with a VNC server that takes no input, so that a person watching cannot disturb the test
(Xvnc for the X11 kind, without key, pointer or clipboard input; `wayvnc --disable-input` for
sway). It listens on the loopback interface, and its port is in the file `vnc-port` in the
Bench's directory while the Bench lives. A Bench started for a person to attach (`--vnc` above)
takes input as before.

In the check container, `scripts/check-in-container` does the rest: with `YA_LINE_CHECK_VNC=5900` a
viewer that connects to that port of the Host sees the newest Bench, and the next one after it
reconnects; with `YA_LINE_CHECK_VNC_WEB=6080` a web browser shows the same through noVNC at
`http://HOST:6080/vnc.html?autoconnect=true&reconnect=true&view_only=true&resize=scale`. Open
that page over plain HTTP: a page loaded over HTTPS may not open the unencrypted WebSocket it
uses. A bare port is published on every interface of the Host; nothing asks for a password.
The check runs tests side by side, each with a Bench of its own: `YA_LINE_CHECK_JOBS=1` has it run
one at a time, so that the newest Bench is the test that runs.

```bash
YA_LINE_CHECK_JOBS=1 YA_LINE_CHECK_VNC=5900 YA_LINE_CHECK_VNC_WEB=6080 scripts/check-in-container scripts/check --test session
```

## The GNOME Bench

A GNOME Bench plays a GNOME session on Wayland, headless. With the Bench's home, runtime folder and
session bus, it runs

```text
gnome-shell --headless --virtual-monitor 1280x800 --wayland-display wayland-0 --mode=MODE
```

in the session the distribution logs into: Ubuntu's where its session mode is installed
(`/usr/share/gnome-shell/modes/ubuntu.json`), with its dock, desktop icons and AppIndicator
extensions, as mode `ubuntu` with `XDG_CURRENT_DESKTOP=ubuntu:GNOME` and `XDG_SESSION_DESKTOP`,
`DESKTOP_SESSION` and `GNOME_SHELL_SESSION_MODE` set to `ubuntu`; GNOME's own elsewhere, as mode
`user` with `GNOME` and `gnome`, which has no tray. `XDG_SESSION_TYPE` is `wayland` and
`WAYLAND_DISPLAY` is `wayland-0`; `DISPLAY` and `XAUTHORITY` are those of the Xwayland that mutter
starts for the session's X clients, read from its command line (`Xwayland :0 -rootless ... -auth
FILE ...`). mutter draws with no GPU (`Created surfaceless renderer without GPU`). Once Xwayland
answers, the Bench starts the settings daemon of the X display, `gsd-xsettings`, as the session
does: X clients read the desktop's settings from it, as XSETTINGS and as X resources such as
`Xft.dpi`.

The Bench is ready when GNOME Shell says so as it says it to systemd, `READY=1` on the socket
`NOTIFY_SOCKET` names (here one of the Bench's), which it does once its extensions are enabled,
about a second after its start; when its displays answer; when the desktop's own services own
their names on the session bus: GNOME Shell's notification service `org.freedesktop.Notifications`,
the settings daemon `org.gnome.SettingsDaemon.XSettings` and, in Ubuntu's session, the AppIndicator
extension `org.kde.StatusNotifierWatcher`; and when the settings daemon holds the display's
`_XSETTINGS_S0`, so that an X client that starts at once reads the desktop's settings.

Ubuntu's AppIndicator extension, in GNOME Shell's own process, is also an XEmbed tray: it holds the
display's `_NET_SYSTEM_TRAY_S0`, so an XEmbed icon such as Wine's docks there, and ya-line's Tray
bridge stays out of the way (ADR 0007). GNOME's own session has neither: no StatusNotifierItem
watcher, no XEmbed tray.

A GNOME session needs three things a container lacks, which the Bench gives it:

- A system bus. GNOME Shell 42 does not start without one: its first use of it throws (`Could not
  connect: No such file or directory`) and the shell ends within a second. The Bench gives the
  session an empty one of its own (`DBUS_SYSTEM_BUS_ADDRESS`), so the machine's stays out of reach;
  logind, UPower, NetworkManager, AccountsService and polkit are missing, and the shell's
  indicators for them stay empty.
- A session bus that starts the services the system installs (`<standard_session_servicedirs/>`),
  as a desktop session's does. GNOME Shell 42 serves notifications from a process of its own,
  `gjs /usr/share/gnome-shell/org.gnome.Shell.Notifications`, which the shell asks the bus to
  start; on a bus that starts only the Bench's own services, as the other kinds' do, there is no
  notification service at all. The bus is given the session's variables for the services it
  starts, as gnome-session gives them (`UpdateActivationEnvironment`). It starts some twenty of
  them as the shell starts: the calendar server and Evolution's data server, GNOME Online
  Accounts, the gvfs volume monitors, dconf, the accessibility bus among them.
- `/tmp/.X11-unix`, writable by all with the sticky bit. Without it mutter makes the directory
  without those permissions and then refuses it (`Failed to start X Wayland: Directory
  "/tmp/.X11-unix" is not writable`), which ends the shell.

A GNOME Bench has no VNC server, so it can be neither watched nor attached to; no message tool
(`msg` fails, `ipc` is empty): GNOME Shell takes no commands but through its D-Bus interfaces; no
configuration lines (`compositor`); and the fakes `notifications`, `sni` and `xembed` refuse to
start in it, at its start or later. It runs no gnome-session, and of the settings daemons
gnome-session starts, only `gsd-xsettings`. GNOME Shell starts `ibus-daemon` itself, whose
`ibus-x11` and `ibus-extension-gtk3` are X clients with windows of their own.

GNOME Shell comes with a desktop installation, so the GNOME Bench's tests
(`crates/bench/tests/gnome.rs`) are ignored in the check container. `scripts/check-gnome-bench`
builds them as a static program in the check container and runs them in a new container of Ubuntu
22.04's desktop image (`docs/fresh-install.md`), whose default desktop is GNOME 42 with Ubuntu's
AppIndicator extension:

```bash
scripts/check-gnome-bench        # the same as scripts/check-desktop-bench gnome
```

## The Xfce Bench

An Xfce Bench plays an Xfce session on X, as xfce4-session starts one: `Xvfb` (`Xvnc` with VNC),
then xfwm4, Xfce's settings daemon (`xfsettingsd --no-daemon`) and its panel, with
`XDG_CURRENT_DESKTOP=XFCE` and `XDG_SESSION_DESKTOP` and `DESKTOP_SESSION` set to `xfce`. Its bus
starts the services the system installs, as a desktop session's does: the configuration daemon
(`xfconfd`) and the notification service, `xfce4-notifyd`, which the bus starts when it is first
asked. The panel's configuration is written before it starts, as its first start would write it
once a person chose: one panel along the top edge, with the status tray alone, which holds the
display's tray selection and is the session's StatusNotifierItem host. The Bench is ready once the
window manager says it runs (`_NET_SUPPORTING_WM_CHECK`), the tray and the settings daemon hold
their selections, and the StatusNotifierItem host owns its name. It refuses the fakes of the
desktop's own services and configuration lines, as the GNOME Bench does.

Its tests (`crates/bench/tests/xfce.rs`) run in a new container of Xubuntu 22.04's desktop image:

```bash
scripts/check-desktop-bench xfce
```

## The KDE Bench

A KDE Bench plays a Plasma session on X, as startplasma-x11 starts the parts a test meets:
`Xvfb` (`Xvnc` with VNC), then KWin (`kwin_x11`), the KDE daemon (`kded5`), one of whose modules
is the StatusNotifierItem watcher, Plasma's shell (`plasmashell`), whose system tray is the
session's StatusNotifierItem host and whose notification server serves the session bus, and
`xembedsniproxy`, which holds the display's XEmbed tray selection and shows each icon docked with
it as a StatusNotifierItem. The variables are a Plasma session's on X11: `XDG_CURRENT_DESKTOP` and
`XDG_SESSION_DESKTOP` set to `KDE`, `DESKTOP_SESSION=plasma`, `KDE_FULL_SESSION=true` and
`KDE_SESSION_VERSION=5`. Its bus starts the services the system installs, as a desktop session's
does. The shell makes its default layout at its first start, a panel with the system tray, with no
dialog. The Bench is ready once the window manager says it runs, the watcher owns its name with a
host registered, the notification service owns its name and the tray holds its selection. It
refuses the fakes of the desktop's own services and configuration lines, as the GNOME Bench does.

Two things differ from Xfce. Plasma's system tray shows only StatusNotifierItems: the XEmbed
tray is xembedsniproxy's, so Wine docks an application's icon with it, an XEmbed tray of the
Host's, and the Tray bridge stays out of the way (`tray=xembed`, ADR 0007), as with Xfce's panel.
And KWin places a new window at the top left corner of an empty screen: a window's left and top
Shadow windows then lie wholly off the screen, and Wine maps no such window, so they never show at
all; the Shadow window suite counts the maps of the Shadow windows that meet the screen.

Its tests (`crates/bench/tests/kde.rs`) run in a new container of Kubuntu 22.04's desktop image:

```bash
scripts/check-desktop-bench kde
```

## Languages

A Bench runs with `LANG=C.UTF-8`. A test that needs another locale calls
`bench.add_locale("ja_JP.UTF-8")` before starting the program, and sets `LANG` for it. A locale
the Host lacks is compiled into the Bench with `localedef` and found through `LOCPATH`, so the
test does not depend on the locales installed on the machine.

## Looking at the display

`bench.x11_windows()` lists the windows on the Bench's display that carry `WM_CLASS` or
`_NET_WM_PID`, including client windows inside a window manager's frames, with their Structural
signals only (ADR 0006): class, process ID, override-redirect, whether viewable, place and size
on the screen, `WM_TRANSIENT_FOR` and window type. Never a title. `bench.screen_size()` gives the
screen's size. `bench.pixels(window)` reads a window's pixels; a test reads pixels of a tray icon
and of ya-line's own windows only, never of LINE's other windows.
`bench::x11::drop_files(display, window, (x, y), uris)` drags `file://` addresses from a source of
the test's own onto a window and drops them there, as a file manager does through the XDND
protocol, version 5; it says whether the window took them. As a file manager's drag does while the
pointer moves, it says where the files are again, a pixel further each time, until the window takes
them, five times at most: Wine asks a window's OLE drop target as the files enter, but takes its
answer only from the next position on, so a single position was refused by every window but one
that takes `WM_DROPFILES`.

A display that refuses connections usually means that one of the Bench's own programs ended: the
errors of `x11_windows`, `screen_size` and `pixels` then say which, and how (`sway ended by signal
11`), and `bench.ended_programs()` gives the same list to a test that connects to the display
itself. Once the program serving the display has ended, those three fail without looking: the
display's number may already be another Bench's.

A command that runs in a Bench, as a test inside a container does, lists the same windows of the
display `DISPLAY` names with `ya-line-bench windows`, one a line, by those signals only; on a
desktop, it tells which of an application's windows show, and where, without a title:

```text
id=0x400003 pid=412 class=ya-line-launcher viewable=yes width=520 height=600 x=380 y=100 override-redirect=no transient-for= type=NORMAL
```

`ya-line-bench drop WINDOW X Y URI...` drops files the same way from a command in a Bench: onto the
X window WINDOW (`0x` for hexadecimal) at X, Y on the screen, and prints `accepted=yes|no
finished=yes|no`.

`bench::x11::copy_files` copies files to the clipboard as a file manager's Ctrl+C does, Nautilus's,
Thunar's or Dolphin's: the clipboard offers them as `text/uri-list`, as
`x-special/gnome-copied-files` and as their addresses for text, from a client of the test's own
that answers until it is dropped or another client takes the clipboard, and says which targets
were asked for; `copy_text` copies text as a text editor does. `ya-line-bench copy
URI...` holds the clipboard with files the same way from a command in a Bench, until another client
takes it or an interrupt, and prints `asked=` and the targets asked for.

`ya-line-bench` is built statically for that (`--target x86_64-unknown-linux-musl`), so it runs on
any distribution (`scripts/check-appimage`).

## Driving the Launcher window

`bench::webdriver` starts `tauri-driver` inside a Bench and opens the built Launcher through
WebDriver: find elements by CSS selector, read their text and attributes, click them, run a
script in the page, take a screenshot of the window. The Launcher's window tests in
`launcher/src-tauri/tests/` use it. A WebDriver click is delivered by the browser engine at the
element's centre, so whatever covers that point receives it; it does not go through the
compositor's pointer. To close the window as a person would, ask the compositor to close it, and
pick the window by a structural criterion (its class on i3, its `app_id` or process on sway), never
by its title: a title criterion is matched against the title of every window, LINE's included.

## Teardown

A process belongs to a Bench when it carries the Bench's `YA_LINE_BENCH_ID` in its environment
(every process a Bench starts, and everything started inside it, does), when its parent belongs, or
when it left its parent inside the Bench and its working directory or an open file lies in the
Bench's directory. The process that starts a Bench becomes a child subreaper for that last rule: a
process that leaves its parent is adopted by it instead of by init, so even `env -i setsid sleep 300
&` is found.

Teardown stops what runs inside first, then the fakes, then the Bench's own compositor, display
and bus, and removes the Bench's directory. Each process is pinned with a pidfd and checked again
before it is signalled (a polite signal, then a forced one), so a process id that was reused
meanwhile is never signalled. Once the processes are stopped and before the directory is
removed, what is still mounted inside it is unmounted, lazily, with the user's own `fusermount3`
or `fusermount` (`bench::unmount_inside`), and teardown reports it in `unmounted`: an AppImage's
runtime has its image unmounted by a watchdog of its own a moment after its program was stopped,
which can be too late for the removal. Should a mount remain, the directory stays, since removing
it would remove the mount's files too, and teardown fails. Nothing else is touched.

`ya-line-bench` tears its Bench down when it is interrupted, and passes the interrupt on to the
command first. A Bench whose owner died without a teardown (a killed test run, for example) is
stopped and removed by the next Bench that starts, its mounts unmounted first as teardown does:
each Bench holds a lock on its directory for as long as it lives.

## Known limits

- `CARGO_HOME`, `RUSTUP_HOME` and the search path still point into the real home, so that tools
  installed there keep working, and a program that looks its home up in the user database rather
  than in `HOME` finds the real one.
- A process that clears its environment, leaves its parent and also leaves the Bench's directory
  is not found by teardown.
- After `add_locale` compiles a locale into a Bench, glibc no longer reads the Host's locale
  archive there: only `C`, `C.UTF-8`, the added locales and locales installed as directories
  remain.
- The sway Bench's compositor, sway 1.9 with wlroots 0.17.1 on Ubuntu 24.04, ends when as few as
  ten X windows are mapped and destroyed within a few milliseconds, and every time with thirty;
  the display goes with it. A test that makes windows that fast ends its Bench.

- Pointer coordinates are unreliable in a nested or headless compositor. Tests drive windows by
  keyboard (`xdotool key`) and through the compositor's IPC (`i3-msg`, `swaymsg`), not by clicking
  at coordinates.
- Isolation is by environment: a process inside a Bench finds only the Bench's display, bus and
  directories. A program that deliberately connects to another session's socket by path can still
  reach it; Benches are a safety net for tests, not a security boundary.
- X server sockets live in `/tmp/.X11-unix`, as for any X server; display numbers are chosen by the
  server, so Benches can run side by side. mutter takes two for each GNOME Bench: one for the
  session's X clients and one for the programs it starts itself.
- A GNOME Bench runs no gnome-session and has an empty system bus (see above): what needs logind,
  UPower, NetworkManager, AccountsService or polkit does not work in it, and of gnome-session's
  settings daemons only `gsd-xsettings` runs.
