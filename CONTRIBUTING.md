# Contributing to ya-line

How to build ya-line, check a change, and add to it. For using it, see `README.md`.

## Before you start

- `CONTEXT.md` is the project's vocabulary: Environment, Prefix, Runtime, Session, Supervisor,
  Bench, Stand-in and the rest. Use its terms in code, tests, commits and issues.
- `docs/adr/` holds the decisions that look odd until you know why; read the ones your change
  touches. `docs/research/wine11-integration.md` holds what Wine provides for the tray,
  notifications, input methods, scaling and helper processes. `docs/ui-guidelines.md` governs the
  Launcher window.
- Reports and requests go to GitHub Issues. The maintainer keeps the working tickets and specs
  outside the repository (`docs/agents/issue-tracker.md`).

The rules every change follows:

- English in everything committed: code, comments, docs, commit messages, issues.
- The repository is for readers. Nothing that describes one person's machine goes in: names, user
  names, home paths, host names, local configuration. Fixtures use invented values.
- LINE is sealed (ADR 0002): ya-line integrates from outside LINE's processes and changes none of
  its files.
- Structural signals only (ADR 0006): window classes, counts and states. The titles and pixels of
  LINE's windows are Content: no code reads them, no log holds them, and nobody screenshots them.
- Develop and test against the Stand-in. Real LINE is used only where a ticket says so.
- GUI and Wine tests run in a Bench, never on the desktop you work in. Stop only the processes you
  started, by process id.
- A pull request is checked by GitHub with the same scripts you run (`docs/ci.md`); run the quick
  check before you push all the same, as it names what is wrong in a minute.
- Commits read `component: why`, one logical change each.
- A contribution is made under the licence of what it changes: the MIT licence of the project
  (`LICENSE`), or, for the patches to Wine in `packaging/runtime/patches/`, Wine's licence, the LGPL
  2.1 or later.

## Building

### The toolchains

On Debian or Ubuntu (other distributions have the same tools under similar names) you need:

- Rust 1.89 or newer with the `x86_64-unknown-linux-musl` target and the musl C toolchain, as
  `ya-line` is built as a static binary, and the `x86_64-pc-windows-gnu` target with MinGW-w64 for
  64-bit and 32-bit Windows, for the Stand-in and the Runtime tests.
- Node.js 22 with npm, for the Launcher window's frontend, and Playwright's Chromium for its
  browser tests.
- The libraries the Launcher window links against, which Tauri lists for Linux.
- For the tests that run Benches and drive the real window: an X server, i3, sway with XWayland, a
  session bus, `tauri-driver` and `WebKitWebDriver` (`docs/bench.md` lists the rest).
- The distribution's Wine (`wine64`), which one Provisioning test uses as a System runtime.
- Docker, for the tests on real Wine alone, which the quick check leaves out: it builds ya-line's
  overlay of the pinned Runtime, once (`docs/runtime.md`).

```bash
rustup target add x86_64-unknown-linux-musl x86_64-pc-windows-gnu
sudo apt-get install musl-tools build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev xvfb i3-wm sway xwayland foot wtype dbus x11-utils xdotool locales webkit2gtk-driver gcc-mingw-w64-x86-64 gcc-mingw-w64-i686 curl wine64
cargo install tauri-driver --locked
npm --prefix launcher ci
npx --prefix launcher playwright install chromium
```

### The containers

A Host that lacks some of these, as distributions that package no `WebKitWebDriver`, runs the
check in the check container instead: Ubuntu 24.04 with every tool the check uses
(`container/check.Dockerfile`, which is the complete list). It needs only Docker on the Host; the
first run builds the image `ya-line-check:24.04`, and Playwright's Chromium is installed once into
the container's home:

```bash
scripts/check-in-container npm --prefix launcher ci
scripts/check-in-container npx --prefix launcher playwright install chromium
scripts/check-in-container
```

Any other command runs in it the same way, such as
`scripts/check-in-container scripts/check --test paths`.

Release builds run in the build container instead (`container/Dockerfile`, made by
`scripts/build-container`): Ubuntu 22.04, so that nothing built there needs a glibc newer than
2.35, the oldest ya-line supports. Behind an intercepting proxy, set `YA_LINE_BUILD_EXTRA_CA` to
its certificate authority (`docs/stand-in.md`).

### The programs

