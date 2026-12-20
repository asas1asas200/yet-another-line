//! The desktop's file chooser in place of Wine's file dialog (ticket 72), with the Stand-in on the
//! recommended Runtime, whose common dialogs ask the desktop's file chooser portal
//! (`org.freedesktop.portal.FileChooser`) first, in X11 and sway Benches that carry a fake portal
//! (`bench::fakes::portal`), the Host's Downloads shared:
//!
//! - The Stand-in's item dialog, an `IFileOpenDialog` as Qt opens LINE's, asks the portal with the
//!   main window's X window as its parent, its title, several files, its file types as globs that
//!   match whatever the case, as Windows' patterns do, the type shown first, and the folder it
//!   starts in, as the Host names it: the folder the shared Downloads leads to.
//! - While the portal's dialog shows, the main window takes no input and the Stand-in goes on
//!   answering, as under a modal dialog.
//! - The three files chosen, in the shared Downloads, outside the shared folders and on drive C:,
//!   arrive named on drive C: (through the profile's link to Downloads, through a link from
//!   `C:\windows\temp\dropped`, and as they are) and open; the application heard of them through
//!   `OnFileOk` while the dialog still had them, as Qt keeps them then, and the file type chosen
//!   is the dialog's.
//! - Cancelled, the dialog gives no file and says so.
//! - A save dialog asks with the name to save as and the folder; the file it names, in the shared
//!   Downloads or outside the shared folders, is written where the portal said.
//! - A folder outside the shared folders is named through a link that lasts.
//! - The application refuses the first choice: the portal is asked again.
//! - With `folders.dialogs` at wine, the dialog is Wine's own once the application started again,
//!   and the portal hears nothing.
//!
//! In Xfce's and KDE Plasma's own Benches, with the desktop's own portal and its file chooser
//! (`xdg-desktop-portal-gtk`'s, `xdg-desktop-portal-kde`'s): the dialog shows over the Stand-in's
//! main window (`WM_TRANSIENT_FOR`), the path typed into it, as a person types one, is the file
//! the Stand-in gets, and the main window is the active one again once the dialog closed.
//!
//! Needs the built Stand-in, the pinned Runtime's archive and its overlay.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use bench::fakes::portal::Choice;
use bench::{Fake, Kind, Options};
use common::fixture::Fixture;
use common::stand_in::eventually;
use serde_json::Value;

/// How `IFileDialog::Show` says the user cancelled: `HRESULT_FROM_WIN32(ERROR_CANCELLED)`.
const CANCELLED: &str = "0x800704c7";

/// The `file://` address of `path` as a file manager writes it: every byte but the unreserved ones
/// and `/` percent-encoded.
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

fn strings(list: &Value) -> Vec<String> {
    list.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Shares the Host's Downloads, `$HOME/Downloads`, as `user-dirs.dirs` names it, and provisions
/// again so that the profile's Downloads leads to it; gives the folder.
fn share_downloads(f: &Fixture) -> PathBuf {
    let home = f.bench.home();
    let downloads = home.join("Downloads");
    fs::create_dir_all(home.join(".config")).expect("the user's configuration folder");
    fs::write(
        home.join(".config/user-dirs.dirs"),
        "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n",
    )
    .expect("user-dirs.dirs");
    fs::create_dir_all(&downloads).expect("the Host's Downloads");
    f.succeed(&["provision"]);
    let profile = f
        .prefix()
        .join("drive_c/users")
        .join(ya_line::environment::WINDOWS_USER);
    assert_eq!(
        fs::read_link(profile.join("Downloads")).expect("the profile's Downloads is a link"),
        downloads
    );
    downloads
}

/// The path with no link in it, as the portal's dialog shows a folder.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).expect("a path that exists")
}

/// Starts a Session and waits for the Stand-in's main window.
fn start(f: &Fixture) {
    f.succeed(&["start"]);
    f.main_until("shown");
}

/// What the portal was asked, request by request.
fn requests(f: &Fixture) -> Vec<Value> {
    f.bench.recorded(Fake::Portal)
}

