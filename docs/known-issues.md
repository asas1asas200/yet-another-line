# Known issues

What does not work, or works otherwise than on Windows, and what a user can do about it. Each entry
names the ticket that recorded it.

## Resizing a window by its edge

With the shadow frames hidden, the default, a drag from just outside the application's window
reaches whatever lies beneath it. If the application resizes its window from its shadow frames, as
some that draw their own frame do on Windows, its window can no longer be resized from there.

What to do: resize the window through the window manager: by its border where the window manager
draws one around a floating window (i3 and sway do), with its modifier and the mouse (sway: the
modifier and the right button), or with its resize keys. Switching the shadow frames back on in the
settings brings this back, and with it frames that stay above other windows and catch their
clicks. (Ticket 21; with the Stand-in, whose shadow frames resize nothing. LINE's are not known yet,
ticket 36.)

## A black frame around LINE's menus on X11 without a compositor

On an X11 desktop without a compositor, such as i3 on its own, LINE's menus show a solid black frame
where their shadow should be. That shadow is a translucent margin inside the menu's own window, and
only a compositor blends it with what lies beneath; ya-line cannot hide it without hiding the menu.
(The shadow frames around LINE's other windows are windows of their own, which ya-line hides.)

What to do: run a compositor, such as picom on i3. Shown with LINE 26.7.0.4043: in an i3 Bench the
menu's frame was black; with picom running (its `xrender` backend, no configuration), the same menu
showed a soft grey shadow, without LINE being started again; in a sway Bench, sway composites by
itself and the menu showed the shadow too. GNOME and KDE Plasma composite by themselves as well and
are expected to show it the same way; they are not verified yet (ticket 34). (Ticket 36.)

## Typing after a login window (Wine bug 60447)

Wine bug 60447 reports that text typed with an input method into a window made after an
application's first window closed is composed but never committed: a login window followed by the
main window, as LINE shows them. With the Stand-in on the pinned Runtime it does not happen, in an
X11 Bench or in the sway Bench: text typed into its main window after a first window closed commits
(`docs/input.md`). Whether LINE meets it is checked with LINE (ticket 36); no remedy is known yet.
(Ticket 22.)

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
show them. (Tickets 23 and 50; `docs/fonts.md`.)

## Calls do not start, and emoji show in one colour, on another Wine

The system's Wine, a Wine at a path, and ya-line's earlier Runtimes lack ya-line's fixes for LINE:
on them calls do not start, LINE turning away its call plug-in with no message, and emoji show in
one colour. ya-line says so where the Runtime is chosen, in `ya-line runtime use` and in Doctor
(`environment/runtime-fixes`); for a Wine it did not build it cannot tell.

What to do: select the recommended Runtime in the Runtime settings, or with
`ya-line runtime use recommended`, and update to it when ya-line offers one. (Tickets 40, 41 and 50;
`docs/runtime.md`.)

## Windows under a full-screen main window on sway and i3

Wine puts a window that covers its whole monitor in full screen, and on sway and i3 a full-screen
window hides every other window of its workspace, floating ones included: seen with LINE 26.7.0.4043
in an i3 Bench, its main window hid a call's Popup, a chat popped out into a window of its own and
Wine's file browser. LINE's main window has no caption. i3 gives it no frame and tiles it alone on
an output without a bar or gaps over the whole output; sway gives such a window a title bar, but
tells every window it tiles that it is maximized, and Wine maximizes a window without a caption over
the whole monitor (seen with the Stand-in). With the Compositor rules on, ya-line gives such a
window a frame of a pixel and takes back the full screen Wine puts it in as it maps
(`docs/session.md`, ticket 48). What remains:

- With the rules off, the main window goes full screen as it maps: on i3 where its output has no bar
  and no gaps, on sway every time. What to do: switch the rules on. On i3, a bar or gaps on that
  output keep it out of full screen too (i3: `gaps outer 12`, tried with LINE and the Stand-in); a
  frame from i3's configuration (`for_window [class="^line\.exe$"] border pixel 1`) keeps it out
  only until the application opens a dialog, after which i3 takes the window's frame away (tried
  with the Stand-in). On sway neither gaps nor a frame from its configuration help: sway still tells
  the window that it is maximized (tried with the Stand-in).
