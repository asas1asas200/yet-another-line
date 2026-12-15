//! A fake StatusNotifierItem host: it owns `org.kde.StatusNotifierWatcher`, registers itself as
//! a host, and records every item that registers, each item's properties after every change,
//! and every item that goes away. Started without a host, it is a watcher no host has registered
//! with, as a desktop's watcher service is when no panel shows items.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zbus::MatchRule;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::interface;
use zbus::message::{Header, Type};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::error::{Error, Result};
use crate::record::Recorder;

/// The well-known name of the watcher.
pub const WATCHER: &str = "org.kde.StatusNotifierWatcher";
/// The watcher's object path.
pub const WATCHER_PATH: &str = "/StatusNotifierWatcher";
/// The item interface.
pub const ITEM: &str = "org.kde.StatusNotifierItem";
/// The interface an item's menu is served with.
pub const MENU: &str = "com.canonical.dbusmenu";

/// One registered item.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    /// The name it registered under, as the watcher lists it.
    id: String,
    /// The bus name to call it on.
    bus: String,
    /// Its object path.
    path: String,
    /// The unique name of the connection that owns it.
    owner: String,
}

enum Event {
    Registered(Item),
    /// An item's signal: the item, the signal's name, and its string argument, if it has one.
    Changed(String, String, Option<String>),
    Gone(String),
    Stop,
}

struct Watcher {
    items: Arc<Mutex<Vec<Item>>>,
    events: Sender<Event>,
    /// Whether a host has registered with it.
    host: bool,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &mut self,
        service: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string).unwrap_or_default();
        let (bus, path) = if service.starts_with('/') {
            (sender.clone(), service.clone())
        } else {
            (service.clone(), "/StatusNotifierItem".to_owned())
        };
        let owner = if bus.starts_with(':') {
            bus.clone()
        } else {
            let dbus = zbus::fdo::DBusProxy::new(connection).await?;
            let name = zbus::names::BusName::try_from(bus.as_str())
                .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
            dbus.get_name_owner(name).await?.to_string()
        };
        let id = format!("{bus}{path}");
        let item = Item {
            id: id.clone(),
            bus,
            path,
            owner,
        };
        if let Ok(mut items) = self.items.lock() {
            items.retain(|i| i.id != id);
            items.push(item.clone());
        }
        Self::status_notifier_item_registered(&emitter, &id).await?;
        let _ = self.events.send(Event::Registered(item));
        Ok(())
    }

    fn register_status_notifier_host(&mut self, _service: String) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items
            .lock()
            .map(|items| items.iter().map(|i| i.id.clone()).collect())
            .unwrap_or_default()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.host
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// How long the host waits for an item to answer before it records the item as silent.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// The running fake host.
#[derive(Debug)]
pub struct SniHost {
    connection: Connection,
    items: Arc<Mutex<Vec<Item>>>,
    events: Sender<Event>,
    stopping: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    recorder: Recorder,
}

fn pixmaps(found: Vec<(i32, i32, Vec<u8>)>) -> Value {
    Value::Array(
        found
            .into_iter()
            .map(|(w, h, data)| {
                json!({
                    "width": w,
                    "height": h,
                    "sha256": format!("{:x}", Sha256::digest(&data)),
                    "argb": base64::engine::general_purpose::STANDARD.encode(&data),
                })
            })
            .collect(),
    )
}

/// The pictures of a recorded snapshot's `icon` or `attention_icon`, decoded: width, height and
/// the ARGB32 pixels as the item sent them.
pub fn pictures(recorded: &Value) -> Vec<(u32, u32, Vec<u8>)> {
    recorded
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|picture| {
            let width = u32::try_from(picture["width"].as_u64()?).ok()?;
            let height = u32::try_from(picture["height"].as_u64()?).ok()?;
            let argb = base64::engine::general_purpose::STANDARD
                .decode(picture["argb"].as_str()?)
                .ok()?;
            Some((width, height, argb))
        })
        .collect()
}

/// Every property of an item, read with one call so a silent item costs one timeout.
fn snapshot(connection: &Connection, item: &Item) -> Value {
    let properties = zbus::blocking::fdo::PropertiesProxy::builder(connection)
        .destination(item.bus.as_str())
        .and_then(|b| b.path(item.path.as_str()))
        .and_then(|b| b.build())
        .and_then(|proxy| {
            proxy
                .get_all(zbus::names::InterfaceName::from_static_str_unchecked(ITEM))
                .map_err(Into::into)
        });
    let all: HashMap<String, OwnedValue> = match properties {
        Ok(all) => all,
        Err(e) => {
            return json!({ "event": "snapshot", "item": item.id, "error": e.to_string() });
        }
    };
    let text = |name: &str| {
        all.get(name)
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default()
    };
    let icons = |name: &str| {
        pixmaps(
            all.get(name)
                .and_then(|v| <Vec<(i32, i32, Vec<u8>)>>::try_from(v.try_clone().ok()?).ok())
                .unwrap_or_default(),
        )
    };
    let menu = all
        .get("Menu")
        .and_then(|v| OwnedObjectPath::try_from(v.try_clone().ok()?).ok())
        .map(|m| m.to_string())
        .unwrap_or_default();
    let labels: Vec<String> = menu_entries(connection, &item.bus, &menu)
        .map(|entries| entries.into_iter().map(|(_, label)| label).collect())
        .unwrap_or_default();
    json!({
        "event": "snapshot",
        "item": item.id,
        "id": text("Id"),
        "category": text("Category"),
        "title": text("Title"),
        "status": text("Status"),
        "icon_name": text("IconName"),
        "icon": icons("IconPixmap"),
        "attention_icon": icons("AttentionIconPixmap"),
        "item_is_menu": all
            .get("ItemIsMenu")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false),
        "menu": menu,
        "menu_labels": labels,
    })
}

