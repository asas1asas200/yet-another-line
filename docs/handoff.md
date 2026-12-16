# Links: the Host handoff

A link the user clicks in the application opens in their default browser, and that browser starts
in a normal environment, unaffected by anything yal, Wine or the AppImage set for themselves
(ticket 26).

Wine opens a link with its `winebrowser`, which starts the first program of its browser list with
the link, in the environment of the Wine process: the Prefix, the Wine and font variables yal sets,
the input method's `XMODIFIERS`. A browser started that way would carry them. So:

- The `handoff` Provisioning step (`docs/provisioning.md`) writes yal's handler of links,
  `<data>/bin/yal-open-url`, a short shell script that runs the Supervisor's copy of yal
  (`docs/session.md`) as `yal open-url -- LINK`, and makes Wine's browser list, `Browsers` and
  `Mailers` under `HKCU\Software\Wine\WineBrowser`, name the handler alone, quoted, as winebrowser
  reads each entry as a command line. A data directory whose path holds a comma, which separates the
  list's entries, or a quote, or is too long for winebrowser's buffer of 256 characters, cannot be
  named there: the step then leaves Wine's list as it is, links reach `xdg-open` through it in
  Wine's environment, and Doctor says so (`host/opener`).
- Wine registers its browser for `http`, `https`, `ftp` and `mailto` links, and for files of the
  types it opens with it, PDF, HTML and XML among them, which it hands on as `file:` links. Before it
  hands a link on, Wine puts it in its canonical form: spaces and quotes escaped.
- `yal open-url` hands the link to the running Supervisor over its socket and does nothing else.
  Without a Supervisor nothing is opened: one started from there would carry Wine's environment.
- The Supervisor opens a link only when it is `http` or `https` (the scheme, without regard to
  case) and holds no whitespace or control character, with the Host's `xdg-open`, in the
  environment yal was launched with and nothing added: the clean child environment
  (`docs/session.md`). It does not wait for the opener, so `opened` means handed to it. Any other
  link is refused (`handoff/refused`): mail links and files too (`docs/known-issues.md`).
- The session log notes each link as `event=handoff scheme=... result=opened|refused|failed`: its
  kind, `http`, `https`, `mailto`, `file`, `ftp`, `path` for a path in place of a link, or `other`
  for any scheme yal does not know, so that it holds nothing a link chose itself; never the link.
  The handler's command reports a `handoff` record when the link was opened.

Doctor checks that `xdg-open` is on the launch environment's `PATH`, or the system's search path
without one, and that Wine's list can name yal's handler (`host/opener`, a warning, with
`xdg-utils` as the remedy; `docs/doctor.md`).

A link Wine does not hand its browser list, such as one of a scheme no program is registered for,
never reaches the Host. A yal from before ticket 26, started after this one, leaves Wine's list
naming the handler, whose `yal` it may lack `open-url`: links fail until a newer yal provisions
again.

## What was verified

PENDING the Bench run: `crates/yal/tests/handoff.rs` (a canonical web link through Wine, yal's own
leg byte for byte, the environment, refusals, Doctor with and without an opener) and
`launcher/src-tauri/tests/appimage.rs` (the opener's environment and link from the built AppImage).
