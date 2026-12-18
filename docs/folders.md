# Shared folders

A user finds the files the application saves in their own Downloads folder and attaches files from
their own Documents and Pictures, while the rest of their home does not show in the application's
dialogs (ticket 25). Which of the Host's folders the application sees is the user's choice: these
are the Shared folders. They keep things tidy; they are not a security boundary.

## What the Prefix holds

The `folders` Provisioning step (`docs/provisioning.md`), before every start, makes the Prefix as
the settings say:

- **No drive exposes the Host's root.** Making a Prefix, Wine gives drive Z: the Host's whole
  filesystem, `/`; the step removes every drive whose link leads there. A program yal runs in the
  Prefix is given its files on drive C: for that reason (`docs/provisioning.md`). Wine's shell also lists `/`
  among the places of its file dialogs, through a namespace key of its own, once for 64-bit
  programs and once for 32-bit ones, as LINE's installer is
  (`HKLM\Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\Namespace\{9D20AAE8-0625-44B0-9CA7-71889C2254D9}`,
  and the same under `Software\Wow6432Node`); the step removes both. Wine brings them back when it
  updates the Prefix for another Wine version: the `prefix` step does that update first, at the
  start on another Runtime, and the engine then checks this step again, which removes them before
  the Session starts (ticket 29).
- **Windows' personal folders**, Desktop, Documents, Downloads, Pictures and Videos of the Prefix's
  Windows user, are links to the Host's user directories of the same purpose while they are shared,
  as the Host's own user-directory settings locate them: `user-dirs.dirs` in `XDG_CONFIG_HOME`,
  read as GLib reads it, so that a Desktop it does not name is `$HOME/Desktop`. A folder not
  shared, a directory those settings do not name (or name as the home directory, which is how they
  switch one off), and a directory that is not there, are folders of the Prefix's own. Making a
  Prefix, Wine itself links these folders to the Host's; yal makes them inside the Prefix first
  (`docs/provisioning.md`) and then links those the settings share.
- **Further folders** the user shares appear as drives, each by the letter the setting names, D: to
  Y:. yal records the letters it makes (`<environment>/shared-drives`), before it makes them, and
  removes only those when they are no longer shared: Wine makes drives of its own, for removable
  media, and a shared folder neither replaces nor removes one; it is not shared under that letter,
  and Doctor says so.

Two kinds of Host folder are never shared: the Host's root, `/`, whatever path leads there, which
the step keeps out of the Prefix (a drive of it would be removed as soon as it was made), and a
folder inside the Prefix itself, where a link would lead to itself. A setting of `/` is refused; a
path that leads to the root, or into the Prefix, gives a folder of the Prefix's own or no drive,
and Doctor says why. A Prefix whose user folder is itself a link, as one made by hand around a home
directory may be, is left as it is.

The links are made again from the settings and the Host's user directories as they are at every
start, so a Prefix that moves to another account, or a user directory that moves, is followed; no
link into one particular home is kept.

Nothing in a Host folder is ever removed. Unsharing removes the link, never what it leads to. A
folder of the Prefix's own that is to become a link is removed when it holds nothing but empty
folders (Wine makes `Pictures/Screenshots` with a Prefix); one that holds files is renamed to
`Downloads (kept)` (or `(kept 2)` and on) rather than emptied, and `yal folders`, Doctor and the
Files tab name it.

**Installers.** The application's installer runs with personal folders of the Prefix's own: the step that installs makes each linked one a new, empty folder for the time the installer
runs, then removes the shortcuts (`.lnk` files) it left there, sets aside anything else, and links
it again. An installer writes a desktop shortcut, as LINE's does, which on the Host's desktop would
be of no use to anyone. What the application itself writes while it runs goes where the links lead
(`docs/known-issues.md`).

## The settings

| Setting | Values | Default |
|---|---|---|
| `folders.desktop`, `folders.documents`, `folders.downloads`, `folders.pictures`, `folders.videos` | `true`, shared; `false`, a folder of the Prefix's own | `true` |
| `folders.drive.d` to `folders.drive.y` | the absolute path of a Host folder other than its root, which the application sees as that drive | none |
| `folders.open_with` | how a folder the application opens shows: `native`, in the Host's file manager when it is a shared folder; `wine`, in Wine's own file browser; `command`, by `folders.open_command` when it is a shared folder (`docs/handoff.md`) | `native` |
| `folders.open_command` | the command for `command`: a program and its arguments, split as a shell splits them and run without one, `%f` the item to select (the folder when there is none), `%d` the folder, `%%` a percent sign; with neither `%f` nor `%d` the folder comes last | none |

