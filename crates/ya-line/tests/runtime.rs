//! `ya-line runtime`: download with progress and resume, verification, safe unpacking, selection
//! and status, and the update the Compatibility list offers with the Rollback after it,
//! against the Bench's local HTTP server. Nothing here uses the network.

use crate::common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use bench::fakes::http::Trouble;
use bench::{Bench, Fake, Kind, Options};
use common::{Run, listing, write_program, ya_line_binary};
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

/// A Bench with the HTTP server, a ya-line root inside it and a manifest of its own.
struct Fixture {
    bench: Bench,
    root: PathBuf,
    manifest: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let bench = Bench::start(&Options::new(Kind::X11).only(&[Fake::Http])).unwrap();
        let root = bench.dir().join("ya-line-root");
        common::acknowledge_notice(&root);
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
        let mut cmd = self.bench.command(ya_line_binary());
        cmd.args(args).env("YA_LINE_ROOT", &self.root);
        // Until a test publishes a Runtime, the built-in manifest applies.
        if self.manifest.exists() {
            cmd.env("YA_LINE_RUNTIME_MANIFEST", &self.manifest);
        }
        cmd
    }

    fn ya_line(&self, args: &[&str]) -> Run {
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

    fn status(&self) -> ya_line::records::Record {
        self.ya_line(&["status"]).first("status").clone()
    }

    /// Keeps a list as one fetched from the project, published `later_by` seconds after the built-in
    /// one, that recommends `recommended` and names each of `runtimes` (identifier, checksum and
    /// size) at the Bench's server.
    fn keep_list(&self, recommended: &str, runtimes: &[(&str, &str, u64)], later_by: u64) {
        self.keep_list_patched(recommended, runtimes, later_by, &[]);
    }

    /// [`Fixture::keep_list`], with the Runtimes `patched` names marked as patched by ya-line.
    fn keep_list_patched(
        &self,
        recommended: &str,
        runtimes: &[(&str, &str, u64)],
        later_by: u64,
        patched: &[&str],
    ) {
        let built_in = ya_line::compatibility::List::built_in();
        let published = ya_line::compatibility::Time(built_in.published.0 + later_by).to_string();
        let entries: Vec<serde_json::Value> = runtimes
            .iter()
            .map(|(id, sha256, size)| {
                serde_json::json!({
                    "id": id, "wine": "9.99-test", "url": format!("https://{HOST}/rt/{id}.tar.xz"),
                    "sha256": sha256, "size": size, "root": id, "patched": patched.contains(id),
                })
            })
            .collect();
        let list = serde_json::json!({
            "schema": 1,
            "published": published,
            "recommended": recommended,
            "runtimes": entries,
            "applications": {},
        });
        let path = ya_line::compatibility::kept_path(&ya_line::paths::Paths::under(&self.root));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, list.to_string()).unwrap();
    }

    /// How many times the server was asked for Runtime `id`'s archive.
    fn asked_for(&self, id: &str) -> usize {
        let wanted = Self::url_path(id);
        self.requests()
            .iter()
            .filter(|r| r["path"].as_str() == Some(wanted.as_str()))
            .count()
    }

    fn listed(&self) -> Vec<ya_line::records::Record> {
        self.ya_line(&["runtime", "list"])
            .of_kind("runtime")
            .into_iter()
            .cloned()
            .collect()
    }
}

fn get<'a>(record: &'a ya_line::records::Record, key: &str) -> &'a str {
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
    let run = f.ya_line(&["runtime", "update"]);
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
    let again = f.ya_line(&["runtime", "update"]);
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
    let first = f.ya_line(&["runtime", "update"]);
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

    let second = f.ya_line(&["runtime", "update"]);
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
        f.ya_line(&["runtime", "update"]).error_codes(),
        ["runtime/download-failed"]
    );
    f.bench.http_trouble(&path, Trouble::IgnoreRange);
    let run = f.ya_line(&["runtime", "update"]);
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
    let run = f.ya_line(&["runtime", "update"]);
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
    let run = f.ya_line(&["runtime", "update"]);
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
        let run = f.ya_line(&["runtime", "update"]);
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
        let selected = f.ya_line(&["runtime", "use", &partials[0]]);
        assert_eq!(selected.error_codes(), ["config/invalid-value"], "{when}");
    };
    check("while unpacking");
    signal(&child, rustix::process::Signal::KILL);
    child.wait().unwrap();
    drop(lines);
    check("after the update was killed");

    // The next update cleans up, reuses the complete download and finishes.
    let run = f.ya_line(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(progress(&run, "download").is_empty(), "{}", run.stdout);
    assert_eq!(f.requests().len(), 1);
    assert_eq!(
        listing(&f.runtimes())
            .into_iter()
            .filter(|p| !p.contains('/'))
            .collect::<Vec<_>>(),
        [".kept.toml", ".lock", "test-1"]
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
    write_program(&at.join("bin/wine"), &script);
    at.to_owned()
}

#[test]
fn use_switches_runtimes_and_refuses_absent_or_broken_ones() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(10_000)), None);
    assert_eq!(f.ya_line(&["runtime", "update"]).status, 0);
    let custom = wine_dir(&f.bench.dir().join("custom-wine"), Some("8.0-path"));
    // The Bench's own bin directory comes first on its search path: this is its System runtime.
    wine_dir(f.bench.dir(), Some("7.0-system"));

    let by_id = |records: &[ya_line::records::Record], id: &str| {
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
        let run = f.ya_line(&["runtime", "use", choice]);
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
        let run = f.ya_line(&["runtime", "use", &choice]);
        assert_eq!(run.error_codes(), [code], "{choice}: {}", run.stdout);
        assert_eq!(
            f.ya_line(&["config", "get", "runtime.selected"])
                .first("config")
                .get("value"),
            Some("recommended"),
            "{choice} changed the selection"
        );
    }
    // `config set` keeps the same rules as `runtime use`.
    let run = f.ya_line(&["config", "set", "runtime.selected", "not-installed-1"]);
    assert_eq!(run.error_codes(), ["runtime/not-found"]);
    f.bench.stop().unwrap();
}

