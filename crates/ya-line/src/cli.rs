//! The command line: every operation of the Launcher window is one of these commands.

use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};

use crate::codes;
use crate::config::Config;
use crate::environment::DEFAULT;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;
use crate::{
    appimage, childenv, compatibility, control, doctor, places, provision, runtime, supervisor,
    update, version,
};

/// ya-line installs and runs the official LINE for Windows client through Wine.
///
/// Every command reports through records on standard output: lines that start with `@@`.
/// A command exits non-zero exactly when it reported an error code.
#[derive(Debug, Parser)]
#[command(name = "ya-line", version = version::VERSION, disable_help_subcommand = true)]
pub struct Cli {
    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Report the current truth about the Environment and its Session.
    Status {
        /// Keep reporting: a new status record each time something changes.
        #[arg(long)]
        watch: bool,
    },
    /// Bring the Environment to the state this ya-line expects: the Runtime, the Prefix and the
    /// application, applying only the steps that need it. Safe to interrupt and run again. Before
    /// the first-run notice is acknowledged, it prints the notice and goes on only with
    /// `--acknowledge`.
    Provision {
        /// Acknowledge the first-run notice (`ya-line notice`) and go on.
        #[arg(long)]
        acknowledge: bool,
    },
    /// Start the application, making the Environment ready first when it needs it; returns once
    /// its window has been seen. When it runs already, show its window. Before the first-run
    /// notice is acknowledged, it prints the notice and goes on only with `--acknowledge`.
    Start {
        /// Acknowledge the first-run notice (`ya-line notice`) and go on.
        #[arg(long)]
        acknowledge: bool,
        /// Start it hidden, as start on login does: its window is closed as soon as it has shown,
        /// as its close button would, and an application that runs already is left as it is.
        #[arg(long)]
        hidden: bool,
    },
    /// Show the first-run notice: what ya-line is, and that installing LINE means accepting LY
    /// Corporation's terms of use, with whether it is acknowledged.
    Notice {
        /// Acknowledge it.
        #[arg(long)]
        acknowledge: bool,
        /// Open the terms of use in the desktop's web browser, in this language.
        #[arg(long, value_name = "LANGUAGE", value_parser = ["en", "ja", "zh-TW"])]
        open_terms: Option<String>,
    },
    /// Show the window of the running application.
    Show,
    /// End the application and every program of its Environment: gently first, by force last.
    Stop,
    /// End the application as `stop` does, then start it as `start` does, so that it reads every
    /// setting anew; returns once its window has been seen. When it does not run, start it.
    Restart,
    /// Restart the Supervisor, which looks after the running application, without ending the
    /// application: the one that runs ends, whichever version of ya-line it is, and one of this
    /// ya-line takes the application over. For a Supervisor of another version, after ya-line was
    /// updated.
    RestartSupervisor,
    /// Be the Supervisor of an Environment's Session. `ya-line start` runs this; people do not.
    #[command(hide = true)]
    Supervise {
        /// The Environment.
        #[arg(long)]
        environment: String,
    },
    /// Read or change settings.
    #[command(subcommand)]
    Config(ConfigCommand),
    /// List, select and install Runtimes: the Wine builds applications run on.
    #[command(subcommand)]
    Runtime(RuntimeCommand),
    /// Check whether this computer, the Environment and the application are in a working state:
    /// one record per finding, each with its code, severity, result and, when it failed, what to
    /// do. Fails when a blocker failed.
    Doctor {
        /// Print the user documentation of the checks instead of running them.
        #[arg(long)]
        markdown: bool,
    },
    /// Show where ya-line keeps its configuration, data, cache and logs, and the disk space each
    /// takes: every place at once, then each again once measured.
    Paths,
    /// Show the Compatibility list in use: which versions of the application work with which
    /// Runtimes. Also whether and from where ya-line fetches a newer list, once a day unless
    /// `compatibility.fetch` is off, and what the last fetch came to.
    Compatibility {
        /// What to do instead of showing it.
        #[command(subcommand)]
        action: Option<CompatibilityCommand>,
    },
    /// Show whether and where ya-line looks for a newer version of itself, what the last look
    /// found, and what an update would download and replace here.
    Update {
        /// What to do instead of showing it.
        #[command(subcommand)]
        action: Option<UpdateCommand>,
    },
    /// Write the release file of this version and the AppImages named, signed with release keys
    /// this build trusts, one of each algorithm, to standard output. For the tools that publish a
    /// release.
    #[command(hide = true)]
    ReleaseFile {
        /// A private key, PKCS#8 in PEM as `openssl genpkey -algorithm ed25519` or `-algorithm
        /// ML-DSA-65` writes it, once for each key; `-` reads one from standard input.
        #[arg(long = "key", required = true)]
        keys: Vec<std::path::PathBuf>,
        /// The AppImages the release holds.
        #[arg(required = true)]
        images: Vec<std::path::PathBuf>,
    },
    /// Show the input method the desktop runs, the one Wine is set up for, and the input style
    /// Wine asks for.
    Input,
    /// Hand a link the application opened to the running Supervisor, which opens web links
    /// (http, https) in your default browser and refuses any other. Wine's browser list names
    /// ya-line's handler, which runs this.
    OpenUrl {
        /// The link.
        url: String,
    },
    /// Show the scale the application draws at: the one the settings name, or ya-line's guess at
    /// what the desktop wants, and where the guess came from.
    Scale,
    /// Show which font stands in for Windows' fonts of each language the application shows, and
    /// for emoji, and the open-licence fonts ya-line offers for a language no font covers.
    Fonts {
        /// What to do instead of showing them.
        #[command(subcommand)]
        action: Option<FontsCommand>,
    },
    /// Fix a broken setup: `repair` applies every Provisioning step again and removes nothing but
    /// what a plug-in download that did not finish left;
    /// `reinstall` replaces the application's program files and keeps its data; `wipe` removes
    /// everything ya-line put on the machine, the settings only with `--settings`.
    Reset {
        /// The level: repair, reinstall or wipe.
        level: ResetLevel,
        /// Stop the application first when it runs, instead of refusing.
        #[arg(long)]
        stop: bool,
        /// With wipe, remove the settings too.
        #[arg(long)]
        settings: bool,
        /// Acknowledge the first-run notice (`ya-line notice`) and go on: Repair and Reinstall
        /// install.
        #[arg(long)]
        acknowledge: bool,
    },
    /// Print the Diagnostic report, a text to paste into a bug report: versions, the system, the
    /// desktop, the input method, the scale, the graphics driver, Doctor's findings, the settings
    /// and the last lines of the logs, with the home folder, the user's name and the computer's
    /// name taken out. Nothing is sent anywhere.
    Report,
    /// ya-line's version and licence, and the components the AppImage carries, each with its
    /// version and licence, as the build listed them.
    About,
    /// Say where the session logs and the Provisioning logs are; with `--open`, open their folder
    /// in the desktop's file manager.
    Logs {
        /// Open the folder.
        #[arg(long)]
        open: bool,
    },
    /// Show the Shared folders: Windows' personal folders and the folders shared as drives, the
    /// Host folder each is, whether it is there, and what the Prefix has for it.
    Folders {
        /// Share a further folder.
        #[command(subcommand)]
        action: Option<FoldersCommand>,
    },
    /// List the error codes ya-line can report.
    Codes {
        /// Print the user documentation of the codes instead of records.
        #[arg(long)]
        markdown: bool,
    },
    /// Fails on purpose with an internal error; tests use it to prove the exit-status rule
    /// holds when ya-line itself breaks.
    #[command(hide = true, name = "debug-panic")]
    DebugPanic,
}

