//! The StatusNotifierItem side of the Tray bridge: one item for each icon the bridge holds, each on
//! a connection of its own. The protocol has no way to unregister an item: a watcher drops an item
//! when the name it was registered by loses its owner, so closing the item's connection is how it
//! goes, and one item can go while the others stay.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::interface;
use zbus::object_server::SignalEmitter;

/// Where an item serves its interface; the watcher assumes it for a name registered alone.
const PATH: &str = "/StatusNotifierItem";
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

/// The item's interface. Its title is fixed; its picture follows the icon's.
struct ItemInterface {
    id: String,
    title: String,
    pixmaps: Pixmaps,
    activate: Box<dyn Fn() + Send + Sync>,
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
        "Active".into()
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

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Pixmaps {
        Vec::new()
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

    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// One item, registered with the watcher. Dropping it closes its connection, which tells the
/// watcher that it went.
pub(super) struct Item {
    connection: Connection,
    /// The bus name it was registered by.
    name: String,
}

impl Item {
    /// Serves an item with `pixmaps` on the bus at `bus` (the session bus for `None`) and
    /// registers it with the watcher; `activate` runs when the StatusNotifierItem host activates
    /// it.
    pub(super) fn start(
        bus: Option<&str>,
        id: &str,
        title: &str,
        pixmaps: Pixmaps,
        activate: Box<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let name = format!(
            "org.kde.StatusNotifierItem-{}-{}",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed) + 1
        );
        let interface = ItemInterface {
            id: id.to_owned(),
            title: title.to_owned(),
            pixmaps,
            activate,
        };
        let failed = |e: zbus::Error| format!("cannot present the tray icon: {e}");
        let builder = match bus {
            Some(address) => Builder::address(address),
            None => Builder::session(),
        }
        .map_err(failed)?;
        let connection = builder
            .method_timeout(CALL_TIMEOUT)
            .name(name.as_str())
            .map_err(failed)?
            .serve_at(PATH, interface)
            .map_err(failed)?
            .build()
            .map_err(failed)?;
        let item = Self {
            connection,
            name: name.clone(),
        };
        zbus::blocking::Proxy::new(&item.connection, WATCHER, WATCHER_PATH, WATCHER)
            .and_then(|watcher| {
                watcher.call::<_, _, ()>("RegisterStatusNotifierItem", &(name.as_str(),))
            })
            .map_err(|e| format!("no StatusNotifierItem host took the tray icon: {e}"))?;
        Ok(item)
    }

    /// The bus name it was registered by.
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Shows `pixmaps` from now on, and tells the StatusNotifierItem host.
    pub(super) fn show(&self, pixmaps: Pixmaps) -> Result<(), String> {
        let failed = |e: zbus::Error| format!("cannot change the tray icon: {e}");
        let interface = self
            .connection
            .object_server()
            .interface::<_, ItemInterface>(PATH)
            .map_err(failed)?;
        interface.get_mut().pixmaps = pixmaps;
        zbus::block_on(ItemInterface::new_icon(interface.signal_emitter())).map_err(failed)
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        let _ = self.connection.clone().close();
    }
}
