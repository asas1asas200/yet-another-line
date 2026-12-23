# App profiles

An App profile is the data that describes the Windows application an Environment hosts. Two
profiles ship: LINE's and the Stand-in's (`docs/stand-in.md`). Everything above a
profile is profile-agnostic, so a test that passes with the Stand-in has exercised the code LINE
uses. Profiles are built into ya-line from `crates/ya-line/src/profile/<id>.toml`; the code that
reads them is `crates/ya-line/src/profile/mod.rs`.

Which profile an Environment uses is configuration: `environment.<name>.profile`, for v1's one
Environment `environment.default.profile`. Unless the configuration names one, the AppImage uses
LINE's, as `scripts/build-appimage` builds it with `YA_LINE_DEFAULT_PROFILE=line`, which the build
checks (`docs/appimage.md`); every other build, a development build and the tests', uses the
Stand-in's, so that development and the tests run against the Stand-in unless they name LINE
(`crates/ya-line/build.rs`).

Window rules and tray rules use Structural signals only (ADR 0006): a profile never describes an
application's windows by their titles or their pixels. The tray icon's pixels are the one
exception ADR 0006 allows.

## Format

A TOML document. Every field below is required unless it says otherwise, and a field the format
does not have is refused, so that a misspelt condition cannot silently make a rule match more. A
table may be written as `[name]` or inline.

| Field | Meaning |
|---|---|
| `schema` | The format's version, `1`. |
| `id` | The identifier configuration names the profile by: lowercase letters, digits and dashes. |
| `name` | The application's name, as ya-line shows it. |
| `installer.url` | Where the installer is downloaded from, `https://` only. Downloads honour `YA_LINE_DOWNLOAD_MIRROR` like every other download; how the download is made and kept is in `docs/provisioning.md`. |
| `installer.redirect_hosts` | Hosts a download may be redirected to besides the address's own; a redirect anywhere else is refused. Empty for none. |
| `installer.arguments` | The installer's arguments for an unattended install. |
| `installer.timeout_seconds` | How long the install may take before it is counted as failed. |
| `space.installer_bytes` | The disk space the installer takes at most while it is downloaded and run, in bytes. Doctor's disk check counts it in the download directory before Provisioning. |
| `space.installed_bytes` | The disk space the installed application takes at most, in bytes, counted in the data directory. |
| `files.program` | The application's program folders, by Windows paths (`%LOCALAPPDATA%\LINE\bin`): what Reinstall removes before it installs again (`docs/reset.md`). At least one; each lies below the folder its path starts from, never a whole folder of the user or drive `C:`. |
| `files.data` | The application's data folders, by Windows paths (`%LOCALAPPDATA%\LINE\Data`): what Reinstall keeps byte for byte, so that the user stays logged in. None may lie in a program folder or hold one; a profile where one does is refused. Every path of `[files]` starts with `%LOCALAPPDATA%`, `%APPDATA%`, `%USERPROFILE%` or `C:` and has no `.`, `..` or `/` part, and paths are compared as the folders they name: `%LOCALAPPDATA%` is `C:\users\user\AppData\Local`, in any case. |
| `plugins` | Optional, for an application that downloads plug-ins by itself, as LINE does its call and media plug-ins: where it keeps them and records their versions, so that Repair can clear what a download that did not finish left (`docs/reset.md`). Each plug-in lies in a folder named after it in `plugins.folder`, with a folder for each version, and the version the application last ran of each is recorded in `plugins.settings`. |
| `plugins.folder` | The folder of the plug-ins' folders, a Windows path inside a data folder (`files.data`), never a whole one (`%LOCALAPPDATA%\LINE\Data\plugin`). |
| `plugins.settings` | The settings file in the INI format that records the versions, a Windows path inside a data folder (`%LOCALAPPDATA%\LINE\Data\LINE.ini`). |
| `plugins.section` | The section of the settings file that holds the records (`global`). |
| `plugins.key_prefix` | What a record's key starts with; the rest of the key is the plug-in's name and its value the version (`executed_plugin_version_`). The section and the prefix are printable ASCII without blanks, `[`, `]`, `=`, `;` or `#`. |
| `entry.path` | The program that starts the application, as a Windows path. `%NAME%` stands for the Prefix's Windows environment variable `NAME`, such as `%LOCALAPPDATA%`. |
| `entry.arguments` | Its arguments. |
| `processes.images` | The image names of the application's processes, as Windows reports them. Only windows of these processes are the application's (below). The first is the main program: the menu entry names its windows' class, its image name in lower case, as Wine's X11 driver names it (`docs/desktop.md`). |
| `stop.close_first` | Optional, with its table `[stop]`: of `processes.images`, the programs whose windows a stop asks to close before it ends anything, as their close buttons would, then waits for those windows to go and a moment more (the `close` level, `docs/session.md`): programs that hold something another side waits on, as LINE's call plug-in, `LineCall.exe`, holds a call, which would otherwise be ended without the other side being told. A name of no program of `processes.images` is refused. None when left out. |
| `stop.confirm` | Optional, `true` or `false` (the default): whether those programs ask for a confirmation when their window is asked to close, in a window that belongs to it, whose default button does what was asked, as LineCall asks "End this call?". The stop presses Return in it. |
| `show.method` | How the running application is asked to show itself. `start-again`: run the entry point again, which the application answers by showing its existing window. `tray-double-click`: double-click its tray icon, as a person does, for an application that a second start does not show (LINE); the icon is found among the icons the Prefix's programs docked in a tray, the desktop's or a Tray bridge's, and `session/show-failed` says when it is in none. |
| `version.registry_key` | The registry key, below `HKEY_CURRENT_USER`, that holds the installed version. |
| `version.registry_value` | The value in it. |
| `[[dll_overrides]]` | Optional: libraries Wine is to load in their own way for one of the application's programs; see below. |
| `[[windows]]` | Window rules, in order; see below. |
| `[[tray]]` | Tray icon states, in order; see below. |

