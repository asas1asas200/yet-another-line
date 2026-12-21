# Provisioning

Provisioning brings an Environment to the state the running ya-line build expects: the Runtime is
there, the Prefix exists and is set up, and the application of the Environment's App profile is
installed. It is an ordered list of Provisioning steps. Each step has a `check`, which answers
satisfied, needed or cannot tell, quickly and without changing anything, and an `apply`, which is
idempotent and safe to interrupt and run again. The engine runs every check first, then applies
only the steps that need it, in order, and stops at the first that fails, naming it. Once a step
was applied, each later step that was satisfied is checked again before it is passed over: a step
can undo what a later one made, as Wine, updating the Prefix for another Runtime, brings back the
drive and the place the Shared folders step removes. Repair (`ya-line reset repair`,
`docs/reset.md`) applies every step, whatever its check says, and checks each after it as always;
each step then does in full what it would do for an Environment it had never made ready, beyond
what its check looks at: the Runtime is compared with the record of its files, the Prefix is
brought up to the Runtime again, and the installer runs over the application.

The engine and the steps are `crates/ya-line/src/provision.rs`; the Environment, its stamp and its
places are `crates/ya-line/src/environment.rs`.

## The command

```bash
ya-line provision
```

Nothing happens before the user has acknowledged the first-run notice (`docs/notice.md`): until
then the command prints the notice and fails with `notice/unacknowledged`, having installed nothing;
`--acknowledge` records the acknowledgement and goes on. So does every Provisioning, a start's, a
Repair's and a Reinstall's too.

Once the command holds the Environment's lock, it removes what an interrupted run left half made
(below), so that this does not count as used disk space. Then Doctor's blocker checks run
(`docs/doctor.md`): a Host that cannot run the application, such as one without an X display, the
libraries Wine needs or the disk space Provisioning still needs, stops the command before it
downloads or installs anything. Each blocker that failed is reported as its `check` record, and the
command fails with the first one's code, its reason carrying the command that installs what is
missing when that is the remedy. Then it reports each step's check as a `step` record, then for each
step it applies `applying` and `applied`, with `progress` records while it works, and ends with a
`provision` record that names the stamp's state. When a step fails, its `step` record says `failed`
with the reason, the error record follows, and nothing after that step runs. Running the command
again picks up where it stopped: a killed run leaves nothing that the next run does not finish or
remove.

One Provisioning of an Environment runs at a time: another reports a `wait` step and waits for it.
While the application runs (`docs/session.md`), `ya-line provision` changes nothing and fails with
`provision/prefix-busy` at once; `ya-line start` provisions only when the application does not run.
What Wine keeps of a Session for some seconds after the application has ended is waited for.
Every Wine process Provisioning starts carries `YA_LINE_PROVISIONING`, so that neither it nor what
an interrupted run left behind is taken for the application.

Each run first ends and removes what an interrupted run left of a Prefix it was making, whether or
not the `prefix` step needs applying: its programs are found in the process table by the temporary
Prefix's name, so that one which had not yet made its directory is ended too, and the search is
repeated until it finds nothing; the folder in `/tmp` in which Wine kept its server goes with it.
What a killed run left of a file it was writing into the Environment's folder, `<name>.<pid>` beside
the file, is removed too, and so are a Runtime half unpacked, unless another run is installing one
now, and an installer half downloaded; what is there of a Runtime's archive stays, as its download
goes on from there. What a killed run left beside a file elsewhere, such as ya-line's copy of
itself, the settings or a menu entry, goes when that file is next written.

Before the checks, and again before each step that changes the Prefix, the engine waits up to
twenty seconds for the Prefix's Wine programs to end (one an interrupted run left could still be
changing what a check reads), and fails with `provision/prefix-busy` if they do not. Programs of the
Prefix that did not end in time after a step are ended. Whenever ya-line ends a Prefix's programs,
the wine server goes first, which writes the registry out; only then is what is left killed (under
Wine 11 the programs a wine server served do not end with it).

A second run on a ready Environment checks every step, finds each satisfied and changes nothing,
not even a file's time.

## The steps of this build

