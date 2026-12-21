# Doctor's checks

Generated from the registry in `crates/ya-line/src/doctor/mod.rs` by `ya-line doctor --markdown`. Do not edit by hand.

`ya-line doctor` runs every check and prints one `check` record for each finding as soon as the check has run: its `code`, its `severity`, its `result` (`passed`, `failed`, `unknown` when the check could not tell, or `skipped` when it does not apply here), a one-line `finding` and, when it failed, the `remedy`. When the remedy is to install something, the record also carries the command that installs it (`install`) for the Host's distribution family, and the family (`family`) and the packages' names there (`packages`); when the family cannot be told, `install` gives the command for each family instead. A blocker that fails makes `ya-line doctor` fail with its code. `ya-line provision`, and `ya-line start` when it provisions, run the blockers first and stop at one that failed, before they download or install anything.

## `host/architecture`

The processor architecture: ya-line and its Wine Runtime run on x86_64.

- **Severity:** blocker
- **When it fails:** This computer's processor is not one ya-line runs on: ya-line needs a 64-bit x86 processor (x86_64).
- **What to do:** Use ya-line on a computer with a 64-bit x86 processor.

## `host/c-library`

The C library: glibc 2.35 or newer.

- **Severity:** blocker
- **When it fails:** The system's C library is not glibc 2.35 or newer.
- **What to do:** Use a distribution release with glibc 2.35 or newer, such as Ubuntu 22.04, Fedora 36 or later.

## `host/display`

Outside a Wayland session, an X display that answers, named by `DISPLAY`. On a Wayland session the X display is XWayland's, and `host/xwayland` checks it.

- **Severity:** blocker
- **When it fails:** No X display answers, so the application has nowhere to show its windows.
- **What to do:** Run ya-line from your desktop session, where `DISPLAY` names the display.

## `host/xwayland`

On a Wayland session, XWayland, whose X display answers: the application runs on it (ADR 0004).

- **Severity:** blocker
- **When it fails:** The desktop runs on Wayland without XWayland, which the application's windows need.
- **What to do:** Install XWayland with the command shown, or turn it on in your desktop's settings, then log in again.

| Debian and Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|
| `xwayland` | `xorg-x11-server-Xwayland` | `xorg-xwayland` | `xwayland` |

## `host/origin-output`

Outputs that begin at the X screen's origin, one at its left edge and one at its top edge, or a Runtime that places windows and the pointer where the outputs are (`monitor-layouts`). Wine 11.21 takes the virtual screen to begin at the X screen's origin, where Xwayland's screen begins whether or not an output is there: on a desktop whose outputs begin elsewhere, as a sway's can, every window and every click is off by the distance, so clicks land on another window or outside every window, and windows can open where no output shows them.

- **Severity:** warning
- **When it fails:** The screens do not begin at the top-left corner of the desktop, and the selected Runtime places the application's windows as if they did: clicks land elsewhere, and some windows can open where you cannot see them.
- **What to do:** Select the Runtime ya-line recommends, which places them where the screens are, or arrange your screens in the display settings so that they begin at the top-left corner.

## `host/libraries`

The libraries Wine cannot run the application without: X11, its extensions, FreeType and GnuTLS.

- **Severity:** blocker
- **When it fails:** Libraries that Wine needs to run the application are missing.
- **What to do:** Install the missing packages with the command shown, then try again.

| Debian and Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|
| `libx11-6` | `libX11` | `libx11` | `libX11-6` |
| `libxext6` | `libXext` | `libxext` | `libXext6` |
| `libfreetype6` | `freetype` | `freetype2` | `libfreetype6` |
| `libgnutls30` | `gnutls` | `gnutls` | `libgnutls30` |

## `host/optional-libraries`

The libraries Wine uses for fonts, input, displays, graphics and sound.

- **Severity:** warning
- **When it fails:** Some libraries Wine uses for fonts, input, screens, graphics or sound are missing.
- **What to do:** Install the missing packages with the command shown for the application to work fully.

