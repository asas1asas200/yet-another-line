# ya-line

ya-line (yet-another-line) installs the official LINE for Windows on a Linux desktop and runs it
through Wine, so that it behaves like the desktop's own applications: its icon in the tray, its
notifications on the desktop, its links and files opened by your own programs. It comes as one
AppImage, whose window, the Launcher window, installs, starts, stops and sets up LINE.

> **Unofficial.** ya-line is an unofficial launcher, not affiliated with LY Corporation, which
> publishes LINE. It downloads LINE's official installer from LINE's servers and installs it on
> this computer. LY Corporation does not support running LINE this way. Installing LINE means you
> accept LY Corporation's terms of use.

ya-line shows these four sentences before it installs anything ([docs/notice.md](docs/notice.md)).
It ships no file of LINE's and changes none; LINE is a trademark of its owner.

## What you need

- A 64-bit x86 computer and a distribution with glibc 2.35 or newer, such as Ubuntu 22.04 or
  Fedora 36 and later.
- A desktop session on X11, or on Wayland with XWayland: see [Desktops](#desktops).
- What a desktop installation brings: FUSE, which the AppImage mounts itself with, the X11,
  FreeType and GnuTLS libraries Wine needs, a session bus, and `xdg-open` for links.
- For some of LINE's features: a tray for its icon; a notification service for desktop
  notifications; a sound server for calls; fcitx5, or ibus with its XIM server, to type Chinese,
  Japanese or Korean; and GStreamer's libav plugin to play video messages (`gstreamer1.0-libav` on
  Debian and Ubuntu, `gst-libav` on Arch Linux).
- Disk space and a network connection for the downloads: the Runtime, the build of Wine ya-line
  runs LINE with (about 98 MB, which the full AppImage carries), LINE's installer (about 78 MB), a
  font for any language of LINE's your computer has none for, and LINE's call and media plug-ins
  (about 255 MB), which LINE fetches by itself.

Before it installs anything, ya-line's Doctor checks the computer and says what is missing, with
the command that installs it on your distribution: on the "Your computer" page of the installation,
or with `ya-line doctor` ([docs/doctor.md](docs/doctor.md) lists every check).

## Download and first run

ya-line comes as an AppImage for x86_64 in two variants, the same but for the Runtime:

- `ya-line-VERSION-x86_64.AppImage` downloads the Runtime the first time it installs;
- `ya-line-VERSION-full-x86_64.AppImage` carries it, for a slow or metered connection.

They are published on the project's release page; until the first release, build them with
`scripts/build-appimage` ([CONTRIBUTING.md](CONTRIBUTING.md)). Make the file executable and start
it:

```bash
chmod +x ya-line-VERSION-x86_64.AppImage
./ya-line-VERSION-x86_64.AppImage
```

The Launcher window opens on the installation guide, in English, Traditional Chinese or Japanese.
Its pages show what ya-line found and ask only three things: that you accept the notice above, which
of your folders LINE sees, and whether LINE starts when you log in. Next alone gives a working
installation: the Runtime, the fonts LINE needs, LINE's installer from LINE's servers, then LINE
itself, with each step's progress. A step that fails says why, and Try again goes on from there.
When it is done, Start LINE and log in as on Windows.

Every command of ya-line also runs through the AppImage; below, `ya-line COMMAND` stands for
`./ya-line-VERSION-x86_64.AppImage COMMAND`. The same installation, with the same defaults, from a
shell:

```bash
./ya-line-VERSION-x86_64.AppImage provision --acknowledge   # accepts the notice and installs
./ya-line-VERSION-x86_64.AppImage start
./ya-line-VERSION-x86_64.AppImage --help                    # every command
```

## Daily use

- **Start** LINE from its entry in the application menu, with Start in the Launcher window, or with
  `ya-line start`. Closing LINE's window hides it in the tray, as on Windows; LINE goes on running.
