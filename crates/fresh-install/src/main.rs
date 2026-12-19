//! `ya-line-fresh-install`: a Fresh-install run (docs/fresh-install.md). It plays a new user on a
//! clean machine: a new container of a distribution's default desktop installation
//! (`container/desktop/images`), with no Wine, gets the built AppImage as if just downloaded and,
//! in a Bench with an empty home, installs, starts, reads the status and stops, then wipes and
//! installs again unless `--no-wipe` leaves that out. It exits 0 only when a Session ran and then
//! stopped cleanly. A run that failed leaves its records and logs in a directory it names; the
//! container it started is removed by its identifier whatever happens.
//!
//! ```text
//! ya-line-fresh-install DISTRIBUTION APPIMAGE [--kind x11|sway] [--profile ID] [--network]
//!                   [--no-runtime-route] [--no-wipe] [--keep [ADDRESS:]PORT] [--timeout MINUTES]
//! ya-line-fresh-install --list
//! ```
//!
//! It runs from the checkout, with `YA_LINE_BENCH_STATIC` naming a static `ya-line-bench`, the
//! pinned Runtime's archive in `target/test-assets` (or where `YA_LINE_TEST_ASSETS` says) and the
//! built Stand-in in `target/stand-in`: `scripts/fresh-install-run` provides them all. Exit status
//! 1 means the run failed, 2 that it could not be made.

mod images;

use std::fs;
use std::io::{BufRead, IsTerminal};
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use images::Images;
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use ya_line::profile::{self, Profile};
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

const USAGE: &str = "usage: ya-line-fresh-install DISTRIBUTION APPIMAGE [--kind x11|sway] \
[--profile ID] [--network] [--no-runtime-route] [--no-wipe] [--keep [ADDRESS:]PORT] \
[--timeout MINUTES]
       ya-line-fresh-install --list";

/// The list of distributions, in the checkout.
const LIST: &str = "container/desktop/images";
/// The script that plays the user, in the checkout.
const INSIDE: &str = "crates/fresh-install/run-inside";
/// The built Stand-in's installer, in the checkout.
const STAND_IN_INSTALLER: &str = "target/stand-in/stand-in-setup.exe";
/// Where runs leave their records and logs, in the checkout.
const EVIDENCE: &str = "target/fresh-install";
/// The port the Bench serves VNC on inside the container, when the run is kept.
const VNC_INSIDE: u16 = 5900;
/// The label of every container a run starts.
const LABEL: &str = "ya-line.fresh-install";
/// The Bench's log in the evidence directory: what `ya-line-bench` and the user's steps said on the
/// standard error.
const BENCH_LOG: &str = "bench.log";
/// The exit status of a `ya-line-bench` that failed itself (`docs/bench.md`).
const BENCH_FAILED: i32 = 125;
/// The App profile a run uses when none is named, whatever ya-line's own default is.
const STAND_IN: &str = "stand-in";
/// How long the run's steps get to keep their logs and end once the run is ended from here.
const STOP_GRACE: Duration = Duration::from_secs(60);
/// The longest timeout, in minutes.
const LONGEST: u64 = 24 * 60;

/// What a run is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    distribution: String,
    appimage: PathBuf,
    kind: String,
    /// The App profile the run chooses in the configuration, when one is named.
    profile: Option<String>,
    network: bool,
    /// Whether the Runtime's download address has a route: without one, as for the full
    /// AppImage, which carries the Runtime's archive, the local server does not serve it.
    runtime_route: bool,
    /// Whether the run wipes everything, the settings too, once the first Session stopped, and
    /// installs and starts again; `--no-wipe` leaves that out, for a run that proves nothing else
    /// the Wipe would differ in (`scripts/release-check`).
    wipe: bool,
    /// The Host's address and port to publish the Bench's VNC on, when the run is kept.
    keep: Option<SocketAddr>,
    timeout: Duration,
}

impl Asked {
    /// The App profile the run uses: the one named, else the Stand-in's.
    fn profile(&self) -> &str {
        self.profile.as_deref().unwrap_or(STAND_IN)
    }

    /// The App profile the run chooses in the configuration, as a user would; empty for none. When
    /// none is named, the Stand-in's is chosen if ya-line's default is another.
    fn profile_to_choose(&self) -> String {
        match &self.profile {
            Some(named) => named.clone(),
            None if profile::DEFAULT == STAND_IN => String::new(),
            None => STAND_IN.to_owned(),
        }
    }
}

