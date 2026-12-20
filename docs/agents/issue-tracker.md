# Issue tracker: Local Markdown

Issues and specs for this repo live as markdown files in `.scratch/`, on the maintainer's machine.
Git ignores the folder: it is a working tool, notes of working sessions among it, and the repository
is for readers. What a ticket finds that readers need goes into `docs/`, an ADR, a patch's header or
a test's comment, said there in full: nothing committed names a ticket or its number. Reports and
requests from users arrive on GitHub Issues; the tickets here are the maintainer's.

## Conventions

- One feature per directory: `.scratch/<feature-slug>/`
- The spec is `.scratch/<feature-slug>/spec.md`
- Implementation issues are one file per ticket at `.scratch/<feature-slug>/issues/<NN>-<slug>.md`,
  numbered from `01` in dependency order, never a single combined tickets file
- Comments and conversation history append to the bottom of the file under a `## Comments` heading

## Status

Each ticket has a `**Status:**` line near the top. Its values:

- `ready-for-agent`: fully specified; an agent may take it once its blockers allow.
- `ready-for-human`: the maintainer's. An agent leaves it alone and treats what it blocks as blocked.
- `in-progress`: being worked on now.
- `done`: every acceptance criterion was seen to pass.
- `partial`: built as far as the current machine allows; the criteria that remain are marked on
  their own lines.

An acceptance criterion is ticked only after it was seen to pass. One that could not be verified
stays unticked and gets `pending: <reason>` appended to its line.

## Blocking edges

Each ticket ends with a `## Blocked by` section listing ticket numbers. A ticket is unblocked when
every ticket listed there is `done`, or is `partial` with the part this ticket needs in place.

## When a skill says "publish to the issue tracker"

Create a new file under `.scratch/<feature-slug>/` (creating the directory if needed).

## When a skill says "fetch the relevant ticket"

Read the file at the referenced path. The user will normally pass the path or the ticket number.