/// `ya-line config`.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print one setting, or every setting.
    Get {
        /// The setting's key, such as `general.language`.
        key: Option<String>,
    },
    /// Change one setting.
    Set {
        /// The setting's key.
        key: String,
        /// The new value.
        value: String,
    },
    /// Remove one setting from the file, so that its default holds again.
    Unset {
        /// The setting's key.
        key: String,
    },
}

/// `ya-line compatibility`.
#[derive(Debug, Subcommand)]
pub enum CompatibilityCommand {
    /// Fetch the Compatibility list now: one HTTPS request that carries nothing that identifies
    /// you. A newer list becomes the one in use; another is ignored, and the record says why.
    Fetch,
}

/// `ya-line update`.
#[derive(Debug, Subcommand)]
pub enum UpdateCommand {
    /// Look for a newer version now: one HTTPS request for the latest release's file on the
    /// project's release page, which carries nothing that identifies you. Release candidates are
    /// never offered.
    Check {
        /// Look as the Launcher window does when it opens: only when `update.check` is on.
        #[arg(long)]
        opening: bool,
    },
    /// Look for a newer version, and when there is one, download its AppImage, check it and put it
    /// in the place of the AppImage this ya-line runs from. What runs keeps running; the next start
    /// is of the new version.
    Install,
    /// Open the page of the newest release in your web browser.
    OpenPage,
    /// Open the Launcher window from the AppImage ya-line was last started from: after an update,
    /// the new version. For the window, which closes itself then.
    #[command(hide = true)]
    Relaunch,
}

