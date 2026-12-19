# Wine 11.21: what it provides for a LINE Desktop integration wrapper

Inspection date: 2026-12-15. Scope: an unpatched upstream build of `wine-11.21` (the Arch Linux
`extra/wine 11.21-1` package), one wlroots desktop stack as a reference environment, and primary
upstream sources. Nothing was executed inside a Wine prefix, so every statement about runtime
behaviour is derived from binaries and source code, not observed.

## How to read this report

Evidence tags used after each claim:

| Tag | Meaning |
|---|---|
| `[L: ...]` | Inspection of installed packages (file lists, `strings`, man pages), 2026-12-15 |
| `[S: path]` | Upstream source at tag `wine-11.21` (released 2026-10-30), read from `https://raw.githubusercontent.com/wine-mirror/wine/wine-11.21/<path>` (mirror of gitlab.winehq.org/wine/wine), fetched 2026-12-15 |
| `[R: x.y]` | Release announcement `https://raw.githubusercontent.com/wine-mirror/wine/wine-x.y/ANNOUNCE.md`, fetched 2026-12-15 |
| `[BUG n]` | `https://bugs.winehq.org/show_bug.cgi?id=n` (REST API read 2026-12-15) |
| `[MR n]` | `https://gitlab.winehq.org/wine/wine/-/merge_requests/n` (GitLab API read 2026-12-15) |
| `[W: url]` | Other web source, fetched 2026-12-15; the source's own date is given where known |

Confidence: **high** = read directly in the installed files or in source at the exact tag;
**medium** = derived by combining sources, or read in source but dependent on runtime conditions I
could not exercise; **low** = plausible, weakly supported.

Release dates used below (from the tags): 9.0 2024-01-16, 9.2 2024-02-09, 9.16 2024-08-23,
9.17 2024-09-06, 9.22 2024-11-22, 10.0 2025-01-21, 10.2 2025-02-21, 10.3 2025-03-07, 10.4 2025-03-21,
10.6 2025-04-20, 10.12 2025-07-11, 10.13 2025-08-15, 10.18 2025-10-31, 10.19 2025-11-14,
11.0 2026-01-13, 11.2 2026-02-06, 11.11 2026-06-12, 11.12 2026-06-29, 11.16 2026-08-21,
11.20 2026-10-16, 11.21 2026-10-30, 11.22 2026-11-13, 11.23 2026-11-27, 12.0-rc1 2026-12-04,
12.0-rc2 2026-12-11.

### Method and limits

- Read-only. The only Wine command run was `wine --version`. No prefix was created or modified.
- Package inspection used `pacman` queries, file listings, man pages and `strings` on Wine, sway,
  wlroots, waybar and one Proton build.
- `strings` caveat: the linker merges string tails, so an option name can be invisible as a
  standalone string. `InputStyle` is the example found: it only appears as the tail of
  `queryInputStyle` in `winex11.so`, yet the option exists (section 6). Absence claims below are
  therefore backed by source as well, except where marked.
- gitlab.winehq.org serves a bot challenge to browser user agents; the API and the GitHub mirror were
  used instead.
- Reference environment for compositor-side statements: sway 1.12 on wlroots 0.20.2, XWayland
  24.1.15, waybar 0.16.0, swaync 0.12.6, fcitx5 5.1.23.

---

## 1. Build

### 1.1 Package and build type

- The build examined is Arch `extra/wine 11.21-1` (built 2026-10-31), not `wine-staging`.
  `[L: pacman -Qi wine]` Confidence: high.
