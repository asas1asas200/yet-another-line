//! The Launcher window's adapter between the frontend and the `yal` command.
//!
//! It offers the frontend two operations, "run a command and stream its records" and "subscribe
//! to status", and contains no product logic: which command to run and what its lines mean is
//! decided by the frontend and by `yal` (ADR 0001).

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, RunEvent, State};

/// The variable that names the `yal` binary to run, for development and tests.
pub const YAL_BIN_VAR: &str = "YAL_BIN";

/// What travels on a channel to the frontend: a line of output, then the end of the output with
/// the exit status. Sending the end on the same channel keeps it behind every line.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
enum StreamMessage {
    Line { line: String },
    Exit { exit: Option<i32> },
}

/// Running status streams, by subscription id.
#[derive(Debug, Default)]
struct Subscriptions {
    next: AtomicU32,
    children: Mutex<HashMap<u32, Child>>,
}

impl Subscriptions {
    /// Ends one stream and returns its exit status, when it had one.
    fn end(&self, id: u32) -> Option<i32> {
        let child = self.children.lock().ok().and_then(|mut c| c.remove(&id));
        child.and_then(|mut child| {
            let _ = child.kill();
            child.wait().ok().and_then(|s| s.code())
        })
    }

    fn end_all(&self) {
        let ids: Vec<u32> = self
            .children
            .lock()
            .map(|c| c.keys().copied().collect())
            .unwrap_or_default();
        for id in ids {
            self.end(id);
        }
    }
}

/// The `yal` to run: the one `YAL_BIN` names, else the one beside this program, else `yal` on
/// the search path.
fn yal_path() -> PathBuf {
    if let Some(path) = std::env::var_os(YAL_BIN_VAR) {
        return path.into();
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("yal")));
    match beside {
        Some(path) if path.is_file() => path,
        _ => PathBuf::from("yal"),
    }
}

fn spawn(args: &[String]) -> Result<Child, String> {
    Command::new(yal_path())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("cannot run yal: {e}"))
}

/// Passes every line to the frontend until the output ends or the frontend is gone.
fn forward(stdout: ChildStdout, on_line: &Channel<StreamMessage>) {
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        if on_line.send(StreamMessage::Line { line }).is_err() {
            break;
        }
    }
}

/// Runs `yal` with `args` and streams its standard output line by line, then its exit status.
#[tauri::command]
async fn run(args: Vec<String>, on_line: Channel<StreamMessage>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut child = spawn(&args)?;
        if let Some(stdout) = child.stdout.take() {
            forward(stdout, &on_line);
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        let _ = on_line.send(StreamMessage::Exit {
            exit: status.code(),
        });
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Starts `yal status --watch` and streams its lines, and its end if it ends by itself; returns
/// the subscription's id.
#[tauri::command]
fn subscribe_status(
    app: AppHandle,
    on_line: Channel<StreamMessage>,
    subscriptions: State<'_, Subscriptions>,
) -> Result<u32, String> {
    let mut child = spawn(&["status".into(), "--watch".into()])?;
    let stdout = child.stdout.take();
    let id = subscriptions.next.fetch_add(1, Ordering::Relaxed);
    subscriptions
        .children
        .lock()
        .map_err(|e| e.to_string())?
        .insert(id, child);
    std::thread::spawn(move || {
        if let Some(stdout) = stdout {
            forward(stdout, &on_line);
        }
        // The stream ended: reap the process and say so.
        let status = app.state::<Subscriptions>().end(id);
        let _ = on_line.send(StreamMessage::Exit { exit: status });
    });
    Ok(id)
}

/// Ends a status subscription.
#[tauri::command]
fn unsubscribe(id: u32, subscriptions: State<'_, Subscriptions>) {
    subscriptions.end(id);
}

/// Opens the Launcher window and runs until it is closed.
///
/// # Panics
/// When the window system cannot be initialised.
pub fn start() {
    let app = tauri::Builder::default()
        .manage(Subscriptions::default())
        // A page that loads again starts its own subscriptions; end those of the page before.
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Started {
                webview.app_handle().state::<Subscriptions>().end_all();
            }
        })
        .invoke_handler(tauri::generate_handler![run, subscribe_status, unsubscribe])
        .build(tauri::generate_context!())
        .expect("the Launcher window could not start");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<Subscriptions>().end_all();
        }
    });
}
