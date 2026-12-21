//! `ya-line doctor` in containers of other systems: the checks that read the Host's own files fail
//! for their intended reason where those files say so, and pass where they do not. The static
//! ya-line runs in each container as it is, without a network and with nothing installed.
//!
//! Needs Docker and the static build; `scripts/check` runs these tests with `YA_LINE_STATIC_BINARY`
//! set when Docker answers. An image that is not there is pulled: Ubuntu's by their release tags;
//! the others by digest, so every run sees the same files, Fedora's and openSUSE's from their own
//! registries, and Arch's from Docker Hub, which keeps the build of each week. Arch's own registry
//! has its newest build alone: one pinned here was gone from it by 2026-12-21.

use crate::common;

use std::process::Command;

use common::Run;
use ya_line::records::Record;

const UBUNTU_20_04: &str = "ubuntu:20.04";
const UBUNTU_22_04: &str = "ubuntu:22.04";
const FEDORA: &str = "quay.io/fedora/fedora:41@sha256:893f7eeffce8e3e2bb2bc62786ba5603fb1e0bd6ba07091acb892266b95bafdf";
const ARCH: &str = "archlinux:base-20261213.0.638843@sha256:41533ff3bb032b592d715e3b9cb77853bb2135778af096eb618cec6e80eac08c";
const OPENSUSE: &str = "registry.opensuse.org/opensuse/leap:15.6@sha256:e4d84bbc5e0fa0df64381e95ad7ea8e3867cc34f3b1d174e9948d0f559d223e2";

/// Every library Doctor looks for, by the name Wine loads it by: the four it needs and the ten it
/// uses.
const LIBRARIES: [&str; 14] = [
    "libX11.so.6",
    "libXext.so.6",
    "libfreetype.so.6",
    "libgnutls.so.30",
    "libfontconfig.so.1",
    "libXrender.so.1",
    "libXrandr.so.2",
    "libXi.so.6",
    "libXcursor.so.1",
    "libXcomposite.so.1",
    "libXinerama.so.1",
    "libGL.so.1",
    "libvulkan.so.1",
    "libpulse.so.0",
];

fn static_ya_line() -> String {
    std::env::var("YA_LINE_STATIC_BINARY")
        .expect("YA_LINE_STATIC_BINARY names the static build of ya-line")
}

/// The image, pulled when it is not there yet.
fn image(name: &str) -> &str {
    let present = Command::new("docker")
        .args(["image", "inspect", name])
        .output()
        .expect("docker runs")
        .status
        .success();
    if !present {
        let pull = Command::new("docker")
            .args(["pull", "-q", name])
            .output()
            .expect("docker runs");
        assert!(
            pull.status.success(),
            "{name} could not be pulled: {}",
            String::from_utf8_lossy(&pull.stderr)
        );
    }
    name
}

/// `ya-line doctor` in a container of `name`, with `options` for `docker run`.
fn doctor_in(name: &str, options: &[&str]) -> Run {
    let mut command = Command::new("docker");
    command
        .args(["run", "--rm", "--network", "none", "-v"])
        .arg(format!("{}:/usr/local/bin/ya-line:ro", static_ya_line()))
        .args(options)
        .args([image(name), "ya-line", "doctor"]);
    let run = Run::from(command.output().expect("docker runs"));
    run.assert_exit_matches_errors();
    run
}

fn get<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

fn finding<'a>(run: &'a Run, code: &str) -> &'a Record {
    let found: Vec<&Record> = run
        .of_kind("check")
        .into_iter()
        .filter(|r| get(r, "code") == code)
        .collect();
    assert_eq!(found.len(), 1, "{code}:\n{}", run.stdout);
    found[0]
}

#[test]
#[ignore = "needs Docker and the static build; scripts/check runs it with YA_LINE_STATIC_BINARY \
            set"]
fn the_c_library_check_fails_below_glibc_2_35_and_passes_from_it() {
    let old = doctor_in(UBUNTU_20_04, &[]);
    let record = finding(&old, "host/c-library");
    assert_eq!(get(record, "result"), "failed", "{}", old.stdout);
    assert_eq!(get(record, "finding"), "glibc 2.31, older than 2.35");
    assert_eq!(get(record, "severity"), "blocker");
    assert!(
        old.error_codes().contains(&"host/c-library".to_owned()),
        "{}",
        old.stdout
    );
    let current = doctor_in(UBUNTU_22_04, &[]);
    let record = finding(&current, "host/c-library");
    assert_eq!(get(record, "result"), "passed", "{}", current.stdout);
    assert_eq!(get(record, "finding"), "glibc 2.35");
}

/// Where Wine's libraries are missing, both library checks fail, name what is missing, and name
/// the packages for the system's family with the command that installs them.
#[test]
#[ignore = "needs Docker and the static build; scripts/check runs it with YA_LINE_STATIC_BINARY \
            set"]