| Step | Satisfied when | Apply |
|---|---|---|
| `runtime` | The selected Runtime is there and answers `wine --version`, and a Managed one this build's manifest names was installed with the files the manifest names for it, its archive and its overlay, as its record names them (`docs/runtime.md`). | Installs the Managed runtime that is selected (the Current one the recommended Runtime stands for, or one named by identifier), from the Runtimes the list in use names (`docs/runtime.md`), and records it as the Current one when none is; one installed with other files, as an earlier build put in under the same identifier, is installed again, from the archive, with this build's overlay. A System runtime or a Wine at a path that is not there is not ya-line's to install: `runtime/not-found`. |
| `font-downloads` | Nothing is left to download: `fonts.download` is off; or the Environment was made ready before (it has a stamp), so that a newer ya-line never downloads at a start; or every language the application shows and emoji has a font, or the font ya-line offers for it is in the Environment; or fontconfig gave nothing to tell by, which Doctor reports (`host/fonts`). | Downloads each font ya-line offers for what no font covers, as `ya-line fonts download` does: resumed, checked against its checksum, from the download cache into `<environment>/fonts/` (`docs/fonts.md`). Changes nothing in the Prefix. |
| `prefix` | The Prefix exists, is 64-bit (`#arch=win64` in `system.reg`), was brought up to the selected Runtime's Wine (its `.update-timestamp` holds the time of that Wine's `wine.inf`, as Wine compares them; a Prefix whose updates were switched off, or a Wine without a `wine.inf` beside its `bin` folder, counts as brought up) by an update that finished (Wine notes that time before it does the work, so ya-line keeps a mark, `.ya-line-updating`, in the Prefix until the update is done), and Wine's menu builder and its stand-alone tray window are switched off in its registry. | Creates the Prefix under a temporary name, `prefix.partial-<pid>`, and gives it its own name only when it is complete. A Prefix that exists keeps what is in it: one made ready by another Wine is brought up to this one with `wineboot --init`, which updates a Prefix that holds another Wine's time (`--init --update`, which updates any, for a Repair and after an update that did not finish; `--update` alone would also start what the Prefix registers to start with Windows, which may be the application), with an empty home and no Mono or Gecko, as when it was made, and the Wine it was brought up to is noted (`prefix-wine.toml`), so that a Wine that keeps its `wine.inf` elsewhere than ya-line looks is not updated again at every start; then it gets the settings it lacks. |
| `graphics` | Wine's graphics driver is `x11` (ADR 0004). | Sets `HKCU\Software\Wine\Drivers` `Graphics` to `x11`. |
| `fonts` | Wine's processes see the fonts through ya-line's font configuration, `<environment>/fonts.conf`, as it is to be written now, and the links of `<environment>/wine-fonts/` lead to the fonts they may load as these are now; Wine keeps none of the Host's fonts registered but by those links; and the Prefix names, for each Windows font of Chinese, Japanese, Korean and Thai and for Windows' emoji fonts, the font that stands in for it, chosen from those fonts (`docs/fonts.md`). | Writes the configuration and makes the links (the Prefix step does both too, before a new Prefix boots), lets fontconfig read the fonts that changed into the Environment's cache, then sets those values under `HKCU\Software\Wine\Fonts\Replacements`, removes the ones no font stands in for any more and the Host's fonts Wine registered otherwise than by those links, in one `reg import`. |
| `input` | Wine asks the input method in the input style the settings choose, whichever input method runs (`docs/input.md`): over-the-spot unless `input.style` names root. | Sets `HKCU\Software\Wine\X11 Driver` `InputStyle` to `overthespot` or `root`. |
| `scale` | The Prefix's DPI is the scale `display.scale` names, or ya-line's guess at what the desktop wants, made once for the run (`docs/scale.md`). | Sets `HKCU\Control Panel\Desktop` `LogPixels` to 96 times the percentage over 100. |
| `dll-overrides` | Each library the App profile has Wine load in its own way for one of the application's programs (`[[dll_overrides]]`, `docs/app-profile.md`) is a value of `HKCU\Software\Wine\AppDefaults\<image>\DllOverrides` with the profile's order, and no override ya-line set earlier is left that the profile no longer names. | Sets those values and removes the ones ya-line set that the profile no longer names, in one `reg import`, recording the ones it sets in `<environment>/dll-overrides` first, beside the ones recorded already, and the ones it set after; a value it did not set, the user's own or another program's, is never touched. |
| `winrt-classes` | While the selected Runtime has the `video-messages` capability (`docs/runtime.md`), the Prefix registers the Windows Runtime classes of video messages, `Windows.Storage.StorageFile`, `Windows.Storage.StorageFolder`, `Windows.Media.Editing.MediaClip`, `Windows.Media.Editing.MediaComposition`, `Windows.Graphics.Imaging.BitmapDecoder`, `Windows.Graphics.Imaging.BitmapEncoder`, `Windows.Graphics.Imaging.BitmapPropertySet`, `Windows.Graphics.Imaging.BitmapTransform`, `Windows.Graphics.Imaging.BitmapTypedValue` and `Windows.Graphics.Imaging.SoftwareBitmap`, which `windows.storage.dll` serves, and `Windows.Media.MediaProperties.MediaEncodingProfile`, `VideoEncodingProperties`, `AudioEncodingProperties`, `ContainerEncodingProperties` and `MediaPropertySet`, which `windows.media.dll` serves, for 64-bit and for 32-bit programs: `HKLM\Software\Microsoft\WindowsRuntime\ActivatableClassId\<class>`, and the same key under `Wow6432Node`, name `C:\windows\system32\<library>` in `DllPath`, as Wine writes both (a 32-bit program's `system32` is the Prefix's `syswow64`). `Windows.Media.Transcoding.MediaTranscoder`, which re-encodes the video, is not among them: Wine 11.21 registers it itself, with `windows.media.dll`, whose plain version answers it with stubs. On another Runtime, no key of these classes is left, whoever wrote it. Wine registers the classes itself when the Runtime that has them makes the Prefix or brings it up, but not when a Prefix another Runtime made moves to it without an update, as Wine updates a Prefix only for a `wine.inf` of another time; and a Rollback to a Runtime without them leaves the keys Wine wrote, as the plain library neither writes nor removes them. Wine 11.21 registers none of these classes, so no key of a plain Runtime's goes. | Writes each key that is missing or names another library, with the library and a mark of ya-line's own (`"ya-line"="video-messages"`), in one `reg import`; on a Runtime without the capability, removes each key of the classes in one `reg import`, with or without the mark. Wine's registrations of other classes stay. |
| `handoff` | Wine hands the links the application opens to ya-line's handler, `<data>/bin/ya-line-open-url`, as it is to be written now, and Wine's browser list names it alone (`docs/handoff.md`). | Writes the handler, then sets `Browsers` and `Mailers` under `HKCU\Software\Wine\WineBrowser` to its path. |
| `folders` | The Prefix's Shared folders are as the settings say (`docs/folders.md`): no drive leads to the Host's root and Wine's shell lists no `/` among its places; Desktop, Documents, Downloads, Pictures and Videos of the Prefix's Windows user are links to the Host's user directories while shared and those are there, folders of the Prefix's own otherwise; each folder shared as a drive has its drive; and no drive ya-line made earlier is left that no setting names. | Removes the drives that lead to `/`; makes each personal folder a link or a folder of its own, renaming a folder of its own that holds files rather than emptying it, never touching what a link leads to; makes and removes the drives, recording the letters it made in `<environment>/shared-drives`; and removes Wine's `/` place with one `reg import`. |
| `application` | The App profile's entry point is in the Prefix, the installed version can be read, and `installed.toml` records an install of this profile as complete. An installer that wrote its files and then failed, or a run killed before it recorded the install, leaves it needed. | Downloads the installer (below), runs it from the Prefix's drive C: with the profile's arguments and time limit, waits for its programs to end, and records which installer ran. |
| `line-runnable` | LINE's profile only (ADR 0008): the Runtime's libraries are signed with ya-line's certificate and the Prefix's copies of them (`system32`) are the signed files, both told by one library LINE checks, `crypt32.dll`; the certificate is trusted in the Prefix, and LINE's data folder is there. A new Runtime brings unsigned libraries and makes it needed again. | Signs the Runtime's Windows libraries with ya-line's certificate, which it makes once and keeps in its data folder (`line-signing/`), by itself, with no tool of the Host; puts them in place of the Prefix's copies that differ, which Wine made when it made the Prefix, before the signing, leaving alone any file without Wine's builtin mark, such as a native library installed into the Prefix; in both places `crypt32.dll` goes last, once the others are on disk, so that work cut short is not taken for finished; imports the certificate into the Prefix's Root store with the Runtime's `certutil`; and creates LINE's data folder. |
| `desktop` | The default Environment only, once ya-line was started from an AppImage (`docs/desktop.md`): the menu entry `ya-line-default.desktop` in the desktop's folder of menu entries runs that AppImage and names the window class of the application's windows, hidden entries name the windows of its other programs and the Launcher window's (and none of ya-line's names a program the profile no longer has), ya-line's icon is in its data folder, and while `general.start_on_login` is on the same entry, starting the application hidden, is in the desktop's folder of what starts on login, and none of ya-line's is there while it is off. Satisfied when no AppImage is known. | Writes the icon, the entry, the hidden entries and the file that starts the application on login, each beside itself and renamed into place, noting first each of the desktop's two folders it makes, or removes ya-line's file that starts the application on login. It writes on the Host only. |

