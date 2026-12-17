# Checks

Which check to run when, and how long each takes on the machine the project is checked on
(16 cores; timings of 2026-12-17).

| When | Command | What it runs | Time |
|---|---|---|---|
| While working on a change | `scripts/check --changed [BASE]` | every part but yal's test files whole: formatting, lints, unit tests, the browser tests, the builds; of yal's test files, the ones the changes since BASE can affect | about 4 minutes, plus the selected files |
| Before a push | `scripts/check` | everything, every test file | about 17 minutes |
| Before a release, and after a change to packaging, startup or the Runtime | `scripts/check`, then `scripts/build-appimage`, `scripts/check-appimage` on both images and the Fresh-install runs (`docs/appimage.md`, `docs/fresh-install.md`) | the shipped artifact | about 30 minutes |
| Before a release, and after a change to the Session, the tray, notifications or Shadow windows | `scripts/check-desktop-suites gnome`, `scripts/check-desktop-suites xfce` | yal's suites on GNOME's and Xfce's own Benches, in their desktop images (`docs/desktops.md`) | about 10 minutes each |
| Before a release, and after a change to a desktop's own Bench | `scripts/check-desktop-bench gnome`, `scripts/check-desktop-bench xfce` | the Bench's own tests of that kind (`docs/bench.md`) | under a minute each, past the image |
| Before a release | `scripts/release-check` | every row above but the first, in order, stopping at the first failure; the Fresh-install runs on every listed distribution with both AppImages; a summary of each part, what only real LINE or a person can prove, and the versions it applies to (below) | about 90 minutes |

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

## The release check

`scripts/release-check` runs, from the Host, the whole check in the check container, builds both
AppImages, runs their window tests, a Fresh-install run of each on every distribution of
`container/desktop/images` (the full one with no route to the Runtime), and each desktop's own
Bench tests and yal's suites on it. It stops at the first part that fails, with the part's name
and its log, and writes `target/release-check/<UTC time>/summary.md`: each part proven, failed or
not run, with its time and its log; the commit, yal's version, the recommended Runtime and each
desktop image the result applies to; and, as pending with the ticket that owns each, what no part
proves: real LINE from a new Environment (`scripts/check-line`, ticket 13) and in a Fresh-install
run (ticket 15), real LINE after a person logs in (ticket 36), calls (tickets 40 and 41), and the
desktops that have no Bench yet (ticket 34). `--list` names the parts; `--from PART` starts at one,
the parts before it counted as not run.
