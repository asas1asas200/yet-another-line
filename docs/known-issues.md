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
only a compositor blends it with what lies beneath; yal cannot hide it without hiding the menu. (The
shadow frames around LINE's other windows are windows of their own, which yal hides.)

What to do: run a compositor, such as picom on i3. Desktops that composite by themselves, such as
GNOME, KDE Plasma and sway, are expected to show the shadow as Windows does; that is not verified
yet. (Ticket 36; seen with LINE 26.7.0.4043 in an i3 Bench.)