## The Prefix and the Host

The Prefix is 64-bit and is created without Mono and Gecko (`mscoree` and `mshtml` are disabled
while it is made), so no installer prompts for them. Wine's menu builder is switched off twice:
every Wine process ya-line starts gets `winemenubuilder.exe=d` in `WINEDLLOVERRIDES`, and the
Prefix's registry disables it, so that programs a Wine process starts on its own are covered as
well. Wine therefore writes no menu entries, icons or file associations on the Host.

Every Wine process follows the Host's time zone. Wine reads it through the Host's C library, from
`TZ` or else `/etc/localtime`, and also hands `TZ` to Windows programs as it is, where the Windows
C library reads it in its own form, a name and an offset (`JST-9`): a zone named the Host's way
(`TZ=Asia/Taipei`) put a Windows program's local time at UTC, and LINE showed every time in UTC.
So, as the Host's C library does, ya-line counts `TZ` as a zone when a zone file of that name is
there (in `TZDIR`, or `/usr/share/zoneinfo`), and as a rule otherwise. A zone that is the system's,
the same file as `/etc/localtime`, is left out of a Wine process's environment, and Wine follows the
system's zone with all its rules; any other zone is replaced by the rule its file ends with
(`TZ=Asia/Tokyo` becomes `JST-9`), which both read, though the Windows C library keeps its own dates
for summer time; a rule stays as it is; a zone whose file cannot be read is left out. With
`/etc/localtime` naming Asia/Taipei, LINE 26.7.0.4043 showed its times in Taipei's time without `TZ`
and with `TZ=Asia/Taipei`, and in Tokyo's with `TZ=Asia/Tokyo`.

