//! The Environment checks: the selected Runtime, the Prefix stamp, each Provisioning step's check,
//! the application, the application's version against the Compatibility list in use, and the locale
//! the application runs in, all read without changing anything.

use crate::compatibility::{self, Status, Time, fetch};
use crate::config::Config;
use crate::environment::{Selection, Stamp, stamp_state};
use crate::locale::{self, Found};
use crate::provision::{self, Check, Step as _};
use crate::runtime::manifest::Entry;
use crate::runtime::{self, Choice};

use super::{Context, Finding};

pub fn runtime(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    // A Wine at a path is named `path`, never by its path, as with every Runtime Doctor names.
    let id = survey.runtime.report_name().to_owned();
    let by_path = survey.runtime.source == runtime::Source::Path;
    vec![match &survey.runtime.wine {
        None => Finding::failed(format!("{id} is not there")).about("runtime", id.clone()),
        Some(wine) => match runtime::wine_version(wine) {
            Ok(version) => Finding::passed(format!("{id} answers with Wine {version}"))
                .about("runtime", id.clone())
                .about("version", version),
            // The reason names the loader, which for a Wine at a path is the user's path.
            Err(_) if by_path => Finding::failed("the Wine at a path does not answer its version")
                .about("runtime", id.clone()),
            Err(why) => Finding::failed(why).about("runtime", id.clone()),
        },
    }]
}

/// Whether the selected Runtime has ya-line's fixes for the application (`docs/runtime.md`): what
/// it lacks, or that ya-line cannot tell, in one sentence. A Wine at a path is named `path`.
pub fn runtime_fixes(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    let runtime = &survey.runtime;
    let capabilities = runtime::capabilities(cx.paths, runtime);
    let finding = match runtime::lacking(capabilities.as_ref()) {
        None => Finding::passed(format!("{} has ya-line's fixes", runtime.report_name())),
        Some(sentence) => Finding::failed(sentence),
    };
    vec![finding.about("runtime", runtime.report_name()).about(
        "capabilities",
        runtime::manifest::capabilities_text(capabilities.as_ref()),
    )]
}

/// Whether the Compatibility list in use knows the selected Runtime. A Wine at a path is not named
/// by its path, which may hold the user's name, as Doctor's report goes into Diagnostic reports.
pub fn runtime_known(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    let runtime = &survey.runtime;
    let list = compatibility::in_use(cx.paths).list;
    let finding = match runtime.source {
        runtime::Source::Managed if list.runtimes.iter().any(|r| r.id == runtime.id) => {
            Finding::passed(format!("the Compatibility list knows {}", runtime.id))
        }
        runtime::Source::Managed => Finding::failed(format!(
            "the Compatibility list does not name {}",
            runtime.id
        )),
        runtime::Source::System => {
            Finding::failed("the System runtime is not one the Compatibility list knows")
        }
        runtime::Source::Path => {
            Finding::failed("a Wine at a path is not one the Compatibility list knows")
        }
    };
    vec![finding.about("source", runtime.source.name())]
}

pub fn stamp(cx: &Context) -> Vec<Finding> {
    let environment = crate::environment::Environment::new(cx.paths, cx.environment);
    let stamp = Stamp::read(&environment);
    let survey = cx.survey().as_ref().ok();
    let version = survey
        .and_then(|s| s.runtime.wine.as_deref())
        .and_then(|wine| runtime::wine_version(wine).ok());
    let now = match (survey, &version) {
        (Some(s), Some(version)) => Some(Selection {
            runtime: &s.runtime.id,
            wine: version,
            profile: &s.profile.id,
        }),
        _ => None,
    };
    let state = Stamp::state(stamp.as_ref(), now);
    let finding = match (&stamp, state) {
        (None, _) if environment.stamp_file().exists() => {
            Finding::failed("the stamp cannot be read")
        }
        (None, _) => Finding::failed("no stamp: the Environment has not been made ready"),
        (Some(_), stamp_state::UNKNOWN) => {
            Finding::unknown("the selected Runtime does not answer, so the stamp cannot be judged")
        }
        (Some(stamp), stamp_state::FOREIGN) => Finding::failed(format!(
            "made ready by ya-line {} with {} (Wine {}) for {}",
            stamp.ya_line,
            runtime::report_name_of(&stamp.runtime),
            stamp.wine,
            stamp.profile
        )),
        (Some(stamp), _) => Finding::passed(format!(
            "made ready by this ya-line with {} (Wine {})",
            runtime::report_name_of(&stamp.runtime),
            stamp.wine
        )),
    };
    vec![finding.about("stamp", state)]
}