#[test]
fn a_selected_runtime_that_goes_away_is_reported_missing() {
    let f = Fixture::new();
    let custom = wine_dir(&f.bench.dir().join("custom-wine"), Some("8.0-path"));
    let run = f.ya_line(&["runtime", "use", &custom.display().to_string()]);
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
    let run = f.ya_line(&["status"]);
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
    let run = f.ya_line(&["runtime", "update"]);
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
    let run = f.ya_line(&["runtime", "update"]);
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
    assert_eq!(f.ya_line(&["runtime", "update"]).status, 0);
    let dir = f.runtimes().join("test-1");
    fs::remove_file(dir.join("bin/wine")).unwrap();
    assert_eq!(get(&f.status(), "runtime.state"), "missing");
    // What a killed install of another Runtime left behind goes at the next update.
    fs::create_dir_all(f.runtimes().join(".partial-other-1-4242/bin")).unwrap();

    let run = f.ya_line(&["runtime", "update"]);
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
        [".kept.toml", ".lock", "test-1"]
    );

    // A complete Runtime is kept, and leftovers still go.
    fs::create_dir_all(f.runtimes().join(".partial-other-1-4243")).unwrap();
    let again = f.ya_line(&["runtime", "update"]);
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
    let run = f.ya_line(&["runtime", "update"]);
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(get(run.first("runtime"), "selected"), "yes");
    let managed = |listed: Vec<ya_line::records::Record>| {
        listed
            .into_iter()
            .find(|r| get(r, "id") == "test-1")
            .expect("test-1 is listed")
    };
    assert_eq!(get(&managed(f.listed()), "selected"), "yes");
    let entry = f.ya_line(&["config", "get", "runtime.selected"]);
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
    let run = f.ya_line(&["runtime", "update"]);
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

/// The lines a child printed after those taken from `lines` already, to the end of its output:
/// the reader thread of [`lines_of`] sends each line as it reads it, and drops its sender at the
/// end of the output, which comes once the child, and whatever inherited its output, ended. Taken
/// as they are at one moment instead, the last lines could be missed while the thread still sent
/// them, as under load they were. An output that does not end fails within 30 seconds.
fn rest_of(lines: &mpsc::Receiver<String>) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut rest = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match lines.recv_timeout(left) {
            Ok(line) => rest.push(line),
            Err(mpsc::RecvTimeoutError::Disconnected) => return rest,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                panic!("the output did not end within 30 seconds; saw {rest:?}")
            }
        }
    }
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
    let rest = rest_of(&second_lines);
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
    write_program(
        &at.join("bin/wine"),
        format!("#!/bin/sh\nif [ \"$1\" = --version ]; then\n{version_answer}\nfi\nexit 3\n")
            .as_bytes(),
    );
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
    let run = f.ya_line(&["runtime", "use", &lingering.display().to_string()]);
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
    let run = f.ya_line(&["runtime", "use", &hanging.display().to_string()]);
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
    // ya-line ends the process before it answers, and a process told to end runs until it gets
    // the processor to end: under load that takes a moment, so its state is looked at
    // until it ends, five seconds at most. A process nothing ended sleeps on, and fails this.
    let pid = fs::read_to_string(&pid_file).unwrap().trim().to_owned();
    let state_of = || {
        fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| stat.rsplit(')').next().map(|s| s.trim().to_owned()))
            .and_then(|rest| rest.chars().next())
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut state = state_of();
    while !matches!(state, None | Some('Z' | 'X')) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        state = state_of();
    }
    assert!(
        matches!(state, None | Some('Z' | 'X')),
        "the process the hanging wine started is still alive after five seconds: {state:?}"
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
    assert_eq!(f.ya_line(&["runtime", "update"]).status, 0);
    wait_for_line(
        &lines,
        "ready",
        state_is("ready", "runtime.version=9.99-test"),
    );
    let run = f.ya_line(&["runtime", "use", &custom.display().to_string()]);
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

/// What `ya-line runtime list` says ya-line keeps Runtime `id` as, and its size.
fn kept_as(listed: &[ya_line::records::Record], id: &str) -> (String, u64) {
    let record = listed
        .iter()
        .find(|r| get(r, "id") == id)
        .unwrap_or_else(|| panic!("{id} is not listed: {listed:?}"));
    (
        get(record, "kept").to_owned(),
        get(record, "size").parse().unwrap_or(0),
    )
}

#[test]
fn an_update_the_list_recommends_waits_for_the_user_and_a_rollback_goes_back() {
    let f = Fixture::new();
    let (sha_a, size_a) = f.publish("test-a", &good_items("test-a", noise(100_000)), None);
    let (sha_b, size_b) = f.publish("test-b", &good_items("test-b", noise(120_000)), None);
    let both = [
        ("test-a", sha_a.as_str(), size_a),
        ("test-b", sha_b.as_str(), size_b),
    ];
    f.keep_list("test-a", &both, 60);
    let first = f.ya_line(&["runtime", "update"]);
    assert_eq!(first.status, 0, "{}", first.stdout);

    // A later list recommends test-b: it is offered, with its size, and nothing is downloaded.
    f.keep_list("test-b", &both, 120);
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "test-a");
    assert_eq!(get(&status, "runtime.update"), "test-b");
    assert_eq!(get(&status, "runtime.update.version"), "9.99-test");
    assert_eq!(get(&status, "runtime.update.size"), size_b.to_string());
    assert_eq!(get(&status, "runtime.previous"), "");
    assert_eq!(f.asked_for("test-b"), 0);
    let listed = f.listed();
    let (kept, size) = kept_as(&listed, "test-a");
    assert_eq!(kept, "current");
    assert!(size > 100_000, "{size}");

    // The update: test-b from the next start, test-a kept as the Previous runtime.
    let update = f.ya_line(&["runtime", "update"]);
    assert_eq!(update.status, 0, "{}", update.stdout);
    assert_eq!(f.asked_for("test-b"), 1);
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "test-b");
    assert_eq!(get(&status, "runtime.update"), "");
    assert_eq!(get(&status, "runtime.previous"), "test-a");
    let listed = f.listed();
    assert_eq!(kept_as(&listed, "test-b").0, "current");
    assert_eq!(kept_as(&listed, "test-a").0, "previous");

    // The Rollback: test-a again, test-b kept, and offered again without another download.
    let back = f.ya_line(&["runtime", "rollback"]);
    assert_eq!(back.status, 0, "{}", back.stdout);
    assert_eq!(get(back.first("runtime"), "id"), "test-a");
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "test-a");
    assert_eq!(get(&status, "runtime.previous"), "test-b");
    assert_eq!(get(&status, "runtime.update"), "test-b");
    let again = f.ya_line(&["runtime", "update"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert!(progress(&again, "download").is_empty(), "{}", again.stdout);
    assert_eq!(f.asked_for("test-b"), 1);
    assert_eq!(get(&f.status(), "runtime.id"), "test-b");

    // A third Runtime: the one from before the Previous goes, unless a Session runs on it.
    let (sha_c, size_c) = f.publish("test-c", &good_items("test-c", noise(90_000)), None);
    let all = [
        ("test-a", sha_a.as_str(), size_a),
        ("test-b", sha_b.as_str(), size_b),
        ("test-c", sha_c.as_str(), size_c),
    ];
    f.keep_list("test-c", &all, 180);
    let paths = ya_line::paths::Paths::under(&f.root);
    let environment = ya_line::environment::Environment::new(&paths, "default");
    fs::create_dir_all(&environment.dir).unwrap();
    ya_line::environment::Stamp {
        ya_line: "0.1.0".into(),
        runtime: "test-a".into(),
        wine: "9.99-test".into(),
        profile: "stand-in".into(),
        outcome: ya_line::environment::Outcome::Fresh,
    }
    .write(&environment)
    .unwrap();
    let supervisor = fs::File::create(environment.dir.join(".supervisor.lock")).unwrap();
    supervisor.lock().unwrap();
    let third = f.ya_line(&["runtime", "update"]);
    assert_eq!(third.status, 0, "{}", third.stdout);
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "test-c");
    assert_eq!(get(&status, "runtime.previous"), "test-b");
    assert!(
        f.runtimes().join("test-a").is_dir(),
        "a running Session's Runtime was removed"
    );
    // Once that Session has ended, the next update removes it.
    supervisor.unlock().unwrap();
    let fourth = f.ya_line(&["runtime", "update"]);
    assert_eq!(fourth.status, 0, "{}", fourth.stdout);
    assert!(!f.runtimes().join("test-a").exists());
    assert!(f.runtimes().join("test-b").is_dir() && f.runtimes().join("test-c").is_dir());
    // The setting stayed the recommended Runtime throughout.
    let setting = f.ya_line(&["config", "get", "runtime.selected"]);
    assert_eq!(get(setting.first("config"), "value"), "recommended");
    f.bench.stop().unwrap();
}

