//! How ya-line connects to the session bus, and what it asks of it about the names on it, for
//! Doctor, the status and the Supervisor alike.

use std::sync::mpsc;
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::blocking::fdo::DBusProxy;

/// How long a bus may take to answer a new connection.
const CONNECT_LIMIT: Duration = Duration::from_secs(2);

/// A connection to the bus at `bus`, the session bus for `None`, for [`connect`] to make.
pub fn builder(bus: Option<&str>) -> zbus::Result<Builder<'static>> {
    match bus {
        Some(address) => Builder::address(address),
        None => Builder::session(),
    }
}

/// Makes the connection `builder` describes, unless the bus takes it and does not answer in time,
/// as one that hangs: the time limit of a call does not count for the first words of a connection.
/// One that answers too late is left to its thread.
pub fn connect(builder: Builder<'static>) -> zbus::Result<Connection> {
    connect_within(builder, CONNECT_LIMIT)
}

fn connect_within(builder: Builder<'static>, limit: Duration) -> zbus::Result<Connection> {
    let (made, connection) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = made.send(builder.build());
    });
    connection
        .recv_timeout(limit)
        .unwrap_or_else(|_| Err(zbus::Error::Failure("it did not answer in time".into())))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::x11::tests::{A_MOMENT, in_time};

    #[test]
    fn a_bus_that_takes_the_connection_and_never_answers_is_given_up() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("bus");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let silent = builder(Some(&format!("unix:path={}", socket.display()))).unwrap();
        let made = in_time(move || connect_within(silent, A_MOMENT));
        assert_eq!(made.unwrap_err().to_string(), "it did not answer in time");
    }
}
