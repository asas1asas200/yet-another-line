//! The one configuration file and the registry of settings.
//!
//! Every setting has one home in `config.toml`, a TOML document with a `schema` version. Settings
//! are named by dotted keys (`general.language` lives as `language` in the `[general]` table).
//! A key may contain one `*` segment that stands for a name, such as an Environment's. The file is
//! edited in place, so comments and keys written by a newer ya-line survive a `config set`.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

use crate::codes;
use crate::out::Failure;
use crate::paths::Paths;

/// The schema version this build writes and understands.
pub const SCHEMA: i64 = 1;

/// The values a setting accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One of a fixed list of words.
    Choice(&'static [&'static str]),
    /// `true` or `false`.
    Bool,
    /// A whole number in a range, inclusive.
    Integer {
        /// The smallest value allowed.
        min: i64,
        /// The largest value allowed.
        max: i64,
    },
    /// Any single line of text.
    Text,
    /// The absolute path of a Host folder, on one line, other than the Host's root, which a Shared
    /// folder must not be (ticket 25).
    Folder,
    /// A Runtime: `recommended`, `system`, a Managed runtime's identifier or an absolute path.
    Runtime,
    /// A command on one line, as `folders.open_command` takes it: words a shell would split it
    /// into, without expanding anything, a program first, and `%d`, `%f` and `%%` alone after a
    /// `%` ([`crate::handoff::check_command`]); empty for none.
    Command,
    /// The locale of an Environment's application: `system`, or a UTF-8 locale named as the C
    /// library names one, such as `ja_JP.UTF-8` ([`crate::locale::canonical`]), which the Host must
    /// not know to be none.
    Locale,
}

/// One setting in the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    /// The dotted key; one segment may be `*`.
    pub key: &'static str,
    /// What values it accepts.
    pub kind: Kind,
    /// Its value when the file does not set it.
    pub default: &'static str,
    /// Whether a change reaches a running application only after it restarts.
    pub restart: bool,
    /// What it does, in one sentence.
    pub summary: &'static str,
}