- It is unpatched upstream: the Arch PKGBUILD builds the upstream tag with
  `configure --prefix=/usr --libdir=/usr/lib --disable-tests --enable-archs=x86_64,i386 --enable-build-id`
  and applies no patches (wine-staging's PKGBUILD is the same plus `patchinstall.py --all`).
  `[W: https://gitlab.archlinux.org/archlinux/packaging/packages/wine/-/blob/main/PKGBUILD, pkgver 11.23 at time of reading]`
  Confidence: high for the flags (the directory layout below matches), medium that 11.21-1 used the identical recipe.
- It is the new-WoW64 ("pure wow64") build: no `/usr/bin/wine64`, no `wine-preloader`, `/usr/bin/wine`
  is a 14 KB ELF64 loader; `/usr/lib/wine/` contains `i386-windows` (1102 files), `x86_64-windows`
  (1014) and `x86_64-unix` (292) but no `i386-unix`; no `/usr/lib32/wine`; the package has no `lib32-*`
  dependencies. `[L: ls /usr/lib/wine; pacman -Ql wine; pacman -Qi wine]` Confidence: high.
  Arch switched on 2025-06-16: "pure wow64 build", multilib dependency removed.
  `[W: https://archlinux.org/news/transition-to-the-new-wow64-wine-and-wine-staging/, 2025-06-16]` Confidence: high.

### 1.2 What new WoW64 implies

- 32-bit Windows programs run inside a 64-bit Unix process through the WoW64 thunks; no 32-bit host
  libraries are used or needed. Wine 11.0 declares the mode "fully supported, and essentially has
  feature parity with the old WoW64 mode"; 16-bit programs are supported in it (landed 10.16).
  `[R: 11.0] [R: 10.16]` Confidence: high.
- `WINEARCH=win32` is rejected. `ntdll.so` contains "WINEARCH is set to 'win32' but this is not
  supported in wow64 mode." and "WINEARCH set to invalid value '%s', it must be win32, win64, or
  wow64." A leftover 32-bit prefix fails with "'%s' is a 32-bit installation, it cannot support 64-bit
  applications." `[L: strings /usr/lib/wine/x86_64-unix/ntdll.so]` Wine 11.0: "Pure 32-bit prefixes
  created with `WINEARCH=win32` are deprecated, and are not supported in new WoW64 mode." `[R: 11.0]`
  Confidence: high. Consequence: every prefix is `#arch=win64`; leave `WINEARCH` unset.
- `WINEARCH=wow64` (since 10.2) only forces an old-WoW64 build into the new mode; it changes nothing
  here. `[R: 10.2] [S: dlls/ntdll/unix/loader.c]` Confidence: high.
- `wine64` was removed in 11.0; one `wine` loader picks the mode per binary and prefers the 64-bit
  variant when both exist. `[R: 11.0]` Confidence: high.
- 32-bit winelib (`.dll.so`/`.exe.so`) modules cannot load: `wow64_load_so_dll()` returns
  `STATUS_INVALID_IMAGE_FORMAT`. `[S: dlls/ntdll/unix/loader.c:999]` Confidence: high. See section 8.
- Arch notes reduced OpenGL performance for 32-bit applications in this mode.
  `[W: Arch news 2025-06-16]` Confidence: high (as a statement by Arch); relevance to a chat client is low.

### 1.3 wine-mono and wine-gecko

- Neither is pulled in by the Arch package: both are optional dependencies
  (`wine-mono 11.3.0-1`, `wine-gecko 2.47.4-2`), so a host may well lack `/usr/share/wine/mono` and
  `/usr/share/wine/gecko`. `[L: pacman -Si]` Confidence: high.
- This Wine expects exactly `wine-mono-11.3.0-x86.msi` and `wine-gecko-2.47.4-x86_64.msi`.
  `[L: strings /usr/lib/wine/x86_64-windows/appwiz.cpl]` Confidence: high.
- Without them, prefix creation offers a download: `appwiz.cpl` carries the dialog text "Wine could not
  find a wine-mono package which is needed for .NET applications to work correctly. Wine can
  automatically download and install it for you." `[L: strings -el appwiz.cpl]` The wiki lists the
  search path: `HKCU\Software\Wine\Mono` `RuntimePath`, `${prefix}/share/wine/mono/wine-mono-<ver>`,
  `/usr/share/wine/mono/...`, `/opt/wine/mono/...`; Gecko likewise plus `~/.cache/wine`.
  `[W: https://gitlab.winehq.org/wine/wine/-/wikis/Wine-Mono and .../wikis/Gecko]` Confidence: high.
  A wrapper that creates its prefix unattended has to deal with this dialog. The commonly cited
  suppression (`WINEDLLOVERRIDES` disabling `mscoree`/`mshtml` during prefix creation) was not
  confirmed from a primary source.
- Related, from the WineHQ FAQ: `WINEDLLOVERRIDES=winemenubuilder.exe=d` stops Wine from creating
  desktop menu entries and associations during installs.
  `[W: https://gitlab.winehq.org/wine/wine/-/wikis/FAQ]` Confidence: high.

### 1.4 Update cadence

- Arch packages every biweekly development release, about one day after upstream: `11.21-1` on
  2026-10-31 (upstream 10-30), `11.22-1` on 11-14 (upstream 11-13), `11.23-1` on 11-28 (upstream 11-27).
  `[W: Arch packaging repository tags for wine]` Confidence: high.
- A rolling-release host that upgrades every few weeks therefore moves Wine by one to six
  development releases per system upgrade. Confidence: high (observed on one Arch installation
  across 2026).
- Arch ships the development branch, not the stable one. Last cycle it skipped the release candidates
  (10.20-2 on 2025-12-05, then 11.0-1 on 2026-01-13). `[W: Arch packaging tags]` So the next jump
  after 11.23 is probably 12.0 final. Confidence: medium (extrapolation).
- LINE has been hit by such regressions before: IME broken in 8.9, fixed 8.10 `[BUG 54991]`; tray icon
  always grey from 9.13, fixed 9.16 `[BUG 57003]`. Confidence: high.

### 1.5 Options for pinning a private runtime

| Option | What it is | Trade-offs |
|---|---|---|
| Kron4ek/Wine-Builds | Prebuilt tarballs per upstream release: vanilla, staging, staging-tkg, proton; `amd64` (needs 32-bit host libraries), `amd64-wow64` (none), `x86`. About 100 MB; "Extract to any directory and run applications using the path to the Wine binary". Active: 12.0-rc2 build published 2026-12-12, 11.21/11.22/11.23 available. `[W: https://github.com/Kron4ek/Wine-Builds README and releases]` | Simplest true pin. Uses host libraries (glibc 2.27 or later plus Wine's usual dependencies, which the system `wine` package already pulls in). Third-party binaries. The staging variant adds AF_UNIX (section 8); none adds SNI. Confidence: high. |
| Arch `wine-staging` | `extra/wine-staging 11.23-1`, conflicts with and provides `wine`. `[L: pacman -Si]` | Gains the staging patch sets system-wide, but it is a replacement, not a pin, and moves at the same cadence. Confidence: high. |
| wine-tkg | Build system (Frogging-Family/wine-tkg-git): "By default, it'll pull current wine/wine-staging git versions. You can target a specific release or commit in the .cfg"; staging plus optional community patches; nightly artifacts need a GitHub login. `[W: https://github.com/Frogging-Family/wine-tkg-git README]` | The route if custom patches are required (for example the unmerged SNI or AF_UNIX merge requests). Full compile, toolchain needed, patch conflicts are yours to solve; [MR 2808] currently conflicts with master. Confidence: medium. |
| Proton through umu-launcher | Runs Proton inside the Steam Linux Runtime container without Steam; `WINEPREFIX`, `GAMEID`, `PROTONPATH` (a directory pins a build; `GE-Proton` downloads the latest), `STORE`. `[W: https://github.com/Open-Wine-Components/umu-launcher README]` Arch packages it as `multilib/umu-launcher 1.4.4-1`. | The container isolates host library drift. GE-Proton 11-6 (2026-08-28) and later carry an out-of-tree StatusNotifierItem tray and balloon-to-notification-daemon bridge (sections 3, 4): the only runtime found with that. Costs: game-oriented patch stack, fast churn (the 11-18 notes say "Do not use", 11-11 broke tray icons on GNOME), Proton's own prefix layout; whether fcitx5/XIM and the session bus behave inside the container was not tested. Confidence: medium. |
| Bottles runners | Bottles (66.7 examined) pins a runner per bottle. Its component index lists soda, kron4ek and others (578 wine-type entries) and GE-Proton up to 11-18 (162 proton-type). `[W: https://github.com/bottlesdevs/components/blob/main/index.yml]` | Pins a runner per bottle, but ties the wrapper to Bottles' lifecycle and CLI. The same tarballs can be used without Bottles. Confidence: medium. |
| System Wine plus `IgnorePkg` | Hold `wine` back in pacman. | Not per-application, blocks routine upgrades, and partial upgrades are unsupported on Arch. Confidence: medium (general Arch practice, not re-verified). |

Spot checks of other builds: Lutris `lutris-7.2-2` and `wine-ge-8-26`, Bottles `soda-7.0-8`, and
Valve's Proton Experimental (`experimental-11.0-20261203b`, which has both `i386-unix` and
`x86_64-unix`). None contains `StatusNotifier` or `org.freedesktop.Notifications` strings.
`[L: strings]` Confidence: high.

---

## 2. Graphics drivers

### 2.1 What is installed and which one is used

- Both drivers are installed: `winex11.drv` and `winewayland.drv` in `x86_64-windows` and
  `i386-windows`, with `x86_64-unix/winex11.so` (453 KB) and `winewayland.so` (165 KB).
  `[L: ls /usr/lib/wine/*]` Confidence: high.
- Default order is `mac,x11,wayland`: `static const WCHAR default_driver[] = L"mac,x11,wayland"`
  `[S: programs/explorer/desktop.c]`; the same string is in the installed `explorer.exe`. `[L: strings -el]`
  The first driver that loads wins, so with a working `DISPLAY` Wine uses X11 (here: XWayland).
  Wine 10.0: "The Wayland graphics driver is enabled by default, but the X11 driver still takes
  precedence if both are available." `[R: 10.0]` History: experimental opt-in driver in 9.0, added to
  the default list in 9.22 ("explorer: Enable the Wayland driver"). `[R: 9.0] [R: 9.22]` Confidence: high.
- On a Wayland session with XWayland running (`DISPLAY` set) and a prefix without a
  `Software\Wine\Drivers` key, a default launch therefore runs on winex11 through XWayland.
  Confidence: medium (derived, not run).

### 2.2 Forcing a driver

- Registry, per prefix: `HKCU\Software\Wine\Drivers`, string value `Graphics`, a comma-separated
  preference list (`x11`, `wayland`, `wayland,x11`). `[S: programs/explorer/desktop.c] [R: 9.0]`
  Confidence: high. The wiki page "Useful Registry Keys" still lists only `mac`, `x11` and `null` for
  this value. `[W: https://gitlab.winehq.org/wine/wine/-/wikis/Useful-Registry-Keys]`
- Per desktop: `explorer.exe /desktop=name[,WIDTHxHEIGHT[,driver]]`. `[S: programs/explorer/desktop.c]`
  Confidence: medium (parser read, not run).
- Environment: upstream has no variable that selects the driver. No `WINE*GRAPHICS*`, `WINE*DRIVER*`
  or `PROTON_*` string exists in `explorer.exe`, `win32u.so`, `ntdll.so` or either driver.
  `[L: strings]` The documented method is to unset `DISPLAY` so that X11 fails and Wayland is next:
  "make sure that the `DISPLAY` environment variable is unset". `[R: 10.0]` Confidence: high.
  `WINE_GRAPHICS_DRIVER` and `PROTON_ENABLE_WAYLAND=1` exist only in GE-Proton/Proton.
  `[W: https://github.com/GloriousEggroll/proton-ge-custom/releases, GE-Proton11-6 notes 2026-08-28]`
- Since 11.16 `WAYLAND_DISPLAY` is no longer copied into the Windows-side environment ("ntdll: Add
  WAYLAND_DISPLAY to ignored variables list"); the Unix-side driver still reads it. `[R: 11.16]
  [S: dlls/ntdll/unix/env.c:351-361]` Confidence: high.

### 2.3 State of `winewayland.drv` in 11.21 for a chat application

Complete driver entry table in 11.21: `pClipboardWindowProc, pClipCursor, pDesktopWindowProc,
pDestroyWindow, pSetIMECompositionRect, pKbdLayerDescriptor, pReleaseKbdTables, pSetCursor,
pSetCursorPos, pSetLayeredWindowAttributes, pSetWindowIcons, pSetWindowStyle, pSetWindowText,
pSysCommand, pUpdateLayeredWindow, pUpdateDisplayDevices, pWindowMessage, pWindowPosChanged,
pWindowPosChanging, pCreateClientSurface, pCreateWindowSurface, pVulkanInit, pOpenGLInit`.
There is no systray, `FlashWindowEx`, `NotifyIcon`, `ActivateWindow` or `CreateDesktop` entry.
`[S: dlls/winewayland.drv/waylanddrv_main.c]` Confidence: high.

| Capability | Status in 11.21 | Evidence | Conf. |
|---|---|---|---|
| IME through text-input | Present since 10.2 (`zwp_text_input_v3`, including `SetIMECompositionRect`); fixes in 11.6 ("Activate an IME HKL before sending IME updates"), 11.13 ("Fix y coordinate of IME cursor rectangle"), 12.0-rc1 (Chinese Xkb layout mapping, after 11.21). Needs the compositor global (sway has it) and an input method on the compositor side (fcitx5's `waylandim` addon is installed). Open bug in 11.21: keys arrive as `VK_PROCESSKEY` when text-input-v3 is offered but no input method runs. GE-Proton 11-12 fixed "IME input (Fcitx5) freezing" in its own Wayland stack. | `[R: 10.2, 11.6, 11.13, 12.0-rc1] [L: strings winewayland.so, sway; ls /usr/lib/fcitx5] [BUG 60684] [W: GE-Proton11-12 notes 2026-11-03]` | medium |
| Clipboard text | Present: `zwlr_data_control_v1` since 10.3, `wl_data_device` since 10.4. 11.0: "Clipboard support is implemented in the Wayland driver." The driver binds `zwlr_data_control_manager_v1` but not `ext_data_control_manager_v1` (sway offers both). | `[R: 10.3, 10.4, 11.0] [L: strings]` | high |
| Clipboard images | Partial. The format table maps only pass-through formats: `text/plain;charset=utf-8`, `text/rtf`, `image/tiff`, `image/png` (Windows "PNG"), `image/jpeg` ("JFIF"), `image/gif` ("GIF"), `image/svg+xml`, wav. There is no `CF_DIB`/`CF_BITMAP` conversion, no `text/html`, no `text/uri-list`/`CF_HDROP`. Qt on Windows publishes copied images as `CF_DIBV5`/`CF_DIB` only ("Do not add CF_PNG here as it will confuse MS Office") but can read "PNG". So under winewayland a Qt app can paste a PNG from a native app, while an image copied in the Qt app is not offered to native apps. | `[S: dlls/winewayland.drv/wayland_data_device.c:217-226] [W: https://github.com/qt/qtbase/blob/5.15/src/plugins/platforms/windows/qwindowsmime.cpp lines 1044-1077]` | medium (derived) |
| Drag-and-drop from native apps | Not implemented. `data_device_enter/leave/motion/drop` and the `data_source_dnd_*` callbacks are empty functions. No drag-and-drop commits in any announcement from 10.1 to 12.0-rc2. | `[S: dlls/winewayland.drv/wayland_data_device.c] [R: 10.1 to 12.0-rc2]` | high |
| Window positioning | Only two roles exist: `if (!visible) role = NONE; else if (owner_surface) role = SUBSURFACE; else role = TOPLEVEL`. No `xdg_popup`/`xdg_positioner`, no layer-shell. Popups with a visible owner are subsurfaces placed relative to it ("Popup windows should be positioned correctly in most cases", 10.0). A free-standing window is an `xdg_toplevel` placed by the compositor; its requested screen position is ignored. | `[S: dlls/winewayland.drv/window.c] [L: strings: no xdg_popup, layer_shell] [R: 10.0]` | high |
| Always-on-top | Not available (no protocol used for it). | `[S] [L]` | high |
| Self-activation (raise/focus own window) | Not available: no `xdg_activation_v1` in the binary. | `[L: strings winewayland.so]` | high |
| Size hints | Not sent: `xdg_toplevel_set_min_size(..., 0, 0)` and `set_max_size(..., 0, 0)`, so a tiling compositor cannot tell fixed-size windows apart. | `[S: dlls/winewayland.drv/window.c:254-255]` | high |
| Fractional scaling | `wp_fractional_scale_v1` since 11.12 ("winewayland: Implement fractional scaling protocol"). | `[R: 11.12] [S: dlls/winewayland.drv/wayland_surface.c:229-266]` | high |
| System tray | None; icons fall into explorer's stand-alone window (section 3). | `[S: driver table]` | high |
| Urgency / flashing | No `pFlashWindowEx`; the default is an empty function. | `[S: dlls/win32u/driver.c nulldrv_FlashWindowEx]` | high |
| Identification | `xdg_toplevel_set_app_id(surface->xdg_toplevel, process_name)` (for example `line.exe`), title through `set_title`, icon through xdg-toplevel-icon since 10.6. | `[S: wayland_surface.c:439-443] [R: 10.6]` | high |
| Maturity label | The 11.0 notes still call it "the experimental Wayland driver". | `[R: 11.0]` | high |

Summary for the design: in 11.21 winewayland lacks drag-and-drop, tray, self-activation, topmost and
absolute positioning, and exports no bitmap clipboard data. winex11 through XWayland has all of
these (subject to what sway honours, below).

For comparison, winex11's clipboard table converts `CF_DIB` to and from `image/bmp`, passes "PNG" as
`image/png`, maps `CF_HDROP` to `text/uri-list` and "HTML Format" to `text/html`.
`[S: dlls/winex11.drv/clipboard.c:160-184]` Confidence: high.

### 2.4 sway as the reference compositor

- Versions examined: sway 1.12 on wlroots 0.20.2, rootless XWayland 24.1.15, waybar 0.16.0 as the
  bar, swaync 0.12.6 as the notification daemon, fcitx5 5.1.23. A bare sway session leaves
  `XDG_CURRENT_DESKTOP` empty, so desktop detection cannot rely on it. `[L: pacman -Q]`
  Confidence: high.
- Tiling. sway floats an X11 window only if its type is DIALOG, UTILITY, TOOLBAR or SPLASH, or its
  size hints have min equal to max. `[W: https://github.com/swaywm/sway/blob/1.12/sway/desktop/xwayland.c lines 310-340]`
  winex11 sets type DIALOG only for owned popups (otherwise NORMAL) and sets min = max for
  non-resizable windows. `[S: dlls/winex11.drv/window.c:918-953, 1125-1132]` Everything else is tiled.
  Confidence: high for both code paths.
- Positions. A managed X11 window cannot place itself: when floating, a configure request is answered
  with `container_floating_resize_and_center()`; when tiled it is forced back to the container
  geometry. Override-redirect windows are configured exactly as requested. `[W: sway xwayland.c lines 38-46, 578-606]`
  Wine makes a window override-redirect ("not managed") when it is a popup that is not activated and
  has no caption, thick frame, `WS_SYSMENU`, `WS_EX_APPWINDOW` or owned popups.
  `[S: dlls/winex11.drv/window.c:438-468]` So tooltip-like and toast-like popups keep the application's
  coordinates and stay on top; ordinary windows do not. Confidence: high for the code, medium for the
  end result with LINE's actual window styles.
- Always-on-top and attention. sway 1.12 subscribes to these XWayland surface signals only:
  associate, destroy, dissociate, request_activate, request_configure, request_fullscreen,
  request_minimize, request_move, request_resize, set_class, set_decorations, set_geometry, set_hints,
  set_override_redirect, set_role, set_startup_id, set_title, set_window_type. There is no handler for
  `_NET_WM_STATE_ABOVE` or `_NET_WM_STATE_DEMANDS_ATTENTION`. `[W: sway xwayland.c, tag 1.12]`
  Confidence: high.
- Activation requests become urgency: `focus_on_window_activation` defaults to `urgent`.
  `[L: man 5 sway]` Confidence: high.
- Drag-and-drop through XWayland: wlroots 0.20 contains the Wayland-source-to-X11-target path
  ("Wayland drag dropped over an Xwayland window", `XdndStatus`/`XdndFinished` handling); no strings
  indicate the opposite direction. winex11 implements XDND with `text/uri-list`.
  `[L: strings /usr/lib/libwlroots-0.20.so; strings winex11.so]` Confidence: medium (strings only, not run).
- No XWayland scaling control in sway (section 7). No XEmbed tray host (section 3).
- Unverified field note: an X screen whose only output does not sit at the origin has been
  reported to make Wine fall back to Xinerama, with no cursor, ignored clicks and `BadValue` on
  resize. Worth a `doctor` check; not reproduced for this report. Confidence: low. Since reproduced
  (ticket 68, 2026-12-20): Wine 11.21 takes the virtual screen to begin at the X screen's origin
  (`virtual_screen_to_root` in `dlls/winex11.drv/display.c`), so a click past the virtual screen's
  width is clamped to its edge; ya-line's Runtime converts by where the outputs are
  (`monitor-layouts`, ADR 0009).

---

## 3. System tray

### 3.1 How an icon travels in 11.21

1. `Shell_NotifyIconW` in shell32 packs the request and sends it to the tray window:
   `tray = FindWindowExW(0, NULL, L"Shell_TrayWnd", NULL);` then
   `SendMessageW(tray, WM_COPYDATA, (WPARAM)nid->hWnd, (LPARAM)&cds)` with `cds.dwData = dwMessage`.
   `[S: dlls/shell32/systray.c]` Confidence: high.
2. `explorer.exe`, which Wine starts as the desktop process, owns that window. `handle_incoming()`
   first offers the request to the graphics driver (`WINE_SYSTRAY_NOTIFY_ICON`; only winemac
   implements it, the default returns -1), then handles `NIM_ADD`, `NIM_DELETE`, `NIM_MODIFY` and
   `NIM_SETVERSION` itself; anything else (for example `NIM_SETFOCUS`) logs "unhandled tray message".
   `[S: programs/explorer/systray.c:846-945; dlls/win32u/driver.c:714]` Confidence: high.
3. `show_icon()`: outside virtual-desktop mode `enable_dock` is TRUE and explorer asks the driver to
   dock (`WINE_SYSTRAY_DOCK_INSERT`). winex11 needs an owner of the `_NET_SYSTEM_TRAY_S<screen>`
   selection and sends `SYSTEM_TRAY_REQUEST_DOCK` (XEmbed). If there is no owner it returns FALSE and
   `systray_add_icon()` reparents the icon into explorer's stand-alone tray window.
   `[S: programs/explorer/systray.c:591-665; dlls/winex11.drv/window.c:2970-3003]` Confidence: high.

So upstream 11.21 knows exactly two destinations: an XEmbed tray host, or its own window.

### 3.2 StatusNotifierItem

- Not merged upstream, in any version. [MR 2808] "SNI tray implementation" was opened 2023-05-13 and
  is still open with conflicts (last update 2026-11-29). [BUG 56277] "Appindicator or statusnotifier
  support" is REOPENED ("The patch set hasn't been committed yet", 2024-02-01). No announcement from
  9.1 to 12.0-rc2 mentions it. Confidence: high.
- Installed binaries agree: no `StatusNotifier` (ASCII or UTF-16), `org.kde` or
  `org.freedesktop.Notifications` string in any file under `/usr/lib/wine`; libdbus is referenced only
  by `winebth.so` and `mountmgr.so`. The search method was validated by finding UTF-16 `Shell_TrayWnd`
  in `shell32.dll` and `explorer.exe`. `[L: strings / grep -a over /usr/lib/wine]` Confidence: high.
- There is consequently nothing to enable.
- Downstream only: GE-Proton 11-6 (2026-08-28) added "StatusNotifierItem tray icons and native
  context menus ... plus host desktop notifications". The patch adds `dlls/win32u/sni.c` (1519 lines,
  libdbus loaded with `dlopen`), hooks `Shell_NotifyIconW` before the `Shell_TrayWnd` lookup, and its
  header says it "Serves winewayland.drv and winex11.drv when a StatusNotifierWatcher (KDE/GNOME panel)
  owns the name on the session bus. When absent ... the caller falls back to the driver (XEmbed on
  X11) or explorer's standalone tray window." It maps SNI `Activate`, `SecondaryActivate` and
  `ContextMenu` to the application; `Scroll` is ignored. The patch is still present at GE-Proton11-18
  and master. `[W: https://github.com/GloriousEggroll/proton-ge-custom/commit/f64244754aa0c0e1830f046282b9a098617e1289, 2026-08-17; release notes GE-Proton11-6]`
  Confidence: high that it exists, low on how well it works on sway/waybar (untested; its notes name
  KDE and GNOME). Valve's Proton Experimental (`experimental-11.0-20261203b`) does not contain it. `[L: strings]`

### 3.3 The stand-alone tray window

- Created as `CreateWindowExW(0, L"Shell_TrayWnd", L"", WS_CAPTION | WS_SYSMENU, CW_USEDEFAULT, ...)`,
  hidden until the first icon is added and `ShowSystray` allows it. The title is empty in 11.21; the
  old "Wine System Tray" string no longer exists in any installed binary.
  `[S: programs/explorer/systray.c:1262-1278, 603] [L: strings]` Confidence: high.
- X11 identity: `WM_CLASS` name and class are both the process name, so `explorer.exe`.
  `[S: dlls/winex11.drv/window.c:1177-1178]` Confidence: high. It is not resizable, so winex11 gives it
  min = max size hints and sway should float it. Confidence: medium (derived, not run). [BUG 60515]
  describes it as "a blank 160x20 explorer.exe window".
- Closing it only hides it and sets `show_systray = FALSE`; the icons stay unreachable for the rest of
  the session. `[S: programs/explorer/systray.c:1128-1133]` Confidence: high.
- Controls: `HKCU\Software\Wine\Explorer` value `ShowSystray` (DWORD, default 1), or per desktop under
  `HKCU\Software\Wine\Explorer\Desktops\<name>` (restored in 9.2). `[S: programs/explorer/desktop.c]
  [R: 9.2] [W: wiki Useful-Registry-Keys]` Policy `NoTrayItemsDisplay=1` under
  `Software\Microsoft\Windows\CurrentVersion\Policies\Explorer` (9.17) makes `show_icon()` return
  early while `Shell_NotifyIcon` still succeeds. `[S: systray.c:639] [R: 9.17, 10.0]` Confidence: high.

### 3.4 Under winewayland, and in virtual-desktop mode

- winewayland has no dock functions, so every icon lands in the stand-alone window, which is then an
  `xdg_toplevel` with app_id `explorer.exe` and no size hints; sway would tile it. `[S: driver table;
  window.c:254-255]` Confidence: medium (derived).
- Virtual desktop: `enable_dock = FALSE` (and `X11DRV_SystrayDockInit` returns early when
  `is_virtual_desktop()`), so XEmbed is never used. With `EnableShell` (default only for a desktop
  named "shell") the tray lives in explorer's taskbar inside the desktop; otherwise the stand-alone
  window appears inside the desktop when `ShowSystray` is on. 11.2: "explorer: Keep systray visible
  with taskbar enabled". `[S: programs/explorer/systray.c:1222-1233; dlls/winex11.drv/window.c:2883]
  [R: 11.2]` Confidence: high.

### 3.5 On a sway and waybar session

- waybar's `tray` module is a StatusNotifierItem host: it owns `org.kde.StatusNotifierWatcher` and a
  `org.kde.StatusNotifierHost-*` name on the session bus. `[L: busctl --user list]` Confidence: high.
- It is not an XEmbed host: `_NET_SYSTEM_TRAY_S0` has no owner in such a session.
  `[L: Xlib XGetSelectionOwner]` Confidence: high.
- Net effect with upstream Wine: LINE's icon will not appear in waybar; the stand-alone
  `explorer.exe` window will appear instead. Confidence: high for the mechanism, medium for the exact
  on-screen result.
- `xembedsniproxy` (plasma-workspace 6.8.2) is a bridge that owns the XEmbed selection and re-exports
  icons as SNI, but its autostart entry is `OnlyShowIn=KDE;`. Not tested on sway; [BUG 53572]
  describes XEmbedSNIProxy as problematic on Wayland sessions. Confidence: low.
- Robustness bugs open against the XEmbed path: after the tray host restarts, re-docked icons stop
  receiving clicks and the blank stand-alone window stays (11.0) [BUG 60515]; `explorer.exe` can exit
  on monitor unplug with `BadRROutput`, taking the tray icon and clipboard export with it (11.0)
  [BUG 60566]. Neither appears in the fixed lists of 11.19 through 12.0-rc2. Confidence: high that they
  are open, untested locally.

---

## 4. Notifications

### 4.1 Tray balloons (`NIF_INFO`)

- Not forwarded to `org.freedesktop.Notifications`. Explorer draws them itself as a tooltip window:
  `CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, NULL, WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_BALLOON | TTS_CLOSE, ...)`,
  created 2 s after the request (`BALLOON_CREATE_TIMEOUT 2000`) and shown for the requested time
  clamped to 10 to 30 s. `[S: programs/explorer/systray.c:128-133, 240-241, 733]` Confidence: high.
- They are suppressed entirely when neither the taskbar nor the stand-alone tray is enabled:
  `if (!enable_taskbar && !show_systray) return FALSE;`. `[S: systray.c:274]` Confidence: high.
- No balloon feedback reaches the application: the only `NIN_*` notification in the file is
  `NIN_SELECT` (on left button up), plus `WM_CONTEXTMENU` and raw mouse messages. `NIN_BALLOONSHOW`,
  `NIN_BALLOONTIMEOUT` and `NIN_BALLOONUSERCLICK` are never sent, so click-to-activate does not exist.
  `[S: systray.c:462-476, 556-560; grep NIN_]` Confidence: high.
- Related history: balloon icon data is copied since 9.19; large tooltip icons since 9.17. `[R]`
- A D-Bus bridge exists only outside the release: [MR 2808] includes "Handle notification balloons
  through org.freedesktop.Notifications dbus interface" (unmerged), and GE-Proton 11-6 and later route
  balloons through a plain `Notify` call; that patch has no `ActionInvoked` or `NotificationClosed`
  handling, so it has no click-through either.
  `[W: .../em-fixups/0002-winewayland-route-tray-balloons-through-desktop-notifications.patch]`
  Confidence: high for upstream, medium for the reading of the GE patch.

### 4.2 WinRT toast notifications

- Stubs only. `wpnapps.dll` appeared in 11.20 ("wpnapps: Add stub dll"); 11.21 added stubs for
  `IToastNotificationManagerStatics`, `IToastNotificationFactory` and `IToastNotifier`. In 11.21
  `CreateToastNotifierWithId` is a semi-stub and `CreateToastNotifier`, `GetTemplateContent`,
  `CreateToastNotification`, `IToastNotifier::Show`, `Hide` and `get_Setting` return `E_NOTIMPL`. 11.23
  added `IToastNotificationManagerStatics2` and a toast history stub. Same state at 12.0-rc2. No D-Bus
  code. `[S: dlls/wpnapps/toast_notification.c] [R: 11.20, 11.21, 11.23] [L: wpnapps.dll present, stub strings]`
  Confidence: high.
- Before 11.20 the classes did not exist and applications could crash on them (reported against 10.0;
  another report on 11.21 with a different class) [BUG 57749]. Confidence: high.

### 4.3 Consequence for LINE

- Which mechanism LINE Desktop uses for message popups (its own Qt windows, balloons, or toasts) was
  not determined here. If they are its own frameless popup windows, section 2.4 applies: under
  winex11 they are likely override-redirect and appear where the application puts them; under
  winewayland the compositor places them.

---

## 5. Shell internals relevant to a helper

### 5.1 The `Shell_NotifyIcon` wire format

The `WM_COPYDATA` payload is a Wine-private structure followed by raw icon bits (mask bits, then
colour bits; a balloon icon follows when `NIIF_USER` is set):

```c
struct notify_data_icon { UINT width; UINT height; UINT planes; UINT bpp; };
struct notify_data  /* platform-independent format for NOTIFYICONDATA */
{
    LONG  hWnd; UINT  uID; UINT  uFlags; UINT  uCallbackMessage;
    struct notify_data_icon icon_info; /* systray icon bitmap info */
    WCHAR szTip[128]; DWORD dwState; DWORD dwStateMask; WCHAR szInfo[256];
    union { UINT uTimeout; UINT uVersion; } u;
    WCHAR szInfoTitle[64]; DWORD dwInfoFlags; GUID  guidItem;
    struct notify_data_icon balloon_icon_info; /* balloon icon bitmap info */
    BYTE icon_data[];
};
```

`[S: programs/explorer/systray.c; dlls/shell32/systray.c]` Confidence: high. It is the same for 32-bit
and 64-bit senders, but it is internal and has changed (the balloon icon fields arrived in 9.19), so
any consumer is tied to a Wine version. `Shell_NotifyIconGetRect` is a FIXME stub. `[S] [R: 9.19]`

### 5.2 Could a third-party Windows process take the role?

- The lookup is by class name only, and explorer does nothing to protect it, so any process in the
  same prefix and desktop that owns a top-level window of class `Shell_TrayWnd` can receive the
  messages. `[S: dlls/shell32/systray.c]` Confidence: high for the mechanism.
- Explorer always creates its own `Shell_TrayWnd` (`initialize_systray()` in both modes), hidden or
  not, so there are two candidates and `FindWindowExW` returns the first in Z-order. Explorer's window
  is not topmost in either mode, so a topmost helper window should win the lookup. Confidence: low
  (Windows Z-order semantics assumed; not tested under Wine). `NoTrayItemsDisplay=1` hides explorer's
  icons but does not stop it from creating the window.
- The helper would then have to reimplement what explorer does: parse the private structure, return
  the result of each request, honour `NIM_SETVERSION`, and deliver callbacks
  (`SendNotifyMessageW(owner, uCallbackMessage, ...)`, with different packing for version 4).
  `[S: systray.c:462-476]`
- The driver-level hook (`pNotifyIcon`) that explorer consults first is inside win32u and is not
  reachable from a third-party process. `[S]` Confidence: high.

### 5.3 `ITaskbarList3::SetOverlayIcon`, `FlashWindowEx`, window titles

- `SetOverlayIcon`: stub. `taskbar_list_SetOverlayIcon` logs a FIXME and returns `S_OK`;
  `SetProgressValue`/`SetProgressState` are FIXME-once returning `S_OK` (10.1: "explorerframe: Return
  S_OK in more ITaskbarList3 functions"). Nothing reaches the host. `[S: dlls/explorerframe/taskbarlist.c]
  [R: 10.1] [L: stub strings in explorerframe.dll]` Confidence: high. One report of an X11 `BadLength`
  crash on `_NET_WM_ICON` right after this stub call (11.0, unconfirmed) [BUG 60274].
- `FlashWindowEx`: `NtUserFlashWindowEx` is marked `FIXME("%p - semi-stub\n")`; it toggles the caption
  state and calls the driver. It returns FALSE without reaching the driver when the window belongs to
  another process (`win == WND_OTHER_PROCESS`), so a helper process cannot flash LINE's window.
  `[S: dlls/win32u/window.c:5259-5316]` Confidence: high.
- winex11 maps it to EWMH, not to the ICCCM urgency hint: it sends a `_NET_WM_STATE` client message
  adding (any flags) or removing (`FLASHW_STOP`) `_NET_WM_STATE_DEMANDS_ATTENTION`, only when the
  window is not withdrawn; Wine never sets `XUrgencyHint`. `[S: dlls/winex11.drv/window.c:3679-3707]`
  10.19 added a flush; 11.23 (after the installed version) changed it to not wait for the window's
  thread. `[R: 10.19, 11.23]` Confidence: high.
- On sway that request is dropped: sway 1.12 has no handler for it (section 2.4) and honours
  only ICCCM urgency and activation requests. So LINE calling `FlashWindowEx` produces no urgency mark
  in sway or waybar. Confidence: high for both code paths, medium end to end.
- Facts a helper can build on: each Wine top-level window carries its X11 window id in the window
  property `__wine_x11_whole_window`. `[S: dlls/winex11.drv/window.c:101, 2464] [L: strings winex11.so]`
  sway accepts `urgent enable|disable` on a criteria match, and `id` matches the X11 window id.
  `[L: man 5 sway]` Since 11.0 Wine sends activation requests to the window manager ("window activation
  requests are sent to the Window Manager"), which sway turns into urgency by default. `[R: 11.0]`
  Confidence: high for each fact; the combination was not exercised.
- Window titles: both drivers implement `pSetWindowText` (X11 `_NET_WM_NAME`/`WM_NAME`; Wayland
  `xdg_toplevel.set_title`), so a title-based unread counter is visible to the compositor.
  `[S: driver tables] [L: strings]` Confidence: high. Whether LINE changes its title was not determined.

### 5.4 Virtual desktop mode

- Invocation: `explorer.exe /desktop=name,WIDTHxHEIGHT`, or registry `HKCU\Software\Wine\Explorer`
  `Desktop` = name with `HKCU\Software\Wine\Explorer\Desktops` name = "WxH" (winecfg writes these).
  Explorer calls `CreateDesktopW(name, NULL, &devmode, DF_WINE_VIRTUAL_DESKTOP, ...)`, which reaches
  the driver's `pCreateDesktop`. `[S: programs/explorer/desktop.c; programs/winecfg/x11drvdlg.c:54-55,
  183-184; dlls/win32u/winstation.c:466-512]` Confidence: high.
- winex11: `X11DRV_CreateDesktop` creates one X window that becomes the root for every Wine window.
  `[S: dlls/winex11.drv/desktop.c:62-90]` Its class is `explorer.exe` and its title ends in "Wine
  Desktop" (string in `explorer.exe`), so a compositor rule can match
  `[class="^explorer\.exe$" title="Wine Desktop$"]`. `[L]` Inside it Wine manages windows itself, so
  popups, topmost and positions behave as on Windows, at the cost of a single host window. Tray and
  balloons stay inside (section 3.4). Resolution can be changed with `desk.cpl` since 10.0. `[R: 10.0]`
  Confidence: high. Open issues: maximized windows cover the taskbar with `/desktop=shell` (10.0)
  [BUG 59976]; a hidden-window problem with the taskbar (12.0-rc1) [BUG 60941].
- winewayland: there is no `pCreateDesktop` (the default returns TRUE) and the desktop window never
  gets a surface ("Don't create win data for desktop or HWND_MESSAGE windows"). Only the display
  metrics are virtualised by win32u; no containing window is created. `[S: dlls/win32u/driver.c:756;
  dlls/winewayland.drv/window.c:65-68; dlls/win32u/sysparams.c:2829]` Confidence: medium (derived
  from source; not run). Virtual desktop mode is therefore not a containment tool under winewayland.

---

## 6. Input method (fcitx5 with the X11 driver)

### 6.1 Requirements and current state

- winex11 uses XIM. `xim_init()` requires `XSupportsLocale()` and `XSetLocaleModifiers("")` to
  succeed, then opens the input method with `XOpenIM`. `[S: dlls/winex11.drv/xim.c:382-427]` So the
  Wine process needs `XMODIFIERS=@im=fcitx` and a locale Xlib supports; the locale does not have to be
  a CJK one. `UseXIM=N` under `X11 Driver` turns it off. `[S: dlls/winex11.drv/x11drv_main.c]`
  Confidence: high.
- A working fcitx5 session looks like this: `XMODIFIERS=@im=fcitx`, any UTF-8 locale Xlib supports
  (`en_US.UTF-8` is enough), root property `XIM_SERVERS = @server=fcitx` with a live selection owner,
  provided by fcitx5's XIM frontend (`libxim.so`). `[L: xprop -root; Xlib query]` Confidence: high.
  A launcher that does not inherit `XMODIFIERS` would lose the IME silently.
- `GTK_IM_MODULE` and `QT_IM_MODULE` do not matter to Wine. Since 10.19 every host `QT_*` variable is
  dropped when Wine builds the Windows environment, so the Windows Qt inside LINE never sees
  `QT_IM_MODULE=fcitx`. `[S: dlls/ntdll/unix/env.c:351-361] [R: 10.19]` Confidence: high.

### 6.2 `InputStyle`

- Still present in 11.21: `get_config_key( hkey, appkey, "InputStyle", input_style, sizeof(input_style) );`
  under `HKCU\Software\Wine\X11 Driver` (or `AppDefaults\<exe>\X11 Driver`).
  `[S: dlls/winex11.drv/x11drv_main.c:504]` Confidence: high. It is not listed on the wiki's registry
  page, and `strings` hides it (see the caveat at the top).
- Values, case-insensitive: `offthespot` = `XIMPreeditArea | XIMStatusArea`; `overthespot` =
  `XIMPreeditPosition | XIMStatusNothing`; `root` = `XIMPreeditNothing | XIMStatusNothing`. Anything
  else keeps the default request `XIMPreeditCallbacks | XIMStatusCallbacks` (on-the-spot).
  `[S: dlls/winex11.drv/xim.c:384-404]` Confidence: high.
- Negotiation: an exact match wins; otherwise the first server style sharing any bit with the
  request; otherwise the numerically smallest supported style.
  `[S: dlls/winex11.drv/xim.c:444-455]` Confidence: high.

### 6.3 What that yields with fcitx5 5.1.23

- fcitx5's default style list is `PreeditPosition|StatusArea`, `PreeditPosition|StatusNothing`,
  `PreeditPosition|StatusNone`, `PreeditNothing|StatusNothing`, `PreeditNothing|StatusNone`. Callback
  styles are offered only when the XIM addon option `UseOnTheSpot` is on.
  `[W: https://github.com/fcitx/fcitx5/blob/5.1.23/src/frontend/xim/xim.cpp lines 62-75, 150]`
  Without an override in fcitx5's `conf/xim.conf`, the default (off) applies. Confidence: high.
- Result with defaults: Wine's request (0x0202) matches nothing and shares no bit, so Wine selects the
  smallest style, 0x0104 = `XIMPreeditPosition | XIMStatusArea`: over-the-spot. fcitx5 draws pre-edit
  and candidates in its own popup; the application receives only committed text. Confidence: medium
  (derived from the two sources; not run). Setting `InputStyle=overthespot` gives an exact match
  (0x0404) and the same behaviour, deterministically.
- The popup follows the caret because Wine updates `XNSpotLocation` in `X11DRV_SetIMECompositionRect`,
  which works only when the style contains `XIMPreeditPosition`. It is driven by
  `ImmSetCompositionWindow` and by caret moves. This landed in 9.16 ("win32u: Support setting host IME
  composition window position for ImmSetCompositionWindow()", "... in set_caret_pos()", "... in
  NtUserShowCaret()"; [MR 6286], fixing [BUG 30938]) and was refined in 9.20.
  `[S: dlls/winex11.drv/xim.c] [R: 9.16, 9.20]` Confidence: high.
- Qt's Windows platform plugin calls both: `SetCaretPos(cursorRectangle.x(), cursorRectangle.y())`
  and `ImmSetCompositionWindow` with `CFS_FORCE_POSITION`, in Qt 5.15 and 6.8.
  `[W: https://github.com/qt/qtbase/blob/5.15/src/plugins/platforms/windows/qwindowsinputcontext.cpp lines 361-389; same file on branch 6.8]`
  So candidate placement should work for a Qt application in over-the-spot mode. Confidence: medium.
- If `UseOnTheSpot` were enabled in fcitx5, Wine would get its exact on-the-spot style: pre-edit drawn
  inline by Qt, but `X11DRV_SetIMECompositionRect` returns FALSE for that style, so the spot is never
  updated and the candidate window sits at a fixed place relative to the window instead of at the
  caret. `[S: xim.c] [W: fcitx5 xim.cpp lines 301-354]` Confidence: medium to low (derived).

### 6.4 Known problems and fixes

| Issue | Status | Evidence |
|---|---|---|
| "Chinese IME no longer works in Naver LINE since Wine 8.9" (commit text never arrives) | Fixed in 8.10: "imm32: Query the new input context in ImmAssociateContextEx / IACE_DEFAULT" ([MR 2927]). Qt calls `ImmAssociateContextEx(..., IACE_DEFAULT)`. | [BUG 54991], `[R: 8.10]` |
| Candidate window does not follow the caret | Fixed in 9.16 | [BUG 30938], `[R: 9.16]` |
| Duplicate `WM_(SYS)KEYUP` for Alt and similar keys while fcitx/ibus runs | Fixed in 11.0-rc5 | [BUG 55849], `[R: 11.0-rc5]` |
| IME input lost in a window created after the thread's first top-level window was destroyed (login window followed by main window); the composition shows but nothing is committed | Open, unconfirmed, patch attached; reported on 11.19, "still the same" on master 2026-10-10; not in the fixed lists through 12.0-rc2 | [BUG 60447] |
| Keys the input method does not use arrive twice (`VK_PROCESSKEY` and the real key) | Open (11.19) | [BUG 60449] |
| `ImmGetOpenStatus` does not track the X input method | Open (11.19) | [BUG 60450] |
| Behaviour change: the thread switches to Wine's IME keyboard layout before IME updates | 11.6, both drivers | `[R: 11.6]` |
| Older open reports: no Chinese input through fcitx5 in one game (8.13); pre-edit not displayed in some editors (7.13) | Open | [BUG 55440], [BUG 53850] |

Confidence: high for the statuses. Whether LINE's window flow triggers [BUG 60447] was not tested.

---

## 7. HiDPI

- Per-prefix DPI: `HKCU\Control Panel\Desktop\LogPixels` (DWORD); fallback
  `HKLM\System\CurrentControlSet\Hardware Profiles\Current\Software\Fonts\LogPixels`; default 96.
  `[S: dlls/win32u/sysparams.c]` winecfg's Graphics tab reads and writes the HKCU value; its slider
  covers 96 to 480 with presets 96, 120, 144, 168, 192, 216, 240, 288, 336, 384, 432, 480.
  `[S: programs/winecfg/x11drvdlg.c:38-44, 230-233]` Confidence: high.
- Wine does not take DPI from the host: `winex11.so` contains no `Xft.` strings. `[L]`
  Confidence: medium (strings only).
- Awareness handling since 10.0: "High-DPI support is implemented more accurately, and non-DPI aware
  windows are scaled automatically, instead of exposing high-DPI sizes to applications that don't
  expect it", and "Compatibility flags are implemented to override high-DPI support, either
  per-application or globally in the prefix." `[R: 10.0]` The flags live in
  `HKCU|HKLM\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers`: value name = the
  executable, or the key's default value for the whole prefix; data `HIGHDPIAWARE` or `DPIUNAWARE`.
  `[S: dlls/win32u/sysparams.c] [L: strings win32u.so]` Confidence: high.
- Per-monitor DPI: the awareness contexts exist, but both drivers report the system DPI for every
  monitor (`UINT dpi = NtUserGetSystemDpiForProcess( NULL ); ... add_source( ..., dpi, param )`), and
  `monitor_get_dpi()` falls back to the system DPI. So monitors never differ in DPI in 11.21.
  `[S: dlls/winex11.drv/display.c:418-421; dlls/winewayland.drv/display.c:201-204;
  dlls/win32u/sysparams.c:2334-2352]` Confidence: high.
- Passing Qt scaling variables: host `QT_*` variables are filtered out (10.19), but a host variable
  named `WINE<NAME>` is imported as `<NAME>` when `<NAME>` is on the special or ignored list:
  `if (STARTS_WITH( str, "WINE" )) { if (is_special_env_var( str + 4 ) || is_ignored_env_var( str + 4 )) str += 4; ...`.
  So `WINEQT_SCALE_FACTOR=1.5` reaches the application as `QT_SCALE_FACTOR=1.5`.
  `[S: dlls/ntdll/unix/env.c:887-900]` Confidence: medium (read in source, not run).
- Worked example: a 2880x1800 laptop panel of about 244 dpi driven at output **scale 1.0**. XWayland
  is then 1:1 with device pixels and advertises 96 dpi, so at Wine's default of 96 LINE renders at
  roughly 40% of its intended physical size. Such a session often has no global scaling hint to copy
  (`GDK_SCALE` and `QT_SCALE_FACTOR` unset, text scaling factor 1.0). The wrapper needs its own DPI
  setting, derived from the output's physical size when no hint exists.
- sway offers no XWayland scaling option; `man 5 sway` lists only `xwayland enable|disable|force`.
  `[L]` Confidence: high. If the output scale were raised, XWayland windows would be upscaled by the
  compositor and `LogPixels` would have to go back down; that general wlroots behaviour was not
  re-verified here.

---

## 8. Windows-to-Linux IPC for a helper process

### 8.1 `AF_UNIX` in winsock

- Not supported in 11.21, nor in 12.0-rc2. `server/sock.c:get_unix_family()` has no `WS_AF_UNIX` case,
  so socket creation fails with `WSAEAFNOSUPPORT`; `dlls/ntdll/unix/socket.c` has no AF_UNIX handling;
  the upstream test is `todo_wine win_skip("AF_UNIX sockets not supported\n")`. Upstream has only the
  header (10.13, "ws2_32: Add afunix.h header.") and tests (10.18). `[S: server/sock.c;
  dlls/ws2_32/tests/sock.c] [R: 10.13, 10.18]` The installed `ws2_32.dll` contains the name `AF_UNIX`
  only as a debug label; `/usr/include/wine/windows/afunix.h` exists. `[L]` Confidence: high.
- [MR 2786] "Add support for AF_UNIX sockets" has been open since 2023-05-10 (conflicts, updated
  2026-11-20). [BUG 52568] is still UNCONFIRMED (updated 2026-11-29); `SIO_AF_UNIX_GETPEERPID` is a
  separate open request [BUG 60201]. Confidence: high.
- wine-staging carries it: patch set `ws2_32-af_unix` ("Fixes: [52568]", 10 patches), present from
  staging v10.2 through v11.23. `[W: https://github.com/wine-staging/wine-staging/tree/v11.23/patches/ws2_32-af_unix]`
  Confidence: high that it is there; its exact semantics (path mapping, interoperability with native
  sockets) were not examined.

### 8.2 Starting native Linux executables from a Windows process

- `CreateProcess` on a non-PE file works: ntdll falls through to `fork_and_exec()` (double fork, then
  `execv(unix_name, argv)`). `[S: dlls/ntdll/unix/process.c]` Confidence: high (source), not run.
- Limits, all from the same file unless noted:
  - No handle and no pid come back: `*process_handle_ptr = *thread_handle_ptr = 0; memset( info, 0,
    sizeof(*info) ); return STATUS_SUCCESS;` (made explicit in 10.14). The caller cannot wait for,
    signal, or get the exit code of the child. `[R: 10.14]`
  - Standard input and output are handed over only when the child inherits the parent's console.
    With no console (a GUI parent), a new console or a new process group, the child gets
    `setsid(); set_stdio_fd( -1, -1 );`, that is `/dev/null`. Standard error is never redirected.
    A GUI Windows process therefore cannot pipe to a native child this way.
  - The child's environment is the Wine process's own Unix environment. Since 10.19 it is no longer
    rebuilt from the Windows environment ("ntdll: Don't rebuild the Unix environment from the Windows
    one"), so variables set on the Windows side do not propagate. `[R: 10.19]`
  - The working directory is the Windows current directory.
  Confidence: high.
- `start /unix <path>` exists (`/unix`, `/exec`, `/progIDOpen` in `start.exe`'s help). A regression
  ("starting of native program with 'start /unix ...' is broken") was fixed in 10.0-rc3, and 10.11
  changed how the DOS path of a Unix file is obtained. `[L: strings start.exe] [R: 10.0-rc3, 10.11]`
  Confidence: high that it exists, medium on current behaviour (not run).

### 8.3 A native parent running `wine helper.exe` with pipes

- Supported by design: `get_initial_console()` wraps Unix descriptors 0, 1 and 2 into inheritable
  `hStdInput`, `hStdOutput` and `hStdError` for a process started from the Unix side, for both GUI and
  console executables. A console executable without a terminal gets `CONSOLE_HANDLE_SHELL_NO_WINDOW`,
  so no console window appears. `[S: dlls/ntdll/unix/env.c]` Confidence: medium to high (source, not run).
- Practical notes: Wine's own diagnostics go to descriptor 2, so keep stderr separate or silence it;
  the helper only sees LINE's windows if it uses the same `WINEPREFIX` and the same Wine build (same
  wineserver). Confidence: medium.
- This is the one bidirectional channel that needs no patches. TCP on the loopback interface is the
  other obvious one; it was not specifically examined.

### 8.4 winelib (`winegcc`) executables linked against native libraries

- The Arch package ships the tooling: `/usr/bin/winegcc`, headers under `/usr/include/wine`, import
  libraries in `/usr/lib/wine/x86_64-unix/*.a`. `[L]` The loader still loads native-architecture
  `.so` modules (`load_so_dll()`, `dlopen_dll()`). `[S: dlls/ntdll/unix/loader.c:780-915]`
  Confidence: high.
- 64-bit only on this build: the WoW64 variant is
  `static NTSTATUS wow64_load_so_dll( void *args ) { return STATUS_INVALID_IMAGE_FORMAT; }` and there
  is no `i386-unix` directory. `[S: loader.c:999] [L]` A winelib helper would be a 64-bit process in
  the same session. That is fine for window messages to a 32-bit application, not for anything
  in-process. Confidence: high.
- Direction of travel: 9.0 removed `libwine.so` ("Winelib ELF applications that were built with Wine
  5.0 or older will need a rebuild"); 11.0 installs `wine/unixlib.h` as "a first step towards
  supporting use of the Unixlib interface in third-party modules. This is still a work in progress".
  `[R: 9.0, 11.0]` Confidence: high. A 64-bit winelib executable linking libdbus is still possible in
  principle but was not compile-tested, and it would be bound to the Wine build it was compiled against.
- The alternative that depends on nothing special: a plain PE helper (built with mingw-w64)
  talking to a native companion over the inherited pipes of 8.3. Confidence: medium (design inference).

---

## Cross-cutting notes

### After 11.21 (what a system upgrade would change)

| Release | Relevant changes |
|---|---|
| 11.22 (2026-11-13) | Nothing in the areas above |
| 11.23 (2026-11-27) | `wpnapps`: `IToastNotificationManagerStatics2` stub and stub toast history; "win32u: Don't wait for the window's thread in FlashWindowEx()" |
| 12.0-rc1 (2026-12-04) | "winewayland: Fix some Chinese Xkb layout / LANGID mapping." |
| 12.0-rc2 (2026-12-11) | Nothing in the areas above |

`[R: 11.22, 11.23, 12.0-rc1, 12.0-rc2]` Confidence: high. SNI, D-Bus notifications and AF_UNIX are
absent through 12.0-rc2, and the tree is in code freeze, so Wine 12.0 will not have them.
Confidence: medium for the forecast.

### Open bugs that mention LINE or would affect it

- Emoji crash in Qt applications, reported with LINE: `GetOutlineTextMetricsW` returns 0 for the
  bitmap-only "Noto Color Emoji" font and Qt dereferences the empty result. "Crash does not happen if
  I uninstalled the Noto Color Emoji font." Reproduced on 11.17 (2026-09-18); the fix [MR 11388] is a
  draft, unmerged. [BUG 53795] Most desktop distributions install this font by default (Arch:
  `noto-fonts-emoji`), so a wrapper must assume it is present. Confidence: high that the bug is
  open; untested whether current LINE builds hit it.
- `LineMediaPlayer.exe` (used "to display images and videos in LINE") needs
  `msvcp140_2.dll.__std_smf_cyl_bessel_i`; workaround `WINEDLLOVERRIDES="msvcp140_2=n,b"`; ASSIGNED,
  fix [MR 12524] open (updated 2026-12-02). [BUG 56999] Confidence: high.
- The same reports show LINE installs per user under `AppData/Local/LINE` and updates itself
  ("After a recent upgrade"), and give the installer URL `https://desktop.line-scdn.net/win/new/LineInst.exe`.
  [BUG 56999], [BUG 57003] Confidence: medium (from bug reports dated 2024).

### Coexisting with other Wine applications

- Hosts often already have a default `~/.wine` prefix and compositor rules written for other Wine
  applications (for example a rule on class `explorer.exe` with a title ending in "Wine Desktop").
  A LINE wrapper needs its own prefix, and any rule it applies to the stand-alone tray window (class
  `explorer.exe`, empty title) must not collide with such rules.

---

## Could not determine

1. **Any runtime behaviour.** Nothing was executed in a prefix. In particular, not observed: how the
   stand-alone tray window looks and is placed on sway; candidate-window placement for a Qt
   application under fcitx5; balloon rendering; clipboard image round trips; drag-and-drop from a
   Wayland application into a Wine window; stdio inheritance for `wine helper.exe`; `CreateProcess`
   on a Unix binary; the `WINEQT_*` pass-through.
2. **LINE Desktop itself.** Not examined in this report. Unknown: whether the current build is
   32-bit or 64-bit; its Qt version; whether message popups are its own windows, balloons or toasts; whether it
   calls `FlashWindowEx` or `SetOverlayIcon`, or changes its window title for unread counts; whether
   it needs Mono, Gecko or WebView2; whether the current version runs on 11.21 at all.
3. **Wine on an X screen whose only output is not at the origin.** The misbehaviour noted in
   section 2.4 is an unverified field report. Since reproduced and fixed in ya-line's Runtime
   (ticket 68).
4. **`xembedsniproxy` (or `snixembed`) on sway.** Whether Wine's XEmbed icons bridged that way are
   clickable in waybar.
5. **GE-Proton's SNI and notification bridge on sway/waybar**, and whether umu's container passes
   through XIM/fcitx5 and the session bus as needed.
6. **wine-staging's AF_UNIX semantics**: path translation, abstract sockets, interoperability with
   native peers.
7. **Whether a third-party `Shell_TrayWnd` reliably wins the `FindWindowEx` lookup** against
   explorer's own window, and whether Wine's explorer broadcasts `TaskbarCreated`.
8. **Suppressing the Mono/Gecko download prompt** during unattended prefix creation: the usual
   override was not confirmed from a primary source.
9. **When a `LogPixels` change takes effect** (new processes only, or after a wineserver restart).
10. **Other IPC channels**: opening a Unix FIFO through the `Z:` drive, and whether Windows named
    pipes are reachable from native processes. The `\??\unix` path prefix exists in `ntdll`, but which
    path forms `CreateProcess` accepts for Unix binaries was not tested.
11. **Decorations under winewayland on sway**: the driver does not use xdg-decoration (no such string
    in the binary); whether that yields double title bars was not checked.
12. **winegcc with libdbus**: no test build was made (it would have created files).
13. **Cross-version prefix compatibility**: whether a prefix touched by a newer Wine still works with
    an older pinned build.
14. **Whether [MR 2808] or [MR 2786] can be applied to 11.21**: both conflict with current master.
15. **Arch's handling of the 12.0 release candidates**, and the outcome of bug 59522 (ITaskbarList3
    progress stubs, listed in 11.10).
16. **Current status of the Lutris `wine-ge` runners** (8-26 is old; not researched).
