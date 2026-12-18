//! The Environment's locale (ticket 38): the language and the regional conventions the application
//! runs in, chosen apart from the Host's. Wine gives each of its processes a Windows locale from
//! the C library's locale of the process, which the C library takes from `LANG`, `LC_ALL` and
//! `LC_*`: the user's locale and the language of the user interface from `LC_MESSAGES`, the
//! system's locale, and with it the code pages of programs that are not Unicode, from `LC_CTYPE`
//! (Wine's `dlls/ntdll/unix/env.c`). A process whose user locale is not the one the Prefix's
//! registry names writes its own conventions there (`HKCU\Control Panel\International`, Wine's
//! `dlls/kernelbase/locale.c`), and the others read them from there: so every Wine process of a
//! Prefix runs in the same locale.
//!
//! `environment.<name>.locale` holds `system`, which leaves Wine's processes the locale ya-line was
//! launched in, or a locale name such as `ja_JP.UTF-8`, which they get in `LANG` and `LC_ALL`, with
//! no other `LC_*` variable and no `LANGUAGE`, so that nothing of the Host's overrides it. The C
//! library must have the locale: one the Host lacks is compiled once with `localedef` into
//! ya-line's data directory ([`compiled_dir`]) and found through `LOCPATH`. With `LOCPATH` set, the
//! C library reads no locale archive: Wine's processes then have that locale, the built-in ones and
//! the locales installed as directories only, which `LC_ALL` makes no matter. Where the Host can
//! give the locale neither way, the application runs in the launch environment's, and Doctor says
//! why (`environment/locale`, `docs/session.md`).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read as _, Seek as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

use crate::doctor::distro::Package;
use crate::paths::Paths;

/// The setting that names an Environment's locale; `*` is the Environment's name.
pub const SETTING: &str = "environment.*.locale";

/// The setting's value that leaves Wine's processes the locale ya-line was launched in.
pub const SYSTEM: &str = "system";

/// The key of the locale setting for one Environment.
pub fn key(name: &str) -> String {
    SETTING.replace('*', name)
}

/// The codeset of every locale the setting takes. Wine hands the Host file names and text in the
/// codeset of its process's locale, which then holds every character; the Windows code pages follow
/// the locale's language and territory alone.
pub const CODESET: &str = "UTF-8";

/// The packages that give `localedef` its sources: the locales' and the UTF-8 character map.
pub const LOCALE_SOURCES: Package = Package {
    debian: "locales",
    fedora: "glibc-locale-source",
    arch: "glibc",
    suse: "glibc-i18ndata",
};

/// The packages that give `localedef` itself.
pub const LOCALEDEF: Package = Package {
    debian: "libc-bin",
    fedora: "glibc-common",
    arch: "glibc",
    suse: "glibc-locale-base",
};

/// The C library's own directory of locale sources and character maps, which `localedef` reads
/// after those `I18NPATH` names.
const I18N: &str = "/usr/share/i18n";

/// The lock a compile holds in [`compiled_dir`], so that two never write one locale at once.
const LOCK: &str = ".lock";

/// How long `locale` may take to say whether the C library loads a locale.
const PROBE_TIME: Duration = Duration::from_secs(10);

/// How long `localedef` may take to compile a locale: a second or two for most.
const COMPILE_TIME: Duration = Duration::from_secs(120);

/// A locale name the setting takes, in parts: `language[_TERRITORY].UTF-8[@modifier]`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Name {
    /// Two or three letters, in lower case.
    language: String,
    /// Two letters in upper case, or three digits.
    territory: Option<String>,
    /// Letters and digits, in lower case: `latin` in `sr_RS.UTF-8@latin`.
    modifier: Option<String>,
}

impl Name {
    /// Reads a locale name as the C library writes one, each part in either case, the codeset any
    /// spelling of UTF-8 or none; `Err` says why it is none the setting takes.
    fn parse(raw: &str) -> Result<Self, String> {
        let invalid = || format!("takes system or a locale such as ja_JP.UTF-8, not {raw:?}");
        let (rest, modifier) = match raw.split_once('@') {
            Some((rest, modifier)) => (rest, Some(modifier)),
            None => (raw, None),
        };
        let (rest, codeset) = match rest.split_once('.') {
            Some((rest, codeset)) => (rest, Some(codeset)),
            None => (rest, None),
        };
        let (language, territory) = match rest.split_once('_') {
            Some((language, territory)) => (language, Some(territory)),
            None => (rest, None),
        };
        let letters = |text: &str, least: usize, most: usize| {
            (least..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphabetic())
        };
        if !letters(language, 2, 3) {
            return Err(invalid());
        }
        let territory = match territory {
            None => None,
            Some(territory) if letters(territory, 2, 2) => Some(territory.to_ascii_uppercase()),
            Some(region) if region.len() == 3 && region.bytes().all(|b| b.is_ascii_digit()) => {
                Some(region.to_owned())
            }
            Some(_) => return Err(invalid()),
        };
        let modifier = match modifier {
            None => None,
            Some(modifier)
                if (1..=16).contains(&modifier.len())
                    && modifier.bytes().all(|b| b.is_ascii_alphanumeric()) =>
            {
                Some(modifier.to_ascii_lowercase())
            }
            Some(_) => return Err(invalid()),
        };
        if let Some(codeset) = codeset {
            let word = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
            if codeset.is_empty() || !codeset.bytes().all(word) {
                return Err(invalid());
            }
            let plain: String = codeset.chars().filter(|c| *c != '-').collect();
            if !plain.eq_ignore_ascii_case("utf8") {
                return Err(format!(
                    "takes UTF-8 locales only, such as ja_JP.UTF-8, not {raw:?}"
                ));
            }
        }
        Ok(Self {
            language: language.to_ascii_lowercase(),
            territory,
            modifier,
        })
    }

