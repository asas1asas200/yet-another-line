//! What the application's windows leave transparent, where the window manager knows no shapes.
//!
//! Wine gives a window that blends by its own alpha, as LINE's menus and lists do for the shadow in
//! their margin, the shape of what is not wholly transparent, and paints that alone. A desktop that
//! knows the shapes of X windows leaves out the rest. wlroots' window manager, sway's among them,
//! knows none and shows all of the window, and in the rest what the X server began the window with.
//! That is transparent when the window maps without a shape, as the server then paints its
//! background there, which Wine has transparent. A window that has its shape as it maps, as a list
//! shown a second time does, has nothing painted there: Xwayland 24.1, where it draws with the GPU,
//! begins it as a copy of the root window, which is black, and sway showed the list in a black
//! frame. Xwayland 26.1 begins it transparent.
//!
//! So the watch takes the shape away whenever Wine gives such a window one. The server paints the
//! window's background where the shape left it out, and the window maps without a shape the next
//! time. The shape goes to the window's input instead: a click on what is transparent goes to what
//! lies beneath, as it does on Windows. Wine has a window take input everywhere again each time it
//! shows it, so the watch keeps the shape, and gives it back to the input then. A window Wine lets
//! take no input at all goes on taking none, and one that is wholly transparent, whose shape is
//! empty, keeps it: it shows nothing, and must not begin to take the pointer.

use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};

use super::Watching;

/// The depth of a window with an alpha of its own.
const WITH_ALPHA: u8 = 32;

impl Watching {
    /// Has the display tell of each shape `window` is given from here on, with nothing asked of it.
    pub(super) fn follow_shape(&self, window: Window) {
        let _ = self.conn.shape_select_input(window, true);
        let _ = self.conn.flush();
    }

    /// Takes the shape of each window that is there as the watch begins, as when a Supervisor
    /// started again takes the Session over.
    pub(super) fn take_shapes_there(&mut self) {
        if !self.options.take_shapes {
            return;
        }
        // The display keeps regions only for a client that asked which version it has.
        if let Ok(version) = self.conn.xfixes_query_version(5, 0) {
            let _ = version.reply();
        }
        for window in self.windows_there() {
            self.follow_shape(window);
            self.take_shape(window);
        }
    }

    pub(super) fn shape_event(&mut self, event: &Event) {
        match event {
            // It may have its shape already: Wine gives it one within a millisecond of making it.
            Event::CreateNotify(ev) if ev.parent == self.root => self.take_shape(ev.window),
            Event::ShapeNotify(ev) if ev.shape_kind == SK::BOUNDING && ev.shaped => {
                self.take_shape(ev.affected_window);
            }
            Event::ShapeNotify(ev) if ev.shape_kind == SK::INPUT && !ev.shaped => {
                self.shape_input(ev.affected_window);
                let _ = self.conn.flush();
            }
            Event::DestroyNotify(ev) => {
                if let Some(shape) = self.shapes.remove(&ev.window) {
                    let _ = self.conn.xfixes_destroy_region(shape);
                }
            }
            _ => {}
        }
    }

    /// Takes the shape from `window`, at the top level, and gives it to the window's input, when the
    /// window is of the application's, has an alpha of its own and a shape that is not empty. The
    /// watch hears of its end, managed or not: wlroots' window manager leaves every window at the
    /// top level.
    fn take_shape(&mut self, window: Window) {
        // Every question first, then every answer: one round trip.
        let geometry = self.conn.get_geometry(window).ok();
        let shape = self.conn.shape_query_extents(window).ok();
        let input = self.conn.shape_get_rectangles(window, SK::INPUT).ok();
        let pid = self
            .conn
            .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
            .ok();
        let geometry = geometry.and_then(|c| c.reply().ok());
        let shape = shape.and_then(|c| c.reply().ok());
        let input = input.and_then(|c| c.reply().ok());
        let pid = pid
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next());
        let (Some(geometry), Some(shape), Some(input)) = (geometry, shape, input) else {
            return;
        };
        let shaped = shape.bounding_shaped
            && shape.bounding_shape_extents_width > 0
            && shape.bounding_shape_extents_height > 0;
        if geometry.depth != WITH_ALPHA || !shaped {
            return;
        }
        // A window that names no process yet may name one by its next shape.
        if !pid.is_some_and(|pid| self.ours(window, pid)) {
            return;
        }
        let Ok(taken) = self.conn.generate_id() else {
            return;
        };
        let conn = &self.conn;
        let _ = conn.xfixes_create_region_from_window(taken, window, SK::BOUNDING);
        if let Some(before) = self.shapes.insert(window, taken) {
            let _ = conn.xfixes_destroy_region(before);
        }
        if !input.rectangles.is_empty() {
            self.shape_input(window);
        }
        let _ = self
            .conn
            .shape_mask(SO::SET, SK::BOUNDING, window, 0, 0, x11rb::NONE);
        let _ = self.conn.flush();
    }

    /// Has `window` take input where the shape was that the watch took from it.
    fn shape_input(&self, window: Window) {
        if let Some(shape) = self.shapes.get(&window) {
            let conn = &self.conn;
            let _ = conn.xfixes_set_window_shape_region(window, SK::INPUT, 0, 0, *shape);
        }
    }
}
