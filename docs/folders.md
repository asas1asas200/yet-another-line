# Shared folders

A user finds the files the application saves in their own Downloads folder and attaches files from
their own Documents and Pictures, while the rest of their home does not show in the application's
dialogs. Which of the Host's folders the application sees is the user's choice: these
are the Shared folders. They keep things tidy; they are not a security boundary.

## What the Prefix holds

The `folders` Provisioning step (`docs/provisioning.md`), before every start, makes the Prefix as
the settings say:

- **No drive exposes the Host's root.** Making a Prefix, Wine gives drive Z: the Host's whole
  filesystem, `/`; the step removes every drive whose link leads there. A program ya-line runs in
  the Prefix is given its files on drive C: for that reason (`docs/provisioning.md`). Wine's shell
  also lists `/` among the places of its file dialogs, through a namespace key of its own, once for
  64-bit programs and once for 32-bit ones, as LINE's installer is
  (`HKLM\Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\Namespace\{9D20AAE8-0625-44B0-9CA7-71889C2254D9}`,
  and the same under `Software\Wow6432Node`); the step removes both. Wine brings them back when it
  updates the Prefix for another Wine version: the `prefix` step does that update first, at the
  start on another Runtime, and the engine then checks this step again, which removes them before
  the Session starts.
- **Windows' personal folders**, Desktop, Documents, Downloads, Pictures and Videos of the Prefix's
  Windows user, are links to the Host's user directories of the same purpose while they are shared,
  as the Host's own user-directory settings locate them: `user-dirs.dirs` in `XDG_CONFIG_HOME`,
  read as GLib reads it, so that a Desktop it does not name is `$HOME/Desktop`. A folder not
  shared, a directory those settings do not name (or name as the home directory, which is how they
  switch one off), and a directory that is not there, are folders of the Prefix's own. Making a
  Prefix, Wine itself links these folders to the Host's; ya-line makes them inside the Prefix first
  (`docs/provisioning.md`) and then links those the settings share.
- **Further folders** the user shares appear as drives, each by the letter the setting names, D: to
  Y:. ya-line records the letters it makes (`<environment>/shared-drives`), before it makes them,
  and removes only those when they are no longer shared: Wine makes drives of its own, for removable
  media, and a shared folder neither replaces nor removes one; it is not shared under that letter,
  and Doctor says so.

Two kinds of Host folder are never shared: the Host's root, `/`, whatever path leads there, which
the step keeps out of the Prefix (a drive of it would be removed as soon as it was made), and a
folder inside the Prefix itself, where a link would lead to itself. A setting of `/` is refused; a
path that leads to the root, or into the Prefix, gives a folder of the Prefix's own or no drive,
and Doctor says why. A Prefix whose user folder is itself a link, as one made by hand around a home
directory may be, is left as it is.

A file system on a server that is out of reach may give no answer and hold the program that asks it,
even once that program is killed. So programs of their own ask for the Shared folders on the Host,
all at once and for a limited time, before ya-line itself touches one. A folder that gives no answer
by then counts as one that is not there. A start waits thirty seconds, as Provisioning does whenever
it runs: a folder it takes for one that is not there has a folder of the Prefix's own in its place,
or no drive, until the next start, and a server that sleeps may take that long to wake. All else
waits ten: Doctor, `ya-line folders`, and a file or folder the application opens, which would be
held up each time. No start asks for a folder that is not shared, so unsharing one is enough to be
rid of the wait.

The links are made again from the settings and the Host's user directories as they are at every
start, so a Prefix that moves to another account, or a user directory that moves, is followed; no
link into one particular home is kept.

Nothing in a Host folder is ever removed. Unsharing removes the link, never what it leads to. A
folder of the Prefix's own that is to become a link is removed when it holds nothing but empty
folders (Wine makes `Pictures/Screenshots` with a Prefix); one that holds files is renamed to
`Downloads (kept)` (or `(kept 2)` and on) rather than emptied, and `ya-line folders`, Doctor and the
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
| `files.open_with` | how a file the application opens opens: `native`, with the Host's application for its type when it is in the Prefix or a shared folder and no program; `wine`, as Wine opens it (`docs/handoff.md`) | `native` |
| `folders.dialogs` | whose file dialogs the application shows: `native`, the desktop's own file chooser, through its portal, on a Runtime that has it, and Wine's own where the desktop has none; `wine`, Wine's own | `native` |

`ya-line folders share /home/me/Projects` shares a folder as a drive, under the first letter from D
to Y that no setting and no drive of the default Environment's Prefix takes; a folder shared already
keeps its letter, and `folders/no-free-letter` says when every letter is taken. `ya-line config set
folders.drive.e /home/me/Projects` names the letter itself, and `ya-line config unset
folders.drive.e` stops sharing it. Other names than one letter from d to y are no setting
(`config/unknown-key`). A change of what is shared reaches a running application when it restarts,
and so does `folders.dialogs`; `folders.open_with` and `folders.open_command` reach it at the next
folder it opens. The Launcher window's Files tab holds the same (`docs/launcher.md`).

