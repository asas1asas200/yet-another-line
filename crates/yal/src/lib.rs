//! yal: installs and runs the official LINE for Windows client on Linux through Wine.
//!
//! The `yal` binary is the command-line interface and, in one of its modes, the Supervisor. Every
//! command reports through records (see [`records`]); the Launcher window only runs commands and
//! renders what they report.

pub mod childenv;
pub mod cli;
pub mod codes;
pub mod config;
pub mod control;
pub mod doctor;
pub mod environment;
pub mod http;
pub mod installer;
pub mod out;
pub mod paths;
pub mod places;
pub mod procs;
pub mod profile;
pub mod progress;
pub mod provision;
pub mod records;
pub mod registry;
pub mod runtime;
pub mod session;
pub mod status;
pub mod supervisor;
pub mod version;
pub mod x11;
