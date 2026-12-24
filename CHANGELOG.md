# Changelog

The changes to ya-line a user can see, newest first. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## 1.1.2 - 2026-12-24

A fix for sway.

### Fixed

- On sway, a drop-down list or a menu of LINE's that opened again showed in a black frame, as the
  list of sounds in its notification settings did, where Xwayland is 24.1 or older and draws with
  the GPU.

## 1.1.1 - 2026-12-24

Fixes throughout: stopping and starting LINE, the tray, notifications, sway and i3, and ya-line's
own window.

### Security

- A Java program sent under a harmless name, such as `photos.zip`, could run on your computer when
  you opened it from LINE, on a desktop that xdg-open does not know, such as sway, where it goes by
  what a file holds. ya-line now looks at that first, and opens no program, whatever its name.
- The address of your proxy, and a user name and password in the address of a download mirror,
  went into the log and the Diagnostic report when a download got no answer.

### Changed

- An install takes less time, and so does stopping LINE: ya-line waited some seconds, after each
  step of an install and at the end of a stop, for Wine to end by itself.

### Fixed

- Stopping LINE, and bringing its Wine prefix up to date after a change of the Runtime, also
  started the programs that are set to start with Windows, LINE among them if you had set it so. A
  stop then took half a minute.
- An update of the Wine prefix that failed or was cut short passed for a finished one at the next
  start. ya-line now updates it again until it is done.
- LINE started again within seconds of its end could fail to start, as ya-line asked the LINE that
  had gone to show its window.
- A Shared folder on a server that does not answer kept LINE from starting. A start now waits thirty
  seconds for it, then goes on without it until the next start, and the settings and Doctor say that
  it gives no answer.
- A display or a session bus that takes a connection and never answers held ya-line up without end,
  `ya-line stop` too, and a stop gave up where ya-line's own background process hung. A stop now
  ends LINE all the same.
- Every `ya-line status` left a connection open while LINE's state stayed the same; after many of
  them, ya-line's background process took LINE for ended, and ended itself.
- LINE could not be installed where the path of ya-line's data folder holds an emoji or a rare
  character.
- What an interrupted install left counted as used disk space, so that a computer just short of
  space for that alone could not install again.
- On Xfce, LINE hidden in its tray could not be shown again from ya-line's window, the application
  menu, a notification or `ya-line show`.
- One processor was busy all the time while GNOME's screen was locked, and on i3 after i3 was
  restarted.
- LINE's tray icon could vanish from a panel that had just started, on a busy computer.
- After one desktop notification that failed, LINE's popups showed until LINE was started again,
  and popups LINE had closed long before came back and stayed on the screen.
- On a Wayland desktop, a popup that came where the pointer had last left a window of LINE's was
  neither hidden nor told of in a notification.
- On sway, a popup could take the keyboard from the Wayland window you were typing into, until the
  popup closed.
- At a display scale above 100 percent, the shadow around LINE's photo viewer, around the popup of a
  call coming in and around the login screen's dialogs stayed above your other windows and caught
  their clicks; from 200 percent, so did the shadows of all of LINE's windows. At any scale, so did
  the shadow around a message of the photo viewer's own, such as that a video cannot be played.
- On sway and i3, on a busy computer, the window of a LINE call could be tiled where it should
  float, and LINE's main window could stay in full screen after it was shown again or a dialog
  closed.
- "Open folder" for a file with a comma in its name, such as `1,000.xlsx`, showed another folder.
- The Files tab cut the sentence that says why there is no drive for a Shared folder, and what to do
  about it, at the end of the line.
- An update of ya-line that did not finish made the update to a later release fail with a checksum
  mismatch, and two updates, or two downloads of a font, at once made each other fail.
- A newer Compatibility list that gave the Runtime in use another archive had the next start
  download that and use it, without asking you.
- A Wipe left behind what an unfinished update of ya-line had downloaded, up to a whole AppImage,
  and the programs of an install that was interrupted.
- A Reinstall whose download failed had removed the installer ya-line keeps for a repair offline.
- In ya-line's window, the Enter that accepts the text of a Chinese or Japanese input method also
  acted in the field: a folder was shared, a command saved or a Wine chosen before its name was
  whole.
- Closing the settings hid the progress of a font's download or of an update of ya-line, and why it
  failed, and the settings then offered to start it once more.
- The settings went on showing what held before another Runtime was chosen or LINE was wiped, and
  the note that a change waits for a restart could go although LINE had not read the change yet.
- The notice of a Runtime update also showed why another change of the Runtime had failed.
- "Try again" in ya-line's window could be pressed while a Repair, a Reinstall or a Wipe was under
  way.
- Before a Wipe, ya-line's window did not say that files LINE saved in folders of its own go too,
  and after one it said that everything was removed though it had kept your settings.
- A screen reader was not told the state of a step or a check.
- In Traditional Chinese and Japanese, the choice of the AppImage an update downloads named the
  Runtime in English.

## 1.1.0 - 2026-12-22

LINE's capture tool on sway, with the Runtime `ya-line5`, and a word from ya-line when the
Compatibility list recommends another Runtime.

### Added

- When the Compatibility list recommends another Runtime, the main view now says so, naming it with
  its revision, such as `Wine 11.21 (ya-line5)`, and updates to it with one button. The Runtime
  settings name the revision too.
- ya-line tells you once in a desktop notification when the Compatibility list recommends another
  Runtime, even when its window is not open; clicking the notification opens the window.

### Fixed

- On sway, LINE's capture tool showed black while you chose a part of the screen, and sent black:
  sway shows LINE's capture window, which covers the screen, alone, with black beneath it. The
  recommended Runtime's fifth revision, `ya-line5`, shows that window over your other windows, so
  you choose over your screen, and takes the picture before it shows, so the capture holds your
  screen. The Runtime settings offer it as an update.
