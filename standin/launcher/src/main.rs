//! `stand-in-launcher.exe`: starts the Stand-in's main program beside it and ends, as LINE's
//! launcher starts LINE. Its arguments are passed on. With `--helper PIPE` it is the main
//! program's helper instead: it connects to the main program's pipe and waits for its one byte,
//! running while the main program asks Windows about it (`helper.rs` of the main program).

#![windows_subsystem = "windows"]

use std::process::{Command, ExitCode};

use stand_in_common::MAIN_EXE;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--helper") {
        return helper(&args.next().unwrap_or_default());
    }
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(ToOwned::to_owned))
    else {
        return ExitCode::from(2);
    };
    match Command::new(dir.join(MAIN_EXE))
        .args(std::env::args_os().skip(1))
        .spawn()
    {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(1),
    }
}

/// Connects to the main program's pipe `name` and waits, at most ten seconds, for its byte.
fn helper(name: &str) -> ExitCode {
    use std::io::Read as _;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if let Ok(mut pipe) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
        {
            let mut byte = [0u8; 1];
            return if pipe.read_exact(&mut byte).is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(3)
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    ExitCode::from(4)
}
