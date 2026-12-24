# The AppImage

ya-line ships as an AppImage for x86_64 in two variants, built together from one checkout. Both
carry `ya-line`, built statically with musl, the Launcher window with the GTK and WebKit libraries
it needs, and ya-line's overlay of each Runtime it patches (`docs/runtime.md`, ADR 0009).
`ya-line-VERSION-x86_64.AppImage` downloads the Runtime the first time a user installs
(`docs/runtime.md`); the full variant, `ya-line-VERSION-full-x86_64.AppImage`, for slow or metered
connections, carries the recommended Runtime's archive as well, and unpacks it from itself into the
data folder instead. Everything else is the same. A release names them `ya-line-x86_64.AppImage` and
`ya-line-full-x86_64.AppImage`, without the version, as an update replaces the file where it is
(`docs/update.md`).

## Building it

```bash
scripts/build-appimage
```

The script builds the image from the checkout's last commit, all of it again from source, in the
build container (`container/Dockerfile`): Ubuntu 22.04, so nothing the image carries needs a glibc
newer than 2.35, the oldest ya-line supports. The commit's own `scripts/build-container` makes the
container from the commit's own Dockerfile, with Docker's classic builder; Docker is all the Host
needs. Changes not committed are not built, the build container's included, and the script says
so; `scripts/build-appimage COMMIT` builds another commit. Both images land in
`target/appimage/`, each beside its SHA-256 checksum, the places its build fetched from
(`*.inputs.txt`), and the libraries it takes from the Host (`*.host-libraries.txt`): every library
a file in the image needs that the image does not carry, by the name it asks for. The build prints
the size of each.

The build runs in two containers.

1. **Fetching.** `packaging/check` (`ya-line-package inputs`) reads where the build fetches from:
   the crates of `Cargo.lock`, the npm packages of `launcher/package-lock.json`, the archive of the
   Runtime the manifest recommends (`crates/ya-line/src/runtime/manifest.toml`), which the full
   variant carries, and the Wine source of each overlay, the addresses, the pulled images, the
   images built on and the tools' own downloads of `container/Dockerfile`,
   `scripts/build-container`, `packaging/runtime/overlay.Dockerfile` and
   `scripts/build-runtime-overlay`, and any file that would send Cargo or npm elsewhere
   (`.cargo/config`, `.npmrc`). Every address must be at a place it allows: Ubuntu's archive, its
   snapshots and its image, Rust's and Node.js's downloads, the repositories of the four AppImage
   tools, the releases of Kron4ek's Wine builds on GitHub and Wine's source releases at WineHQ, and
   the crate and npm registries. None may be LINE's. The check needs the build container to run, so
   the container's own downloads come first, from places named in the files the check reads. Its
   tools are pinned, each checked against its checksum. Ubuntu's packages, of which the AppImage
   carries copies, are those of the day the container was built: `scripts/build-container --refresh`
   builds it anew with today's, and the release check says of which day they are. A refused place
   fails the build before any crate or package is fetched and before any image is made. Then the
   crates and packages are fetched, npm's without running any package's scripts, and the Runtime's
   archive and each overlay's source, kept in `target/appimage-cache/runtime/` between builds and
   checked against the manifest's SHA-256 whether they were downloaded or kept. The places and what
   each gave are written beside the image (`*.inputs.txt`): the build fetches nothing of LINE's.

   Between the two containers, the commit's own `scripts/build-runtime-overlay` builds each overlay
   again from the source just fetched, in its own container, which installs its toolchain from
   Ubuntu's snapshot of one day; the build fails unless every file is the one the manifest pins.
2. **Building**, in a container without any network, which the script checks: the frontend,
   `ya-line` and the Launcher window are compiled, linuxdeploy gathers the window's libraries into
   an AppDir, each overlay's files go into `usr/share/ya-line/runtime-overlay/<id>/` at their paths
   in the Runtime, checked against the manifest, the full variant's AppDir is the same with the
   Runtime's archive in `usr/share/ya-line/runtimes/`, checked against the manifest's SHA-256 again,
   the list of what each AppDir carries is made with its licence texts (below), and for each variant
   `ya-line-package appdir` checks the AppDir, appimagetool makes the image, and the image must
   report the version of the commit it was built from (`ya-line 1.1.2+` and the commit's first 12
   hexadecimal digits) and, in `ya-line about`, components of every group of its list, the full
   variant's Runtime too. The build fails at the first step that fails. `ya-line` and `AppRun` go
   into the AppDir after linuxdeploy has run: it sets a library path in every program it finds,
   which breaks the static `ya-line`, and it puts an `AppRun` of its own in front of any other once
   the GTK plugin has added its hook, which would change the environment before `ya-line` records
   it. The Launcher window is built by itself (`cargo build -p ya-line-launcher`); its manifest asks
   for the features the workspace's other packages turn on in the crates it is made of, so that it
   is the window the checks build and test, which the quick check compares (`docs/checks.md`).

