//! The maps and unmaps of the windows at an X display's top level, with their times, as a client of
//! its own hears them: how long a window the Supervisor hides stays mapped.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bench::Bench;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt as _, EventMask};

/// How long a window the Supervisor hides, a Popup, a window it owns or a Shadow window, may stay
/// mapped: a moment, under the load of a full check.
pub const SHOWN_AT_MOST: Duration = Duration::from_millis(250);

/// The maps and unmaps of the windows at the display's top level, with their times, as a client of
/// its own hears them.
pub struct Maps {
    heard: Arc<Mutex<Vec<(Instant, u32, bool)>>>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Maps {
    pub fn start(bench: &Bench) -> Self {
        let (conn, screen) = x11rb::connect(Some(bench.display())).expect("the display");
        let root = conn.setup().roots[screen].root;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .expect("asked")
        .check()
        .expect("listening");
        let heard = Arc::new(Mutex::new(Vec::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let thread = {
            let (heard, stopping) = (Arc::clone(&heard), Arc::clone(&stopping));
            std::thread::spawn(move || {
                while !stopping.load(Ordering::SeqCst) {
                    while let Ok(Some(event)) = conn.poll_for_event() {
                        let now = Instant::now();
                        let mut heard = heard.lock().expect("the record");
                        match event {
                            Event::MapNotify(ev) if ev.event == root => {
                                heard.push((now, ev.window, true));
                            }
                            Event::UnmapNotify(ev) if ev.event == root => {
                                heard.push((now, ev.window, false));
                            }
                            _ => {}
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        Self {
            heard,
            stopping,
            thread: Some(thread),
        }
    }

    /// From now on only.
    pub fn clear(&self) {
        self.heard.lock().expect("the record").clear();
    }

    /// How long each window that was mapped and then unmapped stayed mapped, the longest first,
    /// and how many windows mapped in all.
    pub fn shown(&self) -> (Vec<Duration>, usize) {
        self.shown_of(|_| true)
    }

    /// As [`Maps::shown`], of the windows `pick` picks alone: those that mapped and were not
    /// unmapped since are the maps the durations lack.
    pub fn shown_of(&self, pick: impl Fn(u32) -> bool) -> (Vec<Duration>, usize) {
        let heard = self.heard.lock().expect("the record");
        let mut mapped: HashMap<u32, Instant> = HashMap::new();
        let mut shown = Vec::new();
        let mut maps = 0;
        for (at, window, map) in heard.iter().filter(|(_, window, _)| pick(*window)) {
            if *map {
                maps += 1;
                mapped.insert(*window, *at);
            } else if let Some(since) = mapped.remove(window) {
                shown.push(at.duration_since(since));
            }
        }
        shown.sort_unstable_by(|a, b| b.cmp(a));
        (shown, maps)
    }
}

impl Drop for Maps {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
