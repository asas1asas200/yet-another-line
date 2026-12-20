//! A fake desktop portal on the session bus (`org.freedesktop.portal.Desktop`) with a file chooser
//! (`org.freedesktop.portal.FileChooser`, version 4) and screenshots
//! (`org.freedesktop.portal.Screenshot`, version 2), as xdg-desktop-portal serves them: it records
//! every request, with its parent window, its title and its options, and answers it as the test
//! says, with files, with a picture or cancelled, at once or when told, through the request's
//! object as the portal does (`org.freedesktop.portal.Request.Response`); it shows nothing. A Bench
//! carries it only when asked ([`crate::Options::with`]), so that elsewhere an application's
//! dialogs are Wine's own and its copies of the screen read what the X server shows.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value as Json, json};
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::interface;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::error::Result;
use crate::record::Recorder;

/// The well-known name the portal owns.
pub const NAME: &str = "org.freedesktop.portal.Desktop";
/// The object path it serves.
pub const PATH: &str = "/org/freedesktop/portal/desktop";

/// How long an answer given at once waits after the request's reply, as a person takes a moment.
const ANSWER_DELAY: Duration = Duration::from_millis(200);

/// How a request ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Chosen: these `file://` addresses, and the file type chosen, by its name, when one is.
    Files {
        /// The addresses, as the portal gives them.
        uris: Vec<String>,
        /// The name of the file type chosen.
        filter: Option<String>,
    },
    /// A picture of the screen taken: the `file://` address of the PNG file it is in.
    Picture {
        /// The address, as the portal gives it.
        uri: String,
    },
    /// Cancelled by the user.
    Cancel,
}

/// A request not answered yet.
struct Held {
    connection: Connection,
    sender: String,
    path: String,
    filters: Vec<(String, Vec<(u32, String)>)>,
}

#[derive(Default)]
struct State {
    /// How requests are answered as they come; none: held until told.
    next: Option<Choice>,
    held: Vec<Held>,
}

struct Service {
    recorder: Recorder,
    state: Arc<Mutex<State>>,
}

fn text(value: &Value) -> Option<String> {
    match value {
        Value::Str(s) => Some(s.to_string()),
        _ => None,
    }
}

fn flag(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

/// A byte string ended by a null, as the portal takes a path, without its null.
fn path_bytes(value: &Value) -> Option<String> {
    let Value::Array(array) = value else {
        return None;
    };
    let mut bytes: Vec<u8> = array
        .iter()
        .map(|v| match v {
            Value::U8(b) => Some(*b),
            _ => None,
        })
        .collect::<Option<_>>()?;
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A file type, `(sa(us))`: its name and its patterns, each with its kind (0 a glob, 1 a MIME type).
fn filter(value: &Value) -> Option<(String, Vec<(u32, String)>)> {
    let Value::Structure(structure) = value else {
        return None;
    };
    let fields = structure.fields();
    let name = text(fields.first()?)?;
    let Value::Array(patterns) = fields.get(1)? else {
        return None;
    };
    let patterns = patterns
        .iter()
        .map(|pattern| {
            let Value::Structure(pattern) = pattern else {
                return None;
            };
            let fields = pattern.fields();
            let Value::U32(kind) = fields.first()? else {
                return None;
            };
            Some((*kind, text(fields.get(1)?)?))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((name, patterns))
}

fn filter_json((name, patterns): &(String, Vec<(u32, String)>)) -> Json {
    json!({
        "name": name,
        "patterns": patterns.iter().map(|(kind, p)| json!([kind, p])).collect::<Vec<_>>(),
    })
}

/// Sends the request's answer, as the portal does once its dialog has ended.
fn respond(held: &Held, choice: &Choice) {
    let mut results: HashMap<&str, Value> = HashMap::new();
    let code: u32 = match choice {
        Choice::Files { uris, filter } => {
            results.insert("uris", Value::from(uris.clone()));
            if let Some(name) = filter {
                let patterns = held
                    .filters
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, p)| p.clone())
                    .unwrap_or_default();
                results.insert("current_filter", Value::from((name.clone(), patterns)));
            }
            0
        }
        Choice::Picture { uri } => {
            results.insert("uri", Value::from(uri.clone()));
            0
        }
        Choice::Cancel => 1,
    };
    let _ = held.connection.emit_signal(
        Some(held.sender.as_str()),
        held.path.as_str(),
        "org.freedesktop.portal.Request",
        "Response",
        &(code, results),
    );
}

/// The request's sender, its token and the object its answer comes from, as the portal names it.
fn request_object(
    header: &Header<'_>,
    options: &HashMap<String, OwnedValue>,
) -> zbus::fdo::Result<(String, String, String)> {
    let sender = header
        .sender()
        .map(|s| s.to_string())
        .ok_or_else(|| zbus::fdo::Error::Failed("a request with no sender".into()))?;
    let token = options
        .get("handle_token")
        .and_then(|v| text(v))
        .unwrap_or_else(|| "t".into());
    let path = format!(
        "/org/freedesktop/portal/desktop/request/{}/{token}",
        sender.trim_start_matches(':').replace('.', "_")
    );
    Ok((sender, token, path))
}

/// Answers a request as the test said, a moment later, or holds it until told; its object path.
fn answer_or_hold(state: &Mutex<State>, held: Held) -> zbus::fdo::Result<OwnedObjectPath> {
    let path = held.path.clone();
    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
    match state.next.clone() {
        Some(choice) => {
            std::thread::spawn(move || {
                std::thread::sleep(ANSWER_DELAY);
                respond(&held, &choice);
            });
        }
        None => state.held.push(held),
    }
    OwnedObjectPath::try_from(path).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
}

impl Service {
    /// Records a request and answers it, or holds it; the request's object path.
    fn request(
        &self,
        method: &str,
        header: &Header<'_>,
        connection: &zbus::Connection,
        parent_window: &str,
        title: &str,
        options: &HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let (sender, token, path) = request_object(header, options)?;
        let get = |key: &str| options.get(key).map(|v| &**v);
        let filters: Vec<_> = match get("filters") {
            Some(Value::Array(list)) => list.iter().filter_map(filter).collect(),
            _ => Vec::new(),
        };
        self.recorder.record(&json!({
            "method": method,
            "parent_window": parent_window,
            "title": title,
            "handle_token": token,
            "accept_label": get("accept_label").and_then(text),
            "modal": get("modal").and_then(flag),
            "multiple": get("multiple").and_then(flag),
            "directory": get("directory").and_then(flag),
            "filters": filters.iter().map(filter_json).collect::<Vec<_>>(),
            "current_filter": get("current_filter").and_then(filter).as_ref().map(filter_json),
            "current_name": get("current_name").and_then(text),
            "current_folder": get("current_folder").and_then(path_bytes),
            "options": options.keys().collect::<Vec<_>>(),
        }));
        let held = Held {
            connection: Connection::from(connection.clone()),
            sender,
            path,
            filters,
        };
        answer_or_hold(&self.state, held)
    }
}

#[interface(name = "org.freedesktop.portal.FileChooser")]
impl Service {
    async fn open_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        self.request(
            "OpenFile",
            &header,
            connection,
            &parent_window,
            &title,
            &options,
        )
    }

    async fn save_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        self.request(
            "SaveFile",
            &header,
            connection,
            &parent_window,
            &title,
            &options,
        )
    }

    // The portal names its properties in lowercase, where zbus would capitalize them.
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        4
    }
}