#[test]
fn a_rollback_with_nothing_kept_from_before_is_refused() {
    let f = Fixture::new();
    let run = f.ya_line(&["runtime", "rollback"]);
    assert_eq!(run.error_codes(), ["runtime/no-previous"], "{}", run.stdout);
    f.bench.stop().unwrap();
}

/// Doctor's `environment/runtime-known` finding: its result and its text.
fn runtime_known(f: &Fixture) -> (String, String) {
    let doctor = f.ya_line(&["doctor"]);
    let finding = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/runtime-known")
        .unwrap_or_else(|| panic!("no environment/runtime-known:\n{}", doctor.stdout));
    (
        get(finding, "result").to_owned(),
        get(finding, "finding").to_owned(),
    )
}

/// Doctor's `environment/runtime-fixes` finding: its result, its text and the capabilities it
/// names.
fn runtime_fixes(f: &Fixture) -> (String, String, String) {
    let doctor = f.ya_line(&["doctor"]);
    let finding = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/runtime-fixes")
        .unwrap_or_else(|| panic!("no environment/runtime-fixes:\n{}", doctor.stdout));
    (
        get(finding, "result").to_owned(),
        get(finding, "finding").to_owned(),
        get(finding, "capabilities").to_owned(),
    )
}

#[test]
fn doctor_status_and_runtime_use_say_what_a_runtime_lacks_of_ya_lines_fixes() {
    let f = Fixture::new();
    // A Managed runtime the test's manifest names with no capabilities, as the plain build.
    f.publish("test-1", &good_items("test-1", noise(50_000)), None);
    let update = f.ya_line(&["runtime", "update"]);
    assert_eq!(update.status, 0, "{}", update.stdout);
    assert_eq!(get(update.first("runtime"), "capabilities"), "none");
    let (result, text, capabilities) = runtime_fixes(&f);
    assert_eq!(
        (result.as_str(), capabilities.as_str()),
        ("failed", "none"),
        "{text}"
    );
    assert!(
        text.contains("calls do not start")
            && text.contains("emoji show in one colour")
            && text.contains("videos are sent as files")
            && text.contains("clicks miss")
            && text.contains("windows grow over the screen")
            && text.contains("dragged in from outside the shared folders")
            && text.contains("does not stay maximized")
            && text.contains("cannot be pasted")
            && text.contains("file dialogs are Wine's own")
            && text.contains("capture tool sees no screen"),
        "{text}"
    );
    let status = f.ya_line(&["status"]);
    assert_eq!(get(status.first("status"), "runtime.capabilities"), "none");

    // The manifest declares what ya-line's Runtimes do: with every one, nothing is lacking.
    let mut manifest = fs::read_to_string(&f.manifest).unwrap();
    manifest.push_str(
        "capabilities = [\"calls\", \"colour-emoji\", \"video-messages\", \"monitor-layouts\", \
         \"tiled-windows\", \"dropped-files\", \"work-area\", \"pasted-files\", \"file-chooser\", \
         \"screen-capture\"]\n",
    );
    fs::write(&f.manifest, manifest).unwrap();
    let (result, _, capabilities) = runtime_fixes(&f);
    assert_eq!(
        (result.as_str(), capabilities.as_str()),
        (
            "passed",
            "calls,colour-emoji,video-messages,monitor-layouts,tiled-windows,dropped-files,work-area,\
             pasted-files,file-chooser,screen-capture"
        )
    );
    let listed = f.ya_line(&["runtime", "list"]);
    let managed = listed
        .of_kind("runtime")
        .into_iter()
        .find(|r| get(r, "id") == "test-1")
        .expect("the Managed runtime");
    assert_eq!(
        get(managed, "capabilities"),
        "calls,colour-emoji,video-messages,monitor-layouts,tiled-windows,dropped-files,work-area,\
             pasted-files,file-chooser,screen-capture"
    );

    // A Wine at a path: ya-line cannot tell, and says so when it is selected, naming no path.
    let wine = wine_dir(&f.bench.dir().join("wine-of-someone"), Some("9.0"));
    let selected = f.ya_line(&["runtime", "use", &wine.to_string_lossy()]);
    assert_eq!(selected.status, 0, "{}", selected.stdout);
    assert_eq!(get(selected.first("runtime"), "capabilities"), "unknown");
    assert!(
        selected
            .stdout
            .contains("ya-line cannot tell whether this Wine has ya-line's fixes"),
        "{}",
        selected.stdout
    );
    let (result, text, capabilities) = runtime_fixes(&f);
    assert_eq!(
        (result.as_str(), capabilities.as_str()),
        ("failed", "unknown")
    );
    assert!(
        text.contains("cannot tell") && !text.contains("someone"),
        "{text}"
    );
    // The System runtime, the same.
    wine_dir(f.bench.dir(), Some("7.0-system"));
    let selected = f.ya_line(&["runtime", "use", "system"]);
    assert_eq!(selected.status, 0, "{}", selected.stdout);
    assert!(
        selected.stdout.contains("ya-line cannot tell"),
        "{}",
        selected.stdout
    );
    let status = f.ya_line(&["status"]);
    assert_eq!(
        get(status.first("status"), "runtime.capabilities"),
        "unknown"
    );
    // The recommended Runtime has them: selecting it says nothing more.
    let selected = f.ya_line(&["runtime", "use", "recommended"]);
    assert_eq!(selected.status, 0, "{}", selected.stdout);
    assert!(!selected.stdout.contains("fixes"), "{}", selected.stdout);
    f.bench.stop().unwrap();
}