Both containers work in `/ya-line-build`, a directory no other build uses, so that the image can be
checked for any path of its build (below). Downloads are kept in `target/appimage-cache/` between
builds; nothing that was built is.

The image installs LINE's App profile unless the user chooses another: `scripts/build-appimage`
builds its `ya-line` with `YA_LINE_DEFAULT_PROFILE=line`, and the build fails unless the image
reports LINE's as the default of `environment.default.profile` (`ya-line config get`). Every other
build of ya-line, a development build and the tests', installs the Stand-in's unless told otherwise,
so that they run against the Stand-in (`docs/app-profile.md`); the tests of the image and the
Fresh-install runs choose the Stand-in's in the configuration, as a user would choose a profile.

The address the image fetches the Compatibility list from is the build's configuration
(`docs/compatibility.md`): `YA_LINE_COMPATIBILITY_URL`, an `https://` address, in the environment of
`scripts/build-appimage`, which passes it on to the build of `ya-line` and then checks that the
image reports it (`ya-line compatibility`'s `address`). Without it the image fetches no list at all,
and the build says so:

```bash
YA_LINE_COMPATIBILITY_URL=https://example.org/ya-line/compatibility-1.json scripts/build-appimage
```

### What it carries, and under which licences

The build lists every component the image carries, each with its version and licence, in
`usr/share/ya-line/components.tsv`, one a line: its group, name, version and licence, separated by
tabs. `packaging/appimage/components.mjs` makes it from the build's own data:

| Group | What | From |
|---|---|---|
| `ya-line` | The crates `ya-line` is made of, Rust's standard library, and musl, which the static `ya-line` links | `cargo metadata` for `x86_64-unknown-linux-musl`: what `ya-line` reaches through normal dependencies, without the procedural macros and what only they reach, which run in the compiler |
| `window` | The crates the Launcher window's program is made of, and Rust's standard library | The same for `x86_64-unknown-linux-gnu`, from `ya-line-launcher` |
| `frontend` | The npm packages whose code the window's page holds | The frontend's build, which lists the packages of the modules its bundle was made of, and of the helpers Vite puts in it, into `dist-packages.json` (`launcher/bundled-packages.ts`); a module of no known package stops the build |
| `library` | Ubuntu's packages whose files linuxdeploy and the GTK plugin gathered | dpkg's records in the build container: of the files a package installed under the name of a file of the AppDir, those that are that file, by its bytes, or by its build ID for a program or library, whose library path linuxdeploy changes; then the one at the same path, else the one that shares the most of its path. Its version, and the licences its copyright file names, or a pointer to the file when it is not machine-readable |
| `image` | The AppImage runtime appimagetool puts in front of the image, and the GTK plugin's hook | The versions `container/Dockerfile` pins |
| `runtime` | Wine: in both variants, `Wine (LIBRARIES, patched by ya-line, REVISION)` for each overlay, by the libraries it holds (`ntdll`, then `ntdll, dwrite`) and its revision (`ya-line2`), as a later revision can hold the same libraries built with more patches; in the full variant, also the Runtime it carries | For an overlay, the manifest's entry of its Runtime, by the folder's name; its licence (LGPL-2.1-or-later), and its source: the Wine release's at WineHQ, with that release's patches in `packaging/runtime/patches/<release>/` of ya-line's source, which must be there. For the carried archive, the manifest's entry, by its file name; its licence (LGPL-2.1-or-later, with the libraries its source bundles under their own terms), and where the source of that build is: Wine's release at WineHQ and the release of the build on GitHub. Either source is a fifth field of its line. A build of patched Wine (Staging, TkG, Proton), whose source the list cannot name, fails the build |

The licence texts go into the image too, in `usr/share/ya-line/licences`: each crate's and package's
licence files from its source, those of its REUSE folder included, or, for one whose source has
none, the standard text of each licence it names, kept in `packaging/appimage/licences/spdx/`;
Rust's own for what a program built with it contains (`COPYRIGHT-library.html` and the standard
library's licences); the AppImage runtime's, with the texts of the libraries linked into it, and the
GTK plugin's, kept in `packaging/appimage/licences/` with where each came from; musl's, from the
build container; Wine's, for an overlay in both variants; and for the full variant those of the
libraries Wine's source bundles too, all kept for the version the manifest pins, which the build
checks
(`packaging/appimage/licences/runtime/wine-version`). Every Ubuntu package's copyright file goes in `usr/share/doc`, where linuxdeploy
puts those of the libraries it gathers. The build fails when a component names no licence or has no
text, when a file of the AppDir is no package's file and not one of ya-line's own or a cache the GTK
plugin makes, or when a package has no copyright file. The list names each Ubuntu package by its
exact version, whose source is in Ubuntu's archive. `ya-line about` reports the list (`docs/records.md`), and the Launcher
window's About tab shows it (`docs/launcher.md`); a ya-line that runs from no image has none and
says so. `node --test packaging/appimage/components.test.mjs` tests the list's making, and the check
runs it.

### The source of what it carries

Each release offers the source of every component the image carries from the same place as its
AppImages, its release page, in one more file, `ya-line-sources.tar` (`scripts/publish-release`):
the licences of some of them, the GPL, the LGPL, the MPL and their kind, ask for it, and offering
all of it leaves nothing to how the list names a licence, which for some Ubuntu packages is only a
pointer to their copyright file. `scripts/build-sources OUT.tar APPIMAGE...` makes it from the
images' own lists: each Ubuntu package's source package at the exact version the list names, from
Launchpad, which keeps every version Ubuntu published; Wine's release from WineHQ, ya-line's patches
of it and the release of the build the full variant carries; the AppImage runtime's source at its
release, with the releases of libfuse, which it links in under the LGPL 2.1, and squashfuse its
build builds in, and the GTK plugin's at the commit `container/Dockerfile` pins; the crates and npm
packages as their registries keep them, and Rust's standard library as Rust publishes its source.
Two pieces have none there, both under licences that ask for none, and the archive names them: the
musl the static `ya-line` links, as Rust's musl target ships it, and the musl, zstd and zlib the
AppImage runtime took from Alpine Linux. `README.md` at its top lists each component, its licence
and the files of its source. ya-line's own source, the scripts that build its overlays of Wine
included, is the release's source code archive, which GitHub makes of its tag.

### The tools, pinned

The build container holds fixed releases of the AppImage tools, each checked against its SHA-256
checksum when the container is made: linuxdeploy `1-alpha-20251107-1`, the GTK plugin of Tauri's
fork of `linuxdeploy-plugin-gtk` at commit `dda522bc`, appimagetool `1.9.1`, and the AppImage
runtime `20251108`, which appimagetool is given instead of downloading one. Tauri's own bundler is
not used: it downloads linuxdeploy and its plugins at build time from moving addresses (a plugin's
`master` branch, a `continuous` release), and its AppRun puts the AppImage's libraries on the
search path of every program the window starts.

To move a pin, change the release and its checksum in `container/Dockerfile` together, build, and
run the AppImage's tests (below).

### What the image may carry

The image must work for any user on any machine. `ya-line-package appdir` fails the build when a
file in the AppDir:

- needs a glibc newer than 2.35, or glibc's private interface, read from the versions the file
  requires in its dynamic section, the way the dynamic loader reads them;
- is a library of the Host's graphics stack: the OpenGL, EGL, GLX, Vulkan, GBM, DRM and video
  acceleration libraries and drivers of Mesa, NVIDIA and libglvnd, the Wayland and X11 libraries
  they speak to the display with, and what the drivers are built against (C++ runtime, LLVM,
  compression, ELF, XML and FFI libraries). The Host's drivers load into the window's process,
  and an older copy found first would break them. The list is `GRAPHICS_STACK` in
  `packaging/check/src/appdir.rs`; the build also gives it to linuxdeploy, which leaves these
  libraries out, in `LINUXDEPLOY_EXCLUDED_LIBRARIES` so that the GTK plugin's own run of
  linuxdeploy leaves them out too;
- names a path of the machine that built it, in its content or where a link leads: the containers'
  `/ya-line-build`, or the Host's home or checkout, which the script passes in (`--forbid PATH`).
  Such a path, like a cache file that names the AppDir where it was built, works there and nowhere
  else. Ubuntu's libraries carry paths of Ubuntu's own builds, under `/build`, which name nothing on
  any machine;
- is a link that leads out of the image, to an absolute path or above the image's root;
- is not for every user: a file not everyone can read, a program not everyone can run, or a
  directory not everyone can open, as when someone else unpacks the image for all users of a
  machine.

## Inside the image

```text
AppRun                            ya-line, static: the entry point
apprun-hooks/                     the GTK plugin's variables for the window
usr/bin/ya-line                   ya-line, static
usr/bin/ya-line-launcher          the Launcher window
usr/libexec/ya-line/start-window  packaging/appimage/start-window: opens the window
usr/lib/                          the window's libraries, GTK's modules, WebKit and its helpers
usr/share/                        GLib's schemas, the desktop entry and the icon
```

### Starting

The AppImage's runtime mounts the image, adds `APPDIR`, `APPIMAGE`, `ARGV0` and `OWD` to the
environment, and runs `AppRun`:

```bash
./ya-line-x86_64.AppImage            # opens the Launcher window
./ya-line-x86_64.AppImage --version  # prints ya-line's version; --help prints its help
./ya-line-x86_64.AppImage start      # runs `ya-line start`; any ya-line command works this way
```

`AppRun` is a copy of `ya-line`, which takes that role when its file is named `AppRun`
(`crates/ya-line/src/appimage.rs`). So no other program runs before it, not even a shell, which
would add `PWD`, and under bash `SHLVL` and `_`, to the environment. Unless asked only for its
version or help, it does three things before it runs anything:

- It puts a copy of `ya-line` into the data directory, `$XDG_DATA_HOME/ya-line/bin/ya-line`, when
  the copy there is missing or is not this `ya-line`. Long-lived processes run from that copy, not
  from the image, since the image is unmounted when the AppImage's process ends and a Session
  outlives the window and the AppImage file (ADR 0003). A Supervisor that runs is never replaced:
  the copy is written beside it and renamed into place, and a running program keeps the file it
  started from.
- It notes where the AppImage file is (`APPIMAGE`) in `$XDG_DATA_HOME/ya-line/appimage.path`, when
  the runtime mounted the image and the note names another file: the programs that outlive the
  AppImage's process run from the copy and find the AppImage by it. The Supervisor runs it to open
  the Launcher window from the tray's menu (`docs/session.md`). An image unpacked and started
  directly has no file to note, and a question about ya-line (`--version`, `--help`) notes nothing.
  The image's `ya-line` notes it too when it starts a Supervisor, as the commands of the window do,
  so that a Wipe from the window, which removes the note with ya-line's data folder, does not leave
  the tray without the window. Each time it notes it, it points the menu entry and the file that
  starts the application on login at it, when they are there (`docs/desktop.md`).
- It passes the environment the AppImage was started with on in `YA_LINE_LAUNCH_ENVIRONMENT`
  (`docs/session.md`), without the four variables of the runtime or any other whose value names
  the mounted image, which nothing could have set before the mount. Every program `ya-line` starts,
  Wine and the Host's alike, starts from that environment (`crates/ya-line/src/childenv.rs`), so
  neither the runtime's variables nor the GTK plugin's reach them. An AppImage started without
  any environment does not start, since an empty one cannot be passed on.

Then it runs the image's `ya-line` with the command it was given, or `start-window`, which adds the
GTK plugin's variables (GTK's modules and schemas inside the image, the X11 backend, the Adwaita
theme), puts the graphics drivers' shader caches of the window in the window's own cache folder
(`MESA_SHADER_CACHE_DIR`, `__GL_SHADER_DISK_CACHE_PATH`, unless the user set them), which Wipe
removes (`docs/reset.md`), keeps GTK's own settings in memory rather than in the desktop's settings
store (`GSETTINGS_BACKEND=memory`, unless the user set it), whose files Wipe would not know to be
ya-line's, and starts the window in `usr/`, since the GTK plugin rewrote the paths of WebKit's
helper programs in its library to be relative to the working directory. GTK takes the desktop's look
from the X server's settings, which this leaves alone. The GTK plugin's variables come first: they
read the desktop's colour scheme from its portal or, without one, with `gsettings`, which makes
dconf's file of the session in the runtime folder (`dconf/user`), as any program that reads the
desktop's settings does.

