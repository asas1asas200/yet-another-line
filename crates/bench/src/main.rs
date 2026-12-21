//! `ya-line-bench`: starts a Bench, runs a command in it and tears it down.
//!
//! ```text
//! ya-line-bench run --kind KIND [--vnc | --vnc-on ADDRESS:PORT] [--with FAKE,...] [--without FAKE,...] [--desktop-portal] [-- COMMAND ARGS...]
//! ya-line-bench windows
//! ya-line-bench drop WINDOW X Y URI...
//! ya-line-bench copy URI...
//! ya-line-bench clean
//! ```
//!
//! KIND is one of [`Kind::ALL`] and FAKE one of [`Fake::ALL`] or `portal`, which a Bench carries
//! only when asked; the usage names them.
//!
//! `--vnc-on` serves VNC on that address and port instead of a free port of the loopback
//! interface, such as `0.0.0.0:5900` in a container that publishes the port. `--desktop-portal`
//! runs sway's own desktop portal in a sway Bench, which takes pictures of the screen as a sway
//! session's does.
//!
//! `windows` prints the client windows of the X display `DISPLAY` names, one a line, by their
//! Structural signals only (ADR 0006): `id=0x… pid=… class=… viewable=yes|no width=… height=…`,
//! with `pid` and `class` empty when the window does not say. A command run in a Bench, such as
//! a test inside a container, looks with it.
//!
//! `drop` drags the `file://` addresses URI... onto the X window WINDOW (a number, `0x` for
//! hexadecimal) at X, Y on the screen of the display `DISPLAY` names, from a drag source of its
//! own, as a file manager does through the XDND protocol (`bench::x11::drop_files`), and prints
//! `accepted=yes|no finished=yes|no`: whether the window said it would take them while they were
//! over it, and whether it said it took them after the drop.
//!
//! `copy` holds the clipboard with the `file://` addresses URI... as a file manager's Ctrl+C does,
//! until another client takes it or an interrupt comes, and prints `asked=TARGET,...`: the forms
//! it was asked for them in.
//!
//! `clean` stops and removes the Benches whose program ended without tearing them down, as a test
//! run that was killed does; the next Bench that starts does the same.
//!
//! With a command, it runs in the caller's working directory and the exit status is the
//! command's. Without one, the Bench stays up until Enter is pressed at a terminal or the
//! program is interrupted, so that a person can attach by VNC. An interrupt (SIGINT, SIGTERM or
//! SIGHUP) is passed on to the command, and the Bench is torn down either way. Exit status 125
//! means `ya-line-bench` itself failed: a usage error, a Bench that did not start, or processes
//! left after teardown.

use std::io::{BufRead, IsTerminal};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bench::{Bench, Fake, Kind, Options};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

/// How the program is called, with every kind and fake there is.
fn usage() -> String {
    let kinds = Kind::ALL.map(Kind::name).join("|");
    let fakes = Fake::ALL.map(Fake::name).join(", ");
    format!(
        "usage: ya-line-bench run --kind {kinds} [--vnc | --vnc-on ADDRESS:PORT] \
         [--with FAKE,...] [--without FAKE,...] [--desktop-portal] [-- COMMAND ARGS...]
       ya-line-bench windows
       ya-line-bench drop WINDOW X Y URI...
       ya-line-bench copy URI...
       ya-line-bench clean
fakes: {fakes}, and {}, which a Bench carries only --with it",
        Fake::Portal.name()
    )
}

/// The exit status for a failure of `ya-line-bench` itself, as `env` and `timeout` use it.
const FAILED: u8 = 125;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("ya-line-bench: {message}\n{}", usage());
            ExitCode::from(FAILED)
        }
    }
}

