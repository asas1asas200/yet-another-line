//! Where the AppImage's build fetches from, read from what it is made of (spec, Packaging: the
//! build fetches nothing of LINE's). The build fetches in one step and builds in another that has
//! no network at all, so what it fetches is what these name: the crates of `Cargo.lock` and the
//! packages of `launcher/package-lock.json`, from their registries; the archive of the Runtime the
//! manifest recommends, which the full AppImage carries, and the Wine source each overlay of
//! ya-line's is built from (ADR 0009); the addresses the build container's Dockerfile, the
//! overlay's and the scripts that make them download from; the images those scripts pull and those
//! Dockerfiles build on; and what the tools they run fetch without naming it, Ubuntu's archive for
//! `apt-get` and Rust's downloads for rustup. Files that would send Cargo or npm elsewhere are read
//! as well when the checkout has them.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

/// The files that name what the build fetches, relative to the checkout.
pub const SOURCES: [&str; 7] = [
    "Cargo.lock",
    "launcher/package-lock.json",
    crate::runtime::MANIFEST,
    "container/Dockerfile",
    "scripts/build-container",
    "packaging/runtime/overlay.Dockerfile",
    "scripts/build-runtime-overlay",
];

/// Files that would make Cargo or npm fetch from another place, such as another registry, read
/// when the checkout has them.
pub const REDIRECTS: [&str; 4] = [
    ".cargo/config.toml",
    ".cargo/config",
    ".npmrc",
    "launcher/.npmrc",
];

/// The places the build may fetch from, each the start of every address fetched there: Ubuntu's
/// archive, its snapshots, which the overlay's container installs from, and its image, Rust's and
/// Node.js's downloads, the repositories of the AppImage tools, the releases of the Runtime builds
/// ya-line pins (ADR 0005), Wine's source releases, which ya-line's overlay is built from (ADR
/// 0009), and the crate and npm registries.
pub const ALLOWED: &[&str] = &[
    "http://archive.ubuntu.com/ubuntu",
    "http://security.ubuntu.com/ubuntu",
    "https://snapshot.ubuntu.com/ubuntu",
    "docker.io/library/ubuntu",
    "https://sh.rustup.rs",
    "https://static.rust-lang.org",
    "https://nodejs.org/dist",
    "https://github.com/linuxdeploy/linuxdeploy",
    "https://raw.githubusercontent.com/tauri-apps/linuxdeploy-plugin-gtk",
    "https://github.com/AppImage/appimagetool",
    "https://github.com/AppImage/type2-runtime",
    "https://github.com/Kron4ek/Wine-Builds/releases/download",
    "https://dl.winehq.org/wine/source",
    "https://index.crates.io",
    "https://static.crates.io",
    "https://registry.npmjs.org",
];

/// LINE's domains: a host that is one of these, or below one, is LINE's.
pub const LINE_DOMAINS: &[&str] = &[
    "line.me",
    "line-apps.com",
    "line-scdn.net",
    "linecorp.com",
    "naver.jp",
];

/// The crates.io registry, as `Cargo.lock` names it.
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Whether `host` is LINE's.
pub fn is_lines(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    LINE_DOMAINS
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// What the check says of a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    NotAllowed,
    Lines,
}

/// What the build fetches from one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub verdict: Verdict,
    /// How many things, by the file that names them.
    pub counts: BTreeMap<&'static str, usize>,
}

/// Every place the build fetches from, with what it fetches there: an allowed place by its name
/// in [`ALLOWED`], any other by its address as far as a repository's name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Inputs {
    pub places: BTreeMap<String, Fetched>,
}

/// Whether `address` is at `place`: the same, or further down it.
fn at(address: &str, place: &str) -> bool {
    address
        .strip_prefix(place)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', ':', '?', '#']))
}

/// `address` as far as its second path segment, without a query: for a repository,
/// `https://github.com/owner/repository`.
fn shortened(address: &str) -> &str {
    let Some((scheme, rest)) = address.split_once("://") else {
        return address;
    };
    let path = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    let mut end = scheme.len() + 3;
    for (i, part) in path.split('/').take(3).enumerate() {
        if part.is_empty() {
            break;
        }
        end += part.len() + usize::from(i > 0);
    }
    &address[..end]
}

