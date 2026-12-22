# Error codes

Generated from the registry in `crates/ya-line/src/codes.rs` by `ya-line codes --markdown`. Do not edit by hand.

Every failure ya-line reports carries one of these codes. Search for the code to find this page; quote it when you report a problem.

## cli

### `cli/usage`

The command line could not be understood.

**What to do:** Run `ya-line --help` for the commands and their options.

## config

### `config/unknown-key`

There is no setting with that name.

**What to do:** Run `ya-line config get` to list every setting.

### `config/invalid-value`

That value is not allowed for this setting.

**What to do:** Run `ya-line config get` to see the setting and use one of the values the reason names.

### `config/unreadable`

The configuration file could not be read.

**What to do:** Correct the file named in the reason, or move it away to start again from the defaults.

### `config/unwritable`

The configuration file could not be written.

**What to do:** Check that the directory named in the reason is writable and the disk is not full.

### `config/newer-schema`

The configuration file was written by a newer ya-line.

**What to do:** Use that newer ya-line, or move the file away to start again from the defaults.

## paths

### `paths/no-home`

ya-line cannot tell where your home directory is.

**What to do:** Set HOME, or set YA_LINE_ROOT to a directory ya-line may use.

### `paths/relative-root`

YA_LINE_ROOT is set to a relative path.

**What to do:** Set YA_LINE_ROOT to an absolute path, or unset it.

## download

### `download/cache-failed`

A download could not be kept in the cache directory.

**What to do:** Check that the disk is not full and the cache directory is writable, then try again.

## runtime

### `runtime/bad-manifest`

The list of Runtimes ya-line can install could not be read.

**What to do:** If YA_LINE_RUNTIME_MANIFEST is set, correct the file it names or unset it; otherwise report it.

### `runtime/download-failed`

The Runtime could not be downloaded.

**What to do:** Check the network connection and any proxy settings, then try again; the download resumes where it stopped.

### `runtime/checksum-mismatch`

The downloaded Runtime is not the one ya-line expects, so it was discarded.

**What to do:** Try again. If it happens again, something between you and the server changes the file: report it.

### `runtime/unsafe-archive`

The Runtime's archive holds something ya-line does not unpack, such as a file or link that reaches outside the Runtime's directory, so nothing was installed.

**What to do:** Report it; do not use this archive.

### `runtime/unpack-failed`

The Runtime could not be unpacked.

**What to do:** Check that the disk is not full and the data directory is writable, then try again.

### `runtime/overlay-missing`

The files ya-line puts over this Runtime are not there.

**What to do:** Install the Runtime from the AppImage, which carries them, or select a Runtime of your own.

### `runtime/overlay-mismatch`

A file ya-line puts over this Runtime is not the one this version names.

**What to do:** Download the AppImage again: the file it carries is damaged or from another version.

### `runtime/not-found`

There is no such Runtime.

**What to do:** Run `ya-line runtime list` to see the Runtimes you can select.

### `runtime/not-runnable`

That Runtime does not run on this system.

**What to do:** Select another Runtime. A Wine you selected by path may not be a working Wine; a downloaded one may need a library this system lacks.

### `runtime/no-previous`

There is no Runtime to go back to: ya-line keeps the one from before an update only once an update was made.

**What to do:** Select another Runtime in the Runtime settings or with `ya-line runtime use`.

### `runtime/unwritable`

The record of the Runtimes ya-line keeps could not be written.

**What to do:** Check that the disk is not full and the data directory is writable, then try again.

## application

### `application/download-failed`

The application's installer could not be downloaded.

**What to do:** Check the network connection and any proxy settings, then try again.

### `application/redirect-refused`

The installer's server sent ya-line to a host the App profile does not allow, so nothing was downloaded.

**What to do:** Try again later. If it happens again, report it with the host the reason names.

## provision

### `provision/environment-unwritable`

The Environment's directory could not be written.

**What to do:** Check that the disk is not full and the data directory is writable, then try again.