    /// The name of the locale's source, which `localedef` compiles: `ja_JP`, `sr_RS@latin`.
    fn source(&self) -> String {
        let mut source = self.language.clone();
        if let Some(territory) = &self.territory {
            source.push('_');
            source.push_str(territory);
        }
        if let Some(modifier) = &self.modifier {
            source.push('@');
            source.push_str(modifier);
        }
        source
    }

    /// The name in the setting's form, which Wine's processes get: `ja_JP.UTF-8`,
    /// `sr_RS.UTF-8@latin`. ya-line compiles a locale under this name too: the C library finds a
    /// compiled one by the name exactly.
    fn canonical(&self) -> String {
        let mut name = self.language.clone();
        if let Some(territory) = &self.territory {
            name.push('_');
            name.push_str(territory);
        }
        name.push('.');
        name.push_str(CODESET);
        if let Some(modifier) = &self.modifier {
            name.push('@');
            name.push_str(modifier);
        }
        name
    }
}

/// The setting's text for `raw`, or why it takes none: `system`, or a locale name as the C library
/// writes one, `language[_TERRITORY][.UTF-8][@modifier]`, the language two or three letters, the
/// territory two letters or three digits, the modifier letters and digits. Each part comes in the
/// C library's case (`ja_JP`), and the codeset, which must be UTF-8 however it is spelled, as
/// `UTF-8`, added where it is missing.
pub fn canonical(raw: &str) -> Result<String, String> {
    if raw == SYSTEM {
        return Ok(SYSTEM.to_owned());
    }
    Name::parse(raw).map(|name| name.canonical())
}

/// Where ya-line keeps the locales it compiled: `<data>/locales`, one directory each, named as the
/// setting names the locale. Wipe takes it with the rest of the data directory.
pub fn compiled_dir(paths: &Paths) -> PathBuf {
    paths.data.join("locales")
}

/// The locale every Wine process of a Prefix runs in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Locale {
    /// The one ya-line was launched in: Wine's processes keep the launch environment's variables.
    #[default]
    Launch,
    /// This locale, in `LANG` and `LC_ALL`, with `LOCPATH` as `locpath` says when it says one;
    /// otherwise the launch environment's, if any.
    Named {
        /// The locale's name, as the setting writes it.
        name: String,
        /// The `LOCPATH` Wine's processes get.
        locpath: Option<OsString>,
    },
}

impl Locale {
    /// Its name in records: the locale's, or `launch`.
    pub fn name(&self) -> &str {
        match self {
            Locale::Launch => "launch",
            Locale::Named { name, .. } => name,
        }
    }
}

/// Where the locale Wine's processes run in came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The setting says system: the launch environment's.
    Launch,
    /// The Host's C library has it, as the launch environment finds it.
    Host,
    /// ya-line had compiled it into its data directory before.
    Data,
    /// ya-line compiled it into its data directory now.
    Compiled,
    /// The running Session's processes have it: a Supervisor that adopts a Session keeps it.
    Session,
}

impl Source {
    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Source::Launch => "launch",
            Source::Host => "host",
            Source::Data => "data",
            Source::Compiled => "compiled",
            Source::Session => "session",
        }
    }
}

/// Why the Host cannot give Wine's processes a locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lack {
    /// The Host lacks it, and `localedef` is not on the launch environment's search path.
    Localedef,
    /// The Host lacks it and has no source of this name for `localedef`.
    Source(String),
    /// The Host lacks it and has no UTF-8 character map for `localedef`.
    Charmap,
    /// `localedef` gave no locale the C library loads: what it said, or what went wrong.
    Compile(String),
    /// ya-line's directory of compiled locales could not be written.
    Unwritable(String),
}

