# Working in a Claude cloud session

Read this when you run in an Anthropic-hosted cloud session. It records what probes of that
machine found on 2026-12-14 and 2026-12-15. Correct it when you observe something different.

## The machine

- Ubuntu 24.04, x86_64, root, 4 CPUs, about 15 GiB of memory, about 60 GB of free disk.
- No systemd, no `/dev/kvm`, no IPv6. `/dev/fuse` exists.
- `apt-get` works and is fast: 130 packages in half a minute.
- `python3` is 3.13; Ubuntu's own Python packages, such as `python3-gi`, need `/usr/bin/python3.12`.
- A foreground command is limited to a few minutes. Run long builds in the background with their
  output in a log file, and poll.
- The machine can be paused and reclaimed. Only what has been pushed is safe.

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

Use this build for every Bench. Ticket 04 pins the same build as the first Managed runtime.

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

Pulls from Docker Hub fail with `429 Too Many Requests`, and a public mirror answered `Data limit
exceeded`. Build an Ubuntu image locally with `debootstrap` and `docker import`; Ubuntu's archive
is reachable. For other distributions, try another registry once per image and move on.

The overlay of the pinned Runtime (ADR 0009) is built from an image pinned by digest, which no
local import can be. Its files are the same wherever they are built: copy them from an AppImage
(`usr/share/ya-line/runtime-overlay/`) into `runtime-overlay` in the test-asset folder, and
`scripts/fetch-test-assets` keeps them, as they are the files the manifest pins.

Builds inside a container download through the session's proxy, which re-signs TLS with its own
certificate authority. Set `YA_LINE_BUILD_EXTRA_CA` to the bundle that `SSL_CERT_FILE` names before
`scripts/build-container` or `scripts/build-stand-in`; without it Cargo in the container fails with
"self-signed certificate in certificate chain".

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

`gh` subcommands that use GraphQL, such as `gh issue` and `gh pr`, are refused. This is one reason
the tracker is files in the repository.
