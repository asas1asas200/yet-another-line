//! Provisioning: the ordered steps that make an Environment ready (spec, Environment and
//! Provisioning). Each step has a `check`, quick and free of side effects, that answers satisfied,
//! not satisfied or cannot tell, and an `apply` that is idempotent, safe to interrupt and run
//! again, and reports progress. The engine runs every check, then applies only the steps that
//! need it, in order, and stops at the first that fails, naming it.
//!
//! Registry changes are made through Wine and count as applied only once the wine server has
//! written them out: every step that changes the Prefix waits for the wine server to end.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use toml_edit::{DocumentMut, value};

use crate::childenv;
use crate::codes;
use crate::config::Config;
use crate::environment::{Environment, Outcome, Selection, Stamp};
use crate::fonts;
use crate::installer;
use crate::line_signing;
use crate::locale::Locale;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::procs;
use crate::profile::{DllOverride, Profile};
use crate::progress::{self, Progress};
use crate::records::Record;
use crate::registry::{Hive, Value};
use crate::runtime::{self, Choice, Runtime};

/// The record kind each step is reported with.
pub const STEP_RECORD: &str = "step";
/// The record kind that ends a successful Provisioning.
pub const DONE_RECORD: &str = "provision";

/// A step's states in `step` records.
pub mod state {
    /// The check found nothing to do.
    pub const SATISFIED: &str = "satisfied";
    /// The check found something to do.
    pub const NEEDED: &str = "needed";
    /// The check could not tell; the step is applied.
    pub const UNKNOWN: &str = "unknown";
    /// The step is being applied.
    pub const APPLYING: &str = "applying";
    /// The step was applied and its check is satisfied now.
    pub const APPLIED: &str = "applied";
    /// Applying the step failed; Provisioning stopped there.
    pub const FAILED: &str = "failed";
    /// Every state a step reports.
    pub const ALL: [&str; 6] = [SATISFIED, NEEDED, UNKNOWN, APPLYING, APPLIED, FAILED];
}

/// How long `wineboot` may take to create a Prefix.
const PREFIX_TIMEOUT: Duration = Duration::from_secs(300);
/// How long a registry change through Wine may take.
const REGISTRY_TIMEOUT: Duration = Duration::from_secs(120);
/// How long processes left in the Prefix by an interrupted run may take to end by themselves.
const IDLE_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the Shared folders may take to answer: longer than anything else gives them, as one
/// taken here for one that is not there has no place in the Prefix until the next start, and a
/// server that sleeps takes longer to wake than a disk of the Host's.
const FOLDERS_TIMEOUT: Duration = Duration::from_secs(30);
/// Prefixes being created start with this; one left by an interrupted run is removed.
const PARTIAL_PREFIX: &str = "prefix.partial-";

/// What a step's check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// Nothing to do.
    Satisfied,
    /// Something to do, and why.
    Needed(String),
    /// It cannot tell, and why; the step is applied.
    Unknown(String),
}

/// What every step works with.
#[derive(Debug)]
pub struct Context<'a> {
    /// ya-line's directories.
    pub paths: &'a Paths,
    /// The Environment being provisioned.
    pub environment: Environment,
    /// Its App profile.
    pub profile: Profile,
    /// The Runtime the configuration selects.
    pub choice: Choice,
    /// That Runtime as it is on the Host now.
    pub runtime: Runtime,
    /// ya-line's guess at the desktop's scale, made once for the whole run, so that every look of
    /// the scale step gives the same answer.
    pub scale_guess: std::cell::OnceCell<crate::scale::Guess>,
    /// The Shared folders, looked at on the Host once for the whole run, so that every look of the
    /// folders step gives the same answer, and one whose file system gives none is waited for once.
    pub folders: std::cell::OnceCell<Vec<crate::folders::Folder>>,
    /// Whether this is a Repair: each step is applied whatever its check says, and does
    /// in full what it would do for an Environment it had never made ready, as far as it can tell
    /// what that is, beyond what its check looks at.
    pub repair: bool,
    /// The locale Wine's processes of the run get, as the Session's do: made available
    /// as the first one starts, so that no check, Doctor's among them, compiles a locale.
    pub locale: std::cell::OnceCell<Locale>,
}

