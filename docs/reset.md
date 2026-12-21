# Reset levels

A broken setup is fixed at the cost it deserves. Each level is a command and a button in
the Launcher window's Maintenance tab, and each says, before it does anything, what it keeps and
what it removes.

```bash
ya-line reset repair
ya-line reset reinstall
ya-line reset wipe
ya-line reset wipe --settings
```

| Level | Keeps | Removes |
|---|---|---|
| `repair` | everything but what a plug-in download that did not finish left | that alone, after a copy of the settings file it changes is kept; it applies every Provisioning step again, whatever its check says |
| `reinstall` | the application's data, the settings, the Runtimes, the other downloads, the logs and the window's data | the application's program files and the kept installer; it installs the application again with the installer downloaded anew |
| `wipe` | the settings | everything else ya-line put on the machine |
| `wipe --settings` | nothing | everything ya-line put on the machine |

Each level prints a `reset` record first, with the level and what it keeps (`keeps`) and removes
(`removes`), and a second one, `state=done`, when it is done (`docs/records.md`). They name these
parts:

| Name | What it is |
|---|---|
| `environments` | the Environments, each with its Prefix, fonts and caches, and the files the application saved in the Prefix's own personal folders, the `(kept)` ones included |
| `application` | the application's program files and the record of its install |
| `app-data` | the application's data folders (`files.data` of its App profile): its user's login and history, all but `stale-plugins` |
| `stale-plugins` | in the application's data, what a download of a plug-in the application fetches by itself left when it did not finish: the plug-in's record in its settings file, and its folders that hold no file (`plugins` of its App profile) |
| `installer` | the installer kept since the install |
| `downloads` | the other files ya-line downloaded and keeps: a Runtime's archive, the compatibility list, the release file of the last look for a newer ya-line, and what an update of ya-line that did not finish left beside the AppImage |
| `runtimes` | the Managed runtimes |
| `ya-line-files` | ya-line's own files in its data folder: its copy of itself, the link handler, where the AppImage is, LINE's signing certificate, the locales it compiled, the Runtime update it last told of |
| `settings` | the configuration file |
| `logs` | ya-line's logs, the session logs among them |
| `runtime-files` | the Supervisors' sockets and locks |
| `window` | the Launcher window's own data and cache |
| `desktop` | the menu entry, the hidden entries that name the application's other windows and the Launcher window's, the icon and the file that starts the application on login (`docs/desktop.md`) |

## While the application runs

A level refuses while the application runs (`reset/application-runs`); with `--stop` it stops it
first, as `ya-line stop` does, and the Maintenance tab offers the same. What Wine keeps of a Session
for some seconds after the application has ended is waited for. A level then works holding
each Environment's Provisioning lock: it waits for an install or another reset that runs, and the
application does not start while it works (`session/environment-busy`). In the Launcher window,
while a reset runs, the other levels, the main view's and the guide's actions and the Runtime's
changes wait, and say why; a reset goes on and is shown when the Settings are closed and opened
again.

Repair and Reinstall install, so before the first-run notice is acknowledged they print it and stop
with `notice/unacknowledged`, as every Provisioning does; `--acknowledge` records the acknowledgement
and goes on (`docs/notice.md`). A Wipe installs nothing and needs none; with `--settings` it removes
the acknowledgement, and the notice comes back.

## Repair

Provisioning, with every step applied, whatever its check says, then checked as always
(`docs/provisioning.md`). Each step does in full what it would do for an Environment it had never
made ready, beyond what its check looks at:

- The Runtime: a Managed runtime is compared, file by file, with the record ya-line made of it when
  it installed it (`ya-line-runtime.files`, `docs/runtime.md`), and installed again when anything
  differs, or when there is no record, as for a Runtime an older ya-line installed; one no list
  names cannot be installed again, and Repair says so when it differs. The System runtime and a Wine
  at a path are not ya-line's to install: Repair uses them as they are when they answer.
- The Prefix: Wine brings it up to the Runtime again (`wineboot --init --update`, with an empty
  home, as when it was made), which puts back Wine's own programs and libraries in it, and every
  value the step sets is set again.
- The graphics driver, the fonts, the input style, the scale, the link handler and the Shared
  folders: each sets again what it sets, or, where it compares first, what differs; their checks
  look at all of what they make, so nothing of it is left that they would not see.
- The application: its installer runs again over it. It is the installer kept since the install
  while the application is still the version it installed, as the record of the install says;
  an application that has updated itself since, as LINE does, gets the installer the server serves
  now, so that its program files are not taken back to an older version.
- LINE's step: the Runtime is signed when it is not, and the certificate is trusted in the Prefix
  again.

