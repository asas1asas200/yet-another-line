//! App profiles: the data that describes the Windows application an Environment hosts. Where its
//! installer comes from and how it runs unattended, its entry point, its process image names, how
//! its windows are classified, how the states of its tray icon are told apart, how it is asked to
//! show itself and how its installed version is read. Everything above a profile is
//! profile-agnostic, so a test that passes with the Stand-in has exercised the code LINE uses.
//! The format is described in `docs/app-profile.md`.

use std::time::Duration;

use toml_edit::{DocumentMut, Item, TableLike};

use crate::scale::BASE_DPI;

/// The schema version of the profile format.
pub const SCHEMA: i64 = 1;

/// The profiles built into ya-line, by identifier.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("stand-in", include_str!("stand-in.toml")),
    ("line", include_str!("line.toml")),
];

/// The identifiers of the built-in profiles, in the order of [`BUILT_IN`]: the values the
/// `environment.*.profile` setting takes.
pub const IDS: &[&str] = &["stand-in", "line"];

/// The profile an Environment uses unless the configuration names another: LINE's in the AppImage,
/// which `scripts/build-appimage` builds with `YA_LINE_DEFAULT_PROFILE=line`, and the Stand-in's in
/// every other build, so that development and the tests run against the Stand-in unless they name
/// LINE (`build.rs`, `docs/app-profile.md`).
pub const DEFAULT: &str = env!("YA_LINE_DEFAULT_PROFILE");

/// One App profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Its identifier, as configuration names it.
    pub id: String,
    /// The application's name, as ya-line shows it.
    pub name: String,
    /// Where the installer comes from and how it runs.
    pub installer: Installer,
    /// The program that starts the application.
    pub entry: Entry,
    /// The image names of the application's processes, as Windows reports them. Only windows
    /// of these processes are the application's: a Prefix has windows of Wine's own too, such as
    /// a stand-alone tray window of `explorer.exe`.
    pub processes: Vec<String>,
    /// How the running application is asked to show itself.
    pub show: Show,
    /// Where its installed version is read.
    pub version: VersionProbe,
    /// How its windows are classified; the first rule that matches wins. Their sizes are in pixels
    /// at 96 DPI, and are held against windows drawn at `dpi`.
    pub windows: Vec<WindowRule>,
    /// The DPI the application draws at: 96 as a profile is read ([`Profile::drawn_at`]).
    pub dpi: u32,
    /// How the states of its tray icon are told apart; the first that matches wins, and an icon
    /// no rule matches is in no known state.
    pub tray: Vec<TrayState>,
    /// The disk space installing the application takes, which Doctor counts before Provisioning.
    pub space: Space,
    /// The application's folders in the Prefix, by their Windows paths: what Reinstall replaces and
    /// what it keeps.
    pub files: Files,
    /// Where the application keeps the plug-ins it downloads by itself and records their versions,
    /// for an application that has such plug-ins: what Repair clears of a download that did not
    /// finish.
    pub plugins: Option<Plugins>,
    /// The libraries Wine is to load in their own way for some of the application's programs:
    /// what the `dll-overrides` Provisioning step writes.
    pub dll_overrides: Vec<DllOverride>,
    /// What a stop does with the application's programs before it ends any process.
    pub stop: Stop,
}

/// What a stop does with the application's programs before it ends any process: the
/// programs whose windows it asks to close first, as their close buttons would, and whether they
/// confirm that with a dialog, in which the stop presses Return; then it gives them a moment for
/// what they do. A program that holds something another side waits on, as LINE's call plug-in holds
/// a call, would otherwise be ended without telling the other side.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stop {
    /// The programs' image names, of the application's (`[processes]`); none when the profile
    /// names none.
    pub close_first: Vec<String>,
    /// Whether those programs ask for a confirmation when their window is asked to close, in a
    /// dialog that belongs to that window, whose default button does what was asked: LineCall's
    /// "End this call?". The stop presses Return in it.
    pub confirm: bool,
}

impl Stop {
    /// Whether a process with this image name is one whose windows a stop asks to close first: the
    /// name as Windows reports it, or the last part of a Windows or Unix path, matched without
    /// regard to case.
    pub fn closes_first(&self, image: &str) -> bool {
        let name = image.rsplit(['\\', '/']).next().unwrap_or(image);
        self.close_first
            .iter()
            .any(|p| p.eq_ignore_ascii_case(name))
    }
}

/// One library that Wine is to load in its own way for one of the application's programs:
/// a value of `HKCU\Software\Wine\AppDefaults\<image>\DllOverrides`, which applies to that
/// program alone. Wine takes its own copy of a Microsoft library that an application ships beside
/// itself, and its copy may lack what the application's needs: LINE's media plug-in ends at its
/// start on a function Wine's `msvcp140_2` leaves out, which the plug-in's own copy has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DllOverride {
    /// The program's image name, one of the application's (`[processes]`).
    pub image: String,
    /// The library's name as Wine's overrides name it: without `.dll`.
    pub dll: String,
    /// Which copy Wine loads.
    pub order: LoadOrder,
}

/// The orders Wine's `DllOverrides` know: the application's copy (`native`), Wine's own
/// (`builtin`), one and then the other, or none (`disabled`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOrder {
    Native,
    Builtin,
    NativeBuiltin,
    BuiltinNative,
    Disabled,
}

impl LoadOrder {
    const ALL: [Self; 5] = [
        Self::Native,
        Self::Builtin,
        Self::NativeBuiltin,
        Self::BuiltinNative,
        Self::Disabled,
    ];

    /// As the profile writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Builtin => "builtin",
            Self::NativeBuiltin => "native,builtin",
            Self::BuiltinNative => "builtin,native",
            Self::Disabled => "disabled",
        }
    }

    /// As Wine reads it from the registry, where an empty value disables the library.
    pub fn registry_value(self) -> &'static str {
        match self {
            Self::Disabled => "",
            other => other.name(),
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|order| order.name() == name)
    }
}

/// The plug-ins an application downloads by itself, as LINE does its call and media
/// plug-ins: each in a folder of its own named after it, with a folder for each version in it, and
/// the version it last ran of each recorded in a settings file in the INI format, as a key of one
/// section made of a prefix and the plug-in's name. A download that did not finish leaves the
/// version recorded with a folder that holds no file, and LINE then never fetches that plug-in
/// again: Repair removes the record and the empty folder (`crate::plugins`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugins {
    /// The folder of the plug-ins' folders, a Windows path inside one of the data folders.
    pub folder: String,
    /// The settings file that records their versions, a Windows path inside one of the data
    /// folders.
    pub settings: String,
    /// The section of the settings file that holds the records.
    pub section: String,
    /// What each record's key starts with; the rest of the key is the plug-in's name.
    pub key_prefix: String,
}

/// The application's folders in the Prefix, by their Windows paths: each starts with
/// `%LOCALAPPDATA%`, `%APPDATA%`, `%USERPROFILE%` or `C:`, and has no `.` or `..` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    /// Its programs: what Reinstall removes before it installs again. Each lies below the folder
    /// its path starts from, and holds no data folder.
    pub program: Vec<String>,
    /// Its user's data: what Reinstall keeps byte for byte. None lies inside a program folder.
    pub data: Vec<String>,
}

/// A folder of the Prefix by its Windows path, the user's folders written as the `C:` paths Wine
/// gives them, in lower case, with its parts: two names of one folder give the same. `None` for a
/// path that starts from no folder of the Prefix, or has a `.`, `..` or `/` in a part.
fn normalized(path: &str) -> Option<(String, usize)> {
    let lower = path.to_lowercase();
    let user = format!(
        r"c:\users\{}",
        crate::environment::WINDOWS_USER.to_lowercase()
    );
    let (base, rest) = if let Some(rest) = lower.strip_prefix("%localappdata%") {
        (format!(r"{user}\appdata\local"), rest)
    } else if let Some(rest) = lower.strip_prefix("%appdata%") {
        (format!(r"{user}\appdata\roaming"), rest)
    } else if let Some(rest) = lower.strip_prefix("%userprofile%") {
        (user, rest)
    } else {
        ("c:".to_owned(), lower.strip_prefix("c:")?)
    };
    if !rest.is_empty() && !rest.starts_with('\\') {
        return None;
    }
    let parts: Vec<&str> = rest.split('\\').filter(|part| !part.is_empty()).collect();
    if parts
        .iter()
        .any(|part| *part == "." || *part == ".." || part.contains(['/', ':']))
    {
        return None;
    }
    let mut whole = base;
    for part in &parts {
        whole.push('\\');
        whole.push_str(part);
    }
    Some((whole, parts.len()))
}

/// Whether the normalized path `inner` is `outer` or lies inside it.
fn within(inner: &str, outer: &str) -> bool {
    inner == outer || inner.starts_with(&format!("{outer}\\"))
}