impl Context<'_> {
    /// Whether the selected Runtime draws colour emoji, so that the colour emoji font may be shown
    /// to Wine (`docs/fonts.md`).
    pub fn draws_colour(&self) -> bool {
        fonts::colour_allowed(self.paths, &self.runtime)
    }

    /// Whether the selected Runtime serves the Windows Runtime classes the application asks for a
    /// video message, so that the Prefix registers them (the `video-messages` capability,
    /// `docs/runtime.md`).
    pub fn sends_video_messages(&self) -> bool {
        runtime::capabilities(self.paths, &self.runtime)
            .is_some_and(|c| c.contains(&runtime::manifest::Capability::VideoMessages))
    }

    fn wine(&self) -> Result<&Path, Failure> {
        self.runtime.wine.as_deref().ok_or_else(|| {
            Failure::new(
                codes::RUNTIME_NOT_FOUND,
                format!("{} is not there", self.runtime.id),
            )
        })
    }

    /// A Wine command in `prefix`, with Wine's menu builder off and `overrides` added, in the
    /// Environment's locale. It carries Provisioning's mark, so that neither it nor what it leaves
    /// running is taken for a Session.
    fn wine_command(&self, prefix: &Path, overrides: &str) -> Result<Command, Failure> {
        let mut command = childenv::wine_command(self.wine()?, prefix, self.locale(), overrides);
        command
            .env(procs::PROVISIONING_MARK, "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(command)
    }

    /// The locale the Environment's Wine processes run in: the one the settings name, made available
    /// once ([`crate::locale::provide`]); the launch environment's when the settings cannot be read
    /// or the Host cannot give it, which Doctor reports (`environment/locale`) and the Session's
    /// start notes in its log.
    fn locale(&self) -> &Locale {
        self.locale.get_or_init(|| {
            let Ok(config) = Config::load(self.paths) else {
                return Locale::Launch;
            };
            let value = config.value(&crate::locale::key(&self.environment.name));
            crate::locale::provide(self.paths, &value).map_or(Locale::Launch, |(locale, _)| locale)
        })
    }

    /// Sets values under `HKEY_CURRENT_USER` through Wine and waits until they are written out.
    fn set_user_values(&self, values: &[(&str, &str, Data<'_>)]) -> Result<(), Failure> {
        let prefix = self.environment.prefix();
        set_values(self, &prefix, values)
    }
}

/// The data of a registry value Provisioning sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Data<'a> {
    /// `REG_SZ`.
    Text(&'a str),
    /// `REG_DWORD`.
    Number(u32),
}

/// Sets each of `values`, a key under `HKEY_CURRENT_USER`, a name and the data, in the Prefix at
/// `prefix`, one `reg add` after another while the wine server stays, and waits until they are
/// written out.
fn set_values(
    cx: &Context<'_>,
    prefix: &Path,
    values: &[(&str, &str, Data<'_>)],
) -> Result<(), Failure> {
    for (key, name, data) in values {
        let (kind, data) = match data {
            Data::Text(text) => ("REG_SZ", (*text).to_owned()),
            Data::Number(number) => ("REG_DWORD", number.to_string()),
        };
        let mut command = cx.wine_command(prefix, "")?;
        command.args([
            "reg",
            "add",
            &format!("HKCU\\{key}"),
            "/v",
            name,
            "/t",
            kind,
            "/d",
            &data,
            "/f",
        ]);
        let status = run(
            command,
            prefix,
            REGISTRY_TIMEOUT,
            codes::PROVISION_REGISTRY_FAILED,
        )?;
        if !status.success() {
            return Err(Failure::new(
                codes::PROVISION_REGISTRY_FAILED,
                format!("reg add {key} {name} failed ({status})"),
            ));
        }
    }
    wait_until_written(prefix, codes::PROVISION_REGISTRY_FAILED)
}

/// Waits until every process of `prefix` has ended, the wine server last: it writes the registry
/// out as it ends, so a change counts as applied only after this (spec, Provisioning). Any Runtime
/// works this way, whether or not a `wineserver` program can be found beside its `wine`.
fn wait_until_written(prefix: &Path, code: crate::codes::Code) -> Result<(), Failure> {
    programs_ended(prefix, REGISTRY_TIMEOUT).map_err(|left| {
        end_processes(prefix);
        Failure::new(
            code,
            format!(
                "{left} programs of the Prefix did not end within {} seconds",
                REGISTRY_TIMEOUT.as_secs()
            ),
        )
    })
}

/// Waits until the programs of `prefix` have ended, at most `limit`, or says how many are left.
/// Once only Wine's own are left ([`procs::is_wines_own`]), they are ended here, the wine server
/// first, which writes the registry out: left to themselves they end too, but four to eight seconds
/// later, and an install, whose steps each start Wine, waited so for most of its minute.
fn programs_ended(prefix: &Path, limit: Duration) -> Result<(), usize> {
    let deadline = Instant::now() + limit;
    loop {
        let left = procs::of_prefix(prefix);
        if left.is_empty() {
            return Ok(());
        }
        if left.iter().all(procs::is_wines_own) {
            end_processes(prefix);
            if procs::of_prefix(prefix).is_empty() {
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            return Err(left.len());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Runs a command to its end, at most `timeout`; on timeout it and every process of `prefix` are
/// ended.
fn run(
    mut command: Command,
    prefix: &Path,
    timeout: Duration,
    code: crate::codes::Code,
) -> Result<ExitStatus, Failure> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .map_err(|e| Failure::new(code, format!("{program}: {e}")))?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                end_processes(prefix);
                return Err(Failure::new(
                    code,
                    format!(
                        "{program} did not finish within {} seconds",
                        timeout.as_secs()
                    ),
                ));
            }
            Err(e) => return Err(Failure::new(code, format!("{program}: {e}"))),
        }
    }
}

/// Ends every process of a Prefix, and waits until they are gone: first the wine server, which
/// writes the registry out as it ends, then by force whatever is left.
pub(crate) fn end_processes(prefix: &Path) {
    let servers: Vec<procs::Process> = procs::of_prefix(prefix)
        .into_iter()
        .filter(procs::is_wineserver)
        .collect();
    for server in &servers {
        if let Some(pid) = rustix::process::Pid::from_raw(server.pid as i32) {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
        }
    }
    // The wine server writes the registry out as it ends. The programs it served do not end with
    // it under Wine 11 (they wait inside their own processes), so only the server is waited for.
    if !servers.is_empty() {
        let deadline = Instant::now() + Duration::from_secs(10);
        while procs::of_prefix(prefix).iter().any(procs::is_wineserver) && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    kill_and_wait(|| procs::of_prefix(prefix));
}

/// Kills the processes `find` finds, again for any that appear meanwhile, until it finds none or
/// ten seconds have passed.
fn kill_and_wait(find: impl Fn() -> Vec<procs::Process>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let processes = find();
        if processes.is_empty() || Instant::now() >= deadline {
            return;
        }
        for process in processes {
            if let Some(pid) = rustix::process::Pid::from_raw(process.pid as i32) {
                let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One Provisioning step.
pub trait Step {
    /// Its name in records.
    fn id(&self) -> &'static str;
    /// Whether it needs applying. Quick, and changes nothing.
    fn check(&self, cx: &Context<'_>) -> Check;
    /// Makes the check satisfied. Idempotent, and safe to interrupt and run again.
    fn apply(&self, cx: &mut Context<'_>, out: &mut Out) -> Result<(), Failure>;
    /// Whether applying it changes the Prefix, so that nothing else may run in it meanwhile.
    fn changes_prefix(&self) -> bool {
        true
    }
}

/// The Runtime the configuration selects is present and answers.
#[derive(Debug)]
pub struct RuntimeStep;

impl Step for RuntimeStep {
    fn id(&self) -> &'static str {
        "runtime"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        match &cx.runtime.wine {
            None => Check::Needed(format!("{} is not there", cx.runtime.report_name())),
            Some(wine) => match runtime::wine_version(wine) {
                Err(why) => Check::Needed(why),
                // Its identifier names other files now, as ya-line's overlay of a Runtime that
                // changed before a release froze it: it lacks what this build's has.
                Ok(_)
                    if cx.runtime.source == runtime::Source::Managed
                        && runtime::installed_otherwise(cx.paths, &cx.runtime.id) =>
                {
                    Check::Needed(format!(
                        "{} was installed with other files than this ya-line names for it",
                        cx.runtime.report_name()
                    ))
                }
                Ok(_) => Check::Satisfied,
            },
        }
    }

    /// Installs the selected Managed runtime when it is not there, does not answer, or was
    /// installed with other files than this ya-line names for it
    /// ([`runtime::installed_otherwise`]). Repair installs it again as well when it is not the tree
    /// ya-line installed, or ya-line kept no record of that tree, as an older ya-line did not
    /// ([`runtime::seal`]); a Runtime no list names cannot be installed again, and one that answers
    /// is left as it is unless its record shows it changed. The System runtime and a Wine at a path
    /// are not ya-line's to install: they are applied when they are there and answer.
    fn apply(&self, cx: &mut Context<'_>, out: &mut Out) -> Result<(), Failure> {
        let answers = self.check(cx) == Check::Satisfied;
        // The recommended Runtime was resolved with the context: the Current one ya-line keeps, or
        // the one to install when there is none (`runtime::recommended_id`).
        let id = match &cx.choice {
            Choice::Recommended | Choice::Managed(_) => cx.runtime.id.clone(),
            Choice::System | Choice::Path(_) if answers => return Ok(()),
            Choice::System | Choice::Path(_) => {
                return Err(Failure::new(
                    codes::RUNTIME_NOT_FOUND,
                    format!(
                        "{} is not there, and ya-line installs only Managed runtimes",
                        cx.runtime.report_name()
                    ),
                ));
            }
        };
        let again = if !answers {
            None
        } else if !cx.repair {
            return Ok(());
        } else {
            match runtime::seal::verify(&cx.paths.runtimes().join(&id)) {
                runtime::seal::Verdict::Same => return Ok(()),
                runtime::seal::Verdict::Unrecorded => Some(None),
                runtime::seal::Verdict::Differs(why) => Some(Some(why)),
            }
        };
        let Some(entry) = runtime::entry_for(cx.paths, &id) else {
            return match again {
                // Nothing to compare it with, and nothing to install again: it answers.
                Some(None) => Ok(()),
                Some(Some(why)) => Err(Failure::new(
                    codes::RUNTIME_NOT_FOUND,
                    format!("{why}, and no list of Runtimes names {id} to install it again"),
                )),
                None => Err(Failure::new(
                    codes::RUNTIME_NOT_FOUND,
                    format!("{id} is not installed, and no list of Runtimes names it"),
                )),
            };
        };
        if again.is_some() {
            runtime::reinstall(cx.paths, &entry, out)?;
        } else {
            runtime::install(cx.paths, &entry, out)?;
        }
        cx.runtime = runtime::resolve(cx.paths, &id, &cx.choice);
        // Best effort, as at the end of Provisioning.
        let _ = runtime::keep_current(cx.paths, &cx.choice, &cx.runtime);
        Ok(())
    }

    fn changes_prefix(&self) -> bool {
        false
    }
}

/// The Prefix exists, is 64-bit, and has Wine's menu builder switched off for good.
#[derive(Debug)]
pub struct PrefixStep;

/// The registry key and value that switch Wine's menu builder off in a Prefix.
const DLL_OVERRIDES: &str = r"Software\Wine\DllOverrides";
const MENU_BUILDER: &str = "winemenubuilder.exe";
/// The registry key and value that keep Wine's shell from showing its stand-alone tray window,
/// which it shows when no XEmbed tray takes the application's icon (ADR 0007).
const EXPLORER: &str = r"Software\Wine\Explorer";
const SHOW_SYSTRAY: &str = "ShowSystray";
/// The file in the Prefix that says an update of it has begun and not finished ([`update_prefix`]).
/// The Prefix's time cannot say it: Wine notes the new one before it does the work.
const UPDATE_BEGUN: &str = ".ya-line-updating";

/// What Wine would add to the Host's desktop by itself, switched off: menu entries through its
/// menu builder, and its stand-alone tray window. The ones `hive` lacks, or every one for `None`.
fn switched_off(hive: Option<&Hive>) -> Vec<(&'static str, &'static str, Data<'static>)> {
    let lacks = |key: &str, name: &str, data: Data<'_>| {
        let value = hive.and_then(|hive| hive.value(key, name));
        match (value, data) {
            (Some(Value::Text(text)), Data::Text(wanted)) => text != wanted,
            (Some(Value::Number(number)), Data::Number(wanted)) => *number != wanted,
            _ => true,
        }
    };
    [
        (DLL_OVERRIDES, MENU_BUILDER, Data::Text("")),
        (EXPLORER, SHOW_SYSTRAY, Data::Number(0)),
    ]
    .into_iter()
    .filter(|(key, name, data)| lacks(key, name, *data))
    .collect()
}

impl Step for PrefixStep {
    fn id(&self) -> &'static str {
        "prefix"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let env = &cx.environment;
        if !env.prefix().join("system.reg").is_file() {
            return Check::Needed("the Prefix does not exist".into());
        }
        if env.system_hive().arch.as_deref() != Some("win64") {
            return Check::Needed("the Prefix is not 64-bit".into());
        }
        if env.prefix().join(UPDATE_BEGUN).exists() {
            return Check::Needed("an update of the Prefix did not finish".into());
        }
        if let Some(wine) = cx.runtime.wine.as_deref()
            && wine_update_due(env, wine)
        {
            return Check::Needed("the Prefix was made ready by another Wine".into());
        }
        let hive = env.user_hive();
        match switched_off(Some(&hive)).first() {
            None => Check::Satisfied,
            Some((DLL_OVERRIDES, ..)) => {
                Check::Needed("Wine's menu builder is not switched off in the Prefix".into())
            }
            Some(_) => Check::Needed(
                "Wine's stand-alone tray window is not switched off in the Prefix".into(),
            ),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, out: &mut Out) -> Result<(), Failure> {
        let mut progress = Progress::new(progress::Step::Prefix, 0);
        progress.set(0, out);
        remove_partial_prefixes(&cx.environment);
        let prefix = cx.environment.prefix();
        if prefix.join("system.reg").is_file() {
            // A Prefix that exists keeps what is in it; only the setting is added. Repair has Wine
            // bring the Prefix up to the Runtime again, which puts back what Wine makes there, its
            // own programs and libraries first, and sets every value again.
            if cx.environment.system_hive().arch.as_deref() != Some("win64") {
                return Err(Failure::new(
                    codes::PROVISION_PREFIX_FAILED,
                    "the Prefix is not a 64-bit Prefix",
                ));
            }
            if cx.repair
                || prefix.join(UPDATE_BEGUN).exists()
                || wine_update_due(&cx.environment, cx.wine()?)
            {
                update_prefix(cx, &prefix)?;
            }
            let hive = cx.environment.user_hive();
            let values = switched_off(if cx.repair { None } else { Some(&hive) });
            return cx.set_user_values(&values);
        }
        if prefix.exists() {
            // Something that is not a Prefix holds its place. It may hold someone's files, so it
            // is left alone.
            return Err(Failure::new(
                codes::PROVISION_PREFIX_FAILED,
                format!(
                    "{} exists but is not a Prefix (it has no system.reg): move it away",
                    prefix.display()
                ),
            ));
        }
        // A new Prefix is made under a temporary name and appears under its own only when it is
        // complete, so an interrupted run never leaves a half-made Prefix in its place.
        let partial = cx
            .environment
            .dir
            .join(format!("{PARTIAL_PREFIX}{}", std::process::id()));
        let result = create_prefix(cx, &partial);
        if result.is_err() {
            end_processes(&partial);
            remove_partial_prefix(&partial);
        }
        result?;
        fs::rename(&partial, &prefix).map_err(|e| {
            Failure::new(
                codes::PROVISION_PREFIX_FAILED,
                format!("{}: {e}", prefix.display()),
            )
        })?;
        progress.finish(out);
        Ok(())
    }
}

/// The variables through which Wine finds the Host's personal folders, besides `HOME`. The cache's
/// (`XDG_CACHE_HOME`) is not among them, and stays the Environment's (`childenv::CACHE`): without
/// it, Mesa keeps its shader cache in the `.cache` of the home the user database names, not in
/// `HOME`'s, as a Fresh-install run found Wine's `wineboot` doing.
const HOST_FOLDER_VARIABLES: [&str; 3] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"];

fn create_prefix(cx: &Context<'_>, partial: &Path) -> Result<(), Failure> {
    // Making a Prefix, Wine links its personal folders (Desktop, Documents and the others) to the
    // Host's folders of the same purpose, found through the home directory, and writes into them
    // (`Pictures/Screenshots`). So `wineboot` gets an empty home of its own, and the Prefix's
    // folders are made inside it. Which are shared with the Host is the Shared folders step's to
    // decide.
    let home = partial.join(".ya-line-home");
    let fail = |path: &Path, e: std::io::Error| {
        Failure::new(
            codes::PROVISION_PREFIX_FAILED,
            format!("{}: {e}", path.display()),
        )
    };
    fs::create_dir_all(&home).map_err(|e| fail(&home, e))?;
    // ya-line's font configuration and its links to the Host's fonts first: booting without them,
    // Wine would register every font the Host has, colour emoji fonts too, and load them from its
    // registry ever after.
    fonts::prepare(&cx.environment.dir, cx.draws_colour())?;
    // No Mono and no Gecko: their installers would prompt, and LINE needs neither.
    let mut command = cx.wine_command(partial, "mscoree,mshtml=")?;
    command
        .env("WINEARCH", "win64")
        .env("HOME", &home)
        .args(["wineboot", "--init"]);
    for name in HOST_FOLDER_VARIABLES {
        command.env_remove(name);
    }
    let status = run(
        command,
        partial,
        PREFIX_TIMEOUT,
        codes::PROVISION_PREFIX_FAILED,
    )?;
    if !status.success() {
        return Err(Failure::new(
            codes::PROVISION_PREFIX_FAILED,
            format!("wineboot --init failed ({status})"),
        ));
    }
    wait_until_written(partial, codes::PROVISION_PREFIX_FAILED)?;
    fs::remove_dir_all(&home).map_err(|e| fail(&home, e))?;
    keep_folders_inside(partial)?;
    set_values(cx, partial, &switched_off(None))
}

/// The time of the Runtime's `wine.inf`, in whole seconds, as Wine reads it: beside the loader's
/// `bin` directory, in `share/wine`. `None` when it is not there.
fn wine_inf_time(wine: &Path) -> Option<i64> {
    use std::os::unix::fs::MetadataExt as _;
    let root = fs::canonicalize(wine).ok()?.parent()?.parent()?.to_owned();
    Some(fs::metadata(root.join("share/wine/wine.inf")).ok()?.mtime())
}

/// The file in the Environment that records the Wine the Prefix was last brought up to by
/// [`update_prefix`]: its loader, the time of its `wine.inf` as ya-line found it, and the time the
/// Prefix's `.update-timestamp` held after the update.
fn prefix_wine_file(environment: &Environment) -> PathBuf {
    environment.dir.join("prefix-wine.toml")
}

/// The Prefix's `.update-timestamp`: `None` when updates are switched off in it (`disable`), and
/// otherwise the time it holds, as Wine reads it (leading digits), 0 for none.
fn update_timestamp(prefix: &Path) -> Option<i64> {
    let stamp = fs::read_to_string(prefix.join(".update-timestamp")).unwrap_or_default();
    if stamp.starts_with("disable") {
        return None;
    }
    let digits: String = stamp.chars().take_while(char::is_ascii_digit).collect();
    Some(digits.parse::<i64>().unwrap_or(0))
}

/// What [`prefix_wine_file`] records for `wine` and the Prefix as they are now.
fn prefix_wine_note(prefix: &Path, wine: &Path, inf: i64) -> String {
    let loader = fs::canonicalize(wine).unwrap_or_else(|_| wine.to_owned());
    let mut doc = toml_edit::DocumentMut::new();
    doc.insert("loader", toml_edit::value(loader.display().to_string()));
    doc.insert("inf", toml_edit::value(inf));
    doc.insert(
        "timestamp",
        toml_edit::value(update_timestamp(prefix).unwrap_or(0)),
    );
    doc.to_string()
}

/// Whether Wine would update the Prefix for this Runtime before it ran anything in it:
/// the Prefix's `.update-timestamp` does not hold the time of the Runtime's `wine.inf`, as Wine
/// compares them. A Prefix whose updates were switched off (`disable`) and a Runtime without a
/// `wine.inf` where Wine keeps it are taken as current; so is a Prefix this very Wine was brought
/// up to by [`update_prefix`] and that has not changed since, should Wine have found its
/// `wine.inf` elsewhere than ya-line does, so that no start updates it again and again.
fn wine_update_due(environment: &Environment, wine: &Path) -> bool {
    let prefix = environment.prefix();
    let Some(time) = wine_inf_time(wine) else {
        return false;
    };
    let Some(stamp) = update_timestamp(&prefix) else {
        return false;
    };
    if stamp == time {
        return false;
    }
    let noted = fs::read_to_string(prefix_wine_file(environment)).unwrap_or_default();
    noted != prefix_wine_note(&prefix, wine, time)
}

/// Brings an existing Prefix up to the selected Runtime, as Wine does by itself in the first
/// program it runs there, but now, before the steps after this one are checked again, and with an
/// empty home, as when the Prefix was made: updating it, Wine would link its empty personal
/// folders to the Host's, which only the Shared folders decide. Then it notes the Wine it brought
/// the Prefix up to ([`prefix_wine_file`]). [`UPDATE_BEGUN`] is there from before the first change
/// until all this is done.
///
/// As it boots, `wineboot --init`, Wine updates a Prefix that holds another Wine's time. One to
/// repair, or whose update did not finish, may hold this Wine's time already, and Wine updates it
/// only when told to, `--init --update`. `--update` alone would also start what the Prefix registers
/// to start with Windows, which may be the application.
fn update_prefix(cx: &Context<'_>, prefix: &Path) -> Result<(), Failure> {
    let wine = cx.wine()?.to_owned();
    let begun = prefix.join(UPDATE_BEGUN);
    let wineboot: &[&str] = if cx.repair || begun.exists() {
        &["wineboot", "--init", "--update"]
    } else {
        &["wineboot", "--init"]
    };
    let home = prefix.join(".ya-line-home");
    // Places named by where they are in the Prefix: a reason goes into logs and reports.
    let fail = |what: &str, e: std::io::Error| {
        Failure::new(
            codes::PROVISION_PREFIX_FAILED,
            format!("{what} in the Prefix: {}", e.kind()),
        )
    };
    fs::File::create(&begun)
        .and_then(|mark| mark.sync_all())
        .map_err(|e| fail("the update's mark", e))?;
    fs::create_dir_all(&home).map_err(|e| fail("the empty home", e))?;
    let result = (|| {
        let mut command = cx.wine_command(prefix, "mscoree,mshtml=")?;
        command.env("HOME", &home).args(wineboot);
        for name in HOST_FOLDER_VARIABLES {
            command.env_remove(name);
        }
        let status = run(
            command,
            prefix,
            PREFIX_TIMEOUT,
            codes::PROVISION_PREFIX_FAILED,
        )?;
        if !status.success() {
            return Err(Failure::new(
                codes::PROVISION_PREFIX_FAILED,
                format!("{} failed ({status})", wineboot.join(" ")),
            ));
        }
        wait_until_written(prefix, codes::PROVISION_PREFIX_FAILED)
    })();
    // The empty home goes whatever happened; one a run cut short left goes at the next start.
    let removed = fs::remove_dir_all(&home);
    result?;
    removed.map_err(|e| fail("the empty home", e))?;
    if let Some(inf) = wine_inf_time(&wine) {
        crate::environment::write_atomically(
            &prefix_wine_file(&cx.environment),
            &prefix_wine_note(prefix, &wine, inf),
        )?;
    }
    fs::remove_file(&begun).map_err(|e| fail("the update's mark", e))
}

/// Turns any link from the new Prefix's personal folders to a place outside it into a folder of
/// the Prefix: a second guard, should a Wine find the Host's folders by another way than the home
/// directory.
fn keep_folders_inside(prefix: &Path) -> Result<(), Failure> {
    let fail = |path: &Path, e: std::io::Error| {
        Failure::new(
            codes::PROVISION_PREFIX_FAILED,
            format!("{}: {e}", path.display()),
        )
    };
    let users = prefix.join("drive_c/users");
    let Ok(profiles) = fs::read_dir(&users) else {
        return Ok(());
    };
    for profile in profiles.filter_map(Result::ok) {
        let Ok(folders) = fs::read_dir(profile.path()) else {
            continue;
        };
        for folder in folders.filter_map(Result::ok) {
            let path = folder.path();
            let Ok(target) = fs::read_link(&path) else {
                continue;
            };
            let target = if target.is_absolute() {
                target
            } else {
                profile.path().join(target)
            };
            if !target.starts_with(prefix) {
                fs::remove_file(&path).map_err(|e| fail(&path, e))?;
                fs::create_dir(&path).map_err(|e| fail(&path, e))?;
            }
        }
    }
    Ok(())
}

/// Removes the Prefixes interrupted runs were making, after ending what still runs in them. Their
/// programs are found in the process table by the temporary Prefix's name, so that one which has
/// not made its directory yet is ended too; the search is repeated until it finds nothing, since a
/// program that was just starting can make its directory after it has been removed.
pub(crate) fn remove_partial_prefixes(environment: &Environment) {
    let start = environment.dir.join(PARTIAL_PREFIX);
    for _ in 0..10 {
        let processes = procs::members_of_prefixes_starting(&start);
        let dirs: Vec<PathBuf> = fs::read_dir(&environment.dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|e| e.file_name().to_string_lossy().starts_with(PARTIAL_PREFIX))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        if processes.is_empty() && dirs.is_empty() {
            return;
        }
        kill_and_wait(|| procs::members_of_prefixes_starting(&start));
        for dir in dirs {
            remove_partial_prefix(&dir);
        }
        // A program that was starting when it was looked for shows itself in this time.
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Removes a half-made Prefix, in which nothing runs any more, and the folder of its server.
fn remove_partial_prefix(partial: &Path) {
    remove_server_folder(partial);
    let _ = fs::remove_dir_all(partial);
}

/// The folder Wine keeps a Prefix's server in, in `/tmp`, named by the Prefix's device and inode as
/// Wine names it.
pub(crate) fn server_folder(prefix: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = fs::metadata(prefix).ok()?;
    let uid = rustix::process::getuid().as_raw();
    Some(PathBuf::from(format!(
        "/tmp/.wine-{uid}/server-{:x}-{:x}",
        meta.dev(),
        meta.ino()
    )))
}

/// Removes the folder of a Prefix's server, which Wine leaves, and Wine's own folder for them once
/// it holds none: for a Prefix that is about to go, whose own folder still names it, with nothing
/// running in it.
pub(crate) fn remove_server_folder(prefix: &Path) {
    let Some(server) = server_folder(prefix) else {
        return;
    };
    let _ = fs::remove_dir_all(&server);
    if let Some(parent) = server.parent() {
        let _ = fs::remove_dir(parent);
    }
}

/// Wine's graphics driver is X11 (ADR 0004).
#[derive(Debug)]
pub struct GraphicsStep;

const DRIVERS: &str = r"Software\Wine\Drivers";

impl Step for GraphicsStep {
    fn id(&self) -> &'static str {
        "graphics"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        match cx.environment.user_hive().text(DRIVERS, "Graphics") {
            Some(driver) if driver.eq_ignore_ascii_case("x11") => Check::Satisfied,
            Some(other) => Check::Needed(format!("the graphics driver is {other}")),
            None => Check::Needed("no graphics driver is set".into()),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        cx.set_user_values(&[(DRIVERS, "Graphics", Data::Text("x11"))])
    }
}

/// Wine asks the input method in the input style the settings choose, over-the-spot unless they
/// name another: `InputStyle` under `HKCU\Software\Wine\X11 Driver`. It does not
/// depend on the input method found, so that every look gives the same answer.
#[derive(Debug)]
pub struct InputStep;

const X11_DRIVER: &str = r"Software\Wine\X11 Driver";

/// The input style Wine is to ask for, by the settings; settings that cannot be read are taken to
/// say auto.
fn input_style(cx: &Context<'_>) -> crate::input::Style {
    Config::load(cx.paths).map_or(crate::input::DEFAULT_STYLE, |config| {
        crate::input::style(&config).0
    })
}

impl Step for InputStep {
    fn id(&self) -> &'static str {
        "input"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let wanted = input_style(cx).registry_value();
        match cx.environment.user_hive().text(X11_DRIVER, "InputStyle") {
            Some(style) if style.eq_ignore_ascii_case(wanted) => Check::Satisfied,
            Some(other) => Check::Needed(format!("the input style is {other}, not {wanted}")),
            None => Check::Needed("no input style is set".into()),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let wanted = input_style(cx).registry_value();
        cx.set_user_values(&[(X11_DRIVER, "InputStyle", Data::Text(wanted))])
    }
}

/// Wine's processes see the fonts through ya-line's font configuration, and the Prefix names, for
/// the Windows fonts of Chinese, Japanese, Korean and Thai and for Windows' emoji fonts, the font
/// that stands in for each, chosen from those fonts (`docs/fonts.md`). The choice
/// follows the fonts as they are when Provisioning runs, so it changes as the Host's fonts change.
#[derive(Debug)]
pub struct FontsStep;

/// The fonts ya-line offers for what no font covers, downloaded into the Environment while
/// `fonts.download` is on, when Provisioning makes the Environment ready for the first time
/// (`docs/fonts.md`): an Environment made ready before keeps the offers of `ya-line fonts` and the
/// Launcher's Display tab, so that a newer ya-line never downloads at a start.
#[derive(Debug)]
pub struct FontDownloadsStep;

/// What the font downloads step finds to do.
#[derive(Debug, PartialEq, Eq)]
enum FontDownloads {
    /// Nothing: the setting is off, the Environment was made ready before, every language and
    /// emoji has a font or the offer for it is there, or fontconfig gave nothing to tell by, which
    /// Doctor reports (`host/fonts`).
    Nothing,
    /// These offers, not downloaded yet.
    Offers(Vec<&'static fonts::Offer>),
    /// It cannot tell, and why.
    Unknown(String),
}

impl FontDownloadsStep {
    fn wanted(cx: &Context<'_>) -> FontDownloads {
        Self::wanted_from(cx, || {
            fonts::look_for(&cx.environment.dir, cx.draws_colour())
        })
    }

    /// [`Self::wanted`], with what fontconfig shows Wine's processes from `look`, which is asked
    /// only while the setting is on and the Environment was never made ready.
    fn wanted_from(
        cx: &Context<'_>,
        look: impl FnOnce() -> Result<fonts::Seen, String>,
    ) -> FontDownloads {
        let Ok(config) = Config::load(cx.paths) else {
            return FontDownloads::Unknown("the settings cannot be read".into());
        };
        if config.value(fonts::DOWNLOAD_SETTING) != "true" || cx.environment.stamp_file().exists() {
            return FontDownloads::Nothing;
        }
        let Ok(seen) = look() else {
            return FontDownloads::Nothing;
        };
        let folder = fonts::folder(&cx.environment.dir);
        let offers: Vec<&'static fonts::Offer> = fonts::needed(&seen, cx.draws_colour())
            .into_iter()
            .filter(|offer| !fonts::is_downloaded(&folder, offer))
            .collect();
        if offers.is_empty() {
            FontDownloads::Nothing
        } else {
            FontDownloads::Offers(offers)
        }
    }
}

impl Step for FontDownloadsStep {
    fn id(&self) -> &'static str {
        "font-downloads"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        match Self::wanted(cx) {
            FontDownloads::Nothing => Check::Satisfied,
            FontDownloads::Offers(offers) => {
                let names: Vec<&str> = offers.iter().map(|offer| offer.name).collect();
                Check::Needed(format!("{} to download", names.join(", ")))
            }
            FontDownloads::Unknown(why) => Check::Unknown(why),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, out: &mut Out) -> Result<(), Failure> {
        // Settings that cannot be read fail here with what is wrong with them.
        Config::load(cx.paths)?;
        if let FontDownloads::Offers(offers) = Self::wanted(cx) {
            for offer in offers {
                fonts::fetch(cx.paths, &cx.environment.dir, offer, out)?;
            }
        }
        Ok(())
    }

    fn changes_prefix(&self) -> bool {
        false
    }
}

const REPLACEMENTS: &str = r"Software\Wine\Fonts\Replacements";
/// Where Wine registers the fonts it found on the Host: under `HKEY_LOCAL_MACHINE`, and under
/// `HKEY_CURRENT_USER`.
const REGISTERED_FONTS: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
const EXTERNAL_FONTS: &str = r"Software\Wine\Fonts\External Fonts";

/// The fonts Wine registered that it is not shown ([`fonts::is_hidden`]), by key and value name.
/// None where fontconfig shows it the Host's own directories all the same: one removed would be
/// registered again as Wine next starts, which may be in the very run that removes it.
fn hidden_registered_fonts(cx: &Context<'_>) -> Vec<(&'static str, String)> {
    let links = fonts::wine_fonts(&cx.environment.dir);
    let mut hidden = Vec::new();
    for (key, hive) in [
        (REGISTERED_FONTS, cx.environment.system_hive()),
        (EXTERNAL_FONTS, cx.environment.user_hive()),
    ] {
        for (name, value) in hive.values(key) {
            let Value::Text(data) = value else { continue };
            if fonts::is_hidden(data, &links) {
                hidden.push((key, name.to_owned()));
            }
        }
    }
    if !hidden.is_empty() && !fonts::shows_links_alone(&cx.environment.dir) {
        hidden.clear();
    }
    hidden
}

impl Step for FontsStep {
    fn id(&self) -> &'static str {
        "fonts"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let file = fonts::scope_file(&cx.environment.dir);
        match fs::read_to_string(&file) {
            Ok(text) if text == fonts::configuration(&cx.environment.dir, cx.draws_colour()) => {}
            Ok(_) => return Check::Needed("the font configuration is out of date".into()),
            Err(_) => return Check::Needed("there is no font configuration".into()),
        }
        // Without fontconfig's answers there is nothing to link or name; Doctor says why.
        let linked = fonts::fonts_linked(&cx.environment.dir, cx.draws_colour());
        if linked == Ok(false) {
            return Check::Needed("the fonts changed".into());
        }
        let hidden = hidden_registered_fonts(cx);
        if !hidden.is_empty() {
            return Check::Needed(format!("Wine keeps {} fonts it is not shown", hidden.len()));
        }
        if linked.is_err() {
            return Check::Satisfied;
        }
        let Ok(seen) = fonts::look_for(&cx.environment.dir, cx.draws_colour()) else {
            return Check::Satisfied;
        };
        let wanted = fonts::replacements(&seen);
        let hive = cx.environment.user_hive();
        for name in fonts::managed() {
            if hive.text(REPLACEMENTS, name) != wanted.get(name).map(String::as_str) {
                return Check::Needed(format!("the font that stands in for {name} changed"));
            }
        }
        Check::Satisfied
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        fonts::prepare(&cx.environment.dir, cx.draws_colour())?;
        let hidden = hidden_registered_fonts(cx);
        let Ok(seen) = fonts::look_for(&cx.environment.dir, cx.draws_colour()) else {
            return remove_registered(cx, &hidden);
        };
        let wanted = fonts::replacements(&seen);
        let hive = cx.environment.user_hive();
        // What differs: a value to set, or one there that no font stands in for any more.
        let values: Vec<(&str, Option<&str>)> = fonts::managed()
            .into_iter()
            .map(|name| (name, wanted.get(name).map(String::as_str)))
            .filter(|(name, data)| hive.text(REPLACEMENTS, name) != *data)
            .filter(|(name, data)| data.is_some() || hive.value(REPLACEMENTS, name).is_some())
            .collect();
        let mut sections: Vec<RegSection<'_>> = Vec::new();
        if !values.is_empty() {
            sections.push((format!(r"HKEY_CURRENT_USER\{REPLACEMENTS}"), values));
        }
        for (key, root) in [
            (REGISTERED_FONTS, "HKEY_LOCAL_MACHINE"),
            (EXTERNAL_FONTS, "HKEY_CURRENT_USER"),
        ] {
            let removed: Vec<(&str, Option<&str>)> = hidden
                .iter()
                .filter(|(k, _)| *k == key)
                .map(|(_, name)| (name.as_str(), None))
                .collect();
            if !removed.is_empty() {
                sections.push((format!(r"{root}\{key}"), removed));
            }
        }
        if sections.is_empty() {
            return Ok(());
        }
        import_values(cx, &sections)
    }
}

/// Removes the fonts Wine registered that ya-line's configuration keeps from it, when fontconfig
/// gave nothing to name replacements by.
fn remove_registered(cx: &Context<'_>, hidden: &[(&'static str, String)]) -> Result<(), Failure> {
    let mut sections: Vec<RegSection<'_>> = Vec::new();
    for (key, root) in [
        (REGISTERED_FONTS, "HKEY_LOCAL_MACHINE"),
        (EXTERNAL_FONTS, "HKEY_CURRENT_USER"),
    ] {
        let removed: Vec<(&str, Option<&str>)> = hidden
            .iter()
            .filter(|(k, _)| *k == key)
            .map(|(_, name)| (name.as_str(), None))
            .collect();
        if !removed.is_empty() {
            sections.push((format!(r"{root}\{key}"), removed));
        }
    }
    if sections.is_empty() {
        return Ok(());
    }
    import_values(cx, &sections)
}

/// A string of a `.reg` file, quoted.
fn reg_quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// One key of a `.reg` file, named with its root, and its values: data to set, or `None` to remove
/// the value; the default value by the empty name. A key named with a `-` before its root and no
/// values is removed, with everything under it.
type RegSection<'a> = (String, Vec<(&'a str, Option<&'a str>)>);

/// The text of a `.reg` file that, in each key named with its root, sets the values that have data
/// and removes those that have none.
fn reg_file(sections: &[RegSection<'_>]) -> String {
    let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
    for (key, values) in sections {
        text.push_str(&format!("\r\n[{key}]\r\n"));
        for (name, data) in values {
            let data = data.map_or_else(|| "-".to_owned(), reg_quoted);
            // A key's default value has no name: `@`.
            let name = if name.is_empty() {
                "@".to_owned()
            } else {
                reg_quoted(name)
            };
            text.push_str(&format!("{name}={data}\r\n"));
        }
    }
    text
}

/// Where [`InPrefix`] puts files: a folder of ya-line's own in the Prefix's temporary folder, and
/// the same folder as the Prefix's programs name it.
const IN_PREFIX_DIR: &str = "drive_c/windows/temp/ya-line";
const IN_PREFIX_WINDOWS: &str = r"C:\windows\temp\ya-line";

/// A file put on the Prefix's drive C: for a Windows program that provisioning runs, which is
/// given the file's path on that drive; the file is removed again when this is dropped. The Prefix
/// has no drive for the Host's own tree (`docs/folders.md`), so a path outside the Prefix reaches a
/// program only as a `\\?\unix\` path, and not every program can use one: LINE's installer ends
/// at once with exit status 2 when it is started by one.
#[derive(Debug)]
struct InPrefix {
    file: PathBuf,
    windows: String,
}

impl InPrefix {
    /// `bytes` written to `name` in the folder.
    fn write(prefix: &Path, name: &str, bytes: &[u8]) -> std::io::Result<Self> {
        let placed = Self::at(prefix, name)?;
        fs::write(&placed.file, bytes)?;
        Ok(placed)
    }

    /// `from` as `name` in the folder: a link to it where both are on one filesystem, as an
    /// installer is tens of megabytes, and a copy where they are not.
    fn place(prefix: &Path, from: &Path, name: &str) -> std::io::Result<Self> {
        let placed = Self::at(prefix, name)?;
        if fs::hard_link(from, &placed.file).is_err() {
            fs::copy(from, &placed.file)?;
        }
        Ok(placed)
    }

    fn at(prefix: &Path, name: &str) -> std::io::Result<Self> {
        let dir = prefix.join(IN_PREFIX_DIR);
        fs::create_dir_all(&dir)?;
        let file = dir.join(name);
        // One a killed run left behind is replaced.
        match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        Ok(Self {
            file,
            windows: format!("{IN_PREFIX_WINDOWS}\\{name}"),
        })
    }

    /// The file's path as the Prefix's programs name it.
    fn windows(&self) -> &str {
        &self.windows
    }
}

impl Drop for InPrefix {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
    }
}

/// Sets, and removes where the data is `None`, values of keys named with their roots, through Wine
/// in one `reg import`, and waits until they are written out.
fn import_values(cx: &Context<'_>, sections: &[RegSection<'_>]) -> Result<(), Failure> {
    let prefix = cx.environment.prefix();
    // UTF-16 with its byte order mark, as Windows' registry editor writes it.
    let mut bytes = vec![0xFF, 0xFE];
    for unit in reg_file(sections).encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let placed = InPrefix::write(&prefix, "import.reg", &bytes).map_err(|e| {
        Failure::new(
            codes::PROVISION_REGISTRY_FAILED,
            format!("the values to import could not be written: {}", e.kind()),
        )
    })?;
    let mut command = cx.wine_command(&prefix, "")?;
    command.args(["reg", "import", placed.windows()]);
    let status = run(
        command,
        &prefix,
        REGISTRY_TIMEOUT,
        codes::PROVISION_REGISTRY_FAILED,
    );
    drop(placed);
    let status = status?;
    if !status.success() {
        return Err(Failure::new(
            codes::PROVISION_REGISTRY_FAILED,
            format!("reg import failed ({status})"),
        ));
    }
    wait_until_written(&prefix, codes::PROVISION_REGISTRY_FAILED)
}

/// The libraries the App profile has Wine load in their own way for some of the application's
/// programs (`docs/app-profile.md`): a value of
/// `HKCU\Software\Wine\AppDefaults\<image>\DllOverrides` for each, which applies to that program
/// alone. The Environment records the values ya-line set, in `dll-overrides`, so that one the
/// profile no longer names goes and nothing else does: a value of the user's own, or one for
/// another program, is left alone.
#[derive(Debug)]
pub struct DllOverridesStep;

const APP_DEFAULTS: &str = r"Software\Wine\AppDefaults";

/// The key of a program's library overrides, under `HKEY_CURRENT_USER`.
fn overrides_key(image: &str) -> String {
    format!(r"{APP_DEFAULTS}\{image}\DllOverrides")
}

/// The file of the Environment that records the overrides ya-line set: a line `image<TAB>library`
/// each.
pub fn overrides_record(environment_dir: &Path) -> PathBuf {
    environment_dir.join("dll-overrides")
}

/// The overrides ya-line set, as recorded, by program and library; none when nothing is recorded.
fn recorded_overrides(environment_dir: &Path) -> Vec<(String, String)> {
    fs::read_to_string(overrides_record(environment_dir))
        .map(|text| {
            text.lines()
                .filter_map(|line| line.split_once('\t'))
                .filter(|(image, dll)| !image.is_empty() && !dll.is_empty())
                .map(|(image, dll)| (image.to_owned(), dll.to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// Records `overrides` as the ones ya-line set.
fn record_overrides<'a>(
    environment_dir: &Path,
    overrides: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<(), Failure> {
    let mut lines: Vec<String> = overrides
        .into_iter()
        .map(|(image, dll)| format!("{image}\t{dll}\n"))
        .collect();
    lines.sort();
    lines.dedup();
    crate::environment::write_atomically(&overrides_record(environment_dir), &lines.concat())
}

/// Whether the profile names this program's library.
fn names(wanted: &[DllOverride], image: &str, dll: &str) -> bool {
    wanted
        .iter()
        .any(|o| o.image.eq_ignore_ascii_case(image) && o.dll.eq_ignore_ascii_case(dll))
}

/// What the Prefix needs for its overrides to be as `wanted` says, given the ones `recorded`: the
/// first override that is missing or another order, or a recorded one the profile no longer names
/// that is still set. `None` when nothing is needed.
fn overrides_needed(
    hive: &Hive,
    wanted: &[DllOverride],
    recorded: &[(String, String)],
) -> Option<String> {
    for o in wanted {
        let key = overrides_key(&o.image);
        match hive.value(&key, &o.dll) {
            Some(Value::Text(order)) if order.eq_ignore_ascii_case(o.order.registry_value()) => {}
            Some(Value::Text(order)) => {
                return Some(format!(
                    "Wine loads {} for {} as {order:?}, not {}",
                    o.dll,
                    o.image,
                    o.order.name()
                ));
            }
            Some(_) => {
                return Some(format!(
                    "the override of {} for {} is not text",
                    o.dll, o.image
                ));
            }
            None => return Some(format!("{} has no override of {}", o.image, o.dll)),
        }
    }
    recorded
        .iter()
        .find(|(image, dll)| {
            !names(wanted, image, dll) && hive.value(&overrides_key(image), dll).is_some()
        })
        .map(|(image, dll)| format!("{image} keeps an override of {dll} that ya-line set earlier"))
}

/// The `.reg` sections that set each of `wanted` and remove each recorded override the profile no
/// longer names that `hive` still holds: removing one that is not there would make its key.
fn override_sections<'a>(
    hive: &Hive,
    wanted: &'a [DllOverride],
    recorded: &'a [(String, String)],
) -> Vec<RegSection<'a>> {
    let mut sections: Vec<RegSection<'a>> = Vec::new();
    let mut add = |image: &str, dll: &'a str, data: Option<&'a str>| {
        let key = format!(r"HKEY_CURRENT_USER\{}", overrides_key(image));
        match sections
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&key))
        {
            Some((_, values)) => values.push((dll, data)),
            None => sections.push((key, vec![(dll, data)])),
        }
    };
    for o in wanted {
        add(&o.image, &o.dll, Some(o.order.registry_value()));
    }
    for (image, dll) in recorded {
        if !names(wanted, image, dll) && hive.value(&overrides_key(image), dll).is_some() {
            add(image, dll, None);
        }
    }
    sections
}

impl Step for DllOverridesStep {
    fn id(&self) -> &'static str {
        "dll-overrides"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let recorded = recorded_overrides(&cx.environment.dir);
        match overrides_needed(
            &cx.environment.user_hive(),
            &cx.profile.dll_overrides,
            &recorded,
        ) {
            None => Check::Satisfied,
            Some(why) => Check::Needed(why),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let dir = cx.environment.dir.clone();
        let wanted = cx.profile.dll_overrides.clone();
        let recorded = recorded_overrides(&dir);
        let sections = override_sections(&cx.environment.user_hive(), &wanted, &recorded);
        if sections.is_empty() {
            // Nothing to set: what the record still names is gone from the Prefix already.
            return if recorded.is_empty() {
                Ok(())
            } else {
                record_overrides(&dir, std::iter::empty())
            };
        }
        // What is about to be set is recorded first, beside what was, so that a run cut short
        // leaves no value of ya-line's that it would not know as its own.
        record_overrides(
            &dir,
            wanted
                .iter()
                .map(|o| (o.image.as_str(), o.dll.as_str()))
                .chain(recorded.iter().map(|(i, d)| (i.as_str(), d.as_str()))),
        )?;
        import_values(cx, &sections)?;
        record_overrides(
            &dir,
            wanted.iter().map(|o| (o.image.as_str(), o.dll.as_str())),
        )
    }
}

/// The Windows Runtime classes the application asks for when it sends a video as a video message
/// (`docs/runtime.md`): while the selected Runtime serves them (`video-messages`), each
/// is registered in the Prefix for 64-bit programs and for 32-bit ones, under
/// `HKLM\Software\Microsoft\WindowsRuntime\ActivatableClassId`, as Wine registers the classes of its
/// own libraries. Wine does that when it makes a Prefix or brings one up to another Wine; a Prefix
/// another of ya-line's Runtimes made, which Wine did not bring up to this one, as for a Runtime of
/// the same release whose `wine.inf` has the same time, lacks them, and ya-line writes them, each
/// key with its mark. On a Runtime without the classes, every key of theirs goes, whoever wrote it:
/// Wine 11.21 registers none of them, so a key of theirs came from a patched Runtime, most often
/// from Wine as it brought the Prefix up to one, and a Rollback leaves it, as the plain library
/// neither writes nor removes it. Wine's registrations of other classes stay.
#[derive(Debug)]
pub struct WinRtClassesStep;

/// The libraries that serve the classes, named in both views as Wine names them: a 32-bit
/// program's `system32` is the Prefix's `syswow64`.
const STORAGE_LIBRARY: &str = r"C:\windows\system32\windows.storage.dll";
const MEDIA_LIBRARY: &str = r"C:\windows\system32\windows.media.dll";

/// The classes, by the names the application asks for them by, each with the library that serves
/// it: the file, the clip and the composition that makes its picture; the decoder, the transform
/// and the bitmap that read the picture; the folder, the encoder and its options that save it; and
/// the profile and properties the video is encoded to. `Windows.Media.Transcoding.MediaTranscoder`,
/// which encodes it, is not among them: Wine 11.21 registers it itself, with `windows.media.dll`.
pub const VIDEO_CLASSES: [(&str, &str); 15] = [
    ("Windows.Storage.StorageFile", STORAGE_LIBRARY),
    ("Windows.Media.Editing.MediaClip", STORAGE_LIBRARY),
    ("Windows.Media.Editing.MediaComposition", STORAGE_LIBRARY),
    ("Windows.Graphics.Imaging.BitmapDecoder", STORAGE_LIBRARY),
    ("Windows.Graphics.Imaging.BitmapTransform", STORAGE_LIBRARY),
    ("Windows.Graphics.Imaging.SoftwareBitmap", STORAGE_LIBRARY),
    ("Windows.Storage.StorageFolder", STORAGE_LIBRARY),
    ("Windows.Graphics.Imaging.BitmapEncoder", STORAGE_LIBRARY),
    (
        "Windows.Graphics.Imaging.BitmapPropertySet",
        STORAGE_LIBRARY,
    ),
    ("Windows.Graphics.Imaging.BitmapTypedValue", STORAGE_LIBRARY),
    (
        "Windows.Media.MediaProperties.MediaEncodingProfile",
        MEDIA_LIBRARY,
    ),
    (
        "Windows.Media.MediaProperties.VideoEncodingProperties",
        MEDIA_LIBRARY,
    ),
    (
        "Windows.Media.MediaProperties.AudioEncodingProperties",
        MEDIA_LIBRARY,
    ),
    (
        "Windows.Media.MediaProperties.ContainerEncodingProperties",
        MEDIA_LIBRARY,
    ),
    (
        "Windows.Media.MediaProperties.MediaPropertySet",
        MEDIA_LIBRARY,
    ),
];

/// Where Windows Runtime classes are registered under `HKEY_LOCAL_MACHINE`, for 64-bit programs and
/// for 32-bit ones.
pub const CLASS_VIEWS: [&str; 2] = [
    r"Software\Microsoft\WindowsRuntime\ActivatableClassId",
    r"Software\Wow6432Node\Microsoft\WindowsRuntime\ActivatableClassId",
];

/// The value that marks a class's key as one ya-line wrote, and its data: for a person who reads the
/// registry, as the step removes the keys whoever wrote them.
const CLASS_MARK: (&str, &str) = ("ya-line", "video-messages");

/// What the machine hive `hive` needs, as `.reg` sections, for the classes to be registered while
/// `wanted`, or otherwise for no key of theirs to be left, whoever wrote it; none when it is so. A
/// class registered with another library is registered again, with the mark.
fn class_changes(hive: &Hive, wanted: bool) -> Vec<RegSection<'static>> {
    let mut sections = Vec::new();
    for root in CLASS_VIEWS {
        for (class, library) in VIDEO_CLASSES {
            let key = format!(r"{root}\{class}");
            if wanted {
                if !hive
                    .text(&key, "DllPath")
                    .is_some_and(|path| path.eq_ignore_ascii_case(library))
                {
                    sections.push((
                        format!(r"HKEY_LOCAL_MACHINE\{key}"),
                        vec![
                            ("DllPath", Some(library)),
                            (CLASS_MARK.0, Some(CLASS_MARK.1)),
                        ],
                    ));
                }
            } else if hive.has_key(&key) {
                sections.push((format!(r"-HKEY_LOCAL_MACHINE\{key}"), Vec::new()));
            }
        }
    }
    sections
}

impl Step for WinRtClassesStep {
    fn id(&self) -> &'static str {
        "winrt-classes"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let wanted = cx.sends_video_messages();
        if class_changes(&cx.environment.system_hive(), wanted).is_empty() {
            Check::Satisfied
        } else if wanted {
            Check::Needed("the Prefix does not register the classes of video messages".into())
        } else {
            Check::Needed(
                "the Prefix registers classes of video messages the Runtime does not have".into(),
            )
        }
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let changes = class_changes(&cx.environment.system_hive(), cx.sends_video_messages());
        if changes.is_empty() {
            return Ok(());
        }
        import_values(cx, &changes)
    }
}

/// The Prefix's DPI is the scale the settings name, or ya-line's guess at what the desktop wants
/// (`docs/scale.md`): `LogPixels` under `HKCU\Control Panel\Desktop`.
#[derive(Debug)]
pub struct ScaleStep;

const DESKTOP: &str = r"Control Panel\Desktop";

/// The DPI the Prefix is to have, by the settings, else by the guess made once for this run;
/// settings that cannot be read are taken to say auto. `None` when nothing is known, as without
/// an X display to ask (`ya-line provision` over SSH): the Prefix keeps the DPI it has.
fn scale_dpi(cx: &Context<'_>) -> Option<u32> {
    let chosen = Config::load(cx.paths)
        .ok()
        .and_then(|config| crate::scale::chosen(&config));
    let percent = match chosen {
        Some(percent) => percent,
        None => {
            let guess = cx.scale_guess.get_or_init(crate::scale::guess_now);
            if guess.source == crate::scale::Source::Unavailable {
                return None;
            }
            guess.percent
        }
    };
    Some(crate::scale::log_pixels(percent))
}

impl Step for ScaleStep {
    fn id(&self) -> &'static str {
        "scale"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let hive = cx.environment.user_hive();
        let have = match hive.value(DESKTOP, "LogPixels") {
            Some(Value::Number(dpi)) => Some(*dpi),
            _ => None,
        };
        match (scale_dpi(cx), have) {
            (Some(wanted), Some(dpi)) if dpi == wanted => Check::Satisfied,
            (Some(wanted), Some(dpi)) => Check::Needed(format!("the DPI is {dpi}, not {wanted}")),
            // Nothing is known: the Prefix keeps what it has.
            (None, Some(_)) => Check::Satisfied,
            (_, None) => Check::Needed("no DPI is set".into()),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let wanted = scale_dpi(cx).unwrap_or(crate::scale::BASE_DPI);
        cx.set_user_values(&[(DESKTOP, "LogPixels", Data::Number(wanted))])
    }
}

/// Wine hands the links the application opens to ya-line's handler, which hands them to the
/// Supervisor (`docs/handoff.md`): the handler is written, and Wine's browser list,
/// `Browsers` and `Mailers` under `HKCU\Software\Wine\WineBrowser`, names it alone.
#[derive(Debug)]
pub struct HandoffStep;

const WINE_BROWSER: &str = r"Software\Wine\WineBrowser";

impl Step for HandoffStep {
    fn id(&self) -> &'static str {
        "handoff"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        use std::os::unix::fs::PermissionsExt as _;
        let handler = crate::handoff::handler(cx.paths);
        // A path Wine's list cannot hold leaves the list as Wine has it; Doctor says so.
        let Some(entry) = crate::handoff::list_entry(&handler) else {
            return Check::Satisfied;
        };
        let text = crate::handoff::handler_text(&crate::control::copy_path(cx.paths));
        let runnable = fs::metadata(&handler).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
        if fs::read_to_string(&handler).ok().as_deref() != Some(text.as_str()) || !runnable {
            return Check::Needed("ya-line's handler of links is missing or out of date".into());
        }
        let hive = cx.environment.user_hive();
        for name in ["Browsers", "Mailers"] {
            if hive.text(WINE_BROWSER, name) != Some(entry.as_str()) {
                return Check::Needed(format!(
                    "Wine's {name} list does not name ya-line's handler"
                ));
            }
        }
        if !file_type_changes(&cx.environment.system_hive(), file_mode(cx)).is_empty() {
            return Check::Needed(
                "the file types ya-line opens on the Host are not as the settings say".into(),
            );
        }
        Check::Satisfied
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        use std::os::unix::fs::PermissionsExt as _;
        let handler = crate::handoff::handler(cx.paths);
        let Some(entry) = crate::handoff::list_entry(&handler) else {
            return Ok(());
        };
        let text = crate::handoff::handler_text(&crate::control::copy_path(cx.paths));
        let unwritable = |what: &str, e: std::io::Error| {
            Failure::new(
                codes::PROVISION_ENVIRONMENT_UNWRITABLE,
                format!(
                    "ya-line's handler of links could not be {what}: {}",
                    e.kind()
                ),
            )
        };
        if let Some(dir) = handler.parent() {
            fs::create_dir_all(dir).map_err(|e| unwritable("written", e))?;
        }
        crate::environment::write_atomically(&handler, &text)?;
        fs::set_permissions(&handler, fs::Permissions::from_mode(0o755))
            .map_err(|e| unwritable("made runnable", e))?;
        cx.set_user_values(&[
            (WINE_BROWSER, "Browsers", Data::Text(&entry)),
            (WINE_BROWSER, "Mailers", Data::Text(&entry)),
        ])?;
        let changes = file_type_changes(&cx.environment.system_hive(), file_mode(cx));
        if changes.is_empty() {
            return Ok(());
        }
        import_values(cx, &changes)
    }
}

/// How files the application opens are opened, as the settings say; settings that cannot be read
/// are taken to say the default.
fn file_mode(cx: &Context<'_>) -> crate::handoff::FileMode {
    Config::load(cx.paths).map_or(crate::handoff::FileMode::Native, |config| {
        crate::handoff::FileMode::from_setting(&config.value(crate::handoff::FILES_SETTING))
    })
}

/// The classes of the Prefix, where Wine looks a file type up: its classes root is the machine's
/// classes alone, with no user's classes over them as Windows has.
const CLASSES: &str = r"Software\Classes";

/// What the machine hive `hive` needs for the file types ya-line opens on the Host to be as `mode`
/// says, as `.reg` sections; none when they are. While files open natively, each type of
/// [`crate::handoff::FILE_TYPES`] that names no class names ya-line's, which opens a file with Wine's
/// browser helper; a type Wine or the user registered a program for keeps it. Otherwise each type
/// that names ya-line's class names none again, its other values kept, and the class goes.
fn file_type_changes(
    hive: &crate::registry::Hive,
    mode: crate::handoff::FileMode,
) -> Vec<RegSection<'static>> {
    use crate::handoff::{FILE_CLASS, FILE_COMMAND, FILE_TYPES, FileMode};
    let class = format!(r"{CLASSES}\{FILE_CLASS}");
    let class_command = format!(r"{class}\shell\open\command");
    let mut sections = Vec::new();
    for extension in FILE_TYPES {
        let key = format!(r"{CLASSES}\.{extension}");
        let named = hive.text(&key, "");
        match mode {
            FileMode::Native if named.is_none_or(str::is_empty) => sections.push((
                format!(r"HKEY_LOCAL_MACHINE\{key}"),
                vec![("", Some(FILE_CLASS))],
            )),
            FileMode::Wine if named == Some(FILE_CLASS) => {
                sections.push((format!(r"HKEY_LOCAL_MACHINE\{key}"), vec![("", None)]));
            }
            _ => {}
        }
    }
    let command = hive.text(&class_command, "");
    match mode {
        FileMode::Native if command != Some(FILE_COMMAND) => sections.push((
            format!(r"HKEY_LOCAL_MACHINE\{class_command}"),
            vec![("", Some(FILE_COMMAND))],
        )),
        // A hive keeps a key with values, not the keys above it that hold none.
        FileMode::Wine if command.is_some() || hive.has_key(&class) => {
            sections.push((format!(r"-HKEY_LOCAL_MACHINE\{class}"), vec![]));
        }
        _ => {}
    }
    sections
}

/// The Prefix's Shared folders are as the settings say (`docs/folders.md`): no drive
/// exposes the Host's root and Wine's shell lists no `/` among its places; Windows' personal folders
/// are links to the Host's user directories while shared, folders of the Prefix's own otherwise;
/// each folder shared as a drive has its drive.
#[derive(Debug)]
pub struct FoldersStep;

/// The Shared folders as the settings name them and the Host has them.
fn shared_folders<'a>(cx: &'a Context<'_>) -> &'a [crate::folders::Folder] {
    cx.folders.get_or_init(|| {
        let config = Config::load(cx.paths).ok();
        let host = crate::folders::host_dirs();
        crate::folders::folders_within(FOLDERS_TIMEOUT, config.as_ref(), &host)
    })
}

impl Step for FoldersStep {
    fn id(&self) -> &'static str {
        "folders"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let prefix = cx.environment.prefix();
        // Before the Prefix is made there is nothing to look at, and all to do once it is.
        if !prefix.join("system.reg").is_file() {
            return Check::Needed("the Prefix does not exist yet".into());
        }
        let changes = crate::folders::changes(&cx.environment.dir, &prefix, shared_folders(cx));
        if let Some(change) = changes.first() {
            return Check::Needed(match changes.len() {
                1 => change.to_string(),
                n => format!("{change}, and {} more", n - 1),
            });
        }
        let hive = cx.environment.system_hive();
        if crate::folders::UNIX_ROOT_KEYS
            .iter()
            .any(|key| hive.has_key(key))
        {
            return Check::Needed("Wine's shell lists the Host's root among its places".into());
        }
        Check::Satisfied
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let prefix = cx.environment.prefix();
        let folders = shared_folders(cx);
        let changes = crate::folders::changes(&cx.environment.dir, &prefix, folders);
        crate::folders::apply(&cx.environment.dir, &prefix, folders, &changes).map_err(|e| {
            Failure::new(
                codes::PROVISION_ENVIRONMENT_UNWRITABLE,
                format!("the Shared folders could not be set up: {e}"),
            )
        })?;
        let hive = cx.environment.system_hive();
        // `[-KEY]` removes the key with everything under it; both copies go in one import.
        let keys: Vec<RegSection<'_>> = crate::folders::UNIX_ROOT_KEYS
            .iter()
            .filter(|key| hive.has_key(key))
            .map(|key| (format!(r"-HKEY_LOCAL_MACHINE\{key}"), Vec::new()))
            .collect();
        if !keys.is_empty() {
            import_values(cx, &keys)?;
        }
        Ok(())
    }
}

/// The application is installed as its App profile says.
#[derive(Debug)]
pub struct ApplicationStep;

impl Step for ApplicationStep {
    fn id(&self) -> &'static str {
        "application"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let env = &cx.environment;
        if env.entry(&cx.profile).is_none() {
            return Check::Needed(format!("{} is not installed", cx.profile.name));
        }
        if env.installed_version(&cx.profile).is_none() {
            return Check::Needed(format!("{}'s version cannot be read", cx.profile.name));
        }
        // The installer's files can be there although it did not finish: it failed after
        // writing them, or the run was interrupted before its end was recorded.
        if installed_profile(env).as_deref() != Some(cx.profile.id.as_str()) {
            return Check::Needed(format!(
                "no install of {} is recorded as complete",
                cx.profile.name
            ));
        }
        Check::Satisfied
    }

    /// Runs the installer, the one kept since the install or one downloaded now. Repair runs it
    /// whatever the check says; the kept one only while the application is still the version it
    /// installed, as the install record says: an application that has updated itself since, as
    /// LINE does, gets the installer the server serves now, so that Repair does not take its
    /// program files back to an older version under data a newer one may have changed.
    fn apply(&self, cx: &mut Context<'_>, out: &mut Out) -> Result<(), Failure> {
        let installer = &cx.profile.installer;
        let downloads = cx.paths.downloads().join(&cx.profile.id);
        if cx.repair {
            let recorded = installed_text(&cx.environment, "version");
            if recorded.is_none() || recorded != cx.environment.installed_version(&cx.profile) {
                installer::forget_kept(installer, &downloads);
            }
        }
        let fetched = installer::fetch(installer, &downloads, out)?;
        let mut progress = Progress::new(progress::Step::Install, 0);
        progress.set(0, out);
        let prefix = cx.environment.prefix();
        // The installer runs with the Prefix's personal folders its own, so that what it writes
        // there, a desktop shortcut first of all, stays out of the Host's folders.
        let unwritable = |e: std::io::Error| {
            Failure::new(
                codes::PROVISION_ENVIRONMENT_UNWRITABLE,
                format!("the Shared folders could not be set aside for the installer: {e}"),
            )
        };
        let detached = crate::folders::detach(&prefix).map_err(unwritable)?;
        let result = installer_status(cx, &prefix, &fetched.path)
            .and_then(|status| {
                if status.success() {
                    Ok(())
                } else {
                    Err(Failure::new(
                        codes::PROVISION_INSTALL_FAILED,
                        format!("the installer of {} ended with {status}", cx.profile.name),
                    ))
                }
            })
            .and_then(|()| wait_until_written(&prefix, codes::PROVISION_INSTALL_FAILED));
        let reattached = crate::folders::reattach(&prefix, &detached).map_err(unwritable);
        if let Err(failure) = result {
            // The kept download may be what failed; the next run fetches it again.
            installer::forget(&fetched);
            return Err(failure);
        }
        reattached?;
        progress.finish(out);
        write_installed(
            &cx.environment,
            &cx.profile.id,
            &installer.url,
            &fetched.sha256,
            cx.environment.installed_version(&cx.profile).as_deref(),
        )
    }
}

/// Runs the installer at `installer`, given its path on the Prefix's drive C:, with the App
/// profile's arguments and time limit, and tells how it ended.
fn installer_status(
    cx: &Context<'_>,
    prefix: &Path,
    installer: &Path,
) -> Result<ExitStatus, Failure> {
    let name = installer
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("installer.exe");
    let placed = InPrefix::place(prefix, installer, name).map_err(|e| {
        Failure::new(
            codes::PROVISION_ENVIRONMENT_UNWRITABLE,
            format!(
                "the installer could not be put into the Prefix: {}",
                e.kind()
            ),
        )
    })?;
    let mut command = cx.wine_command(prefix, "")?;
    command
        .arg(placed.windows())
        .args(&cx.profile.installer.arguments);
    run(
        command,
        prefix,
        cx.profile.installer.timeout,
        codes::PROVISION_INSTALL_FAILED,
    )
}

/// LINE's maintainer-supplied step (ADR 0008): it makes LINE runnable under Wine, which
/// the installed files alone do not, by signing the Runtime's Windows libraries with ya-line's
/// certificate, putting the signed libraries in place of the Prefix's copies of them (made with
/// the Prefix, before signing), trusting that certificate in the Prefix's Root store, and creating
/// LINE's data folder. It runs only for LINE's profile, from outside LINE (ADR 0002).
#[derive(Debug)]
pub struct LineStep;

/// LINE's data folder, which LineLauncher needs and does not create.
const LINE_DATA: &str = r"%LOCALAPPDATA%\LINE\Data";
/// The certificate's name in the Prefix while it is imported.
const LINE_CERT_IN_PREFIX: &str = "ya-line-line-root.der";

impl LineStep {
    /// The file that records the fingerprint of the certificate the Prefix was made to trust.
    fn stamp(cx: &Context<'_>) -> PathBuf {
        cx.environment.dir.join("line-signing.stamp")
    }

    /// Whether the Prefix is recorded as trusting the certificate ya-line keeps now.
    fn trusted(cx: &Context<'_>) -> bool {
        let stamp = fs::read_to_string(Self::stamp(cx)).unwrap_or_default();
        line_signing::stored_thumbprint(&cx.paths.data).is_some_and(|t| stamp.trim() == t)
    }

    /// Imports ya-line's certificate into the Prefix's Root store, with the Runtime's `certutil`,
    /// and waits until the wine server has written the registry out.
    fn trust(cx: &Context<'_>, cert: &line_signing::Cert) -> Result<(), Failure> {
        let prefix = cx.environment.prefix();
        let placed = InPrefix::place(&prefix, &cert.der, LINE_CERT_IN_PREFIX).map_err(|e| {
            Failure::new(
                codes::PROVISION_LINE_FAILED,
                format!("the certificate into the Prefix: {}", e.kind()),
            )
        })?;
        let mut command = cx.wine_command(&prefix, "")?;
        command
            .args(["certutil", "-user", "-addstore", "-f", "Root"])
            .arg(placed.windows());
        let status = run(
            command,
            &prefix,
            Duration::from_secs(60),
            codes::PROVISION_LINE_FAILED,
        );
        drop(placed);
        if !status?.success() {
            return Err(Failure::new(
                codes::PROVISION_LINE_FAILED,
                "certutil did not trust the certificate",
            ));
        }
        wait_until_written(&prefix, codes::PROVISION_LINE_FAILED)
    }
}

impl Step for LineStep {
    fn id(&self) -> &'static str {
        "line-runnable"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let Some(data) = cx.environment.host_place(LINE_DATA) else {
            return Check::Needed("LINE's data folder path is unknown".into());
        };
        let wine = match cx.wine() {
            Ok(wine) => wine,
            Err(failure) => return Check::Needed(failure.reason),
        };
        let cert_pem = line_signing::cert_dir(&cx.paths.data).join("cert.pem");
        if !cert_pem.exists() {
            return Check::Needed("the signing certificate is not made yet".into());
        }
        if !line_signing::runtime_signed(wine, &cert_pem) {
            return Check::Needed("the Runtime's libraries are not signed for LINE".into());
        }
        if !line_signing::prefix_current(wine, &cx.environment.prefix()) {
            return Check::Needed(
                "the Prefix's copies of the libraries are not the signed ones".into(),
            );
        }
        if !data.is_dir() {
            return Check::Needed("LINE's data folder is missing".into());
        }
        if !Self::trusted(cx) {
            return Check::Needed("the certificate is not trusted in the Prefix".into());
        }
        Check::Satisfied
    }

    /// Repair trusts the certificate again as well, which the Prefix's stamp alone records; a
    /// Runtime it signs is recorded as signed ([`runtime::reseal`]), so that Repair takes it for
    /// the tree ya-line made.
    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let cert = line_signing::ensure_cert(&cx.paths.data)?;
        let wine = cx.wine()?.to_path_buf();
        if !line_signing::runtime_signed(&wine, &cert.pem) {
            line_signing::sign_runtime(&wine, &cert)?;
            runtime::reseal(cx.paths, &cx.runtime)?;
        }
        let prefix = cx.environment.prefix();
        if !line_signing::prefix_current(&wine, &prefix) {
            line_signing::refresh_prefix(&wine, &prefix)?;
            if !line_signing::prefix_current(&wine, &prefix) {
                return Err(Failure::new(
                    codes::PROVISION_LINE_FAILED,
                    "the Prefix's copy of a library LINE checks is missing or not Wine's own",
                ));
            }
        }
        if cx.repair || !Self::trusted(cx) {
            Self::trust(cx, &cert)?;
            crate::environment::write_atomically(&Self::stamp(cx), &cert.thumbprint)?;
        }
        let data = cx.environment.host_place(LINE_DATA).ok_or_else(|| {
            Failure::new(
                codes::PROVISION_LINE_FAILED,
                "LINE's data folder path is unknown",
            )
        })?;
        fs::create_dir_all(&data).map_err(|e| {
            Failure::new(
                codes::PROVISION_LINE_FAILED,
                format!("LINE's data folder: {}", e.kind()),
            )
        })?;
        Ok(())
    }
}

