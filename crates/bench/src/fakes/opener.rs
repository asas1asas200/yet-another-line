//! A fake of the Host's opener: an `xdg-open` that records its arguments and environment.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::error::Result;

/// One recorded call of the opener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// The arguments it received, without the program name.
    pub args: Vec<String>,
    /// Its environment, as `NAME=value` entries.
    pub env: Vec<String>,
}

impl Opened {
    /// The value of one variable in the recorded environment.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.env
            .iter()
            .find_map(|e| e.strip_prefix(name)?.strip_prefix('='))
    }
}

/// Writes the fake `xdg-open` into `bin` so that it records into `record_dir`.
pub fn install(bin: &Path, record_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(bin)?;
    fs::create_dir_all(record_dir)?;
    let script = bin.join("xdg-open");
    let dir = record_dir.display().to_string().replace('\'', "'\\''");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\n\
             # The Bench's fake opener: records how it was called. Each file is written under a\n\
             # temporary name and moved into place, the arguments last, so a reader that finds\n\
             # the arguments finds a complete record.\n\
             n=\"$(date +%s%N)-$$\"\n\
             env -0 > '{dir}'/\"$n.env.tmp\" && mv '{dir}'/\"$n.env.tmp\" '{dir}'/\"$n.env\"\n\
             printf '%s\\0' \"$@\" > '{dir}'/\"$n.args.tmp\" && \
             mv '{dir}'/\"$n.args.tmp\" '{dir}'/\"$n.args\"\n"
        ),
    )?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
    Ok(script)
}

/// Every call recorded in `record_dir`, oldest first.
pub fn read(record_dir: &Path) -> Vec<Opened> {
    let Ok(entries) = fs::read_dir(record_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".args").map(str::to_owned))
        .collect();
    names.sort_by_key(|n| {
        let (stamp, pid) = n.split_once('-').unwrap_or((n, "0"));
        (
            stamp.parse::<u128>().unwrap_or(0),
            pid.parse::<u32>().unwrap_or(0),
        )
    });
    let split = |path: PathBuf| -> Vec<String> {
        fs::read(path)
            .unwrap_or_default()
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect()
    };
    names
        .into_iter()
        .map(|n| Opened {
            args: split(record_dir.join(format!("{n}.args"))),
            env: split(record_dir.join(format!("{n}.env"))),
        })
        .collect()
}