| Debian and Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|
| `libfontconfig1` | `fontconfig` | `fontconfig` | `libfontconfig1` |
| `libxrender1` | `libXrender` | `libxrender` | `libXrender1` |
| `libxrandr2` | `libXrandr` | `libxrandr` | `libXrandr2` |
| `libxi6` | `libXi` | `libxi` | `libXi6` |
| `libxcursor1` | `libXcursor` | `libxcursor` | `libXcursor1` |
| `libxcomposite1` | `libXcomposite` | `libxcomposite` | `libXcomposite1` |
| `libxinerama1` | `libXinerama` | `libxinerama` | `libXinerama1` |
| `libgl1` | `libglvnd-glx` | `libglvnd` | `libglvnd` |
| `libvulkan1` | `vulkan-loader` | `vulkan-icd-loader` | `libvulkan1` |
| `libpulse0` | `pulseaudio-libs` | `libpulse` | `libpulse0` |

## `host/session-bus`

A D-Bus session bus, which notifications and the tray use.

- **Severity:** warning
- **When it fails:** There is no D-Bus session bus, which notifications and the tray use.
- **What to do:** Run ya-line from a desktop session that starts a D-Bus session bus.

## `host/notifications`

A notification service on the session bus (`org.freedesktop.Notifications`), running or started on demand: Native notifications (`notifications.mode`) need one.

- **Severity:** warning
- **When it fails:** No notification service runs, so the desktop cannot show notifications.
- **What to do:** Use a desktop that shows notifications, or start a notification service such as dunst or mako. Without one, let the application's own popups announce new messages (`notifications.mode` popups).

## `host/tray`

A system tray: an XEmbed tray of the Host's on the X display (a Tray bridge that holds the selection is none), or, while the Tray bridge is on (`tray.bridge`), a StatusNotifierItem host registered with the watcher on the session bus.

- **Severity:** info
- **When it fails:** The desktop has no system tray, so the application's icon has nowhere to appear.
- **What to do:** Add a system tray to your panel, or switch the Tray bridge on if your panel shows StatusNotifierItems, if you want the icon. Without either, bring the application back with `ya-line show` or the Launcher window.

## `host/input-method`

An input method of the desktop's, fcitx5 or ibus or one ya-line does not know, by its XIM server on the X display or its process there, or the one `input.method` names, running: the one ya-line sets Wine up for (`docs/input.md`).

- **Severity:** info
- **When it fails:** No input method runs, so text can be typed in the application only as the keyboard's layout gives it.
- **What to do:** To type Chinese, Japanese or Korean, start fcitx5 or ibus, or the one the Input settings name (`input.method`); ya-line sets Wine up for it at the next start of the application.

## `host/xim`

The XIM server of the input method ya-line sets Wine up for: its selection on the X display has an owner. Wine's X11 driver reaches input methods through XIM only. Unknown when the display does not answer in time.

- **Severity:** warning
- **When it fails:** The input method's XIM server does not answer, so the application cannot use the input method.
- **What to do:** Have the input method serve XIM, which Wine needs: fcitx5 does unless its XIM frontend is turned off, and ibus does when it starts with `--xim`. Then start the application again.

## `host/ibus-xim`

While ibus is the input method ya-line sets Wine up for: ibus-daemon was started with its XIM server (`--xim`).

- **Severity:** warning
- **When it fails:** ibus runs without its XIM server, which the application needs to use it.
- **What to do:** Start ibus with its XIM server, `ibus-daemon --xim --daemonize --replace`, unless the desktop starts ibus and its XIM server itself; then start the application again.

## `host/opener`

The Host's opener, `xdg-open` on the launch environment's `PATH`, which ya-line hands the web links the application opens to (`docs/handoff.md`).

- **Severity:** warning
- **When it fails:** Links the application opens cannot reach your browser the way ya-line hands them on.
- **What to do:** Install xdg-utils, which provides xdg-open; where it is installed, keep ya-line's data directory on a path without a comma or a quote.

## `host/media-decoders`

The Host's GStreamer, which Wine plays video messages with, has a software decoder for H.264 video and one for AAC sound: libav's, or openh264 and faad or fdkaac, in GStreamer's plugin folders.

- **Severity:** warning
- **When it fails:** Video messages may not play in the application: the Host's GStreamer, which Wine plays media with, has no decoder for H.264 video or AAC sound.
- **What to do:** Install GStreamer's libav plugin (gstreamer1.0-libav on Debian and Ubuntu, gst-libav on Arch Linux; on Fedora and openSUSE it comes from RPM Fusion or Packman), then start the application again.

| Debian and Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|
| `gstreamer1.0-libav` | `gstreamer1-libav` | `gst-libav` | `gstreamer-plugins-libav` |