/// `PORT` on the loopback interface, or `ADDRESS:PORT`; never port 0.
fn keep_at(value: &str) -> Result<SocketAddr, String> {
    value
        .parse::<u16>()
        .map(|port| SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .or_else(|_| value.parse::<SocketAddr>())
        .ok()
        .filter(|at| at.port() != 0)
        .ok_or_else(|| format!("--keep needs PORT or ADDRESS:PORT, not {value}"))
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut positional = Vec::new();
    let mut asked = Asked {
        distribution: String::new(),
        appimage: PathBuf::new(),
        kind: "x11".into(),
        profile: None,
        network: false,
        runtime_route: true,
        wipe: true,
        keep: None,
        timeout: Duration::from_secs(30 * 60),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--kind" => match value()?.as_str() {
                kind @ ("x11" | "sway") => asked.kind = kind.into(),
                other => return Err(format!("no Bench kind {other}: x11 or sway")),
            },
            "--profile" => asked.profile = Some(value()?.clone()),
            "--network" => asked.network = true,
            "--no-runtime-route" => asked.runtime_route = false,
            "--no-wipe" => asked.wipe = false,
            "--keep" => asked.keep = Some(keep_at(value()?)?),
            "--timeout" => {
                let minutes = value()?
                    .parse::<u64>()
                    .ok()
                    .filter(|m| (1..=LONGEST).contains(m))
                    .ok_or(format!("--timeout needs minutes, from 1 to {LONGEST}"))?;
                asked.timeout = Duration::from_secs(minutes * 60);
            }
            other if other.starts_with('-') => return Err(format!("unknown option {other}")),
            _ => positional.push(arg),
        }
    }
    let [distribution, appimage] = positional[..] else {
        return Err("a distribution and an AppImage are needed".into());
    };
    // With the network, ya-line could download the Runtime from its real address, which the run
    // cannot see: it could not tell a carried archive from a download.
    if asked.network && !asked.runtime_route {
        return Err("--no-runtime-route cannot go with --network".into());
    }
    asked.distribution = distribution.clone();
    asked.appimage = PathBuf::from(appimage);
    Ok(asked)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--list"] {
        return match read_list() {
            Ok(images) => {
                for d in images.distributions {
                    println!("{}", d.name);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ya-line-fresh-install: {e}");
                ExitCode::from(2)
            }
        };
    }
    let asked = match parse(&args) {
        Ok(asked) => asked,
        Err(e) => {
            eprintln!("ya-line-fresh-install: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match fresh_install(&asked) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("ya-line-fresh-install: {e}");
            ExitCode::from(2)
        }
    }
}

fn read_list() -> Result<Images, String> {
    let text = fs::read_to_string(LIST)
        .map_err(|e| format!("{LIST} cannot be read ({e}): run this from the checkout"))?;
    Images::parse(&text).map_err(|e| format!("{LIST}: {e}"))
}

/// Where a Fresh-install run takes its parts from. The Runtime's archive, the installer and the
/// fonts ya-line offers are files only when the Bench's local server serves them.
struct Parts {
    image: String,
    bench: PathBuf,
    inside: PathBuf,
    runtime_archive: Option<PathBuf>,
    runtime_path: String,
    installer: Option<PathBuf>,
    installer_path: String,
    /// Each font ya-line offers, which installing downloads for what the distribution's fonts do
    /// not cover (`docs/fonts.md`), with the path the local server serves it at.
    fonts: Vec<(PathBuf, String)>,
}

/// Where the fonts the local server serves are, inside the run's container, each at its path.
const FONTS_WWW: &str = "/test/fonts-www";

