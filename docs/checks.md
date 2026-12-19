# Checks

Which check to run when, and how long each takes on the machine the project is checked on (16
cores; timings of 2026-12-18 unless a row says otherwise). The maintainer decided on 2026-12-18 that
the check a ticket runs takes minutes: tests on real Wine and real desktops are for reproducing a
bug, for settling what is uncertain and for a release, not for every run.

| When | Command | What it runs | Time |
|---|---|---|---|
| For each ticket | `scripts/check`; and `scripts/check --test FILE...` only when the ticket changes what nothing but a test on real Wine shows | the quick check (below); for a ticket that fixes a fault such a test reproduces, or that changes how ya-line meets Wine or a desktop, also the test file that shows it, whole, with what it needs | 2 to 3 minutes; with a test file, under ten |
| Before a push | `scripts/check` | the quick check | 120 seconds with a warm build; 178 seconds after an edit in `crates/ya-line/src` |
| While working on a change | `scripts/check --changed [BASE]` | the quick check, then the test files the changes since BASE can affect, as `--test` runs them | the quick check, plus the selected files |
| Before a release, and when a batch changed broadly how ya-line meets Wine or a desktop | `scripts/check --whole` | everything: every part, every test file whole, the static build and the container tests; what `scripts/check` ran until 2026-12-18 | about 19 minutes on 2026-12-17; not measured on a quiet machine since |
| Before a release, and after a change to packaging, startup or the Runtime | `scripts/build-appimage`, `scripts/check-appimage` on the plain image and the Fresh-install runs (`docs/appimage.md`, `docs/fresh-install.md`) | the shipped artifact | the build about 3.5 minutes, the image's tests about 4.5; a Fresh-install run 157 seconds with the Wipe, 74 to 82 without |
| Before a release, and after a change to the Session, the tray, notifications or Shadow windows | `scripts/check-desktop-suites gnome`, `xfce` and `kde` | ya-line's suites on GNOME's, Xfce's and KDE Plasma's own Benches, in their desktop images (`docs/desktops.md`) | 281, 186 and 206 seconds |
| Before a release, and after a change to a desktop's own Bench | `scripts/check-desktop-bench gnome`, `xfce` and `kde` | the Bench's own tests of that kind (`docs/bench.md`) | under a minute each, past the image |
| Before a release | `scripts/release-check` | the whole check and every row after it, in order, stopping at the first failure; the Fresh-install runs of the plain AppImage on every listed distribution, the Wipe in Ubuntu 22.04's alone, and of the full AppImage on Ubuntu 22.04; a summary of each part, what only real LINE or a person can prove listed as pending, and the commit, version, Runtime and desktop images the result applies to | about 47 minutes, added up from its parts' times above; not run as a whole since it took 78 on 2026-12-18 with eight Fresh-install runs, the full image's tests and the Session's suite on each desktop |

`scripts/check --plan` before any mode prints the parts it would run, the test files, and what each
quick file leaves out, and runs nothing.

Most of the whole check is ya-line's test files, and most of those are the tests that start real
Wine: 60 to 350 seconds each, where a test that does not takes under 4. Such a test is written only
for what no cheaper test proves; a property a unit test proves is not proven again through Wine for
every step, option, kind of Bench or distribution (journal D253). Before ticket 53 (c402368) the
test files took 10,812 test-seconds over 194 tests; after it 8,254 over 182, derived from the run of
the files it changed. Ticket 55 moved eleven tests of what ya-line does around Wine onto a double of
Wine (below): on 2026-12-19 they took 577 test-seconds on Wine and 54 on the double, from their own
runs, four tests at a time.

## The quick check

`scripts/check` with no argument runs every part that starts no real Wine: the Launcher's packages,
formatting, lints, types, unit tests, build and browser tests; Rust formatting and lints; the
Stand-in's formatting and lints; the packaging checks; the test selection map; the READMEs'
tables of desktops, each the one `scripts/desktop-table` makes from `docs/desktops.md`; the unit
tests of every crate, the Bench crate's tests and the Launcher crate's but `flow` and `guide`, which
install the Stand-in; and ya-line's quick test files. It makes no static build and runs no
container tests. It builds the Stand-in and fetches the test assets only because quick tests need
them: `provision.rs`'s serve the Stand-in's installer and the pinned Runtime's archive from a
Bench, and `line_signing.rs`'s unpacks the archive's libraries. It builds the test programs it
runs, no others.

It also checks that the Launcher window it tests is the one the AppImage ships. The AppImage builds
the window by itself (`cargo build -p ya-line-launcher`), the checks with the workspace's other
packages and the development dependencies (`cargo test --workspace`), and Cargo gives a crate the
features of every package built with it: until ticket 56, some crates the window is made of had
fewer features in the AppImage. The Launcher's manifest asks for the features ya-line's and the
Bench's dependencies turn on in them, and the check compares the crates and features of the two
builds (`cargo tree`, 3 seconds), naming any crate they would build differently.

