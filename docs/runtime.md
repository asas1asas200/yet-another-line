# Runtimes

A Runtime is the Wine build applications run on. ya-line installs its own, the Managed runtime, so
that a distribution's Wine update cannot break LINE overnight (ADR 0005). The System runtime (the
`wine` on the search path) or a Wine at a path of your own can be selected instead.

## Updates and Rollback

The Compatibility list in use (`docs/compatibility.md`), the built-in one or a newer one fetched
from the project, says which Managed runtime the project recommends today. The Runtime
applications run on moves to it only when the user agrees: the setting's `recommended`
stands for the **Current runtime**, the one ya-line installed as recommended last, and a list that
recommends another one offers it as an update, with its size, and downloads nothing until it is
taken; a patched Runtime whose overlay this build does not carry is not offered, as a list fetched
from the project can recommend a revision only a newer ya-line carries, and that ya-line offers it.
The **Previous runtime**, the one the last update or Rollback moved away from, stays
installed, so that going back needs no download. Runtimes other than these two are removed after
an update, but never the one it installed, the one the settings select, or one a Session that runs
now was started on (with a Supervisor or without one); nothing is removed while a Provisioning runs,
or when the settings cannot be read. What is not removed goes at a later update. Every change to
the record of what is kept is made holding the install lock and reading the record again first, so
that an update, a Rollback and a start never undo one another's.

