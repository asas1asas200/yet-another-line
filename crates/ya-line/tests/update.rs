//! Updates of ya-line itself (`docs/update.md`) at the command seam, in Benches whose local HTTP
//! server stands in for the project's release page: what a look sends and which release files it
//! believes, the setting that stops the looks ya-line makes by itself, the page of a release, and
//! an update that replaces the AppImage the command runs from, or refuses and leaves it as it is.
//!
//! The development build looks on a release page under `.invalid` (`crates/ya-line/build.rs`),
//! which only a mirror on this machine answers: the Bench's server, through
//! `YA_LINE_DOWNLOAD_MIRROR`. It believes a release file signed with the test key only from such a
//! mirror (`tests/common/update.rs`). It runs from an AppImage when the variables an AppImage's
//! runtime sets say so: `APPDIR`, a folder that holds the program, and `APPIMAGE`, the file.

use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use bench::fakes::http::Trouble;
use bench::{Bench, Fake, Kind, Options};
use common::fixture::{LONG, get};
use common::stand_in::{eventually, finish};
use common::update::{asset_path, image, latest_path, release_file, strangers, test_signers};
use common::{Run, ya_line_binary};
use serde_json::Value;
use ya_line::records::Record;

/// The release page a development build looks on.
const ADDRESS: &str = "https://releases.ya-line.invalid/ya-line/releases";
/// Where the release page's address for the latest release leads in the test that has it lead
/// somewhere, as GitHub's leads to the file of the release it names.
const WHERE_LATEST_LEADS: &str =
    "/releases.ya-line.invalid/ya-line/releases/download/v99.0.0/ya-line-release.txt";
/// The plain AppImage's name for this machine.
const PLAIN: &str = "ya-line-x86_64.AppImage";
/// The full AppImage's name for this machine.
const FULL: &str = "ya-line-full-x86_64.AppImage";

/// A Bench whose local server stands in for the project's release page, with a ya-line root
/// inside.
struct Server {
    bench: Bench,
    root: PathBuf,
}

impl Server {
    fn new() -> Self {
        let bench = Bench::start(&Options::new(Kind::X11).only(&[Fake::Http, Fake::Opener]))
            .expect("a Bench");
        let root = bench.dir().join("ya-line-root");
        common::acknowledge_notice(&root);
        Self { bench, root }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command: Command = self.bench.command(ya_line_binary());
        command.args(args).env("YA_LINE_ROOT", &self.root);
        command
    }

    fn run(&self, command: Command) -> Run {
        let finished = finish(command, LONG);
        let run = Run::from(std::process::Output {
            status: finished.status,
            stdout: finished.stdout.into_bytes(),
            stderr: Vec::new(),
        });
        run.assert_exit_matches_errors();
        run
    }

    fn ya_line(&self, args: &[&str]) -> Run {
        self.run(self.command(args))
    }

    /// `ya-line update`'s record.
    fn shown(&self) -> Record {
        let run = self.ya_line(&["update"]);
        assert_eq!(run.status, 0, "{}", run.stdout);
        run.first("update").clone()
    }

    /// Serves `bytes` at `path`.
    fn serve(&self, path: &str, bytes: &[u8]) {
        let served = self.bench.www().join(path.trim_start_matches('/'));
        fs::create_dir_all(served.parent().expect("a directory")).expect("www directories");
        fs::write(served, bytes).expect("the file is served");
    }

    /// Serves `text` as the latest release's file.
    fn serve_latest(&self, text: &str) {
        self.serve(&latest_path(), text.as_bytes());
    }

    /// Every request the Bench's server received.
    fn requests(&self) -> Vec<Value> {
        self.bench.recorded(Fake::Http)
    }

    /// An AppImage file this ya-line runs from, as far as the variables say, holding `bytes`, in a
    /// folder of its own.
    fn appimage(&self, bytes: &[u8]) -> PathBuf {
        let folder = self.bench.dir().join("Applications");
        fs::create_dir_all(&folder).expect("the folder");
        let path = folder.join(PLAIN);
        fs::write(&path, bytes).expect("the AppImage");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
        path
    }