#[test]
fn doctor_says_when_the_list_does_not_know_the_selected_runtime() {
    let f = Fixture::new();
    // A Managed runtime the list in use does not name: one the test's own manifest names.
    f.publish("test-1", &good_items("test-1", noise(50_000)), None);
    let update = f.ya_line(&["runtime", "update"]);
    assert_eq!(update.status, 0, "{}", update.stdout);
    let (result, text) = runtime_known(&f);
    assert_eq!(result, "failed", "{text}");
    assert!(text.contains("test-1"), "{text}");
    // A Wine at a path the user gave: the finding names no path, which can hold the user's name.
    let wine = wine_dir(
        &f.bench.dir().join("wine-of-someone-recognisable"),
        Some("9.0"),
    );
    let selected = f.ya_line(&["runtime", "use", &wine.to_string_lossy()]);
    assert_eq!(selected.status, 0, "{}", selected.stdout);
    let (result, text) = runtime_known(&f);
    assert_eq!(result, "failed", "{text}");
    assert!(!text.contains("someone") && !text.contains('/'), "{text}");
    // The System runtime: the Bench's own bin directory comes first on its search path.
    wine_dir(f.bench.dir(), Some("7.0-system"));
    let selected = f.ya_line(&["runtime", "use", "system"]);
    assert_eq!(selected.status, 0, "{}", selected.stdout);
    let (result, text) = runtime_known(&f);
    assert_eq!(result, "failed", "{text}");
    assert!(text.contains("System runtime"), "{text}");
    f.bench.stop().unwrap();
}

