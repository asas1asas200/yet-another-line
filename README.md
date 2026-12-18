# yet-another-line

An unofficial launcher that installs and runs the official LINE for Windows client on Linux
desktops through Wine: one AppImage, one window, install and start.

> **Unofficial.** Not affiliated with, endorsed by, or supported by LY Corporation. LINE is a
> trademark of its owner. This project ships no LINE files: the launcher downloads the official
> installer from LINE's own servers on your machine. LINE lists emulators and virtual environments
> as unsupported, so you use this at your own risk. Installing LINE means you accept LY
> Corporation's terms of use; ya-line says so before it installs LINE (`docs/notice.md`).

## Desktops

What ya-line's tests proved on each desktop's own Bench (`docs/desktops.md`):

<!-- BEGIN desktops: scripts/desktop-table makes this table from docs/desktops.md -->

| Desktop | Session | Tray | Native notifications | Shadow windows hidden | Popups take no focus |
|---|---|---|---|---|---|
| i3 4.23 (X11) | proven | docks natively or bridged by ya-line | proven | proven | proven |
| sway 1.9 | proven | docks natively or bridged by ya-line | proven | proven | proven |
| GNOME Shell 42.9, Ubuntu 22.04.5, Ubuntu's session | proven | docks natively | proven | proven | proven |
| GNOME Shell 42.9, Ubuntu 22.04.5, GNOME's own session | not verified | none | not verified | not verified | not verified |
| KDE Plasma 5.24.7 (KWin 5.24.7, Frameworks 5.92), Kubuntu 22.04.5 | proven | docks natively | proven | proven | proven |
| Xfce 4.16 (panel 4.16.3, xfwm4 4.16.1), Xubuntu 22.04.5 | proven | docks natively | proven | proven | proven |
| Hyprland | not verified | not verified | not verified | not verified | not verified |

<!-- END desktops -->

## Status

Early development: the `ya-line` command-line program reports status and manages settings; the rest
of v1 follows its tickets. The design lives in:

- `CONTEXT.md`: the project's vocabulary
- `docs/adr/`: decisions and the reasons behind them
- `docs/research/`: sourced background on Wine and desktop integration
- `.scratch/v1/`: the v1 spec and its tickets

## Building and checking

You need, on Debian or Ubuntu (other distributions have the same tools under similar names):

- Rust 1.89 or newer with the `x86_64-unknown-linux-musl` target, and the musl C toolchain,
  because `ya-line` is built as a static binary.
- Node.js 22 with npm, for the Launcher window's frontend.
- The libraries the Launcher window links against, which Tauri lists for Linux.
- For the browser tests, Playwright's Chromium.
- For the tests that run desktop sessions (Benches, see `docs/bench.md`) and drive the real
  window: an X server, i3, sway with XWayland, a session bus, `tauri-driver` and
  `WebKitWebDriver`.
- For the Runtime tests: MinGW-w64 for 64-bit and 32-bit Windows, and `curl`. The tests use no
  network; `scripts/fetch-test-assets`, which `scripts/check` runs, downloads the pinned Runtime
  once beforehand (see `docs/runtime.md`).
- For the Stand-in, ya-line's Windows test program (`docs/stand-in.md`): the Rust target
  `x86_64-pc-windows-gnu`. `scripts/build-stand-in` builds it in the build container instead,
  which needs Docker.
- For the Provisioning tests: the distribution's Wine (`wine64`), which one test uses as a System
  runtime because, unlike the pinned Runtime, it has Wine's menu builder (`docs/provisioning.md`).

```bash
rustup target add x86_64-unknown-linux-musl x86_64-pc-windows-gnu
```

```bash
sudo apt-get install musl-tools build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev xvfb i3-wm sway xwayland dbus x11-utils xdotool locales webkit2gtk-driver gcc-mingw-w64-x86-64 gcc-mingw-w64-i686 curl wine64
```

```bash
cargo install tauri-driver --locked
```

```bash
npm --prefix launcher ci
```

```bash
npx --prefix launcher playwright install chromium
```

On a Host that lacks some of these tools (some distributions do not package `WebKitWebDriver` at
all), run the check in a container instead: an Ubuntu 24.04 image with every tool above, which
needs only Docker on the Host. The first run builds the image `ya-line-check:24.04`; Playwright's
Chromium is installed once into the container's home:

```bash
scripts/check-in-container npm --prefix launcher ci
```

```bash
scripts/check-in-container npx --prefix launcher playwright install chromium
```

```bash
scripts/check-in-container
```

Any other command runs in it the same way, for example
`scripts/check-in-container cargo test -p ya-line --test paths`.

Build the command-line program as it ships, statically linked:

```bash
cargo build --release -p ya-line --target x86_64-unknown-linux-musl
```

The result is `target/x86_64-unknown-linux-musl/release/ya-line`. A plain `cargo build -p ya-line`
gives a quicker development build that links the C library dynamically. The Launcher window embeds
its built frontend, so build that first (`npm --prefix launcher run build`); a Rust build of the
Launcher refuses a built frontend older than its sources.

Run the checks with one command. It stops at the first part that fails and exits non-zero, and
says how long each part took. With no argument it is the quick check, for each change: formatting,
lints, type checks, the unit tests, the browser tests and every test that starts no real Wine.
`--test FILE...` runs ya-line's named test files whole, those that start real Wine among them, with
what they need; `--whole` runs every part and every test file, the static build too, before a
release; `--plan` before any of them says what it would run, and what each test file leaves out
(`docs/checks.md`). ya-line's test files run a few at a time (`YA_LINE_CHECK_LANES` sets how many),
so that their Benches do not crowd the machine:

```bash
scripts/check
scripts/check --test tray
scripts/check --whole
```

Build the AppImage, as it ships, from the last commit, in an Ubuntu 22.04 container that needs only
Docker on the Host, and run its tests (`docs/appimage.md`):

```bash
scripts/build-appimage
scripts/check-appimage
```

Play a new user who installs and starts that AppImage on a clean machine, a container of a
distribution's default desktop installation (`docs/fresh-install.md`):

```bash
scripts/fresh-install-run ubuntu-22.04
scripts/fresh-install-run arch --kind sway --keep 5901
```

The record format every command reports in is described in `docs/records.md`, the error codes in
`docs/error-codes.md`, and Doctor's checks (`ya-line doctor`) in `docs/doctor.md`. The Launcher
window is described in `docs/launcher.md`, Runtimes in `docs/runtime.md`, the Compatibility list in
`docs/compatibility.md`, Provisioning in `docs/provisioning.md`, Sessions and the Supervisor in
`docs/session.md`, input methods in `docs/input.md`, fonts in `docs/fonts.md`, the display scale in
`docs/scale.md`, links in `docs/handoff.md`, Shared folders in `docs/folders.md`, the reset levels
in `docs/reset.md`, the Diagnostic report in `docs/report.md`, App profiles in
`docs/app-profile.md`, the Stand-in in `docs/stand-in.md`, Benches in `docs/bench.md`, the AppImage
in `docs/appimage.md`, and Fresh-install runs in `docs/fresh-install.md`. What does not work as on
Windows, and what to do about it, is in `docs/known-issues.md`.

## License

MIT. See `LICENSE`.
