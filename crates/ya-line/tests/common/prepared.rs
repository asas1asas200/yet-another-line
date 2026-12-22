//! The prepared Environment (`docs/checks.md`): an Environment that `ya-line provision` installed
//! once, in a Bench of its own, kept stopped as a template and copied whole into a test's ya-line
//! data folder before ya-line runs there, so that a test that needs the Stand-in installed does not
//! install it from nothing. ya-line gets no second way into its Provisioning: the copy is made
//! ready for its own Bench by `ya-line provision`, as any Environment moved to another place is,
//! and a test (`tests/prepared.rs`) holds it equal to one installed there.
//!
//! The template is the Environment as Provisioning left it, but for what names the Bench it was
//! made in and is made again anyway, its caches, and for its stamp: without one, the copy's
//! Provisioning is its first, which decides what only a first one decides (the font downloads,
//! by the Host's fonts) and stamps the Environment fresh, as an Environment installed in that
//! Bench is.
//!
//! Wine's own programs, libraries and language tables, which are nearly all of the Prefix's 630 MB,
//! are not copied: a copy's are links to the template's files, which are read-only, as only an
//! update of the Prefix writes them and one that wrote through a link would change the template and
//! every other copy. A test that has its Prefix updated, as a Repair or another Runtime does, asks
//! for files of its own ([`Files`]). No link leads from the store into another file system or
//! mount, as the check container's `/tmp` with the Benches is. There the copies are links to one
//! copy of those files, in the folder beside the Benches that `YA_LINE_TEST_SHARED` names, which
//! `scripts/check` gives the tests; without one, each copy has its own.
//!
//! Templates live in a store, `YA_LINE_TEST_ENVIRONMENTS` or `test-environments` in the target
//! directory: one for each binary under test and Bench kind, replaced when its key changes. The
//! key is how the template is laid out and what it depends on that a copy's Provisioning would not
//! put right: the binary and the Stand-in's installer, by their SHA-256, the Runtime its Prefix was
//! made with, the Host's fonts and the Bench kind. Copies take the store's lock shared, so that they
//! run side by side; making a template takes it alone, and a template is used only once it is whole.
//! `YA_LINE_TEST_FRESH`, set and not empty, has every prepared Fixture install from nothing.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use bench::{Bench, Kind};
use sha2::{Digest, Sha256};
use ya_line::runtime::manifest::{BUILT_IN, Manifest};

use super::fixture::{Fixture, get};
use super::stand_in::{built, target_dir};

/// The variable that names the store of templates.
pub const STORE_VAR: &str = "YA_LINE_TEST_ENVIRONMENTS";
/// The variable that, set and not empty, has every prepared Fixture install from nothing.
pub const FRESH_VAR: &str = "YA_LINE_TEST_FRESH";
/// The variable that names the folder, on the Benches' file system, for one copy of what the copies
/// of a template share, where no link leads to them from the store.
pub const SHARED_VAR: &str = "YA_LINE_TEST_SHARED";

/// What a template does not carry, in each Environment's directory: the caches, which name the
/// Bench the template was made in and which fontconfig and Wine make again (`fontconfig-cache`,
/// the font configuration's, and `cache`, Wine's processes' `XDG_CACHE_HOME`), and the stamp.
const LEFT_OUT: [&str; 3] = ["fontconfig-cache", ya_line::childenv::CACHE, "stamp.toml"];

/// Whether prepared Fixtures install from nothing.
pub fn fresh_forced() -> bool {
    std::env::var_os(FRESH_VAR).is_some_and(|v| !v.is_empty())
}

/// The store of templates.
pub fn store() -> PathBuf {
    std::env::var_os(STORE_VAR)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| target_dir().join("test-environments"))
}

/// Whose Wine's own files in a copy's Prefix are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Files {
    /// The template's, linked and read-only.
    Shared,
    /// The copy's own, which Wine can write as it updates the Prefix.
    Own,
}

/// Where in a Prefix Wine puts its own files.
const WINDOWS: &str = "drive_c/windows";