impl Lack {
    /// What is wrong, in words that name no path.
    pub fn reason(&self) -> String {
        let cannot = "the Host lacks it, and ya-line cannot compile it";
        match self {
            Lack::Localedef => format!("{cannot}: localedef is not installed"),
            Lack::Source(source) => format!("{cannot}: the Host has no locale source {source}"),
            Lack::Charmap => format!("{cannot}: the Host has no UTF-8 character map"),
            Lack::Compile(said) => format!("{cannot}: {said}"),
            Lack::Unwritable(why) => {
                format!("{cannot}: ya-line's folder of compiled locales cannot be written: {why}")
            }
        }
    }

    /// The packages that put it right, when installing something does.
    pub fn packages(&self) -> Vec<Package> {
        match self {
            Lack::Localedef => vec![LOCALEDEF],
            Lack::Source(_) | Lack::Charmap => vec![LOCALE_SOURCES],
            Lack::Compile(_) | Lack::Unwritable(_) => Vec::new(),
        }
    }
}

/// What programs of the Host find of the locales, run with the launch environment.
#[derive(Debug)]
struct Host<'a> {
    /// The launch environment (`childenv::launch_environment`).
    launch: &'a [(OsString, OsString)],
    /// The directories of locale sources and character maps, in `localedef`'s order: those
    /// `I18NPATH` names, then the C library's own.
    i18n: Vec<PathBuf>,
}

impl<'a> Host<'a> {
    fn new(launch: &'a [(OsString, OsString)]) -> Self {
        let mut i18n: Vec<PathBuf> = value_of(launch, "I18NPATH")
            .map(|list| std::env::split_paths(list).collect())
            .unwrap_or_default();
        i18n.retain(|dir| dir.is_absolute());
        i18n.push(PathBuf::from(I18N));
        Self { launch, i18n }
    }

    /// The launch environment's `LOCPATH`, when it names one.
    fn locpath(&self) -> Option<&OsStr> {
        value_of(self.launch, "LOCPATH").filter(|v| !v.is_empty())
    }

    /// `LOCPATH` with ya-line's directory of compiled locales first, then the launch
    /// environment's.
    fn locpath_with(&self, dir: &Path) -> OsString {
        let mut value = dir.as_os_str().to_owned();
        if let Some(theirs) = self.locpath() {
            value.push(":");
            value.push(theirs);
        }
        value
    }

    /// Whether the C library loads `name` for a program of the launch environment with `LC_ALL`
    /// naming it and `LOCPATH` as `locpath` says, the launch environment's without: `locale
    /// charmap` answers with the locale's codeset then, and with the C locale's otherwise. `None`
    /// when `locale` does not run.
    fn loads(&self, name: &str, locpath: Option<&OsStr>) -> Option<bool> {
        let locale = crate::handoff::program_of(OsStr::new("locale"), self.launch)?;
        let mut command =
            crate::childenv::command_in(&locale, self.launch, [("LC_ALL", OsStr::new(name))]);
        command.arg("charmap");
        if let Some(locpath) = locpath {
            command.env("LOCPATH", locpath);
        }
        let ran = run_within(command, PROBE_TIME).ok()?;
        Some(ran.stdout.trim() == CODESET)
    }

    /// The source of `name`'s locale, when the Host has one.
    fn source_of(&self, name: &Name) -> Option<PathBuf> {
        let source = name.source();
        self.i18n
            .iter()
            .map(|dir| dir.join("locales").join(&source))
            .find(|file| file.is_file())
    }

    /// Whether the Host has locale sources at all: then a name without one is no locale.
    fn has_sources(&self) -> bool {
        self.i18n.iter().any(|dir| {
            fs::read_dir(dir.join("locales"))
                .is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| e.path().is_file())))
        })
    }

    /// Whether the Host has the UTF-8 character map, compressed or not, as `localedef` reads it.
    fn has_charmap(&self) -> bool {
        self.i18n.iter().any(|dir| {
            ["UTF-8", "UTF-8.gz", "UTF-8.bz2"]
                .iter()
                .any(|file| dir.join("charmaps").join(file).is_file())
        })
    }

    /// `localedef`, as the launch environment's search path finds it.
    fn localedef(&self) -> Option<PathBuf> {
        crate::handoff::program_of(OsStr::new("localedef"), self.launch)
    }
}

/// The value of `name` in the environment `launch`.
fn value_of<'a>(launch: &'a [(OsString, OsString)], name: &str) -> Option<&'a OsStr> {
    launch
        .iter()
        .find(|(n, _)| n.as_os_str() == name)
        .map(|(_, value)| value.as_os_str())
}

/// Whether the C library is known to lack `raw`, a locale name the setting takes: the Host has
/// locale sources, and neither has one of this name nor gives the locale already, nor has ya-line
/// compiled it. `None` when the Host cannot tell, as one without locale sources cannot. `config
/// set` refuses a name the Host knows to be no locale.
pub fn unknown_to_host(paths: &Paths, raw: &str) -> Option<bool> {
    let name = Name::parse(raw).ok()?;
    let launch = crate::childenv::launch_environment();
    unknown_on(&Host::new(&launch), &compiled_dir(paths), &name)
}

