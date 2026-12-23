# Fresh-install runs

A Fresh-install run plays a new user on a clean machine. A new container of a distribution's default
desktop installation, with an empty home and no Wine, gets the built AppImage as if just downloaded.
In a Bench there (`docs/bench.md`), the user makes it executable, meets the first-run notice
(`docs/notice.md`) when an install stops for it, installs with its acknowledgement (`ya-line
provision --acknowledge`), starts (`ya-line start`), sees that a Session runs and shows its
application's main window (`ya-line status`), opens the Launcher window and closes it, stops the
Session (`ya-line stop`), and starts and stops it once more; then wipes everything ya-line put
there, the settings too (`ya-line reset wipe --settings`, `docs/reset.md`), meets the notice again,
and installs and starts again; with `--no-wipe` the run ends once the Session stopped the second
time, and what this list says of the Wipe and after it is not checked. The run passes only when all
of this holds:

- before the notice is acknowledged, an install prints it and stops with `notice/unacknowledged`,
  both on the first run and after the Wipe;
- with `--no-runtime-route`, the Runtime came from the archive the AppImage carries, and the
  Session runs on after the AppImage is deleted;
- after the install, the menu entry is in the desktop's folder of menu entries, runs the downloaded
  AppImage (`TryExec`, and `Exec` with `start`) and names an icon that is there
  (`docs/desktop.md`); the Wipe is to remove it with everything else;
- a Session runs after Start, and within a minute it shows the application's main window by its App
  profile's rules (`docs/app-profile.md`), LINE's login window with LINE's profile; the run says the
  version `ya-line status` reports and what the Compatibility list says of it;
- with the Stand-in's App profile, the Runtime answers the question LINE asks of the helpers that
  connect to it (information class 44, ADR 0009): the Stand-in asks it of its own helper at its
  start and writes `authenticated` in its data folder (`docs/stand-in.md`);
- every library of the Host that the Session's Wine programs map comes from a package of the
  default desktop, or from the list of what the image adds for ya-line (see below);
- the Launcher window comes on the screen, its page asks ya-line for the status, and once closed
  through the compositor its program ends (`window.log` in the evidence);
- after Stop, `ya-line status` reports the Session stopped with no process, and no process runs any
  of Wine's executables; the run says the level Stop needed (`docs/session.md`);
- started again after Stop, the Session shows the application's main window again, no Provisioning
  step finding what it did undone, and after its Stop, as after the first, nothing of it runs;
- after the Wipe, the user's home holds what it held before ya-line first ran: every folder by its
  path, every link by its path and where it leads, every file by its path and SHA-256, so that a
  file ya-line changed shows as well as one it left; the downloaded AppImage left aside
  (`home-before.txt`, `home-after-wipe.txt` and their difference in the evidence). With an App
  profile other than the Stand-in's, what is inside the Prefixes and the folders the Shared folders
  lead to are left out of the listing, as their names can be the application's Content: a Prefix
  the Wipe left still shows, by the folders it is in;
- after the Wipe, the runtime folder (`XDG_RUNTIME_DIR`) and the user's files in `/tmp` hold what
  they held before ya-line first ran, by path (`others-before.txt`, `others-after-wipe.txt` and
  their difference), but for dconf's file of the session (`dconf/user` in the runtime folder), which
  the desktop's settings store makes the first time a program reads the desktop's settings, as the
  window's start reads the colour scheme (`docs/appimage.md`): every session that ran such a program
  has it, and it goes when the session ends;
- after the Wipe, ya-line installs and starts a Session again from the beginning, to the
  application's main window.

```bash
scripts/fresh-install-run ubuntu-22.04
scripts/fresh-install-run arch target/appimage/ya-line-VERSION-x86_64.AppImage --kind sway
scripts/fresh-install-run --list
```

The AppImage is the newest in `target/appimage/` when none is named (`docs/appimage.md`); one
outside the checkout is copied into `target/fresh-install/appimage/` first, under its checksum. The
command runs in the check container (`scripts/check-in-container`), which first builds what the run
needs: a static `ya-line-bench`, the Stand-in's installer (`docs/stand-in.md`) and the pinned
Runtime's archive (`scripts/fetch-test-assets`). Docker is all the Host needs. The run itself is
`ya-line-fresh-install` (`crates/fresh-install/`); the user's steps are the script
`crates/fresh-install/run-inside`, which runs in the Bench.