/// Checks the `[files]` section: every path is a folder of the Prefix, a program folder lies below
/// the folder its path starts from, and no data folder lies in a program folder or holds one.
fn check_files(files: &Files) -> Result<(), String> {
    let mut programs = Vec::new();
    for program in &files.program {
        match normalized(program) {
            Some((_, 0)) => {
                return Err(format!(
                    "files.program names {program:?}, a whole folder of the user or drive C:, \
                     which Reinstall would remove"
                ));
            }
            Some((path, _)) => programs.push(path),
            None => return Err(format!("files.program names {program:?}, {NOT_A_FOLDER}")),
        }
    }
    for data in &files.data {
        let Some((path, _)) = normalized(data) else {
            return Err(format!("files.data names {data:?}, {NOT_A_FOLDER}"));
        };
        if programs.iter().any(|program| within(&path, program)) {
            return Err(format!(
                "files.data names {data:?}, which lies in a program folder, which Reinstall removes"
            ));
        }
        if programs.iter().any(|program| within(program, &path)) {
            return Err(format!(
                "files.data names {data:?}, which holds a program folder, which Reinstall removes"
            ));
        }
    }
    Ok(())
}

/// Checks the `[plugins]` section: its folder and its settings file lie inside a data folder, so that
/// Repair never removes anything of the application's programs or outside its data, and its section
/// and key prefix can be told apart in an INI file.
fn check_plugins(plugins: &Plugins, files: &Files) -> Result<(), String> {
    let data: Vec<String> = files
        .data
        .iter()
        .filter_map(|data| normalized(data).map(|(path, _)| path))
        .collect();
    for (key, path) in [
        ("plugins.folder", &plugins.folder),
        ("plugins.settings", &plugins.settings),
    ] {
        let Some((path, _)) = normalized(path) else {
            return Err(format!("{key} names {path:?}, {NOT_A_FOLDER}"));
        };
        if !data.iter().any(|data| path != *data && within(&path, data)) {
            return Err(format!(
                "{key} names {path:?}, which lies inside no data folder (files.data)"
            ));
        }
    }
    let plain = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_graphic() && !matches!(c, '[' | ']' | '=' | ';' | '#'))
    };
    if !plain(&plugins.section) {
        return Err(format!(
            "plugins.section {:?} is no section name",
            plugins.section
        ));
    }
    if !plain(&plugins.key_prefix) {
        return Err(format!(
            "plugins.key_prefix {:?} is no beginning of a key",
            plugins.key_prefix
        ));
    }
    Ok(())
}

const NOT_A_FOLDER: &str = "which is no folder of the Prefix: it starts with %LOCALAPPDATA%, \
                            %APPDATA%, %USERPROFILE% or C:, and has no `.`, `..` or `/` part";

/// The disk space installing the application takes, at most, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    /// The installer, in the download directory while it is downloaded and run.
    pub installer: u64,
    /// The installed application, in the Prefix.
    pub installed: u64,
}

/// The installer: downloaded over HTTPS and run unattended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    /// Its address, `https://` only.
    pub url: String,
    /// Hosts a download may be redirected to, besides the address's own.
    pub redirect_hosts: Vec<String>,
    /// The arguments for an unattended install.
    pub arguments: Vec<String>,
    /// How long the install may take.
    pub timeout: Duration,
}

/// The program that starts the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// A Windows path; `%NAME%` stands for a Windows environment variable of the Prefix.
    pub path: String,
    /// Its arguments.
    pub arguments: Vec<String>,
}

/// How the running application is asked to show itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Run the entry point again; the application shows its existing window.
    StartAgain,
    /// Double-click the application's tray icon, as a person does: for an application that a
    /// second start does not show.
    TrayDoubleClick,
}

/// Where the installed version is read: a value under `HKEY_CURRENT_USER`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionProbe {
    /// The key, below `HKEY_CURRENT_USER`.
    pub registry_key: String,
    /// The value that holds the version.
    pub registry_value: String,
}

/// The classes a window of the application falls into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowClass {
    /// A main window: starting succeeds when the first one is seen.
    Main,
    /// A notification window the application draws itself.
    Popup,
    /// One of the borderless windows placed around a window to draw its shadow.
    Shadow,
    /// Anything else: dialogs, menus.
    Other,
}

impl WindowClass {
    /// The class's name in profiles and records.
    pub fn name(self) -> &'static str {
        match self {
            WindowClass::Main => "main",
            WindowClass::Popup => "popup",
            WindowClass::Shadow => "shadow",
            WindowClass::Other => "other",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [Self::Main, Self::Popup, Self::Shadow, Self::Other]
            .into_iter()
            .find(|c| c.name() == name)
    }
}

/// What a window shows of itself structurally (ADR 0006): never its title or its pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowFacts {
    /// Whether the window manager is bypassed.
    pub override_redirect: bool,
    /// Whether it names another window as the one it belongs to (`WM_TRANSIENT_FOR`).
    pub transient: bool,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// The image name of the program that made it, as `processes.images` names programs, such
    /// as `LINE.exe`; `None` when it is not known.
    pub image: Option<String>,
}

/// One window rule: a class and conditions that must all hold. A condition left out holds. Its sizes
/// are in pixels at 96 DPI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRule {
    /// The class a matching window has.
    pub class: WindowClass,
    /// Whether the window must be override-redirect.
    pub override_redirect: Option<bool>,
    /// Whether the window must be transient for another.
    pub transient: Option<bool>,
    /// The largest its smaller side may be.
    pub max_thickness: Option<u32>,
    /// The smallest its smaller side may be.
    pub min_thickness: Option<u32>,
    /// The smallest its larger side may be.
    pub min_length: Option<u32>,
    /// The programs whose windows it may take: one of these image names, without regard to case.
    pub images: Option<Vec<String>>,
    /// Whether a window it takes is to float at the size and place the application gives it, on
    /// a compositor that would tile it (a Compositor rule): only for a window the window manager
    /// manages.
    pub float: bool,
}

/// The largest a side may be in an application that draws at `dpi` for one of `pixels` at most at 96
/// DPI: rounded up, and at another DPI a pixel more, as the application may make the side of parts
/// it rounds each by itself.
fn at_most(pixels: u32, dpi: u32) -> u32 {
    if dpi <= BASE_DPI {
        return pixels;
    }
    let drawn = (u64::from(pixels) * u64::from(dpi)).div_ceil(u64::from(BASE_DPI));
    u32::try_from(drawn).unwrap_or(u32::MAX).saturating_add(1)
}

/// The smallest a side may be in an application that draws at `dpi` for one of `pixels` at least at
/// 96 DPI: rounded down.
fn at_least(pixels: u32, dpi: u32) -> u32 {
    let drawn = u64::from(pixels) * u64::from(dpi.max(BASE_DPI)) / u64::from(BASE_DPI);
    u32::try_from(drawn).unwrap_or(u32::MAX)
}

impl WindowRule {
    /// Whether the rule takes a window of an application that draws at `dpi`.
    fn matches(&self, facts: &WindowFacts, dpi: u32) -> bool {
        let thickness = facts.width.min(facts.height);
        let length = facts.width.max(facts.height);
        self.images.as_ref().is_none_or(|images| {
            facts
                .image
                .as_deref()
                .is_some_and(|image| images.iter().any(|i| i.eq_ignore_ascii_case(image)))
        }) && self
            .override_redirect
            .is_none_or(|v| v == facts.override_redirect)
            && self.transient.is_none_or(|v| v == facts.transient)
            && self
                .max_thickness
                .is_none_or(|v| thickness <= at_most(v, dpi))
            && self
                .min_thickness
                .is_none_or(|v| thickness >= at_least(v, dpi))
            && self.min_length.is_none_or(|v| length >= at_least(v, dpi))
    }
}

/// The values of the Unread indicator a tray state stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// Something is unread.
    Yes,
    /// Nothing is unread.
    No,
    /// The state says nothing either way.
    Unknown,
}

/// Part of an icon a pixel rule looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    /// The whole icon.
    Whole,
    /// A quarter.
    TopLeft,
    /// A quarter.
    TopRight,
    /// A quarter.
    BottomLeft,
    /// A quarter.
    BottomRight,
}

impl Region {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "whole" => Self::Whole,
            "top-left" => Self::TopLeft,
            "top-right" => Self::TopRight,
            "bottom-left" => Self::BottomLeft,
            "bottom-right" => Self::BottomRight,
            _ => return None,
        })
    }
}

/// A rule over a tray icon's pixels: enough of a region is close to a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRule {
    /// The colour, as red, green and blue.
    pub colour: (u8, u8, u8),
    /// How far each channel may be from it.
    pub tolerance: u8,
    /// Where in the icon to look.
    pub region: Region,
    /// The smallest share of the region's pixels, in percent, that must be close to the colour.
    pub min_percent: u8,
}

/// A tray icon's picture: its pixels row by row, as red, green and blue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconImage {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// `width * height` pixels.
    pub pixels: Vec<(u8, u8, u8)>,
}