```bash
cargo build -p ya-line                                                # a development build
cargo build --release -p ya-line --target x86_64-unknown-linux-musl  # as it ships, static
```

The static build lands in `target/x86_64-unknown-linux-musl/release/ya-line`. The Launcher window
embeds its built frontend, so build that first (`npm --prefix launcher run build`): a Rust build of
the Launcher refuses a frontend older than its sources. `docs/launcher.md`, "Running it", shows how
to run the window in a browser against a fake ya-line, or as the real window.

The Stand-in, ya-line's Windows test program, lands in `target/stand-in/`:

```bash
scripts/build-stand-in          # in the build container
scripts/build-stand-in --here   # with this machine's Rust and MinGW-w64, as scripts/check does
```

### The AppImage

```bash
scripts/build-appimage
```

builds both variants, the plain one and the full one that carries the Runtime, from the
checkout's last commit, all of it from source, in the build container: changes not committed are
not built, and it says so. `scripts/build-appimage COMMIT` builds another commit. The images land
in `target/appimage/`, each beside its SHA-256, the places its build fetched from and the libraries
it takes from the Host. The build fetches nothing of LINE's. The address the image fetches the
Compatibility list from is the build's configuration, `YA_LINE_COMPATIBILITY_URL`; without it the
image fetches no list (`docs/compatibility.md`). How it is built and what it may carry:
`docs/appimage.md`.

## Checking

`docs/checks.md` is the source; in short:

| When | Command | Time |
|---|---|---|
| For each change, and before every push | `scripts/check`, the quick check: every part and test that starts no real Wine, but the parts that passed before on the same files | a second to a minute and a half |
| While working on a change | `scripts/check --changed [BASE]`: the quick check, then the test files the changes since BASE can affect | the quick check and those files |
| A change to how ya-line meets Wine or a desktop, or a fault only a test on real Wine shows | `scripts/check --test NAME...`: those tests, a file (`tray`) or one test of it (`tray::NAME`), with the builds they need | seconds to a minute or two |
| Before a release, when the maintainer asks | `scripts/release-check`: the whole check (`scripts/check --whole`, every part and every test file), both AppImages and their tests, the Fresh-install runs on every listed distribution, and each desktop's Bench and suites | not timed as a whole yet; the whole check in it takes 8 minutes on four cores |

`scripts/check --plan` before a mode prints what it would run, and runs nothing. A part that fails
keeps only the parts that wait for it from running, so one run names everything that is wrong, as
its last words, and exits non-zero; each part and each test has its log in `target/check-logs`. The
check refuses to run as root, which no test of a missing permission binds. The release check's parts
also run one by one (`scripts/release-check --list`): `scripts/check-appimage`,
`scripts/fresh-install-run DISTRIBUTION` (`docs/fresh-install.md`), and
`scripts/check-desktop-suites` and `scripts/check-desktop-bench` with `gnome`, `xfce` or `kde`
(`docs/desktops.md`).

A test asserts what is visible from outside the program: records, the exit status, windows by class
and state, objects on a private session bus, files in a directory of its own. A test on real Wine
takes ten seconds to a minute, where a test on the double of Wine takes one or two, so such a test
is written only for what no cheaper test proves (`docs/checks.md`, "Which tests start real Wine").
Each test is a function of its own that holds one thing: the check runs each as a process of its
own, side by side with the others, so what one test does in a row takes that long however many
cores there are. A new test file of ya-line is a module that `crates/ya-line/tests/suite.rs` names;
it gets a line in `scripts/check-tests`, which says whether it is quick or starts real Wine and
which build the whole check tests with it, and one in `scripts/check-map` when a narrower area than
all of ya-line selects it. The check refuses to run while a test file is missing from either of the
first two.

These documents are generated, and the quick check fails while one differs from what makes it:

| Document | Made by | Run after a change to |
|---|---|---|
| `docs/error-codes.md` | `cargo run -q -p ya-line -- codes --markdown > docs/error-codes.md` | `crates/ya-line/src/codes.rs` |
| `docs/doctor.md` | `cargo run -q -p ya-line -- doctor --markdown > docs/doctor.md` | `crates/ya-line/src/doctor/` or a code a check uses |
| The table of desktops in `README.md`, `README.zh-TW.md` and `README.ja.md` | `scripts/desktop-table --write` | the matrix in `docs/desktops.md` |

