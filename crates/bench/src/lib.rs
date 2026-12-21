//! Benches: isolated desktop sessions for testing.
//!
//! A Bench has its own home, XDG directories, session bus and display, so nothing a test runs in
//! it can touch the desktop the developer works in. Three kinds exist: X11 with i3, headless sway
//! with XWayland, and headless GNOME Shell with its Xwayland. Each Bench carries fakes that record
//! what they receive: a notification service, a StatusNotifierItem host, an XEmbed tray, the
//! Host's opener and a local HTTP server that stands in for downloads. Each can be switched off,
//! and a GNOME Bench leaves out the first three, whose real ones its desktop has.
//!
//! Every process a Bench starts, and every process started inside it, carries the variable
//! [`ID_VAR`] with the Bench's id; teardown stops each of them by process id. See
//! `docs/bench.md`.

pub mod error;
pub mod fakes;
pub mod procs;
pub mod record;
pub mod webdriver;
pub mod x11;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use error::err;
pub use error::{Error, Result};
use fakes::file_manager::FileManager;
use fakes::http::{HttpServer, Trouble};
use fakes::notifications::Notifications;
use fakes::opener::Opened;
use fakes::portal::Portal;
use fakes::sni::SniHost;
use fakes::xembed::XEmbedTray;
use record::Recorder;

/// The variable every process of a Bench carries: the Bench's id.
pub const ID_VAR: &str = "YA_LINE_BENCH_ID";
/// The variable that tells processes inside a Bench where its directory is.
pub const DIR_VAR: &str = "YA_LINE_BENCH_DIR";
/// The variable through which ya-line sends its downloads to the Bench's HTTP server.
pub const MIRROR_VAR: &str = "YA_LINE_DOWNLOAD_MIRROR";
/// When this variable is set and not empty in the process that starts Benches, as in a test run,
/// every Bench can be watched: it starts with VNC that takes no input, so that a person watching
/// cannot disturb what runs in it (`docs/bench.md`).
pub const WATCH_VAR: &str = "YA_LINE_BENCH_VNC";
/// The file in a Bench's directory that holds its VNC port, while it has one.
pub const VNC_PORT_FILE: &str = "vnc-port";

const START_TIMEOUT: Duration = Duration::from_secs(20);
/// How long GNOME Shell may take to be ready, with its extensions and its Xwayland: drawing in
/// software, in a container, it takes longer than the other kinds' compositors.
const GNOME_START_TIMEOUT: Duration = Duration::from_secs(90);
/// How long Plasma's shell may take to be ready: drawing its QML in software, in a container, it
/// takes as long as GNOME Shell.
const KDE_START_TIMEOUT: Duration = Duration::from_secs(90);

/// The kinds of Bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An X server (`Xvfb`, or `Xvnc` for a person to attach) with the i3 window manager.
    X11,
    /// Headless sway with XWayland.
    Sway,
    /// Headless GNOME Shell with its Xwayland, in the session the distribution logs into, with
    /// the desktop's own notification service and, where the session has one, its own
    /// StatusNotifierItem host and XEmbed tray.
    Gnome,
    /// An X server (`Xvfb`) with Xfce's window manager, settings daemon and panel, whose status
    /// tray is the session's XEmbed tray and StatusNotifierItem host, and Xfce's notification
    /// service, which the bus starts.
    Xfce,
    /// An X server (`Xvfb`) with KDE Plasma: KWin, the KDE daemon with its StatusNotifierItem
    /// watcher, Plasma's shell, whose system tray is the StatusNotifierItem host and whose
    /// notification server serves the session bus, and xembedsniproxy, which holds the XEmbed
    /// tray selection and shows XEmbed icons as StatusNotifierItems.
    Kde,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 5] = [Kind::X11, Kind::Sway, Kind::Gnome, Kind::Xfce, Kind::Kde];

    /// The kind's name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Kind::X11 => "x11",
            Kind::Sway => "sway",
            Kind::Gnome => "gnome",
            Kind::Xfce => "xfce",
            Kind::Kde => "kde",
        }
    }

    /// The kind with that name.
    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// The fakes a Bench of this kind leaves out, because its desktop has the real service: a
    /// GNOME Bench's notifications go to GNOME Shell, and its tray is the one of the session's
    /// AppIndicator extension, or none; an Xfce Bench's go to Xfce's notification service, and its
    /// tray is the panel's; a KDE Bench's go to Plasma's shell, and its trays are Plasma's system
    /// tray and xembedsniproxy.
    pub fn desktop_services(self) -> &'static [Fake] {
        match self {
            Kind::X11 | Kind::Sway => &[],
            Kind::Gnome | Kind::Xfce | Kind::Kde => &[Fake::Notifications, Fake::Sni, Fake::XEmbed],
        }
    }

    /// The name under which the Bench starts the program that serves its display, as
    /// [`Bench::ended_programs`] reports it.
    fn display_program(self) -> &'static str {
        match self {
            Kind::X11 | Kind::Xfce | Kind::Kde => "x",
            Kind::Sway => "sway",
            Kind::Gnome => "gnome-shell",
        }
    }
}

/// The fakes a Bench can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fake {
    /// `org.freedesktop.Notifications`.
    Notifications,
    /// A StatusNotifierItem host with its watcher.
    Sni,
    /// An XEmbed tray manager on the display.
    XEmbed,
    /// An `xdg-open` that records its calls.
    Opener,
    /// A local HTTP server for downloads.
    Http,
    /// A file manager on the session bus (`org.freedesktop.FileManager1`) that records the folders
    /// and items it is asked to show.
    FileManager,
    /// A desktop portal on the session bus with a file chooser and screenshots
    /// (`org.freedesktop.portal.Desktop`) that records the dialogs and the pictures it is asked for
    /// and answers as the test says ([`fakes::portal::Portal`]); only when asked ([`Options::with`]).
    Portal,
}

impl Fake {
    /// Every fake a Bench carries unless told otherwise; the portal only when asked.
    pub const ALL: [Fake; 6] = [
        Fake::Notifications,
        Fake::Sni,
        Fake::XEmbed,
        Fake::Opener,
        Fake::Http,
        Fake::FileManager,
    ];

    /// The fake's name on the command line and in the recording directory.
    pub fn name(self) -> &'static str {
        match self {
            Fake::Notifications => "notifications",
            Fake::Sni => "sni",
            Fake::XEmbed => "xembed",
            Fake::Opener => "opener",
            Fake::Http => "http",
            Fake::FileManager => "file-manager",
            Fake::Portal => "portal",
        }
    }

    /// The fake with that name.
    pub fn from_name(name: &str) -> Option<Fake> {
        Fake::ALL
            .into_iter()
            .chain([Fake::Portal])
            .find(|f| f.name() == name)
    }
}

/// How to start a Bench.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Its kind.
    pub kind: Kind,
    /// The fakes it carries.
    pub fakes: Vec<Fake>,
    /// Whether a person can attach by VNC.
    pub vnc: bool,
    /// Where the VNC server listens, when not on a free port of the loopback interface.
    pub vnc_on: Option<SocketAddr>,
    /// Screen size in pixels.
    pub size: (u16, u16),
    /// Lines added to the end of the compositor's configuration (i3's or sway's), such as an
    /// `assign` that some test needs before the compositor starts. GNOME Shell, Xfce's window
    /// manager and KWin take none: a Bench of a desktop's own refuses them.
    pub compositor: Vec<String>,
    /// The DPI the X server of an X11 Bench declares (`-dpi`), when not its own default.
    pub dpi: Option<u16>,
    /// For a GNOME Bench, GNOME's own session even where the distribution's own is installed, as
    /// Ubuntu's: with no extension, and so with no tray.
    pub gnome_own_session: bool,
    /// For a sway Bench, sway's own desktop portal, as a sway session runs it, in place of none:
    /// the portal's front end with xdg-desktop-portal-wlr for screenshots, which takes them with
    /// grim, and GTK's portal for the rest, as sway's configuration of the portal chooses them.
    pub desktop_portal: bool,
}