## The application's file dialogs

On the recommended Runtime, the dialogs LINE opens to choose files to send, a place to save one or a
folder are the desktop's own file chooser, through the desktop's file chooser portal
(`org.freedesktop.portal.FileChooser`): GNOME's, KDE Plasma's, GTK's on Xfce and on sway, each where
the desktop installs it. It shows over LINE's window, in the desktop's language, with its places and
its recent files, and starts in the folder LINE asks for, as the Host names it. LINE's window takes
no input while it shows, as under Windows' own dialog, and is the active window again once it closed.
A file chosen in a shared folder reaches LINE through the profile's link, as
`C:\users\user\Downloads\...`; one elsewhere through a link to its folder from
`C:\windows\temp\dropped`, as dropped files are; a folder chosen elsewhere through a link there that
lasts, as LINE keeps a folder it was given to save in. Where the desktop offers no portal or no file
chooser behind it, as a bare i3 or sway may not, the dialog is Wine's own, as on any other Runtime,
and `folders.dialogs` at `wine` keeps it Wine's own everywhere (`docs/runtime.md`).

## Looking at it

`ya-line folders` reports a `folder` record for each (`docs/records.md`): the five personal folders,
shared or not, and the drives, each with the Host folder, whether it is there and gives an answer,
why it is not shared if it is refused, what the Prefix has for it now, and the folders a personal
folder's former contents were set aside in. Doctor's `host/shared-folders` warns of a Shared folder
that is not on the Host, gives no answer, is refused, or whose letter the Prefix gives a drive of
its own, and names the folders something was set aside in, naming each by its place in the Prefix
only, never by its path, as Doctor's report goes into Diagnostic reports; so does the `folders`
step's reason. A Session starts all the same, with a folder of the Prefix's own in its place, or
without the drive.

## Zone marks

Windows keeps where a downloaded file came from, its zone information, in a hidden part of the
file, and LINE writes it for each file it saves. Wine has no such hidden parts and writes it as a
small file of its own beside the saved one, `NAME:Zone.Identifier`, which would show in the user's
own folders. ya-line deletes these Zone marks while the Supervisor runs, from just
before the application starts until just after it ends (`docs/session.md`).