impl IconImage {
    /// The picture of ARGB32 pixels, a byte each in that order, row by row, as a
    /// StatusNotifierItem carries them and the Tray bridge reads them. A pixel that does not show
    /// at all is black to the rules, whatever colour it carries.
    pub fn from_argb(width: u32, height: u32, argb: &[u8]) -> Self {
        let pixels = argb
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[a, r, g, b]| if a == 0 { (0, 0, 0) } else { (r, g, b) })
            .collect();
        Self {
            width,
            height,
            pixels,
        }
    }
}

impl PixelRule {
    /// Whether the rule holds for `image`: enough of the region is close to the colour.
    pub fn holds(&self, image: &IconImage) -> bool {
        let (w, h) = (image.width, image.height);
        let (left, right, top, bottom) = match self.region {
            Region::Whole => (0, w, 0, h),
            Region::TopLeft => (0, w / 2, 0, h / 2),
            Region::TopRight => (w / 2, w, 0, h / 2),
            Region::BottomLeft => (0, w / 2, h / 2, h),
            Region::BottomRight => (w / 2, w, h / 2, h),
        };
        let near = |a: u8, b: u8| a.abs_diff(b) <= self.tolerance;
        let (want_r, want_g, want_b) = self.colour;
        let mut total: u64 = 0;
        let mut close: u64 = 0;
        for y in top..bottom {
            for x in left..right {
                if let Some(&(r, g, b)) = image.pixels.get((y * w + x) as usize) {
                    total += 1;
                    if near(r, want_r) && near(g, want_g) && near(b, want_b) {
                        close += 1;
                    }
                }
            }
        }
        total > 0 && close * 100 >= u64::from(self.min_percent) * total
    }
}

/// One state of the tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    /// Its name.
    pub state: String,
    /// What it says about unread messages.
    pub unread: Unread,
    /// What the icon looks like in it.
    pub pixels: PixelRule,
}

impl Profile {
    /// The built-in profile with that identifier.
    pub fn built_in(id: &str) -> Option<Self> {
        BUILT_IN
            .iter()
            .find(|(name, _)| *name == id)
            .map(|(_, text)| {
                // Built-in profiles are checked by the tests below.
                Self::parse(text).unwrap_or_else(|e| panic!("the built-in profile {id}: {e}"))
            })
    }

    /// The profile of an application that draws at `dpi`, the Prefix's: its windows grow with it, so
    /// the sizes in its window rules do. Below 96 DPI they stay as they are.
    #[must_use]
    pub fn drawn_at(mut self, dpi: u32) -> Self {
        self.dpi = dpi;
        self
    }

    /// The state a tray icon's picture shows: the first whose rule holds. `None` when no rule
    /// holds, an icon this profile does not know, or one that could not be seen: its state is
    /// unknown, and so is whether something is unread.
    pub fn tray_state(&self, image: &IconImage) -> Option<&TrayState> {
        self.tray.iter().find(|state| state.pixels.holds(image))
    }

    /// Whether a process with this image name is one of the application's: the name as Windows
    /// reports it, or the last part of a Windows or Unix path, matched without regard to case.
    pub fn is_application_image(&self, image: &str) -> bool {
        let name = image.rsplit(['\\', '/']).next().unwrap_or(image);
        self.processes.iter().any(|p| p.eq_ignore_ascii_case(name))
    }

    /// Classifies a window by the profile's rules; a window no rule matches is `Other`.
    pub fn classify(&self, facts: &WindowFacts) -> WindowClass {
        self.windows
            .iter()
            .find(|rule| rule.matches(facts, self.dpi))
            .map_or(WindowClass::Other, |rule| rule.class)
    }

    /// Whether a window is to float at the size and place the application gives it: whether the
    /// rule that classifies it says so.
    pub fn floats(&self, facts: &WindowFacts) -> bool {
        self.windows
            .iter()
            .find(|rule| rule.matches(facts, self.dpi))
            .is_some_and(|rule| rule.float)
    }

    /// Reads a profile.
    pub fn parse(text: &str) -> Result<Self, String> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| e.to_string())?;
        match doc.get("schema").and_then(Item::as_integer) {
            Some(SCHEMA) => {}
            Some(other) => return Err(format!("schema {other} is not supported")),
            None => return Err("schema is missing".into()),
        }
        let root: &dyn TableLike = doc.as_table();
        only(
            root,
            "the profile",
            &[
                "schema",
                "id",
                "name",
                "installer",
                "entry",
                "processes",
                "show",
                "version",
                "windows",
                "tray",
                "space",
                "files",
                "plugins",
                "dll_overrides",
                "stop",
            ],
        )?;
        let id = text_of(root, "id")?;
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(format!("{id:?} is not an identifier"));
        }
        let installer = table(root, "installer")?;
        only(
            installer,
            "[installer]",
            &["url", "redirect_hosts", "arguments", "timeout_seconds"],
        )?;
        let url = text_of(installer, "url")?;
        if !url.starts_with("https://") {
            return Err("installer.url must start with https://".into());
        }
        let timeout = installer
            .get("timeout_seconds")
            .and_then(Item::as_integer)
            .filter(|n| *n > 0)
            .ok_or("installer.timeout_seconds must be a number of seconds")?;
        let entry = table(root, "entry")?;
        only(entry, "[entry]", &["path", "arguments"])?;
        let show = table(root, "show")?;
        only(show, "[show]", &["method"])?;
        let show = match text_of(show, "method")?.as_str() {
            "start-again" => Show::StartAgain,
            "tray-double-click" => Show::TrayDoubleClick,
            other => return Err(format!("show.method {other:?} is not known")),
        };
        let version = table(root, "version")?;
        only(version, "[version]", &["registry_key", "registry_value"])?;
        let space = table(root, "space")?;
        only(space, "[space]", &["installer_bytes", "installed_bytes"])?;
        let bytes = |key: &str| {
            space
                .get(key)
                .and_then(Item::as_integer)
                .filter(|n| *n > 0)
                .map(|n| n as u64)
                .ok_or_else(|| format!("space.{key} must be a number of bytes"))
        };
        let space = Space {
            installer: bytes("installer_bytes")?,
            installed: bytes("installed_bytes")?,
        };
        let files = table(root, "files")?;
        only(files, "[files]", &["program", "data"])?;
        let files = Files {
            program: texts(files, "program")?,
            data: texts(files, "data")?,
        };
        if files.program.is_empty() {
            return Err("files.program names no folder".into());
        }
        check_files(&files)?;
        let plugins = match root.get("plugins") {
            None => None,
            Some(_) => {
                let plugins = table(root, "plugins")?;
                only(
                    plugins,
                    "[plugins]",
                    &["folder", "settings", "section", "key_prefix"],
                )?;
                let plugins = Plugins {
                    folder: text_of(plugins, "folder")?,
                    settings: text_of(plugins, "settings")?,
                    section: text_of(plugins, "section")?,
                    key_prefix: text_of(plugins, "key_prefix")?,
                };
                check_plugins(&plugins, &files)?;
                Some(plugins)
            }
        };
        let processes = table(root, "processes")?;
        only(processes, "[processes]", &["images"])?;
        let processes = texts(processes, "images")?;
        if processes.is_empty() {
            return Err("processes.images names no image".into());
        }
        let dll_overrides = dll_overrides(root, &processes)?;
        let stop = stop(root, &processes)?;
        Ok(Self {
            name: text_of(root, "name")?,
            installer: Installer {
                url,
                redirect_hosts: texts(installer, "redirect_hosts")?,
                arguments: texts(installer, "arguments")?,
                timeout: Duration::from_secs(timeout as u64),
            },
            entry: Entry {
                path: text_of(entry, "path")?,
                arguments: texts(entry, "arguments")?,
            },
            processes,
            show,
            version: VersionProbe {
                registry_key: text_of(version, "registry_key")?,
                registry_value: text_of(version, "registry_value")?,
            },
            windows: window_rules(root)?,
            dpi: BASE_DPI,
            tray: tray_states(root)?,
            space,
            files,
            plugins,
            dll_overrides,
            stop,
            id,
        })
    }
}

/// The profile's `[stop]`, nothing closed first when it has none. Each program it names is one of
/// the application's, so that a stop asks only the application's own windows to close.
fn stop(root: &dyn TableLike, processes: &[String]) -> Result<Stop, String> {
    if root.get("stop").is_none() {
        return Ok(Stop::default());
    }
    let stop = table(root, "stop")?;
    only(stop, "[stop]", &["close_first", "confirm"])?;
    let close_first = texts(stop, "close_first")?;
    let confirm = flag(stop, "confirm")?.unwrap_or(false);
    for image in &close_first {
        if !processes.iter().any(|p| p.eq_ignore_ascii_case(image)) {
            return Err(format!(
                "stop.close_first names {image:?}, which is no image of [processes]"
            ));
        }
    }
    Ok(Stop {
        close_first,
        confirm,
    })
}

