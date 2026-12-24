# yet-another-line (ya-line)

An unofficial launcher that installs and runs the official LINE for Windows client on Linux through
Wine.

## Read before you work

- `CONTEXT.md`: the project's vocabulary. Use its terms in code, tests, commits and issues.
- `docs/adr/`: decisions that look odd until you know why. Read the ones your change touches.
- `docs/research/wine11-integration.md`: what Wine provides for tray, notifications, input methods,
  scaling and helper processes. Read the matching section before writing integration code.
- `docs/ui-guidelines.md`: read before changing the Launcher window.
- `docs/agents/cloud-session.md`: read when you run in a Claude cloud session.

## Rules

- **English** in everything committed or published: code, comments, docs, commit messages, issues.
- **The repository is for readers.** Whatever describes one person's machine stays out: names,
  usernames, home paths, hostnames, local configuration, session notes. Fixtures use invented
  values.
- **LINE is sealed** (ADR 0002). Integrate from outside LINE's processes.
- **Structural signals only** (ADR 0006). Work from window classes, counts and states. Titles and
  pixels of LINE's windows are Content: code does not read them, logs do not hold them, and you do
  not screenshot or inspect them. A ticket that names a test account lifts this for that account
  only.
- **Develop against the Stand-in.** Real LINE is used only by tickets that say so. Real LINE does
  not start in a Prefix until the maintainer-supplied Provisioning step is in place, and that step
  is the maintainer's work. When real LINE exits at startup, record what you observed and carry on
  with the Stand-in.
- **Run GUI and Wine tests in a Bench**, not on the desktop session you were started from. Stop only
  processes you started, by process id.
- **The workflow runs the scripts.** A check is a script a contributor runs too; the workflow under
  `.github/workflows/` only starts one, holds no secret and publishes nothing (`docs/ci.md`).

## Verifying

- Verify the artifact that ships: an AppImage in a Fresh-install run, not a development build.
- A claim about state needs a check you ran in this session. Reports separate what is proven, what
  is pending and what was not delivered.
- Fix the class of a problem, not only the instance you were shown.

## Commits

`component: why`, one logical change each.

## Agent skills

### Issue tracker

Issues and specs live as markdown files under `.scratch/`, on the maintainer's machine: git ignores it,
and nothing committed names a ticket. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default triage roles, used as ticket status values. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `CONTEXT.md` and `docs/adr/` at the root. See `docs/agents/domain.md`.
