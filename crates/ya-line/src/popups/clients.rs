//! The application's connections to the X display, which tell at once whose a new window is.
//!
//! The display gives each program that connects a range of ids of its own, and every window the
//! program makes has its id from that range. So once one window is known to be the application's, by
//! the process it names, every other window of the same connection is, with nothing to ask the
//! display and nothing to read of the process. A range is given to another program once the one that
//! had it has gone, and its windows go with it: a connection is known for as long as one of the
//! windows it is known by lasts. Only a window whose end the watch hears of makes one known.

use std::collections::{HashMap, HashSet};

use x11rb::protocol::xproto::Window;

/// What the watch knows of one of the application's connections.
#[derive(Debug)]
struct Client {
    /// The windows it is known by, while they last.
    windows: HashSet<Window>,
    /// The program's image name, which a process keeps; `None` when it could not be read.
    image: Option<String>,
}

/// The application's connections the watch knows.
#[derive(Debug)]
pub struct Clients {
    /// The bits of an id that tell a connection's windows apart; the others are the connection's
    /// (`resource_id_mask` of the display's setup, the same for every connection).
    own_bits: u32,
    known: HashMap<u32, Client>,
}

impl Clients {
    /// None known yet, on a display that gives each connection the ids `own_bits` leaves it.
    pub fn new(own_bits: u32) -> Self {
        Self {
            own_bits,
            known: HashMap::new(),
        }
    }

    fn of(&self, window: Window) -> u32 {
        window & !self.own_bits
    }

    /// `window` is the application's, and so is everything else of its connection, whose program
    /// has the image name `image` reads.
    pub fn learn(&mut self, window: Window, image: impl FnOnce() -> Option<String>) {
        let client = self.known.entry(self.of(window)).or_insert_with(|| Client {
            windows: HashSet::new(),
            image: image(),
        });
        client.windows.insert(window);
    }

    /// `window` is gone, and with the last one its connection was known by, the connection.
    pub fn forget(&mut self, window: Window) {
        let of = self.of(window);
        if let Some(client) = self.known.get_mut(&of) {
            client.windows.remove(&window);
            if client.windows.is_empty() {
                self.known.remove(&of);
            }
        }
    }

    /// Whether `window` is of a connection known to be the application's.
    pub fn knows(&self, window: Window) -> bool {
        self.known.contains_key(&self.of(window))
    }

    /// The image name of the program that made `window`, when its connection is known.
    pub fn image(&self, window: Window) -> Option<&str> {
        self.known.get(&self.of(window))?.image.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the X servers of today share the ids out.
    const OWN_BITS: u32 = 0x001f_ffff;

    #[test]
    fn a_connection_is_known_by_any_of_its_windows_while_one_of_them_lasts() {
        let mut clients = Clients::new(OWN_BITS);
        assert!(!clients.knows(0x01c0_0011));
        clients.learn(0x01c0_0001, || Some("LINE.exe".to_owned()));
        clients.learn(0x01c0_0011, || panic!("the program is read once"));
        for window in [0x01c0_0001, 0x01c0_00ed, 0x01df_ffff] {
            assert!(clients.knows(window), "{window:#x}");
            assert_eq!(clients.image(window), Some("LINE.exe"), "{window:#x}");
        }
        // Another program's: the next connection's, and the one before it.
        for window in [0x01e0_0001, 0x01bf_ffff] {
            assert!(!clients.knows(window), "{window:#x}");
            assert_eq!(clients.image(window), None, "{window:#x}");
        }
        // A window it was never known by changes nothing as it goes.
        clients.forget(0x01c0_00ed);
        clients.forget(0x01e0_0001);
        clients.forget(0x01c0_0001);
        assert!(clients.knows(0x01c0_00ed));
        // The range may be another program's from here on.
        clients.forget(0x01c0_0011);
        assert!(!clients.knows(0x01c0_00ed));
        clients.learn(0x01c0_0002, || None);
        assert!(clients.knows(0x01c0_00ed));
        assert_eq!(clients.image(0x01c0_00ed), None);
    }
}