impl Inputs {
    fn add(&mut self, address: &str, source: &'static str) {
        // A version control system's or a registry's protocol before the address does not
        // change where it fetches from.
        let address = address
            .strip_prefix("git+")
            .or_else(|| address.strip_prefix("sparse+"))
            .or_else(|| address.strip_prefix("registry+"))
            .unwrap_or(address);
        let (place, verdict) = if host_of(address).is_some_and(is_lines) {
            (shortened(address), Verdict::Lines)
        } else if let Some(place) = ALLOWED.iter().find(|place| at(address, place)) {
            (*place, Verdict::Allowed)
        } else {
            (shortened(address), Verdict::NotAllowed)
        };
        *self
            .places
            .entry(place.to_owned())
            .or_insert(Fetched {
                verdict,
                counts: BTreeMap::new(),
            })
            .counts
            .entry(source)
            .or_default() += 1;
    }

    /// The places that are not allowed, LINE's among them.
    pub fn refused(&self) -> Vec<&str> {
        self.places
            .iter()
            .filter(|(_, fetched)| fetched.verdict != Verdict::Allowed)
            .map(|(place, _)| place.as_str())
            .collect()
    }
}

impl fmt::Display for Inputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (place, fetched) in &self.places {
            let what: Vec<String> = fetched
                .counts
                .iter()
                .map(|(source, n)| format!("{n} from {source}"))
                .collect();
            let verdict = match fetched.verdict {
                Verdict::Allowed => "allowed",
                Verdict::NotAllowed => "not allowed",
                Verdict::Lines => "LINE's: refused",
            };
            writeln!(f, "{place}: {} ({verdict})", what.join(", "))?;
        }
        Ok(())
    }
}

/// The host of `url`, such as `github.com` for `https://github.com/a/b`; `None` when it has no
/// scheme and host.
fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    (!host.is_empty()).then_some(host)
}

/// Every `http://` or `https://` address in `text`, as far as it goes without a space, a quote
/// or a variable.
fn addresses(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("http") {
        let candidate = &rest[at..];
        if candidate.starts_with("https://") || candidate.starts_with("http://") {
            let end = candidate
                .find(|c: char| c.is_whitespace() || "\"'$`)}\\".contains(c))
                .unwrap_or(candidate.len());
            found.push(&candidate[..end]);
            rest = &candidate[end..];
        } else {
            rest = &candidate[4..];
        }
    }
    found
}

/// An image's name as Docker Hub places it: `docker.io/library/NAME:TAG` for Docker's official
/// images, `docker.io/OWNER/NAME:TAG` for others.
fn on_docker_hub(image: &str) -> String {
    if image.contains('/') {
        format!("docker.io/{image}")
    } else {
        format!("docker.io/library/{image}")
    }
}

/// The images `docker pull` lines in `text` pull.
fn pulled_images(text: &str) -> Vec<String> {
    text.split("docker pull ")
        .skip(1)
        .filter_map(|rest| rest.split_whitespace().next())
        .map(|image| on_docker_hub(image.trim_end_matches([';', ')'])))
        .collect()
}

/// The images the `FROM` lines of a Dockerfile `text` build on, which `docker build` pulls; but
/// the build's own images, whose names start with `ya-line-`, which its scripts make and nothing
/// pulls.
fn base_images(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("FROM "))
        .filter_map(|rest| rest.split_whitespace().find(|word| !word.starts_with("--")))
        .filter(|image| !image.starts_with("ya-line-"))
        .map(on_docker_hub)
        .collect()
}

/// The crates of `Cargo.lock`: those from crates.io count for its index and download places, and
/// any other source by its own address.
fn cargo_lock(text: &str, inputs: &mut Inputs) {
    const SOURCE: &str = "Cargo.lock";
    for line in text.lines() {
        let Some(source) = line
            .strip_prefix("source = \"")
            .and_then(|s| s.strip_suffix('"'))
        else {
            continue;
        };
        if source == CRATES_IO {
            inputs.add("https://index.crates.io", SOURCE);
            inputs.add("https://static.crates.io", SOURCE);
        } else {
            inputs.add(source, SOURCE);
        }
    }
}