## `host/media-encoders`

The Host's GStreamer, which Wine re-encodes a video with before the application sends it as a video message, has an H.264 encoder (x264's or openh264's), an AAC encoder (libav's, VisualOn's, faac's or fdk-aac's), H.264's parser (of its bad plugins) and the MP4 muxer (of its good plugins), in GStreamer's plugin folders.

- **Severity:** warning
- **When it fails:** A video you send may go as a file rather than as a video message: the Host's GStreamer, which Wine re-encodes the video with first, lacks an H.264 encoder, an AAC encoder, H.264's parser or the MP4 muxer.
- **What to do:** Install GStreamer's ugly and bad plugins and its libav plugin (gstreamer1.0-plugins-ugly, gstreamer1.0-plugins-bad and gstreamer1.0-libav on Debian and Ubuntu, gst-plugins-ugly, gst-plugins-bad and gst-libav on Arch Linux; on Fedora and openSUSE some come from RPM Fusion or Packman), then start the application again.

| Debian and Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|
| `gstreamer1.0-plugins-ugly` | `gstreamer1-plugins-ugly` | `gst-plugins-ugly` | `gstreamer-plugins-ugly` |
| `gstreamer1.0-plugins-bad` | `gstreamer1-plugins-bad-free` | `gst-plugins-bad` | `gstreamer-plugins-bad` |
| `gstreamer1.0-libav` | `gstreamer1-libav` | `gst-libav` | `gstreamer-plugins-libav` |

## `host/shared-folders`

Each Shared folder on the Host: Windows' personal folders the settings share, as the Host's user-directory settings locate them, and the folders shared as drives (`docs/folders.md`). It fails for one that is not there, gives no answer, is the Host's root or inside the Prefix, or whose letter the Prefix gives a drive of its own, naming each by its place in the Prefix; it also names the folders the application's own files were set aside in.

- **Severity:** warning
- **When it fails:** A Shared folder cannot be shared, so the application has a folder of its own in its place, or no drive for it: it is not on the Host, its file system gives no answer, it is the Host's root or inside the Prefix, or the Prefix has a drive of its own by its letter.
- **What to do:** Create the folder again, or reconnect the server or disk it is on, or name your user directories with your desktop's settings or `xdg-user-dirs-update`; or share another folder, or the same one under another letter, in the Files settings or with `ya-line folders share`; or stop sharing it there or with `ya-line config set folders.downloads false` (`ya-line config unset folders.drive.d` for a drive). The application sees the change from its next start.

## `host/scale`

The scale the application draws at: the one `display.scale` names, else ya-line's guess at what the desktop wants, from its declared DPI, a compositor that enlarges XWayland windows itself, the X server's declared DPI or the screens' physical density (`docs/scale.md`).

- **Severity:** info
- **When it fails:** ya-line could not tell how large the desktop shows things, so the application draws at 100 percent.
- **What to do:** If the application looks too small or too large, choose its scale in the Display settings or with `ya-line config set display.scale 150`.

## `host/fonts`

A font for each language the application shows, Chinese, Japanese, Korean and Thai, among the fonts Wine's processes see: the Host's, but no colour or bitmap-only one, and those downloaded into the Environment (`docs/fonts.md`).

- **Severity:** warning
- **When it fails:** No font covers a language the application shows, so its text in that language appears as boxes.
- **What to do:** Install a font for the language from your distribution's packages (Noto Sans CJK covers Chinese, Japanese and Korean; Noto Sans Thai covers Thai), or download one for the application in the Display settings. If fontconfig gave no answer, install your distribution's fontconfig package first. The application uses the font from its next start.

## `host/disk-space`

Free disk space where ya-line keeps its data, for what Provisioning still has to download and install.

- **Severity:** blocker
- **When it fails:** There is not enough free disk space to install what the application needs.
- **What to do:** Free disk space where ya-line keeps its data, then try again.

## `environment/runtime`

The selected Runtime: present and answering with its version.

- **Severity:** warning
- **When it fails:** The selected Runtime is not there or does not answer.
- **What to do:** Run `ya-line provision` to install it, or select another Runtime with `ya-line runtime use`.

## `environment/runtime-fixes`

