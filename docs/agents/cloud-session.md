# Working in a Claude cloud session

Read this when you run in an Anthropic-hosted cloud session. It records what probes of that
machine found on 2026-12-14, 2026-12-15, 2026-12-21 and 2026-12-22. Correct it when you observe
something different.

## The machine

- Ubuntu 24.04, x86_64, root, 4 CPUs, about 15 GiB of memory, about 60 GB of free disk. The disk is
  an allowance for the session, whatever size `df` shows, and the builds and images of everything
  the release check runs do not fit in it at once (sizes below): remove what is no longer needed.
  Cargo keeps every build it made, too: `target/debug` grew to 18 GB in a day of changes, and is
  built anew in three minutes.
- No systemd, no `/dev/kvm`, no IPv6. `/dev/fuse` exists, for root alone: `chmod 666 /dev/fuse`, as
  udev has it elsewhere, before another user mounts an AppImage, in a container too.
- `apt-get` works and is fast: 130 packages in half a minute.
- `python3` is 3.13; Ubuntu's own Python packages, such as `python3-gi`, need `/usr/bin/python3.12`.
- A foreground command is limited to a few minutes. Run long builds in the background with their
  output in a log file, and poll.
- The machine can be paused and reclaimed. Only what has been pushed is safe.

### An ordinary user for the checks

The checks need the tools `container/check.Dockerfile` installs, of which the machine has few: its
packages, Rust's targets `x86_64-unknown-linux-musl` and `x86_64-pc-windows-gnu`, and `tauri-driver`
in the version it names. Node, Rust, Docker and Playwright's browser are there.

You are root, and `scripts/check` refuses to run as root: some tests take a permission away from
ya-line, which binds no root (`docs/checks.md`). Make a user, give them the toolchain and a clone of
their own, and run the checks there (2026-12-22); `/root` is closed to them:

```bash
useradd --create-home --shell /bin/bash checker
cp -r ~/.cargo ~/.rustup /home/checker/
cp "$SSL_CERT_FILE" /home/checker/ca-bundle.crt        # the session proxy's authority
git clone --quiet . /home/checker/yet-another-line     # what is committed
chown -R checker: /home/checker
```

```bash
as_checker() {
    (cd /home/checker/yet-another-line &&
        setpriv --reuid=checker --regid=checker --init-groups env -i HOME=/home/checker USER=checker \
            LANG=C.UTF-8 PATH="/home/checker/.cargo/bin:$(dirname "$(command -v node)"):/usr/bin:/bin" \
            PLAYWRIGHT_BROWSERS_PATH="$PLAYWRIGHT_BROWSERS_PATH" HTTPS_PROXY="$HTTPS_PROXY" \
            NO_PROXY=localhost,127.0.0.1 SSL_CERT_FILE=/home/checker/ca-bundle.crt \
            NODE_EXTRA_CA_CERTS=/home/checker/ca-bundle.crt "$@")
}
as_checker npm --prefix launcher ci
as_checker scripts/check
```

The clean environment matters: `TMPDIR`, which the session sets, makes Ubuntu's Wine abort (below).
A check that runs in a clone is not disturbed by what you edit meanwhile. The quick check needs no
Docker; every check that starts real Wine does, for the overlay of the pinned Runtime. Start the
daemon for those (below), and let the user reach it: `usermod --append --groups docker checker`.

## What works

- **X11 session.** `Xvfb` with `i3` inside `dbus-run-session`. `Xvnc` without authentication on
  localhost (`tigervnc-standalone-server`).