/// The packages of `package-lock.json`, by each one's `resolved` address.
fn package_lock(text: &str, inputs: &mut Inputs) {
    const SOURCE: &str = "launcher/package-lock.json";
    for line in text.lines() {
        let Some(value) = line.trim().strip_prefix("\"resolved\": \"") else {
            continue;
        };
        inputs.add(value.split('"').next().unwrap_or_default(), SOURCE);
    }
}

/// The addresses, pulled images and tools' own downloads a script or Dockerfile names.
fn script(text: &str, source: &'static str, inputs: &mut Inputs) {
    for url in addresses(text) {
        inputs.add(url, source);
    }
    for image in pulled_images(text).into_iter().chain(base_images(text)) {
        inputs.add(&image, source);
    }
    // What the tools fetch without the file naming it: apt-get from the archive and its
    // security updates the Ubuntu image's sources name, unless the file names a snapshot of the
    // archive for it, and rustup its toolchains.
    if text.contains("apt-get install") && !text.contains("snapshot.ubuntu.com") {
        inputs.add("http://archive.ubuntu.com/ubuntu", source);
        inputs.add("http://security.ubuntu.com/ubuntu", source);
    }
    if text.contains("sh.rustup.rs") {
        inputs.add("https://static.rust-lang.org", source);
    }
}

