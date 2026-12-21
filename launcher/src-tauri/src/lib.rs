//! The Launcher window's adapter between the frontend and the `ya-line` command.
//!
//! It offers the frontend two operations, "run a command and stream its records" and "subscribe
//! to status", and contains no product logic: which command to run and what its lines mean is
//! decided by the frontend and by `ya-line` (ADR 0001). Besides, it reaches the two things of the
//! desktop a page cannot, for the Diagnostic report: the clipboard, and the file
//! chooser that asks where to save a text; and it ends the window, once an update has opened the
//! new version's.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, RunEvent, State};

/// The variable that names the `ya-line` binary to run, for development and tests.
pub const YA_LINE_BIN_VAR: &str = "YA_LINE_BIN";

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

/// The `ya-line` to run: the one `YA_LINE_BIN` names, else the one beside this program, else
/// `ya-line` on the search path.
fn ya_line_path() -> PathBuf {
    if let Some(path) = std::env::var_os(YA_LINE_BIN_VAR) {
        return path.into();
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("ya-line")));
    match beside {
        Some(path) if path.is_file() => path,
        _ => PathBuf::from("ya-line"),
    }
}

fn spawn(args: &[String]) -> Result<Child, String> {
    Command::new(ya_line_path())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("cannot run ya-line: {e}"))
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

/// Runs `ya-line` with `args` and streams its standard output line by line, then its exit status.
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

/// Starts `ya-line status --watch` and streams its lines, and its end if it ends by itself; returns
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

/// Puts `text` on the desktop's clipboard, from the window's GTK, on its main thread. The window
/// owns the clipboard's content while it runs, as X11 has it; a clipboard manager keeps it once
/// the window closes, as GTK asks it to.
#[tauri::command]
fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.run_on_main_thread(move || {
        let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        clipboard.set_text(&text);
        clipboard.store();
    })
    .map_err(|e| e.to_string())
}

/// Closes the window and ends the program, as the window asks after an update once the window of
/// the new version was opened (`ya-line update relaunch`). The status subscriptions end as at any
/// exit.
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// The words of the save dialog, in the window's language.
#[derive(Debug, Clone, Deserialize)]
struct SaveLabels {
    title: String,
    accept: String,
    cancel: String,
    name: String,
}

/// Asks where to save `text` with GTK's file chooser, over the window, opened on the Documents
/// folder, else the home folder, never on the window's working directory, which in the AppImage is
/// inside the read-only image; and writes the text there: `true` once written, `false` when the
/// user cancelled. A failure says why, in a few words without the path.
#[tauri::command]
async fn save_text(app: AppHandle, text: String, labels: SaveLabels) -> Result<bool, String> {
    let (send, chosen) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let parent = handle
            .get_webview_window("main")
            .and_then(|window| window.gtk_window().ok());
        let dialog = gtk::FileChooserNative::new(
            Some(&labels.title),
            parent.as_ref(),
            gtk::FileChooserAction::Save,
            Some(&labels.accept),
            Some(&labels.cancel),
        );
        dialog.set_do_overwrite_confirmation(true);
        let folder = gtk::glib::user_special_dir(gtk::glib::UserDirectory::Documents)
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(gtk::glib::home_dir);
        dialog.set_current_folder(&folder);
        dialog.set_current_name(&labels.name);
        let path = (dialog.run() == gtk::ResponseType::Accept)
            .then(|| dialog.filename())
            .flatten();
        let _ = send.send(path);
    })
    .map_err(|e| e.to_string())?;
    let path = tauri::async_runtime::spawn_blocking(move || chosen.recv())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    match path {
        Some(path) => write_text(&path, &text).map(|()| true),
        None => Ok(false),
    }
}

/// Writes `text` to `path`, beside it first and renamed into place, so that a write cut short
/// leaves no half of it.
fn write_text(path: &std::path::Path, text: &str) -> Result<(), String> {
    let failed = |e: std::io::Error| e.kind().to_string();
    let partial = path.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(&partial, text)
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            failed(e)
        })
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
        .invoke_handler(tauri::generate_handler![
            run,
            subscribe_status,
            unsubscribe,
            copy_text,
            save_text,
            quit
        ])
        .build(tauri::generate_context!())
        .expect("the Launcher window could not start");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<Subscriptions>().end_all();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_text_is_written_whole_and_a_failed_write_leaves_nothing() {
        let dir =
            std::env::temp_dir().join(format!("ya-line-launcher-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ya-line-report.txt");
        write_text(&path, "a report\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a report\n");
        // Written again over the first.
        write_text(&path, "another\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "another\n");
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 1, "{left:?}");
        let err = write_text(&dir.join("missing/ya-line-report.txt"), "x").unwrap_err();
        assert!(!err.contains('/'), "a path in {err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
