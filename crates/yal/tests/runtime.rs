//! `yal runtime`: download with progress and resume, verification, safe unpacking, selection and
//! status, against the Bench's local HTTP server. Nothing here uses the network.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use bench::fakes::http::Trouble;
use bench::{Bench, Fake, Kind, Options};
use common::{Run, listing, yal_binary};
use sha2::{Digest, Sha256};

/// The host the test manifests name; the Bench's mirror serves it.
const HOST: &str = "downloads.example";

/// What a test archive holds.
enum Item {
    Dir(&'static str),
    File(&'static str, Vec<u8>, u32),
    Zeros(&'static str, u64),
    Link(&'static str, &'static str),
    HardLink(&'static str, &'static str),
    Fifo(&'static str),
}

fn set_raw(field: &mut [u8], value: &str) {
    assert!(
        value.len() < field.len(),
        "{value} is too long for a header field"
    );
    field.fill(0);
    field[..value.len()].copy_from_slice(value.as_bytes());
}

/// Writes a `.tar.xz` with exactly these entries, names unchecked, so hostile archives can be
/// made as well as good ones.
fn write_archive(path: &Path, items: &[Item]) {
    let file = fs::File::create(path).unwrap();
    let mut tar = tar::Builder::new(liblzma::write::XzEncoder::new(file, 0));
    for item in items {
        let mut header = tar::Header::new_old();
        let (name, kind, size, mode, link) = match item {
            Item::Dir(name) => (*name, tar::EntryType::Directory, 0, 0o755, None),
            Item::File(name, data, mode) => (
                *name,
                tar::EntryType::Regular,
                data.len() as u64,
                *mode,
                None,
            ),
            Item::Zeros(name, size) => (*name, tar::EntryType::Regular, *size, 0o644, None),
            Item::Link(name, to) => (*name, tar::EntryType::Symlink, 0, 0o777, Some(*to)),
            Item::HardLink(name, to) => (*name, tar::EntryType::Link, 0, 0o644, Some(*to)),
            Item::Fifo(name) => (*name, tar::EntryType::Fifo, 0, 0o644, None),
        };
        set_raw(&mut header.as_old_mut().name, name);
        if let Some(link) = link {
            set_raw(&mut header.as_old_mut().linkname, link);
        }
        header.set_entry_type(kind);
        header.set_size(size);
        header.set_mode(mode);
        header.set_mtime(0);
        header.set_cksum();
        match item {
            Item::File(_, data, _) => tar.append(&header, data.as_slice()).unwrap(),
            Item::Zeros(_, size) => tar.append(&header, std::io::repeat(0).take(*size)).unwrap(),
            _ => tar.append(&header, std::io::empty()).unwrap(),
        }
    }
    tar.into_inner().unwrap().finish().unwrap();
}

/// A `wine` that answers `--version` with `version` and does nothing else.
fn fake_wine(version: &str) -> Vec<u8> {
    format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo wine-{version}; exit 0; fi\nexit 3\n")
        .into_bytes()
}

/// A good Runtime archive for `id`: `bin/wine` and some data.
fn good_items(id: &'static str, payload: Vec<u8>) -> Vec<Item> {
    let top: &'static str = Box::leak(format!("{id}/").into_boxed_str());
    let bin: &'static str = Box::leak(format!("{id}/bin/").into_boxed_str());
    let wine: &'static str = Box::leak(format!("{id}/bin/wine").into_boxed_str());
    let data: &'static str = Box::leak(format!("{id}/share/data.bin").into_boxed_str());
    let link: &'static str = Box::leak(format!("{id}/bin/wine-link").into_boxed_str());
    vec![
        Item::Dir(top),
        Item::Dir(bin),
        Item::File(wine, fake_wine("9.99-test"), 0o755),
        Item::File(data, payload, 0o644),
        Item::Link(link, "wine"),
    ]
}

fn sha256_of(path: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(fs::read(path).unwrap());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Bytes that do not compress, so an archive is as large as its content.
fn noise(len: usize) -> Vec<u8> {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// A Bench with the HTTP server, a yal root inside it and a manifest of its own.
struct Fixture {
    bench: Bench,
    root: PathBuf,
    manifest: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let bench = Bench::start(&Options::new(Kind::X11).only(&[Fake::Http])).unwrap();
        let root = bench.dir().join("yal-root");
        let manifest = bench.dir().join("manifest.toml");
        Self {
            bench,
            root,
            manifest,
        }
    }

    /// Serves `items` as Runtime `id` and names it, recommended, in the manifest; the checksum
    /// in the manifest is `sha256` when given, else the archive's own.
    fn publish(&self, id: &str, items: &[Item], sha256: Option<&str>) -> (String, u64) {
        let path = self.www_path(id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_archive(&path, items);
        let size = fs::metadata(&path).unwrap().len();
        let actual = sha256_of(&path);
        let unpacked: u64 = items
            .iter()
            .map(|i| match i {
                Item::File(_, data, _) => data.len() as u64,
                Item::Zeros(_, size) => *size,
                _ => 0,
            })
            .sum();
        fs::write(
            &self.manifest,
            format!(
                "schema = 1\nrecommended = \"{id}\"\n\n[[runtime]]\nid = \"{id}\"\nwine = \"9.99-test\"\n\
                 url = \"https://{HOST}/rt/{id}.tar.xz\"\nsha256 = \"{}\"\nsize = {size}\n\
                 unpacked = {unpacked}\nroot = \"{id}\"\n",
                sha256.unwrap_or(&actual)
            ),
        )
        .unwrap();
        (actual, size)
    }

    fn www_path(&self, id: &str) -> PathBuf {
        self.bench.www().join(HOST).join(format!("rt/{id}.tar.xz"))
    }

    fn url_path(id: &str) -> String {
        format!("/{HOST}/rt/{id}.tar.xz")
    }

    fn command(&self, args: &[&str]) -> std::process::Command {
        let mut cmd = self.bench.command(yal_binary());
        cmd.args(args).env("YAL_ROOT", &self.root);
        // Until a test publishes a Runtime, the built-in manifest applies.
        if self.manifest.exists() {
            cmd.env("YAL_RUNTIME_MANIFEST", &self.manifest);
        }
        cmd
    }

    fn yal(&self, args: &[&str]) -> Run {
        let run = Run::from(self.command(args).output().unwrap());
        run.assert_exit_matches_errors();
        run
    }

    fn runtimes(&self) -> PathBuf {
        self.root.join("data/runtimes")
    }

    fn downloads(&self) -> PathBuf {
        self.root.join("cache/downloads")
    }

    fn requests(&self) -> Vec<serde_json::Value> {
        self.bench.recorded(Fake::Http)
    }

    fn status(&self) -> yal::records::Record {
        self.yal(&["status"]).first("status").clone()
    }

    fn listed(&self) -> Vec<yal::records::Record> {
        self.yal(&["runtime", "list"])
            .of_kind("runtime")
            .into_iter()
            .cloned()
            .collect()
    }
}

fn get<'a>(record: &'a yal::records::Record, key: &str) -> &'a str {
    record.get(key).unwrap_or_default()
}

fn progress(run: &Run, step: &str) -> Vec<(u64, u64)> {
    run.of_kind("progress")
        .into_iter()
        .filter(|r| get(r, "step") == step)
        .map(|r| {
            (
                get(r, "done").parse().unwrap(),
                get(r, "total").parse().unwrap_or(0),
            )
        })
        .collect()
}

fn assert_rising_to(steps: &[(u64, u64)], end: u64, what: &str) {
    assert!(!steps.is_empty(), "no {what} progress");
    assert!(
        steps.windows(2).all(|w| w[0].0 <= w[1].0),
        "{what}: {steps:?}"
    );
    assert_eq!(steps.last().unwrap().0, end, "{what}: {steps:?}");
    assert!(
        steps.iter().all(|(_, total)| *total == end),
        "{what}: {steps:?}"
    );
}

#[test]
fn update_downloads_verifies_and_installs_with_progress() {
    let f = Fixture::new();
    let payload = noise(300_000);
    let (_, size) = f.publish("test-1", &good_items("test-1", payload.clone()), None);
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_rising_to(&progress(&run, "download"), size, "download");
    assert_rising_to(&progress(&run, "verify"), size, "verify");
    let unpacked = payload.len() as u64 + fake_wine("9.99-test").len() as u64;
    assert_rising_to(&progress(&run, "unpack"), unpacked, "unpack");
    let done = run.first("runtime");
    assert_eq!(get(done, "id"), "test-1");
    assert_eq!(get(done, "installed"), "yes");
    assert_eq!(get(done, "version"), "9.99-test");

    let dir = f.runtimes().join("test-1");
    assert_eq!(fs::read(dir.join("share/data.bin")).unwrap(), payload);
    assert_eq!(
        fs::read_link(dir.join("bin/wine-link")).unwrap(),
        Path::new("wine")
    );
    assert!(
        fs::metadata(dir.join("bin/wine"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111
            != 0
    );
    // The archive is not kept once the Runtime is installed, and nothing partial is left.
    assert!(
        listing(&f.downloads()).is_empty(),
        "{:?}",
        listing(&f.downloads())
    );
    assert!(
        !listing(&f.runtimes())
            .iter()
            .any(|p| p.starts_with(".partial")),
        "{:?}",
        listing(&f.runtimes())
    );

    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "test-1");
    assert_eq!(get(&status, "runtime.source"), "managed");
    assert_eq!(get(&status, "runtime.state"), "ready");
    assert_eq!(get(&status, "runtime.version"), "9.99-test");

    // A second update finds it installed and downloads nothing.
    let again = f.yal(&["runtime", "update"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert!(progress(&again, "download").is_empty(), "{}", again.stdout);
    assert_eq!(f.requests().len(), 1);
    f.bench.stop().unwrap();
}

#[test]
fn an_interrupted_download_resumes_where_it_stopped() {
    let f = Fixture::new();
    let (_, size) = f.publish("test-1", &good_items("test-1", noise(400_000)), None);
    let cut = 150_000;
    f.bench
        .http_trouble(&Fixture::url_path("test-1"), Trouble::CutAfter(cut));
    let first = f.yal(&["runtime", "update"]);
    assert_eq!(
        first.error_codes(),
        ["runtime/download-failed"],
        "{}",
        first.stdout
    );
    let parts = listing(&f.downloads());
    assert_eq!(parts.len(), 1, "{parts:?}");
    assert!(parts[0].ends_with(".part"), "{parts:?}");
    let kept = fs::metadata(f.downloads().join(&parts[0])).unwrap().len();
    assert_eq!(kept, cut);
    assert!(!f.runtimes().join("test-1").exists());

    let second = f.yal(&["runtime", "update"]);
    assert_eq!(second.status, 0, "{}", second.stdout);
    let download = progress(&second, "download");
    assert_eq!(download.first().unwrap().0, cut, "{download:?}");
    assert_rising_to(&download, size, "resumed download");
    let requests = f.requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert_eq!(requests[1]["headers"]["range"], format!("bytes={cut}-"));
    assert_eq!(requests[1]["status"], 206);
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    f.bench.stop().unwrap();
}

#[test]
fn a_server_that_ignores_the_range_sends_the_whole_file_again() {
    let f = Fixture::new();
    let (_, size) = f.publish("test-1", &good_items("test-1", noise(400_000)), None);
    let path = Fixture::url_path("test-1");
    f.bench.http_trouble(&path, Trouble::CutAfter(150_000));
    assert_eq!(
        f.yal(&["runtime", "update"]).error_codes(),
        ["runtime/download-failed"]
    );
    f.bench.http_trouble(&path, Trouble::IgnoreRange);
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let download = progress(&run, "download");
    assert_eq!(download.first().unwrap().0, 0, "{download:?}");
    assert_rising_to(&download, size, "download from the start");
    let requests = f.requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert_eq!(requests[1]["headers"]["range"], "bytes=150000-");
    assert_eq!(requests[1]["status"], 200);
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    f.bench.stop().unwrap();
}

#[test]
fn a_partial_file_the_server_cannot_continue_is_downloaded_again() {
    let f = Fixture::new();
    let (sha256, size) = f.publish("test-1", &good_items("test-1", noise(100_000)), None);
    // A partial file longer than the archive: the server answers its range with 416.
    fs::create_dir_all(f.downloads()).unwrap();
    let part = f
        .downloads()
        .join(format!("{}-test-1.tar.xz.part", &sha256[..16]));
    fs::write(&part, noise(size as usize + 10)).unwrap();
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let requests = f.requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert_eq!(
        requests[0]["headers"]["range"],
        format!("bytes={}-", size + 10)
    );
    assert_eq!(requests[0]["status"], 416);
    assert!(
        requests[1]["headers"].get("range").is_none(),
        "{requests:?}"
    );
    assert_eq!(requests[1]["status"], 200);
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    f.bench.stop().unwrap();
}

#[test]
fn a_checksum_mismatch_is_refused_before_unpacking() {
    let f = Fixture::new();
    let wrong = "0".repeat(64);
    f.publish("test-1", &good_items("test-1", noise(50_000)), Some(&wrong));
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(
        run.error_codes(),
        ["runtime/checksum-mismatch"],
        "{}",
        run.stdout
    );
    assert!(progress(&run, "unpack").is_empty(), "{}", run.stdout);
    // The bad download is discarded, so the next attempt starts afresh.
    assert!(
        listing(&f.downloads()).is_empty(),
        "{:?}",
        listing(&f.downloads())
    );
    assert!(listing(&f.runtimes()).iter().all(|p| p == ".lock"));
    assert_eq!(get(&f.status(), "runtime.state"), "missing");
    f.bench.stop().unwrap();
}

#[test]
fn archives_that_reach_outside_are_refused_and_leave_nothing() {
    let f = Fixture::new();
    let wine = || Item::File("test-1/bin/wine", fake_wine("9.99-test"), 0o755);
    let cases: Vec<(&str, Vec<Item>)> = vec![
        (
            "climbing path",
            vec![wine(), Item::File("test-1/../escape", b"x".to_vec(), 0o644)],
        ),
        (
            "absolute path",
            vec![wine(), Item::File("/escape", b"x".to_vec(), 0o644)],
        ),
        (
            "outside the top directory",
            vec![wine(), Item::File("other/escape", b"x".to_vec(), 0o644)],
        ),
        (
            "link to an absolute path",
            vec![wine(), Item::Link("test-1/etc", "/etc")],
        ),
        (
            "link that climbs out",
            vec![wine(), Item::Link("test-1/a/up", "../../..")],
        ),
        (
            "link to the parent",
            vec![wine(), Item::Link("test-1/up", "..")],
        ),
        (
            "file through a link",
            vec![
                wine(),
                Item::Link("test-1/d", "bin"),
                Item::File("test-1/d/escape", b"x".to_vec(), 0o644),
            ],
        ),
        (
            "link through another link",
            vec![
                wine(),
                Item::Dir("test-1/t/"),
                Item::Link("test-1/t/dot", "."),
                Item::Link("test-1/t/escape", "dot/dot/../.."),
            ],
        ),
        (
            "hard link",
            vec![wine(), Item::HardLink("test-1/hard", "test-1/bin/wine")],
        ),
        ("named pipe", vec![wine(), Item::Fifo("test-1/pipe")]),
    ];
    for (what, items) in cases {
        f.publish("test-1", &items, None);
        let run = f.yal(&["runtime", "update"]);
        assert_eq!(
            run.error_codes(),
            ["runtime/unsafe-archive"],
            "{what}:\n{}",
            run.stdout
        );
        let everything = listing(f.bench.dir());
        assert!(
            !everything.iter().any(|p| p.ends_with("escape")),
            "{what}: {everything:?}"
        );
        assert!(
            listing(&f.runtimes()).iter().all(|p| p == ".lock"),
            "{what}: {:?}",
            listing(&f.runtimes())
        );
        assert_eq!(get(&f.status(), "runtime.state"), "missing", "{what}");
    }
    f.bench.stop().unwrap();
}

fn signal(child: &Child, signal: rustix::process::Signal) {
    let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
    rustix::process::kill_process(pid, signal).unwrap();
}

#[test]
fn an_interrupted_unpack_never_leaves_a_runtime_that_can_be_selected() {
    let f = Fixture::new();
    let items = vec![
        Item::Dir("test-1/"),
        Item::File("test-1/bin/wine", fake_wine("9.99-test"), 0o755),
        // Large enough that unpacking takes a while after its first progress record.
        Item::Zeros("test-1/share/big.bin", 256 << 20),
    ];
    f.publish("test-1", &items, None);
    let mut child = f
        .command(&["runtime", "update"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut lines = BufReader::new(stdout).lines();
    let unpacking = lines
        .by_ref()
        .map_while(Result::ok)
        .any(|line| line.starts_with("@@progress step=unpack done=") && !line.contains("done=0 "));
    assert!(unpacking, "the update ended before it unpacked anything");
    signal(&child, rustix::process::Signal::STOP);

    let check = |when: &str| {
        let partials: Vec<String> = listing(&f.runtimes())
            .into_iter()
            .filter(|p| p.starts_with(".partial-") && !p.contains('/'))
            .collect();
        assert_eq!(partials.len(), 1, "{when}: {:?}", listing(&f.runtimes()));
        assert!(!f.runtimes().join("test-1").exists(), "{when}");
        let listed = f.listed();
        assert!(
            listed
                .iter()
                .all(|r| get(r, "installed") == "no" || get(r, "source") != "managed"),
            "{when}: {listed:?}"
        );
        assert_eq!(get(&f.status(), "runtime.state"), "missing", "{when}");
        let selected = f.yal(&["runtime", "use", &partials[0]]);
        assert_eq!(selected.error_codes(), ["config/invalid-value"], "{when}");
    };
    check("while unpacking");
    signal(&child, rustix::process::Signal::KILL);
    child.wait().unwrap();
    drop(lines);
    check("after the update was killed");

    // The next update cleans up, reuses the complete download and finishes.
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(progress(&run, "download").is_empty(), "{}", run.stdout);
    assert_eq!(f.requests().len(), 1);
    assert_eq!(
        listing(&f.runtimes())
            .into_iter()
            .filter(|p| !p.contains('/'))
            .collect::<Vec<_>>(),
        [".lock", "test-1"]
    );
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    f.bench.stop().unwrap();
}

/// A Wine at a path: a directory with `bin/wine` answering with `version`, or failing.
fn wine_dir(at: &Path, version: Option<&str>) -> PathBuf {
    fs::create_dir_all(at.join("bin")).unwrap();
    let script = match version {
        Some(version) => fake_wine(version),
        None => b"#!/bin/sh\nexit 1\n".to_vec(),
    };
    let wine = at.join("bin/wine");
    let mut file = fs::File::create(&wine).unwrap();
    file.write_all(&script).unwrap();
    fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
    at.to_owned()
}

#[test]
fn use_switches_runtimes_and_refuses_absent_or_broken_ones() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(10_000)), None);
    assert_eq!(f.yal(&["runtime", "update"]).status, 0);
    let custom = wine_dir(&f.bench.dir().join("custom-wine"), Some("8.0-path"));
    // The Bench's own bin directory comes first on its search path: this is its System runtime.
    wine_dir(f.bench.dir(), Some("7.0-system"));

    let by_id = |records: &[yal::records::Record], id: &str| {
        records
            .iter()
            .find(|r| get(r, "id") == id)
            .unwrap_or_else(|| panic!("{id} not listed: {records:?}"))
            .clone()
    };
    let listed = f.listed();
    assert_eq!(get(&by_id(&listed, "test-1"), "selected"), "yes");
    assert_eq!(get(&by_id(&listed, "test-1"), "recommended"), "yes");
    assert_eq!(get(&by_id(&listed, "system"), "version"), "7.0-system");
    assert_eq!(get(&by_id(&listed, "system"), "selected"), "no");

    let custom_text = custom.display().to_string();
    for (choice, id, source, version) in [
        (
            custom_text.as_str(),
            custom_text.as_str(),
            "path",
            "8.0-path",
        ),
        ("system", "system", "system", "7.0-system"),
        ("test-1", "test-1", "managed", "9.99-test"),
        ("recommended", "test-1", "managed", "9.99-test"),
    ] {
        let run = f.yal(&["runtime", "use", choice]);
        assert_eq!(run.status, 0, "{choice}: {}", run.stdout);
        let status = f.status();
        assert_eq!(get(&status, "runtime.id"), id, "{choice}");
        assert_eq!(get(&status, "runtime.source"), source, "{choice}");
        assert_eq!(get(&status, "runtime.version"), version, "{choice}");
        let listed = f.listed();
        assert_eq!(
            get(&by_id(&listed, id), "selected"),
            "yes",
            "{choice}: {listed:?}"
        );
        assert_eq!(
            get(&by_id(&listed, id), "source"),
            source,
            "{choice}: {listed:?}"
        );
        assert_eq!(
            listed
                .iter()
                .filter(|r| get(r, "selected") == "yes")
                .count(),
            1,
            "{choice}: {listed:?}"
        );
    }

    let broken = wine_dir(&f.bench.dir().join("broken-wine"), None);
    let refusals = [
        ("not-installed-1".to_owned(), "runtime/not-found"),
        ("/nowhere/wine".to_owned(), "runtime/not-found"),
        (broken.display().to_string(), "runtime/not-runnable"),
        ("Not An Id".to_owned(), "config/invalid-value"),
    ];
    for (choice, code) in refusals {
        let run = f.yal(&["runtime", "use", &choice]);
        assert_eq!(run.error_codes(), [code], "{choice}: {}", run.stdout);
        assert_eq!(
            f.yal(&["config", "get", "runtime.selected"])
                .first("config")
                .get("value"),
            Some("recommended"),
            "{choice} changed the selection"
        );
    }
    // `config set` keeps the same rules as `runtime use`.
    let run = f.yal(&["config", "set", "runtime.selected", "not-installed-1"]);
    assert_eq!(run.error_codes(), ["runtime/not-found"]);
    f.bench.stop().unwrap();
}

#[test]
fn a_selected_runtime_that_goes_away_is_reported_missing() {
    let f = Fixture::new();
    let custom = wine_dir(&f.bench.dir().join("custom-wine"), Some("8.0-path"));
    let run = f.yal(&["runtime", "use", &custom.display().to_string()]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    fs::remove_dir_all(&custom).unwrap();
    let status = f.status();
    assert_eq!(get(&status, "runtime.state"), "missing");
    assert_eq!(get(&status, "runtime.version"), "");
    f.bench.stop().unwrap();
}

#[test]
fn a_damaged_configuration_leaves_the_runtime_unknown_but_status_still_answers() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("config")).unwrap();
    fs::write(f.root.join("config/config.toml"), "this is not = = toml").unwrap();
    let run = f.yal(&["status"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    let status = run.first("status");
    assert_eq!(get(status, "state"), "not-installed");
    assert_eq!(get(status, "runtime.state"), "unknown");
    f.bench.stop().unwrap();
}

#[test]
fn a_bad_manifest_is_reported_with_its_code() {
    let f = Fixture::new();
    fs::write(&f.manifest, "schema = 1\nrecommended = \"x\"\n").unwrap();
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(
        run.error_codes(),
        ["runtime/bad-manifest"],
        "{}",
        run.stdout
    );
    f.bench.stop().unwrap();
}

#[test]
fn an_unreachable_server_is_a_download_failure() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(1000)), None);
    fs::remove_file(f.www_path("test-1")).unwrap();
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(
        run.error_codes(),
        ["runtime/download-failed"],
        "{}",
        run.stdout
    );
    let error = run.first("error");
    assert!(get(error, "reason").contains("404"), "{}", run.stdout);
    let _ = std::io::stdout().flush();
    f.bench.stop().unwrap();
}

#[test]
fn update_installs_again_a_runtime_that_no_longer_answers() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(20_000)), None);
    assert_eq!(f.yal(&["runtime", "update"]).status, 0);
    let dir = f.runtimes().join("test-1");
    fs::remove_file(dir.join("bin/wine")).unwrap();
    assert_eq!(get(&f.status(), "runtime.state"), "missing");
    // What a killed install of another Runtime left behind goes at the next update.
    fs::create_dir_all(f.runtimes().join(".partial-other-1-4242/bin")).unwrap();

    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(!progress(&run, "download").is_empty(), "{}", run.stdout);
    let done = run.first("runtime");
    assert_eq!(get(done, "installed"), "yes");
    assert_eq!(get(done, "version"), "9.99-test");
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    assert_eq!(
        listing(&f.runtimes())
            .into_iter()
            .filter(|p| !p.contains('/'))
            .collect::<Vec<_>>(),
        [".lock", "test-1"]
    );

    // A complete Runtime is kept, and leftovers still go.
    fs::create_dir_all(f.runtimes().join(".partial-other-1-4243")).unwrap();
    let again = f.yal(&["runtime", "update"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert!(progress(&again, "download").is_empty(), "{}", again.stdout);
    assert!(!f.runtimes().join(".partial-other-1-4243").exists());
    assert_eq!(f.requests().len(), 2);
    f.bench.stop().unwrap();
}

#[test]
fn a_selection_written_by_hand_that_is_no_runtime_gives_way_to_the_default() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(10_000)), None);
    let config = f.root.join("config/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "schema = 1\n[runtime]\nselected = \"Wine 9\"\n").unwrap();
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("runtime"), "selected"), "yes");
    let managed = |listed: Vec<yal::records::Record>| {
        listed
            .into_iter()
            .find(|r| get(r, "id") == "test-1")
            .expect("test-1 is listed")
    };
    assert_eq!(get(&managed(f.listed()), "selected"), "yes");
    let entry = f.yal(&["config", "get", "runtime.selected"]);
    assert_eq!(get(entry.first("config"), "value"), "recommended");
    assert_eq!(get(entry.first("config"), "set"), "no");
    assert_eq!(get(&f.status(), "runtime.state"), "ready");

    // A file that cannot be read at all hides the selection, not the Runtimes.
    fs::write(&config, "this is not = = toml").unwrap();
    let listed = f.listed();
    assert!(
        listed.iter().all(|r| get(r, "selected") == "unknown"),
        "{listed:?}"
    );
    assert_eq!(get(&managed(listed), "installed"), "yes");
    let run = f.yal(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("runtime"), "selected"), "unknown");
    f.bench.stop().unwrap();
}

