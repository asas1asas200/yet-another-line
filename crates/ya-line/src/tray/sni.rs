//! The StatusNotifierItem side of the Tray bridge: one item for each icon the bridge holds, each on
//! a connection of its own, with a menu after the dbusmenu protocol. The protocol has no way to
//! unregister an item: a watcher drops an item when the name it was registered by loses its owner,
//! so closing the item's connection is how it goes, and one item can go while the others stay.
//! A watcher that starts after an item, or starts again, does not know it: the bridge watches the
//! watcher's name ([`observe`]) and registers its items again when a watcher comes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Structure, StructureBuilder, Value};

/// Where an item serves its interface; the watcher assumes it for a name registered alone.
const PATH: &str = "/StatusNotifierItem";
/// Where an item serves its menu.
const MENU_PATH: &str = "/MenuBar";
/// The watcher's name, path and interface.
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";

/// Pictures as the protocol carries them: width, height, and ARGB32 pixels, a byte each in that
/// order, row by row.
pub(super) type Pixmaps = Vec<(i32, i32, Vec<u8>)>;

/// How long a call may wait for its answer: a StatusNotifierItem host that hangs must not hold up
/// the bridge, whose thread makes these calls.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// Numbers this process's items, for their names.
static NUMBER: AtomicU32 = AtomicU32::new(0);

/// What an item does when a StatusNotifierItem host acts on it.
#[derive(Clone)]
pub(super) struct Actions {
    /// Its activation, as a click on it in a panel.
    pub activate: Arc<dyn Fn() + Send + Sync>,
    /// Its menu's items, by label, in order; none for an item without a menu.
    pub menu: Vec<String>,
    /// The choice of the menu's item at an index.
    pub choose: Arc<dyn Fn(usize) + Send + Sync>,
}

/// The item's interface. Its title is fixed; its picture follows the icon's, and its status
/// whether it asks for attention.
struct ItemInterface {
    id: String,
    title: String,
    pixmaps: Pixmaps,
    attention: bool,
    activate: Arc<dyn Fn() + Send + Sync>,
    menu: bool,
}