/// `ya-line fonts`.
#[derive(Debug, Subcommand)]
pub enum FontsCommand {
    /// Download a font ya-line offers into the Environment, checked against its checksum. The
    /// application uses it from its next start; nothing is installed on the Host.
    Download {
        /// The font's identifier, as `ya-line fonts` lists it.
        id: String,
    },
}

/// A reset level, as `ya-line reset` takes it.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum ResetLevel {
    Repair,
    Reinstall,
    Wipe,
}

/// `ya-line folders`.
#[derive(Debug, Subcommand)]
pub enum FoldersCommand {
    /// Share a Host folder with the application as a drive, under the first letter from D to Y
    /// that no setting and no drive of the Prefix takes; a folder shared already keeps its letter.
    Share {
        /// The folder's absolute path.
        path: String,
    },
}

/// `ya-line runtime`.
#[derive(Debug, Subcommand)]
pub enum RuntimeCommand {
    /// List the installed Runtimes, the recommended one, the System runtime and the selected
    /// one, each with its Wine version.
    List,
    /// Select a Runtime: `recommended`, `system`, a Managed runtime's identifier, or the absolute
    /// path of a Wine (its `wine` or the directory that holds `bin/wine`).
    Use {
        /// What to select.
        runtime: String,
    },
    /// Download, verify and install the Runtime the Compatibility list recommends unless it is
    /// installed already, and make it the Current runtime, keeping the one before: applications run
    /// on it from their next start while the recommended Runtime is selected.
    Update,
    /// Go back to the Runtime kept from before the last update, from the next start.
    Rollback,
    /// Print the manifest's Runtimes, for build and test tools.
    #[command(hide = true)]
    Manifest,
}

/// Runs the command line of this process.
pub fn main() -> ExitCode {
    install_panic_hook();
    // As the AppImage's entry point, ya-line sets up and runs the image's ya-line or window, which
    // take over what it inherited.
    if let Some(root) = appimage::entry_point() {
        return appimage::start(&root);
    }
    childenv::withhold_inherited_descriptors();
    let mut out = Out::stdout();
    match Cli::try_parse() {
        Ok(cli) => {
            if let Err(failure) = dispatch(cli.command, &mut out) {
                out.failure(&failure);
            }
        }
        Err(e) => usage(&e, &mut out),
    }
    out.exit_code()
}

/// A panic still keeps the rule that a failing command reports an error code: the hook writes
/// `internal/unexpected` before the process exits non-zero.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let mut out = Out::stdout();
        out.error(
            codes::INTERNAL_UNEXPECTED,
            &format!("panic at {place}: {what}"),
        );
    }));
}

fn usage(e: &clap::Error, out: &mut Out) {
    let rendered = e.render().to_string();
    match e.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => out.text(&rendered),
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            out.text(&rendered);
            out.error(codes::CLI_USAGE, "a command is missing");
        }
        _ => {
            let reason = rendered
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("error: ")
                .to_owned();
            out.text(&rendered);
            out.error(codes::CLI_USAGE, &reason);
        }
    }
}