/// What the build fetches, from the files of the checkout at `checkout`.
pub fn read(checkout: &Path) -> io::Result<Inputs> {
    let mut inputs = Inputs::default();
    for source in SOURCES {
        let text = fs::read_to_string(checkout.join(source))?;
        match source {
            "Cargo.lock" => cargo_lock(&text, &mut inputs),
            "launcher/package-lock.json" => package_lock(&text, &mut inputs),
            crate::runtime::MANIFEST => {
                let (_, pins) = crate::runtime::runtimes(&text)
                    .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))?;
                let pin = crate::runtime::recommended(&text)
                    .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))?;
                inputs.add(&pin.url, crate::runtime::MANIFEST);
                for overlay in pins.iter().filter_map(|pin| pin.overlay.as_ref()) {
                    inputs.add(&overlay.source, crate::runtime::MANIFEST);
                }
            }
            _ => script(&text, source, &mut inputs),
        }
    }
    for source in REDIRECTS {
        match fs::read_to_string(checkout.join(source)) {
            Ok(text) => {
                for url in addresses(&text) {
                    inputs.add(url, source);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(inputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_read_from_addresses() {
        assert_eq!(host_of("https://github.com/a/b"), Some("github.com"));
        assert_eq!(
            host_of("git+https://user@host.example:8080/x"),
            Some("host.example")
        );
        assert_eq!(
            host_of("http://archive.ubuntu.com"),
            Some("archive.ubuntu.com")
        );
        assert_eq!(host_of("no scheme"), None);
        assert_eq!(
            addresses("curl \"https://a.example/x/$V/y\" and http://b.example}"),
            ["https://a.example/x/", "http://b.example"]
        );
    }

    #[test]
    fn lines_domains_and_their_hosts_are_lines() {
        assert!(is_lines("line.me"));
        assert!(is_lines("desktop.line-scdn.net"));
        assert!(is_lines("LINE.ME"));
        assert!(!is_lines("online.me"));
        assert!(!is_lines("pipeline.example"));
    }

    #[test]
    fn no_allowed_place_is_lines() {
        for place in ALLOWED {
            assert!(host_of(place).is_none_or(|host| !is_lines(host)), "{place}");
        }
    }

    #[test]
    fn an_address_is_at_a_place_or_further_down_it() {
        assert!(at("https://nodejs.org/dist/v", "https://nodejs.org/dist"));
        assert!(at(
            "docker.io/library/ubuntu:22.04",
            "docker.io/library/ubuntu"
        ));
        assert!(at("https://index.crates.io", "https://index.crates.io"));
        assert!(!at("https://nodejs.org/distfoo", "https://nodejs.org/dist"));
        assert!(!at(
            "https://github.com/linuxdeploy/linuxdeploy-mirror/x",
            "https://github.com/linuxdeploy/linuxdeploy"
        ));
        assert_eq!(
            shortened("https://github.com/someone/mirror/releases/download/v1/x.exe"),
            "https://github.com/someone/mirror"
        );
        assert_eq!(
            shortened("https://git.example/x?rev=1#abc"),
            "https://git.example/x"
        );
        assert_eq!(
            shortened("http://archive.ubuntu.com"),
            "http://archive.ubuntu.com"
        );
        assert_eq!(
            pulled_images("docker pull ubuntu:22.04; then docker pull someone/image"),
            ["docker.io/library/ubuntu:22.04", "docker.io/someone/image"]
        );
    }

    fn checkout(cargo: &str, npm: &str, docker: &str) -> crate::TempDir {
        let dir = crate::TempDir::new();
        for (path, text) in [
            ("Cargo.lock", cargo),
            ("launcher/package-lock.json", npm),
            (crate::runtime::MANIFEST, MANIFEST),
            ("container/Dockerfile", docker),
            (
                "scripts/build-container",
                "MIRROR=${UBUNTU_MIRROR:-http://archive.ubuntu.com/ubuntu}",
            ),
            ("packaging/runtime/overlay.Dockerfile", "# no image yet\n"),
            (
                "scripts/build-runtime-overlay",
                "docker build -f overlay.Dockerfile .\n",
            ),
        ] {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    const CARGO: &str = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\
        source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    const NPM: &str = "{\n  \"packages\": {\n    \"node_modules/vue\": {\n      \
        \"resolved\": \"https://registry.npmjs.org/vue/-/vue-3.5.0.tgz\",\n    }\n  }\n}\n";
    const DOCKER: &str = "RUN curl -fsSL https://nodejs.org/dist/v1/node.tar.xz\n";
    const MANIFEST: &str = "schema = 1\nrecommended = \"r\"\n[[runtime]]\nid = \"r\"\n\
        wine = \"1\"\nurl = \"https://github.com/Kron4ek/Wine-Builds/releases/download/1/r.tar.xz\"\n\
        sha256 = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\nsize = 1\n";

    #[test]
    fn what_is_fetched_is_counted_by_place() {
        let docker = format!("{DOCKER}RUN apt-get install -y curl\n");
        let dir = checkout(CARGO, NPM, &docker);
        let inputs = read(dir.path()).unwrap();
        let places: Vec<&str> = inputs.places.keys().map(String::as_str).collect();
        assert_eq!(
            places,
            [
                "http://archive.ubuntu.com/ubuntu",
                "http://security.ubuntu.com/ubuntu",
                "https://github.com/Kron4ek/Wine-Builds/releases/download",
                "https://index.crates.io",
                "https://nodejs.org/dist",
                "https://registry.npmjs.org",
                "https://static.crates.io"
            ]
        );
        assert_eq!(inputs.refused(), Vec::<&str>::new());
        let report = inputs.to_string();
        assert!(
            report.contains(&format!(
                "https://github.com/Kron4ek/Wine-Builds/releases/download: 1 from {} (allowed)",
                crate::runtime::MANIFEST
            )),
            "{report}"
        );
        assert!(
            report.contains(
                "https://registry.npmjs.org: 1 from launcher/package-lock.json (allowed)"
            ),
            "{report}"
        );
        assert!(
            report.contains(
                "http://archive.ubuntu.com/ubuntu: 1 from container/Dockerfile, \
                 1 from scripts/build-container (allowed)"
            ),
            "{report}"
        );
    }

    #[test]
    fn another_repository_on_an_allowed_host_is_refused() {
        let docker = format!(
            "{DOCKER}RUN curl -o setup.exe https://github.com/someone/mirror/releases/download/v1/setup.exe\n"
        );
        let git = format!("{CARGO}source = \"git+https://github.com/someone/crate?rev=1#abc\"\n");
        let dir = checkout(&git, NPM, &docker);
        let inputs = read(dir.path()).unwrap();
        assert_eq!(
            inputs.refused(),
            [
                "https://github.com/someone/crate",
                "https://github.com/someone/mirror"
            ]
        );
    }

    #[test]
    fn a_file_that_sends_npm_elsewhere_is_read() {
        let dir = checkout(CARGO, NPM, DOCKER);
        fs::write(
            dir.path().join("launcher/.npmrc"),
            "registry=https://npm.mirror.example/\n",
        )
        .unwrap();
        let inputs = read(dir.path()).unwrap();
        assert_eq!(inputs.refused(), ["https://npm.mirror.example"]);
        assert!(
            inputs
                .to_string()
                .contains("1 from launcher/.npmrc (not allowed)")
        );
    }

    #[test]
    fn a_host_not_allowed_or_lines_is_refused_wherever_it_is_named() {
        let git = format!("{CARGO}source = \"git+https://git.example/x?rev=1#abc\"\n");
        let npm = NPM.replace("registry.npmjs.org", "npm.example");
        let docker = format!("{DOCKER}RUN curl -o setup.exe https://desktop.line-scdn.net/x\n");
        let dir = checkout(&git, &npm, &docker);
        let inputs = read(dir.path()).unwrap();
        assert_eq!(
            inputs.refused(),
            [
                "https://desktop.line-scdn.net/x",
                "https://git.example/x",
                "https://npm.example/vue/-"
            ]
        );
        assert!(inputs.to_string().contains(
            "https://desktop.line-scdn.net/x: 1 from container/Dockerfile (LINE's: refused)"
        ));
    }

    /// The overlay's container is built on the image its Dockerfile names and installs from
    /// Ubuntu's archive, and its source comes from Wine's releases; the build's own images are not
    /// fetched, and another base image is refused.
    #[test]
    fn the_overlays_image_and_source_are_counted() {
        let dir = checkout(CARGO, NPM, DOCKER);
        let sha = "a".repeat(64);
        fs::write(
            dir.path().join(crate::runtime::MANIFEST),
            format!(
                "{MANIFEST}overlay_source = \"https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz\"\n\
                 overlay_source_sha256 = \"{sha}\"\n\n[[runtime.overlay]]\npath = \"lib/x.so\"\n\
                 sha256 = \"{sha}\"\nsize = 1\n"
            ),
        )
        .unwrap();
        fs::write(
            dir.path().join("packaging/runtime/overlay.Dockerfile"),
            "FROM ubuntu:22.04@sha256:0123\n\
             RUN echo deb https://snapshot.ubuntu.com/ubuntu/20261215T000000Z jammy main \
             >/etc/apt/sources.list && apt-get install -y gcc\n",
        )
        .unwrap();
        let inputs = read(dir.path()).unwrap();
        assert_eq!(inputs.refused(), Vec::<&str>::new(), "{inputs}");
        for place in [
            "docker.io/library/ubuntu",
            "https://dl.winehq.org/wine/source",
            "https://snapshot.ubuntu.com/ubuntu",
        ] {
            assert!(inputs.places.contains_key(place), "{place}: {inputs}");
        }
        // apt-get installs from the snapshot that file names, not from the archive.
        let archive = &inputs.places["http://archive.ubuntu.com/ubuntu"];
        assert!(
            !archive
                .counts
                .contains_key("packaging/runtime/overlay.Dockerfile"),
            "{inputs}"
        );
        assert_eq!(
            base_images("FROM ya-line-base:22.04\nFROM --platform=linux/amd64 someone/image:1\n"),
            ["docker.io/someone/image:1"]
        );
        fs::write(
            dir.path().join("packaging/runtime/overlay.Dockerfile"),
            "FROM someone/toolchain:1\n",
        )
        .unwrap();
        assert_eq!(
            read(dir.path()).unwrap().refused(),
            ["docker.io/someone/toolchain:1"]
        );
    }

    /// The checkout's own build: what it fetches is allowed, and none of it is LINE's.
    #[test]
    fn this_checkout_fetches_only_from_allowed_hosts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let inputs = read(&root).unwrap();
        assert_eq!(inputs.refused(), Vec::<&str>::new(), "{inputs}");
        assert!(
            inputs.places.contains_key("https://static.crates.io"),
            "{inputs}"
        );
        assert!(
            inputs.places.contains_key("https://registry.npmjs.org"),
            "{inputs}"
        );
        assert!(
            inputs
                .places
                .contains_key("https://github.com/linuxdeploy/linuxdeploy"),
            "{inputs}"
        );
        assert!(
            inputs
                .places
                .contains_key("https://dl.winehq.org/wine/source"),
            "{inputs}"
        );
    }
}