impl ItemInterface {
    fn status_now(&self) -> &'static str {
        if self.attention {
            "NeedsAttention"
        } else {
            "Active"
        }
    }
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl ItemInterface {
    fn activate(&self, _x: i32, _y: i32) {
        (self.activate)();
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {}

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: String) {}

    #[zbus(property)]
    fn category(&self) -> String {
        "ApplicationStatus".into()
    }

    #[zbus(property)]
    fn id(&self) -> String {
        self.id.clone()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        self.title.clone()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        self.status_now().into()
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Pixmaps {
        self.pixmaps.clone()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Pixmaps {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> String {
        String::new()
    }

    /// The icon's own picture: it shows what asks for attention, so a host that shows this
    /// picture in its place shows the icon as it is.
    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Pixmaps {
        self.pixmaps.clone()
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pixmaps, String, String) {
        (String::new(), Vec::new(), self.title.clone(), String::new())
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        let path = if self.menu { MENU_PATH } else { "/" };
        ObjectPath::from_static_str_unchecked(path).into()
    }

    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_attention_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_status(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

/// The item's menu, after the dbusmenu protocol: a root, numbered 0, whose children are the
/// labels, numbered from 1 in order. It never changes, so its revision stays 1.
struct MenuInterface {
    labels: Vec<String>,
    choose: Arc<dyn Fn(usize) + Send + Sync>,
}

/// A menu's item with its children, as the dbusmenu protocol lays it out: `(ia{sv}av)`, each child
/// a variant of the same.
type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

/// A property of a menu's item.
fn property(value: Value<'static>) -> OwnedValue {
    OwnedValue::try_from(value).unwrap_or_else(|_| OwnedValue::from(0u8))
}

impl MenuInterface {
    /// The properties of the menu's item numbered `id`, if there is one.
    fn properties(&self, id: i32) -> Option<HashMap<String, OwnedValue>> {
        if id == 0 {
            return Some(HashMap::from([(
                "children-display".to_owned(),
                property(Value::from("submenu")),
            )]));
        }
        let label = self.labels.get(Self::index(id)?)?;
        Some(HashMap::from([
            ("label".to_owned(), property(Value::from(label.clone()))),
            ("enabled".to_owned(), property(Value::from(true))),
            ("visible".to_owned(), property(Value::from(true))),
        ]))
    }

    /// Where the menu's item numbered `id` is among the labels; a number a caller sends is
    /// anything, so none for one that names no label.
    fn index(id: i32) -> Option<usize> {
        usize::try_from(id.checked_sub(1)?).ok()
    }

    /// The menu's item numbered `id` with its children, `depth` levels down (all for a negative
    /// depth).
    fn layout(&self, id: i32, depth: i32) -> zbus::fdo::Result<Layout> {
        let unknown = || zbus::fdo::Error::InvalidArgs(format!("the menu has no item {id}"));
        let failed = |e: zbus::zvariant::Error| zbus::fdo::Error::Failed(e.to_string());
        let properties = self.properties(id).ok_or_else(unknown)?;
        let mut children = Vec::new();
        if id == 0 && depth != 0 {
            for child in 1..=self.labels.len() {
                let child = i32::try_from(child).map_err(|_| unknown())?;
                let (child, properties, grandchildren) =
                    self.layout(child, depth.saturating_sub(1))?;
                let structure: Structure<'static> = StructureBuilder::new()
                    .add_field(child)
                    .add_field(properties)
                    .add_field(grandchildren)
                    .build()
                    .map_err(failed)?;
                children.push(OwnedValue::try_from(Value::from(structure)).map_err(failed)?);
            }
        }
        Ok((id, properties, children))
    }

    fn clicked(&self, id: i32, event: &str) {
        if event == "clicked"
            && let Some(index) = Self::index(id)
            && index < self.labels.len()
        {
            (self.choose)(index);
        }
    }
}

#[interface(name = "com.canonical.dbusmenu")]
impl MenuInterface {
    #[zbus(out_args("revision", "layout"))]
    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, Layout)> {
        Ok((1, self.layout(parent_id, recursion_depth)?))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        ids.into_iter()
            .filter_map(|id| Some((id, self.properties(id)?)))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> zbus::fdo::Result<OwnedValue> {
        self.properties(id)
            .and_then(|mut properties| properties.remove(&name))
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no {name} for item {id}")))
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        self.clicked(id, &event_id);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        let mut unknown = Vec::new();
        for (id, event, _, _) in events {
            if self.properties(id).is_some() {
                self.clicked(id, &event);
            } else {
                unknown.push(id);
            }
        }
        unknown
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    #[zbus(out_args("updates_needed", "id_errors"))]
    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".into()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "normal".into()
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

/// A connection to the bus at `bus`, the session bus for `None`.
fn builder(bus: Option<&str>) -> zbus::Result<Builder<'static>> {
    match bus {
        Some(address) => Builder::address(address),
        None => Builder::session(),
    }
}

/// One item. Dropping it closes its connection, which tells the watcher that it went.
pub(super) struct Item {
    connection: Connection,
    /// The bus name it registers by.
    name: String,
}

impl Item {
    /// Serves an item with `pixmaps`, asking for attention or not, on the bus at `bus` (the
    /// session bus for `None`), not yet registered with the watcher.
    pub(super) fn start(
        bus: Option<&str>,
        id: &str,
        title: &str,
        (pixmaps, attention): (Pixmaps, bool),
        actions: Actions,
    ) -> Result<Self, String> {
        let name = format!(
            "org.kde.StatusNotifierItem-{}-{}",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed) + 1
        );
        let item = ItemInterface {
            id: id.to_owned(),
            title: title.to_owned(),
            pixmaps,
            attention,
            activate: actions.activate,
            menu: !actions.menu.is_empty(),
        };
        let failed = |e: zbus::Error| format!("cannot present the tray icon: {e}");
        let mut builder = builder(bus)
            .map_err(failed)?
            .method_timeout(CALL_TIMEOUT)
            .name(name.as_str())
            .map_err(failed)?
            .serve_at(PATH, item)
            .map_err(failed)?;
        if !actions.menu.is_empty() {
            let menu = MenuInterface {
                labels: actions.menu,
                choose: actions.choose,
            };
            builder = builder.serve_at(MENU_PATH, menu).map_err(failed)?;
        }
        let connection = builder.build().map_err(failed)?;
        Ok(Self { connection, name })
    }

    /// Registers the item with the watcher that runs now.
    pub(super) fn register(&self) -> Result<(), String> {
        zbus::blocking::Proxy::new(&self.connection, WATCHER, WATCHER_PATH, WATCHER)
            .and_then(|watcher| {
                watcher.call::<_, _, ()>("RegisterStatusNotifierItem", &(self.name.as_str(),))
            })
            .map_err(|e| format!("no StatusNotifierItem watcher took the tray icon: {e}"))
    }

    /// The bus name it registers by.
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Shows `pixmaps` from now on, when given, and asks for attention or no longer, then
    /// tells the StatusNotifierItem host what changed: both properties change before either
    /// signal goes, so that a host that reads the item at the first sees it whole.
    pub(super) fn update(&self, pixmaps: Option<Pixmaps>, attention: bool) -> Result<(), String> {
        let failed = |e: zbus::Error| format!("cannot change the tray icon: {e}");
        let interface = self
            .connection
            .object_server()
            .interface::<_, ItemInterface>(PATH)
            .map_err(failed)?;
        let pictured = pixmaps.is_some();
        let status = {
            let mut item = interface.get_mut();
            if let Some(pixmaps) = pixmaps {
                item.pixmaps = pixmaps;
            }
            let changed = item.attention != attention;
            item.attention = attention;
            changed.then(|| item.status_now())
        };
        let emitter = interface.signal_emitter();
        if pictured {
            zbus::block_on(ItemInterface::new_icon(emitter)).map_err(failed)?;
            zbus::block_on(ItemInterface::new_attention_icon(emitter)).map_err(failed)?;
        }
        if let Some(status) = status {
            zbus::block_on(ItemInterface::new_status(emitter, status)).map_err(failed)?;
        }
        Ok(())
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        let _ = self.connection.clone().close();
    }
}

/// A connection to the session bus whose calls wait at most [`CALL_TIMEOUT`].
pub(super) fn session_bus() -> Result<Connection, String> {
    builder(None)
        .and_then(|builder| builder.method_timeout(CALL_TIMEOUT).build())
        .map_err(|e| format!("the session bus: {e}"))
}

/// Whether a StatusNotifierItem host is registered with the watcher on `bus`'s bus, so that
/// items show; `false` when no watcher runs. A watcher the bus could start is not started.
pub(super) fn host_registered(bus: &Connection) -> Result<bool, String> {
    let failed = |e: zbus::Error| format!("the StatusNotifierItem watcher: {e}");
    let runs: bool = zbus::blocking::Proxy::new(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .and_then(|proxy| proxy.call("NameHasOwner", &(WATCHER,)))
    .map_err(failed)?;
    if !runs {
        return Ok(false);
    }
    zbus::blocking::proxy::Builder::<zbus::blocking::Proxy<'_>>::new(bus)
        .destination(WATCHER)
        .and_then(|b| b.path(WATCHER_PATH))
        .and_then(|b| b.interface(WATCHER))
        .map(|b| b.cache_properties(CacheProperties::No))
        .and_then(zbus::blocking::proxy::Builder::build)
        .and_then(|watcher| watcher.get_property::<bool>("IsStatusNotifierHostRegistered"))
        .map_err(failed)
}

/// The watcher as an observer sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Watching {
    /// The unique name of the process that runs the watcher now; `None` when none runs.
    pub owner: Option<String>,
    /// Whether a StatusNotifierItem host is registered with it, so that its items show.
    pub host: bool,
}

/// Watches the watcher until it is dropped: who runs it, and whether a host is registered with it.
pub(super) struct Observer {
    connection: Connection,
}

impl Drop for Observer {
    fn drop(&mut self) {
        let _ = self.connection.clone().close();
    }
}

/// Tells `tell` how the watcher on the bus at `bus` is now, and again each time that may have
/// changed: a watcher came or went, or a host registered or went.
pub(super) fn observe(
    bus: Option<&str>,
    tell: Arc<dyn Fn(Watching) + Send + Sync>,
) -> Result<Observer, String> {
    let failed = |e: zbus::Error| format!("cannot watch for a StatusNotifierItem watcher: {e}");
    let connection = builder(bus)
        .map_err(failed)?
        .method_timeout(CALL_TIMEOUT)
        .build()
        .map_err(failed)?;
    let bus_proxy = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .map_err(failed)?;
    let watcher =
        zbus::blocking::proxy::Builder::<zbus::blocking::Proxy<'static>>::new(&connection)
            .destination(WATCHER)
            .and_then(|b| b.path(WATCHER_PATH))
            .and_then(|b| b.interface(WATCHER))
            .map(|b| b.cache_properties(CacheProperties::No))
            .and_then(zbus::blocking::proxy::Builder::build)
            .map_err(failed)?;
    let owners = bus_proxy
        .receive_signal_with_args("NameOwnerChanged", &[(0, WATCHER)])
        .map_err(failed)?;
    let came = watcher
        .receive_signal("StatusNotifierHostRegistered")
        .map_err(failed)?;
    let went = watcher
        .receive_signal("StatusNotifierHostUnregistered")
        .map_err(failed)?;
    let look = {
        let bus_proxy = bus_proxy.clone();
        let watcher = watcher.clone();
        Arc::new(move || {
            let owner = bus_proxy
                .call::<_, _, String>("GetNameOwner", &(WATCHER,))
                .ok();
            let host = owner.is_some()
                && watcher
                    .get_property::<bool>("IsStatusNotifierHostRegistered")
                    .unwrap_or(false);
            Watching { owner, host }
        })
    };
    // Each look is told before the next one is made, so that what is told last is what was
    // seen last, whichever signal's thread looked.
    let in_order = Arc::new(std::sync::Mutex::new(()));
    let told = {
        let in_order = Arc::clone(&in_order);
        move || {
            let _held = in_order.lock();
            tell(look());
        }
    };
    let told = Arc::new(told);
    told();
    let streams: [zbus::blocking::proxy::SignalIterator<'static>; 3] = [owners, came, went];
    for stream in streams {
        let told = Arc::clone(&told);
        std::thread::spawn(move || {
            for _ in stream {
                told();
            }
        });
    }
    Ok(Observer { connection })
}
