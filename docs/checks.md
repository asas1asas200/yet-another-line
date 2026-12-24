# Checks

Which check to run when, what each runs, and how long it takes. The check for a change takes about
a minute: tests on real Wine and on real desktops are for reproducing a fault, for settling what is
uncertain and for a release, not for every change. GitHub runs the quick and the whole check on
every change besides (`docs/ci.md`).

| When | Command | What it runs | Time |
|---|---|---|---|
| For each change, and before every push | `scripts/check` | the quick check: every part and every test that starts no real Wine, but the parts that passed before on the same files | 47 seconds after a change to ya-line, 65 after one to the Launcher's frontend, one at the most when nothing it reads changed; 85 with nothing left out (`--fresh`) |
| While working on a change | `scripts/check --changed [BASE]` | the quick check, and the test files the changes since BASE can affect, whole | the quick check, and those files |
| A change to how ya-line meets Wine or a desktop, or a fault only a test on real Wine shows | `scripts/check --test NAME...` | those tests, with the builds they need, but a frontend built from the same files before: a test file (`tray`), one test (`tray::NAME`), or a test program of another crate's (`launcher/flow`) | as long as the longest of them, with a few seconds for the build after a change: `launcher/window` 7 seconds, `tray` a minute |
| Before a release, and when a batch of changes met Wine or a desktop broadly | `scripts/check --whole` | every part and every test, many against a static build of ya-line, as the AppImage ships, and the container tests; nothing is left out | 8 minutes |
| Before a release, and after a change to packaging, startup or the Runtime | `scripts/build-appimage`, then `scripts/check-appimage` on the plain image and the Fresh-install runs (`docs/appimage.md`, `docs/fresh-install.md`) | the shipped artifact | the build 8 minutes once its images are there (3.5 on 16 cores, on 2026-12-18); the image's tests a minute and a half; a Fresh-install run 74 seconds with the Wipe, 36 to 49 without |
| Before a release, and after a change to how ya-line updates itself | `scripts/check-appimage-update OLD.AppImage NEW.AppImage`, from the previous release's plain AppImage, or from one built before the change, to the new one (`docs/update.md`) | a real AppImage updating itself to the new one, through ya-line's own update | 5 seconds, past the desktop image's build |
| Before a release, and after a change to the Session, the tray, notifications or Shadow windows | `scripts/check-desktop-suites gnome`, `xfce` and `kde` | ya-line's tests on GNOME's, Xfce's and KDE Plasma's own Benches, in their desktop images (`docs/desktops.md`) | two to two and a half minutes each, past the image and the first build |
| Before a release, and after a change to a desktop's own Bench | `scripts/check-desktop-bench gnome`, `xfce` and `kde` | the Bench's own tests of that kind (`docs/bench.md`) | a minute each, past the image |
| Before a release | `scripts/release-check` | the whole check and the rows after it, side by side where they can be (below), but the update of an AppImage, which takes the previous release's | not timed as a whole since the check's tests run side by side; the rows above are its parts |

The times are those of a cloud machine with four cores and 15 GiB of memory, on 2026-12-22, once
the first builds are made, unless a row names another. The first quick check of a checkout builds
everything, and takes four and a half minutes past its downloads. The first check that runs a test
on real Wine has Docker build ya-line's overlays of the Runtimes besides, twelve minutes, nine of
them downloads from Ubuntu's snapshot service. A machine with more cores runs more tests at once.

`scripts/check --plan` before any mode prints the parts and the tests it would run, and what each
quick test file leaves out, and runs nothing.

## How a check runs

A check is a set of parts, builds, lints and tests, each with what it runs, what it reads and the
parts it waits for (`scripts/checks/parts.mjs`). They run side by side, at most as many at once as
the machine has cores, three at least, beside the tests, which have a rule of their own (below). The
tests wait much of their time, for a window or a program: so they and what they need start first,
and the lints and the browser's tests, which give way to them, fill the processors meanwhile. A part
that fails keeps only the parts that wait for it from running, so that one run names everything that
is wrong, as its last words. Each part writes to a log of its own, in `check-logs` in Cargo's target
directory. A part that has not ended after half an hour is ended, with every process it started, and
fails; an interrupt ends all of them so.

