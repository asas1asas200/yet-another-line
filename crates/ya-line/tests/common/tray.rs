//! What the tray tests share: the items the Bench's StatusNotifierItem host has, with what each
//! shows, and a watch for windows of Wine's shell on the screen.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bench::fakes::sni::pictures;
use bench::x11::XWindow;
use bench::{Bench, Fake};
use serde_json::Value;
use x11rb::protocol::xproto::ConnectionExt as _;
use ya_line::profile::{IconImage, Profile};

/// How often the display is looked at for windows of Wine's shell.
pub const SAMPLE: Duration = Duration::from_millis(20);

/// The items registered at the StatusNotifierItem host now, in the order they came. A host that
/// stopped took its items with it; one started again begins with none.
pub fn items(bench: &Bench) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for event in bench.recorded(Fake::Sni) {
        let item = event["item"].as_str().map(str::to_owned);
        match (event["event"].as_str(), item) {
            (Some("registered"), Some(item)) => {
                items.retain(|i| *i != item);
                items.push(item);
            }
            (Some("unregistered"), Some(item)) => items.retain(|i| *i != item),
            (Some("stopped"), _) => items.clear(),
            _ => {}
        }
    }
    items
}

/// What a watch saw.
pub struct Seen {
    /// The windows of Wine's shell on the screen that were no icon, with when each was first seen.
    pub windows: Vec<(XWindow, Instant)>,
    pub samples: u32,
    pub failures: u32,
}

/// Looks at the display every `SAMPLE`, from its start to its end, for windows of Wine's shell
/// (`explorer.exe`) shown on the screen that are no icon: its stand-alone tray window, tooltips,
/// balloons. Icon windows, which carry `_XEMBED_INFO`, are left out, docked or not: one that a
/// tray which went put back on the root window shows there until Wine docks it again, and is not
/// counted. A window shown for less than a sample can be missed.
pub struct Watch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Seen>>,
}

impl Watch {
    pub fn start(bench: &Bench) -> Self {
        let display = bench.display().to_owned();
        let screen = bench.screen_size().expect("the screen's size");
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let (conn, _) = x11rb::connect(Some(&display)).expect("the display");
                let xembed_info = conn
                    .intern_atom(false, b"_XEMBED_INFO")
                    .expect("an atom")
                    .reply()
                    .expect("an atom")
                    .atom;
                // Whether a window is no icon; `None` when it went before it could be asked, as
                // an icon window does when Wine makes it anew.
                let no_icon = |window: u32| {
                    conn.get_property(false, window, xembed_info, xembed_info, 0, 2)
                        .ok()
                        .and_then(|c| c.reply().ok())
                        .map(|r| r.value_len == 0)
                };
                let mut seen = Seen {
                    windows: Vec::new(),
                    samples: 0,
                    failures: 0,
                };
                while !stop.load(Ordering::SeqCst) {
                    match bench::x11::windows(&display) {
                        Ok(windows) => {
                            seen.samples += 1;
                            for window in windows {
                                let shell = window
                                    .class
                                    .as_deref()
                                    .is_some_and(|c| c.eq_ignore_ascii_case("explorer.exe"));
                                if shell
                                    && window.viewable
                                    && window.on_screen(screen)
                                    && !seen.windows.iter().any(|(w, _)| w.id == window.id)
                                    && no_icon(window.id) == Some(true)
                                {
                                    seen.windows.push((window, Instant::now()));
                                }
                            }
                        }
                        Err(_) => seen.failures += 1,
                    }
                    std::thread::sleep(SAMPLE);
                }
                seen
            })
        };
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Ends the watch. It must have looked, and always succeeded.
    pub fn end(mut self, bench: &Bench) -> Seen {
        self.stop.store(true, Ordering::SeqCst);
        let seen = self
            .thread
            .take()
            .expect("a watch")
            .join()
            .expect("the watch ends");
        assert!(
            seen.samples >= 10 && seen.failures == 0,
            "the watch looked {} times and failed {} times; {:?}",
            seen.samples,
            seen.failures,
            bench.ended_programs()
        );
        seen
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// What the StatusNotifierItem host that runs now recorded: what a host that stopped before it
/// recorded is left out, since an item keeps its id when a host that starts again takes it.
fn since_the_host_started(bench: &Bench) -> Vec<Value> {
    let recorded = bench.recorded(Fake::Sni);
    let start = recorded
        .iter()
        .rposition(|e| e["event"] == "stopped")
        .map_or(0, |at| at + 1);
    recorded.into_iter().skip(start).collect()
}

/// The latest snapshot the StatusNotifierItem host that runs now took of `item` that it could
/// read.
pub fn snapshot(bench: &Bench, item: &str) -> Option<Value> {
    since_the_host_started(bench)
        .into_iter()
        .rev()
        .find(|e| e["event"] == "snapshot" && e["item"] == item && e.get("error").is_none())
}

/// The signals `item` sent the StatusNotifierItem host that runs now, in order: each one's name
/// and its string argument, if it has one.
pub fn signals(bench: &Bench, item: &str) -> Vec<(String, Option<String>)> {
    since_the_host_started(bench)
        .iter()
        .filter(|e| e["event"] == "snapshot" && e["item"] == item)
        .filter_map(|e| {
            let signal = e["signal"].as_str()?.to_owned();
            Some((signal, e["signal_argument"].as_str().map(str::to_owned)))
        })
        .collect()
}

/// How many times `item` registered with the StatusNotifierItem host that runs now.
pub fn registrations(bench: &Bench, item: &str) -> usize {
    since_the_host_started(bench)
        .iter()
        .filter(|e| e["event"] == "registered" && e["item"] == item)
        .count()
}

/// The state the first picture of `snapshot` shows by `profile`'s tray rules; `None` when it has
/// no picture or no rule knows it.
pub fn picture_state(profile: &Profile, snapshot: &Value) -> Option<String> {
    let (width, height, argb) = pictures(&snapshot["icon"]).into_iter().next()?;
    let image = IconImage::from_argb(width, height, &argb);
    profile.tray_state(&image).map(|s| s.state.clone())
}