### Library overrides

Wine takes its own copy of a Microsoft library that an application ships beside a program, and its
copy may lack what the program needs: LINE's media plug-in, `LineMediaPlayer.exe`, ended at every
start on a function of `msvcp140_2` that Wine 11.21 leaves out, which the plug-in's own copy has.
Each `[[dll_overrides]]` table names one library for one program, and the
`dll-overrides` Provisioning step writes it as a value of
`HKEY_CURRENT_USER\Software\Wine\AppDefaults\<image>\DllOverrides`, which Wine applies to that
program alone (`docs/provisioning.md`).

| Field | Meaning |
|---|---|
| `image` | The program, one of `processes.images`, without regard to case: a profile changes how Wine loads libraries for its own programs only. |
| `dll` | The library as Wine's overrides name it: letters, digits, `_`, `-` and `.`, without `.dll` (`msvcp140_2`). |
| `order` | Which copy Wine loads: `native` (the application's), `builtin` (Wine's), `native,builtin` or `builtin,native` (one, then the other), or `disabled` (none). |

A program and library named twice are refused, as the two orders would contend for one value.

### Window rules

A window is the application's when the process that made it (`_NET_WM_PID`) belongs to the
Environment and its image name, the last part of the program path Wine puts in the process's
command line, is one of `processes.images`. A Prefix also has windows of Wine's own programs, such
as the stand-alone tray window of `explorer.exe` when the desktop has no XEmbed tray, and these are
not the application's, however they look. Icons docked in a tray (`_XEMBED_INFO`) are not windows.

Each `[[windows]]` table gives a `class` (`main`, `popup`, `shadow` or `other`) and conditions. An
application's window has the class of the first rule whose conditions all hold; a window no rule
matches is `other`. A condition left out always holds.

| Condition | Holds when |
|---|---|
| `override_redirect` | the X window bypasses the window manager (`true`) or not (`false`) |
| `transient` | the window names another as the one it belongs to (`WM_TRANSIENT_FOR`) or not |
| `max_thickness` | its smaller side is at most this many pixels |
| `min_thickness` | its smaller side is at least this many pixels, which keeps Wine's 1 by 1 helper windows out |
| `min_length` | its larger side is at least this many pixels |
| `images` | the program that made it is one of these image names, without regard to case, as `processes.images` names programs |

The three sizes are in pixels at 96 DPI, as the windows were measured. An application draws its
windows larger where the Prefix's DPI is higher (`docs/scale.md`), so ya-line holds a window against
as many pixels as the DPI makes of a size: a largest one rounded up and a pixel more, as the
application may make a side of parts it rounds each by itself, a smallest one rounded down. So a
rule may say no more than was seen: LINE's say 20 pixels where the Shadow windows of its dialogs are
20 pixels thick, and take them where they are 25, at 125 percent.

A rule may also say `float = true`, with `override_redirect = false`: a window it takes floats at
the size and place the application gives it on sway and i3, which would tile it, while the
Compositor rules are on (`docs/session.md`). A window that bypasses the window manager is placed by
the application already, and a rule that floats one is refused.

Under Wine's X11 driver, a window that is not activated and has no caption, frame, system menu,
`WS_EX_APPWINDOW` or owned windows is override-redirect; a window with an owner gets
`WM_TRANSIENT_FOR` and the type `DIALOG`, override-redirect or not. A tray menu is therefore
override-redirect and transient, which tells it apart from a Popup that has no owner. A menu an
application draws itself and gives no owner, as LINE's are, has a Popup's shape all the same: the
Supervisor tells it from a Popup by the pointer, near which it maps (`docs/session.md`). Wine leaves
a window unmapped while it lies wholly off the screen.

### Tray states

Each `[[tray]]` table is one state of the tray icon: its name in `state`, in `unread` what it says
about unread messages (`yes`, `no` or `unknown`, the values of the Unread indicator), and a pixel
rule. The icon is in the first state whose rule holds. An icon no rule matches, or one that cannot
be seen, is in no known state, and the Unread indicator is unknown: a picture the profile does not
know is never read as "nothing unread". The rules see the picture as the Tray bridge presents it:
the square around what shows of the icon, a pixel that does not show at all being black.

| Field | Meaning |
|---|---|
| `colour` | `#rrggbb`. |
| `tolerance` | How far each channel of a pixel may be from the colour, 0 to 255. |
| `region` | Where to look: `whole`, `top-left`, `top-right`, `bottom-left` or `bottom-right`. |
| `min_percent` | The share of the region's pixels, in percent, that must be close to the colour. |

## Adding or changing a profile

Put the file in `crates/ya-line/src/profile/`, add it to `BUILT_IN` and `IDS` in `mod.rs`, and give
each value the observation that supports it: a test that exercises it, or, for LINE, a note that
marks it confirmed or unconfirmed. For the Stand-in, `crates/ya-line/tests/stand_in.rs` exercises
the entry point, the process images, the activation method, the version probe and the window and
tray rules, `crates/ya-line/tests/provision.rs` the installer's fields, and
`crates/ya-line/tests/stop.rs` what a stop closes first.
