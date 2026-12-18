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

## Contributing

How to build ya-line, run its checks and add to it: `CONTRIBUTING.md`. The design lives in
`CONTEXT.md`, the project's vocabulary, `docs/adr/`, its decisions, `docs/research/`, sourced
background on Wine and desktop integration, and `.scratch/v1/`, the v1 spec and its tickets.

## License

MIT. See `LICENSE`.
