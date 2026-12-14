//! A fake notification service (`org.freedesktop.Notifications`). It records every notification
//! and can invoke an action as if the user had clicked the notification.

use std::collections::HashMap;

use serde_json::{Map, Value, json};
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

use crate::error::Result;
use crate::record::Recorder;

/// The well-known name the service owns.
pub const NAME: &str = "org.freedesktop.Notifications";
/// The object path it serves.
pub const PATH: &str = "/org/freedesktop/Notifications";

struct Service {
    last_id: u32,
    recorder: Recorder,
}

/// A value as text, shortened: hints can carry whole images.
fn describe(value: &OwnedValue) -> String {
    let text = format!("{}", **value);
    if text.chars().count() > 200 {
        format!("{}…", text.chars().take(200).collect::<String>())
    } else {
        text
    }
}

#[interface(name = "org.freedesktop.Notifications")]
impl Service {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &mut self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            self.last_id += 1;
            self.last_id
        };
        let hints: Map<String, Value> = hints
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(describe(v))))
            .collect();
        self.recorder.record(&json!({
            "event": "notify",
            "id": id,
            "app_name": app_name,
            "replaces_id": replaces_id,
            "app_icon": app_icon,
            "summary": summary,
            "body": body,
            "actions": actions,
            "hints": hints,
            "expire_timeout": expire_timeout,
        }));
        id
    }

    async fn close_notification(
        &mut self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        self.recorder.record(&json!({ "event": "close", "id": id }));
        // Reason 3: closed by a call to CloseNotification.
        let _ = Self::notification_closed(&emitter, id, 3).await;
    }

    fn get_capabilities(&self) -> Vec<String> {
        vec!["actions".into(), "body".into()]
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        ("yal-bench".into(), "yal".into(), "1".into(), "1.2".into())
    }

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;
}

/// The running fake.
#[derive(Debug)]
pub struct Notifications {
    connection: Connection,
}

impl Notifications {
    /// Starts the service on the bus at `address`.
    pub fn start(address: &str, recorder: Recorder) -> Result<Self> {
        let connection = Builder::address(address)?
            .name(NAME)?
            .serve_at(
                PATH,
                Service {
                    last_id: 0,
                    recorder,
                },
            )?
            .build()?;
        Ok(Self { connection })
    }

    /// Invokes an action of a notification, as a click would, and closes it.
    pub fn invoke(&self, id: u32, action: &str) -> Result<()> {
        let iface = self
            .connection
            .object_server()
            .interface::<_, Service>(PATH)?;
        zbus::block_on(Service::action_invoked(iface.signal_emitter(), id, action))?;
        // Reason 2: dismissed by the user.
        zbus::block_on(Service::notification_closed(iface.signal_emitter(), id, 2))?;
        Ok(())
    }
}