/// The profile's `[[dll_overrides]]`, none when it has none. Each names one of the application's
/// programs, so that a profile changes how Wine loads libraries for its own programs alone, and a
/// library by the name Wine's overrides use; a program and library named twice is refused, as
/// the two orders would contend for one value.
fn dll_overrides(root: &dyn TableLike, processes: &[String]) -> Result<Vec<DllOverride>, String> {
    let Some(item) = root.get("dll_overrides") else {
        return Ok(Vec::new());
    };
    let tables = item
        .as_array_of_tables()
        .ok_or("dll_overrides must be written as [[dll_overrides]]")?;
    let mut overrides: Vec<DllOverride> = Vec::new();
    for table in tables {
        only(table, "[[dll_overrides]]", &["image", "dll", "order"])?;
        let image = text_of(table, "image")?;
        if image
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '/' | '[' | ']'))
        {
            return Err(format!(
                "image {image:?} must be a program's name, as a registry key names it"
            ));
        }
        if !processes.iter().any(|p| p.eq_ignore_ascii_case(&image)) {
            return Err(format!(
                "the override for {image:?} names no image of [processes]"
            ));
        }
        let dll = text_of(table, "dll")?;
        if dll.is_empty()
            || dll.to_ascii_lowercase().ends_with(".dll")
            || !dll
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(format!(
                "dll {dll:?} must name a library as Wine's overrides do: letters, digits, _, - and \
                 ., without .dll"
            ));
        }
        let order = text_of(table, "order")?;
        let order = LoadOrder::from_name(&order).ok_or_else(|| {
            format!(
                "order {order:?} is not one of {}",
                LoadOrder::ALL.map(LoadOrder::name).join(", ")
            )
        })?;
        if overrides
            .iter()
            .any(|o| o.image.eq_ignore_ascii_case(&image) && o.dll.eq_ignore_ascii_case(&dll))
        {
            return Err(format!("{dll} is overridden twice for {image}"));
        }
        overrides.push(DllOverride { image, dll, order });
    }
    Ok(overrides)
}

/// Refuses keys the format does not have, so that a misspelt condition is not left out silently,
/// which would make a rule match more than it says.
fn only(table: &dyn TableLike, what: &str, known: &[&str]) -> Result<(), String> {
    match table.iter().find(|(key, _)| !known.contains(key)) {
        Some((key, _)) => Err(format!("{what} has no field {key:?}")),
        None => Ok(()),
    }
}

/// A table, written as `[key]` or inline.
fn table<'a>(parent: &'a dyn TableLike, key: &str) -> Result<&'a dyn TableLike, String> {
    match parent.get(key) {
        None => Err(format!("[{key}] is missing")),
        Some(item) => item
            .as_table_like()
            .ok_or_else(|| format!("{key} must be a table")),
    }
}

fn text_of(table: &dyn TableLike, key: &str) -> Result<String, String> {
    table
        .get(key)
        .and_then(Item::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{key} is missing or not text"))
}

fn texts(table: &dyn TableLike, key: &str) -> Result<Vec<String>, String> {
    let array = table
        .get(key)
        .and_then(Item::as_array)
        .ok_or_else(|| format!("{key} is missing or not a list"))?;
    array
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{key} holds something that is not text"))
        })
        .collect()
}

fn flag(table: &dyn TableLike, key: &str) -> Result<Option<bool>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(item) => item
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("{key} must be true or false")),
    }
}

fn pixels(table: &dyn TableLike, key: &str) -> Result<Option<u32>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(item) => item
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| format!("{key} must be a number of pixels")),
    }
}

fn window_rules(root: &dyn TableLike) -> Result<Vec<WindowRule>, String> {
    let rules = root
        .get("windows")
        .and_then(Item::as_array_of_tables)
        .ok_or("[[windows]] is missing")?;
    rules
        .iter()
        .map(|rule| {
            let class = text_of(rule, "class")?;
            only(
                rule,
                &format!("the {class} window rule"),
                &[
                    "class",
                    "override_redirect",
                    "transient",
                    "max_thickness",
                    "min_thickness",
                    "min_length",
                    "images",
                    "float",
                ],
            )?;
            let images = match rule.get("images") {
                None => None,
                Some(_) => {
                    let images = texts(rule, "images")?;
                    if images.is_empty() || images.iter().any(|i| i.trim().is_empty()) {
                        return Err(format!(
                            "the {class} window rule's images must name at least one program"
                        ));
                    }
                    Some(images)
                }
            };
            let override_redirect = flag(rule, "override_redirect")?;
            let float = flag(rule, "float")?.unwrap_or(false);
            if float && override_redirect != Some(false) {
                return Err(format!(
                    "the {class} window rule floats windows, which needs override_redirect = false: \
                     a window that bypasses the window manager is placed by the application"
                ));
            }
            Ok(WindowRule {
                class: WindowClass::from_name(&class)
                    .ok_or_else(|| format!("window class {class:?} is not known"))?,
                override_redirect,
                transient: flag(rule, "transient")?,
                max_thickness: pixels(rule, "max_thickness")?,
                min_thickness: pixels(rule, "min_thickness")?,
                min_length: pixels(rule, "min_length")?,
                images,
                float,
            })
        })
        .collect()
}

fn colour(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6)?;
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}