#[test]
fn an_update_with_nothing_recorded_keeps_the_runtime_it_finds_and_a_gone_previous_is_refused() {
    let f = Fixture::new();
    let (sha_a, size_a) = f.publish("test-a", &good_items("test-a", noise(60_000)), None);
    let (sha_b, size_b) = f.publish("test-b", &good_items("test-b", noise(70_000)), None);
    let both = [
        ("test-a", sha_a.as_str(), size_a),
        ("test-b", sha_b.as_str(), size_b),
    ];
    f.keep_list("test-a", &both, 60);
    let first = f.ya_line(&["runtime", "update"]);
    assert_eq!(first.status, 0, "{}", first.stdout);
    // As a ya-line from before the Runtimes were kept leaves it: installed, nothing recorded. The
    // update finds it installed and keeps it, and removes nothing.
    fs::remove_file(f.runtimes().join(".kept.toml")).unwrap();
    let again = f.ya_line(&["runtime", "update"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert_eq!(
        get(again.first("runtime"), "installed"),
        "yes",
        "{}",
        again.stdout
    );
    assert!(f.runtimes().join("test-a/bin/wine").is_file());
    assert_eq!(kept_as(&f.listed(), "test-a").0, "current");

    // A Runtime selected by identifier: the update moves the selection back to the recommended
    // one and keeps the selected one as the Previous runtime.
    let used = f.ya_line(&["runtime", "use", "test-a"]);
    assert_eq!(used.status, 0, "{}", used.stdout);
    f.keep_list("test-b", &both, 120);
    let update = f.ya_line(&["runtime", "update"]);
    assert_eq!(update.status, 0, "{}", update.stdout);
    let setting = f.ya_line(&["config", "get", "runtime.selected"]);
    assert_eq!(get(setting.first("config"), "value"), "recommended");
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "test-b");
    assert_eq!(get(&status, "runtime.previous"), "test-a");

    // The Previous runtime gone: the Rollback is refused, and nothing changes.
    fs::remove_dir_all(f.runtimes().join("test-a")).unwrap();
    let back = f.ya_line(&["runtime", "rollback"]);
    assert_eq!(back.error_codes(), ["runtime/not-found"], "{}", back.stdout);
    assert_eq!(get(&f.status(), "runtime.id"), "test-b");
    f.bench.stop().unwrap();
}

/// A copy of the ya-line under test in a tree laid out as the full AppImage is, carrying `archive`
/// as Runtime `id`'s; returns the copy.
fn full_image(f: &Fixture, id: &str, archive: &[u8]) -> PathBuf {
    let tree = f.bench.dir().join("ya-line.AppDir");
    let carried = tree.join(ya_line::runtime::CARRIED);
    fs::create_dir_all(&carried).unwrap();
    fs::create_dir_all(tree.join("usr/bin")).unwrap();
    fs::write(carried.join(format!("{id}.tar.xz")), archive).unwrap();
    let ya_line = tree.join("usr/bin/ya-line");
    common::copy_program(&ya_line_binary(), &ya_line);
    ya_line
}

#[test]
fn the_full_image_installs_the_runtime_it_carries_and_downloads_later_ones() {
    let f = Fixture::new();
    let payload = noise(200_000);
    f.publish("test-1", &good_items("test-1", payload.clone()), None);
    // The archive is the image's, and the server has none: no route to its address.
    let archive = fs::read(f.www_path("test-1")).unwrap();
    fs::remove_file(f.www_path("test-1")).unwrap();
    let ya_line = full_image(&f, "test-1", &archive);
    let run = |args: &[&str]| {
        let mut command = f.bench.command(&ya_line);
        command
            .args(args)
            .env("YA_LINE_ROOT", &f.root)
            .env("YA_LINE_RUNTIME_MANIFEST", &f.manifest);
        let run = Run::from(command.output().unwrap());
        run.assert_exit_matches_errors();
        run
    };
    let installed = run(&["runtime", "update"]);
    assert_eq!(installed.status, 0, "{}", installed.stdout);
    let carried = installed.first("carried");
    assert_eq!(
        (get(carried, "runtime"), get(carried, "used")),
        ("test-1", "yes")
    );
    assert!(
        progress(&installed, "download").is_empty(),
        "{}",
        installed.stdout
    );
    assert_rising_to(
        &progress(&installed, "verify"),
        archive.len() as u64,
        "verify",
    );
    assert_eq!(f.asked_for("test-1"), 0, "{:#?}", f.requests());
    let done = installed.first("runtime");
    assert_eq!(get(done, "id"), "test-1");
    assert_eq!(get(done, "installed"), "yes");
    // Unpacked into the data folder, where it runs from: the image keeps its archive, and nothing
    // was kept in the downloads.
    let dir = f.runtimes().join("test-1");
    assert_eq!(fs::read(dir.join("share/data.bin")).unwrap(), payload);
    assert!(
        f.bench
            .dir()
            .join("ya-line.AppDir")
            .join(ya_line::runtime::CARRIED)
            .join("test-1.tar.xz")
            .is_file()
    );
    assert!(
        listing(&f.downloads()).is_empty(),
        "{:?}",
        listing(&f.downloads())
    );
    let listed: Vec<_> = run(&["runtime", "list"])
        .of_kind("runtime")
        .into_iter()
        .filter(|r| get(r, "id") == "test-1")
        .map(|r| get(r, "installed").to_owned())
        .collect();
    assert_eq!(listed, ["yes"]);

    // A later Runtime the list recommends is downloaded, as by the image without one.
    f.publish("test-2", &good_items("test-2", noise(1_000)), None);
    let updated = run(&["runtime", "update"]);
    assert_eq!(updated.status, 0, "{}", updated.stdout);
    assert_eq!(get(updated.first("runtime"), "id"), "test-2");
    assert_eq!(f.asked_for("test-2"), 1, "{:#?}", f.requests());
    f.bench.stop().unwrap();
}

#[test]
fn a_carried_archive_that_is_not_the_one_named_is_no_use() {
    let f = Fixture::new();
    f.publish("test-1", &good_items("test-1", noise(1_000)), None);
    fs::remove_file(f.www_path("test-1")).unwrap();
    // An archive of that name, but not the one the manifest names by its checksum.
    let ya_line = full_image(&f, "test-1", b"not the archive the manifest names");
    let mut command = f.bench.command(&ya_line);
    command
        .args(["runtime", "update"])
        .env("YA_LINE_ROOT", &f.root)
        .env("YA_LINE_RUNTIME_MANIFEST", &f.manifest);
    let run = Run::from(command.output().unwrap());
    run.assert_exit_matches_errors();
    assert_ne!(run.status, 0, "{}", run.stdout);
    // It says so, then goes to the server instead, which has nothing; nothing was installed.
    let carried = run.first("carried");
    assert_eq!(get(carried, "used"), "no", "{}", run.stdout);
    assert_eq!(
        get(carried, "reason"),
        "it is not the archive the list names"
    );
    assert_eq!(f.asked_for("test-1"), 1, "{:#?}", f.requests());
    assert!(!f.runtimes().join("test-1").exists());

    // One that cannot be read says that.
    let archive = f
        .bench
        .dir()
        .join("ya-line.AppDir")
        .join(ya_line::runtime::CARRIED)
        .join("test-1.tar.xz");
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o000)).unwrap();
    let mut command = f.bench.command(&ya_line);
    command
        .args(["runtime", "update"])
        .env("YA_LINE_ROOT", &f.root)
        .env("YA_LINE_RUNTIME_MANIFEST", &f.manifest);
    let unreadable = Run::from(command.output().unwrap());
    let carried = unreadable.first("carried");
    assert_eq!(get(carried, "used"), "no", "{}", unreadable.stdout);
    assert_eq!(get(carried, "reason"), "it cannot be read");
    f.bench.stop().unwrap();
}

/// `ya-line ARGS` run as the program at `ya-line`, with the fixture's root and manifest.
fn run_as(f: &Fixture, ya_line: &Path, args: &[&str]) -> Run {
    let mut command = f.bench.command(ya_line);
    command
        .args(args)
        .env("YA_LINE_ROOT", &f.root)
        .env("YA_LINE_RUNTIME_MANIFEST", &f.manifest);
    let run = Run::from(command.output().unwrap());
    run.assert_exit_matches_errors();
    run
}

