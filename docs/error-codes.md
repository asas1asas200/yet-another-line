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

## runtime

### `runtime/bad-manifest`

The list of Runtimes yal can install could not be read.

**What to do:** If YAL_RUNTIME_MANIFEST is set, correct the file it names or unset it; otherwise report it.

### `runtime/download-failed`

The Runtime could not be downloaded.

**What to do:** Check the network connection and any proxy settings, then try again; the download resumes where it stopped.

### `runtime/cache-failed`

The download could not be kept in the cache directory.

**What to do:** Check that the disk is not full and the cache directory is writable, then try again.

### `runtime/checksum-mismatch`

The downloaded Runtime is not the one yal expects, so it was discarded.

**What to do:** Try again. If it happens again, something between you and the server changes the file: report it.

### `runtime/unsafe-archive`

The Runtime's archive holds something yal does not unpack, such as a file or link that reaches outside the Runtime's directory, so nothing was installed.

**What to do:** Report it; do not use this archive.

### `runtime/unpack-failed`

The Runtime could not be unpacked.

**What to do:** Check that the disk is not full and the data directory is writable, then try again.

### `runtime/not-found`

There is no such Runtime.

**What to do:** Run `yal runtime list` to see the Runtimes you can select.

### `runtime/not-runnable`

That Runtime does not run on this system.

**What to do:** Select another Runtime. A Wine you selected by path may not be a working Wine; a downloaded one may need a library this system lacks.

## internal

### `internal/unexpected`

yal met a situation it does not handle.

**What to do:** Report it, with the command you ran and its output.