fn tray_states(root: &dyn TableLike) -> Result<Vec<TrayState>, String> {
    let states = root
        .get("tray")
        .and_then(Item::as_array_of_tables)
        .ok_or("[[tray]] is missing")?;
    let parsed: Vec<TrayState> = states
        .iter()
        .map(|state| {
            let name = text_of(state, "state")?;
            only(
                state,
                &format!("the tray state {name}"),
                &[
                    "state",
                    "unread",
                    "colour",
                    "tolerance",
                    "region",
                    "min_percent",
                ],
            )?;
            let unread = match text_of(state, "unread")?.as_str() {
                "yes" => Unread::Yes,
                "no" => Unread::No,
                "unknown" => Unread::Unknown,
                other => return Err(format!("unread {other:?} is not yes, no or unknown")),
            };
            let text = text_of(state, "colour")
                .map_err(|_| format!("the tray state {name} needs a colour: #rrggbb"))?;
            let small = |key: &str, max: i64| {
                state
                    .get(key)
                    .and_then(Item::as_integer)
                    .filter(|n| (0..=max).contains(n))
                    .map(|n| n as u8)
                    .ok_or_else(|| format!("{key} must be a number from 0 to {max}"))
            };
            let region = text_of(state, "region")?;
            Ok(TrayState {
                pixels: PixelRule {
                    colour: colour(&text)
                        .ok_or_else(|| format!("colour {text:?} is not #rrggbb"))?,
                    tolerance: small("tolerance", 255)?,
                    region: Region::from_name(&region)
                        .ok_or_else(|| format!("region {region:?} is not known"))?,
                    min_percent: small("min_percent", 100)?,
                },
                state: name,
                unread,
            })
        })
        .collect::<Result<_, String>>()?;
    if parsed.is_empty() {
        return Err("[[tray]] names no state".into());
    }
    // The Supervisor tells an icon's state by its name: two of one name would be one.
    for (i, state) in parsed.iter().enumerate() {
        if parsed[..i]
            .iter()
            .any(|earlier| earlier.state == state.state)
        {
            return Err(format!("the tray state {} is named twice", state.state));
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scale::{PERCENTS, log_pixels};

    fn stand_in() -> Profile {
        Profile::built_in("stand-in").unwrap()
    }

    #[test]
    fn every_built_in_profile_parses() {
        for (id, text) in BUILT_IN {
            let profile = Profile::parse(text).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(profile.id, *id);
        }
        let ids: Vec<&str> = BUILT_IN.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, IDS);
        assert!(IDS.contains(&DEFAULT));
    }

    #[test]
    fn the_stand_in_profile_fills_every_field() {
        let p = stand_in();
        assert_eq!(p.name, "Stand-in");
        assert!(p.installer.url.starts_with("https://"));
        assert_eq!(p.installer.arguments, ["/S"]);
        assert!(p.installer.redirect_hosts.is_empty());
        assert!(p.installer.timeout > Duration::ZERO);
        assert!(p.entry.path.ends_with(r"\stand-in-launcher.exe"));
        assert!(p.entry.arguments.is_empty());
        assert_eq!(
            p.processes,
            [
                "stand-in.exe",
                "stand-in-launcher.exe",
                "stand-in-viewer.exe",
                "stand-in-call.exe"
            ]
        );
        assert_eq!(p.stop.close_first, ["stand-in-call.exe"]);
        assert!(p.stop.confirm);
        assert_eq!(p.show, Show::StartAgain);
        assert_eq!(p.version.registry_value, "DisplayVersion");
        assert!(p.space.installer > 0 && p.space.installed > 0);
        let classes: Vec<WindowClass> = p.windows.iter().map(|r| r.class).collect();
        assert_eq!(
            classes,
            [
                WindowClass::Other,
                WindowClass::Other,
                WindowClass::Other,
                WindowClass::Other,
                WindowClass::Shadow,
                WindowClass::Popup,
                WindowClass::Other,
                WindowClass::Main
            ]
        );
        let floats: Vec<bool> = p.windows.iter().map(|r| r.float).collect();
        assert_eq!(
            floats,
            [true, false, true, false, false, false, true, false]
        );
        assert_eq!(
            p.dll_overrides,
            [DllOverride {
                image: "stand-in-viewer.exe".into(),
                dll: "msvcp140_2".into(),
                order: LoadOrder::Disabled,
            }]
        );
        let states: Vec<(&str, Unread)> = p
            .tray
            .iter()
            .map(|s| (s.state.as_str(), s.unread))
            .collect();
        assert_eq!(states, [("unread", Unread::Yes), ("idle", Unread::No)]);
        assert_eq!(
            p.tray[0].pixels,
            PixelRule {
                colour: (0xe5, 0x39, 0x35),
                tolerance: 64,
                region: Region::TopRight,
                min_percent: 5
            }
        );
        assert_eq!(p.tray[1].pixels.colour, (0x00, 0x89, 0x7b));
    }

    #[test]
    fn only_the_applications_own_processes_count() {
        let p = stand_in();
        assert!(p.is_application_image("stand-in.exe"));
        assert!(p.is_application_image(
            r"C:\users\someone\AppData\Local\YaLineStandIn\bin\Stand-In.EXE"
        ));
        assert!(p.is_application_image("/opt/x/stand-in-launcher.exe"));
        // Wine's own programs in the same Prefix.
        assert!(!p.is_application_image(r"C:\windows\system32\explorer.exe"));
        assert!(!p.is_application_image("stand-in.exe.bak"));
    }

    #[test]
    fn windows_are_classified_by_their_structure() {
        let p = stand_in();
        let facts = |override_redirect, transient, width, height| WindowFacts {
            override_redirect,
            transient,
            width,
            height,
            image: None,
        };
        let cases = [
            (facts(true, true, 12, 812), WindowClass::Shadow),
            (facts(true, true, 668, 12), WindowClass::Shadow),
            (facts(true, false, 320, 84), WindowClass::Popup),
            (facts(false, false, 636, 780), WindowClass::Main),
            // The second window, 360 by 240 with its frame.
            (facts(false, false, 360, 240), WindowClass::Main),
            // The call window: managed, owned by nothing and thin; it floats.
            (facts(false, false, 304, 66), WindowClass::Other),
            // The tray menu: override-redirect, but transient for the main window.
            (facts(true, true, 159, 66), WindowClass::Other),
            // The file dialog: managed and transient.
            (facts(false, true, 557, 387), WindowClass::Other),
            // Wine's helper windows are 1 by 1, owned or not.
            (facts(true, true, 1, 1), WindowClass::Other),
            (facts(true, false, 1, 1), WindowClass::Other),
            (facts(false, false, 1, 1), WindowClass::Other),
        ];
        for (facts, class) in cases {
            assert_eq!(p.classify(&facts), class, "{facts:?}");
            // Only the call window floats.
            let call = (facts.width, facts.height, facts.transient) == (304, 66, false);
            assert_eq!(
                p.floats(&facts),
                call && !facts.override_redirect,
                "{facts:?}"
            );
        }
    }

    #[test]
    fn line_is_shown_by_a_double_click_on_its_tray_icon() {
        // A second start of LineLauncher does not show LINE's window; a double click on its tray
        // icon does, as on Windows (LINE 26.7.0.4043, 2026-12-16).
        assert_eq!(
            Profile::built_in("line").unwrap().show,
            Show::TrayDoubleClick
        );
        assert_eq!(
            Profile::built_in("stand-in").unwrap().show,
            Show::StartAgain
        );
    }

    /// `facts` at each Display scale ya-line offers, as a window the application draws as much
    /// larger there, each side to the pixel below and to the one above, with the profile as the
    /// Supervisor has it there. Wine's helper windows are 1 by 1 at all of them.
    fn at_each_scale(p: &Profile, facts: &WindowFacts) -> Vec<(Profile, WindowFacts)> {
        let mut drawn = Vec::new();
        for percent in PERCENTS {
            let p = p.clone().drawn_at(log_pixels(percent));
            for up in [0, 99] {
                let side = |pixels: u32| match pixels {
                    1 => 1,
                    _ => (pixels * percent + up) / 100,
                };
                let facts = WindowFacts {
                    width: side(facts.width),
                    height: side(facts.height),
                    ..facts.clone()
                };
                drawn.push((p.clone(), facts));
            }
        }
        drawn
    }

    /// The windows real LINE 26.7.0.4043 showed in a Bench (2026-12-16), as X saw them at 96 DPI,
    /// and as much larger at each Display scale.
    #[test]
    fn lines_windows_are_classified_as_they_were_observed() {
        let p = Profile::built_in("line").unwrap();
        let facts = |override_redirect, transient, width, height| WindowFacts {
            override_redirect,
            transient,
            width,
            height,
            image: None,
        };
        let cases = [
            // Each window's eight Shadow windows, 11 pixels thick: four edges and four corners.
            (facts(true, true, 11, 11), WindowClass::Shadow),
            (facts(true, true, 11, 600), WindowClass::Shadow),
            (facts(true, true, 954, 11), WindowClass::Shadow),
            (facts(true, true, 1280, 11), WindowClass::Shadow),
            // A dialog of the login screen has thicker ones: 20 pixels, its corners 20 by 20.
            (facts(true, true, 20, 20), WindowClass::Shadow),
            (facts(true, true, 280, 20), WindowClass::Shadow),
            (facts(true, true, 20, 192), WindowClass::Shadow),
            // The menu of the main window's "..." button: override-redirect, owned by nothing.
            (facts(true, false, 124, 205), WindowClass::Popup),
            // The Popup for a message while LINE is in its tray, at the bottom right: the same.
            (facts(true, false, 246, 60), WindowClass::Popup),
            // A tooltip of the main window's sidebar: override-redirect and owned by nothing, so
            // never a Shadow window, however thin; 30 pixels high, thinner than a Popup.
            (facts(true, false, 57, 30), WindowClass::Other),
            (facts(true, false, 132, 30), WindowClass::Other),
            // The login window, the main window and the settings window.
            (facts(false, false, 604, 416), WindowClass::Main),
            (facts(false, false, 954, 600), WindowClass::Main),
            (facts(false, false, 657, 771), WindowClass::Main),
            // Wine's helper windows are 1 by 1, owned or not.
            (facts(true, true, 1, 1), WindowClass::Other),
            (facts(true, false, 1, 1), WindowClass::Other),
            (facts(false, false, 1, 1), WindowClass::Other),
        ];
        for (facts, class) in cases {
            for (p, facts) in at_each_scale(&p, &facts) {
                assert_eq!(p.classify(&facts), class, "at {} DPI: {facts:?}", p.dpi);
                assert!(!p.floats(&facts), "at {} DPI: {facts:?}", p.dpi);
            }
        }
    }

    /// The windows of LINE's call plug-in, LineCall.exe, as X saw them in a Bench (LINE
    /// 26.7.0.4043, 2026-12-17) at 96 DPI, and as much larger at each Display scale: managed
    /// windows that float, never a main window, and Shadow windows 29 pixels thick around the Popup
    /// for a call coming in.
    #[test]
    fn linecalls_windows_float_and_its_shadow_windows_are_shadow_windows() {
        let p = Profile::built_in("line").unwrap();
        assert!(p.is_application_image(r"C:\users\user\AppData\Local\LINE\bin\LineCall.exe"));
        let facts = |override_redirect, transient, width, height, image: &str| WindowFacts {
            override_redirect,
            transient,
            width,
            height,
            image: Some(image.to_owned()),
        };
        let cases = [
            // The Popup for a call coming in, 304 by 66 at the bottom right, and the window of a
            // call, 954 by 568: managed and owned by nothing, as LINE's own main windows are.
            (
                facts(false, false, 304, 66, "LineCall.exe"),
                WindowClass::Other,
                true,
            ),
            (
                facts(false, false, 954, 568, "LineCall.exe"),
                WindowClass::Other,
                true,
            ),
            // The same window of LINE.exe is its main window, and does not float.
            (
                facts(false, false, 954, 568, "LINE.exe"),
                WindowClass::Main,
                false,
            ),
            // The case of the name does not matter, as on Windows.
            (
                facts(false, false, 304, 66, "linecall.exe"),
                WindowClass::Other,
                true,
            ),
            // The Popup's eight Shadow windows: 29 pixels thick, corners 29 by 29.
            (
                facts(true, true, 29, 29, "LineCall.exe"),
                WindowClass::Shadow,
                false,
            ),
            (
                facts(true, true, 304, 29, "LineCall.exe"),
                WindowClass::Shadow,
                false,
            ),
            (
                facts(true, true, 29, 66, "LineCall.exe"),
                WindowClass::Shadow,
                false,
            ),
            // The call window's, 11 pixels thick, as LINE's own.
            (
                facts(true, true, 11, 568, "LineCall.exe"),
                WindowClass::Shadow,
                false,
            ),
            // Anything else of LineCall's is Other, never a Popup that a Native notification
            // would replace, nor a main window: its 1 by 1 helper windows among them.
            (
                facts(true, false, 124, 205, "LineCall.exe"),
                WindowClass::Other,
                false,
            ),
            (
                facts(true, true, 1, 1, "LineCall.exe"),
                WindowClass::Other,
                false,
            ),
            (
                facts(false, false, 1, 1, "LineCall.exe"),
                WindowClass::Other,
                false,
            ),
        ];
        for (facts, class, floats) in cases {
            for (p, facts) in at_each_scale(&p, &facts) {
                assert_eq!(p.classify(&facts), class, "at {} DPI: {facts:?}", p.dpi);
                assert_eq!(p.floats(&facts), floats, "at {} DPI: {facts:?}", p.dpi);
            }
        }
    }

    /// LineMediaPlayer.exe's viewer as LINE 26.7.0.4043 showed it for a photo (2026-12-18), and
    /// for a video it could not play (2026-12-24): managed windows that float and are never a main
    /// window, Shadow windows 11 pixels thick around the viewer and 20 around its dialog, and
    /// anything else of the plug-in's Other; and Wine loads the plug-in's own msvcp140_2 for it
    /// alone.
    #[test]
    fn the_media_viewer_floats_is_no_main_window_and_loads_its_own_library() {
        let p = Profile::built_in("line").unwrap();
        assert!(p.is_application_image(
            r"C:\users\user\AppData\Local\LINE\Data\plugin\LineMediaPlayer\1.2.0.671\LineMediaPlayer.exe"
        ));
        let facts = |override_redirect, transient, width, height, image: &str| WindowFacts {
            override_redirect,
            transient,
            width,
            height,
            image: Some(image.to_owned()),
        };
        let cases = [
            (
                facts(false, false, 602, 762, "LineMediaPlayer.exe"),
                WindowClass::Other,
                true,
            ),
            (
                facts(false, false, 602, 762, "linemediaplayer.exe"),
                WindowClass::Other,
                true,
            ),
            // Its eight Shadow windows: four edges and four corners, 11 pixels thick.
            (
                facts(true, true, 11, 11, "LineMediaPlayer.exe"),
                WindowClass::Shadow,
                false,
            ),
            (
                facts(true, true, 602, 11, "LineMediaPlayer.exe"),
                WindowClass::Shadow,
                false,
            ),
            // The dialog that says a video cannot be played, which belongs to the viewer, and its
            // eight Shadow windows, 20 pixels thick.
            (
                facts(false, true, 280, 146, "LineMediaPlayer.exe"),
                WindowClass::Other,
                true,
            ),
            (
                facts(true, true, 20, 20, "LineMediaPlayer.exe"),
                WindowClass::Shadow,
                false,
            ),
            (
                facts(true, true, 280, 20, "LineMediaPlayer.exe"),
                WindowClass::Shadow,
                false,
            ),
            // The tooltip of one of its buttons, which belongs to no window, and anything else of
            // its: never a Popup a Native notification replaces.
            (
                facts(true, false, 64, 33, "LineMediaPlayer.exe"),
                WindowClass::Other,
                false,
            ),
            (
                facts(true, false, 200, 120, "LineMediaPlayer.exe"),
                WindowClass::Other,
                false,
            ),
            (
                facts(false, false, 1, 1, "LineMediaPlayer.exe"),
                WindowClass::Other,
                false,
            ),
            (
                facts(false, false, 954, 568, "LineMediaPlayer.exe"),
                WindowClass::Other,
                true,
            ),
            // The same window of LINE.exe is still its main window.
            (
                facts(false, false, 602, 762, "LINE.exe"),
                WindowClass::Main,
                false,
            ),
        ];
        for (facts, class, floats) in cases {
            for (p, facts) in at_each_scale(&p, &facts) {
                assert_eq!(p.classify(&facts), class, "at {} DPI: {facts:?}", p.dpi);
                assert_eq!(p.floats(&facts), floats, "at {} DPI: {facts:?}", p.dpi);
            }
        }
        assert_eq!(
            p.dll_overrides,
            [DllOverride {
                image: "LineMediaPlayer.exe".into(),
                dll: "msvcp140_2".into(),
                order: LoadOrder::NativeBuiltin,
            }]
        );
        assert_eq!(p.dll_overrides[0].order.registry_value(), "native,builtin");
    }

    #[test]
    fn the_sizes_of_the_window_rules_grow_with_the_dpi_the_application_draws_at() {
        // A strip of the shadow of a dialog of the photo viewer's: 20 pixels thick at 96 DPI, 25 at
        // 120.
        let strip = |thickness| WindowFacts {
            override_redirect: true,
            transient: true,
            width: thickness,
            height: 183,
            image: Some("LineMediaPlayer.exe".to_owned()),
        };
        let line = Profile::built_in("line").unwrap();
        assert_eq!(line.dpi, BASE_DPI);
        assert_eq!(line.classify(&strip(20)), WindowClass::Shadow);
        assert_eq!(line.classify(&strip(21)), WindowClass::Other);
        let drawn = line.drawn_at(120);
        assert_eq!(drawn.classify(&strip(25)), WindowClass::Shadow);
        assert_eq!(drawn.classify(&strip(27)), WindowClass::Other);
        // Asked twice, they grow once.
        assert_eq!(
            drawn.clone().drawn_at(120).classify(&strip(27)),
            WindowClass::Other
        );
        // The largest, up and a pixel more, but at 96 DPI and below as it is written; the smallest,
        // down.
        for (dpi, most, least) in [
            (0, 11, 32),
            (72, 11, 32),
            (96, 11, 32),
            (97, 13, 32),
            (120, 15, 40),
            (144, 18, 48),
            (192, 23, 64),
            (288, 34, 96),
        ] {
            assert_eq!(at_most(11, dpi), most, "{dpi} DPI");
            assert_eq!(at_least(32, dpi), least, "{dpi} DPI");
        }
        assert_eq!(at_most(u32::MAX, u32::MAX), u32::MAX);
        assert_eq!(at_least(u32::MAX, u32::MAX), u32::MAX);
    }

    #[test]
    fn library_orders_read_as_wine_writes_them() {
        let orders: Vec<(&str, &str)> = LoadOrder::ALL
            .iter()
            .map(|o| (o.name(), o.registry_value()))
            .collect();
        assert_eq!(
            orders,
            [
                ("native", "native"),
                ("builtin", "builtin"),
                ("native,builtin", "native,builtin"),
                ("builtin,native", "builtin,native"),
                ("disabled", ""),
            ]
        );
        for order in LoadOrder::ALL {
            assert_eq!(LoadOrder::from_name(order.name()), Some(order));
        }
        assert_eq!(LoadOrder::from_name("n,b"), None);
        assert_eq!(LoadOrder::from_name(""), None);
    }

    #[test]
    fn a_profile_may_name_no_library_override() {
        let good = BUILT_IN[0].1;
        let start = good
            .find("[[dll_overrides]]")
            .expect("the Stand-in's override");
        let end = good[start..].find("\n\n").map_or(good.len(), |n| start + n);
        let without = format!("{}{}", &good[..start], &good[end..]);
        assert!(Profile::parse(&without).unwrap().dll_overrides.is_empty());
    }

    #[test]
    fn a_rule_naming_programs_takes_only_their_windows_and_floats_only_managed_ones() {
        let good = BUILT_IN[0].1;
        let named = good.replacen(
            "[[windows]]",
            "[[windows]]\nclass = \"other\"\nimages = [\"Helper.exe\"]\noverride_redirect = false\nfloat = true\n\n[[windows]]",
            1,
        );
        let p = Profile::parse(&named).unwrap();
        let window = |image: Option<&str>| WindowFacts {
            override_redirect: false,
            transient: false,
            width: 636,
            height: 780,
            image: image.map(str::to_owned),
        };
        assert_eq!(p.classify(&window(Some("helper.EXE"))), WindowClass::Other);
        assert!(p.floats(&window(Some("Helper.exe"))));
        assert_eq!(p.classify(&window(Some("stand-in.exe"))), WindowClass::Main);
        assert!(!p.floats(&window(Some("stand-in.exe"))));
        assert_eq!(p.classify(&window(None)), WindowClass::Main);
        for (rule, why) in [
            ("images = []", "at least one program"),
            ("images = [\"\"]", "at least one program"),
            ("images = \"Helper.exe\"", "not a list"),
            ("float = true", "override_redirect = false"),
            (
                "float = true\noverride_redirect = true",
                "override_redirect = false",
            ),
            ("float = \"yes\"", "true or false"),
        ] {
            let text = good.replacen(
                "[[windows]]",
                &format!("[[windows]]\nclass = \"other\"\n{rule}\n\n[[windows]]"),
                1,
            );
            let error = Profile::parse(&text).unwrap_err();
            assert!(error.contains(why), "{rule}: {error}");
        }
    }

    /// A 24-pixel icon shaped as LINE's tray icon was seen (LINE 26.7.0.4043, 2026-12-16): a
    /// square of `square`'s colour with a white bubble on it, transparent corners, and, when
    /// unread, a red dot at the bottom right. The colours' shares are close to what was measured.
    fn line_icon(square: (u8, u8, u8), unread: bool) -> IconImage {
        let size = 24u32;
        let mut pixels = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let at = |cx: f32, cy: f32, r: f32| {
                    (x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2) <= r * r
                };
                let in_square = (2..22).contains(&x) && (2..22).contains(&y);
                pixels.push(if unread && at(19.0, 19.0, 3.0) {
                    (0xec, 0x37, 0x16)
                } else if in_square && at(12.0, 11.0, 8.5) {
                    (0xff, 0xff, 0xff)
                } else if in_square {
                    square
                } else {
                    (0, 0, 0)
                });
            }
        }
        IconImage {
            width: size,
            height: size,
            pixels,
        }
    }

    #[test]
    fn lines_tray_states_are_told_apart_as_they_were_observed() {
        let p = Profile::built_in("line").unwrap();
        let green = (0x00, 0xc3, 0x00);
        let idle = p.tray_state(&line_icon(green, false)).unwrap();
        assert_eq!((idle.state.as_str(), idle.unread), ("idle", Unread::No));
        let unread = p.tray_state(&line_icon(green, true)).unwrap();
        assert_eq!(
            (unread.state.as_str(), unread.unread),
            ("unread", Unread::Yes)
        );
        // Grey while LINE starts and while it is logged out: inactive, and unread unknown.
        let inactive = p.tray_state(&line_icon((0xbc, 0xbc, 0xbc), false)).unwrap();
        assert_eq!(
            (inactive.state.as_str(), inactive.unread),
            ("inactive", Unread::Unknown)
        );
        // A picture of another colour is in no known state.
        assert_eq!(p.tray_state(&line_icon((0x20, 0x40, 0xc0), false)), None);
    }

    /// A 24-pixel icon like the Stand-in's: a teal disc, and a red dot at the top right.
    fn icon(unread: bool) -> IconImage {
        let size = 24u32;
        let mut pixels = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let at = |cx: f32, cy: f32, r: f32| {
                    (x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2) <= r * r
                };
                pixels.push(if unread && at(18.0, 6.0, 4.5) {
                    (0xe5, 0x39, 0x35)
                } else if at(12.0, 12.0, 10.0) {
                    (0x00, 0x89, 0x7b)
                } else {
                    (0x20, 0x20, 0x20)
                });
            }
        }
        IconImage {
            width: size,
            height: size,
            pixels,
        }
    }

    #[test]
    fn tray_states_are_told_apart_by_their_rules() {
        let p = stand_in();
        let state = |image: &IconImage| p.tray_state(image).map(|s| (s.state.as_str(), s.unread));
        assert_eq!(state(&icon(true)), Some(("unread", Unread::Yes)));
        assert_eq!(state(&icon(false)), Some(("idle", Unread::No)));
        // A red dot in another corner is not the unread state.
        let mut flipped = icon(true);
        flipped.pixels = flipped
            .pixels
            .chunks(24)
            .flat_map(|row| row.iter().rev().copied().collect::<Vec<_>>())
            .collect();
        assert_eq!(state(&flipped), Some(("idle", Unread::No)));
        // An icon that cannot be seen, or that is none of the Stand-in's, is in no known state.
        let empty = IconImage {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        assert_eq!(state(&empty), None);
        let blank = IconImage {
            width: 24,
            height: 24,
            pixels: vec![(0x20, 0x20, 0x20); 24 * 24],
        };
        assert_eq!(state(&blank), None);
    }

    /// A picture of the Stand-in's tray icon as the Tray bridge presented it to the Bench's
    /// StatusNotifierItem host, the same in both Bench kinds: a PAM file of `RGB_ALPHA`, read as
    /// the Supervisor reads the bridge's ARGB pixels.
    fn presented(pam: &[u8]) -> IconImage {
        let end = pam
            .windows(7)
            .position(|w| w == b"ENDHDR\n")
            .expect("a PAM header")
            + 7;
        let header = std::str::from_utf8(&pam[..end]).expect("a header in text");
        let field = |name: &str| -> u32 {
            header
                .lines()
                .find_map(|line| line.strip_prefix(name)?.trim().parse().ok())
                .unwrap_or_else(|| panic!("no {name}in {header}"))
        };
        let (width, height) = (field("WIDTH "), field("HEIGHT "));
        let argb: Vec<u8> = pam[end..]
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| [a, r, g, b])
            .collect();
        assert_eq!(argb.len(), (width * height * 4) as usize);
        IconImage::from_argb(width, height, &argb)
    }

    #[test]
    fn the_stand_ins_pictures_are_told_apart_as_the_bridge_presents_them() {
        let p = stand_in();
        let state = |pam: &[u8]| {
            p.tray_state(&presented(pam))
                .map(|s| (s.state.clone(), s.unread))
        };
        assert_eq!(
            state(include_bytes!("fixtures/stand-in-idle.pam")),
            Some(("idle".to_owned(), Unread::No))
        );
        assert_eq!(
            state(include_bytes!("fixtures/stand-in-unread.pam")),
            Some(("unread".to_owned(), Unread::Yes))
        );
        // A grey disc, as an icon an update changed: no rule knows it.
        assert_eq!(state(include_bytes!("fixtures/stand-in-other.pam")), None);
    }

    #[test]
    fn a_pixel_that_does_not_show_is_black_to_the_rules() {
        let image = IconImage::from_argb(2, 1, &[0x00, 0xe5, 0x39, 0x35, 0xff, 0x00, 0x89, 0x7b]);
        assert_eq!(image.pixels, vec![(0, 0, 0), (0x00, 0x89, 0x7b)]);
    }

    /// A stop asks the windows of LINE's call plug-in to close first, and those of the
    /// Stand-in's call program, a program of its own as that plug-in is, whose window floats and is
    /// never a main window; a profile without `[stop]` has none closed first.
    #[test]
    fn a_stop_closes_the_call_programs_windows_first() {
        let line = Profile::built_in("line").unwrap();
        assert_eq!(line.stop.close_first, ["LineCall.exe"]);
        // LineCall asks "End this call?" first, and ends the call on its default button.
        assert!(line.stop.confirm);
        for image in [
            "LineCall.exe",
            "linecall.EXE",
            r"C:\users\user\AppData\Local\LINE\bin\LineCall.exe",
            "/opt/x/LineCall.exe",
        ] {
            assert!(line.stop.closes_first(image), "{image}");
        }
        for image in [
            "LINE.exe",
            "LineLauncher.exe",
            "LineMediaPlayer.exe",
            "LineCall.exe.bak",
            r"C:\LineCall.exe\LINE.exe",
            "",
        ] {
            assert!(!line.stop.closes_first(image), "{image}");
        }
        let p = stand_in();
        assert!(p.stop.closes_first("Stand-In-Call.exe"));
        assert!(!p.stop.closes_first("stand-in.exe"));
        assert!(!p.stop.closes_first("stand-in-viewer.exe"));
        // The call program's window: as large as LineCall's call window, managed and owned by
        // nothing, as the main window is.
        let window = |image: &str| WindowFacts {
            override_redirect: false,
            transient: false,
            width: 318,
            height: 575,
            image: Some(image.to_owned()),
        };
        assert_eq!(p.classify(&window("stand-in-call.exe")), WindowClass::Other);
        assert!(p.floats(&window("stand-in-call.exe")));
        assert_eq!(p.classify(&window("stand-in.exe")), WindowClass::Main);
        assert!(!p.floats(&window("stand-in.exe")));
        let section = "[stop]\nclose_first = [\"stand-in-call.exe\"]\nconfirm = true\n";
        assert!(BUILT_IN[0].1.contains(section));
        let without = BUILT_IN[0].1.replace(section, "");
        let none = Profile::parse(&without).expect("a profile").stop;
        assert_eq!(none, Stop::default());
        assert!(!none.closes_first("stand-in-call.exe"));
        let empty = BUILT_IN[0].1.replace(section, "[stop]\nclose_first = []\n");
        assert_eq!(Profile::parse(&empty).expect("a profile").stop, none);
    }

    #[test]
    fn the_plugins_are_described_for_line_and_the_stand_in_and_may_be_left_out() {
        let line = Profile::built_in("line").expect("LINE's profile");
        assert_eq!(
            line.plugins,
            Some(Plugins {
                folder: r"%LOCALAPPDATA%\LINE\Data\plugin".into(),
                settings: r"%LOCALAPPDATA%\LINE\Data\LINE.ini".into(),
                section: "global".into(),
                key_prefix: "executed_plugin_version_".into(),
            })
        );
        assert!(stand_in().plugins.is_some());
        let start = BUILT_IN[0]
            .1
            .find("[plugins]")
            .expect("the Stand-in's plug-ins");
        let end = start
            + BUILT_IN[0].1[start..]
                .find("\n\n")
                .expect("the table's end");
        let without = format!("{}{}", &BUILT_IN[0].1[..start], &BUILT_IN[0].1[end + 2..]);
        assert_eq!(Profile::parse(&without).expect("a profile").plugins, None);
    }

    #[test]
    fn bad_profiles_are_refused_with_a_reason() {
        let good = BUILT_IN[0].1;
        let cases = [
            (
                good.replace(
                    "image = \"stand-in-viewer.exe\"",
                    "image = \"explorer.exe\"",
                ),
                "names no image of [processes]",
            ),
            (
                good.replace(
                    "image = \"stand-in-viewer.exe\"",
                    "image = 'bin\\stand-in-viewer.exe'",
                ),
                "as a registry key names it",
            ),
            (
                good.replace("dll = \"msvcp140_2\"", "dll = \"msvcp140_2.dll\""),
                "without .dll",
            ),
            (
                good.replace("dll = \"msvcp140_2\"", "dll = \"*msvcp140_2\""),
                "without .dll",
            ),
            (
                good.replace("dll = \"msvcp140_2\"", "dll = \"\""),
                "without .dll",
            ),
            (
                good.replace("order = \"disabled\"", "order = \"native, builtin\""),
                "is not one of native, builtin, native,builtin, builtin,native, disabled",
            ),
            (
                good.replace(
                    "order = \"disabled\"",
                    "order = \"disabled\"\n\n[[dll_overrides]]\nimage = \"STAND-IN-VIEWER.EXE\"\ndll = \"MSVCP140_2\"\norder = \"native\"",
                ),
                "overridden twice",
            ),
            (
                good.replace("order = \"disabled\"", "order = \"disabled\"\nwhen = \"always\""),
                "[[dll_overrides]] has no field \"when\"",
            ),
            (
                good.replace("[[dll_overrides]]", "[dll_overrides]"),
                "dll_overrides must be written as [[dll_overrides]]",
            ),
            (good.replace("schema = 1", "schema = 2"), "schema 2"),
            (
                good.replace("https://stand-in", "http://stand-in"),
                "https://",
            ),
            (
                good.replace("id = \"stand-in\"", "id = \"Stand In\""),
                "identifier",
            ),
            (good.replace("start-again", "wave"), "show.method"),
            (
                good.replace("class = \"popup\"", "class = \"toast\""),
                "toast",
            ),
            (good.replace("\"#e53935\"", "\"red\""), "#rrggbb"),
            (
                good.replace("region = \"top-right\"", "region = \"middle\""),
                "middle",
            ),
            (
                good.replace("unread = \"no\"", "unread = \"maybe\""),
                "maybe",
            ),
            (
                good.replace("state = \"idle\"", "state = \"unread\""),
                "named twice",
            ),
            (
                good.replace("timeout_seconds = 300", "timeout_seconds = 0"),
                "seconds",
            ),
            (
                good.replace("installed_bytes = 10_000_000", "installed_bytes = 0"),
                "space.installed_bytes",
            ),
            (
                good.replace("installer_bytes = 5_000_000\n", ""),
                "space.installer_bytes",
            ),
            (
                good.replace(
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin']",
                    "program = []",
                ),
                "files.program",
            ),
            (
                good.replace(
                    "data = ['%LOCALAPPDATA%\\YaLineStandIn\\data']",
                    "data = ['%LOCALAPPDATA%\\yalinestandin\\BIN\\Data']",
                ),
                "lies in a program folder",
            ),
            // The same folder by another name, and a data folder that holds a program folder.
            (
                good.replace(
                    "data = ['%LOCALAPPDATA%\\YaLineStandIn\\data']",
                    "data = ['C:\\users\\USER\\AppData\\Local\\YaLineStandIn\\bin\\data']",
                ),
                "lies in a program folder",
            ),
            (
                good.replace(
                    "data = ['%LOCALAPPDATA%\\YaLineStandIn\\data']",
                    "data = ['%USERPROFILE%\\AppData']",
                ),
                "holds a program folder",
            ),
            // A whole folder of the user, a way out of the Prefix, and a folder of no known base.
            (
                good.replace(
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin']",
                    "program = ['%USERPROFILE%']",
                ),
                "a whole folder",
            ),
            (
                good.replace(
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin']",
                    "program = ['C:\\']",
                ),
                "a whole folder",
            ),
            (
                good.replace(
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin']",
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin\\..\\..\\..\\..']",
                ),
                "no folder of the Prefix",
            ),
            (
                good.replace(
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin']",
                    "program = ['%PROGRAMFILES%\\YaLineStandIn']",
                ),
                "no folder of the Prefix",
            ),
            (
                good.replace(
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn\\bin']",
                    "program = ['%LOCALAPPDATA%\\YaLineStandIn/bin']",
                ),
                "no folder of the Prefix",
            ),
            (
                good.replace("max_thickness = 12", "max_thickness = -1"),
                "pixels",
            ),
            // The plug-ins lie inside a data folder, not in the programs, nor are they a whole
            // data folder; their section and key prefix can be told apart in an INI file.
            (
                good.replace(
                    "folder = '%LOCALAPPDATA%\\YaLineStandIn\\data\\plugin'",
                    "folder = '%LOCALAPPDATA%\\YaLineStandIn\\bin\\plugin'",
                ),
                "plugins.folder",
            ),
            (
                good.replace(
                    "folder = '%LOCALAPPDATA%\\YaLineStandIn\\data\\plugin'",
                    "folder = '%LOCALAPPDATA%\\YaLineStandIn\\data'",
                ),
                "inside no data folder",
            ),
            (
                good.replace(
                    "settings = '%LOCALAPPDATA%\\YaLineStandIn\\data\\stand-in.ini'",
                    "settings = '%LOCALAPPDATA%\\YaLineStandIn\\data\\..\\x.ini'",
                ),
                "no folder of the Prefix",
            ),
            (
                good.replace("section = \"global\"", "section = \"glo]bal\""),
                "plugins.section",
            ),
            (
                good.replace(
                    "key_prefix = \"executed_plugin_version_\"",
                    "key_prefix = \"a=b\"",
                ),
                "plugins.key_prefix",
            ),
            (
                good.replace(
                    "key_prefix = \"executed_plugin_version_\"",
                    "key_prefix = \"\"",
                ),
                "plugins.key_prefix",
            ),
            (
                good.replace("section = \"global\"", "section = \"global\"\nsize = 1"),
                "no field \"size\"",
            ),
            // A stop closes the application's own windows first, and nothing else.
            (
                good.replace(
                    "close_first = [\"stand-in-call.exe\"]",
                    "close_first = [\"stand-in-call.exe\", \"explorer.exe\"]",
                ),
                "stop.close_first names \"explorer.exe\", which is no image of [processes]",
            ),
            (
                good.replace(
                    "close_first = [\"stand-in-call.exe\"]",
                    "close_first = \"stand-in-call.exe\"",
                ),
                "close_first is missing or not a list",
            ),
            (
                good.replace(
                    "close_first = [\"stand-in-call.exe\"]",
                    "close_first = [\"stand-in-call.exe\"]\nwait_seconds = 5",
                ),
                "[stop] has no field \"wait_seconds\"",
            ),
            (
                good.replace("confirm = true", "confirm = \"yes\""),
                "confirm must be true or false",
            ),
        ];
        for (text, want) in cases {
            let err = Profile::parse(&text).unwrap_err();
            assert!(err.contains(want), "{err} lacks {want}");
        }
        // A misspelt condition is refused, not left out.
        let misspelt = good.replace("override_redirect = true", "overide_redirect = true");
        assert!(
            Profile::parse(&misspelt)
                .unwrap_err()
                .contains("no field \"overide_redirect\"")
        );
        let spelt = good.replace("colour = \"#e53935\"", "color = \"#e53935\"");
        assert!(
            Profile::parse(&spelt)
                .unwrap_err()
                .contains("no field \"color\"")
        );
        // Every tray state has its rule.
        let idle = good.rfind("colour = \"#00897b\"").unwrap();
        let ruleless = format!(
            "{}{}",
            &good[..idle],
            good[idle..].replacen("colour", "#", 1)
        );
        assert!(
            Profile::parse(&ruleless)
                .unwrap_err()
                .contains("idle needs a colour")
        );
        // A table may be written inline, among the top-level keys; something else in its place
        // is refused as such.
        let without_show = good.replace("[show]\nmethod = \"start-again\"\n", "");
        assert_ne!(without_show, good);
        let top = |line: &str| {
            without_show.replacen(
                "name = \"Stand-in\"\n",
                &format!("name = \"Stand-in\"\n{line}\n"),
                1,
            )
        };
        let inline = top("show = { method = \"start-again\" }");
        assert_eq!(Profile::parse(&inline).unwrap(), stand_in());
        let flat = top("show = \"start-again\"");
        assert!(
            Profile::parse(&flat)
                .unwrap_err()
                .contains("show must be a table")
        );
        let flat_stop = good
            .replace(
                "[stop]\nclose_first = [\"stand-in-call.exe\"]\nconfirm = true\n",
                "",
            )
            .replacen(
                "name = \"Stand-in\"\n",
                "name = \"Stand-in\"\nstop = [\"stand-in-call.exe\"]\n",
                1,
            );
        assert!(
            Profile::parse(&flat_stop)
                .unwrap_err()
                .contains("stop must be a table")
        );
    }
}
