//! ya-line's tests: each file of this directory is a module of this one program, so that a change
//! builds and links one program instead of one a file. A new file gets its line here and in
//! `scripts/check-tests`, which `scripts/check` enforces (docs/checks.md).

mod common;

mod about;
mod appimage;
mod cli;
mod compatibility;
mod compositor;
mod desktop;
mod doctor;
mod doctor_containers;
mod file_chooser;
mod focus;
mod folders;
mod fonts;
mod handoff;
mod input;
mod launcher_words;
mod line;
mod line_signing;
mod locale;
mod minimized;
mod notice;
mod notifications;
mod open_folder;
mod paths;
mod popups;
mod prepared;
mod provision;
mod records_vectors;
mod report;
mod reset;
mod resize_zones;
mod runtime;
mod runtime_pinned;
mod runtime_update;
mod scale;
mod screen_capture;
mod session;
mod shadows;
mod stand_in;
mod static_binary;
mod stop;
mod tray;
mod tray_bridge;
mod tray_double_click;
mod update;
mod video_classes;
mod viewer;
mod wine_double;
mod x11_driver;
mod zone;
