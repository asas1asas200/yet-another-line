# Display scale

A user with a high-density screen gets the application at a readable size without setting
anything, and can choose the scale by hand. Wine takes no scale from the Host: the
Prefix's DPI, `LogPixels` under `HKCU\Control Panel\Desktop`, sets how large Windows programs draw,
96 being 100 percent (`docs/research/wine11-integration.md`, section 7). The `scale` Provisioning
step (`docs/provisioning.md`) sets it before every start from `display.scale`: a percentage from
100 to 300 (Wine's own presets, 96 to 288 DPI), or `auto`, the default, for ya-line's guess. A
change reaches a running application when it restarts. `ya-line scale` reports the setting, the
scale in use, the guess and where it came from (`docs/records.md`); Doctor reports the same as
information (`host/scale`, `docs/doctor.md`); the Display tab offers the choice and says when the
scale could not be detected (`docs/launcher.md`).

What ya-line tells the application's windows by grows with the Prefix's DPI, as the windows do: the
sizes in the App profile's window rules (`docs/app-profile.md`), how near the pointer a menu opens,
and the Resize zones (`docs/session.md`).

## How Automatic guesses

The rule lives beside the code, in `crates/ya-line/src/scale.rs`; in short, the first that applies:

1. **A compositor that enlarges XWayland windows itself**: under sway, an active output's scale
   above 1 already enlarges every X window on it by that much, so Automatic stays at 100 percent
   and the application is not enlarged a second time, whatever the X display's resources say (a
   user's `~/.Xresources` carried over from X11 often sets `Xft.dpi`). The rule for telling: sway
   answers on its IPC socket and one of its active outputs has a scale above 1.
2. **The desktop's declared DPI**: `Xft.dpi` in the X display's resources (the root window's
   `RESOURCE_MANAGER`, read whole), which a desktop's settings daemon sets for X programs when it
   scales, and a user sets with `xrdb`: the name itself, else a wildcard that Xft's own lookup
   matches (`*dpi`, `Xft*dpi`). ya-line does not read XSETTINGS, where the same daemons declare it
   again.
3. **The X server's declared DPI**: the screen's size in pixels over its size in millimetres, when
   it rounds to a scale other than 100 percent. Xorg declares 96 and Xvfb 100 unless told otherwise
   (`-dpi`, `xrandr --dpi`); NVIDIA's driver declares its monitor's.
4. **The screens' physical density**: each connected output's size in pixels and millimetres as
   RandR reports it for the output itself, the densest real one. Not a RandR monitor's size: an X
   server makes that up from the screen's declared size when the output reports none, as XWayland
   does in the sway Bench: its headless output reports 0 by 0 millimetres, and the monitor over it
   gave 96 DPI, the density the screen declares. Only where X pixels are the screen's own: on a plain
   X server, or under a compositor whose scales ya-line reads and finds at 1. Under another Wayland
   compositor X pixels may be logical ones that the compositor enlarges, and their density would
   enlarge the application twice. A size is no real one when it is missing, narrower than 10 cm, an
   aspect ratio given as a size (160 by 90 millimetres, as televisions and projectors report; the
   cases GNOME's display settings leave out too), or when its width and height disagree by more
   than a fifth.
5. Otherwise 100 percent, and the scale counts as not detected. Without an X display to ask, as for
   `ya-line provision` over SSH, nothing is known, and Provisioning leaves the Prefix's DPI as it
   is.

A guess is rounded to the nearest percentage offered. The guess is made once per Provisioning run,
so that the step's check and its application agree; Doctor makes one too, for both its scale
finding and its look at the step. A desktop counts as a Wayland one by `WAYLAND_DISPLAY` in the
environment ya-line was launched with. Where XWayland starts only when a first X program connects, a
settings daemon may not have written `Xft.dpi` yet when ya-line asks; that was not tried.

`ya-line scale` reports the scale the next start applies (`percent`), the DPI the Prefix holds now
(`prefix.dpi`), and the guess with its source: `compositor`, `xft-dpi`, `screen`, `physical`, `none`
when nothing could be told on the display, or `unavailable` without one.

## Per desktop

| Desktop | Where the guess comes from | Verified |
|---|---|---|
| X11 with a declared DPI (`Xvfb -dpi`) | 3, the X server's DPI | X11 Bench at 192 DPI |
| Any X11 desktop with `Xft.dpi` (`xrdb`) | 2 | X11 Bench with `Xft.dpi: 144` |
| sway, output scale above 1 | 1, 100 percent | sway Bench at scale 2 |
| sway, scale 1 | 4, the outputs' density, when they report a real size | sway Bench, whose headless output reports none: 100 percent, not detected. Not run with a real size |
| i3 or another window manager on Xorg without `Xft.dpi` | 4, from the monitors' sizes in their EDID | Not run: a Bench's screens are virtual |
| GNOME, KDE Plasma and Xfce, on X11 and on Wayland, and Hyprland | Expected: 2, where their settings daemons set `Xft.dpi`; not verified | Not run yet on their own Benches |

The Benches are those of `crates/ya-line/tests/scale.rs`, which passed on 2026-12-21: in each, the
Stand-in was given the DPI of the scale in use. What the desktops' own Benches find goes into this
table.