Wine's shell shows a stand-alone tray window of its own when no XEmbed tray takes the application's
tray icon, such as on a desktop without a tray, or while the Tray bridge is switched off. The
Prefix's registry switches it off (`HKCU\Software\Wine\Explorer` `ShowSystray`, a `REG_DWORD`
of 0), so it never shows: the icon shows in a tray, or at a StatusNotifierItem host through the
Tray bridge, or nowhere (ADR 0007).

Making a Prefix, Wine links its personal folders (Desktop, Documents, Downloads, Music, Pictures,
Videos, Templates) to the Host's folders of the same purpose, which it finds through the home
directory, and then writes into them (`Pictures/Screenshots`). So `wineboot` makes the Prefix with
an empty home of its own, without the XDG variables of the Host's configuration, data and state,
and the Prefix's personal folders are folders inside it; any link to a place outside the Prefix
that is left all the same is turned into a folder. Its cache stays the Environment's
(`XDG_CACHE_HOME`): without it, Mesa would keep the shader cache of `wineboot`'s windows in the
`.cache` of the home the user database names, which an empty `HOME` does not change, as a
Fresh-install run found. Which folders are
shared with the Host is the `folders` step's to decide: it links those the settings share
(`docs/folders.md`). An installer's desktop shortcut stays in the Prefix all the same: the
`application` step runs the installer with the personal folders made folders of the Prefix's own
for the time it runs, removes the shortcuts it left there, and links them again.

A Windows program Provisioning runs is given the files it needs on the Prefix's drive C:, in
`C:\windows\temp\ya-line`, and they are removed when it has ended: the installer, linked there from
the download where both are on one filesystem and copied otherwise (Doctor counts the copy), the
values `reg import` reads, and LINE's certificate. The Prefix has no drive for the Host's own tree
(`docs/folders.md`), so a path outside the Prefix would reach the program only by Wine's `\\?\unix\`
name for it, and LINE's installer ends at once with exit status 2 when it is started by one.
The Stand-in's installer ends too, with 6, so that the tests see it.