A test that starts real Wine, an install, a Session, a Prefix or the Stand-in, is not quick. The
script keeps two lists, the quick files (`QUICK_TESTS`) and the files that start real Wine
(`WINE_TESTS`), and a table of what a quick file leaves out by the test's exact name (`LEAVE_OUT`):

| Quick file | Leaves out |
|---|---|
| about, appimage, cli, launcher_words, notice, paths, records_vectors, runtime | nothing |
| static_binary, doctor_containers | nothing here: their tests are ignored, and run in the whole check's static and container parts |
| compatibility | the version read at each Session's start and end (a Session); the Supervisor's daily fetch, which waits 40 seconds for an idle Supervisor to end |
| desktop | the entry that runs the AppImage and the start on login, which start the Stand-in; the Wipe of the desktop's folders runs, on the double of Wine |
| doctor | the environment checks through a first Provisioning, which installs on Wine; the blockers under the provisioning lock run, on the double of Wine |
| line_signing | every library the step signs, verified (61 seconds) |
| provision | the tests of what only Wine shows (below): an empty root made ready and a second run, the override the profile no longer names, the menu builder, and the kills while Wine makes the Prefix, while it names the fonts and while the installer runs |
| reset | the four on Wine: one Repair, one Reinstall, one Wipe with the install after it, and each level refusing while the application runs; a Wipe cut short runs, on the double of Wine |

