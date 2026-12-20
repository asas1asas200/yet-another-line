# ya-line updates itself from the release page, by a signed release file, when the user asks

ya-line ships as an AppImage, a single file a user downloads and keeps where they like; nothing on
the Host updates it. LINE breaks under Wine after its own updates (`docs/compatibility.md`), and
the fix is often a newer ya-line: a user who never hears of it stays broken. So ya-line looks for a
newer release of itself and replaces its own AppImage, and from the first release on, every
release must be one an earlier copy can find, trust and put in place.

**Where it looks.** The project's release page on GitHub. The address the page keeps for the
latest release names the newest release not marked a pre-release, so a release candidate, published
as a pre-release, is never offered, and nothing else decides what is offered: publishing a release
is offering it. ya-line asks that address for one small file, not GitHub's API, which allows a
client without an account sixty requests an hour from one network address, shared by everyone
behind it.

**What it trusts.** A release file, signed with an Ed25519 key whose private half is kept off the
repository; every build carries the public halves (`release-keys.txt`). HTTPS already keeps others
from changing the file on its way; the signature keeps a release that the project did not sign
from being offered, as when the account that publishes releases is taken over. The file names the
version, and each AppImage's size and SHA-256; ya-line offers only a version newer than its own, by
Semantic Versioning's order, so an earlier release signed with the same key cannot be offered again
in place of a newer one.

**When it replaces.** Only when the user asks, and only the AppImage it runs from, in a folder the
user can write. The new file is downloaded beside it, checked, run once (`--version`), and put in
place with one rename, keeping the one it replaces beside it. What runs keeps running (ADR 0003); a
Supervisor of the earlier version is restarted when the user agrees, without ending the
application.

**What this fixes for good.** From the first release on, these are the contract between every copy
in use and every later release, and change only by additions: the release page's address; the
release's file names; the release file's format (a later format is a file of another name); the
release keys (a new key is added beside the old, and releases are signed with both, while copies
that trust only the old one are in use); `--version`'s answer, by which an earlier copy checks a
later one; and the settings, data folder and Prefix an earlier copy leaves, which every later one
reads.

Rejected:

- **GitHub's API** for the latest release: the limit above, and JSON of GitHub's that ya-line would
  read for good.
- **Tauri's updater plugin**: it updates from the window, where ADR 0001 keeps no logic, and it
  neither checks the new file by running it nor keeps the one it replaces.
- **AppImageUpdate and zsync** (delta downloads): another tool's format and update information,
  embedded in the image and read by programs other than ya-line; the AppImages are small enough to
  download whole.
- **Replacing without asking**: a user who keeps an AppImage of a version they trust decides when it
  changes.
- **A newer ya-line named in the Compatibility list**, as before this decision: a second place to
  say what the release page says, which a release could forget to change.

Amended on 2026-12-20, before the first release: a release file is signed with two keys, an Ed25519
key and an ML-DSA-65 key (FIPS 204), and believed only with a valid signature of each. A release
signed now is read for as long as copies of it are in use, years ahead: NIST deprecates Ed25519
after 2030 and disallows it after 2035 (NIST IR 8547), for fear of a quantum computer that breaks
it, which ML-DSA is not known to fall to; and ML-DSA's implementations are young, where Ed25519's
are not. Both required, a forger must break both. Each signature line names its algorithm, and one a
copy does not know is passed over, so that a later algorithm can be added as a key is: beside the
old, while copies that need the old are in use. Rejected: ML-DSA alone (a flaw in a young
implementation would be all a forger needs), either one of the two (the weaker would decide), and
SLH-DSA (FIPS 205), whose footing, hash functions alone, is the most conservative, but whose
signatures take 8 to 50 kilobytes against ML-DSA-65's 3.3, and whose signing is far slower; should
ML-DSA's footing give way, an SLH-DSA key can be added beside the others, as above.
