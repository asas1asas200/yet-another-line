# Known issues

What does not work, or works otherwise than on Windows, and what a user can do about it.

## Resizing a window by its edge

LINE resizes its windows from the shadow frames it lays around them, which ya-line hides.
In their place, ya-line lays thin resize zones along the inside of the edges of each window
LINE draws its own frame for (ADR 0011): a drag from within 5 pixels of the edge, or 16
pixels along it at a corner, resizes the window, as on Windows a drag from just outside it does. A
click of the left button there resizes rather than reaching what LINE draws at its edge, such as the
edge of a scroll bar; the other buttons and the wheel reach LINE. The zones hide while the window is
maximized or full screen. The top edge has none unless it is switched on in the settings (Resizing
from the edges), as a drag from the top of a window moves it; at its corners, the side zones resize
the window sideways.

On i3 and sway with ya-line's Compositor rules on, ya-line has the compositor frame LINE's main
windows instead, and the frame resizes them: by its border, with the compositor's modifier and the
mouse, or with its resize keys. LINE's call window and media viewer, which float there, have the
zones. Switching the shadow frames back on in the settings brings LINE's own back,
and with them frames that stay above other windows and catch their clicks; the zones then go.

## A black frame around LINE's menus on X11 without a compositor

On an X11 desktop without a compositor, such as i3 on its own, LINE's menus show a solid black frame
where their shadow should be. That shadow is a translucent margin inside the menu's own window, and
only a compositor blends it with what lies beneath; ya-line cannot hide it without hiding the menu.
(The shadow frames around LINE's other windows are windows of their own, which ya-line hides.)

What to do: run a compositor, such as picom on i3. Shown with LINE 26.7.0.4043: in an i3 Bench the
menu's frame was black; with picom running (its `xrender` backend, no configuration), the same menu
showed a soft grey shadow, without LINE being started again; in a sway Bench, sway composites by
itself and the menu showed the shadow too. GNOME and KDE Plasma composite by themselves as well and
are expected to show it the same way; they are not verified yet.

## Typing after a login window (Wine bug 60447)

Wine bug 60447 reports that text typed with an input method into a window made after an
application's first window closed is composed but never committed: a login window followed by the
main window, as LINE shows them. With the Stand-in on the pinned Runtime it does not happen, in an
X11 Bench or in the sway Bench: text typed into its main window after a first window closed commits
(`docs/input.md`). Whether LINE meets it is checked with LINE; no remedy is known yet.

## Emoji show in colour only on ya-line's recommended Runtime

On ya-line's recommended Runtime, emoji show in colour once Twemoji Mozilla is downloaded from the
Display tab of the Launcher window (`ya-line fonts download twemoji`); emoji newer than that font,
and every emoji on another Runtime, show in one colour, drawn from a monochrome emoji font of the
Host's, such as Symbola, or Noto Emoji. On another Runtime Wine's processes see no colour font: Wine
gives a Qt application, as LINE is, no outline metrics for a colour emoji font made of bitmaps, and
the application crashes when it draws an emoji (Wine bug 53795); a colour font of layers over
outlines draws nothing there.

What to do: select the recommended Runtime for colour. Without an emoji font in one colour, emoji
the application's other fonts lack show as boxes: download Noto Emoji from the Display tab, or with
`ya-line fonts download noto-emoji`, and start the application again; or install one on the
computer, such as Symbola (`fonts-symbola` on Debian and Ubuntu). The Display tab says which fonts
show them. (`docs/fonts.md`.)

## Text in a script no font of the computer's covers shows as boxes

The application draws text with the fonts Wine is shown: the computer's, and those ya-line
downloads for Chinese, Japanese, Korean, Thai and emoji (`docs/fonts.md`). Text in a script none of
them covers, such as Devanagari, mathematical letters or rare Chinese characters (CJK Extension B),
shows as boxes: seen with LINE 26.7.0.4043. The text itself is whole: pasted, it arrived intact at
the other end.

What to do: no remedy is proven yet. A font of the computer's that covers the script is among the
fonts Wine is shown, but whether LINE falls back to it was not tried.

## Latin text set unevenly without Noto Sans

LINE sets its Latin text in Windows' Segoe UI, which Wine does not have. ya-line has Noto Sans stand
in for it when the computer has Noto Sans; without it, Wine takes Liberation Sans or another font
of its own choice, in which LINE's Latin text is set tight, or, in DejaVu Sans, wide and unevenly
(seen with LINE 26.7.0.4043).

What to do: install Noto Sans (`fonts-noto-core` on Debian and Ubuntu, `noto-fonts` on Arch Linux,
`google-noto-sans-fonts` on Fedora), then start the application again.
(`docs/fonts.md`.)

## Calls do not start, and emoji show in one colour, on another Wine

The system's Wine, a Wine at a path, and ya-line's earlier Runtimes lack ya-line's fixes for LINE:
on them calls do not start, LINE turning away its call plug-in with no message, and emoji show in
one colour. ya-line says so where the Runtime is chosen, in `ya-line runtime use` and in Doctor
(`environment/runtime-fixes`); for a Wine it did not build it cannot tell.

What to do: select the recommended Runtime in the Runtime settings, or with
`ya-line runtime use recommended`, and update to it when ya-line offers one.
(`docs/runtime.md`.)

## Windows under a full-screen main window on sway and i3

Wine puts a window that covers its whole monitor in full screen, and on sway and i3 a full-screen
window hides every other window of its workspace, floating ones included: seen with LINE 26.7.0.4043
in an i3 Bench, its main window hid a call's Popup, a chat popped out into a window of its own and
Wine's file browser. LINE's main window has no caption. i3 gives it no frame and tiles it alone on
an output without a bar or gaps over the whole output; sway gives such a window a title bar, but
tells every window it tiles that it is maximized, and Wine 11.21 maximizes a window without a
caption over the whole monitor (seen with the Stand-in). ya-line's recommended Runtime, since its
fourth revision, maximizes it only when the tile is the monitor's work area (`tiled-windows`):
on sway too, a title bar, a frame, a bar or gaps then keep the window out of full screen. With
the Compositor rules on, ya-line gives such a window a frame of a pixel and takes back the full
screen Wine puts it in as it maps (`docs/session.md`). What remains:

- With the rules off, the main window goes full screen as it maps where its tile covers its whole
  output, with no bar, no gaps and no frame, on i3 and on sway; on sway, on a Runtime without
  `tiled-windows`, every time. What to do: switch the rules on. On i3, a bar or gaps on that output
  keep it out of full screen too (i3: `gaps outer 12`, tried with LINE and the Stand-in); a frame
  from i3's configuration (`for_window [class="^line\.exe$"] border pixel 1`) keeps it out only
  until the application opens a dialog, after which i3 takes the window's frame away (tried with the
  Stand-in). On sway, on a Runtime without `tiled-windows`, neither gaps nor a frame from its
  configuration help: sway still tells the window that it is maximized (tried with the Stand-in).
