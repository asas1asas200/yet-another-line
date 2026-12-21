# Links: the Host handoff

A link the user clicks in the application opens in their default browser, and that browser starts
in a normal environment, unaffected by anything ya-line, Wine or the AppImage set for themselves.

Wine opens a link with its `winebrowser`, which starts the first program of its browser list with
the link, in the environment of the Wine process: the Prefix, the Wine and font variables ya-line
sets, the input method's `XMODIFIERS`. A browser started that way would carry them. So:

- The `handoff` Provisioning step (`docs/provisioning.md`) writes ya-line's handler of links,
  `<data>/bin/ya-line-open-url`, a short shell script that runs the Supervisor's copy of ya-line
  (`docs/session.md`) as `ya-line open-url -- LINK`, and makes Wine's browser list, `Browsers` and
  `Mailers` under `HKCU\Software\Wine\WineBrowser`, name the handler alone, quoted, as winebrowser
  reads each entry as a command line. A data directory whose path holds a comma, which separates the
  list's entries, or a quote, or is too long for winebrowser's buffer of 256 characters, cannot be
  named there: the step then leaves Wine's list as it is, links reach `xdg-open` through it in
  Wine's environment, and Doctor says so (`host/opener`).
- Wine registers its browser for `http`, `https`, `ftp` and `mailto` links, and for files of the
  types it opens with it, PDF, HTML and XML among them, which it hands on as `file:` links. Before it
  hands a link on, Wine puts it in its canonical form: spaces and quotes escaped.
- `ya-line open-url` hands the link to the running Supervisor over its socket and does nothing else.
  Without a Supervisor nothing is opened: one started from there would carry Wine's environment.
- The Supervisor opens a link only when it is `http` or `https` (the scheme, without regard to
  case) and holds no whitespace or control character, with the Host's `xdg-open`, in the
  environment ya-line was launched with and nothing added: the clean child environment
  (`docs/session.md`). It does not wait for the opener, so `opened` means handed to it. Any other
  link is refused (`handoff/refused`): mail links too (`docs/known-issues.md`). A `file:` link is a
  file the application opens (below).
- The session log notes each link as `event=handoff scheme=... result=opened|refused|failed`: its
  kind, `http`, `https`, `mailto`, `ftp`, `path` for a path in place of a link, or `other` for any
  scheme ya-line does not know, so that it holds nothing a link chose itself; never the link. A
  `file:` link it notes as a file (below). The handler's command reports a `handoff` record when the
  link was opened.

Doctor checks that `xdg-open` is on the launch environment's `PATH`, or the system's search path
without one, and that Wine's list can name ya-line's handler (`host/opener`, a warning, with
`xdg-utils` as the remedy; `docs/doctor.md`).

A link Wine does not hand its browser list, such as one of a scheme no program is registered for,
never reaches the Host. A ya-line older than this handoff, started after this one, leaves Wine's list
naming the handler, whose `ya-line` it may lack `open-url`: links fail until a newer ya-line
provisions again.

## Folders

A folder the application opens shows in the Host's file manager, as the setting
`folders.open_with` says:

| Value | A folder shared with the Host | Any other folder |
|---|---|---|
| `native` (the default) | the Host's file manager, with the item selected | Wine's own file browser |
| `wine` | Wine's own file browser | Wine's own file browser |
| `command` | the command `folders.open_command` names | Wine's own file browser |

LINE's "Open folder" under a saved file starts Wine's file browser itself: a process whose Windows
command line is `explorer /select, C:\users\user\Downloads\photo.jpg`, the bare name `explorer`
found on the search path, nothing quoted (traced with LINE 26.7.0.4043). Nothing on the way passes
through the registry or the shell's folder verbs, and Wine has no setting that sends a folder to the
Host, so the process itself is where ya-line learns of it, from outside LINE (ADR 0002):

- Wine's explorer registers its window with Wine's desktop as browsing its folder, and a later
  explorer for that folder only brings that window forward and ends; a browser ended after that
  would leave its registration behind, and "Open folder" would do nothing for that folder for the
  rest of the Session. So the Supervisor's watch wakes as soon as a program of the Prefix opens one
  of Wine's explorer images (inotify), as Wine does before it creates the process and again as the
  process maps it, finds the new explorer among the Session's processes and stops it (SIGSTOP), long
  before it registers. It also looks by itself, every two seconds, and four times a second in the
  half minute after an image was opened, for an explorer that starts slowly, and where it cannot
  watch every image. Each process whose program is `explorer` or `explorer.exe`, without regard to
  case, it reads once: its command line as Wine's explorer reads it
  (`programs/explorer/explorer.c`): `/select,` with an item, whose folder is the one to show unless
  `/root,` or `/cd,` named one; a bare path; `/n` and `/e,`. A path is a quoted string or what comes
  before the next option or path, without a trailing backslash; a comma in a name is part of it,
  where Wine's explorer would end the path. Wine's desktop, `explorer.exe /desktop`, which holds the
  tray icons, is left alone.