fn absolute(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The path an address is served at by the Bench's local server: the address without `https://`.
fn served_at(url: &str) -> String {
    url.trim_start_matches("https://").to_owned()
}

/// The path the Bench's local server serves a font's address at: it takes the path it is asked for
/// decoded, and the fonts' addresses escape brackets alone.
fn font_served_at(url: &str) -> String {
    served_at(url).replace("%5B", "[").replace("%5D", "]")
}

fn parts(asked: &Asked) -> Result<Parts, String> {
    let images = read_list()?;
    let names: Vec<&str> = images
        .distributions
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    if images.distribution(&asked.distribution).is_none() {
        return Err(format!(
            "no distribution {} in {LIST}; there are: {}",
            asked.distribution,
            names.join(", ")
        ));
    }
    let profile = Profile::built_in(asked.profile()).ok_or_else(|| {
        format!(
            "no App profile {}; there are: {}",
            asked.profile(),
            profile::IDS.join(", ")
        )
    })?;
    let installer_url = profile.installer.url;
    let on_no_network = installer_url
        .trim_start_matches("https://")
        .split(['/', ':'])
        .next()
        .is_some_and(|host| host.ends_with(".invalid"));
    if asked.network && on_no_network {
        return Err(format!(
            "the {} profile's installer, {installer_url}, is on no network: only the Bench's \
             local server serves it, so the run cannot use the real network",
            asked.profile()
        ));
    }
    let manifest = Manifest::parse(BUILT_IN)?;
    let pin = manifest.recommended();
    let assets = std::env::var_os("YA_LINE_TEST_ASSETS")
        .map_or_else(|| PathBuf::from("target/test-assets"), PathBuf::from);
    let file = pin.url.rsplit('/').next().unwrap_or_default();
    let runtime_archive = if asked.network || !asked.runtime_route {
        None
    } else {
        Some(absolute(&assets.join(file)).map_err(|e| {
            format!("the pinned Runtime's archive is missing ({e}): run scripts/fetch-test-assets")
        })?)
    };
    // Only the Stand-in's installer is built here; another profile's comes from the network.
    let installer = if asked.network {
        None
    } else if asked.profile() == STAND_IN {
        Some(absolute(Path::new(STAND_IN_INSTALLER)).map_err(|e| {
            format!("the Stand-in's installer is missing ({e}): run scripts/build-stand-in --here")
        })?)
    } else {
        return Err(format!(
            "the local server has no installer for the {} profile: run it with --network",
            asked.profile()
        ));
    };
    let fonts = if asked.network {
        Vec::new()
    } else {
        ya_line::fonts::OFFERS
            .iter()
            .map(|offer| {
                let file = offer.url.rsplit('/').next().unwrap_or_default();
                let served = font_served_at(offer.url);
                if served.contains('%') {
                    return Err(format!(
                        "{}: an escape the local server path keeps",
                        offer.url
                    ));
                }
                absolute(&assets.join(file))
                    .map(|path| (path, served))
                    .map_err(|e| {
                        format!(
                            "a font ya-line offers is missing ({e}): run scripts/fetch-test-assets"
                        )
                    })
            })
            .collect::<Result<Vec<_>, String>>()?
    };
    let bench = std::env::var_os("YA_LINE_BENCH_STATIC")
        .map(PathBuf::from)
        .ok_or("YA_LINE_BENCH_STATIC must name a static ya-line-bench")?;
    let built = Command::new("scripts/build-desktop-image")
        .arg(&asked.distribution)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("scripts/build-desktop-image: {e}"))?;
    if !built.status.success() {
        return Err(format!(
            "the image of {} could not be built",
            asked.distribution
        ));
    }
    Ok(Parts {
        image: String::from_utf8_lossy(&built.stdout).trim().to_owned(),
        bench: absolute(&bench)?,
        inside: absolute(Path::new(INSIDE))?,
        runtime_archive,
        runtime_path: served_at(&pin.url),
        installer,
        installer_path: served_at(&installer_url),
        fonts,
    })
}

/// A container this run started, removed by its identifier when this ends, whatever happens.
struct Container {
    id: String,
    removed: bool,
}

impl Container {
    fn id(&self) -> &str {
        &self.id
    }

    /// Whether Docker still knows the container; `None` when Docker cannot say.
    fn exists(&self) -> Option<bool> {
        docker()
            .args(["ps", "-a", "-q", "--no-trunc", "--filter"])
            .arg(format!("id={}", self.id))
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| !String::from_utf8_lossy(&out.stdout).trim().is_empty())
    }

    /// Removes it, and says so unless Docker then says it is gone.
    fn remove(&mut self) -> bool {
        let _ = docker()
            .args(["rm", "-f", &self.id])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        self.removed = self.exists() == Some(false);
        if !self.removed {
            eprintln!(
                "ya-line-fresh-install: the container {} could not be removed",
                self.id
            );
        }
        self.removed
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        if !self.removed {
            self.remove();
        }
    }
}

/// The last interrupting signal received, or 0.
fn interrupts() -> Result<Arc<AtomicUsize>, String> {
    let received = Arc::new(AtomicUsize::new(0));
    for signal in [SIGINT, SIGTERM, SIGHUP, SIGQUIT] {
        let received = Arc::clone(&received);
        signal_hook::flag::register_usize(signal, received, usize::try_from(signal).unwrap_or(1))
            .map_err(|e| format!("signals cannot be caught: {e}"))?;
    }
    Ok(received)
}

/// Whether the Docker daemon confines containers with AppArmor, whose default profile refuses the
/// FUSE mount an AppImage makes. The daemon is asked: from inside a container, this file system
/// does not show whether the Host has AppArmor.
fn docker_confines_with_apparmor() -> bool {
    Command::new("docker")
        .args(["info", "--format", "{{json .SecurityOptions}}"])
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("name=apparmor"))
}

