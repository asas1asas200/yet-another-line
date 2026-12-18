# LINE runs on Wine only after the Prefix trusts a self-signed authenticode certificate

LINE's launcher checks two things that a fresh Wine Prefix does not satisfy, and stops before its
login window at either:

1. `%LOCALAPPDATA%\LINE\Data` must exist. LineLauncher does not create it; without it the launcher
   stops with "Launch error detected ... Could not create files in ...\LINE\Data".
2. LINE verifies the Authenticode signature of the Windows system DLLs it loads. Wine's DLLs carry
   no signature, so LINE stops with "Security verification failed ... File: C:\windows\system32\
   CRYPT32.dll ... Reason: NO_SIGNATURE" and offers to restore itself. (Observed with LINE
   26.7.0.4043 on the pinned Runtime, Wine 11.21, in a Bench.)

The maintainer-supplied Provisioning step (ticket 14) makes LINE runnable from outside its
processes (ADR 0002), by three idempotent actions in the Environment:

- It creates the `Data` folder under LINE's local application data.
- It signs the Runtime's Windows PE DLLs with a self-signed code-signing certificate. (All of the
  Runtime's 64-bit `*-windows` DLLs, since LINE is 64-bit; the set LINE actually checks is a subset,
  but signing all of them is cheaper than discovering and tracking the subset across Runtime
  versions.)
- It imports that certificate into the Prefix's Root store, with the Runtime's own `certutil`, so
  that `WinVerifyTrust` finds a chain to a trusted root and the check passes.

ya-line makes the key, the certificate and the signatures itself
(`crates/ya-line/src/line_signing.rs`): the certificate as `openssl req -x509` made it, and each
signature as `osslsigncode sign -h sha256` laid it out, which is what Wine's `WinVerifyTrust` reads
(`dlls/wintrust/softpub.c` hashes the file as it lies, up to the certificate table, which must end
the file). The step ran those two tools until 2026-12-18. Doing it in ya-line took away the only
tools of the Host the step needed: Arch Linux has `osslsigncode` only in the AUR, so there Install
failed at this step after its downloads, and Doctor would have had to look for the tools before it.
A certificate the tools made is kept as it is, and the libraries they signed count as signed.

The one fact that decides the shape of this: **LINE requires only that the signature chains to a
root the Prefix trusts; it does not pin Microsoft's real root.** The certificate we trust is our
own self-signed root, issued by nobody at Microsoft, and LINE accepts DLLs signed by it. So LINE
does not check *who* signed, only *that* a trusted signature is present. The certificate's name is
the maintainer's choice; it is set to `CN=Microsoft Windows, O=Microsoft Corporation`, but an
honest name (for example `ya-line`) would pass just as well, because the name is not what LINE
checks.

This is done only inside the user's own Wine Prefix, on Wine's own files, for software the user is
licensed to run. LINE's files are never touched (ADR 0002): the signatures go on Wine's DLLs, and
the trust goes in the Prefix's certificate store. The certificate is trusted only within that one
Prefix; it signs nothing that leaves the machine, and is never presented to any party outside the
Prefix.

What this is, stated plainly, so the decision is explicit and revisitable: it defeats an
anti-tampering check that LINE put in its own product, and the certificate it mints bears
Microsoft's name although Microsoft did not issue it. The maintainer accepts the consequences:
LINE's terms of use are likely to forbid circumventing such a measure, so a verified account could
be suspended, including the test account and, were this shipped, users' accounts; and a certificate
in Microsoft's name, even one trusted only locally, misrepresents who signed. An honest certificate
name removes the second of these at no cost that is known, and this ADR can be amended to use one.

The rejected ways: using genuine Microsoft DLLs from a Windows installation (they are not
redistributable, and there are many to track per Windows version); modifying LINE's own files to
skip the check (ADR 0002 forbids touching LINE, the terms forbid it, and LINE restores itself when
tampered with); and doing nothing, which leaves LINE unable to start at all.

## Consequences

- The step needs nothing of the Host: ya-line signs by itself, and `certutil` comes with the
  Runtime. The check container keeps `osslsigncode` and `openssl`, to check ya-line's certificate
  and signatures against an implementation apart from ya-line's
  (`crates/ya-line/tests/line_signing.rs`).
- The step re-runs whenever the Runtime changes: a new Runtime brings unsigned DLLs again, so a
  Runtime switch, Repair and Reinstall each make it necessary. Its `check` asks whether the
  Runtime's DLLs are signed and the certificate is trusted; its `apply` signs and trusts.
- The certificate bears Microsoft's name by the maintainer's decision, not by necessity. The
  mechanism works with any name that chains to a trusted root; amend this ADR to change it.
- The Prefix trusts a self-signed root. It is per-Prefix, never added to the Host's trust, and
  signs nothing that is distributed.
- LINE's integrity check is defeated inside the Prefix. If a later LINE pins Microsoft's real root,
  checks the signature's publisher, or verifies more than it does now, this step stops working and
  the decision must be revisited; Doctor reports the step's state under a stable code, so the
  failure is legible.
- This step runs only for LINE's App profile. The Stand-in needs none of it, so development against
  the Stand-in is unaffected.
