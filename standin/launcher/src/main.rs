//! `stand-in-launcher.exe`: starts the Stand-in's main program beside it and ends, as LINE's
//! launcher starts LINE. Its arguments are passed on.

#![windows_subsystem = "windows"]

use std::process::{Command, ExitCode};

use stand_in_common::MAIN_EXE;

fn main() -> ExitCode {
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
