# Records: the one protocol

Every `ya-line` command reports through line-oriented records on standard output. The same lines
travel over the Supervisor's control socket and are written to the session log: one format, three
carriers. Output is English; the Launcher window translates by error code and key.

## Lines

A record is one line that starts with `@@`, a kind, and then fields:

```text
@@status environment=default state=not-installed installed=no session=stopped
@@progress step=download done=1048576 total=97860312
@@error code=config/unknown-key message="There is no setting with that name." reason=no.such.key
```

- **Kind**: a lowercase letter, then lowercase letters, digits and `-`.
- **Field**: `key=value`, separated from the next by one or more spaces.
- **Key**: a lowercase letter or digit, then lowercase letters, digits, `.`, `_` and `-`. Dots
  group related keys, as in `runtime.version`.
- **Value**: written bare when it has no whitespace, quote, backslash or control character, and is
  not empty. Otherwise it is written between double quotes, with `\"`, `\\`, `\n`, `\r`, `\t`
  and `\u{hex}` as escapes. Text is UTF-8.

Any line that is not a well-formed record is text for a person.

## Kinds

| Kind | Meaning |
|---|---|
| `status` | The current truth about something. Readers merge these (below). |
| `progress` | How far a step has come: `step`, and `done` and `total` when there are real numbers. Without numbers, progress is indeterminate. |
| `error` | A failure: `code` from the registry, its English `message`, and a `reason` for this occurrence. |
| `config` | One setting: `key`, `value`, `default`, `set` (`yes` when the file sets it) and `restart` (`yes` when a change reaches a running application only after it restarts). |
| `code` | One entry of the error-code registry, from `ya-line codes`. |
| `logs` | Where an Environment's logs are, from `ya-line logs` (`docs/report.md`): `path`, the folder, and `exists`, `yes` or `no`; with `--open`, `opened=yes` once the Host's opener has it. |
| `runtime` | One Runtime, from `ya-line runtime list`, `use`, `update` and `rollback`: `id`, `source` (`managed`, `system` or `path`), `installed` and `recommended` (each `yes` or `no`), `selected` (`yes`, `no`, or `unknown` when the configuration cannot be read), `version` (its Wine version as it answers now, empty when it does not), `path` (its `wine`, empty when absent) and `capabilities` (what it does for the application that a plain Wine does not, `docs/runtime.md`: `calls`, `colour-emoji`, `video-messages`, `monitor-layouts`, `tiled-windows`, `dropped-files`, `work-area`, `pasted-files`, `file-chooser` and `screen-capture` by commas, `none`, or `unknown` when ya-line cannot tell); from `list`, also `kept`, what ya-line keeps a Managed runtime as (`current`, `previous`, or empty), and `size`, the bytes it takes on disk (empty but for an installed Managed runtime). |
| `manifest` | One Runtime the manifest names, from the hidden `ya-line runtime manifest` for build and test tools: `id`, `wine`, `url`, `sha256`, `size`, `unpacked`, `overlay_source` and `overlay_source_sha256` (the Wine release's source ya-line's overlay is built from, empty for a Runtime ya-line does not patch, ADR 0009), `recommended`. |
| `step` | One Provisioning step, from `ya-line provision`: `id` (`runtime`, `prefix`, `graphics`, `fonts`, `input`, `scale`, `handoff`, `application`; more may follow), `state` and `reason`. Every check is reported first, `satisfied`, `needed` or `unknown` (the check could not tell, so the step is applied); then each step applied reports `applying`, and `applied` or `failed`. Once a step was applied, a later step that was satisfied is checked again, and reported `needed` or `unknown` again, then applied, when it is no longer so (as when Wine, updating the Prefix for another Runtime, brings back what a later step removed). When the Runtimes ya-line can install cannot be read and the recommended Runtime is selected with no Current runtime recorded that is installed or can be installed again, no check runs and the one record is `runtime` `failed`. `reason` says why a step is needed or why it failed. |
| `check` | One finding of a Doctor check, from `ya-line doctor`, and from `ya-line provision` and `ya-line start` for a blocker that failed: `code` (`host/...` or `environment/...`), `severity` (`blocker`, `warning` or `info`), `result` (`passed`, `failed`, `unknown` when the check could not tell, or `skipped` when it does not apply here), `finding` (one line about what was found), what the finding is about when a check has several (`step`; also `runtime`, `version`, `stamp` and `profile` for the Environment's checks, and for `environment/compatibility` the list's `status` and `advisory`, for `environment/compatibility-list` its `source`, `published` and `age`, for `environment/locale` the setting's `locale` and where it comes from, `source`: `launch` for system, `host`, `data` when ya-line compiled it, `compile` when it will at the next start, or `none`), and, when it failed, `remedy`; when the remedy is to install packages, `install` (the command; for every family when the Host's cannot be told) and, for a known family, `family` and `packages`. `docs/doctor.md` lists the checks. |
| `place` | Where ya-line keeps its files, from `ya-line paths`: `name` (`config`, `data`, `cache` or `logs`), `path`, and `state`. Every place is reported first as `measuring`, then each again as `measured` with `size` (the disk space it takes, in bytes, as `du -s -x -D` counts it: the place followed when it is a symbolic link, no link below it, no other file system entered), `absent` with `size=0` when nothing is there yet, or `unknown` with a `reason` that names the kind of error only, never a file inside. A place that is `unknown` does not fail the command. |
| `input` | The input method, from `ya-line input` (`docs/input.md`): `found`, the one the desktop runs (`fcitx5`, `ibus`, `other` or `none`), with `found.server`, the name of its XIM server, for `other`; `method`, the one Wine is set up for, and `method.auto` (`yes` when the setting leaves it to ya-line); `xim`, whether its XIM server answers (`yes`, `no`, `none` without an input method, or `unknown` when the X display could not be asked); `style`, the input style Wine asks for (`over-the-spot` or `root`), `style.auto` (`yes` when the setting leaves it to ya-line), and `style.default`, the one ya-line chooses then. |
| `font` | What shows a language the application shows, from `ya-line fonts` (`docs/fonts.md`): `language` (`zh-tw`, `zh-cn`, `ja`, `ko`, `th`, `emoji` for emoji in one colour, or `emoji-colour` for emoji in colour), `covered` (`yes`, `no`, or `unknown` when fontconfig gave no answer; for `emoji-colour` also `unavailable`, when the selected Runtime cannot draw emoji in colour), `family`, the font that stands in for Windows' fonts of the language when one covers it, and `offer`, the font ya-line offers for it (`noto-emoji` for emoji, `twemoji` for emoji in colour). |
| `font-offer` | A font ya-line offers to download into the Environment, from `ya-line fonts`: `id`, `name`, `languages` (what it covers: tags, by commas, `emoji` for the monochrome emoji font and `emoji-colour` for the colour one), `size` in bytes, `licence`, `licence.url`, `attribution` (the credit its licence asks for, with what ya-line changes; empty when none), `url`, `sha256`, and `downloaded` (`yes` once it is in the Environment). |
| `font-downloaded` | A font `ya-line fonts download` put into the Environment: `id`, and `restart=yes`, as the application uses it from its next start. The command then reports as `ya-line fonts` does. |
| `folder` | A Shared folder, from `ya-line folders` (`docs/folders.md`): `kind` (`desktop`, `documents`, `downloads`, `pictures`, `videos`, or `drive`), `letter` for a drive, `windows`, its name in the Prefix (`Downloads`, `D:`), `shared` (`yes` or `no`), `host`, the Host folder (empty for a personal folder the Host's user-directory settings do not locate), `exists` (`yes` or `no`), `answers`, `no` when the Host folder's file system gave no answer within ten seconds, which counts as not there, otherwise `yes`, `refused`, why a folder that is there is not shared (`root`, the Host's root, or `prefix`, inside the Prefix; empty otherwise), `prefix`, what the Prefix has for it now: `link` to that folder, `folder` of its own, `other-link` (a link elsewhere; for a drive, one the Prefix has of its own by that letter), or `missing`, and `kept`, for a personal folder, the folders its former contents were set aside in (`Pictures (kept)`, comma-separated; empty for none). `ya-line folders share` reports a `config` record instead. |
| `reset` | A reset level, from `ya-line reset` (`docs/reset.md`): first `level` (`repair`, `reinstall` or `wipe`), `state=started`, and the parts it keeps (`keeps`) and removes (`removes`), each a comma-separated list of the names `docs/reset.md` gives them (`environments`, `application`, `app-data`, `stale-plugins`, `installer`, `downloads`, `runtimes`, `ya-line-files`, `settings`, `logs`, `runtime-files`, `window`, `desktop`), every part in one of the two; for each plug-in Repair cleared of a download that did not finish, `level=repair`, `plugin`, its name, `state=cleared` and `backup`, where the copy of the settings file from before is; then, once it is done, `level` and `state=done`. A level that fails ends with an `error` record instead. |
| `scale` | The scale the application draws at, from `ya-line scale` (`docs/scale.md`): `setting` (`auto` or a percentage), `percent`, the scale the application's next start applies (absent when nothing is known and the Prefix keeps its DPI), `prefix.dpi`, the DPI the Prefix holds now, when it holds one, and `guess`, ya-line's guess, with `guess.dpi` when it came from a DPI and `guess.source` (`compositor`, `xft-dpi`, `screen`, `physical`, `none` when nothing could be told on the X display, or `unavailable` without one). |
| `handoff` | A link `ya-line open-url` handed to the Supervisor and the Supervisor opened (`docs/handoff.md`): `result=opened`. A link it refused or could not open is an error record instead. |
| `provision` | The end of a successful `ya-line provision`: `environment` and `stamp`, the stamp's state as `ya-line status` reports it. |
| `session` | A Session event, from `ya-line start`, `ya-line restart` and `ya-line show` and in the session log: `environment` and `event`. `started` and `shown` answer a start and a show; the session log adds `supervisor` (with the Supervisor's `pid` and `adopted`), `launched`, `window`, `show`, `hide`, `tray`, `icon`, `notifications`, `notification`, `popups`, `compositor`, `shadows`, `minimized`, `float`, `frame`, `resize` (with `zones`, `on` or `off`, and `sides`, those that have Resize zones, by commas), `attention` (`clear`, `on` or `off`), `shapes` (`take`, `on` or `off`), `compatibility`, `update` (`check`, `on`, `off` or `unavailable`, and after each daily look its `outcome` and `reason`), `runtime` (a Runtime update told of: `update`, the Runtime's identifier, `told`, `yes` or `no`, and `reason`), `version`, `input`, `locale` (with the setting, the `locale` Wine's processes get and its `source`, and, when the setting's could not be had, `code` and `reason`; `docs/session.md`), `handoff`, `zone-marks`, `open-file`, `open-folder`, `stop`, `ended`, `supervisor-end` and `log-continued` (`docs/session.md`); `open-file` is a file the application opened, with `mode`, `result` and `reason`, and `open-folder` a folder, with `mode`, `result`, `via` and `reason`, neither with a path (`docs/handoff.md`). |
| `stop` | A level of `ya-line stop`, and of `ya-line restart`'s stop: `environment`, `level` (`close`, `end-session`, `wineserver`, `force`, or `none` when nothing ran) and `state`: `trying` as the level begins, with `processes`, how many processes the Session had then; `asked` as `close` ends, with `windows`, how many windows it asked to close, `confirmed`, how many confirmations it pressed Return in, and `left`, how many of the windows asked still showed (`docs/session.md`); `done` once the Session has ended. |
| `request` | A client's request on the Supervisor's control socket: `action`, one of `subscribe`, `start` (with `hidden=yes` when it is to show no window), `show`, `stop` and `open-url` (with `url`, the link). |
| `supervisor` | From the hidden `ya-line supervise`: `state=elsewhere` when the Environment has a Supervisor already, and this one ends. From `ya-line restart-supervisor`: `environment`, `previous` (the version of the Supervisor that was ended, empty when it did not name one; absent when none ran), and `state`: `restarted` with `version`, the new Supervisor's, after the status it reports; or `ended` when no Session ran, so that none was started. |
| `carried` | Whether the archive the full AppImage carries was used to install a Managed runtime (`docs/runtime.md`), from a command that installs one from that image: `runtime`, its identifier, and `used`, `yes`, or `no` with a `reason`: `it is not the archive the list names` (its SHA-256 differs) or `it cannot be read`; the Runtime is then downloaded. |
| `notice` | The first-run notice (`docs/notice.md`), from `ya-line notice`: `version`, the notice's, `acknowledged` (`yes` once the settings hold the acknowledgement of this version, `no` before), `terms`, the terms of use in English, and with `--open-terms`, `opened`, the page the Host's opener was given. |
| `about` | ya-line itself, from `ya-line about` (`docs/appimage.md`): `version`, `licence` (`MIT`), and `components`, how many components the list of what the AppImage carries names, `none` for a ya-line that runs from no image, or `unreadable` with a `reason`; with a list, `texts`, where their licence texts are inside the image. ya-line's licence text follows as text. |
| `attribution` | The credit a font ya-line offers asks for, from `ya-line about`: `name`, `licence`, `licence.url` and `text`. |
| `component` | One component the AppImage carries, from `ya-line about`, in the list's order: `group` (`ya-line`, `window`, `frontend`, `library`, `image`, or `runtime` for the Runtime the full variant carries), `name`, `version`, `licence`, and for a component that says, `source`, where the source of its build is. |
| `compatibility` | The Compatibility list in use (`docs/compatibility.md`), from `ya-line compatibility` and, once the fetch has ended, `ya-line compatibility fetch`: `source` (`built-in` or `fetched`), `published` (`YYYY-MM-DDTHH:MM:SSZ`), `age` (whole days since), `address` (the build's, empty for a build that fetches nothing), `fetch` (`on`, `off` when `compatibility.fetch` is false, `unavailable` without an address, `unknown` when the setting cannot be read), the last attempt to fetch it: `checked` (when it began, empty when there was none), `outcome` (`updated`, `not-newer`, `unusable`, `failed`, `unkept` when a newer list could not be kept in the cache, or empty while one runs or was cut short) and `reason`. |
| `update` | Updates of ya-line itself (`docs/update.md`), from `ya-line update` and, once the look has ended, `ya-line update check`: `address` (the release page the build looks on, empty for a build that looks on none), `check` (`on`, `off` when `update.check` is false, `unavailable` without a release page, `unknown` when the setting cannot be read), the last look: `checked` (when it began, empty when there was none), `outcome` (`received`, `unusable`, `failed`, `unkept` when a release file could not be kept in the cache, or empty while one runs or was cut short) and `reason`; the newest release it found: `newest`, `newer` (`yes` when it is newer than this ya-line, `no`, empty when none was found) and `page`; and what an update would do here: `runs-as` (`plain` or `full`, the kind of AppImage this ya-line runs from, empty when it runs from none), `download` and `size` (the release's AppImage of the kind `update.variant` chooses, empty when it holds none or none was found), and `replaceable` (`yes`, or why not: `not-an-appimage` or `unwritable`, with the details in `why`). From `ya-line update install`, after its progress: `installed`, the version put in place (empty when this ya-line is the newest), and `image`, the AppImage replaced. From `ya-line update open-page`: `opened`, the page it gave the Host's opener. From `ya-line update relaunch`: `relaunched=yes`. |

Later commands add kinds of their own; a reader ignores kinds it does not know. Text lines that
would read as records, such as a command line echoed in an error message, are written with a
leading space so that they stay text.

## Reading status

- A reader keeps every key it receives, including keys it does not know.
- A later value replaces an earlier one.
- `reason` qualifies the state it arrives with: a status record without `reason` clears the one
  before it.
- A status stream describes one Environment, named by its `environment` key. A reader that follows
  several Environments keeps one view per stream.

## Errors and the exit status

Error codes have the form `area/slug` and come from one registry. `docs/error-codes.md` is
generated from it. A command exits non-zero exactly when it emitted an error record.

## Status keys

| Key | Values |
|---|---|
| `environment` | The Environment's name. |
| `state` | `not-installed`, `stopped` (installed, no Session), `running`, `provisioning` (a Provisioning runs; the Prefix's programs are its own), or `unknown` (no Session, and there is a Prefix but the configuration that names the App profile cannot be read). |
| `installed` | `yes` when the application's entry point is in the Prefix, `no`, or `unknown` when there is a Prefix but the configuration cannot be read. |
| `session` | `running` while a process of the Prefix runs, else `stopped`. An application hidden in its tray with no window is running. |
| `supervisor` | `running` while a Supervisor looks after the Environment, else `none`. |
| `supervisor.version` | The version of the Supervisor that runs, as `ya-line --version` prints it without `ya-line ` (`1.1.2+1a2b3c4d5e6f`); empty when none runs, when the record was read without the Supervisor's answer, or when the Supervisor is too old to name it. |
| `supervisor.current` | `yes` when the Supervisor that runs is of the version of the `ya-line` that reports the status, `no` when it is of another (the AppImage was replaced while it ran), `unknown` when the record was read without its answer, empty when none runs. |
| `processes` | How many processes the Session has. |
| `windows.main`, `windows.popup`, `windows.shadow`, `windows.other` | How many windows of the application are shown (mapped: a window manager may still keep one out of sight, as i3 does on a workspace not shown, where it does not map a window it opens at all) in each class of its App profile, so that Shadow windows the Supervisor hides do not count; `unknown` while a Session runs and its windows cannot be counted, such as without an X display. |
| `tray` | Where the application's tray icon shows (ADR 0007): `xembed` (an XEmbed tray of the Host's holds the tray selection, and Wine docks the icon there), `statusnotifier` (no such tray: this Session's Tray bridge holds the selection, and a StatusNotifierItem host shows the item it presents), `none` (neither, or a StatusNotifierItem host only while the Tray bridge is switched off: bring the application back with `ya-line show` or the Launcher window), or `unknown` (the X display or the session bus could not be asked). A Tray bridge that holds the selection is no XEmbed tray of the Host's. |
| `notifications` | Whether Native notifications can show (`docs/session.md`): `service` (a notification service, `org.freedesktop.Notifications`, serves the session bus, running or started on demand), `none` (nothing serves it), or `unknown` (the session bus could not be asked). |
| `unread` | The Unread indicator (ADR 0006), a yes or no and never a count: `yes` (an icon of the application's shows a state its App profile's tray rules say is unread), `no` (every icon shows a state they say is not), or `unknown` (no Session; the icon not observed, as while an XEmbed tray of the Host's holds it, while it is hidden, or while the Tray bridge is switched off; a picture no rule knows; or a state whose `unread` is `unknown`). Only a Supervisor tells it, from the Tray bridge while the bridge holds the selection and the icon (`docs/session.md`); the session log's status records leave it out, and `windows.popup` and `windows.shadow` too. |
| `stamp` | How the Environment was last provisioned: `fresh` (this ya-line build made it ready the first time), `refreshed` (this build applied steps to an Environment that had been ready), `current` (this build found nothing to do in an Environment another build or Runtime had made ready), `foreign` (another build or another Runtime provisioned it last), or `unknown` (no stamp, an unreadable one, or the selected Runtime cannot be told). |
| `application.profile` | The App profile the Environment uses, such as `stand-in`; empty when the configuration cannot be read. |
| `application.version` | The installed application's version, read as its App profile says; empty when it is not installed or its version cannot be read. While a Supervisor runs, the version it read as the Session started, through the wine server, or as it ended (`docs/compatibility.md`); without one, as the registry files hold it. |
| `application.sha256` | The SHA-256 of the installer that installed the application, as `installed.toml` recorded it when it ran (nothing pins an installer's checksum, as the application's own server serves its newest installer); empty when nothing is installed or the record says nothing. |
| `application.compatibility` | What the Compatibility list in use says of that version with the selected Runtime: `works`, `broken` or `untested` (also for a version, an application or a Runtime the list does not name); `unknown` when the version cannot be read; empty when nothing is installed. |
| `application.advisory` | While the version is `broken`, what the list advises: `update-ya-line`, `switch-runtime` or `wait`; empty otherwise, and when it gives no advice. |
| `ya-line.newest` | The version of the newest release the last look on the release page found (`docs/update.md`); empty when none was found. |
| `notice` | Whether the first-run notice is acknowledged (`docs/notice.md`): `yes`, `no`, or `unknown` when the configuration cannot be read. |
| `ya-line.newer` | `yes` when that release is newer than the `ya-line` that reports the status (which may be another version than the Supervisor's), `no` when it is not, empty when none was found. |
| `runtime.id` | The selected Runtime: a Managed runtime's identifier, `system`, or the path the user gave. |
| `runtime.source` | `managed`, `system` or `path`. |
| `runtime.state` | `ready` (present and answering with its version), `missing`, `broken` (present but not answering) or `unknown` (the selection cannot be read). |
| `runtime.version` | The Wine version it answers with, such as `11.21`; empty unless `ready`. |
| `runtime.capabilities` | What it does for the application that a plain Wine does not (`docs/runtime.md`): `calls`, `colour-emoji`, `video-messages`, `monitor-layouts`, `tiled-windows`, `dropped-files`, `work-area`, `pasted-files`, `file-chooser` and `screen-capture` by commas, `none`, or `unknown` for the system's Wine, a Wine at a path, a Managed runtime this build does not name, one installed with other files than this build names for it, until the next Provisioning installs it again, or a selection that cannot be read. |
| `runtime.update` | The Managed runtime the Compatibility list in use recommends, when the selection would move to it with `ya-line runtime update` (the recommended Runtime or a Managed one is selected, and it is another); empty otherwise. |
| `runtime.update.version` | The Wine version that Runtime carries, as the list names it; empty without an update. |
| `runtime.update.size` | What the update downloads, in bytes: the size of its archive, or `0` when that Runtime is kept already, as after a Rollback; empty without an update. |
| `runtime.previous` | The Previous runtime, kept from before the last update or Rollback, while it is installed; empty otherwise. |

Every status record carries every key, empty when there is no value, so a merging reader never
keeps a value that is no longer true.

## Progress steps

| Step | Units |
|---|---|
| `download` | Bytes of the file received: for a Runtime, counting what an earlier attempt kept; an application's installer always starts again from its beginning. |
| `verify` | Bytes checked against the SHA-256. |
| `unpack` | Bytes of files written. |
| `wait` | No numbers: another install of the Runtime, update of ya-line, download of a font or Provisioning of the Environment is under way, or programs an interrupted run left still run in the Prefix, and this one waits. |
| `prefix` | No numbers: the Prefix is being created. |
| `install` | No numbers: the application's installer runs. |
