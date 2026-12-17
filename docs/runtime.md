# Runtimes

A Runtime is the Wine build applications run on. yal installs its own, the Managed runtime, so
that a distribution's Wine update cannot break LINE overnight (ADR 0005). The System runtime (the
`wine` on the search path) or a Wine at a path of your own can be selected instead.

## Updates and Rollback

The Compatibility list in use (`docs/compatibility.md`), the built-in one or a newer one fetched
from the project, says which Managed runtime the project recommends today. The Runtime
applications run on moves to it only when the user agrees (ticket 29): the setting's `recommended`
stands for the **Current runtime**, the one yal installed as recommended last, and a list that
recommends another one offers it as an update, with its size, and downloads nothing until it is
taken. The **Previous runtime**, the one the last update or Rollback moved away from, stays
installed, so that going back needs no download. Runtimes other than these two are removed after
an update, but never the one it installed, the one the settings select, or one a Session that runs
now was started on (with a Supervisor or without one); nothing is removed while a Provisioning runs,
or when the settings cannot be read. What is not removed goes at a later update. Every change to
the record of what is kept is made holding the install lock and reading the record again first, so
that an update, a Rollback and a start never undo one another's.

Before any Runtime was installed as recommended, the recommended one is the list's; one installed
by a yal from before the Runtimes were kept counts as the Current one. A Current runtime that is
gone is installed again when a list still names it, and replaced by the recommended one otherwise.

```bash
yal runtime update
```

Downloads the Runtime the list in use recommends with progress, verifies it and installs it,
unless it is installed already and answers `wine --version`, and makes it the Current runtime,
keeping the one it moves away from as the Previous one. A Session may run meanwhile: the new
Runtime is a directory of its own, and it takes effect at the next start; a Session runs on the
Runtime the start's Provisioning made the Environment ready with, as its stamp names it, until it
ends. A selection of a Managed
runtime by identifier becomes `recommended` again; the System runtime or a Wine at a path stays
selected. A Runtime that is installed but no longer answers, because a file of it was removed for
example, is installed again. An interrupted download continues where it stopped the next time.
While another install runs, `update` reports a `wait` step and waits for it.

```bash
yal runtime rollback
```

Makes the Previous runtime the Current one again, and the Current one the Previous, from the next
start; another selection becomes `recommended`. It is refused when no Runtime was kept from before
an update (`runtime/no-previous`), and when the Previous one no longer answers
(`runtime/not-found`, `runtime/not-runnable`). The list's recommendation is then offered as an
update again, which, as that Runtime is still kept, downloads nothing.

At the next start on another Wine, Provisioning brings the Prefix up to it, as Wine would by
itself in the first program it ran there, but before the other steps are checked again, and with
an empty home, so that Wine does not link the Prefix's personal folders to the Host's
(`docs/provisioning.md`, `docs/folders.md`).

```bash
yal runtime list
```

Lists the installed Managed runtimes, the recommended one, the System runtime when there is one
and the selected one, each with its source and its Wine version as it answers now, and a Managed
runtime with what yal keeps it as (`current`, `previous`) and the space it takes. When the
configuration file cannot be read, the list still appears, with `selected=unknown`.

```bash
yal runtime use system
```

Selects a Runtime: `recommended` (the default), `system`, the identifier of an installed Managed
runtime, or the absolute path of a Wine (its `wine`, or the directory that holds `bin/wine`).
yal refuses a Runtime that is not there (`runtime/not-found`) or does not answer
`wine --version` within ten seconds (`runtime/not-runnable`). The choice is the
`runtime.selected` setting; `yal config set runtime.selected ...` follows the same rules. A value
written into the file by hand that is none of these forms is ignored, and the default applies, as
for every setting. A change takes effect at the next start.

`yal status` reports the selected Runtime in `runtime.id`, `runtime.source`, `runtime.state` and
`runtime.version`, the update the list offers in `runtime.update`, `runtime.update.version` and
`runtime.update.size`, and the Previous runtime in `runtime.previous` (see `docs/records.md`).
Doctor's `environment/runtime-known` says when the selected Runtime is one the list does not know
(the System runtime, a Wine at a path, or a Managed runtime it does not name): the application's
version cannot be judged on it. `yal status --watch` asks a Wine for its version once
while its loader stays the same file, and asks again five seconds after a failed answer.

