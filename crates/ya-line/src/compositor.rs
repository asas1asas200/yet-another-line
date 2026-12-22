//! The compositor of the Host's session: sway and i3, which ya-line speaks to through
//! their IPC, and Hyprland, which it tells apart but does not command (it has no Bench to prove
//! commands on). Every other desktop is none of them.
//!
//! ya-line never writes a compositor's configuration and adds no rule: what it asks of a compositor
//! is for one window of the Session's, and goes with the window: to focus it, to mark it urgent, to
//! give it a frame, to take it out of full screen, or to float it. sway takes each as a command; i3
//! has no command for urgency, and takes it as EWMH's demands-attention state, which a client other
//! than the window's may ask a window manager for (`Display::demand_attention`). Of the compositor's
//! tree ya-line reads the kinds of its nodes, their ids, windows, urgency, borders, full-screen modes
//! and whether they float, and never a window's title (ADR 0006). Its messages carry no socket path,
//! which can hold a user's name (i3's default is under `/tmp/i3-<user>.*`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

/// The setting that switches what ya-line asks of a compositor on and off.
pub const SETTING: &str = "compositor.rules";

/// How long a message to the compositor may take: one that hangs must not hold up the Supervisor.
const IPC_TIMEOUT: Duration = Duration::from_secs(1);

/// The i3 IPC's message types ya-line sends (sway speaks the same protocol).
const RUN_COMMAND: u32 = 0;
const GET_WORKSPACES: u32 = 1;
const GET_OUTPUTS: u32 = 3;
const GET_TREE: u32 = 4;
const GET_VERSION: u32 = 7;
const MAGIC: &[u8] = b"i3-ipc";

/// A compositor ya-line tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sway,
    I3,
    Hyprland,
}

impl Kind {
    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Sway => "sway",
            Kind::I3 => "i3",
            Kind::Hyprland => "hyprland",
        }
    }
}

/// Where the compositor holds a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The X window.
    pub window: u32,
    /// The name of its workspace; `None` for a place the compositor lists as no workspace: its
    /// scratchpad.
    pub workspace: Option<String>,
    /// Whether the compositor shows that workspace now.
    pub shown: bool,
    /// Whether the compositor marks the window urgent.
    pub urgent: bool,
}

/// What ya-line asks of a compositor for a main window it holds where it does not show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Focus it, which shows its workspace.
    Bring,
    /// Mark it urgent, as the compositor shows a window that wants the user.
    MarkUrgent,
}

impl Ask {
    /// What to ask for the window `held`, for a request made on workspace `from` while the focus
    /// is on workspace `here` now: nothing for a window the compositor shows, or keeps in its
    /// scratchpad where its user put it; to bring it while the user is still where they asked
    /// from; and else to mark it urgent rather than take them back. `here` is asked only when
    /// it decides.
    pub fn for_window(
        held: &Held,
        from: Option<&str>,
        here: impl FnOnce() -> Option<String>,
    ) -> Option<Self> {
        if held.shown || held.workspace.is_none() {
            return None;
        }
        let stayed = from.is_some() && here().as_deref() == from;
        Some(if stayed { Ask::Bring } else { Ask::MarkUrgent })
    }

    /// Its name in the session log's `action`.
    pub fn name(self) -> &'static str {
        match self {
            Ask::Bring => "bring",
            Ask::MarkUrgent => "urgent",
        }
    }
}

/// The window a look takes for the one its request asked for, of those the compositor holds now
/// (`held`, in the order of their ids): the first it took after the request, or that the
/// application asked since to be shown, which the compositor marks urgent; `before` holds the
/// windows it held as the request came, each with whether it was urgent then. When none is such,
/// the first it holds once the look has `settled`, and none before.
pub fn asked_for<'a>(
    held: &'a [Held],
    before: &HashMap<u32, bool>,
    settled: bool,
) -> Option<&'a Held> {
    held.iter()
        .find(|h| match before.get(&h.window) {
            None => true,
            Some(was_urgent) => h.urgent && !was_urgent,
        })
        .or_else(|| held.first().filter(|_| settled))
}