fn unknown_on(host: &Host<'_>, dir: &Path, name: &Name) -> Option<bool> {
    let canonical = name.canonical();
    if host.source_of(name).is_some()
        || dir.join(&canonical).join("LC_CTYPE").is_file()
        || host.loads(&canonical, host.locpath()) == Some(true)
    {
        return Some(false);
    }
    host.has_sources().then_some(true)
}

/// Makes the locale `value`, the setting's value, available to Wine's processes, and says where
/// it came from: the launch environment's for `system`; else the Host's, when its C library loads
/// it as the launch environment finds it; else the one ya-line compiled into its data directory
/// before, when the C library loads that; else compiled into it now, once, with `localedef`.
/// `Err` says why the Host can give it neither way.
pub fn provide(paths: &Paths, value: &str) -> Result<(Locale, Source), Lack> {
    let Ok(name) = Name::parse(value) else {
        return Ok((Locale::Launch, Source::Launch));
    };
    let launch = crate::childenv::launch_environment();
    provide_on(&Host::new(&launch), &compiled_dir(paths), &name)
}

fn provide_on(host: &Host<'_>, dir: &Path, name: &Name) -> Result<(Locale, Source), Lack> {
    let canonical = name.canonical();
    if host.loads(&canonical, host.locpath()) == Some(true) {
        let locale = Locale::Named {
            name: canonical,
            locpath: None,
        };
        return Ok((locale, Source::Host));
    }
    let locpath = host.locpath_with(dir);
    let compiled = Locale::Named {
        name: canonical.clone(),
        locpath: Some(locpath.clone()),
    };
    // Without `locale` to ask, the files tell.
    if dir.join(&canonical).join("LC_CTYPE").is_file()
        && host.loads(&canonical, Some(&locpath)) != Some(false)
    {
        return Ok((compiled, Source::Data));
    }
    if compile(host, dir, name)? {
        Ok((compiled, Source::Compiled))
    } else {
        Ok((compiled, Source::Data))
    }
}

/// Compiles `name`'s locale into `dir` with `localedef`, unless another process did while this
/// one waited for the lock: says whether this one did. It is compiled beside its place and moved
/// there whole, so a compile cut short leaves nothing the C library would load; what one left is
/// removed by the next. One there that the C library does not load, as one of an older C library,
/// is replaced.
fn compile(host: &Host<'_>, dir: &Path, name: &Name) -> Result<bool, Lack> {
    let localedef = host.localedef().ok_or(Lack::Localedef)?;
    if host.source_of(name).is_none() {
        return Err(Lack::Source(name.source()));
    }
    if !host.has_charmap() {
        return Err(Lack::Charmap);
    }
    let unwritable = |e: std::io::Error| Lack::Unwritable(e.kind().to_string());
    fs::create_dir_all(dir).map_err(unwritable)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join(LOCK))
        .map_err(unwritable)?;
    lock.lock().map_err(unwritable)?;
    let canonical = name.canonical();
    let target = dir.join(&canonical);
    let locpath = host.locpath_with(dir);
    if target.join("LC_CTYPE").is_file() && host.loads(&canonical, Some(&locpath)) != Some(false) {
        return Ok(false);
    }
    // No other compile runs while the lock is held: whatever one left is no one's.
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            let left =
                entry.file_name().to_string_lossy().starts_with('.') && entry.file_name() != LOCK;
            if left {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    let partial = dir.join(format!(".{canonical}.{}", std::process::id()));
    let mut command = crate::childenv::command_in(&localedef, host.launch, no_variables());
    command
        .args(["-i", &name.source(), "-f", CODESET])
        .arg(&partial);
    let ran = run_within(command, COMPILE_TIME)
        .map_err(|why| Lack::Compile(format!("localedef {why}")))?;
    // 0: compiled; 1: compiled, with warnings; anything else: not compiled.
    let built = matches!(ran.status.code(), Some(0 | 1)) && partial.join("LC_CTYPE").is_file();
    if !built {
        let _ = fs::remove_dir_all(&partial);
        let said = ran
            .stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .map_or_else(|| ran.status.to_string(), |line| line.trim().to_owned());
        return Err(Lack::Compile(said));
    }
    if fs::symlink_metadata(&target).is_ok() {
        fs::remove_dir_all(&target)
            .or_else(|_| fs::remove_file(&target))
            .map_err(unwritable)?;
    }
    fs::rename(&partial, &target).map_err(unwritable)?;
    if host.loads(&canonical, Some(&locpath)) == Some(false) {
        return Err(Lack::Compile(
            "the C library does not load the locale localedef made".into(),
        ));
    }
    Ok(true)
}

/// No variables beyond the launch environment's.
fn no_variables() -> [(&'static str, &'static OsStr); 0] {
    []
}