/// The last interrupting signal received, or 0.
fn interrupts() -> Result<Arc<AtomicUsize>, String> {
    let received = Arc::new(AtomicUsize::new(0));
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        signal_hook::flag::register_usize(signal, Arc::clone(&received), signal as usize)
            .map_err(|e| format!("cannot handle signals: {e}"))?;
    }
    Ok(received)
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let (ours, command) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &args[args.len()..]),
    };
    let mut it = ours.iter();
    match it.next().map(String::as_str) {
        Some("run") => {}
        Some("windows") if ours.len() == 1 => return windows(),
        Some("drop") => return drop_files(&ours[1..]),
        Some("copy") => return copy_files(&ours[1..]),
        Some("clean") if ours.len() == 1 => {
            bench::remove_left_behind();
            return Ok(ExitCode::SUCCESS);
        }
        _ => return Err("the commands are `run`, `windows`, `drop`, `copy` and `clean`".into()),
    }
    let mut kind = None;
    let mut vnc = false;
    let mut vnc_on = None;
    let mut without = Vec::new();
    let mut with = Vec::new();
    let mut desktop_portal = false;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--desktop-portal" => desktop_portal = true,
            "--kind" => {
                let name = it.next().ok_or("--kind needs a value")?;
                kind = Some(Kind::from_name(name).ok_or(format!("unknown kind {name}"))?);
            }
            "--vnc" => vnc = true,
            "--vnc-on" => {
                let value = it.next().ok_or("--vnc-on needs ADDRESS:PORT")?;
                vnc_on = Some(
                    value
                        .parse::<std::net::SocketAddr>()
                        .ok()
                        .filter(|address| address.port() != 0)
                        .ok_or_else(|| format!("--vnc-on needs ADDRESS:PORT, not {value}"))?,
                );
            }
            "--without" => {
                for name in it.next().ok_or("--without needs a value")?.split(',') {
                    without.push(Fake::from_name(name).ok_or(format!("unknown fake {name}"))?);
                }
            }
            "--with" => {
                for name in it.next().ok_or("--with needs a value")?.split(',') {
                    with.push(Fake::from_name(name).ok_or(format!("unknown fake {name}"))?);
                }
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    let mut options = Options::new(kind.ok_or("--kind is required")?);
    for fake in with {
        options = options.with(fake);
    }
    for fake in without {
        options = options.without(fake);
    }
    if desktop_portal {
        options = options.desktop_portal();
    }
    if let Some(address) = vnc_on {
        options = options.vnc_on(address);
    } else if vnc {
        options = options.vnc();
    }
    // Signals are caught before anything starts, so an interrupt always ends in a teardown.
    let interrupted = interrupts()?;
    let cwd = std::env::current_dir().map_err(|e| format!("no working directory: {e}"))?;
    let bench = Bench::start(&options).map_err(|e| e.to_string())?;
    eprintln!(
        "Bench ready ({}): DISPLAY={} directory={}",
        bench.kind().name(),
        bench.display(),
        bench.dir().display()
    );
    match bench.vnc_port() {
        Some(port) if bench.view_only() => eprintln!(
            "Watch by VNC on 127.0.0.1 port {port} ({} is set): the server takes no input, asks \
             for no password and listens on the loopback interface only.",
            bench::WATCH_VAR
        ),
        Some(port) => match vnc_on {
            Some(address) => eprintln!(
                "Attach by VNC to port {port} on {}. The server asks for no password.",
                address.ip()
            ),
            None => eprintln!(
                "Attach by VNC to 127.0.0.1 port {port}, for example: vncviewer 127.0.0.1::{port}. \
                 The server asks for no password and listens on the loopback interface only."
            ),
        },
        None => {}
    }
    let code = match command.split_first() {
        Some((program, rest)) => {
            // At a terminal the command shares this program's process group, so an interrupt
            // typed there reaches both. Otherwise it gets a group of its own, which receives
            // whatever interrupt this program receives.
            let own_group = !std::io::stdin().is_terminal();
            let mut cmd = bench.command(program);
            cmd.args(rest).current_dir(&cwd);
            if own_group {
                std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
            }
            match cmd.spawn() {
                Ok(child) => wait_for_command(child, own_group, &interrupted),
                Err(e) => {
                    eprintln!("ya-line-bench: cannot run {program}: {e}");
                    ExitCode::from(if e.kind() == std::io::ErrorKind::NotFound {
                        127
                    } else {
                        126
                    })
                }
            }
        }
        None => {
            wait_for_stop(&interrupted);
            ExitCode::SUCCESS
        }
    };
    let teardown = bench.stop().map_err(|e| e.to_string())?;
    if !teardown.left.is_empty() {
        eprintln!(
            "ya-line-bench: processes left after teardown: {:?}",
            teardown.left
        );
        return Ok(ExitCode::from(FAILED));
    }
    Ok(code)
}