/// The steps of v1, in order, for `profile`. LINE gets one more, the maintainer-supplied step
/// that makes it runnable under Wine (ADR 0008); no other profile needs it.
pub fn steps(profile: &Profile) -> Vec<Box<dyn Step>> {
    let mut steps: Vec<Box<dyn Step>> = vec![
        Box::new(RuntimeStep),
        Box::new(FontDownloadsStep),
        Box::new(PrefixStep),
        Box::new(GraphicsStep),
        Box::new(FontsStep),
        Box::new(InputStep),
        Box::new(ScaleStep),
        Box::new(DllOverridesStep),
        Box::new(WinRtClassesStep),
        Box::new(HandoffStep),
        Box::new(FoldersStep),
        Box::new(ApplicationStep),
    ];
    if profile.id == "line" {
        steps.push(Box::new(LineStep));
    }
    steps.push(Box::new(DesktopStep));
    steps
}

/// The default Environment's menu entry, its icon and start on login, on the Host, as they are to
/// be now (`docs/desktop.md`): the entry runs the AppImage ya-line was last started from
/// and names the window class of the application's windows; the file that starts the application on
/// login is there while the setting is on. Satisfied when no AppImage is known, as for a ya-line
/// that was not started from one: there is nothing for an entry to run.
#[derive(Debug)]
pub struct DesktopStep;