Whether the selected Runtime has ya-line's fixes for the application, as the manifest declares them for ya-line's Runtimes (`docs/runtime.md`): calls, which need information class 44, emoji in colour, and video messages, which need Windows Runtime classes Wine lacks. ya-line cannot tell for the System runtime or a Wine at a path.

- **Severity:** warning
- **When it fails:** The selected Runtime lacks ya-line's fixes for the application, or ya-line cannot tell whether it has them: without them calls do not start, emoji show in one colour, videos are sent as files, clicks miss when the screens do not begin at the top-left corner of the desktop, and windows grow over the screen once a tiling window manager has tiled them.
- **What to do:** Select the Runtime ya-line recommends in the Runtime settings, or with `ya-line runtime use recommended`, and update to it when ya-line offers one.

## `environment/runtime-known`

Whether the Compatibility list in use knows the selected Runtime (`docs/runtime.md`): it fails for the System runtime, a Wine at a path, and a Managed runtime the list does not name, on which the application's version cannot be judged.

- **Severity:** info
- **When it fails:** The selected Runtime is not one the Compatibility list knows, so whether the application works on it cannot be told.
- **What to do:** Select the Runtime ya-line recommends, and update to it when it offers one, in the Runtime settings, or with `ya-line runtime use recommended` and `ya-line runtime update`.

## `environment/stamp`

The Prefix stamp: which build of ya-line and which Runtime made the Environment ready (fresh, current, refreshed, foreign or unknown).

- **Severity:** info
- **When it fails:** The Environment was not made ready by this build of ya-line with the selected Runtime.
- **What to do:** Run `ya-line provision` to make it ready.

## `environment/step`

Each Provisioning step's check, one finding per step (`step`).

- **Severity:** warning
- **When it fails:** A Provisioning step is not satisfied.
- **What to do:** Run `ya-line provision` to apply it; while the application runs, it is applied when the application starts again.

## `environment/application`

The application of the Environment's App profile: installed, and its version.

- **Severity:** warning
- **When it fails:** The application is not installed, or its version cannot be read.
- **What to do:** Install it with `ya-line provision` or the Install button of the Launcher window.

## `environment/compatibility`

The installed application's version as the Compatibility list in use judges it with the selected Runtime (`docs/compatibility.md`): it fails for a version known not to work, with the list's advice; a version the list calls untested, or does not name, cannot be told.

- **Severity:** warning
- **When it fails:** The installed application's version is known not to work with the selected Runtime.
- **What to do:** Follow the advice in the finding: update ya-line, select the Runtime ya-line recommends, or wait for a fix.

## `environment/desktop-entry`

The menu entry ya-line made, and the file that starts the application on login while that is on: each runs an AppImage that is there (`docs/desktop.md`). Skipped while ya-line made neither.

- **Severity:** warning
- **When it fails:** The menu entry, or the file that starts the application on login, runs an AppImage that is no longer there.
- **What to do:** Start ya-line once from the AppImage where it is now: it points the menu entry and start on login there.

## `environment/locale`

The locale the application runs in (`environment.<name>.locale`, `docs/session.md`): system, the one ya-line was started in, or a locale the Host's C library has, that ya-line compiled into its data folder, or that it can compile there with `localedef` as the application starts next. It fails when the Host lacks the locale and `localedef`, the locale's source or the UTF-8 character map, naming the packages that give them; the application then runs in the locale ya-line was started in.

- **Severity:** warning
- **When it fails:** The application cannot run in the locale its settings name: the Host lacks the locale and ya-line cannot compile it, so the application runs in the locale ya-line was started in.
- **What to do:** Install the packages shown, with which ya-line compiles the locale into its data folder as the application starts next, or have the system provide the locale; or choose another one in the General settings or with `ya-line config set environment.default.locale`.

| Debian and Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|
| `locales` | `glibc-locale-source` | `glibc` | `glibc-i18ndata` |
| `libc-bin` | `glibc-common` | `glibc` | `glibc-locale-base` |

## `environment/compatibility-list`

The Compatibility list in use: where it comes from, when it was published and how many days ago, and whether ya-line fetches it. It fails when the last fetch, with fetching on, received no list or one that cannot be used.

- **Severity:** info
- **When it fails:** The Compatibility list could not be brought up to date.
- **What to do:** Check the network connection and any proxy settings; when the finding says the list is in a newer format, update ya-line. Meanwhile ya-line goes by the list it has.