impl Options {
    /// A Bench of `kind` with every fake but those of its desktop's own services
    /// ([`Kind::desktop_services`]), and no VNC.
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            fakes: Fake::ALL
                .into_iter()
                .filter(|fake| !kind.desktop_services().contains(fake))
                .collect(),
            vnc: false,
            vnc_on: None,
            size: (1280, 800),
            compositor: Vec::new(),
            dpi: None,
            gnome_own_session: false,
            desktop_portal: false,
        }
    }

    /// For a sway Bench, sway's own desktop portal (`xdg-desktop-portal` with
    /// `xdg-desktop-portal-wlr`), which takes pictures of the screen as a sway session's does.
    #[must_use]
    pub fn desktop_portal(mut self) -> Self {
        self.desktop_portal = true;
        self
    }

    /// For a GNOME Bench, GNOME's own session, which has no tray, even where the distribution's
    /// own session is installed.
    #[must_use]
    pub fn gnome_own_session(mut self) -> Self {
        self.gnome_own_session = true;
        self
    }

    /// With an X server that declares `dpi`, for an X11 Bench.
    #[must_use]
    pub fn dpi(mut self, dpi: u16) -> Self {
        self.dpi = Some(dpi);
        self
    }

    /// With `lines` at the end of the compositor's configuration.
    #[must_use]
    pub fn compositor(mut self, lines: &[&str]) -> Self {
        self.compositor
            .extend(lines.iter().map(|line| (*line).to_owned()));
        self
    }

    /// With one fake more, such as the portal, which a Bench carries only when asked.
    #[must_use]
    pub fn with(mut self, fake: Fake) -> Self {
        if !self.fakes.contains(&fake) {
            self.fakes.push(fake);
        }
        self
    }

    /// Without one fake.
    #[must_use]
    pub fn without(mut self, fake: Fake) -> Self {
        self.fakes.retain(|f| *f != fake);
        self
    }

    /// With exactly these fakes.
    #[must_use]
    pub fn only(mut self, fakes: &[Fake]) -> Self {
        self.fakes = fakes.to_vec();
        self
    }

    /// With VNC.
    #[must_use]
    pub fn vnc(mut self) -> Self {
        self.vnc = true;
        self
    }

    /// With VNC on `address`, such as every interface of a container that publishes the port.
    #[must_use]
    pub fn vnc_on(mut self, address: SocketAddr) -> Self {
        self.vnc = true;
        self.vnc_on = Some(address);
        self
    }

    /// Whether a person can attach by VNC: asked for, or an address to serve it on given.
    fn with_vnc(&self) -> bool {
        self.vnc || self.vnc_on.is_some()
    }

    /// Why a Bench of its kind cannot start as these options ask, if it cannot.
    fn refusal(&self) -> Option<String> {
        let desktop: Vec<&str> = self
            .fakes
            .iter()
            .filter(|fake| self.kind.desktop_services().contains(fake))
            .map(|fake| fake.name())
            .collect();
        if !desktop.is_empty() {
            return Some(format!(
                "a {} Bench has its desktop's own services, not the fakes {}",
                self.kind.name(),
                desktop.join(", ")
            ));
        }
        if self.kind == Kind::Gnome && self.with_vnc() {
            return Some("a gnome Bench has no VNC server".to_owned());
        }
        if self.kind == Kind::Gnome && !self.compositor.is_empty() {
            return Some("GNOME Shell has no configuration to add lines to".to_owned());
        }
        if self.kind == Kind::Xfce && !self.compositor.is_empty() {
            return Some("Xfce's window manager has no configuration to add lines to".to_owned());
        }
        if self.kind == Kind::Kde && !self.compositor.is_empty() {
            return Some("KWin has no configuration to add lines to".to_owned());
        }
        if self.kind != Kind::Gnome && self.gnome_own_session {
            return Some("GNOME's own session is for a GNOME Bench".to_owned());
        }
        if self.desktop_portal && self.kind != Kind::Sway {
            return Some("sway's own desktop portal is for a sway Bench".to_owned());
        }
        if self.desktop_portal && self.fakes.contains(&Fake::Portal) {
            return Some("a Bench with sway's own desktop portal has no fake of it".to_owned());
        }
        None
    }
}

/// What teardown found and did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teardown {
    /// The process ids that were stopped.
    pub stopped: Vec<u32>,
    /// Processes still there afterwards (should be empty).
    pub left: Vec<u32>,
    /// What its processes left mounted inside it, unmounted before its directory was removed.
    pub unmounted: Vec<PathBuf>,
}

/// A running Bench.
#[derive(Debug)]
pub struct Bench {
    id: String,
    kind: Kind,
    dir: PathBuf,
    env: Vec<(OsString, OsString)>,
    display: String,
    bus: String,
    ipc: PathBuf,
    vnc_port: Option<u16>,
    /// Whether its VNC server ignores what viewers send: it was started for watching.
    view_only: bool,
    children: Vec<(String, Child)>,
    notifications: Option<Notifications>,
    sni: Option<SniHost>,
    xembed: Option<XEmbedTray>,
    http: Option<HttpServer>,
    file_manager: Option<FileManager>,
    portal: Option<Portal>,
    /// Held while the Bench lives; a Bench whose lock is free was left by a process that ended.
    lock: Option<fs::File>,
    stopped: bool,
}

/// Directories inside a Bench.
mod layout {
    pub const HOME: &str = "home";
    pub const RUN: &str = "run";
    pub const TMP: &str = "tmp";
    pub const REC: &str = "rec";
    pub const WWW: &str = "www";
    pub const BIN: &str = "bin";
    pub const LOG: &str = "log";
}

/// Numbers the Benches a process starts, so that two started at once never share an id: the
/// clock alone told them apart only to its resolution, and a test that starts Benches on several
/// threads at once had two in one directory.
static STARTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The lines a test adds to the compositor's configuration, each ended.
fn extra_lines(options: &Options) -> String {
    options
        .compositor
        .iter()
        .map(|line| format!("{line}\n"))
        .collect()
}

/// An id no other Bench has: the process's, the Bench's number in it, and the time, apart.
fn random_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let number = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{:x}-{number:x}-{nanos:x}", std::process::id())
}

