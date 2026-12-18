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

## The prepared Environment

Most of ya-line's test files need the Stand-in installed and look at nothing an install does. Their
tests start from `Fixture::prepared` (`crates/ya-line/tests/common/prepared.rs`): a copy of an
Environment that `ya-line provision` installed once, in a Bench of its own, which `ya-line
provision` then makes ready for the test's Bench, as it makes ready any Environment moved to another
place. The Prefix and the application stay as installed; the font configuration and the links to
the fonts, the handler of links in Wine's browser list, the Shared folders and the scale follow the
new Bench. That takes seconds where an install takes about a minute. ya-line has no second way into
its Provisioning for the tests, and `tests/prepared.rs` holds a copy made ready equal to an
Environment installed in a Bench of the same kind, X11 and sway: its Provisioning made no Prefix and
ran no installer; a further Provisioning finds every step satisfied in both; `ya-line status` and
`ya-line doctor` say the same of both, but for what is each Bench's own, the Environment's paths and
the X display; both hold the same files, but the font links and caches named after paths; and
nothing in the copy, no file's bytes and no link's target, names the Bench the template was made
in.

These start from it: `tray`, `tray_double_click`, `notifications`, `shadows`, `compositor`,
`input`, `open_folder`, `viewer`, `minimized`, `handoff`, `zone`, `runtime_update`, `desktop` and
`focus`. The tests of Provisioning and of an installation cut short, of Session recovery and of the
Runtime, those that read what a first install leaves (the installer's and the fonts' downloads,
`stamp=fresh`, the provisioning log, and the Diagnostic report, which quotes it),
`scripts/check-line` and the Fresh-install runs install from nothing.

- **The template**: the Environment as Provisioning left it, but its caches, which name the Bench it
  was made in and which fontconfig and Wine make again, and its stamp. Without a stamp the copy's
  Provisioning is its first: it decides the font downloads by the Host's fonts and stamps the
  Environment fresh, as for an Environment installed in that Bench. A copy is whole (`cp -a
  --reflink=auto`), never a hard link: Wine rewrites the registry's files in place.
- **What a copy is not**: an Environment installed in the test's Bench as the test leaves it before
  its first start. The copy is made ready as the Fixture comes; what a test changes after that, a
  setting or the Bench's folders, Provisioning applies at the test's first start, as for an
  Environment installed before. So the stamp then says `refreshed` where an install's says `fresh`,
  and a personal folder shared then has what the installer left in the Prefix's own folder set
  aside: where a test shares the Desktop (`zone`, `runtime_update`), the Stand-in's shortcut is in
  `Desktop (kept)`, where an install with the Desktop shared leaves nothing. A test that reads the
  stamp or the Prefix's personal folders installs from nothing.
- **The store**: `YA_LINE_TEST_ENVIRONMENTS`, else `test-environments` in Cargo's target directory,
  with one template for each binary under test and Bench kind, so that the static and the
  development build keep their own. A copy takes the store's lock shared, so copies run side by
  side; making a template takes it alone, and a template is used only once whole: one that a run cut
  short left half made is thrown away. The whole check starts from an empty store of its own and
  removes it as it ends, so it never uses a template an earlier run made; the store in the target
  directory serves `scripts/check --changed` and `cargo test`. `scripts/check-desktop-suites` shares
  one store, and the Managed runtime, between the containers of a run, made in the desktop's own
  image and Bench (`docs/desktops.md`).
- **The key**: a template is made again when anything changes that it depends on and a copy's
  Provisioning would not put right: the binary under test and the Stand-in's installer, by their
  SHA-256; the Runtime its Prefix was made with, by its `wine.inf`, which a Prefix is brought up to;
  the Host's fonts as fontconfig lists them, which decide the font downloads; and the Bench kind.
- **Installing from nothing**: `YA_LINE_TEST_FRESH=1` has every prepared Fixture install the
  Stand-in from nothing, as before, to tell a fault of the copy from one of the test:
  `YA_LINE_TEST_FRESH=1 scripts/check-in-container cargo test -p ya-line --test tray`.
  `scripts/check`, `scripts/check-in-container` and `scripts/check-desktop-suites` pass it on.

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
