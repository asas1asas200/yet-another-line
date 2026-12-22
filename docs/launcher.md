# The Launcher window, for contributors

The Launcher window is a Tauri v2 application in `launcher/`: a Vue 3, TypeScript, Vuetify and
Vite frontend with vue-i18n, and a small Rust crate in `launcher/src-tauri`. It performs no
operation itself: it runs `ya-line` commands and renders the records they report (ADR 0001). Read
`docs/ui-guidelines.md` before changing it.

## The adapter

The frontend reaches `ya-line` only through the adapter in `launcher/src/adapter/types.ts`, which
has no product logic: two operations that run `ya-line`, two that reach what of the desktop a page
cannot, for the Diagnostic report (`docs/report.md`), and one that ends the window:

- `run(args, onLine)`: run `ya-line <args>`, call `onLine` for each line of its output as it
  arrives, resolve to the exit status.
- `subscribeStatus(onLine, onEnd)`: run `ya-line status --watch` and pass its lines until the
  returned function is called; call `onEnd` if the stream ends by itself.
- `copyText(text)`: put the text on the desktop's clipboard, through the window's GTK.
- `saveText(text, labels)`: ask where to save the text with GTK's file chooser, titled and
  labelled in the window's language and opened on the Documents folder, else the home folder,
  and write it there; resolve to whether it was written, false when the user cancelled; a failure
  says why in a few words.
- `quit()`: close the window and end its program, once `ya-line update relaunch` has opened the
  window of the new version (`docs/update.md`).

On the Rust side each stream ends with a message carrying the exit status, sent on the same
channel as the lines, so the frontend never sees the end before the last line. Reloading the page
ends the streams the page had started.

Two implementations exist:

- `tauri.ts`, used inside the window. The Rust side (`launcher/src-tauri/src/lib.rs`) spawns the
  `ya-line` named by `YA_LINE_BIN`, else the one beside the Launcher's own binary, else `ya-line` on
  the search path.
- `fake.ts`, used in a plain browser. A test sets `window.__yaLineFakeScenario` before the page
  loads (responses by command line, initial status lines, what the save dialog does, or
  `unavailable`), reads what was copied and saved from `window.__yaLineFake`, and drives the status
  stream afterwards through `window.__yaLineFake.pushStatus(line)`. A response can be a script:
  lines it prints, status lines it sends while it runs, pauses, and holds that wait until the test
  calls `release(name)`. A list of responses answers successive runs of the same command, which is
  how a retry meets a different outcome. Every command line asked for is also kept in the tab's
  session storage, so that a test can see what a page did before it was reloaded.

The frontend parses lines with `launcher/src/adapter/records.ts`. It reads the same test vectors
as the Rust reader, `crates/ya-line/tests/vectors/records.json`.

## The main view

One card: a summary (the state, the Unread indicator, the application's version, what the
Compatibility list says of that version with the selected Runtime, the Runtime's version, each
unknown until a status record confirms it, the Unread indicator a yes or no only while `ya-line
status` says so, and the version's status Works, Does not work or Untested only as `ya-line status`
says it, `docs/compatibility.md`), the steps of an installation under way, what failed, and the
actions. Each action has exactly one command behind it:

| State | Primary action | Beside it |
|---|---|---|
| `not-installed` | Install: `ya-line provision` | |
| `provisioning` | Installing…, disabled: another ya-line installs | |
| `stopped` | Start: `ya-line start` | |
| `running` | Show: `ya-line show` | Stop: `ya-line stop` |
| `unknown`, no ya-line | Unknown, disabled, with the reason | |
| no status yet, or a stream that ended | Checking…, disabled | |

No state's action is shown before a status record has confirmed the state, so that a window
opened beside a running Session shows nothing but the loading state before Show. Every disabled
button has a tooltip that says why. The flow is `launcher/src/composables/flow.ts`:

- While the status says the first-run notice is not acknowledged (`notice=no`,
  `docs/notice.md`), the notice shows above the actions, with I understand (`ya-line notice
  --acknowledge`) and a button that opens the terms of use (`ya-line notice --open-terms`); Install
  and Start stay disabled and say why, as Repair and Reinstall do in Maintenance. ya-line's answer
  to I understand stands until the status changes its word on the notice; an install refused with
  `notice/unacknowledged` shows the notice, not a failure with Try again. Until a status record has
  said, Install and Start are still loading. The notice is
  `launcher/src/components/FirstRunNotice.vue`, its state `launcher/src/composables/notice.ts`.