The runtime also passes two file descriptors on to what it starts: a pipe, and the directory where
it mounted the image. It keeps the image mounted while any process holds that pipe, so the window
and every `ya-line` command it runs, which inherit both, keep it mounted: a `ya-line start` that is
still installing when the window closes finishes from the image. No program `ya-line` starts gets
them: `ya-line` marks every descriptor it inherited beyond its standard streams to close when it
starts a program (`crates/ya-line/src/childenv.rs`). The Supervisor, Wine and the Host's programs,
which outlive the command, hold nothing of the image, and the image is unmounted once the last
process of the AppImage ends.

### Another version's Supervisor

A newer AppImage can find a Supervisor of an older `ya-line` still running, started by the AppImage
it replaced. It leaves it running: `ya-line status` reports its version (`supervisor.version`) and
that it is not this `ya-line`'s (`supervisor.current=no`), the Launcher window says so and offers a
restart, and `ya-line restart-supervisor` restarts it (`docs/session.md`).

## Testing it

```bash
scripts/build-appimage
scripts/check-appimage target/appimage/ya-line-VERSION-x86_64.AppImage
scripts/fresh-install-run ubuntu-22.04 target/appimage/ya-line-VERSION-x86_64.AppImage
scripts/fresh-install-run ubuntu-22.04 target/appimage/ya-line-VERSION-full-x86_64.AppImage --no-runtime-route
```