Every Wine process ya-line starts in a Prefix, Provisioning's among them, runs in the Environment's
locale (`environment.<name>.locale`, `docs/session.md`), made available as the first of them starts:
the launch environment's for `system`, else the one the setting names, compiled once into
ya-line's data folder when the Host lacks it. A Wine process writes its locale's conventions into
the Prefix's registry when they are not there, so one in another locale would change what the
application reads. No check compiles a locale.

Every Wine process ya-line starts in a Prefix runs as one Windows user, `user` (`USER` and `LOGNAME`
are set to it), whoever runs ya-line. Wine names the user's profile, `C:\users\NAME`, where the
application keeps its data, after `USER`; a Prefix used under another Unix user name, moved to
another account or started by another tool would otherwise get a second, empty profile, and the
application would seem to have lost its data, LINE its login among it. ya-line looks for the
application in that one profile only.

The pinned Runtime is built without the menu builder (`winemenubuilder.exe`), so with it the
switches change nothing; a distribution's Wine, used as a System runtime, has it, and starts it
whenever a program saves a shortcut into the Start menu or onto the desktop, as installers do. The
tests provision on both, with the Stand-in's installer saving such shortcuts, and find the Host's
menu, MIME, icon and desktop directories empty; with the switches removed, the distribution's Wine
fills them.

Each Provisioning, a `ya-line start`'s too, once it holds the lock and finds the application not
running, writes its records but its progress, each with the time it was written, the error it ends
with among them, to `<state>/logs/<environment>/provision.log.part`; every record's values are read
first, and the home path, the user's name and the host's name replaced, as in the Diagnostic report
that quotes the log (`docs/report.md`). When it has ended, the log of one that applied a step or
failed becomes `provision.log`, the earlier ones moved along (`provision.1.log` is the last,
`provision.9.log` the oldest kept), and the log of one that found everything ready, as most starts
do, is removed, so that the log of the install that mattered stays. A log a Provisioning cut short
left is kept as the last one when the next begins.

Every Wine process ya-line starts gets the launch environment ya-line was started with, without
`WINEARCH`, `WINELOADER`, `WINESERVER` and `WINEDLLPATH`, which would make it use files other than
the Runtime's own, and with `WINEPREFIX`, `WINEDEBUG=-all`, `WINEDLLOVERRIDES`, the Environment's
cache folder as `XDG_CACHE_HOME` and NVIDIA's shader cache in it set
(`crates/ya-line/src/childenv.rs`, `docs/session.md`).

A Provisioning that is to change the Environment, `ya-line provision` and a reset's, refuses while
the application runs or a Supervisor holds the Environment, as one that is about to start it does; a
`ya-line start` that finds another start's Supervisor there leaves the Environment to it. The
application, in turn, does not start while a Provisioning or a reset holds the Environment's
Provisioning lock (`session/environment-busy`, `docs/session.md`).

## Registry changes

Steps change the registry through Wine (`wine reg add`), never by editing its files. A change
counts as applied only once every process of the Prefix has ended, the wine server last: it writes
the registry out as it ends. Checks read `user.reg` and `system.reg` directly, without starting
Wine, so they are quick and change nothing; they see exactly what has been written out.

Left to itself, the wine server ends four to eight seconds after the last program: it waits three
seconds for another one, then for Wine's own services to end. An install, whose steps each start
Wine, waited so for most of its minute. So once a step's programs have ended and only Wine's own are
left, which are there for the others alone (the server, its services and its desktop, as
`procs::is_wines_own` tells them), ya-line ends them, the server first. A Prefix whose `wineboot`
ended so holds the same registry keys and files as one left to itself, but for what differs between
any two Prefixes, their identifiers and times (compared on the pinned Runtime, 2026-12-21). Any other
program is waited for, as before: one an installer leaves running may still be installing.

## The installer download

The installer comes from the address in the App profile, over HTTPS. A redirect is followed only to
the address's own host or to a host the profile lists in `installer.redirect_hosts`, and only over
HTTPS; any other redirect fails with `application/redirect-refused` and nothing is downloaded.
`YA_LINE_DOWNLOAD_MIRROR` serves every address of the chain, and the same rules apply to the
addresses it stands for, but only a mirror on this machine is used for the installer: nothing checks
what a mirror serves here, and ya-line runs it. Any other mirror is not used for installers.