- **What passed is not run again.** A part that passed is left out of the next quick checks for as
  long as the files it reads, its commands, Node and Rust are the same: a change to ya-line runs
  none of the browser's tests, and a change to the Launcher's frontend none of Rust's lints and, of
  the tests, only those that read the frontend, which are the Launcher's and those whose sources
  name a file under `launcher/src/`. A pass in the whole check counts too, though eight of the quick
  test files run there on the static build alone; and so does a pass on files that changed since and
  are as they were again, as after a change taken back or on another branch, of the last eight kept
  for each part. A part that fails, in whatever mode, has passed on those files no longer, and a
  pass is not kept when a file it reads was written as it ran. The check names what it left out,
  with when it passed (`check-passed.json` in the target directory). `--fresh` leaves nothing out,
  nor does `--whole`; and what `--test` and `--changed` name runs whatever passed before.
- **One at a time.** A second check in the same checkout is refused while one runs, as both would
  write the same builds and logs. A check reads the checkout as it goes: to edit meanwhile, run it
  in a clone of its own.
- **Not as root.** Some tests take a permission away from ya-line, which binds no root: the check
  refuses to run them so.
- **On Ubuntu 24.04 and later**, a test that makes namespaces of its own (`report`) fails until the
  machine's owner lets programs do so, as Ubuntu lets only those an AppArmor profile names: `sudo
  sysctl kernel.apparmor_restrict_unprivileged_userns=0`, until the next start.

## The quick check

`scripts/check` with no argument runs every part that starts no real Wine: the Launcher's packages,
formatting, lints, types, unit tests, build and browser tests; Rust formatting and lints, of the
Stand-in and the packaging checks too; the checks' own logic, this one's and the release check's;
the test selection map (below); the READMEs' tables of desktops, each the one
`scripts/desktop-table` makes from `docs/desktops.md`; and the tests that start no real Wine: every
crate's unit tests, the Bench's, the Launcher window's but `flow` and `guide`, and ya-line's quick
tests (below). It makes no static build and runs no container tests, and no tests in the
documentation of the code: there are none. It builds the Stand-in and fetches the test assets only
because quick tests need them: some serve the Stand-in's installer and the pinned Runtime's archive
from a Bench, and one takes libraries of the archive, once. It needs no Docker: what Docker makes
among the assets, the overlay of the pinned Runtime, built from Wine's source the first time
(`docs/runtime.md`), is for the tests on real Wine alone, and only a check that runs one of them
asks for it.

It also checks that the Launcher window it tests is the one the AppImage ships. The AppImage builds
the window by itself (`cargo build -p ya-line-launcher`), the checks with the workspace's other
packages and the development dependencies (`cargo test --workspace`), and Cargo gives a crate the
features of every package built with it: before this was checked, some crates the window is made of
had fewer features in the AppImage. The Launcher's manifest asks for the features ya-line's and the
Bench's dependencies turn on in them, and the check compares the crates and features of the two
builds (`cargo tree`), naming any crate they would build differently.

The browser tests run in one of the window's languages here, and in all of them in the whole check.

## The tests

ya-line's tests are one program, `crates/ya-line/tests/suite.rs`, in which each test file is a
module: one build links it once, in 5 seconds after a change to the library, where a program for
each file took 21. The check runs each test as a process of its own (`suite --exact FILE::TEST`),
with its own log and time, so that one that fails, hangs or leaves something behind touches no
other, and so that a check takes as long as the work divided by the machine, not as long as its
longest file. Each crate's unit tests, milliseconds each, are one process.

They run side by side:

- **The longest first**, by how long each took the last time it passed (`check-times.json` in the
  target directory); a test never timed goes before those.
- **As many as the machine has room for.** At least as many run at once as the machine has cores,
  four at least, a test on real Wine counted as two. More start, each once the processors can have
  worked off the one before it, while less than three quarters of their time goes to work that does
  not give way, more than 2 GiB of memory is available and more than 4 GiB is free where the Benches
  are; at most two and a half times as many as the cores, and sixteen on any machine. More at once
  are done no sooner, as the processors are busy with these, and some fail that pass otherwise; and
  the Benches of all of them share the X displays, of which sway takes none above 32. The check says
  so when memory or the disk, and not the processors, kept it from starting more: a whole check
  writes about 6 GB beside its builds, and took much longer on a disk that had less.
  `YA_LINE_CHECK_JOBS=N` runs N at once, whatever room there is.
- **Each within a limit**: four times what it took the last time, five minutes at least, and ten for
  a test never timed. One that outlasts it is ended, and fails, with a last line in its log that
  says so; the Benches it left are ended too. On 2026-12-19 one test waited four hours for an X
  server that spun and answered nothing, and held the whole check with it.
- **Once more, alone**, with `--again`, which `scripts/check-desktop-suites` takes too: a test that
  failed beside others is run again when all have ended, for at most ten that failed. One that
  passes then is named with a warning and both its logs, as is one that fails again. The release
  check asks for this (below).

A quick test that takes over half a minute, beside everything else, is named at the end, as a
warning: the quick check is to stay quick.

### Which tests start real Wine

`scripts/check-tests` has a line for each test file: whether it is `quick` or starts real `wine`,
and which build of ya-line the whole check tests with it, the `static` one (below) or the
`development` one, which some tests need. A test that starts real Wine, with an install, a Session,
a Prefix or the Stand-in, is not quick; the few such tests of a quick file are named under its line,
and the quick check leaves them out. The check refuses to run while a test file has no line there,
and fails when a name under one is no test of its file, so that no test goes unrun unseen.

A test on real Wine is written for what no cheaper test proves:

- A property a unit test proves is not proven again through Wine for every step, option, kind of
  Bench or distribution.
- What ya-line does around Wine, its records and codes, its stamp, its downloads, what it keeps and
  removes, is tested on a double of Wine (below), in a second or two.
- What needs the application installed starts from the prepared Environment (below). Only a test
  whose subject is an install installs from nothing.
- A scenario that runs in an X11 and a sway Bench runs on sway only the steps whose outcome sway or
  XWayland can change, the X11 Bench proving the rest.
- A test holds one thing, and is a function of its own: a file whose one test held everything took
  as long as all of it in a row, however many cores were idle.
- It waits for what is to happen, never for a time to pass. Only what is *not* to happen is waited
  for by the clock, for as short as shows it.
- What it has to see while something is under way stays until it has seen it: a fake that is to be
  slow waits for the test to let it go on, as a scripted command of the window's fake `ya-line` does
  at a `hold`, and never for a time. A test on a busy machine looks late.

## The selection

`scripts/check --changed` takes the paths changed since BASE (the branch's upstream unless named),
committed or not, untracked ones included, and asks `scripts/check-select` which of
`crates/ya-line/tests/*.rs` they can affect; those run whole, beside the quick check.
`scripts/check-map` says it, a path prefix a line, with the test files a change under it can affect:
the longest prefix that matches a path decides, a path no line matches selects every file, and a
changed test file selects itself. Writing alone (`docs/`, the READMEs) selects none; the rest of
ya-line, the Bench, the Stand-in and the build select every file. The check names the selected tests
that this run cannot run, as they need the static build, Docker, a desktop image or LINE.

The map is narrow only where an area is exercised by a few files, and it never leaves a file
unselected for good: the whole check runs every file, before a release. A new test file is selected
by every change under `crates/ya-line/` until a line names it for a narrower area. The check tests
the map (`scripts/check-select --self-test`): every name it gives is a test file, an unknown path
selects every file, and writing alone none.

## The static build and the container tests

The whole check makes a static build of ya-line, as the AppImage ships, and runs on it every test
that does not need the development build. It is a release build in all but two things, which
`static-check` in `Cargo.toml` says: nothing is optimised across the crates, and after a change only
what changed is built again. So it takes seconds after a change, where a release build took all four
cores of a machine for a minute on 2026-12-22, with over a hundred tests waiting for it. The release
build itself is what the AppImage's tests and the Fresh-install runs test, in the AppImage that
ships.

The container tests (`doctor_containers`) run that build's Doctor in containers of other
distributions, so they need Docker. When it does not answer, the whole check leaves them out, and
says so among what it left out and in its last words; the release check then counts it as failed.

## The prepared Environment

Most of ya-line's tests on real Wine need the Stand-in installed and look at nothing an install
does. They start from `Fixture::prepared` (`crates/ya-line/tests/common/prepared.rs`): a copy of an
Environment that `ya-line provision` installed once, in a Bench of its own, which `ya-line
provision` then makes ready for the test's Bench, as it makes ready any Environment moved to another
place. The Prefix and the application stay as installed; the font configuration and the links to the
fonts, the handler of links in Wine's browser list, the Shared folders and the scale follow the new
Bench. That takes a few seconds where an install takes about half a minute. ya-line has no second
way into its Provisioning for the tests, and `tests/prepared.rs` holds a copy made ready equal to an
Environment installed in a Bench of the same kind, X11 and sway: its Provisioning made no Prefix and
ran no installer; a further Provisioning finds every step satisfied in both; both Prefixes have the
same DPI; `ya-line status` and `ya-line doctor` say the same of both, but for what is each Bench's
own, the Environment's paths and the X display; both hold the same files, but the font links and
caches named after paths; and nothing in the copy, no file's bytes and no link's target, names the
Bench the template was made in. It holds so in an X11 Bench whose X server declares 192 DPI too,
where `scale`'s X11 test starts: the template is made at the X server's default, and the copy's
Provisioning gives the Prefix the Bench's DPI, as it does any Environment's.

What installs from nothing: the tests of Provisioning, of an install cut short and of a Session that
begins with one; those that read what a first install leaves (the installer's and the fonts'
downloads, the installer kept from them, `stamp=fresh`, the provisioning log); `scripts/check-line`;
and the Fresh-install runs.

- **The template**: the Environment as Provisioning left it, but its caches, which name the Bench it
  was made in and which fontconfig and Wine make again, and its stamp. Without a stamp the copy's
  Provisioning is its first: it decides the font downloads by the Host's fonts and stamps the
  Environment fresh, as for an Environment installed in that Bench.
- **What copies share**: Wine's own programs, libraries and language tables, nearly all of a
  Prefix's 630 MB. A copy links to the template's, which are read-only, so that it takes a few
  megabytes and a moment, and so that nothing written through a link changes the template or another
  copy. No link leads from the store into another file system or mount, as into the check
  container's `/tmp`, where the Benches are: the check then has those files copied there once
  (`YA_LINE_TEST_SHARED`), and the copies link to that. Under `cargo test` alone each copy has its
  own there. A test that has its Prefix updated, as a Repair or another Runtime does, starts from
  `Fixture::prepared_for_updates`, whose files are its own. Everything else is copied, the registry
  among it, which Wine rewrites in place.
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
  short left half made is thrown away. The check makes the templates its tests need before those
  tests, by two tests that do nothing else. The whole check starts from an empty store of its own
  and removes it as it ends, so it never uses a template an earlier run made; the store in the
  target directory serves the other modes of `scripts/check` and `cargo test`.
  `scripts/check-desktop-suites` shares one store, and the Managed runtime, between the containers
  of a run, made in the desktop's own image and Bench (`docs/desktops.md`).
- **The key**: a template is made again when anything changes that it depends on and a copy's
  Provisioning would not put right: the binary under test and the Stand-in's installer, by their
  SHA-256; the Runtime its Prefix was made with, by its `wine.inf`, which a Prefix is brought up to;
  the Host's fonts as fontconfig lists them, which decide the font downloads; and the Bench kind.
  Every Bench that takes a copy sees the fonts the tests know, those of the check container, and no
  other of the Host's (`known_fonts_alone` in `tests/common/fixture.rs`). A Bench that gave a key of
  its own would have the template made again, in place of the one the tests beside it use: an
  install each time, and a test that fails now and then. The whole check names a test that did, as a
  warning.
- **Installing from nothing**: `YA_LINE_TEST_FRESH=1` has every prepared Fixture install the
  Stand-in from nothing, to tell a fault of the copy from one of the test: `YA_LINE_TEST_FRESH=1
  scripts/check-in-container scripts/check --test tray`. `scripts/check-in-container` and
  `scripts/check-desktop-suites` pass it on.

## The double of Wine

Much of what ya-line does around Wine depends on nothing Wine does: its records and codes, its
stamp, its downloads, what it removes and keeps, what it does after a kill. A test of that
provisions on ya-line's double of Wine (`crates/ya-line/tests/assets/wine-double.rs`): a program of
the standard library alone, which the tests build with `rustc` into `wine-double` in Cargo's target
directory, once for its source, the Stand-in's version and the compiler
(`tests/common/wine_double.rs`), and choose as a user chooses a Wine at a path, `ya-line runtime use
PATH`: ya-line has no test mode. It is named `wine`, as ya-line counts among a Prefix's processes
only those whose executable's name starts so (`procs::of_prefix`). It answers `--version`; its
`wineboot` makes a bare Prefix as the pinned Runtime makes one, in what ya-line reads of it; its
`reg add`, `reg query` and `reg import` write and read the registry's files in the wine server's
format, at once; it runs the Stand-in's installer, told by its bytes, doing what that installer
does, and Notepad, which waits until it is stopped, each as a process whose command line begins with
the program's Windows path, as Wine's do; any other Windows program it cannot run, and ends with 1.
It writes each value it sets or removes to the file `YA_LINE_WINE_DOUBLE_LOG` names. A Provisioning
on it takes a second or two.

`tests/wine_double.rs` holds it to the pinned Runtime on real Wine: in one Bench, two ya-line roots
provision the Stand-in from nothing, one on the double and one on the pinned Runtime, both chosen by
path so that ya-line decides alike for both. Both must leave the same answer from every step's
check, as the first Provisioning reports them, as a second finds them and as Doctor does; the same
values, as ya-line reads them, of everything the double's log names as set or removed; and the
application as the App profile's checks see it; and a Windows program that fails ends with a status
that is not 0 on both. Without that test, a test on the double proves nothing about ya-line on Wine.
What only Wine shows stays on Wine at least once: the Prefix `wineboot` makes, registry changes that
hold once the wine server ended, a kill while Wine makes the Prefix or changes its registry, the
installer's own process, the menu builder, the install from end to end, one Repair, one Reinstall
and one Wipe with the install after it.

A test on the double says in its comment why the double suffices, and where what it does not show
is proven on Wine: in `provision.rs`, a directory in the Prefix's place, the kills while the
installer downloads and after it finished, the download cut short, the Prefix an interrupted run
was making, the stamp, and each failure's code; in `reset.rs`, a Wipe cut short; in `doctor.rs`,
what is missing before Provisioning, and the blockers once the provisioning lock is held; in
`desktop.rs`, the Wipe of the desktop's folders; and in `report.rs`, the logs' folder, named and
opened.

## What the Popup watch saw

The Popup watch's decisions about Popups, menus and Shadow windows are tested without a display: the
unit tests of `crates/ya-line/src/popups/decide.rs` replay records of what the watch saw and hold
what it decides, in milliseconds, in the quick check. A Bench run writes such records while
`YA_LINE_TEST_WATCH_RECORDS` names a folder: each Fixture's Supervisors write there what their watch
saw, a file for each Bench (`YA_LINE_POPUP_WATCH_RECORDS`, `docs/session.md`), as in
`YA_LINE_TEST_WATCH_RECORDS=DIR scripts/check --test notifications`. Whether Wine and a desktop
still show what the records hold, only the Bench tests show; they stay.

## The release check

`scripts/release-check` runs, from the Host, what answers whether this can be released: the whole
check (`scripts/check --whole`) in the check container; the build of both AppImages and of every
desktop image; the plain AppImage's tests (`scripts/check-appimage`); a Fresh-install run of the
plain AppImage on every distribution of `container/desktop/images`; and each desktop's own Bench
tests and ya-line's tests on it. The Wipe and the install after it run in one of the Fresh-install
runs alone, Ubuntu 22.04's, as what they prove depends neither on the distribution nor on the
variant (`--no-wipe` leaves them out of the others). The full AppImage holds the same programs as
the plain one and the Runtime's archive besides: what is its own, the Runtime installed from that
archive with no route to its address and a Session that outlives the deleted AppImage, its
Fresh-install run on Ubuntu 22.04 proves, the one run of it.

A part waits only for the parts it needs, which `--list` names with each part's command and limit:

- the whole check first, alone;
- then the AppImages' build beside the desktop images': the build takes every core, which the parts
  after it, Benches with waits of their own, would feel, and the desktop images are built once,
  where each part that runs in one would otherwise build its own distribution's as it starts, some
  the same image at once;
- then all the rest side by side: the AppImage's tests, the five Fresh-install runs, and the three
  desktops, each desktop's Bench tests before its suites.

At most `--jobs N` parts run at once, four by default and no more than the cores: each part is a
desktop or a Bench with Wine, and more at once risks the machine's memory. `--from PART` starts at
one, the parts before it counted as not run, or as passed earlier when one did (below), and a part
that waits for one of them starts as if it had passed. Once a part fails, no other starts, and the
parts running end, each with its log. An interrupt (SIGINT, SIGTERM or SIGHUP) ends the parts
running, which keep their logs, and starts no other; a second ends them at once. One release check
runs at a time in a checkout, as two would share its builds and stores.

- **Time limits.** A part that waits for what never comes must not hold the release check. Each may
  take three times what it took on 2026-12-18, fifteen minutes at least; the whole check two hours,
  as it ends what hangs in it by limits of its own (above); the desktop images, never timed, an
  hour, as built from nothing they download four desktops. A part that outlasts its limit is ended:
  a TERM to its process group, and a KILL after 120 seconds if it has not ended
  (`YA_LINE_RELEASE_GRACE`), time enough for a Fresh-install run to end and remove its container,
  which it does within 60. The part fails as timed out, its log ending with a line that says so.
  `--limit SECONDS` gives every part that limit instead, and `--limit 0` none.
- **Containers.** Each part's commands get a label for the containers they start,
  `ya-line.release-check=<run>/<part>` (`YA_LINE_CONTAINER_LABEL`), which the check container
  (`scripts/check-in-container`), the desktop containers of `scripts/check-desktop-suites` and
  `scripts/check-desktop-bench`, and a Fresh-install run's container carry. Once a part was ended,
  by its limit or an interrupt, the containers with its label are removed: one whose docker client
  was killed with the part runs on otherwise, a hung test in it for good. The label names one run
  and one part, so that no other part's container is touched, nor another run's. What a part starts
  besides ends by itself: the AppImage tests' window probes within their own time, Doctor's
  containers after one `ya-line doctor`, and the AppImages' build containers, whose docker clients,
  in the part's own process group, pass the TERM on.
- **The three desktops share one store of Managed runtimes** (`YA_LINE_DESKTOP_RUNTIMES`,
  `docs/desktops.md`), made empty before the parts start and removed after they end. The first suite
  that needs the Runtime installs it, under ya-line's install lock, a file lock that holds across
  containers, and a suite that needs it meanwhile waits for that install: side by side, what is
  saved is the work and the room on disk of two installs, and the install's time for a desktop whose
  suites start after it.
- **What passed on a commit is taken up.** Each part's result is kept with the commit it ran on, in
  `target/release-check/results/<commit>/<part>`: passed, failed or interrupted, when it ended, how
  long it took, its log, and what else it depends on. A later run on the same commit takes up each
  part that passed, as passed earlier at the time it ended, and runs the others: a failure costs
  what failed and what waits for it, not the whole release check again. `--fresh` runs every part
  again. What a result says applies to the commit alone, so a tree with changes not committed,
  anything tracked that changed or a new file nobody ignores, at a run's start or as a part ends,
  keeps its results apart in `<commit>-dirty/`, where no run takes one up, and takes up none. A
  result is taken up only while what it depends on beyond the commit is as it was when the part
  passed: for the AppImages' build, their checksums, the addresses the build carries and the image
  they are built in, so that no part run now tests an AppImage built from another commit; and the
  desktop images, for every other part but the whole check, as a build with `--refresh` changes them
  on the same commit.
- **Ubuntu's packages.** The AppImages carry copies of the packages of the image they are built in,
  as they were the day it took them. The release check warns when that is over thirty days ago, and
  `scripts/build-container --refresh` takes today's.

### Tests that fail under load

The whole check runs as many tests side by side as the machine has room for, and a desktop's suites
up to four whole desktops, and a test on real Wine can fail under that load and pass alone: a wait
that load outlasts, or a race. So the release check has both run each test that failed once more,
alone, once all others have ended (`--again`, above). One that passes then is reported in the
summary as failed under load, passed alone, with its log under load and its log alone, and its part
counts as passed with a warning: in the table, as the run's last word, and again in each later run
that takes it up. One that fails alone too fails the part. Nothing else runs again: not a build, a
lint, the Launcher's browser tests, a Fresh-install run nor the AppImage's tests. `--strict` turns
the rule off, and takes up no part that passed by it.

Whether it hides real failures: it can hide a fault that shows only under load, a race in ya-line
itself, which a user's busy machine can meet too. Several were found so: the Tray bridge read an
icon only after a change of it, and gave up an icon that another tray had taken over, when it
learnt of that late; the Popup watch marked a Popup's Shadow windows after sway had given them the
keyboard, came to a call's window after i3 or sway had tiled it, to the main window after Wine had
put it in full screen, and to an application's own full screen after its end; and Wine leaves an
icon empty that it docks again (`docs/known-issues.md`). So it never passes a test silently: the
warning names each with both logs, to be read before a release, and a test that keeps failing under
load gets an issue of its own. What it saves is a whole check again. On the desktops it is GNOME's
that needs it: with several side by side, a window that draws its own frame stayed unmaximized in
one run of six, in 1.1.0 as in 1.1.1.

### The summary

It writes `target/release-check/<UTC time>/summary.md`: each part passed, passed with a warning,
passed earlier, failed, timed out, interrupted or not run, with its time and its log; the tests run
again alone, with both logs of each; the time of the whole by the clock, and the parts' times added
up; the commit, ya-line's version, the recommended Runtime, the AppImages by their checksums, and
each image the result applies to, the build image with the day of its packages; where the results
are kept; and, as pending, what no part proves: real LINE from a new Environment
(`scripts/check-line`) and in a Fresh-install run, real LINE after a person logs in, calls,
Hyprland, which has no Bench yet, and the previous release's AppImage updating itself to this one
(`scripts/check-appimage-update`).

### Its self-test

The quick check holds the release check's own logic (`scripts/release-check --self-test`): a copy of
the script in a git repository of its own runs parts that are short commands, given in a file
(`YA_LINE_RELEASE_PARTS`), and what each run did is held to what it should have done: which parts
run side by side and which wait, what a failure, an interrupt and a limit end and leave, what a
later run takes up and what makes it run a part again, and how tests that ran again alone are
reported. It also holds the words it reads in the whole check's log to those `scripts/check` prints.