`ya-line-fresh-install` exits 0 when the run passed, 1 when it failed, was interrupted or timed out,
and 2 when it could not be made: a distribution or an App profile that does not exist, a part that
is missing, or a container that could not be created or started. When what comes before it fails,
such as a build, the command exits with that failure's status.

The run's container is as close to a desktop as Docker makes it: no system call is refused, its
shared memory is 2 GB, and it can mount FUSE file systems. Its entry point runs every program as
the caller's user ID, with an entry in the user database that only root can change.

## Options

| Option | Effect |
|---|---|
| `--kind x11\|sway` | The kind of Bench; `x11` by default. |
| `--profile ID` | The App profile, chosen in the configuration (`environment.default.profile`, `docs/app-profile.md`) before the install, as a user would choose it. Without it the run chooses the Stand-in's, which the AppImage does not install by itself, as its default is LINE's. |
| `--network` | Download from the real addresses. |
| `--no-runtime-route` | Serve no Runtime archive: its address has no route, as for a run with the full AppImage, which carries it. The run then checks that the recommended Runtime is installed with nothing asked of the server for it, and that the Session runs on, through the data folder's copy of `ya-line`, after the AppImage is deleted; the AppImage is put back for the rest of the run. |
| `--no-wipe` | End once the first Session stopped: no Wipe, no comparison of the home, the runtime folder and `/tmp` with what they held before, and no second install. What the Wipe proves depends neither on the distribution nor on the variant of the AppImage, so the release check asks it of one run (`docs/checks.md`). |
| `--keep [ADDRESS:]PORT` | Once the Session runs, or once the run failed, keep it, and serve the Bench's desktop by VNC on the Host's `PORT`, on `127.0.0.1` unless an `ADDRESS` is named. A Session kept running leaves its status at the hand-over in `kept.log`, its windows by class among it. |
| `--timeout MINUTES` | How long the run may take before it is ended, from 1 to 1440 minutes; 30 by default. |

### Downloads

Without `--network`, every download goes to the Bench's local server (`YA_LINE_DOWNLOAD_MIRROR`),
which serves the pinned Runtime's archive, the Stand-in's installer and the fonts ya-line offers
(`docs/fonts.md`) at the paths of their addresses, and the container has no network at all: the
run needs none. Installing downloads the fonts the distribution's own leave uncovered, as on a
user's computer. With `--network` the
container has Docker's network and ya-line downloads from the real addresses. The Stand-in's
installer has no real address (`stand-in.ya-line.invalid`), so a run with `--network` needs another
App profile; the local server has no installer but the Stand-in's, so a run with another profile
needs `--network`.

With LINE's App profile, `--profile line --network` installs real LINE in the container, which
the project's rules allow only to the tickets that say so.

The Bench makes the XDG base folders in its home before the run (`~/.config`, `~/.local/share`,
`~/.local/state`, `~/.cache`), as a desktop session does; Wipe leaves them in any case
(`docs/reset.md`), so the comparison takes them as they were. The logs of the first Session are
kept in the evidence before the Wipe removes them (`session-logs-first`), and those of the second
when the run ends (`session-logs`).

### Keeping a run to watch it

With `--keep`, the run waits once a Session runs, or once it failed, and says how to attach:

```text
The Session runs. Attach by VNC to 127.0.0.1 port 5901, for example: vncviewer 127.0.0.1::5901.
The server asks for no password.
Press Enter to end the run.
```

A viewer attached there sees the Bench's desktop and can take it over: the server takes input.
Enter at the terminal, or an interrupt (SIGINT or SIGTERM), ends the run: a kept Session is
stopped, and the run then passes or fails as any other. The timeout does not count while the run
waits.

Publishing the port takes Docker's network, so a kept run's container has one. Without
`--network` it resolves no names, so its downloads still cannot reach the real network. The VNC
server listens on the container's own address, which the Host and other containers on Docker's
network can reach; publishing on `127.0.0.1` keeps it off the Host's other interfaces, and
`--keep 0.0.0.0:5901` serves on all of them. The server asks for no password: whoever reaches it
can use the desktop.

