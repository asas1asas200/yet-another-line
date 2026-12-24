# ya-line's documentation

Every document under `docs/`, one line each. For an overview, start with the
[README](../README.md); for building ya-line and checking a change, with
[CONTRIBUTING.md](../CONTRIBUTING.md).

## For users

- [Known issues](known-issues.md): what does not work as on Windows, and what to do about each.
- [Doctor's checks](doctor.md): what each check looks at, when it fails and what to do; generated
  from ya-line's list of checks.
- [Error codes](error-codes.md): every code ya-line reports, with what it means and what to do;
  generated from ya-line's list of codes.
- [Reset levels](reset.md): Repair, Reinstall and Wipe, and what each keeps and removes.
- [Diagnostic report](report.md): what the report holds, what it leaves out, and where the logs are.
- [The first-run notice](notice.md): the four sentences ya-line shows before it installs anything,
  and how they are acknowledged.
- [Desktops](desktops.md): what ya-line is proven to do on each desktop, and how it was proven.
- [Shared folders](folders.md): which of your folders LINE sees, and what they do not keep from it.
- [Fonts](fonts.md): the font that shows each language and emoji, and the fonts ya-line downloads.
- [Input methods](input.md): typing Chinese, Japanese and Korean with fcitx5 or ibus.
- [Display scale](scale.md): how large LINE draws, and how Automatic guesses it.
- [Links: the Host handoff](handoff.md): how the links, files and folders LINE opens reach your
  desktop's applications.
- [The menu entry and start on login](desktop.md): LINE's entry in the application menu, and its
  start when you log in.
- [The Launcher window](launcher.md): its main view, its installation guide and every setting;
  written for contributors, it describes all a user sees.

## For contributors

How ya-line works:

- [Sessions and the Supervisor](session.md): how a Session starts, shows, stops and is looked
  after, and what its log holds.
- [Records](records.md): the lines every command prints, which the Launcher window reads.
- [App profiles](app-profile.md): the data that describes LINE, and the Stand-in, to ya-line.
- [Provisioning](provisioning.md): the steps that bring an Environment to the state ya-line
  expects.
- [Runtimes](runtime.md): the Wine builds ya-line runs LINE with, their fixes, updates and
  Rollback.
- [Updates of ya-line](update.md): how ya-line finds a newer release of itself, what it trusts,
  and how it replaces its AppImage when asked.
- [The Compatibility list](compatibility.md): which LINE versions work with which Runtime, and how
  ya-line fetches the list.
- [The AppImage](appimage.md): how the two variants are built, and what they carry.
- [Launcher window guidelines](ui-guidelines.md): how the window looks, speaks, and stays truthful.

How it is tested:

- [Checks](checks.md): which check to run when, and how long each takes.
- [Continuous integration](ci.md): which checks GitHub runs on a change, where, and what the
  workflow may do.
- [Benches](bench.md): the isolated desktop sessions tests run in, one kind for each desktop.
- [The Stand-in](stand-in.md): ya-line's own Windows test program, which imitates what a desktop
  sees of LINE.
- [Fresh-install runs](fresh-install.md): a new user on a clean machine, from the download to LINE
  running.

Decisions ([`adr/`](adr/)), the ones that look odd until you know why:

- [0001](adr/0001-launcher-window-is-a-thin-ui-over-the-cli.md): the Launcher window is a thin UI
  over the command line, and a separate Supervisor owns the Session.
- [0002](adr/0002-line-is-sealed.md): LINE is sealed; nothing of ours runs inside it, nothing of it
  ships with us.
- [0003](adr/0003-long-lived-processes-run-from-the-data-directory.md): long-lived processes run
  from the data directory, not from the AppImage.
- [0004](adr/0004-x11-driver-through-xwayland.md): LINE runs on Wine's X11 driver, through XWayland
  on Wayland sessions.
- [0005](adr/0005-pinned-managed-runtime.md): ya-line runs LINE on a pinned Wine build of its own.
- [0006](adr/0006-structural-signals-only.md): ya-line observes Structural signals only, never what
  LINE's windows show.
- [0007](adr/0007-tray-bridge-is-an-xembed-tray.md): the Tray bridge is an XEmbed tray of the
  Supervisor's, shown again as a StatusNotifierItem.
- [0008](adr/0008-line-needs-signed-wine-dlls.md): LINE runs on Wine only after the Prefix trusts a
  self-signed authenticode certificate.
- [0009](adr/0009-patched-runtime-overlay.md): ya-line patches the pinned Runtime until Wine
  implements what LINE's calls need.
- [0010](adr/0010-self-update-from-the-release-page.md): ya-line updates itself from the release
  page, by a signed release file, when the user asks.
- [0011](adr/0011-resize-zones-inside-the-edge.md): ya-line resizes LINE's windows from zones
  inside their edges, not from their Shadow windows.

Research ([`research/`](research/)):

- [Wine 11.21 and desktop integration](research/wine11-integration.md): what Wine provides for the
  tray, notifications, input methods, scaling and helper processes, with its sources.

For coding agents ([`agents/`](agents/)):

- [Working in a Claude cloud session](agents/cloud-session.md): what the machine of such a session
  has, and how to work on it.
- [Domain docs](agents/domain.md): how the engineering skills read this repository's documentation.
- [Issue tracker](agents/issue-tracker.md): issues and specs as Markdown files under `.scratch/`, kept
  outside the repository.
- [Triage labels](agents/triage-labels.md): the five triage roles and the labels they map to.

The READMEs' banner and the drawing of how ya-line works are in [`images/`](images/). The
repository keeps no screenshot, so that a clone stays small.