fn wait_for(what: &str, timeout: Duration, mut ready: impl FnMut() -> bool) -> Result<()> {
    let deadline = Instant::now() + timeout;
    while !ready() {
        if Instant::now() > deadline {
            return err(format!("timed out waiting for {what}"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn free_port() -> Result<u16> {
    Ok(std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

fn connectable_unix(path: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

/// An Xfce panel's configuration: one panel along the top edge, with the status tray alone, which
/// holds the session's XEmbed tray and serves as its StatusNotifierItem host.
const XFCE_PANEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfce4-panel" version="1.0">
  <property name="configver" type="int" value="2"/>
  <property name="panels" type="array">
    <value type="int" value="1"/>
    <property name="panel-1" type="empty">
      <property name="position" type="string" value="p=6;x=0;y=0"/>
      <property name="length" type="uint" value="100"/>
      <property name="position-locked" type="bool" value="true"/>
      <property name="size" type="uint" value="28"/>
      <property name="plugin-ids" type="array">
        <value type="int" value="1"/>
      </property>
    </property>
  </property>
  <property name="plugins" type="empty">
    <property name="plugin-1" type="string" value="systray"/>
  </property>
</channel>
"#;

/// Whether the StatusNotifierItem watcher on `connection`'s bus says a host is registered with it.
fn host_registered(connection: &zbus::blocking::Connection) -> bool {
    zbus::blocking::Proxy::new(
        connection,
        fakes::sni::WATCHER,
        fakes::sni::WATCHER_PATH,
        fakes::sni::WATCHER,
    )
    .and_then(|watcher| watcher.get_property::<bool>("IsStatusNotifierHostRegistered"))
    .unwrap_or(false)
}

/// The Wayland display of a GNOME Bench's shell, in the Bench's own runtime directory.
const GNOME_WAYLAND_DISPLAY: &str = "wayland-0";
/// Where distributions install GNOME's settings daemon of the X display.
const XSETTINGS_DAEMON: [&str; 2] = ["/usr/libexec/gsd-xsettings", "/usr/lib/gsd-xsettings"];
/// Where the desktop portal's programs are: off the search path, in `/usr/libexec` on Debian and
/// Ubuntu, in `/usr/lib` on Arch Linux.
const PORTAL_DIRS: [&str; 2] = ["/usr/libexec", "/usr/lib"];
/// The name the settings daemon of the X display owns on the session bus.
const XSETTINGS_NAME: &str = "org.gnome.SettingsDaemon.XSettings";

/// The GNOME session a GNOME Bench plays: the one the distribution logs into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GnomeSession {
    /// GNOME Shell's session mode.
    mode: &'static str,
    /// `XDG_CURRENT_DESKTOP`, from the session file's `DesktopNames`.
    desktop: &'static str,
    /// `XDG_SESSION_DESKTOP` and `DESKTOP_SESSION`: the session's name.
    name: &'static str,
    /// Whether its mode enables a StatusNotifierItem host: Ubuntu's AppIndicator extension.
    tray: bool,
}

impl GnomeSession {
    /// Ubuntu's session where its mode is installed, with its dock, desktop icons and
    /// AppIndicator extensions; GNOME's own elsewhere, which has no tray.
    fn installed() -> GnomeSession {
        if Path::new("/usr/share/gnome-shell/modes/ubuntu.json").is_file() {
            GnomeSession {
                mode: "ubuntu",
                desktop: "ubuntu:GNOME",
                name: "ubuntu",
                tray: true,
            }
        } else {
            GnomeSession::own()
        }
    }

    /// GNOME's own session: no extension, and so no tray.
    fn own() -> GnomeSession {
        GnomeSession {
            mode: "user",
            desktop: "GNOME",
            name: "gnome",
            tray: false,
        }
    }
}

/// Whether a program said `READY=1` on `socket`, as a service tells systemd it is ready
/// (`sd_notify`). Every message waiting there is read.
fn said_ready(socket: &std::os::unix::net::UnixDatagram) -> bool {
    let mut message = [0u8; 4096];
    let mut ready = false;
    while let Ok(length) = socket.recv(&mut message) {
        ready |= message[..length]
            .split(|b| *b == b'\n')
            .any(|line| line == b"READY=1");
    }
    ready
}

/// The display and the authority file of the Xwayland that the process `shell` started: mutter
/// starts it as `Xwayland :N ... -auth FILE ...`.
fn xwayland_of(shell: u32) -> Option<(String, Option<PathBuf>)> {
    use std::os::unix::ffi::OsStrExt as _;
    procs::children(shell).into_iter().find_map(|pid| {
        let line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let args: Vec<&[u8]> = line.split(|b| *b == 0).collect();
        if !args.first()?.ends_with(b"Xwayland") {
            return None;
        }
        let display = args.iter().find(|a| a.starts_with(b":"))?;
        let authority = args
            .iter()
            .position(|a| *a == b"-auth")
            .and_then(|i| args.get(i + 1))
            .map(|path| PathBuf::from(OsStr::from_bytes(path)));
        Some((String::from_utf8_lossy(display).into_owned(), authority))
    })
}

/// Makes `/tmp/.X11-unix`, where X servers put their sockets, writable by all with the sticky
/// bit, as a system's start does: mutter starts no Xwayland in a directory without those
/// permissions, and makes one without them itself where there is none, as in a container.
fn x11_unix_dir() -> Result<()> {
    let dir = Path::new("/tmp/.X11-unix");
    if let Err(e) = fs::create_dir(dir)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return err(format!("cannot make {}: {e}", dir.display()));
    }
    if fs::metadata(dir)?.permissions().mode() & 0o1777 != 0o1777 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o1777)).map_err(|e| {
            Error(format!(
                "{} is not writable by all with the sticky bit, as mutter needs: {e}",
                dir.display()
            ))
        })?;
    }
    Ok(())
}

fn x_socket(display: &str) -> PathBuf {
    let number = display
        .trim_start_matches(':')
        .split('.')
        .next()
        .unwrap_or("0");
    PathBuf::from(format!("/tmp/.X11-unix/X{number}"))
}

impl Bench {
    /// Starts a Bench. Benches left behind by a process that ended without tearing them down
    /// are stopped and removed first.
    pub fn start(options: &Options) -> Result<Bench> {
        if options.vnc_on.is_some_and(|address| address.port() == 0) {
            return err("VNC needs a port to serve on, not 0");
        }
        if let Some(refusal) = options.refusal() {
            return err(refusal);
        }
        procs::adopt_orphans();
        remove_stale(&std::env::temp_dir());
        let id = random_id();
        let dir = std::env::temp_dir().join(format!("{DIR_PREFIX}{id}"));
        // A GNOME Bench has no VNC server, so it cannot be watched.
        let watched = options.kind != Kind::Gnome
            && !options.with_vnc()
            && std::env::var_os(WATCH_VAR).is_some_and(|v| !v.is_empty());
        let options = &Options {
            vnc: options.vnc || watched,
            ..options.clone()
        };
        let mut bench = Bench {
            id,
            kind: options.kind,
            dir,
            env: Vec::new(),
            display: String::new(),
            bus: String::new(),
            ipc: PathBuf::new(),
            vnc_port: None,
            view_only: watched,
            children: Vec::new(),
            notifications: None,
            sni: None,
            xembed: None,
            http: None,
            file_manager: None,
            portal: None,
            lock: None,
            stopped: false,
        };
        // A Bench that fails half-way still tears down what it started.
        match bench.start_inner(options) {
            Ok(()) => Ok(bench),
            Err(e) => {
                let logs = bench.logs_summary();
                let _ = bench.teardown();
                Err(Error(format!("{e}{logs}")))
            }
        }
    }

    fn start_inner(&mut self, options: &Options) -> Result<()> {
        // A directory of its own: one that is there already is another Bench's.
        fs::create_dir(&self.dir)?;
        self.lock = Some(lock_bench_dir(&self.dir)?);
        for sub in [
            layout::HOME,
            layout::RUN,
            layout::TMP,
            layout::REC,
            layout::WWW,
            layout::BIN,
            layout::LOG,
        ] {
            fs::create_dir_all(self.dir.join(sub))?;
        }
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700))?;
        fs::set_permissions(
            self.dir.join(layout::RUN),
            fs::Permissions::from_mode(0o700),
        )?;
        let home = self.dir.join(layout::HOME);
        for sub in [".config", ".local/share", ".cache", ".local/state"] {
            fs::create_dir_all(home.join(sub))?;
        }
        self.base_env();
        // First, so that the services the session bus starts reach it as well.
        if matches!(self.kind, Kind::Gnome | Kind::Xfce | Kind::Kde) {
            self.start_system_bus()?;
        }
        self.start_bus()?;
        match self.kind {
            Kind::X11 => self.start_x11(options)?,
            Kind::Sway => self.start_sway(options)?,
            Kind::Gnome => self.start_gnome(options)?,
            Kind::Xfce => self.start_xfce(options)?,
            Kind::Kde => self.start_kde(options)?,
        }
        if options.desktop_portal {
            self.start_sway_portal()?;
        }
        if let Some(port) = self.vnc_port {
            fs::write(self.dir.join(VNC_PORT_FILE), port.to_string())?;
        }
        self.start_fakes(&options.fakes)?;
        Ok(())
    }

    fn base_env(&mut self) {
        let home = self.dir.join(layout::HOME);
        let inherited_path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
        let mut path = OsString::from(self.dir.join(layout::BIN));
        path.push(":");
        path.push(inherited_path);
        let mut env: Vec<(OsString, OsString)> = vec![
            ("HOME".into(), home.clone().into()),
            ("USER".into(), user().into()),
            ("LOGNAME".into(), user().into()),
            ("PATH".into(), path),
            ("LANG".into(), "C.UTF-8".into()),
            ("TMPDIR".into(), self.dir.join(layout::TMP).into()),
            ("XDG_CONFIG_HOME".into(), home.join(".config").into()),
            ("XDG_DATA_HOME".into(), home.join(".local/share").into()),
            ("XDG_CACHE_HOME".into(), home.join(".cache").into()),
            ("XDG_STATE_HOME".into(), home.join(".local/state").into()),
            ("XDG_RUNTIME_DIR".into(), self.dir.join(layout::RUN).into()),
            (ID_VAR.into(), self.id.clone().into()),
            (DIR_VAR.into(), self.dir.clone().into()),
        ];
        // Tools that find their own installation through these keep working inside.
        for keep in [
            "CARGO_HOME",
            "RUSTUP_HOME",
            "TERM",
            "PLAYWRIGHT_BROWSERS_PATH",
        ] {
            if let Some(value) = std::env::var_os(keep) {
                env.push((keep.into(), value));
            }
        }
        // Without them, the defaults are under the real home, which the Bench replaces.
        let real_home = std::env::var_os("HOME").map(PathBuf::from);
        for (name, default) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
            if std::env::var_os(name).is_none()
                && let Some(real_home) = &real_home
            {
                env.push((name.into(), real_home.join(default).into()));
            }
        }
        self.env = env;
    }

    fn set_env(&mut self, name: &str, value: impl Into<OsString>) {
        let value = value.into();
        if let Some(entry) = self.env.iter_mut().find(|(k, _)| k == name) {
            entry.1 = value;
        } else {
            self.env.push((name.into(), value));
        }
    }

    /// Starts a process with the Bench's environment, its output in the Bench's log directory.
    fn spawn(&mut self, name: &str, program: &str, args: &[&OsStr], stdout: Stdio) -> Result<()> {
        self.spawn_with(name, program, args, stdout, &[])
    }

    /// Starts a process as [`Bench::spawn`] does, with `extra` added to its environment alone.
    fn spawn_with(
        &mut self,
        name: &str,
        program: &str,
        args: &[&OsStr],
        stdout: Stdio,
        extra: &[(&str, &OsStr)],
    ) -> Result<()> {
        let log = fs::File::create(self.dir.join(layout::LOG).join(format!("{name}.log")))?;
        // Its own process group: an interrupt typed at the terminal reaches the program that
        // started the Bench, which then tears the Bench down in order.
        let child = Command::new(program)
            .args(args)
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .envs(extra.iter().copied())
            .current_dir(self.dir.join(layout::HOME))
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(log)
            .process_group(0)
            .spawn()
            .map_err(|e| Error(format!("cannot start {program}: {e}")))?;
        self.children.push((name.to_owned(), child));
        Ok(())
    }

    fn start_bus(&mut self) -> Result<()> {
        let services = self.dir.join("dbus-services");
        fs::create_dir_all(&services)?;
        // A GNOME, Xfce or KDE session's bus starts the services the system installs, as a desktop
        // session's does: the desktop's notification service among them, which the bus starts
        // when it is first asked (`docs/bench.md`). The other kinds' buses start only the Bench's
        // own.
        let system_services = match self.kind {
            Kind::Gnome | Kind::Xfce | Kind::Kde => "\n  <standard_session_servicedirs/>",
            Kind::X11 | Kind::Sway => "",
        };
        // Its socket is where a program looks for the session bus without being told:
        // `$XDG_RUNTIME_DIR/bus`.
        let address = self.start_dbus(
            "dbus",
            "session",
            "bus",
            &format!(
                "\n  <servicedir>{}</servicedir>{system_services}",
                services.display()
            ),
        )?;
        self.bus = address.clone();
        self.set_env("DBUS_SESSION_BUS_ADDRESS", address);
        Ok(())
    }

    /// Starts an empty system bus of the Bench's own, for a session that does not start without
    /// one, as GNOME Shell does not: a container has none, and the machine's, where there is one,
    /// stays out of reach.
    fn start_system_bus(&mut self) -> Result<()> {
        let address = self.start_dbus("system-bus", "system", "system-bus", "")?;
        self.set_env("DBUS_SYSTEM_BUS_ADDRESS", address);
        Ok(())
    }

    /// Starts a bus of `kind` (`session` or `system`) under `name`, listening on `socket` in the
    /// Bench's runtime directory, with `extra` in its configuration, and returns its address once
    /// it answers.
    fn start_dbus(&mut self, name: &str, kind: &str, socket: &str, extra: &str) -> Result<String> {
        let socket = self.dir.join(layout::RUN).join(socket);
        let config = self.dir.join(format!("{name}.conf"));
        fs::write(
            &config,
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>{kind}</type>
  <keep_umask/>
  <listen>unix:path={socket}</listen>
  <auth>EXTERNAL</auth>{extra}
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                socket = socket.display(),
            ),
        )?;
        let arg = OsString::from(format!("--config-file={}", config.display()));
        self.spawn(
            name,
            "dbus-daemon",
            &[arg.as_os_str(), OsStr::new("--nofork")],
            Stdio::null(),
        )?;
        wait_for(&format!("the {kind} bus"), START_TIMEOUT, || {
            connectable_unix(&socket)
        })?;
        Ok(format!("unix:path={}", socket.display()))
    }

    /// The X server's arguments: Xvfb's, or Xvnc's listening on `vnc` when one is given.
    fn x_server_args(&self, options: &Options, vnc: Option<SocketAddr>) -> Vec<OsString> {
        let (w, h) = options.size;
        let mut args: Vec<OsString> = vec![
            "-displayfd".into(),
            "1".into(),
            "-nolisten".into(),
            "tcp".into(),
            "-noreset".into(),
        ];
        if let Some(dpi) = options.dpi {
            args.extend(["-dpi".into(), dpi.to_string().into()]);
        }
        let Some(vnc) = vnc else {
            args.extend(["-screen".into(), "0".into(), format!("{w}x{h}x24").into()]);
            return args;
        };
        args.extend(
            [
                "-geometry",
                &format!("{w}x{h}"),
                "-depth",
                "24",
                "-SecurityTypes",
                "None",
                "-rfbport",
                &vnc.port().to_string(),
            ]
            .map(OsString::from),
        );
        // An address is the one listened on, as wayvnc does; the unspecified one is every
        // interface.
        if !vnc.ip().is_unspecified() {
            args.extend(["-interface".into(), vnc.ip().to_string().into()]);
        }
        if self.view_only {
            args.extend(
                [
                    "-AcceptKeyEvents=0",
                    "-AcceptPointerEvents=0",
                    "-AcceptCutText=0",
                    "-SendCutText=0",
                ]
                .map(OsString::from),
            );
        }
        args
    }

    fn start_x11(&mut self, options: &Options) -> Result<()> {
        self.start_x_server(options)?;
        self.start_i3(options)
    }

    /// The X server, `Xvfb`, or `Xvnc` for a person to attach: `DISPLAY` names it once it answers.
    fn start_x_server(&mut self, options: &Options) -> Result<()> {
        let program = if options.with_vnc() { "Xvnc" } else { "Xvfb" };
        // Xvnc listens on a port that is free when it is chosen, but another program can take it
        // before Xvnc binds it, and Xvnc then ends at once: it is started again on another port.
        // A port that was asked for is tried once.
        let attempts = if options.with_vnc() && options.vnc_on.is_none() {
            3
        } else {
            1
        };
        let mut number = None;
        for _ in 0..attempts {
            let vnc = match (options.with_vnc(), options.vnc_on) {
                (_, Some(address)) => Some(address),
                (true, None) => Some(SocketAddr::from((Ipv4Addr::LOCALHOST, free_port()?))),
                (false, None) => None,
            };
            let port = vnc.map(|address| address.port());
            let args = self.x_server_args(options, vnc);
            let refs: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
            self.spawn("x", program, &refs, Stdio::piped())?;
            let stdout = self
                .children
                .last_mut()
                .and_then(|(_, c)| c.stdout.take())
                .ok_or_else(|| Error("no output from the X server".into()))?;
            number = read_line_with_timeout(stdout, START_TIMEOUT);
            if number.is_some() {
                self.vnc_port = port;
                break;
            }
            let ended = port.is_some()
                && wait_for("the X server to end", Duration::from_secs(1), || {
                    self.ended("x")
                })
                .is_ok();
            if !ended {
                break;
            }
            self.children.retain(|(name, _)| name != "x");
        }
        let number =
            number.ok_or_else(|| Error(format!("{program} did not report its display")))?;
        self.display = format!(":{}", number.trim());
        let display = self.display.clone();
        self.set_env("DISPLAY", display);
        self.set_env("XDG_SESSION_TYPE", "x11");
        wait_for("the X server", START_TIMEOUT, || {
            connectable_unix(&x_socket(&self.display))
        })
    }

    /// i3, the X11 Bench's window manager, with the lines `options` add to its configuration.
    fn start_i3(&mut self, options: &Options) -> Result<()> {
        let ipc = self.dir.join(layout::RUN).join("i3.sock");
        let config = self.dir.join("i3.conf");
        fs::write(
            &config,
            format!(
                "# i3 config file (v4)\nfont pango:monospace 8\nipc-socket {}\nfocus_follows_mouse no\n{}",
                ipc.display(),
                extra_lines(options)
            ),
        )?;
        let config_arg = config.clone().into_os_string();
        self.spawn(
            "i3",
            "i3",
            &[OsStr::new("-c"), config_arg.as_os_str()],
            Stdio::null(),
        )?;
        wait_for("i3", START_TIMEOUT, || connectable_unix(&ipc))?;
        self.ipc = ipc.clone();
        self.set_env("I3SOCK", ipc);
        Ok(())
    }

    fn start_sway(&mut self, options: &Options) -> Result<()> {
        let (w, h) = options.size;
        let run = self.dir.join(layout::RUN);
        let display_file = run.join("xdisplay");
        let config = self.dir.join("sway.conf");
        fs::write(
            &config,
            format!(
                "xwayland force\n\
                 output HEADLESS-1 resolution {w}x{h}\n\
                 exec sh -c 'printf %s \"$DISPLAY\" > {file}.new && mv {file}.new {file}'\n{extra}",
                file = display_file.display(),
                extra = extra_lines(options)
            ),
        )?;
        self.set_env("WLR_BACKENDS", "headless");
        self.set_env("WLR_LIBINPUT_NO_DEVICES", "1");
        self.set_env("WLR_RENDERER", "pixman");
        self.set_env("XDG_SESSION_TYPE", "wayland");
        let config_arg = config.clone().into_os_string();
        // sway refuses to start while the proprietary NVIDIA driver is loaded on the Host, which
        // it reads from the kernel, even headless; the pixman renderer uses no GPU at all.
        self.spawn(
            "sway",
            "sway",
            &[
                OsStr::new("--unsupported-gpu"),
                OsStr::new("-c"),
                config_arg.as_os_str(),
            ],
            Stdio::null(),
        )?;
        let find_ipc = |run: &Path| -> Option<PathBuf> {
            fs::read_dir(run)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .and_then(OsStr::to_str)
                        .is_some_and(|n| n.starts_with("sway-ipc.") && n.ends_with(".sock"))
                })
        };
        wait_for("sway", START_TIMEOUT, || {
            find_ipc(&run).is_some_and(|p| connectable_unix(&p)) && display_file.is_file()
        })?;
        let ipc = find_ipc(&run).unwrap_or_default();
        self.display = fs::read_to_string(&display_file)?.trim().to_owned();
        if self.display.is_empty() {
            return err("sway started no XWayland");
        }
        let wayland = fs::read_dir(&run)?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .find(|n| n.starts_with("wayland-") && !n.ends_with(".lock"))
            .ok_or_else(|| Error("sway made no Wayland socket".into()))?;
        let display = self.display.clone();
        self.set_env("DISPLAY", display);
        self.set_env("WAYLAND_DISPLAY", wayland);
        self.set_env("SWAYSOCK", ipc.clone());
        self.ipc = ipc;
        wait_for("XWayland", START_TIMEOUT, || {
            connectable_unix(&x_socket(&self.display))
        })?;
        if options.with_vnc() {
            self.vnc_port = Some(self.start_vnc(options.vnc_on)?);
        }
        Ok(())
    }

    /// Starts sway's own desktop portal as a sway session runs it, once sway runs, and waits for
    /// it: PipeWire, without which xdg-desktop-portal-wlr ends as it starts; the permission store;
    /// GTK's portal and xdg-desktop-portal-wlr; then the portal's front end, which takes them as
    /// sway's configuration of it does (screenshots and screen casts from wlr, the rest from GTK),
    /// from the Bench's own copy of that configuration, so that what the distribution installs
    /// does not matter. Each with the session's desktop, `sway`, as sway's session gives it.
    fn start_sway_portal(&mut self) -> Result<()> {
        let config = self
            .dir
            .join(layout::HOME)
            .join(".config/xdg-desktop-portal");
        fs::create_dir_all(&config)?;
        fs::write(
            config.join("sway-portals.conf"),
            "[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.Screenshot=wlr\n\
             org.freedesktop.impl.portal.ScreenCast=wlr\n",
        )?;
        let desktop = [("XDG_CURRENT_DESKTOP", OsStr::new("sway"))];
        self.spawn_with("pipewire", "pipewire", &[], Stdio::null(), &desktop)?;
        let pipewire = self.dir.join(layout::RUN).join("pipewire-0");
        wait_for("PipeWire", START_TIMEOUT, || connectable_unix(&pipewire))?;
        let bus = zbus::blocking::connection::Builder::address(self.bus.as_str())?.build()?;
        let bus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        for (program, name) in [
            (
                "xdg-permission-store",
                "org.freedesktop.impl.portal.PermissionStore",
            ),
            (
                "xdg-desktop-portal-gtk",
                "org.freedesktop.impl.portal.desktop.gtk",
            ),
            (
                "xdg-desktop-portal-wlr",
                "org.freedesktop.impl.portal.desktop.wlr",
            ),
            ("xdg-desktop-portal", "org.freedesktop.portal.Desktop"),
        ] {
            let path = PORTAL_DIRS
                .iter()
                .map(|dir| Path::new(dir).join(program))
                .find(|path| path.is_file())
                .ok_or_else(|| Error(format!("{program} is not installed")))?;
            let path = path.to_string_lossy().into_owned();
            self.spawn_with(program, &path, &[], Stdio::null(), &desktop)?;
            wait_for(&format!("{name} on the session bus"), START_TIMEOUT, || {
                zbus::names::BusName::try_from(name)
                    .ok()
                    .and_then(|name| bus.name_has_owner(name).ok())
                    .unwrap_or(false)
            })?;
        }
        Ok(())
    }

    /// Starts GNOME Shell headless, with a virtual monitor of the Bench's size, in the session the
    /// distribution logs into, and waits for what that session has once it runs: its Xwayland
    /// display, its notification service, the settings daemon of its X display and, where the
    /// session has one, its tray.
    fn start_gnome(&mut self, options: &Options) -> Result<()> {
        let session = if options.gnome_own_session {
            GnomeSession::own()
        } else {
            GnomeSession::installed()
        };
        // As the display manager and gnome-session set them for a GNOME session on Wayland before
        // the shell starts; the shell's displays come once it runs.
        let names = [
            ("XDG_SESSION_TYPE", "wayland"),
            ("XDG_CURRENT_DESKTOP", session.desktop),
            ("XDG_SESSION_DESKTOP", session.name),
            ("DESKTOP_SESSION", session.name),
            ("GNOME_SHELL_SESSION_MODE", session.mode),
        ];
        for (name, value) in names {
            self.set_env(name, value);
        }
        let bus = zbus::blocking::connection::Builder::address(self.bus.as_str())?.build()?;
        let bus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        // The services the bus starts get the session's environment, as gnome-session gives it to
        // the bus before it starts the shell.
        self.update_activation_environment(&bus, &names.map(|(name, _)| name))?;
        x11_unix_dir()?;
        // GNOME Shell tells systemd that it is ready, once its extensions are enabled, through the
        // socket NOTIFY_SOCKET names: here, one of the Bench's.
        let ready_socket = self.dir.join(layout::RUN).join("shell-ready");
        let ready = std::os::unix::net::UnixDatagram::bind(&ready_socket)?;
        ready.set_nonblocking(true)?;
        let (w, h) = options.size;
        let monitor = OsString::from(format!("{w}x{h}"));
        let mode = OsString::from(format!("--mode={}", session.mode));
        self.spawn_with(
            "gnome-shell",
            "gnome-shell",
            &[
                OsStr::new("--headless"),
                OsStr::new("--virtual-monitor"),
                &monitor,
                OsStr::new("--wayland-display"),
                OsStr::new(GNOME_WAYLAND_DISPLAY),
                &mode,
            ],
            Stdio::null(),
            &[("NOTIFY_SOCKET", ready_socket.as_os_str())],
        )?;
        let mut is_ready = false;
        wait_for("GNOME Shell to be ready", GNOME_START_TIMEOUT, || {
            is_ready = is_ready || said_ready(&ready);
            is_ready || self.ended("gnome-shell")
        })?;
        if !is_ready {
            return err("gnome-shell ended before it was ready");
        }
        // mutter starts Xwayland with the display and the authority file for the session's X
        // clients on its command line.
        let shell = self.child_id("gnome-shell")?;
        let mut xwayland = None;
        wait_for("GNOME Shell's Xwayland", START_TIMEOUT, || {
            xwayland = xwayland_of(shell);
            xwayland.is_some()
        })?;
        let (display, authority) = xwayland.unwrap_or_default();
        self.display = display.clone();
        self.set_env("DISPLAY", display);
        self.set_env("WAYLAND_DISPLAY", GNOME_WAYLAND_DISPLAY);
        let mut shared = vec!["DISPLAY", "WAYLAND_DISPLAY"];
        if let Some(authority) = authority {
            self.set_env("XAUTHORITY", authority);
            shared.push("XAUTHORITY");
        }
        let wayland = self.dir.join(layout::RUN).join(GNOME_WAYLAND_DISPLAY);
        wait_for("Xwayland and the Wayland display", START_TIMEOUT, || {
            connectable_unix(&x_socket(&self.display)) && connectable_unix(&wayland)
        })?;
        self.update_activation_environment(&bus, &shared)?;
        // The desktop's own services, which the shell started: its notification service, which
        // the bus starts at the shell's asking, and the tray of its AppIndicator extension.
        let mut names = vec![fakes::notifications::NAME];
        if session.tray {
            names.push(fakes::sni::WATCHER);
        }
        // And the settings daemon of the X display, which the session starts once Xwayland runs:
        // X clients read the desktop's settings from it, as XSETTINGS and as X resources such as
        // `Xft.dpi`. It is ready once it owns its name, as systemd tells for its unit.
        let xsettings = XSETTINGS_DAEMON.iter().find(|p| Path::new(p).is_file());
        if let Some(program) = xsettings {
            self.spawn("gsd-xsettings", program, &[], Stdio::null())?;
            names.push(XSETTINGS_NAME);
        }
        for name in names {
            wait_for(&format!("{name} on the session bus"), START_TIMEOUT, || {
                zbus::names::BusName::try_from(name)
                    .ok()
                    .and_then(|name| bus.name_has_owner(name).ok())
                    .unwrap_or(false)
            })?;
        }
        // And the settings serve the display, which a client that starts at once reads.
        if xsettings.is_some() {
            wait_for("XSETTINGS on the display", START_TIMEOUT, || {
                x11::screen_selection_owned(&self.display, "_XSETTINGS_S").unwrap_or(false)
            })?;
        }
        Ok(())
    }

    /// Xfce on the X server: its window manager, its settings daemon and its panel, whose one
    /// plugin is the status tray, the session's XEmbed tray and StatusNotifierItem host, as
    /// xfce4-session starts them; its notification service the bus starts when it is first asked.
    fn start_xfce(&mut self, options: &Options) -> Result<()> {
        // As the display manager sets them for an Xfce session.
        let names = [
            ("XDG_CURRENT_DESKTOP", "XFCE"),
            ("XDG_SESSION_DESKTOP", "xfce"),
            ("DESKTOP_SESSION", "xfce"),
        ];
        for (name, value) in names {
            self.set_env(name, value);
        }
        self.start_x_server(options)?;
        let bus = zbus::blocking::connection::Builder::address(self.bus.as_str())?.build()?;
        let bus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        let mut shared: Vec<&str> = names.map(|(name, _)| name).to_vec();
        shared.extend(["DISPLAY", "XDG_SESSION_TYPE"]);
        self.update_activation_environment(&bus, &shared)?;
        // The panel as its first start would make it once a person chose: one panel at the top,
        // with the status tray alone, so that no dialog asks.
        let channel = self
            .dir
            .join(layout::HOME)
            .join(".config/xfce4/xfconf/xfce-perchannel-xml");
        fs::create_dir_all(&channel)?;
        fs::write(channel.join("xfce4-panel.xml"), XFCE_PANEL)?;
        self.spawn("xfwm4", "xfwm4", &[], Stdio::null())?;
        self.spawn(
            "xfsettingsd",
            "xfsettingsd",
            &[OsStr::new("--no-daemon")],
            Stdio::null(),
        )?;
        self.spawn("xfce4-panel", "xfce4-panel", &[], Stdio::null())?;
        wait_for("Xfce's window manager", START_TIMEOUT, || {
            x11::window_manager_runs(&self.display).unwrap_or(false)
        })?;
        wait_for("the panel's XEmbed tray", START_TIMEOUT, || {
            x11::screen_selection_owned(&self.display, "_NET_SYSTEM_TRAY_S").unwrap_or(false)
        })?;
        wait_for("XSETTINGS on the display", START_TIMEOUT, || {
            x11::screen_selection_owned(&self.display, "_XSETTINGS_S").unwrap_or(false)
        })?;
        wait_for("the panel's StatusNotifierItem host", START_TIMEOUT, || {
            zbus::names::BusName::try_from(fakes::sni::WATCHER)
                .ok()
                .and_then(|name| bus.name_has_owner(name).ok())
                .unwrap_or(false)
        })?;
        Ok(())
    }

    /// KDE Plasma on the X server, as startplasma-x11 starts the parts a test meets: KWin, the
    /// KDE daemon, one of whose modules is the StatusNotifierItem watcher, Plasma's shell, whose
    /// system tray is the StatusNotifierItem host and whose notification server serves the session
    /// bus, and xembedsniproxy, which holds the XEmbed tray selection and shows each XEmbed icon
    /// as a StatusNotifierItem. The shell makes its default layout at its first start, a panel
    /// with the system tray, with no dialog.
    fn start_kde(&mut self, options: &Options) -> Result<()> {
        // As the display manager and startplasma-x11 set them for a Plasma session on X11.
        let names = [
            ("XDG_CURRENT_DESKTOP", "KDE"),
            ("XDG_SESSION_DESKTOP", "KDE"),
            ("DESKTOP_SESSION", "plasma"),
            ("KDE_FULL_SESSION", "true"),
            ("KDE_SESSION_VERSION", "5"),
        ];
        for (name, value) in names {
            self.set_env(name, value);
        }
        self.start_x_server(options)?;
        let connection =
            zbus::blocking::connection::Builder::address(self.bus.as_str())?.build()?;
        let bus = zbus::blocking::fdo::DBusProxy::new(&connection)?;
        let mut shared: Vec<&str> = names.map(|(name, _)| name).to_vec();
        shared.extend(["DISPLAY", "XDG_SESSION_TYPE"]);
        self.update_activation_environment(&bus, &shared)?;
        let owned = |name: &str| {
            zbus::names::BusName::try_from(name)
                .ok()
                .and_then(|name| bus.name_has_owner(name).ok())
                .unwrap_or(false)
        };
        self.spawn("kwin_x11", "kwin_x11", &[], Stdio::null())?;
        wait_for("KWin", KDE_START_TIMEOUT, || {
            x11::window_manager_runs(&self.display).unwrap_or(false)
        })?;
        self.spawn("kded5", "kded5", &[], Stdio::null())?;
        wait_for(
            "the KDE daemon's StatusNotifierItem watcher",
            KDE_START_TIMEOUT,
            || owned(fakes::sni::WATCHER),
        )?;
        self.spawn("plasmashell", "plasmashell", &[], Stdio::null())?;
        wait_for(
            "Plasma's system tray as the StatusNotifierItem host",
            KDE_START_TIMEOUT,
            || host_registered(&connection),
        )?;
        wait_for("Plasma's notification server", KDE_START_TIMEOUT, || {
            owned(fakes::notifications::NAME)
        })?;
        self.spawn("xembedsniproxy", "xembedsniproxy", &[], Stdio::null())?;
        wait_for("xembedsniproxy's XEmbed tray", KDE_START_TIMEOUT, || {
            x11::screen_selection_owned(&self.display, "_NET_SYSTEM_TRAY_S").unwrap_or(false)
        })?;
        Ok(())
    }

    /// Gives the services the session bus starts from now on the Bench's value of each of
    /// `names`, as a desktop session does for its own (`UpdateActivationEnvironment`).
    fn update_activation_environment(
        &self,
        bus: &zbus::blocking::fdo::DBusProxy<'_>,
        names: &[&str],
    ) -> Result<()> {
        let mut environment = std::collections::HashMap::new();
        for name in names {
            if let Some(value) = self.var(name).and_then(OsStr::to_str) {
                environment.insert(*name, value);
            }
        }
        Ok(bus.update_activation_environment(environment)?)
    }

    /// The process id of the Bench's own program started under `name`.
    fn child_id(&self, name: &str) -> Result<u32> {
        self.children
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, child)| child.id())
            .ok_or_else(|| Error(format!("the Bench started no {name}")))
    }

    /// Starts wayvnc on `asked`, or on a free port of the loopback interface. A free port is free
    /// when it is chosen, but another program can take it before wayvnc listens, which then ends
    /// at once: it is tried again on another port. A port that was asked for is tried once.
    fn start_vnc(&mut self, asked: Option<SocketAddr>) -> Result<u16> {
        let attempts = if asked.is_some() { 1 } else { 3 };
        for _ in 0..attempts {
            let address = match asked {
                Some(address) => address,
                None => SocketAddr::from((Ipv4Addr::LOCALHOST, free_port()?)),
            };
            let ip_arg = OsString::from(address.ip().to_string());
            let port_arg = OsString::from(address.port().to_string());
            let mut args = vec![ip_arg.as_os_str(), port_arg.as_os_str()];
            if self.view_only {
                args.insert(0, OsStr::new("--disable-input"));
            }
            self.spawn("vnc", "wayvnc", &args, Stdio::null())?;
            let reach = if address.ip().is_unspecified() {
                SocketAddr::from((Ipv4Addr::LOCALHOST, address.port()))
            } else {
                address
            };
            let listening = || std::net::TcpStream::connect(reach).is_ok();
            wait_for("wayvnc", START_TIMEOUT, || listening() || self.ended("vnc"))?;
            if listening() {
                return Ok(address.port());
            }
            self.children.retain(|(name, _)| name != "vnc");
        }
        err(if attempts == 1 {
            "wayvnc ended before it listened".to_owned()
        } else {
            format!("wayvnc ended {attempts} times before it listened")
        })
    }

    /// Whether the child started under `name` has ended (it is reaped if so).
    fn ended(&mut self, name: &str) -> bool {
        self.children
            .iter_mut()
            .filter(|(n, _)| n == name)
            .any(|(_, child)| matches!(child.try_wait(), Ok(Some(_))))
    }

    fn start_fakes(&mut self, fakes: &[Fake]) -> Result<()> {
        let rec = self.dir.join(layout::REC);
        for fake in fakes {
            let recorder = || Recorder::create(&rec.join(format!("{}.jsonl", fake.name())));
            match fake {
                Fake::Notifications => {
                    self.notifications = Some(Notifications::start(&self.bus, recorder()?)?);
                }
                Fake::Sni => self.sni = Some(SniHost::start(&self.bus, recorder()?)?),
                Fake::XEmbed => {
                    self.xembed = Some(XEmbedTray::start(&self.display, recorder()?)?);
                }
                Fake::Opener => {
                    fakes::opener::install(&self.dir.join(layout::BIN), &rec.join("opener"))?;
                }
                Fake::Http => {
                    let server = HttpServer::start(&self.dir.join(layout::WWW), recorder()?)?;
                    self.set_env(MIRROR_VAR, server.url());
                    self.http = Some(server);
                }
                Fake::FileManager => {
                    self.file_manager = Some(FileManager::start(&self.bus, recorder()?)?);
                }
                Fake::Portal => self.portal = Some(Portal::start(&self.bus, recorder()?)?),
            }
        }
        Ok(())
    }

    /// The Bench's id, as [`ID_VAR`] carries it.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The Bench's kind.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The Bench's directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The home directory inside the Bench.
    pub fn home(&self) -> PathBuf {
        self.dir.join(layout::HOME)
    }

    /// The X display, such as `:12`.
    pub fn display(&self) -> &str {
        &self.display
    }

    /// The text on the Bench's clipboard, as a program pasting it would get it; `None` when there
    /// is none within `wait`.
    pub fn clipboard_text(&self, wait: std::time::Duration) -> Result<Option<String>> {
        self.display_lives()?;
        x11::clipboard_text(&self.display, wait).map_err(|e| self.explain(e))
    }

    /// The client windows on the Bench's display, with their Structural signals only.
    pub fn x11_windows(&self) -> Result<Vec<x11::XWindow>> {
        self.display_lives()?;
        x11::windows(&self.display).map_err(|e| self.explain(e))
    }

    /// The size of the Bench's screen.
    pub fn screen_size(&self) -> Result<(u32, u32)> {
        self.display_lives()?;
        x11::screen_size(&self.display).map_err(|e| self.explain(e))
    }

    /// The Bench's own programs that have ended, and how: its display server, its window manager
    /// or compositor, and the programs its fakes started. A display that refuses connections
    /// usually means one of them ended; a test can say which.
    pub fn ended_programs(&self) -> Vec<String> {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        self.children
            .iter()
            .filter_map(|(name, child)| {
                let pid = Pid::from_raw(i32::try_from(child.id()).ok()?)?;
                // Looked at without reaping, so that the teardown still finds it.
                let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
                let status = waitid(WaitId::Pid(pid), options).ok()??;
                Some(match (status.exit_status(), status.terminating_signal()) {
                    (Some(code), _) => format!("{name} ended with status {code}"),
                    (None, Some(signal)) => format!("{name} ended by signal {signal}"),
                    (None, None) => format!("{name} ended"),
                })
            })
            .collect()
    }

    /// Fails when the program that serves the Bench's display has ended: the display's number may
    /// already be another Bench's, whose windows a look would find.
    fn display_lives(&self) -> Result<()> {
        let ended = self.ended_programs();
        let server_ended = format!("{} ended", self.kind.display_program());
        let server = ended.iter().any(|e| e.starts_with(&server_ended));
        if server {
            return err(format!(
                "the Bench's display is gone: of the Bench's programs, {}",
                ended.join(", ")
            ));
        }
        Ok(())
    }

    /// `e`, with the Bench's programs that have ended, if any.
    fn explain(&self, e: Error) -> Error {
        let ended = self.ended_programs();
        if ended.is_empty() {
            e
        } else {
            Error(format!(
                "{e}; of the Bench's programs, {}",
                ended.join(", ")
            ))
        }
    }

    /// The pixels of a window on the Bench's display; for tray icons, the one kind of picture
    /// a test may look at (ADR 0006).
    pub fn pixels(&self, window: u32) -> Result<x11::Pixels> {
        self.display_lives()?;
        x11::pixels(&self.display, window).map_err(|e| self.explain(e))
    }

    /// The session bus address.
    pub fn bus(&self) -> &str {
        &self.bus
    }

    /// The compositor's IPC socket (i3's or sway's); empty in a Bench of a desktop's own, GNOME,
    /// Xfce or KDE Plasma, which has none.
    pub fn ipc(&self) -> &Path {
        &self.ipc
    }

    /// The VNC port a person can attach to, when the Bench was started with VNC.
    pub fn vnc_port(&self) -> Option<u16> {
        self.vnc_port
    }

    /// Whether its VNC server takes no input: it was started for watching ([`WATCH_VAR`]).
    pub fn view_only(&self) -> bool {
        self.view_only
    }

    /// The environment every process inside the Bench gets.
    pub fn env(&self) -> impl Iterator<Item = (&OsStr, &OsStr)> {
        self.env.iter().map(|(k, v)| (k.as_os_str(), v.as_os_str()))
    }

    /// One variable of that environment.
    pub fn var(&self, name: &str) -> Option<&OsStr> {
        self.env
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_os_str())
    }

    /// A command that runs inside the Bench: its environment and nothing else from outside, in
    /// the Bench's home.
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.env_clear().envs(self.env()).current_dir(self.home());
        cmd
    }

    /// Runs the compositor's message tool (`i3-msg` or `swaymsg`) with `args`. GNOME Shell, Xfce's
    /// window manager and KWin have none: a Bench of a desktop's own fails.
    pub fn msg(&self, args: &[&str]) -> Result<Output> {
        let tool = match self.kind {
            Kind::X11 => "i3-msg",
            Kind::Sway => "swaymsg",
            Kind::Gnome => return err("GNOME Shell has no message tool"),
            Kind::Xfce => return err("Xfce's window manager has no message tool"),
            Kind::Kde => return err("KWin has no message tool"),
        };
        Ok(self
            .command(tool)
            .arg("-s")
            .arg(&self.ipc)
            .args(args)
            .output()?)
    }

    /// The directory the HTTP server serves.
    pub fn www(&self) -> PathBuf {
        self.dir.join(layout::WWW)
    }

    /// The HTTP server's address, when it runs.
    pub fn http_url(&self) -> Option<String> {
        self.http.as_ref().map(HttpServer::url)
    }

    /// Makes the HTTP server misbehave for one path.
    pub fn http_trouble(&self, path: &str, trouble: Trouble) {
        if let Some(http) = &self.http {
            http.trouble(path, trouble);
        }
    }

    /// The fake portal, when the Bench carries it.
    pub fn portal(&self) -> Option<&Portal> {
        self.portal.as_ref()
    }

    /// Lets the HTTP server behave again for one path.
    pub fn http_clear_trouble(&self, path: &str) {
        if let Some(http) = &self.http {
            http.clear_trouble(path);
        }
    }

    /// What a fake recorded so far.
    pub fn recorded(&self, fake: Fake) -> Vec<Value> {
        if fake == Fake::Opener {
            return self
                .opened()
                .into_iter()
                .map(|o| serde_json::json!({ "args": o.args, "env": o.env }))
                .collect();
        }
        record::read(
            &self
                .dir
                .join(layout::REC)
                .join(format!("{}.jsonl", fake.name())),
        )
    }

    /// Every call of the opener so far.
    pub fn opened(&self) -> Vec<Opened> {
        fakes::opener::read(&self.dir.join(layout::REC).join("opener"))
    }

    /// Invokes an action of a notification, as a click on it would.
    pub fn invoke_notification(&self, id: u32, action: &str) -> Result<()> {
        match &self.notifications {
            Some(n) => n.invoke(id, action),
            None => err("the Bench has no notification service"),
        }
    }

    /// Stops the notification service, as a notification daemon that exits would.
    pub fn stop_notifications(&mut self) {
        if let Some(notifications) = self.notifications.take() {
            notifications.stop();
        }
    }

    /// The items registered at the StatusNotifierItem host now.
    pub fn sni_items(&self) -> Vec<String> {
        self.sni.as_ref().map(SniHost::items).unwrap_or_default()
    }

    /// Stops the XEmbed tray, as a panel that exits would.
    pub fn stop_xembed(&mut self) {
        if let Some(tray) = self.xembed.take() {
            tray.stop();
        }
    }

    /// Fails when the Bench's desktop has the real service that `fake` stands in for, as a GNOME
    /// Bench has: the fake would compete with it.
    fn refuse_desktop_service(&self, fake: Fake) -> Result<()> {
        if self.kind.desktop_services().contains(&fake) {
            return err(format!(
                "a {} Bench has its desktop's own service, not the fake {}",
                self.kind.name(),
                fake.name()
            ));
        }
        Ok(())
    }

    /// Starts an XEmbed tray, as a panel that starts would.
    pub fn start_xembed(&mut self) -> Result<()> {
        self.refuse_desktop_service(Fake::XEmbed)?;
        if self.xembed.is_none() {
            let recorder = Recorder::create(&self.dir.join(layout::REC).join("xembed.jsonl"))?;
            self.xembed = Some(XEmbedTray::start(&self.display, recorder)?);
        }
        Ok(())
    }

    /// Starts an XEmbed tray that takes the selection from the one that holds it, as a panel that
    /// starts after another tray does. Fails while the Bench's own tray runs.
    pub fn take_over_xembed(&mut self) -> Result<()> {
        self.refuse_desktop_service(Fake::XEmbed)?;
        if self.xembed.is_some() {
            return err("the Bench's XEmbed tray runs already");
        }
        let recorder = Recorder::create(&self.dir.join(layout::REC).join("xembed.jsonl"))?;
        self.xembed = Some(XEmbedTray::take_over(&self.display, recorder)?);
        Ok(())
    }

    /// Chooses the entry labelled `label` of the menu of a registered StatusNotifierItem, as a
    /// click on it in a panel's menu does.
    pub fn choose_sni_menu(&self, item: &str, label: &str) -> Result<()> {
        match &self.sni {
            Some(host) => host.choose(item, label),
            None => err("the Bench has no StatusNotifierItem host"),
        }
    }

    /// Activates a registered StatusNotifierItem, as a click on it in a panel does.
    pub fn activate_sni(&self, item: &str, x: i32, y: i32) -> Result<()> {
        match &self.sni {
            Some(host) => host.activate(item, x, y),
            None => err("the Bench has no StatusNotifierItem host"),
        }
    }

    /// Stops the StatusNotifierItem host, as a panel that exits would.
    pub fn stop_sni(&mut self) {
        if let Some(host) = self.sni.take() {
            host.stop();
        }
    }

    /// Starts a StatusNotifierItem watcher that no host has registered with, as a desktop's
    /// watcher service is while no panel shows items. Stopped like the host, with `stop_sni`.
    pub fn start_sni_without_host(&mut self) -> Result<()> {
        self.refuse_desktop_service(Fake::Sni)?;
        if self.sni.is_none() {
            let recorder = Recorder::create(&self.dir.join(layout::REC).join("sni.jsonl"))?;
            self.sni = Some(SniHost::start_with(&self.bus, recorder, false)?);
        }
        Ok(())
    }

    /// Starts a StatusNotifierItem host, as a panel that starts would.
    pub fn start_sni(&mut self) -> Result<()> {
        self.refuse_desktop_service(Fake::Sni)?;
        if self.sni.is_none() {
            let recorder = Recorder::create(&self.dir.join(layout::REC).join("sni.jsonl"))?;
            self.sni = Some(SniHost::start(&self.bus, recorder)?);
        }
        Ok(())
    }

    /// Makes a locale such as `ja_JP.UTF-8` available to commands started from now on. A locale
    /// the Host lacks is compiled into the Bench with `localedef` and found through `LOCPATH`.
    ///
    /// With `LOCPATH` set, glibc no longer reads the Host's locale archive, so in this Bench only
    /// `C`, `C.UTF-8`, the locales added here and locales installed as directories remain.
    pub fn add_locale(&mut self, name: &str) -> Result<()> {
        let (input, charmap) = name
            .split_once('.')
            .ok_or_else(|| Error(format!("a locale name like ja_JP.UTF-8, not {name}")))?;
        let normalized = format!("{input}.{}", charmap.to_lowercase().replace('-', ""));
        let installed = Command::new("locale").arg("-a").output()?;
        if String::from_utf8_lossy(&installed.stdout)
            .lines()
            .any(|l| l == name || l == normalized)
        {
            return Ok(());
        }
        let dir = self.dir.join("locale");
        fs::create_dir_all(&dir)?;
        let output = Command::new("localedef")
            .args(["-i", input, "-f", charmap])
            .arg(dir.join(name))
            .output()
            .map_err(|e| Error(format!("cannot run localedef: {e}")))?;
        // 0: built; 1: built, with warnings; anything else: not built.
        let built = matches!(output.status.code(), Some(0 | 1));
        if !built || !dir.join(name).join("LC_CTYPE").is_file() {
            return err(format!(
                "localedef could not build {name} ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        self.set_env("LOCPATH", dir);
        Ok(())
    }

    fn marker(&self) -> Vec<u8> {
        format!("{ID_VAR}={}", self.id).into_bytes()
    }

    /// The process ids of every live process that belongs to the Bench: see [`procs`] for how
    /// they are found.
    pub fn processes(&self) -> Vec<u32> {
        let marker = self.marker();
        procs::members(procs::Scope {
            marker: &marker,
            dir: &self.dir,
        })
    }

    fn stop_members(&self, pids: &[u32]) -> Vec<u32> {
        procs::stop(pids, || self.processes(), procs::GRACE)
    }

    /// A summary of the Bench's process logs, for error messages.
    fn logs_summary(&self) -> String {
        let mut out = String::new();
        if let Ok(entries) = fs::read_dir(self.dir.join(layout::LOG)) {
            for entry in entries.flatten() {
                let text = fs::read_to_string(entry.path()).unwrap_or_default();
                let tail: Vec<&str> = text.lines().rev().take(5).collect();
                if !tail.is_empty() {
                    out.push_str(&format!(
                        "\n--- {}:\n{}",
                        entry.file_name().to_string_lossy(),
                        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
                    ));
                }
            }
        }
        out
    }

    /// Stops every process of the Bench by process id and removes its directory.
    pub fn stop(mut self) -> Result<Teardown> {
        self.teardown()
    }

    fn teardown(&mut self) -> Result<Teardown> {
        if self.stopped {
            return Ok(Teardown {
                stopped: Vec::new(),
                left: Vec::new(),
                unmounted: Vec::new(),
            });
        }
        self.stopped = true;
        let mut stopped = Vec::new();
        // What runs inside first, so a client that stopped answering cannot hold up a fake.
        let own: Vec<u32> = self.children.iter().map(|(_, c)| c.id()).collect();
        let inside: Vec<u32> = self
            .processes()
            .into_iter()
            .filter(|p| !own.contains(p))
            .collect();
        stopped.extend(self.stop_members(&inside));
        // Then the fakes, which talk to the bus and the display.
        drop(self.notifications.take());
        drop(self.file_manager.take());
        if let Some(s) = self.sni.take() {
            s.stop();
        }
        if let Some(x) = self.xembed.take() {
            x.stop();
        }
        if let Some(h) = self.http.take() {
            h.stop();
        }
        // Then the session's own processes in reverse order of starting: the compositor before
        // the display before the bus. They are this process's children, so their ids are safe.
        while let Some((_, mut child)) = self.children.pop() {
            let pid = child.id();
            stopped.extend(procs::stop(&[pid], || vec![pid], procs::GRACE));
            let _ = child.wait();
        }
        // Anything the session's processes started on their way out, such as XWayland, and what
        // that started in turn: swept again while any is left, a few times at the most.
        let mut left = self.processes();
        for _ in 0..5 {
            if left.is_empty() {
                break;
            }
            stopped.extend(self.stop_members(&left));
            left = self.processes();
        }
        let unmounted = unmount_inside(&self.dir);
        // What is still mounted inside would lose its files to the removal: the directory stays.
        let mounted = mounts_inside(&self.dir);
        let removed = if mounted.is_empty() {
            fs::remove_dir_all(&self.dir).map_err(|e| e.to_string())
        } else {
            Err(format!("still mounted inside it: {mounted:?}"))
        };
        // Only now may another Bench's cleanup consider this directory.
        drop(self.lock.take());
        stopped.sort_unstable();
        stopped.dedup();
        if let Err(e) = removed
            && self.dir.exists()
        {
            return err(format!("could not remove {}: {e}", self.dir.display()));
        }
        Ok(Teardown {
            stopped,
            left,
            unmounted,
        })
    }
}

/// The mount points inside `dir`, the deepest first, from this process's mount table.
fn mounts_inside(dir: &Path) -> Vec<PathBuf> {
    fs::read("/proc/self/mountinfo")
        .map(|table| mount_points_inside(&table, dir))
        .unwrap_or_default()
}

/// The mount points inside `dir` that a mount table (`/proc/self/mountinfo`) lists, the deepest
/// first; a point mounted over more than once is there once for each mount. A path in the table
/// need not be text.
fn mount_points_inside(table: &[u8], dir: &Path) -> Vec<PathBuf> {
    let mut points: Vec<PathBuf> = table
        .split(|b| *b == b'\n')
        .filter_map(|line| line.split(|b| *b == b' ').nth(4))
        .map(|field| PathBuf::from(unescape_mount_field(field)))
        .filter(|point| point.starts_with(dir) && point != dir)
        .collect();
    points.sort_by_key(|point| std::cmp::Reverse(point.components().count()));
    points
}

/// A field of the mount table, where a space, a tab, a newline and a backslash are written as
/// three octal digits after a backslash.
fn unescape_mount_field(bytes: &[u8]) -> OsString {
    use std::os::unix::ffi::OsStringExt as _;
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal = bytes
            .get(i + 1..i + 4)
            .filter(|d| bytes[i] == b'\\' && d.iter().all(|b| (b'0'..=b'7').contains(b)));
        match octal.and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    OsString::from_vec(out)
}

/// Unmounts what is mounted inside `dir` and returns the mount points it unmounted, as teardown
/// does before it removes a Bench's directory: the image of an AppImage whose program teardown
/// does not find, or stopped before the image was unmounted (the runtime's own watchdog unmounts
/// it a moment later, too late for the removal), keeps the directory from being removed. A user's
/// own FUSE mount is unmounted by the user's `fusermount3` or `fusermount`, lazily, since a
/// process may still hold it.
pub fn unmount_inside(dir: &Path) -> Vec<PathBuf> {
    // Never a relative path, which every mount point would be inside, nor the root.
    if !dir.is_absolute() || dir.parent().is_none() {
        return Vec::new();
    }
    mounts_inside(dir)
        .into_iter()
        .filter(|point| {
            ["fusermount3", "fusermount"].iter().any(|tool| {
                Command::new(tool)
                    .args(["-u", "-z"])
                    .arg(point)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success())
            })
        })
        .collect()
}

/// Every Bench directory's name starts with this.
const DIR_PREFIX: &str = "yb-";
/// The lock file in a Bench's directory.
const LOCK: &str = ".lock";

/// Takes the Bench's lock. The file is locked under another name and then moved into place, so
/// no cleanup can ever find it unlocked while its Bench lives.
fn lock_bench_dir(dir: &Path) -> Result<fs::File> {
    let fresh = dir.join(".lock.new");
    let file = fs::File::create(&fresh)?;
    file.lock()?;
    fs::rename(&fresh, dir.join(LOCK))?;
    Ok(file)
}

/// Stops and removes the Benches under `parent` whose lock is free: the process that started
/// them ended without tearing them down, for example when a test run was killed.
fn remove_stale(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix(DIR_PREFIX)) else {
            continue;
        };
        let dir = entry.path();
        let Ok(lock) = fs::File::open(dir.join(LOCK)) else {
            continue;
        };
        if lock.try_lock().is_err() {
            continue;
        }
        let marker = format!("{ID_VAR}={id}").into_bytes();
        let scope = procs::Scope {
            marker: &marker,
            dir: &dir,
        };
        procs::stop(
            &procs::members(scope),
            || procs::members(scope),
            procs::GRACE,
        );
        // As teardown does: what is still mounted inside goes first, or the directory stays.
        unmount_inside(&dir);
        if mounts_inside(&dir).is_empty() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = self.teardown();
    }
}

