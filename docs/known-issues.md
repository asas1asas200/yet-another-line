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