- **Show** it again from its tray icon, its menu entry, Show in the Launcher window or `ya-line
  show`. **Stop** it with Stop in the Launcher window or `ya-line stop`. Closing the Launcher window
  stops nothing.
- **The tray.** Where the desktop's panel has a tray, LINE's icon docks there. Where the panel shows
  only StatusNotifierItems, as waybar does, ya-line's Tray bridge shows the icon there, with Show
  LINE, Open ya-line and Quit LINE in its menu, and asks for attention while LINE has unread
  messages.
- **Notifications** are LINE's own popups. In the Notifications settings they can be desktop
  notifications instead, or both. A desktop notification says only that something arrived, never
  who or what, and clicking it shows LINE.
- **Links, files and folders** open on your desktop: a web link in your browser, a file LINE opens,
  such as a received document or video, in your application for its type, and LINE's "Open folder"
  in your file manager.
- **Shared folders.** LINE's Desktop, Documents, Downloads, Pictures and Videos are your own
  folders, so a file LINE saves in its Downloads is in yours, and you attach files from yours. The
  Files settings stop sharing one, or share another folder as a drive. They keep LINE's dialogs
  tidy; they are no security boundary.
- **Settings**: the gear of the Launcher window. General holds the window's language, start on
  login, and how ya-line treats LINE's tray icon and windows; Input, Display and Files the input
  method, the scale, the fonts and the Shared folders; Runtime the Runtime and its updates;
  Maintenance the repairs and the Diagnostic report ([docs/launcher.md](docs/launcher.md)).
- **Updates.** LINE updates itself, as on Windows. ya-line keeps a Compatibility list of the LINE
  versions known to work, which it fetches from the project once a day unless General says
  otherwise, with a request that identifies nobody; it warns when your LINE is known not to work,
  and says what to do. When a newer Runtime is recommended, the Runtime settings offer it with its
  size, and can go back to the one before without a download. A newer ya-line is announced with its
  download page; ya-line never updates itself.

## Desktops

ya-line runs LINE on X11, and on Wayland through XWayland. What ya-line's tests proved on each
desktop's own Bench, with ya-line's Stand-in, its own test program, in LINE's place
([docs/desktops.md](docs/desktops.md) has the versions, the tests and the dates):

<!-- BEGIN desktops: scripts/desktop-table makes this table from docs/desktops.md -->

| Desktop | Session | Tray | Native notifications | Shadow windows hidden | Popups take no focus |
|---|---|---|---|---|---|
| i3 4.23 (X11) | proven | docks natively or bridged by ya-line | proven | proven | proven |
| sway 1.9 | proven | docks natively or bridged by ya-line | proven | proven | proven |
| GNOME Shell 42.9, Ubuntu 22.04.5, Ubuntu's session | proven | docks natively | proven | proven | proven |
| GNOME Shell 42.9, Ubuntu 22.04.5, GNOME's own session | not verified | none | not verified | not verified | not verified |
| KDE Plasma 5.24.7 (KWin 5.24.7, Frameworks 5.92), Kubuntu 22.04.5 | proven | docks natively | proven | proven | proven |
| Xfce 4.16 (panel 4.16.3, xfwm4 4.16.1), Xubuntu 22.04.5 | proven | docks natively | proven | proven | proven |
| Hyprland | not verified | not verified | not verified | not verified | not verified |

<!-- END desktops -->

- **proven**: the tests passed there; **not verified**: not tested there yet.
- **Session**: ya-line starts, shows and stops LINE. **Tray**: docks natively, in the desktop's own
  tray; bridged by ya-line, at a StatusNotifierItem host through ya-line's Tray bridge; none, no
  tray at all, and LINE is shown from its menu entry or the Launcher window. **Native
  notifications**: desktop notifications. **Shadow windows hidden**: the frames LINE draws around
  its windows, which would catch clicks meant for the windows beneath, are hidden. **Popups take no
  focus**: what you type goes on reaching your window while LINE's popups come.
