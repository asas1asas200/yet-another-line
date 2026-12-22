# Updates of ya-line

ya-line looks on the project's release page for a newer release of itself, says so in the Launcher
window, and, when the user asks, replaces the AppImage it runs from with the new release's AppImage
of the same kind. Nothing is replaced unless the user asks, and what runs keeps running: the new
version runs from the next start. ADR 0010 says why it works so. The code is
`crates/ya-line/src/update/`.

## Releases

A release is a release on the project's GitHub release page, tagged `vMAJOR.MINOR.PATCH`. It holds
the two AppImages under names without the version, so that a file the user keeps under its name
still names what it is after an update, and so that the page's address for the latest release
always downloads the newest:

| File | What |
|---|---|
| `ya-line-x86_64.AppImage` | The plain AppImage, which downloads the Runtime as it installs. |
| `ya-line-full-x86_64.AppImage` | The full AppImage, which carries the Runtime. |
| `ya-line-release.txt` | The release file: the version and each AppImage's size and SHA-256, signed (below). |
| `ya-line-sources.tar` | The source of every component the AppImages carry, the LGPL's ones among them (`docs/appimage.md`). |
| `SHA256SUMS` | The SHA-256 of each file, for a person who checks a download by hand. |

A release candidate, tagged `vMAJOR.MINOR.PATCH-rc.N`, is marked a pre-release on the page. ya-line
never offers one: the page's address for the latest release names the newest release that is not a
pre-release, and a release file that names a pre-release is not kept (below). A person who tests a
release candidate downloads it from its page; once the release follows, ya-line offers it, as it is
newer than any of its candidates. Versions are ordered as Semantic Versioning 2.0.0 orders them.

## The release file

```text
ya-line release 1
version 1.0.1
asset ya-line-x86_64.AppImage 83278328 9f2c…
asset ya-line-full-x86_64.AppImage 312345678 ab12…
signature ed25519 3f9a…
signature ml-dsa-65 c0de…
```

The first line names the format. Each line after it is a key, one space and its value. `version` is
the release's version; each `asset` line names a file of the release, its size in bytes and its
SHA-256 in lowercase hexadecimal. A key ya-line does not know is passed over, so that a later
release can say more and still be read by every copy in use; a change that copies in use could not
read takes a new format, in a file of its own name.

The `signature` lines come last, each the name of an algorithm and a signature, in hexadecimal, of
every byte before the first of them. ya-line believes nothing in the file until it carries, for each
of the two algorithms it requires, the signature of a key it trusts: Ed25519, and ML-DSA-65 (FIPS
204, with an empty context, as OpenSSL signs). The keys are the project's release keys,
`crates/ya-line/src/update/release-keys.txt`, which every build carries, each named with its
algorithm. One forging a release must break both: Ed25519 holds against every computer known, and
ML-DSA-65 against a quantum computer that could one day break Ed25519 (NIST IR 8547 deprecates
Ed25519 after 2030), and either holds if the other's implementation fails. A signature of an
algorithm a copy does not know is passed over, so that a later release can add one. More than one
signature of an algorithm lets a release be signed with a key and its successor while copies that
trust either are in use. A key whose private half is lost signs nothing more: copies that trust only
that key can no longer be updated by themselves, and their users download the next release by hand.
The private keys are kept off the repository, with a copy kept offline.

ring verifies the Ed25519 signatures, as it does for TLS. RustCrypto's `ml-dsa` crate verifies the
ML-DSA-65 ones: written in Rust alone, as the static build needs, and, with the crates it brings,
from the RustCrypto project, as ya-line's `der`, `sha2` and `rsa` are. RustSec lists one advisory of
it, a timing difference in signing (RUSTSEC-2025-0144); GitHub's advisories add two in verifying,
one that accepted a signature with a repeated hint index (CVE-2026-24850) and one that refused some
valid signatures (GHSA-h37v-hp6w-2pp8). All three were fixed in its release candidates, before
0.1.0. Its README says it has never been independently audited. Its tests check it against OpenSSL's
ML-DSA: from a seed it makes the key OpenSSL makes from that seed, and it believes a signature
OpenSSL made; OpenSSL believed the signatures it made with the release keys (2026-12-20). The
Ed25519 signature it is required beside stands should it fail. `fips204`, the other crate in Rust
alone, had an advisory in verifying on 2026-12-15 (RUSTSEC-2026-0682, a possible 32-bit overflow,
with no input known to cause it), and AWS-LC, through `aws-lc-rs`, would bring a second
cryptographic library, in C, into the static build beside ring.

