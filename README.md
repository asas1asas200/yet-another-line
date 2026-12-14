# yet-another-line

An unofficial launcher that installs and runs the official LINE for Windows client on Linux
desktops through Wine: one AppImage, one window, install and start.

> **Unofficial.** Not affiliated with, endorsed by, or supported by LY Corporation. LINE is a
> trademark of its owner. This project ships no LINE files: the launcher downloads the official
> installer from LINE's own servers on your machine. LINE lists emulators and virtual environments
> as unsupported, so you use this at your own risk.

## Status

Early development: the `yal` command-line program reports status and manages settings; the rest
of v1 follows its tickets. The design lives in:

- `CONTEXT.md`: the project's vocabulary
- `docs/adr/`: decisions and the reasons behind them
- `docs/research/`: sourced background on Wine and desktop integration
- `.scratch/v1/`: the v1 spec and its tickets

## Building and checking

You need Rust (stable) with the `x86_64-unknown-linux-musl` target and the musl C toolchain, because
`yal` is built as a static binary:

```bash
rustup target add x86_64-unknown-linux-musl
```

```bash
sudo apt-get install musl-tools
```

Build the command-line program as it ships, statically linked:

```bash
cargo build --release -p yal --target x86_64-unknown-linux-musl
```

The result is `target/x86_64-unknown-linux-musl/release/yal`. A plain `cargo build -p yal` gives a
quicker development build that links the C library dynamically.

Run every check (formatting, lints, all tests and the static build) with one command. It stops at
the first part that fails and exits non-zero:

```bash
scripts/check
```

The record format every command reports in is described in `docs/records.md`, and the error codes
in `docs/error-codes.md`.

## License

MIT. See `LICENSE`.
