# Runtimes

A Runtime is the Wine build applications run on. yal installs its own, the Managed runtime, so
that a distribution's Wine update cannot break LINE overnight (ADR 0005). The System runtime (the
`wine` on the search path) or a Wine at a path of your own can be selected instead.

## Commands

```bash
yal runtime update
```

Downloads the recommended Runtime with progress, verifies it and installs it, unless it is
installed already and answers `wine --version`. A Runtime that is installed but no longer answers,
because a file of it was removed for example, is installed again. An interrupted download
continues where it stopped the next time. While another install runs, `update` reports a `wait`
step and waits for it.

```bash
yal runtime list
```

Lists the installed Managed runtimes, the recommended one, the System runtime when there is one
and the selected one, each with its source and its Wine version as it answers now. When the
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
`runtime.version` (see `docs/records.md`). `yal status --watch` asks a Wine for its version once
while its loader stays the same file, and asks again five seconds after a failed answer.

## The manifest

`crates/yal/src/runtime/manifest.toml` is built into yal. It names each Runtime yal can install
and the one it recommends:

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
3. Run `scripts/fetch-test-assets`, then `scripts/check`: the pinned-Runtime test installs the new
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
| `<data>/runtimes/.partial-<id>-<pid>/` | A Runtime being unpacked. It is renamed to `<id>` only when complete; when an older `<id>` is there, the two change places in one step and the old one is then removed. One left by an interrupted install is removed by the next `update`. |
| `<data>/runtimes/.lock` | Held while an install runs; a second install waits. |
| `<cache>/downloads/` | Archives being downloaded (`.part`) or downloaded but not yet unpacked. An archive is removed once its Runtime is installed. |

`<data>` and `<cache>` are yal's XDG data and cache directories, or `data` and `cache` under
`YAL_ROOT`.

## Downloads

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
