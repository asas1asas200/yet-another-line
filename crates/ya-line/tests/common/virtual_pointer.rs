//! A pointer of a Wayland compositor's own, sway's, for a test to drive as a user's mouse would: a
//! virtual pointer device (`wlr-virtual-pointer-unstable-v1`) made through the Wayland protocol,
//! spoken here over the compositor's socket without a library. X's input moves no pointer of the
//! compositor's, which routes a press itself and follows its own pointer as it resizes a window; a
//! Bench's sway has no input device of its own, and gets one in this.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// `wl_display`, which every client has as object 1.
const DISPLAY: u32 = 1;
/// The objects the client makes, in the order it makes them.
const REGISTRY: u32 = 2;
const FIRST_SYNC: u32 = 3;
const SEAT: u32 = 4;
const MANAGER: u32 = 5;
const POINTER: u32 = 6;
const SECOND_SYNC: u32 = 7;

/// The evdev codes of the buttons.
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;

/// A virtual pointer on the compositor's seat, which puts its absolute places on a layout `width`
/// by `height`. Dropping it removes the device.
pub struct VirtualPointer {
    stream: UnixStream,
    width: u32,
    height: u32,
    began: Instant,
}

/// An argument of a request, as the wire carries it.
enum Arg<'a> {
    Uint(u32),
    Int(i32),
    Fixed(f64),
    Str(&'a str),
}

fn encode(args: &[Arg]) -> Vec<u8> {
    let mut body = Vec::new();
    for arg in args {
        match arg {
            Arg::Uint(value) => body.extend_from_slice(&value.to_le_bytes()),
            Arg::Int(value) => body.extend_from_slice(&value.to_le_bytes()),
            // 24.8 fixed point.
            Arg::Fixed(value) => {
                body.extend_from_slice(&((value * 256.0).round() as i32).to_le_bytes())
            }
            Arg::Str(text) => {
                let length = u32::try_from(text.len() + 1).expect("a short string");
                body.extend_from_slice(&length.to_le_bytes());
                body.extend_from_slice(text.as_bytes());
                body.push(0);
                while body.len() % 4 != 0 {
                    body.push(0);
                }
            }
        }
    }
    body
}

fn u32_at(body: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?))
}

/// A string argument at `at` in an event's body, with where the next argument starts.
fn str_at(body: &[u8], at: usize) -> Option<(String, usize)> {
    let length = usize::try_from(u32_at(body, at)?).ok()?;
    let bytes = body.get(at + 4..at + 4 + length)?;
    let text = String::from_utf8_lossy(bytes.strip_suffix(&[0]).unwrap_or(bytes)).into_owned();
    Some((text, at + 4 + length.div_ceil(4) * 4))
}

impl VirtualPointer {
    /// Connects to the compositor at `socket` and makes a virtual pointer on its seat.
    pub fn connect(socket: &Path, width: u32, height: u32) -> Result<Self, String> {
        let stream =
            UnixStream::connect(socket).map_err(|e| format!("{}: {e}", socket.display()))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        let mut pointer = Self {
            stream,
            width,
            height,
            began: Instant::now(),
        };
        // The globals, then a round trip that ends once every one was told.
        pointer.send(DISPLAY, 1, &[Arg::Uint(REGISTRY)])?;
        pointer.send(DISPLAY, 0, &[Arg::Uint(FIRST_SYNC)])?;
        let mut seat = None;
        let mut manager = None;
        pointer.read_until(FIRST_SYNC, |object, opcode, body| {
            if object != REGISTRY || opcode != 0 {
                return;
            }
            let (Some(name), Some((interface, next))) = (u32_at(body, 0), str_at(body, 4)) else {
                return;
            };
            let version = u32_at(body, next).unwrap_or(1);
            match interface.as_str() {
                "wl_seat" => seat = Some((name, version)),
                "zwlr_virtual_pointer_manager_v1" => manager = Some((name, version)),
                _ => {}
            }
        })?;
        let (seat_name, seat_version) = seat.ok_or("the compositor has no seat")?;
        let (manager_name, manager_version) =
            manager.ok_or("the compositor makes no virtual pointers")?;
        if manager_version < 2 {
            return Err("the compositor's virtual pointers have no wheel steps".into());
        }
        pointer.send(
            REGISTRY,
            0,
            &[
                Arg::Uint(seat_name),
                Arg::Str("wl_seat"),
                Arg::Uint(seat_version.min(5)),
                Arg::Uint(SEAT),
            ],
        )?;
        pointer.send(
            REGISTRY,
            0,
            &[
                Arg::Uint(manager_name),
                Arg::Str("zwlr_virtual_pointer_manager_v1"),
                Arg::Uint(2),
                Arg::Uint(MANAGER),
            ],
        )?;
        pointer.send(MANAGER, 0, &[Arg::Uint(SEAT), Arg::Uint(POINTER)])?;
        pointer.send(DISPLAY, 0, &[Arg::Uint(SECOND_SYNC)])?;
        pointer.read_until(SECOND_SYNC, |_, _, _| {})?;
        Ok(pointer)
    }