Nothing else is removed. Before the steps, with the application stopped, Repair clears what a
plug-in download that did not finish left. LINE downloads its call and media plug-ins by
itself, a while after its first start, and records the version it last ran of each in its settings
file (`LINE.ini`); a download that did not finish leaves the version recorded with a folder that
holds no file, LINE then never fetches that plug-in again, and a call ends in "Unable to download
plug in". For each recorded version whose folder is not there or holds no file, Repair keeps a copy
of the settings file as it was in the Environment's `backups` folder
(`backups/LINE.ini.<time>`), removes the record from it, every other byte as it was, and removes the
version's folder and the plug-in's when they hold no file. LINE 26.7.0.4043 fetched its plug-ins
again at its next start once the same was done by hand; after a Repair it was not yet seen. A plug-in with a file in its folder is left as it is, and so is the rest of
the application's data. Each plug-in cleared is said in a `reset` record with `plugin`,
`state=cleared` and `backup`, the copy's path (`docs/records.md`). The App profile says where the
plug-ins and their records are (`plugins`, `docs/app-profile.md`); an application without plug-ins
has nothing cleared. A copy stays until a Wipe removes the Environment.

## Reinstall

First the installer is downloaded anew, as the server serves it now, after the settings have been
read: offline, or with settings that cannot be read, Reinstall stops before it has removed
anything. Then the record of the install and the application's program folders, as its App profile
names them (`files.program`), are removed, and Provisioning installs the application again. A
program folder is removed only when it lies inside the Prefix's drive `C:`, followed through any
link, and holds none of the data folders; Reinstall refuses otherwise (`reset/failed`). Its data
folders (`files.data`) are not touched. A profile whose data folder lies in a program folder, or a
program folder in a data folder, is refused (`docs/app-profile.md`). The record goes first, so that
a Reinstall cut short leaves an application that the next Provisioning installs again.

With the Stand-in, a Bench test shows the data folder byte for byte the same after a Reinstall.
LINE keeps its user logged in through it, as its data folder holds the login: after a Reinstall
of the test account's Environment, LINE 26.7.0.4043 started logged in (2026-12-18, `line.toml`).

## Wipe

Everything ya-line put on the machine goes, in this order: the folders in `/tmp` in which Wine kept
the Prefixes' servers, and a Prefix an interrupted install was making, once the programs that still
run in it have been ended; the menu entry, the hidden entries and the file that starts the
application on login, from the desktop's folders, with each of those folders ya-line made for them
that is empty then (`docs/desktop.md`); the Environments, the Managed runtimes, what an update of
ya-line that did not finish left beside the AppImage (Wipe waits for one that runs), the rest of
ya-line's data folder, its icon among it, its cache and its logs, its runtime folder, the Launcher
window's own data and cache beside ya-line's, with `YA_LINE_ROOT` the root's `desktop` folder, and,
with `--settings`, the configuration. Links among them, such as the Shared folders', are removed,
never what they lead to. Each place is renamed aside before it is removed, so that a Wipe cut short
leaves nothing under ya-line's names that claims to be ready, and the next Wipe removes what was set
aside, the settings' too; the next install continues from what is left. A place that cannot be
removed stops the Wipe with `reset/failed`, naming the place, not its path.

A personal folder of the Prefix's own, one that is not shared or that the Host has none for, goes
with the files the application saved in it, and so does one set aside when it became shared, such as
`Downloads (kept)` (`docs/folders.md`); the window's dialog says so. What the application saved in
the Shared folders stays.

Wipe removes nothing, stops no application, and says why (`reset/failed`), when what it would remove
might not be ya-line's:

- With `YA_LINE_ROOT`, the folder it names, or one of ya-line's folders in it, holds names ya-line
  does not make there: a root shared with other files.
- One of ya-line's places, an Environment or the Runtimes is a link to another place, as when it was
  moved to another disk: Wipe would remove the link and leave what it leads to. Move it back, or
  remove it and the link, then wipe again.
- The settings share a folder with a place Wipe removes, as when `XDG_CONFIG_HOME` and
  `XDG_DATA_HOME` are one folder, and the settings are to be kept.

What Wipe leaves:

- The AppImage, and the one before it that an update kept beside it (`.NAME.prev`,
  `docs/update.md`), to delete by hand.
- The XDG base folders (`~/.config`, `~/.local/share`, `~/.local/state`, `~/.cache`) and `~/.local`,
  which a desktop makes and other programs share, even when ya-line was the first to make one; a
  Fresh-install run checks that each is empty when it was not there before.
- With `YA_LINE_ROOT`, the Launcher window's own data, which the window keeps where the XDG base
  folders put it, whatever `YA_LINE_ROOT` says.
- dconf's file of the session in the runtime folder (`dconf/user`), which the desktop's settings
  store makes the first time a program reads the desktop's settings, as the window's start reads the
  colour scheme (`docs/appimage.md`): it is the desktop's, and goes when the session ends.
- The System runtime, or a Wine at a path, is not ya-line's: the signatures LINE's step put in its
  libraries stay.

A ya-line command run while Wipe runs, such as a start from a terminal, may make its own places
again. An install waits for the Wipe and then starts from nothing: when the settings went, with the
first-run notice (`docs/notice.md`).