Real LINE runs only where a ticket says so: `scripts/check-in-container scripts/check-line`
provisions and starts it in an X11 and a sway Bench until its login window shows, which downloads
LINE's installer once.

## Benches

A Bench is an isolated desktop session for tests: its own home, session bus and display, invisible
to the desktop you work in, with fakes that record what reaches the tray, the notification service,
the opener, the file manager and every download server. Its kinds are `x11` (i3 on Xvfb) and `sway`
(headless sway with XWayland), which the check container runs, and `gnome`, `xfce` and `kde`, each
in its desktop's own image with the desktop's own services. A test starts one with the `bench`
library (`bench::Bench::start`); a shell runs a command in one:

```bash
cargo run -p ya-line-bench -- run --kind x11 -- xwininfo -root
cargo run -p ya-line-bench -- run --kind sway --vnc   # stays up for a person to attach by VNC
```

`YA_LINE_BENCH_VNC`, or `YA_LINE_CHECK_VNC` with `scripts/check-in-container`, lets a person watch
a test run without disturbing it. Teardown stops everything a Bench started, by its pidfd, and
removes its directory. More: `docs/bench.md`.

## The Stand-in

The Stand-in imitates what a desktop sees of LINE: its windows, Popups and Shadow windows, its tray
icon and its states, its installer, its helper processes, a link it opens, a file it saves. Tests
drive it through a control interface, in a Bench, on the Managed runtime, through the same install
and start paths LINE takes. Its sources are the Windows workspace `standin/`; its App profile is
`crates/ya-line/src/profile/stand-in.toml`, beside LINE's `line.toml` (`docs/app-profile.md`).
What it imitates, and how to drive it: `docs/stand-in.md`.

## Adding a Doctor check

A check looks at the Host or the Environment and changes nothing (`docs/doctor.md`).

1. Its code, in `crates/ya-line/src/codes.rs`: `host/...` or `environment/...`, beside its area's
   other codes, with an English message that is the finding when it fails and a remedy, each one
   sentence. A code is stable once released.
2. Its function, in `crates/ya-line/src/doctor/host.rs` or `environment.rs`: it takes the shared
   `Context` and returns its findings, passed, failed, unknown when it cannot tell, or skipped where
   it does not apply. A remedy that installs something names the packages for each distribution
   family (`distro::Package`), and the finding carries them.
3. Its entry in `CHECKS`, in `crates/ya-line/src/doctor/mod.rs`, Host checks first: the code, the
   severity, one sentence on what it looks at, and the packages. A blocker stops every Provisioning
   before it downloads anything, so only a check that is sure is one.
4. Its words in `launcher/src/i18n/{en,zh-TW,ja}.json`: the code's message and remedy under
   `error.codes`, and the check's name under `doctor`. The installation guide's "Your computer" page
   shows every Host check but those another page shows (`ELSEWHERE` in
   `launcher/src/composables/doctor.ts`).
5. The documents again: `docs/doctor.md` and `docs/error-codes.md` (above).

Guarded by: the registry's unit tests in `codes.rs` (unique, well-formed codes, an area kept
together, a translated message and remedy in each language, `docs/error-codes.md` current) and in
`doctor/mod.rs` (one code a check, `host/` or `environment/`, `docs/doctor.md` current);
`crates/ya-line/tests/launcher_words.rs` (a name for each check); `launcher/tests/unit/i18n.test.ts`
(the three translation files have the same keys). Prove the check in
`crates/ya-line/tests/doctor.rs`: it passes in a Bench that has what it looks for and fails for its
reason in one that lacks it. When the Fresh-install runs need a package that a distribution's
default desktop lacks, it goes on the `ya-line` line of its package manager in
`container/desktop/images`, and `doctor.rs` checks that Doctor's remedies name it.

## Adding a Provisioning step

A step brings one part of an Environment to the state this build of ya-line expects
(`docs/provisioning.md`).

1. A type that implements `Step` in `crates/ya-line/src/provision.rs`: its `id`, as records name
   it; `check`, quick and changing nothing, which says satisfied, needed with why, or cannot tell;
   `apply`, idempotent and safe to interrupt and run again, which reports progress through `out`
   and fails with a code of its own (`provision/...` in `codes.rs`) and a reason that holds no
   path; and `changes_prefix` false when it leaves the Prefix alone. Under Repair (`cx.repair`) it
   does in full what it would do for an Environment it never made ready.