## The manifest

`crates/yal/src/runtime/manifest.toml` is built into yal. It names each Runtime yal can install
and the one it recommends, while the list in use is the built-in one; a newer list fetched from the
project names its own, with the same fields, and yal goes by it:

| Field | Meaning |
|---|---|
| `schema` | The format's version, `1`. |
| `recommended` | The identifier of the Runtime `recommended` stands for. |
| `runtime.id` | The identifier: lowercase letters, digits, dots and dashes. It is also the directory's name once installed. |
| `runtime.wine` | The Wine version the build carries. |
| `runtime.url` | Where the archive is downloaded from. HTTPS only. |
| `runtime.sha256` | The archive's SHA-256. Nothing is unpacked before it matches. |
| `runtime.size` | The archive's size in bytes, required: it drives progress, and a server that sends more is cut off. |
| `runtime.unpacked` | The total size of the unpacked files, for progress. |
| `runtime.root` | The one directory at the top of the archive; what is under it becomes the Runtime. |
| `runtime.overlay_source` | For a Runtime yal patches (below): the Wine release's source its overlay is built from. HTTPS only. |
| `runtime.overlay_source_sha256` | That source's SHA-256. |
| `[[runtime.overlay]]` | Each file of the overlay: its `path` inside the Runtime, its `sha256` and its `size`. A path that is absolute, empty or climbs with `..` is refused, as is a file named twice. |

The overlay's fields are the built-in manifest's alone (or those of the file `YAL_RUNTIME_MANIFEST`
names): a list fetched from the project cannot name an overlay, as only an AppImage built with that
overlay carries its files. A Runtime such a list names with the identifier, address and checksum of
one the built-in manifest patches gets that one's overlay.

### The first pin: `kron4ek-11.21-wow64`

Kron4ek's build of upstream Wine 11.21, flavour `amd64-wow64`, from the Kron4ek/Wine-Builds
releases on GitHub. It was chosen because:

- it is 64-bit with the new WoW64 mode, so 32-bit Windows programs such as LINE's installer run
  without any 32-bit library on the Host;
- it is plain upstream Wine without patches, the same version `docs/research/wine11-integration.md`
  examined, so that document's findings hold for it;
- it is built to run on glibc 2.27 and later, older than the oldest Host yal supports (glibc 2.35);
- it is one archive of about 98 MB that runs from any directory, with no installer.

It starts a Windows program in both Bench kinds (`crates/yal/tests/runtime_pinned.rs`). The other
options considered are in section 1.5 of the research document.

### Moving the pin

1. Choose the build and download its archive. Note its SHA-256, its size and the total size of
   its files (`tar -tvJf ARCHIVE | awk '{s+=$3} END {print s}'`).
2. Add a `[[runtime]]` entry for it and point `recommended` at it. Keep the old entry while
   Environments may still use it.
3. Keep Wine's licence texts of the new version in `packaging/appimage/licences/runtime/` and
   its version in `wine-version` there, which the full AppImage's build checks.
4. Run `scripts/fetch-test-assets`, then `scripts/check`: the pinned-Runtime test installs the new
   pin from a Bench's local server and starts a Windows program with it in both Bench kinds.

To try a manifest before building it in, point `YAL_RUNTIME_MANIFEST` at a file in the same
format. Tests use the same variable.

The Compatibility list (`docs/compatibility.md`) names the same Runtimes with the same fields, and
the same recommended one; a unit test keeps the built-in list and the manifest in step, so a moved
pin is moved in `compatibility/list.json` too.

## Where things live