/// Every setting ya-line knows.
pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "general.language",
        kind: Kind::Choice(&["system", "en", "zh-TW", "ja"]),
        default: "system",
        restart: false,
        summary: "The Launcher window's language; system follows the Host's locale.",
    },
    Setting {
        key: crate::desktop::SETTING,
        kind: Kind::Bool,
        default: "false",
        restart: false,
        summary: "Whether logging in to the desktop starts the application, hidden, with the \
                  Launcher window closed (`docs/desktop.md`).",
    },
    Setting {
        key: crate::runtime::SETTING,
        kind: Kind::Runtime,
        default: crate::runtime::RECOMMENDED,
        restart: true,
        summary: "The Runtime applications run on: recommended, system, the identifier of a \
                  Managed runtime, or the absolute path of a Wine.",
    },
    Setting {
        key: crate::environment::PROFILE_SETTING,
        kind: Kind::Choice(crate::profile::IDS),
        default: crate::profile::DEFAULT,
        restart: true,
        summary: "The App profile of an Environment: which application it installs and runs.",
    },
    Setting {
        key: crate::locale::SETTING,
        kind: Kind::Locale,
        default: crate::locale::SYSTEM,
        restart: true,
        summary: "The locale an Environment's application runs in, its language and regional \
                  conventions: system (the one ya-line was started in) or a UTF-8 locale such as \
                  ja_JP.UTF-8, which ya-line compiles into its data directory when the Host lacks \
                  it (`docs/session.md`).",
    },
    Setting {
        key: crate::tray::SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the Supervisor presents the application's tray icon at a \
                  StatusNotifierItem host when the desktop has no XEmbed tray.",
    },
    Setting {
        key: crate::compositor::SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the Supervisor asks a tiling compositor (sway, i3) to bring the \
                  application's window into view when it opens where it is not shown, and keeps \
                  its Popups from the keyboard's focus on sway.",
    },
    Setting {
        key: crate::notice::SETTING,
        kind: Kind::Integer { min: 0, max: 1000 },
        default: "0",
        restart: false,
        summary: "The version of the first-run notice the user acknowledged, 0 before they did: \
                  ya-line installs nothing before it is the current notice's (`ya-line notice`).",
    },
    Setting {
        key: crate::popups::SHADOWS_SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the Supervisor hides the frames the application draws around its \
                  windows, which would otherwise hang above other windows and take their clicks.",
    },
    Setting {
        key: crate::popups::zones::TOP_SETTING,
        kind: Kind::Bool,
        default: "false",
        restart: true,
        summary: "Whether a window the application draws its own frame for is resized from a zone \
                  inside its top edge while the shadow frames are hidden; off, a drag there moves \
                  the window, as a title bar's does.",
    },
    Setting {
        key: crate::popups::zones::BOTTOM_SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether a window the application draws its own frame for is resized from a zone \
                  inside its bottom edge while the shadow frames are hidden.",
    },
    Setting {
        key: crate::popups::zones::LEFT_SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether a window the application draws its own frame for is resized from a zone \
                  inside its left edge while the shadow frames are hidden.",
    },
    Setting {
        key: crate::popups::zones::RIGHT_SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether a window the application draws its own frame for is resized from a zone \
                  inside its right edge while the shadow frames are hidden.",
    },
    Setting {
        key: crate::notify::SETTING,
        kind: Kind::Choice(crate::notify::Mode::NAMES),
        default: "popups",
        restart: true,
        summary: "How new messages announce themselves: popups (the application's own), native \
                  (notifications from the desktop's notification service, which say only that \
                  something arrived, the application's own hidden) or both.",
    },
    Setting {
        key: crate::input::METHOD_SETTING,
        kind: Kind::Choice(crate::input::METHOD_CHOICES),
        default: crate::input::AUTO,
        restart: true,
        summary: "The input method Wine is set up for: auto (the one the desktop runs, found \
                  on its X display), fcitx5, ibus or none (no input method, even where the \
                  desktop names one).",
    },
    Setting {
        key: crate::input::STYLE_SETTING,
        kind: Kind::Choice(crate::input::STYLE_CHOICES),
        default: crate::input::AUTO,
        restart: true,
        summary: "Where the input method shows what is being typed: auto (over-the-spot), \
                  over-the-spot (beside the text, the candidates following the caret) or root (in \
                  a window of its own).",
    },
    Setting {
        key: crate::scale::SETTING,
        kind: Kind::Choice(crate::scale::CHOICES),
        default: crate::scale::AUTO,
        restart: true,
        summary: "How large the application draws, in percent: auto (ya-line's guess at what the \
                  desktop wants, `ya-line scale`), or 100 to 300.",
    },
    Setting {
        key: crate::fonts::DOWNLOAD_SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: false,
        summary: "Whether installing the application downloads, into its Environment, each font \
                  ya-line offers for a language no font covers and for emoji (`ya-line fonts`).",
    },
    Setting {
        key: "folders.desktop",
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the application's Desktop folder is the Host's own (docs/folders.md).",
    },
    Setting {
        key: "folders.documents",
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the application's Documents folder is the Host's own.",
    },
    Setting {
        key: "folders.downloads",
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the application's Downloads folder is the Host's own.",
    },
    Setting {
        key: "folders.pictures",
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the application's Pictures folder is the Host's own.",
    },
    Setting {
        key: "folders.videos",
        kind: Kind::Bool,
        default: "true",
        restart: true,
        summary: "Whether the application's Videos folder is the Host's own.",
    },
    Setting {
        key: crate::handoff::FOLDERS_SETTING,
        kind: Kind::Choice(crate::handoff::FolderMode::NAMES),
        default: "native",
        restart: false,
        summary: "How a folder the application opens is shown: native (in the desktop's file \
                  manager, when it is one of the shared folders), wine (in Wine's own file \
                  browser) or command (by folders.open_command, when it is one of the shared \
                  folders; docs/handoff.md).",
    },
    Setting {
        key: crate::handoff::FOLDERS_COMMAND_SETTING,
        kind: Kind::Command,
        default: "",
        restart: false,
        summary: "The command that shows a folder when folders.open_with is command: a program and \
                  its arguments, split as a shell splits them but run without one; %d stands for \
                  the folder, %f for the item to select in it (the folder when there is none), %% \
                  for a percent sign; with neither %d nor %f the folder comes last.",
    },
    Setting {
        key: crate::handoff::DIALOGS_SETTING,
        kind: Kind::Choice(crate::handoff::DialogMode::NAMES),
        default: "native",
        restart: true,
        summary: "Whose file dialogs the application shows: native (the desktop's own file \
                  chooser, through its portal, on a Runtime that has it, and Wine's own where the \
                  desktop has none) or wine (Wine's own; docs/folders.md).",
    },
    Setting {
        key: crate::handoff::FILES_SETTING,
        kind: Kind::Choice(crate::handoff::FileMode::NAMES),
        default: "native",
        restart: true,
        summary: "How a file the application opens is opened: native (by the desktop's application \
                  for its type, when it is in the Prefix or a shared folder and no program) or wine \
                  (as Wine opens it; docs/handoff.md).",
    },
    Setting {
        key: crate::folders::DRIVE_SETTING,
        kind: Kind::Folder,
        default: "",
        restart: true,
        summary: "A Host folder the application sees as the drive the key names, d to y.",
    },
    Setting {
        key: crate::supervisor::START_TIMEOUT_SETTING,
        kind: Kind::Integer { min: 5, max: 3600 },
        default: "120",
        restart: false,
        summary: "How many seconds starting the application may take before its first window \
                  shows; past that it is stopped and the start fails.",
    },
    Setting {
        key: crate::compatibility::SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: false,
        summary: "Whether ya-line fetches the Compatibility list from the project, once a day and \
                  when \
                  asked: one HTTPS request that carries nothing that identifies the user.",
    },
    Setting {
        key: crate::update::CHECK_SETTING,
        kind: Kind::Bool,
        default: "true",
        restart: false,
        summary: "Whether ya-line looks on the project's release page for a newer version by \
                  itself, once a day and when the Launcher window opens while the application does \
                  not run: one HTTPS request that carries nothing that identifies the user.",
    },
    Setting {
        key: crate::update::VARIANT_SETTING,
        kind: Kind::Choice(crate::update::VARIANTS),
        default: "same",
        restart: false,
        summary: "Which AppImage an update downloads: the same kind as the one that runs, the plain \
                  one, which downloads the Runtime as it installs, or the full one, which carries it.",
    },
    Setting {
        key: GUIDE_SETTING,
        kind: Kind::Choice(GUIDE_PAGES),
        default: "welcome",
        restart: false,
        summary: "Where the Launcher window's installation guide stands: the page it shows, or \
                  done once the application was installed through it or another way \
                  (`docs/launcher.md`).",
    },
];