fn the_library_checks_name_the_missing_packages_for_each_family() {
    for (name, family, missing, packages, installer, optional) in [
        (
            UBUNTU_22_04,
            "debian",
            "libX11.so.6, libXext.so.6, libfreetype.so.6",
            "libx11-6 libxext6 libfreetype6",
            "sudo apt install",
            "libgl1",
        ),
        (
            FEDORA,
            "fedora",
            "libX11.so.6, libXext.so.6, libfreetype.so.6",
            "libX11 libXext freetype",
            "sudo dnf install",
            "libglvnd-glx",
        ),
        (
            ARCH,
            "arch",
            "libX11.so.6, libXext.so.6, libfreetype.so.6",
            "libx11 libxext freetype2",
            "sudo pacman -S",
            "libglvnd",
        ),
        (
            OPENSUSE,
            "suse",
            "libX11.so.6, libXext.so.6, libfreetype.so.6, libgnutls.so.30",
            "libX11-6 libXext6 libfreetype6 libgnutls30",
            "sudo zypper install",
            "libglvnd",
        ),
    ] {
        let run = doctor_in(name, &[]);
        let record = finding(&run, "host/libraries");
        assert_eq!(get(record, "result"), "failed", "{name}:\n{}", run.stdout);
        assert_eq!(
            get(record, "finding"),
            format!("missing: {missing}"),
            "{name}"
        );
        assert_eq!(get(record, "family"), family, "{name}");
        assert_eq!(get(record, "packages"), packages, "{name}");
        assert_eq!(
            get(record, "install"),
            format!("{installer} {packages}"),
            "{name}"
        );
        assert!(
            run.error_codes().contains(&"host/libraries".to_owned()),
            "{name}:\n{}",
            run.stdout
        );
        let record = finding(&run, "host/optional-libraries");
        assert_eq!(get(record, "result"), "failed", "{name}:\n{}", run.stdout);
        assert_eq!(get(record, "severity"), "warning");
        assert_eq!(get(record, "family"), family, "{name}");
        assert!(
            get(record, "packages").split(' ').any(|p| p == optional),
            "{name}: {record:?}"
        );
        assert!(
            get(record, "install").starts_with(installer),
            "{name}: {record:?}"
        );
    }
}

/// On a file system too small for what Provisioning needs the disk check fails, a blocker, even
/// with room to spare beyond the margin it keeps; on one large enough it passes. Downloads and data
/// are counted on the file system each goes to.
#[test]
#[ignore = "needs Docker and the static build; scripts/check runs it with YA_LINE_STATIC_BINARY \
            set"]
fn the_disk_space_check_fails_on_a_file_system_too_small() {
    let small = doctor_in(
        UBUNTU_22_04,
        &["--tmpfs", "/ya-line:size=1g", "-e", "YA_LINE_ROOT=/ya-line"],
    );
    let record = finding(&small, "host/disk-space");
    assert_eq!(get(record, "result"), "failed", "{}", small.stdout);
    assert!(
        get(record, "finding").contains("free in /ya-line,"),
        "{record:?}"
    );
    assert!(
        small.error_codes().contains(&"host/disk-space".to_owned()),
        "{}",
        small.stdout
    );
    let large = doctor_in(
        UBUNTU_22_04,
        &["--tmpfs", "/ya-line:size=8g", "-e", "YA_LINE_ROOT=/ya-line"],
    );
    let record = finding(&large, "host/disk-space");
    assert_eq!(get(record, "result"), "passed", "{}", large.stdout);
    // Only the download directory is small: it is the one named as short.
    let downloads = doctor_in(
        UBUNTU_22_04,
        &[
            "--tmpfs",
            "/ya-line/cache:size=250m",
            "-e",
            "YA_LINE_ROOT=/ya-line",
        ],
    );
    let record = finding(&downloads, "host/disk-space");
    assert_eq!(get(record, "result"), "failed", "{}", downloads.stdout);
    let text = get(record, "finding");
    assert!(
        text.contains("free in /ya-line/cache,") && text.contains("free in /ya-line,"),
        "{record:?}"
    );
}

/// Both library checks pass where every library is in a directory the loader's configuration
/// names: here files of those names in a directory that a file in `/etc/ld.so.conf.d` adds, as a
/// package that installs into its own directory does.
#[test]
#[ignore = "needs Docker and the static build; scripts/check runs it with YA_LINE_STATIC_BINARY \
            set"]
fn the_library_checks_pass_where_the_loaders_configuration_finds_every_library() {
    // In the target directory, not the temporary one: Docker mounts it from the Host, which has
    // the checkout at the same path even when the check runs in a container
    // (scripts/check-in-container), but not that container's temporary directory.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a directory");
    let libraries = dir.path().join("libraries");
    std::fs::create_dir(&libraries).expect("the library directory");
    for name in LIBRARIES {
        std::fs::write(libraries.join(name), "").expect("a library's name");
    }
    let conf = dir.path().join("zz-ya-line-test.conf");
    std::fs::write(&conf, "# Added by a test.\n/opt/ya-line-test-libraries\n")
        .expect("the configuration");
    let run = doctor_in(
        UBUNTU_22_04,
        &[
            "-v",
            &format!("{}:/opt/ya-line-test-libraries:ro", libraries.display()),
            "-v",
            &format!(
                "{}:/etc/ld.so.conf.d/zz-ya-line-test.conf:ro",
                conf.display()
            ),
        ],
    );
    let record = finding(&run, "host/libraries");
    assert_eq!(get(record, "result"), "passed", "{}", run.stdout);
    assert_eq!(get(record, "finding"), "all 4 found");
    let record = finding(&run, "host/optional-libraries");
    assert_eq!(get(record, "result"), "passed", "{}", run.stdout);
    assert_eq!(get(record, "finding"), "all 10 found");
}
