# The first-run notice

Before anything is installed, ya-line tells a user in four short sentences what it is:

> ya-line is an unofficial launcher, not affiliated with LY Corporation, which publishes LINE. It
> downloads LINE's official installer from LINE's servers and installs it on this computer. LY
> Corporation does not support running LINE this way. Installing LINE means you accept LY
> Corporation's terms of use.

The last sentence is there because the install is silent: LINE's own installer, run the way
Provisioning runs it, shows no terms-of-use screen, so the notice says what that screen would. The
terms of use are LY Corporation's page, in the window's language where the page has it:

| Language | Page |
|---|---|
| English | `https://terms.line.me/line_terms?lang=en` |
| Japanese | `https://terms.line.me/line_terms?lang=ja` |
| Traditional Chinese | `https://terms.line.me/line_terms?lang=zh-Hant` |

## Acknowledging it

The user acknowledges the notice once. ya-line keeps the acknowledgement in the settings, as the
version of the notice acknowledged (`notice.acknowledged`, 0 before): a later ya-line whose notice
says something new raises the version and asks again. A Wipe that removes the settings (`ya-line
reset wipe --settings`, `docs/reset.md`) removes the acknowledgement with them, and the notice comes
back; a Wipe that keeps the settings keeps it.

Until it is acknowledged, every command that installs LINE, or the Runtime and Prefix it runs in,
prints the notice and stops with `notice/unacknowledged` before it installs, changes or stops
anything: `ya-line provision`, `ya-line start` (which installs what is missing before it starts),
and `ya-line reset repair` and `ya-line reset reinstall`, which ask before they stop a running
application. Each takes `--acknowledge`, which records the acknowledgement and goes on. A Wipe
installs nothing and needs none; nor does showing or stopping a running application. `ya-line
runtime update`, which installs the Runtime the Compatibility list recommends and nothing of LINE's,
does not ask either. The AppImage still notes where it is and keeps its copy of `ya-line`
(`docs/appimage.md`) before any command, this one included: that is ya-line's own program, not an
install.

Every status record says whether the settings hold the acknowledgement (`notice`: `yes`, `no`, or
`unknown` when they cannot be read, `docs/records.md`).

## In the Launcher window

The main view follows the status: while it says the notice is not acknowledged, the notice shows,
with its one button, I understand, and a button that opens the terms of use; Install and Start stay
disabled and say why, and so do Repair and Reinstall in the Maintenance tab; Show and Stop do not
wait. The window keeps no memory of its own, so a Wipe with the settings, from the window or from a
shell, brings the notice back as soon as the status says so. ya-line's answer to I understand lets
Install at once, until the status says the same a moment later. An acknowledgement ya-line could not
record says why, and the button stays to try again. While the status says `unknown`, nothing waits:
an install then fails with what is wrong with the settings. The About tab carries the same
statement (`docs/launcher.md`).

## `ya-line notice`

```text
ya-line notice                        the notice, and whether it is acknowledged
ya-line notice --acknowledge          records the acknowledgement
ya-line notice --open-terms LANGUAGE  opens the terms of use (en, ja or zh-TW)
```

It prints a `notice` record (`docs/records.md`) and the notice as text. The terms open with the
Host's opener, `xdg-open`, in the environment ya-line was launched with, as a link of the
application's does (`docs/handoff.md`); when there is no opener, `notice/open-failed` names the
page, for the user to open.
