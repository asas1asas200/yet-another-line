# ya-line patches the pinned Runtime until Wine implements what LINE's calls need

LINE.exe serves named pipes for its helper processes, LineUpdater.exe and its plug-ins (the call
plug-in LineCall.exe), and authenticates each client with
`NtQueryInformationProcess(process, ProcessImageFileMapping, &file, sizeof(HANDLE), NULL)`: is this
process's image this file? Wine does not implement the class (11.21, and master as of 2026-12): the
query fails, LINE turns the client away, and a call never starts; the updater never connects.
The fix belongs in Wine. Until a Wine release implements the class and a build of the
pinned line (ADR 0005, Kron4ek's builds) carries it, ya-line carries a patch of its own; it is not
offered to Wine, which does not take code written with a language model.

The Managed runtime is therefore the pinned archive plus an **overlay**: the few files ya-line
builds from the same Wine release's source with the patches kept in the repository, today `ntdll.so`
alone. ya-line downloads and checks the archive as before, unpacks it, then puts the overlay's files
in place of the archive's, each checked against the SHA-256 the manifest pins, before it calls the
Runtime ready. The overlay is built by a script in a container with the C library of the oldest
supported distribution, so that it runs wherever ya-line does (the archive itself asks for an older
one); the AppImage carries it, both variants, and every build of it builds the overlay again and
stops unless the file is the one the manifest pins. A patched Runtime has an id of its own (the
archive's with a `ya-line` suffix and number), so Runtime updates and rollback treat it
as a Runtime of its own, and an Environment on the plain archive moves to it by an update.

Wine is under the LGPL: ya-line distributes a modified Wine library, so the repository carries the
patches and the script that builds the overlay, About names the patched component and where its
source is (Wine's release, the patches, the script), and the build refuses an overlay whose patches
or source it cannot name.

The Stand-in authenticates its own helper the way LINE does, so the Bench tests fail on a Runtime
without the overlay and pass with it.

The overlay ends when a Kron4ek build of the pinned line carries the change: the pin moves to that
build and the patches leave the repository.

Rejected: building all of Wine (hours per Runtime update, and ya-line would own a whole toolchain);
waiting for upstream (no calls until then); changing anything inside LINE's processes (ADR 0002).

## Amendment, 2026-12-18: a second patch, for colour emoji

The overlay's second revision, `kron4ek-11.21-wow64-ya-line2`, adds Wine's `dwrite.dll` for both of
the Runtime's Windows architectures, built from the same source with a second patch: before the
first `MoveNext`, a colour glyph run enumerator's `GetCurrentRun` gives the run as it was
translated, as Windows 11 does (measured with a probe of ya-line's own), where Wine 11.21 refuses
and LINE's Qt draws every emoji of a colour font transparent. The maintainer asked for
it on the same terms as the first patch: ya-line carries it, written with a language model, and does
not offer it to Wine; an upstream fix is a person's to write. Each revision is a Runtime of its own,
so an Environment on `ya-line1` moves to `ya-line2` by an update and back by a Rollback, and the
manifest names what each does for the application (`capabilities`: `calls` for `ya-line1`, `calls`
and `colour-emoji` for `ya-line2`), so that ya-line can say what a Runtime without them lacks
(`docs/runtime.md`).

## Amendment, 2026-12-18: a third patch, for video messages

The overlay's third revision, `kron4ek-11.21-wow64-ya-line3`, adds Wine's `windows.storage.dll` for
both Windows architectures, built with a third patch: the Windows Runtime classes LINE asks for when
it sends a video, `Windows.Storage.StorageFile` and `Windows.Media.Editing`'s `MediaClip` and
`MediaComposition`, whose `GetThumbnailAsync` gives the video's picture. Wine 11.21 has
the first only as a declaration and the others not at all, so LINE sends every video as a file. It
is carried on the terms of the first two: written with a language model, and not offered to Wine.
Its capability is `video-messages`.

It brings one rule the first two did not need. A patch that adds Windows Runtime classes adds them
to the library's registration, which Wine applies when it makes a Prefix or brings one up to another
Wine, and only then: Wine updates a Prefix for a `wine.inf` of another time, and ya-line's Runtimes
share one archive. So a Provisioning step registers the classes while the selected Runtime has them,
and removes every registration of theirs otherwise, whoever wrote it (`winrt-classes`,
`docs/provisioning.md`). Wine writes them itself as it brings a Prefix up to the patched Runtime,
and a Rollback leaves them, as the plain library neither writes nor removes them; LINE then finds
the classes registered and the library refusing them. Wine 11.21 registers none of these classes, so
the step takes nothing of a plain Runtime's.

Amended in place twice on 2026-12-19, before the revision was published. LINE, traced on `ya-line3`,
read the video's file, its clip, its duration and its picture, then asked for
`Windows.Graphics.Imaging.BitmapDecoder` to read the picture; traced again with the decoder, it
decoded the picture and asked for `Windows.Storage.StorageFolder`, most likely to save it. Wine
11.21 has neither. The third patch now serves the decoder, with `BitmapTransform` and
`SoftwareBitmap`, and what saving the picture likely takes: the folder, a file opened as a stream,
and `BitmapEncoder` with its options, all in the same `windows.storage.dll`, beside the picture's
stream they read, rather than in a library of their own, which Wine's build would have to learn. The
revision keeps its identifier, as it was never pushed or published; its `windows.storage.dll` pins
changed each time, and an Environment installed with earlier files installs it again at its next
`ya-line runtime update`, as the Runtime's record names them.

Amended in place a third time on 2026-12-19, still unpublished. Given the classes above, LINE made
the picture, then asked `ApiInformation.IsMethodPresent` whether `MediaEncodingProfile` has
`CreateMp4`, which Wine 11.21's `wintypes.dll` denies, and sent the video as a file: it re-encodes a
video before it sends it as a video message. A fourth patch carries what that takes, in the
libraries Wine keeps it in: `ApiInformation`'s answers in `wintypes.dll`, the encoding profile and
properties and `MediaTranscoder` in `windows.media.dll`, which registers the transcoder already, and
an AAC encoder in `winegstreamer.dll`, which Wine lacks, with the caps Wine's transform refused of
GStreamer's AAC encoders mended in `winegstreamer.so`. The overlay grows by these three libraries
for both architectures and by `winegstreamer.so`, which the overlay container now builds against its
own GStreamer, Ubuntu 22.04's, the oldest a supported Host has; and the `winrt-classes` step
registers the profile's classes as it does the others, by the library that serves each. The AAC
encoder is a class of its own that nothing registers: `windows.media.dll` asks `winegstreamer.dll`
for it directly, so that no Prefix keeps a registration a Rollback would leave pointing at a library
without it. The transcoder drives the encoders and the MPEG-4 sink itself, as Wine 11.21's sink
writer does not run its encoders or finish a file, rather than carrying a fifth library whose sink
writer would.

## Amendment, 2026-12-20: the X11 driver, for clicks and tiled windows

The overlay's fourth revision, `kron4ek-11.21-wow64-ya-line4`, adds Wine's X11 driver, `winex11.so`,
built from the same source with a fifth and a sixth patch, for what the maintainer met on a laptop
with sway: clicks in LINE's windows reached other places than the pointer's, and LINE's login
window, once floated, grew over the screen and kept that size against every resize. The fifth patch
converts between the X screen's coordinates and the virtual screen's by where the screens are: under
Xwayland the X screen begins at the origin of sway's layout whether or not a screen is there, and
Wine 11.21 took the virtual screen to begin there too. The sixth has Wine maximize a
window that draws its own frame, as LINE's do, for a window manager's maximized state only where a
maximized window goes, the monitor's work area: sway tells every window it tiles that it is
maximized, and LINE sized what it drew to the whole monitor in a window of the tile's size, which
it kept as its frame once floated. They are carried on the terms of the first four:
written with a language model, not offered to Wine. Their capabilities are `monitor-layouts` and
`tiled-windows`.

The overlay container now builds a library that loads others of the Host's: X's, its extensions,
OpenGL, EGL, Vulkan and xkbregistry. It installs their headers and asks Wine's configure for each by
name, so that a header it lacks fails the build rather than leave the driver without what the
pinned build's driver has; the driver built there loads the same libraries as the pinned build's
(compared on 2026-12-20), and the earlier revisions' files are the same bytes built with it.

Later the same day, before the revision was published, it was amended in place, as `ya-line3` was,
with a seventh patch: a file dropped or pasted from the Host's file manager that no drive reaches is
named through a link to its folder on drive C:, as ya-line's Prefixes have no drive for the Host's
root and LINE does not take Wine's `\\?\unix\` names. It is carried on the same terms,
and changes `winex11.so` alone.

Amended in place a second time the same day, still unpublished, with an eighth, a ninth and a tenth patch, in `winex11.so` alone: the driver follows the work
areas the window manager publishes as a panel or a dock changes them, takes a window manager's
change that reaches the state it has just asked for as its request's answer, which GNOME's window
manager left it waiting for after a restore of its own, and drops the files a file
manager copied where Ctrl+V would paste them, as LINE pastes copied files only as pictures or
names and sends the files a drop gives it. Upstream Wine had none of them in 11.23 nor
in 12.0-rc3.

Amended in place a third time the same day, still unpublished, with an eleventh patch, in Wine's
common dialogs, whose 64-bit library and new Unix library the overlay now carries: LINE's file
dialogs are the desktop's own file chooser, through its portal, where the desktop has one, and
Wine's own elsewhere and when the user says so (`folders.dialogs`). Upstream Wine has no
such dialog in 12.0-rc3. The overlay's build takes D-Bus's headers for it; the files it built
before are the same bytes.

Amended in place a fourth time the same day, still unpublished, with a twelfth and a thirteenth
patch, in `winex11.so` alone, so that LINE's capture tool works: under Xwayland, whose
root window shows none of the screen, a copy of the screen comes from the desktop's screenshot
portal, where LINE copied a black screen; and a fullscreen window larger than its monitor, as
LINE's capture window is, is drawn where the window manager shows it, where what LINE drew lay 50
pixels off the pointer on every desktop that honours the request. Upstream Wine has neither, in
12.0-rc3 nor in its tree of the same day.

## Amendment, 2026-12-20: frozen Runtimes

A revision was amended in place while no release had carried it: `ya-line3` three times,
`ya-line4` four. Once a release carries a Runtime, its identifier must name the same files for
good: copies in use install it by that identifier, the Compatibility list says how LINE works on
it, and the Diagnostic report names it alone. So a Runtime a release carries is frozen:
`crates/ya-line/src/runtime/frozen.txt` lists it with the fingerprint of its archive and overlay, a
test fails when they change, and a change takes a new identifier. `scripts/publish-release` refuses
a release whose manifest names a Runtime the list does not freeze. Every Runtime the manifest named
was frozen as the first release was prepared. The overlay's patches now apply with no fuzz, so
that one that no longer fits a release's source stops the build rather than land elsewhere.

## Amendment, 2026-12-21: a fifth revision, for the capture under sway

On sway, LINE's capture still showed black on `ya-line4`: LINE shows its capture window,
transparent, over the whole screen before it copies the screen, Wine puts that window in fullscreen,
and sway shows a fullscreen window alone, black beneath it, so the portal's picture held black.
GNOME, where the twelfth patch was proven, shows what lies beneath. A fourteenth patch, in
`winex11.so` alone, takes the picture before such a window shows where the window manager is
wlroots', as sway's is. `ya-line4` is frozen, so the change takes the fifth revision,
`kron4ek-11.21-wow64-ya-line5`, which carries `ya-line4`'s files with that driver. It is carried
on the terms of the others: written with a language model, not offered to Wine.

A revision now carries the patches up to its own: a patch names the first revision that carries it
in its header (`Revision: N`), and the overlay's build leaves it out of earlier revisions, so that
`ya-line4`'s frozen driver is built again byte for byte beside `ya-line5`'s. A patch that names no
revision goes into every overlay, as each did before.

A Runtime installed with other files than the manifest names for its identifier, as a build of
ya-line from before a revision was frozen installed one, is installed again by the next
Provisioning: its stamp names the overlay it went in with, and the Runtime's step compares it, where
before only `ya-line runtime update` did, and a start kept such a Runtime while it reported the
fixes of the one the manifest names.

The fifth revision was then amended in place, before it was published, as LINE's capture still
failed under sway. Where sway's output did not begin at its layout's origin, the part chosen came
stretched and out of place: the twelfth patch took the portal's picture for one of the root window,
which begins at that origin. A fifteenth patch maps a copy onto the picture by the monitors'
bounding box.

And the user chose the part to capture over black, sway showing the capture window fullscreen and
alone still. A sixteenth patch keeps a window that covers the whole screen, layered and topmost,
from wlroots' window manager, override-redirect, so that it shows over the others rather than
alone. It keeps the window from the window manager rather than ask for it not fullscreen: Wine lets
the window manager size a window that covers its monitor, and sway would tile such a window, or
float it and fit it to the screen, where an override-redirect window stays where it is, as on
Windows.

And after a capture a small window stayed in the middle of sway's screen: one of LINE's shadow
windows, topmost tool windows that LINE leaves enabled, which Wine activated as the capture window
closed, the first window below it, and then handed to the window manager, as Wine hands any window
it activates. A seventeenth patch has activation make a window managed only as it shows, so that
one that shows already stays override-redirect, where it is, as Windows leaves a window it
activates. It keeps Wine's choice of the window to activate: Windows is documented to pass over a
window with `WS_EX_NOACTIVATE` then, which LINE's shadow windows are not, and no public source says
whether it passes over a tool window. The same windows, topmost, were the parent the twelfth patch
gave the screenshot portal's question; an eighteenth patch gives it a window the window manager
manages.

## Amendment, 2026-12-22: one archive, one Wine to the Prefix

The third revision's amendment holds that a change between ya-line's Runtimes brings no Prefix up,
as they share one archive. It did not hold: ya-line gave a Runtime's files the time it unpacked
them, so each install's `wine.inf` had a time of its own, and every update, Rollback and install
again brought the Prefix up with `wineboot --update` at the next start. ya-line now unpacks a
Runtime's files with the times its archive gives them, as tar does, so that the Runtimes of one
archive are one Wine to the Prefix; what a revision adds that Wine registers only as it brings a
Prefix up stays the `winrt-classes` step's, as before. Wine loads its own libraries from the
Runtime even where a Prefix holds copies of another revision's, so a Prefix left as it is runs the
revision's code.
