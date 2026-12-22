//! The prepared Environment (`docs/checks.md`, `tests/common/prepared.rs`), which the tests that
//! need the Stand-in installed start from, against an Environment installed from nothing, in each
//! Bench kind the whole check uses, one pair each, and in an X11 Bench whose X server declares 192
//! DPI, where the scale tests start from it: the template is made at the X server's default DPI,
//! and the copy's Provisioning gives it the Bench's.
//!
//! - A copy of the template, made ready by `ya-line provision` in a Bench of the template's kind,
//!   is one installed there: its Provisioning installs nothing again, neither the Prefix nor the
//!   application; a further `ya-line provision` finds every step satisfied in both and keeps both
//!   stamps fresh; both Prefixes have the same DPI; `ya-line status` and `ya-line doctor` say the
//!   same of both, but for what is each Bench's own, the Environment's paths and the X display;
//!   both hold the same files, but those named after paths; and nothing of the copy's ya-line
//!   root, no file's bytes and no link's target, names the Bench the template was made in, which
//!   the template's font configuration names.
//! - Two first uses of an empty store at once make one template, and what copies share with it and
//!   with each other is read-only: one copy's registry damaged in place leaves the template and the
//!   next copy as installed. A copy whose Prefix is to be updated shares nothing.
//!
//! The template of each kind has a test of its own that does no more than make it, which
//! `scripts/check` runs before the tests on real Wine.
//!
//! Needs the built Stand-in and the pinned Runtime's archive.

use crate::common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::time::Instant;

use bench::{Kind, Options};
use common::Run;
use common::fixture::{Fixture, get};
use common::prepared::{self, Files};
use ya_line::records::Record;
use ya_line::registry::{Hive, Value};

/// Makes the template of `kind` that the other tests' Fixtures start from, if it is not there.
fn made(kind: Kind) {
    let f = Fixture::new(kind);
    let data = f.root.join("data");
    let restored = prepared::restore(&prepared::store(), &f.bench, &data, Files::Shared);
    eprintln!("the template {}", restored.told());
    f.bench.stop().expect("the Bench stops");
}

#[test]
#[ignore = "scripts/check runs it before the tests on real Wine, which make the template otherwise"]
fn the_template_of_an_x11_bench_is_made() {
    made(Kind::X11);
}

#[test]
#[ignore = "scripts/check runs it before the tests on real Wine, which make the template otherwise"]
fn the_template_of_a_sway_bench_is_made() {
    made(Kind::Sway);
}

#[test]
fn a_copy_made_ready_is_an_environment_installed_there_in_an_x11_bench() {
    same_as_installed(&Options::new(Kind::X11));
}

#[test]
fn a_copy_made_ready_is_an_environment_installed_there_in_a_sway_bench() {
    same_as_installed(&Options::new(Kind::Sway));
}

/// The template is made at the X server's default DPI; the scale step sets a copy's to the DPI of
/// the Bench it is made ready in, here twice that, as in `tests/scale.rs`.
#[test]
fn a_copy_made_ready_is_an_environment_installed_there_in_an_x11_bench_of_192_dpi() {
    same_as_installed(&Options::new(Kind::X11).dpi(192));
}

/// The steps of a Provisioning, as `id state`, each step's last state.
fn last_states(run: &Run) -> Vec<(String, String)> {
    let mut states: Vec<(String, String)> = Vec::new();
    for record in run.of_kind("step") {
        let (id, state) = (get(record, "id"), get(record, "state"));
        match states.iter_mut().find(|(known, _)| known == id) {
            Some(entry) => entry.1 = state.to_owned(),
            None => states.push((id.to_owned(), state.to_owned())),
        }
    }
    states
}

/// `ya-line provision`, which leaves a fresh stamp.
fn provisioned(f: &Fixture) -> Run {
    let run = f.succeed(&["provision"]);
    assert_eq!(
        get(run.first("provision"), "stamp"),
        "fresh",
        "{}",
        run.stdout
    );
    run
}

/// A further `ya-line provision` finds every step satisfied, and the stamp stays fresh.
fn ready(f: &Fixture) {
    let run = provisioned(f);
    let states = last_states(&run);
    assert!(!states.is_empty(), "{}", run.stdout);
    assert!(
        states.iter().all(|(_, state)| state == "satisfied"),
        "{}",
        run.stdout
    );
}

/// How many files under `dir` are other files' too, by hard links, all of which must be read-only:
/// nothing that Wine or ya-line writes is shared.
fn shared_files(dir: &Path) -> usize {
    let mut shared = 0;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).expect("a folder").filter_map(Result::ok) {
            let meta = entry.metadata().expect("what it is");
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() && meta.nlink() > 1 {
                let path = entry.path();
                assert!(meta.permissions().readonly(), "{}", path.display());
                shared += 1;
            }
        }
    }
    shared
}