### `provision/prefix-busy`

Programs still run in the Environment, so it could not be changed.

**What to do:** Quit the application, wait a moment, then try again.

### `provision/prefix-failed`

The Environment's Prefix could not be created, or could not be updated for the Runtime.

**What to do:** Check that the disk is not full and that `ya-line runtime list` shows the Runtime as ready, then try again.

### `provision/registry-failed`

A setting could not be written to the Environment's registry.

**What to do:** Try again. If it happens again, report it with the reason.

### `provision/install-failed`

The application's installer did not finish successfully.

**What to do:** Try again; the installer is downloaded again. If it happens again, report it with the reason.

### `provision/line-failed`

LINE could not be made ready to run under Wine.

**What to do:** Check that the disk is not full, then run `ya-line provision` again. If it fails again, run Repair (`ya-line reset repair`). The reason says what failed.

### `provision/step-unsatisfied`

A Provisioning step ran, but the Environment is still not as it should be.

**What to do:** Report it with the reason: the step or the App profile needs a fix.

## reset

### `reset/application-runs`

The application runs, so it cannot be reset now.

**What to do:** Stop it first with `ya-line stop`, or let the reset stop it: `ya-line reset LEVEL --stop`, or the button in the Maintenance settings that offers to. If it does not stop, `ya-line status` shows what runs.

### `reset/failed`

Something ya-line keeps could not be removed, so the reset stopped part-way.

**What to do:** Check that the disk is writable and that nothing else uses ya-line's folders, then reset again; an install also continues from what is left.

## notice

### `notice/unacknowledged`

The first-run notice has not been acknowledged yet, so nothing is installed.

**What to do:** Read the notice, printed above, then run the command again with --acknowledge; in the Launcher window, press the notice's button.

### `notice/open-failed`

The terms of use could not be opened.

**What to do:** Open the address the notice gives in your web browser yourself. Installing xdg-utils, which provides xdg-open, and choosing a default web browser lets ya-line open it.

## logs

### `logs/none`

There are no logs yet.

**What to do:** ya-line keeps the logs once the application has been installed or started.

### `logs/open-failed`

The folder of the logs could not be opened.

**What to do:** Install xdg-utils, which provides xdg-open, and choose a file manager in your desktop's settings; the folder is the one `ya-line logs` names.

## session

### `session/no-display`

There is no X display to show the application on.

**What to do:** Start ya-line from your desktop session. On a Wayland desktop, check that XWayland is available.

### `session/start-failed`

The application could not be started.

**What to do:** Try again. If it happens again, report it with the reason.

### `session/environment-busy`

ya-line is changing the Environment, so the application cannot start now.

**What to do:** Wait until the install, Repair or reset that runs has finished, then start the application again.

### `session/no-window`

The application did not show a window in time, so it was stopped.

**What to do:** Try again. On a slow computer, allow it more time with `ya-line config set session.start_timeout SECONDS`.

### `session/exited-early`

The application ended before it showed a window.

**What to do:** Try again. If it happens again, report it with the session log.

### `session/stopped`

The application was stopped before it showed a window.

**What to do:** Start it again when you want it to run.

### `session/not-running`

The application is not running.

**What to do:** Start it with `ya-line start`.

### `session/show-failed`

The application did not show its window.

**What to do:** Try again. If the window still does not come, stop the application with `ya-line stop` and start it again.

### `session/stop-failed`

Some of the application's programs could not be ended.

**What to do:** Run `ya-line stop` again. If programs remain, restart the computer.

### `session/supervisor-failed`

ya-line's Supervisor, which looks after the running application, could not be started or did not answer.

**What to do:** Try again. If it happens again, report it with the reason.

### `session/control-failed`

ya-line could not reach the Supervisor through its control socket.

**What to do:** Check that the directory named in the reason is writable, then try again.

### `session/bad-request`

The Supervisor was sent a request it does not understand.

**What to do:** Send one of the requests the control socket takes: subscribe, start, show, stop or open-url.

