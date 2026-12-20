# The menu entry and start on login

ya-line puts the application in the desktop's application menu, so that its windows group under one
entry with an icon in a dock or a taskbar, and, when the user asks, starts it hidden when they log
in (`crates/ya-line/src/desktop.rs`). Both are files in the desktop's own folders for the
current user. ya-line never writes outside them and its XDG directories, and needs no elevated
privileges.

## The menu entry

The Provisioning step `desktop`, the last step (`docs/provisioning.md`), writes a desktop entry for
the default Environment: `$XDG_DATA_HOME/applications/ya-line-default.desktop`
(`~/.local/share/applications` unless set). It says:

- `Exec`: the AppImage ya-line was last started from, with `start`. `ya-line start` starts the
  application, installing what it lacks first, and shows the application when it runs already
  (`docs/session.md`), so launching the entry while a Session runs shows it. The path is quoted as
  the Desktop Entry Specification asks, whatever it holds.
- `TryExec`: the AppImage. A desktop leaves out an entry whose AppImage is gone, rather than show one
  that fails.
- `Icon`: ya-line's icon, kept at `$XDG_DATA_HOME/ya-line/desktop/ya-line.png`.
- `StartupWMClass`: the window class of the application's windows, so that a dock or a taskbar
  matches them to the entry. Wine's X11 driver names an X window's class and instance after its
  program's image name in lower case, so this is the first of the App profile's `processes.images`
  in lower case: `line.exe` for LINE, `stand-in.exe` for the Stand-in. Windows of the profile's
  other programs, such as LINE's calls (`linecall.exe`), carry their own class and are not grouped
  under the entry: hidden entries name them (below).
- `StartupNotify=false`: Wine sends no startup notification, and a desktop would show a busy pointer
  until it gave up waiting for one.
- An action, Open ya-line, which runs the AppImage without arguments: the Launcher window.
- `X-YaLine-Environment=default`: ya-line knows its own files by it, never by their name alone. A
  file of the same name without it is not ya-line's, and ya-line changes or removes it only when it
  has to put its own there.

The entry's name is the App profile's, with a comment in English, Japanese and Traditional Chinese
that says it runs through ya-line, an unofficial launcher.

## The hidden entries

Beside the menu entry, the step writes hidden entries (`NoDisplay=true`), which no menu shows: a dock
or a taskbar finds an entry by the window class it names (`StartupWMClass`) and shows its name and
icon for those windows, and without one shows the class itself, as GNOME showed `linemediaplayer.exe`
for LINE's media viewer and `Ya-line-launcher` for the Launcher window.

- One for each of the App profile's programs after the first, named `ya-line-default-<program>.desktop`
  (`ya-line-default-linecall.desktop` for `LineCall.exe`): the application's name and ya-line's
  icon, the program's window class, and what the menu entry runs.
- One for the Launcher window, `ya-line-launcher.desktop`: ya-line's name and icon, the window's
  class, `ya-line-launcher`, which GNOME Shell also looks for as the file's name, and the AppImage
  without arguments, which opens the window.

Each carries `X-YaLine-Environment`, as the menu entry does. One of ya-line's for a program the App
profile no longer has is removed.

There is nothing for an entry to run before ya-line is started from an AppImage, so a ya-line that
never was, such as a development build, writes none, and the step counts as satisfied. Provisioning
runs before every start, so an entry that was removed or changed by hand comes back as it is to be.

## The AppImage moved

Each start of the AppImage notes where its file is (`docs/appimage.md`) and then points the entry,
and the file that starts the application on login, at it, when they name another place. Only the
files that are there are written; none is added, but the hidden entries, which go with the menu
entry.

Doctor's `environment/desktop-entry` check fails while the entry, or the file that starts the
application on login, runs an AppImage that is no longer there, and says to start ya-line once from
the AppImage where it is now. It names neither path, which can hold the user's name, and is
skipped while ya-line made neither file.

## Start on login

The setting `general.start_on_login`, off unless set, and the General tab's switch for it
(`docs/launcher.md`). On, ya-line puts the same entry, with `start --hidden` and no action, in the
desktop's folder of what starts on login: `$XDG_CONFIG_HOME/autostart/ya-line-default.desktop`
(`~/.config/autostart` unless set). Off, it removes it. A change takes effect at once, also while the
application runs; before the application is installed, the file waits for the Provisioning that
installs it. When the file cannot be written or removed, the setting goes back to what it was and the
change fails with `desktop/unwritable`.

`ya-line start --hidden` starts the application as `ya-line start` does, and the Supervisor closes
its main window as soon as the start is answered, as its close button would: an application that
lives in its tray, as LINE does, hides there. It brings no window into view (`docs/session.md`), and
the session log notes `event=hide start=hidden`. An application that runs already is left as it is.
The Launcher window, which the AppImage opens only without arguments, stays closed.

Where the desktop shows no tray (`ya-line status` says `tray=none`), the switch says that the
application is shown from its entry in the application menu, or with Show in the Launcher window.

## Wipe

Wipe removes the entry, the hidden entries and the file that starts the application on login, each
only when it carries `X-YaLine-Environment`, and then each of the two folders that ya-line made for
them and that is
empty now: ya-line notes a folder it makes in `$XDG_DATA_HOME/ya-line/desktop/made` before it makes
it. The icon and the note go with ya-line's data folder. So the desktop's folders are as they were
before the installation, another program's entries included. Repair and Reinstall keep the files
(`docs/reset.md`), and Repair writes them again as they are to be.

With `YA_LINE_ROOT`, both folders lie in `desktop` under the root, where no desktop reads them, and
Wipe removes that folder whole (`docs/reset.md`).