/// The setting that keeps the Launcher window's place in its installation guide.
pub const GUIDE_SETTING: &str = "guide.step";

/// The pages of the Launcher window's installation guide, in their order, then `done`.
pub const GUIDE_PAGES: &[&str] = &[
    "welcome",
    "computer",
    "languages",
    "typing",
    "display",
    "folders",
    "login",
    "install",
    "finish",
    "done",
];

/// The names a `*` segment stands for that `config get` lists even when the file has none.
pub const LISTED_NAMES: &[&str] = &["default"];

/// The setting a concrete key belongs to.
pub fn lookup(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| matches(s.key, key))
}

fn matches(pattern: &str, key: &str) -> bool {
    let (mut p, mut k) = (pattern.split('.'), key.split('.'));
    loop {
        match (p.next(), k.next()) {
            (None, None) => return true,
            (Some("*"), Some(name)) if stands_for(pattern, name) => {}
            (Some(a), Some(b)) if a == b && a != "*" => {}
            _ => return false,
        }
    }
}

/// Whether `name` can stand for the `*` of the setting `pattern`: a drive letter from d to y for a
/// folder shared as a drive, a name otherwise.
fn stands_for(pattern: &str, name: &str) -> bool {
    if pattern == crate::folders::DRIVE_SETTING {
        crate::folders::drive_letter(name).is_some()
    } else {
        is_name(name)
    }
}

/// Whether `name` can stand for a `*` segment: lowercase letters, digits and dashes.
pub fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z' | '0'..='9'))
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-'))
}

impl Setting {
    /// Checks a value given as text and returns its canonical text form.
    pub fn validate(&self, raw: &str) -> Result<String, String> {
        match self.kind {
            Kind::Choice(words) => words
                .iter()
                .find(|w| **w == raw)
                .map(|w| (*w).to_owned())
                .ok_or_else(|| format!("{} takes one of: {}", self.key, words.join(", "))),
            Kind::Bool => match raw {
                "true" | "on" | "yes" => Ok("true".into()),
                "false" | "off" | "no" => Ok("false".into()),
                _ => Err(format!("{} takes true or false", self.key)),
            },
            Kind::Integer { min, max } => raw
                .parse::<i64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .map(|n| n.to_string())
                .ok_or_else(|| format!("{} takes a whole number from {min} to {max}", self.key)),
            Kind::Text => {
                if raw.chars().any(char::is_control) {
                    Err(format!("{} takes one line of text", self.key))
                } else {
                    Ok(raw.to_owned())
                }
            }
            Kind::Folder => {
                let path = Path::new(raw);
                let root = path.components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::RootDir
                            | std::path::Component::CurDir
                            | std::path::Component::ParentDir
                    )
                });
                if raw.chars().any(char::is_control) || !path.is_absolute() {
                    Err(format!("{} takes an absolute path", self.key))
                } else if root {
                    Err(format!(
                        "{} takes a folder other than the Host's root, which ya-line keeps out of \
                         the \
                         Prefix",
                        self.key
                    ))
                } else {
                    Ok(raw.to_owned())
                }
            }
            Kind::Runtime => {
                if raw.chars().any(char::is_control) {
                    return Err(format!("{} takes one line of text", self.key));
                }
                crate::runtime::Choice::parse(raw).map(|_| raw.to_owned())
            }
            Kind::Command => {
                if raw.chars().any(char::is_control) {
                    return Err(format!("{} takes one line of text", self.key));
                }
                crate::handoff::check_command(raw)
                    .map(|()| raw.to_owned())
                    .map_err(|reason| format!("{}: {reason}", self.key))
            }
            Kind::Locale => {
                crate::locale::canonical(raw).map_err(|why| format!("{} {why}", self.key))
            }
        }
    }

    fn to_item(self, canonical: &str) -> Item {
        match self.kind {
            Kind::Bool => value(canonical == "true"),
            Kind::Integer { .. } => value(canonical.parse::<i64>().unwrap_or_default()),
            Kind::Choice(_)
            | Kind::Text
            | Kind::Folder
            | Kind::Runtime
            | Kind::Command
            | Kind::Locale => value(canonical),
        }
    }

    fn read_item(self, item: &Item) -> Option<String> {
        let text = match self.kind {
            Kind::Bool => item.as_bool()?.to_string(),
            Kind::Integer { .. } => item.as_integer()?.to_string(),
            Kind::Choice(_)
            | Kind::Text
            | Kind::Folder
            | Kind::Runtime
            | Kind::Command
            | Kind::Locale => item.as_str()?.to_owned(),
        };
        self.validate(&text).ok()
    }
}