/// The fields of `records`, with what is the Fixture's own in each value said as a name: its
/// ya-line root `<root>` and its Bench's directory `<bench>`, the Environment's own paths, and the
/// Bench's X display `<display>`, a word of its own.
fn own_paths_aside(f: &Fixture, records: &[&Record]) -> Vec<Vec<(String, String)>> {
    let root = f.root.to_string_lossy().into_owned();
    let bench = f.bench.dir().to_string_lossy().into_owned();
    let display = f.bench.display();
    let aside = |value: &str| -> String {
        value
            .replace(&root, "<root>")
            .replace(&bench, "<bench>")
            .split(' ')
            .map(|word| if word == display { "<display>" } else { word })
            .collect::<Vec<_>>()
            .join(" ")
    };
    records
        .iter()
        .map(|record| {
            std::iter::once(("@@".to_owned(), record.kind().to_owned()))
                .chain(
                    record
                        .fields()
                        .iter()
                        .map(|(key, value)| (key.clone(), aside(value))),
                )
                .collect()
        })
        .collect()
}

/// Every file, folder and link under `dir`, relative to it, with what it is, but those whose names
/// follow paths that differ from one Environment to another: the links to the fonts Wine is shown,
/// named after the font files' paths, and the caches, whose files are named after the folders they
/// hold.
fn files(dir: &Path) -> BTreeSet<String> {
    const NAMED_AFTER_PATHS: [&str; 3] = ["wine-fonts", "fontconfig-cache", "cache"];
    let mut found = BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).expect("a folder").filter_map(Result::ok) {
            let path = entry.path();
            let relative = path.strip_prefix(dir).expect("inside").to_owned();
            if at == dir
                && NAMED_AFTER_PATHS
                    .iter()
                    .any(|name| entry.file_name() == *name)
            {
                continue;
            }
            let kind = entry.file_type().expect("a type");
            let what = if kind.is_symlink() {
                "link"
            } else if kind.is_dir() {
                pending.push(path);
                "folder"
            } else {
                "file"
            };
            found.insert(format!("{what} {}", relative.display()));
        }
    }
    found
}

/// Every place at or under `path`, links not followed, whose bytes or whose link's target hold
/// `name`, as UTF-8 or as UTF-16, as Windows programs write text.
fn naming(path: &Path, name: &str) -> Vec<String> {
    let utf8 = name.as_bytes().to_vec();
    let utf16: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let holds = |bytes: &[u8]| contains(bytes, &utf8) || contains(bytes, &utf16);
    let mut found = Vec::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(at) = pending.pop() {
        let kind = fs::symlink_metadata(&at).expect("a place").file_type();
        if kind.is_symlink() {
            let target = fs::read_link(&at).expect("a link's target");
            if holds(target.as_os_str().as_encoded_bytes()) {
                found.push(format!("{} -> {}", at.display(), target.display()));
            }
        } else if kind.is_dir() {
            pending.extend(
                fs::read_dir(&at)
                    .expect("a folder")
                    .filter_map(Result::ok)
                    .map(|entry| entry.path()),
            );
        } else if kind.is_file() && fs::read(&at).is_ok_and(|bytes| holds(&bytes)) {
            found.push(at.display().to_string());
        }
    }
    found.sort();
    found
}

/// The DPI the Fixture's Prefix has, `LogPixels` in its user hive (`docs/scale.md`).
fn dpi(f: &Fixture) -> u32 {
    let hive = Hive::read(&f.prefix().join("user.reg")).expect("the user hive");
    match hive.value(r"Control Panel\Desktop", "LogPixels") {
        Some(Value::Number(dpi)) => *dpi,
        other => panic!("LogPixels is {other:?}"),
    }
}

/// Whether `bytes` hold `needle`.
fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    let mut from = 0;
    while let Some(at) = bytes[from..].iter().position(|b| *b == needle[0]) {
        if bytes[from + at..].starts_with(needle) {
            return true;
        }
        from += at + 1;
    }
    false
}