## compatibility

### `compatibility/no-address`

This build of ya-line has no address to fetch the Compatibility list from, so it never fetches one.

**What to do:** Use a release of ya-line, which fetches the list from the project; this build goes by the list it carries.

### `compatibility/fetch-off`

Fetching the Compatibility list is switched off.

**What to do:** Switch it on in the General settings or with `ya-line config set compatibility.fetch true`, then try again.

### `compatibility/fetch-failed`

The Compatibility list could not be fetched.

**What to do:** Check the network connection and any proxy settings, then try again; meanwhile ya-line goes by the list it has.

## update

### `update/no-address`

This build of ya-line has no release page to look for newer versions on.

**What to do:** Use a release of ya-line, which looks on the project's release page; this build is updated by hand.

### `update/check-failed`

ya-line could not look for a newer version.

**What to do:** Check the network connection and any proxy settings, then try again.

### `update/unusable`

What the release page gave is not a release this ya-line can trust or use.

**What to do:** Try again later. If it happens again, report it with the reason; meanwhile ya-line stays as it is.

### `update/open-failed`

The release page could not be opened.

**What to do:** Open the page the reason names in your web browser yourself.

### `update/not-an-appimage`

ya-line can replace only the AppImage it runs from, and this ya-line does not run from one.

**What to do:** Run the update from the AppImage, or download the new version from the release page yourself (`ya-line update open-page`).

### `update/unwritable`

The folder the AppImage is in cannot be written, so the AppImage cannot be replaced.

**What to do:** Move the AppImage to a folder of your own, such as ~/Applications, start it from there and update again; or download the new version yourself.

### `update/no-asset`

The new release holds no AppImage of the kind the settings choose.

**What to do:** Choose the other kind in the General settings, or download the new version from the release page yourself.

### `update/download-failed`

The new version could not be downloaded.

**What to do:** Check the network connection and any proxy settings, then try again; the download resumes where it stopped.

### `update/checksum-mismatch`

The downloaded AppImage is not the one the release names, so it was discarded.

**What to do:** Try again. If it happens again, something between you and the server changes the file: report it.

### `update/probe-failed`

The new version did not start on this computer, so it was not put in place.

**What to do:** Report it with the reason; the version you have stays as it is.

### `update/replace-failed`

The AppImage could not be replaced.

**What to do:** Check that the disk is not full and the folder the reason names is writable, then try again; the version you have stays as it is.

### `update/relaunch-failed`

The new version could not be started.

**What to do:** Close ya-line and start it again from the application menu; the new version starts then.

### `update/release-file-failed`

The release file could not be written.

**What to do:** Name private release keys this build trusts, one of each algorithm, and AppImages that can be read, as the reason says.

## handoff

### `handoff/refused`

The link was not opened: only web links (http and https) are handed to your browser.

**What to do:** Open it yourself if you trust it; ya-line hands nothing else to the Host.

### `handoff/failed`

The link could not be handed to your browser.

**What to do:** Install xdg-utils, which provides xdg-open, and set a default web browser in your desktop's settings.

## fonts

### `fonts/no-such-offer`

ya-line offers no font under that name.

**What to do:** Name one of the fonts `ya-line fonts` lists as offered.

### `fonts/download-failed`

The font could not be downloaded.

**What to do:** Check the network connection and any proxy settings, then try again; the download resumes where it stopped.

## folders

### `folders/no-free-letter`

No drive letter is free for another shared folder: every letter from D to Y is taken.

**What to do:** Stop sharing a folder you no longer need in the Files settings or with `ya-line config unset folders.drive.<letter>`, then share this one.

## desktop

### `desktop/unwritable`

The menu entry, its icon or the file that starts the application on login could not be written or removed.

**What to do:** Check that the disk is not full and that your folders for menu entries and for what starts on login (`~/.local/share/applications`, `~/.config/autostart`) are yours and writable, then try again.

## host

### `host/architecture`