Each command takes the image it is named, or else the newest, which after a build is the plain
variant. The tests of `scripts/check-appimage` run on the plain variant: the full one holds the same
programs, built once for both, and the Runtime's archive besides, which its Fresh-install run
proves: that run serves no Runtime archive, so its install must take the one the image carries, and
the Session must outlive the deleted image (`docs/fresh-install.md`). The release check runs these,
and the plain variant's Fresh-install runs on the other distributions (`docs/checks.md`).

`scripts/check-appimage` runs the tests of a built AppImage (`launcher/src-tauri/tests/appimage.rs`)
in the check container, with FUSE so that the image is mounted as on a desktop
(`YA_LINE_CHECK_FUSE` of `scripts/check-in-container`):

- A Session started as the window starts one, with the window's environment and working
  directory, from a process of an image, gets the environment the AppImage was started with in
  every program: the Supervisor's is that environment exactly, Wine's programs have none of the
  runtime's or the GTK plugin's variables and no value that names the image, and the Host's opener,
  to which the Supervisor hands a link the Stand-in opens (`docs/handoff.md`), gets that environment
  exactly. The Supervisor runs from the copy in the data
  directory, and no program of the Session runs, works in, maps or holds a descriptor of anything
  in an image: each image is unmounted once the process that mounted it ends, and the Session goes
  on after the window is closed and after the AppImage file is deleted.
