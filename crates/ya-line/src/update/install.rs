//! Replacing the AppImage ya-line runs from with a newer release's (`docs/update.md`).
//!
//! Only the AppImage this ya-line runs from is replaced, as the image's runtime names it
//! (`APPIMAGE`) with the image mounted where this program lies (`APPDIR`), and only in a folder the
//! user can write. The new file is downloaded beside it under a hidden name, so that putting it in
//! place is one rename on the same file system and nobody ever finds half a file at the
//! AppImage's path. Before that rename, the new file must have the SHA-256 the signed release file
//! names, and, run once with `--version`, start on this computer and say it is the version the
//! release file names. The AppImage it replaces stays beside it, hidden (`.NAME.prev`), until the
//! next update replaces that too.
//!
//! What runs keeps running: the Launcher window from the image it was started from, the
//! Supervisor and the application from the copy in the data directory (ADR 0003). The next start
//! from the AppImage is of the new version, which offers to restart a Supervisor of another one.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::release::{Asset, Release};
use super::version::Version;
use super::{KIND, VARIANT_SETTING};
use crate::codes;
use crate::config::Config;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;
use crate::runtime::download::{self, Download};

/// How long the new image may take to answer `--version`: it is mounted first.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// The lock an update holds, in the cache's folder for updates: not the look's, which an update
/// makes itself and the Supervisor's daily one needs meanwhile.
const LOCK: &str = ".install.lock";

/// The kinds of AppImage a release holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// The plain one, which downloads the Runtime as it installs.
    Plain,
    /// The full one, which carries the Runtime.
    Full,
}

impl Variant {
    /// Its name in records and in [`VARIANT_SETTING`].
    pub fn name(self) -> &'static str {
        match self {
            Variant::Plain => "plain",
            Variant::Full => "full",
        }
    }

    /// The name of its file in a release, for the machine this ya-line was built for.
    pub fn asset(self) -> String {
        let arch = std::env::consts::ARCH;
        match self {
            Variant::Plain => format!("ya-line-{arch}.AppImage"),
            Variant::Full => format!("ya-line-full-{arch}.AppImage"),
        }
    }
}

/// The kind of AppImage this ya-line runs from: full when its tree carries a Runtime's archive.
/// None when it runs from no AppImage's tree.
pub fn running_variant() -> Option<Variant> {
    let tree = crate::appimage::tree()?;
    let carries = fs::read_dir(tree.join(crate::runtime::CARRIED))
        .is_ok_and(|mut entries| entries.next().is_some());
    Some(if carries {
        Variant::Full
    } else {
        Variant::Plain
    })
}

/// The kind an update downloads, by the setting: the one named, or, for `same`, the kind that runs,
/// the plain one when that cannot be told.
pub fn chosen(setting: &str, runs_as: Option<Variant>) -> Variant {
    match setting {
        "plain" => Variant::Plain,
        "full" => Variant::Full,
        _ => runs_as.unwrap_or(Variant::Plain),
    }
}

/// Why the AppImage cannot be replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreplaceable {
    /// This ya-line runs from no AppImage the runtime names.
    NotAnAppImage(String),
    /// The AppImage's folder cannot be written.
    Unwritable(String),
}

impl Unreplaceable {
    /// Its name in records: `not-an-appimage` or `unwritable`.
    pub fn name(&self) -> &'static str {
        match self {
            Unreplaceable::NotAnAppImage(_) => "not-an-appimage",
            Unreplaceable::Unwritable(_) => "unwritable",
        }
    }

    /// The reason, in words.
    pub fn reason(&self) -> &str {
        match self {
            Unreplaceable::NotAnAppImage(why) | Unreplaceable::Unwritable(why) => why,
        }
    }

    fn failure(&self) -> Failure {
        match self {
            Unreplaceable::NotAnAppImage(why) => {
                Failure::new(codes::UPDATE_NOT_AN_APPIMAGE, why.as_str())
            }
            Unreplaceable::Unwritable(why) => Failure::new(codes::UPDATE_UNWRITABLE, why.as_str()),
        }
    }
}