For its tests, every build, a release's too, also trusts the test keys, one of each algorithm, whose
private halves the tests hold (`crates/ya-line/src/update/test-keys.txt`,
`crates/ya-line/tests/common/update.rs`), and only for a release file that a mirror on this machine
serves (`YA_LINE_DOWNLOAD_MIRROR`), as the Bench's local server and `scripts/check-appimage-update`
do: one who can name such a mirror to ya-line runs programs as the user already.

## Looking for a newer release

A look is one HTTPS GET of `RELEASES/latest/download/ya-line-release.txt`, where `RELEASES` is the
release page the build names (`YA_LINE_RELEASES_URL` at build time, such as
`https://github.com/OWNER/REPO/releases`). It follows the page's redirects to where the file is
stored, HTTPS to HTTPS only. The request carries nothing that tells one user from another: no
cookie, no query, and a client name, `ya-line`, that is the same for every copy and version. A
development build looks on a release page under `.invalid`, which only a mirror on this machine
answers; a release build given no release page never looks.

ya-line looks

- once a day, from the Supervisor, as it starts and every hour after when the last attempt began a
  day ago or more;
- each time the Launcher window opens while no Session runs (`ya-line update check --opening`);
- when the user asks: Check now in the General settings, or `ya-line update check`.

The first two only while `update.check` is on, the default; a look the user asks for is made
whatever it says. A release file that is no release file of this format, that no trusted key
signed, or that names a pre-release, is not kept, and the attempt notes why; one that is believed is
kept in the cache (`update/release-1.txt`), and every attempt is noted (`update/check-1.toml`), as
it begins and as it ends. The session log says whether the Supervisor looks, as it starts
(`event=update check=on|off|unavailable`), and what each look of its came to (`event=update
outcome=received|unusable|failed|unkept reason=...`).

`ya-line status` reports the version of the release the last look found (`ya-line.newest`) and
whether it is newer than the `ya-line` that reports the status (`ya-line.newer`): the Supervisor may
be of another version. `ya-line update` reports where and whether ya-line looks, the last attempt,
the newest release with its page, and what an update would download and replace here.

## Updating

`ya-line update install`, which the Launcher window's Update button runs:

1. Takes the AppImage it runs from, as the image's runtime names it (`APPIMAGE`), with the image
   mounted where this program lies (`APPDIR`). Run from anything else, it refuses
   (`update/not-an-appimage`); so it does when the AppImage's folder cannot be written
   (`update/unwritable`), as for an AppImage a package or an administrator put in a system folder.
   While another update runs, it reports a `wait` step and waits for it, then finds what that one
   put in place.
2. Looks for the latest release, as above. When it is not newer than this ya-line, it installs
   nothing.
3. Chooses the AppImage to download by `update.variant`: `same` (the default), the kind of the one
   that runs, the full one when its tree carries a Runtime's archive, else the plain one; `plain`;
   or `full`.
4. Downloads it beside the AppImage under a hidden name (`.NAME.update.SUM.part`, `SUM` the first 16
   digits of its SHA-256, then `.NAME.update`), resuming a download of the same file that stopped and
   removing one of any other, and checks its size and SHA-256 against the release file
   (`update/checksum-mismatch`).
5. Runs it once as `--version`, from the clean child environment: it must start on this computer and
   say it is the release's version (`update/probe-failed`). Every version answers `--version` the
   same way, so every later version can be run so by an earlier one.
6. Puts it in the AppImage's place with one rename on the same file system, so that nobody finds
   half a file at the AppImage's path, keeping the AppImage it replaces beside it as
   `.NAME.prev`, until the next update replaces that too.

