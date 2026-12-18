//! A fake file manager on the session bus (`org.freedesktop.FileManager1`), as Nautilus, Dolphin,
//! Nemo and Thunar serve it: it records every folder it is asked to show and every item it is asked
//! to select, and shows nothing.

use serde_json::json;
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::interface;

use crate::error::Result;
use crate::record::Recorder;

/// The well-known name the service owns.
pub const NAME: &str = "org.freedesktop.FileManager1";
/// The object path it serves.
pub const PATH: &str = "/org/freedesktop/FileManager1";

struct Service {
    recorder: Recorder,
}

impl Service {
    fn record(&mut self, method: &str, uris: &[String], startup_id: &str) {
        self.recorder.record(&json!({
            "method": method,
            "uris": uris,
            "startup_id": startup_id,
        }));
    }
}

#[interface(name = "org.freedesktop.FileManager1")]
impl Service {
    fn show_folders(&mut self, uris: Vec<String>, startup_id: String) {
        self.record("ShowFolders", &uris, &startup_id);
    }

    fn show_items(&mut self, uris: Vec<String>, startup_id: String) {
        self.record("ShowItems", &uris, &startup_id);
    }

    fn show_item_properties(&mut self, uris: Vec<String>, startup_id: String) {
        self.record("ShowItemProperties", &uris, &startup_id);
    }
}

/// The running fake.
#[derive(Debug)]
pub struct FileManager {
    _connection: Connection,
}

impl FileManager {
    /// Starts the service on the bus at `address`.
    pub fn start(address: &str, recorder: Recorder) -> Result<Self> {
        let connection = Builder::address(address)?
            .name(NAME)?
            .serve_at(PATH, Service { recorder })?
            .build()?;
        Ok(Self {
            _connection: connection,
        })
    }
}