/// The AppImage file this ya-line runs from, when it runs from a mounted image whose folder the
/// user can write.
pub fn target() -> Result<PathBuf, Unreplaceable> {
    let (Some(dir), Some(image), Ok(exe)) = (
        std::env::var_os("APPDIR"),
        std::env::var_os("APPIMAGE"),
        std::env::current_exe(),
    ) else {
        return Err(Unreplaceable::NotAnAppImage(
            "this ya-line does not run from an AppImage".into(),
        ));
    };
    let (dir, image) = (PathBuf::from(dir), PathBuf::from(image));
    if !(dir.is_absolute() && exe.starts_with(&dir) && exe != dir) {
        return Err(Unreplaceable::NotAnAppImage(
            "this ya-line does not run from the AppImage APPIMAGE names".into(),
        ));
    }
    if !image.is_absolute() || !image.is_file() {
        return Err(Unreplaceable::NotAnAppImage(format!(
            "{} is no file",
            image.display()
        )));
    }
    let folder = image.parent().unwrap_or(Path::new("/"));
    writable(folder).map_err(|e| {
        Unreplaceable::Unwritable(format!("{} cannot be written: {e}", folder.display()))
    })?;
    Ok(image)
}

/// Whether a file can be made in `folder`, as the download beside the AppImage is.
fn writable(folder: &Path) -> std::io::Result<()> {
    let probe = folder.join(format!(".ya-line-update.{}", std::process::id()));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)?;
    fs::remove_file(&probe)
}

/// What an update would do here: the kind that runs, the release's file it would download, and the
/// AppImage it would replace, or why it can replace none.
#[derive(Debug)]
pub struct Plan {
    /// The kind of AppImage this ya-line runs from.
    pub runs_as: Option<Variant>,
    /// The file of the release it would download, when the release holds one of the kind chosen.
    pub asset: Option<Asset>,
    /// The AppImage it would replace.
    pub replaceable: Result<PathBuf, Unreplaceable>,
}

/// What an update to `release` would do here.
pub fn plan(paths: &Paths, release: Option<&Release>) -> Plan {
    let runs_as = running_variant();
    let setting = Config::load(paths)
        .map(|config| config.value(VARIANT_SETTING).to_owned())
        .unwrap_or_default();
    let name = chosen(&setting, runs_as).asset();
    Plan {
        runs_as,
        asset: release.and_then(|r| r.asset(&name)).cloned(),
        replaceable: target(),
    }
}

/// Where the new file goes beside `target`, under hidden names: while it downloads, once it is
/// complete, and where the AppImage it replaces is kept.
struct Beside {
    part: PathBuf,
    staged: PathBuf,
    prev: PathBuf,
}

impl Beside {
    /// The places of an update to the file whose SHA-256 is `sha256`, whose start names the
    /// download, so that one to another release never goes on with it.
    fn of(target: &Path, sha256: &str) -> Self {
        let folder = target.parent().unwrap_or(Path::new("/"));
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            part: folder.join(format!(".{name}.update.{}.part", &sha256[..16])),
            staged: folder.join(format!(".{name}.update")),
            prev: folder.join(format!(".{name}.prev")),
        }
    }
}

