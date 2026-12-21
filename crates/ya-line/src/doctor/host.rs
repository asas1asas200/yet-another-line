//! The Host checks: what ya-line needs of the computer it runs on.

use std::fs;
use std::path::{Path, PathBuf};

use super::distro::Package;
use super::{Context, Finding};
use crate::bus::{Served, owned, served};
use crate::config::Config;
use crate::input::{Found, Method};
use crate::x11::TrayOwner;

/// The oldest C library ya-line supports: the floor the AppImage is built for.
pub const MIN_GLIBC: (u32, u32) = (2, 35);

/// XWayland, which runs X programs on a Wayland desktop.
/// GStreamer's libav plugin, which decodes the H.264 video and AAC sound of video messages.
pub const GST_LIBAV: Package = Package {
    debian: "gstreamer1.0-libav",
    fedora: "gstreamer1-libav",
    arch: "gst-libav",
    suse: "gstreamer-plugins-libav",
};

/// GStreamer's ugly plugins, which have x264's H.264 encoder.
pub const GST_PLUGINS_UGLY: Package = Package {
    debian: "gstreamer1.0-plugins-ugly",
    fedora: "gstreamer1-plugins-ugly",
    arch: "gst-plugins-ugly",
    suse: "gstreamer-plugins-ugly",
};

/// GStreamer's bad plugins, which have H.264's parser.
pub const GST_PLUGINS_BAD: Package = Package {
    debian: "gstreamer1.0-plugins-bad",
    fedora: "gstreamer1-plugins-bad-free",
    arch: "gst-plugins-bad",
    suse: "gstreamer-plugins-bad",
};

pub const XWAYLAND: Package = Package {
    debian: "xwayland",
    fedora: "xorg-x11-server-Xwayland",
    arch: "xorg-xwayland",
    suse: "xwayland",
};

const fn package(
    debian: &'static str,
    fedora: &'static str,
    arch: &'static str,
    suse: &'static str,
) -> Package {
    Package {
        debian,
        fedora,
        arch,
        suse,
    }
}

const LIBX11: Package = package("libx11-6", "libX11", "libx11", "libX11-6");
const LIBXEXT: Package = package("libxext6", "libXext", "libxext", "libXext6");
const FREETYPE: Package = package("libfreetype6", "freetype", "freetype2", "libfreetype6");
const GNUTLS: Package = package("libgnutls30", "gnutls", "gnutls", "libgnutls30");
const FONTCONFIG: Package = package(
    "libfontconfig1",
    "fontconfig",
    "fontconfig",
    "libfontconfig1",
);
const XRENDER: Package = package("libxrender1", "libXrender", "libxrender", "libXrender1");
const XRANDR: Package = package("libxrandr2", "libXrandr", "libxrandr", "libXrandr2");
const XI: Package = package("libxi6", "libXi", "libxi", "libXi6");
const XCURSOR: Package = package("libxcursor1", "libXcursor", "libxcursor", "libXcursor1");
const XCOMPOSITE: Package = package(
    "libxcomposite1",
    "libXcomposite",
    "libxcomposite",
    "libXcomposite1",
);
const XINERAMA: Package = package("libxinerama1", "libXinerama", "libxinerama", "libXinerama1");
const GL: Package = package("libgl1", "libglvnd-glx", "libglvnd", "libglvnd");
const VULKAN: Package = package(
    "libvulkan1",
    "vulkan-loader",
    "vulkan-icd-loader",
    "libvulkan1",
);
const PULSE: Package = package("libpulse0", "pulseaudio-libs", "libpulse", "libpulse0");

/// The libraries Wine cannot run the application without, by the name it loads them by.
const REQUIRED: &[(&str, Package)] = &[
    ("libX11.so.6", LIBX11),
    ("libXext.so.6", LIBXEXT),
    ("libfreetype.so.6", FREETYPE),
    ("libgnutls.so.30", GNUTLS),
];

/// The libraries Wine uses when they are there: fonts, input, displays, graphics and sound.
const OPTIONAL: &[(&str, Package)] = &[
    ("libfontconfig.so.1", FONTCONFIG),
    ("libXrender.so.1", XRENDER),
    ("libXrandr.so.2", XRANDR),
    ("libXi.so.6", XI),
    ("libXcursor.so.1", XCURSOR),
    ("libXcomposite.so.1", XCOMPOSITE),
    ("libXinerama.so.1", XINERAMA),
    ("libGL.so.1", GL),
    ("libvulkan.so.1", VULKAN),
    ("libpulse.so.0", PULSE),
];

/// The packages of [`REQUIRED`], for the documentation.
pub const REQUIRED_PACKAGES: &[Package] = &[LIBX11, LIBXEXT, FREETYPE, GNUTLS];

/// The packages of [`OPTIONAL`], for the documentation.
pub const OPTIONAL_PACKAGES: &[Package] = &[
    FONTCONFIG, XRENDER, XRANDR, XI, XCURSOR, XCOMPOSITE, XINERAMA, GL, VULKAN, PULSE,
];