/// The lines a child writes, as they come.
fn lines_of(child: &mut Child) -> mpsc::Receiver<String> {
    let stdout = child.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                return;
            }
        }
    });
    receive
}

/// Waits for a line that satisfies `want`, returning the lines seen on the way.
fn wait_for_line(
    lines: &mpsc::Receiver<String>,
    what: &str,
    want: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match lines.recv_timeout(left) {
            Ok(line) => {
                let found = want(&line);
                seen.push(line);
                if found {
                    return seen;
                }
            }
            Err(_) => panic!("no {what} within 30 seconds; saw {seen:?}"),
        }
    }
}

#[test]
fn a_second_update_reports_that_it_waits_for_the_first() {
    let f = Fixture::new();
    let items = vec![
        Item::Dir("test-1/"),
        Item::File("test-1/bin/wine", fake_wine("9.99-test"), 0o755),
        Item::Zeros("test-1/share/big.bin", 64 << 20),
    ];
    f.publish("test-1", &items, None);
    let mut first = f
        .command(&["runtime", "update"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let first_lines = lines_of(&mut first);
    wait_for_line(&first_lines, "progress from the first update", |l| {
        l.starts_with("@@progress ")
    });
    signal(&first, rustix::process::Signal::STOP);

    let mut second = f
        .command(&["runtime", "update"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let second_lines = lines_of(&mut second);
    let seen = wait_for_line(&second_lines, "a wait record", |l| {
        l.starts_with("@@progress step=wait")
    });
    assert_eq!(seen.len(), 1, "{seen:?}");
    signal(&first, rustix::process::Signal::CONT);
    assert!(first.wait().unwrap().success());
    assert!(second.wait().unwrap().success());
    let rest: Vec<String> = second_lines.try_iter().collect();
    assert!(
        !rest
            .iter()
            .any(|l| l.starts_with("@@progress step=download")),
        "the second update downloaded again: {rest:?}"
    );
    assert!(
        rest.iter()
            .any(|l| l.starts_with("@@runtime ") && l.contains("version=9.99-test")),
        "{rest:?}"
    );
    assert_eq!(f.requests().len(), 1);
    f.bench.stop().unwrap();
}

/// A Wine whose `--version` is a shell fragment of the test's choosing.
fn scripted_wine(at: &Path, version_answer: &str) -> PathBuf {
    fs::create_dir_all(at.join("bin")).unwrap();
    let wine = at.join("bin/wine");
    fs::write(
        &wine,
        format!("#!/bin/sh\nif [ \"$1\" = --version ]; then\n{version_answer}\nfi\nexit 3\n"),
    )
    .unwrap();
    fs::set_permissions(&wine, fs::Permissions::from_mode(0o755)).unwrap();
    at.to_owned()
}

#[test]
fn a_version_check_is_bounded_whatever_wine_leaves_behind() {
    let f = Fixture::new();
    // Answers at once but leaves a process holding its output.
    let lingering = scripted_wine(
        &f.bench.dir().join("lingering-wine"),
        "sleep 30 &\necho wine-8.0-lingering\nexit 0",
    );
    let started = Instant::now();
    let run = f.yal(&["runtime", "use", &lingering.display().to_string()]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("runtime"), "version"), "8.0-lingering");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );

    // Never answers: refused after the timeout, and what it started is ended with it.
    let pid_file = f.bench.dir().join("hanging.pid");
    let hanging = scripted_wine(
        &f.bench.dir().join("hanging-wine"),
        &format!("sleep 300 &\necho $! > {}\nwait", pid_file.display()),
    );
    let started = Instant::now();
    let run = f.yal(&["runtime", "use", &hanging.display().to_string()]);
    assert_eq!(
        run.error_codes(),
        ["runtime/not-runnable"],
        "{}",
        run.stdout
    );
    assert!(
        get(run.first("error"), "reason").contains("did not answer within 10 seconds"),
        "{}",
        run.stdout
    );
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "took {:?}",
        started.elapsed()
    );
    let pid = fs::read_to_string(&pid_file).unwrap().trim().to_owned();
    let state = fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| stat.rsplit(')').next().map(|s| s.trim().to_owned()))
        .and_then(|rest| rest.chars().next());
    assert!(
        matches!(state, None | Some('Z' | 'X')),
        "the process the hanging wine started is still alive: {state:?}"
    );
    f.bench.stop().unwrap();
}

