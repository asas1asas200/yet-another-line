# Diagnostic report

A user with a problem produces a text they can paste into a public bug tracker without giving
themselves away, and a maintainer who reads it can reproduce the problem (ticket 31). `ya-line
report` prints it, and the Launcher window's Maintenance tab shows the same text, which the user
reads before they copy or save it. ya-line sends it nowhere, and asks no server anything to make it.

```bash
ya-line report
ya-line report > ya-line-report.txt
ya-line logs
ya-line logs --open
```

## What it holds

Plain English text: one line that says what it holds and what it leaves out, then these sections,
always in this order, each headed `## Name`:

| Section | What |
|---|---|
| Versions | ya-line's version and build, the Runtime (its identifier, its source, its state and Wine's version), the application (its App profile, its version and its state), the SHA-256 of the installer that installed it, and whether a Supervisor runs, as the report finds them: it starts no Supervisor, as `ya-line status` does for a Session that runs without one |
| System | The distribution, as `os-release` names it, the kernel's release and the machine's architecture |
| Desktop | `XDG_CURRENT_DESKTOP`, `XDG_SESSION_TYPE`, the window manager by the name it gives itself, once its window has named itself back as the desktop's standard has it, the compositor whose rules ya-line applies (sway, i3, Hyprland) or none, whether an X and a Wayland display are set, and whether Wine's windows go through XWayland; what the X display tells it waits for at most five seconds |
| Input method | What `ya-line input` says (`docs/input.md`) |
| Scale | What `ya-line scale` says (`docs/scale.md`) |
| Graphics driver | The kernel driver of each graphics card, and the NVIDIA driver's version, its number alone, when it is loaded |
| Doctor | Each finding of `ya-line doctor` as `result code: finding`, with the facts it gives below it |
| Settings | Every setting, its value, and whether it is set or the default |
| Session log | The last 100 lines of the current session log, indented |
| Provisioning log | The last 100 lines of the last Provisioning's log, indented |

A fact that cannot be had says `unknown`, and why where it can tell; a log there is not says
`(none)`. No line of the report reads as a record: the logs' lines are indented, so the window
shows every line as text.

Nothing in it comes from the application's windows or messages: ya-line reads neither (ADR 0006),
and its logs hold only Structural signals.

## What it leaves out

What each section tells is read once more before it is printed, and these are replaced wherever
they occur, in the log lines and the settings' values too; the first line and the headings, which
are ya-line's own words, are left as they are, so that a name that is also one of their words takes
them apart nowhere:

| Placeholder | What it replaces |
|---|---|
| `<home>` | The home folder's path: as `HOME` gives it, in ya-line's environment and in the one ya-line was launched with, as it is once its links are followed, and as the user database gives it; each also as Wine's programs write it on their drive `Z:` (`Z:\home\someone`) |
| `<user>` | The user's name: as `USER` and `LOGNAME` give it, in ya-line's environment and in the one ya-line was launched with, and as the user database gives it for ya-line's user, with the real name it holds |
| `<host>` | The computer's name: as the kernel gives it, and as `/etc/hostname` and `HOSTNAME` give it, each with its first label alone too |

At each place the longest name that matches is replaced, so a home path goes whole before the user
name in it, and a placeholder is never read again. A name of three characters or more is replaced
wherever it occurs, even inside a longer word: a report that is harder to read is better than one
that gives a name away. A shorter one, which would take every word that holds it apart, is replaced
where it stands as a word of its own. Host names match without regard to case, as the DNS compares
them; the rest as written. A name that tells nothing of the user or the machine is left:
`localhost`, the kernel's `(none)`, `root`, and the distribution's own names in its `os-release`,
which its installer gives a machine that was given none (`fedora`, `debian`) and its images their
default account (`ubuntu`, with the real name `Ubuntu`), as replacing them would take the report's
facts apart.

The same reading goes over every record ya-line writes to its logs, the session logs and the
Provisioning logs, value by value, before it is written, its kind and keys left as they are: what
the report quotes of them holds no name either way, and every line stays a record.

## The logs

`ya-line logs` names the folder that holds an Environment's logs, `<state>/logs/<environment>`, and
whether it is there; it makes nothing, as a folder of ya-line's made after a Wipe would be one the
Wipe left (`logs` record, `docs/records.md`). `ya-line logs --open` opens it with the Host's opener
(`xdg-open`), in the environment ya-line was launched with, as a link of the application's is opened
(`docs/handoff.md`), never the Launcher window's own: `logs/none` while there are no logs yet,
`logs/open-failed` when no opener starts. The folder holds:

- the session logs, `session.log` and the earlier ones (`docs/session.md`);
- the Provisioning logs, `provision.log`, the records of the last Provisioning that applied a step
  or failed, but its progress, each with the time it was written, and the earlier ones as
  `provision.1.log` (the last) to `provision.9.log`; `provision.log.part` while one runs
  (`docs/provisioning.md`).

## In the Launcher window

The Maintenance tab's Diagnostic report (`docs/launcher.md`): "Build the report" runs `ya-line
report` and shows its text in a scrollable preview; until then, and while it is built again, Copy
and Save are disabled and say why. Copy puts the text shown on the desktop's clipboard, which keeps
it while the window is open, and after it only where a clipboard manager takes it. Save asks where
with GTK's file chooser, opened on the Documents folder, else the home folder, and writes the text
shown there; its own words (the places, the overwrite question) are GTK's, in English as the image
carries no GTK translations. Both take the text exactly as shown, and say what they did, or why they
could not. "Open the logs folder" runs `ya-line logs --open`.

## What was verified

- `crates/ya-line/tests/report.rs`, in an X11 Bench with the Stand-in running and its window titled
  with a recognisable string, against the development build and the static binary: `ya-line report`
  run where the host's name, the user's name (`USER`, `LOGNAME` and the user database) and the
  home path are recognisable strings, in a user, UTS and mount namespace of its own (`unshare`)
  that keeps the user's ID, with the home path in a setting and all three in a line of the session
  log, holds none of the four strings and holds the placeholders where they stood; it has its
  sections in order and its first line, no line of it reads as a record, the session bus took the
  user, and the Bench's server had no request meanwhile. `ya-line logs` names the folder without
  making it, `--open` refuses while there are no logs, hands the folder to the Host's opener in the
  environment ya-line was launched with, and says when no opener starts.
- Unit tests: the redaction's rules; a session log line and a Provisioning log redacted value by
  value and still records; a Provisioning log kept only when the run did something, the earlier
  ones moved along, one cut short kept; the NVIDIA version alone; a log that cannot be read.
- `launcher/src-tauri/tests/window.rs`, the real window in an X11 Bench: the report shown is the
  text `ya-line report` printed; Copy puts it on the display's clipboard, as another program pasting
  it gets it; Save, answered in GTK's file chooser as a person answers it, writes it where it was
  told, and, given a name alone, into the Documents folder the desktop names, not the window's
  working directory; and the Bench's server had no request meanwhile.
- The browser tests of the Maintenance tab, in the three languages: Copy and Save disabled until
  the report is shown and while it is built again, a save cancelled or failed and a copy refused
  with their reasons, a report that cannot be built, the logs' folder opened through ya-line and
  none yet, the report and the logs' folder waiting during a reset, and the report still shown when
  the Settings open again.