Every other test file starts real Wine and runs only with `--test`, `--changed` or `--whole`. Three
guards keep the lists from rotting unseen: every test program Cargo would build is in one of the two
lists and in only one (`cargo metadata`, before any mode runs, `--plan` too); a name in `LEAVE_OUT`
that is no test of its file fails the quick check (the program's `--list`); and the quick check ends
by naming, as a warning, any quick file that took over 60 seconds.

The quick files run half the cores' worth at a time (eight here) with four tests each: eight at once
measured no shorter, as the longest single test sets the part's length: Doctor's display or bus that
never answers (16 seconds) until ticket 55, and since then `provision.rs`'s test of each failure's
code on the double of Wine (23 seconds), 20 of them ya-line's own wait for a program an interrupted
Provisioning left.

Every test file of ya-line's, in any mode, has a time limit: four times its weight in
`scripts/check` (how long it took in a whole check), and ten minutes at least. A file that outlasts
it is ended and fails, with what it printed and a last line that says so: on 2026-12-19 one sway
Bench test waited four hours for an X server that spun with sway and answered nothing, and held the
whole check and the release check with it (ticket 57).

Measured on 2026-12-18 on a quiet machine: 120 seconds with a warm build (the browser tests 49, the
unit tests and the other crates' tests 38, ya-line's quick test files 16, the Launcher's other parts
13, the rest 4); after a source file of ya-line's was touched, 178 seconds by the clock, 154 of them
in the parts (the browser tests 48, the unit tests and the other crates' tests 45, the quick test
files 40 with their build, the Launcher's other parts 13, the rest 8). The browser tests and the
unit tests are most of it: the first are Playwright's, the second ya-line's unit tests and the
Launcher's window and settings tests in Benches; neither has a cheap remedy found yet (for later:
Playwright's number of workers, and the unit tests that wait). On 2026-12-19, once ticket 55 had
moved tests onto the double of Wine, a quick check after edits in `crates/ya-line/src` took 219
seconds on a machine busy with other work, not to be weighed against the quiet machine's: the quick
test files 31 of them with their build, `provision.rs` the longest file at 26 seconds (its three
quick tests took 1 before), `reset.rs` 3, `doctor.rs` 16, `desktop.rs` 2. A watcher of the check
container's processes saw no Wine executable and no Windows program in a quick check, only the
shell script `provision.rs` uses as a fake `wine`; since ticket 55, ya-line's double of Wine runs
there too, a program named `wine` that runs no Windows code (below).

## The selection

After the quick check, `scripts/check --changed` takes the paths changed since BASE (the branch's
upstream unless named), committed or not, untracked ones included, and asks `scripts/check-select`
which of `crates/ya-line/tests/*.rs` they can affect; it runs those whole, but the quick files the
quick check ran whole already. `scripts/check-map` says it, a path prefix a line, with
the test files a change under it can affect: the longest prefix that matches a path decides, a path
no line matches selects every file, and a changed test file selects itself. Writing alone (`docs/`,
`.scratch/`) selects none; the rest of ya-line, the Bench, the Stand-in and the build select every
file.

The map is narrow only where an area is exercised by a few files, and it never leaves a file
unselected for good: the whole check runs every file, before a release. A new test file is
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
`input`, `open_folder`, `viewer`, `stop`, `minimized`, `handoff`, `zone`, `runtime_update`,
`desktop`, `focus` and `locale`. The tests of Provisioning and of an installation cut short, of Session recovery and of the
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
  directory serves the other modes of `scripts/check` and `cargo test`.
  `scripts/check-desktop-suites` shares one store, and the Managed runtime, between the containers
  of a run, made in the desktop's own image and Bench (`docs/desktops.md`).
- **The key**: a template is made again when anything changes that it depends on and a copy's
  Provisioning would not put right: the binary under test and the Stand-in's installer, by their
  SHA-256; the Runtime its Prefix was made with, by its `wine.inf`, which a Prefix is brought up to;
  the Host's fonts as fontconfig lists them, which decide the font downloads; and the Bench kind.
- **Installing from nothing**: `YA_LINE_TEST_FRESH=1` has every prepared Fixture install the
  Stand-in from nothing, as before, to tell a fault of the copy from one of the test:
  `YA_LINE_TEST_FRESH=1 scripts/check-in-container cargo test -p ya-line --test tray`.
  `scripts/check`, `scripts/check-in-container` and `scripts/check-desktop-suites` pass it on.

## The double of Wine

Much of what ya-line does around Wine depends on nothing Wine does: its records and codes, its
stamp, its downloads, what it removes and keeps, what it does after a kill. A test of that
provisions on ya-line's double of Wine (`crates/ya-line/tests/assets/wine-double.rs`, ticket 55): a
program of the standard library alone, which the tests build with `rustc` into `wine-double` in
Cargo's target directory, once for its source, the Stand-in's version and the compiler
(`tests/common/wine_double.rs`), and choose as a user chooses a Wine at a path, `ya-line runtime use
PATH`: ya-line has no test mode. It is named `wine`, as ya-line counts among a Prefix's processes
only those whose executable's name starts so (`procs::of_prefix`). It answers `--version`; its
`wineboot` makes a bare Prefix as the pinned Runtime makes one, in what ya-line reads of it; its
`reg add`, `reg query` and `reg import` write and read the registry's files in the wine server's
format, at once; it runs the Stand-in's installer, told by its bytes, doing what that installer
does, and Notepad, which waits until it is stopped, each as a process whose command line begins
with the program's Windows path, as Wine's do; any other Windows program it cannot run, and ends
with 1. It writes each value it sets or removes to the file `YA_LINE_WINE_DOUBLE_LOG` names. A
Provisioning on it takes a second or two where one on Wine took about a minute.

`tests/wine_double.rs` holds it to the pinned Runtime on real Wine: in one Bench, two ya-line roots
provision the Stand-in from nothing, one on the double and one on the pinned Runtime, both chosen
by path so that ya-line decides alike for both. Both must leave the same answer from every step's
check, as the first Provisioning reports them, as a second finds them and as Doctor does; the same
values, as ya-line reads them, of everything the double's log names as set or removed; and the
application as the App profile's checks see it; and a Windows program that fails ends with a status
that is not 0 on both. Without that test, a test on the double proves nothing about ya-line on
Wine. What only Wine shows stays on Wine at least once: the Prefix `wineboot` makes, registry
changes that hold once the wine server ended, a kill while Wine makes the Prefix or changes its
registry, the installer's own process, the menu builder, the install from end to end, one Repair,
one Reinstall and one Wipe with the install after it.

On the double, each saying in its comment why the double suffices and where what it no longer
shows on Wine is still proven: in `provision.rs`, a directory in the Prefix's place, the kills while
the installer downloads and after it finished, the download cut short, the Prefix an interrupted
run was making, the stamp, and each failure's code; in `reset.rs`, a Wipe cut short; in `doctor.rs`,
the blockers once the provisioning lock is held; in `desktop.rs`, the Wipe of the desktop's folders.
They joined the quick check. Measured on 2026-12-19, with other work on the machine, four tests at
a time: the seven of `provision.rs` took 381 test-seconds on Wine and 40 on the double, 138 seconds
by the clock and 26 with the quick ones; `reset.rs`'s 123 and 3; `doctor.rs`'s 66 and 9;
`desktop.rs`'s 6 and 2, from a copy of the prepared Environment on Wine. One of them,
`each_failure_names_its_step_and_carries_a_code`, waits 20 seconds for a program an interrupted
Provisioning left, ya-line's own limit (`IDLE_TIMEOUT`), and is the longest of the quick files'
tests now. `scripts/check --test provision reset`, run alike before and after: the two files took
267 and 262 seconds before and 136 and 141 after, the run 344 seconds in all before and 189 after.

## What the Popup watch saw

The Popup watch's decisions about Popups, menus and Shadow windows are tested without a display
(ticket 58): the unit tests of `crates/ya-line/src/popups/decide.rs` replay records of what the
watch saw and hold what it decides, in milliseconds, in the quick check. A Bench run writes such
records while `YA_LINE_TEST_WATCH_RECORDS` names a folder: each Fixture's Supervisors write there
what their watch saw, a file for each Bench (`YA_LINE_POPUP_WATCH_RECORDS`, `docs/session.md`), as
in `YA_LINE_TEST_WATCH_RECORDS=DIR scripts/check --test notifications`. Whether Wine and a desktop
still show what the records hold, only the Bench tests show; they stay.

## The release check

`scripts/release-check` runs, from the Host, the whole check (`scripts/check --whole`) in the check
container, builds both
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
