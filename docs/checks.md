# Checks

Which check to run when, and how long each takes on the machine the project is checked on
(16 cores; timings of 2026-12-17).

| When | Command | What it runs | Time |
|---|---|---|---|
| While working on a change | `scripts/check --changed [BASE]` | every part but yal's test files whole: formatting, lints, unit tests, the browser tests, the builds; of yal's test files, the ones the changes since BASE can affect | about 4 minutes, plus the selected files |
| Before a push | `scripts/check` | everything, every test file | about 17 minutes |
| Before a release, and after a change to packaging, startup or the Runtime | `scripts/check`, then `scripts/build-appimage`, `scripts/check-appimage` on both images and the Fresh-install runs (`docs/appimage.md`, `docs/fresh-install.md`) | the shipped artifact | about 30 minutes |
| Before a release, and after a change to the Session, the tray, notifications or Shadow windows | `scripts/check-desktop-suites gnome` | yal's suites on GNOME's own Bench, in a desktop image (`docs/desktops.md`) | about 8 minutes |

## The selection

`scripts/check --changed` takes the paths changed since BASE (the branch's upstream unless named),
committed or not, untracked ones included, and asks `scripts/check-select` which of
`crates/yal/tests/*.rs` they can affect. `scripts/check-map` says it, a path prefix a line, with the
test files a change under it can affect: the longest prefix that matches a path decides, a path
no line matches selects every file, and a changed test file selects itself. Writing alone (`docs/`,
`.scratch/`) selects none; the rest of yal, the Bench, the Stand-in and the build select every file.

The map is narrow only where an area is exercised by a few files, and it never leaves a file
unselected for good: the whole check runs every file, before every push. A new test file is
selected by every change under `crates/yal/` until a line names it for a narrower area. The check
tests the map (`scripts/check-select --self-test`): every name it gives is a test file, an unknown
path selects every file, and writing alone none.