impl Step for DesktopStep {
    fn id(&self) -> &'static str {
        "desktop"
    }

    fn check(&self, cx: &Context<'_>) -> Check {
        let Ok(config) = Config::load(cx.paths) else {
            return Check::Unknown("the settings cannot be read".into());
        };
        let name = &cx.environment.name;
        match crate::desktop::wanted(cx.paths, name, &cx.profile, &config) {
            None => Check::Satisfied,
            Some(wanted) => crate::desktop::differs(cx.paths, name, &wanted)
                .map_or(Check::Satisfied, Check::Needed),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
        let config = Config::load(cx.paths)?;
        let name = &cx.environment.name;
        match crate::desktop::wanted(cx.paths, name, &cx.profile, &config) {
            None => Ok(()),
            Some(wanted) => crate::desktop::put(cx.paths, name, &wanted),
        }
    }

    /// It writes on the Host only.
    fn changes_prefix(&self) -> bool {
        false
    }
}

/// The file that records which installer installed the application, for the Diagnostic report:
/// nothing pins an installer's checksum, so the one that ran is recorded instead.
pub const INSTALLED_FILE: &str = "installed.toml";

/// The profile of the last install recorded as complete, from `installed.toml`.
fn installed_profile(environment: &Environment) -> Option<String> {
    installed_text(environment, "profile")
}