- It reads the `step`, `progress` and `stop` records of the command it runs. Steps are shown by
  name, each with its state; the step under way shows its progress with the record's numbers, or
  an indeterminate bar when the record carries none. A run in which every check is satisfied
  shows no steps.
- A failed command shows its translated message, its code and Try again, which runs the same
  command again; Provisioning then reports what is done as satisfied and goes on from the step
  that failed.
- A command that succeeded stays under way until the status stream shows its outcome (`running`
  after Start, not `running` after Stop, installed after Install), and an install or a start that
  failed until the stream no longer says `provisioning`, for at most ten seconds each, so that the
  status of a moment before does not show between the command's end and the stream's news. Try
  again does not wait for it.
- Stop can be pressed while a start or a show waits for the window. The Supervisor ends them with
  `session/stopped` (`docs/session.md`), which the window does not show as a failure.
- Closing the window stops only its own `ya-line status --watch`. A Session runs under its
  Supervisor, which is not a child of the window (`docs/session.md`).
- While the status says the installed version is known not to work
  (`application.compatibility=broken`), a warning says so, with the Compatibility list's advice
  when it gives one (`application.advisory`: update ya-line, select the Runtime ya-line recommends,
  or wait for a fix); `launcher/src/components/CompatibilityAdvisory.vue`.