| Location | What |
|---|---|
| `<data>/runtimes/<id>/` | A Managed runtime. Its `yal-runtime.toml` records the identifier, the Wine version it answered with when installed, and the archive's checksum and address. A directory without that file is not a Runtime. |
| `<data>/runtimes/<id>/yal-runtime.files` | What the Runtime holds, file by file, as yal installed it, or as LINE's step signed it since: every folder, every link with where it leads, every file with its mode, size and SHA-256. Repair compares the Runtime with it, and installs the Runtime again when anything differs (`docs/reset.md`); a Runtime an older yal installed has none, and Repair installs it again to have one. |
| `<data>/runtimes/.partial-<id>-<pid>/` | A Runtime being unpacked. It is renamed to `<id>` only when complete; when an older `<id>` is there, the two change places in one step and the old one is then removed. One left by an interrupted install is removed by the next `update`. |
| `<data>/runtimes/.lock` | Held while an install runs, and while an update removes the Runtimes no longer kept; a second install waits. |
| `<data>/runtimes/.kept.toml` | The Current runtime (`current`) and the Previous one (`previous`), by identifier. A temporary `.kept.toml.<pid>` left by a write cut short is removed by the next install. |
| `<cache>/downloads/` | Archives being downloaded (`.part`) or downloaded but not yet unpacked. An archive is removed once its Runtime is installed. |

`<data>` and `<cache>` are yal's XDG data and cache directories, or `data` and `cache` under
`YAL_ROOT`.

## Downloads

The full AppImage (`docs/appimage.md`) carries the recommended Runtime's archive in
`usr/share/yal/runtimes/`, under the file name of its address. A `yal` that runs from that image,
installing a Managed runtime whose archive the image carries by that name, checks it against the
SHA-256 the Runtimes' list names, with the same progress as a download kept from before, and
unpacks it from there into the data folder, as it would a download: nothing is downloaded, and the
image keeps its archive. One that is not the archive named, or cannot be read, is no use, which a
`carried` record says with the reason before the Runtime is downloaded (`docs/records.md`). A later Runtime, by an update or a list that recommends another, is downloaded as by
the other variant.

- Addresses in the manifest are HTTPS, and a redirect to plain HTTP is refused.
- Certificates are checked against the Host's certificate authorities (`SSL_CERT_FILE` is
  honoured), or against a bundled copy of Mozilla's list when the Host has none.
- `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` (and their lowercase forms) are
  honoured; loopback addresses never go through a proxy. A `NO_PROXY` entry is a host name or a
  domain, or `*`. The proxy must be an HTTP proxy: a `socks` address is refused with
  `runtime/download-failed` rather than bypassed.
- `YAL_DOWNLOAD_MIRROR` sends every download to a mirror: `https://HOST/PATH` is fetched from
  `MIRROR/HOST/PATH`. The checksum is verified all the same. A mirror is an `https://` address, or
  an `http://` address on this machine (loopback); Benches set it to their local server.
- An address whose host is under `.invalid`, which no network resolves (RFC 6761), such as the
  Stand-in's installer's, is fetched from a mirror only: without one, the download fails at once,
  and no resolver is asked for the name.
- A download that cannot be written to the cache directory fails with `download/cache-failed`,
  one that fails on the way with `runtime/download-failed`.

## Unpacking

Every entry of the archive must lie under its top directory. yal refuses the whole archive
(`runtime/unsafe-archive`) and installs nothing when an entry:

- has an absolute path or climbs with `..`;
- lies outside the top directory;
- is anything but a directory, a regular file or a symbolic link (hard links, devices and pipes);
- is a symbolic link to an absolute path or out of the Runtime;
- is a symbolic link whose target runs through another link of the archive (`t/dot -> .` and
  `t/esc -> dot/dot/../..` would lead out while reading as staying in);
- shares its path with a symbolic link, or lies below one.

Links are made after every file is written, so no file is written through a link from the
archive. Then the kernel resolves every link beneath the Runtime's directory (`openat2` with
`RESOLVE_BENEATH`), and one that leads out is refused whatever the checks above concluded.
Files keep only their permission bits: set-user-ID, set-group-ID and sticky bits are dropped.

## What is not bundled

The Host libraries Wine itself loads (graphics, fonts, sound) come from the Host; yal does not
bundle them.
