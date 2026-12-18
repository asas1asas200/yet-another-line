//! The control interface: a TCP server on the loopback interface. Wine maps it onto the Host's
//! loopback interface, so a test on the Host connects to it directly. One command per line, one
//! answer per line, a JSON object with `ok` and, on failure, `error`. The commands are carried out
//! on the window thread; `docs/stand-in.md` lists them.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use stand_in_common::{CONTROL_PORT_VAR, control_port_file};

/// The message that tells the window thread commands are waiting in the queue. It carries
/// nothing: another program that posts it only makes the window thread look at the queue.
pub const WM_CONTROL: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 2;

/// The window that receives commands, as a number so threads can share it.
static TARGET: AtomicUsize = AtomicUsize::new(0);
/// Commands received whose answer has not been written yet.
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
/// Commands waiting for the window thread.
static QUEUE: Mutex<VecDeque<Request>> = Mutex::new(VecDeque::new());

/// One command on its way to the window thread, and where its answer goes.
#[derive(Debug)]
pub struct Request {
    /// The command line as received.
    pub command: String,
    /// Where the answer goes.
    pub reply: Sender<String>,
}

/// Starts the server; commands go to `window`. The port is `YA_LINE_STANDIN_CONTROL_PORT` when set,
/// else one the system chooses; either way it is written to `control.port` in the Stand-in's
/// data directory.
pub fn start(window: windows_sys::Win32::Foundation::HWND) -> std::io::Result<u16> {
    TARGET.store(window as usize, Ordering::SeqCst);
    let port: u16 = std::env::var(CONTROL_PORT_VAR)
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let port = listener.local_addr()?.port();
    let file = control_port_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&file, port.to_string())?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
    Ok(port)
}

fn serve(stream: TcpStream) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    for line in BufReader::new(stream).lines() {
        let Ok(command) = line else { return };
        // Only the line's end is removed: an argument keeps its spaces.
        let command = command.trim_end_matches('\r').to_owned();
        if command.trim().is_empty() {
            continue;
        }
        IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        let answer = ask(command);
        let written = writer.write_all(format!("{answer}\n").as_bytes()).is_ok();
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        if !written {
            return;
        }
    }
}

/// Waits, at most `limit`, until every command received has been answered: the Stand-in ends
/// only after the answer to `exit` is on its way.
pub fn drain(limit: Duration) {
    let end = Instant::now() + limit;
    while IN_FLIGHT.load(Ordering::SeqCst) > 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Hands a command to the window thread and waits for its answer.
fn ask(command: String) -> String {
    let (reply, answer) = channel();
    let window = TARGET.load(Ordering::SeqCst) as windows_sys::Win32::Foundation::HWND;
    {
        let Ok(mut queue) = QUEUE.lock() else {
            return error("the command queue is broken");
        };
        queue.push_back(Request { command, reply });
        // SAFETY: posting a message without pointers to a window of this process.
        if unsafe { PostMessageW(window, WM_CONTROL, 0, 0) } == 0 {
            queue.pop_back();
            return error("the window thread does not answer");
        }
    }
    answer
        .recv_timeout(Duration::from_secs(20))
        .unwrap_or_else(|_| error("the window thread did not answer in time"))
}

/// The next command waiting for the window thread.
pub fn next() -> Option<Request> {
    QUEUE.lock().ok()?.pop_front()
}

/// A JSON string literal.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A failed command's answer.
pub fn error(why: &str) -> String {
    format!("{{\"ok\":false,\"error\":{}}}", quote(why))
}