/// What a program of the Host printed, and how it ended.
#[derive(Debug)]
struct Ran {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

/// The most of a program's output that is read.
const OUTPUT_LIMIT: u64 = 64 * 1024;

/// Runs `command` with its output in anonymous files and waits for it at most `limit`: one that
/// runs on is killed. `Err` says why it gave nothing, in words that follow the program's name.
fn run_within(mut command: Command, limit: Duration) -> Result<Ran, String> {
    let file = |what: &str| -> Result<fs::File, String> {
        rustix::fs::memfd_create(what, rustix::fs::MemfdFlags::CLOEXEC)
            .map(fs::File::from)
            .map_err(|e| format!("had no file for its output: {}", e.kind()))
    };
    let (mut out, mut err) = (file("ya-line-locale-out")?, file("ya-line-locale-err")?);
    let clone = |file: &fs::File| {
        file.try_clone()
            .map_err(|e| format!("had no file for its output: {}", e.kind()))
    };
    command.stdout(clone(&out)?).stderr(clone(&err)?);
    let mut child = crate::control::spawn_written(&mut command)
        .map_err(|e| format!("did not start: {}", e.kind()))?;
    // The handles the command kept go with it: the child has its own.
    drop(command);
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("did not finish within {} seconds", limit.as_secs()));
            }
        }
    };
    let read = |file: &mut fs::File| {
        let mut text = String::new();
        if file.rewind().is_ok() {
            let _ = file.take(OUTPUT_LIMIT).read_to_string(&mut text);
        }
        text
    };
    Ok(Ran {
        status,
        stdout: read(&mut out),
        stderr: read(&mut err),
    })
}

/// The locale the running Session of `prefix` runs in, as its processes have it: a Supervisor that
/// adopts the Session, and a stop without one, start its Wine processes in it, whatever the
/// setting says now, which reaches the application only once it starts again. `LC_ALL` names it;
/// without, the Session runs in its launch environment's. `None` when no process of the Session
/// can be read.
pub fn of_session(prefix: &Path) -> Option<Locale> {
    use std::os::unix::ffi::OsStringExt as _;
    crate::procs::members(prefix).iter().find_map(|member| {
        let mut values = crate::procs::environ_values(member.pid, &["LC_ALL", "LOCPATH"])?;
        let locpath = values.pop().flatten().map(OsString::from_vec);
        let name = values
            .pop()
            .flatten()
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(&name).into_owned());
        Some(name.map_or(Locale::Launch, |name| Locale::Named { name, locpath }))
    })
}

/// What Doctor finds of the locale `value`, the setting's value, without changing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// `system`: the launch environment's, which the C library's variables there name.
    System(String),
    /// The Host's C library has it.
    Host,
    /// ya-line compiled it into its data directory, and the C library loads it.
    Data,
    /// The Host lacks it, and ya-line compiles it as the application starts next.
    Compilable,
    /// The Host can give it neither way.
    Lacking(Lack),
}

/// What Doctor finds of the locale `value`, the setting's value, without changing anything.
pub fn look(paths: &Paths, value: &str) -> Found {
    let launch = crate::childenv::launch_environment();
    let Ok(name) = Name::parse(value) else {
        return Found::System(launch_locale(&launch));
    };
    look_on(&Host::new(&launch), &compiled_dir(paths), &name)
}

fn look_on(host: &Host<'_>, dir: &Path, name: &Name) -> Found {
    let canonical = name.canonical();
    if host.loads(&canonical, host.locpath()) == Some(true) {
        return Found::Host;
    }
    if dir.join(&canonical).join("LC_CTYPE").is_file()
        && host.loads(&canonical, Some(&host.locpath_with(dir))) != Some(false)
    {
        return Found::Data;
    }
    if host.localedef().is_none() {
        Found::Lacking(Lack::Localedef)
    } else if host.source_of(name).is_none() {
        Found::Lacking(Lack::Source(name.source()))
    } else if !host.has_charmap() {
        Found::Lacking(Lack::Charmap)
    } else {
        Found::Compilable
    }
}

