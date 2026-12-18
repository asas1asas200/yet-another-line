# Checks

Which check to run when, and how long each takes on the machine the project is checked on
(16 cores; timings of 2026-12-17).

| When | Command | What it runs | Time |
|---|---|---|---|
| While working on a change | `scripts/check --changed [BASE]` | every part but ya-line's test files whole: formatting, lints, unit tests, the browser tests, the builds; of ya-line's test files, the ones the changes since BASE can affect | about 4 minutes, plus the selected files |
| Before a push | `scripts/check` | everything, every test file | about 17 minutes |
| Before a release, and after a change to packaging, startup or the Runtime | `scripts/check`, then `scripts/build-appimage`, `scripts/check-appimage` on the plain image and the Fresh-install runs (`docs/appimage.md`, `docs/fresh-install.md`) | the shipped artifact | about 30 minutes |
| Before a release, and after a change to the Session, the tray, notifications or Shadow windows | `scripts/check-desktop-suites gnome`, `xfce` and `kde` | ya-line's suites on GNOME's, Xfce's and KDE Plasma's own Benches, in their desktop images (`docs/desktops.md`) | about 10 minutes each |
| Before a release, and after a change to a desktop's own Bench | `scripts/check-desktop-bench gnome`, `xfce` and `kde` | the Bench's own tests of that kind (`docs/bench.md`) | under a minute each, past the image |
| Before a release | `scripts/release-check` | every row above but the first, in order, stopping at the first failure; the Fresh-install runs of the plain AppImage on every listed distribution, the Wipe in Ubuntu 22.04's alone, and of the full AppImage on Ubuntu 22.04; a summary of each part, what only real LINE or a person can prove, and the versions it applies to (below) | about 90 minutes |

## The selection

`scripts/check --changed` takes the paths changed since BASE (the branch's upstream unless named),
committed or not, untracked ones included, and asks `scripts/check-select` which of
`crates/ya-line/tests/*.rs` they can affect. `scripts/check-map` says it, a path prefix a line, with
the test files a change under it can affect: the longest prefix that matches a path decides, a path
no line matches selects every file, and a changed test file selects itself. Writing alone (`docs/`,
`.scratch/`) selects none; the rest of ya-line, the Bench, the Stand-in and the build select every
file.

The map is narrow only where an area is exercised by a few files, and it never leaves a file
unselected for good: the whole check runs every file, before every push. A new test file is
selected by every change under `crates/ya-line/` until a line names it for a narrower area. The
check tests the map (`scripts/check-select --self-test`): every name it gives is a test file, an
unknown path selects every file, and writing alone none.

## The release check

`scripts/release-check` runs, from the Host, the whole check in the check container, builds both
AppImages, runs the plain one's tests (`scripts/check-appimage`), a Fresh-install run of the plain
AppImage on every distribution of `container/desktop/images`, and each desktop's own Bench tests and
ya-line's suites on it. The Wipe and the install after it run in one of the Fresh-install runs
alone, Ubuntu 22.04's, as what they prove depends neither on the distribution nor on the variant
(`--no-wipe` leaves them out of the others). The full AppImage holds the same programs as the plain
one and the Runtime's archive besides: what is its own, the Runtime installed from that archive with
no route to its address and a Session that outlives the deleted AppImage, its Fresh-install run on
Ubuntu 22.04 proves, the one run of it. It stops at the first part that fails, with the part's name
and its log, and writes `target/release-check/<UTC time>/summary.md`: each part proven, failed or
not run, with its time and its log; the commit, ya-line's version, the recommended Runtime and each
desktop image the result applies to; and, as pending with the ticket that owns each, what no part
proves: real LINE from a new Environment (`scripts/check-line`, ticket 13) and in a Fresh-install
run (ticket 15), real LINE after a person logs in (ticket 36), calls (tickets 40 and 41), and
Hyprland, which has no Bench yet (ticket 34). `--list` names the parts; `--from PART` starts at one,
the parts before it counted as not run.