    fn send(&mut self, object: u32, opcode: u16, args: &[Arg]) -> Result<(), String> {
        let body = encode(args);
        let size = u32::try_from(8 + body.len()).expect("a short request");
        let mut message = Vec::with_capacity(8 + body.len());
        message.extend_from_slice(&object.to_le_bytes());
        message.extend_from_slice(&((size << 16) | u32::from(opcode)).to_le_bytes());
        message.extend_from_slice(&body);
        self.stream
            .write_all(&message)
            .map_err(|e| format!("the compositor's socket: {e}"))
    }

    /// Reads events until the callback `callback` is done, handing each other one to `each`; a
    /// protocol error the compositor tells ends it with the error.
    fn read_until(
        &mut self,
        callback: u32,
        mut each: impl FnMut(u32, u16, &[u8]),
    ) -> Result<(), String> {
        loop {
            let mut header = [0_u8; 8];
            self.stream
                .read_exact(&mut header)
                .map_err(|e| format!("the compositor's socket: {e}"))?;
            let object = u32::from_le_bytes(header[0..4].try_into().expect("four bytes"));
            let word = u32::from_le_bytes(header[4..8].try_into().expect("four bytes"));
            let (size, opcode) = ((word >> 16) as usize, (word & 0xffff) as u16);
            let mut body = vec![0_u8; size.saturating_sub(8)];
            self.stream
                .read_exact(&mut body)
                .map_err(|e| format!("the compositor's socket: {e}"))?;
            if object == DISPLAY && opcode == 0 {
                let message = str_at(&body, 8).map(|(text, _)| text).unwrap_or_default();
                return Err(format!(
                    "the compositor refused object {}, error {}: {message}",
                    u32_at(&body, 0).unwrap_or(0),
                    u32_at(&body, 4).unwrap_or(0)
                ));
            }
            if object == callback && opcode == 0 {
                return Ok(());
            }
            each(object, opcode, &body);
        }
    }

    /// Milliseconds since the pointer was made, the time its events carry.
    fn now(&self) -> u32 {
        u32::try_from(self.began.elapsed().as_millis()).unwrap_or(u32::MAX)
    }

    fn frame(&mut self) -> Result<(), String> {
        self.send(POINTER, 4, &[])
    }

    /// Puts the pointer at `x`, `y` of the layout, by way of the middle of that pixel, so that it
    /// moves within the window there before it is pressed, as a mouse does. XWayland (23.2.6) takes
    /// a press that follows the pointer's entry into a window at once for one further on, by as
    /// much as the pointer moved to enter.
    pub fn put(&mut self, x: i32, y: i32) -> Result<(), String> {
        let place = |v: i32, extent: u32| u32::try_from(v.max(0)).unwrap_or(0).min(extent - 1);
        let (x, y) = (place(x, self.width), place(y, self.height));
        // In halves of a pixel.
        for half in [1, 0] {
            let time = self.now();
            let (width, height) = (2 * self.width, 2 * self.height);
            self.send(
                POINTER,
                1,
                &[
                    Arg::Uint(time),
                    Arg::Uint(2 * x + half),
                    Arg::Uint(2 * y + half),
                    Arg::Uint(width),
                    Arg::Uint(height),
                ],
            )?;
            self.frame()?;
        }
        Ok(())
    }

    /// Presses or releases a button, by its evdev code.
    pub fn button(&mut self, code: u32, pressed: bool) -> Result<(), String> {
        let time = self.now();
        self.send(
            POINTER,
            2,
            &[
                Arg::Uint(time),
                Arg::Uint(code),
                Arg::Uint(u32::from(pressed)),
            ],
        )?;
        self.frame()
    }

    /// Turns the wheel a step down.
    pub fn wheel(&mut self) -> Result<(), String> {
        let time = self.now();
        // A wheel, vertical, a step of 15 as a mouse's.
        self.send(POINTER, 5, &[Arg::Uint(0)])?;
        self.send(
            POINTER,
            7,
            &[Arg::Uint(time), Arg::Uint(0), Arg::Fixed(15.0), Arg::Int(1)],
        )?;
        self.frame()
    }
}

impl Drop for VirtualPointer {
    fn drop(&mut self) {
        let _ = self.send(POINTER, 8, &[]);
    }
}