/// The SHA-256 of the installer that made the last install recorded as complete, from
/// `installed.toml`: nothing pins an installer's checksum, so the status tells which one ran.
pub fn installed_sha256(environment: &Environment) -> Option<String> {
    installed_text(environment, "sha256")
}

fn installed_text(environment: &Environment, key: &str) -> Option<String> {
    let doc: DocumentMut = fs::read_to_string(environment.dir.join(INSTALLED_FILE))
        .ok()?
        .parse()
        .ok()?;
    doc.get(key)?.as_str().map(str::to_owned)
}

/// Records an install as complete: the profile, the installer that ran, by its address and
/// SHA-256, and the version of the application it installed, when that can be read.
fn write_installed(
    environment: &Environment,
    profile: &str,
    url: &str,
    sha256: &str,
    version: Option<&str>,
) -> Result<(), Failure> {
    let mut doc = DocumentMut::new();
    doc.insert("profile", value(profile));
    doc.insert("installer", value(url));
    doc.insert("sha256", value(sha256));
    if let Some(version) = version {
        doc.insert("version", value(version));
    }
    crate::environment::write_atomically(&environment.dir.join(INSTALLED_FILE), &doc.to_string())
}

fn step_record(id: &str, state: &str, reason: &str) -> Record {
    Record::new(STEP_RECORD)
        .field("id", id)
        .field("state", state)
        .field("reason", reason)
}

/// Waits, up to `limit`, for the processes an interrupted run left in the Prefix to end: what
/// Provisioning started, which is not a Session's.
fn wait_until_idle(prefix: &Path, limit: Duration, out: &mut Out) -> Result<(), Failure> {
    if procs::of_prefix(prefix).is_empty() {
        return Ok(());
    }
    Progress::new(progress::Step::Wait, 0).set(0, out);
    programs_ended(prefix, limit).map_err(|left| {
        Failure::new(
            codes::PROVISION_PREFIX_BUSY,
            format!("{left} programs still run in {}", prefix.display()),
        )
    })
}

/// What Provisioning does when it finds the Environment's application running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WhenRunning {
    /// Fails: the Environment is not changed under a running application.
    Refuse,
    /// Leaves the Environment as it is: another `ya-line start` made it ready and started it.
    Skip,
}

/// `ya-line provision`: makes the Environment ready, then writes its stamp. It does not change an
/// Environment while its application runs.
pub fn provision(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    provision_when(paths, name, out, WhenRunning::Refuse, Applies::Needed, None)
}

/// Repair: Provisioning with every step applied, whatever its check says, and checked
/// after it as always. Everything else is kept, but what a plug-in download that did not finish
/// left.
pub fn repair(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    // What a plug-in download that did not finish left, with the application stopped: it would
    // keep the application from ever fetching that plug-in again (`crate::plugins`).
    let clear_stale_plugins = |cx: &Context<'_>, out: &mut Out| -> Result<(), Failure> {
        crate::plugins::clear_stale(&cx.environment, &cx.profile, out).map(|_| ())
    };
    provision_when(
        paths,
        name,
        out,
        WhenRunning::Refuse,
        Applies::Every,
        Some(&clear_stale_plugins),
    )
}

/// Reinstall: downloads the installer anew, as the server serves it now, so that one
/// that cannot be downloaded stops it before anything is removed; then removes the record of the
/// install and the application's program folders (`files.program`, [`program_places`]), and
/// provisions, which installs the application again with that installer. Its data folders
/// (`files.data`) are left as they are, byte for byte. The record goes first, so that one cut short
/// leaves an application that the next Provisioning installs again.
pub fn reinstall(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    let remove_program = |cx: &Context<'_>, out: &mut Out| -> Result<(), Failure> {
        let (environment, profile) = (&cx.environment, &cx.profile);
        let downloads = cx.paths.downloads().join(&profile.id);
        installer::fetch_anew(&profile.installer, &downloads, out)?;
        let places = program_places(environment, profile)?;
        let _ = fs::remove_file(environment.dir.join(INSTALLED_FILE));
        for (program, place) in places {
            // A link is removed, never what it leads to; so are the links inside a folder.
            let link = fs::symlink_metadata(&place).is_ok_and(|m| m.file_type().is_symlink());
            let removed = if link {
                fs::remove_file(&place)
            } else {
                fs::remove_dir_all(&place)
            };
            removed.map_err(|e| {
                Failure::new(
                    codes::RESET_FAILED,
                    format!("{program} in the Prefix: {}", e.kind()),
                )
            })?;
        }
        Ok(())
    };
    provision_when(
        paths,
        name,
        out,
        WhenRunning::Refuse,
        Applies::Needed,
        Some(&remove_program),
    )
}

/// Provisioning for `ya-line start`: as `ya-line provision`, except that an Environment whose
/// application runs, because another start got there first, is left to it.
pub fn provision_for_start(paths: &Paths, name: &str, out: &mut Out) -> Result<(), Failure> {
    provision_when(paths, name, out, WhenRunning::Skip, Applies::Needed, None)
}

/// What Provisioning applies: the steps that are not satisfied, or every one (Repair).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Applies {
    Needed,
    Every,
}

/// What a reset does to the Environment before Provisioning checks it, holding its lock with
/// nothing running in it, once the settings were read and the Runtime resolved.
type Prepare<'a> = &'a dyn Fn(&Context<'_>, &mut Out) -> Result<(), Failure>;

/// The program folders Reinstall removes, by the profile's name and as they are on the Host: each
/// that is there must lie inside the Prefix's drive `C:`, followed through any link, and hold none
/// of the data folders, or nothing is removed (`reset/failed`). A folder that is not there is not
/// named.
fn program_places(
    environment: &Environment,
    profile: &Profile,
) -> Result<Vec<(String, PathBuf)>, Failure> {
    let refused = |program: &str, why: &str| {
        Failure::new(
            codes::RESET_FAILED,
            format!("{program} {why}, so nothing was removed"),
        )
    };
    let drive = fs::canonicalize(environment.prefix().join("drive_c")).map_err(|e| {
        Failure::new(
            codes::RESET_FAILED,
            format!("the Prefix's drive C: {}", e.kind()),
        )
    })?;
    let data: Vec<PathBuf> = profile
        .files
        .data
        .iter()
        .filter_map(|data| environment.host_path(data))
        .filter_map(|place| fs::canonicalize(place).ok())
        .collect();
    let mut places = Vec::new();
    for program in &profile.files.program {
        let Some(place) = environment.host_path(program) else {
            continue;
        };
        let real = fs::canonicalize(&place)
            .map_err(|e| refused(program, &format!("cannot be followed: {}", e.kind())))?;
        if real == drive || !real.starts_with(&drive) {
            return Err(refused(program, "lies outside the Prefix's drive C:"));
        }
        if data.iter().any(|data| data.starts_with(&real)) {
            return Err(refused(program, "holds a data folder"));
        }
        places.push((program.clone(), place));
    }
    Ok(places)
}

/// The Environment as Provisioning would find it now, read without changing anything: what Doctor
/// runs each step's check against.
pub fn context<'a>(paths: &'a Paths, name: &str) -> Result<Context<'a>, Failure> {
    let config = Config::load(paths)?;
    let environment = Environment::new(paths, name);
    let choice = Choice::parse(&config.value(runtime::SETTING))
        .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
    let recommended = match choice {
        Choice::Recommended => runtime::recommended_id(paths)?,
        _ => String::new(),
    };
    Ok(Context {
        paths,
        profile: environment.profile(&config),
        runtime: runtime::resolve(paths, &recommended, &choice),
        environment,
        choice,
        scale_guess: std::cell::OnceCell::new(),
        folders: std::cell::OnceCell::new(),
        repair: false,
        locale: std::cell::OnceCell::new(),
    })
}

/// The file of the last Provisioning's log, beside the session logs (`session::log_dir`).
pub const LOG_FILE: &str = "provision.log";

/// The log of the Provisioning that runs, until it ends: [`ProvisionLog`].
pub const LOG_PART: &str = "provision.log.part";

/// How many earlier Provisioning logs are kept: `provision.1.log`, the last, onwards.
const KEPT_LOGS: usize = 9;

