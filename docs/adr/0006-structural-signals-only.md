# ya-line observes Structural signals only

A messenger's windows are full of private text, and ya-line's logs and Diagnostic reports are meant
to be pasted into public bug reports. So ya-line never reads the titles or the pixels of LINE's
windows (the tray icon is the one exception), never writes Content to a log, and its Native
notifications say only that something arrived.

## Consequences

The cost is deliberate: Native notifications carry no message preview, and the Unread indicator is
a yes or no, never a count.