/// What ya-line has a compositor change about how it holds one window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Draw ya-line's frame around it, of a pixel, in place of its own.
    Frame,
    /// Have it float, at the size the application gave it.
    Float,
    /// Take it out of full screen.
    OutOfFullScreen,
}

impl Change {
    /// The command that asks for it, which i3 and sway share.
    fn command(self) -> &'static str {
        match self {
            Change::Frame => "border pixel 1",
            Change::Float => "floating enable",
            Change::OutOfFullScreen => "fullscreen disable",
        }
    }
}

/// How the compositor holds one window: whether it draws a frame around it, whether it shows it
/// full screen, whether it tiled it, and at which size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    /// Whether it draws a border or a title bar around the window: not for a border of none, of
    /// no width, or the window's own (sway's `csd`).
    pub framed: bool,
    /// Whether it shows the window full screen.
    pub full_screen: bool,
    /// Whether it tiled the window, but for one i3 tells its user had it tile: one that floated
    /// before. Of a window a rule of the user's has it tile that it would have tiled anyway, i3
    /// tells nothing, nor does sway of any.
    pub tiled: bool,
    /// The size it gives the window itself, within its frame, when it tells it.
    pub size: Option<(u32, u32)>,
}

/// How a compositor takes what ya-line asks for one window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Means {
    /// A command of its IPC.
    Command(String),
    /// EWMH's demands-attention state, asked of the window manager on the X display.
    DemandAttention,
}

/// The compositor of the session, and where it listens.
#[derive(Clone, PartialEq, Eq)]
pub struct Compositor {
    pub kind: Kind,
    socket: PathBuf,
}

impl std::fmt::Debug for Compositor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not the socket: its path can hold a user's name.
        f.debug_struct("Compositor")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// A node of an i3 or sway tree, of which ya-line reads these alone: not its name, which for a
/// window is its title.
#[derive(Deserialize)]
struct Node {
    #[serde(default)]
    id: u64,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    window: Option<u64>,
    #[serde(default)]
    urgent: bool,
    /// The border it draws: `normal` (with a title bar), `pixel`, `none`, or on sway `csd`.
    #[serde(default)]
    border: Option<String>,
    #[serde(default)]
    current_border_width: Option<i64>,
    /// 0 for none, 1 for full screen on its output, 2 for full screen across outputs.
    #[serde(default)]
    fullscreen_mode: u8,
    /// i3 alone: whether it floats (`_on`) or not (`_off`), and by whose will (`auto`, `user`).
    #[serde(default)]
    floating: Option<String>,
    /// Where its window is within it.
    #[serde(default)]
    window_rect: Option<Extent>,
    #[serde(default)]
    nodes: Vec<Node>,
    #[serde(default)]
    floating_nodes: Vec<Node>,
}

/// A rectangle of the tree's, but for where it is.
#[derive(Deserialize)]
struct Extent {
    width: i64,
    height: i64,
}

impl Node {
    /// How it holds its window, which floats when `floats`.
    fn framing(&self, floats: bool) -> Framing {
        let framed = match self.border.as_deref() {
            Some("none" | "csd") => false,
            Some("pixel") => self.current_border_width.unwrap_or(0) > 0,
            // A title bar, whatever the width of its border.
            _ => true,
        };
        Framing {
            framed,
            full_screen: self.fullscreen_mode != 0,
            tiled: !floats && self.floating.as_deref() != Some("user_off"),
            size: self
                .window_rect
                .as_ref()
                .and_then(|rect| Some((rect.width.try_into().ok()?, rect.height.try_into().ok()?))),
        }
    }
}

/// A workspace, as GET_WORKSPACES describes it.
#[derive(Deserialize)]
struct Workspace {
    id: u64,
    name: String,
    #[serde(default)]
    visible: bool,
    #[serde(default)]
    focused: bool,
}