#[test]
fn status_watch_follows_installs_switches_and_recoveries() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(10_000)), None);
    let calls = f.bench.dir().join("calls");
    let flag = f.bench.dir().join("fail");
    let custom = scripted_wine(
        &f.bench.dir().join("custom-wine"),
        &format!(
            "echo call >> {calls}\nif [ -e {flag} ]; then exit 1; fi\necho wine-8.0-path\nexit 0",
            calls = calls.display(),
            flag = flag.display()
        ),
    );
    let mut watch = f
        .command(&["status", "--watch"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = lines_of(&mut watch);
    let state_is = |want: &'static str, extra: &'static str| {
        move |line: &str| {
            line.starts_with("@@status ")
                && line.contains(&format!("runtime.state={want}"))
                && line.contains(extra)
        }
    };
    wait_for_line(&lines, "missing", state_is("missing", "runtime.id=test-1"));
    assert_eq!(f.yal(&["runtime", "update"]).status, 0);
    wait_for_line(
        &lines,
        "ready",
        state_is("ready", "runtime.version=9.99-test"),
    );
    let run = f.yal(&["runtime", "use", &custom.display().to_string()]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    wait_for_line(
        &lines,
        "the path",
        state_is("ready", "runtime.version=8.0-path"),
    );
    let _ = watch.kill();
    let _ = watch.wait();

    // A Wine that fails, then recovers without its file changing, is asked again.
    fs::write(&flag, "").unwrap();
    let mut watch = f
        .command(&["status", "--watch"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = lines_of(&mut watch);
    wait_for_line(&lines, "broken", state_is("broken", "runtime.source=path"));
    fs::remove_file(&flag).unwrap();
    wait_for_line(
        &lines,
        "recovered",
        state_is("ready", "runtime.version=8.0-path"),
    );
    // Once it answers, it is not asked again while its file stays the same.
    let count = || fs::read_to_string(&calls).unwrap().lines().count();
    let before = count();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(count(), before);
    let _ = watch.kill();
    let _ = watch.wait();
    f.bench.stop().unwrap();
}
