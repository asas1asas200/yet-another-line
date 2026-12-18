# Fonts

A user reads Chinese, Japanese, Korean and Thai in the application without boxes, and an emoji
cannot crash it (ticket 23). The application asks Windows for fonts by name, `Microsoft JhengHei
UI` or `Meiryo`, and a Prefix has none of Windows' own; Wine's processes see the Host's fonts
through fontconfig instead. ya-line decides which of those fonts they see, and which one stands in
for each Windows font they ask for.

## What Wine's processes see

Every Wine process of a Prefix gets `FONTCONFIG_FILE`, naming ya-line's font configuration,
`<environment>/fonts.conf` (`docs/session.md`). The Host's own programs keep their font
configuration; nothing on the Host changes, and the web browser a link of the application's opens
gets the environment ya-line was launched with (`docs/handoff.md`).

A colour emoji font such as Noto Color Emoji has only bitmaps. Wine gives a Qt application no
outline metrics for such a font (`GetOutlineTextMetricsW` returns 0), and the application crashes
on it ([Wine bug 53795], reported with LINE; the fix is a draft, unmerged). Most desktop
distributions install one, so ya-line assumes it is there, and keeps every colour font and every
font without outlines from Wine: emoji are monochrome (`docs/known-issues.md`).

A colour font made of layers over outlines (COLR) does not crash the application, but it draws
nothing either. Seen with LINE 26.7.0.4043 on Wine 11.21: Mozilla's Twemoji, named as `Segoe UI
Emoji` in the Prefix, left every emoji blank, with Qt's default font engine (GDI) and with its
DirectWrite engine (`QT_QPA_PLATFORM=windows:fontengine=directwrite` in the Prefix's environment)
alike. So colour is out of reach, and an emoji font in one colour is what shows emoji: one of the
Host's, or the one ya-line offers (below).

A rule of fontconfig's cannot do that. Wine asks fontconfig for its directories and then reads
fontconfig's cache of each, every font in it, with none of fontconfig's rules applied: a
`<rejectfont>` hides a font from the Host's programs, not from Wine. So Wine is shown one directory
only, `<environment>/wine-fonts/`, of links to the font files it may load, and the configuration:

- includes the Host's own, for its rules and preferences: the file `FONTCONFIG_FILE` names in the
  environment ya-line was launched with, else fontconfig's `/etc/fonts/fonts.conf`, so the user's
  own font settings still count;
- then drops every directory that names (`<reset-dirs/>`) and names the directory of links instead;
- keeps fontconfig's cache of what it reads in the Environment, `<environment>/fontconfig-cache/`;
- once Noto Sans CJK is in the Environment, has rules that give each CJK language its own region's
  face of it, as a distribution's package of it does.

The links lead to each font file fontconfig lists with the Host's configuration and the
Environment's font folder, `<environment>/fonts/`, where the fonts ya-line downloads go, that has no
colour face and no face without outlines (`fc-list` with `%{color}` and `%{outline}`). ya-line
leaves the others out itself, so a user's own `<acceptfont>`, which wins over a rule that rejects,
lets none back in. A file is shown whole or not at all, as Wine loads every face of a file it is
shown. The links are in a folder for each directory their files are in, under names that change when
a file does: fontconfig reads a folder again when it changes, as it does for the Host's own
directories, and only that folder. Provisioning makes the links and the configuration before the
first Wine process of a new Prefix runs, so that Wine never registers a font it is not shown, and
again before every start, when the fonts changed; it then lets fontconfig read what changed into the
Environment's cache (`fc-cache`), which in a new Environment means every font once. Without an
answer from fontconfig, the links stay as they are, and Doctor says why.

A Prefix that booted without the configuration, one made before it existed or a `wine` run of its
own, registered the Host's fonts with Wine (`Software\Microsoft\Windows NT\CurrentVersion\Fonts`
under `HKEY_LOCAL_MACHINE`, `Software\Wine\Fonts\External Fonts` under `HKEY_CURRENT_USER`), and
Wine would load them from there ever after. The fonts step removes every one that is not a link
there is now, or one of Wine's own fonts in the Runtime's `share/wine/fonts` (Tahoma, Marlett,
Symbol, Wingdings, Webdings), which Wine registers again at every start. Doctor checks that no colour or bitmap-only font is among the fonts Wine is shown, as
Wine reads them (`host/fonts`).

## Which font stands in for which

The `fonts` Provisioning step (`docs/provisioning.md`) writes, under
`HKCU\Software\Wine\Fonts\Replacements`, a replacement for each Windows font of each language
ya-line sees to:

| Language | Windows' sans-serif fonts | Windows' serif fonts |
|---|---|---|
| Chinese (Traditional), `zh-tw` | Microsoft JhengHei UI, Microsoft JhengHei | PMingLiU, MingLiU |
| Chinese (Simplified), `zh-cn` | Microsoft YaHei UI, Microsoft YaHei, SimHei, DengXian | SimSun, NSimSun |
| Japanese, `ja` | Yu Gothic UI, Yu Gothic, Meiryo UI, Meiryo, MS UI Gothic, MS Gothic, MS PGothic | Yu Mincho, MS Mincho, MS PMincho |
| Korean, `ko` | Malgun Gothic, Gulim, GulimChe, Dotum, DotumChe | Batang, BatangChe, Gungsuh |
| Thai, `th` | Leelawadee UI, Leelawadee, Cordia New, Browallia New | Angsana New |

The font chosen is the one fontconfig prefers, under ya-line's configuration, for sans-serif or
serif text in that language (`fc-match -s 'sans-serif:lang=zh-tw'`) among the fonts Wine is shown
that cover the language (`fc-list` with its languages): the user's own font preferences hold.
Without a serif font for a language, the next font that fontconfig gives for serif text in it and
that covers it stands in. The name written is the family's English name that Wine knows the font by:
fontconfig lists a font's typographic family before its family proper, and orders the names by the
locale. A language no font covers gets no replacement. Windows' emoji fonts, `Segoe UI Emoji` and
`Segoe UI Symbol`, get the monochrome emoji font when one has all of 😀, 👍, 🎉, 🔥 and ❤; a text font
with a few emoticons is not taken for one. Windows' fonts for the Latin text of user interfaces, the
Segoe UI family (`Segoe UI`, `Segoe UI Semibold`, `Segoe UI Semilight`, `Segoe UI Light`, `Segoe UI
Black`, `Segoe UI Variable`), get Noto Sans when it is among the fonts Wine is shown. The
application names Segoe UI for its own Latin text, and for a face it lacks Wine takes the first it
has of Arial, Liberation Sans and Bitstream Vera Sans, and only without them the family fontconfig
prefers: Liberation Sans set the application's text tight and DejaVu Sans wide and unevenly, Noto
Sans evenly, seen side by side. Without Noto Sans, Wine's own choice stands, as following fontconfig
would turn Liberation Sans into DejaVu Sans where that is the user's default. Another family joins
only after such a comparison. Wine uses a replacement only while it has no font of the Windows
font's name itself.

The choice follows the fonts as they are each time Provisioning runs, which is before every start
of the application: a font installed or removed on the Host changes the replacements at the next
start. The step writes all the values in one `reg import`; a value of a Windows font no font
stands in for any more is removed.

## A language no font covers

Doctor reports each language, passed with the font that shows it or failed with a remedy
(`host/fonts`, a warning; `docs/doctor.md`). `ya-line fonts` reports the same (`docs/records.md`),
and for a language no font covers, and for emoji, the font ya-line offers to download into the
Environment:

| Offer | Covers | Size | Licence |
|---|---|---|---|
| `noto-sans-cjk`, Noto Sans CJK, Regular | Chinese (both), Japanese, Korean | 19.5 MB | SIL Open Font License 1.1 |
| `noto-sans-thai`, Noto Sans Thai, Regular | Thai | 37.8 kB | SIL Open Font License 1.1 |
| `noto-emoji`, Noto Emoji, in one colour, variable weight | Emoji | 2.0 MB | SIL Open Font License 1.1 |

Each is pinned by its address, a file at a fixed commit of the Noto project's repositories or, for
Noto Emoji, of Google Fonts', and its SHA-256. Noto Emoji is offered while no emoji font in one
colour is among the fonts Wine is shown, as on a desktop whose one emoji font is in colour; the
Host's own, such as Symbola, is taken as it was before. With it, LINE 26.7.0.4043 showed faces,
hands, hearts, flags as their letters and families in one colour, where it had shown boxes. `ya-line fonts download ID` fetches it as Runtimes are fetched (resumed, checked against the
checksum, `YA_LINE_DOWNLOAD_MIRROR` honoured; `docs/runtime.md`) into the download cache, then moves
it into `<environment>/fonts/`. Nothing is installed on the Host. The application uses it from its
next start, when Provisioning writes the replacements anew; Wipe removes it with the Environment
(`docs/reset.md`), as a Bench test sees (`crates/ya-line/tests/reset.rs`). The Display tab of the
Launcher window shows each language and its font, and offers the download with its size and licence
(`docs/launcher.md`).

Installing downloads them by itself while `fonts.download` is on, its default: the
`font-downloads` Provisioning step, right after the Runtime's, fetches each offer for what no font
covers, as `ya-line fonts download` does, before the fonts step names it, so that the application's
first start shows every language. It does so only when Provisioning makes the Environment ready
for the first time: an Environment made ready before keeps the offers above, and a newer ya-line
never downloads at a start. On a Host with Chinese, Japanese and Korean fonts and an emoji font in
one colour, nothing is downloaded; on one with none, about 21.5 MB. The Launcher window's
installation guide says what it will download, with sizes and licences, and offers the setting's
switch (`docs/launcher.md`); `ya-line config set fonts.download false` keeps the command line from
downloading. A download that fails stops the installation at that step with `fonts/download-failed`,
as one of the Runtime does: Try again, or `ya-line provision` again, goes on from it, and with the
setting off the installation goes on without the font.

Not settled: an application that finds its fonts through DirectWrite, as Qt does by default from
6.8, may not read Wine's replacements and then looks for fonts by its own fallback, which ya-line's
configuration still keeps from colour fonts; which way LINE goes is for ticket 36.

## What was verified

`crates/ya-line/tests/fonts.rs`, in an X11 Bench of the check container, with the Stand-in
(`docs/stand-in.md`): what the Host's own programs see, what the Stand-in sees with and without
ya-line's configuration, the replacements as the Host's fonts change, the download, and installing's
own: Noto Sans Thai, the one font the check container lacks, asked of the Bench's server once and
named by the fonts step in the same run, and nothing asked again of an Environment made ready
before. That nothing at all is asked with `fonts.download` off, at an install or at a Repair, is a
unit test of `crates/ya-line/src/provision.rs`. Every Bench that serves the Runtime serves the
fonts ya-line offers too, as the Fresh-install run does.

[Wine bug 53795]: https://bugs.winehq.org/show_bug.cgi?id=53795