/// The log of one Provisioning of the Environment whose logs are in `dir`: its records but its
/// progress, each with the time it was written, the values with the home path, the user's name and
/// the host's name taken out (`redact`), as the Diagnostic report quotes it (`docs/report.md`). It
/// is written to [`LOG_PART`] as the Provisioning runs; once it has ended, a log of one that applied
/// a step or failed becomes [`LOG_FILE`], the earlier ones moved along, and one of a Provisioning
/// that found everything ready, as most starts do, goes, so that the log of the install that
/// mattered stays. A log a Provisioning cut short left is kept as the last one when the next begins.
struct ProvisionLog {
    dir: PathBuf,
    /// Whether the Provisioning applied a step or failed.
    worth: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl ProvisionLog {
    /// Begins a log in `dir`, with the writer an [`Out`] hands records to; `None` when it cannot be
    /// written: Provisioning goes on without one.
    fn open(dir: &Path) -> Option<(Self, crate::out::Log)> {
        use std::io::Write as _;
        use std::sync::atomic::{AtomicBool, Ordering};
        fs::create_dir_all(dir).ok()?;
        if dir.join(LOG_PART).is_file() {
            keep_log(dir);
        }
        let mut file = fs::File::create(dir.join(LOG_PART)).ok()?;
        let worth = std::sync::Arc::new(AtomicBool::new(false));
        let seen = worth.clone();
        let redactor = crate::redact::Redactor::current();
        let writer: crate::out::Log = Box::new(move |record: &Record| {
            let did = record.is(crate::records::kind::ERROR)
                || (record.is(STEP_RECORD)
                    && matches!(record.get("state"), Some(state::APPLIED | state::FAILED)));
            if did {
                seen.store(true, Ordering::Relaxed);
            }
            let record = record.clone().field("time", crate::supervisor::utc_now());
            let _ = writeln!(file, "{}", redactor.apply_record(&record).to_line());
        });
        Some((
            Self {
                dir: dir.to_owned(),
                worth,
            },
            writer,
        ))
    }

    /// Ends the log: kept as the last one when the Provisioning did something, else removed.
    fn finish(self) {
        if self.worth.load(std::sync::atomic::Ordering::Relaxed) {
            keep_log(&self.dir);
        } else {
            let _ = fs::remove_file(self.dir.join(LOG_PART));
        }
    }
}

/// Makes the log being written in `dir` the last one, moving the earlier ones along.
fn keep_log(dir: &Path) {
    for i in (1..KEPT_LOGS).rev() {
        let _ = fs::rename(
            dir.join(format!("provision.{i}.log")),
            dir.join(format!("provision.{}.log", i + 1)),
        );
    }
    let _ = fs::rename(dir.join(LOG_FILE), dir.join("provision.1.log"));
    let _ = fs::rename(dir.join(LOG_PART), dir.join(LOG_FILE));
}

/// A Provisioning: one at a time per Environment (its lock), none while the application runs or a
/// Supervisor holds the Environment, and then [`provision_in`] with its log ([`ProvisionLog`]),
/// which takes the error it ends with too.
fn provision_when(
    paths: &Paths,
    name: &str,
    out: &mut Out,
    when_running: WhenRunning,
    applies: Applies,
    prepare: Option<Prepare<'_>>,
) -> Result<(), Failure> {
    // Nothing is installed before the user has read the first-run notice.
    crate::notice::require(paths, out)?;
    let environment = Environment::new(paths, name);
    let _lock = lock(&environment, out)?;
    // A Wipe it waited for may have removed the settings, and the acknowledgement with them.
    crate::notice::require(paths, out)?;
    // What is left of a Session whose application has ended goes by itself.
    crate::session::await_end(paths, &environment, out);
    // The Session's programs are not waited for: they end only when the application is stopped.
    // A Supervisor that holds the Environment counts as well: it is about to start the
    // application, which waits for no Provisioning (`session::launch`), or has just ended it.
    let members = !procs::members(&environment.prefix()).is_empty();
    if members || crate::session::supervised(paths, name) {
        return match when_running {
            WhenRunning::Skip => Ok(()),
            WhenRunning::Refuse if members => Err(Failure::new(
                codes::PROVISION_PREFIX_BUSY,
                "the application runs: stop it with `ya-line stop` first",
            )),
            WhenRunning::Refuse => Err(Failure::new(
                codes::PROVISION_PREFIX_BUSY,
                "the application is starting or ending under its Supervisor: stop it with \
                 `ya-line stop`, or try again in a moment",
            )),
        };
    }
    let log = ProvisionLog::open(&crate::session::log_dir(paths, name)).map(|(log, writer)| {
        out.log_to(writer);
        log
    });
    let result = provision_in(paths, out, &environment, applies, prepare);
    if let Err(failure) = &result {
        out.to_log(&failure.code.record(Some(&failure.reason)));
    }
    out.unlog();
    if let Some(log) = log {
        log.finish();
    }
    result
}

fn provision_in(
    paths: &Paths,
    out: &mut Out,
    environment: &Environment,
    applies: Applies,
    prepare: Option<Prepare<'_>>,
) -> Result<(), Failure> {
    let config = Config::load(paths)?;
    let name = environment.name.as_str();
    let environment = environment.clone();
    // Wine's processes keep their caches there (`childenv::CACHE`), Provisioning's too.
    let _ = fs::create_dir_all(environment.dir.join(crate::childenv::CACHE));
    // What an interrupted run left half made goes first, whether or not a step needs applying now,
    // so that it does not count as used disk space: a Prefix, a file of the Environment's, a
    // Runtime, an installer.
    remove_partial_prefixes(&environment);
    crate::environment::remove_drafts(&environment.dir, |_| true);
    runtime::remove_interrupted(paths);
    installer::remove_interrupted(&paths.downloads());
    // A Host that cannot run the application stops Provisioning before it downloads or installs
    // anything (Doctor's blockers). They look once this run holds the lock, so a run that waited
    // for another sees what that one left, not what it was still making.
    crate::doctor::blockers(paths, name, out)?;
    // The programs an interrupted run left running in the Prefix could still be changing what the
    // checks are about to read.
    wait_until_idle(&environment.prefix(), IDLE_TIMEOUT, out)?;
    // The empty home a Prefix update cut short left, now that nothing runs in the Prefix.
    let _ = fs::remove_dir_all(environment.prefix().join(".ya-line-home"));
    let choice = Choice::parse(&config.value(runtime::SETTING))
        .map_err(|why| Failure::new(codes::CONFIG_INVALID_VALUE, why))?;
    // What the recommended Runtime stands for: a list of Runtimes that cannot be read fails the
    // Runtime's step, like anything else that keeps the Runtime from being there.
    let recommended = match choice {
        Choice::Recommended => match runtime::recommended_id(paths) {
            Ok(id) => id,
            Err(failure) => {
                out.record(&step_record(
                    RuntimeStep.id(),
                    state::FAILED,
                    &failure.reason,
                ));
                return Err(failure);
            }
        },
        _ => String::new(),
    };
    let mut cx = Context {
        paths,
        profile: environment.profile(&config),
        runtime: runtime::resolve(paths, &recommended, &choice),
        environment,
        choice,
        scale_guess: std::cell::OnceCell::new(),
        folders: std::cell::OnceCell::new(),
        repair: applies == Applies::Every,
        locale: std::cell::OnceCell::new(),
    };
    if let Some(prepare) = prepare {
        prepare(&cx, out)?;
    }
    let the_steps = steps(&cx.profile);
    let applied = run_steps(&the_steps, &mut cx, out, applies == Applies::Every)?;
    // A Runtime found in place, as by a ya-line from before the Runtimes were kept, becomes the
    // Current one; the Runtime's step keeps the one it installs itself. A record that cannot be
    // written fails no start: the next one finds the same Runtime in place.
    let _ = runtime::keep_current(paths, &cx.choice, &cx.runtime);
    let stamp = write_stamp(&cx, applied)?;
    let now = Selection {
        runtime: &cx.runtime.id,
        wine: &stamp.wine,
        profile: &cx.profile.id,
    };
    out.record(
        &Record::new(DONE_RECORD)
            .field("environment", &cx.environment.name)
            .field("stamp", Stamp::state(Some(&stamp), Some(now))),
    );
    Ok(())
}

/// The engine: every check first, reported in order; then each step that is not satisfied, or
/// every step when `every` (Repair), is applied in order and checked again, and the first that
/// fails stops Provisioning. Once a step was applied, each later step that was satisfied is checked
/// again before it is passed over. Returns whether anything was applied.
fn run_steps(
    steps: &[Box<dyn Step>],
    cx: &mut Context<'_>,
    out: &mut Out,
    every: bool,
) -> Result<bool, Failure> {
    let checks: Vec<Check> = steps.iter().map(|step| step.check(cx)).collect();
    for (step, check) in steps.iter().zip(&checks) {
        let (state, reason) = match check {
            Check::Satisfied => (state::SATISFIED, ""),
            Check::Needed(why) => (state::NEEDED, why.as_str()),
            Check::Unknown(why) => (state::UNKNOWN, why.as_str()),
        };
        out.record(&step_record(step.id(), state, reason));
    }
    let mut applied = false;
    for (step, check) in steps.iter().zip(&checks) {
        if *check == Check::Satisfied && !every {
            // A step applied before it in this run may have undone what it had made, as Wine,
            // updating the Prefix for another Runtime, brings back what a later step removed: it
            // is checked again, and reported again when it is no longer satisfied.
            if !applied {
                continue;
            }
            let (state, why) = match step.check(cx) {
                Check::Satisfied => continue,
                Check::Needed(why) => (state::NEEDED, why),
                Check::Unknown(why) => (state::UNKNOWN, why),
            };
            out.record(&step_record(step.id(), state, &why));
        }
        let attempt = (|| {
            if step.changes_prefix() {
                wait_until_idle(&cx.environment.prefix(), IDLE_TIMEOUT, out)?;
            }
            out.record(&step_record(step.id(), state::APPLYING, ""));
            step.apply(cx, out)?;
            match step.check(cx) {
                Check::Satisfied => Ok(()),
                Check::Needed(why) | Check::Unknown(why) => Err(Failure::new(
                    codes::PROVISION_STEP_UNSATISFIED,
                    format!("{} was applied, but {why}", step.id()),
                )),
            }
        })();
        if let Err(failure) = attempt {
            out.record(&step_record(step.id(), state::FAILED, &failure.reason));
            return Err(failure);
        }
        out.record(&step_record(step.id(), state::APPLIED, ""));
        applied = true;
    }
    Ok(applied)
}

/// Writes the stamp unless nothing was applied and it already names this build and Runtime, so
/// a run that finds everything ready changes nothing.
fn write_stamp(cx: &Context<'_>, applied: bool) -> Result<Stamp, Failure> {
    let previous = Stamp::read(&cx.environment);
    let wine = cx
        .runtime
        .wine
        .as_deref()
        .and_then(|w| runtime::wine_version(w).ok())
        .unwrap_or_default();
    if let Some(previous) = &previous
        && !applied
        && previous.ya_line == crate::version::VERSION
        && previous.runtime == cx.runtime.id
        && previous.wine == wine
        && previous.profile == cx.profile.id
    {
        return Ok(previous.clone());
    }
    // An Environment without a stamp had never been ready, whatever this run had left to do.
    let outcome = match (&previous, applied) {
        (None, _) => Outcome::Fresh,
        (Some(_), true) => Outcome::Refreshed,
        (Some(_), false) => Outcome::Current,
    };
    let stamp = Stamp {
        ya_line: crate::version::VERSION.to_owned(),
        runtime: cx.runtime.id.clone(),
        wine,
        profile: cx.profile.id.clone(),
        outcome,
    };
    stamp.write(&cx.environment)?;
    Ok(stamp)
}

/// One Provisioning of an Environment at a time; another reports that it waits, and waits.
pub(crate) fn lock(environment: &Environment, out: &mut Out) -> Result<fs::File, Failure> {
    runtime::download::one_at_a_time(
        &environment.provision_lock(),
        codes::PROVISION_ENVIRONMENT_UNWRITABLE,
        out,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_types_name_ya_lines_class_while_files_open_natively_and_only_its_own_go() {
        use crate::handoff::{FILE_CLASS, FILE_COMMAND, FILE_TYPES, FileMode};
        // Wine registers a program for PDF files itself, with a content type.
        let wine = "WINE REGISTRY Version 2\n\n[Software\\\\Classes\\\\.pdf] 1\n@=\"pdffile\"\n\
                    \n[Software\\\\Classes\\\\.mp4] 1\n\"Content Type\"=\"video/mp4\"\n";
        let fresh = crate::registry::Hive::parse(wine);
        let wanted = file_type_changes(&fresh, FileMode::Native);
        // Every type but PDF, and the class.
        assert_eq!(wanted.len(), FILE_TYPES.len());
        assert!(!wanted.iter().any(|(key, _)| key.ends_with(r"\.pdf")));
        assert!(wanted.contains(&(
            r"HKEY_LOCAL_MACHINE\Software\Classes\.mp4".to_owned(),
            vec![("", Some(FILE_CLASS))]
        )));
        assert!(wanted.contains(&(
            format!(r"HKEY_LOCAL_MACHINE\Software\Classes\{FILE_CLASS}\shell\open\command"),
            vec![("", Some(FILE_COMMAND))]
        )));
        assert!(file_type_changes(&fresh, FileMode::Wine).is_empty());

        // A hive as the import leaves it.
        let mut text = String::from(wine);
        for extension in FILE_TYPES.iter().filter(|e| **e != "pdf") {
            text.push_str(&format!(
                "\n[Software\\\\Classes\\\\.{extension}] 1\n@=\"{FILE_CLASS}\"\n"
            ));
        }
        text.push_str(&format!(
            "\n[Software\\\\Classes\\\\{FILE_CLASS}\\\\shell\\\\open\\\\command] 1\n@={}\n",
            reg_quoted(FILE_COMMAND)
        ));
        let set = crate::registry::Hive::parse(&text);
        assert!(file_type_changes(&set, FileMode::Native).is_empty());
        let undone = file_type_changes(&set, FileMode::Wine);
        // Each type ya-line named names no class again, its key and other values kept; the class
        // goes; PDF stays Wine's.
        assert_eq!(undone.len(), FILE_TYPES.len());
        assert!(undone.contains(&(
            r"HKEY_LOCAL_MACHINE\Software\Classes\.mp4".to_owned(),
            vec![("", None)]
        )));
        assert!(undone.contains(&(
            format!(r"-HKEY_LOCAL_MACHINE\Software\Classes\{FILE_CLASS}"),
            vec![]
        )));
        assert!(!undone.iter().any(|(key, _)| key.ends_with(r"\.pdf")));
    }

    #[test]
    fn the_video_classes_are_registered_on_a_runtime_that_has_them_and_go_whoever_wrote_them_otherwise()
     {
        let key = |view: usize, class: &str| format!(r"{}\{class}", CLASS_VIEWS[view]);
        // Wine's own registration of a class of its library, which stays whatever happens.
        let wines_own = "Windows.Storage.Streams.InMemoryRandomAccessStream";
        // `system.reg` with Wine's own class and a key for each of `classes` in each view, with the
        // values given.
        let hive = |classes: &[&str], values: &dyn Fn(usize, &str) -> String| {
            let mut text = String::from("WINE REGISTRY Version 2\n#arch=win64\n");
            for view in 0..CLASS_VIEWS.len() {
                for class in classes.iter().chain([&wines_own]) {
                    text.push_str(&format!(
                        "\n[{}] 1734213742\n{}\n",
                        key(view, class).replace('\\', "\\\\"),
                        values(view, class)
                    ));
                }
            }
            Hive::parse(&text)
        };
        // The library of each class, as Wine registers it.
        let library_of = |class: &str| {
            VIDEO_CLASSES
                .iter()
                .find(|(name, _)| *name == class)
                .map_or(STORAGE_LIBRARY, |(_, library)| *library)
        };
        let dll_path =
            |_: usize, class: &str| format!("\"DllPath\"={}", reg_quoted(library_of(class)));
        let names: Vec<&str> = VIDEO_CLASSES.iter().map(|(name, _)| *name).collect();
        let removals = |changes: &[RegSection<'static>]| -> Vec<String> {
            changes
                .iter()
                .map(|(key, values)| {
                    assert!(values.is_empty(), "{key}: {values:?}");
                    key.strip_prefix(r"-HKEY_LOCAL_MACHINE\")
                        .unwrap_or_else(|| panic!("not a removal: {key}"))
                        .to_owned()
                })
                .collect()
        };
        let every_key: Vec<String> = (0..CLASS_VIEWS.len())
            .flat_map(|view| names.iter().map(move |class| key(view, class)))
            .collect();

        // A Prefix without them: each class in each view, with the library and the mark.
        let empty = Hive::parse("WINE REGISTRY Version 2\n#arch=win64\n");
        let added = class_changes(&empty, true);
        assert_eq!(added.len(), 30);
        assert!(added.contains(&(
            r"HKEY_LOCAL_MACHINE\Software\Microsoft\WindowsRuntime\ActivatableClassId\Windows.Storage.StorageFile"
                .to_owned(),
            vec![
                ("DllPath", Some(r"C:\windows\system32\windows.storage.dll")),
                ("ya-line", Some("video-messages"))
            ]
        )));
        assert!(added.contains(&(
            r"HKEY_LOCAL_MACHINE\Software\Wow6432Node\Microsoft\WindowsRuntime\ActivatableClassId\Windows.Graphics.Imaging.BitmapDecoder"
                .to_owned(),
            vec![
                ("DllPath", Some(r"C:\windows\system32\windows.storage.dll")),
                ("ya-line", Some("video-messages"))
            ]
        )));
        assert!(added.contains(&(
            r"HKEY_LOCAL_MACHINE\Software\Microsoft\WindowsRuntime\ActivatableClassId\Windows.Media.MediaProperties.MediaEncodingProfile"
                .to_owned(),
            vec![
                ("DllPath", Some(r"C:\windows\system32\windows.media.dll")),
                ("ya-line", Some("video-messages"))
            ]
        )));
        assert!(class_changes(&empty, false).is_empty());

        // Registered by Wine, as the patched Runtime registers them when it makes the Prefix or
        // brings it up: nothing to do on a Runtime that has them; on one without, after a Rollback,
        // every key goes, though Wine wrote it, and Wine's own class stays.
        let wines = hive(&names, &dll_path);
        assert!(class_changes(&wines, true).is_empty());
        assert_eq!(removals(&class_changes(&wines, false)), every_key);

        // Registered by ya-line, with its mark: the same.
        let ours = hive(&names, &|view, class| {
            format!("{}\n\"ya-line\"=\"video-messages\"", dll_path(view, class))
        });
        assert!(class_changes(&ours, true).is_empty());
        assert_eq!(removals(&class_changes(&ours, false)), every_key);

        // Some of them, as a build that served fewer classes registered: the others are added on a
        // Runtime that has them; only those there go on one without.
        let first_build = [
            "Windows.Storage.StorageFile",
            "Windows.Media.Editing.MediaClip",
            "Windows.Media.Editing.MediaComposition",
        ];
        let of_first_build = |key: &str| first_build.iter().any(|class| key.ends_with(class));
        let some = hive(&first_build, &dll_path);
        let added = class_changes(&some, true);
        assert_eq!(added.len(), 24);
        assert!(
            !added.iter().any(|(key, _)| of_first_build(key)),
            "{added:?}"
        );
        let removed = removals(&class_changes(&some, false));
        assert_eq!(removed.len(), 6);
        assert!(removed.iter().all(|key| of_first_build(key)), "{removed:?}");

        // Another library: registered again, with the mark, on a Runtime that has the classes, and
        // removed on one without.
        let other = hive(&names, &|_, _| {
            "\"DllPath\"=\"C:\\\\other\\\\windows.storage.dll\"".to_owned()
        });
        assert_eq!(class_changes(&other, true).len(), 30);
        assert_eq!(removals(&class_changes(&other, false)), every_key);

        // Wine's own class is never among the changes.
        for hive in [&empty, &wines, &ours, &some, &other] {
            for wanted in [true, false] {
                assert!(
                    !class_changes(hive, wanted)
                        .iter()
                        .any(|(key, _)| key.contains(wines_own))
                );
            }
        }
    }

    #[test]
    fn the_step_follows_the_video_messages_capability_a_manifest_declares() {
        use crate::runtime::manifest::{Capability, Manifest};

        // Two Runtimes of an invented manifest, one with the capability and one without.
        let runtime = |id: &str, capabilities: &str| {
            format!(
                "\n[[runtime]]\nid = \"{id}\"\nwine = \"1.0\"\nurl = \"https://downloads.example/{id}.tar.xz\"\n\
                 sha256 = \"{}\"\nsize = 1000\nroot = \"{id}\"\ncapabilities = {capabilities}\n",
                "0".repeat(64)
            )
        };
        let manifest = Manifest::parse(&format!(
            "schema = 1\nrecommended = \"with\"\n{}{}",
            runtime("with", r#"["calls", "video-messages"]"#),
            runtime("without", r#"["calls"]"#)
        ))
        .expect("the manifest");
        let wanted = |id: &str| {
            manifest
                .get(id)
                .and_then(|entry| entry.capabilities.as_ref())
                .is_some_and(|capabilities| capabilities.contains(&Capability::VideoMessages))
        };
        assert!(wanted("with"));
        assert!(!wanted("without"));

        // A Prefix with every class registered by Wine, as the patched Runtime leaves it, and a
        // class of Wine's own: nothing to do on the Runtime with the capability; every key of the
        // classes goes on the other, and Wine's own class stays.
        let mut text = String::from("WINE REGISTRY Version 2\n#arch=win64\n");
        for root in CLASS_VIEWS {
            for (class, library) in VIDEO_CLASSES.iter().copied().chain([(
                "Windows.Foundation.Uri",
                r"C:\windows\system32\wintypes.dll",
            )]) {
                text.push_str(&format!(
                    "\n[{}\\\\{class}] 1734213742\n\"DllPath\"={}\n",
                    root.replace('\\', "\\\\"),
                    reg_quoted(library)
                ));
            }
        }
        let hive = Hive::parse(&text);
        assert!(class_changes(&hive, wanted("with")).is_empty());
        let removed = class_changes(&hive, wanted("without"));
        assert_eq!(removed.len(), 2 * VIDEO_CLASSES.len());
        assert!(
            removed
                .iter()
                .all(|(key, values)| key.starts_with('-') && values.is_empty())
        );
        assert!(
            !removed
                .iter()
                .any(|(key, _)| key.ends_with("Windows.Foundation.Uri"))
        );
    }

    #[test]
    fn a_reg_file_names_a_default_value_by_at_and_removes_a_key_named_with_a_dash() {
        let text = reg_file(&[
            (
                r"HKEY_CURRENT_USER\Software\Classes\.pdf".to_owned(),
                vec![("", Some("A"))],
            ),
            (r"-HKEY_CURRENT_USER\Software\Classes\B".to_owned(), vec![]),
        ]);
        assert!(
            text.contains("[HKEY_CURRENT_USER\\Software\\Classes\\.pdf]\r\n@=\"A\"\r\n"),
            "{text}"
        );
        assert!(
            text.contains("[-HKEY_CURRENT_USER\\Software\\Classes\\B]\r\n"),
            "{text}"
        );
    }

    /// A `wine` that answers `--version` as the Runtime's does.
    fn answering_wine(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        fs::create_dir_all(dir.join("bin")).unwrap();
        let wine = dir.join("bin/wine");
        fs::write(&wine, "#!/bin/sh\necho wine-11.21\n").unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
        wine
    }

    fn repairing<'a>(paths: &'a Paths, choice: Choice, runtime: Runtime) -> Context<'a> {
        Context {
            paths,
            environment: Environment::new(paths, "default"),
            profile: Profile::built_in("stand-in").unwrap(),
            choice,
            runtime,
            scale_guess: std::cell::OnceCell::new(),
            folders: std::cell::OnceCell::new(),
            repair: true,
            locale: std::cell::OnceCell::new(),
        }
    }

    #[test]
    fn a_program_an_interrupted_run_left_is_waited_for_up_to_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        let mut out = Out::to(Box::new(std::io::sink()));
        let mut wait = |limit| wait_until_idle(&prefix, limit, &mut out);
        wait(Duration::ZERO).expect("nothing runs in the Prefix");
        // A program is Wine's by the name of its executable: here a shell that runs until its
        // input closes.
        let loader = dir.path().join("wine");
        fs::copy("/bin/sh", &loader).unwrap();
        let mut left = Command::new(&loader)
            .args(["-c", "echo started; read line"])
            .env("WINEPREFIX", &prefix)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut started = [0; 8];
        std::io::Read::read_exact(left.stdout.as_mut().unwrap(), &mut started).unwrap();
        let busy = wait(Duration::from_millis(300)).unwrap_err();
        assert_eq!(busy.code, codes::PROVISION_PREFIX_BUSY);
        let input = left.stdin.take();
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(input);
            left.wait().unwrap();
        });
        wait(Duration::from_secs(60)).expect("it ended within the limit");
        ends.join().unwrap();
    }

