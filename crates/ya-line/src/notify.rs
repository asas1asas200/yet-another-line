//! Native notifications (ADR 0006): the Supervisor's, through the Host's notification service
//! (`org.freedesktop.Notifications`). One says only that something arrived, under the
//! application's name and ya-line's icon, never who sent it or what it says; clicking it shows the
//! application.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::zvariant::{StructureBuilder, Value};

use crate::tray::menu::{self, Entry, Language};

/// The setting that says how new messages announce themselves.
pub const SETTING: &str = "notifications.mode";
/// The notification service's name on the session bus.
pub const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// How long a call to the notification service may wait: one that hangs must not hold up the
/// Supervisor.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// ya-line's icon, the Launcher window's own (`launcher/src-tauri/icons`), as a PNG.
const ICON: &[u8] = include_bytes!("../../../launcher/src-tauri/icons/128x128.png");

/// How new messages announce themselves (`notifications.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The application's own Popups only, as it shows them.
    Popups,
    /// Native notifications only: the application's Popups are hidden as they come.
    Native,
    /// Both.
    Both,
}

impl Mode {
    /// Every mode's name, as the setting takes it.
    pub const NAMES: &'static [&'static str] = &["popups", "native", "both"];

    /// The mode a setting's value names; the default, Popups, for anything else.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "native" => Mode::Native,
            "both" => Mode::Both,
            _ => Mode::Popups,
        }
    }

    /// Whether Native notifications are sent.
    pub fn native(self) -> bool {
        self != Mode::Popups
    }

    /// Whether the application's own Popups show.
    pub fn popups(self) -> bool {
        self != Mode::Native
    }
}

/// What a Native notification says, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    /// The application's name.
    pub summary: String,
    /// That something arrived, and nothing more.
    pub body: String,
    /// The label of its action, which shows the application.
    pub show: String,
}

/// What a Native notification says in `language`, for `application`.
pub fn words(language: Language, application: &str) -> Words {
    let body = match language {
        Language::En => "Something new has arrived.",
        Language::Ja => "新しいお知らせが届きました。",
        Language::ZhTw => "有新的內容送達。",
    };
    Words {
        summary: application.to_owned(),
        body: body.to_owned(),
        show: menu::label(language, Entry::Show, application),
    }
}

/// A Runtime the Compatibility list recommends, in `language`'s words, as the Launcher window names
/// it: its Wine version, with the revision of ya-line's fixes that its identifier ends in, which
/// tells two Runtimes of one Wine version apart (`kron4ek-11.21-wow64-ya-line5`: "Wine 11.21
/// (ya-line5)").
pub fn runtime_name(language: Language, id: &str, wine: &str) -> String {
    let revision = id
        .rsplit_once("-ya-line")
        .map(|(_, number)| number)
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    match (revision, language) {
        (None, _) => format!("Wine {wine}"),
        (Some(number), Language::En) => format!("Wine {wine} (ya-line{number})"),
        (Some(number), Language::Ja | Language::ZhTw) => format!("Wine {wine}（ya-line{number}）"),
    }
}

/// What the Native notification of a Runtime update says in `language`: that the Compatibility
/// list recommends the Runtime `runtime` names, as [`runtime_name`] gives it, and that ya-line's
/// window updates to it; its action opens that window.
pub fn runtime_words(language: Language, runtime: &str) -> Words {
    let body = match language {
        Language::En => {
            format!("The Compatibility list recommends {runtime}. Open ya-line to update to it.")
        }
        Language::Ja => {
            format!("互換性リストは {runtime} を推奨しています。ya-line を開いて更新できます。")
        }
        Language::ZhTw => format!("相容性清單建議使用 {runtime}。開啟 ya-line 即可更新。"),
    };
    Words {
        summary: "ya-line".to_owned(),
        body,
        show: menu::label(language, Entry::Open, ""),
    }
}

/// ya-line's icon, read from its PNG: its width and height, and its pixels as red, green, blue and
/// alpha, a byte each, row by row; `None` when it cannot be read.
pub fn icon_rgba() -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(ICON));
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return None;
    }
    pixels.truncate(frame.buffer_size());
    Some((frame.width, frame.height, pixels))
}

/// ya-line's icon as the protocol's `image-data` hint carries a picture: width, height, bytes a
/// row, whether it has alpha, bits a sample, samples a pixel, and the pixels; `None` when it cannot
/// be read, and the notification then goes without it.
fn icon() -> Option<Value<'static>> {
    let (width, height, pixels) = icon_rgba()?;
    let structure = StructureBuilder::new()
        .add_field(i32::try_from(width).ok()?)
        .add_field(i32::try_from(height).ok()?)
        .add_field(i32::try_from(width.checked_mul(4)?).ok()?)
        .add_field(true)
        .add_field(8i32)
        .add_field(4i32)
        .add_field(pixels)
        .build()
        .ok()?;
    Some(Value::Structure(structure))
}

/// A connection to the notification service, which sends Native notifications and follows the
/// clicks on its own. Dropping it stops following them.
pub struct Notifier {
    connection: Connection,
    /// The notifications it sent: the unique bus name of the service that took each, and the
    /// number that service gave it. A service that starts again numbers anew.
    sent: Arc<Mutex<Vec<(String, u32)>>>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    icon: Option<Value<'static>>,
}

