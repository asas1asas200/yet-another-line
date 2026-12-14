//! yal: installs and runs the official LINE for Windows client on Linux through Wine.
//!
//! The `yal` binary is the command-line interface and, in one of its modes, the Supervisor. Every
//! command reports through records (see [`records`]); the Launcher window only runs commands and
//! renders what they report.

pub mod cli;
pub mod codes;
pub mod config;
pub mod out;
pub mod paths;
pub mod procs;
pub mod profile;
pub mod progress;
pub mod records;
pub mod runtime;
pub mod status;
pub mod version;

/// The name of the Environment v1 creates. Nothing below the Launcher window assumes it is the
/// only one.
pub const DEFAULT_ENVIRONMENT: &str = "default";