This computer's processor is not one ya-line runs on: ya-line needs a 64-bit x86 processor (x86_64).

**What to do:** Use ya-line on a computer with a 64-bit x86 processor.

### `host/c-library`

The system's C library is not glibc 2.35 or newer.

**What to do:** Use a distribution release with glibc 2.35 or newer, such as Ubuntu 22.04, Fedora 36 or later.

### `host/display`

No X display answers, so the application has nowhere to show its windows.

**What to do:** Run ya-line from your desktop session, where `DISPLAY` names the display.

### `host/xwayland`

The desktop runs on Wayland without XWayland, which the application's windows need.

**What to do:** Install XWayland with the command shown, or turn it on in your desktop's settings, then log in again.

### `host/origin-output`

The screens do not begin at the top-left corner of the desktop, and the selected Runtime places the application's windows as if they did: clicks land elsewhere, and some windows can open where you cannot see them.

**What to do:** Select the Runtime ya-line recommends, which places them where the screens are, or arrange your screens in the display settings so that they begin at the top-left corner.

### `host/libraries`

Libraries that Wine needs to run the application are missing.

**What to do:** Install the missing packages with the command shown, then try again.

### `host/optional-libraries`

Some libraries Wine uses for fonts, input, screens, graphics or sound are missing.

**What to do:** Install the missing packages with the command shown for the application to work fully.

### `host/session-bus`

There is no D-Bus session bus, which notifications and the tray use.

**What to do:** Run ya-line from a desktop session that starts a D-Bus session bus.

### `host/notifications`

No notification service runs, so the desktop cannot show notifications.

**What to do:** Use a desktop that shows notifications, or start a notification service such as dunst or mako. Without one, let the application's own popups announce new messages (`notifications.mode` popups).

### `host/tray`

The desktop has no system tray, so the application's icon has nowhere to appear.

**What to do:** Add a system tray to your panel, or switch the Tray bridge on if your panel shows StatusNotifierItems, if you want the icon. Without either, bring the application back with `ya-line show` or the Launcher window.

### `host/input-method`

No input method runs, so text can be typed in the application only as the keyboard's layout gives it.

**What to do:** To type Chinese, Japanese or Korean, start fcitx5 or ibus, or the one the Input settings name (`input.method`); ya-line sets Wine up for it at the next start of the application.

### `host/xim`

The input method's XIM server does not answer, so the application cannot use the input method.

**What to do:** Have the input method serve XIM, which Wine needs: fcitx5 does unless its XIM frontend is turned off, and ibus does when it starts with `--xim`. Then start the application again.

### `host/ibus-xim`

ibus runs without its XIM server, which the application needs to use it.

**What to do:** Start ibus with its XIM server, `ibus-daemon --xim --daemonize --replace`, unless the desktop starts ibus and its XIM server itself; then start the application again.

### `host/opener`

Links the application opens cannot reach your browser the way ya-line hands them on.

**What to do:** Install xdg-utils, which provides xdg-open; where it is installed, keep ya-line's data directory on a path without a comma or a quote.

### `host/media-decoders`

Video messages may not play in the application: the Host's GStreamer, which Wine plays media with, has no decoder for H.264 video or AAC sound.

**What to do:** Install GStreamer's libav plugin (gstreamer1.0-libav on Debian and Ubuntu, gst-libav on Arch Linux; on Fedora and openSUSE it comes from RPM Fusion or Packman), then start the application again.

### `host/media-encoders`

A video you send may go as a file rather than as a video message: the Host's GStreamer, which Wine re-encodes the video with first, lacks an H.264 encoder, an AAC encoder, H.264's parser or the MP4 muxer.

**What to do:** Install GStreamer's ugly and bad plugins and its libav plugin (gstreamer1.0-plugins-ugly, gstreamer1.0-plugins-bad and gstreamer1.0-libav on Debian and Ubuntu, gst-plugins-ugly, gst-plugins-bad and gst-libav on Arch Linux; on Fedora and openSUSE some come from RPM Fusion or Packman), then start the application again.