- A compositor that hides the frame of a window alone on its workspace (i3's `hide_edge_borders
  smart`, sway's `smart_borders on`) has the main window cover its output again as soon as it is
  alone, and Wine puts it in full screen (tried with the Stand-in). What to do: switch that setting
  off.

Checked with LINE 26.7.0.4043 and the rules on (2026-12-18): a chat popped out showed beside the
main window, both tiled, on i3 and on sway; a call's window floated over it on both.

## A window's own full screen on sway and i3

When an application turns a window full screen itself, as for a video, Wine and the compositor do
not always agree on it, with the Compositor rules on and off alike (seen with the Stand-in,
2026-12-22):

- On sway (1.9 and 1.12), the window may be back in its tile at once: in a quarter to half of the
  tries after a window's first since it was shown, and on a busy machine at the first too. sway
  answers the size Wine asks for with the tile's while it has yet to show the window full screen,
  and Wine, which then takes the window for smaller than its monitor, ends the full screen. What to
  do: sway's full-screen key (`fullscreen toggle`) shows the window full screen then, and the
  application ends that as its own (tried).
- On i3 4.24 and later, the application cannot end its full screen (tried on 4.25.1, the rules on):
  i3 tells Wine that a tiled window is maximized, but does not answer as Wine then asks for that no
  more, and Wine waits for the answer before it asks for anything else. What to do: i3's full-screen
  key (`fullscreen toggle`) ends it.

## Maximizing after a panel or a dock changed, on an earlier Runtime

On a Runtime before the recommended one's fourth revision, the application maximizes its window
over the work area as it was when it started: Wine 11.21 reads the desktop's work area as a process
starts and follows no later change of it. After a panel or a dock came, went or changed its size
while the application ran, a window the application maximizes, as LINE's maximize button does,
does not stay maximized: seen with the Stand-in on GNOME, Xfce and KDE Plasma, on `ya-line3`. The
fourth revision follows the change (`docs/runtime.md`). What to do on an earlier one: restart the
application after changing a panel or a dock.

## No tray icon on GNOME without an AppIndicator extension

GNOME's own session, as Fedora and Arch Linux run it, has no tray of either kind: the application's
icon shows nowhere, and Doctor says so (`host/tray`). Ubuntu's session has Ubuntu's AppIndicator
extension, whose tray shows the icon (`docs/desktops.md`).

What to do: show the application with its entry in the application menu, Show in the Launcher
window, or `ya-line show`, which all ask ya-line to show it (`docs/session.md`, "The Tray bridge"):
on a desktop with no tray, `ya-line show` brought LINE 26.7.0.4043 back within a second, four times
in a row. With start on login on, the application starts hidden there too: show it the same way. An
AppIndicator extension added to GNOME's own session was not tried.

## An empty tray icon after the panel started again

When the tray that holds the application's icon goes and a tray comes, as when a panel starts again,
or a panel starts after ya-line's Tray bridge took its place, Wine docks the icon in the new tray.
On a busy machine the icon can then stay empty there: it has its place, and no change of the
application's state fills it. Seen with the Stand-in (2026-12-22) in a tray that asks for icons
without transparency: beside ten busy loops on four cores, in four of five tries. The Tray bridge
asks for icons with transparency, and none stayed empty there. The fault is Wine's, in 11.21 as in
12.0-rc3: it makes the icon's window over one connection to the display and prepares to draw on it
over another, without waiting until the display has made it; the display then refuses whatever Wine
draws there. With Wine made to wait, the icon showed in ten of ten tries.

What to do: start the application again (`ya-line stop`, then as usual), or the panel once more when
the computer has less to do.

## Clicks that do not reach the application after a start

With LINE 26.7.0.4043, the first clicks after a start did not reach LINE: once in an i3 Bench,
and once in a sway Bench on 2026-12-18, where the second click did. It was not seen in
the other Sessions of those days, and its cause is not known.

What to do: click again; should the clicks still not reach it, stop the application and start it
again, after which they did.

## A `:Zone.Identifier` file beside a file LINE saved where ya-line does not look

LINE marks each file it saves with Windows' zone information, a hidden part of the file on
Windows. Wine has no such hidden parts and makes it a small file of its own beside the saved one,
`NAME:Zone.Identifier`; Windows' policy against keeping zone information did not stop LINE
26.7.0.4043 from writing it. ya-line deletes these Zone marks while LINE runs, in the folders LINE
saves into and the folders inside them (`docs/folders.md`). One stays when LINE saved the file
elsewhere, into a folder whose name begins with a dot, or into a folder deeper than the 1,024
nearest the top that ya-line looks after; and so would one whose name differs from its file's in
case alone, as ya-line matches names exactly.

What to do: delete it; it holds nothing but the mark.

## A call ends in "Unable to download plug in"

LINE downloads its call and media plug-ins by itself, a while after its first start (about 255 MB).
When that download does not finish, LINE keeps the plug-ins recorded as fetched and
never fetches them again: pressing "Voice call", or opening a photo, shows "Unable to download plug
in". Seen with LINE 26.7.0.4043; what cut the download short is not known, and a stop in LINE's first
minute is suspected.

What to do: Repair, in the Launcher window's Maintenance tab or `ya-line reset repair`. It clears
what the download left, after a copy of LINE's settings file is kept (`docs/reset.md`). Done by
hand, the same made LINE fetch its plug-ins again at its next start.

## LINE keeps the language it chose at its first start

LINE chooses its interface's language at its first start, from the locale it runs in, and keeps it
in its data folder: a locale chosen in ya-line's settings afterwards changes dates, numbers and the
code page of programs that are not Unicode, but not LINE's language (seen with LINE 26.7.0.4043).

What to do: choose the locale before LINE's first start. For a LINE that has started already: stop
the application, delete the line `language=...` in the `[global]` section of `LINE.ini` in LINE's
data folder (`AppData/Local/LINE/Data` under the Prefix's `drive_c/users/user`), and start it
again; LINE then chooses its language anew from the locale, as it did in Traditional Chinese and
Japanese with LINE 26.7.0.4043.

## A call that ended still counts as going on

After a call, LINE sometimes keeps it as going on: a dot shows on the chat's call button, the call
menu does not open, and a call coming in is logged as missed without ringing. Seen three times with
LINE 26.7.0.4043, after a call nobody answered and after one ended with End; LINE on Windows, at the
other end, never did it. The cause is not known.

What to do: stop the application and start it again (Stop, then Start, in the Launcher window, or
`ya-line stop` and `ya-line start`): both times it was tried, that ended it.

## No call without a microphone and a speaker

LINE starts no call when it finds no microphone or speaker: it says "No microphone or speakers
detected", as it did in a session that ran no sound server.

What to do: check that the desktop's sound works, with its sound server running (PipeWire, or
PulseAudio); with one, calls rang and carried sound both ways.

## Video messages need GStreamer's libav, ugly and bad plugins

Wine plays media through the Host's GStreamer. A video message, as LINE on Windows or a phone sends
it, opens in LINE's viewer and plays with picture and sound when GStreamer can decode H.264 video
and AAC sound; without such a decoder the viewer says "Unable to play due to a temporary error"
(seen with LINE 26.7.0.4043, with a video message sent from LINE on Windows), in a dialog
whose shadow frames ya-line does not take for shadow frames and so leaves shown. Doctor warns
(`host/media-decoders`).

LINE for the computer makes a video's picture and then re-encodes the video before it sends it as a
video message. On a Runtime without the `video-messages` capability it sends a video you
attach as a file instead: Wine 11.21 has neither the Windows Runtime classes LINE makes the picture
with nor the re-encoding. The recommended Runtime has both, and LINE 26.7.0.4043 sent a clip as a
video message through it, with its picture and length in the chat, and played it in its viewer. The
re-encoding goes through the Host's GStreamer too: it needs an H.264 encoder (x264's, in GStreamer's
ugly plugins, or openh264's), an AAC encoder (in its bad plugins, or libav's), H.264's parser (in
its bad plugins) and the MP4 muxer (in its good plugins), and LINE reads the video it sends through
the same decoders as it plays one. With no H.264 encoder LINE sent the same clip as a file. Doctor
warns (`host/media-encoders`). A video that went as a file opens with the desktop's player when you
press it (`docs/handoff.md`, "Files"). Photos open in LINE's viewer since ya-line
has Wine load the viewer's own `msvcp140_2` and floats the viewer on sway and i3 (proven
on i3).

What to do: install GStreamer's libav, ugly and bad plugins (`gstreamer1.0-libav`,
`gstreamer1.0-plugins-ugly` and `gstreamer1.0-plugins-bad` on Debian and Ubuntu, `gst-libav`,
`gst-plugins-ugly` and `gst-plugins-bad` on Arch Linux; on Fedora and openSUSE some come from RPM
Fusion or Packman), then start the application again. A video that arrived as a file opens with your
own player when you press it; Save also puts an exact copy in your Downloads folder,
which is shared with the Host by default (`docs/folders.md`).

## A camera numbered above /dev/video9, or one only PipeWire offers, does not show in calls

Wine hands the Host's cameras to Windows programs through Video4Linux. Its list of video capture
devices holds `/dev/video0` to `/dev/video9` only, and it opens a device that offers single-planar
capture with plain reads in 24-bit BGR, or any format when it has libv4l2 to convert
(`dlls/devenum`, `dlls/qcap`). So a camera whose device has a higher number, as a second virtual
camera can get, does not show in LINE's camera list, and neither does a camera that only PipeWire or
libcamera offers, with no Video4Linux device. Wine also reports each camera format's frame rate as
0; LINE's call engine captured from a v4l2loopback camera at its own rate nonetheless.

What to do: give the camera a number from 0 to 9, for a v4l2loopback camera with `video_nr=`; a
v4l2loopback camera seen as `/dev/video0` showed in LINE's camera list, its preview and its calls.
No way is proven yet for a camera only PipeWire offers.

## Mail links the application opens

A mail link does not open: ya-line hands the Host web links (`http` and `https`) and the files the
application opens (`docs/handoff.md`, "Files"), and nothing else, so that nothing the application
names, a program or an address of another kind, reaches the Host's programs. The session log notes
each refusal by its kind, `mailto` among them. A file opens with the Host's application for its type,
unless it is a program; with `files.open_with` set to `wine` it opens as Wine opens it,
which for a PDF, which Wine hands its browser helper, is nowhere.

What to do: copy a mail address into your mail program.

## A folder that is not shared opens in Wine's file browser

LINE's "Open folder" shows the folder in the desktop's file manager only when it is a Shared folder
(`docs/handoff.md`, "Folders"); any other folder, such as one of the application's own, opens in
Wine's own file browser, whatever `folders.open_with` says. On sway and i3, that browser can stay
hidden under the application's main window in full screen (above).

What to do: save into a Shared folder, or share the folder in the Files settings. Desktop,
Documents, Downloads, Pictures and Videos are shared by default.

## A file saved before its folder was shared seems gone

A personal folder of the application's own that becomes a Shared folder, as Downloads does when it
is shared after LINE saved files into its own, is set aside with what it holds, as `Downloads
(kept)`, rather than emptied (`docs/folders.md`). LINE still counts each of those files as saved:
"Open folder" under one starts nothing and turns back into "Save" (seen with LINE 26.7.0.4043).

What to do: press "Save" again, which saves the file into the Shared folder. The folder set aside
keeps the earlier copies until a Wipe, which removes them; the Files settings and Doctor name it
(`host/shared-folders`).

## Files outside the Shared folders still reach the application

The Shared folders keep the application's dialogs tidy; they do not keep it from the rest of the
Host's files. A Windows program can open any Host path through Wine's own names, `\\?\unix\`
followed by the path, and a file dragged onto the application arrives and opens from outside the
Shared folders as from inside them: on the recommended Runtime through a link on drive C: to its
folder, on another by such a name, which LINE takes for no file, so that it offers to send none
(`docs/folders.md`). The Files settings say so in one sentence.

## A shortcut the application writes while it runs lands on the Host's desktop

The installer runs with folders of the Prefix's own, so the desktop shortcut it writes stays out
of the Host's desktop (`docs/folders.md`). While the application runs, its Desktop folder leads to
the Host's desktop when it is shared: a shortcut the application writes then, as an updater may,
lands there, as a Windows shortcut no Linux desktop opens. ya-line removes nothing from a Host
folder. What to do: delete it; or stop sharing Desktop in the Files settings.
