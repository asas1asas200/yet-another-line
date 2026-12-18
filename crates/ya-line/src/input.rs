//! Input methods (ticket 22): which one the desktop runs, fcitx5, ibus, another or none, as its X
//! display and its processes on that display tell it, and what Wine's X11 driver needs for it: the
//! XIM server Wine opens, named by `XMODIFIERS` in the environment of Wine's processes only, and
//! the input style Wine asks of it, `InputStyle` in the Prefix's registry, which Provisioning sets.
//! Either can be named in the settings instead. See `docs/input.md` and
//! `docs/research/wine11-integration.md`, section 6.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::time::Duration;

use crate::config::Config;
use crate::records::Record;

/// The setting that names the input method ya-line sets Wine up for: `auto`, or one of
/// [`METHOD_CHOICES`] after it.
pub const METHOD_SETTING: &str = "input.method";
/// The setting that names the input style Wine asks for: `auto`, or one of [`STYLE_CHOICES`]
/// after it.
pub const STYLE_SETTING: &str = "input.style";
/// What either setting holds when ya-line chooses.
pub const AUTO: &str = "auto";

/// The values of [`METHOD_SETTING`].
pub const METHOD_CHOICES: &[&str] = &[AUTO, "fcitx5", "ibus", "none"];
/// The values of [`STYLE_SETTING`].
pub const STYLE_CHOICES: &[&str] = &[AUTO, "over-the-spot", "root"];

/// An input method ya-line sets Wine up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Fcitx5,
    Ibus,
    None,
}

impl Method {
    /// Its name in records and settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fcitx5 => "fcitx5",
            Self::Ibus => "ibus",
            Self::None => "none",
        }
    }

    /// The method `name` names.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Fcitx5, Self::Ibus, Self::None]
            .into_iter()
            .find(|m| m.name() == name)
    }

    /// The name of its XIM server, as `XMODIFIERS` (`@im=NAME`) and `XIM_SERVERS`
    /// (`@server=NAME`) give it.
    pub fn xim_server(self) -> Option<&'static str> {
        match self {
            Self::Fcitx5 => Some("fcitx"),
            Self::Ibus => Some("ibus"),
            Self::None => None,
        }
    }
}

/// An input style of Wine's X11 driver that both fcitx5 and ibus offer as Wine asks for it, so
/// that the style asked for is the style in use (research, 6.2 and 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// The input method shows what is being composed, and its candidates, in a window of its own
    /// at the caret.
    OverTheSpot,
    /// It shows them in a window of its own, apart from the application's.
    Root,
}

impl Style {
    /// Its name in records and settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::OverTheSpot => "over-the-spot",
            Self::Root => "root",
        }
    }

    /// The style `name` names.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::OverTheSpot, Self::Root]
            .into_iter()
            .find(|s| s.name() == name)
    }

    /// Its value of Wine's `InputStyle`.
    pub fn registry_value(self) -> &'static str {
        match self {
            Self::OverTheSpot => "overthespot",
            Self::Root => "root",
        }
    }
}

/// The style ya-line has Wine ask for unless the setting names one: over-the-spot, with which the
/// candidate window follows the caret (research, 6.3).
pub const DEFAULT_STYLE: Style = Style::OverTheSpot;

/// The input style Wine asks for, by the settings alone: the input method found does not change
/// it, so that Provisioning gives the same answer however often it looks.
pub fn style(config: &Config) -> (Style, bool) {
    match Style::from_name(&config.value(STYLE_SETTING)) {
        Some(style) => (style, false),
        None => (DEFAULT_STYLE, true),
    }
}

/// The input method the desktop runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// fcitx5, or another program that serves XIM as `fcitx`.
    Fcitx5,
    /// ibus.
    Ibus,
    /// An input method ya-line does not know, by the name of its XIM server, such as `uim`: Wine
    /// reaches it as the desktop's own `XMODIFIERS` says.
    Other(String),
    None,
    /// Nothing could be told: the X display was not asked, and no input method's process runs on
    /// it.
    Unknown,
}

impl Found {
    /// Its name in records: `fcitx5`, `ibus`, `other`, `none` or `unknown`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Fcitx5 => "fcitx5",
            Self::Ibus => "ibus",
            Self::Other(_) => "other",
            Self::None => "none",
            Self::Unknown => "unknown",
        }
    }

    /// The input method ya-line sets Wine up for when the setting leaves it to ya-line: none for
    /// one it does not know, which Wine reaches through the desktop's own `XMODIFIERS`.
    pub fn method(&self) -> Method {
        match self {
            Self::Fcitx5 => Method::Fcitx5,
            Self::Ibus => Method::Ibus,
            Self::Other(_) | Self::None | Self::Unknown => Method::None,
        }
    }
}