/// The `docker create` arguments of a run.
fn run_args(asked: &Asked, parts: &Parts, evidence: &Path, apparmor: bool) -> Vec<String> {
    let me = fs::metadata("/proc/self").map_or((1000, 1000), |m| (m.uid(), m.gid()));
    let mut args: Vec<String> = [
        "create",
        "--init",
        "--label",
        LABEL,
        "--device",
        "/dev/fuse",
        "--cap-add",
        "SYS_ADMIN",
        // As on a desktop: no system calls refused, such as the one Wine's 32-bit programs need,
        // and shared memory as large as a desktop's.
        "--security-opt",
        "seccomp=unconfined",
        "--shm-size",
        "2g",
    ]
    .map(String::from)
    .to_vec();
    if apparmor {
        args.extend(["--security-opt".into(), "apparmor=unconfined".into()]);
    }
    // The image's entry point runs the command as this user (container/desktop/).
    args.extend(["--env".into(), format!("YA_LINE_UID={}", me.0)]);
    args.extend(["--env".into(), format!("YA_LINE_GID={}", me.1)]);
    // No network at all unless the real network is asked for. A kept run publishes its VNC port,
    // which takes Docker's network; it then resolves no names, so that its downloads still cannot
    // reach the real network.
    match (&asked.keep, asked.network) {
        (Some(at), network) => {
            args.extend(["-p".into(), format!("{at}:{VNC_INSIDE}")]);
            if !network {
                args.extend(["--dns".into(), "127.0.0.1".into()]);
            }
        }
        (None, false) => args.extend(["--network".into(), "none".into()]),
        (None, true) => {}
    }
    let mut mount = |from: &Path, to: &str, readonly: bool| {
        let source = csv_field(&format!("source={}", from.display()));
        let mode = if readonly { ",readonly" } else { "" };
        args.extend([
            "--mount".into(),
            format!("type=bind,{source},target={to}{mode}"),
        ]);
    };
    mount(&asked.appimage, "/test/ya-line.AppImage", true);
    mount(&parts.bench, "/test/ya-line-bench", true);
    mount(&parts.inside, "/test/run-inside", true);
    if let Some(archive) = &parts.runtime_archive {
        mount(archive, "/test/runtime-archive", true);
    }
    if let Some(installer) = &parts.installer {
        mount(installer, "/test/installer", true);
    }
    for (font, served) in &parts.fonts {
        mount(font, &format!("{FONTS_WWW}/{served}"), true);
    }
    mount(evidence, "/evidence", false);
    args.push(parts.image.clone());
    // The Bench's own messages, such as the VNC port inside the container, go to its log: what
    // the run shows is the user's steps.
    args.extend([
        "/bin/sh".into(),
        "-c".into(),
        format!("exec \"$@\" 2>>/evidence/{BENCH_LOG}"),
        "sh".into(),
    ]);
    args.extend(["/test/ya-line-bench".into(), "run".into(), "--kind".into()]);
    args.push(asked.kind.clone());
    if asked.keep.is_some() {
        args.extend(["--vnc-on".into(), format!("0.0.0.0:{VNC_INSIDE}")]);
    }
    let yes_no = |b: bool| if b { "yes" } else { "no" }.to_owned();
    args.extend([
        "--".into(),
        "/test/run-inside".into(),
        parts.runtime_path.clone(),
        parts.installer_path.clone(),
        asked.profile_to_choose(),
        yes_no(asked.network),
        yes_no(asked.keep.is_some()),
        yes_no(asked.runtime_route),
        yes_no(asked.wipe),
    ]);
    args
}

/// The `docker create` arguments `args` with `label`, `KEY=VALUE`, when one is given: the release
/// check gives each of its parts one (`YA_LINE_CONTAINER_LABEL`, docs/checks.md), so that it can
/// remove the container of a run whose part it ended before the run removed it.
fn labelled(mut args: Vec<String>, label: Option<String>) -> Vec<String> {
    if let Some(label) = label.filter(|label| !label.is_empty()) {
        // After `create`, before the image and its command.
        args.insert(1, label);
        args.insert(1, "--label".to_owned());
    }
    args
}

