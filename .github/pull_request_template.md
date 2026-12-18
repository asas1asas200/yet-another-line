<!-- CONTRIBUTING.md says how to build ya-line and which check to run; CONTEXT.md holds its
words. -->

## Why

<!-- What this changes for a user or a contributor, and the ticket it belongs to, if any. -->

## What changed

<!-- One logical change; each commit reads `component: why`. -->

## How it was checked

<!-- The checks you ran and what they showed (docs/checks.md): `scripts/check`, and a test on real
Wine or a desktop where the change needs one. Say what is proven, what is pending, and what was not
done. -->

## Before it is merged

- [ ] It follows the rules in CONTRIBUTING.md: English, nothing that describes one person's machine,
      LINE sealed (ADR 0002), Structural signals only (ADR 0006).
- [ ] The documents it affects are updated, and the generated ones made again
      (`docs/error-codes.md`, `docs/doctor.md`, the READMEs' tables of desktops).
- [ ] A change to what the Launcher window says is in all three translation files.