/// What updates of the AppImage `image` that did not finish left beside it: downloads, of any
/// release, and a complete file that was not put in place. Each is named `.NAME.update`, alone or
/// with an extension: an earlier ya-line named every download `.NAME.update.part`.
pub fn unfinished(image: &Path) -> Vec<PathBuf> {
    let (Some(folder), Some(name)) = (image.parent(), image.file_name()) else {
        return Vec::new();
    };
    let staged = format!(".{}.update", name.to_string_lossy());
    let left = |name: &str| {
        name.strip_prefix(&staged)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| left(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect()
}

/// Holds the lock an update runs under for as long as the file lives. While another update runs,
/// reports the wait, and waits.
pub fn lock(paths: &Paths, out: &mut Out) -> Result<fs::File, Failure> {
    download::one_at_a_time(
        &super::dir(paths).join(LOCK),
        codes::DOWNLOAD_CACHE_FAILED,
        out,
    )
}

/// `ya-line update install`: looks for the latest release, and when it is newer than this ya-line,
/// downloads its AppImage of the kind the settings choose beside the AppImage this ya-line runs
/// from, checks it, and puts it in that AppImage's place. Reports the download's progress, then the
/// version put in place (`installed`); nothing is installed when this ya-line is the newest. One
/// update runs at a time; another reports that it waits, and waits.
pub fn install(paths: &Paths, out: &mut Out) -> Result<(), Failure> {
    let target = target().map_err(|why| why.failure())?;
    let _lock = lock(paths, out)?;
    super::check_now(paths, false, out)?;
    let Some(release) = super::kept(paths) else {
        return Err(Failure::new(
            codes::UPDATE_UNUSABLE,
            "the release the look received is no longer kept",
        ));
    };
    if release.version <= Version::this() {
        out.record(&Record::new(KIND).field("installed", ""));
        return Ok(());
    }
    let plan = plan(paths, Some(&release));
    let Some(asset) = plan.asset else {
        let setting = Config::load(paths)
            .map(|config| config.value(VARIANT_SETTING).to_owned())
            .unwrap_or_default();
        return Err(Failure::new(
            codes::UPDATE_NO_ASSET,
            format!(
                "{} holds no {} ({VARIANT_SETTING} is {setting})",
                release.version,
                chosen(&setting, plan.runs_as).asset()
            ),
        ));
    };
    let address = super::address().ok_or_else(|| {
        Failure::new(
            codes::UPDATE_NO_ADDRESS,
            "this build was made without YA_LINE_RELEASES_URL",
        )
    })?;
    // Another update may have put this very file in place already: the one this waited for, or an
    // earlier one, as when the update is asked for again before the restart.
    if sha256_of(&target).is_ok_and(|sum| sum == asset.sha256) {
        out.record(&installed(&release.version, &target));
        return Ok(());
    }
    let beside = Beside::of(&target, &asset.sha256);
    // No update goes on with a download of another release.
    for file in unfinished(&target) {
        if file != beside.part && file != beside.staged {
            let _ = fs::remove_file(file);
        }
    }
    let url = super::asset_url(address, &release.version, &asset.name);
    download::fetch_as(
        &Download {
            url: &url,
            sha256: &asset.sha256,
            size: asset.size,
        },
        &beside.staged,
        &beside.part,
        download::Codes {
            failed: codes::UPDATE_DOWNLOAD_FAILED,
            mismatch: codes::UPDATE_CHECKSUM_MISMATCH,
            cache: codes::UPDATE_REPLACE_FAILED,
        },
        out,
    )?;
    let replace_failed = |e: std::io::Error| {
        Failure::new(
            codes::UPDATE_REPLACE_FAILED,
            format!("{}: {e}", target.display()),
        )
    };
    let mode = fs::metadata(&target)
        .map_err(replace_failed)?
        .permissions()
        .mode();
    fs::set_permissions(&beside.staged, fs::Permissions::from_mode(mode | 0o100))
        .map_err(replace_failed)?;
    if let Err(why) = probe(&beside.staged, &release.version) {
        let _ = fs::remove_file(&beside.staged);
        return Err(Failure::new(codes::UPDATE_PROBE_FAILED, why));
    }
    swap(&beside.staged, &target, &beside.prev).map_err(replace_failed)?;
    out.record(&installed(&release.version, &target));
    Ok(())
}

/// The record of a version put in place.
fn installed(version: &Version, target: &Path) -> Record {
    Record::new(KIND)
        .field("installed", version.to_string())
        .field("image", target.display().to_string())
}

/// Runs the new image once, as `--version`, from the clean child environment: it must start on
/// this computer and say it is `version`.
fn probe(image: &Path, version: &Version) -> Result<(), String> {
    let mut command = crate::childenv::command(image, std::iter::empty::<(&str, &str)>());
    command
        .arg("--version")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| format!("the new AppImage could not be started: {e}"))?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "the new AppImage did not answer --version within {} seconds",
                    PROBE_TIMEOUT.as_secs()
                ));
            }
            Err(e) => return Err(format!("the new AppImage could not be waited for: {e}")),
        }
    };
    let read = |stream: Option<&mut dyn Read>| {
        let mut text = String::new();
        if let Some(stream) = stream {
            let _ = stream.take(4096).read_to_string(&mut text);
        }
        text
    };
    let said = read(child.stdout.as_mut().map(|s| s as &mut dyn Read));
    let complained = read(child.stderr.as_mut().map(|s| s as &mut dyn Read));
    let answer = said.lines().next().unwrap_or_default().trim();
    let reported = answer
        .strip_prefix("ya-line ")
        .and_then(|v| Version::parse(v).ok());
    match (status.success(), reported) {
        (true, Some(reported)) if &reported == version => Ok(()),
        (true, Some(reported)) => Err(format!(
            "the new AppImage says it is {reported}, not {version}"
        )),
        _ => Err(format!(
            "the new AppImage did not start on this computer ({status}): {}",
            complained.lines().next().unwrap_or(answer).trim()
        )),
    }
}