- The Windows path leads to a Host path through the Prefix's drive links (`dosdevices`), each part
  matched without regard to case, as Wine finds a file, every link followed. A network path, a
  `\\?\` name or a path with `.` or `..` leads nowhere.
- What is handed on must lie in a folder shared with the Host: a personal folder the settings share
  and the Host has, or a folder shared as a drive (`docs/folders.md`); a link out of one leads
  outside it. So a program in the Prefix cannot have the Host show anything else. The item is
  selected in its folder; when the item is gone, its folder is shown; a shared folder itself is
  shown as the folder, so that nothing above it shows; a path that names a file to open rather than
  a folder stays with Wine, whose explorer opens the file with its program in the Prefix. The
  Supervisor looks at the folder, and does all that follows, on a thread of its own, since a shared
  folder may give no answer (`docs/folders.md`) and a file manager the bus starts may take seconds.
- Before it ends Wine's browser, the Supervisor makes sure the Host can show the folder: a file
  manager on the session bus (`org.freedesktop.FileManager1`, running or one the bus starts) or the
  Host's opener for `native`, the command's program for `command`. Otherwise it lets the browser go
  on (SIGCONT), and Wine's browser shows the folder.
- It ends the stopped browser with SIGKILL, as Wine's `TerminateProcess` would, after checking the
  process is still the one it read (its id and start time), then hands the folder on:
  - `native`: `ShowItems` with the item's `file:` URI, or `ShowFolders` with the folder's, each byte
    other than a letter, a digit, `-`, `.`, `_`, `~` and `/` percent-encoded; when no file manager
    is on the bus or it fails, `xdg-open` with the folder, never with a file.
  - `command`: the command split as a shell splits a simple command, quotes and backslashes and
    nothing else, with `%f` standing for the item (the folder when there is none), `%d` for the
    folder and `%%` for a percent sign; with neither `%d` nor `%f` the folder comes last. A command
    that does not split, or has another `%`, is refused by `ya-line config set`.

  Both run in the environment ya-line was launched with and nothing else, as links do, and are not
  waited for.
- The session log notes each folder as `event=open-folder mode=native|wine|command` with
  `result=shown via=file-manager`, `result=opened via=opener|command`, `result=kept` with its
  `reason` (`setting`, `not-shared`, `not-found`, `not-a-folder`, `no-folder`, `unreadable`,
  `no-file-manager`, `no-command`, `bad-command`, `no-program`, `ended`), or `result=failed` with
  what was tried (`opener`, `command`); never a path, a name or what a program said.

The settings are read at each folder, so a change reaches a running application at its next folder.
The arguments of Wine's browser are read back from the process table, where Wine split them at
spaces and took the quotes away: an item whose name holds a run of spaces is not found, and its
folder is shown instead.

## Files

A file the application opens, as LINE opens a received file when it is clicked, opens with the
Host's application for its type, as the setting `files.open_with` says:

| Value | A file in the Prefix or a shared folder, no program | A program, or any other file |
|---|---|---|
| `native` (the default) | the Host's opener, `xdg-open`, with the file's path | nothing |
| `wine` | as Wine opens it: the Windows program its type is registered for, if any; none for a PDF, which Wine hands its browser helper and ya-line's handler refuses | the same |

LINE opens a file with the shell's default verb on its path (traced with LINE 26.7.0.4043). Wine
looks the file's type up under its classes root, which is the machine's classes alone, and for a
type with no program says that no Windows program is configured to open it. So:

- While files open natively, the `handoff` Provisioning step registers each type of a list of what
  people send in a chat (documents, pictures, sound, video, archives:
  `crates/ya-line/src/handoff.rs`, `FILE_TYPES`) that names no class, under
  `HKEY_LOCAL_MACHINE\Software\Classes`, for ya-line's class `ya-line.HostFile`, which opens a
  file with Wine's browser helper, as Wine opens PDF files. The helper turns the file's path into
  a `file:` link to the file as the Host has it and hands it to ya-line's handler (above). A type
  Wine or the user registered a program for keeps it: PDF files already go to the helper, RTF
  files to WordPad. With `wine`, each type that names ya-line's class names none again, its other
  values kept, and the class goes.
- The Supervisor hands the file on only when it is a regular file in the Prefix or in a folder
  shared with the Host, every link followed, and no program: not of a type the Host runs rather
  than shows (`.desktop`, scripts, Windows programs and the like); nor a binary, a Windows program
  or a Java archive by its first bytes, whatever its name, as `xdg-open` goes by what a file holds
  on a desktop it does not know, such as sway, and may run a Java archive named `photos.zip`; nor a
  runnable script. A document with an execute permission, as every file on a Windows partition has,
  opens. It gives the opener the file's path as the Host has it, in the launch environment. All of
  this it does on a thread of its own, and it asks for the shared folders only when the file is not
  in the Prefix, since one of them may give no answer (`docs/folders.md`).
- The session log notes each file as `event=open-file mode=native|wine` with `result=opened`,
  `result=refused` with its `reason` (`setting`, `missing`, `outside`, `program`), or
  `result=failed`; never a path or a name.

The setting reaches the Prefix's types at the next start, when Provisioning runs; the Supervisor
reads it at each file.

## What was verified

Links: `crates/ya-line/tests/handoff.rs`, in an X11 Bench with the Stand-in (passed on 2026-12-21):
a web link in Wine's canonical form reaches the opener once, unchanged and in the launch
environment; ya-line's own leg passes on a link of 32 KiB byte for byte and refuses one with a space
or a line break; mail and ftp links are refused; the session log holds no part of a link; Doctor
passes with an opener and warns without one. From the built AppImage,
`launcher/src-tauri/tests/appimage.rs` holds that the opener gets the link once and in the launch
environment; the release check runs it (`scripts/check-appimage`).

Files: `crates/ya-line/tests/handoff.rs`, in an X11 Bench with the Stand-in (passed on 2026-12-21):
a document in the Prefix opens with the opener, by its path on the Host; a script named as a PDF is
refused; with `wine` nothing reaches the opener; the session log names no file.

Folders: `crates/ya-line/tests/open_folder.rs`, in i3 and sway Benches with the Stand-in starting
Wine's browser as LINE does: `native` selects the item in the Bench's file manager and ends Wine's
browser while Wine's desktop and the tray icon go on, a folder that is not shared stays with Wine,
`wine` leaves Wine's browser, `command` gets the item in the launch environment, and without a file
manager the opener gets the folder; the session log holds no path.