/// Whether the menu entry and the file that starts the application on login run an AppImage that
/// is there, named by what they are: their paths can hold the user's name.
pub fn desktop_entry(cx: &Context) -> Vec<Finding> {
    let name = cx.environment;
    let files = [
        ("the menu entry", crate::desktop::entry_path(cx.paths, name)),
        (
            "the file that starts the application on login",
            crate::desktop::autostart_path(cx.paths, name),
        ),
    ];
    let mut found = false;
    for (what, path) in files {
        let Some(image) = crate::desktop::runs(&path, name) else {
            continue;
        };
        found = true;
        if !image.is_file() {
            return vec![Finding::failed(format!(
                "{what} runs an AppImage that is no longer there"
            ))];
        }
    }
    vec![if found {
        Finding::passed("each file ya-line made there runs an AppImage that is there")
    } else {
        Finding::skipped("ya-line made no menu entry")
    }]
}

/// The Environment's locale (ticket 38): the setting, and whether the Host gives the locale, as its
/// C library has it, as ya-line compiled it into its data folder before, or as `localedef` can
/// compile it there as the application starts next; else what the Host lacks for that, with the
/// packages that give it. Nothing is compiled here, and no finding names a path.
pub fn locale(cx: &Context) -> Vec<Finding> {
    let Ok(config) = Config::load(cx.paths) else {
        return vec![Finding::unknown("the settings cannot be read")];
    };
    let value = config.value(&locale::key(cx.environment));
    let (finding, source) = match locale::look(cx.paths, &value) {
        Found::System(launch) => (
            Finding::passed(format!(
                "system: the application runs in the locale ya-line was started in, {launch}"
            )),
            "launch",
        ),
        Found::Host => (
            Finding::passed(format!("{value}, which the Host has")),
            "host",
        ),
        Found::Data => (
            Finding::passed(format!(
                "{value}, which ya-line compiled into its data folder"
            )),
            "data",
        ),
        Found::Compilable => (
            Finding::passed(format!(
                "{value}, which the Host lacks and ya-line compiles into its data folder as the \
                 application starts next"
            )),
            "compile",
        ),
        Found::Lacking(lack) => (
            Finding::failed(format!("{value}: {}", lack.reason())).with_packages(lack.packages()),
            "none",
        ),
    };
    vec![finding.about("locale", value).about("source", source)]
}

pub fn steps(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    provision::steps(&survey.profile)
        .iter()
        .map(|step| {
            match step.check(survey) {
                Check::Satisfied => Finding::passed("satisfied"),
                Check::Needed(why) => Finding::failed(why),
                Check::Unknown(why) => Finding::unknown(why),
            }
            .about("step", step.id())
        })
        .collect()
}

/// The application's step's own check: an install that left the application's files but was
/// not recorded as complete is not installed, as Provisioning sees it.
fn application_check(survey: &provision::Context<'_>) -> Check {
    provision::ApplicationStep.check(survey)
}

pub fn application(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    let (environment, profile) = (&survey.environment, &survey.profile);
    let finding = match application_check(survey) {
        Check::Satisfied => match environment.installed_version(profile) {
            Some(version) => Finding::passed(format!("{} {version} is installed", profile.name))
                .about("version", version),
            None => Finding::failed(format!("{}'s version cannot be read", profile.name)),
        },
        Check::Needed(why) => Finding::failed(why),
        Check::Unknown(why) => Finding::unknown(why),
    };
    vec![finding.about("profile", profile.id.clone())]
}

/// The installed application's version as the Compatibility list in use judges it with the
/// selected Runtime: works, broken (with the list's advice), or untested, which Doctor cannot
/// tell either way.
pub fn compatibility(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    let (environment, profile) = (&survey.environment, &survey.profile);
    if application_check(survey) != Check::Satisfied {
        return vec![
            Finding::skipped(format!("{} is not installed", profile.name))
                .about("profile", profile.id.clone()),
        ];
    }
    // While a Session runs, the version its Supervisor read through the wine server as it started,
    // as the status says it: the registry files lag the server.
    let running = crate::control::running_version(cx.paths, cx.environment);
    let Some(version) = running.or_else(|| environment.installed_version(profile)) else {
        return vec![
            Finding::unknown(format!("{}'s version cannot be read", profile.name))
                .about("profile", profile.id.clone()),
        ];
    };
    let verdict =
        compatibility::in_use(cx.paths)
            .list
            .verdict(&profile.id, &version, &survey.runtime.id);
    let runtime = &survey.runtime.report_name().to_owned();
    let name = &profile.name;
    let finding = match verdict.status {
        Status::Works => Finding::passed(format!("{name} {version} works with {runtime}")),
        Status::Broken => Finding::failed(match verdict.advisory {
            Some(advisory) => format!(
                "{name} {version} does not work with {runtime}; the Compatibility list advises: {}",
                advisory.advice()
            ),
            None => format!(
                "{name} {version} does not work with {runtime}, and the Compatibility list gives no advice"
            ),
        }),
        Status::Untested if verdict.named => Finding::unknown(format!(
            "{name} {version} has not been tested with {runtime}"
        )),
        Status::Untested => Finding::unknown(format!(
            "the Compatibility list does not name {name} {version}"
        )),
    };
    vec![
        finding
            .about("profile", profile.id.clone())
            .about("version", version)
            .about("runtime", runtime.clone())
            .about("status", verdict.status.name())
            .about("advisory", verdict.advisory.map_or("", |a| a.name())),
    ]
}