### `host/shared-folders`

A Shared folder cannot be shared, so the application has a folder of its own in its place, or no drive for it: it is not on the Host, its file system gives no answer, it is the Host's root or inside the Prefix, or the Prefix has a drive of its own by its letter.

**What to do:** Create the folder again, or reconnect the server or disk it is on, or name your user directories with your desktop's settings or `xdg-user-dirs-update`; or share another folder, or the same one under another letter, in the Files settings or with `ya-line folders share`; or stop sharing it there or with `ya-line config set folders.downloads false` (`ya-line config unset folders.drive.d` for a drive). The application sees the change from its next start.

### `host/scale`

ya-line could not tell how large the desktop shows things, so the application draws at 100 percent.

**What to do:** If the application looks too small or too large, choose its scale in the Display settings or with `ya-line config set display.scale 150`.

### `host/fonts`

No font covers a language the application shows, so its text in that language appears as boxes.

**What to do:** Install a font for the language from your distribution's packages (Noto Sans CJK covers Chinese, Japanese and Korean; Noto Sans Thai covers Thai), or download one for the application in the Display settings. If fontconfig gave no answer, install your distribution's fontconfig package first. The application uses the font from its next start.

### `host/disk-space`

There is not enough free disk space to install what the application needs.

**What to do:** Free disk space where ya-line keeps its data, then try again.

## environment

### `environment/runtime`

The selected Runtime is not there or does not answer.

**What to do:** Run `ya-line provision` to install it, or select another Runtime with `ya-line runtime use`.

### `environment/runtime-fixes`

The selected Runtime lacks ya-line's fixes for the application, or ya-line cannot tell whether it has them: without them calls do not start, emoji show in one colour, videos are sent as files, clicks miss when the screens do not begin at the top-left corner of the desktop, and windows grow over the screen once a tiling window manager has tiled them.

**What to do:** Select the Runtime ya-line recommends in the Runtime settings, or with `ya-line runtime use recommended`, and update to it when ya-line offers one.

### `environment/runtime-known`

The selected Runtime is not one the Compatibility list knows, so whether the application works on it cannot be told.

**What to do:** Select the Runtime ya-line recommends, and update to it when it offers one, in the Runtime settings, or with `ya-line runtime use recommended` and `ya-line runtime update`.

### `environment/stamp`

The Environment was not made ready by this build of ya-line with the selected Runtime.

**What to do:** Run `ya-line provision` to make it ready.

### `environment/step`

A Provisioning step is not satisfied.

**What to do:** Run `ya-line provision` to apply it; while the application runs, it is applied when the application starts again.

### `environment/application`

The application is not installed, or its version cannot be read.

**What to do:** Install it with `ya-line provision` or the Install button of the Launcher window.

### `environment/compatibility`

The installed application's version is known not to work with the selected Runtime.

**What to do:** Follow the advice in the finding: update ya-line, select the Runtime ya-line recommends, or wait for a fix.

### `environment/compatibility-list`

The Compatibility list could not be brought up to date.

**What to do:** Check the network connection and any proxy settings; when the finding says the list is in a newer format, update ya-line. Meanwhile ya-line goes by the list it has.

### `environment/desktop-entry`

The menu entry, or the file that starts the application on login, runs an AppImage that is no longer there.

**What to do:** Start ya-line once from the AppImage where it is now: it points the menu entry and start on login there.

### `environment/locale`

The application cannot run in the locale its settings name: the Host lacks the locale and ya-line cannot compile it, so the application runs in the locale ya-line was started in.

**What to do:** Install the packages shown, with which ya-line compiles the locale into its data folder as the application starts next, or have the system provide the locale; or choose another one in the General settings or with `ya-line config set environment.default.locale`.

## internal

### `internal/unexpected`

ya-line met a situation it does not handle.

**What to do:** Report it, with the command you ran and its output.