/// The entries of the menu an item serves at `menu` after the dbusmenu protocol, by number and
/// label, as a panel lays it out; none for an item without a menu (`/`).
fn menu_entries(connection: &Connection, bus: &str, menu: &str) -> Result<Vec<(i32, String)>> {
    if menu.is_empty() || menu == "/" {
        return Ok(Vec::new());
    }
    type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
    let proxy = Proxy::new(connection, bus, menu, MENU)?;
    let (_, (_, _, children)): (u32, Layout) =
        proxy.call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))?;
    let mut entries = Vec::new();
    for child in children {
        let (id, properties, _): Layout = child
            .try_into()
            .map_err(|e: zbus::zvariant::Error| Error(format!("a menu entry: {e}")))?;
        let label = properties
            .get("label")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        entries.push((id, label));
    }
    Ok(entries)
}

impl SniHost {
    /// Starts the watcher and host on the bus at `address`.
    pub fn start(address: &str, recorder: Recorder) -> Result<Self> {
        Self::start_with(address, recorder, true)
    }

    /// Starts the watcher on the bus at `address`, with a host registered or without one.
    pub fn start_with(address: &str, recorder: Recorder, host: bool) -> Result<Self> {
        let items = Arc::new(Mutex::new(Vec::<Item>::new()));
        let (events, inbox) = channel();
        let connection = Builder::address(address)?
            .method_timeout(CALL_TIMEOUT)
            .name(WATCHER)?
            .serve_at(
                WATCHER_PATH,
                Watcher {
                    items: Arc::clone(&items),
                    events: events.clone(),
                    host,
                },
            )?
            .build()?;
        if host {
            connection
                .request_name(format!("org.kde.StatusNotifierHost-{}", std::process::id()))?;
            let iface = connection
                .object_server()
                .interface::<_, Watcher>(WATCHER_PATH)?;
            zbus::block_on(Watcher::status_notifier_host_registered(
                iface.signal_emitter(),
            ))?;
        }
        let stopping = Arc::new(AtomicBool::new(false));
        let mut threads = spawn_listeners(&connection, &items, &events, &stopping)?;
        threads.push({
            let connection = connection.clone();
            let recorder = recorder.clone();
            let items = Arc::clone(&items);
            std::thread::spawn(move || work(&connection, &items, &inbox, &recorder))
        });
        Ok(Self {
            connection,
            items,
            events,
            stopping,
            threads,
            recorder,
        })
    }

    /// The items registered now.
    pub fn items(&self) -> Vec<String> {
        Proxy::new(&self.connection, WATCHER, WATCHER_PATH, WATCHER)
            .and_then(|p| p.get_property("RegisteredStatusNotifierItems"))
            .unwrap_or_default()
    }

    /// Chooses the entry labelled `label` of the menu of the registered item `id`, as a click on
    /// it in a panel's menu does.
    pub fn choose(&self, id: &str, label: &str) -> Result<()> {
        let item = self
            .items
            .lock()
            .ok()
            .and_then(|items| items.iter().find(|i| i.id == id).cloned())
            .ok_or_else(|| Error(format!("no item {id} is registered")))?;
        let proxy = Proxy::new(
            &self.connection,
            item.bus.as_str(),
            item.path.as_str(),
            ITEM,
        )?;
        let menu: OwnedObjectPath = proxy.get_property("Menu")?;
        let entries = menu_entries(&self.connection, &item.bus, menu.as_str())?;
        let (number, _) = entries
            .iter()
            .find(|(_, l)| l == label)
            .ok_or_else(|| Error(format!("the menu of {id} has no {label:?}: {entries:?}")))?;
        let menu_proxy = Proxy::new(&self.connection, item.bus.as_str(), menu.as_str(), MENU)?;
        menu_proxy.call::<_, _, ()>(
            "Event",
            &(*number, "clicked", zbus::zvariant::Value::from(""), 0u32),
        )?;
        Ok(())
    }