impl std::fmt::Debug for Notifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notifier").finish_non_exhaustive()
    }
}

impl Notifier {
    /// Connects to the session bus at `bus` (the one the environment names for `None`); `clicked`
    /// is told, from a thread of the notifier's, each time the user clicks one of its
    /// notifications. It must not wait for anything itself.
    pub fn start(bus: Option<&str>, clicked: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let failed = |e: zbus::Error| format!("the session bus: {e}");
        let connection = crate::bus::builder(bus)
            .and_then(|builder| crate::bus::connect(builder.method_timeout(CALL_TIMEOUT)))
            .map_err(failed)?;
        // From the notification service alone: another client could send the signal too.
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(NAME)
            .and_then(|b| b.interface(NAME))
            .and_then(|b| b.member("ActionInvoked"))
            .map(|b| b.build())
            .map_err(failed)?;
        let messages = MessageIterator::for_match_rule(rule, &connection, None).map_err(failed)?;
        let sent = Arc::new(Mutex::new(Vec::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let thread = {
            let (sent, stopping) = (Arc::clone(&sent), Arc::clone(&stopping));
            std::thread::spawn(move || {
                for message in messages {
                    if stopping.load(Ordering::SeqCst) {
                        return;
                    }
                    let Ok(message) = message else {
                        continue;
                    };
                    let Ok((id, action)) = message.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    let Some(from) = message.header().sender().map(ToString::to_string) else {
                        continue;
                    };
                    let ours = sent
                        .lock()
                        .map(|sent| sent.iter().any(|(by, number)| *by == from && *number == id))
                        .unwrap_or(false);
                    if ours && action == "default" {
                        clicked();
                    }
                }
            })
        };
        Ok(Self {
            connection,
            sent,
            stopping,
            thread: Some(thread),
            icon: icon(),
        })
    }

    /// Sends one Native notification with `words`, and gives the service's number for it.
    pub fn send(&self, words: &Words) -> Result<u32, String> {
        let failed = |e: zbus::Error| format!("the notification service: {e}");
        let proxy = Proxy::new(&self.connection, NAME, PATH, NAME).map_err(failed)?;
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("urgency", Value::U8(1));
        if let Some(icon) = &self.icon {
            hints.insert("image-data", icon.try_clone().map_err(|e| e.to_string())?);
        }
        let actions = ["default", words.show.as_str()];
        let reply = proxy
            .call_method(
                "Notify",
                &(
                    "ya-line",
                    0u32,
                    "",
                    words.summary.as_str(),
                    words.body.as_str(),
                    &actions[..],
                    hints,
                    -1i32,
                ),
            )
            .map_err(failed)?;
        let id: u32 = reply.body().deserialize().map_err(failed)?;
        let by = reply
            .header()
            .sender()
            .map(ToString::to_string)
            .unwrap_or_default();
        if let Ok(mut sent) = self.sent.lock() {
            sent.push((by, id));
            // A Session sends few; the oldest are long gone from the screen.
            let excess = sent.len().saturating_sub(64);
            sent.drain(..excess);
        }
        Ok(id)
    }
}

impl Drop for Notifier {
    /// Stops following clicks: the thread that waits for them ends with the connection, or at the
    /// next message; nobody waits for it.
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        let _ = self.connection.clone().close();
        drop(self.thread.take());
    }
}

/// Asks, every [`SERVICE_LOOK`] on a thread of its own, whether a notification service serves the
/// session bus, so that whoever reads the answer never waits on the bus. Dropping it stops it, and
/// does not wait for its thread, which a bus that never answers holds.
pub struct ServiceWatch {
    value: Arc<Mutex<&'static str>>,
    /// The thread ends once this is gone.
    _watching: Sender<()>,
}

impl std::fmt::Debug for ServiceWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceWatch")
            .field("now", &self.now())
            .finish_non_exhaustive()
    }
}

/// How often [`ServiceWatch`] asks.
const SERVICE_LOOK: Duration = Duration::from_secs(2);
/// How long whoever starts a [`ServiceWatch`] waits for its first answer.
const FIRST_ANSWER: Duration = Duration::from_secs(2);

