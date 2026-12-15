# Records: the one protocol

Every `yal` command reports through line-oriented records on standard output. The same lines
travel over the Supervisor's control socket and are written to the session log: one format, three
carriers. Output is English; the Launcher window translates by error code and key.

## Lines

A record is one line that starts with `@@`, a kind, and then fields:

```text
@@status environment=default state=not-installed installed=no session=stopped
@@progress step=download done=1048576 total=97860312
@@error code=config/unknown-key message="There is no setting with that name." reason=no.such.key
```

- **Kind**: a lowercase letter, then lowercase letters, digits and `-`.
- **Field**: `key=value`, separated from the next by one or more spaces.
- **Key**: a lowercase letter or digit, then lowercase letters, digits, `.`, `_` and `-`. Dots
  group related keys, as in `runtime.version`.
- **Value**: written bare when it has no whitespace, quote, backslash or control character, and is
  not empty. Otherwise it is written between double quotes, with `\"`, `\\`, `\n`, `\r`, `\t`
  and `\u{hex}` as escapes. Text is UTF-8.

Any line that is not a well-formed record is text for a person.

## Kinds

| Kind | Meaning |
|---|---|
| `status` | The current truth about something. Readers merge these (below). |
| `progress` | How far a step has come: `step`, and `done` and `total` when there are real numbers. Without numbers, progress is indeterminate. |
| `error` | A failure: `code` from the registry, its English `message`, and a `reason` for this occurrence. |
| `config` | One setting: `key`, `value`, `default`, `set` (`yes` when the file sets it) and `restart` (`yes` when a change reaches a running application only after it restarts). |
| `code` | One entry of the error-code registry, from `yal codes`. |
| `runtime` | One Runtime, from `yal runtime list`, `use` and `update`: `id`, `source` (`managed`, `system` or `path`), `installed` and `recommended` (each `yes` or `no`), `selected` (`yes`, `no`, or `unknown` when the configuration cannot be read), `version` (its Wine version as it answers now, empty when it does not) and `path` (its `wine`, empty when absent). |
| `manifest` | One Runtime the manifest names, from the hidden `yal runtime manifest` for build and test tools: `id`, `wine`, `url`, `sha256`, `size`, `unpacked`, `recommended`. |
| `step` | One Provisioning step, from `yal provision`: `id` (`runtime`, `prefix`, `graphics`, `application`; later tickets add theirs), `state` and `reason`. Every check is reported first, `satisfied`, `needed` or `unknown` (the check could not tell, so the step is applied); then each step applied reports `applying`, and `applied` or `failed`. When the list of Runtimes cannot be read, no check runs and the one record is `runtime` `failed`. `reason` says why a step is needed or why it failed. |
| `provision` | The end of a successful `yal provision`: `environment` and `stamp`, the stamp's state as `yal status` reports it. |

Later commands add kinds of their own; a reader ignores kinds it does not know. Text lines that
would read as records, such as a command line echoed in an error message, are written with a
leading space so that they stay text.

## Reading status

- A reader keeps every key it receives, including keys it does not know.
- A later value replaces an earlier one.
- `reason` qualifies the state it arrives with: a status record without `reason` clears the one
  before it.
- A status stream describes one Environment, named by its `environment` key. A reader that follows
  several Environments keeps one view per stream.

## Errors and the exit status

Error codes have the form `area/slug` and come from one registry. `docs/error-codes.md` is
generated from it. A command exits non-zero exactly when it emitted an error record.

## Status keys

| Key | Values |
|---|---|
| `environment` | The Environment's name. |
| `state` | `not-installed`, `stopped` (installed, no Session), `running`, or `unknown` (no Session, and there is a Prefix but the configuration that names the App profile cannot be read). |
| `installed` | `yes` when the application's entry point is in the Prefix, `no`, or `unknown` when there is a Prefix but the configuration cannot be read. |
| `session` | `stopped` or `running`. |
| `stamp` | How the Environment was last provisioned: `fresh` (this yal build made it ready the first time), `refreshed` (this build applied steps to an Environment that had been ready), `current` (this build found nothing to do in an Environment another build or Runtime had made ready), `foreign` (another build or another Runtime provisioned it last), or `unknown` (no stamp, an unreadable one, or the selected Runtime cannot be told). |
| `application.profile` | The App profile the Environment uses, such as `stand-in`; empty when the configuration cannot be read. |
| `application.version` | The installed application's version, read as its App profile says; empty when it is not installed or its version cannot be read. |
| `runtime.id` | The selected Runtime: a Managed runtime's identifier, `system`, or the path the user gave. |
| `runtime.source` | `managed`, `system` or `path`. |
| `runtime.state` | `ready` (present and answering with its version), `missing`, `broken` (present but not answering) or `unknown` (the selection cannot be read). |
| `runtime.version` | The Wine version it answers with, such as `11.21`; empty unless `ready`. |

Every status record carries every key, empty when there is no value, so a merging reader never
keeps a value that is no longer true.

## Progress steps

| Step | Units |
|---|---|
| `download` | Bytes of the file received: for a Runtime, counting what an earlier attempt kept; an application's installer always starts again from its beginning. |
| `verify` | Bytes checked against the SHA-256. |
| `unpack` | Bytes of files written. |
| `wait` | No numbers: another install of the Runtime or Provisioning of the Environment is under way, or programs an interrupted run left still run in the Prefix, and this one waits. |
| `prefix` | No numbers: the Prefix is being created. |
| `install` | No numbers: the application's installer runs. |
