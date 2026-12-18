# Input methods

A user who types Chinese, Japanese or Korean with fcitx5 or ibus types in the application without
setting anything (ticket 22). Wine's X11 driver reaches an input method through XIM alone, so
ya-line finds the input method the desktop runs, tells Wine's processes its XIM server, and sets the
input style Wine asks of it. Either can be named in the settings instead. The research behind it is
in `docs/research/wine11-integration.md`, section 6.

## Which input method

The desktop's input method is found from the desktop itself, on the X display ya-line's programs use
(`DISPLAY`), not from configuration files:

- the input method whose XIM server answers on that display: the root window's `XIM_SERVERS`
  names it (`@server=fcitx` or `@server=ibus`) and a client holds its selection. When several
  answer, the one the desktop's own `XMODIFIERS` names is taken, else fcitx5 before ibus;
- otherwise one whose process runs on that display though its XIM server does not answer: a
  process of the user's named `fcitx5` or `ibus-daemon` whose own `DISPLAY` is the same. A process
  of another desktop of the same user, such as one on another seat or in a test's Bench, does not
  count;
- otherwise **none**.

An input method ya-line does not know, such as uim, is found by its XIM server and reported as
`other`, with the server's name: ya-line sets nothing for it, and Wine reaches it as the desktop's
own `XMODIFIERS` says. fcitx 4, which serves XIM under fcitx5's name, is reported as fcitx5.

`input.method` names one instead (`fcitx5`, `ibus` or `none`); `auto`, the default, leaves it to
ya-line.

## What Wine gets

- **`XMODIFIERS=@im=fcitx`** or **`@im=ibus`**, the XIM server Wine opens, in the environment of
  the application's Wine processes only, as the Supervisor starts the application. **`@im=none`**
  when `input.method` says `none`, so that Wine opens no input method even where the desktop's own
  `XMODIFIERS` names one. Nothing when ya-line found none, so that the desktop's own `XMODIFIERS`,
  if any, stays. The Host's programs ya-line starts, the Supervisor among them, keep the environment
  ya-line was launched with, and so does the web browser a link of the application's opens
  (`docs/handoff.md`).
- **`InputStyle`** under `HKCU\Software\Wine\X11 Driver`, which the `input` Provisioning step sets
  before every start (`docs/provisioning.md`): over-the-spot unless `input.style` names `root`.
  Both fcitx5 and ibus offer these two exactly as Wine asks for them, so the style asked for is
  the style in use; Wine's other styles end as over-the-spot with fcitx5 (research, 6.3) and are
  not offered. With over-the-spot the input method's window, its candidates among them, follows
  the caret; with root it stays apart. The style depends on the setting alone, not on the input
  method found, so Provisioning gives the same answer however often it looks.

Both reach a running application when it restarts. The session log notes the choice as the
Supervisor starts (`event=input found=... method=... detected=yes|no style=...`): what the desktop
runs, the input method Wine is set up for, whether ya-line found it rather than the setting named
it, and the style. It holds nothing that is typed.

## Looking at it

`ya-line input` reports one `input` record (`docs/records.md`): what the desktop runs, what Wine is
set up for, whether its XIM server answers, and the input style. The Launcher window's Input tab
shows the same, with a choice for each setting (`docs/launcher.md`).

Doctor, from one look at the desktop per run, checks that an input method runs, found or named
(`host/input-method`, information only: someone who types with the keyboard's layout needs none),
that its XIM server answers (`host/xim`), and, for ibus, that `ibus-daemon` was started with its
XIM server (`host/ibus-xim`), each with a remedy (`docs/doctor.md`). The X display is asked within
a few seconds; one that does not answer leaves the XIM checks unknown rather than failed.

## What was checked

With the Stand-in on the pinned Runtime, in an X11 Bench (i3) and in the sway Bench
(`crates/ya-line/tests/input.rs`): with fcitx5 and its pinyin engine, text typed into the Stand-in
commits and fcitx5's candidate window shows beside the text field; with the root style named, text
still commits; with `input.method` set to `none`, Wine's processes get `@im=none`; with ibus and
its pinyin engine in the X11 Bench, text commits too, and an `ibus-daemon` started without `--xim`
fails Doctor's `host/ibus-xim`. [Wine bug 60447], text typed into a window made after an
application's first window closed that is composed but never committed, does not show there: the
Stand-in opens a first window and closes it before its main window, as an application that shows a
login window first does, and text typed into the main window still commits, with the candidate
window beside it (`docs/known-issues.md`). With the application in a locale the Bench lacks,
`zh_CN.UTF-8`, which ya-line compiled into its data folder and names in `LOCPATH`
(`docs/session.md`), text still commits through fcitx5, with its candidates beside the text field:
XIM needs a locale Xlib supports, which every UTF-8 locale the Launcher window offers is.

[Wine bug 60447]: https://bugs.winehq.org/show_bug.cgi?id=60447