/// The locale a program of the launch environment `launch` runs in, as the C library takes it
/// for its messages: `LC_ALL`, else `LC_MESSAGES`, else `LANG`, else `C`.
fn launch_locale(launch: &[(OsString, OsString)]) -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| value_of(launch, name).filter(|v| !v.is_empty()))
        .map_or_else(|| "C".to_owned(), |v| v.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn a_locale_name_is_taken_in_the_c_librarys_form_and_utf_8_alone() {
        for (raw, expected) in [
            ("system", "system"),
            ("ja_JP.UTF-8", "ja_JP.UTF-8"),
            ("ja_JP.utf8", "ja_JP.UTF-8"),
            ("ja_jp.Utf-8", "ja_JP.UTF-8"),
            ("zh_TW", "zh_TW.UTF-8"),
            ("en_US.UTF8", "en_US.UTF-8"),
            ("sr_RS.UTF-8@Latin", "sr_RS.UTF-8@latin"),
            ("sr_RS@latin", "sr_RS.UTF-8@latin"),
            ("fil_PH.UTF-8", "fil_PH.UTF-8"),
            ("eo.UTF-8", "eo.UTF-8"),
            ("es_419.UTF-8", "es_419.UTF-8"),
        ] {
            assert_eq!(canonical(raw).as_deref(), Ok(expected), "{raw}");
        }
        for raw in [
            "",
            "klingon",
            "System",
            "C",
            "C.UTF-8",
            "POSIX",
            "j_JP.UTF-8",
            "japn_JP.UTF-8",
            "ja_JPN.UTF-8",
            "ja_J1.UTF-8",
            "ja_JP.UTF-8@",
            "ja_JP.UTF-8@lat-in",
            "sr_RS@latin.UTF-8",
            "ja JP.UTF-8",
            "ja_JP.UTF-8\n",
            "../ja_JP.UTF-8",
            "ja_JP.",
        ] {
            let why = canonical(raw).expect_err(raw);
            assert!(why.starts_with("takes system or a locale"), "{raw}: {why}");
        }
        for raw in [
            "ja_JP.eucJP",
            "zh_TW.Big5",
            "en_US.ISO-8859-1",
            "ja_JP.UTF-16",
        ] {
            let why = canonical(raw).expect_err(raw);
            assert!(why.starts_with("takes UTF-8 locales only"), "{raw}: {why}");
        }
        // What `localedef` compiles, and the name it compiles it under.
        let name = Name::parse("sr_RS.UTF-8@latin").unwrap();
        assert_eq!(name.source(), "sr_RS@latin");
        assert_eq!(Name::parse("ja_JP.UTF-8").unwrap().source(), "ja_JP");
    }

    /// A Host of the test's own: a search path with a `locale` that answers as the C library would
    /// for the names `INSTALLED` lists, or one compiled into a directory of `LOCPATH`, which hides
    /// those, and a `localedef` that compiles any source by writing `LC_CTYPE`, noting each compile
    /// in `compiled`; sources for `ja_JP` and `zh_TW` and the UTF-8 character map.
    struct Fake {
        dir: tempfile::TempDir,
    }

    const FAKE_LOCALE: &str = r#"#!/bin/sh
[ "$1" = charmap ] || exit 2
IFS=:
for dir in $LOCPATH; do
    [ -f "$dir/$LC_ALL/LC_CTYPE" ] && { echo UTF-8; exit 0; }
done
if [ -z "$LOCPATH" ]; then
    for name in $INSTALLED; do
        [ "$name" = "$LC_ALL" ] && { echo UTF-8; exit 0; }
    done
fi
echo "locale: Cannot set LC_ALL to default locale: No such file or directory" >&2
echo ANSI_X3.4-1968
"#;

    const FAKE_LOCALEDEF: &str = r#"#!/bin/sh
echo "$2" >> "$COMPILED"
[ -n "$FAIL" ] && { echo "localedef: $FAIL" >&2; exit 4; }
mkdir -p "$5" && : > "$5/LC_CTYPE"
exit 1
"#;

    impl Fake {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            fs::create_dir_all(&bin).unwrap();
            for (name, script) in [("locale", FAKE_LOCALE), ("localedef", FAKE_LOCALEDEF)] {
                fs::write(bin.join(name), script).unwrap();
                fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
            }
            let i18n = dir.path().join("i18n");
            fs::create_dir_all(i18n.join("locales")).unwrap();
            fs::create_dir_all(i18n.join("charmaps")).unwrap();
            for source in ["ja_JP", "zh_TW"] {
                fs::write(i18n.join("locales").join(source), "LC_CTYPE\n").unwrap();
            }
            fs::write(i18n.join("charmaps/UTF-8.gz"), "").unwrap();
            Self { dir }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        /// The launch environment: the fake programs first on the search path, the Host's after.
        fn launch(&self, extra: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
            let mut launch = vec![
                (
                    OsString::from("PATH"),
                    OsString::from(format!("{}:/usr/bin:/bin", self.path("bin").display())),
                ),
                ("COMPILED".into(), self.path("compiled").into_os_string()),
            ];
            launch.extend(
                extra
                    .iter()
                    .map(|(n, v)| (OsString::from(n), OsString::from(v))),
            );
            launch
        }

        fn host<'a>(&self, launch: &'a [(OsString, OsString)]) -> Host<'a> {
            Host {
                launch,
                i18n: vec![self.path("i18n")],
            }
        }

        /// The sources `localedef` was asked to compile, in order.
        fn compiled(&self) -> Vec<String> {
            fs::read_to_string(self.path("compiled"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }

    fn name(raw: &str) -> Name {
        Name::parse(raw).unwrap()
    }

    #[test]
    fn a_locale_the_host_has_is_taken_as_it_is_and_one_it_lacks_is_compiled_once() {
        let fake = Fake::new();
        let launch = fake.launch(&[("INSTALLED", "en_US.UTF-8")]);
        let host = fake.host(&launch);
        let dir = fake.path("data/locales");
        // The Host's own: nothing compiled, no LOCPATH of ya-line's.
        assert_eq!(
            provide_on(&host, &dir, &name("en_US.UTF-8")),
            Ok((
                Locale::Named {
                    name: "en_US.UTF-8".into(),
                    locpath: None
                },
                Source::Host
            ))
        );
        // One the Host lacks: compiled under the setting's name, found through LOCPATH.
        let compiled = Locale::Named {
            name: "ja_JP.UTF-8".into(),
            locpath: Some(dir.clone().into_os_string()),
        };
        assert_eq!(
            provide_on(&host, &dir, &name("ja_JP.UTF-8")),
            Ok((compiled.clone(), Source::Compiled))
        );
        assert!(dir.join("ja_JP.UTF-8/LC_CTYPE").is_file());
        // Once: the next start finds it in the data directory.
        assert_eq!(
            provide_on(&host, &dir, &name("ja_JP.UTF-8")),
            Ok((compiled, Source::Data))
        );
        assert_eq!(fake.compiled(), ["ja_JP"]);
        // Nothing but the locale and the lock is left in the directory.
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, [".lock", "ja_JP.UTF-8"]);
    }

    #[test]
    fn the_launch_environments_locpath_stays_after_ya_lines_and_a_locale_found_there_is_the_hosts()
    {
        let fake = Fake::new();
        let theirs = fake.path("theirs");
        fs::create_dir_all(theirs.join("ja_JP.UTF-8")).unwrap();
        fs::write(theirs.join("ja_JP.UTF-8/LC_CTYPE"), "").unwrap();
        let launch = fake.launch(&[("LOCPATH", theirs.to_str().unwrap())]);
        let host = fake.host(&launch);
        let dir = fake.path("data/locales");
        // Found through the launch environment's LOCPATH, which Wine's processes keep.
        assert_eq!(
            provide_on(&host, &dir, &name("ja_JP.UTF-8")),
            Ok((
                Locale::Named {
                    name: "ja_JP.UTF-8".into(),
                    locpath: None
                },
                Source::Host
            ))
        );
        // One compiled goes first, the launch environment's after it.
        let (locale, source) = provide_on(&host, &dir, &name("zh_TW.UTF-8")).unwrap();
        assert_eq!(source, Source::Compiled);
        let expected = format!("{}:{}", dir.display(), theirs.display());
        assert_eq!(
            locale,
            Locale::Named {
                name: "zh_TW.UTF-8".into(),
                locpath: Some(expected.into())
            }
        );
    }

    #[test]
    fn a_compiled_locale_the_c_library_does_not_load_is_compiled_again_and_a_cut_one_goes() {
        let fake = Fake::new();
        let launch = fake.launch(&[]);
        let host = fake.host(&launch);
        let dir = fake.path("data/locales");
        // A directory without the locale's files, and what a compile cut short left.
        fs::create_dir_all(dir.join("ja_JP.UTF-8")).unwrap();
        fs::create_dir_all(dir.join(".ja_JP.UTF-8.4242")).unwrap();
        let (_, source) = provide_on(&host, &dir, &name("ja_JP.UTF-8")).unwrap();
        assert_eq!(source, Source::Compiled);
        assert!(dir.join("ja_JP.UTF-8/LC_CTYPE").is_file());
        assert!(!dir.join(".ja_JP.UTF-8.4242").exists());
    }

    #[test]
    fn what_the_host_lacks_to_compile_a_locale_is_named_with_the_packages_that_give_it() {
        let fake = Fake::new();
        let dir = fake.path("data/locales");
        // No localedef on the search path: only the fake `locale` is there.
        let bin = fake.path("only-locale");
        fs::create_dir_all(&bin).unwrap();
        fs::copy(fake.path("bin/locale"), bin.join("locale")).unwrap();
        let launch = vec![(OsString::from("PATH"), bin.into_os_string())];
        let host = fake.host(&launch);
        assert_eq!(
            provide_on(&host, &dir, &name("ja_JP.UTF-8")),
            Err(Lack::Localedef)
        );
        assert_eq!(
            look_on(&host, &dir, &name("ja_JP.UTF-8")),
            Found::Lacking(Lack::Localedef)
        );
        assert_eq!(Lack::Localedef.packages(), [LOCALEDEF]);
        // No source of that name, then no character map.
        let launch = fake.launch(&[]);
        let host = fake.host(&launch);
        assert_eq!(
            provide_on(&host, &dir, &name("ko_KR.UTF-8")),
            Err(Lack::Source("ko_KR".into()))
        );
        fs::remove_file(fake.path("i18n/charmaps/UTF-8.gz")).unwrap();
        assert_eq!(
            provide_on(&host, &dir, &name("ja_JP.UTF-8")),
            Err(Lack::Charmap)
        );
        assert_eq!(
            look_on(&host, &dir, &name("ja_JP.UTF-8")),
            Found::Lacking(Lack::Charmap)
        );
        for lack in [Lack::Source("ko_KR".into()), Lack::Charmap] {
            assert_eq!(lack.packages(), [LOCALE_SOURCES]);
        }
        assert!(fake.compiled().is_empty());
        // localedef that fails: what it said, and nothing left behind.
        fs::write(fake.path("i18n/charmaps/UTF-8"), "").unwrap();
        let launch = fake.launch(&[("FAIL", "cannot open locale definition file")]);
        let host = fake.host(&launch);
        assert_eq!(
            provide_on(&host, &dir, &name("ja_JP.UTF-8")),
            Err(Lack::Compile(
                "localedef: cannot open locale definition file".into()
            ))
        );
        let left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n != LOCK)
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // No reason names a path.
        for lack in [
            Lack::Localedef,
            Lack::Source("ko_KR".into()),
            Lack::Charmap,
            Lack::Compile("x".into()),
            Lack::Unwritable("read-only filesystem".into()),
        ] {
            assert!(!lack.reason().contains('/'), "{}", lack.reason());
        }
    }

    #[test]
    fn doctor_looks_without_compiling() {
        let fake = Fake::new();
        let launch = fake.launch(&[("INSTALLED", "en_US.UTF-8")]);
        let host = fake.host(&launch);
        let dir = fake.path("data/locales");
        assert_eq!(look_on(&host, &dir, &name("en_US.UTF-8")), Found::Host);
        assert_eq!(
            look_on(&host, &dir, &name("ja_JP.UTF-8")),
            Found::Compilable
        );
        assert_eq!(
            look_on(&host, &dir, &name("ko_KR.UTF-8")),
            Found::Lacking(Lack::Source("ko_KR".into()))
        );
        assert!(fake.compiled().is_empty());
        assert!(!dir.exists());
        provide_on(&host, &dir, &name("ja_JP.UTF-8")).unwrap();
        assert_eq!(look_on(&host, &dir, &name("ja_JP.UTF-8")), Found::Data);
        // The launch environment's locale, as the C library takes it for messages.
        let vars = |entries: &[(&str, &str)]| -> Vec<(OsString, OsString)> {
            entries
                .iter()
                .map(|(n, v)| (OsString::from(n), OsString::from(v)))
                .collect()
        };
        assert_eq!(
            launch_locale(&vars(&[("LANG", "de_DE.UTF-8")])),
            "de_DE.UTF-8"
        );
        assert_eq!(
            launch_locale(&vars(&[
                ("LANG", "de_DE.UTF-8"),
                ("LC_MESSAGES", "fr_FR.UTF-8")
            ])),
            "fr_FR.UTF-8"
        );
        assert_eq!(
            launch_locale(&vars(&[
                ("LC_MESSAGES", "fr_FR.UTF-8"),
                ("LC_ALL", "ja_JP.UTF-8")
            ])),
            "ja_JP.UTF-8"
        );
        assert_eq!(launch_locale(&vars(&[("LANG", "")])), "C");
    }

    #[test]
    fn a_name_is_no_locale_only_where_the_host_has_sources_and_none_of_it() {
        let fake = Fake::new();
        let launch = fake.launch(&[("INSTALLED", "en_US.UTF-8")]);
        let host = fake.host(&launch);
        let dir = fake.path("data/locales");
        assert_eq!(unknown_on(&host, &dir, &name("xx_YY.UTF-8")), Some(true));
        // A source, a locale the C library has, one compiled: each is a locale.
        assert_eq!(unknown_on(&host, &dir, &name("ja_JP.UTF-8")), Some(false));
        assert_eq!(unknown_on(&host, &dir, &name("en_US.UTF-8")), Some(false));
        fs::create_dir_all(dir.join("fr_FR.UTF-8")).unwrap();
        fs::write(dir.join("fr_FR.UTF-8/LC_CTYPE"), "").unwrap();
        assert_eq!(unknown_on(&host, &dir, &name("fr_FR.UTF-8")), Some(false));
        // A Host without locale sources cannot tell.
        let empty = Host {
            launch: &launch,
            i18n: vec![fake.path("nowhere")],
        };
        assert_eq!(unknown_on(&empty, &dir, &name("xx_YY.UTF-8")), None);
    }

    #[test]
    fn i18npath_comes_before_the_c_librarys_own_sources() {
        let launch = vec![(
            OsString::from("I18NPATH"),
            OsString::from("/opt/i18n:relative"),
        )];
        let host = Host::new(&launch);
        assert_eq!(host.i18n, [PathBuf::from("/opt/i18n"), PathBuf::from(I18N)]);
    }
}
