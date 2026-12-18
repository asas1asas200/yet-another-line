# The Compatibility list

The Compatibility list is data the project publishes that says which versions of an application
work with which Runtimes, which Runtime ya-line recommends, and which ya-line is the newest. LINE
updates itself whenever it starts, and has stopped working on a Wine version within a day of a
release; the list is how ya-line tells a user, after such an update, whether the version they now
run is known to work, and what to do when it is not. The code is
`crates/ya-line/src/compatibility/`.

## The list

The list's source is `compatibility/list.json` at the top of the repository, the one file that
holds it. ya-line carries it, built in, and the project publishes it at the address ya-line builds
are given (below). It is JSON, described by the published schema `compatibility/schema.json` (JSON
Schema, draft 07):

| Field | Meaning |
|---|---|
| `schema` | The format's version, `1`. A ya-line reads only lists of a schema it understands; a change that an older ya-line could not read takes a new schema, published at an address of its own. |
| `published` | When the list was published, `YYYY-MM-DDTHH:MM:SSZ` in UTC. Of two lists, the one published later is the newer; a list's age counts from it. |
| `recommended` | The identifier of the Runtime ya-line recommends, one of `runtimes`. |
| `runtimes` | The Runtimes the list knows, each as the Runtime manifest names one (`docs/runtime.md`): `id`, `wine`, `url` (HTTPS), `sha256`, `size`, `unpacked` (optional), `root`, and `patched` (optional, `false` unless set), whether ya-line patches it (ADR 0009): a ya-line that does not carry its overlay does not install it. The list names no overlay itself: a patched Runtime takes the overlay of the manifest built into ya-line for its identifier and archive checksum (`docs/runtime.md`). |
| `applications` | By App profile identifier (`line`, `stand-in`), the versions of that application the list knows, each an object of: |
| `applications.*[].version` | The version exactly as the App profile reads it from the registry. |
| `applications.*[].status` | By Runtime identifier, `works`, `broken` or `untested`. A Runtime not named here is untested with this version. |
| `applications.*[].advisory` | Optional: what a user of the version does while it is broken: `update-ya-line` (a newer ya-line works with it), `switch-runtime` (the recommended Runtime works with it), or `wait` (nothing works with it yet). |
| `ya-line` | Optional: the newest ya-line, `version` (`MAJOR.MINOR.PATCH`) and `download`, the HTTPS page a user downloads it from. |

ya-line reads a list as the schema says, and refuses what the schema cannot say: a Runtime listed
twice; a recommended Runtime, or a version's status for a Runtime, that the list does not list; a
version of one application named twice; and a publication time that is no date, such as the 30th
of February. It reads fields the schema does not name and ignores them, so that a later list of
the same schema can add fields without leaving older ya-line builds behind; the schema itself names
every field, so that the source cannot carry a misspelt one.

`scripts/check` holds the source to the schema: `launcher/tests/unit/compatibility.test.ts`
validates `compatibility/list.json` against `compatibility/schema.json` with a JSON Schema
validator (Ajv), and checks the schema against the shared vectors
`crates/ya-line/tests/vectors/compatibility.json`, lists that the schema and ya-line each accept or
refuse; ya-line's reader is held to the same vectors by its unit tests
(`crates/ya-line/src/compatibility/tests.rs`), which also check that the built-in list reads, that
its Runtimes are the manifest's, and that it names no ya-line newer than the build that carries it.

### What a version's status means

The status of the installed version is the list's entry for that version and the selected
Runtime: `works`, `broken`, or `untested`. A version the list does not name, an application it has
no entry for, and a Runtime it does not know, such as the System runtime or a Wine at a path of
the user's, are all untested: the project has not tried them. The advisory comes only with a
broken version.

### Publishing a list

1. Edit `compatibility/list.json`: add or change the versions, and set `published` to the time of
   publication, later than the list it replaces.
2. Run `scripts/check`, which validates it against the schema.
3. Publish the file at the address the builds were given. ya-line takes it at its next fetch: within
   a day while the application runs, or when the user asks.

A list whose `published` is not later than the one a ya-line uses is ignored by that ya-line, so a
list is published with a new time even when only one entry changed.

## Which list ya-line uses

ya-line uses the newest list it has: the fetched copy, kept in ya-line's cache directory
(`<cache>/compatibility/list-1.json`, named by its schema, as a Supervisor of an older ya-line may
run beside a newer one), while it was published later than the built-in one, and the built-in one
otherwise, as after an update of ya-line that carries a newer list. A kept copy that no longer reads
as the schema says is passed over.

`ya-line compatibility` reports the list in use, in a `compatibility` record (`docs/records.md`):
where it came from (`source`, `built-in` or `fetched`), when it was published and its age in whole
days, the address this build fetches from, whether it fetches (`fetch`: `on`, `off`, `unavailable`
for a build without an address, `unknown` when the setting cannot be read), the last attempt to
fetch it (`checked`, `outcome`, `reason`), and the newest ya-line it names (`newest`, `newer`,
`download`).

## Fetching

```bash
ya-line compatibility fetch
```

The fetch is one HTTPS GET of the address the build was given:

- **When.** When the user asks, by this command or the Launcher window's Check now; and at most
  once a day from the Supervisor, which looks as it starts and every hour after whether a day has
  passed since the last attempt began. An attempt is noted as it begins
  (`<cache>/compatibility/fetch-1.toml`), so one cut short counts for the day too. Nothing else
  fetches: not `ya-line status`, not Doctor, not the Launcher window by itself.
- **What it sends.** No cookie (ya-line keeps none), no query, no conditional request (whose tag a
  server could make unique to a user), and the client name `ya-line`, the same for every copy and
  version of ya-line. The request carries the headers `Host`, `User-Agent: ya-line` and `Accept:
  */*`, and nothing else; through an HTTPS proxy, the request for the tunnel names the client
  `ya-line` too. It follows no redirect: a server that redirects fails the fetch, so the request
  goes to the address and nowhere else. A mirror (`YA_LINE_DOWNLOAD_MIRROR`, `docs/runtime.md`) is
  used only when it is on this machine, as for installers: what the list says decides which Runtime
  ya-line offers to install.
- **What it takes.** A list of at most 1 MiB, within 30 seconds. It becomes the one in use when it
  reads as the schema says and was published later than the list in use (`outcome=updated`).
  Otherwise it is ignored, and the reason is noted with the attempt and reported: a list that is
  not newer (`not-newer`), one that does not read as the schema this ya-line understands says, or is
  dated more than a day ahead of this computer's clock, which would keep it the newest for good
  (`unusable`). A fetch that receives no list fails (`failed`, and the command fails with
  `compatibility/fetch-failed`); its reason names the kind of failure only, never a proxy's
  address, which can hold credentials. A newer list that cannot be kept in the cache, as on a full
  disk, leaves the list in use (`unkept`, and the command fails with `download/cache-failed`); its
  reason names the kind of error only, never the file.
- **Turning it off.** The setting `compatibility.fetch` (`true` by default) turns every fetch off,
  the user's own included: with it `false`, no request is made at all, and `ya-line compatibility
  fetch` fails with `compatibility/fetch-off`. The Supervisor reads the setting each time it looks,
  so a change takes effect without a restart.

### The address

The address is build-time configuration: `YA_LINE_COMPATIBILITY_URL`, an `https://` address, in the
environment of the build (`crates/ya-line/build.rs`). `scripts/build-appimage` passes it on to the
build of the AppImage and checks that the image reports it (`docs/appimage.md`). A release build
given no address, or an empty one, never fetches: `ya-line compatibility` says `fetch=unavailable`,
`ya-line compatibility fetch` fails with `compatibility/no-address`, and the Supervisor makes no
request.

A development build (Cargo's `debug` profile) given none fetches from
`https://compatibility.ya-line.invalid/compatibility-1.json`: a host under `.invalid`, which no
network resolves, so that only a mirror on the same machine answers it, as a Bench's local server
does for the tests. Without one, its fetch fails at once and asks no resolver for the name
(`docs/runtime.md`). The tests of a build without an address run on the static release build
(`crates/ya-line/tests/compatibility.rs`, run by `scripts/check --whole`).

## The application's version

The installed application's version is read as its App profile says (`docs/app-profile.md`), at
every Session's start, and at its end when the Supervisor sees it end. A Supervisor reads it from
the Prefix's registry files as it starts, as the last Session left them; once a start's first main
window shows, or at once for a Session it adopts, it reads it again through the wine server, with
Wine's own `reg query` (from outside the application's processes, ADR 0002, and marked as ya-line's
own, so that it is no member of the Session): an application that updates itself as it starts, as
LINE does, changes the value in the wine server first, and the files show the change only when the
server writes them out. The start is answered once that read is done, so that the start's status,
and the status after it, tell the version the Session runs. As the Session ends, when the wine
server has written the registry out, the Supervisor reads the files again.

Each change is a session log event, `event=version`, with `read` (`start` or `end`), the new
`version`, the `previous` one, and what the list in use says of the new one (`compatibility`,
`advisory`). The status the Supervisor publishes carries the version it read last; without a
Supervisor, `ya-line status` reads the registry files. A version the application writes later in a
Session, as an updater might once its window shows, shows at the Session's end; a Supervisor that
is killed, as at a logout, reads no end, and the next start reads the version anew.

`ya-line status` reports what the list in use says of the installed version with the selected
Runtime (`application.compatibility`: `works`, `broken`, `untested`, `unknown` when the version
cannot be read, empty when nothing is installed), the advisory while it is broken
(`application.advisory`), the newest ya-line the list names (`ya-line.newest`), and whether it is
newer than the `ya-line` that reports the status (`ya-line.newer`): the Supervisor may be of another
version. Doctor reports the same (`environment/compatibility`): while a Session runs, of the version
its Supervisor reports, and of the version in the registry files otherwise; and the list in use with
its age (`environment/compatibility-list`, `docs/doctor.md`).

## In the Launcher window

The status summary shows the installed version's status (Works, Does not work, Untested, or
Unknown, never a guess); a version known not to work brings a warning with the list's advice; a
newer ya-line named by the list brings a notice with a button that opens its download page in the
web browser, through `ya-line compatibility open-download-page` and the Host's opener (`xdg-open`).
Nothing is downloaded: the user downloads from the page. The General settings hold the switch for
the fetch, the date of the list in use, and Check now (`docs/launcher.md`).