/// One setting's current value, as `config get` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The concrete key.
    pub key: String,
    /// The value in force.
    pub value: String,
    /// The registry entry.
    pub setting: &'static Setting,
    /// Whether the file sets it, as opposed to the default applying.
    pub is_set: bool,
}

/// The configuration file, loaded.
#[derive(Debug, Clone)]
pub struct Config {
    path: PathBuf,
    doc: DocumentMut,
}

impl Config {
    /// Loads the configuration file; a missing file means every default applies.
    pub fn load(paths: &Paths) -> Result<Self, Failure> {
        let path = paths.config_file();
        let doc = match fs::read_to_string(&path) {
            Ok(text) => text.parse::<DocumentMut>().map_err(|e| {
                Failure::new(
                    codes::CONFIG_UNREADABLE,
                    format!("{}: {}", path.display(), e.message()),
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => new_document(),
            Err(e) => {
                return Err(Failure::new(
                    codes::CONFIG_UNREADABLE,
                    format!("{}: {e}", path.display()),
                ));
            }
        };
        match doc.get("schema") {
            None => {}
            Some(item) if item.as_integer().is_some_and(|n| n >= 1) => {}
            Some(_) => {
                return Err(Failure::new(
                    codes::CONFIG_UNREADABLE,
                    format!("{}: schema must be a whole number from 1", path.display()),
                ));
            }
        }
        Ok(Self { path, doc })
    }

    /// Changes one setting in the file: reads it, changes it and writes it back while holding a
    /// lock, so two changes at once cannot lose either.
    pub fn edit(paths: &Paths, key: &str, raw: &str) -> Result<Entry, Failure> {
        if let Some(setting) = lookup(key) {
            let canonical = setting
                .validate(raw)
                .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
            check_on_host(paths, setting, &canonical)?;
        }
        let dir = paths.config.clone();
        let _lock = lock_dir(&dir)?;
        let mut config = Self::load(paths)?;
        let entry = config.set(key, raw)?;
        config.save()?;
        Ok(entry)
    }

    /// Removes one setting from the file, so that its default holds again, under the same lock as
    /// [`Config::edit`]. A key the file does not set is no error.
    pub fn unset(paths: &Paths, key: &str) -> Result<Entry, Failure> {
        lookup(key).ok_or_else(|| Failure::new(codes::CONFIG_UNKNOWN_KEY, key.to_owned()))?;
        let dir = paths.config.clone();
        let _lock = lock_dir(&dir)?;
        let mut config = Self::load(paths)?;
        if config.schema() > SCHEMA {
            return Err(Failure::new(
                codes::CONFIG_NEWER_SCHEMA,
                format!(
                    "the file has schema {}, this ya-line knows {SCHEMA}",
                    config.schema()
                ),
            ));
        }
        let (tables, leaf) = split_key(key);
        let mut table: Option<&mut dyn TableLike> = Some(config.doc.as_table_mut());
        for name in tables {
            table = table.and_then(|t| t.get_mut(name)?.as_table_like_mut());
        }
        let removed = table.and_then(|t| t.remove(leaf)).is_some();
        if removed {
            config.save()?;
        }
        config.get(key)
    }

    /// The file's location.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The schema version the file declares.
    pub fn schema(&self) -> i64 {
        self.doc
            .get("schema")
            .and_then(Item::as_integer)
            .unwrap_or(SCHEMA)
    }

    /// The value in force for a key.
    pub fn get(&self, key: &str) -> Result<Entry, Failure> {
        let setting =
            lookup(key).ok_or_else(|| Failure::new(codes::CONFIG_UNKNOWN_KEY, key.to_owned()))?;
        let stored = self.item(key).and_then(|item| setting.read_item(item));
        Ok(Entry {
            key: key.to_owned(),
            is_set: stored.is_some(),
            value: stored.unwrap_or_else(|| setting.default.to_owned()),
            setting,
        })
    }

    /// The value in force for a key, as text. Unknown keys are a programming error here.
    pub fn value(&self, key: &str) -> String {
        self.get(key).map(|e| e.value).unwrap_or_default()
    }

    /// Every setting: the fixed keys, and each `*` key for the listed names and the names the
    /// file uses.
    pub fn entries(&self) -> Vec<Entry> {
        let mut keys = Vec::new();
        for setting in SETTINGS {
            if !setting.key.contains('*') {
                keys.push(setting.key.to_owned());
                continue;
            }
            let mut names: Vec<String> = LISTED_NAMES.iter().map(|n| (*n).to_owned()).collect();
            names.extend(self.names_in_file(setting.key));
            names.sort();
            names.dedup();
            keys.extend(names.iter().map(|n| setting.key.replace('*', n)));
        }
        keys.iter().filter_map(|k| self.get(k).ok()).collect()
    }

    /// Changes one setting in memory; [`Config::save`] writes it.
    pub fn set(&mut self, key: &str, raw: &str) -> Result<Entry, Failure> {
        let setting =
            lookup(key).ok_or_else(|| Failure::new(codes::CONFIG_UNKNOWN_KEY, key.to_owned()))?;
        if self.schema() > SCHEMA {
            return Err(Failure::new(
                codes::CONFIG_NEWER_SCHEMA,
                format!(
                    "the file has schema {}, this ya-line knows {SCHEMA}",
                    self.schema()
                ),
            ));
        }
        let canonical = setting
            .validate(raw)
            .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
        if self.doc.get("schema").is_none() {
            self.doc.insert("schema", value(SCHEMA));
        }
        let (tables, leaf) = split_key(key);
        let not_a_table = |name: &str| {
            Failure::new(
                codes::CONFIG_UNREADABLE,
                format!("{}: {name} is not a table", self.path.display()),
            )
        };
        let mut table: &mut dyn TableLike = self.doc.as_table_mut();
        let mut inline = false;
        for name in tables {
            if !table.contains_key(name) {
                if inline {
                    table.insert(name, Item::Value(Value::InlineTable(InlineTable::new())));
                } else {
                    let mut new = Table::new();
                    new.set_implicit(true);
                    table.insert(name, Item::Table(new));
                }
            }
            let item = table.get_mut(name).ok_or_else(|| not_a_table(name))?;
            inline = item.is_inline_table();
            table = item.as_table_like_mut().ok_or_else(|| not_a_table(name))?;
        }
        table.insert(leaf, setting.to_item(&canonical));
        self.get(key)
    }

    /// Writes the file atomically: a reader sees the old file or the new one, never a mix. A
    /// symbolic link is followed and the file keeps its permissions.
    pub fn save(&self) -> Result<(), Failure> {
        let target = fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        let fail = |e: std::io::Error| {
            Failure::new(
                codes::CONFIG_UNWRITABLE,
                format!("{}: {e}", target.display()),
            )
        };
        let dir = target.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir).map_err(fail)?;
        let tmp = dir.join(format!(".config.toml.{}", std::process::id()));
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            if let Ok(meta) = fs::metadata(&target) {
                file.set_permissions(meta.permissions())?;
            }
            file.write_all(self.doc.to_string().as_bytes())?;
            file.sync_all()?;
            fs::rename(&tmp, &target)?;
            fs::File::open(dir)?.sync_all()
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(fail)
    }

    fn item(&self, key: &str) -> Option<&Item> {
        let (tables, leaf) = split_key(key);
        let mut table: &dyn TableLike = self.doc.as_table();
        for name in tables {
            table = table.get(name)?.as_table_like()?;
        }
        table.get(leaf)
    }

    /// The names the file uses where a pattern key has its `*`.
    fn names_in_file(&self, pattern: &str) -> Vec<String> {
        let (before, _) = pattern.split_once(".*").unwrap_or((pattern, ""));
        let mut table: &dyn TableLike = self.doc.as_table();
        for name in before.split('.') {
            match table.get(name).and_then(Item::as_table_like) {
                Some(t) => table = t,
                None => return Vec::new(),
            }
        }
        table
            .iter()
            .map(|(name, _)| name.to_owned())
            .filter(|name| is_name(name) && lookup(&pattern.replace('*', name)).is_some())
            .collect()
    }
}

/// Checks a value against the Host as well as against its form: a Runtime must be there and run,
/// and a locale must not be one the Host knows to be none (`crate::locale::unknown_to_host`).
fn check_on_host(paths: &Paths, setting: &Setting, value: &str) -> Result<(), Failure> {
    if setting.kind == Kind::Runtime {
        crate::runtime::check_choice(paths, value)?;
    }
    if setting.kind == Kind::Locale && crate::locale::unknown_to_host(paths, value) == Some(true) {
        return Err(Failure::new(
            codes::CONFIG_INVALID_VALUE,
            format!(
                "{value} is no locale: the Host has neither it nor a source of that name to \
                 compile it from"
            ),
        ));
    }
    Ok(())
}

/// Holds an exclusive lock on a directory until the returned handle is dropped.
fn lock_dir(dir: &Path) -> Result<fs::File, Failure> {
    let fail = |e: std::io::Error| {
        Failure::new(codes::CONFIG_UNWRITABLE, format!("{}: {e}", dir.display()))
    };
    fs::create_dir_all(dir).map_err(fail)?;
    let handle = fs::File::open(dir).map_err(fail)?;
    handle.lock().map_err(fail)?;
    Ok(handle)
}

fn split_key(key: &str) -> (Vec<&str>, &str) {
    let mut parts: Vec<&str> = key.split('.').collect();
    let leaf = parts.pop().unwrap_or(key);
    (parts, leaf)
}

fn new_document() -> DocumentMut {
    let mut doc = DocumentMut::new();
    doc.insert("schema", value(SCHEMA));
    doc.decor_mut().set_prefix(
        "# ya-line's settings. Change them with `ya-line config set <key> <value>`;\n\
         # `ya-line config get` lists them all.\n",
    );
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        Config {
            path: PathBuf::from("/nonexistent/config.toml"),
            doc: text.parse().unwrap(),
        }
    }

    #[test]
    fn defaults_apply_until_a_value_is_set() {
        let mut c = config("schema = 1\n");
        let e = c.get("general.language").unwrap();
        assert_eq!((e.value.as_str(), e.is_set), ("system", false));
        c.set("general.language", "ja").unwrap();
        let e = c.get("general.language").unwrap();
        assert_eq!((e.value.as_str(), e.is_set), ("ja", true));
        assert!(c.doc.to_string().contains("[general]\nlanguage = \"ja\""));
    }

    #[test]
    fn the_guide_starts_on_its_first_page_and_takes_its_pages_and_done_alone() {
        let mut c = config("schema = 1\n");
        let e = c.get(GUIDE_SETTING).unwrap();
        assert_eq!((e.value.as_str(), e.is_set), ("welcome", false));
        for page in GUIDE_PAGES {
            assert_eq!(c.set(GUIDE_SETTING, page).unwrap().value, *page);
        }
        assert_eq!(GUIDE_PAGES.first(), Some(&"welcome"));
        assert_eq!(GUIDE_PAGES.last(), Some(&"done"));
        assert_eq!(
            c.set(GUIDE_SETTING, "elsewhere").unwrap_err().code,
            codes::CONFIG_INVALID_VALUE
        );
        // Installing downloads the fonts no font covers unless it is switched off.
        let e = c.get(crate::fonts::DOWNLOAD_SETTING).unwrap();
        assert_eq!((e.value.as_str(), e.is_set), ("true", false));
        assert!(!lookup(crate::fonts::DOWNLOAD_SETTING).unwrap().restart);
    }

    #[test]
    fn unknown_keys_and_bad_values_have_error_codes() {
        let mut c = config("schema = 1\n");
        assert_eq!(
            c.get("no.such").unwrap_err().code,
            codes::CONFIG_UNKNOWN_KEY
        );
        assert_eq!(
            c.set("no.such", "x").unwrap_err().code,
            codes::CONFIG_UNKNOWN_KEY
        );
        assert_eq!(
            c.set("general.language", "fr").unwrap_err().code,
            codes::CONFIG_INVALID_VALUE
        );
    }

    #[test]
    fn a_folder_shared_as_a_drive_takes_a_letter_from_d_to_y_and_a_folder_other_than_the_root() {
        let mut c = config("schema = 1\n");
        for letter in ["d", "e", "y"] {
            let key = format!("folders.drive.{letter}");
            assert!(lookup(&key).is_some(), "{key}");
            c.set(&key, "/home/someone/Projects").unwrap();
        }
        for name in ["c", "z", "a", "b", "dd", "default", "1", "D"] {
            let key = format!("folders.drive.{name}");
            assert!(lookup(&key).is_none(), "{key}");
            assert_eq!(
                c.set(&key, "/home/someone/Projects").unwrap_err().code,
                codes::CONFIG_UNKNOWN_KEY,
                "{key}"
            );
        }
        for root in ["/", "//", "/.", "/..", "/./.."] {
            assert_eq!(
                c.set("folders.drive.d", root).unwrap_err().code,
                codes::CONFIG_INVALID_VALUE,
                "{root}"
            );
        }
        for bad in ["relative/path", "/two\nlines", ""] {
            assert_eq!(
                c.set("folders.drive.d", bad).unwrap_err().code,
                codes::CONFIG_INVALID_VALUE,
                "{bad:?}"
            );
        }
        // `config get` lists the drives the file names, and no `default` among them.
        let listed: Vec<String> = c.entries().into_iter().map(|e| e.key).collect();
        assert!(listed.contains(&"folders.drive.e".to_owned()), "{listed:?}");
        assert!(
            !listed.iter().any(|k| k == "folders.drive.default"),
            "{listed:?}"
        );
    }

    #[test]
    fn unset_removes_a_value_and_leaves_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        Config::edit(&paths, "folders.drive.e", "/data/projects").unwrap();
        Config::edit(&paths, "folders.downloads", "false").unwrap();
        let entry = Config::unset(&paths, "folders.drive.e").unwrap();
        assert!(!entry.is_set);
        let c = Config::load(&paths).unwrap();
        assert!(!c.get("folders.drive.e").unwrap().is_set);
        assert_eq!(c.value("folders.downloads"), "false");
        // A key that is not set, one in a table the file lacks: nothing changes, nothing fails.
        let before = fs::read_to_string(paths.config_file()).unwrap();
        Config::unset(&paths, "folders.drive.f").unwrap();
        Config::unset(&paths, "general.language").unwrap();
        assert_eq!(fs::read_to_string(paths.config_file()).unwrap(), before);
        // An unknown key, and a file of a newer schema, are refused.
        assert_eq!(
            Config::unset(&paths, "folders.drive.c").unwrap_err().code,
            codes::CONFIG_UNKNOWN_KEY
        );
        fs::write(
            paths.config_file(),
            "schema = 99\n[folders]\ndownloads = false\n",
        )
        .unwrap();
        assert_eq!(
            Config::unset(&paths, "folders.downloads").unwrap_err().code,
            codes::CONFIG_NEWER_SCHEMA
        );
    }