pub fn architecture(_: &Context) -> Vec<Finding> {
    let uname = rustix::system::uname();
    let machine = uname.machine().to_string_lossy().into_owned();
    vec![if machine == "x86_64" {
        Finding::passed(machine)
    } else {
        Finding::failed(format!("this system reports {machine}"))
    }]
}

/// Where distributions keep the C library, in the order they are looked at.
const LIBC: [&str; 6] = [
    "/lib/x86_64-linux-gnu/libc.so.6",
    "/usr/lib/x86_64-linux-gnu/libc.so.6",
    "/lib64/libc.so.6",
    "/usr/lib64/libc.so.6",
    "/usr/lib/libc.so.6",
    "/lib/libc.so.6",
];

/// musl's loader, which a system without glibc has instead.
const MUSL: [&str; 2] = ["/lib/ld-musl-x86_64.so.1", "/usr/lib/ld-musl-x86_64.so.1"];

pub fn c_library(_: &Context) -> Vec<Finding> {
    for path in LIBC {
        let Ok(bytes) = fs::read(path) else { continue };
        return vec![match glibc_version(&bytes) {
            Some(version) if version >= MIN_GLIBC => {
                Finding::passed(format!("glibc {}.{}", version.0, version.1))
            }
            Some(version) => Finding::failed(format!(
                "glibc {}.{}, older than {}.{}",
                version.0, version.1, MIN_GLIBC.0, MIN_GLIBC.1
            )),
            None => Finding::unknown(format!("{path} does not say which glibc it is")),
        }];
    }
    if MUSL.iter().any(|p| Path::new(p).exists()) {
        return vec![Finding::failed("the C library is musl, not glibc")];
    }
    vec![Finding::unknown(
        "no C library was found where distributions keep it",
    )]
}

/// The version glibc's own banner names: `... stable release version 2.39.`
fn glibc_version(bytes: &[u8]) -> Option<(u32, u32)> {
    const BANNER: &[u8] = b"release version ";
    let at = bytes.windows(BANNER.len()).position(|w| w == BANNER)? + BANNER.len();
    let rest = &bytes[at..bytes.len().min(at + 16)];
    let text: String = rest
        .iter()
        .take_while(|b| b.is_ascii_digit() || **b == b'.')
        .map(|b| char::from(*b))
        .collect();
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// The X display, opened once for every check that looks at it.
pub struct Display {
    pub name: String,
    pub display: crate::x11::Display,
}

impl Display {
    pub fn open() -> Result<Self, String> {
        let name = std::env::var("DISPLAY").unwrap_or_default();
        if name.is_empty() {
            return Err("DISPLAY is not set".into());
        }
        let display = crate::x11::Display::open().map_err(|e| format!("{name}: {e}"))?;
        Ok(Self { name, display })
    }
}

pub fn display(cx: &Context) -> Vec<Finding> {
    // On a Wayland session the X display is XWayland's, and its own check says what to install.
    if wayland_session() {
        return vec![Finding::skipped(
            "a Wayland session: host/xwayland checks its X display",
        )];
    }
    vec![match cx.display() {
        Ok(display) => Finding::passed(format!("the X display {} answers", display.name)),
        Err(why) => Finding::failed(why.clone()),
    }]
}

/// Whether ya-line runs in a Wayland session.
fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

pub fn xwayland(cx: &Context) -> Vec<Finding> {
    if !wayland_session() {
        return vec![Finding::skipped("not a Wayland session")];
    }
    vec![match cx.display() {
        Ok(display) => Finding::passed(format!("XWayland answers on {}", display.name)),
        Err(why) => Finding::failed(format!("a Wayland session without XWayland: {why}"))
            .with_packages(vec![XWAYLAND]),
    }]
}

/// Whether the outputs begin at the X screen's origin, where Wine 11.21 takes the virtual screen to
/// begin, or the selected Runtime places windows and the pointer where the outputs are
/// (`monitor-layouts`). The outputs begin at the origin when one reaches its left edge
/// and one its top edge, the same one or not.
pub fn origin_output(cx: &Context) -> Vec<Finding> {
    let display = match cx.display() {
        Ok(display) => display,
        Err(why) => return vec![Finding::unknown(format!("no X display: {why}"))],
    };
    vec![match display.display.monitors() {
        Ok(monitors) if monitors.is_empty() => Finding::unknown("the X display names no outputs"),
        Ok(monitors) => {
            let places: Vec<String> = monitors
                .iter()
                .map(|m| format!("{}x{} at {},{}", m.width, m.height, m.x, m.y))
                .collect();
            let left = monitors.iter().map(|m| m.x).min().unwrap_or_default();
            let top = monitors.iter().map(|m| m.y).min().unwrap_or_default();
            let places = places.join(", ");
            if (left, top) == (0, 0) {
                Finding::passed(format!("the outputs begin at 0,0: {places}"))
            } else if maps_monitors(cx) {
                Finding::passed(format!(
                    "the outputs begin at {left},{top}, where the selected Runtime places windows: \
                     {places}"
                ))
            } else {
                Finding::failed(format!("the outputs begin at {left},{top}: {places}"))
            }
        }
        Err(why) => Finding::unknown(why),
    }]
}

/// Whether the selected Runtime places windows and the pointer where the monitors are, also when
/// they do not begin at the X screen's origin (`monitor-layouts`): not when ya-line cannot tell.
fn maps_monitors(cx: &Context) -> bool {
    cx.survey().as_ref().is_ok_and(|survey| {
        crate::runtime::capabilities(cx.paths, &survey.runtime)
            .is_some_and(|c| c.contains(&crate::runtime::manifest::Capability::MonitorLayouts))
    })
}

/// The directories the dynamic loader looks in: those `/etc/ld.so.conf` names, then the
/// distributions' usual ones.
fn library_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    read_ld_conf(Path::new("/etc/ld.so.conf"), &mut dirs, 0);
    for dir in [
        "/lib/x86_64-linux-gnu",
        "/usr/lib/x86_64-linux-gnu",
        "/lib64",
        "/usr/lib64",
        "/lib",
        "/usr/lib",
    ] {
        let dir = PathBuf::from(dir);
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Reads one `ld.so.conf`: a directory per line, and `include` lines that name more files by a
/// pattern with `*` in its file name.
fn read_ld_conf(path: &Path, dirs: &mut Vec<PathBuf>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if let Some(pattern) = line.strip_prefix("include").map(str::trim) {
            let pattern = if Path::new(pattern).is_absolute() {
                PathBuf::from(pattern)
            } else {
                path.parent().unwrap_or(Path::new("/")).join(pattern)
            };
            for file in matching(&pattern) {
                read_ld_conf(&file, dirs, depth + 1);
            }
        } else if line.starts_with('/') {
            let dir = PathBuf::from(line);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
}

/// The files a pattern names, `*` standing for any part of the file name; in name order.
fn matching(pattern: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (pattern.parent(), pattern.file_name()) else {
        return Vec::new();
    };
    let name = name.to_string_lossy();
    let Some((before, after)) = name.split_once('*') else {
        return vec![pattern.to_owned()];
    };
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.len() >= before.len() + after.len() && n.starts_with(before) && n.ends_with(after)
            })
        })
        .collect();
    found.sort();
    found
}

