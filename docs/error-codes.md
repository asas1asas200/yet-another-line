# Error codes

Generated from the registry in `crates/yal/src/codes.rs` by `yal codes --markdown`. Do not edit by hand.

Every failure yal reports carries one of these codes. Search for the code to find this page; quote it when you report a problem.

## cli

### `cli/usage`

The command line could not be understood.

**What to do:** Run `yal --help` for the commands and their options.

## config

### `config/unknown-key`

There is no setting with that name.

**What to do:** Run `yal config get` to list every setting.

### `config/invalid-value`

That value is not allowed for this setting.

**What to do:** Run `yal config get` to see the setting and use one of the values the reason names.

### `config/unreadable`

The configuration file could not be read.

**What to do:** Correct the file named in the reason, or move it away to start again from the defaults.

### `config/unwritable`

The configuration file could not be written.

**What to do:** Check that the directory named in the reason is writable and the disk is not full.

### `config/newer-schema`

The configuration file was written by a newer yal.

**What to do:** Use that newer yal, or move the file away to start again from the defaults.

## paths

### `paths/no-home`

yal cannot tell where your home directory is.

**What to do:** Set HOME, or set YAL_ROOT to a directory yal may use.

### `paths/relative-root`

YAL_ROOT is set to a relative path.

**What to do:** Set YAL_ROOT to an absolute path, or unset it.

## internal

### `internal/unexpected`

yal met a situation it does not handle.

**What to do:** Report it, with the command you ran and its output.
