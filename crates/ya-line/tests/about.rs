//! `ya-line about` (ticket 32) as a user runs it: from a development build, which carries no list
//! of the components it ships with and says so, and from a tree laid out as the AppImage is, whose
//! list it reports component by component, or calls unreadable.

mod common;

use std::path::Path;
use std::process::Command;

use common::fixture::get;
use common::{Run, TestDirs, copy_program, ya_line_binary};

/// `ya-line about` run as the program at `exe`, with the disposable directories' environment.
fn about_as(dirs: &TestDirs, exe: &Path) -> Run {
    let template = dirs.ya_line();
    let mut command = Command::new(exe);
    command
        .arg("about")
        .env_clear()
        .current_dir(dirs.path("cwd"));
    for (key, value) in template.get_envs() {
        if let Some(value) = value {
            command.env(key, value);
        }
    }
    Run::from(command.output().expect("ya-line runs"))
}

#[test]
fn a_development_build_says_it_carries_no_list_and_gives_ya_lines_licence() {
    let dirs = TestDirs::new();
    let run = dirs.run(&["about"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let about = run.first("about");
    assert_eq!(get(about, "version"), ya_line::version::VERSION);
    assert_eq!(get(about, "licence"), "MIT");
    assert_eq!(get(about, "components"), "none");
    assert!(run.of_kind("component").is_empty());
    assert!(run.stdout.contains("MIT License"), "{}", run.stdout);
    // The credit each font ya-line offers asks for, image or not: the colour emoji font's, which
    // says what ya-line changed in it.
    let credits = run.of_kind("attribution");
    let names: Vec<_> = credits.iter().map(|c| get(c, "name")).collect();
    let asking: Vec<_> = ya_line::fonts::OFFERS
        .iter()
        .filter(|o| o.attribution.is_some())
        .map(|o| o.name)
        .collect();
    assert_eq!(names, asking);
    assert!(names.contains(&"Twemoji Mozilla"), "{}", run.stdout);
    for credit in credits {
        assert!(
            get(credit, "text").contains("Changed by ya-line"),
            "{}",
            run.stdout
        );
        assert!(get(credit, "licence.url").starts_with("https://"));
    }
}

#[test]
fn from_the_images_tree_it_reports_the_list_or_calls_it_unreadable() {
    let dirs = TestDirs::new();
    let tree = dirs.path("tmp").join("ya-line.AppDir");
    std::fs::create_dir_all(tree.join("usr/bin")).unwrap();
    std::fs::create_dir_all(tree.join("usr/share/ya-line")).unwrap();
    copy_program(&ya_line_binary(), &tree.join("usr/bin/ya-line"));
    copy_program(&ya_line_binary(), &tree.join("AppRun"));
    std::fs::write(
        tree.join(ya_line::about::LIST),
        "ya-line\tya-line\t0.1.0\tMIT\nfrontend\tvue\t3.5.47\tMIT\n\
         library\tlibgtk-3-0\t3.24.33-1ubuntu2.2\tLGPL-2+, LGPL-2.1+\n",
    )
    .unwrap();
    for exe in ["usr/bin/ya-line", "AppRun"] {
        let run = about_as(&dirs, &tree.join(exe));
        assert_eq!(run.status, 0, "{exe}: {}", run.stdout);
        let about = run.first("about");
        assert_eq!(get(about, "components"), "3", "{exe}");
        assert_eq!(get(about, "texts"), "usr/share/ya-line/licences");
        let components = run.of_kind("component");
        let names: Vec<_> = components.iter().map(|c| get(c, "name")).collect();
        assert_eq!(names, ["ya-line", "vue", "libgtk-3-0"]);
        assert_eq!(get(components[2], "group"), "library");
        assert_eq!(get(components[2], "version"), "3.24.33-1ubuntu2.2");
        assert_eq!(get(components[2], "licence"), "LGPL-2+, LGPL-2.1+");
    }
    std::fs::write(tree.join(ya_line::about::LIST), "ya-line\tya-line\t0.1.0\n").unwrap();
    let run = about_as(&dirs, &tree.join("usr/bin/ya-line"));
    assert_eq!(run.status, 0, "{}", run.stdout);
    let about = run.first("about");
    assert_eq!(get(about, "components"), "unreadable");
    assert!(get(about, "reason").contains("line 1"), "{}", run.stdout);
    assert!(run.of_kind("component").is_empty());
}