    #[test]
    fn wines_own_programs_are_ended_once_no_other_is_left_the_server_first() {
        use std::os::unix::process::CommandExt as _;
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        // Programs are Wine's by the names of their executables: here shells of those names, each of
        // which says when it runs.
        let start = |executable: &str, line: &str, script: &str| {
            let program = dir.path().join(executable);
            if !program.exists() {
                fs::copy("/bin/sh", &program).unwrap();
            }
            let mut command = Command::new(&program);
            command
                .arg0(line)
                .args(["-c", script])
                .env("WINEPREFIX", &prefix)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped());
            let mut child = crate::control::spawn_written(&mut command).unwrap();
            let mut started = [0; 8];
            std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut started).unwrap();
            child
        };
        // The server writes the registry out as it is told to end, and looks whether its service
        // still runs then.
        let written = dir.path().join("written");
        let mut service = start(
            "wine",
            r"C:\windows\system32\services.exe",
            "echo started; read line",
        );
        let server = format!(
            "trap 'kill -0 {} && echo registry > \"{}\"; exit' TERM; echo started; \
             while :; do sleep 0.05; done",
            service.id(),
            written.display()
        );
        let mut server = start("wineserver", "wineserver", &server);
        let mut other = start(
            "wine",
            r"C:\windows\system32\reg.exe",
            "echo started; read line",
        );
        assert_eq!(programs_ended(&prefix, Duration::from_millis(300)), Err(3));
        for (child, who) in [(&mut service, "service"), (&mut server, "server")] {
            assert!(
                child.try_wait().unwrap().is_none(),
                "the {who} was ended while another program ran"
            );
        }
        assert!(!written.exists());
        drop(other.stdin.take());
        other.wait().unwrap();
        assert_eq!(programs_ended(&prefix, Duration::from_secs(60)), Ok(()));
        assert!(
            server.wait().unwrap().success(),
            "the server ended by itself"
        );
        assert!(!service.wait().unwrap().success(), "the service was killed");
        assert_eq!(fs::read_to_string(&written).unwrap(), "registry\n");
    }

    #[test]
    fn a_file_for_a_windows_program_is_linked_onto_drive_c_and_gone_after() {
        use std::os::unix::fs::MetadataExt as _;
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        let download = dir.path().join("downloads/setup.exe");
        fs::create_dir_all(download.parent().unwrap()).unwrap();
        fs::write(&download, b"installer").unwrap();
        let placed = InPrefix::place(&prefix, &download, "setup.exe").unwrap();
        assert_eq!(placed.windows(), r"C:\windows\temp\ya-line\setup.exe");
        let file = prefix.join("drive_c/windows/temp/ya-line/setup.exe");
        assert_eq!(fs::read(&file).unwrap(), b"installer");
        // One filesystem: a link, not a copy of tens of megabytes.
        assert_eq!(
            fs::metadata(&file).unwrap().ino(),
            fs::metadata(&download).unwrap().ino()
        );
        drop(placed);
        assert!(!file.exists(), "the file is left in the Prefix");
        assert_eq!(fs::read(&download).unwrap(), b"installer");
    }

    #[test]
    fn a_file_a_killed_run_left_on_drive_c_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        let stale = prefix.join("drive_c/windows/temp/ya-line/import.reg");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, b"stale").unwrap();
        let placed = InPrefix::write(&prefix, "import.reg", b"fresh").unwrap();
        assert_eq!(placed.windows(), r"C:\windows\temp\ya-line\import.reg");
        assert_eq!(fs::read(&stale).unwrap(), b"fresh");
        drop(placed);
        assert!(!stale.exists());
    }

    #[test]
    fn the_installer_is_started_by_its_path_on_drive_c() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let bin = dir.path().join("own-wine/bin");
        fs::create_dir_all(&bin).unwrap();
        let wine = bin.join("wine");
        let seen = dir.path().join("seen");
        // Writes down its arguments, and whether the installer is on drive C: while it runs.
        fs::write(
            &wine,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{seen}'\n\
                 [ -f \"$WINEPREFIX/drive_c/windows/temp/ya-line/setup.exe\" ] && echo there >> '{seen}'\n\
                 exit 3\n",
                seen = seen.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
        let cx = repairing(
            &paths,
            Choice::Path(wine.clone()),
            Runtime {
                id: "own".into(),
                source: runtime::Source::Path,
                wine: Some(wine),
            },
        );
        let download = dir.path().join("downloads/setup.exe");
        fs::create_dir_all(download.parent().unwrap()).unwrap();
        fs::write(&download, b"installer").unwrap();
        let prefix = cx.environment.prefix();
        let status = installer_status(&cx, &prefix, &download).unwrap();
        assert_eq!(status.code(), Some(3));
        assert_eq!(
            fs::read_to_string(&seen).unwrap(),
            "C:\\windows\\temp\\ya-line\\setup.exe\n/S\nthere\n"
        );
        assert!(
            !prefix
                .join("drive_c/windows/temp/ya-line/setup.exe")
                .exists()
        );
        assert!(download.is_file(), "the kept download is gone");
    }

    #[test]
    fn repair_runs_the_kept_installer_unless_the_application_has_updated_itself() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let mut out = Out::to(Box::new(std::io::sink()));
        // A `wine` that keeps a copy of the installer it is given on drive C:, and succeeds.
        let wine = dir.path().join("own-wine/bin/wine");
        fs::create_dir_all(wine.parent().unwrap()).unwrap();
        let ran = dir.path().join("ran");
        fs::write(
            &wine,
            format!(
                "#!/bin/sh\ncat \"$WINEPREFIX/drive_c/windows/temp/ya-line/stand-in-setup.exe\" \
                 > '{}'\n",
                ran.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
        let mut cx = repairing(
            &paths,
            Choice::Path(wine.clone()),
            Runtime {
                id: "own".into(),
                source: runtime::Source::Path,
                wine: Some(wine),
            },
        );
        // An address where nothing listens: a download is refused at once.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        cx.profile.installer.url = format!("https://127.0.0.1:{port}/stand-in-setup.exe");
        let kept = paths
            .downloads()
            .join(&cx.profile.id)
            .join("stand-in-setup.exe");
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        fs::write(&kept, b"the kept installer").unwrap();
        // The version the registry holds, where the profile reads it.
        let prefix = cx.environment.prefix();
        fs::create_dir_all(&prefix).unwrap();
        let section = r"[Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\YaLineStandIn]";
        let version_is = |version: &str| {
            fs::write(
                prefix.join("user.reg"),
                format!(
                    "WINE REGISTRY Version 2\n#arch=win64\n\n{section} 1734213742\n\
                     \"DisplayVersion\"=\"{version}\"\n"
                ),
            )
            .unwrap();
        };
        version_is("1.0.0");
        let url = cx.profile.installer.url.clone();
        write_installed(&cx.environment, "stand-in", &url, "ab", Some("1.0.0")).unwrap();

        // Still the version it installed: the kept installer runs, and nothing is downloaded.
        ApplicationStep.apply(&mut cx, &mut out).unwrap();
        assert_eq!(fs::read(&ran).unwrap(), b"the kept installer");
        assert!(kept.is_file(), "the kept installer is gone");
        assert_eq!(
            installed_text(&cx.environment, "version").as_deref(),
            Some("1.0.0")
        );

        // Updated by itself since: the kept installer is forgotten, and the installer is asked of
        // the server anew, which refuses here, before any runs.
        fs::remove_file(&ran).unwrap();
        version_is("9.9.9");
        let err = ApplicationStep.apply(&mut cx, &mut out).unwrap_err();
        assert_eq!(
            err.code,
            codes::APPLICATION_DOWNLOAD_FAILED,
            "{}",
            err.reason
        );
        assert!(!kept.exists(), "the kept installer was kept");
        assert!(!ran.exists(), "an installer ran");

        // Nothing recorded of the version it installed, as by an older ya-line: anew as well.
        fs::write(&kept, b"the kept installer").unwrap();
        version_is("1.0.0");
        write_installed(&cx.environment, "stand-in", &url, "ab", None).unwrap();
        let err = ApplicationStep.apply(&mut cx, &mut out).unwrap_err();
        assert_eq!(
            err.code,
            codes::APPLICATION_DOWNLOAD_FAILED,
            "{}",
            err.reason
        );
        assert!(!kept.exists(), "the kept installer was kept");
    }

    fn font_context(paths: &Paths) -> Context<'_> {
        Context {
            paths,
            environment: Environment::new(paths, "default"),
            profile: Profile::built_in("stand-in").unwrap(),
            choice: Choice::System,
            runtime: Runtime {
                id: "system".into(),
                source: runtime::Source::System,
                wine: None,
            },
            scale_guess: std::cell::OnceCell::new(),
            folders: std::cell::OnceCell::new(),
            repair: false,
            locale: std::cell::OnceCell::new(),
        }
    }

    #[test]
    fn fonts_are_downloaded_neither_with_the_setting_off_nor_for_an_environment_made_ready_before()
    {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let mut out = Out::to(Box::new(std::io::sink()));
        let mut cx = font_context(&paths);
        // fontconfig showing no font at all, so that every offer would be wanted but for the
        // setting and the stamp; and one that must not be asked.
        let nothing_shown = || Ok(fonts::Seen::default());
        let not_asked = || -> Result<fonts::Seen, String> { panic!("fontconfig was asked") };
        // A download, as `fonts::fetch` makes one, begins with its folder of downloads.
        let nothing_asked = |cx: &Context<'_>| {
            assert!(
                !paths.downloads().join("fonts").exists(),
                "a font was asked of a server"
            );
            assert!(
                !fonts::folder(&cx.environment.dir).exists(),
                "a font was downloaded"
            );
        };
        Config::edit(&paths, fonts::DOWNLOAD_SETTING, "true").unwrap();
        let wanted = |cx: &Context<'_>| match FontDownloadsStep::wanted_from(cx, nothing_shown) {
            FontDownloads::Offers(offers) => offers.iter().map(|o| o.id).collect::<Vec<_>>(),
            other => panic!("with the setting on, a new Environment wants fonts: {other:?}"),
        };
        // Every font fontconfig does not show, but the colour emoji font where the Runtime cannot
        // draw it, as the system's Wine cannot.
        let every: Vec<&str> = fonts::OFFERS.iter().map(|o| o.id).collect();
        let but_colour: Vec<&str> = every
            .iter()
            .copied()
            .filter(|id| *id != fonts::COLOUR_EMOJI_OFFER)
            .collect();
        assert_eq!(wanted(&cx), but_colour);
        let system = std::mem::replace(
            &mut cx.runtime,
            Runtime {
                id: runtime::manifest::Manifest::load()
                    .unwrap()
                    .recommended()
                    .id
                    .clone(),
                source: runtime::Source::Managed,
                wine: None,
            },
        );
        assert!(
            cx.draws_colour(),
            "the recommended Runtime draws colour emoji"
        );
        assert_eq!(wanted(&cx), every);
        cx.runtime = system;

        // Off: fontconfig is not asked, the step is satisfied, and applied, as Repair applies
        // every step, it asks no server for anything.
        Config::edit(&paths, fonts::DOWNLOAD_SETTING, "false").unwrap();
        assert_eq!(
            FontDownloadsStep::wanted_from(&cx, not_asked),
            FontDownloads::Nothing
        );
        assert_eq!(FontDownloadsStep.check(&cx), Check::Satisfied);
        FontDownloadsStep.apply(&mut cx, &mut out).unwrap();
        nothing_asked(&cx);

        // On, an Environment with a stamp was made ready before: the same.
        Config::edit(&paths, fonts::DOWNLOAD_SETTING, "true").unwrap();
        let stamp = cx.environment.stamp_file();
        fs::create_dir_all(stamp.parent().unwrap()).unwrap();
        fs::write(&stamp, "not even a stamp ya-line can read").unwrap();
        assert_eq!(
            FontDownloadsStep::wanted_from(&cx, not_asked),
            FontDownloads::Nothing
        );
        assert_eq!(FontDownloadsStep.check(&cx), Check::Satisfied);
        FontDownloadsStep.apply(&mut cx, &mut out).unwrap();
        nothing_asked(&cx);
        assert!(!FontDownloadsStep.changes_prefix());
    }

    #[test]
    fn fonts_wait_for_settings_that_can_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let mut out = Out::to(Box::new(std::io::sink()));
        let mut cx = font_context(&paths);
        let file = paths.config_file();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "this is [not toml").unwrap();
        assert!(matches!(FontDownloadsStep.check(&cx), Check::Unknown(_)));
        let failure = FontDownloadsStep.apply(&mut cx, &mut out).unwrap_err();
        assert_eq!(failure.code, Config::load(&paths).unwrap_err().code);
    }

    #[test]
    fn repair_applies_a_runtime_ya_line_does_not_install_when_it_answers() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let mut out = Out::to(Box::new(std::io::sink()));
        let wine = answering_wine(&dir.path().join("own-wine"));
        for (choice, source) in [
            (Choice::System, runtime::Source::System),
            (Choice::Path(wine.clone()), runtime::Source::Path),
        ] {
            let id = match &choice {
                Choice::Path(path) => path.display().to_string(),
                _ => "system".into(),
            };
            let runtime = Runtime {
                id,
                source,
                wine: Some(wine.clone()),
            };
            let mut cx = repairing(&paths, choice.clone(), runtime.clone());
            RuntimeStep.apply(&mut cx, &mut out).unwrap();
            // One that is not there is still not ya-line's to install, and the reason names no
            // path.
            let mut cx = repairing(
                &paths,
                choice,
                Runtime {
                    wine: None,
                    ..runtime
                },
            );
            let err = RuntimeStep.apply(&mut cx, &mut out).unwrap_err();
            assert_eq!(err.code, codes::RUNTIME_NOT_FOUND);
            assert!(!err.reason.contains('/'), "a path in {}", err.reason);
        }
    }

    #[test]
    fn repair_leaves_a_managed_runtime_no_list_names_unless_its_record_shows_it_changed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let mut out = Out::to(Box::new(std::io::sink()));
        let home = paths.runtimes().join("custom-1");
        let wine = answering_wine(&home);
        let runtime = Runtime {
            id: "custom-1".into(),
            source: runtime::Source::Managed,
            wine: Some(wine),
        };
        let choice = Choice::Managed("custom-1".into());
        // Installed by an older ya-line, without a record: nothing to compare it with, and it
        // answers.
        let mut cx = repairing(&paths, choice.clone(), runtime.clone());
        RuntimeStep.apply(&mut cx, &mut out).unwrap();
        // Recorded, and the same.
        runtime::seal::seal(&home).unwrap();
        RuntimeStep.apply(&mut cx, &mut out).unwrap();
        // Changed, and no list to install it again from: Repair cannot restore it, and says so.
        fs::write(home.join("bin/extra.dll"), "MZ").unwrap();
        let err = RuntimeStep.apply(&mut cx, &mut out).unwrap_err();
        assert_eq!(err.code, codes::RUNTIME_NOT_FOUND);
        assert!(
            err.reason.contains("bin/extra.dll was added") && err.reason.contains("no list"),
            "{}",
            err.reason
        );
        // Outside a Repair, a Runtime that answers is applied as it is.
        cx.repair = false;
        RuntimeStep.apply(&mut cx, &mut out).unwrap();
    }

    #[test]
    fn reinstall_removes_only_program_folders_inside_drive_c_that_hold_no_data() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let environment = Environment::new(&paths, "default");
        let profile = Profile::built_in("stand-in").unwrap();
        let local = environment
            .prefix()
            .join("drive_c/users")
            .join(crate::environment::WINDOWS_USER)
            .join("AppData/Local/YaLineStandIn");
        fs::create_dir_all(local.join("bin")).unwrap();
        fs::create_dir_all(local.join("data")).unwrap();
        let places = program_places(&environment, &profile).unwrap();
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].1, local.join("bin"));

        // A program folder that leads out of the Prefix, as through a Shared folder's link.
        let host = dir.path().join("host-folder");
        fs::create_dir_all(&host).unwrap();
        fs::remove_dir(local.join("bin")).unwrap();
        std::os::unix::fs::symlink(&host, local.join("bin")).unwrap();
        let err = program_places(&environment, &profile).unwrap_err();
        assert_eq!(err.code, codes::RESET_FAILED);
        assert!(err.reason.contains("outside the Prefix"), "{}", err.reason);
        assert!(!err.reason.contains('/'), "a path in {}", err.reason);

        // A data folder that is, through a link, inside a program folder.
        fs::remove_file(local.join("bin")).unwrap();
        fs::create_dir_all(local.join("bin/kept")).unwrap();
        fs::remove_dir(local.join("data")).unwrap();
        std::os::unix::fs::symlink(local.join("bin/kept"), local.join("data")).unwrap();
        let err = program_places(&environment, &profile).unwrap_err();
        assert!(err.reason.contains("holds a data folder"), "{}", err.reason);

        // No program folder there: nothing to remove, and nothing refused.
        fs::remove_file(local.join("data")).unwrap();
        fs::remove_dir_all(local.join("bin")).unwrap();
        assert!(program_places(&environment, &profile).unwrap().is_empty());
    }

    /// Writes `records` through a Provisioning log in `logs`, as an [`Out`] hands them over, and
    /// ends it.
    fn provision_logged(logs: &Path, records: &[Record]) {
        let (log, writer) = ProvisionLog::open(logs).expect("a log");
        let mut out = Out::to(Box::new(std::io::sink()));
        out.log_to(writer);
        for record in records {
            out.record(record);
        }
        out.unlog();
        log.finish();
    }

    #[test]
    fn a_provisioning_log_is_kept_when_the_run_did_something_and_moves_the_earlier_ones_along() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        let progress = || Record::new(crate::records::kind::PROGRESS).field("step", "download");
        // Everything ready, as most starts find it: no log, and the last one stays.
        provision_logged(&logs, &[step_record("runtime", state::SATISFIED, "")]);
        assert!(!logs.join(LOG_FILE).exists() && !logs.join(LOG_PART).exists());
        // A step applied: kept, without its progress.
        provision_logged(
            &logs,
            &[progress(), step_record("prefix", state::APPLIED, "")],
        );
        let first = fs::read_to_string(logs.join(LOG_FILE)).unwrap();
        assert!(
            first.contains("state=applied") && !first.contains("progress"),
            "{first}"
        );
        assert!(
            first
                .lines()
                .all(|l| crate::records::Record::parse(l).is_some())
        );
        provision_logged(&logs, &[step_record("runtime", state::SATISFIED, "")]);
        assert_eq!(fs::read_to_string(logs.join(LOG_FILE)).unwrap(), first);
        // A failure: kept as the last one, the one before moved along.
        provision_logged(&logs, &[codes::RESET_FAILED.record(Some("why"))]);
        assert!(
            fs::read_to_string(logs.join(LOG_FILE))
                .unwrap()
                .contains("code=reset/failed")
        );
        assert_eq!(
            fs::read_to_string(logs.join("provision.1.log")).unwrap(),
            first
        );
        // One a Provisioning cut short left is the last one when the next begins.
        fs::write(logs.join(LOG_PART), "@@step id=prefix state=applying\n").unwrap();
        provision_logged(&logs, &[step_record("runtime", state::SATISFIED, "")]);
        assert_eq!(
            fs::read_to_string(logs.join(LOG_FILE)).unwrap(),
            "@@step id=prefix state=applying\n"
        );
        assert_eq!(
            fs::read_to_string(logs.join("provision.2.log")).unwrap(),
            first
        );
        // Where no log can be written, there is none, and Provisioning goes on.
        fs::write(dir.path().join("a-file"), "").unwrap();
        assert!(ProvisionLog::open(&dir.path().join("a-file/logs")).is_none());
    }

    #[test]
    fn the_installers_checksum_is_read_back_from_the_install_record() {
        let dir = tempfile::tempdir().unwrap();
        let env = Environment {
            name: "default".into(),
            dir: dir.path().to_owned(),
        };
        assert_eq!(installed_sha256(&env), None);
        let sum = "ab".repeat(32);
        write_installed(&env, "line", "https://example.invalid/i.exe", &sum, None).unwrap();
        assert_eq!(installed_sha256(&env).as_deref(), Some(sum.as_str()));
        assert_eq!(installed_profile(&env).as_deref(), Some("line"));
        assert_eq!(installed_text(&env, "version"), None);
        write_installed(
            &env,
            "line",
            "https://example.invalid/i.exe",
            &sum,
            Some("9.1.0"),
        )
        .unwrap();
        assert_eq!(installed_text(&env, "version").as_deref(), Some("9.1.0"));
    }
    use std::cell::Cell;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_reg_file_sets_values_with_data_and_removes_those_without() {
        let text = reg_file(&[
            (
                r"HKEY_CURRENT_USER\Software\Wine\Fonts\Replacements".to_owned(),
                vec![
                    ("Meiryo", Some("Noto Sans CJK JP")),
                    ("Leelawadee UI", None),
                    (r#"Odd "name" \ here"#, Some(r#"a\b"c"#)),
                ],
            ),
            (
                r"HKEY_LOCAL_MACHINE\Software\Microsoft\Windows NT\CurrentVersion\Fonts".to_owned(),
                vec![("noto color emoji (truetype)", None)],
            ),
        ]);
        let expected = concat!(
            "Windows Registry Editor Version 5.00\r\n",
            "\r\n[HKEY_CURRENT_USER\\Software\\Wine\\Fonts\\Replacements]\r\n",
            "\"Meiryo\"=\"Noto Sans CJK JP\"\r\n",
            "\"Leelawadee UI\"=-\r\n",
            "\"Odd \\\"name\\\" \\\\ here\"=\"a\\\\b\\\"c\"\r\n",
            "\r\n[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts]\r\n",
            "\"noto color emoji (truetype)\"=-\r\n",
        );
        assert_eq!(text, expected);
    }

    fn viewer_override(order: crate::profile::LoadOrder) -> DllOverride {
        DllOverride {
            image: "LineMediaPlayer.exe".into(),
            dll: "msvcp140_2".into(),
            order,
        }
    }

    /// `user.reg` as Wine writes it, with the given values of the viewer's overrides key.
    fn hive_with(values: &str) -> Hive {
        Hive::parse(&format!(
            "WINE REGISTRY Version 2\n#arch=win64\n\n\
             [Software\\\\Wine\\\\AppDefaults\\\\LineMediaPlayer.exe\\\\DllOverrides] 1734213742\n\
             {values}\n\n\
             [Software\\\\Wine\\\\Drivers] 1734213742\n\"Graphics\"=\"x11\"\n"
        ))
    }

    #[test]
    fn a_library_override_is_needed_until_wine_holds_it_with_the_profiles_order() {
        use crate::profile::LoadOrder;
        let wanted = [viewer_override(LoadOrder::NativeBuiltin)];
        let empty = Hive::parse("WINE REGISTRY Version 2\n");
        assert_eq!(
            overrides_needed(&empty, &wanted, &[]).as_deref(),
            Some("LineMediaPlayer.exe has no override of msvcp140_2")
        );
        let builtin = hive_with("\"msvcp140_2\"=\"builtin\"");
        assert_eq!(
            overrides_needed(&builtin, &wanted, &[]).as_deref(),
            Some(
                "Wine loads msvcp140_2 for LineMediaPlayer.exe as \"builtin\", not native,builtin"
            )
        );
        let number = hive_with("\"msvcp140_2\"=dword:00000001");
        assert!(overrides_needed(&number, &wanted, &[]).is_some());
        // As the profile says, whatever the case of the names and of the order.
        for values in [
            "\"msvcp140_2\"=\"native,builtin\"",
            "\"MSVCP140_2\"=\"Native,Builtin\"",
        ] {
            assert_eq!(overrides_needed(&hive_with(values), &wanted, &[]), None);
        }
        // An empty value is Wine's way to disable a library.
        let disabled = [viewer_override(LoadOrder::Disabled)];
        assert_eq!(
            overrides_needed(&hive_with("\"msvcp140_2\"=\"\""), &disabled, &[]),
            None
        );
        assert!(
            overrides_needed(&hive_with("\"msvcp140_2\"=\"native\""), &disabled, &[]).is_some()
        );
        // Another program's override, or another library's, is not the one asked for.
        let other = hive_with("\"msvcp140\"=\"native,builtin\"");
        assert!(overrides_needed(&other, &wanted, &[]).is_some());
    }

    #[test]
    fn an_override_ya_line_set_goes_when_the_profile_stops_naming_it_and_no_other_does() {
        use crate::profile::LoadOrder;
        let recorded = vec![("LineMediaPlayer.exe".to_owned(), "msvcp140_2".to_owned())];
        let set = hive_with("\"msvcp140_2\"=\"native,builtin\"\n\"ole32\"=\"builtin\"");
        // The profile names it no longer: it is needed until it is gone.
        assert_eq!(
            overrides_needed(&set, &[], &recorded).as_deref(),
            Some("LineMediaPlayer.exe keeps an override of msvcp140_2 that ya-line set earlier")
        );
        let sections = override_sections(&set, &[], &recorded);
        assert_eq!(
            sections,
            [(
                r"HKEY_CURRENT_USER\Software\Wine\AppDefaults\LineMediaPlayer.exe\DllOverrides"
                    .to_owned(),
                vec![("msvcp140_2", None)],
            )]
        );
        // Gone already: nothing to do, and the user's own value of that key stays.
        let gone = hive_with("\"ole32\"=\"builtin\"");
        assert_eq!(overrides_needed(&gone, &[], &recorded), None);
        assert!(override_sections(&gone, &[], &recorded).is_empty());
        // Not recorded: the user's, never touched.
        assert_eq!(overrides_needed(&set, &[], &[]), None);
        assert!(override_sections(&set, &[], &[]).is_empty());
        // Still named, by any case: set again, never removed.
        let wanted = [viewer_override(LoadOrder::NativeBuiltin)];
        let shouting = vec![("LINEMEDIAPLAYER.EXE".to_owned(), "MSVCP140_2".to_owned())];
        assert_eq!(
            override_sections(&set, &wanted, &shouting),
            [(
                r"HKEY_CURRENT_USER\Software\Wine\AppDefaults\LineMediaPlayer.exe\DllOverrides"
                    .to_owned(),
                vec![("msvcp140_2", Some("native,builtin"))],
            )]
        );
    }

    #[test]
    fn overrides_of_one_program_share_a_section_and_each_program_has_its_own() {
        use crate::profile::LoadOrder;
        let wanted = [
            viewer_override(LoadOrder::NativeBuiltin),
            DllOverride {
                image: "LineMediaPlayer.exe".into(),
                dll: "openal32".into(),
                order: LoadOrder::Native,
            },
            DllOverride {
                image: "LineCall.exe".into(),
                dll: "msvcp140_2".into(),
                order: LoadOrder::Disabled,
            },
        ];
        let empty = Hive::parse("WINE REGISTRY Version 2\n");
        let sections = override_sections(&empty, &wanted, &[]);
        assert_eq!(
            sections,
            [
                (
                    r"HKEY_CURRENT_USER\Software\Wine\AppDefaults\LineMediaPlayer.exe\DllOverrides"
                        .to_owned(),
                    vec![
                        ("msvcp140_2", Some("native,builtin")),
                        ("openal32", Some("native"))
                    ],
                ),
                (
                    r"HKEY_CURRENT_USER\Software\Wine\AppDefaults\LineCall.exe\DllOverrides"
                        .to_owned(),
                    vec![("msvcp140_2", Some(""))],
                ),
            ]
        );
    }

    #[test]
    fn the_record_of_overrides_names_each_once_and_survives_a_read() {
        let dir = tempfile::tempdir().unwrap();
        assert!(recorded_overrides(dir.path()).is_empty());
        record_overrides(
            dir.path(),
            [
                ("LineMediaPlayer.exe", "msvcp140_2"),
                ("LineCall.exe", "ole32"),
                ("LineMediaPlayer.exe", "msvcp140_2"),
            ],
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(overrides_record(dir.path())).unwrap(),
            "LineCall.exe\tole32\nLineMediaPlayer.exe\tmsvcp140_2\n"
        );
        assert_eq!(
            recorded_overrides(dir.path()),
            [
                ("LineCall.exe".to_owned(), "ole32".to_owned()),
                ("LineMediaPlayer.exe".to_owned(), "msvcp140_2".to_owned()),
            ]
        );
        // A line that is not two names is not a record.
        fs::write(
            overrides_record(dir.path()),
            "garbage\n\tx\ny\t\nA.exe\tb\n",
        )
        .unwrap();
        assert_eq!(
            recorded_overrides(dir.path()),
            [("A.exe".to_owned(), "b".to_owned())]
        );
    }

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A step that answers `check` until it has been applied, applying as `apply` says, and
    /// writes what it is asked into `log`. One whose work another step undid needs applying again.
    struct Fake {
        id: &'static str,
        check: Check,
        apply: Apply,
        log: Arc<Mutex<Vec<String>>>,
        undone: Arc<Mutex<Vec<&'static str>>>,
        clouded: Arc<Mutex<Vec<&'static str>>>,
        done: Cell<bool>,
    }

    #[derive(Clone, Copy)]
    enum Apply {
        Works,
        Fails,
        ChangesNothing,
        /// Works, and undoes what the named step had made.
        Undoes(&'static str),
        /// Works, and leaves the named step unable to tell whether it is satisfied.
        Clouds(&'static str),
    }

    impl Step for Fake {
        fn id(&self) -> &'static str {
            self.id
        }
        fn check(&self, _cx: &Context<'_>) -> Check {
            self.log.lock().unwrap().push(format!("check {}", self.id));
            if self.undone.lock().unwrap().contains(&self.id) {
                Check::Needed("undone".into())
            } else if self.clouded.lock().unwrap().contains(&self.id) {
                Check::Unknown("clouded".into())
            } else if self.done.get() {
                Check::Satisfied
            } else {
                self.check.clone()
            }
        }
        fn apply(&self, _cx: &mut Context<'_>, _out: &mut Out) -> Result<(), Failure> {
            self.log.lock().unwrap().push(format!("apply {}", self.id));
            self.undone.lock().unwrap().retain(|id| *id != self.id);
            self.clouded.lock().unwrap().retain(|id| *id != self.id);
            match self.apply {
                Apply::Works => {
                    self.done.set(true);
                    Ok(())
                }
                Apply::Undoes(other) => {
                    self.done.set(true);
                    self.undone.lock().unwrap().push(other);
                    Ok(())
                }
                Apply::Clouds(other) => {
                    self.done.set(true);
                    self.clouded.lock().unwrap().push(other);
                    Ok(())
                }
                Apply::Fails => Err(Failure::new(codes::PROVISION_INSTALL_FAILED, "it broke")),
                Apply::ChangesNothing => Ok(()),
            }
        }
        fn changes_prefix(&self) -> bool {
            false
        }
    }

    /// Runs the engine over fake steps; returns its result, the steps' log and the records.
    fn engine(
        steps: &[(&'static str, Check, Apply)],
    ) -> (Result<bool, Failure>, Vec<String>, Vec<String>) {
        engine_with(steps, false)
    }

    /// [`engine`], applying every step when `every`, as Repair does.
    fn engine_with(
        steps: &[(&'static str, Check, Apply)],
        every: bool,
    ) -> (Result<bool, Failure>, Vec<String>, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        let mut cx = Context {
            paths: &paths,
            environment: Environment::new(&paths, "default"),
            profile: Profile::built_in("stand-in").unwrap(),
            choice: Choice::Recommended,
            runtime: Runtime {
                id: "rt".into(),
                source: runtime::Source::Managed,
                wine: None,
            },
            scale_guess: std::cell::OnceCell::new(),
            folders: std::cell::OnceCell::new(),
            repair: false,
            locale: std::cell::OnceCell::new(),
        };
        let log = Arc::new(Mutex::new(Vec::new()));
        let undone = Arc::new(Mutex::new(Vec::new()));
        let clouded = Arc::new(Mutex::new(Vec::new()));
        let fakes: Vec<Box<dyn Step>> = steps
            .iter()
            .map(|(id, check, apply)| {
                Box::new(Fake {
                    id,
                    check: check.clone(),
                    apply: *apply,
                    log: log.clone(),
                    undone: undone.clone(),
                    clouded: clouded.clone(),
                    done: Cell::new(false),
                }) as Box<dyn Step>
            })
            .collect();
        let buf = Shared::default();
        let mut out = Out::to(Box::new(buf.clone()));
        let result = run_steps(&fakes, &mut cx, &mut out, every);
        let records = String::from_utf8(buf.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter_map(Record::parse)
            .filter(|r| r.is(STEP_RECORD))
            .map(|r| {
                format!(
                    "{} {}",
                    r.get("id").unwrap_or_default(),
                    r.get("state").unwrap_or_default()
                )
            })
            .collect();
        let log = log.lock().unwrap().clone();
        (result, log, records)
    }

    #[test]
    fn every_check_comes_first_and_only_what_is_not_satisfied_is_applied_in_order() {
        let (result, log, records) = engine(&[
            ("a", Check::Satisfied, Apply::Works),
            ("b", Check::Unknown("cannot tell".into()), Apply::Works),
            ("c", Check::Needed("missing".into()), Apply::Works),
            ("d", Check::Satisfied, Apply::Works),
        ]);
        assert!(result.unwrap(), "something was applied");
        // d, satisfied, is checked again after b and c were applied, and still passed over.
        assert_eq!(
            log,
            [
                "check a", "check b", "check c", "check d", "apply b", "check b", "apply c",
                "check c", "check d"
            ]
        );
        assert_eq!(
            records,
            [
                "a satisfied",
                "b unknown",
                "c needed",
                "d satisfied",
                "b applying",
                "b applied",
                "c applying",
                "c applied"
            ]
        );
        let (result, log, _) = engine(&[("a", Check::Satisfied, Apply::Works)]);
        assert!(!result.unwrap(), "nothing was applied");
        assert_eq!(log, ["check a"]);
    }

    #[test]
    fn an_update_is_due_when_the_prefix_was_made_ready_by_another_wine() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        let environment = Environment::new(&paths, "default");
        let prefix = environment.prefix();
        fs::create_dir_all(&prefix).unwrap();
        let root = dir.path().join("rt");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("share/wine")).unwrap();
        let wine = root.join("bin/wine");
        fs::write(&wine, "").unwrap();
        // No wine.inf where Wine keeps it: nothing can be told, and nothing is due.
        assert!(!wine_update_due(&environment, &wine));
        let inf = fs::File::create(root.join("share/wine/wine.inf")).unwrap();
        let time = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        inf.set_modified(time).unwrap();
        // A Prefix without a timestamp, one with another time, and one with this time.
        assert!(wine_update_due(&environment, &wine));
        fs::write(prefix.join(".update-timestamp"), "1600000000\n").unwrap();
        assert!(wine_update_due(&environment, &wine));
        fs::write(prefix.join(".update-timestamp"), "1700000000\n").unwrap();
        assert!(!wine_update_due(&environment, &wine));
        // Updates switched off in the Prefix.
        fs::write(prefix.join(".update-timestamp"), "disable\n").unwrap();
        assert!(!wine_update_due(&environment, &wine));
        // The loader reached through a link, as a System runtime's often is.
        let link = dir.path().join("wine-link");
        std::os::unix::fs::symlink(&wine, &link).unwrap();
        fs::write(prefix.join(".update-timestamp"), "1600000000\n").unwrap();
        assert!(wine_update_due(&environment, &link));
        // A Wine that found its wine.inf elsewhere and wrote another time: once this Wine brought
        // the Prefix up and noted it, it is not due again until something changes.
        fs::write(
            prefix_wine_file(&environment),
            prefix_wine_note(&prefix, &wine, 1_700_000_000),
        )
        .unwrap();
        assert!(!wine_update_due(&environment, &wine));
        assert!(!wine_update_due(&environment, &link));
        fs::write(prefix.join(".update-timestamp"), "1650000000\n").unwrap();
        assert!(wine_update_due(&environment, &wine));
        fs::write(prefix.join(".update-timestamp"), "1600000000\n").unwrap();
        inf.set_modified(time + Duration::from_secs(60)).unwrap();
        assert!(wine_update_due(&environment, &wine));
    }

    /// A Wine at a path whose `wine` is a shell script of `lines` and whose `wine.inf` is of
    /// [`INF_TIME`]. Another program puts the script there: one this process had open for writing
    /// could not be started while another test's thread starts a program (`ETXTBSY`).
    fn scripted_wine(dir: &Path, lines: &str) -> PathBuf {
        let root = dir.join("own-wine");
        let inf = root.join("share/wine/wine.inf");
        fs::create_dir_all(inf.parent().unwrap()).unwrap();
        let time = std::time::UNIX_EPOCH + Duration::from_secs(INF_TIME);
        fs::File::create(&inf).unwrap().set_modified(time).unwrap();
        let (draft, wine) = (dir.join("wine.sh"), root.join("bin/wine"));
        fs::write(&draft, format!("#!/bin/sh\n{lines}\n")).unwrap();
        let installed = Command::new("install")
            .args(["-D", "-m", "755"])
            .args([&draft, &wine])
            .status()
            .unwrap();
        assert!(installed.success(), "install: {installed}");
        wine
    }

    /// The time [`scripted_wine`]'s `wine.inf` is of, in whole seconds.
    const INF_TIME: u64 = 1_700_000_000;

    /// A Context for `wine`, a Wine at a path, with a Prefix another Wine made ready: all that the
    /// Prefix step looks for is there but its time.
    fn made_by_another_wine(paths: &Paths, wine: PathBuf) -> Context<'_> {
        let runtime = Runtime {
            id: "own".into(),
            source: runtime::Source::Path,
            wine: Some(wine.clone()),
        };
        let mut cx = repairing(paths, Choice::Path(wine), runtime);
        cx.repair = false;
        let prefix = cx.environment.prefix();
        fs::create_dir_all(&prefix).unwrap();
        let hive = "WINE REGISTRY Version 2\n#arch=win64\n";
        fs::write(prefix.join("system.reg"), hive).unwrap();
        fs::write(
            prefix.join("user.reg"),
            format!(
                "{hive}\n[Software\\\\Wine\\\\DllOverrides] 1\n\"{MENU_BUILDER}\"=\"\"\n\
                 \n[Software\\\\Wine\\\\Explorer] 1\n\"{SHOW_SYSTRAY}\"=dword:00000000\n"
            ),
        )
        .unwrap();
        fs::write(prefix.join(".update-timestamp"), "1600000000\n").unwrap();
        cx
    }

    /// Wine notes the new time in the Prefix first and does the work after, so an update that
    /// failed, or that a kill cut short, must not be told by that time.
    #[test]
    fn an_update_of_the_prefix_that_did_not_finish_is_done_again() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let status = dir.path().join("status");
        let wine = scripted_wine(
            dir.path(),
            &format!(
                "echo {INF_TIME} > \"$WINEPREFIX/.update-timestamp\"\nexit $(cat '{}')",
                status.display()
            ),
        );
        let mut cx = made_by_another_wine(&paths, wine.clone());
        let mut out = Out::to(Box::new(std::io::sink()));
        let due = Check::Needed("the Prefix was made ready by another Wine".into());
        assert_eq!(PrefixStep.check(&cx), due);

        fs::write(&status, "1").unwrap();
        let failure = PrefixStep.apply(&mut cx, &mut out).unwrap_err();
        assert_eq!(failure.code, codes::PROVISION_PREFIX_FAILED);
        assert!(!wine_update_due(&cx.environment, &wine), "Wine noted it");
        let unfinished = Check::Needed("an update of the Prefix did not finish".into());
        assert_eq!(PrefixStep.check(&cx), unfinished);

        fs::write(&status, "0").unwrap();
        PrefixStep.apply(&mut cx, &mut out).unwrap();
        assert_eq!(PrefixStep.check(&cx), Check::Satisfied);
        let left: Vec<String> = fs::read_dir(cx.environment.prefix())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with(".ya-line"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    /// Booting (`--init`), Wine updates a Prefix that holds another time than the Runtime's; told
    /// to update as well, it does so again, or in a Prefix that holds that time already.
    #[test]
    fn a_due_update_is_the_boots_and_only_a_repairs_or_an_unfinished_one_is_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(&dir.path().join("root"));
        let log = dir.path().join("log");
        let wine = scripted_wine(dir.path(), &format!("echo \"$*\" >> '{}'", log.display()));
        let mut cx = made_by_another_wine(&paths, wine);
        let prefix = cx.environment.prefix();
        let ran = |cx: &Context<'_>| {
            update_prefix(cx, &prefix).unwrap();
            let lines = fs::read_to_string(&log).unwrap();
            fs::remove_file(&log).unwrap();
            lines
        };
        assert_eq!(ran(&cx), "wineboot --init\n");
        fs::write(prefix.join(UPDATE_BEGUN), "").unwrap();
        assert_eq!(ran(&cx), "wineboot --init --update\n");
        cx.repair = true;
        assert_eq!(ran(&cx), "wineboot --init --update\n");
    }

    #[test]
    fn a_satisfied_step_that_cannot_tell_any_more_after_an_earlier_one_is_applied_again() {
        let (result, log, records) = engine(&[
            (
                "prefix",
                Check::Needed("another Wine".into()),
                Apply::Clouds("fonts"),
            ),
            ("fonts", Check::Satisfied, Apply::Works),
        ]);
        assert!(result.unwrap());
        assert_eq!(
            log,
            [
                "check prefix",
                "check fonts",
                "apply prefix",
                "check prefix",
                "check fonts",
                "apply fonts",
                "check fonts"
            ]
        );
        assert_eq!(
            records,
            [
                "prefix needed",
                "fonts satisfied",
                "prefix applying",
                "prefix applied",
                "fonts unknown",
                "fonts applying",
                "fonts applied"
            ]
        );
    }

    #[test]
    fn a_satisfied_step_whose_work_an_earlier_step_undid_is_applied_again() {
        // As Wine, updating the Prefix for another Runtime, brings back what the Shared folders
        // step had removed.
        let (result, log, records) = engine(&[
            (
                "prefix",
                Check::Needed("another Wine".into()),
                Apply::Undoes("folders"),
            ),
            ("folders", Check::Satisfied, Apply::Works),
            ("other", Check::Satisfied, Apply::Works),
        ]);
        assert!(result.unwrap());
        assert_eq!(
            log,
            [
                "check prefix",
                "check folders",
                "check other",
                "apply prefix",
                "check prefix",
                "check folders",
                "apply folders",
                "check folders",
                "check other"
            ]
        );
        assert_eq!(
            records,
            [
                "prefix needed",
                "folders satisfied",
                "other satisfied",
                "prefix applying",
                "prefix applied",
                "folders needed",
                "folders applying",
                "folders applied"
            ]
        );
    }

    #[test]
    fn repair_applies_every_step_whatever_its_check_says() {
        let (result, log, records) = engine_with(
            &[
                ("a", Check::Satisfied, Apply::Works),
                ("b", Check::Needed("missing".into()), Apply::Works),
            ],
            true,
        );
        assert!(result.unwrap());
        assert_eq!(
            log,
            [
                "check a", "check b", "apply a", "check a", "apply b", "check b"
            ]
        );
        assert_eq!(
            records,
            [
                "a satisfied",
                "b needed",
                "a applying",
                "a applied",
                "b applying",
                "b applied"
            ]
        );
    }

    #[test]
    fn the_first_failed_step_stops_provisioning_and_is_named() {
        let (result, log, records) = engine(&[
            ("a", Check::Needed("x".into()), Apply::Fails),
            ("b", Check::Needed("y".into()), Apply::Works),
        ]);
        assert_eq!(result.unwrap_err().code.id(), "provision/install-failed");
        assert_eq!(log, ["check a", "check b", "apply a"]);
        assert_eq!(records, ["a needed", "b needed", "a applying", "a failed"]);
        // A step whose check is still not satisfied after it was applied fails too.
        let (result, _, records) =
            engine(&[("a", Check::Needed("x".into()), Apply::ChangesNothing)]);
        assert_eq!(result.unwrap_err().code.id(), "provision/step-unsatisfied");
        assert_eq!(records, ["a needed", "a applying", "a failed"]);
    }
}