/// The portal's screenshots, served at the same object as its file chooser.
struct Screenshots {
    recorder: Recorder,
    state: Arc<Mutex<State>>,
}

#[interface(name = "org.freedesktop.portal.Screenshot")]
impl Screenshots {
    async fn screenshot(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        parent_window: String,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let (sender, token, path) = request_object(&header, &options)?;
        let get = |key: &str| options.get(key).map(|v| &**v);
        self.recorder.record(&json!({
            "method": "Screenshot",
            "parent_window": parent_window,
            "handle_token": token,
            "interactive": get("interactive").and_then(flag),
            "modal": get("modal").and_then(flag),
            "options": options.keys().collect::<Vec<_>>(),
        }));
        let held = Held {
            connection: Connection::from(connection.clone()),
            sender,
            path,
            filters: Vec::new(),
        };
        answer_or_hold(&self.state, held)
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }
}

/// The running fake.
#[derive(Debug)]
pub struct Portal {
    _connection: Connection,
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("next", &self.next)
            .field("held", &self.held.len())
            .finish()
    }
}

impl Portal {
    /// Starts the portal on the bus at `address`; it holds every request until told otherwise.
    pub fn start(address: &str, recorder: Recorder) -> Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let connection = Builder::address(address)?
            .name(NAME)?
            .serve_at(
                PATH,
                Service {
                    recorder: recorder.clone(),
                    state: state.clone(),
                },
            )?
            .serve_at(
                PATH,
                Screenshots {
                    recorder,
                    state: state.clone(),
                },
            )?
            .build()?;
        Ok(Self {
            _connection: connection,
            state,
        })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// How the requests that come from now on are answered: at once, with `choice`; held until
    /// [`Portal::answer`] when `None`.
    pub fn answer_with(&self, choice: Option<Choice>) {
        self.state().next = choice;
    }

    /// How many requests wait for an answer.
    pub fn held(&self) -> usize {
        self.state().held.len()
    }

    /// Answers every request that waits with `choice`; how many there were.
    pub fn answer(&self, choice: &Choice) -> usize {
        let held = std::mem::take(&mut self.state().held);
        for request in &held {
            respond(request, choice);
        }
        held.len()
    }
}