/// The libraries of `wanted` that no library directory holds.
fn missing(wanted: &[(&'static str, Package)]) -> Vec<(&'static str, Package)> {
    let dirs = library_dirs();
    wanted
        .iter()
        .filter(|(soname, _)| !dirs.iter().any(|dir| dir.join(soname).exists()))
        .copied()
        .collect()
}

fn libraries_finding(wanted: &[(&'static str, Package)]) -> Finding {
    let missing = missing(wanted);
    if missing.is_empty() {
        return Finding::passed(format!("all {} found", wanted.len()));
    }
    let names: Vec<&str> = missing.iter().map(|(soname, _)| *soname).collect();
    Finding::failed(format!("missing: {}", names.join(", ")))
        .with_packages(missing.iter().map(|(_, package)| *package).collect())
}

pub fn libraries(_: &Context) -> Vec<Finding> {
    vec![libraries_finding(REQUIRED)]
}

pub fn optional_libraries(_: &Context) -> Vec<Finding> {
    vec![libraries_finding(OPTIONAL)]
}

pub fn session_bus(cx: &Context) -> Vec<Finding> {
    vec![match cx.bus() {
        Ok(_) => Finding::passed("the session bus answers"),
        Err(why) => Finding::failed(why.clone()),
    }]
}

pub fn notifications(cx: &Context) -> Vec<Finding> {
    const NAME: &str = crate::notify::NAME;
    // Only Native notifications need the service: without them, its absence matters not.
    let mode = Config::load(cx.paths).map_or(crate::notify::Mode::Popups, |config| {
        crate::notify::Mode::from_setting(&config.value(crate::notify::SETTING))
    });
    let missing = || {
        if mode.native() {
            Finding::failed(format!(
                "nothing serves {NAME}, so the Native notifications {} asks for cannot show",
                crate::notify::SETTING
            ))
        } else {
            Finding::skipped(format!(
                "nothing serves {NAME}; only Native notifications need it, which {} does not \
                 ask for",
                crate::notify::SETTING
            ))
        }
    };
    vec![match cx.bus() {
        Ok(bus) => match served(bus, NAME) {
            Ok(Served::Owned) => Finding::passed(format!("{NAME} is served")),
            Ok(Served::OnDemand) => Finding::passed(format!("{NAME} is started on demand")),
            Ok(Served::Not) => missing(),
            Err(why) => Finding::unknown(why),
        },
        Err(why) => Finding::unknown(format!("no session bus: {why}")),
    }]
}

/// What the StatusNotifierItem watcher says of hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Watcher {
    /// A watcher runs and a host has registered with it: items are shown.
    WithHost,
    /// A watcher runs, but no host has registered: items go nowhere.
    WithoutHost,
    /// No watcher runs. One the bus could start is not started here: Doctor only looks.
    None,
}

fn watcher(bus: &zbus::blocking::Connection) -> Result<Watcher, String> {
    const NAME: &str = "org.kde.StatusNotifierWatcher";
    if !owned(bus, NAME)? {
        return Ok(Watcher::None);
    }
    let proxy = zbus::blocking::Proxy::new(bus, NAME, "/StatusNotifierWatcher", NAME)
        .map_err(|e| e.to_string())?;
    let registered: bool = proxy
        .get_property("IsStatusNotifierHostRegistered")
        .map_err(|e| e.to_string())?;
    Ok(if registered {
        Watcher::WithHost
    } else {
        Watcher::WithoutHost
    })
}

pub fn tray(cx: &Context) -> Vec<Finding> {
    // The icon shows at a StatusNotifierItem host only through the Tray bridge, and a bridge
    // that holds the XEmbed tray selection is no tray of the Host's (ADR 0007).
    let bridge =
        Config::load(cx.paths).map_or(true, |config| config.value(crate::tray::SETTING) == "true");
    let sni = cx.bus().as_ref().ok().map(watcher);
    let xembed = cx.display().as_ref().ok().map(|d| d.display.tray_owner());
    let mut found = Vec::new();
    if bridge && let Some(Ok(Watcher::WithHost)) = sni {
        found.push("a StatusNotifierItem host");
    }
    if let Some(Ok(TrayOwner::Host)) = xembed {
        found.push("an XEmbed tray");
    }
    if !found.is_empty() {
        return vec![Finding::passed(found.join(" and "))];
    }
    match (sni, xembed) {
        (Some(Ok(Watcher::WithHost)), Some(Ok(_))) => vec![Finding::failed(format!(
            "a StatusNotifierItem host, where the icon shows only through the Tray bridge, which \
             is switched off ({}), and no XEmbed tray",
            crate::tray::SETTING
        ))],
        (Some(Ok(Watcher::WithoutHost)), Some(Ok(_))) => vec![Finding::failed(
            "a StatusNotifierItem watcher without a host, and no XEmbed tray",
        )],
        (Some(Ok(_)), Some(Ok(_))) => vec![Finding::failed(
            "neither a StatusNotifierItem host nor an XEmbed tray",
        )],
        _ => vec![Finding::unknown(
            "the session bus or the X display could not be asked",
        )],
    }
}

pub fn input_method(cx: &Context) -> Vec<Finding> {
    let (chosen, desktop) = cx.input();
    let setting = crate::input::METHOD_SETTING;
    vec![match (chosen.method, chosen.method_detected) {
        (Method::None, false) => Finding::skipped(format!("no input method, as {setting} says")),
        (Method::None, true) => match desktop.found() {
            Found::Other(server) => Finding::passed(format!(
                "an input method ya-line does not know answers as @server={server}"
            )),
            Found::Unknown => Finding::unknown(
                "the X display could not be asked, and no input method's process runs on it",
            ),
            _ => Finding::failed("no input method runs"),
        },
        (method, true) => Finding::passed(format!("{} runs", method.name())),
        (method, false) if desktop.runs(method) => {
            Finding::passed(format!("{}, as {setting} says, runs", method.name()))
        }
        (method, false) => Finding::failed(format!(
            "{}, as {setting} says, does not run",
            method.name()
        )),
    }]
}

pub fn xim(cx: &Context) -> Vec<Finding> {
    let (chosen, desktop) = cx.input();
    let Some(server) = chosen.method.xim_server() else {
        return vec![Finding::skipped("no input method to reach")];
    };
    vec![match desktop.answers(chosen.method) {
        Some(true) => Finding::passed(format!("the XIM server @server={server} answers")),
        Some(false) => Finding::failed(format!(
            "the XIM server @server={server} of {} does not answer",
            chosen.method.name()
        )),
        None => Finding::unknown("the X display could not be asked for its XIM servers"),
    }]
}

pub fn ibus_xim(cx: &Context) -> Vec<Finding> {
    let (chosen, desktop) = cx.input();
    if chosen.method != Method::Ibus {
        return vec![Finding::skipped("ibus is not the input method")];
    }
    // Whether its XIM server answers decides; how ibus-daemon was started only explains a failure:
    // a desktop may start ibus's XIM server apart from the daemon, as GNOME on Wayland does.
    vec![match (desktop.answers(Method::Ibus), desktop.ibus) {
        (Some(true), _) => Finding::passed("ibus's XIM server answers"),
        (Some(false), Some(false)) => Finding::failed("ibus-daemon runs without --xim"),
        (Some(false), Some(true)) => {
            Finding::failed("ibus-daemon runs with --xim, but its XIM server does not answer")
        }
        (Some(false), None) => Finding::failed("ibus does not run on this display"),
        (None, _) => Finding::unknown("the X display could not be asked for its XIM servers"),
    }]
}

/// The Host's opener, which ya-line hands the application's web links to (`docs/handoff.md`).
pub fn opener(cx: &Context) -> Vec<Finding> {
    let opener = crate::handoff::OPENER;
    if crate::handoff::opener(&crate::childenv::launch_environment()).is_none() {
        return vec![Finding::failed(format!("no {opener} on PATH"))];
    }
    if crate::handoff::list_entry(&crate::handoff::handler(cx.paths)).is_none() {
        return vec![Finding::failed(format!(
            "links reach {opener} through Wine's own browser list, in Wine's environment: \
             ya-line's \
             data directory's path has a comma or a quote in it, or is too long for that list"
        ))];
    }
    vec![Finding::passed(format!("{opener} is there"))]
}

/// Software decoders the Host's GStreamer has for video messages, which Wine plays through it: one
/// for H.264 video and one for AAC sound. Hardware decoders do not count, as their plugin can be
/// there without a driver that works.
pub fn media_decoders(_cx: &Context) -> Vec<Finding> {
    let env = crate::childenv::launch_environment();
    let dirs = gstreamer_plugin_dirs(|name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    });
    vec![media_decoders_in(&dirs)]
}

/// The H.264 and AAC software decoders' plugins, by the file name GStreamer gives each.
const H264_PLUGINS: [&str; 2] = ["libgstlibav.so", "libgstopenh264.so"];
const AAC_PLUGINS: [&str; 3] = ["libgstlibav.so", "libgstfaad.so", "libgstfdkaac.so"];

fn media_decoders_in(dirs: &[PathBuf]) -> Finding {
    if dirs.is_empty() {
        return Finding::unknown("no GStreamer plugin folder was found");
    }
    let has = |names: &[&str]| {
        names
            .iter()
            .any(|n| dirs.iter().any(|d| d.join(n).is_file()))
    };
    match (has(&H264_PLUGINS), has(&AAC_PLUGINS)) {
        (true, true) => Finding::passed("GStreamer can decode H.264 video and AAC sound"),
        (false, true) => Finding::failed("GStreamer has no software decoder for H.264 video"),
        (true, false) => Finding::failed("GStreamer has no software decoder for AAC sound"),
        (false, false) => {
            Finding::failed("GStreamer has no software decoder for H.264 video or AAC sound")
        }
    }
}

/// What the Host's GStreamer needs for Wine to re-encode a video before the application sends it as
/// a video message: an H.264 encoder, an AAC encoder, H.264's parser, through which Wine's muxer
/// puts the encoder's stream into the form MP4 takes, and the MP4 muxer. Hardware encoders do not
/// count, as their plugin can be there without a driver that works.
pub fn media_encoders(_cx: &Context) -> Vec<Finding> {
    let env = crate::childenv::launch_environment();
    let dirs = gstreamer_plugin_dirs(|name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    });
    vec![media_encoders_in(&dirs)]
}

/// What re-encoding a video message takes of GStreamer, each by the plugins that have it, by the
/// file name GStreamer gives each.
const ENCODING_PLUGINS: [(&str, &[&str]); 4] = [
    ("an H.264 encoder", &["libgstx264.so", "libgstopenh264.so"]),
    (
        "an AAC encoder",
        &[
            "libgstlibav.so",
            "libgstvoaacenc.so",
            "libgstfaac.so",
            "libgstfdkaac.so",
        ],
    ),
    ("H.264's parser", &["libgstvideoparsersbad.so"]),
    ("the MP4 muxer", &["libgstisomp4.so"]),
];

fn media_encoders_in(dirs: &[PathBuf]) -> Finding {
    if dirs.is_empty() {
        return Finding::unknown("no GStreamer plugin folder was found");
    }
    let missing: Vec<&str> = ENCODING_PLUGINS
        .iter()
        .filter(|(_, names)| {
            !names
                .iter()
                .any(|n| dirs.iter().any(|d| d.join(n).is_file()))
        })
        .map(|(what, _)| *what)
        .collect();
    match missing.as_slice() {
        [] => Finding::passed("GStreamer can encode H.264 video and AAC sound into MP4"),
        [one] => Finding::failed(format!("GStreamer lacks {one}")),
        [rest @ .., last] => {
            Finding::failed(format!("GStreamer lacks {} and {last}", rest.join(", ")))
        }
    }
}

/// GStreamer's plugin folders: those its variables name, then the usual ones of each family, that
/// are there.
fn gstreamer_plugin_dirs(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = ["GST_PLUGIN_PATH_1_0", "GST_PLUGIN_SYSTEM_PATH_1_0"]
        .iter()
        .filter_map(|name| var(name))
        .flat_map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .collect();
    dirs.extend(
        [
            "/usr/lib/x86_64-linux-gnu/gstreamer-1.0",
            "/usr/lib64/gstreamer-1.0",
            "/usr/lib/gstreamer-1.0",
        ]
        .map(PathBuf::from),
    );
    dirs.retain(|d| d.is_dir());
    dirs.dedup();
    dirs
}

/// Each Shared folder on the Host, named by its place in the Prefix, never by its path: Doctor's
/// report goes into Diagnostic reports, and a path under the home directory names the user.
pub fn shared_folders(cx: &Context) -> Vec<Finding> {
    let config = match Config::load(cx.paths) {
        Ok(config) => config,
        Err(_) => return vec![Finding::unknown("the settings cannot be read")],
    };
    // Looked at once with the Environment's folders step, which Doctor checks too.
    let looked = || crate::folders::folders(Some(&config), &crate::folders::host_dirs());
    let folders = match cx.survey() {
        Ok(survey) => survey.folders.get_or_init(looked).clone(),
        Err(_) => looked(),
    };
    let prefix = crate::environment::Environment::new(cx.paths, cx.environment).prefix();
    let ours = crate::folders::recorded(
        &crate::environment::Environment::new(cx.paths, cx.environment).dir,
    );
    // Each finding names a folder by its place in the Prefix, never by its path on the Host, which
    // can hold the user's name: Doctor's report goes into Diagnostic reports.
    let name = |f: &crate::folders::Folder| {
        if f.letter.is_some() {
            format!("Drive {}", f.windows)
        } else {
            f.windows.clone()
        }
    };
    let mut findings = Vec::new();
    if crate::folders::profile_is_link(&prefix) {
        findings.push(Finding::failed(
            "the Prefix's user folder is a link to somewhere else, so its personal folders are \
             left as they are",
        ));
    }
    for f in folders.iter().filter(|f| f.shared) {
        let Some(host) = &f.host else {
            continue;
        };
        let instead = match f.letter {
            Some(_) => "so the drive is left out",
            None => "so the application has a folder of its own",
        };
        let what = if f.look == Some(crate::folders::Look::NoAnswer) {
            format!("its folder gives no answer, as one on a server out of reach, {instead}")
        } else if !f.exists() {
            format!("its folder is not on the Host, {instead}")
        } else if let Some(why) = crate::folders::refusal(host, &prefix) {
            let place = match why {
                "root" => "the Host's root, which ya-line keeps out of the Prefix",
                _ => "inside the Prefix",
            };
            format!("its folder is {place}, {instead}")
        } else if let Some(letter) = f.letter
            && crate::folders::held_by_another(&prefix, letter, host, &ours)
        {
            "the Prefix has a drive of its own by that letter, so the folder is not shared under it"
                .to_owned()
        } else {
            continue;
        };
        findings.push(Finding::failed(format!("{}: {what}", name(f))));
    }
    let unlocated: Vec<&str> = folders
        .iter()
        .filter(|f| f.shared && f.host.is_none())
        .map(|f| f.windows.as_str())
        .collect();
    if !unlocated.is_empty() {
        findings.push(Finding::failed(format!(
            "{}: the Host's user-directory settings name no folder, so the application has \
             folders of its own",
            unlocated.join(", ")
        )));
    }
    if findings.is_empty() {
        let shared = folders.iter().filter(|f| f.shared).count();
        findings.push(Finding::passed(format!(
            "{shared} Shared folders, each on the Host"
        )));
    }
    // Where the application's own files went when a folder of the Prefix's own became a link.
    for personal in &crate::folders::PERSONAL {
        let kept = crate::folders::kept_folders(&prefix, personal.windows);
        if !kept.is_empty() {
            findings.push(Finding::passed(format!(
                "{} holds what the application had in a {} folder of its own",
                kept.join(", "),
                personal.windows
            )));
        }
    }
    findings
}

/// The scale the application draws at: the one the settings name, else ya-line's guess, from the
/// display Doctor asked within its time limit.
pub fn scale(cx: &Context) -> Vec<Finding> {
    use crate::scale::Source;
    let guess = cx.scale_guess();
    let setting = crate::scale::SETTING;
    let environment = crate::environment::Environment::new(cx.paths, cx.environment);
    let holds = crate::scale::prefix_dpi(&environment)
        .map(|dpi| format!("; the Prefix holds {dpi} DPI until the application starts again"))
        .unwrap_or_default();
    let finding = match Config::load(cx.paths)
        .ok()
        .and_then(|c| crate::scale::chosen(&c))
    {
        Some(percent) => Finding::passed(format!("{percent}%, as {setting} says")),
        None => match guess.source {
            Source::None => {
                Finding::unknown("the scale could not be detected; the application draws at 100%")
            }
            Source::Unavailable => Finding::unknown("no X display to ask for the scale"),
            source => Finding::passed(format!(
                "{}% at the next start, guessed from {}",
                guess.percent,
                source.name()
            )),
        },
    };
    vec![Finding {
        text: format!("{}{holds}", finding.text),
        ..finding
    }]
}

/// Whether a font covers each language the application shows, as Wine's processes see the fonts:
/// through the Environment's font configuration (`docs/fonts.md`).
pub fn fonts(cx: &Context) -> Vec<Finding> {
    let environment = crate::environment::Environment::new(cx.paths, cx.environment);
    // The colour emoji font is shown to Wine only on a Runtime that draws it.
    let colour = cx
        .survey()
        .as_ref()
        .is_ok_and(crate::provision::Context::draws_colour);
    let mut findings: Vec<Finding> = match crate::fonts::look_for(&environment.dir, colour) {
        Err(why) => vec![Finding::unknown(format!(
            "fontconfig gave no answer, so Wine sees only the Host's fonts ya-line saw before: \
             {why}"
        ))],
        Ok(seen) => crate::fonts::LANGUAGES
            .iter()
            .map(|language| match seen.sans(language.id) {
                Some(family) => Finding::passed(format!("{}: {family}", language.name)),
                None => Finding::failed(format!("no font covers {}", language.name)),
            })
            .collect(),
    };
    // What ya-line's configuration hides must stay hidden: a user's own font settings can let a
    // font back in, and an emoji font made of bitmaps crashes the application.
    findings.push(
        match crate::fonts::forbidden_for(&environment.dir, colour) {
            Ok(families) if families.is_empty() => {
                Finding::passed("no colour or bitmap-only font reaches Wine")
            }
            Ok(families) => Finding::failed(format!(
                "colour or bitmap-only fonts reach Wine all the same: {}",
                families.join(", ")
            )),
            Err(why) => Finding::unknown(format!("fontconfig gave no answer: {why}")),
        },
    );
    findings
}

/// What is kept free beside what Provisioning needs.
const MARGIN: u64 = 200_000_000;

/// The nearest directory that exists on the way to `path`: where it would be made.
fn existing(path: &Path) -> &Path {
    let mut at = path;
    while !at.exists() {
        match at.parent() {
            Some(parent) => at = parent,
            None => break,
        }
    }
    at
}

pub fn disk_space(cx: &Context) -> Vec<Finding> {
    let need = match super::environment::space_needed(cx) {
        Ok(need) => need,
        // A guess could stop Provisioning for nothing, and hide the failure that matters.
        Err(why) => {
            return vec![Finding::unknown(format!(
                "what Provisioning needs cannot be told: {why}"
            ))];
        }
    };
    if need.downloads + need.data == 0 {
        return vec![Finding::passed("Provisioning needs no more space")];
    }
    let mut wanted = Vec::new();
    for (dir, bytes, copied) in [
        (cx.paths.downloads(), need.downloads, 0),
        (cx.paths.data.clone(), need.data, need.copied),
    ] {
        let at = existing(&dir).to_owned();
        let device = match fs::metadata(&at) {
            Ok(meta) => std::os::unix::fs::MetadataExt::dev(&meta),
            Err(e) => return vec![Finding::unknown(format!("{}: {e}", at.display()))],
        };
        wanted.push((device, at, bytes, copied));
    }
    let places = by_filesystem(wanted);
    let mut texts = Vec::new();
    let mut short = false;
    for (_, at, bytes) in &places {
        let free = match rustix::fs::statvfs(at) {
            Ok(stat) => stat.f_bavail.saturating_mul(stat.f_frsize),
            Err(e) => return vec![Finding::unknown(format!("{}: {e}", at.display()))],
        };
        let needed = bytes + MARGIN;
        short |= free < needed;
        texts.push(format!(
            "{} free in {}, {} needed",
            size(free),
            at.display(),
            size(needed)
        ));
    }
    let text = texts.join("; ");
    vec![if short {
        Finding::failed(text)
    } else {
        Finding::passed(text)
    }]
}

/// What goes where, by filesystem, from `(device, place, bytes, copied)` with the downloads first:
/// downloads and data often share one, and then the installer is linked into the Prefix, so the
/// bytes a copy would take are not needed.
fn by_filesystem(wanted: Vec<(u64, PathBuf, u64, u64)>) -> Vec<(u64, PathBuf, u64)> {
    let mut places: Vec<(u64, PathBuf, u64)> = Vec::new();
    for (device, at, bytes, copied) in wanted {
        match places.iter_mut().find(|(d, _, _)| *d == device) {
            Some(place) => place.2 += bytes,
            None => places.push((device, at, bytes + copied)),
        }
    }
    places
}

/// A size as a person reads it, in decimal units.
fn size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("{} MB", bytes / 1_000_000)
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_shared_folder_that_gives_no_answer_is_told_from_one_that_is_not_there() {
        use crate::folders::{Folder, Look};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::Paths::under(dir.path());
        let cx = Context::new(&paths, "default");
        let drive = |letter: char, look| Folder {
            kind: "drive",
            letter: Some(letter),
            windows: format!("{}:", letter.to_ascii_uppercase()),
            shared: true,
            host: Some("/srv/files".into()),
            look: Some(look),
        };
        // Looked at already, for the Environment's folders step.
        let looked = vec![drive('d', Look::NoAnswer), drive('e', Look::Missing)];
        let survey = cx.survey().as_ref().unwrap();
        survey.folders.set(looked).unwrap();
        let findings = shared_folders(&cx);
        let texts: Vec<&str> = findings.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Drive D:: its folder gives no answer, as one on a server out of reach, so the \
                 drive is left out",
                "Drive E:: its folder is not on the Host, so the drive is left out",
            ]
        );
    }

    #[test]
    fn media_encoders_need_an_h264_and_an_aac_encoder_the_h264_parser_and_the_mp4_muxer() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = [dir.path().to_path_buf()];
        let with = |files: &[&str]| {
            for f in fs::read_dir(dir.path()).unwrap() {
                fs::remove_file(f.unwrap().path()).unwrap();
            }
            for f in files {
                fs::write(dir.path().join(f), b"").unwrap();
            }
            media_encoders_in(&dirs)
        };
        let all = [
            "libgstx264.so",
            "libgstlibav.so",
            "libgstvideoparsersbad.so",
            "libgstisomp4.so",
        ];
        assert!(with(&all).text.contains("can encode"));
        assert!(
            with(&[
                "libgstopenh264.so",
                "libgstvoaacenc.so",
                "libgstvideoparsersbad.so",
                "libgstisomp4.so"
            ])
            .text
            .contains("can encode")
        );
        assert_eq!(with(&all[1..]).text, "GStreamer lacks an H.264 encoder");
        assert_eq!(
            with(&["libgstx264.so", "libgstisomp4.so"]).text,
            "GStreamer lacks an AAC encoder and H.264's parser"
        );
        assert_eq!(
            with(&["libgstva.so"]).text,
            "GStreamer lacks an H.264 encoder, an AAC encoder, H.264's parser and the MP4 muxer"
        );
        assert!(
            media_encoders_in(&[])
                .text
                .contains("no GStreamer plugin folder")
        );
    }

    #[test]
    fn media_decoders_need_an_h264_and_an_aac_software_decoder() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = [dir.path().to_path_buf()];
        let with = |files: &[&str]| {
            for f in fs::read_dir(dir.path()).unwrap() {
                fs::remove_file(f.unwrap().path()).unwrap();
            }
            for f in files {
                fs::write(dir.path().join(f), b"").unwrap();
            }
            media_decoders_in(&dirs).text
        };
        assert!(with(&["libgstlibav.so"]).contains("can decode"));
        assert!(with(&["libgstopenh264.so", "libgstfaad.so"]).contains("can decode"));
        assert!(with(&["libgstopenh264.so", "libgstfdkaac.so"]).contains("can decode"));
        assert!(with(&["libgstfaad.so"]).ends_with("for H.264 video"));
        assert!(with(&["libgstopenh264.so"]).ends_with("for AAC sound"));
        // A hardware decoder's plugin does not count: it can be there without a working driver.
        assert!(with(&["libgstva.so", "libgstvaapi.so"]).ends_with("H.264 video or AAC sound"));
        assert!(
            media_decoders_in(&[])
                .text
                .contains("no GStreamer plugin folder")
        );
    }

    #[test]
    fn gstreamer_plugin_dirs_come_from_its_variables_then_the_usual_folders_that_are_there() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let joined = std::env::join_paths([a.path(), b.path(), Path::new("/no/such/dir")]).unwrap();
        let dirs =
            gstreamer_plugin_dirs(|name| (name == "GST_PLUGIN_PATH_1_0").then(|| joined.clone()));
        assert_eq!(
            &dirs[..2],
            &[a.path().to_path_buf(), b.path().to_path_buf()]
        );
        assert!(!dirs.iter().any(|d| d == Path::new("/no/such/dir")));
    }
    use super::*;

    #[test]
    fn the_installer_s_copy_counts_only_where_data_has_a_filesystem_of_its_own() {
        let downloads = PathBuf::from("/d");
        let data = PathBuf::from("/a");
        assert_eq!(
            by_filesystem(vec![
                (1, downloads.clone(), 90, 0),
                (1, data.clone(), 400, 90)
            ]),
            [(1, downloads.clone(), 490)]
        );
        assert_eq!(
            by_filesystem(vec![
                (1, downloads.clone(), 90, 0),
                (2, data.clone(), 400, 90)
            ]),
            [(1, downloads, 90), (2, data, 490)]
        );
    }

    #[test]
    fn glibc_names_its_version_in_its_banner() {
        let banner = b"\0junk\0GNU C Library (Ubuntu GLIBC 2.39-0ubuntu8.3) stable release version 2.39.\n\0";
        assert_eq!(glibc_version(banner), Some((2, 39)));
        assert_eq!(
            glibc_version(b"GNU C Library (GNU libc) stable release version 2.40.\0"),
            Some((2, 40))
        );
        assert_eq!(glibc_version(b"no banner here"), None);
        assert!((2, 35) >= MIN_GLIBC && (2, 34) < MIN_GLIBC && (3, 0) >= MIN_GLIBC);
    }

    #[test]
    fn ld_so_conf_includes_are_followed() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir(d.join("ld.so.conf.d")).unwrap();
        fs::write(
            d.join("ld.so.conf"),
            "# comment\ninclude ld.so.conf.d/*.conf\n/opt/one\n",
        )
        .unwrap();
        fs::write(d.join("ld.so.conf.d/b.conf"), "/opt/b # trailing\n").unwrap();
        fs::write(
            d.join("ld.so.conf.d/a.conf"),
            "/opt/a\ninclude /nowhere/*.conf\n",
        )
        .unwrap();
        fs::write(d.join("ld.so.conf.d/skip.txt"), "/opt/skipped\n").unwrap();
        let mut dirs = Vec::new();
        read_ld_conf(&d.join("ld.so.conf"), &mut dirs, 0);
        assert_eq!(
            dirs,
            ["/opt/a", "/opt/b", "/opt/one"].map(PathBuf::from).to_vec()
        );
    }

    #[test]
    fn each_library_names_a_package_the_documentation_lists() {
        for (soname, package) in REQUIRED {
            assert!(REQUIRED_PACKAGES.contains(package), "{soname}");
        }
        for (soname, package) in OPTIONAL {
            assert!(OPTIONAL_PACKAGES.contains(package), "{soname}");
        }
        assert_eq!(REQUIRED.len(), REQUIRED_PACKAGES.len());
        assert_eq!(OPTIONAL.len(), OPTIONAL_PACKAGES.len());
    }

    #[test]
    fn sizes_read_as_people_read_them() {
        assert_eq!(size(512_000_000), "512 MB");
        assert_eq!(size(1_600_000_000), "1.6 GB");
    }
}