- A newer AppImage leaves a Supervisor of another version running, though its start puts its own
  copy of `ya-line` in place; `status` through the AppImage reports the other version, and
  `restart-supervisor` through it replaces the Supervisor while the application runs on, with a
  Supervisor that holds nothing of the image.
- The image's window, with the WebKit and the `ya-line` it carries, takes a first install through
  the installation guide (`docs/launcher.md`) with I understand and Next alone, driven through
  WebDriver as `guide.rs` drives the development build's: the image's `ya-line` installs the
  Stand-in, Start LINE starts it, and the main view shows.
- The Launcher window opens on every distribution of `container/desktop/images`, with GNOME, Xfce or
  KDE Plasma installed, in both kinds of Bench, for a user other than the one who built the image:
  its window is on the screen and its page has asked `ya-line` for the status. Closed through the
  compositor, as a person closes it, its program ends and nothing of the image stays mounted. Each
  image is the distribution's default desktop installation with what a Bench runs
  (`docs/fresh-install.md`); nothing of the window itself. The Benches there run from a static
  `ya-line-bench`, and `ya-line-bench windows` finds the window.
- What is left mounted inside a Bench, such as the image of an AppImage whose program was stopped
  before the image was unmounted, is unmounted before the Bench's directory is removed.

The first test starts the Session through the AppImage with the window's environment rather than
by pressing Start, so that the environment the AppImage is started with is the test's own. WebDriver
drives the image's window with the check container's WebKitWebDriver, of a newer WebKit than the
image's (2.52 and 2.50 on 2026-12-18): what the tests ask of it, finding, clicking, running a script
and taking a screenshot, works across the two. The browser tests (`launcher/tests/e2e/`) cover the
window's notice of another version and its restart.