/// Puts `staged` in `target`'s place with one rename, keeping the file it replaces as `prev`: a
/// hard link, which costs no space while both are there. Without one, as on a file system that has
/// none, the AppImage is replaced all the same.
fn swap(staged: &Path, target: &Path, prev: &Path) -> std::io::Result<()> {
    let _ = fs::remove_file(prev);
    let _ = fs::hard_link(target, prev);
    fs::rename(staged, target)
}

/// The SHA-256 of a file, lowercase hexadecimal.
pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(download::hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_downloaded_follows_the_setting_and_else_the_kind_that_runs() {
        assert_eq!(chosen("plain", Some(Variant::Full)), Variant::Plain);
        assert_eq!(chosen("full", Some(Variant::Plain)), Variant::Full);
        assert_eq!(chosen("same", Some(Variant::Full)), Variant::Full);
        assert_eq!(chosen("same", Some(Variant::Plain)), Variant::Plain);
        assert_eq!(chosen("same", None), Variant::Plain);
        let arch = std::env::consts::ARCH;
        assert_eq!(Variant::Plain.asset(), format!("ya-line-{arch}.AppImage"));
        assert_eq!(
            Variant::Full.asset(),
            format!("ya-line-full-{arch}.AppImage")
        );
    }

    #[test]
    fn the_new_file_waits_beside_the_appimage_under_hidden_names() {
        let beside = Beside::of(
            Path::new("/home/someone/Applications/ya-line-x86_64.AppImage"),
            &"0123456789abcdef".repeat(4),
        );
        let dir = Path::new("/home/someone/Applications");
        assert_eq!(
            beside.part,
            dir.join(".ya-line-x86_64.AppImage.update.0123456789abcdef.part")
        );
        assert_eq!(beside.staged, dir.join(".ya-line-x86_64.AppImage.update"));
        assert_eq!(beside.prev, dir.join(".ya-line-x86_64.AppImage.prev"));
    }

    #[test]
    fn a_swap_puts_the_new_file_in_place_and_keeps_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("ya-line-x86_64.AppImage");
        let beside = Beside::of(&target, &"0".repeat(64));
        fs::write(&target, "old").unwrap();
        fs::write(&beside.prev, "older").unwrap();
        fs::write(&beside.staged, "new").unwrap();
        swap(&beside.staged, &target, &beside.prev).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        assert_eq!(fs::read_to_string(&beside.prev).unwrap(), "old");
        assert!(!beside.staged.exists());
    }

    #[test]
    fn the_new_image_must_start_and_say_it_is_the_release() {
        let dir = tempfile::tempdir().unwrap();
        let version = Version::parse("1.0.1").unwrap();
        let image = |name: &str, script: &str| {
            let path = dir.path().join(name);
            fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let right = image("right", "echo 'ya-line 1.0.1+0123456789ab'");
        assert_eq!(probe(&right, &version), Ok(()));
        let other = image("other", "echo 'ya-line 1.0.0+0123456789ab'");
        assert!(
            probe(&other, &version)
                .unwrap_err()
                .contains("1.0.0, not 1.0.1")
        );
        let broken = image("broken", "echo 'fuse: device not found' >&2; exit 127");
        let why = probe(&broken, &version).unwrap_err();
        assert!(
            why.contains("did not start") && why.contains("fuse"),
            "{why}"
        );
        let silent = image("silent", "exit 0");
        assert!(probe(&silent, &version).is_err());
    }

    #[test]
    fn only_a_folder_one_can_write_takes_the_new_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(dir.path()).is_ok());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(writable(&dir.path().join("missing")).is_err());
    }
}