2. Its place in `steps()`, in order: the engine checks every step first, applies only those that
   need it, and checks again a later step an earlier one can undo.
3. What it needs of the Host, as a Doctor check (above).
4. Its words: its name under `steps` in the three translation files, and, for a new code, its
   message and remedy; a new kind of progress needs its name under `progress.step`.
5. Its row in `docs/provisioning.md`'s table of steps, and `docs/error-codes.md` again.

Guarded by: `crates/ya-line/tests/launcher_words.rs` (a name for each step, as LINE's profile, which
has every step, lists them); `crates/ya-line/tests/provision.rs`, whose `STEPS` is the order a
first Provisioning reports, and whose second run must find every step satisfied and change
nothing; and `crates/ya-line/tests/reset.rs`, whose Repair test damages each step's work and
expects Doctor to find each such step needed, then Repair to put it back. Those two start real
Wine: run them with `scripts/check --test provision reset`. Doctor reports every step's check by
itself (`environment/step`), and the tests' prepared Environment is made again when the binary
changes (`docs/checks.md`).

## Adding a settings tab

The settings' tabs are General, Notifications, Input, Display, Files, Runtime, Maintenance
and About (`docs/launcher.md`). A tab is one component that reads the status and runs `ya-line`
commands through the adapter; it performs no operation itself (ADR 0001).

1. Its entry in `TABS`, in `launcher/src/settings/tabs.ts`, in the order the settings show it: its
   id and an icon of `@mdi/js`.
2. Its content, `launcher/src/settings/tabs/<Name>Tab.vue`, which the settings find by its file
   name, with the adapter as its `adapter` property and the status as its `status` property, which
   it only reads. A tab without the file says its settings are not available yet.
3. Its label under `settings.tabs` and its words in the three translation files. Follow
   `docs/ui-guidelines.md`: stock Vuetify components, a disabled control that says why, nothing
   shown that ya-line has not reported.
4. Each setting it holds, in `SETTINGS` in `crates/ya-line/src/config.rs`: the key, the values it
   takes, its default, whether a change waits for the application to restart, and one sentence on
   what it does. The tab reads and writes it with `ya-line config get` and `ya-line config set`
   (`launcher/src/composables/setting.ts`); a change made while the application runs and marked
   for a restart shows that it waits for one.
5. Its section in `docs/launcher.md`, "The settings".

Guarded by: `launcher/tests/unit/tabs.test.ts` (the tabs in order, and no content file whose name
matches no tab); `launcher/tests/e2e/settings.spec.ts`, whose list of tabs is the settings' and which
tells the filled tabs by their files; `launcher/tests/unit/i18n.test.ts` (the three translation
files have the same keys, none empty); and `config.rs`'s unit tests, by which `ya-line config set`
refuses a value its kind does not take. Write the tab's browser tests in each of the three
languages against the fake adapter (`docs/launcher.md`, "The adapter"), and a test of the real
window (`launcher/src-tauri/tests/settings.rs`) for what only the real window shows.

## Where things are described

- The records every command prints: `docs/records.md`; error codes: `docs/error-codes.md`;
  Doctor's checks: `docs/doctor.md`.
- The Launcher window: `docs/launcher.md`; the first-run notice: `docs/notice.md`.
- Runtimes: `docs/runtime.md`; the Compatibility list: `docs/compatibility.md`; Provisioning:
  `docs/provisioning.md`; App profiles: `docs/app-profile.md`.
- Sessions and the Supervisor: `docs/session.md`; input methods: `docs/input.md`; fonts:
  `docs/fonts.md`; the display scale: `docs/scale.md`; links, folders and files opened on the Host:
  `docs/handoff.md`; Shared folders: `docs/folders.md`; the menu entry and start on login:
  `docs/desktop.md`.
- The reset levels: `docs/reset.md`; the Diagnostic report: `docs/report.md`.
- The Stand-in: `docs/stand-in.md`; Benches: `docs/bench.md`; the AppImage: `docs/appimage.md`;
  Fresh-install runs: `docs/fresh-install.md`; desktops: `docs/desktops.md`; checks:
  `docs/checks.md`.
- What does not work as on Windows: `docs/known-issues.md`.