/// Waits for the command, passing an interrupt on to it, or to its whole process group when it
/// has its own; the exit status is the command's, or 128 and the signal's number when a signal
/// ended it.
fn wait_for_command(
    mut child: std::process::Child,
    own_group: bool,
    interrupted: &AtomicUsize,
) -> ExitCode {
    let mut passed_on = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                use std::os::unix::process::ExitStatusExt as _;
                let code = status
                    .code()
                    .or_else(|| status.signal().map(|s| 128 + s))
                    .unwrap_or(1);
                return ExitCode::from(u8::try_from(code).unwrap_or(1));
            }
            Ok(None) => {}
            Err(_) => return ExitCode::from(FAILED),
        }
        let signal = interrupted.load(Ordering::SeqCst);
        if signal != 0 && !passed_on {
            passed_on = true;
            if let (Some(pid), Ok(sig)) = (
                rustix::process::Pid::from_raw(i32::try_from(child.id()).unwrap_or(0)),
                i32::try_from(signal),
            ) && let Some(sig) = rustix::process::Signal::from_named_raw(sig)
            {
                let _ = if own_group {
                    rustix::process::kill_process_group(pid, sig)
                } else {
                    rustix::process::kill_process(pid, sig)
                };
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits for an interrupt, or for Enter when a person sits at the terminal. The end of input
/// alone does not stop the Bench, so it can run in the background.
fn wait_for_stop(interrupted: &AtomicUsize) {
    let entered = Arc::new(AtomicUsize::new(0));
    if std::io::stdin().is_terminal() {
        eprintln!("Press Enter or interrupt to stop the Bench.");
        let entered = Arc::clone(&entered);
        std::thread::spawn(move || {
            let mut line = String::new();
            if std::io::stdin()
                .lock()
                .read_line(&mut line)
                .is_ok_and(|n| n > 0)
            {
                entered.store(1, Ordering::SeqCst);
            }
        });
    } else {
        eprintln!("Interrupt (SIGINT or SIGTERM) to stop the Bench.");
    }
    while interrupted.load(Ordering::SeqCst) == 0 && entered.load(Ordering::SeqCst) == 0 {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `ya-line-bench windows`.
/// `drop WINDOW X Y URI...`: drags the addresses onto the window and says how it answered.
fn drop_files(args: &[String]) -> Result<ExitCode, String> {
    let [window, x, y, uris @ ..] = args else {
        return Err("drop needs WINDOW X Y and at least one URI".into());
    };
    if uris.is_empty() {
        return Err("drop needs at least one URI".into());
    }
    let display = std::env::var("DISPLAY").map_err(|_| "DISPLAY is not set".to_owned())?;
    let window = match window.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => window.parse(),
    }
    .map_err(|_| format!("{window} is not a window"))?;
    let place = |v: &String| v.parse::<i32>().map_err(|_| format!("{v} is not a place"));
    let dropped = bench::x11::drop_files(&display, window, (place(x)?, place(y)?), uris)
        .map_err(|e| e.to_string())?;
    let yes = |b: bool| if b { "yes" } else { "no" };
    println!(
        "accepted={} finished={}",
        yes(dropped.accepted),
        yes(dropped.finished)
    );
    Ok(ExitCode::SUCCESS)
}

/// `copy URI...`: holds the clipboard with the addresses as a file manager's Ctrl+C does, until
/// another client takes it or an interrupt; then says which targets were asked for.
fn copy_files(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() {
        return Err("copy needs at least one URI".into());
    }
    let display = std::env::var("DISPLAY").map_err(|_| "DISPLAY is not set".to_owned())?;
    let interrupted = interrupts()?;
    let copied = bench::x11::copy_files(&display, args).map_err(|e| e.to_string())?;
    eprintln!("The clipboard holds the files; interrupt (SIGINT or SIGTERM) to give it up.");
    while interrupted.load(Ordering::SeqCst) == 0 && !copied.lost() {
        std::thread::sleep(Duration::from_millis(100));
    }
    let asked = copied.asked().map_err(|e| e.to_string())?;
    println!("asked={}", asked.join(","));
    Ok(ExitCode::SUCCESS)
}

fn windows() -> Result<ExitCode, String> {
    let display = std::env::var("DISPLAY").map_err(|_| "DISPLAY is not set".to_owned())?;
    let windows = bench::x11::windows(&display).map_err(|e| e.to_string())?;
    let yes = |on: bool| if on { "yes" } else { "no" };
    for w in windows {
        println!(
            "id={:#x} pid={} class={} viewable={} width={} height={} x={} y={} \
             override-redirect={} transient-for={} type={}",
            w.id,
            w.pid.map(|p| p.to_string()).unwrap_or_default(),
            w.class.unwrap_or_default(),
            yes(w.viewable),
            w.width,
            w.height,
            w.x,
            w.y,
            yes(w.override_redirect),
            w.transient_for
                .map(|t| format!("{t:#x}"))
                .unwrap_or_default(),
            w.window_type
                .as_deref()
                .map(|t| t.trim_start_matches("_NET_WM_WINDOW_TYPE_"))
                .unwrap_or_default()
        );
    }
    Ok(ExitCode::SUCCESS)
}