/// The Compatibility list in use, its age and whether it can be brought up to date: it fails when
/// the last fetch, with fetching on, received no list or one that cannot be used.
pub fn compatibility_list(cx: &Context) -> Vec<Finding> {
    let now = Time::now();
    let in_use = compatibility::in_use(cx.paths);
    let published = in_use.list.published;
    let age = published.days_until(now);
    let fetching = compatibility::fetching(cx.paths);
    let attempt = fetch::last_attempt(cx.paths);
    let source = match in_use.source {
        compatibility::Source::BuiltIn => "the one this ya-line carries",
        compatibility::Source::Fetched => "fetched from the project",
    };
    let list = format!(
        "the list in use, {source}, was published at {published}, {age} {} ago",
        if age == 1 { "day" } else { "days" }
    );
    let how = match (fetching, &attempt) {
        ("unavailable", _) => "this build of ya-line fetches no list".to_owned(),
        ("off", _) => "fetching is switched off".to_owned(),
        ("unknown", _) => "whether fetching is on cannot be told".to_owned(),
        (_, None) => "it has not been fetched yet".to_owned(),
        (_, Some(attempt)) => match attempt.outcome {
            Some(fetch::Outcome::Updated) => format!("it was fetched at {}", attempt.began),
            Some(fetch::Outcome::NotNewer) => {
                format!("the last fetch, at {}, found nothing newer", attempt.began)
            }
            Some(outcome) => format!(
                "the last fetch, at {}, {}: {}",
                attempt.began,
                match outcome {
                    fetch::Outcome::Failed => "failed",
                    fetch::Outcome::Unkept => "could not keep the list it received",
                    _ => "received a list that cannot be used",
                },
                attempt.reason
            ),
            None => format!("a fetch began at {} and has not ended", attempt.began),
        },
    };
    let failed = fetching == "on"
        && attempt.as_ref().is_some_and(|a| {
            matches!(
                a.outcome,
                Some(fetch::Outcome::Failed | fetch::Outcome::Unusable | fetch::Outcome::Unkept)
            )
        });
    let text = format!("{list}; {how}");
    let finding = if failed {
        Finding::failed(text)
    } else {
        Finding::passed(text)
    };
    vec![
        finding
            .about("source", in_use.source.name())
            .about("published", published.to_string())
            .about("age", age.to_string()),
    ]
}

/// What a new Prefix takes: about 630 MB for the pinned Runtime's 64-bit Prefix.
const PREFIX_SPACE: u64 = 700_000_000;

/// The space Provisioning still needs, in bytes, where it puts what it downloads and where it
/// keeps its data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Need {
    /// In the download directory, until it is unpacked or installed.
    pub downloads: u64,
    /// In the data directory: the Runtime, the Prefix and the application.
    pub data: u64,
    /// In the data directory as well, when it is on another filesystem than the download
    /// directory: the installer runs from the Prefix, linked there where it can be and copied
    /// where it cannot (D209).
    pub copied: u64,
}

/// What Provisioning still needs, from what is missing now: the Runtime's archive and files from
/// the manifest, a Prefix, and the App profile's installer and application. An error when what is
/// missing cannot be told.
pub fn space_needed(cx: &Context) -> Result<Need, String> {
    let survey = cx.survey().as_ref().map_err(|f| f.reason.clone())?;
    let mut need = Need::default();
    if let Some(entry) = runtime_to_install(survey) {
        // The full AppImage carries the archive: nothing is downloaded for it.
        if crate::runtime::carried_archive(&entry).is_none() {
            need.downloads += entry.size;
        }
        // An archive whose unpacked size is not known is taken to unpack to ten times its size.
        need.data += entry.unpacked.unwrap_or(entry.size * 10);
    }
    if !survey.environment.prefix().join("system.reg").is_file() {
        need.data += PREFIX_SPACE;
    }
    if application_check(survey) != Check::Satisfied {
        need.downloads += survey.profile.space.installer;
        need.data += survey.profile.space.installed;
        need.copied += survey.profile.space.installer;
    }
    Ok(need)
}

/// The Managed runtime Provisioning would install, when it is not there yet.
fn runtime_to_install(survey: &provision::Context<'_>) -> Option<Entry> {
    if survey.runtime.wine.is_some() {
        return None;
    }
    match &survey.choice {
        Choice::Recommended | Choice::Managed(_) => {}
        // ya-line does not install these; the Runtime's own check says what to do.
        Choice::System | Choice::Path(_) => return None,
    }
    runtime::entry_for(survey.paths, &survey.runtime.id)
}
