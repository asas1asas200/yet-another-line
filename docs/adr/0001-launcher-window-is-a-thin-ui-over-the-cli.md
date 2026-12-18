# The Launcher window is a thin UI over the CLI; a separate Supervisor owns the Session

The Launcher window is built with Tauri because the project wants a polished, conventional UI, but
a WebKitGTK process is too heavy and too fragile to own a messenger that must keep running for
days. So every operation is a `ya-line` command in one static binary, the Launcher window only runs
those commands and renders what they report, and a Supervisor started from that same binary owns
the Session and all desktop integration.

## Consequences

Closing or crashing the Launcher window leaves LINE running. Every button has a command behind it,
so every behaviour can be tested without a window.

2026-12-17, ticket 31: two buttons of the Diagnostic report have the desktop behind them rather than
a command, as a `ya-line` command cannot reach either: Copy puts the text shown on the desktop's
clipboard, and Save asks where with the desktop's file chooser and writes the text shown there.
They are the adapter's (`docs/launcher.md`), carry no product logic, and the real window's test
checks both (`docs/report.md`).
