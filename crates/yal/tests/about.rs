//! `yal about` (ticket 32) as a user runs it: from a development build, which carries no list of
//! the components it ships with and says so, and from a tree laid out as the AppImage is, whose
//! list it reports component by component, or calls unreadable.

mod common;

use std::path::Path;
use std::process::Command;

use common::fixture::get;
use common::{Run, TestDirs, copy_program, yal_binary};

/// `yal about` run as the program at `exe`, with the disposable directories' environment.
fn about_as(dirs: &TestDirs, exe: &Path) -> Run {
    let template = dirs.yal();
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
    Run::from(command.output().expect("yal runs"))
}

#[test]
fn a_development_build_says_it_carries_no_list_and_gives_yals_licence() {
    let dirs = TestDirs::new();
    let run = dirs.run(&["about"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let about = run.first("about");
    assert_eq!(get(about, "version"), yal::version::VERSION);
    assert_eq!(get(about, "licence"), "MIT");
    assert_eq!(get(about, "components"), "none");
    assert!(run.of_kind("component").is_empty());
    assert!(run.stdout.contains("MIT License"), "{}", run.stdout);
}

#[test]
fn from_the_images_tree_it_reports_the_list_or_calls_it_unreadable() {
    let dirs = TestDirs::new();
    let tree = dirs.path("tmp").join("yal.AppDir");
    std::fs::create_dir_all(tree.join("usr/bin")).unwrap();
    std::fs::create_dir_all(tree.join("usr/share/yal")).unwrap();
    copy_program(&yal_binary(), &tree.join("usr/bin/yal"));
    copy_program(&yal_binary(), &tree.join("AppRun"));
    std::fs::write(
        tree.join(yal::about::LIST),
        "yal\tyal\t0.1.0\tMIT\nfrontend\tvue\t3.5.47\tMIT\n\
         library\tlibgtk-3-0\t3.24.33-1ubuntu2.2\tLGPL-2+, LGPL-2.1+\n",
    )
    .unwrap();
    for exe in ["usr/bin/yal", "AppRun"] {
        let run = about_as(&dirs, &tree.join(exe));
        assert_eq!(run.status, 0, "{exe}: {}", run.stdout);
        let about = run.first("about");
        assert_eq!(get(about, "components"), "3", "{exe}");
        assert_eq!(get(about, "texts"), "usr/share/yal/licences");
        let components = run.of_kind("component");
        let names: Vec<_> = components.iter().map(|c| get(c, "name")).collect();
        assert_eq!(names, ["yal", "vue", "libgtk-3-0"]);
        assert_eq!(get(components[2], "group"), "library");
        assert_eq!(get(components[2], "version"), "3.24.33-1ubuntu2.2");
        assert_eq!(get(components[2], "licence"), "LGPL-2+, LGPL-2.1+");
    }
    std::fs::write(tree.join(yal::about::LIST), "yal\tyal\t0.1.0\n").unwrap();
    let run = about_as(&dirs, &tree.join("usr/bin/yal"));
    assert_eq!(run.status, 0, "{}", run.stdout);
    let about = run.first("about");
    assert_eq!(get(about, "components"), "unreadable");
    assert!(get(about, "reason").contains("line 1"), "{}", run.stdout);
    assert!(run.of_kind("component").is_empty());
}
