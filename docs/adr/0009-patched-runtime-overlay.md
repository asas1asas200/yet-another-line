# yal patches the pinned Runtime until Wine implements what LINE's calls need

LINE.exe serves named pipes for its helper processes, LineUpdater.exe and its plug-ins (the call
plug-in LineCall.exe), and authenticates each client with
`NtQueryInformationProcess(process, ProcessImageFileMapping, &file, sizeof(HANDLE), NULL)`: is this
process's image this file? Wine does not implement the class (11.21, and master as of 2026-12): the
query fails, LINE turns the client away, and a call never starts; the updater never connects
(ticket 40). A patch that implements the class is offered upstream, with conformance tests. Until a
build of the pinned Runtime's source (ADR 0005, Kron4ek's builds) carries it, yal carries it.

The Managed runtime is therefore the pinned archive plus an **overlay**: the few files yal builds
from the same Wine release's source with the patches kept in the repository, today `ntdll.so` alone.
yal downloads and checks the archive as before, unpacks it, then puts the overlay's files in place of
the archive's, each checked against the SHA-256 the manifest pins, before it calls the Runtime
ready. The overlay is built by a script in a container with the C library of the oldest supported
distribution, so that it runs wherever the archive does; the AppImage carries it, both variants. A
patched Runtime has an id of its own (the archive's with a `yal` suffix and number), so Runtime
updates and rollback (ticket 29) treat it as a Runtime of its own, and an Environment on the plain
archive moves to it by an update.

Wine is under the LGPL: yal distributes a modified Wine library, so the repository carries the
patches and the script that builds the overlay, About names the patched component and where its
source is (Wine's release, the patches, the script), and the build refuses an overlay whose patches
or source it cannot name (D212 is adjusted to allow exactly this).

The Stand-in authenticates its own helper the way LINE does, so the Bench tests fail on a Runtime
without the overlay and pass with it.

The overlay ends when a Kron4ek build of the pinned line carries the change: the pin moves to that
build and the patches leave the repository.

Rejected: building all of Wine (hours per Runtime update, and yal would own a whole toolchain);
waiting for upstream (no calls until then); changing anything inside LINE's processes (ADR 0002).
