//! The Environment checks: the selected Runtime, the Prefix stamp, each Provisioning step's check
//! and the application, all read without changing anything.

use crate::environment::{Selection, Stamp, stamp_state};
use crate::provision::{self, Check, Step as _};
use crate::runtime::manifest::{Entry, Manifest};
use crate::runtime::{self, Choice};

use super::{Context, Finding};

pub fn runtime(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    let id = &survey.runtime.id;
    vec![match &survey.runtime.wine {
        None => Finding::failed(format!("{id} is not there")).about("runtime", id.clone()),
        Some(wine) => match runtime::wine_version(wine) {
            Ok(version) => Finding::passed(format!("{id} answers with Wine {version}"))
                .about("runtime", id.clone())
                .about("version", version),
            Err(why) => Finding::failed(why).about("runtime", id.clone()),
        },
    }]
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
            "made ready by yal {} with {} (Wine {}) for {}",
            stamp.yal, stamp.runtime, stamp.wine, stamp.profile
        )),
        (Some(stamp), _) => Finding::passed(format!(
            "made ready by this yal with {} (Wine {})",
            stamp.runtime, stamp.wine
        )),
    };
    vec![finding.about("stamp", state)]
}

pub fn steps(cx: &Context) -> Vec<Finding> {
    let survey = match cx.survey() {
        Ok(survey) => survey,
        Err(failure) => return vec![Finding::unknown(failure.reason.clone())],
    };
    provision::steps()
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
}

/// What Provisioning still needs, from what is missing now: the Runtime's archive and files from
/// the manifest, a Prefix, and the App profile's installer and application. An error when what is
/// missing cannot be told.
pub fn space_needed(cx: &Context) -> Result<Need, String> {
    let survey = cx.survey().as_ref().map_err(|f| f.reason.clone())?;
    let mut need = Need::default();
    if let Some(entry) = runtime_to_install(survey) {
        need.downloads += entry.size;
        // An archive whose unpacked size is not known is taken to unpack to ten times its size.
        need.data += entry.unpacked.unwrap_or(entry.size * 10);
    }
    if !survey.environment.prefix().join("system.reg").is_file() {
        need.data += PREFIX_SPACE;
    }
    if application_check(survey) != Check::Satisfied {
        need.downloads += survey.profile.space.installer;
        need.data += survey.profile.space.installed;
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
        // yal does not install these; the Runtime's own check says what to do.
        Choice::System | Choice::Path(_) => return None,
    }
    Manifest::load().ok()?.get(&survey.runtime.id).cloned()
}