`yal folders share /home/me/Projects` shares a folder as a drive, under the first letter from D to
Y that no setting and no drive of the default Environment's Prefix takes; a folder shared already
keeps its letter, and `folders/no-free-letter` says when every letter is taken. `yal config set
folders.drive.e /home/me/Projects` names the letter itself, and `yal config unset folders.drive.e`
stops sharing it. Other names than one letter from d to y are no setting (`config/unknown-key`). A
change of what is shared reaches a running application when it restarts; `folders.open_with` and
`folders.open_command` reach it at the next folder it opens. The Launcher window's Files tab holds
the same (`docs/launcher.md`).

## Looking at it

`yal folders` reports a `folder` record for each (`docs/records.md`): the five personal folders,
shared or not, and the drives, each with the Host folder, whether it is there, why it is not
shared if it is refused, what the Prefix has for it now, and the folders a personal folder's former
contents were set aside in. Doctor's `host/shared-folders` warns of a Shared folder that is not on
the Host, is refused, or whose letter the Prefix gives a drive of its own, and names the folders
something was set aside in, naming each by its place in the Prefix only, never by its path, as
Doctor's report goes into Diagnostic reports; so does the `folders` step's reason. A Session starts
all the same, with a folder of the Prefix's own in its place, or without the drive.

## Not a security boundary

A Windows program can reach any Host path through Wine's own names, `\\?\unix\` followed by the
path: a test opens a file outside the Shared folders that way from the Stand-in, with Z: gone. A
file dropped onto the application from the Host's file manager reaches it the same way, from inside
the Shared folders as from outside them, as Wine turns a dropped file's path into a Windows one
through drives only (`docs/known-issues.md`). The Files tab says so in one sentence.

## What was checked

With the Stand-in on the pinned Runtime in an X11 Bench (`crates/yal/tests/folders.rs`), whose user
has the five user directories, Downloads under a name of its own (`Téléchargements`):

- After Provisioning the Prefix has drive C: alone and neither copy of the `/` key, and the five
  personal folders of its Windows user are links to the Bench user's directories as
  `user-dirs.dirs` names them; the Stand-in lists C: as its only drive, and a file it saves into
  its Downloads folder appears in the Host's Downloads directory.
- The Stand-in's installer, which writes a desktop shortcut, left the Host's desktop empty, and
  nothing was set aside: the folders Wine makes with a Prefix held only empty folders.
- Its file dialog lists Desktop, My Computer, C:, the folders of the path it opened in and
  Documents among its places, and no `/` and no Z:; a shared drive appears there too. Downloads,
  Pictures and Videos are inside the user's folder, not places. A path on Z: and one by Wine's
  `\\?\unix\` names are refused by the dialog; a Z: path does not open, and a `\\?\unix\` one opens
  when the program itself asks for it.
- Files dragged onto the Stand-in, from a shared folder and from outside the shared folders, both
  arrive as `\\?\unix\` paths that open (`docs/known-issues.md`).
- Unshared, Downloads becomes a folder of the Prefix's own, and the file in the Host's Downloads
  stays. With a drive D: of the Prefix's own in place, `yal folders share` gives a folder E:, and
  the same again keeps it; it shows as E: with its file and in the dialog; unshared, the drive goes,
  the folder and its file stay, and D: is left as it was.
- `/` is refused as a shared folder; a link to it is taken, shares nothing, and Provisioning
  passes, with Doctor naming "Drive F:" and no path.
- With the Bench user's Videos directory removed, Doctor warns that Videos is not on the Host, and
  a Session starts all the same, with a Videos folder of the Prefix's own.

The sway Bench was not run: what is checked here is the Prefix and Wine's own dialog, which do not
depend on the compositor, and a drag from a Wayland program into Wine's X11 window goes through
XWayland, which a Bench cannot drive yet.