    /// `ya-line ARGS` as the AppImage at `appimage` runs it.
    fn command_from_appimage(&self, appimage: &Path, args: &[&str]) -> Command {
        let mut command = self.command(args);
        let program = ya_line_binary();
        command
            .env("APPDIR", program.parent().expect("the program's folder"))
            .env("APPIMAGE", appimage);
        command
    }

    /// [`Server::command_from_appimage`], run to its end.
    fn run_from_appimage(&self, appimage: &Path, args: &[&str]) -> Run {
        self.run(self.command_from_appimage(appimage, args))
    }
}

/// What a look's request must be: one GET that carries nothing that tells one user from another.
fn assert_anonymous(request: &Value, path: &str) {
    assert_eq!(request["method"], "GET", "{request}");
    assert_eq!(request["path"], path, "no query, no other path: {request}");
    let headers = request["headers"].as_object().expect("headers");
    let mut names: Vec<&str> = headers.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "host", "user-agent"], "{request}");
    assert_eq!(
        headers["user-agent"], "ya-line",
        "a generic client name: {request}"
    );
}

/// The files of `folder`, by name, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("the folder")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_look_believes_only_a_release_file_signed_with_a_trusted_key_that_names_a_release() {
    let s = Server::new();
    let before = s.shown();
    assert_eq!(
        get(&before, "address"),
        ADDRESS,
        "these tests need a development build, which looks on {ADDRESS}: {}",
        before.to_line()
    );
    assert_eq!(get(&before, "check"), "on");
    assert_eq!(
        (
            get(&before, "checked"),
            get(&before, "newest"),
            get(&before, "newer")
        ),
        ("", "", "")
    );
    // Run from no AppImage, it can replace none.
    assert_eq!(get(&before, "replaceable"), "not-an-appimage");
    assert!(
        get(&before, "why").contains("AppImage"),
        "{}",
        before.to_line()
    );
    // Nothing is asked of the release page until a look is made.
    assert!(s.requests().is_empty(), "{:#?}", s.requests());

    // A release page with no release yet.
    let run = s.ya_line(&["update", "check"]);
    assert_eq!(run.error_codes(), ["update/check-failed"], "{}", run.stdout);
    assert!(
        get(run.first("update"), "reason").contains("404"),
        "{}",
        run.stdout
    );

    // The address of the latest release leads to the release it names, as GitHub's does.
    s.bench
        .http_trouble(&latest_path(), Trouble::Redirect(WHERE_LATEST_LEADS));
    let lead = |text: &str| s.serve(WHERE_LATEST_LEADS, text.as_bytes());
    lead(&release_file(
        "99.0.0",
        &[(PLAIN, &image("99.0.0"))],
        &test_signers(),
    ));
    let run = s.ya_line(&["update", "check"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let found = run.first("update");
    assert_eq!(get(found, "outcome"), "received", "{}", found.to_line());
    assert_eq!(
        (
            get(found, "newest"),
            get(found, "newer"),
            get(found, "page")
        ),
        ("99.0.0", "yes", &*format!("{ADDRESS}/tag/v99.0.0"))
    );
    let requests = s.requests();
    assert_eq!(requests.len(), 3, "{requests:#?}");
    assert_anonymous(&requests[1], &latest_path());
    assert_anonymous(&requests[2], WHERE_LATEST_LEADS);
    // The status says it, of the ya-line that reports it.
    let status = s.ya_line(&["status"]);
    let status = status.first("status");
    assert_eq!(get(status, "ya-line.newest"), "99.0.0");
    assert_eq!(get(status, "ya-line.newer"), "yes");

    // A file no trusted key signed, one the test keys of one algorithm alone signed, one changed
    // after it was signed, and one that names a release candidate are not believed, and the release
    // found before stays the newest.
    let strange = release_file("100.0.0", &[(PLAIN, &image("100.0.0"))], &strangers());
    // Signed with the test keys of one algorithm alone, either.
    let [test_ed25519, test_ml_dsa] = test_signers();
    let ed25519_alone = release_file("100.0.0", &[(PLAIN, &image("100.0.0"))], &[test_ed25519]);
    let ml_dsa_alone = release_file("100.0.0", &[(PLAIN, &image("100.0.0"))], &[test_ml_dsa]);
    let changed = release_file("98.0.0", &[(PLAIN, &image("98.0.0"))], &test_signers()).replacen(
        "version 98.0.0",
        "version 100.0.0",
        1,
    );
    let candidate = release_file(
        "100.0.0-rc.1",
        &[(PLAIN, &image("100.0.0"))],
        &test_signers(),
    );
    for (text, why) in [
        (
            &strange,
            "no ed25519 signature on it is of a key this ya-line trusts",
        ),
        (
            &ed25519_alone,
            "no ml-dsa-65 signature on it is of a key this ya-line trusts",
        ),
        (
            &ml_dsa_alone,
            "no ed25519 signature on it is of a key this ya-line trusts",
        ),
        (
            &changed,
            "no ed25519 signature on it is of a key this ya-line trusts",
        ),
        (&candidate, "a pre-release"),
        (&"<html>Not Found</html>".to_owned(), "not a release file"),
    ] {
        lead(text);
        let run = s.ya_line(&["update", "check"]);
        assert_eq!(run.error_codes(), ["update/unusable"], "{}", run.stdout);
        let record = run.first("update");
        assert_eq!(get(record, "outcome"), "unusable", "{}", record.to_line());
        assert!(get(record, "reason").contains(why), "{}", record.to_line());
        assert_eq!(get(record, "newest"), "99.0.0", "{}", record.to_line());
    }

    // A release of this very version is nothing newer.
    lead(&release_file(
        env!("CARGO_PKG_VERSION"),
        &[(PLAIN, &image(env!("CARGO_PKG_VERSION")))],
        &test_signers(),
    ));
    let run = s.ya_line(&["update", "check"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("update"), "newer"), "no");
    let status = s.ya_line(&["status"]);
    assert_eq!(get(status.first("status"), "ya-line.newer"), "no");
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn the_look_as_the_launcher_window_opens_follows_the_setting_and_one_asked_for_does_not() {
    let s = Server::new();
    s.serve_latest(&release_file(
        "99.0.0",
        &[(PLAIN, &image("99.0.0"))],
        &test_signers(),
    ));
    let set = s.ya_line(&["config", "set", "update.check", "false"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    let run = s.ya_line(&["update", "check", "--opening"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("update"), "check"), "off");
    assert_eq!(get(run.first("update"), "checked"), "");
    assert!(s.requests().is_empty(), "{:#?}", s.requests());
    // The user asks: it looks, whatever the setting says.
    let run = s.ya_line(&["update", "check"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("update"), "newest"), "99.0.0");
    assert_eq!(s.requests().len(), 1);

    let set = s.ya_line(&["config", "set", "update.check", "true"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    let run = s.ya_line(&["update", "check", "--opening"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("update"), "outcome"), "received");
    assert_eq!(s.requests().len(), 2);
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn the_page_of_the_newest_release_opens_in_the_browser() {
    let s = Server::new();
    // No look found a release yet: the release page itself.
    let run = s.ya_line(&["update", "open-page"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("update"), "opened"), ADDRESS);

    s.serve_latest(&release_file(
        "99.0.0",
        &[(PLAIN, &image("99.0.0"))],
        &test_signers(),
    ));
    assert_eq!(s.ya_line(&["update", "check"]).status, 0);
    let run = s.ya_line(&["update", "open-page"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let page = format!("{ADDRESS}/tag/v99.0.0");
    assert_eq!(get(run.first("update"), "opened"), page);
    let opened = eventually("the opener to be called twice", || {
        let opened = s.bench.opened();
        (opened.len() == 2).then_some(opened)
    });
    assert_eq!(opened[0].args, [ADDRESS]);
    assert_eq!(opened[1].args, [page]);
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn an_update_replaces_the_appimage_it_runs_from_and_keeps_the_one_it_replaced() {
    let s = Server::new();
    let new = image("99.0.0");
    s.serve_latest(&release_file(
        "99.0.0",
        &[(PLAIN, &new), (FULL, &image("99.0.0-full"))],
        &test_signers(),
    ));
    s.serve(&asset_path("99.0.0", PLAIN), &new);
    let old = b"#!/bin/sh\necho 'ya-line 0.0.1+000000000000'\n";
    let appimage = s.appimage(old);
    let folder = appimage.parent().expect("its folder").to_owned();

    let shown = s.run_from_appimage(&appimage, &["update"]);
    let shown = shown.first("update");
    assert_eq!(get(shown, "replaceable"), "yes", "{}", shown.to_line());

    let run = s.run_from_appimage(&appimage, &["update", "install"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(
        run.of_kind("progress")
            .iter()
            .any(|p| get(p, "step") == "download"),
        "{}",
        run.stdout
    );
    let installed = run.of_kind("update").into_iter().last().expect("a record");
    assert_eq!(get(installed, "installed"), "99.0.0", "{}", run.stdout);
    assert_eq!(get(installed, "image"), appimage.display().to_string());
    // The new file is in place, executable; the old one is kept beside it, hidden; nothing else is
    // left.
    assert_eq!(fs::read(&appimage).expect("the AppImage"), new);
    assert_ne!(
        fs::metadata(&appimage)
            .expect("the AppImage")
            .permissions()
            .mode()
            & 0o100,
        0
    );
    assert_eq!(
        names(&folder),
        [&*format!(".{PLAIN}.prev"), PLAIN],
        "{}",
        run.stdout
    );
    assert_eq!(
        fs::read(folder.join(format!(".{PLAIN}.prev"))).expect("the one it replaced"),
        old
    );
    let paths: Vec<String> = s
        .requests()
        .iter()
        .map(|r| r["path"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(paths, [latest_path(), asset_path("99.0.0", PLAIN)]);

    // Asked again before a restart, it finds the file in place and downloads nothing.
    let again = s.run_from_appimage(&appimage, &["update", "install"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    let installed = again
        .of_kind("update")
        .into_iter()
        .last()
        .expect("a record");
    assert_eq!(get(installed, "installed"), "99.0.0", "{}", again.stdout);
    assert_eq!(s.requests().len(), 3, "only the look: {:#?}", s.requests());

    // A release no newer than this ya-line installs nothing.
    s.serve_latest(&release_file(
        env!("CARGO_PKG_VERSION"),
        &[(PLAIN, &image(env!("CARGO_PKG_VERSION")))],
        &test_signers(),
    ));
    let none = s.run_from_appimage(&appimage, &["update", "install"]);
    assert_eq!(none.status, 0, "{}", none.stdout);
    let last = none.of_kind("update").into_iter().last().expect("a record");
    assert_eq!(get(last, "installed"), "", "{}", none.stdout);
    assert_eq!(fs::read(&appimage).expect("the AppImage"), new);
    s.bench.stop().expect("the Bench stops");
}

/// Two updates asked for at once, as from a window opened again while the first still downloads:
/// they would write one file.
#[test]
fn a_second_update_waits_for_the_first_and_finds_its_file_in_place() {
    let s = Server::new();
    // So long that, sent slowly, the first update downloads for as long as the test needs.
    let mut new = image("99.0.0");
    new.extend([b'#'; 10_000]);
    let asset = asset_path("99.0.0", PLAIN);
    s.serve_latest(&release_file("99.0.0", &[(PLAIN, &new)], &test_signers()));
    s.serve(&asset, &new);
    s.bench.http_trouble(&asset, Trouble::Slow(100));
    let old = image("0.0.1");
    let appimage = s.appimage(&old);
    let folder = appimage.parent().expect("its folder").to_owned();

    // An update under way, and what it has said so far.
    let start = |name: &str| -> (Child, PathBuf) {
        let said = s.bench.dir().join(name);
        let child = s
            .command_from_appimage(&appimage, &["update", "install"])
            .stdout(fs::File::create(&said).expect("a file for the output"))
            .stderr(Stdio::null())
            .spawn()
            .expect("ya-line starts");
        (child, said)
    };
    let asked = || {
        let requests = s.requests();
        requests.iter().filter(|r| r["path"] == *asset).count()
    };
    let first = start("first-update");
    eventually("the first update to download", || {
        (asked() == 1).then_some(())
    });
    let second = start("second-update");
    let step = eventually("a step of the second update", || {
        let said = fs::read_to_string(&second.1).expect("its output");
        let line = said.lines().find(|l| l.starts_with("@@progress "));
        line.map(str::to_owned)
    });
    s.bench.http_clear_trouble(&asset);
    assert!(step.starts_with("@@progress step=wait"), "{step}");

    for (mut child, said) in [first, second] {
        let status = child.wait().expect("the update ends");
        let run = Run::from(std::process::Output {
            status,
            stdout: fs::read(&said).expect("its output"),
            stderr: Vec::new(),
        });
        run.assert_exit_matches_errors();
        assert_eq!(run.status, 0, "{}", run.stdout);
        let last = run.of_kind("update").into_iter().last().expect("a record");
        assert_eq!(get(last, "installed"), "99.0.0", "{}", run.stdout);
    }
    assert_eq!(asked(), 1, "{:#?}", s.requests());
    assert_eq!(fs::read(&appimage).expect("the AppImage"), new);
    let kept = format!(".{PLAIN}.prev");
    assert_eq!(names(&folder), [&*kept, PLAIN]);
    assert_eq!(fs::read(folder.join(kept)).expect("the old one"), old);
    s.bench.stop().expect("the Bench stops");
}

/// A download that stopped is gone on with by an update to the same release alone: one to a later
/// release starts from its beginning, and leaves nothing of the earlier one's.
#[test]
fn an_update_goes_on_with_the_download_of_its_own_release_alone() {
    let s = Server::new();
    let appimage = s.appimage(&image("0.0.1"));
    let folder = appimage.parent().expect("its folder").to_owned();
    let install = || s.run_from_appimage(&appimage, &["update", "install"]);
    let release = |version: &str| {
        let new = image(version);
        s.serve_latest(&release_file(version, &[(PLAIN, &new)], &test_signers()));
        s.serve(&asset_path(version, PLAIN), &new);
        new
    };
    // Cut past the byte the two releases' files first differ at.
    let cut_short = |version: &str| {
        s.bench
            .http_trouble(&asset_path(version, PLAIN), Trouble::CutAfter(30));
        let run = install();
        assert_eq!(
            run.error_codes(),
            ["update/download-failed"],
            "{version}: {}",
            run.stdout
        );
    };

    // What an update by a ya-line that gave every release's download one name left.
    fs::write(folder.join(format!(".{PLAIN}.update.part")), "#!/bin/sh").expect("a part");
    release("98.0.0");
    cut_short("98.0.0");
    let new = release("99.0.0");
    cut_short("99.0.0");
    let run = install();
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(fs::read(&appimage).expect("the AppImage"), new);
    assert_eq!(names(&folder), [&*format!(".{PLAIN}.prev"), PLAIN]);
    // Each release's file asked for from its beginning, and the last one's rest.
    let asked: Vec<(String, Option<String>)> = s
        .requests()
        .iter()
        .filter(|r| r["path"] != *latest_path())
        .map(|r| {
            let range = r["headers"]["range"].as_str().map(str::to_owned);
            (r["path"].as_str().unwrap_or_default().to_owned(), range)
        })
        .collect();
    let (earlier, later) = (asset_path("98.0.0", PLAIN), asset_path("99.0.0", PLAIN));
    assert_eq!(
        asked,
        [
            (earlier, None),
            (later.clone(), None),
            (later, Some("bytes=30-".into()))
        ]
    );
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn an_update_that_cannot_be_checked_or_put_in_place_leaves_the_appimage_as_it_is() {
    let s = Server::new();
    let old = b"#!/bin/sh\necho 'ya-line 0.0.1+000000000000'\n".to_vec();
    let appimage = s.appimage(&old);
    let folder = appimage.parent().expect("its folder").to_owned();
    let refused = |args: &[&str], code: &str, why: &str| {
        let run = s.run_from_appimage(&appimage, args);
        assert_eq!(run.error_codes(), [code], "{}", run.stdout);
        let reason = run
            .of_kind("error")
            .first()
            .map(|e| get(e, "reason").to_owned())
            .unwrap_or_default();
        assert!(
            reason.contains(why),
            "{reason:?} lacks {why:?}:\n{}",
            run.stdout
        );
        assert_eq!(fs::read(&appimage).expect("the AppImage"), old);
        assert_eq!(
            names(&folder),
            [PLAIN],
            "nothing left beside it:\n{}",
            run.stdout
        );
    };

    // Run from no AppImage, nothing is asked of the release page at all.
    let run = s.ya_line(&["update", "install"]);
    assert_eq!(
        run.error_codes(),
        ["update/not-an-appimage"],
        "{}",
        run.stdout
    );
    assert!(s.requests().is_empty(), "{:#?}", s.requests());

    // The release holds a file other than the one its file names.
    let new = image("99.0.0");
    s.serve_latest(&release_file("99.0.0", &[(PLAIN, &new)], &test_signers()));
    s.serve(&asset_path("99.0.0", PLAIN), &image("66.6.6"));
    refused(
        &["update", "install"],
        "update/checksum-mismatch",
        "expected SHA-256",
    );

    // The new file does not start, or says it is another version.
    let broken = b"#!/bin/sh\necho 'fuse: device not found' >&2\nexit 127\n".to_vec();
    s.serve_latest(&release_file(
        "99.0.0",
        &[(PLAIN, &broken)],
        &test_signers(),
    ));
    s.serve(&asset_path("99.0.0", PLAIN), &broken);
    refused(
        &["update", "install"],
        "update/probe-failed",
        "fuse: device not found",
    );
    let other = image("98.0.0");
    s.serve_latest(&release_file("99.0.0", &[(PLAIN, &other)], &test_signers()));
    s.serve(&asset_path("99.0.0", PLAIN), &other);
    refused(
        &["update", "install"],
        "update/probe-failed",
        "98.0.0, not 99.0.0",
    );

    // The settings choose the full AppImage, which the release does not hold.
    let set = s.ya_line(&["config", "set", "update.variant", "full"]);
    assert_eq!(set.status, 0, "{}", set.stdout);
    refused(&["update", "install"], "update/no-asset", FULL);
    let set = s.ya_line(&["config", "unset", "update.variant"]);
    assert_eq!(set.status, 0, "{}", set.stdout);

    // A folder the user cannot write; a superuser writes any, so the test cannot tell.
    if !rustix::process::geteuid().is_root() {
        s.serve_latest(&release_file("99.0.0", &[(PLAIN, &new)], &test_signers()));
        s.serve(&asset_path("99.0.0", PLAIN), &new);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).expect("read-only");
        let run = s.run_from_appimage(&appimage, &["update", "install"]);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("writable");
        assert_eq!(run.error_codes(), ["update/unwritable"], "{}", run.stdout);
        assert_eq!(fs::read(&appimage).expect("the AppImage"), old);
    }
    s.bench.stop().expect("the Bench stops");
}

#[test]
fn a_development_build_without_a_mirror_asks_no_network_for_its_release_page() {
    // A Bench without its local server: nothing names a mirror.
    let bench = Bench::start(&Options::new(Kind::X11).only(&[])).expect("a Bench");
    let root = bench.dir().join("ya-line-root");
    let mut command: Command = bench.command(ya_line_binary());
    command
        .args(["update", "check"])
        .env("YA_LINE_ROOT", &root)
        .env_remove("YA_LINE_DOWNLOAD_MIRROR");
    let finished = finish(command, LONG);
    let run = Run::from(std::process::Output {
        status: finished.status,
        stdout: finished.stdout.into_bytes(),
        stderr: Vec::new(),
    });
    assert_eq!(run.error_codes(), ["update/check-failed"], "{}", run.stdout);
    assert!(
        get(run.first("update"), "reason").contains(".invalid"),
        "{}",
        run.stdout
    );
    bench.stop().expect("the Bench stops");
}