/// What the desktop shows of its input methods, on the X display ya-line's programs use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desktop {
    /// The XIM servers the display names in `XIM_SERVERS`, each with whether a client holds its
    /// selection: whether it answers. `None` when the display could not be asked.
    pub servers: Option<Vec<(String, bool)>>,
    /// The XIM server the desktop names in `XMODIFIERS` (`@im=NAME`) of the launch environment.
    pub named: Option<String>,
    /// Whether a process of the user's named `fcitx5` runs on this display.
    pub fcitx5: bool,
    /// Whether `ibus-daemon` runs for the user on this display, and if so whether it was told to
    /// start its XIM server (`--xim`), which Wine needs.
    pub ibus: Option<bool>,
}

impl Desktop {
    /// Whether the XIM server `name` answers on the display.
    fn serves(&self, name: &str) -> bool {
        self.servers
            .iter()
            .flatten()
            .any(|(server, answers)| server == name && *answers)
    }

    /// The input method the desktop runs: the one whose XIM server answers on the display, the
    /// one `XMODIFIERS` names first when several do and fcitx5 before ibus otherwise; else one
    /// whose process runs on this display though its XIM server does not answer; else none.
    pub fn found(&self) -> Found {
        let of_server = |name: &str| match name {
            "fcitx" => Found::Fcitx5,
            "ibus" => Found::Ibus,
            other => Found::Other(other.to_owned()),
        };
        if let Some(named) = self.named.as_deref().filter(|n| self.serves(n)) {
            return of_server(named);
        }
        for known in ["fcitx", "ibus"] {
            if self.serves(known) {
                return of_server(known);
            }
        }
        if let Some((other, _)) = self.servers.iter().flatten().find(|(_, answers)| *answers) {
            return of_server(other);
        }
        if self.fcitx5 {
            Found::Fcitx5
        } else if self.ibus.is_some() {
            Found::Ibus
        } else if self.servers.is_none() {
            Found::Unknown
        } else {
            Found::None
        }
    }

    /// Whether `method` runs: its XIM server answers or its process runs on this display.
    pub fn runs(&self, method: Method) -> bool {
        match method {
            Method::Fcitx5 => self.fcitx5 || self.serves("fcitx"),
            Method::Ibus => self.ibus.is_some() || self.serves("ibus"),
            Method::None => false,
        }
    }

    /// Whether the XIM server of `method` answers: `None` when the display could not be asked.
    pub fn answers(&self, method: Method) -> Option<bool> {
        let name = method.xim_server()?;
        self.servers.as_ref()?;
        Some(self.serves(name))
    }
}

/// How long the X display may take to say which XIM servers it has.
const DISPLAY_LIMIT: Duration = Duration::from_secs(5);

/// The desktop as it is now, its XIM servers asked of `display`, the X display ya-line's programs
/// use, when one is open; `None` leaves them unknown.
pub fn look(display: Option<&crate::x11::Display>) -> Desktop {
    let servers = display.and_then(|d| d.xim_servers().ok());
    with_servers(servers)
}

/// The desktop as it is now, with a display of its own, opened and asked within a few seconds.
pub fn look_now() -> Desktop {
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let servers = crate::x11::Display::open()
            .ok()
            .and_then(|display| display.xim_servers().ok());
        let _ = answer.send(servers);
    });
    // A display that does not answer in time is left to its thread, which ends with the process.
    with_servers(answered.recv_timeout(DISPLAY_LIMIT).ok().flatten())
}

fn with_servers(servers: Option<Vec<(String, bool)>>) -> Desktop {
    let launch = crate::childenv::launch_environment();
    let variable = |name: &str| {
        launch
            .iter()
            .find(|(n, _)| n.as_os_str() == name)
            .map(|(_, v)| v.to_string_lossy().into_owned())
    };
    let named = variable("XMODIFIERS").and_then(|v| server_named(&v));
    let display = variable("DISPLAY").and_then(|d| normalised_display(&d));
    let (fcitx5, ibus) = display.map_or((false, None), |d| processes(&d));
    Desktop {
        servers,
        named,
        fcitx5,
        ibus,
    }
}

/// The XIM server an `XMODIFIERS` value names: `fcitx` for `@im=fcitx`.
fn server_named(xmodifiers: &str) -> Option<String> {
    xmodifiers
        .split('@')
        .find_map(|part| part.strip_prefix("im="))
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "none")
        .map(str::to_owned)
}