    #[test]
    fn a_newer_schema_is_not_overwritten() {
        let mut c = config("schema = 7\n");
        assert_eq!(
            c.set("general.language", "ja").unwrap_err().code,
            codes::CONFIG_NEWER_SCHEMA
        );
    }

    #[test]
    fn keys_written_by_others_survive_a_change() {
        let mut c = config("schema = 1\n# keep me\n[future]\nthing = 1\n");
        c.set("general.language", "en").unwrap();
        let text = c.doc.to_string();
        assert!(
            text.contains("# keep me") && text.contains("thing = 1"),
            "{text}"
        );
    }

    #[test]
    fn a_file_without_schema_gets_one_when_written() {
        for text in ["", "[general]\nlanguage = \"en\"\n"] {
            let mut c = config(text);
            c.set("general.language", "ja").unwrap();
            let written: DocumentMut = c.doc.to_string().parse().unwrap();
            assert_eq!(
                written.get("schema").and_then(Item::as_integer),
                Some(SCHEMA),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_schema_that_is_not_a_whole_number_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        fs::create_dir_all(&paths.config).unwrap();
        for text in ["schema = \"9\"\n", "schema = 0\n", "schema = 1.5\n"] {
            fs::write(paths.config_file(), text).unwrap();
            let err = Config::load(&paths).unwrap_err();
            assert_eq!(err.code, codes::CONFIG_UNREADABLE, "{text:?}");
        }
    }

    #[test]
    fn inline_tables_are_read_and_written() {
        let mut c = config("schema = 1\ngeneral = { language = \"ja\" }\n");
        assert_eq!(c.get("general.language").unwrap().value, "ja");
        c.set("general.language", "en").unwrap();
        assert_eq!(c.get("general.language").unwrap().value, "en");
    }

    #[test]
    fn saving_follows_a_symlink_and_keeps_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        fs::create_dir_all(&paths.config).unwrap();
        let real = dir.path().join("elsewhere.toml");
        fs::write(&real, "schema = 1\n").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&real, paths.config_file()).unwrap();
        Config::edit(&paths, "general.language", "ja").unwrap();
        assert!(
            fs::symlink_metadata(paths.config_file())
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(
            fs::read_to_string(&real)
                .unwrap()
                .contains("language = \"ja\"")
        );
        let mode = fs::metadata(&real).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn concurrent_edits_lose_nothing() {
        // Two writers of different settings cannot overwrite each other's change.
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let paths = paths.clone();
                std::thread::spawn(move || {
                    let value = ["en", "ja", "zh-TW", "system"][i % 4];
                    Config::edit(&paths, "general.language", value).unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let c = Config::load(&paths).unwrap();
        assert!(c.get("general.language").unwrap().is_set);
        assert_eq!(c.schema(), SCHEMA);
    }

    #[test]
    fn a_hand_edited_invalid_value_reads_as_the_default() {
        let c = config("schema = 1\n[general]\nlanguage = 3\n");
        assert_eq!(c.get("general.language").unwrap().value, "system");
    }

    #[test]
    fn patterns_match_one_name_segment() {
        assert!(matches(
            "environment.*.profile",
            "environment.default.profile"
        ));
        assert!(matches(
            "environment.*.profile",
            "environment.work-2.profile"
        ));
        assert!(!matches("environment.*.profile", "environment.a.b.profile"));
        assert!(!matches("environment.*.profile", "environment.Bad.profile"));
        assert!(!matches("environment.*.profile", "environment.profile"));
        assert!(!matches("environment.*.profile", "environment.*.profile"));
    }

    #[test]
    fn kinds_validate_and_canonicalise() {
        let s = |kind| Setting {
            key: "k",
            kind,
            default: "",
            restart: false,
            summary: "",
        };
        assert_eq!(s(Kind::Bool).validate("on"), Ok("true".into()));
        assert!(s(Kind::Bool).validate("maybe").is_err());
        assert_eq!(
            s(Kind::Integer { min: 1, max: 3 }).validate("3"),
            Ok("3".into())
        );
        assert!(s(Kind::Integer { min: 1, max: 3 }).validate("4").is_err());
        assert!(s(Kind::Text).validate("two\nlines").is_err());
        assert_eq!(
            s(Kind::Runtime).validate("/opt/wine"),
            Ok("/opt/wine".into())
        );
        for bad in ["Wine 9", "relative/path", "/two\nlines", ""] {
            assert!(s(Kind::Runtime).validate(bad).is_err(), "{bad}");
        }
        for good in [
            "",
            "thunar",
            "dolphin --select %f",
            "'/opt/My Files/fm' --open=%d 100%%",
        ] {
            assert_eq!(
                s(Kind::Command).validate(good),
                Ok(good.to_owned()),
                "{good}"
            );
        }
        for bad in [
            "fm \"%d",
            "fm 'x",
            "fm %x",
            "fm 100%",
            "%d --show",
            "fm\t%d\n",
            "fm %d\r",
        ] {
            assert!(s(Kind::Command).validate(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_environments_locale_is_system_or_a_utf_8_locale_and_reaches_the_next_start() {
        let mut c = config("schema = 1\n");
        let key = crate::locale::key("default");
        let e = c.get(&key).unwrap();
        assert_eq!((e.value.as_str(), e.is_set), ("system", false));
        assert!(e.setting.restart);
        // Stored as the C library names it.
        assert_eq!(c.set(&key, "ja_jp.utf8").unwrap().value, "ja_JP.UTF-8");
        assert!(c.doc.to_string().contains("locale = \"ja_JP.UTF-8\""));
        assert_eq!(c.set(&key, "system").unwrap().value, "system");
        for bad in ["klingon", "ja_JP.eucJP", "", "C.UTF-8"] {
            assert_eq!(
                c.set(&key, bad).unwrap_err().code,
                codes::CONFIG_INVALID_VALUE,
                "{bad}"
            );
        }
        // Every Environment has its own; `config get` lists the default one's.
        assert!(lookup("environment.work-2.locale").is_some());
        let listed: Vec<String> = c.entries().into_iter().map(|e| e.key).collect();
        assert!(listed.contains(&key), "{listed:?}");
        // A hand-edited value that is no locale gives way to the default.
        let c = config("schema = 1\n[environment.default]\nlocale = \"ja_JP.Big5\"\n");
        assert_eq!(c.value(&key), "system");
    }

    #[test]
    fn the_folder_settings_say_how_folders_open() {
        let c = config("schema = 1\n");
        assert_eq!(c.value(crate::handoff::FOLDERS_SETTING), "native");
        assert_eq!(c.value(crate::handoff::FOLDERS_COMMAND_SETTING), "");
        let c =
            config("schema = 1\n[folders]\nopen_with = \"command\"\nopen_command = \"fm %x\"\n");
        assert_eq!(c.value(crate::handoff::FOLDERS_SETTING), "command");
        assert_eq!(
            c.value(crate::handoff::FOLDERS_COMMAND_SETTING),
            "",
            "a command that does not check out gives way to none"
        );
    }

    #[test]
    fn a_stored_value_that_does_not_fit_gives_way_to_the_default() {
        let c = config(
            "schema = 1\n[general]\nlanguage = \"klingon\"\n[runtime]\nselected = \"Wine 9\"\n",
        );
        for key in ["general.language", "runtime.selected"] {
            let e = c.get(key).unwrap();
            assert!(!e.is_set, "{key}");
            assert_eq!(e.value, e.setting.default, "{key}");
        }
    }
}