- While the status says the release page has a release newer than the window's ya-line
  (`ya-line.newer=yes`), a notice names its version (`ya-line.newest`) and offers Update, with the
  size of the AppImage it downloads, which runs `ya-line update install` and shows its progress, and
  What's new, which opens the release's page (`ya-line update open-page`). Where the AppImage cannot
  be replaced (`replaceable` of `ya-line update`), the notice says why and offers the page alone.
  Once the update is in place, the notice offers the new version's window: `ya-line update
  relaunch` opens it, and the window closes itself. A failure shows its translated message and
  details. The notice is `launcher/src/components/UpdateNotice.vue`, which runs its commands itself
  (`docs/update.md`); the update belongs to the window, so that it goes on, and shows, when the
  guide took the main view's place meanwhile.
- While the status names another Runtime the Compatibility list recommends (`runtime.update`,
  `docs/runtime.md`), a notice names it by its Wine version and the revision of ya-line's fixes it
  carries, and offers Update, with the size it downloads or that it downloads nothing, which runs
  `ya-line runtime update` and shows its progress. Update waits, with a tooltip that says why, while
  another change of the Runtime or a reset runs; an update that failed shows its message below the
  button. The notice is `launcher/src/components/RuntimeUpdateNotice.vue`; the Runtime settings
  offer and show the same update.
- As the window opens while no Supervisor runs, so while the application does not run, it looks for
  a newer release once, unless `update.check` is off (`ya-line update check --opening`).
- While the status says the Supervisor is of another version of ya-line (`supervisor.current=no`),
  as after the AppImage was replaced while the application ran, a notice names that version and
  offers Restart: `ya-line restart-supervisor`, which leaves the application running
  (`docs/appimage.md`). Restart waits, with a tooltip that says why, while another action is under
  way; Show and Stop wait while it runs, and it stays under way until the status no longer says
  `no`. The notice is `launcher/src/components/SupervisorNotice.vue`.

## The installation guide

On a first install the window shows the installation guide in place of the main view:
nine pages in a stepper, `launcher/src/guide/GuideCard.vue`, its state in
`launcher/src/composables/guide.ts`. The questions come first and one Installing page last, so
that a user answers everything at once and can leave the computer while it downloads. Each page
shows what a ya-line command reported, and the settings tabs' own controls; only Welcome (the
terms), Shared folders and Menu and login ask, and Next alone gives a working installation:

| Page | Shows | Command behind it |
|---|---|---|
| Welcome | The first-run notice and its terms of use; the window's language, with Change. Its forward button is I understand. | `ya-line notice --acknowledge` |
| Your computer | Doctor's Host checks but those another page shows: one line when no blocker failed, each check on Details; a failed one with its message and remedy in the window's language (the code's own words), and the command that installs what is missing, with Copy. A failed blocker holds Next, with why; Check again asks again. | `ya-line doctor` |
| Languages | The application's language and region, General's choice (`environment.default.locale`), with Change and one sentence: before an install, that LINE takes its language from it at its first start, as LINE keeps the language it chose then (`docs/known-issues.md`); once installed, General's sentence. Then the font of each language and emoji; before an install, the fonts ya-line will download for what no font covers, with size and licence, and Change for `fonts.download`; once installed, the Display tab's offers. | `ya-line config`, `ya-line fonts` |
| Typing | The input method found, the method and style, with Change for the Input tab's choices. | `ya-line input` |
| Display | The scale, with Change for the Display tab's choice. | `ya-line scale` |
| Shared folders | The five personal folders with their switches, as the Files tab shows them. | `ya-line folders` |
| Menu and login | That ya-line adds the application to the menu; the start-on-login switch. Its forward button is Install. | |
| Installing | The main view's installation: the steps, the progress with its numbers, what failed with Try again. | `ya-line provision` |
| Done | Start LINE, then the main view. | `ya-line start` |

- **Its place** is kept in ya-line's settings, `guide.step`: the page shown, then `done`. The window
  keeps no memory of its own, so a window closed on any page opens on it again; an installation
  interrupted shows that it did not finish, with Continue, and starts nothing by itself; one that
  ended while the window was closed opens on Done. The guide writes no other setting the user did
  not change.
- **When it shows:** while `guide.step` is a page and the application is not installed, or on Done
  after an installation it started. An application installed another way, as on the command line,
  shows the main view, and the window keeps `done`, so that a Wipe that keeps the settings offers
  the main view's Install; a Wipe that removes them brings the guide back once they are gone. On
  Done, an application that is removed before its first start takes the guide back to Installing.
  Until the window knows whether the guide shows, the main view offers no action.
- **Back** is on every page but the first and the last, and waits while an installation runs. A
  page whose action is done already, the notice acknowledged or the application installed,
  offers Skip in place of it. A first install's guide has no way out: the settings stay open
  meanwhile, and `ya-line provision` installs without it, with the same defaults.
- **Run again** from General's button, the guide starts on its first page with the user's
  choices as they are, keeps nothing in `guide.step`, and can be left: it is a detour of the user's
  own. Installed, its Languages page offers the downloads, and Installing offers Skip.
- **Shared controls:** the pages show the settings tabs' controls, made sections in
  `launcher/src/settings/sections/`: the language, the application's language and region, start on
  login, the personal folders, the input method and style, the scale, the fonts and their offers. A
  section shows its value in one line where a page asks nothing, until Change asks for the control.

## The settings

The gear in the title bar opens them, in place of the main view; while ya-line cannot be run the
gear is disabled and its tooltip says why. They are a view of the window, not a dialog, so that
they follow its size (`launcher/src/settings/SettingsView.vue`): the title bar shows Settings, with
a back button at its start that, as Escape does, brings back the main view, which went on behind
them as it was. Their tabs are General, Notifications, Input, Display, Files, Runtime, Maintenance
and About, in that order, in a column at the window's left, each with its icon and name; in a
window narrower than 600 pixels with its icon alone, the name its label and its tooltip. The
selected tab's content takes the rest of the window, up to a width that reads well, and scrolls
inside it. Escape over an open overlay, as the Wipe confirmation or an open list, goes to the
overlay.

A tab's content is one component, `launcher/src/settings/tabs/<Name>Tab.vue`, which
`launcher/src/settings/tabs.ts` finds by its file name and gives the adapter as its `adapter`
property and the status ya-line reports now as its `status` property, which it only reads. A change that fills a tab adds that file and its strings in the three translation
files, and changes no other tab's file and no shared component; the browser tests find the filled
tabs the same way. The installation guide is the one exception: it made the controls
its pages share with the General, Input, Display and Files tabs sections of their own
(`launcher/src/settings/sections/`), which those tabs now show, with their test identifiers as
before. A tab without content says its settings are not available yet. A unit test
fails for a content file whose name matches no tab.

Settings are read with `ya-line config get KEY` and changed with `ya-line config set KEY VALUE`
(`launcher/src/composables/setting.ts`); the Files tab also reads `ya-line folders`, shares a folder
with `ya-line folders share`, which picks its drive letter, and stops sharing one with `ya-line
config unset`. The control shows the value ya-line reported last, as every control of the same
setting does, the guide's page behind the settings included; while it is read or written the control
is disabled, says so, and its tooltip says why. A change ya-line refuses keeps the old value and
shows the error code's translated message beside the control. After a Wipe the tabs and the guide's
pages are made anew, so that they ask ya-line again. A change whose record says
`restart=yes`, made while the application runs, shows beside the control that it takes effect when
the application restarts, and so does a font downloaded or a folder shared meanwhile. The window
keeps that note, also when the settings are closed and opened again, until the status says the
application is not running, or a restart from the window went through: its next start reads every
setting anew. A change made while the window starts or restarts the application is noted too, and
outlasts that start, which may have read the setting before. A change made while the application
neither runs nor starts needs no restart and says nothing.

While any such change waits, the restart notice says once, above every tab's content and in the
main view under the status, that the settings changed take effect when the application restarts,
with Restart now (`ya-line restart`, `docs/session.md`): it ends the application, a call included,
and starts it again (`launcher/src/components/RestartNotice.vue`). Restart now waits, with a
tooltip that says why, while another action is under way or a reset runs; Show, Start and Stop wait
while it runs. The notice goes with the notes.

General holds:

- Run the installation guide again, a button that opens the guide on its first page and closes
  the settings; while a first install's guide shows, it says the guide is open.

- The language: the system's, English, Traditional Chinese or Japanese (`general.language`). A
  change takes effect in the whole window at once.
- The application's language and region (`environment.default.locale`, `docs/session.md`): the
  system's locale, or English, Japanese, Traditional Chinese, Traditional Chinese as in Hong Kong,
  Simplified Chinese, Korean, Thai or Indonesian, each named in its own language and by its
  locale's name (`日本語 (ja_JP.UTF-8)`); a locale set another way, such as with `ya-line config
  set`, shows by its name. A sentence says that LINE takes its interface language from it at its
  first start and keeps it, so that a later change reaches dates, numbers and the code page, not
  its language, from LINE's next start (`docs/known-issues.md`); a change made while the
  application runs also says so beside the control until it has stopped. A locale ya-line refuses
  keeps the old one and shows the error code's message. The installation guide's Languages page
  offers the same choice, before LINE's first start.
- Start on login (`general.start_on_login`, `docs/desktop.md`), a switch with a sentence that says
  what it does: when the user logs in, the application starts hidden and the window stays closed.
  Where the status finds no tray (`tray=none`), a second sentence says how to show the application
  then: from its entry in the application menu, or with Show in the main view. A change takes
  effect at once, also while the application runs.
- The Compatibility list (`launcher/src/settings/CompatibilitySetting.vue`): a switch for its
  fetch (`compatibility.fetch`) with a sentence that says ya-line asks the project once a day and
  that the request identifies nobody; the date of the list in use, from `ya-line compatibility`; and
  Check now, which runs `ya-line compatibility fetch` and says what came of it: a newer list in use,
  the list in use already the newest, a list that could not be used, or the failure's message. Check
  now waits, and says why, while the list is read, while it runs and while the switch is off; in a
  build of ya-line that fetches no list, both controls stay disabled and say so.
- Updates of ya-line itself (`launcher/src/settings/UpdateSetting.vue`, `docs/update.md`): a switch
  for the looks ya-line makes by itself (`update.check`), once a day and as the window opens while
  the application does not run, with a sentence that says what a look asks, that it identifies
  nobody and that nothing is installed until the user chooses Update; which AppImage an update
  downloads (`update.variant`: the same kind as the one that runs, the plain one or the full one);
  and Check now, which runs `ya-line update check`, whatever the switch says, and says whether a
  newer version is out or the failure's message. In a build of ya-line that looks on no release
  page, the controls stay disabled and say so.
- The Tray bridge (`tray.bridge`), a switch with a sentence that says what it does: on, it shows
  the application's tray icon in panels without a classic system tray (ADR 0007). It reaches a
  running application when it restarts. While its value is not known, the switch shows none.
- The Compositor rules (`compositor.rules`), a switch with a sentence that says what they do: on
  sway and i3, the application's window is brought into view when it opens on a workspace that is
  not shown, and on sway the application's popups do not take the keyboard (`docs/session.md`). It
  reaches a running application when it restarts.
- Hiding the shadow frames (`shadows.hide`), a switch with a sentence that says what it does: on,
  the frames the application draws around its windows are hidden, as they would otherwise stay
  above other windows and catch their clicks (`docs/session.md`). It reaches a running application
  when it restarts.
- Resizing from the edges (`resize.top`, `resize.bottom`, `resize.left`, `resize.right`), a check
  box for each side, with a sentence that says what they do: while the shadow frames are hidden,
  thin zones inside the edges of the application's windows resize them; the top is off at first, as
  a drag from the top of a window moves it; a corner resizes both ways when both its sides do
  (ADR 0011). They reach a running application when it restarts.
- Where ya-line keeps its configuration, data, cache and logs, from `ya-line paths`, with the disk
  space each takes. Each place says it is being measured until its size is known, and says unknown
  when it could not be measured; when ya-line could not be run, its path and size both say unknown.

Notifications holds how new messages announce themselves (`notifications.mode`): the
application's own popups, desktop notifications, or both, with a sentence that says a desktop
notification says only that something arrived. It reaches a running application when it restarts.
While the choice needs desktop notifications and the status says the desktop runs no notification
service (`notifications=none`), a warning beside it says so.

Input says which input method the desktop runs, as `ya-line input` reports it (`docs/input.md`), and
holds the input method Wine is set up for (`input.method`) and the input style Wine asks for
(`input.style`: beside the text, which is over-the-spot, or in a window of its own, which is root).
Each is a choice whose first item, automatic, names what ya-line chose once `ya-line input` has
said; each has a sentence that says what it does, and either reaches a running application when it
restarts. A setting that could not be read can still be chosen. After a change the tab asks `ya-line
input` again; a report that fails leaves nothing of the last one shown. While the input method's XIM
server does not answer (`xim=no`), a warning says the application cannot use it.

Display holds the scale the application draws at (`display.scale`, `docs/scale.md`): a choice of
Automatic, which names the scale `ya-line scale` guessed once it has said, and 100 to 300 percent;
when nothing told ya-line the desktop's scale, it says so, Automatic being 100 percent. A change
made while the application runs says it takes effect when the application restarts. Below it,
Display lists, as `ya-line fonts` reports it (`docs/fonts.md`), each language the application shows,
emoji in one colour and emoji in colour, with the font that shows it, or that none does, with a
warning sign, or unknown; emoji in colour say when the selected Runtime cannot draw them. For a
language no font covers, for emoji when no emoji font in one colour does, and for emoji in colour on
a Runtime that draws them when no colour font is downloaded, it offers the font ya-line can download
for the application, with its size and licence, the credit its licence asks for when it asks for
one, and a button that runs `ya-line fonts download`, its progress shown as it comes; a download
that fails says why below the offer. A font downloaded while the application runs says it takes
effect when the application restarts. The tab asks `ya-line fonts` again when what the selected
Runtime can do changes, once a download under way has ended, and while it runs, the tab says it is
loading.

Files holds the Shared folders, as `ya-line folders` reports them (`docs/folders.md`), under one
sentence that says they keep things tidy and are not a security boundary. Each of Desktop,
Documents, Downloads, Pictures and Videos has a switch, `folders.<name>`, with the Host folder it is
while shared, or a sentence that says the application keeps a folder of its own: not shared, not
named by the user-directory settings, without an answer (as on a server out of reach), not there,
the computer's root folder, or inside the application's own folders; and, when the application's own
files in it were set aside, where they are now. Below them, the folders shared as drives, each with
its letter, its path or why the application has no drive for it, and a button that stops sharing it
(`ya-line config unset`), and a field for the full path of another folder with a button that shares
it (`ya-line folders share`, which picks the letter); the button is disabled, and says why, until
the field holds a full path other than the root. A change made while the application runs says it
takes effect when the application restarts. A list `ya-line folders` could not give, or a change
ya-line refused, says why, and a list that failed shows no folder. Under "Opening folders", a select
says how a folder the application opens shows (`folders.open_with`, `docs/handoff.md`): in the file
manager, in Wine's file browser, or with a command, each with a sentence that says where shared and
other folders go. With a command, a field holds it (`folders.open_command`), with a sentence on `%f`
and `%d` and, while there is none, one that says folders open in Wine's file browser meanwhile; its
Save button, and Enter, save it once it differs from ya-line's, and a command ya-line refuses says
why beside the field. Both reach a running application at its next folder, so neither says it waits
for a restart. Under "Opening files", a select says how a file the application opens opens
(`files.open_with`, `docs/handoff.md`): with the desktop's applications or with Wine's programs,
each with a sentence on what it does. Under "File dialogs", a select says whose dialogs the
application shows to choose and save files (`folders.dialogs`, `docs/folders.md`): the desktop's own
or Wine's, each with a sentence on what it does. A change of either made while the application runs
says it takes effect when it restarts.

Runtime holds the selected Runtime (`docs/runtime.md`): which it is, as the status says; that the
application runs on the Runtime it started with until it restarts, after an update or a Rollback
made while it runs; that the Compatibility list cannot know it when it is the system's Wine or one
at a path; and, in the warning colour, what the application misses on it when it lacks ya-line's
fixes, calls that do not start, emoji in one colour and videos sent as files, or that ya-line cannot
tell for a Wine it did not build (`runtime.capabilities`). While the list recommends another Managed
runtime, it says so with a button that names the download's size (`runtime.update.size`), or says it
downloads nothing when that Runtime is kept already; nothing is downloaded until it is pressed, and
then `ya-line runtime update` runs, its progress shown as it comes. A button goes back to the
Runtime kept from before the last update (`ya-line runtime rollback`) and says that going back needs
no download; with none kept, it is disabled and says why. Below, the Runtimes kept on the computer,
as `ya-line runtime list` reports them, each with its Wine version, what it is (selected, current,
from before the last update, recommended) and the space it takes; then a button back to the
recommended Runtime, disabled while it is selected, a button for the system's Wine, disabled and
saying why when there is none, and a field for the full path of a Wine with a button that selects it
(`ya-line runtime use`), and a sentence that says ya-line cannot tell whether such a Wine has its
fixes. A Runtime ya-line refuses shows the error code's message. A change made while the application
runs says it takes effect when the application restarts. The status summary names the system's Wine
or a Wine at a path as such, says the list does not know them, and that the application runs on the
Runtime it started with until it restarts.

Maintenance holds the reset levels (`docs/reset.md`): Repair, Reinstall and Wipe, each with one
sentence on what it keeps and removes and a button that runs `ya-line reset`. While the application
runs, the tab says so; whenever the status does not say it is stopped or not installed, each button
says it stops it first and runs the level with `--stop`. Wipe asks a second time, in a dialog that
says what goes, the files the application saved in a folder of its own rather than a Shared folder
among it, and that it cannot be undone, with a box to tick for the settings to go too
(`--settings`) and a button that says what it removes, everything or all but the settings; until
then nothing is done. While a level runs, the buttons are disabled, say why, and its progress
shows; a level done says so, a Wipe with whether the settings are kept, and only until ya-line
installs again; one that failed shows the error code's message. The levels also wait, and say why,
while ya-line installs the application or a change of the Runtime runs.

A reset, a change of the Runtime and the download of a font belong to the window rather than to the
Settings: closed and opened again, the Settings show one still under way, and its end.

Below the levels, the Diagnostic report (`docs/report.md`): a button that builds it with
`ya-line report` and shows its text in a scrollable preview; Copy and Save beside it, disabled until
the report is shown and while it is built again, each with a tooltip that says why, which take the
text exactly as shown and say what they did, a save cancelled too, and why one failed; and a button
that opens the folder of the logs with `ya-line logs --open`. Building the report and opening the
logs' folder wait while a reset runs. A report built stays shown when the Settings are closed and
opened again. While a reset runs, the main view's actions, the guide's Install, Continue and Start,
Try again in either, the Supervisor notice's restart and the Runtime's changes are disabled and say
why.

About carries the first-run notice's statement, with the button that opens the terms of use;
ya-line's version, the selected Runtime with its version and, for one of ya-line's own, its
identifier, and the application's version; ya-line's licence, with its text; and the components the
AppImage carries, by group, each with its version and licence, and, for one that says, where the
source of its build is, as the full variant's Runtime does, as `ya-line about` reports them from the
list the AppImage's build made (`docs/appimage.md`). A ya-line that runs from no image, as a
development build does, says it carries no list. Below, the credit each font ya-line can download
asks for, such as Twemoji's.

## Words

Every visible string comes from `launcher/src/i18n/{en,zh-TW,ja}.json`. A unit test checks that
the three files have the same keys, and a Rust test checks that every error code in the registry
has a message and a remedy in all three, every check of Doctor's a name, and every page of the
installation guide a title. A Chinese or Japanese message puts no space between a value that may be
in its script, as a list of languages or a path, and the text beside it: each translation places
its own spacing, and a unit test fills such values with Chinese text to find a stray space. The
language follows the `general.language` setting, and the system's preferred languages when it is
`system`.

## Running it

```bash
npm --prefix launcher ci
```

In a browser, against the fake adapter:

```bash
npm --prefix launcher run dev
```

As the real window, with a development build of `ya-line`:

```bash
cargo build -p ya-line
```

```bash
cd launcher && YA_LINE_BIN=../target/debug/ya-line npx tauri dev
```

## Tests

`scripts/check` runs the frontend's formatting, lint, type check, unit tests (Vitest) and browser
tests (Playwright against the fake adapter, in Chromium). `tests/e2e/flow.spec.ts` runs every
state and transition of the main view, each scenario in one of the three languages, or in all three
as the whole check does (`YA_LINE_E2E_LANGUAGES=all`), with the expected words read from the
translation files; `tests/e2e/settings.spec.ts` does the same for the settings,
`tests/e2e/guide.spec.ts` every page of the installation guide with Back, Skip, a reload on every
page, failure and retry and the guide run again, `tests/e2e/compatibility.spec.ts` the
Compatibility list's summary, advice and General section, and `tests/e2e/update.spec.ts` the
notice of a newer release, an update with its progress and the new version's window, the look as
the window opens, and the updates in General. A Rust test, `crates/ya-line/tests/launcher_words.rs`, checks that every state,
Provisioning step, progress step, stop level, place and place state ya-line reports has a
translation, and every status, advice and fetch outcome of the Compatibility list.

The real window is tested by `launcher/src-tauri/tests/window.rs`, `flow.rs`, `guide.rs` and
`settings.rs`, part of the Rust tests. `guide.rs` goes through the guide with I understand and Next
alone, from a first start to the Stand-in running, closing the window on the fourth page and
finding it there again, and the AppImage's tests take the image's window through it with Next alone
too (`docs/appimage.md`); the others keep the guide done and test the main view. They open the built Launcher through
`tauri-driver` and `WebKitWebDriver`, with the real `ya-line` and a root inside the Bench:
`window.rs` and `settings.rs` in a Bench of each kind, `guide.rs` and `flow.rs` in an X11 Bench.
`window.rs` compares what the window shows with what `ya-line status` reports there: the loading
state first, the state, a change of state, the language setting, the system's language and a real
failure. `flow.rs` installs, starts, closes the window through the compositor, opens it again and
stops, with the Stand-in in LINE's place; a script in the page notes everything the window shows as
it changes, so that a state shown in passing is not missed. The flow is the same code on sway, where
the AppImage's tests close the window through the compositor (`docs/appimage.md`). `settings.rs` opens the settings, finds
the places `ya-line paths` reports measured, and changes the language through `ya-line config set`.

Their clicks wait until a person could click: the element is shown, nothing covers its centre and
it has kept its place for a moment (`click` in `tests/common/mod.rs`). Being in the page is not
enough: a dialog that is still opening is transparent and lets the pointer through, and a
WebDriver click lands on whatever is at the element's centre. A disabled control takes no pointer
events, so a click waits for it to be enabled. On a busy machine the page can still move the element
between that look and the click, so the page notes where each click arrived, and one that landed
beside the element is made again. When they fail they keep a screenshot and the
page's markup in `window-test/` beside the test's build of `ya-line` (`target/debug/window-test/`).

A Rust build of the Launcher embeds `launcher/dist` and refuses one older than the frontend's
sources; `tauri dev` turns that off and uses the development server.