fn same_as_installed(options: &Options) {
    let kind = options.kind;
    let (installed, (copied, restored, copy_took, run, ready_took)) = std::thread::scope(|s| {
        let install = s.spawn(|| {
            let f = Fixture::with_options(options);
            provisioned(&f);
            f
        });
        let f = Fixture::with_options(options);
        let started = Instant::now();
        let data = f.root.join("data");
        let restored = prepared::restore(&prepared::store(), &f.bench, &data, Files::Shared);
        let copy_took = started.elapsed();
        let started = Instant::now();
        let run = provisioned(&f);
        let ready_took = started.elapsed();
        (
            install.join().expect("an Environment installed"),
            (f, restored, copy_took, run, ready_took),
        )
    });
    let states = last_states(&run);
    eprintln!(
        "{kind:?}, {:?} DPI: the template {}, copied in {copy_took:?}, made ready in \
         {ready_took:?}: {states:?}",
        options.dpi,
        restored.told()
    );
    // The copy saved the install: its Provisioning made no Prefix and ran no installer.
    for step in ["runtime", "prefix", "application"] {
        assert!(
            states.contains(&(step.to_owned(), "satisfied".to_owned())),
            "{step}: {}",
            run.stdout
        );
    }

    ready(&installed);
    ready(&copied);
    assert_eq!(dpi(&copied), dpi(&installed), "the DPI of each Prefix");

    let status = |f: &Fixture| own_paths_aside(f, &[&f.status()]);
    assert_eq!(status(&copied), status(&installed));
    let doctor = |f: &Fixture| {
        let run = f.ya_line(&["doctor"]);
        own_paths_aside(f, &run.of_kind("check"))
    };
    let (of_copy, of_install) = (doctor(&copied), doctor(&installed));
    let differ: Vec<_> = of_copy
        .iter()
        .zip(&of_install)
        .filter(|(a, b)| a != b)
        .collect();
    assert!(
        differ.is_empty() && of_copy.len() == of_install.len(),
        "Doctor says otherwise of the copy: {differ:#?}"
    );

    let environment = |f: &Fixture| f.root.join("data/environments/default");
    let (copy_files, install_files) = (
        files(&environment(&copied)),
        files(&environment(&installed)),
    );
    assert!(
        copy_files == install_files,
        "only in the copy: {:#?}\nonly in the one installed: {:#?}",
        copy_files.difference(&install_files).collect::<Vec<_>>(),
        install_files.difference(&copy_files).collect::<Vec<_>>()
    );

    let made_in = restored.made_in();
    let name = made_in
        .file_name()
        .expect("a Bench's directory")
        .to_string_lossy()
        .into_owned();
    let named = naming(&copied.root, &name);
    assert!(
        named.is_empty(),
        "the copy names the Bench the template was made in, {}: {named:#?}",
        made_in.display()
    );
    // The template names it, in the font configuration Provisioning wrote there: the search finds
    // what it looks for.
    let template = restored.template.join("environments/default");
    assert_eq!(
        naming(&template.join("fonts.conf"), &name),
        [template.join("fonts.conf").display().to_string()]
    );
    copied.bench.stop().expect("the Bench stops");
    installed.bench.stop().expect("the Bench stops");
}

/// A first use of `store`: a Fixture with a copy of its template, made ready.
fn first_use(store: &Path, barrier: &Barrier) -> (bool, PathBuf, Fixture) {
    let f = Fixture::new(Kind::X11);
    barrier.wait();
    let restored = prepared::restore(store, &f.bench, &f.root.join("data"), Files::Shared);
    provisioned(&f);
    (restored.made, restored.template, f)
}

#[test]
fn two_first_uses_at_once_make_one_template_and_copies_share_no_file_that_is_written() {
    // In the store of all, so that the whole check, which removes that, leaves nothing of a run cut
    // short.
    let all = prepared::store();
    fs::create_dir_all(&all).expect("the store");
    let store = tempfile::tempdir_in(all).expect("a store of its own");
    let barrier = Barrier::new(2);
    let (one, other) = std::thread::scope(|s| {
        let other = s.spawn(|| first_use(store.path(), &barrier));
        (
            first_use(store.path(), &barrier),
            other.join().expect("the other first use"),
        )
    });
    assert!(one.0 != other.0, "one of the two made the template");
    assert_eq!(one.1, other.1);
    let template = one.1;
    for f in [&one.2, &other.2] {
        let status = f.status();
        assert_eq!(get(&status, "installed"), "yes", "{}", status.to_line());
        assert_eq!(get(&status, "application.version"), "1.0.0");
    }

    // One copy's registry, damaged in place: a hard link would carry it to the template.
    let kept = template.join("environments/default/prefix/user.reg");
    let before = fs::read(&kept).expect("the template's registry");
    fs::write(one.2.prefix().join("user.reg"), "damaged").expect("the registry damaged");
    assert_eq!(fs::read(&kept).expect("the template's registry"), before);
    assert_ne!(
        fs::read(other.2.prefix().join("user.reg")).expect("the other copy's registry"),
        b"damaged"
    );
    let next = Fixture::new(Kind::X11);
    let data = next.root.join("data");
    let restored = prepared::restore(store.path(), &next.bench, &data, Files::Own);
    assert!(!restored.made, "the template was made again");
    provisioned(&next);
    // The copies that asked for no files of their own share Wine's programs and libraries, as
    // `scripts/check` always lets them; the one that did shares none.
    let linked = shared_files(&one.2.prefix());
    assert!(
        linked > 0 || std::env::var_os(prepared::SHARED_VAR).is_none(),
        "each copy has Wine's files of its own"
    );
    assert_eq!(linked, shared_files(&other.2.prefix()));
    assert_eq!(shared_files(&next.prefix()), 0);
    let library = "drive_c/windows/system32/kernel32.dll";
    let mode = |f: &Fixture| {
        let meta = fs::metadata(f.prefix().join(library));
        meta.expect("kernel32.dll").permissions().readonly()
    };
    assert_eq!((mode(&one.2), mode(&next)), (linked > 0, false));
    let status = next.status();
    assert_eq!(get(&status, "installed"), "yes", "{}", status.to_line());
    assert_eq!(get(&status, "application.version"), "1.0.0");
    for f in [one.2, other.2, next] {
        f.bench.stop().expect("the Bench stops");
    }
}