- A compositor that hides the frame of a window alone on its workspace (i3's `hide_edge_borders
  smart`, sway's `smart_borders on`) has the main window cover its output again as soon as it is
  alone, and Wine puts it in full screen (tried with the Stand-in). What to do: switch that setting
  off.
- On i3, a dialog of the application's has Wine set the main window's motif hints anew, from which
  i3 takes the window's frame away; ya-line gives it back at once, but a full screen Wine asks for
  in that moment it leaves, as it cannot tell it from one the application asks for. No Bench has
  shown it. What to do: i3's full-screen key (`fullscreen toggle`) takes the window out, and the
  frame keeps it out after.

Checked with LINE 26.7.0.4043 and the rules on (2026-12-18): a chat popped out showed beside the
main window, both tiled, on i3 and on sway; a call's window floated over it on both.

## A `:Zone.Identifier` file beside a file LINE saved where ya-line does not look

LINE marks each file it saves with Windows' zone information, a hidden part of the file on
Windows. Wine has no such hidden parts and makes it a small file of its own beside the saved one,
`NAME:Zone.Identifier`; Windows' policy against keeping zone information did not stop LINE
26.7.0.4043 from writing it. ya-line deletes these Zone marks while LINE runs, in the folders LINE
saves into and the folders inside them (`docs/folders.md`). One stays when LINE saved the file
elsewhere, into a folder whose name begins with a dot, or into a folder deeper than the 1,024
nearest the top that ya-line looks after; and so would one whose name differs from its file's in
case alone, as ya-line matches names exactly.

What to do: delete it; it holds nothing but the mark. (Ticket 46.)

## A call ends in "Unable to download plug in"

LINE downloads its call and media plug-ins by itself, a while after its first start (about 255 MB,
ticket 40). When that download does not finish, LINE keeps the plug-ins recorded as fetched and
never fetches them again: pressing "Voice call", or opening a photo, shows "Unable to download plug
in". Seen with LINE 26.7.0.4043; what cut the download short is not known, and a stop in LINE's first
minute is suspected.

What to do: Repair, in the Launcher window's Maintenance tab or `ya-line reset repair`. It clears
what the download left, after a copy of LINE's settings file is kept (`docs/reset.md`). Done by
hand, the same made LINE fetch its plug-ins again at its next start.

## Video messages need GStreamer's libav plugin; a video sent from the computer may go as a file

Wine plays media through the Host's GStreamer. A video message, as LINE on Windows or a phone sends
it, opens in LINE's viewer and plays with picture and sound when GStreamer can decode H.264 video
and AAC sound; without such a decoder the viewer says "Unable to play due to a temporary error"
(seen with LINE 26.7.0.4043, with a video message sent from LINE on Windows, ticket 52). Doctor
warns (`host/media-decoders`). On a Runtime without the `video-messages` capability, LINE for the
computer sends a video you attach as a file rather than as a video message: Wine 11.21 lacks the
Windows Runtime classes LINE makes the video's picture with (ticket 59). The recommended Runtime has
them. Sending a video message needs the same decoder: LINE reads the video through Media Foundation,
and the classes decode it through Media Foundation's source reader, both through GStreamer; without
the libav plugin, LINE sent the video as a file, having asked for none of the classes (LINE
26.7.0.4043, ticket 59). That LINE sends a video message on the recommended Runtime is to be proven
with LINE (ticket 59). A video that went as a file opens with the desktop's player when you press
it, since ticket 60 (`docs/handoff.md`, "Files"). Photos open in LINE's viewer since ya-line has
Wine load the viewer's own `msvcp140_2` and floats the viewer on sway and i3 (ticket 52, proven on
i3).

What to do: install GStreamer's libav plugin (`gstreamer1.0-libav` on Debian and Ubuntu, `gst-libav`
on Arch Linux; on Fedora and openSUSE from RPM Fusion or Packman), then start the application again.
A video that arrived as a file opens with your own player when you press it (ticket 60); Save also
puts an exact copy in your Downloads folder, which is shared with the Host by default
(`docs/folders.md`). (Tickets 52, 59 and 60.)

## A camera numbered above /dev/video9, or one only PipeWire offers, does not show in calls

Wine hands the Host's cameras to Windows programs through Video4Linux. Its list of video capture
devices holds `/dev/video0` to `/dev/video9` only, and it opens a device that offers single-planar
capture with plain reads in 24-bit BGR, or any format when it has libv4l2 to convert
(`dlls/devenum`, `dlls/qcap`). So a camera whose device has a higher number, as a second virtual
camera can get, does not show in LINE's camera list, and neither does a camera that only PipeWire or
libcamera offers, with no Video4Linux device. Wine also reports each camera format's frame rate as
0; LINE's call engine captured from a v4l2loopback camera at its own rate nonetheless (ticket 40).

What to do: give the camera a number from 0 to 9, for a v4l2loopback camera with `video_nr=`; a
v4l2loopback camera seen as `/dev/video0` showed in LINE's camera list, its preview and its calls.
No way is proven yet for a camera only PipeWire offers.

## Mail links the application opens

A mail link does not open: ya-line hands the Host web links (`http` and `https`) and the files the
application opens (`docs/handoff.md`, "Files"), and nothing else, so that nothing the application
names, a program or an address of another kind, reaches the Host's programs. The session log notes
each refusal by its kind, `mailto` among them. A file opens with the Host's application for its type
(ticket 60), unless it is a program; with `files.open_with` set to `wine` it opens as Wine opens it,
which for a PDF, which Wine hands its browser helper, is nowhere.

What to do: copy a mail address into your mail program. (Tickets 26 and 60.)

## Files outside the Shared folders still reach the application

The Shared folders keep the application's dialogs tidy; they do not keep it from the rest of the
Host's files. A Windows program can open any Host path through Wine's own names, `\\?\unix\`
followed by the path, and a file dragged onto the application arrives as such a path and opens,
from outside the Shared folders as from inside them, as Wine names a dropped file through drives
only and the personal folders are links inside drive C:: all of it was seen with the Stand-in
(`docs/folders.md`). The Files settings say so in one sentence. (Ticket 25.)

## A shortcut the application writes while it runs lands on the Host's desktop

The installer runs with folders of the Prefix's own, so the desktop shortcut it writes stays out
of the Host's desktop (`docs/folders.md`). While the application runs, its Desktop folder leads to
the Host's desktop when it is shared: a shortcut the application writes then, as an updater may,
lands there, as a Windows shortcut no Linux desktop opens. ya-line removes nothing from a Host
folder. What to do: delete it; or stop sharing Desktop in the Files settings. (Ticket 25.)