An update offered is said where the user sees it, as the user would not look for it in the Runtime
settings: the Launcher window's main view names the Runtime by its Wine version and the revision of
ya-line's fixes it carries, which tells two Runtimes of one Wine version apart (`Wine 11.21
(ya-line5)`), as the Runtime settings name it, with an Update button that shows its progress, as
theirs does. And the Supervisor tells of it once in a Native notification, from ya-line, whose click
opens the Launcher window, so that a user who starts the application from the desktop's menu,
without the window, learns of it too (`docs/session.md`).

Before any Runtime was installed as recommended, the recommended one is the list's; one installed
by a ya-line from before the Runtimes were kept counts as the Current one. A Current runtime that is
gone is installed again when a list still names it, and replaced by the recommended one otherwise.

```bash
ya-line runtime update
```

Downloads the Runtime the list in use recommends with progress, verifies it and installs it,
unless it is installed already and answers `wine --version`, and makes it the Current runtime,
keeping the one it moves away from as the Previous one. A Session may run meanwhile: the new
Runtime is a directory of its own, and it takes effect at the next start; a Session runs on the
Runtime the start's Provisioning made the Environment ready with, as its stamp names it, until it
ends. A selection of a Managed
runtime by identifier becomes `recommended` again; the System runtime or a Wine at a path stays
selected. A Runtime that is installed but no longer answers, because a file of it was removed for
example, is installed again. An interrupted download continues where it stopped the next time.
While another install runs, `update` reports a `wait` step and waits for it.

```bash
ya-line runtime rollback
```

Makes the Previous runtime the Current one again, and the Current one the Previous, from the next
start; another selection becomes `recommended`. It is refused when no Runtime was kept from before
an update (`runtime/no-previous`), and when the Previous one no longer answers
(`runtime/not-found`, `runtime/not-runnable`). The list's recommendation is then offered as an
update again, which, as that Runtime is still kept, downloads nothing.

At the next start on another Wine, Provisioning brings the Prefix up to it, as Wine would by
itself in the first program it ran there, but before the other steps are checked again, and with
an empty home, so that Wine does not link the Prefix's personal folders to the Host's
(`docs/provisioning.md`, `docs/folders.md`).

Wine tells one Wine from another by the time of its `wine.inf`, which it compares with the
Prefix's `.update-timestamp`, and ya-line unpacks a Runtime's files with the times its archive
gives them: the Runtimes unpacked from one archive, its revisions with ya-line's patches and the
archive plain, are one Wine to the Prefix, and a change between them, an update or a Rollback,
leaves the Prefix as it is. A Runtime an earlier ya-line unpacked has the time it was unpacked, so
that the first change from or to it brings the Prefix up once.

```bash
ya-line runtime list
```

Lists the installed Managed runtimes, the recommended one, the System runtime when there is one
and the selected one, each with its source and its Wine version as it answers now, and a Managed
runtime with what ya-line keeps it as (`current`, `previous`) and the space it takes. When the
configuration file cannot be read, the list still appears, with `selected=unknown`.

```bash
ya-line runtime use system
```

Selects a Runtime: `recommended` (the default), `system`, the identifier of an installed Managed
runtime, or the absolute path of a Wine (its `wine`, or the directory that holds `bin/wine`).
ya-line refuses a Runtime that is not there (`runtime/not-found`) or does not answer
`wine --version` within ten seconds (`runtime/not-runnable`). The choice is the
`runtime.selected` setting; `ya-line config set runtime.selected ...` follows the same rules. A
value written into the file by hand that is none of these forms is ignored, and the default applies,
as for every setting. A change takes effect at the next start.

`ya-line status` reports the selected Runtime in `runtime.id`, `runtime.source`, `runtime.state` and
`runtime.version`, the update the list offers in `runtime.update`, `runtime.update.version` and
`runtime.update.size`, and the Previous runtime in `runtime.previous` (see `docs/records.md`).
Doctor's `environment/runtime-known` says when the selected Runtime is one the list does not know
(the System runtime, a Wine at a path, or a Managed runtime it does not name): the application's
version cannot be judged on it. `ya-line status --watch` asks a Wine for its version once
while its loader stays the same file, and asks again five seconds after a failed answer.

## The manifest

`crates/ya-line/src/runtime/manifest.toml` is built into ya-line. It names each Runtime ya-line can
install and the one it recommends, while the list in use is the built-in one; a newer list fetched
from the project names its own, with the same fields, and recommends one of them:

| Field | Meaning |
|---|---|
| `schema` | The format's version, `1`. |
| `recommended` | The identifier of the Runtime `recommended` stands for. |
| `runtime.id` | The identifier: lowercase letters, digits, dots and dashes. It is also the directory's name once installed. |
| `runtime.wine` | The Wine version the build carries. |
| `runtime.url` | Where the archive is downloaded from. HTTPS only. |
| `runtime.sha256` | The archive's SHA-256. Nothing is unpacked before it matches. |
| `runtime.size` | The archive's size in bytes, required: it drives progress, and a server that sends more is cut off. |
| `runtime.unpacked` | The total size of the unpacked files, for progress. |
| `runtime.root` | The one directory at the top of the archive; what is under it becomes the Runtime. |
| `runtime.overlay_source` | For a Runtime ya-line patches (below): the Wine release's source its overlay is built from. HTTPS only. |
| `runtime.overlay_source_sha256` | That source's SHA-256. |
| `[[runtime.overlay]]` | Each file of the overlay: its `path` inside the Runtime, its `sha256` and its `size`. A path that is absolute, empty or climbs with `..` is refused, as is a file named twice. |
| `runtime.capabilities` | What the Runtime does for the application that a plain Wine of its release does not (below): a list of `calls`, `colour-emoji`, `video-messages`, `monitor-layouts`, `tiled-windows`, `dropped-files`, `work-area`, `pasted-files`, `file-chooser` and `screen-capture`, each once; none when absent. |

The overlay's fields are the built-in manifest's alone (or those of the file
`YA_LINE_RUNTIME_MANIFEST` names): a list fetched from the project cannot name an overlay, as only
an AppImage built with that overlay carries its files. A Runtime the built-in manifest names stays
the one it names, with its overlay and its capabilities, whatever such a list says of it: the list
can only give the same archive another address. One the built-in manifest does not name has
capabilities ya-line cannot tell, and stays as it is installed when a later list names another
archive for it, until the user asks for an update.

## What ya-line's Runtime fixes

Wine 11.21 lacks ten things the application needs, and the overlay of ya-line's recommended
Runtime supplies them (ADR 0009). Each is a capability the manifest declares:

| Capability | Without it | The fix |
|---|---|---|
| `calls` | Calls do not start: LINE turns away its call plug-in and its updater, with no message. | Wine's `ntdll.so` answers information class 44 of `NtQueryInformationProcess`. |
| `colour-emoji` | Emoji show in one colour: a colour emoji font draws nothing in LINE, so ya-line shows Wine none. | Wine's `dwrite.dll` gives the run a colour glyph starts with before the first `MoveNext`, as Windows does. |
| `video-messages` | Videos are sent as files: a video attached in a chat goes as a file with its name and size, not as a video message with its picture and length, as the Windows Runtime classes LINE asks for its picture are not there. | Wine's `windows.storage.dll` serves `Windows.Storage.StorageFile`, `Windows.Media.Editing`'s `MediaClip` and `MediaComposition`, whose `GetThumbnailAsync` gives the picture of a video at a time as a JPEG image, the frame read and converted by Media Foundation, `Windows.Graphics.Imaging`'s `BitmapDecoder`, with which LINE reads that picture, and `Windows.Storage.StorageFolder` and `Windows.Graphics.Imaging.BitmapEncoder`, with which it saves it; the `winrt-classes` Provisioning step registers the classes in a Prefix another Runtime made, and removes them on a Runtime without them (`docs/provisioning.md`). |
| `monitor-layouts` | Clicks miss when the screens do not begin at the top-left corner of the desktop, as sway's screens need not: a click reaches another window than the one under the pointer, or another part of it, and windows can open where no screen shows them. | Wine's `winex11.so` converts between the X screen's coordinates and the virtual screen's by where the screens are, which every process of the application learns again when they change, where Wine 11.21 takes the virtual screen to begin at the X screen's origin. Doctor's `host/origin-output` passes on a Runtime with it. |
| `tiled-windows` | Windows grow over the screen once a tiling window manager has tiled them: sway tells every window it tiles that it is maximized, Wine maximizes a window that draws its own frame for that, and the application sizes what it draws to the whole monitor; LINE's login window, floated, grew to 2120 by 1428 and kept that size against every resize. A window without a caption, maximized, covers its monitor, which Wine puts in full screen. | Wine's `winex11.so` maximizes such a window for the window manager only where a maximized window goes, the monitor's work area; anywhere else the window takes the window manager's place and size without being maximized, and one its application maximized is restored. |
| `dropped-files` | Files dragged in from outside the shared folders are not sent: Wine names a file that no drive reaches `\\?\unix\` and its path, and LINE then offers to send no file, "Send (0)". | Wine's `winex11.so` names such a file on drive C:, through a link to its folder from `C:\windows\temp\dropped` (the seventh patch). |
| `work-area` | A maximized window does not stay maximized once a panel or a dock has changed: Wine reads the work areas as a process starts and when the outputs change, and LINE's maximize goes over the old one, which the window manager does not keep. | Wine's `winex11.so` follows the work areas the window manager publishes, and tells every window, as Windows does when its taskbar moves (the eighth patch). |
| `pasted-files` | Files copied in a file manager cannot be pasted into a chat: LINE takes pasted files for their names as text or for a picture, and sends only files dropped on it. | Wine's `winex11.so` drops the files where Ctrl+V would paste them (the tenth patch). |
| `file-chooser` | The file dialogs are Wine's own, not the desktop's: LINE opens the Common Item Dialog, which Wine draws itself. | Wine's `comdlg32.dll` and `comdlg32.so` show the desktop's own file chooser through its file chooser portal, where the desktop has one (the eleventh patch); `folders.dialogs` at `wine` keeps Wine's. |
| `screen-capture` | The capture tool sees no screen on Wayland, and what it draws lies off the pointer: Xwayland draws no screen on the root window LINE copies, and LINE's overlay, larger than the screen, is drawn 50 pixels from where the window manager shows it. On `ya-line4`, sway's capture still shows black: sway shows LINE's overlay, fullscreen, alone, and the portal's picture holds that, as does the screen the user chooses a part of; and where the screens do not begin at the top-left corner of the desktop, as sway's need not, the part chosen comes stretched and out of place; and after a capture, one of the thin windows that draw the shadow of LINE's window can stay in the middle of sway's screen, as Wine hands it to the window manager when it moves the activation to it. | Wine's `winex11.so` copies the screen through the desktop's screenshot portal under Xwayland, and draws a fullscreen window larger than its monitor where the window manager shows it (the twelfth and thirteenth patches); since `ya-line5`, where the window manager shows a fullscreen window alone, as sway's does, it takes the portal's picture before LINE's overlay shows and shows the overlay over the other windows, without the window manager (the fourteenth and sixteenth patches), and it copies the part of the picture where the screens are, wherever they begin (the fifteenth patch); it keeps a window that shows from the window manager when it activates it (the seventeenth patch), and asks the portal with a window the window manager manages as the parent of its question (the eighteenth). |

`kron4ek-11.21-wow64-ya-line1` has `calls`, `kron4ek-11.21-wow64-ya-line2` has `calls` and
`colour-emoji`, `kron4ek-11.21-wow64-ya-line3` has those and `video-messages`,
`kron4ek-11.21-wow64-ya-line4` and `kron4ek-11.21-wow64-ya-line5` have all ten, `ya-line5`'s
capture under sway as well, and the plain build none. The classes
answer the calls LINE 26.7.0.4043 was traced making, in that order: on `ya-line3` it read the file,
the clip, its duration and the picture, then asked for `BitmapDecoder`, and, given the decoder, for
`StorageFolder`, most likely to save the picture; `ya-line3` serves both since it was amended
(below). What LINE asks after the folder, and whether it then sends a video message, is to be proven
with LINE. LINE reads the video through Media Foundation, and the classes decode it
through Media Foundation's source reader, both through the Host's GStreamer: without its libav
plugin, LINE sends the video as a file (Doctor's `host/media-decoders`, `docs/known-issues.md`).
ya-line cannot tell for the system's Wine, a Wine at a path, or a Managed runtime only a fetched
list names: it does not look into a Wine for the fixes, and an upstream Wine that one day answers
class 44 would have the fix without ya-line knowing.

What ya-line says of it:

- `ya-line runtime` and `ya-line runtime use` give each Runtime's `capabilities`
  (`calls,colour-emoji,video-messages,monitor-layouts,tiled-windows,dropped-files,work-area,pasted-files,file-chooser,screen-capture`, `none`, or `unknown`), and
  `ya-line status` the selected
  one's (`runtime.capabilities`).
- `ya-line runtime use` says in one sentence what the application misses on a Runtime that lacks a
  fix, or that ya-line cannot tell.
- Doctor's `environment/runtime-fixes` warns of the same, with the remedy: the recommended Runtime.
- The Runtime settings say it under the selected Runtime, and, before the choice, beside the
  system's Wine and a Wine at a path.
- The colour emoji font is shown to Wine only on a Runtime with `colour-emoji` (`docs/fonts.md`).
- The classes of video messages are registered in the Prefix only on a Runtime with
  `video-messages`; on another, no registration of theirs is left, whoever made it
  (`docs/provisioning.md`).

### The first pin: `kron4ek-11.21-wow64`

Kron4ek's build of upstream Wine 11.21, flavour `amd64-wow64`, from the Kron4ek/Wine-Builds
releases on GitHub. It was chosen because:

- it is 64-bit with the new WoW64 mode, so 32-bit Windows programs such as LINE's installer run
  without any 32-bit library on the Host;
- it is plain upstream Wine without patches, the same version `docs/research/wine11-integration.md`
  examined, so that document's findings hold for it;
- it is built to run on glibc 2.27 and later, older than the oldest Host ya-line supports (glibc
  2.35);
- it is one archive of about 98 MB that runs from any directory, with no installer.

It starts a Windows program in both Bench kinds (`crates/ya-line/tests/runtime_pinned.rs`). The
other options considered are in section 1.5 of the research document.

### The patched pins: `kron4ek-11.21-wow64-ya-line1` to `-ya-line5`

The same archive, with files of ya-line's in place of the archive's, built from Wine 11.21's source
with that release's patches in `packaging/runtime/patches/11.21/` (ADR 0009): the first revision,
`ya-line1`, carries Wine's `ntdll.so`; the second, `ya-line2`, carries the same `ntdll.so` and
Wine's `dwrite.dll` for both of the Runtime's Windows architectures (`lib/wine/x86_64-windows/` and
`lib/wine/i386-windows/`); the third, `ya-line3`, carries the same files and Wine's
`windows.storage.dll`, `windows.media.dll`, `wintypes.dll` and `winegstreamer.dll` for both
architectures, with `winegstreamer.so`; the fourth, `ya-line4`, carries the third's files and Wine's
X11 driver, `winex11.so`; the fifth, `ya-line5`, which ya-line recommends, carries the same files,
its `winex11.so` built with the fourteenth to the eighteenth patches as well. An Environment on an
earlier revision moves to a later one by an update, and back by a Rollback. `ya-line3` was amended
in place three times on 2026-12-19, before it was published, to add the decoder, then what saves the
picture, then the video's re-encoding: its `windows.storage.dll` pins changed each time, the last
added the other libraries. `ya-line4` was amended in place four times on 2026-12-20, before it was
published: for the seventh patch, then for the eighth to the tenth, its `winex11.so` pin changed;
for the eleventh, Wine's common dialogs joined it, the 64-bit `comdlg32.dll` and `comdlg32.so`; for
the twelfth and the thirteenth, its `winex11.so` pin changed again. `ya-line5` was amended in place
four times before it was published: on 2026-12-21 for the fifteenth patch, then for the sixteenth,
and on 2026-12-22 for the seventeenth, then for the eighteenth: its `winex11.so` pin changed each
time. The maintainer then tried LINE 26.7.0.4043's capture with it on sway, and it worked, as the
Compatibility list says. A Runtime installed under an identifier with files that are no
longer the ones the manifest names for it, as its record names them, is installed again: by
`ya-line runtime update`, and by the Runtime's step of the next Provisioning, a start's among them
(`docs/provisioning.md`); until then ya-line claims none of its fixes, its capabilities `unknown`. A
start had taken such a Runtime as installed because it answered: a `ya-line4` installed by a build
from before its last amendment ran without the fixes the manifest declared for it, and status
reported them all.

A Runtime a release carries is frozen: its identifier names the files it installs for good, as
copies in use, the Compatibility list and the Diagnostic report name a Runtime by its identifier
alone. `crates/ya-line/src/runtime/frozen.txt` lists each frozen Runtime with the fingerprint of
those files, the SHA-256 of a line for its archive's SHA-256 and one for each overlay file's path,
SHA-256 and size; its address, its capabilities and its overlay's source are not part of it. A test
fails when a frozen Runtime's archive or overlay changes: the change takes a new identifier, as
`ya-line5` follows `ya-line4`. A Runtime no release has carried can still change in place;
`scripts/publish-release` refuses a release whose manifest names one the list does not freeze, and
prints the lines that freeze it. The plain build and `ya-line1` to `ya-line4`, every Runtime the
manifest named, were frozen on 2026-12-20, as the first release was prepared, and `ya-line5` on
2026-12-22, as 1.1.0 was.

A revision's overlay is built from the patches that revision carries. A patch carried from a
revision on names it in its header, a line `Revision: N` before the change (the fourteenth to the
eighteenth name `5`), and goes into the overlays of that revision and of the later ones alone; a
patch that names none goes into every overlay. So a frozen revision's files are built again as they
were frozen, byte for byte, while a later revision changes a file they share: `ya-line4`'s
`winex11.so`, built without the fourteenth to the eighteenth patches, is the one frozen.

The `windows.storage.dll` patch (`0003`) adds the Windows Runtime classes LINE asks for, in this
order, when it sends a video: `Windows.Storage.StorageFile` (`GetFileFromPathAsync`, and
the file's name, path, type, content type, attributes and date), and
`Windows.Media.Editing.MediaClip` (`CreateFromFileAsync`, its durations and trims) and
`MediaComposition` (its `Clips`, its `Duration`, and `GetThumbnailAsync`), then
`Windows.Graphics.Imaging.BitmapDecoder` on the picture, then `Windows.Storage.StorageFolder`, most
likely to save it. The picture is the frame shown at the time asked, decoded and converted to RGB by
Media Foundation's source reader (through the Host's GStreamer, as Wine plays any video), scaled
into the size asked keeping its shape, black where it does not reach, as a composition shows a clip
of another shape, and encoded as JPEG by WIC; it comes as a stream with its content type,
`image/jpeg`. The decoder decodes an image with WIC (`CreateAsync`, its frames, their size,
resolution, format and alpha mode) and gives its pixels as `GetPixelDataAsync` and
`GetSoftwareBitmapAsync` do, also scaled, flipped, turned and cut as a `BitmapTransform` asks, as B
G R A or R G B A, with a `SoftwareBitmap`'s buffer; the patch serves `BitmapTransform` and
`SoftwareBitmap` too. What saves the picture is there as well: a folder by its path
(`GetFolderFromPathAsync`), the files and folders made and found in it, a file opened for reading or
writing as a stream over the open file, files copied, renamed and deleted, and `BitmapEncoder`,
which writes pixels set on it, a `SoftwareBitmap` or a decoder's frame (transcoding) as JPEG, PNG or
another of WIC's formats, through the encoder's `BitmapTransform`, with the JPEG quality an
application asks in a `BitmapPropertySet`. What else these classes have answers `E_NOTIMPL` and says
so in Wine's log (`FIXME`). Wine registers a library's classes when it makes a Prefix or brings one
up to another Wine, which a change between ya-line's Runtimes does not always do, as Wine updates a
Prefix only for a `wine.inf` of another time, and a Rollback leaves the registrations of the classes
the Runtime it goes back to lacks: the `winrt-classes` Provisioning step registers them on a Runtime
that has them and removes them on another (`docs/provisioning.md`).

The fourth patch (`0004`), in `windows.media.dll`, `wintypes.dll` and winegstreamer, adds what LINE
asks for next: `Windows.Foundation.Metadata.ApiInformation` answers whether the types,
methods and properties of `Windows.Media.MediaProperties` and `Windows.Media.Transcoding` it
implements are present, as Windows 10 does, where Wine 11.21 says no to every question;
`Windows.Media.MediaProperties`' `MediaEncodingProfile` (`CreateMp4` by quality,
`CreateFromFileAsync`, which reads an MP4's stored codecs and bitrates, and its video, audio and
container), `VideoEncodingProperties`, `AudioEncodingProperties` and `ContainerEncodingProperties`;
and `Windows.Media.Transcoding.MediaTranscoder`, whose `PrepareFileTranscodeAsync` says whether the
video can be transcoded (`CanTranscode`, `FailureReason`) and whose `TranscodeAsync` re-encodes it,
with its progress, into an MP4 of H.264 video and AAC sound of the profile's size, frame rate,
bitrates, sample rate and channels: Media Foundation's source reader decodes the video, its frames
are scaled into the profile's size keeping their shape, black where they do not reach, and dropped
or repeated for its frame rate, an H.264 encoder and an AAC encoder encode them, and the MPEG-4
media sink writes the file. Wine 11.21 has the encoders' parts but no AAC encoder, its transform
refuses the caps of GStreamer's AAC encoders, and its sink writer neither runs encoders nor finishes
a file, so the patch adds an AAC encoder to `winegstreamer.dll`, which `windows.media.dll` alone
uses and nothing registers, mends the caps in `winegstreamer.so`, and drives the encoders and the
sink itself. The encoding is the Host's GStreamer's, as Wine's decoding is: an H.264 encoder
(x264's, of GStreamer's ugly plugins, or openh264's), an AAC encoder (libav's, or another of
GStreamer's), H.264's parser (of its bad plugins), through which the muxer puts the encoder's stream
into the form MP4 takes, and the MP4 muxer (of its good plugins). Preparing tries each encoder:
without one that gives output `CanTranscode` is false, with `CodecNotFound`, and nothing is written;
Doctor warns (`host/media-encoders`). The overlay's `winegstreamer.so` is built against the overlay
container's GStreamer, Ubuntu 22.04's 1.20, so it asks the Host for no newer one.

The fifth and sixth patches (`0005`, `0006`), in Wine's X11 driver, `winex11.so`, fix how Wine meets
the desktop's layout. The fifth converts between the X screen's coordinates and the virtual screen's
by where the screens are, where Wine 11.21 takes the virtual screen to begin at the X screen's
origin: under Xwayland the X screen begins at the origin of the compositor's layout whether or not a
screen is there, and sway places its screens where its configuration says, so with none at the
origin Wine placed windows and read the pointer off by the distance: a menu or a popup opened where
no screen showed it, and a click past the virtual screen's width landed at its edge, on another
window or another part of the same one. Every process of the
application, not only the desktop window's, now learns where the screens are when they change, as a
screen plugged in or arranged moves them. The sixth stops Wine maximizing a window that draws its
own frame for the maximized state a tiling window manager gives every window it tiles: such an
application sizes what it draws by its monitor's work area once maximized, whatever its window's
size, and LINE's login window, tiled and then floated, grew to 2120 by 1428 and kept that size.
The window manager's maximized state now maximizes such a window only where a
maximized window goes, the monitor's work area, as a stacking window manager maximizes; anywhere
else the window takes the window manager's place and size without being maximized. The overlay
container builds the driver against X and the libraries the pinned build's driver loads, each
asked for by name, so that it loads the same ones.

The seventh patch (`0007`), in the same driver, names a file dragged from the Host's file manager,
or copied there and pasted, that no drive reaches. Wine names such a file by a drive alone, and
ya-line's Prefixes have none for the Host's root (`docs/folders.md`), so Wine 11.21 gave it its
`\\?\unix\` name, which LINE takes for no file: it offered to send none. The driver now
links the file's folder from `C:\windows\temp\dropped`, one link a file named for the process and a
number, as the shared folders are linked from the user's profile, and names the file through it; a
process's first link removes those of processes that have ended. No dialog lists that folder.

The eighth patch (`0008`) makes the driver follow the work areas the window manager publishes on
the root window (`_NET_WORKAREA`, `_GTK_WORKAREAS_D0`) as a panel or a dock changes them: the desktop
window's thread updates the display devices, as when the screens change, and every window hears
`WM_SETTINGCHANGE` with `SPI_SETWORKAREA`, as Windows' shell says when its taskbar takes another part
of the screen, on which Qt reads each screen's available geometry again. Wine 11.21 read the work
area as a process started and followed no later change of it: a window LINE maximized after GNOME's
dock came, or after a panel was resized, was given the old work area and did not stay maximized.
Work areas published again unchanged change nothing.

The ninth patch (`0009`) takes a `_NET_WM_STATE` change that reaches the state the driver has just
asked the window manager for as the request's answer, also when the window manager made it before
it got the request. Wine waits for each answer and asks for nothing else meanwhile, and a request
for the state the window manager has already gets none: on GNOME, which says a window is no longer
maximized after it has resized it, the sixth patch restored the window first, Wine asked for the
state the window manager then reached by itself, and the next maximize of the application's was
never asked for (the work area's test in `crates/ya-line/tests/x11_driver.rs`, maximizing after the
window manager's restore).

The tenth patch (`0010`) drops the files a file manager copied where Ctrl+V would paste them: with
files an X client copied on the clipboard, Ctrl+V drops them onto the middle of the focused window's
top-level window, named as the seventh patch names dropped files, and goes no further. LINE pastes
copied files only as pictures or as their names, given what Windows' Explorer copies too, and sends
the files a drop gives it. With no file on the clipboard, with what a Windows program
copied, or onto a window that takes no drop there, the key goes on as a paste.

The eleventh patch (`0011`), in Wine's common dialogs, shows the desktop's own file chooser in place
of Wine's dialog when the application opens the Common Item Dialog (`IFileOpenDialog`,
`IFileSaveDialog`), as Qt opens LINE's: the dialog asks the desktop's file chooser portal
(`org.freedesktop.portal.FileChooser`) from comdlg32's new Unix library, which loads D-Bus at run
time, with what the application asked for (several files, a folder, the file types, the folder to
start in, the name to save as) and the owner's X window as its parent, over which the desktop's
dialog then shows. While it shows, the owner takes no input and its messages go on, as under a
modal dialog, and once it closed the owner is the active window again. The files chosen are named
as the application takes them: by a drive, else through the profile's link to the shared folder
that holds them, else through a link to their folder from `C:\windows\temp\dropped`, as dropped
files are; a folder's link there lasts. Wine's own dialog opens as before when the desktop offers
no file chooser, for a dialog with controls of the application's own, for a 32-bit application,
and when `folders.dialogs` is `wine`, which ya-line passes to Wine as `WINE_FILE_DIALOG=builtin`
(`docs/folders.md`). The overlay is built with D-Bus's headers for it (`--with-dbus`);
the other files it builds are the same bytes with them.

The twelfth patch (`0012`) copies the screen through the desktop's screenshot portal
(`org.freedesktop.portal.Screenshot`) where the root window shows none of it: under Xwayland,
outside a virtual desktop. An application copies the screen through the screen's DC
(`GetDC(NULL)`, `BitBlt`), as Qt's `QScreen::grabWindow` does for LINE's capture tool, and Wine
reads the root window, which rootless Xwayland does not draw the screen on: on a Wayland desktop
LINE's capture showed and sent a black picture. The driver tells Xwayland by its
`XWAYLAND` extension, or by its outputs' names (`XWAYLAND0`), as Xwayland before 23.1 has no such
extension, and asks the portal from its Unix side, which loads D-Bus, libpng and libXrandr at run
time. It asks not interactively, with the X window of the process's topmost window as the parent,
over which a desktop that asks the user first shows its question: LINE shows its capture's window
over the screen before it copies it. The portal is asked once in a run of copies, which ends when
the copies stop for two seconds; its picture serves the copies of the next moment and a half, as
the sixteen parts of one LINE capture, at the screen's scale, and those of a moment and a half
after the window it was asked over stopped showing, as the copy of the part chosen LINE makes as
it closes its capture's window: one question for a capture. The other copies of a run read the
root window, so that copies made over and over, as WebRTC's GDI capturer in LINE's call plug-in
makes them to share the screen, ask once. The picture's file is removed once read, as GNOME's
portal writes it among the user's pictures. On X11 nothing changes: the root window holds what the
desktop's compositor shows, LINE's capture included.

The thirteenth patch (`0013`) draws a fullscreen window larger than its monitor where the window
manager shows it. LINE's capture window reaches 50 pixels beyond the screen on every side; Wine
asks for it to be fullscreen, the window manager fits it to the monitor, and Wine keeps the
rectangle LINE gave it, so as not to fight an application that insists on its rectangle. It drew
the window from the X window's corner as if it were the window's, while the pointer comes in screen
coordinates: what LINE drew lay 50 pixels right of and below the pointer, a region dragged out
showed off from it and a click on a button of the capture missed (on GNOME and Xfce).
The window's surface, its shape and the regions an Expose names are now drawn that far off, so that
what the window draws shows where it is, and what lies beyond the monitor is not seen, as on
Windows.

The fourteenth patch (`0014`, from the fifth revision on) takes the portal's picture before LINE's
capture window shows, where the window manager shows a fullscreen window alone. LINE shows its
overlay, transparent, over the whole screen, and then copies the screen beneath it; Wine asks for
the overlay to be fullscreen, and sway shows a fullscreen window alone, hiding every other window
of its workspace and drawing black beneath it. The portal's picture, taken as the copies began,
held black and what the overlay drew: on sway, LINE's capture showed black on `ya-line4`. Where the
window manager is wlroots', which names itself `wlroots wm` and is sway's, the driver now asks the
portal as a layered, topmost popup window that covers the whole screen and that Wine puts in
fullscreen is about to be mapped, from the window's thread, before the map, with the topmost window
that shows already as the parent; the picture serves the copies made under the window and the copy
made as it closes, one question a capture as before. Elsewhere, as under GNOME, which shows what
lies beneath a transparent fullscreen window, the picture is taken as the copies begin, as before.
A picture taken before the window shows holds nothing the window draws, which LINE's, transparent,
does not miss. Proven with the Stand-in in a sway Bench with sway's own portal
(`crates/ya-line/tests/screen_capture.rs`): on `ya-line4` every part of its capture was black, on
`ya-line5` each held the screen.

The fifteenth patch (`0015`, from the fifth revision on) copies the part of the portal's picture
where the monitors are. The twelfth took the picture to cover the root window, and a copy's
coordinates for the root window's. Under sway, whose configuration places an output anywhere on
its layout, the root window begins at the layout's origin whether an output is there or not,
while xdg-desktop-portal-wlr's picture covers the outputs alone, and the screen's DC addresses the
virtual screen from its top left corner. With the only output at 1920,0, each copy took the part
of the picture at four sevenths of its place across: LINE's capture showed the left of the screen
stretched across it, and the part chosen out of place. A copy now maps the virtual screen onto the
picture, which covers it at the desktop's scale; under GNOME, whose portal's picture is the stage
that the root window covers, nothing changes. Proven with the Stand-in in a sway Bench whose output
lies at 1600,600, with gaps that show sway's background around the Stand-in's window: on the fifth
revision as first built, parts held other places of the screen; with the fifteenth patch each
holds what sway showed there.

The sixteenth patch (`0016`, from the fifth revision on) shows LINE's capture window over the other
windows without the window manager, where the window manager shows a fullscreen window alone. With
the fourteenth patch the capture held the screen, but the user chose a part of it over black: sway
still showed the capture window, fullscreen, alone. A popup window that covers the whole virtual
screen, layered and topmost, is now override-redirect under wlroots' window manager, whatever
would have it managed otherwise (its activation, a system menu, a window it owns): it shows where
it is, beyond the screen as on Windows, over the other windows, which stay shown beneath it, and
takes the pointer there. Keys reach it as Windows sends them, to the active window: sway gives it
no keyboard focus, as ya-line marks the application's override-redirect windows notifications
(`docs/session.md`), and keeps the focus on the window that had it, which is of the same process.
Not asking for fullscreen alone would not do: Wine has the window manager size a window that
covers its monitor, and sway would tile it, or float it and fit it to the screen. The fourteenth
patch's picture is taken before such a window shows still, and holds the screen whatever the window
draws. Proven with the Stand-in in a sway Bench with sway's own portal, its output at the layout's
origin and away from it: sway showed what lies beneath the capture's window, where it showed black
on the fifth revision as first built, the window's mark showed where the window drew it and took a
click there, and a key pressed on sway's seat reached the window.

The seventeenth patch (`0017`, from the fifth revision on) keeps a window that shows already,
override-redirect, from the window manager when Wine activates it. As a topmost window that has the
activation closes, LINE's capture window among them, Wine activates the next window below it that
shows and is enabled. LINE draws the shadow of each of its windows with thin layered windows along
its edges, topmost tool windows it leaves enabled (`docs/session.md`), so the window Wine activated
was one of these, and Wine makes the active window a managed one as its place or picture next
changes: sway floated it in the middle of the screen and made it 75 by 50, its least floating size,
where it stayed after LINE's capture. Activation now makes a window managed only as it shows: one
that shows already stays override-redirect, and Wine gives it the input focus itself, as it does
any window that bypasses the window manager; a window shown with activation is managed as before,
and nothing changes for one that its styles, its covering its monitor or the popups it owns have
managed. Windows shows a window it activates where and as it showed it. Which window Wine
activates is left as Wine has it: Microsoft documents that Windows passes over a window with
`WS_EX_NOACTIVATE` then, which LINE's shadow windows are not, and no public source says whether it
passes over a tool window. Under sway, the active window then stays the hidden shadow window until
the user or LINE activates another, as it did before this patch, when sway gave it the keyboard's
focus. Proven with the Stand-in, its Shadow windows made as LINE's are, its main window floating
smaller than the screen in a sway Bench and an i3 Bench (`crates/ya-line/tests/shadows.rs`): on
the fifth revision as amended for the sixteenth patch, the Shadow window Wine activated as the
capture's window closed showed, managed, 630 by 50 in the middle of sway's screen and 628 by 50
under i3; with the seventeenth patch, none of the Stand-in's windows but its main window is the
window manager's.

The eighteenth patch (`0018`, from the fifth revision on) asks the portal with a window the window
manager manages as the parent of its question. The driver took the topmost window of the process
that Windows considers shown, and LINE's shadow windows, topmost, came first, while ya-line hides
them and Wine maps none that lies off the screen: under sway, asked as LINE's capture window was
about to show, the question's parent was one of them, not LINE's main window, and a copy made with
no window of LINE's over the others, as a screen shared in a call is copied, would have had the
question belong to a window that does not show. It is now the topmost window of the process that
the window manager manages, one that does not bypass it, as a dialog belongs to no other window,
counted before the window manager shows it: LINE's main window under sway, and its capture window
where the window manager manages that, as GNOME's does, though it may not show yet as the copies
begin. Proven with the Stand-in, its Shadow windows made as LINE's, in a sway Bench with a fake
portal: the question's parent was a Shadow window before the eighteenth patch, and is the main
window with it; and in GNOME's own Bench the question shows over the capture's window, where a
first version of the patch, which counted a window only once it was mapped, had it belong to the
main window, the capture's window not mapped yet as its copies began.

The `ntdll.so` patch:
Wine 11.21 does
not answer `NtQueryInformationProcess` with `ProcessImageFileMapping` (information class 44), with
which LINE asks whether a helper that connects to it, its updater or its call plug-in, runs the
program it should; without an answer it turns the helper away, and a call never starts.
The patch answers it. ya-line carries it until Wine itself answers, and then
moves the pin back to a plain build.

- `scripts/build-runtime-overlay` builds each overlay the manifest names, into
  `target/runtime-overlay/<id>/` by default, in a container of its own
  (`packaging/runtime/overlay.Dockerfile`): Ubuntu 22.04, so that the file needs no glibc newer
  than 2.35, pinned by digest, with its packages from Ubuntu's snapshot of one day, and Wine
  configured as the pinned build was, with its prefix, so that the paths Wine keeps in the library
  are the build's. It builds each file the overlay names: a Unix library
  (`lib/wine/x86_64-unix/NAME.so`, stripped) or a Windows library
  (`lib/wine/{x86_64,i386}-windows/NAME.dll`, linked with no time in its header), from the patches
  its revision carries (above). The revisions of one Wine release are built one after another in
  one tree, in which each finds exactly the files its patches make, so that only what a revision
  changes is compiled again. Two builds give the same bytes; what was built is checked against the
  manifest, and a file that is not the one it pins fails the build, which prints each file as the
  manifest names it.
- Both AppImages carry each overlay in `usr/share/ya-line/runtime-overlay/<id>/`, each file at its
  path in the Runtime; their build builds it again and fails unless it is the one the manifest pins
  (`docs/appimage.md`). `YA_LINE_RUNTIME_OVERLAY` names another folder of the same layout: the tests
  give ya-line `runtime-overlay` in the test-asset folder, which `scripts/fetch-test-assets` builds.
- An install unpacks the archive, then puts each file of the overlay in place of the archive's: it
  is copied beside its place, the copy is checked against the manifest's SHA-256 and given the
  archive's permissions, and it is renamed into place, so that a link there is replaced, not
  written through. Only then is the Runtime asked its version and recorded, file by file, so that
  Repair takes the overlay's file for the Runtime's own. A ya-line that is neither the AppImage nor
  given a folder fails with `runtime/overlay-missing`, and one whose file is not the one the
  manifest names with `runtime/overlay-mismatch`; either leaves no Runtime.
- A patched Runtime is never installed, or taken as installed, without its overlay. Its stamp
  records the overlay's files with their SHA-256, and an install whose overlay is not this build's
  is made again. The Compatibility list says which Runtimes are patched (`patched`), and takes no
  overlay from the list itself: a ya-line that does not carry a patched Runtime's overlay refuses to
  install it (`runtime/overlay-missing`) rather than install the plain archive under its
  identifier, and keeps one an earlier ya-line installed with its overlay as it is.
- The Stand-in asks the same question of its own helper at each start (`docs/stand-in.md`): the
  Stand-in's test and the Fresh-install run of the AppImage fail unless the Runtime answers it.

### Moving the pin

1. Choose the build and download its archive. Note its SHA-256, its size and the total size of
   its files (`tar -tvJf ARCHIVE | awk '{s+=$3} END {print s}'`).
2. Add a `[[runtime]]` entry for it and point `recommended` at it. Keep the old entry while
   Environments may still use it.
3. Keep Wine's licence texts of the new version in `packaging/appimage/licences/runtime/` and
   its version in `wine-version` there, which the AppImage's build checks.
   For a Runtime ya-line patches, name the release's source (`overlay_source` and its SHA-256),
   carry the patches over to that release's folder in `packaging/runtime/patches/`, mark it
   `patched` in the Compatibility list, and list the overlay's files with a checksum of zeros:
   `scripts/fetch-test-assets` downloads the source and builds the overlay, which fails and prints
   each file as the manifest names it. Write those values in, and run it again.
4. Run `scripts/fetch-test-assets`, then `scripts/check --test runtime_pinned`: the pinned-Runtime
   test installs the new pin from a Bench's local server and starts a Windows program with it in
   both Bench kinds. The whole check (`scripts/check --whole`) runs it with every other test file.

To try a manifest before building it in, point `YA_LINE_RUNTIME_MANIFEST` at a file in the same
format. Tests use the same variable.

The Compatibility list (`docs/compatibility.md`) names the same Runtimes with the same fields, and
the same recommended one; a unit test keeps the built-in list and the manifest in step, so a moved
pin is moved in `compatibility/list.json` too.

## Where things live

| Location | What |
|---|---|
| `<data>/runtimes/<id>/` | A Managed runtime. Its `ya-line-runtime.toml` records the identifier, the Wine version it answered with when installed, and the archive's checksum and address. A directory without that file is not a Runtime. |
| `<data>/runtimes/<id>/ya-line-runtime.files` | What the Runtime holds, file by file, as ya-line installed it, or as LINE's step signed it since: every folder, every link with where it leads, every file with its mode, size and SHA-256. Repair compares the Runtime with it, and installs the Runtime again when anything differs (`docs/reset.md`); a Runtime an older ya-line installed has none, and Repair installs it again to have one. |
| `<data>/runtimes/.partial-<id>-<pid>/` | A Runtime being unpacked. It is renamed to `<id>` only when complete; when an older `<id>` is there, the two change places in one step and the old one is then removed. One left by an interrupted install is removed by the next `update` or Provisioning. |
| `<data>/runtimes/.lock` | Held while an install runs, and while an update removes the Runtimes no longer kept; a second install waits. |
| `<data>/runtimes/.kept.toml` | The Current runtime (`current`) and the Previous one (`previous`), by identifier. A temporary `.kept.toml.<pid>` left by a write cut short is removed by the next `update` or Provisioning. |
| `<cache>/downloads/` | Archives being downloaded (`.part`) or downloaded but not yet unpacked. An archive is removed once its Runtime is installed. |

`<data>` and `<cache>` are ya-line's XDG data and cache directories, or `data` and `cache` under
`YA_LINE_ROOT`.

## Downloads

The full AppImage (`docs/appimage.md`) carries the recommended Runtime's archive in
`usr/share/ya-line/runtimes/`, under the file name of its address. A `ya-line` that runs from that
image, installing a Managed runtime whose archive the image carries by that name, checks it against
the SHA-256 the Runtimes' list names, with the same progress as a download kept from before, and
unpacks it from there into the data folder, as it would a download: nothing is downloaded, and the
image keeps its archive. One that is not the archive named, or cannot be read, is no use, which a
`carried` record says with the reason before the Runtime is downloaded (`docs/records.md`). A later
Runtime, by an update or a list that recommends another, is downloaded as by the other variant.

- Addresses in the manifest are HTTPS, and a redirect to plain HTTP is refused.
- Certificates are checked against the Host's certificate authorities (`SSL_CERT_FILE` is
  honoured), or against a bundled copy of Mozilla's list when the Host has none.
- `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` (and their lowercase forms) are
  honoured; loopback addresses never go through a proxy. A `NO_PROXY` entry is a host name or a
  domain, or `*`. The proxy must be an HTTP proxy: a `socks` address is refused with
  `runtime/download-failed` rather than bypassed.
- `YA_LINE_DOWNLOAD_MIRROR` sends every download to a mirror: `https://HOST/PATH` is fetched from
  `MIRROR/HOST/PATH`. The checksum is verified all the same. A mirror is an `https://` address, or
  an `http://` address on this machine (loopback); Benches set it to their local server.