The menu entry and the entry that starts the application on login name the AppImage's path, which
stays the same. What runs keeps running: the Launcher window from the image it was started from,
and the Supervisor and the application from the copy of ya-line in the data folder (ADR 0003). The
window offers to start the new version at once (`ya-line update relaunch`, which opens the window
from the AppImage as the tray does); a Session that runs keeps running under a Supervisor of the
version before, which the new window offers to restart without ending the application
(`ya-line restart-supervisor`).

To go back, rename `.NAME.prev` to the AppImage's name, or download an earlier release from its
page. A later version reads what an earlier one left: the settings, the data folder and the Prefix,
whose Windows user name never changes.

## Tests

`crates/ya-line/tests/update.rs` makes the looks and the updates at the command seam, against the
Bench's local server, with a program that stands in for an AppImage, and
`launcher/tests/e2e/update.spec.ts` the window's notice and settings, in each language.

`scripts/check-appimage-update OLD.AppImage NEW.AppImage [DISTRIBUTION]` updates a real AppImage to
a newer one, both of the plain variant, as a user's copy updates itself. The older one runs in a
container of a desktop image (`ubuntu-22.04` by default), as in a Fresh-install run, with FUSE and
no network; a server on the container's loopback interface serves the newer image and a release
file of it signed with the test keys, where the older one looks for releases, as a mirror would.
The Host needs Docker, and OpenSSL 3.5 or later, which signs that file. It passes when the older
one finds the newer, installs it, and the newer one is then in its place and answers `--version`
with its version, the older kept beside it as `.NAME.prev`.

## Publishing a release

`scripts/publish-release` publishes a release by hand, before releases are built by Actions, which
will take the same steps with the keys from secrets (`YA_LINE_RELEASE_KEY_PEM`,
`YA_LINE_RELEASE_KEY_ML_DSA_65_PEM`):

1. Once: `scripts/publish-release keygen` makes the release keys it does not find, with OpenSSL,
   their private halves at `~/.config/ya-line-release/release-key.pem` (Ed25519,
   `YA_LINE_RELEASE_KEY`) and `~/.config/ya-line-release/release-key-ml-dsa-65.pem` (ML-DSA-65,
   `YA_LINE_RELEASE_KEY_ML_DSA_65`, which takes OpenSSL 3.5 or later), readable by their owner
   alone, and adds their public halves to `release-keys.txt`, to commit. Keep a copy of the private
   keys offline.
2. Set the workspace version in `Cargo.toml` in a commit of its own, and name the release's
   changes under `## VERSION` in `CHANGELOG.md`. Every Runtime the manifest names must be frozen
   (`crates/ya-line/src/runtime/frozen.txt`, `docs/runtime.md`): the script refuses a release
   otherwise, and prints the lines that freeze the ones that are not.
3. `scripts/publish-release VERSION --check` runs the release check (`docs/checks.md`) with the
   release's addresses: the release page of the repository `gh` names, and the Compatibility list
   on its default branch. Once the whole check passed, it builds the release's AppImages into
   `target/appimage`, and tests those. It warns at its start when the copies of Ubuntu's packages
   they would carry are more than 30 days old; `scripts/build-container --refresh` takes today's.
4. `scripts/publish-release VERSION` takes those AppImages, which must be of the checkout's last
   commit and report those addresses, names them as a release does, signs the release file with
   both keys (`ya-line release-file`), gathers the source of every component they carry into
   `ya-line-sources.tar` (`scripts/build-sources`, `docs/appimage.md`), and makes the draft release
   `vVERSION` with them and `SHA256SUMS`, its notes the changelog's section; `--dry-run` stops
   before the upload. A version with a `-`, such as `1.1.0-rc.1`, is marked a pre-release.
5. `scripts/publish-release VERSION --publish` publishes the draft once the newest release check of
   its commit passed in every part. The files published are the files checked.

## In the Launcher window

While the status says a newer release is out (`ya-line.newer=yes`), a notice names its version,
offers Update with the size of the AppImage it would download, and What's new, which opens the
release's page (`ya-line update open-page`). Where the AppImage cannot be replaced, the notice says
why and offers only the page. An update shows its progress; once it is done, the notice offers to
open the new version. The General settings hold the switch for the looks ya-line makes by itself,
the kind of AppImage an update downloads, and Check now.
