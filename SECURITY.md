# Security

## Reporting a vulnerability

Report a vulnerability in ya-line privately, never in a public issue: use GitHub's private
vulnerability reporting, Report a vulnerability, on the repository's Security tab. Say what an
attacker can do, and how: the steps, ya-line's version (`ya-line about`),
and the Diagnostic report (`ya-line report`) when it helps; read the report first, as you would for
any bug report.

A vulnerability in LINE itself belongs to LY Corporation, and one in Wine to the Wine project,
unless it lies in the fixes ya-line adds to the Runtime it recommends
([ADR 0009](docs/adr/0009-patched-runtime-overlay.md)), which are ya-line's.

## What ya-line handles, and what it does not

- **It never sees your LINE account or your messages.** You log in inside LINE's own window.
  ya-line watches LINE by Structural signals alone, the classes, counts and states of its windows,
  and never reads their titles or what they show; the one picture it looks at is LINE's tray icon,
  to tell whether something is unread ([ADR 0006](docs/adr/0006-structural-signals-only.md)). Its
  logs hold nothing you wrote or received, and its desktop notifications say only that something
  arrived.
- **LINE is sealed.** Nothing of ya-line's runs inside LINE's processes, and ya-line ships no file
  of LINE's and changes none ([ADR 0002](docs/adr/0002-line-is-sealed.md)).
- **The Diagnostic report is redacted and sent nowhere.** Your home folder's path, your user name
  and your computer's name are replaced by `<home>`, `<user>` and `<host>`, and nothing of LINE's
  windows or messages is in it. ya-line asks no server anything to make it, and you choose where it
  goes ([docs/report.md](docs/report.md)).
- **The Runtime and the fonts are checked.** The Runtime's archive and each font ya-line downloads
  are checked against the SHA-256 ya-line knows for them before they are used. LINE's installer
  cannot be, as LINE's servers serve its current version: ya-line takes it over HTTPS from LINE's
  own address, follows a redirect only to a host it knows, and records the installer's SHA-256
  ([docs/provisioning.md](docs/provisioning.md)).
- **Its certificate stays in LINE's Prefix.** ya-line signs the Runtime's Windows libraries, as LINE
  requires, with a certificate it makes on your computer, which LINE's Prefix trusts and the Host
  never does ([ADR 0008](docs/adr/0008-line-needs-signed-wine-dlls.md)).
- **It asks the project for two things**, with requests that identify nobody: the Compatibility
  list, once a day (`compatibility.fetch`, [docs/compatibility.md](docs/compatibility.md)), and
  whether a newer ya-line is out, once a day and when the Launcher window opens while LINE does not
  run (`update.check`, [docs/update.md](docs/update.md)). The General settings hold a switch for
  each. An update, made only when you ask, downloads the AppImage from the project's release page,
  and puts it in place only when the release file's two signatures and the AppImage's SHA-256 are
  right ([ADR 0010](docs/adr/0010-self-update-from-the-release-page.md)). Everything else it
  downloads comes from where it is published: LINE's installer from LINE's servers, the Runtime from
  its builder's releases, each font from its source.
- **What LINE opens reaches only the right application.** ya-line hands the Host web links (`http`
  and `https`), which open in your browser, and the files LINE opens, programs excepted, which open
  in the application for their type; it refuses everything else
  ([docs/handoff.md](docs/handoff.md)).
- **The Shared folders are no security boundary.** They keep LINE's dialogs tidy, but a Windows
  program under Wine can still reach the rest of your files ([docs/folders.md](docs/folders.md)).
  LINE runs as you, with your permissions, as any program of yours does.
