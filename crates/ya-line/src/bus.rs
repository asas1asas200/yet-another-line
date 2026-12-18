//! What ya-line asks of the session bus about the names on it, for Doctor, the status and the
//! Supervisor alike.

use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;

/// How a name on the session bus is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Served {
    /// A program owns it now.
    Owned,
    /// No program owns it, but the bus starts one when it is called.
    OnDemand,
    /// Nothing serves it.
    Not,
}

fn dbus(bus: &Connection) -> Result<DBusProxy<'_>, String> {
    DBusProxy::new(bus).map_err(|e| e.to_string())
}

/// Whether a program owns `name` on `bus` now.
pub fn owned(bus: &Connection, name: &str) -> Result<bool, String> {
    let bus_name = zbus::names::BusName::try_from(name).map_err(|e| e.to_string())?;
    dbus(bus)?
        .name_has_owner(bus_name)
        .map_err(|e| e.to_string())
}

/// How `name` is served on `bus`.
pub fn served(bus: &Connection, name: &str) -> Result<Served, String> {
    if owned(bus, name)? {
        return Ok(Served::Owned);
    }
    let activatable = dbus(bus)?
        .list_activatable_names()
        .map_err(|e| e.to_string())?;
    Ok(if activatable.iter().any(|n| n.as_str() == name) {
        Served::OnDemand
    } else {
        Served::Not
    })
}
