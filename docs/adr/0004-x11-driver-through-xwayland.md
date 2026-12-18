# LINE runs on Wine's X11 driver, through XWayland on Wayland sessions

Wine's Wayland driver, as of Wine 11.21, has no tray, no drag and drop, no absolute window
positioning, no self-activation and no bitmap clipboard, all of which a chat client needs (see
`docs/research/wine11-integration.md`, section 2.3). So ya-line always selects the X11 driver, and
its window tracking, Tray bridge and Shadow window handling are written against X11.

## Consequences

Wayland sessions without XWayland are unsupported in v1, and Doctor says so. Moving to the Wayland
driver later means rewriting the integration layer, not flipping a setting.