- With LINE itself, i3 and sway were checked by hand; GNOME, KDE Plasma and Xfce were not yet.

## Known issues

What does not work as on Windows, and what you can do about each, is in
[docs/known-issues.md](docs/known-issues.md). The ones you are most likely to meet:

- [Calls need ya-line's recommended Runtime](docs/known-issues.md#calls-do-not-start-and-emoji-show-in-one-colour-on-another-wine):
  on another Wine they do not start, and emoji show in one colour.
- [Video messages need GStreamer's libav plugin](docs/known-issues.md#video-messages-need-gstreamers-libav-plugin-a-video-sent-from-the-computer-may-go-as-a-file),
  and on a Runtime other than the recommended one a video you send goes as a file.
- [On sway and i3, keep the Compositor rules on](docs/known-issues.md#windows-under-a-full-screen-main-window-on-sway-and-i3):
  without them LINE's main window goes full screen and hides its other windows.
- [No tray icon on GNOME without an AppIndicator extension](docs/known-issues.md#no-tray-icon-on-gnome-without-an-appindicator-extension).
- [A black frame around LINE's menus on X11 without a compositor](docs/known-issues.md#a-black-frame-around-lines-menus-on-x11-without-a-compositor).
- [Stopping LINE in a call leaves the other side connected](docs/known-issues.md#stopping-the-application-in-a-call-leaves-the-other-side-connected),
  and [a call that ended can still count as going on](docs/known-issues.md#a-call-that-ended-still-counts-as-going-on)
  until LINE starts again.
- [LINE's menus may not show with desktop notifications alone](docs/known-issues.md#lines-menus-may-not-show-with-desktop-notifications-alone).
- [Mail links do not open](docs/known-issues.md#mail-links-the-application-opens).

## Reporting a problem

1. See what Doctor says: the "Your computer" page, or `ya-line doctor`. A failed check says what to
   do. Every error ya-line reports carries a code, which
   [docs/error-codes.md](docs/error-codes.md) explains with what to do; ya-line generates that page
   from its list of codes (`ya-line codes --markdown`).
2. When something is broken, Repair in the Maintenance settings applies ya-line's setup again, and
   Reinstall puts LINE's program files back, keeping your login ([docs/reset.md](docs/reset.md)).
3. To report a problem, build the Diagnostic report: Build the report in the Maintenance settings,
   then Copy or Save, or `ya-line report > ya-line-report.txt`. It holds the versions of ya-line,
   the Runtime and LINE, your distribution, desktop, input method, scale and graphics driver,
   Doctor's findings, the settings, and the last lines of ya-line's logs. Your home folder's path,
   user name and computer name are replaced by `<home>`, `<user>` and `<host>`, and nothing of
   LINE's windows or messages is in it ([docs/report.md](docs/report.md)). ya-line sends it nowhere:
   read it, then paste it into your report with what you did, what you expected and what happened.

## Removing ya-line

Wipe, in the Maintenance settings, removes everything ya-line put on the computer: LINE and its
data on this computer, your login among them, the Runtimes, the fonts ya-line downloaded, its logs,
and LINE's menu entry and start on login. Tick "Also remove my settings" to remove those too. It
leaves what LINE saved into your Shared folders, such as your Downloads. From a shell, with LINE
stopped first if it runs:

```bash
./ya-line-VERSION-x86_64.AppImage reset wipe --settings --stop
```

Then delete the AppImage.

## Contributing

How to build ya-line, run its checks and add to it: [CONTRIBUTING.md](CONTRIBUTING.md). The design
lives in [CONTEXT.md](CONTEXT.md), the project's vocabulary, [docs/adr/](docs/adr/), its decisions,
[docs/research/](docs/research/), sourced background on Wine and desktop integration, and
`.scratch/v1/`, the v1 spec and its tickets.

## License

MIT, in [LICENSE](LICENSE). The AppImage carries other components under their own licences, which
its About settings list.