**What is deleted.** A file whose name is that of a regular file beside it followed by
`:Zone.Identifier`, and which is itself a regular file of at most 1 KiB that begins with
`[ZoneTransfer]` (LINE's hold 27 bytes). Nothing else: not a mark with no file beside it, nor one
beside a folder or a link, nor one that holds anything else or more, nor a link, a folder or
anything else named as one. No link is followed below the folders themselves, a file is looked at
before it is opened, and a file or a folder put in the place of the one looked at is left alone.

**Where.** The folders the application saves into, as the Prefix has them when the Supervisor
starts: Downloads, Desktop, Documents, Pictures and Videos of the Prefix's Windows user, shared or
not, and the drives of the Shared folders, with the folders inside them, the shallowest first, at
most 1,024 in all; never a folder whose name begins with a dot, which Wine shows as hidden and where
programs keep their own files. So "Save as" into a folder deep inside Documents is covered as a
save into Downloads is, as long as that folder is among the 1,024 nearest the top; a mark that
ya-line does not reach stays (`docs/known-issues.md`).

**When.** The Supervisor looks through these folders as it starts, which deletes the marks left
from before; it then watches them, so that a mark goes as soon as it and its file are both
written, whichever comes first; it looks through them again a second after a folder in them comes,
goes or moves, or after the kernel dropped events; and once more as it ends, for what the watch
did not see complete. Folders the kernel does not watch, as at its limit of watches, are looked
through every ten seconds instead.

**The cost**, measured in a release build with a tree of 51,041 folders of five files each, warm in
memory, on a machine busy with a check: looking through the shallowest 1,024 and watching them took
16 ms, and 34 ms for 4,096; a tree of 211 folders took 1 ms in all; a thousand files saved with
their marks into a watched folder were all cleared 13 ms after the first. A watch takes 77 bytes of the kernel's memory that it cannot
reclaim (measured over 51,041 watches), and keeps its folder in memory, which the kernel counts
against its limit of watches for each user, at least 8,192 and more with more memory: 1,024 are
about 80 KiB and a small part of that limit, while a watch of every folder of that tree would take
51,041 of it.

The session log says how many folders are watched and how many marks were deleted, and when, never
a file's name (`docs/session.md`).

## Not a security boundary

A Windows program can reach any Host path through Wine's own names, `\\?\unix\` followed by the
path: a test opens a file outside the Shared folders that way from the Stand-in, with Z: gone. A
file dropped onto the application from the Host's file manager reaches it from inside the Shared
folders as from outside them: Wine turns a dropped file's path into a Windows one through drives
only, and the recommended Runtime names a file no drive reaches through a link to its folder from
`C:\windows\temp\dropped`, as LINE takes no `\\?\unix\` name for a file; on another Runtime it
arrives by that name (`docs/runtime.md`). Files copied in the file manager and pasted
with Ctrl+V arrive the same way, as a drop of them. The Files tab says so in one
sentence.

## What was checked

With the Stand-in on the pinned Runtime in an X11 Bench (`crates/ya-line/tests/folders.rs`), whose
user has the five user directories, Downloads under a name of its own (`Téléchargements`):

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
  when the program itself asks for it. Its item dialog, as Qt opens LINE's, is Wine's own where no
  desktop portal answers.
- With a desktop portal (`tests/file_chooser.rs`): in X11 and sway Benches with the Bench's fake
  portal, the Stand-in's item dialog asks it with the main window as the parent, its title, several
  files, its file types as globs that match whatever the case, the type shown first and the folder
  to start in, the Host's folder Downloads leads to; while it waits the main window takes no input
  and the Stand-in answers; the files chosen, in the shared Downloads, outside the shared folders
  and on drive C:, arrive named on drive C: and open, and the application heard of them while the
  dialog still had them (`OnFileOk`), as Qt keeps them then; cancelled, saved, a folder, a choice
  the application refused once, and `folders.dialogs` at `wine` each do as above. In GNOME's, Xfce's
  and KDE Plasma's own Benches, the desktop's own portal shows its dialog over the main window, the
  path typed into it is the file the Stand-in gets, and the main window is active again after.
- With the test account (2026-12-20): LINE's attach button opened GTK's file chooser on Xfce and on
  sway, over LINE's window; two files chosen there were sent; Save as saved a file into the Host's
  Downloads under the name typed; cancelled, LINE's chat window was the active one again, and on
  sway the keys typed next reached LINE.
- Files dragged onto the Stand-in, from a shared folder and from outside the shared folders, both
  arrive named on drive C:, through `C:\windows\temp\dropped`, and open. Three files copied as a
  file manager copies them, from a shared folder and from two folders outside them, and pasted
  with Ctrl+V into the Stand-in's text field, arrive as one drop of the three, named the same way,
  and the field gets no text; text copied as a text editor copies it pastes as text.
- Unshared, Downloads becomes a folder of the Prefix's own, and the file in the Host's Downloads
  stays. With a drive D: of the Prefix's own in place, `ya-line folders share` gives a folder E:,
  and the same again keeps it; it shows as E: with its file and in the dialog; unshared, the drive
  goes, the folder and its file stay, and D: is left as it was.
- `/` is refused as a shared folder; a link to it is taken, shares nothing, and Provisioning
  passes, with Doctor naming "Drive F:" and no path.
- With the Bench user's Videos directory removed, Doctor warns that Videos is not on the Host, and
  a Session starts all the same, with a Videos folder of the Prefix's own.
- By hand, with a folder of a FUSE file system that answers no request shared as D:, in an X11
  Bench: the start took thirty seconds more and left the drive out; a file of the Prefix's own
  opened at once; a folder the application opened reached the file manager after ten seconds, while
  `ya-line status` answered at once. `ya-line folders` and Doctor ended after ten seconds too, and
  Doctor said that the folder gives no answer. Once it was unshared, neither the start nor Doctor
  waited. Where the file system answered again twenty seconds after the start began, the start took
  twenty seconds more and had the drive.

`tests/folders.rs` does not run in a sway Bench: what it checks is the Prefix and Wine's own dialog,
which do not depend on the compositor, and a drag from a Wayland program into Wine's X11 window goes
through XWayland, which a Bench cannot drive yet.

For Zone marks, the rules and the watch are unit-tested against folders of their own (`zone.rs`),
and the Stand-in, in an X11 Bench with the same five user directories
(`crates/ya-line/tests/zone.rs`), saves files and marks them through CreateFileW, as LINE does:

- Saved into the Prefix outside these folders, the mark is a file of its own beside the saved one,
  holding what the Stand-in wrote, and it stays there.
- Saved into the Host's Downloads, the mark was gone by the time the save had answered, and the
  file stayed; so for "Save as" into a folder two levels inside Documents, and into a folder made
  in Pictures while the Session ran.
- A mark with its file left in Downloads from before the Session was gone as it started; a mark
  whose file came without a write the kernel tells of, linked beside it, stayed until the Session
  ended and was gone then. A mark with no file beside it, and a file with its mark in a hidden
  folder of Documents, stayed.
- The session log held `watching=7`, the five folders and the two inside Documents, and the counts
  of marks deleted as the Session started, as written and as it ended, and no name of a file or a
  folder the test made.