/// An X display's name without its host's `unix` and its screen: `:1` for `unix:1.0`. `None` for
/// a display on another host, which no process here can be told to be on.
fn normalised_display(display: &str) -> Option<String> {
    let (host, rest) = display.split_once(':')?;
    if !host.is_empty() && host != "unix" {
        return None;
    }
    let number = rest.split('.').next().filter(|n| !n.is_empty())?;
    Some(format!(":{number}"))
}

/// Whether the user runs fcitx5, and ibus-daemon with or without its XIM server, on the X display
/// `display` (normalised), as each process's own `DISPLAY` says: a process of another desktop of
/// the same user is no input method of this one.
fn processes(display: &str) -> (bool, Option<bool>) {
    let uid = rustix::process::getuid().as_raw();
    let mut fcitx5 = false;
    let mut ibus = None;
    let Ok(entries) = fs::read_dir("/proc") else {
        return (false, None);
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        if entry.metadata().map(|m| m.uid()).ok() != Some(uid) {
            continue;
        }
        let dir = entry.path();
        let comm = fs::read_to_string(dir.join("comm")).unwrap_or_default();
        let comm = comm.trim_end();
        if comm != "fcitx5" && comm != "ibus-daemon" {
            continue;
        }
        let environ = fs::read(dir.join("environ")).unwrap_or_default();
        let on_display = environ
            .split(|b| *b == 0)
            .filter_map(|entry| entry.strip_prefix(b"DISPLAY="))
            .filter_map(|value| std::str::from_utf8(value).ok())
            .any(|value| normalised_display(value).as_deref() == Some(display));
        if !on_display {
            continue;
        }
        if comm == "fcitx5" {
            fcitx5 = true;
        } else {
            let cmdline = fs::read(dir.join("cmdline")).unwrap_or_default();
            let xim = asks_for_xim(cmdline.split(|b| *b == 0));
            ibus = Some(ibus.unwrap_or(false) || xim);
        }
    }
    (fcitx5, ibus)
}

/// Whether ibus-daemon's arguments ask for its XIM server: `--xim`, or `x` among short options
/// put together, as in `-drx`.
fn asks_for_xim<'a>(arguments: impl Iterator<Item = &'a [u8]>) -> bool {
    arguments.skip(1).any(|argument| {
        argument == b"--xim"
            || argument
                .strip_prefix(b"-")
                .is_some_and(|flags| !flags.starts_with(b"-") && flags.contains(&b'x'))
    })
}

/// What ya-line sets Wine up for: the input method and the style, from the settings, or from the
/// desktop and ya-line's default where they say `auto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    pub method: Method,
    /// Whether the method was found on the desktop rather than named by the setting.
    pub method_detected: bool,
    /// The style Wine asks for.
    pub style: Style,
    /// Whether the style is ya-line's default rather than the setting's.
    pub style_auto: bool,
}

/// What ya-line sets Wine up for, by `config` over what `desktop` shows. Settings that cannot be
/// read are taken to say `auto`.
pub fn chosen(config: Option<&Config>, desktop: &Desktop) -> Chosen {
    let named = config.and_then(|c| Method::from_name(&c.value(METHOD_SETTING)));
    let (method, method_detected) = match named {
        Some(method) => (method, false),
        None => (desktop.found().method(), true),
    };
    let (style, style_auto) = config.map_or((DEFAULT_STYLE, true), style);
    Chosen {
        method,
        method_detected,
        style,
        style_auto,
    }
}

/// The record `ya-line input` reports: the input method the desktop runs (`found`, with the name of
/// its XIM server in `found.server` for one ya-line does not know, `unknown` when nothing could be
/// told), the one Wine is set up for
/// (`method`, and `method.auto` when the setting leaves it to ya-line), whether its XIM server
/// answers (`xim`: `yes`, `no`, `none` without one, `unknown` when the display could not be asked),
/// and the input style Wine asks for (`style`, `style.auto` when the setting leaves it to ya-line,
/// and `style.default`, the one ya-line chooses).
pub fn record(config: Option<&Config>, desktop: &Desktop) -> Record {
    let chosen = chosen(config, desktop);
    let found = desktop.found();
    let xim = match desktop.answers(chosen.method) {
        _ if chosen.method == Method::None => "none",
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    };
    let yes_no = |yes: bool| if yes { "yes" } else { "no" };
    let mut record = Record::new("input").field("found", found.name());
    if let Found::Other(server) = &found {
        record = record.field("found.server", server);
    }
    record
        .field("method", chosen.method.name())
        .field("method.auto", yes_no(chosen.method_detected))
        .field("xim", xim)
        .field("style", chosen.style.name())
        .field("style.auto", yes_no(chosen.style_auto))
        .field("style.default", DEFAULT_STYLE.name())
}

