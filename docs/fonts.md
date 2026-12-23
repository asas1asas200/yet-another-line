# Fonts

A user reads Chinese, Japanese, Korean and Thai in the application without boxes, and an emoji
cannot crash it. The application asks Windows for fonts by name, `Microsoft JhengHei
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
font without outlines from Wine, but for the one it prepares itself, on a Runtime that can draw it
("Emoji in colour" below).

On any other Runtime, a colour font made of layers over outlines (COLR) does not crash the
application, but it draws nothing either. Seen with LINE 26.7.0.4043 on Wine 11.21 as it is
released: Mozilla's Twemoji, named as `Segoe UI Emoji` in the Prefix, left every emoji blank, with
Qt's default font engine (GDI) and with its DirectWrite engine
(`QT_QPA_PLATFORM=windows:fontengine=directwrite` in the Prefix's environment) alike. So colour is
out of reach there, and an emoji font in one colour is what shows emoji: one of the Host's, or the
one ya-line offers (below).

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
Wine would load them from there ever after: by their path through a drive (`Z:\usr\share\fonts\...`)
or, as no drive of a Prefix ya-line made leads there, by Wine's own name for a Host path
(`\??\unix\usr\share\fonts\...`). The fonts step removes every one but the links and Wine's own
fonts, those of its `share/wine/fonts` (Tahoma, Marlett, Symbol, Wingdings, Webdings), which Wine
registers again at every start; one whose file is gone Wine drops by itself. Doctor checks that no
colour or bitmap-only font is among the fonts Wine is shown, as Wine reads them (`host/fonts`).

A fontconfig that does not know `<reset-dirs/>`, such as 2.13.1, which Ubuntu 22.04 has, passes it
over. Wine is then shown the Host's own directories beside the links, with every font in them, and
registers those at every start. So before it removes a font, the fonts step asks fontconfig what the
configuration shows (`fc-list`), and removes none there: Wine would register it again, often in the
very run that removes it, and the start would fail for it.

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
locale. A language no font covers gets no replacement. Windows' emoji fonts get an emoji font, one
that has all of 😀, 👍, 🎉, 🔥 and ❤ (a text font with a few emoticons is not taken for one): `Segoe UI
Emoji` the colour emoji font when Wine is shown one (below), else the monochrome one; `Segoe UI
Symbol` the monochrome one, else the colour one. The application tries `Segoe UI Symbol` for a
character `Segoe UI Emoji` lacks, so an emoji newer than the colour font shows in one colour rather
than as a box. Windows' fonts for the Latin text of user interfaces, the Segoe UI family (`Segoe
UI`, `Segoe UI Semibold`, `Segoe UI Semilight`, `Segoe UI Light`, `Segoe UI Black`, `Segoe UI
Variable`), get Noto Sans when it is among the fonts Wine is shown. The application names Segoe UI
for its own Latin text, and for a face it lacks Wine takes the first it has of Arial, Liberation
Sans and Bitstream Vera Sans, and only without them the family fontconfig prefers: Liberation Sans
set the application's text tight and DejaVu Sans wide and unevenly, Noto Sans evenly, seen side by
side. Without Noto Sans, Wine's own choice stands, as following fontconfig would turn Liberation
Sans into DejaVu Sans where that is the user's default. Another family joins only after such a
comparison. Wine uses a replacement only while it has no font of the Windows font's name itself.

The choice follows the fonts as they are each time Provisioning runs, which is before every start
of the application: a font installed or removed on the Host changes the replacements at the next
start. The step writes all the values in one `reg import`; a value of a Windows font no font
stands in for any more is removed.

The choice goes by language, never by locale: neither the Host's locale nor the Environment's
(`environment.<name>.locale`, `docs/session.md`) changes a replacement or the fonts ya-line
offers, which cover Chinese, Japanese, Korean and Thai whatever the locale. The Environment's locale
changes which of them Wine tries first for a character a font lacks, as Windows' does: Wine links
its user-interface fonts to Japanese, Chinese or Korean fonts by the ANSI code page of the locale.
With the application in Japanese, the Stand-in draws each language as it does in the Host's locale,
Chinese, Japanese and Korean with nothing missing (`crates/ya-line/tests/locale.rs`).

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
| `twemoji`, Twemoji Mozilla 0.7.0, in colour | Emoji in colour | 1.5 MB | CC BY 4.0 (the art) and Apache License 2.0 (the font's code) |

Each is pinned by its address, a file at a fixed commit of the Noto project's repositories or, for
Noto Emoji, of Google Fonts', and its SHA-256. Noto Emoji is offered while no emoji font in one
colour is among the fonts Wine is shown, as on a desktop whose one emoji font is in colour; the
Host's own, such as Symbola, is taken as it was before. With it, LINE 26.7.0.4043 showed faces,
hands, hearts, flags as their letters and families in one colour, where it had shown boxes. `ya-line fonts download ID` fetches it as Runtimes are fetched (resumed, checked against the
checksum, `YA_LINE_DOWNLOAD_MIRROR` honoured; `docs/runtime.md`) into the download cache, then moves
it into `<environment>/fonts/`. One font downloads at a time: another download reports a `wait` step
and waits, and one of the same font finds it there. Nothing is installed on the Host. The
application uses it from its next start, when Provisioning writes the replacements anew; Wipe
removes it with the Environment (`docs/reset.md`), as a Bench test sees
(`crates/ya-line/tests/reset.rs`). The Display tab of the Launcher window shows each language and
its font, and offers the download with its size and licence (`docs/launcher.md`).

Installing downloads them by itself while `fonts.download` is on, its default: the
`font-downloads` Provisioning step, right after the Runtime's, fetches each offer for what no font
covers, as `ya-line fonts download` does, before the fonts step names it, so that the application's
first start shows every language. It does so only when Provisioning makes the Environment ready
for the first time: an Environment made ready before keeps the offers above, and a newer ya-line
never downloads at a start. The colour emoji font is downloaded only for a Runtime that draws it,
and then always, as Wine is shown no colour font of the Host's. On a Host with Chinese, Japanese
and Korean fonts and an emoji font in one colour, the recommended Runtime downloads Twemoji Mozilla
alone, 1.5 MB, and any other nothing; on a Host with none, about 23 MB. The Launcher window's
installation guide says what it will download, with sizes and licences, and offers the setting's
switch (`docs/launcher.md`); `ya-line config set fonts.download false` keeps the command line from
downloading. A download that fails stops the installation at that step with `fonts/download-failed`,
as one of the Runtime does: Try again, or `ya-line provision` again, goes on from it, and with the
setting off the installation goes on without the font.

Not settled: an application that finds its fonts through DirectWrite, as Qt does by default from
6.8, may not read Wine's replacements and then looks for fonts by its own fallback, which ya-line's
configuration still keeps from colour fonts; which way LINE goes is not known yet.

## Emoji in colour

LINE 26.7 draws emoji in colour under Wine with two things that Wine 11.21 and the colour fonts
ya-line can download lack alone:

- **A Runtime that gives a colour glyph's first run as Windows does.** LINE's Qt 6.6.3 asks
  DirectWrite for the current run of a colour glyph before its first `MoveNext`; Windows 11 gives the
  base glyphs, Wine 11.21 refuses, and the glyph stays transparent. The `dwrite.dll` of ya-line's
  recommended Runtime gives it (`docs/runtime.md`, the `colour-emoji` capability; ADR 0009).
- **A COLR font whose base glyphs have outlines.** Qt measures a colour glyph by its base glyph's ink
  and draws nothing for an empty one. Twemoji Mozilla's 3,689 base glyphs are empty: after the
  download, ya-line gives each its own colour layers as a composite outline
  (`crates/ya-line/src/colr.rs`), so that it has the ink of the whole emoji, and keeps that file,
  pinned by its own SHA-256 beside the download's. Nothing else in the font changes: its layers and
  colours are Twemoji's.

On a Runtime with the `colour-emoji` capability, ya-line's font configuration accepts that one file
among the fonts Wine is shown, by a pattern on its path, while it rejects every other colour font;
Doctor's check of the fonts Wine is shown (`host/fonts`) leaves it out. A glob would not do:
fontconfig 2.15 accepts a file by its name and then still rejects its font by the colour rule,
which only an accepting pattern overrides. On any other Runtime, Wine is shown no colour
font, and `ya-line fonts` says so (`language=emoji-colour covered=unavailable`), as does the Display tab.

Bitmap colour fonts (CBDT, such as Noto Color Emoji) still crash LINE (bug 53795, and under Qt's
FreeType engine too), and COLR version 1 fonts are not loaded by Wine 11.21: neither is offered.

**Credit.** Twemoji's art is licensed under CC BY 4.0, which asks for credit, a link to the licence
and a note of changes. `ya-line fonts` gives the offer's `attribution`, the Display tab shows it with the
offer, and `ya-line about` and the About tab give it for every font that asks for one: "Emoji art
from Twemoji, copyright Twitter, Inc and other contributors, under CC BY 4.0; the font's code
copyright Mozilla Foundation, under the Apache License 2.0. Changed by ya-line: each emoji's base
glyph is given an outline made of its colour layers." ya-line downloads the font from Mozilla's
release and changes it on the user's computer; it distributes neither.

**Another colour font.** The offer is data (`OFFERS` in `crates/ya-line/src/fonts.rs`): its address,
size and SHA-256, the SHA-256 and size of the file ya-line keeps, its licence and its credit.
Another COLR version 0 font with TrueType outlines takes its place by changing that entry and the
tests that pin it; one whose base glyphs have outlines already is kept as downloaded. Twemoji
Mozilla 0.7.0 dates from 2022 (Emoji 14): later emoji, such as U+1FAE8, fall back to the monochrome
font.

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
