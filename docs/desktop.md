# The menu entry and start on login

yal puts the application in the desktop's application menu, so that its windows group under one
entry with an icon in a dock or a taskbar, and, when the user asks, starts it hidden when they log
in (ticket 27, `crates/yal/src/desktop.rs`). Both are files in the desktop's own folders for the
current user. yal never writes outside them and its XDG directories, and needs no elevated
privileges.

## The menu entry

The Provisioning step `desktop`, the last step (`docs/provisioning.md`), writes a desktop entry for
the default Environment: `$XDG_DATA_HOME/applications/yal-default.desktop`
(`~/.local/share/applications` unless set). It says:

- `Exec`: the AppImage yal was last started from, with `start`. `yal start` starts the application,
  installing what it lacks first, and shows the application when it runs already
  (`docs/session.md`), so launching the entry while a Session runs shows it. The path is quoted as
  the Desktop Entry Specification asks, whatever it holds.
- `TryExec`: the AppImage. A desktop leaves out an entry whose AppImage is gone, rather than show one
  that fails.
- `Icon`: yal's icon, kept at `$XDG_DATA_HOME/yal/desktop/yal.png`.
- `StartupWMClass`: the window class of the application's windows, so that a dock or a taskbar
  matches them to the entry. Wine's X11 driver names an X window's class and instance after its
  program's image name in lower case, so this is the first of the App profile's `processes.images`
  in lower case: `line.exe` for LINE, `stand-in.exe` for the Stand-in. Windows of the profile's
  other programs, such as LINE's calls (`linecall.exe`), carry their own class and are not grouped
  under the entry.
- `StartupNotify=false`: Wine sends no startup notification, and a desktop would show a busy pointer
  until it gave up waiting for one.
- An action, Open yal, which runs the AppImage without arguments: the Launcher window.
- `X-Yal-Environment=default`: yal knows its own files by it, never by their name alone. A file of
  the same name without it is not yal's, and yal changes or removes it only when it has to put its
  own there.

The entry's name is the App profile's, with a comment in English, Japanese and Traditional Chinese
that says it runs through yal, an unofficial launcher.

There is nothing for an entry to run before yal is started from an AppImage, so a yal that never
was, such as a development build, writes none, and the step counts as satisfied. Provisioning runs
before every start, so an entry that was removed or changed by hand comes back as it is to be.

## The AppImage moved

Each start of the AppImage notes where its file is (`docs/appimage.md`) and then points the entry,
and the file that starts the application on login, at it, when they name another place. Only the
files that are there are written; none is added.

Doctor's `environment/desktop-entry` check fails while the entry, or the file that starts the
application on login, runs an AppImage that is no longer there, and says to start yal once from
the AppImage where it is now. It names neither path, which can hold the user's name, and is
skipped while yal made neither file.

## Start on login

The setting `general.start_on_login`, off unless set, and the General tab's switch for it
(`docs/launcher.md`). On, yal puts the same entry, with `start --hidden` and no action, in the
desktop's folder of what starts on login: `$XDG_CONFIG_HOME/autostart/yal-default.desktop`
(`~/.config/autostart` unless set). Off, it removes it. A change takes effect at once, also while the
application runs; before the application is installed, the file waits for the Provisioning that
installs it. When the file cannot be written or removed, the setting goes back to what it was and the
change fails with `desktop/unwritable`.

`yal start --hidden` starts the application as `yal start` does, and the Supervisor closes its main
window as soon as the start is answered, as its close button would: an application that lives in its
tray, as LINE does, hides there. It brings no window into view (`docs/session.md`), and the session
log notes `event=hide start=hidden`. An application that runs already is left as it is. The
Launcher window, which the AppImage opens only without arguments, stays closed.

Where the desktop shows no tray (`yal status` says `tray=none`), the switch says that the
application is shown from its entry in the application menu, or with Show in the Launcher window.

## Wipe

Wipe removes the entry and the file that starts the application on login, each only when it carries
`X-Yal-Environment`, and then each of the two folders that yal made for them and that is empty now:
yal notes a folder it makes in `$XDG_DATA_HOME/yal/desktop/made` before it makes it. The icon and the
note go with yal's data folder. So the desktop's folders are as they were before the installation,
another program's entries included. Repair and Reinstall keep the files (`docs/reset.md`), and
Repair writes them again as they are to be.

With `YAL_ROOT`, both folders lie in `desktop` under the root, where no desktop reads them, and Wipe
removes that folder whole (`docs/reset.md`).