### Ending a run

An interrupt (SIGINT, SIGTERM, SIGHUP or SIGQUIT) or the timeout ends a run that is not kept: the
user's steps are asked to end, and they keep what they have, ya-line's logs among them, within 60
seconds. A further interrupt ends the run at once.

## The distributions

`container/desktop/images` lists them, each with the package manager that installs it and the
packages of its default desktop installation:

| Distribution | Why | Its desktop |
|---|---|---|
| `ubuntu-22.04` | The oldest ya-line supports: glibc 2.35. | `ubuntu-desktop-minimal`, with what it recommends: the installer's minimal installation. |
| `arch` | A current rolling one. | The `gnome` group. |
| `xubuntu-22.04` | Xfce, whose own Bench runs in this image too (`docs/desktops.md`). | `xubuntu-core`. |
| `kubuntu-22.04` | KDE Plasma, whose own Bench runs in this image too. | `kubuntu-desktop`, without its package manager `muon`, whose index of packages took most of the image's build. |

Adding a distribution is one `distribution` line in the list when its package manager has a
Dockerfile beside it (`apt.Dockerfile`, `pacman.Dockerfile`). Another package manager needs its
Dockerfile, which installs the three lists below in that order, and its `bench` and `ya-line` lines.

Beyond the desktop, an image holds two lists of the same file:

- `bench`: what a Bench runs (Xvfb, Xvnc, i3, sway, XWayland, wayvnc). The tests need it; ya-line
  does not.
- `ya-line`: what ya-line needs that the default desktop installation lacks. It is empty: each of
  the desktops has FUSE, which the AppImage mounts with, and the libraries Wine takes from the Host.
  Doctor's remedies must name each package it holds (`crates/ya-line/tests/doctor.rs`), since a
  user's machine can lack it as the default desktop does.

The image records the packages of its desktop before the other two lists come in, and those of
the `ya-line` list, in `/usr/local/share/ya-line-desktop/`. That is how a run tells a library of the
desktop from one that only a Bench's packages bring, which would hide a need of ya-line's.

`scripts/build-desktop-image NAME` builds an image as `ya-line-desktop:NAME`, and reuses it while
the list and the Dockerfile stay the same; `scripts/build-desktop-image --refresh NAME` builds it
again from the newest base image and packages, which keeps a rolling distribution's image current.
The tests of the AppImage's window (`scripts/check-appimage`) use the same images.

## What a run leaves

A run that passed leaves nothing but the copy of an AppImage from outside the checkout. A run that
failed, was interrupted or timed out leaves its records and logs in
`target/fresh-install/DISTRIBUTION-KIND-TIME/`, which the command names:

| File | What it holds |
|---|---|
| `steps.log` | The steps of the run, and why it failed. |
| `NAME.log`, `NAME.err` | The records of each command (`profile`, `install`, `start`, `running`, `window`, `stop`, `stopped`; with `-second` and `-again`, after the second Start and after the Wipe), and what else it printed. |
| `doctor.log` | `ya-line doctor` at the failure. |
| `session-logs/` | ya-line's logs (`docs/session.md`). |
| `bench-recordings/` | What the Bench's fakes recorded, the requests to the local server among them; with the Stand-in's profile only, since with another one they hold the application's Content (ADR 0006). |
| `bench.log` | What the Bench said, such as a process it found left after its teardown. |
| `container.log` | The steps as the run showed them. |

The run's container is created, then started, and removed by its identifier when the run ends,
whatever ended it, also when it could not start; the command says so when it could not be removed.
The other processes it starts are its own `docker` commands, each waited for. Once the container
exists, an interrupt typed at the terminal reaches the command alone, which then ends the run as
above. Every container a run starts carries the label `ya-line.fresh-install`: one that a run killed
outright (SIGKILL) left behind is found with `docker ps -a --filter label=ya-line.fresh-install`.
With `YA_LINE_CONTAINER_LABEL` set to `KEY=VALUE`, it carries that label too: the release check
gives each of its parts one, to remove the containers of a part it ended (`docs/checks.md`).