- An address whose host is under `.invalid`, which no network resolves (RFC 6761), such as the
  Stand-in's installer's, is fetched from a mirror only: without one, the download fails at once,
  and no resolver is asked for the name.
- A download that cannot be written to the cache directory fails with `download/cache-failed`,
  one that fails on the way with `runtime/download-failed`. The reason, which goes into the logs and
  the Diagnostic report, names the host and what failed, never a proxy's address nor the credentials
  a mirror's can hold.

## Unpacking

Every entry of the archive must lie under its top directory. ya-line refuses the whole archive
(`runtime/unsafe-archive`) and installs nothing when an entry:

- has an absolute path or climbs with `..`;
- lies outside the top directory;
- is anything but a directory, a regular file or a symbolic link (hard links, devices and pipes);
- is a symbolic link to an absolute path or out of the Runtime;
- is a symbolic link whose target runs through another link of the archive (`t/dot -> .` and
  `t/esc -> dot/dot/../..` would lead out while reading as staying in);
- shares its path with a symbolic link, or lies below one.

Links are made after every file is written, so no file is written through a link from the
archive. Then the kernel resolves every link beneath the Runtime's directory (`openat2` with
`RESOLVE_BENEATH`), and one that leads out is refused whatever the checks above concluded.
Files keep only their permission bits: set-user-ID, set-group-ID and sticky bits are dropped.

## What is not bundled

The Host libraries Wine itself loads (graphics, fonts, sound) come from the Host; ya-line does not
bundle them.