/// A field of `--mount`'s comma-separated value, quoted when it holds a comma or a quote.
fn csv_field(field: &str) -> String {
    if field.contains([',', '"']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// A `docker` command in a process group of its own, so that an interrupt typed at a terminal
/// reaches this program alone, which then decides what the run does. It reads nothing: the
/// terminal's input is this program's.
fn docker() -> Command {
    let mut command = Command::new("docker");
    command.process_group(0).stdin(Stdio::null());
    command
}

/// A duration of whole minutes, as said: `1 minute`, `30 minutes`.
fn minutes(duration: Duration) -> String {
    match duration.as_secs() / 60 {
        1 => "1 minute".to_owned(),
        n => format!("{n} minutes"),
    }
}

fn seconds_since_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// How a run's wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// The container ended with this exit status.
    Exited(i32),
    Interrupted,
    TimedOut,
}

/// A new directory for a run's records and logs, named after the run and the second it starts; a
/// run that starts in the same second as another of the same name gets the next free name.
fn evidence_dir(asked: &Asked) -> Result<PathBuf, String> {
    fs::create_dir_all(EVIDENCE).map_err(|e| format!("{EVIDENCE}: {e}"))?;
    let name = format!(
        "{}-{}-{}",
        asked.distribution,
        asked.kind,
        seconds_since_epoch()
    );
    for n in 0..100 {
        let dir = Path::new(EVIDENCE).join(if n == 0 {
            name.clone()
        } else {
            format!("{name}-{n}")
        });
        match fs::create_dir(&dir) {
            Ok(()) => return absolute(&dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    Err(format!("{EVIDENCE} has no free name for {name}"))
}

/// Runs one Fresh-install run; `Ok(true)` when a Session ran and stopped cleanly.
fn fresh_install(asked: &Asked) -> Result<bool, String> {
    let parts = parts(asked)?;
    let appimage = absolute(&asked.appimage)?;
    let asked = Asked {
        appimage,
        ..asked.clone()
    };
    let evidence = evidence_dir(&asked)?;
    let ran = run(&asked, &parts, &evidence);
    // A run that could not start its container has nothing to leave.
    if ran.is_err() {
        let _ = fs::remove_dir_all(&evidence);
    }
    ran
}

/// Starts the run's container, waits for it and removes it; the records and logs stay in
/// `evidence` unless the run passed.
fn run(asked: &Asked, parts: &Parts, evidence: &Path) -> Result<bool, String> {
    println!(
        "Fresh-install run: {}, Bench {}, App profile {}, {}{}",
        asked.distribution,
        asked.kind,
        asked.profile(),
        if asked.network {
            "downloads from the network"
        } else {
            "downloads from the Bench's local server without any network"
        },
        if asked.wipe {
            ""
        } else {
            ", without the Wipe and the second install"
        }
    );
    // From here an interrupt ends the run through its teardown: nothing started is left behind.
    let interrupted = interrupts()?;
    // Created first, so that its identifier is known even when it cannot start, such as when the
    // port to publish is taken: it is removed by that identifier either way.
    let created = docker()
        .args(labelled(
            run_args(asked, parts, evidence, docker_confines_with_apparmor()),
            std::env::var("YA_LINE_CONTAINER_LABEL").ok(),
        ))
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("docker: {e}"))?;
    let id = String::from_utf8_lossy(&created.stdout).trim().to_owned();
    if !created.status.success() || id.is_empty() {
        return Err("the container could not be created".into());
    }
    let mut container = Container { id, removed: false };
    let started = docker()
        .args(["start", container.id()])
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("docker: {e}"))?;
    if !started.success() {
        return Err("the container could not be started".into());
    }
    // The steps are shown as they come; the run goes on without them if they cannot be.
    let logs = docker().args(["logs", "-f", container.id()]).spawn();
    let ended = wait(asked, &container, evidence, &interrupted);
    if let Ok(mut logs) = logs {
        let _ = logs.kill();
        let _ = logs.wait();
    }
    if let Ok(out) = docker().args(["logs", container.id()]).output() {
        let mut text = out.stdout;
        text.extend_from_slice(&out.stderr);
        let _ = fs::write(evidence.join("container.log"), text);
    }
    let removed = container.remove();
    // The kept run's signals between this program and the steps are no evidence.
    for signal in ["ready", "release"] {
        let _ = fs::remove_file(evidence.join(signal));
    }
    let passed = matches!(ended, Ended::Exited(0)) && removed;
    match ended {
        Ended::Exited(0) if removed => {
            let _ = fs::remove_dir_all(evidence);
            println!(
                "A Session ran and stopped cleanly on {} ({}).",
                asked.distribution, asked.kind
            );
        }
        Ended::Exited(0) => {}
        Ended::Exited(BENCH_FAILED) => eprintln!(
            "The run failed: the Bench did not start, or left processes after its teardown \
             ({BENCH_LOG} says which)."
        ),
        Ended::Exited(code) => eprintln!("The run failed (exit status {code})."),
        Ended::Interrupted => eprintln!("The run was interrupted."),
        Ended::TimedOut => eprintln!(
            "The run did not end within its timeout, {}.",
            minutes(asked.timeout)
        ),
    }
    if !passed {
        eprintln!(
            "The records and logs of this run are in {}",
            evidence.display()
        );
    }
    Ok(passed)
}

/// Waits for the container to end. A kept run announces how to attach once its Session runs, or
/// once it failed, and ends when Enter is pressed or an interrupt comes. Otherwise an interrupt or
/// the timeout ends the run: its steps are asked to end and keep their logs, and are given
/// [`STOP_GRACE`]; a further interrupt ends it at once. The timeout does not count while a kept run
/// waits.
fn wait(asked: &Asked, container: &Container, evidence: &Path, interrupted: &AtomicUsize) -> Ended {
    let Ok(mut waiter) = docker()
        .args(["wait", container.id()])
        .stdout(Stdio::piped())
        .spawn()
    else {
        return Ended::Exited(-1);
    };
    let entered = Arc::new(AtomicBool::new(false));
    let mut deadline = Instant::now() + asked.timeout;
    // What a kept run waits with, `running` or `failed`, once it waits.
    let mut kept: Option<String> = None;
    let mut released = false;
    // Why the run is being ended from here, and until when its steps may take.
    let mut ending: Option<(Ended, Instant)> = None;
    loop {
        if let Ok(Some(_)) = waiter.try_wait() {
            let status = exit_status(&mut waiter);
            return ending.map_or(Ended::Exited(status), |(why, _)| why);
        }
        let signal = interrupted.swap(0, Ordering::SeqCst);
        let now = Instant::now();
        if let Some((why, until)) = ending {
            if signal != 0 || now > until {
                let _ = waiter.kill();
                let _ = waiter.wait();
                return why;
            }
        } else if kept.is_some() && !released && (signal != 0 || entered.load(Ordering::SeqCst)) {
            released = true;
            deadline = now + asked.timeout;
            let _ = fs::write(evidence.join("release"), b"");
            if kept.as_deref() == Some("running") {
                println!("Stopping the Session.");
            }
        } else if signal != 0 || ((kept.is_none() || released) && now > deadline) {
            let why = if signal != 0 {
                Ended::Interrupted
            } else {
                Ended::TimedOut
            };
            ending = Some((why, now + STOP_GRACE));
            let _ = docker()
                .args(["kill", "--signal", "TERM", container.id()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            eprintln!(
                "Ending the run: its steps keep their logs and end, within {} seconds; another \
                 interrupt ends it at once.",
                STOP_GRACE.as_secs()
            );
        }
        if kept.is_none()
            && asked.keep.is_some()
            && let Ok(what) = fs::read_to_string(evidence.join("ready"))
        {
            let what = what.trim().to_owned();
            announce(asked, &what, &entered);
            kept = Some(what);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// The exit status `docker wait` printed.
fn exit_status(waiter: &mut Child) -> i32 {
    let mut line = String::new();
    if let Some(stdout) = waiter.stdout.take() {
        let _ = std::io::BufReader::new(stdout).read_line(&mut line);
    }
    line.trim().parse().unwrap_or(-1)
}

/// Says how to attach to a kept run, which waits with its Session running or after it failed, and
/// how to end it.
fn announce(asked: &Asked, what: &str, entered: &Arc<AtomicBool>) {
    let Some(at) = asked.keep else {
        return;
    };
    let port = at.port();
    let state = if what == "running" {
        "The Session runs."
    } else {
        "The run failed, and its Bench is kept as it was."
    };
    if at.ip().is_unspecified() {
        println!(
            "{state} Attach by VNC to port {port} at any address of this machine, for example: \
             vncviewer 127.0.0.1::{port}. The server asks for no password: whoever reaches the \
             port can use the desktop."
        );
    } else {
        let address = at.ip();
        println!(
            "{state} Attach by VNC to {address} port {port}, for example: vncviewer \
             {address}::{port}. The server asks for no password."
        );
    }
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        // An Enter typed while the run was installing must not end it now.
        let _ = rustix::termios::tcflush(&stdin, rustix::termios::QueueSelector::IFlush);
        println!("Press Enter to end the run.");
        let entered = Arc::clone(entered);
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = std::io::stdin().lock().read_line(&mut line);
            entered.store(true, Ordering::SeqCst);
        });
    } else {
        println!("Interrupt this command (SIGINT or SIGTERM) to end the run.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_run_is_asked_for_by_distribution_and_appimage() {
        let asked = parse(&args("arch ya-line.AppImage")).unwrap();
        assert_eq!(asked.distribution, "arch");
        assert_eq!(asked.appimage, PathBuf::from("ya-line.AppImage"));
        assert_eq!(asked.kind, "x11");
        assert_eq!(asked.profile, None);
        assert_eq!(asked.profile(), profile::DEFAULT);
        assert!(!asked.network);
        assert!(asked.runtime_route);
        assert!(
            !parse(&args("arch a --no-runtime-route"))
                .unwrap()
                .runtime_route
        );
        assert!(asked.wipe);
        let unwiped = parse(&args("arch a --no-wipe --no-runtime-route")).unwrap();
        assert!(!unwiped.wipe);
        assert!(!unwiped.runtime_route);
        assert!(parse(&args("arch a --network --no-runtime-route")).is_err());
        assert_eq!(asked.keep, None);
        let kept = parse(&args("arch a --kind sway --keep 5901 --timeout 5")).unwrap();
        assert_eq!(kept.kind, "sway");
        assert_eq!(kept.keep, Some(SocketAddr::from(([127, 0, 0, 1], 5901))));
        assert_eq!(kept.timeout, Duration::from_secs(300));
        let open = parse(&args("arch a --keep 0.0.0.0:5900 --profile other")).unwrap();
        assert_eq!(open.keep, Some(SocketAddr::from(([0, 0, 0, 0], 5900))));
        assert_eq!(open.profile(), "other");
        assert!(parse(&args("arch")).is_err());
        assert!(parse(&args("arch a b")).is_err());
        assert!(parse(&args("arch a --kind wayland")).is_err());
        assert!(parse(&args("arch a --keep somewhere")).is_err());
        assert!(parse(&args("arch a --keep 70000")).is_err());
        assert!(parse(&args("arch a --keep 0")).is_err());
        assert!(parse(&args("arch a --keep 0.0.0.0:0")).is_err());
        assert!(parse(&args("arch a --timeout 0")).is_err());
        assert!(parse(&args("arch a --timeout 1441")).is_err());
        assert!(parse(&args("arch a --timeout 99999999999999999")).is_err());
        assert!(parse(&args("arch a --frobnicate")).is_err());
    }

    fn parts(installer: bool) -> Parts {
        Parts {
            image: "ya-line-desktop:test".into(),
            bench: "/c/ya-line-bench".into(),
            inside: "/c/run-inside".into(),
            runtime_archive: installer.then(|| "/c/runtime.tar.xz".into()),
            runtime_path: "example.org/runtime.tar.xz".into(),
            installer: installer.then(|| "/c/setup.exe".into()),
            installer_path: "stand-in.ya-line.invalid/setup.exe".into(),
            fonts: if installer {
                vec![(
                    "/c/NotoSansThai.ttf".into(),
                    "example.org/f/NotoSansThai.ttf".into(),
                )]
            } else {
                Vec::new()
            },
        }
    }

    /// The value after `option` in `args`, each one.
    fn values<'a>(args: &'a [String], option: &str) -> Vec<&'a str> {
        args.windows(2)
            .filter(|w| w[0] == option)
            .map(|w| w[1].as_str())
            .collect()
    }

    #[test]
    fn a_run_has_no_network_unless_asked_and_a_kept_one_resolves_no_names() {
        let evidence = Path::new("/c/evidence");
        let plain = run_args(
            &parse(&args("arch a")).unwrap(),
            &parts(true),
            evidence,
            false,
        );
        assert_eq!(values(&plain, "--network"), ["none"]);
        assert!(values(&plain, "-p").is_empty());
        let kept = parse(&args("arch a --keep 5901")).unwrap();
        let kept = run_args(&kept, &parts(true), evidence, false);
        assert!(values(&kept, "--network").is_empty());
        assert_eq!(values(&kept, "-p"), ["127.0.0.1:5901:5900"]);
        assert_eq!(values(&kept, "--dns"), ["127.0.0.1"]);
        assert_eq!(values(&kept, "--vnc-on"), ["0.0.0.0:5900"]);
        let open = parse(&args("arch a --network")).unwrap();
        let open = run_args(&open, &parts(false), evidence, true);
        assert!(values(&open, "--network").is_empty());
        assert!(values(&open, "--dns").is_empty());
        assert_eq!(
            values(&open, "--security-opt"),
            ["seccomp=unconfined", "apparmor=unconfined"]
        );
        assert!(!open.iter().any(|a| a.contains("/test/installer")));
        assert!(!open.iter().any(|a| a.contains("/test/runtime-archive")));
        assert!(!open.iter().any(|a| a.contains(FONTS_WWW)));
        // The last arguments are run-inside's: paths, profile, network, keep, runtime route, wipe.
        assert_eq!(open[open.len() - 5..], ["", "yes", "no", "yes", "yes"]);
        let named = parse(&args("arch a --profile stand-in")).unwrap();
        let named = run_args(&named, &parts(true), evidence, false);
        assert_eq!(
            named[named.len() - 5..],
            ["stand-in", "no", "no", "yes", "yes"]
        );
        // Without a route to the Runtime's address, nothing serves it.
        let full = parse(&args("arch a --no-runtime-route")).unwrap();
        let mut without = parts(true);
        without.runtime_archive = None;
        let full = run_args(&full, &without, evidence, false);
        assert!(!full.iter().any(|a| a.contains("/test/runtime-archive")));
        assert_eq!(full[full.len() - 2..], ["no", "yes"]);
        // Without the Wipe, run-inside is told so, and nothing else changes.
        let unwiped = parse(&args("arch a --no-wipe")).unwrap();
        let unwiped = run_args(&unwiped, &parts(true), evidence, false);
        let wiped = run_args(
            &parse(&args("arch a")).unwrap(),
            &parts(true),
            evidence,
            false,
        );
        assert_eq!(unwiped[unwiped.len() - 1], "no");
        assert_eq!(unwiped[..unwiped.len() - 1], wiped[..wiped.len() - 1]);
    }

    #[test]
    fn a_run_uses_the_stand_in_unless_another_profile_is_named() {
        let plain = parse(&args("arch a")).unwrap();
        assert_eq!(plain.profile(), STAND_IN);
        // Chosen in the configuration only when ya-line's default is another.
        let chosen = plain.profile_to_choose();
        if profile::DEFAULT == STAND_IN {
            assert_eq!(chosen, "");
        } else {
            assert_eq!(chosen, STAND_IN);
        }
        let named = parse(&args("arch a --profile other")).unwrap();
        assert_eq!(named.profile_to_choose(), "other");
    }

    #[test]
    fn a_run_runs_as_the_caller_without_system_calls_refused() {
        let evidence = Path::new("/c/evidence");
        let created = run_args(
            &parse(&args("arch a")).unwrap(),
            &parts(true),
            evidence,
            false,
        );
        assert!(!created.iter().any(|a| a == "--user"));
        let env = values(&created, "--env");
        assert!(env.iter().any(|e| e.starts_with("YA_LINE_UID=")), "{env:?}");
        assert!(env.iter().any(|e| e.starts_with("YA_LINE_GID=")), "{env:?}");
        assert_eq!(values(&created, "--security-opt"), ["seccomp=unconfined"]);
        assert_eq!(values(&created, "--shm-size"), ["2g"]);
        assert!(
            values(&created, "--mount").contains(&"type=bind,source=/c/evidence,target=/evidence"),
            "{created:?}"
        );
        assert!(
            values(&created, "--mount")
                .contains(&"type=bind,source=/c/setup.exe,target=/test/installer,readonly"),
            "{created:?}"
        );
        // Each font ya-line offers, at the path the local server serves it at.
        assert!(
            values(&created, "--mount").contains(
                &"type=bind,source=/c/NotoSansThai.ttf,target=/test/fonts-www/example.org/f/NotoSansThai.ttf,readonly"
            ),
            "{created:?}"
        );
    }

    #[test]
    fn a_font_is_served_at_its_address_with_its_brackets_decoded() {
        assert_eq!(
            font_served_at("https://example.org/ofl/NotoEmoji%5Bwght%5D.ttf"),
            "example.org/ofl/NotoEmoji[wght].ttf"
        );
        for offer in ya_line::fonts::OFFERS {
            assert!(!font_served_at(offer.url).contains('%'), "{}", offer.url);
        }
    }

    #[test]
    fn a_mount_source_with_a_comma_or_a_quote_is_quoted() {
        assert_eq!(csv_field("source=/a/b"), "source=/a/b");
        assert_eq!(csv_field("source=/a,b"), "\"source=/a,b\"");
        assert_eq!(csv_field("source=/a\"b"), "\"source=/a\"\"b\"");
    }

    #[test]
    fn the_release_checks_label_goes_before_the_image() {
        let plain = args("create --init --label ya-line.fresh-install image /test/run");
        assert_eq!(labelled(plain.clone(), None), plain);
        assert_eq!(labelled(plain.clone(), Some(String::new())), plain);
        assert_eq!(
            labelled(plain, Some("ya-line.release-check=run/part".to_owned())),
            args(
                "create --label ya-line.release-check=run/part \
                 --init --label ya-line.fresh-install image /test/run"
            )
        );
    }

    #[test]
    fn a_timeout_is_said_in_minutes() {
        assert_eq!(minutes(Duration::from_secs(60)), "1 minute");
        assert_eq!(minutes(Duration::from_secs(30 * 60)), "30 minutes");
    }

    #[test]
    fn a_download_is_served_where_its_address_says() {
        assert_eq!(
            served_at("https://stand-in.ya-line.invalid/stand-in-setup.exe"),
            "stand-in.ya-line.invalid/stand-in-setup.exe"
        );
    }
}
