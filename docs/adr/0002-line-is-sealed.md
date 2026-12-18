# LINE is sealed: nothing of ours runs inside it, nothing of it ships with us

ya-line treats LINE as a sealed program. It ships no LINE files (the official installer is
downloaded on the user's machine), changes none of LINE's files, loads no code into LINE's
processes, reads none of LINE's stored data and does not speak LINE's network protocol. All
integration happens from outside, through what the window system and the Prefix expose. This keeps
the project on the cautious side of LINE's terms and away from hooks that break whenever LINE
updates itself.

## Consequences

Problems that would be simplest to fix from inside LINE's process, such as colour emoji and Shadow
window artifacts, are handled from outside where that is possible and are otherwise listed as known
issues. Loading code into LINE's process is ruled out for now; revisit it only by superseding this
ADR.