Nothing pins an installer's checksum (LINE's server serves its current version), so an interrupted
download starts again from the beginning rather than continuing a file that may have changed. A
complete download is kept in the cache, `downloads/<profile>/`, so installing again downloads
nothing; an installer that fails is forgotten, so the next run downloads it again. An installer
larger than 1 GiB is refused. The address and the SHA-256 of the installer that installed the
application are recorded in the Environment's `installed.toml`, for the Diagnostic report.

## The stamp

A successful Provisioning writes `stamp.toml` in the Environment's directory: the ya-line build
(`ya-line --version`), the Runtime's identifier and Wine version, the App profile, and what that run
did. A run that applied nothing to an Environment whose stamp already names this build, Runtime,
Wine version and profile leaves the stamp as it is; a run on an Environment without a stamp makes
it `fresh`, whatever it had left to do. `ya-line status` reports the stamp's state in `stamp`:

| State | Meaning |
|---|---|
| `fresh` | This build made the Environment ready for the first time. |
| `refreshed` | This build applied steps to an Environment that had been ready before. |
| `current` | This build found nothing to do in an Environment another build or Runtime had made ready. |
| `foreign` | Another ya-line build, another Runtime or Wine version, or another App profile provisioned it last: a System runtime the distribution upgraded is foreign under the same identifier. |
| `unknown` | There is no stamp, it cannot be read, or the selected Runtime (and its Wine version) or the profile cannot be told. |

## The Environment's directory

```text
<data>/environments/<name>/
  prefix/              the Prefix: WINEPREFIX of every process of the Environment
  stamp.toml           the stamp
  installed.toml       which installer installed the application
  prefix-wine.toml     the Wine an update last brought the Prefix up to (the prefix step)
  dll-overrides        the library overrides ya-line set (the dll-overrides step)
  shared-drives        the drive letters ya-line made (the folders step)
  line-signing.stamp   the fingerprint of the certificate LINE's step used (the line-runnable step)
  fonts.conf           the font configuration of Wine's processes (docs/fonts.md)
  wine-fonts/          links to the fonts they may load
  fontconfig-cache/    what fontconfig read of the fonts
  fonts/               the fonts ya-line downloaded
  cache/               the caches of Wine's processes (docs/session.md)
  backups/             copies of the settings files a Repair changed (docs/reset.md)
  .provision.lock      held while a Provisioning runs
  .supervisor.lock     held while a Supervisor of the Environment runs
```

## Configuration

`environment.<name>.profile` names the App profile of an Environment. It takes a built-in profile's
identifier: `line` or `stand-in` (`docs/stand-in.md`). Unless it names one, the AppImage installs
LINE's and every other build the Stand-in's (`docs/app-profile.md`). LINE starts once its
maintainer-supplied step has run (ADR 0008). `ya-line status` reports the profile in
`application.profile` and the installed application's version in `application.version`.

## Errors

| Code | When |
|---|---|
| `runtime/not-found`, `runtime/download-failed` and the other `runtime/` codes | The `runtime` step, as for `ya-line runtime update`. |
| `provision/prefix-failed` | `wineboot` failed, did not finish in five minutes, or its programs did not end within two minutes after it; the Prefix that exists is not 64-bit; a directory that is not a Prefix holds its place; the new Prefix's personal folders could not be made its own; or the new Prefix could not be renamed into place. |
| `provision/registry-failed` | A registry change through Wine failed, or the Prefix's programs did not end within two minutes after it. |
| `application/download-failed` | The installer could not be downloaded. |
| `application/redirect-refused` | The installer's server redirected to a host the profile does not list, or away from HTTPS. |
| `download/cache-failed` | The download could not be written to the cache directory. |
| `provision/install-failed` | The installer failed, did not finish within the profile's time limit, or its programs did not end within two minutes after it. |
| `provision/prefix-busy` | The application runs, or Wine programs an interrupted run left in the Prefix did not end within twenty seconds. |
| `provision/step-unsatisfied` | A step was applied, and its check still finds it needed. |
| `provision/environment-unwritable` | The Environment's directory, its stamp or its lock could not be written, or the Shared folders' links, their record, or the folders set aside for the installer. |