impl ServiceWatch {
    /// Starts asking the session bus at `bus` (the one the environment names for `None`). It
    /// returns with the first answer, or without one when the bus does not give it soon.
    pub fn start(bus: Option<String>) -> Self {
        let value = Arc::new(Mutex::new(crate::status::notifications::UNKNOWN));
        let answer = Arc::clone(&value);
        let (told, first) = channel();
        let (watching, dropped) = channel::<()>();
        let watch = move || {
            let mut connection = None;
            loop {
                let now = Self::ask(bus.as_deref(), &mut connection);
                if let Ok(mut answer) = answer.lock() {
                    *answer = now;
                }
                let _ = told.send(());
                if dropped.recv_timeout(SERVICE_LOOK) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        };
        let _ = std::thread::Builder::new()
            .name("service-watch".into())
            .spawn(watch);
        let _ = first.recv_timeout(FIRST_ANSWER);
        Self {
            value,
            _watching: watching,
        }
    }

    /// Whether a notification service serves the bus, on `connection`, made anew when it is
    /// missing or failed: a value of the status's `notifications` key. A new connection has no
    /// time limit, as each one given up would leave a thread behind ([`crate::bus::connect`]).
    fn ask(bus: Option<&str>, connection: &mut Option<Connection>) -> &'static str {
        if connection.is_none() {
            *connection = crate::bus::builder(bus)
                .and_then(|builder| builder.method_timeout(CALL_TIMEOUT).build())
                .ok();
        }
        let served = connection.as_ref().map(|c| crate::bus::served(c, NAME));
        if matches!(served, Some(Err(_))) {
            *connection = None;
        }
        crate::status::notifications::of(served.and_then(Result::ok))
    }

    /// The last answer: a value of the status's `notifications` key.
    pub fn now(&self) -> &'static str {
        self.value
            .lock()
            .map_or(crate::status::notifications::UNKNOWN, |now| *now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_is_read_from_the_setting_and_popups_by_default() {
        assert_eq!(Mode::from_setting("popups"), Mode::Popups);
        assert_eq!(Mode::from_setting("native"), Mode::Native);
        assert_eq!(Mode::from_setting("both"), Mode::Both);
        assert_eq!(Mode::from_setting("loud"), Mode::Popups);
        assert!(!Mode::Popups.native() && Mode::Popups.popups());
        assert!(Mode::Native.native() && !Mode::Native.popups());
        assert!(Mode::Both.native() && Mode::Both.popups());
    }

    #[test]
    fn the_service_watch_sleeps_between_its_looks() {
        let _watch = ServiceWatch::start(Some("unix:path=/nonexistent".into()));
        let wakeups = || -> u128 {
            let thread = std::fs::read_dir("/proc/self/task")
                .unwrap()
                .map(|thread| thread.unwrap().path())
                .find(|thread| {
                    std::fs::read_to_string(thread.join("comm"))
                        .is_ok_and(|name| name == "service-watch\n")
                });
            std::fs::read_to_string(thread.unwrap().join("status"))
                .unwrap()
                .lines()
                .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))
                .and_then(|count| count.trim().parse().ok())
                .unwrap()
        };
        let (before, since) = (wakeups(), std::time::Instant::now());
        std::thread::sleep(SERVICE_LOOK / 4);
        let woken = wakeups() - before;
        assert!(woken < since.elapsed().as_millis() / 200, "{woken} wakeups");
    }

    #[test]
    fn a_notification_says_only_that_something_arrived_in_each_language() {
        for language in [Language::En, Language::Ja, Language::ZhTw] {
            let words = words(language, "Stand-in");
            assert_eq!(words.summary, "Stand-in");
            assert!(!words.body.is_empty());
            assert!(words.show.contains("Stand-in"), "{words:?}");
        }
        assert_eq!(words(Language::En, "LINE").show, "Show LINE");
    }

    #[test]
    fn a_runtime_is_named_by_its_wine_and_its_revision_of_ya_lines_fixes() {
        let id = "kron4ek-11.21-wow64-ya-line5";
        assert_eq!(
            runtime_name(Language::En, id, "11.21"),
            "Wine 11.21 (ya-line5)"
        );
        assert_eq!(
            runtime_name(Language::ZhTw, id, "11.21"),
            "Wine 11.21（ya-line5）"
        );
        assert_eq!(
            runtime_name(Language::Ja, id, "11.21"),
            "Wine 11.21（ya-line5）"
        );
        assert_eq!(
            runtime_name(Language::En, "kron4ek-11.21-wow64-ya-line12", "11.21"),
            "Wine 11.21 (ya-line12)"
        );
        for plain in [
            "kron4ek-11.21-wow64",
            "kron4ek-11.21-wow64-ya-line",
            "x-ya-line5b",
        ] {
            assert_eq!(
                runtime_name(Language::En, plain, "11.21"),
                "Wine 11.21",
                "{plain}"
            );
        }
    }

    #[test]
    fn a_runtime_update_is_told_by_ya_line_with_an_action_that_opens_its_window() {
        for language in [Language::En, Language::Ja, Language::ZhTw] {
            let words = runtime_words(language, "Wine 11.21 (ya-line5)");
            assert_eq!(words.summary, "ya-line");
            assert!(words.body.contains("Wine 11.21 (ya-line5)"), "{words:?}");
            assert_eq!(words.show, menu::label(language, Entry::Open, ""));
        }
        assert_eq!(
            runtime_words(Language::En, "Wine 11.21").show,
            "Open ya-line"
        );
    }

    #[test]
    fn ya_lines_icon_is_read_as_a_picture_with_alpha() {
        let Some(Value::Structure(icon)) = icon() else {
            panic!("ya-line's icon could not be read");
        };
        let fields = icon.fields();
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[0], Value::I32(128));
        assert_eq!(fields[1], Value::I32(128));
        assert_eq!(fields[2], Value::I32(128 * 4));
        assert_eq!(fields[3], Value::Bool(true));
    }
}
