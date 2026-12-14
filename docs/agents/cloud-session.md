# Working in a Claude cloud session

Read this when you run in an Anthropic-hosted cloud session. It records what a probe of that
machine found on 2026-12-15. Correct it when you observe something different.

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
  localhost.
- **Wayland session.** `sway` with `WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1
  WLR_RENDERER=pixman` and `xwayland enable`, with a private `XDG_RUNTIME_DIR` of mode 0700. X11
  clients appear as XWayland windows.
- **Web view.** A WebKitGTK 4.1 view loads a page on the X11 session with no sandbox override.
- **FUSE.** `squashfuse` mounts work. `fusermount` is not installed by default.
- **Git worktrees.**
- **Windows cross-compilation.** `x86_64-w64-mingw32-gcc` builds a PE executable.
- **Docker, once started.** The daemon does not run at start: `nohup dockerd > dockerd.log 2>&1 &`.
  It uses overlayfs and cgroup v1. A container can be given `/dev/fuse`.

## What does not work, and what to try

### Wine

Ubuntu's `wine64` package (Wine 9.0, without `wine32`) aborts at startup with `free(): invalid
pointer` or `double free or corruption`. This happens for `wineboot`, `cmd`, `notepad` and even
`wineserver -k`, while `wine --version` works. Disabling address-space randomisation with
`setarch -R` did not help. No other Wine build has been tried on this machine.

Leads, cheapest first:

1. The environment. Look at `LD_PRELOAD`, `LD_LIBRARY_PATH`, `/etc/ld.so.preload`,
   `GLIBC_TUNABLES` and `MALLOC_*`, and run Wine under `env -i` with only `HOME`, `PATH`,
   `DISPLAY` and `WINEPREFIX`.
2. A backtrace of the abort with `gdb`, and the last system calls before it with `strace -f`.
3. A newer build. The GitHub API is refused for repositories not attached to the session, so list
   the tags of a public repository with `git ls-remote --tags` and download a release asset by its
   direct address.
4. The same build inside a container made from a clean root filesystem, which tells the machine's
   userland apart from its kernel.
5. Packages from Wine's own repository, if that host is reachable.

Building Wine from source is the last resort.

### Container images

Pulls from Docker Hub fail with `429 Too Many Requests`, and a public mirror answered `Data limit
exceeded`. Build an Ubuntu image locally with `debootstrap` and `docker import`; Ubuntu's archive
is reachable. For other distributions, try another registry once per image and move on.

### Network

- Reachable: `api.github.com` (for the attached repository only), `registry.npmjs.org`,
  `static.crates.io`, Ubuntu's archive.
- Refused by the proxy when the environment's network access is limited: `cdn.playwright.dev`,
  `dl.winehq.org`, arbitrary hosts. Use the preinstalled Chrome for Playwright instead of
  downloading a browser.
- Not yet tested: downloading a release asset of an unattached public repository by its direct
  address.

### GitHub

`gh` subcommands that use GraphQL, such as `gh issue` and `gh pr`, are refused. This is one reason
the tracker is files in the repository.