/// GET_VERSION's answer.
#[derive(Deserialize)]
struct Version {
    #[serde(default)]
    variant: Option<String>,
}

/// RUN_COMMAND's answer, one for each command.
#[derive(Debug, Deserialize)]
struct Outcome {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    error: Option<String>,
}

impl Compositor {
    /// The compositor of the session: the first of `root_socket` (the IPC socket i3 names on the
    /// X display's root window, `I3_SOCKET_PATH`), `SWAYSOCK` and `I3SOCK` whose IPC answers,
    /// sway or i3 by its answer, so that a variable another session left behind names nothing;
    /// else Hyprland, by `HYPRLAND_INSTANCE_SIGNATURE` under `XDG_RUNTIME_DIR`, when its socket
    /// takes a connection; `None` for any other desktop.
    pub fn detect(
        var: impl Fn(&str) -> Option<OsString>,
        root_socket: Option<PathBuf>,
    ) -> Option<Self> {
        let set = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let candidates = [root_socket, set("SWAYSOCK"), set("I3SOCK")];
        for socket in candidates.into_iter().flatten() {
            if let Ok(version) = ask::<Version>(&socket, GET_VERSION, "") {
                let kind = if version.variant.as_deref() == Some("sway") {
                    Kind::Sway
                } else {
                    Kind::I3
                };
                return Some(Self { kind, socket });
            }
        }
        if let (Some(signature), Some(runtime)) =
            (set("HYPRLAND_INSTANCE_SIGNATURE"), set("XDG_RUNTIME_DIR"))
        {
            let socket = runtime.join("hypr").join(signature).join(".socket.sock");
            if connect(&socket).is_ok() {
                return Some(Self {
                    kind: Kind::Hyprland,
                    socket,
                });
            }
        }
        None
    }

    /// The scales of sway's active outputs, by which sway enlarges every XWayland window on them;
    /// `None` for another compositor, whose outputs ya-line does not read.
    pub fn output_scales(&self) -> Option<Result<Vec<f64>, String>> {
        #[derive(Deserialize)]
        struct Output {
            #[serde(default)]
            active: bool,
            #[serde(default)]
            scale: Option<f64>,
        }
        if self.kind != Kind::Sway {
            return None;
        }
        Some(
            ask::<Vec<Output>>(&self.socket, GET_OUTPUTS, "").map(|outputs| {
                outputs
                    .into_iter()
                    .filter(|o| o.active)
                    .map(|o| o.scale.unwrap_or(1.0))
                    .collect()
            }),
        )
    }

    /// Whether ya-line asks this compositor anything: sway and i3.
    pub fn asked(&self) -> bool {
        self.kind != Kind::Hyprland
    }

    /// Where the compositor holds each of `windows` it holds, one tree for them all; none for a
    /// compositor ya-line does not ask.
    pub fn holding(&self, windows: &[u32]) -> Result<Vec<Held>, String> {
        if !self.asked() || windows.is_empty() {
            return Ok(Vec::new());
        }
        let tree: Node = ask(&self.socket, GET_TREE, "")?;
        let found: Vec<(u32, Option<u64>, bool)> = windows
            .iter()
            .filter_map(|window| {
                let (workspace, urgent) = place_of(&tree, *window, None)?;
                Some((*window, workspace, urgent))
            })
            .collect();
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let workspaces: Vec<Workspace> = ask(&self.socket, GET_WORKSPACES, "")?;
        Ok(found
            .into_iter()
            .map(|(window, workspace, urgent)| {
                // The scratchpad is a workspace of the tree that GET_WORKSPACES does not list.
                let listed = workspaces.iter().find(|w| Some(w.id) == workspace);
                Held {
                    window,
                    workspace: listed.map(|w| w.name.clone()),
                    shown: listed.is_some_and(|w| w.visible),
                    urgent,
                }
            })
            .collect())
    }