/// What [`restore`] did.
pub struct Restored {
    /// Whether this call made the template.
    pub made: bool,
    /// The template copied: its `environments`, in `shared` the files its copies share, laid out as
    /// `environments` is, its `key`, in `bench` the directory of the Bench it was made in, and in
    /// `made` the test that made it and how many seconds that took.
    pub template: PathBuf,
}

impl Restored {
    /// Whether this call made the template or found it, for a test's own words.
    pub fn told(&self) -> &'static str {
        if self.made { "made" } else { "found" }
    }

    /// The directory of the Bench the template was made in.
    pub fn made_in(&self) -> PathBuf {
        PathBuf::from(
            fs::read_to_string(self.template.join("bench")).expect("the template's Bench"),
        )
    }
}

/// Copies the template for the binary under test and `bench`'s kind from `store` into the data
/// folder `data` (`<root>/data`, or the desktop's own), as its `environments`, which must not be
/// there, with Wine's files as `files` says; the template is made first when the store holds none
/// with the key that `bench` gives. `bench` sees the known fonts alone from then on, as the Bench
/// the template is made in does: one that saw another of the machine's would have a key of its own,
/// and make the template again, in place of the one the tests beside it use.
pub fn restore(store: &Path, bench: &Bench, data: &Path, files: Files) -> Restored {
    super::fixture::known_fonts_alone(bench);
    let kind = bench.kind();
    let slot = store.join(format!("{}-{}", binary_slot(), kind.name()));
    fs::create_dir_all(&slot).expect("the store");
    let key = key(bench);
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(slot.join("lock"))
        .expect("the store's lock");
    let current = slot.join("current");
    let mut made = false;
    loop {
        lock.lock_shared().expect("the store's lock, shared");
        if fs::read_to_string(current.join("key")).ok().as_deref() == Some(key.as_str()) {
            fs::create_dir_all(data).expect("the data folder");
            let environments = data.join("environments");
            copy(&current.join("environments"), &environments);
            lay_out(&current.join("shared"), &environments, files);
            lock.unlock().expect("the store's lock let go");
            return Restored {
                made,
                template: current,
            };
        }
        lock.unlock().expect("the store's lock let go");
        lock.lock().expect("the store's lock, alone");
        // Another may have made it meanwhile.
        if fs::read_to_string(current.join("key")).ok().as_deref() != Some(key.as_str()) {
            make(&slot, kind, &key);
            made = true;
        }
        lock.unlock().expect("the store's lock let go");
    }
}

/// Puts a copy of the prepared Environment's Prefix at `prefix`, which must not be there, for what
/// runs Wine in a Prefix without ya-line: the Stand-in installed, and what Provisioning set in it.
pub fn prefix_alone(bench: &Bench, prefix: &Path) {
    let data = prefix.with_extension("prepared");
    restore(&store(), bench, &data, Files::Shared);
    fs::rename(data.join("environments/default/prefix"), prefix).expect("the Prefix");
    fs::remove_dir_all(&data).expect("the rest of the Environment goes");
}