fn read_line_with_timeout(stdout: std::process::ChildStdout, timeout: Duration) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let mut reader = BufReader::new(stdout);
        let _ = reader.read_line(&mut line);
        let _ = tx.send(line);
        // Keep draining so the X server never blocks on a full pipe.
        let mut sink = Vec::new();
        let _ = reader.read_to_end(&mut sink);
    });
    rx.recv_timeout(timeout)
        .ok()
        .filter(|l| !l.trim().is_empty())
}

fn user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "tester".to_owned())
}

#[cfg(test)]
mod options_tests {
    use super::*;

    /// The fakes each kind carries by default. The desktops' own Bench tests assert them too, but
    /// only the release check runs those: held here, in the quick check, a fake added to the Bench
    /// is decided for every kind at once, as the file manager's was not (2026-12-19).
    #[test]
    fn each_kind_carries_every_fake_but_its_desktops_own_services() {
        for kind in [Kind::X11, Kind::Sway] {
            assert_eq!(Options::new(kind).fakes, Fake::ALL, "{kind:?}");
        }
        for kind in [Kind::Gnome, Kind::Xfce, Kind::Kde] {
            assert_eq!(
                Options::new(kind).fakes,
                [Fake::Opener, Fake::Http, Fake::FileManager],
                "{kind:?}"
            );
        }
    }
}

