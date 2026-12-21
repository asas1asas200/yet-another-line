# yet-another-line

ya-line lets a Linux desktop user install and run the official LINE for Windows client through Wine,
and makes it behave like a native application. This glossary fixes the words used for that.

## Language

### Product

**ya-line**:
The product as a whole: everything this project ships to a user.
_Avoid_: the launcher, the wrapper

**Launcher window**:
The graphical window through which a user installs, starts, stops and configures LINE.
_Avoid_: GUI, frontend, the app

**Supervisor**:
The long-lived process that owns one Session from its start to its end.
_Avoid_: daemon, service, backend

**Host**:
The user's Linux system outside the Prefix: its desktop, files and programs.

**First-run notice**:
The four sentences ya-line shows before anything is installed: what ya-line is, and that installing
LINE means accepting LY Corporation's terms of use. The user acknowledges it once
(`docs/notice.md`). _Avoid_: disclaimer, EULA

**Installation guide**:
The Launcher window's pages, in place of its main view on a first install, that show what ya-line
found of the Host and the few choices an installation has, then install and start LINE with Next
alone (`docs/launcher.md`).
_Avoid_: wizard, onboarding, setup

### LINE and its stand-in

**LINE**:
The official LINE for Windows client, unmodified, as installed by its own installer.
_Avoid_: the client, LINE Desktop

**Stand-in**:
ya-line's own Windows test program that imitates the desktop-visible behaviour of LINE.
_Avoid_: fake LINE, mock, dummy

**App profile**:
The description of the Windows application an Environment hosts: where it comes from and how its
windows and processes are recognised. LINE and the Stand-in each have one.

**Prefix helper**:
A Windows program of ya-line's own that runs beside LINE in the Prefix, never inside LINE's process.
_Avoid_: shim, hook, agent

### Where LINE lives

**Environment**:
The self-contained state one LINE installation runs in: a Prefix plus everything ya-line keeps about
it.
_Avoid_: bottle, instance, install

**Prefix**:
The Wine prefix inside an Environment.

**Runtime**:
One specific build of Wine that ya-line runs LINE with.
_Avoid_: runner, Wine version

**Managed runtime**:
A Runtime that ya-line downloaded, verified and keeps for itself.

**System runtime**:
The Wine installed on the Host by its distribution, used only when the user asks for it.

**Current runtime**:
The Managed runtime ya-line runs LINE with while the user follows the recommended Runtime. It
changes only when the user agrees to an update, or rolls back.

**Previous runtime**:
The Managed runtime the last update or Rollback moved away from, kept so that going back needs no
download.

**Rollback**:
Going back from the Current runtime to the Previous runtime.
_Avoid_: downgrade, revert

**Shared folder**:
A Host folder the user has allowed LINE to see.

**Zone mark**:
The file Wine leaves beside a file LINE saves, named after it with `:Zone.Identifier`, which holds
where the file came from; Windows keeps that hidden inside the file itself.

**Provisioning**:
Bringing an Environment to the state the running ya-line build expects.
_Avoid_: setup, bootstrap

**Provisioning step**:
One idempotent unit of Provisioning that can tell whether it is already satisfied.

### Running LINE

**Session**:
One continuous run of LINE in an Environment, from its first process to its last. It continues
while LINE's windows are hidden.
_Avoid_: instance, run

**Adoption**:
A Supervisor taking over a Session whose previous Supervisor is gone.

**Structural signal**:
An observation about LINE that carries nothing a user wrote or received: a window's class, a
count, a state.

**Content**:
Anything a user wrote or received in LINE, and anything that names their contacts. The titles of
LINE's windows are Content.

### Desktop integration

**Bridge**:
A part of ya-line that carries one kind of event between LINE and the Host desktop. There is a Tray
bridge and a Notification bridge.

**Popup**:
A notification window that LINE draws itself.
_Avoid_: toast, balloon, banner

**Native notification**:
A notification shown by the Host's notification service.

**Unread indicator**:
The yes-or-no signal that LINE has unread messages. It is never a count.
_Avoid_: badge, unread count

**Shadow window**:
One of the small borderless windows LINE places around each of its windows to draw a shadow. LINE
resizes a window from its Shadow windows alone.

**Resize zone**:
One of the input-only windows ya-line lays along the inside of the edges of a window LINE draws its
own frame for, while the Shadow windows are hidden: a press of the first button in one has the
window manager resize the window from that side or corner (ADR 0011).
_Avoid_: resize handle, grip

**Compositor rule**:
A placement instruction ya-line gives the Host's compositor or window manager for one of LINE's
windows while a Session runs.

### Keeping it working

**Doctor**:
The set of checks that tells a user whether the Host, the Environment and LINE are in a working
state, and what to do when they are not.

**Diagnostic report**:
The redacted text a user can share to report a problem: `ya-line report`, and the same text in the
Maintenance tab (`docs/report.md`).

**Compatibility list**:
Data published by the project that says which LINE versions work with which Runtimes.

**Release file**:
The file of a release on the project's release page that names its version and each AppImage's
size and SHA-256, signed with a release key of each of two algorithms; ya-line believes nothing in
it before it has found, for each of the two, the signature of a key it trusts (`docs/update.md`).

**Update** (of ya-line):
Putting a newer release's AppImage in place of the one ya-line runs from, when the user asks.
Distinct from a Runtime update, which moves an Environment to another Runtime, and from LINE
updating itself.

**Repair**:
The reset level that re-applies Provisioning and keeps everything else, but for what a plug-in
download of LINE's that did not finish left, which it clears after keeping a copy.

**Reinstall**:
The reset level that replaces LINE's program files and keeps the user's LINE data.

**Wipe**:
The reset level that removes everything ya-line put on the Host.

### Testing

**Bench**:
An isolated desktop session used for testing, with its own home, session bus and display,
invisible to the developer's real desktop.
_Avoid_: sandbox, test environment

**Double of Wine**:
ya-line's own test program named `wine` that does at once, without running Windows code, what
ya-line asks of Wine while it provisions the Stand-in. Tests choose it as a user chooses a Runtime,
and one test holds it to the pinned Runtime.
_Avoid_: fake Wine, mock Wine, Wine stub

**Fresh-install run**:
A test that starts in a new container with an empty home and goes from "ya-line was just downloaded"
to a running Session.