/// Opens the Stand-in's item dialog as `ask` says (`open|multiple|...`, see the Stand-in's
/// `item-dialog`) and gives the request the portal got for it.
fn ask_dialog(f: &Fixture, ask: &str) -> Value {
    let before = requests(f).len();
    f.ask(&format!("item-dialog {ask}"));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if let Some(request) = requests(f).get(before).cloned() {
            eprintln!("the portal was asked: {request}");
            return request;
        }
        assert!(
            std::time::Instant::now() < until,
            "the portal was not asked within 30 seconds; the item dialog: {}",
            f.ask("item-dialog-result")
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// How the Stand-in's item dialog ended, once it has.
fn dialog_result(f: &Fixture) -> Value {
    let result = eventually("the item dialog to end", || {
        let dialog = f.ask("item-dialog-result")["dialog"].clone();
        (dialog["open"] == false && !dialog["result"].is_null()).then(|| dialog["result"].clone())
    });
    eprintln!("the item dialog ended: {result}");
    result
}

/// The file at the Windows path `path` opens for the Stand-in.
fn assert_opens(f: &Fixture, path: &str) {
    let opens = f.ask(&format!("open {path}"));
    assert_eq!(opens["opens"], true, "{path}: {opens}");
}

fn the_desktops_file_chooser(kind: Kind) {
    let f = Fixture::prepared_with_options(&Options::new(kind).with(Fake::Portal));
    let downloads = share_downloads(&f);
    let shared = downloads.join("chosen in Downloads.txt");
    fs::write(&shared, "shared\n").expect("a file in the shared Downloads");
    let elsewhere = f.bench.dir().join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("a folder outside the shared folders");
    let outside = elsewhere.join("été.txt");
    fs::write(&outside, "outside\n").expect("a file outside the shared folders");
    let on_c = f.prefix().join("drive_c/on drive c.txt");
    fs::write(&on_c, "on drive C\n").expect("a file on drive C:");
    start(&f);
    let portal = f.bench.portal().expect("the Bench's portal");
    let state = f.ask("state");
    let x_window = state["x_window"]
        .as_u64()
        .expect("the main window's X window");
    assert_ne!(x_window, 0, "{state}");
    let user = ya_line::environment::WINDOWS_USER;
    let downloads_c = format!(r"C:\users\{user}\Downloads");

    // Several files, two types, Downloads to start in; the portal holds its answer.
    portal.answer_with(None);
    let request = ask_dialog(
        &f,
        &format!(
            "open|multiple|folder={downloads_c}|title=Attach files|type=Text files:*.txt;*.LOG\
             |type=All files:*.*|index=1"
        ),
    );
    assert_eq!(request["method"], "OpenFile", "{request}");
    assert_eq!(
        request["parent_window"],
        format!("x11:{x_window:x}"),
        "{request}"
    );
    assert_eq!(request["title"], "Attach files", "{request}");
    assert_eq!(request["modal"], true, "{request}");
    assert_eq!(request["multiple"], true, "{request}");
    assert!(request["directory"].is_null(), "{request}");
    assert_eq!(
        request["current_folder"],
        real(&downloads).to_string_lossy().as_ref(),
        "{request}"
    );
    // Wine's dialog names each type with its patterns, as the portal's then shows it.
    assert_eq!(
        request["filters"],
        serde_json::json!([
            {"name": "Text files (*.txt;*.LOG)", "patterns": [[0, "*.[tT][xX][tT]"], [0, "*.[lL][oO][gG]"]]},
            {"name": "All files (*.*)", "patterns": [[0, "*"]]},
        ]),
        "{request}"
    );
    assert_eq!(
        request["current_filter"]["name"], "Text files (*.txt;*.LOG)",
        "{request}"
    );

    // The portal's dialog shows: the main window takes no input, and the Stand-in answers.
    std::thread::sleep(std::time::Duration::from_secs(1));
    let state = f.ask("state");
    assert_eq!(state["main_enabled"], false, "{state}");
    assert_eq!(f.ask("item-dialog-result")["dialog"]["open"], true);
    assert_eq!(portal.held(), 1);

    let answered = portal.answer(&Choice::Files {
        uris: vec![file_uri(&shared), file_uri(&outside), file_uri(&on_c)],
        filter: Some("All files (*.*)".into()),
    });
    assert_eq!(answered, 1);
    let result = dialog_result(&f);
    assert_eq!(result["hr"], "0x00000000", "{result}");
    let paths = strings(&result["paths"]);
    assert_eq!(paths.len(), 3, "{result}");
    assert_eq!(
        paths[0].to_lowercase(),
        format!(r"{downloads_c}\chosen in Downloads.txt").to_lowercase(),
        "{result}"
    );
    assert!(
        paths[1]
            .to_lowercase()
            .starts_with(r"c:\windows\temp\dropped\")
            && paths[1].ends_with(r"\été.txt"),
        "{result}"
    );
    assert_eq!(paths[2].to_lowercase(), r"c:\on drive c.txt", "{result}");
    for path in &paths {
        assert_opens(&f, path);
    }
    assert_eq!(result["file_ok_calls"], 1, "{result}");
    assert_eq!(strings(&result["file_ok_paths"]), paths, "{result}");
    assert_eq!(result["type_index"], 2, "{result}");
    assert_eq!(f.ask("state")["main_enabled"], true);

    // Cancelled.
    portal.answer_with(Some(Choice::Cancel));
    ask_dialog(&f, "open");
    let result = dialog_result(&f);
    assert_eq!(result["hr"], CANCELLED, "{result}");
    assert!(strings(&result["paths"]).is_empty(), "{result}");
    assert_eq!(result["file_ok_calls"], 0, "{result}");

    // Saved, in the shared Downloads, then outside the shared folders.
    let saved = downloads.join("saved by the dialog.txt");
    portal.answer_with(Some(Choice::Files {
        uris: vec![file_uri(&saved)],
        filter: None,
    }));
    let request = ask_dialog(&f, &format!("save|folder={downloads_c}|name=received.txt"));
    assert_eq!(request["method"], "SaveFile", "{request}");
    assert_eq!(request["current_name"], "received.txt", "{request}");
    assert_eq!(
        request["current_folder"],
        real(&downloads).to_string_lossy().as_ref(),
        "{request}"
    );
    // Wine's own label is not the application's: the portal's own shows.
    assert!(request["accept_label"].is_null(), "{request}");
    let result = dialog_result(&f);
    let paths = strings(&result["paths"]);
    assert_eq!(
        paths.iter().map(|p| p.to_lowercase()).collect::<Vec<_>>(),
        [format!(r"{downloads_c}\saved by the dialog.txt").to_lowercase()],
        "{result}"
    );
    f.ask(&format!("write-file {}", paths[0]));
    assert_eq!(
        fs::read_to_string(&saved).expect("the file saved"),
        "written by the Stand-in\n"
    );
    let saved_outside = elsewhere.join("saved outside.txt");
    portal.answer_with(Some(Choice::Files {
        uris: vec![file_uri(&saved_outside)],
        filter: None,
    }));
    ask_dialog(&f, "save|name=saved outside.txt|ok=&Keep");
    let request = requests(&f).last().cloned().expect("a request");
    assert_eq!(request["accept_label"], "_Keep", "{request}");
    let result = dialog_result(&f);
    let paths = strings(&result["paths"]);
    assert_eq!(paths.len(), 1, "{result}");
    assert!(
        paths[0]
            .to_lowercase()
            .starts_with(r"c:\windows\temp\dropped\"),
        "{result}"
    );
    f.ask(&format!("write-file {}", paths[0]));
    assert_eq!(
        fs::read_to_string(&saved_outside).expect("the file saved outside"),
        "written by the Stand-in\n"
    );

    // A folder outside the shared folders, through a link that lasts.
    portal.answer_with(Some(Choice::Files {
        uris: vec![file_uri(&elsewhere)],
        filter: None,
    }));
    let request = ask_dialog(&f, "folder");
    assert_eq!(request["directory"], true, "{request}");
    let result = dialog_result(&f);
    let paths = strings(&result["paths"]);
    assert_eq!(paths.len(), 1, "{result}");
    let kept = paths[0].to_lowercase();
    assert!(
        kept.starts_with(r"c:\windows\temp\dropped\kept-") && kept.ends_with(r"\elsewhere"),
        "{result}"
    );
    let link_name = kept.split('\\').nth(4).expect("the link's name");
    let link = f
        .prefix()
        .join("drive_c/windows/temp/dropped")
        .join(link_name);
    assert_eq!(
        fs::read_link(&link).expect("the folder's link"),
        real(f.bench.dir()),
        "{}",
        link.display()
    );

    // Refused once by the application: asked again.
    portal.answer_with(Some(Choice::Files {
        uris: vec![file_uri(&shared)],
        filter: None,
    }));
    let before = requests(&f).len();
    f.ask("item-dialog open|refuse-first");
    let result = dialog_result(&f);
    assert_eq!(result["hr"], "0x00000000", "{result}");
    assert_eq!(result["file_ok_calls"], 2, "{result}");
    assert_eq!(requests(&f).len(), before + 2);

    // Wine's own dialog, by the setting, once the application started again.
    f.succeed(&["config", "set", "folders.dialogs", "wine"]);
    f.succeed(&["stop"]);
    start(&f);
    let before = requests(&f).len();
    f.ask("item-dialog open");
    eventually("Wine's own dialog", || {
        (f.ask("item-dialog-result")["wines_dialog"] == true).then_some(())
    });
    f.ask("item-dialog-cancel");
    let result = dialog_result(&f);
    assert_eq!(result["hr"], CANCELLED, "{result}");
    assert_eq!(requests(&f).len(), before, "the portal was asked");
    f.succeed(&["stop"]);
}

#[test]
fn the_desktops_file_chooser_shows_the_dialogs_in_an_x11_bench() {
    the_desktops_file_chooser(Kind::X11);
}

#[test]
fn the_desktops_file_chooser_shows_the_dialogs_in_a_sway_bench() {
    the_desktops_file_chooser(Kind::Sway);
}

/// Runs `xdotool` in the Bench; gives what it printed.
fn xdotool(f: &Fixture, args: &[&str]) -> String {
    let out = f
        .bench
        .command("xdotool")
        .args(args)
        .output()
        .expect("xdotool runs");
    assert!(out.status.success(), "xdotool {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn the_desktops_own_dialog(kind: Kind) {
    let f = Fixture::prepared(kind);
    let downloads = share_downloads(&f);
    let chosen = downloads.join("typed into the dialog.txt");
    fs::write(&chosen, "typed\n").expect("a file in the shared Downloads");
    start(&f);
    let main = f.ask("state")["x_window"]
        .as_u64()
        .expect("the main window's X window") as u32;
    let user = ya_line::environment::WINDOWS_USER;
    f.ask(&format!(
        r"item-dialog open|folder=C:\users\{user}\Downloads|title=Attach a file"
    ));
    let dialog = eventually("the desktop's dialog over the main window", || {
        f.bench
            .x11_windows()
            .unwrap_or_default()
            .into_iter()
            .find(|w| w.viewable && w.transient_for == Some(main))
    });
    eprintln!("the desktop's dialog: {dialog:?}");
    assert_eq!(f.ask("state")["main_enabled"], false);
    // As a person does: the path typed where the dialog takes one, then Enter. GTK's dialog takes
    // a path after Ctrl+L; KDE's has its file name field ready.
    xdotool(&f, &["windowactivate", "--sync", &dialog.id.to_string()]);
    std::thread::sleep(std::time::Duration::from_secs(1));
    if kind != Kind::Kde {
        xdotool(&f, &["key", "--clearmodifiers", "ctrl+l"]);
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let typed = chosen.to_str().expect("a path in UTF-8");
    xdotool(&f, &["type", "--delay", "30", typed]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    xdotool(&f, &["key", "Return"]);
    let result = dialog_result(&f);
    assert_eq!(result["hr"], "0x00000000", "{result}");
    assert_eq!(
        strings(&result["paths"])
            .iter()
            .map(|p| p.to_lowercase())
            .collect::<Vec<_>>(),
        [format!(r"C:\users\{user}\Downloads\typed into the dialog.txt").to_lowercase()],
        "{result}"
    );
    assert_eq!(result["file_ok_calls"], 1, "{result}");
    assert_eq!(f.ask("state")["main_enabled"], true);
    // The window manager makes it active again; until then none may be.
    eventually("the main window to be the active one again", || {
        let out = f
            .bench
            .command("xdotool")
            .arg("getactivewindow")
            .output()
            .ok()?;
        (String::from_utf8_lossy(&out.stdout).trim() == main.to_string()).then_some(())
    });
    f.succeed(&["stop"]);
}

/// In Xfce, with GTK's portal. Runs in a desktop image: `scripts/check-desktop-suites xfce`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites xfce"]
fn the_desktops_own_dialog_chooses_the_file_typed_into_it_in_an_xfce_bench() {
    the_desktops_own_dialog(Kind::Xfce);
}

/// In KDE Plasma, with its portal. Runs in a desktop image: `scripts/check-desktop-suites kde`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites kde"]
fn the_desktops_own_dialog_chooses_the_file_typed_into_it_in_a_kde_bench() {
    the_desktops_own_dialog(Kind::Kde);
}

/// In GNOME, with its portal. Runs in a desktop image: `scripts/check-desktop-suites gnome`.
#[test]
#[ignore = "runs in a desktop image: scripts/check-desktop-suites gnome"]
fn the_desktops_own_dialog_chooses_the_file_typed_into_it_in_a_gnome_bench() {
    the_desktops_own_dialog(Kind::Gnome);
}