#[cfg(test)]
mod mount_tests {
    use super::*;

    #[test]
    fn the_mounts_inside_a_bench_are_found_in_the_mount_table_deepest_first() {
        let table = b"\
22 1 0:20 / / rw - overlay overlay rw
35 22 0:31 / /tmp/yb-1/tmp/.mount_app rw,nosuid - fuse.app app ro,user_id=7
36 35 0:32 / /tmp/yb-1/tmp/.mount_app/inner rw - tmpfs tmpfs rw
37 22 0:33 / /tmp/yb-1/a\\040space rw - fuse.x x rw
38 22 0:34 / /tmp/yb-10/elsewhere rw - fuse.y y rw
39 22 0:35 / /tmp/yb-1 rw - tmpfs tmpfs rw
40 22 0:36 / /media/not\xfftext rw - fuse.z z rw
41 35 0:37 / /tmp/yb-1/tmp/.mount_app rw - fuse.app app ro
";
        assert_eq!(
            mount_points_inside(table, Path::new("/tmp/yb-1")),
            [
                PathBuf::from("/tmp/yb-1/tmp/.mount_app/inner"),
                PathBuf::from("/tmp/yb-1/tmp/.mount_app"),
                PathBuf::from("/tmp/yb-1/tmp/.mount_app"),
                PathBuf::from("/tmp/yb-1/a space"),
            ]
        );
        assert_eq!(unescape_mount_field(b"a\\134b\\011c\\9"), "a\\b\tc\\9");
    }

    #[test]
    fn nothing_is_unmounted_for_a_relative_path_or_the_root() {
        assert!(unmount_inside(Path::new("")).is_empty());
        assert!(unmount_inside(Path::new("relative")).is_empty());
        assert!(unmount_inside(Path::new("/")).is_empty());
    }
}