- Where the screens do not begin at the top-left corner of the desktop, as sway places a screen
  wherever its configuration says, LINE's capture sent the part you chose stretched and out of
  place. `ya-line5` copies the part where it is.
- After LINE's capture, a small box could stay in the middle of the screen on sway: one of the
  thin windows that draw the shadow of LINE's window, which Wine had handed to sway as it moved
  the activation to it. With `ya-line5`, such a window stays where LINE put it, hidden.
- A Runtime installed by an earlier build of ya-line under the same name, with other files than
  this build's, was kept as it was: a `ya-line4` installed before 1.0.0 lacked the fixes for the
  file chooser, dropped and pasted files, the work area and the capture, while ya-line said it had
  them. The next start now installs it again with this build's files, which downloads it once
  more with the AppImage that does not carry it; until then ya-line says it cannot tell which
  fixes it has.
- A Runtime update between revisions of the same Wine, such as from `ya-line4` to `ya-line5`,
  made the next start bring the Wine prefix up to date again, which takes time and was not
  needed: ya-line gave a Runtime's files the time it unpacked them, and Wine tells one Wine from
  another by that time. ya-line now keeps the times the Runtime's archive gives them; a change
  from a Runtime an earlier build unpacked still brings the prefix up once.

## 1.0.1 - 2026-12-21

Fixes for GNOME, as Ubuntu 22.04 runs it.

### Fixed

- On GNOME, a message that arrived while LINE was in its tray showed LINE's window black over the
  screen, always on top, until the tray icon was double-clicked, and LINE lacked its window buttons
  after: GNOME showed the window LINE shows minimized for a message. ya-line now hides it within a
  moment, as it does on sway and i3, and LINE stays in its tray. A window minimized from its own
  button, or shown again from the dock, is left as it is, on every desktop.
- On GNOME, with Native notifications on, GNOME's own '"LINE" is ready' banner came first and held
  ya-line's notification back until LINE was focused. ya-line now takes back the attention LINE asks
  for there, so the banner goes and the notification shows.
- GNOME named the Launcher window `Ya-line-launcher`, and LINE's media viewer and call windows by
  their program files: hidden entries in the application menu's folder now give them ya-line's and
  LINE's names, with ya-line's icon.
- The Runtime settings named both Runtimes kept after an update `Wine 11.21`: each now says the
  revision of ya-line's fixes it carries, as `Wine 11.21 (ya-line4)`.

## 1.0.0 - 2026-12-20

The first release.

### Added

- One AppImage for x86_64, in two variants: one that downloads the Runtime when it installs, and a
  full one that carries it, for a slow or metered connection.
- The Launcher window, in English, Traditional Chinese and Japanese: an installation guide that
  shows what ya-line found and installs LINE with Next alone, a main view that starts, shows and
  stops LINE, and settings in eight tabs that fill the window and follow its size. A setting
  changed while LINE runs that it reads only at a start says so, and the window offers to restart
  LINE (`ya-line restart`).
- The first-run notice, which says what ya-line is and that installing LINE means accepting LY
  Corporation's terms of use, acknowledged once before anything is installed.
- A Runtime ya-line manages: its own build of Wine, with the fixes LINE needs for calls, emoji in
  colour and video messages, for clicks on a desktop whose screens do not begin at its top-left
  corner, for windows a tiling window manager tiles, for a window maximized after a panel or a dock
  changed, and for LINE's capture tool, which sees the screen on a Wayland desktop too, through the
  desktop's screenshot portal, and whose region and buttons lie under the pointer. It moves to a
  newer one only when the user agrees, and goes back without a download. The system's Wine, or a
  Wine at a path, can be selected instead.
- The Compatibility list, fetched once a day with a request that identifies nobody, which warns
  when the installed LINE is known not to work and says what to do.
- Updates of ya-line itself: it looks on the project's release page for a newer release once a day
  and when the window opens while LINE does not run, with a request that identifies nobody, and
  never offers a release candidate. Update, when the user chooses it, downloads the new release's
  AppImage of the same kind (or the kind the settings name), checks its two signatures (Ed25519 and
  ML-DSA-65, both required), its checksum and that it starts, and puts it in place of the AppImage
  ya-line runs from; what runs keeps running.
- LINE's tray icon in the desktop's tray, or, through the Tray bridge, in a panel that shows only
  StatusNotifierItems.
- Desktop notifications, in place of LINE's own popups or beside them, which say only that
  something arrived.
- Links, files and folders LINE opens, opened with the desktop's applications; LINE's personal
  folders shared with the user's own; files dragged from the file manager into a chat, or copied
  there and pasted, from any folder; the desktop's own file chooser for the application's file
  dialogs, where the desktop has one (`folders.dialogs`).
- Chinese, Japanese and Korean input with fcitx5 or ibus; fonts for Chinese, Japanese, Korean, Thai
  and emoji, downloaded when the computer has none; the display scale, guessed from the desktop.
- LINE in the application menu, and, when the user asks, started hidden on login.
- On sway and i3, rules that bring LINE's windows into view and keep its popups from taking the
  keyboard; on every desktop, LINE's shadow frames hidden, and in their place thin zones inside the
  edges of LINE's windows to resize them from, where the window manager draws them no frame, a
  setting for each side, the top off at first.
- Doctor, which checks the computer and the installation, and names the command that installs what
  is missing.
- The Diagnostic report, with the home folder's path, the user name and the computer's name taken
  out, which ya-line sends nowhere.
- Repair, Reinstall and Wipe.
- The `ya-line` command, for everything the Launcher window does.
- Beside each release's AppImages, the source of every component they carry, the LGPL's ones
  among them: `ya-line-sources.tar`.
