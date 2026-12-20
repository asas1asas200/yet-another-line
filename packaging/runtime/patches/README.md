# ya-line's patches of Wine

Each folder holds the patches applied to the Wine release it is named for, from which
`scripts/build-runtime-overlay` builds the overlay of the Runtime ya-line patches (ADR 0009,
`docs/runtime.md`), in their names' order, each exactly as written: with no fuzz, so that a patch
that no longer fits the release's source stops the build rather than land elsewhere, as it could on
another Wine release. Each patch says what it changes and why at its top.

The patches change Wine, and are distributed under Wine's licence, the GNU Lesser General Public
License, version 2.1 or later (`packaging/appimage/licences/runtime/COPYING.LIB`), not under the MIT
licence of the rest of ya-line's source. With the Wine release's source, which
`crates/ya-line/src/runtime/manifest.toml` names with its checksum (`overlay_source`), and the
script that builds the overlay, they are the source of the overlay's files the AppImage carries.
They are not offered to Wine, which does not take code written with a language model.
