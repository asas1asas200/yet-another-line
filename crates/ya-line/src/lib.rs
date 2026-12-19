//! ya-line: installs and runs the official LINE for Windows client on Linux through Wine.
//!
//! The `ya-line` binary is the command-line interface and, in one of its modes, the Supervisor;
//! named `AppRun`, it is the AppImage's entry point (see [`appimage`]). Every command reports
//! through records (see [`records`]); the Launcher window only runs commands and renders what they
//! report.

pub mod about;
pub mod appimage;
pub mod browsers;
pub mod bus;
pub mod childenv;
pub mod cli;
pub mod codes;
pub mod colr;
pub mod compatibility;
pub mod compositor;
pub mod config;
pub mod control;
pub mod desktop;
pub mod doctor;
pub mod environment;
pub mod explorer;
pub mod folders;
pub mod fonts;
pub mod handoff;
pub mod http;
pub mod input;
pub mod installer;
pub mod line_signing;
pub mod locale;
pub mod notice;
pub mod notify;
pub mod out;
pub mod paths;
pub mod places;
pub mod plugins;
pub mod popups;
pub mod procs;
pub mod profile;
pub mod progress;
pub mod provision;
pub mod records;
pub mod redact;
pub mod registry;
pub mod report;
pub mod reset;
pub mod runtime;
pub mod scale;
pub mod session;
pub mod status;
pub mod supervisor;
pub mod tray;
pub mod update;
pub mod version;
pub mod x11;
pub mod zone;