#[test]
fn what_the_image_carries_is_no_download_for_an_update_or_for_doctor() {
    let f = Fixture::new();
    f.publish("test-0", &good_items("test-0", noise(1_000)), None);
    assert_eq!(f.ya_line(&["runtime", "update"]).status, 0);
    // The list recommends test-1, which is not installed and which the image carries.
    let ya_line = full_image(&f, "test-1", b"an archive by that name");
    f.keep_list("test-1", &[("test-1", &"a".repeat(64), 30)], 7200);
    let offered = |run: &Run| {
        let status = run.first("status");
        (
            get(status, "runtime.update").to_owned(),
            get(status, "runtime.update.size").to_owned(),
        )
    };
    assert_eq!(
        offered(&f.ya_line(&["status"])),
        ("test-1".to_owned(), "30".to_owned())
    );
    assert_eq!(
        offered(&run_as(&f, &ya_line, &["status"])),
        ("test-1".to_owned(), "0".to_owned())
    );

    // Doctor's disk check counts no download for a Runtime the image carries: with nothing
    // installed, the plain ya-line needs the archive's size more.
    fs::remove_dir_all(f.runtimes()).unwrap();
    fs::remove_file(ya_line::compatibility::kept_path(
        &ya_line::paths::Paths::under(&f.root),
    ))
    .unwrap();
    f.publish("test-1", &good_items("test-1", noise(1_000)), None);
    let manifest = fs::read_to_string(&f.manifest).unwrap();
    let big = manifest
        .lines()
        .map(|line| {
            if line.starts_with("size = ") {
                "size = 900000000".to_owned()
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&f.manifest, big + "\n").unwrap();
    let needed = |run: &Run| -> f64 {
        let finding = run
            .of_kind("check")
            .into_iter()
            .find(|c| get(c, "code") == "host/disk-space")
            .map(|c| get(c, "finding").to_owned())
            .expect("the disk check");
        // "... free in ..., N.N GB needed" or "N MB needed", the last on the data's file system.
        let number = finding
            .rsplit(", ")
            .next()
            .and_then(|tail| tail.strip_suffix(" needed"))
            .unwrap_or_default()
            .to_owned();
        let (value, unit) = number.split_once(' ').expect("a size");
        let value: f64 = value.parse().expect("a number");
        if unit == "GB" { value * 1000.0 } else { value }
    };
    let plain = needed(&f.ya_line(&["doctor"]));
    let full = needed(&run_as(&f, &ya_line, &["doctor"]));
    assert!(plain - full >= 850.0, "plain {plain} MB, full {full} MB");
    f.bench.stop().unwrap();
}

/// ya-line's overlay of a Runtime (ADR 0009): `ya-line runtime update` puts each file of it in
/// place of the archive's, keeping the archive's mode, before it records the Runtime's files; an
/// overlay that is not there, or not the file the manifest names, stops the install and leaves no
/// Runtime.
#[test]
fn an_install_puts_the_overlay_in_or_stops_without_it() {
    let f = Fixture::new();
    f.publish("patched-1", &good_items("patched-1", noise(4_000)), None);
    let overlay = f.bench.dir().join("overlay");
    let file = overlay.join("patched-1/share/data.bin");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let patched = b"the file ya-line builds in place of the archive's".to_vec();
    fs::write(&file, &patched).unwrap();
    let mut manifest = fs::read_to_string(&f.manifest).unwrap();
    manifest.push_str(&format!(
        "overlay_source = \"https://{HOST}/src/wine-9.99.tar.xz\"\n\
         overlay_source_sha256 = \"{}\"\n\n[[runtime.overlay]]\npath = \"share/data.bin\"\n\
         sha256 = \"{}\"\nsize = {}\n",
        "0".repeat(64),
        sha256_of(&file),
        patched.len()
    ));
    fs::write(&f.manifest, manifest).unwrap();
    let with_overlay = || {
        let run = Run::from(
            f.command(&["runtime", "update"])
                .env("YA_LINE_RUNTIME_OVERLAY", &overlay)
                .output()
                .unwrap(),
        );
        run.assert_exit_matches_errors();
        run
    };
    let nothing_installed = |what: &str| {
        assert!(
            listing(&f.runtimes()).iter().all(|p| p == ".lock"),
            "{what}: {:?}",
            listing(&f.runtimes())
        );
        assert_eq!(get(&f.status(), "runtime.state"), "missing", "{what}");
    };

    // Not in an AppImage, and no other folder named: no overlay to put in.
    let run = f.ya_line(&["runtime", "update"]);
    assert_eq!(
        run.error_codes(),
        ["runtime/overlay-missing"],
        "{}",
        run.stdout
    );
    nothing_installed("without an overlay");

    // Another file than the one the manifest names.
    fs::write(&file, b"another build").unwrap();
    let run = with_overlay();
    assert_eq!(
        run.error_codes(),
        ["runtime/overlay-mismatch"],
        "{}",
        run.stdout
    );
    nothing_installed("with another file");

    // The file it names: in place of the archive's, with the archive's mode, and recorded.
    fs::write(&file, &patched).unwrap();
    let run = with_overlay();
    assert_eq!(run.status, 0, "{}", run.stdout);
    let dir = f.runtimes().join("patched-1");
    let installed = dir.join("share/data.bin");
    assert_eq!(fs::read(&installed).unwrap(), patched);
    assert_eq!(
        fs::metadata(&installed).unwrap().permissions().mode() & 0o7777,
        0o644
    );
    assert_eq!(
        ya_line::runtime::seal::verify(&dir),
        ya_line::runtime::seal::Verdict::Same
    );
    assert_eq!(get(&f.status(), "runtime.state"), "ready");
    f.bench.stop().unwrap();
}

/// The update from the plain archive to ya-line's patched Runtime of it, and the Rollback back
/// (ADR 0009): the patched one is a Runtime of its own, the overlay goes into it alone, and the
/// plain one keeps the archive's file.
#[test]
fn an_update_moves_to_the_patched_runtime_and_a_rollback_back_to_the_plain_one() {
    let f = Fixture::new();
    let payload = noise(50_000);
    let (sha_plain, size_plain) = f.publish("plain", &good_items("plain", payload.clone()), None);
    let (sha_ya_line, size_ya_line) = f.publish(
        "plain-ya-line1",
        &good_items("plain-ya-line1", payload.clone()),
        None,
    );
    let overlay = f.bench.dir().join("overlay");
    let file = overlay.join("plain-ya-line1/share/data.bin");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let patched = b"the patched file".to_vec();
    fs::write(&file, &patched).unwrap();
    fs::write(
        &f.manifest,
        format!(
            "schema = 1\nrecommended = \"plain\"\n\n\
             [[runtime]]\nid = \"plain\"\nwine = \"9.99-test\"\n\
             url = \"https://{HOST}/rt/plain.tar.xz\"\nsha256 = \"{sha_plain}\"\nsize = {size_plain}\n\
             root = \"plain\"\n\n\
             [[runtime]]\nid = \"plain-ya-line1\"\nwine = \"9.99-test\"\n\
             url = \"https://{HOST}/rt/plain-ya-line1.tar.xz\"\nsha256 = \"{sha_ya_line}\"\nsize = {size_ya_line}\n\
             root = \"plain-ya-line1\"\noverlay_source = \"https://{HOST}/src/wine-9.99.tar.xz\"\n\
             overlay_source_sha256 = \"{}\"\n\n[[runtime.overlay]]\npath = \"share/data.bin\"\n\
             sha256 = \"{}\"\nsize = {}\n",
            "0".repeat(64),
            sha256_of(&file),
            patched.len()
        ),
    )
    .unwrap();
    let ya_line = |args: &[&str]| {
        let run = Run::from(
            f.command(args)
                .env("YA_LINE_RUNTIME_OVERLAY", &overlay)
                .output()
                .unwrap(),
        );
        run.assert_exit_matches_errors();
        run
    };
    let both = [
        ("plain", sha_plain.as_str(), size_plain),
        ("plain-ya-line1", sha_ya_line.as_str(), size_ya_line),
    ];
    let data = |id: &str| fs::read(f.runtimes().join(id).join("share/data.bin")).unwrap();

    f.keep_list("plain", &both, 60);
    let first = ya_line(&["runtime", "update"]);
    assert_eq!(first.status, 0, "{}", first.stdout);
    assert_eq!(data("plain"), payload);

    // A later list recommends the patched Runtime: the update installs it with the overlay.
    f.keep_list("plain-ya-line1", &both, 120);
    assert_eq!(get(&f.status(), "runtime.update"), "plain-ya-line1");
    let update = ya_line(&["runtime", "update"]);
    assert_eq!(update.status, 0, "{}", update.stdout);
    assert_eq!(data("plain-ya-line1"), patched);
    assert_eq!(
        data("plain"),
        payload,
        "the overlay went into the plain Runtime"
    );
    let status = f.status();
    assert_eq!(get(&status, "runtime.id"), "plain-ya-line1");
    assert_eq!(get(&status, "runtime.previous"), "plain");

    // The Rollback goes back to the plain one, as it was; the update again downloads nothing.
    let back = ya_line(&["runtime", "rollback"]);
    assert_eq!(back.status, 0, "{}", back.stdout);
    assert_eq!(get(&f.status(), "runtime.id"), "plain");
    assert_eq!(data("plain"), payload);
    let again = ya_line(&["runtime", "update"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert!(progress(&again, "download").is_empty(), "{}", again.stdout);
    assert_eq!(get(&f.status(), "runtime.id"), "plain-ya-line1");
    assert_eq!(
        ya_line::runtime::seal::verify(&f.runtimes().join("plain-ya-line1")),
        ya_line::runtime::seal::Verdict::Same
    );
    f.bench.stop().unwrap();
}

/// A patched Runtime is never installed, nor taken as installed, without its overlay: an
/// install whose overlay differs from this build's is made again; a Runtime the list says is
/// patched and this build has no overlay for is refused; and one an earlier build installed with
/// its overlay is kept as it is by a build that no longer carries that overlay.
#[test]
fn a_patched_runtime_is_never_installed_or_kept_without_its_overlay() {
    let f = Fixture::new();
    let payload = noise(30_000);
    let (sha, size) = f.publish(
        "rt-ya-line1",
        &good_items("rt-ya-line1", payload.clone()),
        None,
    );
    let overlay = f.bench.dir().join("overlay");
    let file = overlay.join("rt-ya-line1/share/data.bin");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let manifest = |content: Option<&[u8]>| {
        let mut text = format!(
            "schema = 1\nrecommended = \"rt-ya-line1\"\n\n[[runtime]]\nid = \"rt-ya-line1\"\n\
             wine = \"9.99-test\"\nurl = \"https://{HOST}/rt/rt-ya-line1.tar.xz\"\n\
             sha256 = \"{sha}\"\n\
             size = {size}\nroot = \"rt-ya-line1\"\n"
        );
        if let Some(content) = content {
            fs::write(&file, content).unwrap();
            text.push_str(&format!(
                "overlay_source = \"https://{HOST}/src/wine-9.99.tar.xz\"\n\
                 overlay_source_sha256 = \"{}\"\n\n[[runtime.overlay]]\npath = \"share/data.bin\"\n\
                 sha256 = \"{}\"\nsize = {}\n",
                "0".repeat(64),
                sha256_of(&file),
                content.len()
            ));
        }
        fs::write(&f.manifest, text).unwrap();
    };
    let ya_line = |args: &[&str]| {
        let run = Run::from(
            f.command(args)
                .env("YA_LINE_RUNTIME_OVERLAY", &overlay)
                .output()
                .unwrap(),
        );
        run.assert_exit_matches_errors();
        run
    };
    let installed = || fs::read(f.runtimes().join("rt-ya-line1/share/data.bin")).unwrap();

    manifest(Some(b"first build"));
    let first = ya_line(&["runtime", "update"]);
    assert_eq!(first.status, 0, "{}", first.stdout);
    assert_eq!(installed(), b"first build");

    // A build with another overlay for it makes it again, from the archive, with that overlay.
    manifest(Some(b"second build"));
    let again = ya_line(&["runtime", "update"]);
    assert_eq!(again.status, 0, "{}", again.stdout);
    assert_eq!(installed(), b"second build");
    assert_eq!(
        ya_line::runtime::seal::verify(&f.runtimes().join("rt-ya-line1")),
        ya_line::runtime::seal::Verdict::Same
    );

    // A build that no longer carries its overlay keeps it as it is installed.
    manifest(None);
    f.keep_list_patched(
        "rt-ya-line1",
        &[("rt-ya-line1", &sha, size)],
        60,
        &["rt-ya-line1"],
    );
    let kept = ya_line(&["runtime", "update"]);
    assert_eq!(kept.status, 0, "{}", kept.stdout);
    assert_eq!(installed(), b"second build");
    assert_eq!(get(&f.status(), "runtime.state"), "ready");

    // A Runtime the list says is patched, which this build has no overlay for, is not installed.
    let (other_sha, other_size) = f.publish(
        "other-ya-line1",
        &good_items("other-ya-line1", payload.clone()),
        None,
    );
    manifest(None);
    f.keep_list_patched(
        "other-ya-line1",
        &[
            ("rt-ya-line1", &sha, size),
            ("other-ya-line1", &other_sha, other_size),
        ],
        120,
        &["rt-ya-line1", "other-ya-line1"],
    );
    let refused = ya_line(&["runtime", "update"]);
    assert_eq!(
        refused.error_codes(),
        ["runtime/overlay-missing"],
        "{}",
        refused.stdout
    );
    assert!(!f.runtimes().join("other-ya-line1").exists());
    f.bench.stop().unwrap();
}

/// Doctor's `environment/step` finding for the step `id`: its result and its text.
fn step_finding(run: &Run, id: &str) -> (String, String) {
    let finding = run
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/step" && get(r, "step") == id)
        .unwrap_or_else(|| panic!("no environment/step for {id}:\n{}", run.stdout));
    (
        get(finding, "result").to_owned(),
        get(finding, "finding").to_owned(),
    )
}

/// A Runtime installed with another overlay than this build's, as a build of ya-line from before a
/// release froze the Runtime installed it: the start's Provisioning installs it again, from the
/// archive, with this build's overlay, and until then nothing is claimed of its fixes, and Doctor's
/// Runtime step says why it is needed. A start had taken it as installed because it answered, and
/// so ran on the earlier files while it reported the fixes of this build's.
#[test]
fn provisioning_installs_again_a_runtime_installed_with_another_overlay() {
    let f = Fixture::new();
    let (sha, size) = f.publish(
        "rt-ya-line1",
        &good_items("rt-ya-line1", noise(30_000)),
        None,
    );
    let overlay = f.bench.dir().join("overlay");
    let file = overlay.join("rt-ya-line1/share/data.bin");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    // The build's manifest names the overlay of `content`.
    let manifest = |content: &[u8]| {
        fs::write(&file, content).unwrap();
        fs::write(
            &f.manifest,
            format!(
                "schema = 1\nrecommended = \"rt-ya-line1\"\n\n[[runtime]]\nid = \"rt-ya-line1\"\n\
                 wine = \"9.99-test\"\nurl = \"https://{HOST}/rt/rt-ya-line1.tar.xz\"\n\
                 sha256 = \"{sha}\"\nsize = {size}\nroot = \"rt-ya-line1\"\n\
                 capabilities = [\"calls\"]\n\
                 overlay_source = \"https://{HOST}/src/wine-9.99.tar.xz\"\n\
                 overlay_source_sha256 = \"{}\"\n\n[[runtime.overlay]]\npath = \"share/data.bin\"\n\
                 sha256 = \"{}\"\nsize = {}\n",
                "0".repeat(64),
                sha256_of(&file),
                content.len()
            ),
        )
        .unwrap();
    };
    let ya_line = |args: &[&str]| {
        let run = Run::from(
            f.command(args)
                .env("YA_LINE_RUNTIME_OVERLAY", &overlay)
                .output()
                .unwrap(),
        );
        run.assert_exit_matches_errors();
        run
    };
    let installed = || fs::read(f.runtimes().join("rt-ya-line1/share/data.bin")).unwrap();
    let capabilities = || get(&f.status(), "runtime.capabilities").to_owned();

    manifest(b"first build");
    let first = ya_line(&["runtime", "update"]);
    assert_eq!(first.status, 0, "{}", first.stdout);
    assert_eq!(capabilities(), "calls");
    let (result, text) = step_finding(&ya_line(&["doctor"]), "runtime");
    assert_eq!(result, "passed", "{text}");

    // A later build carries another overlay for the same identifier.
    manifest(b"second build");
    assert_eq!(capabilities(), "unknown");
    let doctor = ya_line(&["doctor"]);
    let (result, text) = step_finding(&doctor, "runtime");
    assert_eq!(
        (result.as_str(), text.as_str()),
        (
            "failed",
            "rt-ya-line1 was installed with other files than this ya-line names for it"
        )
    );
    let fixes = doctor
        .of_kind("check")
        .into_iter()
        .find(|r| get(r, "code") == "environment/runtime-fixes")
        .expect("the runtime-fixes finding");
    assert_eq!(get(fixes, "capabilities"), "unknown", "{}", doctor.stdout);
    assert_eq!(installed(), b"first build");

    // The Runtime's step installs it again, first, with the archive's files and this build's
    // overlay. What comes after needs a Wine that makes a Prefix, which the archive's does not.
    let provision = ya_line(&["provision"]);
    let runtime_step: Vec<&str> = provision
        .of_kind("step")
        .into_iter()
        .filter(|r| get(r, "id") == "runtime")
        .map(|r| get(r, "state"))
        .collect();
    assert_eq!(
        runtime_step,
        ["needed", "applying", "applied"],
        "{}",
        provision.stdout
    );
    assert_eq!(installed(), b"second build");
    assert_eq!(
        ya_line::runtime::seal::verify(&f.runtimes().join("rt-ya-line1")),
        ya_line::runtime::seal::Verdict::Same
    );
    assert_eq!(capabilities(), "calls");
    let (result, text) = step_finding(&ya_line(&["doctor"]), "runtime");
    assert_eq!(result, "passed", "{text}");
    f.bench.stop().unwrap();
}