    /// The name of the workspace that has the focus now; `None` for a compositor ya-line does not
    /// ask.
    pub fn focused_workspace(&self) -> Result<Option<String>, String> {
        if !self.asked() {
            return Ok(None);
        }
        let workspaces: Vec<Workspace> = ask(&self.socket, GET_WORKSPACES, "")?;
        Ok(workspaces.into_iter().find(|w| w.focused).map(|w| w.name))
    }

    /// How this compositor takes `ask` for the X window `window`.
    pub fn means(&self, ask: Ask, window: u32) -> Means {
        match (ask, self.kind) {
            (Ask::MarkUrgent, Kind::I3) => Means::DemandAttention,
            (Ask::Bring, _) => Means::Command(format!("[id={window}] focus")),
            (Ask::MarkUrgent, _) => Means::Command(format!("[id={window}] urgent enable")),
        }
    }

    /// How the compositor holds the X window `window`; `None` while it does not hold it, and for
    /// a compositor ya-line does not ask.
    pub fn framing(&self, window: u32) -> Result<Option<Framing>, String> {
        if !self.asked() {
            return Ok(None);
        }
        let tree: Node = ask(&self.socket, GET_TREE, "")?;
        Ok(node_of(&tree, window, false).map(|(node, floats)| node.framing(floats)))
    }

    /// Has the compositor make `changes` to how it holds the X window `window`, all at once; asks
    /// nothing without any. An error when it did not answer: one that refuses, as sway does, no
    /// longer holds the window, and nothing is left to change.
    pub fn change(&self, window: u32, changes: &[Change]) -> Result<(), String> {
        if changes.is_empty() || !self.asked() {
            return Ok(());
        }
        let commands: Vec<&str> = changes.iter().map(|change| change.command()).collect();
        let command = format!("[id={window}] {}", commands.join(", "));
        ask::<Vec<Outcome>>(&self.socket, RUN_COMMAND, &command).map(|_| ())
    }

    /// Whether it takes an X window once the display has mapped it, with the types the window has
    /// then, as sway does; i3 reads them first, and has the display map the window after.
    pub fn takes_mapped(&self) -> bool {
        self.kind == Kind::Sway
    }

    /// Runs `command`, one of [`Means::Command`]; an error when the compositor did not do it.
    pub fn run(&self, command: &str) -> Result<(), String> {
        if !self.asked() {
            return Err("ya-line does not command Hyprland".into());
        }
        let outcomes: Vec<Outcome> = ask(&self.socket, RUN_COMMAND, command)?;
        if !outcomes.is_empty() && outcomes.iter().all(|o| o.success) {
            return Ok(());
        }
        let why = outcomes
            .iter()
            .find_map(|o| o.error.clone())
            .unwrap_or_else(|| "no outcome".into());
        Err(format!("the compositor refused: {why}"))
    }
}

/// The workspace node that holds the X window `window` below `node`, and whether the window is
/// urgent; `within` is the workspace node `node` is in.
fn place_of(node: &Node, window: u32, within: Option<u64>) -> Option<(Option<u64>, bool)> {
    let within = if node.kind == "workspace" {
        Some(node.id)
    } else {
        within
    };
    if node.window == Some(u64::from(window)) {
        return Some((within, node.urgent));
    }
    node.nodes
        .iter()
        .chain(&node.floating_nodes)
        .find_map(|child| place_of(child, window, within))
}

/// The node of the X window `window` below `node`, and whether it floats, as all below `node` does
/// when `floats`: sway's node of a floating window is itself a floating one, i3's is inside one.
fn node_of(node: &Node, window: u32, floats: bool) -> Option<(&Node, bool)> {
    if node.window == Some(u64::from(window)) {
        return Some((node, floats));
    }
    let children = node.nodes.iter().map(|child| (child, floats));
    let floating = node.floating_nodes.iter().map(|child| (child, true));
    children
        .chain(floating)
        .find_map(|(child, floats)| node_of(child, window, floats))
}