fn dispatch(command: Command, out: &mut Out) -> Result<(), Failure> {
    match command {
        Command::Codes { markdown } => {
            codes_command(markdown, out);
            Ok(())
        }
        Command::DebugPanic => panic!("debug-panic was asked for"),
        Command::Doctor { markdown: true } => {
            out.text(&doctor::markdown());
            Ok(())
        }
        Command::Doctor { markdown: false } => {
            doctor::doctor(&Paths::from_env()?, DEFAULT, out);
            Ok(())
        }
        Command::Status { watch: false } => control::status(&Paths::from_env()?, DEFAULT, out),
        Command::Status { watch: true } => control::watch(&Paths::from_env()?, DEFAULT, out),
        Command::Provision { acknowledge } => {
            let paths = Paths::from_env()?;
            if acknowledge {
                crate::notice::acknowledge(&paths)?;
            }
            provision::provision(&paths, DEFAULT, out)
        }
        Command::Notice {
            acknowledge,
            open_terms,
        } => crate::notice::command(&Paths::from_env()?, acknowledge, open_terms.as_deref(), out),
        Command::Paths => {
            places::report(&Paths::from_env()?, out);
            Ok(())
        }
        Command::Compatibility { action } => {
            let paths = Paths::from_env()?;
            match action {
                None => {
                    compatibility::report(&paths, out);
                    Ok(())
                }
                Some(CompatibilityCommand::Fetch) => compatibility::fetch_now(&paths, out),
            }
        }
        Command::Update { action } => {
            let paths = Paths::from_env()?;
            match action {
                None => {
                    update::report(&paths, out);
                    Ok(())
                }
                Some(UpdateCommand::Check { opening }) => update::check_now(&paths, opening, out),
                Some(UpdateCommand::Install) => update::install::install(&paths, out),
                Some(UpdateCommand::OpenPage) => update::open_page(&paths, out),
                Some(UpdateCommand::Relaunch) => update::relaunch(&paths, out),
            }
        }
        Command::ReleaseFile { keys, images } => {
            let text = update::write_release_file(&images, &keys)?;
            out.text(&text);
            Ok(())
        }
        Command::Input => {
            // Settings that cannot be read are taken to say auto, as Doctor takes them.
            let config = Config::load(&Paths::from_env()?).ok();
            out.record(&crate::input::record(
                config.as_ref(),
                &crate::input::look_now(),
            ));
            Ok(())
        }
        Command::OpenUrl { url } => control::open_url(&Paths::from_env()?, DEFAULT, &url, out),
        Command::Scale => {
            let paths = Paths::from_env()?;
            let config = Config::load(&paths)?;
            let environment = crate::environment::Environment::new(&paths, DEFAULT);
            out.record(&crate::scale::record(
                crate::scale::chosen(&config),
                &crate::scale::guess_now(),
                crate::scale::prefix_dpi(&environment),
            ));
            Ok(())
        }
        Command::Fonts { action } => {
            let paths = Paths::from_env()?;
            match action {
                None => {
                    crate::fonts::report(&paths, DEFAULT, out);
                    Ok(())
                }
                Some(FontsCommand::Download { id }) => {
                    crate::fonts::download(&paths, DEFAULT, &id, out)
                }
            }
        }
        Command::Folders {
            action: Some(FoldersCommand::Share { path }),
        } => crate::folders::share(&Paths::from_env()?, &path, out),
        Command::Report => {
            crate::report::report(&Paths::from_env()?, DEFAULT, out);
            Ok(())
        }
        Command::Logs { open } => crate::report::logs(&Paths::from_env()?, DEFAULT, open, out),
        Command::About => crate::about::about(out),
        Command::Reset {
            level,
            stop,
            settings,
            acknowledge,
        } => {
            let level = match level {
                ResetLevel::Repair => crate::reset::Level::Repair,
                ResetLevel::Reinstall => crate::reset::Level::Reinstall,
                ResetLevel::Wipe => crate::reset::Level::Wipe,
            };
            if settings && level != crate::reset::Level::Wipe {
                return Err(Failure::new(
                    codes::CLI_USAGE,
                    "--settings goes with wipe only",
                ));
            }
            let paths = Paths::from_env()?;
            if acknowledge {
                crate::notice::acknowledge(&paths)?;
            }
            crate::reset::reset(&paths, DEFAULT, level, stop, settings, out)
        }
        Command::Folders { action: None } => {
            let paths = Paths::from_env()?;
            let config = Config::load(&paths)?;
            let environment = crate::environment::Environment::new(&paths, DEFAULT);
            let folders = crate::folders::folders(Some(&config), &crate::folders::host_dirs());
            for record in crate::folders::records(&environment.prefix(), &folders) {
                out.record(&record);
            }
            Ok(())
        }
        Command::Start {
            acknowledge,
            hidden,
        } => {
            let paths = Paths::from_env()?;
            if acknowledge {
                crate::notice::acknowledge(&paths)?;
            }
            control::start(&paths, DEFAULT, hidden, out)
        }
        Command::RestartSupervisor => {
            control::restart_supervisor(&Paths::from_env()?, DEFAULT, out)
        }
        Command::Show => control::show(&Paths::from_env()?, DEFAULT, out),
        Command::Stop => control::stop(&Paths::from_env()?, DEFAULT, out),
        Command::Restart => control::restart(&Paths::from_env()?, DEFAULT, out),
        Command::Supervise { environment } => {
            supervisor::supervise(&Paths::from_env()?, &environment, out)
        }
        Command::Config(action) => config_command(&Paths::from_env()?, action, out),
        Command::Runtime(action) => match action {
            RuntimeCommand::List => runtime::list(&Paths::from_env()?, out),
            RuntimeCommand::Use { runtime: choice } => {
                runtime::select(&Paths::from_env()?, &choice, out)
            }
            RuntimeCommand::Update => runtime::update(&Paths::from_env()?, out),
            RuntimeCommand::Rollback => runtime::rollback(&Paths::from_env()?, out),
            RuntimeCommand::Manifest => runtime::print_manifest(out),
        },
    }
}