/// Makes the template of `slot` with `key`: a Stand-in installed by `ya-line provision` in a Bench
/// of `kind` of its own, its Environments taken once nothing runs in their Prefixes, and
/// published, under the store's lock held alone, only once whole. A template a run cut short left
/// half made is thrown away first.
fn make(slot: &Path, kind: Kind, key: &str) {
    let started = std::time::Instant::now();
    let draft = slot.join("draft");
    if fs::symlink_metadata(&draft).is_ok() {
        fs::remove_dir_all(&draft).expect("a template left half made is thrown away");
    }
    let maker = Fixture::new(kind);
    let run = maker.succeed(&["provision"]);
    assert_eq!(
        get(run.first("provision"), "stamp"),
        "fresh",
        "{}",
        run.stdout
    );
    assert!(
        ya_line::procs::of_prefix(&maker.prefix()).is_empty(),
        "programs of the template's Prefix still run"
    );
    fs::create_dir(&draft).expect("the template's draft");
    let environments = draft.join("environments");
    // Moved where the store is on the same file system: the Bench is thrown away.
    let installed = maker.root.join("data/environments");
    execute("mv", &["--"], &[&installed, &environments]);
    for environment in fs::read_dir(&environments).expect("the template's Environments") {
        let dir = environment.expect("an Environment").path();
        for name in LEFT_OUT {
            let path = dir.join(name);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => fs::remove_dir_all(&path),
                Ok(_) => fs::remove_file(&path),
                Err(_) => Ok(()),
            }
            .unwrap_or_else(|e| panic!("{} left out: {e}", path.display()));
        }
    }
    set_apart(&environments, &draft.join("shared"));
    fs::write(
        draft.join("bench"),
        maker.bench.dir().as_os_str().as_encoded_bytes(),
    )
    .expect("the template's Bench noted");
    maker.bench.stop().expect("the template's Bench stops");
    // Which test made it, and in how long, for a person reading the store after a run.
    fs::write(
        draft.join("made"),
        format!(
            "{} {:.1}\n",
            std::thread::current().name().unwrap_or("unnamed"),
            started.elapsed().as_secs_f64()
        ),
    )
    .expect("the template's making noted");
    let mut file = fs::File::create(draft.join("key")).expect("the template's key");
    file.write_all(key.as_bytes()).expect("the template's key");
    file.sync_all().expect("the template's key");
    drop(file);
    let current = slot.join("current");
    if fs::symlink_metadata(&current).is_ok() {
        fs::remove_dir_all(&current).expect("the template of another key goes");
    }
    fs::rename(&draft, &current).expect("the template is published");
}

/// The slot of the store that keeps the template of the binary under test: one each, by its path,
/// so that the static and the development build do not replace each other's.
fn binary_slot() -> String {
    let path = fs::canonicalize(super::ya_line_binary()).expect("the binary under test");
    format!(
        "ya-line-{}",
        &hex(&Sha256::digest(path.as_os_str().as_encoded_bytes()))[..12]
    )
}

/// How a template is laid out in its folder ([`Restored::template`]), counted up when that changes.
const LAYOUT: u32 = 3;