/// A connection to the Unix socket at `path` that never waits to be made: a compositor that
/// stopped, whose queue of connections is full, refuses at once rather than hold the caller.
fn connect(path: &Path) -> std::io::Result<UnixStream> {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    let fd = rustix::net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    rustix::net::connect(&fd, &SocketAddrUnix::new(path)?)?;
    rustix::io::ioctl_fionbio(&fd, false)?;
    let stream = UnixStream::from(fd);
    stream.set_read_timeout(Some(IPC_TIMEOUT))?;
    stream.set_write_timeout(Some(IPC_TIMEOUT))?;
    Ok(stream)
}

/// Sends one message of the i3 IPC to `socket`, and reads its answer as a `T`. Its errors name no
/// path, and nothing the answer said.
fn ask<T: DeserializeOwned>(socket: &Path, kind: u32, payload: &str) -> Result<T, String> {
    let failed = |e: std::io::Error| format!("the compositor's IPC: {e}");
    let mut stream = connect(socket).map_err(failed)?;
    let length = u32::try_from(payload.len()).map_err(|e| e.to_string())?;
    let mut message = Vec::with_capacity(14 + payload.len());
    message.extend_from_slice(MAGIC);
    message.extend_from_slice(&length.to_le_bytes());
    message.extend_from_slice(&kind.to_le_bytes());
    message.extend_from_slice(payload.as_bytes());
    stream.write_all(&message).map_err(failed)?;
    let mut header = [0u8; 14];
    stream.read_exact(&mut header).map_err(failed)?;
    if &header[..6] != MAGIC {
        return Err("the compositor's IPC answered something else".into());
    }
    let length = u32::from_le_bytes([header[6], header[7], header[8], header[9]]);
    let mut body = vec![0u8; usize::try_from(length).map_err(|e| e.to_string())?];
    stream.read_exact(&mut body).map_err(failed)?;
    serde_json::from_slice(&body).map_err(|e| {
        format!(
            "the compositor's IPC answered what ya-line does not read, at line {} column {}",
            e.line(),
            e.column()
        )
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    /// A compositor's IPC that answers GET_VERSION with `version`, with a tree in which windows
    /// have titles: window 42 on workspace 9, urgent, and window 7 in the scratchpad, workspace 1
    /// shown; and records the commands it is sent.
    struct FakeIpc {
        socket: PathBuf,
        commands: Arc<Mutex<Vec<String>>>,
        _dir: tempfile::TempDir,
    }

    impl FakeIpc {
        fn start(version: serde_json::Value) -> Self {
            let dir = tempfile::tempdir().expect("a directory");
            let socket = dir.path().join("ipc.sock");
            let listener = UnixListener::bind(&socket).expect("listening");
            let commands = Arc::new(Mutex::new(Vec::new()));
            let recorded = Arc::clone(&commands);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let mut header = [0u8; 14];
                    if stream.read_exact(&mut header).is_err() {
                        continue;
                    }
                    let length = u32::from_le_bytes([header[6], header[7], header[8], header[9]]);
                    let kind = u32::from_le_bytes([header[10], header[11], header[12], header[13]]);
                    let mut payload = vec![0u8; length as usize];
                    let _ = stream.read_exact(&mut payload);
                    let answer = match kind {
                        GET_VERSION => version.clone(),
                        GET_TREE => {
                            serde_json::json!({"id": 1, "type": "root", "name": "root", "nodes": [
                                {"id": 10, "type": "output", "name": "__i3", "nodes": [
                                    {"id": 11, "type": "workspace", "name": "__i3_scratch", "border": "normal", "current_border_width": 2, "floating_nodes": [
                                        {"id": 12, "type": "floating_con", "name": "a title", "window": 7, "urgent": false, "border": "pixel", "current_border_width": 0}
                                    ]}
                                ]},
                                {"id": 20, "type": "output", "name": "screen", "nodes": [
                                    {"id": 21, "type": "workspace", "name": "1", "nodes": [
                                        {"id": 25, "type": "con", "name": "a third title", "window": 3, "border": "csd", "current_border_width": 2, "floating": "auto_off"},
                                        {"id": 26, "type": "con", "name": "a fourth title", "window": 4, "border": "pixel", "current_border_width": 1, "floating": "user_off"}
                                    ], "floating_nodes": [
                                        {"id": 28, "type": "floating_con", "nodes": [
                                            {"id": 29, "type": "con", "name": "a fifth title", "window": 6, "border": "normal", "current_border_width": 2, "floating": "auto_on"}
                                        ]}
                                    ]},
                                    {"id": 22, "type": "workspace", "name": "9", "nodes": [
                                        {"id": 23, "type": "con", "name": "another title", "window": 42, "urgent": true, "border": "normal", "current_border_width": 2, "window_rect": {"x": 2, "y": 0, "width": 636, "height": 773}},
                                        {"id": 24, "type": "con", "name": "a terminal", "app_id": "foot", "focused": true},
                                        {"id": 27, "type": "con", "name": "a full title", "window": 8, "border": "none", "current_border_width": 0, "fullscreen_mode": 1}
                                    ]}
                                ]}
                            ]})
                        }
                        GET_WORKSPACES => serde_json::json!([
                            {"id": 21, "name": "1", "visible": true, "focused": true},
                            {"id": 22, "name": "9", "visible": false, "focused": false}
                        ]),
                        RUN_COMMAND => {
                            let command = String::from_utf8_lossy(&payload).into_owned();
                            let answer = if command.starts_with("[id=5]") {
                                serde_json::json!([
                                    {"success": false, "error": "No matching node."}
                                ])
                            } else {
                                serde_json::json!([{"success": true}])
                            };
                            recorded.lock().expect("the record").push(command);
                            answer
                        }
                        _ => serde_json::json!(null),
                    };
                    let body = answer.to_string().into_bytes();
                    let mut reply = MAGIC.to_vec();
                    reply.extend_from_slice(&(body.len() as u32).to_le_bytes());
                    reply.extend_from_slice(&kind.to_le_bytes());
                    reply.extend_from_slice(&body);
                    let _ = stream.write_all(&reply);
                }
            });
            Self {
                socket,
                commands,
                _dir: dir,
            }
        }

        fn path(&self) -> String {
            self.socket.display().to_string()
        }
    }

    fn sway() -> FakeIpc {
        FakeIpc::start(serde_json::json!({"variant": "sway", "human_readable": "1.9"}))
    }

    fn i3() -> FakeIpc {
        FakeIpc::start(serde_json::json!({"human_readable": "4.23 (2023-10-29)"}))
    }

    #[test]
    fn the_compositor_is_the_first_that_answers() {
        let (sway, i3) = (sway(), i3());
        let found = Compositor::detect(env(&[("SWAYSOCK", &sway.path())]), None).expect("sway");
        assert_eq!(found.kind, Kind::Sway);
        let found = Compositor::detect(env(&[("I3SOCK", &i3.path())]), None).expect("i3");
        assert_eq!(found.kind, Kind::I3);
        // The display's own i3 comes before a variable of another session's.
        let found = Compositor::detect(env(&[("SWAYSOCK", &sway.path())]), Some(i3.socket.clone()))
            .expect("i3");
        assert_eq!(found.kind, Kind::I3);
        // A socket that answers nothing names nothing: the next one counts.
        let found = Compositor::detect(
            env(&[("SWAYSOCK", "/nowhere/sway.sock"), ("I3SOCK", &i3.path())]),
            Some(PathBuf::from("/nowhere/i3.sock")),
        )
        .expect("i3");
        assert_eq!(found.kind, Kind::I3);
        assert_eq!(
            Compositor::detect(env(&[("SWAYSOCK", "/nowhere/sway.sock")]), None),
            None
        );
        assert_eq!(
            Compositor::detect(env(&[("XDG_CURRENT_DESKTOP", "GNOME")]), None),
            None
        );
    }

    #[test]
    fn a_windows_place_is_read_in_one_tree() {
        let ipc = i3();
        let i3 = Compositor::detect(env(&[("I3SOCK", &ipc.path())]), None).expect("i3");
        let held = i3.holding(&[42, 7, 5]).expect("the tree");
        assert_eq!(
            held,
            [
                Held {
                    window: 42,
                    workspace: Some("9".into()),
                    shown: false,
                    urgent: true,
                },
                Held {
                    window: 7,
                    workspace: None,
                    shown: false,
                    urgent: false,
                },
            ]
        );
        assert_eq!(
            i3.focused_workspace().expect("workspaces").as_deref(),
            Some("1")
        );
    }

    #[test]
    fn the_only_requests_are_for_one_window() {
        let (sway_ipc, i3_ipc) = (sway(), i3());
        let sway = Compositor::detect(env(&[("SWAYSOCK", &sway_ipc.path())]), None).expect("sway");
        let i3 = Compositor::detect(env(&[("I3SOCK", &i3_ipc.path())]), None).expect("i3");
        assert_eq!(
            sway.means(Ask::MarkUrgent, 42),
            Means::Command("[id=42] urgent enable".into())
        );
        // i3 has no command for urgency.
        assert_eq!(i3.means(Ask::MarkUrgent, 42), Means::DemandAttention);
        for compositor in [&sway, &i3] {
            let Means::Command(command) = compositor.means(Ask::Bring, 42) else {
                panic!("no command to bring a window");
            };
            compositor.run(&command).expect("focused");
        }
        let Means::Command(command) = sway.means(Ask::MarkUrgent, 42) else {
            panic!("no command to mark a window urgent");
        };
        sway.run(&command).expect("marked");
        assert_eq!(
            *sway_ipc.commands.lock().expect("the record"),
            ["[id=42] focus", "[id=42] urgent enable"]
        );
        assert_eq!(
            *i3_ipc.commands.lock().expect("the record"),
            ["[id=42] focus"]
        );
    }

    #[test]
    fn a_window_without_a_frame_is_told_and_given_one() {
        let (sway_ipc, i3_ipc) = (sway(), i3());
        let sway = Compositor::detect(env(&[("SWAYSOCK", &sway_ipc.path())]), None).expect("sway");
        let i3 = Compositor::detect(env(&[("I3SOCK", &i3_ipc.path())]), None).expect("i3");
        let held = |window| i3.framing(window).expect("the tree");
        let framing = |window| held(window).map(|held| (held.framed, held.full_screen));
        // A title bar and a border of a pixel are frames.
        assert_eq!(framing(42), Some((true, false)));
        assert_eq!(framing(4), Some((true, false)));
        // A border of no width, none, and the window's own are not.
        assert_eq!(framing(7), Some((false, false)));
        assert_eq!(framing(8), Some((false, true)));
        assert_eq!(framing(3), Some((false, false)));
        // A window the compositor does not hold.
        assert_eq!(held(5), None);
        // The window's own size, within the frame.
        let size = |window| held(window).expect("held").size;
        assert_eq!(size(42), Some((636, 773)));
        assert_eq!(size(4), None, "not told");
        sway.change(8, &[Change::Frame, Change::OutOfFullScreen])
            .expect("framed");
        sway.change(9, &[Change::OutOfFullScreen])
            .expect("out of full screen");
        sway.change(10, &[]).expect("nothing");
        i3.change(42, &[Change::Frame]).expect("framed");
        // One that went meanwhile: refused, which a compositor that does not answer is not.
        assert!(sway.run("[id=5] focus").is_err());
        sway.change(5, &[Change::Frame]).expect("answered");
        let gone = Compositor {
            kind: Kind::Sway,
            socket: PathBuf::from("/nowhere/sway.sock"),
        };
        assert!(gone.change(8, &[Change::Frame]).is_err());
        assert_eq!(
            *sway_ipc.commands.lock().expect("the record"),
            [
                "[id=8] border pixel 1, fullscreen disable",
                "[id=9] fullscreen disable",
                "[id=5] focus",
                "[id=5] border pixel 1"
            ]
        );
        assert_eq!(
            *i3_ipc.commands.lock().expect("the record"),
            ["[id=42] border pixel 1"]
        );
    }

    #[test]
    fn a_window_the_compositor_tiled_is_told_and_floated() {
        let ipc = i3();
        let i3 = Compositor::detect(env(&[("I3SOCK", &ipc.path())]), None).expect("i3");
        let tiled = |window| i3.framing(window).expect("the tree").expect("held").tiled;
        // sway says nothing of whose will it is; i3 does.
        assert!(tiled(42));
        assert!(tiled(3));
        assert!(!tiled(4), "its user had it tile");
        // Floating, as sway's tree has it and as i3's has it.
        assert!(!tiled(7));
        assert!(!tiled(6));
        i3.change(3, &[Change::Float]).expect("floated");
        i3.change(42, &[Change::Float, Change::OutOfFullScreen])
            .expect("floated");
        assert_eq!(
            *ipc.commands.lock().expect("the record"),
            [
                "[id=3] floating enable",
                "[id=42] floating enable, fullscreen disable"
            ]
        );
    }

    #[test]
    fn the_window_asked_for_is_one_that_came_or_turned_urgent() {
        let held = |window: u32, urgent: bool| Held {
            window,
            workspace: Some("9".into()),
            shown: false,
            urgent,
        };
        let before = HashMap::from([(5, false), (6, true)]);
        let pick =
            |held: &[Held], settled: bool| asked_for(held, &before, settled).map(|h| h.window);
        // One that was there, with a lower id, is passed over for the one that came.
        assert_eq!(pick(&[held(5, false), held(9, false)], false), Some(9));
        // One that was there and turned urgent: the application asked to show it.
        assert_eq!(pick(&[held(5, true)], false), Some(5));
        // One urgent already is no sign.
        assert_eq!(pick(&[held(6, true)], false), None);
        // Nothing new: nothing, until the look settles on the first.
        assert_eq!(pick(&[held(5, false), held(6, true)], false), None);
        assert_eq!(pick(&[held(5, false), held(6, true)], true), Some(5));
        assert_eq!(pick(&[], true), None);
    }

    #[test]
    fn a_window_is_brought_while_its_user_stays_and_else_marked_urgent() {
        let held = |workspace: Option<&str>, shown: bool| Held {
            window: 42,
            workspace: workspace.map(str::to_owned),
            shown,
            urgent: false,
        };
        let here = |name: &str| {
            let name = name.to_owned();
            move || Some(name)
        };
        let unasked = || -> Option<String> { panic!("the focused workspace was asked for") };
        assert_eq!(
            Ask::for_window(&held(Some("9"), true), Some("1"), unasked),
            None
        );
        // In the scratchpad, where its user put it.
        assert_eq!(
            Ask::for_window(&held(None, false), Some("1"), unasked),
            None
        );
        assert_eq!(
            Ask::for_window(&held(Some("9"), false), Some("1"), here("1")),
            Some(Ask::Bring)
        );
        assert_eq!(
            Ask::for_window(&held(Some("9"), false), Some("1"), here("3")),
            Some(Ask::MarkUrgent)
        );
        // Where the user asked from, or where they are, is not known: they are not taken.
        assert_eq!(
            Ask::for_window(&held(Some("9"), false), None, here("1")),
            Some(Ask::MarkUrgent)
        );
        assert_eq!(
            Ask::for_window(&held(Some("9"), false), Some("1"), || None),
            Some(Ask::MarkUrgent)
        );
    }
}