fn config_command(paths: &Paths, action: ConfigCommand, out: &mut Out) -> Result<(), Failure> {
    match action {
        ConfigCommand::Get { key: Some(key) } => {
            out.record(&config_record(&Config::load(paths)?.get(&key)?));
        }
        ConfigCommand::Get { key: None } => {
            for entry in Config::load(paths)?.entries() {
                out.record(&config_record(&entry));
            }
        }
        ConfigCommand::Set { key, value } => {
            let before = settled(paths, &key)?;
            let entry = Config::edit(paths, &key, &value)?;
            if let Some(before) = before {
                settle(paths, &before)?;
            }
            out.record(&config_record(&entry));
        }
        ConfigCommand::Unset { key } => {
            let before = settled(paths, &key)?;
            let entry = Config::unset(paths, &key)?;
            if let Some(before) = before {
                settle(paths, &before)?;
            }
            out.record(&config_record(&entry));
        }
    }
    Ok(())
}

/// The setting `key` as it is before a change, when the change is put in place at once outside the
/// Prefix, which no start waits for: start on login, which logging in reads. `None` for any other.
fn settled(paths: &Paths, key: &str) -> Result<Option<crate::config::Entry>, Failure> {
    if key != crate::desktop::SETTING {
        return Ok(None);
    }
    Config::load(paths)?.get(key).map(Some)
}

/// Puts start on login in place as the settings say now. When that cannot be done, the setting goes
/// back to what it was `before`, so that it never says what is not so, and the failure says why.
fn settle(paths: &Paths, before: &crate::config::Entry) -> Result<(), Failure> {
    let failure = match crate::desktop::settle(paths) {
        Ok(()) => return Ok(()),
        Err(failure) => failure,
    };
    let _ = if before.is_set {
        Config::edit(paths, &before.key, &before.value)
    } else {
        Config::unset(paths, &before.key)
    };
    let _ = crate::desktop::settle(paths);
    Err(failure)
}

/// The record `config get` and `config set` report for one setting.
pub fn config_record(entry: &crate::config::Entry) -> Record {
    Record::new("config")
        .field("key", &entry.key)
        .field("value", &entry.value)
        .field("default", entry.setting.default)
        .field("set", if entry.is_set { "yes" } else { "no" })
        .field("restart", if entry.setting.restart { "yes" } else { "no" })
}

fn codes_command(markdown: bool, out: &mut Out) {
    if markdown {
        out.text(&codes::markdown());
        return;
    }
    for code in codes::ALL {
        out.record(
            &Record::new("code")
                .field("code", code.id())
                .field("message", code.message())
                .field("remedy", code.remedy()),
        );
    }
}