- **Wine.** See the recipe in the Wine section.
- **Wayland session.** `sway` (1.9 from Ubuntu's archive) with `WLR_BACKENDS=headless
  WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman` and `xwayland enable`, with a private
  `XDG_RUNTIME_DIR` of mode 0700. X11 clients appear as XWayland windows. sway starts XWayland on
  the first X client; its `DISPLAY` is visible to children started with `swaymsg exec`.
- **Web view.** A WebKitGTK 4.1 view loads a page on the X11 session with no sandbox override.
- **FUSE.** `squashfuse` mounts work. `fusermount` is not installed by default.
- **Git worktrees.**
- **Windows cross-compilation.** `x86_64-w64-mingw32-gcc` builds a PE executable.
- **Docker, once started.** The daemon does not run at start: `nohup dockerd > dockerd.log 2>&1 &`.
  It uses overlayfs and cgroup v1. A container can be given `/dev/fuse`.

## Wine

**Recipe (2026-12-14): Kron4ek's `wine-11.21-amd64-wow64` build works.** Download the release
asset by its direct address, unpack it anywhere and run `bin/wine` from it:

```bash
curl -L -o wine-11.21-amd64-wow64.tar.xz \
  https://github.com/Kron4ek/Wine-Builds/releases/download/11.21/wine-11.21-amd64-wow64.tar.xz
```

The archive is 97,860,312 bytes with SHA-256
`33f3c5b56b1deb8f6725539ea006f27b5d781b3b4ae6a8a1f492d8af4fb9dc83`. It unpacks to
`wine-11.21-amd64-wow64/` with `bin/`, `lib/` and `share/`. With it, on this machine:

- `wineboot -i` creates a 64-bit prefix in about ten seconds under `Xvfb`, with
  `WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d"` and no Mono or Gecko prompt.
- `notepad` and a `x86_64-w64-mingw32-gcc` program open mapped, viewable windows on an `Xvfb`
  display, and on the XWayland display of a headless sway, where the window is tiled.
- It runs with the session's full environment, `TMPDIR` included.

Use this build for every Bench. It is the build ya-line's first Managed runtime pins.

**Ubuntu's `wine64` 9.0 aborts because of `TMPDIR`.** It aborts with `free(): invalid pointer`
whenever `TMPDIR` is set, to any value (`/tmp`, `/var/tmp` or another directory), for `wineboot`,
`cmd` and `wineserver -k` alike. With `TMPDIR` unset it runs. The variable was found by bisecting
the session's environment under `env -i`. The cloud session sets `TMPDIR=/tmp`, which is why
every earlier attempt failed. Wine 11.21 does not have the defect. A System runtime of 9.0 on a
user's Host would fail the same way when their environment sets `TMPDIR`.

Leads that were not needed once the above was found and so were not tried: a backtrace with
`gdb`, a clean root filesystem in a container, packages from Wine's own repository and building
from source.

## What does not work, and what to try

### Container images

Pulls from Docker Hub worked on 2026-12-21, those by digest too: `scripts/fetch-test-assets` built
the overlay of the pinned Runtime (ADR 0009) in a container, and `scripts/check-desktop-suites` its
desktop image. On 2026-12-15 they failed with `429 Too Many Requests`, as they did again on
2026-12-22 after a day of pulls, and a public mirror answered `Data limit exceeded`. If they do:

- An image pulled before is still there: `docker tag ubuntu:22.04 ya-line-base:22.04` gives
  `scripts/build-container` its base. Without one, build an Ubuntu image locally with `debootstrap`
  and `docker import`; Ubuntu's archive is reachable. For other distributions, try another registry
  once per image and move on.
- The overlay is built from an image pinned by digest, which no local import can be. Its files are
  the same wherever they are built: copy them from an AppImage
  (`usr/share/ya-line/runtime-overlay/`) into `runtime-overlay` in the test-asset folder, and
  `scripts/fetch-test-assets` keeps them, as they are the files the manifest pins.

Builds inside a container download through the session's proxy, which re-signs TLS with its own
certificate authority. Set `YA_LINE_BUILD_EXTRA_CA` to the bundle that `SSL_CERT_FILE` names before
`scripts/build-container`, `scripts/build-appimage` or `scripts/build-stand-in`; without it Cargo in
the container fails with "self-signed certificate in certificate chain".

### The check container, the AppImage and its tests

The whole check in the check container (`scripts/check-in-container scripts/check --whole`),
`scripts/build-appimage`, `scripts/check-appimage`, `scripts/fresh-install-run` and
`scripts/check-desktop-bench` all work here (2026-12-22), from the ordinary user's clone, the user
in the group of `/run/docker.sock`. The check container, in which all but the AppImage's build run,
and Arch's desktop image know nothing of the proxy's authority, and in a container on Docker's own
network the proxy's address, 127.0.0.1, is the container itself: what goes out directly is
re-signed alike. So make both images with the authority in them, and start what runs in them
without `HTTPS_PROXY`:

```bash
mkdir check-image arch-image
cp "$SSL_CERT_FILE" check-image/extra-ca.crt
ca=/usr/local/share/ca-certificates/extra-ca.crt       # Node takes it from the variable alone
sed "s#^FROM .*#&\nCOPY extra-ca.crt $ca\nENV NODE_EXTRA_CA_CERTS=$ca#" container/check.Dockerfile \
    >check-image/Dockerfile
DOCKER_BUILDKIT=0 docker build --network host --build-arg HTTPS_PROXY="$HTTPS_PROXY" \
    --label "ya-line.recipe=$(sha256sum container/check.Dockerfile | cut -d' ' -f1)" \
    -t ya-line-check:24.04 check-image
cp "$SSL_CERT_FILE" arch-image/extra-ca.crt
printf '%s\n' 'FROM archlinux:base' \
    'COPY extra-ca.crt /etc/ca-certificates/trust-source/anchors/' 'RUN update-ca-trust' \
    >arch-image/Dockerfile
docker build -t archlinux:latest arch-image
as_checker env -u HTTPS_PROXY scripts/fresh-install-run ubuntu-22.04
```

What they took here, each from nothing: both AppImages 8 minutes, past a build image of 7 minutes
and 4 GB and the overlays' of 9 minutes and 2 GB; the check image 8 minutes and 7 GB; the desktop
images 5 to 21 minutes and 3 to 5.5 GB each, Kubuntu's the longest and the largest. Once they are
there, the plain AppImage's tests take a minute and a half, and a Fresh-install run 36 to 74
seconds. All of them do not fit beside the checks' own builds, 6 GB each in `target/debug` and
`target/container`: build the desktop images one after another, and remove by name what is done
with. `docker image prune` also takes the steps the classic builder (`DOCKER_BUILDKIT=0`) keeps to
go on from, and it starts from nothing again.

### Network

- Reachable: `api.github.com` (for the attached repository only), `registry.npmjs.org`,
  `static.crates.io`, Ubuntu's archive.
- Refused by the proxy when the environment's network access is limited: `cdn.playwright.dev`,
  `dl.winehq.org`, arbitrary hosts. Use the preinstalled Chrome for Playwright instead of
  downloading a browser.
- Downloading a release asset of an unattached public repository by its direct address works
  (`github.com/<owner>/<repo>/releases/download/<tag>/<file>` redirects to
  `release-assets.githubusercontent.com`), and `git ls-remote --tags` lists its tags.
- `static.rust-lang.org` is reachable: `rustup target add x86_64-unknown-linux-musl` works.

### GitHub

`gh` subcommands that use GraphQL, such as `gh issue` and `gh pr`, are refused; `gh api` with REST
addresses works. The tracker needs neither: it is files on the maintainer's machine, which git
ignores, so a session has none of it (`docs/agents/issue-tracker.md`).
