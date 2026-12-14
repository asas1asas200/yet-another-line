//! Recordings: what a fake received, one JSON object per line in the Bench's `rec` directory.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::Value;

/// Appends JSON lines to one file; clones share the file.
#[derive(Debug, Clone)]
pub struct Recorder {
    path: PathBuf,
    file: Arc<Mutex<File>>,
}

impl Recorder {
    /// A recorder that appends to `path`, creating it.
    pub fn create(path: &Path) -> std::io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            path: path.to_owned(),
            file: Arc::new(Mutex::new(file)),
        })
    }

    /// Appends one entry.
    pub fn record(&self, entry: &Value) {
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(file, "{entry}");
            let _ = file.flush();
        }
    }

    /// Where the entries go.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Every entry in a recording; a missing file has none.
pub fn read(path: &Path) -> Vec<Value> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect()
}