    /// Activates the item registered as `id`, as a click on it in a panel does, at `x`, `y` on
    /// the screen.
    pub fn activate(&self, id: &str, x: i32, y: i32) -> Result<()> {
        let item = self
            .items
            .lock()
            .ok()
            .and_then(|items| items.iter().find(|i| i.id == id).cloned())
            .ok_or_else(|| Error(format!("no item {id} is registered")))?;
        let proxy = Proxy::new(
            &self.connection,
            item.bus.as_str(),
            item.path.as_str(),
            ITEM,
        )?;
        proxy.call::<_, _, ()>("Activate", &(x, y))?;
        Ok(())
    }

    /// Stops the host as a panel that exits would: its connection closes, which gives up the
    /// watcher's name, and every thread of it ends.
    pub fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        // Closing first ends a call that waits for an item which stopped answering.
        let _ = self.connection.clone().close();
        let _ = self.events.send(Event::Stop);
        for thread in self.threads {
            let _ = thread.join();
        }
        self.recorder.record(&json!({ "event": "stopped" }));
    }
}

/// The messages of one subscription until the host stops or the connection fails.
fn until_stopped(
    messages: MessageIterator,
    stopping: Arc<AtomicBool>,
) -> impl Iterator<Item = zbus::Message> {
    messages
        .map_while(|message| message.ok())
        .take_while(move |_| !stopping.load(Ordering::SeqCst))
}

/// Follows item signals and owners leaving the bus.
fn spawn_listeners(
    connection: &Connection,
    items: &Arc<Mutex<Vec<Item>>>,
    events: &Sender<Event>,
    stopping: &Arc<AtomicBool>,
) -> Result<Vec<JoinHandle<()>>> {
    let mut threads = Vec::new();
    let item_signals = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(ITEM)?
        .build();
    let messages = MessageIterator::for_match_rule(item_signals, connection, None)?;
    {
        let (items, events) = (Arc::clone(items), events.clone());
        let stopping = Arc::clone(stopping);
        threads.push(std::thread::spawn(move || {
            for message in until_stopped(messages, stopping) {
                let header = message.header();
                let Some(sender) = header.sender().map(ToString::to_string) else {
                    continue;
                };
                let member = header.member().map(ToString::to_string).unwrap_or_default();
                let argument = message.body().deserialize::<(String,)>().ok().map(|(a,)| a);
                let ids: Vec<String> = items
                    .lock()
                    .map(|i| {
                        i.iter()
                            .filter(|i| i.owner == sender)
                            .map(|i| i.id.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                for id in ids {
                    if events
                        .send(Event::Changed(id, member.clone(), argument.clone()))
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }));
    }
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .build();
    let messages = MessageIterator::for_match_rule(owners, connection, None)?;
    {
        let (items, events) = (Arc::clone(items), events.clone());
        let stopping = Arc::clone(stopping);
        threads.push(std::thread::spawn(move || {
            for message in until_stopped(messages, stopping) {
                let Ok((name, _old, new)) =
                    message.body().deserialize::<(String, String, String)>()
                else {
                    continue;
                };
                if !new.is_empty() {
                    continue;
                }
                let gone: Vec<String> = items
                    .lock()
                    .map(|i| {
                        i.iter()
                            .filter(|i| i.bus == name || i.owner == name)
                            .map(|i| i.id.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                for id in gone {
                    if events.send(Event::Gone(id)).is_err() {
                        return;
                    }
                }
            }
        }));
    }
    Ok(threads)
}

fn work(
    connection: &Connection,
    items: &Arc<Mutex<Vec<Item>>>,
    inbox: &Receiver<Event>,
    recorder: &Recorder,
) {
    let find = |id: &str| {
        items
            .lock()
            .ok()
            .and_then(|i| i.iter().find(|i| i.id == id).cloned())
    };
    while let Ok(event) = inbox.recv() {
        match event {
            Event::Registered(item) => {
                recorder.record(&json!({ "event": "registered", "item": item.id }));
                recorder.record(&snapshot(connection, &item));
            }
            Event::Changed(id, signal, argument) => {
                if let Some(item) = find(&id) {
                    let mut taken = snapshot(connection, &item);
                    if let Some(fields) = taken.as_object_mut() {
                        fields.insert("signal".into(), json!(signal));
                        fields.insert("signal_argument".into(), json!(argument));
                    }
                    recorder.record(&taken);
                }
            }
            Event::Gone(id) => {
                let removed = items
                    .lock()
                    .map(|mut i| {
                        let before = i.len();
                        i.retain(|i| i.id != id);
                        before != i.len()
                    })
                    .unwrap_or(false);
                if removed {
                    recorder.record(&json!({ "event": "unregistered", "item": id }));
                    if let Ok(iface) = connection
                        .object_server()
                        .interface::<_, Watcher>(WATCHER_PATH)
                    {
                        let _ = zbus::block_on(Watcher::status_notifier_item_unregistered(
                            iface.signal_emitter(),
                            &id,
                        ));
                    }
                }
            }
            Event::Stop => return,
        }
    }
}
