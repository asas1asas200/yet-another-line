<div align="center">

<img src="docs/images/banner.svg" width="100%" alt="ya-line: run the official LINE for Windows on your Linux desktop">

[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
[![Platform: Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-informational)](#what-you-need)
[![Display: X11, or Wayland through XWayland](https://img.shields.io/badge/display-X11%20%7C%20Wayland%20%28XWayland%29-informational)](#desktops)
[![Runtime: Wine 11.21, ya-line's build](https://img.shields.io/badge/runtime-Wine%2011.21-8b5cf6)](docs/runtime.md)

**[Quick start](#quick-start)** · **[Features](#features)** · **[How it works](#how-it-works)** · **[Desktops](#desktops)** · **[Known issues](#known-issues-and-reporting-a-problem)** · **[Documentation](docs/README.md)**

**English** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

</div>

ya-line (yet-another-line) installs the official LINE for Windows on a Linux desktop and runs it
through Wine, so that it behaves like the desktop's own applications: its icon in the tray, its
notifications on the desktop, its links and files opened by your own programs. It comes as one
AppImage, whose window, the Launcher window, installs, starts, stops and sets up LINE.

Real LINE on Ubuntu 22.04 with GNOME, then on KDE Plasma, Xfce, i3 and sway:

https://github.com/user-attachments/assets/bb19dc43-a8f0-4061-b81b-25430e9511fa

> [!IMPORTANT]
> ya-line is an unofficial launcher, not affiliated with LY Corporation, which publishes LINE. It
> downloads LINE's official installer from LINE's servers and installs it on this computer. LY
> Corporation does not support running LINE this way. Installing LINE means you accept LY
> Corporation's terms of use.
>
> ya-line shows these four sentences before it installs anything ([docs/notice.md](docs/notice.md)).
> It ships no file of LINE's and changes none; LINE is a trademark of its owner.

## Why ya-line

LINE's browser extensions for Chrome and Whale, the official ways to use LINE on Linux, end on 26
January 2027. In their place LY Corporation names its Windows, Mac and iPad apps and Android's
sub-device feature, none of them made for Linux. ya-line runs the official Windows client on your
Linux desktop instead, calls included, which the extension never had.

| | LINE's Chrome extension | ya-line |
|---|---|---|
| After 26 January 2027 | Gone | Unchanged: it runs LINE's Windows app |
| Calls | Never had them | With sound both ways, on the Runtime ya-line recommends |

## Features

#### Install it, and keep it working

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📦</h3>
<strong>One AppImage</strong><br>
<sub>Download one file and run it; the full one carries the Runtime.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🧭</h3>
<strong>Guided install</strong><br>
<sub>Doctor checks the computer, then Next installs LINE from LINE's servers.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔄</h3>
<strong>Updates itself</strong><br>
<sub>When you ask, checked with two signatures, the version before kept.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🛡️</h3>
<strong>Its own Wine</strong><br>
<sub>A distribution's Wine update cannot break it; going back needs no download.</sub>
</td>
</tr>
</table>

#### Chats and files

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📥</h3>
<strong>Drag files in</strong><br>
<sub>From your file manager straight into a chat, from any folder.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>📋</h3>
<strong>Paste copied files</strong><br>
<sub>Copy files in your file manager, then paste them into a chat.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🗂️</h3>
<strong>Your file chooser</strong><br>
<sub>LINE's Open and Save dialogs are your desktop's own.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔗</h3>
<strong>Your own applications</strong><br>
<sub>Links, files and Open folder open in your own programs.</sub>
</td>
</tr>
</table>

#### Calls and media

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📞</h3>
<strong>Calls</strong><br>
<sub>With sound both ways, on the Runtime ya-line recommends.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>✂️</h3>
<strong>Screen capture</strong><br>
<sub>LINE's capture tool sees the screen, on Wayland too, through the desktop's portal.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🎬</h3>
<strong>Video messages</strong><br>
<sub>Played and sent, with GStreamer's libav, ugly and bad plugins.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>😀</h3>
<strong>Emoji in colour</strong><br>
<sub>On the recommended Runtime, with Twemoji Mozilla.</sub>
</td>
</tr>
</table>

#### On your desktop

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>🧩</h3>
<strong>Your tray</strong><br>
<sub>In the panel's own tray, or in waybar through the Tray bridge.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔔</h3>
<strong>Desktop notifications</strong><br>
<sub>They say something arrived, never who sent it or what.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>⌨️</h3>
<strong>Chinese, Japanese, Korean input</strong><br>
<sub>fcitx5, or ibus through XIM, with nothing to set.</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>↔️</h3>
<strong>Resize from the edges</strong><br>
<sub>Each side a setting; the top stays for moving the window.</sub>
</td>
</tr>
</table>

<p align="center"><sub>🙈 Never reads your messages · 🕵️ Its requests identify nobody · 🧾 Its report goes only where you send it</sub></p>

<p align="center"><sub>🖥️ GNOME · KDE Plasma · Xfce · i3 · sway, and more in <a href="#desktops">Desktops</a></sub></p>

## How it works

<p align="center">
  <img src="docs/images/how-it-works.svg" width="100%" alt="How ya-line works: the AppImage opens the Launcher window, which installs and starts LINE for Windows, official and unchanged; the Runtime, ya-line's own build of Wine, runs it; ya-line connects it to your desktop's tray, notifications and files">
</p>

ya-line downloads LINE's official installer from LINE's servers and installs LINE into an Environment
of its own, run by the Runtime, ya-line's own build of Wine. While LINE runs, ya-line puts its icon
in your tray, its notifications on your desktop and its windows where your desktop expects them,
from outside LINE's processes.

## Quick start

1. **Download** `ya-line-x86_64.AppImage` from the [latest release](../../releases/latest). On a
   slow or metered connection, take `ya-line-full-x86_64.AppImage` instead, which carries the
   Runtime. Their names carry no version, as an update replaces the file where it is. To build it
   yourself, see [CONTRIBUTING.md](CONTRIBUTING.md).
2. **Make it executable:**

   ```bash
   chmod +x ya-line-x86_64.AppImage
   ```

3. **Run it:**

   ```bash
   ./ya-line-x86_64.AppImage
   ```

The Launcher window opens on the installation guide, in English, Traditional Chinese or Japanese.
Its pages show what ya-line found and ask only three things: that you accept the notice above, which
of your folders LINE sees, and whether LINE starts when you log in. Next alone gives a working
installation: the Runtime, the fonts LINE needs, LINE's installer from LINE's servers, then LINE
itself, with each step's progress. A step that fails says why, and Try again goes on from there.
When it is done, Start LINE and log in as on Windows.

<details>
<summary>

## What you need

</summary>

- A 64-bit x86 computer and a distribution with glibc 2.35 or newer, such as Ubuntu 22.04 or
  Fedora 36 and later.
- A desktop session on X11, or on Wayland with XWayland: see [Desktops](#desktops).
- What a desktop installation brings: FUSE, which the AppImage mounts itself with, the X11,
  FreeType and GnuTLS libraries Wine needs, a session bus, and `xdg-open` for links.
- For some of LINE's features: a tray for its icon; a notification service for desktop
  notifications; a sound server for calls; fcitx5, or ibus with its XIM server, to type Chinese,
  Japanese or Korean; the desktop's portal, xdg-desktop-portal with the desktop's own backend, for
  the desktop's file chooser in LINE's dialogs and, on Wayland, for LINE's capture tool; and
  GStreamer's libav plugin to play video messages (`gstreamer1.0-libav` on Debian and Ubuntu,
  `gst-libav` on Arch Linux).
- Disk space and a network connection for the downloads: the Runtime, the build of Wine ya-line
  runs LINE with (about 98 MB, which the full AppImage carries), LINE's installer (about 78 MB), a
  font for any language of LINE's your computer has none for, and LINE's call and media plug-ins
  (about 255 MB), which LINE fetches by itself.

Before it installs anything, ya-line's Doctor checks the computer and says what is missing, with
the command that installs it on your distribution: on the "Your computer" page of the installation
guide, or with `ya-line doctor` ([docs/doctor.md](docs/doctor.md) lists every check).

</details>

<details>
<summary>

## Using it day to day

</summary>

- **Start** LINE from its entry in the application menu, with Start in the Launcher window, or with
  `ya-line start`. Closing LINE's window hides it in the tray, as on Windows; LINE goes on running.
- **Show** it again from its tray icon, its menu entry, Show in the Launcher window or
  `ya-line show`. **Stop** it with Stop in the Launcher window or `ya-line stop`. Closing the
  Launcher window stops nothing.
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
- **Files into a chat.** Drag files from your file manager into a chat, or copy them there and paste
  them into the chat, from any folder. LINE's dialogs to choose and save files are your desktop's
  own file chooser, through its portal; the Files settings can keep Wine's own instead.
- **LINE's capture tool** sees your screen. On Wayland it takes the screen through the desktop's
  screenshot portal, which may ask you first whether to share it: GNOME 42 asks each time.
- **Settings**: the gear of the Launcher window. General holds the window's language, start on
  login, the Compatibility list, ya-line's own updates, and how ya-line treats LINE's tray icon and
  windows; Notifications how new messages announce themselves; Input, Display and Files the input
  method, the scale, the fonts and the Shared folders; Runtime the Runtime and its updates;
  Maintenance the repairs and the Diagnostic report; About the versions and the licences
  ([docs/launcher.md](docs/launcher.md)).
- **Updates.** LINE updates itself, as on Windows. ya-line keeps a Compatibility list of the LINE
  versions known to work, which it fetches from the project once a day unless General says
  otherwise, with a request that identifies nobody; it warns when your LINE is known not to work,
  and says what to do. When a newer Runtime is recommended, the Runtime settings offer it with its
  size, and can go back to the one before without a download. ya-line looks for a newer release of
  itself the same way, and the Launcher window announces it; Update replaces the AppImage where it
  is, only when you ask, and keeps the one before beside it ([docs/update.md](docs/update.md)).

</details>

<details>
<summary>

## The command line

</summary>

Every command of ya-line also runs through the AppImage; below, `ya-line COMMAND` stands for
`./ya-line-x86_64.AppImage COMMAND`. The same installation as the guide's, with the same
defaults, from a shell:

```bash
./ya-line-x86_64.AppImage provision --acknowledge   # accepts the notice and installs
./ya-line-x86_64.AppImage start
./ya-line-x86_64.AppImage --help                    # every command
```

Some of the others:

```bash
ya-line show                       # shows LINE's window
ya-line stop                       # ends LINE
ya-line restart                    # ends LINE and starts it again, for a changed setting
ya-line status                     # the state of LINE and of what ya-line installed
ya-line doctor                     # checks the computer, the installation and LINE
ya-line config get                 # every setting; config set KEY VALUE changes one
ya-line runtime use recommended    # selects the Runtime ya-line recommends
ya-line fonts download twemoji     # the font for emoji in colour
ya-line report > ya-line-report.txt
ya-line reset repair               # applies ya-line's setup again
```

What each command prints is in [docs/records.md](docs/records.md).

</details>

<details>
<summary>

## Desktops

</summary>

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
- Checked by hand with LINE itself: i3 and sway; on Xfce, LINE's file dialogs and its capture tool;
  on GNOME, its capture tool. KDE Plasma not yet.

</details>

<details>
<summary>

## Known issues and reporting a problem

</summary>

What does not work as on Windows, and what you can do about each, is in
[docs/known-issues.md](docs/known-issues.md). The ones you are most likely to meet:

- [Calls need ya-line's recommended Runtime](docs/known-issues.md#calls-do-not-start-and-emoji-show-in-one-colour-on-another-wine):
  on another Wine they do not start, and emoji show in one colour.
- [Video messages need GStreamer's libav, ugly and bad plugins](docs/known-issues.md#video-messages-need-gstreamers-libav-ugly-and-bad-plugins)
  to play and to send; without them a video you send goes as a file.
- [On sway and i3, keep the Compositor rules on](docs/known-issues.md#windows-under-a-full-screen-main-window-on-sway-and-i3):
  without them LINE's main window goes full screen and hides its other windows.
- [No tray icon on GNOME without an AppIndicator extension](docs/known-issues.md#no-tray-icon-on-gnome-without-an-appindicator-extension).
- [A black frame around LINE's menus on X11 without a compositor](docs/known-issues.md#a-black-frame-around-lines-menus-on-x11-without-a-compositor).
- [A call that ended can still count as going on](docs/known-issues.md#a-call-that-ended-still-counts-as-going-on)
  until LINE starts again.
- [Mail links do not open](docs/known-issues.md#mail-links-the-application-opens).

When something goes wrong:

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

</details>

<details>
<summary>

## Questions

</summary>

- **Is ya-line made by LY Corporation?** No. It is an unofficial launcher, and LY Corporation does
  not support running LINE this way (the notice above).
- **Does it change LINE, or log in for me?** No. It installs LINE's official Windows client from
  LINE's servers and runs it unmodified; you log in inside LINE's own window, as on Windows.
- **Can using it affect my LINE account?** ya-line cannot promise that it will not: LY Corporation
  does not support running LINE this way, and ya-line cannot answer for it.
- **Can ya-line read my messages?** No. It follows LINE's windows by their kinds, counts and states
  alone, never their titles or what they show; the one picture it looks at is LINE's tray icon, to
  tell whether something is unread. Its desktop notifications say only that something arrived
  ([SECURITY.md](SECURITY.md)).
- **Does it work on my desktop?** GNOME, KDE Plasma, Xfce, i3 and sway were tested: see
  [Desktops](#desktops).
- **How do I update it?** ya-line tells you when a release is out and, when you ask, replaces itself
  after checking the release's two signatures ([docs/update.md](docs/update.md)).

</details>

<details>
<summary>

## Removing ya-line

</summary>

Wipe, in the Maintenance settings, removes everything ya-line put on the computer: LINE and its
data on this computer, your login among them, the Runtimes, the fonts ya-line downloaded, its logs,
and LINE's menu entry and start on login. Tick "Also remove my settings" to remove those too. It
leaves what LINE saved into your Shared folders, such as your Downloads while it is shared; what
LINE saved into a folder of its own goes too. The Files settings say which folders are shared. From
a shell, with LINE stopped first if it runs:

```bash
./ya-line-x86_64.AppImage reset wipe --settings --stop
```

Then delete the AppImage, and the one before it that an update keeps beside it,
`.ya-line-x86_64.AppImage.prev`, if there is one.

</details>

## Documentation

- [The documentation](docs/README.md): every document, for users and for contributors.
- [Changes](CHANGELOG.md), and [how to report a security problem](SECURITY.md).

## Contributing

How to build ya-line, run its checks and add to it: [CONTRIBUTING.md](CONTRIBUTING.md). The design
lives in [CONTEXT.md](CONTEXT.md), the project's vocabulary, [docs/adr/](docs/adr/), its decisions,
and [docs/research/](docs/research/), sourced background on Wine and desktop integration.

## Licence

MIT, in [LICENSE](LICENSE). The patches ya-line makes to Wine,
[packaging/runtime/patches/](packaging/runtime/patches/), are under Wine's licence, the LGPL 2.1 or
later. The AppImage carries other components under their own licences, which its About settings
list; each release offers the source of every one of them beside its AppImages, as
`ya-line-sources.tar`.