/// The variables of Wine's environment for `chosen`: the XIM server of the input method Wine is
/// set up for; `@im=none` when the setting names none, so that Wine opens no input method even
/// where the desktop's own `XMODIFIERS` names one; nothing when ya-line found none, so that Wine
/// reaches one ya-line does not know as the desktop sets it up. They go to Wine's processes only,
/// never to the Host's programs ya-line starts.
pub fn wine_variables(chosen: &Chosen) -> Vec<(&'static str, OsString)> {
    match chosen.method.xim_server() {
        Some(server) => vec![("XMODIFIERS", OsString::from(format!("@im={server}")))],
        None if !chosen.method_detected => vec![("XMODIFIERS", OsString::from("@im=none"))],
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop(
        servers: Option<&[(&str, bool)]>,
        named: Option<&str>,
        fcitx5: bool,
        ibus: Option<bool>,
    ) -> Desktop {
        Desktop {
            servers: servers.map(|s| s.iter().map(|(n, a)| ((*n).to_owned(), *a)).collect()),
            named: named.map(str::to_owned),
            fcitx5,
            ibus,
        }
    }

    #[test]
    fn the_method_is_the_one_whose_xim_server_answers_on_the_display() {
        let none: &[(&str, bool)] = &[];
        assert_eq!(desktop(Some(none), None, false, None).found(), Found::None);
        assert_eq!(
            desktop(Some(&[("fcitx", true)]), None, false, None).found(),
            Found::Fcitx5
        );
        assert_eq!(
            desktop(Some(&[("ibus", true)]), None, false, None).found(),
            Found::Ibus
        );
        // Both answer: the one XMODIFIERS names, else fcitx5.
        let both: &[(&str, bool)] = &[("ibus", true), ("fcitx", true)];
        assert_eq!(
            desktop(Some(both), None, false, None).found(),
            Found::Fcitx5
        );
        assert_eq!(
            desktop(Some(both), Some("ibus"), false, None).found(),
            Found::Ibus
        );
        // XMODIFIERS naming a server that does not answer counts for nothing.
        assert_eq!(
            desktop(Some(&[("fcitx", true)]), Some("ibus"), false, None).found(),
            Found::Fcitx5
        );
        assert_eq!(
            desktop(Some(&[("uim", true)]), Some("uim"), false, None).found(),
            Found::Other("uim".into())
        );
        assert_eq!(
            desktop(
                Some(&[("fcitx", false), ("ibus", false)]),
                None,
                false,
                None
            )
            .found(),
            Found::None,
            "a server nobody holds is no input method"
        );
    }

    #[test]
    fn a_process_on_this_display_counts_when_no_xim_server_answers() {
        let none: &[(&str, bool)] = &[];
        assert_eq!(desktop(Some(none), None, true, None).found(), Found::Fcitx5);
        assert_eq!(desktop(None, None, false, Some(false)).found(), Found::Ibus);
        // Without the display and without a process, nothing can be told.
        assert_eq!(desktop(None, None, false, None).found(), Found::Unknown);
        // A server that answers outranks a process whose server does not.
        assert_eq!(
            desktop(Some(&[("ibus", true)]), None, true, None).found(),
            Found::Ibus
        );
        assert!(desktop(Some(none), None, true, None).runs(Method::Fcitx5));
        assert!(!desktop(Some(none), None, true, None).runs(Method::Ibus));
        assert!(desktop(Some(&[("ibus", true)]), None, false, None).runs(Method::Ibus));
    }

    #[test]
    fn whether_a_server_answers_is_unknown_without_the_display() {
        let d = desktop(None, None, true, None);
        assert_eq!(d.answers(Method::Fcitx5), None);
        assert_eq!(d.answers(Method::None), None);
        let d = desktop(Some(&[("fcitx", true), ("ibus", false)]), None, false, None);
        assert_eq!(d.answers(Method::Fcitx5), Some(true));
        assert_eq!(d.answers(Method::Ibus), Some(false));
    }

    #[test]
    fn xmodifiers_and_display_names_are_read_as_xlib_reads_them() {
        assert_eq!(server_named("@im=fcitx").as_deref(), Some("fcitx"));
        assert_eq!(server_named("@other=x@im=ibus").as_deref(), Some("ibus"));
        assert_eq!(server_named("@im=none"), None);
        assert_eq!(server_named(""), None);
        assert_eq!(normalised_display(":1").as_deref(), Some(":1"));
        assert_eq!(normalised_display(":1.0").as_deref(), Some(":1"));
        assert_eq!(normalised_display("unix:12.1").as_deref(), Some(":12"));
        assert_eq!(normalised_display("otherhost:0"), None);
        assert_eq!(normalised_display("nonsense"), None);
    }

    #[test]
    fn ibus_daemon_asks_for_its_xim_server_with_xim_or_x_among_short_options() {
        let asks = |args: &[&str]| asks_for_xim(args.iter().map(|a| a.as_bytes()));
        assert!(asks(&["ibus-daemon", "--xim"]));
        assert!(asks(&["ibus-daemon", "-drx"]));
        assert!(asks(&["/usr/bin/ibus-daemon", "-d", "-x"]));
        assert!(!asks(&["ibus-daemon", "-dr"]));
        assert!(!asks(&[
            "ibus-daemon",
            "--replace",
            "--panel=/usr/libexec/x"
        ]));
        assert!(
            !asks(&["ibus-daemon-x"]),
            "the program's own name is no argument"
        );
    }

    #[test]
    fn wine_is_told_the_method_found_or_named_and_none_only_when_named() {
        let chosen = |method, method_detected| Chosen {
            method,
            method_detected,
            style: DEFAULT_STYLE,
            style_auto: true,
        };
        assert_eq!(
            wine_variables(&chosen(Method::Fcitx5, true)),
            vec![("XMODIFIERS", OsString::from("@im=fcitx"))]
        );
        assert_eq!(
            wine_variables(&chosen(Method::Ibus, false)),
            vec![("XMODIFIERS", OsString::from("@im=ibus"))]
        );
        assert_eq!(
            wine_variables(&chosen(Method::None, false)),
            vec![("XMODIFIERS", OsString::from("@im=none"))]
        );
        assert!(wine_variables(&chosen(Method::None, true)).is_empty());
    }

    #[test]
    fn styles_have_the_values_wine_reads_and_auto_is_over_the_spot() {
        assert_eq!(Style::OverTheSpot.registry_value(), "overthespot");
        assert_eq!(Style::Root.registry_value(), "root");
        for name in &STYLE_CHOICES[1..] {
            assert_eq!(Style::from_name(name).map(Style::name), Some(*name));
        }
        for name in &METHOD_CHOICES[1..] {
            assert_eq!(Method::from_name(name).map(Method::name), Some(*name));
        }
        let unread = chosen(None, &Desktop::default());
        assert_eq!(unread.style, Style::OverTheSpot);
        assert!(unread.style_auto && unread.method_detected);
        assert_eq!(unread.method, Method::None);
        assert_eq!(Desktop::default().found(), Found::Unknown);
    }

    #[test]
    fn the_style_the_settings_name_is_the_one_asked_for() {
        let dir = tempfile::tempdir().expect("a directory");
        let paths = crate::paths::Paths::under(dir.path());
        let config = Config::load(&paths).expect("the configuration");
        assert_eq!(style(&config), (DEFAULT_STYLE, true));
        Config::edit(&paths, STYLE_SETTING, "root").expect("set");
        let config = Config::load(&paths).expect("the configuration");
        assert_eq!(style(&config), (Style::Root, false));
        Config::edit(&paths, STYLE_SETTING, "over-the-spot").expect("set");
        let config = Config::load(&paths).expect("the configuration");
        assert_eq!(style(&config), (Style::OverTheSpot, false));
    }

    #[test]
    fn the_record_says_what_runs_and_what_wine_is_set_up_for() {
        let d = desktop(Some(&[("uim", true)]), Some("uim"), false, None);
        let r = record(None, &d);
        assert_eq!(r.get("found"), Some("other"));
        assert_eq!(r.get("found.server"), Some("uim"));
        assert_eq!(r.get("method"), Some("none"));
        assert_eq!(r.get("xim"), Some("none"));
        let d = desktop(None, None, true, None);
        let r = record(None, &d);
        assert_eq!(r.get("found"), Some("fcitx5"));
        assert_eq!(r.get("xim"), Some("unknown"));
        assert_eq!(r.get("style"), Some("over-the-spot"));
        assert_eq!(r.get("style.default"), Some("over-the-spot"));
    }
}