/// The key of the template that a Fixture on `bench` may use: how it is laid out, and what the
/// template depends on that a copy's Provisioning would not put right. The binary carries
/// Provisioning, the App profile and
/// the pinned Runtime; the installer, what it installs; the Runtime is the one of the store every
/// run shares, whose `wine.inf` a Prefix is brought up to (a Prefix of another would need
/// bringing up first); the Host's fonts decide the font downloads, which only a first
/// Provisioning makes; and the Bench kind, the display the Prefix was made on.
fn key(bench: &Bench) -> String {
    static FILES: OnceLock<String> = OnceLock::new();
    static FONTS: OnceLock<String> = OnceLock::new();
    let files = FILES.get_or_init(|| {
        format!(
            "ya-line {}\ninstaller {}\n",
            file_sha256(&super::ya_line_binary()),
            file_sha256(&built("stand-in-setup.exe"))
        )
    });
    let fonts = FONTS.get_or_init(|| host_fonts(bench));
    // The Fixture installed it in the store already (`runtimes_from_store`).
    let manifest = Manifest::parse(BUILT_IN).expect("the built-in manifest");
    let runtime = target_dir()
        .join("test-runtime/data/runtimes")
        .join(&manifest.recommended().id);
    let inf_time = fs::metadata(runtime.join("share/wine/wine.inf"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!(
        "layout {LAYOUT}\n{files}runtime {} {inf_time}\nfonts {fonts}\nkind {}\n",
        runtime.display(),
        bench.kind().name()
    )
}

/// The Host's fonts, as fontconfig lists them in `bench` with what ya-line's choice of downloads
/// reads of them, by the SHA-256 of the sorted list.
fn host_fonts(bench: &Bench) -> String {
    let output = bench
        .command("fc-list")
        .args([
            "--format",
            "%{file}\t%{family}\t%{lang}\t%{color}\t%{outline}\n",
        ])
        .output()
        .expect("fc-list runs");
    assert!(output.status.success(), "fc-list: {output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    hex(&Sha256::digest(lines.join("\n").as_bytes()))
}

fn file_sha256(path: &Path) -> String {
    let mut file = fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Copies `from` to `to`, which must not be there, whole: links stay links, and nothing is a hard
/// link to `from`, as Wine rewrites the registry's files in place. Copy-on-write where the file
/// system has it.
fn copy(from: &Path, to: &Path) {
    assert!(
        fs::symlink_metadata(to).is_err(),
        "{} is there already",
        to.display()
    );
    execute("cp", &["-a", "--reflink=auto", "--"], &[from, to]);
}

/// Moves what the copies of the template's Environments share out of `environments` into `shared`,
/// to the same places there, and takes away the permission to write it.
fn set_apart(environments: &Path, shared: &Path) {
    let mut pending: Vec<PathBuf> = fs::read_dir(environments)
        .expect("the template's Environments")
        .flatten()
        .map(|environment| environment.path().join("prefix").join(WINDOWS))
        .collect();
    let mut moved = 0;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("a folder of Wine's").flatten() {
            let (path, kind) = (entry.path(), entry.file_type().expect("a type"));
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() && is_wines_own(&path) {
                let place = shared.join(path.strip_prefix(environments).expect("inside"));
                fs::create_dir_all(place.parent().expect("a folder")).expect("its folder");
                fs::rename(&path, &place).expect("a file set apart");
                let mut mode = fs::metadata(&place).expect("the file").permissions();
                mode.set_readonly(true);
                fs::set_permissions(&place, mode).expect("a file made read-only");
                moved += 1;
            }
        }
    }
    assert!(moved > 1000, "only {moved} files of Wine's in the Prefix");
}

/// Whether the file at `path`, in Wine's folder, is one that only Wine's update of the Prefix
/// writes: a program or a library, by its first bytes, or a language table.
fn is_wines_own(path: &Path) -> bool {
    let mut first = [0; 2];
    path.extension().is_some_and(|extension| extension == "nls")
        || fs::File::open(path)
            .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut first))
            .is_ok_and(|()| first == *b"MZ")
}

/// Puts what [`set_apart`] moved into `shared` at its places in `environments`: links to it, or to
/// the copy of it beside the Benches, or copies of its own.
fn lay_out(shared: &Path, environments: &Path, files: Files) {
    let linked = files == Files::Shared
        && (link(shared, environments)
            || beside_the_benches(shared).is_some_and(|near| link(&near, environments)));
    if !linked {
        let how = ["-a", "--reflink=auto", "--remove-destination", "--"];
        execute("cp", &how, &[&shared.join("."), environments]);
        execute("chmod", &["-R", "u+w", "--"], &[environments]);
    }
}

/// Links every file of `shared` at its place in `environments`, or says that no link leads there.
fn link(shared: &Path, environments: &Path) -> bool {
    Command::new("cp")
        .args(["-a", "--link", "--"])
        .args([&shared.join("."), environments])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("cp runs")
        .success()
}

/// The copy of `shared` in the folder [`SHARED_VAR`] names, if it names one: the first who asks
/// makes it, while the others wait.
fn beside_the_benches(shared: &Path) -> Option<PathBuf> {
    let folder = std::env::var_os(SHARED_VAR).filter(|v| !v.is_empty())?;
    let folder = PathBuf::from(folder);
    fs::create_dir_all(&folder).expect("the folder beside the Benches");
    // A template made again, in the place of the one before, is another folder.
    let of = fs::metadata(shared).expect("the template's files");
    let near = folder.join(format!("{}-{}-{}", of.ino(), of.mtime(), of.mtime_nsec()));
    let lock = fs::File::create(folder.join("lock")).expect("the folder's lock");
    lock.lock().expect("the folder's lock, alone");
    if !near.is_dir() {
        let draft = folder.join("draft");
        if draft.is_dir() {
            fs::remove_dir_all(&draft).expect("a copy left half made is thrown away");
        }
        copy(shared, &draft);
        fs::rename(&draft, &near).expect("the copy beside the Benches");
    }
    Some(near)
}

/// Runs `program` with `args` and `paths`, which must succeed.
fn execute(program: &str, args: &[&str], paths: &[&Path]) {
    let mut command = Command::new(program);
    command.args(args).args(paths);
    let status = command.status().expect("the program runs");
    assert!(status.success(), "{command:?}: {status}");
}
