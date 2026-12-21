//! The application's installer, downloaded from the address its App profile names.
//!
//! Nothing pins an installer's checksum: LINE's server always serves its current version. The
//! download is trusted by where it comes from instead: HTTPS, the address's own host, and a
//! redirect only to a host the profile lists (spec, Trust and privacy). A mirror
//! (`YA_LINE_DOWNLOAD_MIRROR`) serves every address of the chain, which is checked all the same,
//! but only a mirror on this machine: nothing checks what a mirror serves here, and ya-line runs
//! it.
//!
//! The download goes to `<name>.part-<pid>`, its own whatever else downloads at the same time, and
//! gets its name only when complete. An interrupted one starts again from the beginning: without
//! a checksum nothing could tell that the rest still belongs to the same file. A complete download
//! is kept, so a second Provisioning downloads nothing, and its SHA-256 is reported for the
//! record.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::codes;
use crate::http::{self, Redirects};
use crate::out::{Failure, Out};
use crate::profile::Installer;
use crate::progress::{self, Progress};
use crate::runtime::download::hex;

/// The most redirects one download follows.
const MAX_REDIRECTS: usize = 10;
/// The largest installer accepted; more is not an installer.
pub const MAX_SIZE: u64 = 1 << 30;

const CHUNK: usize = 64 * 1024;

/// A downloaded installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// The file.
    pub path: PathBuf,
    /// Its SHA-256, lowercase hexadecimal.
    pub sha256: String,
}

fn failed(reason: impl Into<String>) -> Failure {
    Failure::new(codes::APPLICATION_DOWNLOAD_FAILED, reason)
}

fn cache_failed(path: &Path, e: &std::io::Error) -> Failure {
    Failure::new(
        codes::DOWNLOAD_CACHE_FAILED,
        format!("{}: {e}", path.display()),
    )
}

/// The name the installer is kept under: the address's last segment, made safe.
fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let last = path
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && !s.starts_with('.'))
        .unwrap_or("installer.exe");
    last.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The installer in `dir`: the one kept from an earlier download, else downloaded now.
pub fn fetch(installer: &Installer, dir: &Path, out: &mut Out) -> Result<Fetched, Failure> {
    let kept = dir.join(file_name(&installer.url));
    if kept.is_file() {
        let sha256 = digest_of(&kept)?;
        return Ok(Fetched { path: kept, sha256 });
    }
    fetch_anew(installer, dir, out)
}

/// The installer downloaded into `dir` now, as the server serves it now, whatever is kept there
/// (Reinstall): the one kept stays until the new one is complete and takes its place.
pub fn fetch_anew(installer: &Installer, dir: &Path, out: &mut Out) -> Result<Fetched, Failure> {
    fs::create_dir_all(dir).map_err(|e| cache_failed(dir, &e))?;
    let name = file_name(&installer.url);
    let complete = dir.join(&name);
    let part = dir.join(format!("{name}.part-{}", std::process::id()));
    let result = download(installer, &part, out);
    let sha256 = match result {
        Ok(sha256) => sha256,
        Err(failure) => {
            let _ = fs::remove_file(&part);
            return Err(failure);
        }
    };
    fs::rename(&part, &complete).map_err(|e| cache_failed(&complete, &e))?;
    Ok(Fetched {
        path: complete,
        sha256,
    })
}

/// Removes the partial downloads interrupted runs left in `downloads`, where the installer of each
/// App profile has a folder: those whose process has ended.
pub(crate) fn remove_interrupted(downloads: &Path) {
    let entries = |dir: &Path| {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
    };
    for entry in entries(downloads).flat_map(|profile| entries(&profile.path())) {
        let file = entry.file_name().to_string_lossy().into_owned();
        let pid = file
            .rsplit_once(".part-")
            .and_then(|(_, pid)| pid.parse().ok());
        if pid.is_some_and(|pid| !crate::procs::alive(pid)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Forgets a kept installer, so the next Provisioning downloads it again.
pub fn forget(fetched: &Fetched) {
    let _ = fs::remove_file(&fetched.path);
}

/// Forgets the installer of `installer` kept in `dir`, so that the next Provisioning downloads it
/// again, as the server serves it now (Repair of an application that has updated itself).
pub fn forget_kept(installer: &Installer, dir: &Path) {
    let _ = fs::remove_file(dir.join(file_name(&installer.url)));
}

/// The mirror installers are fetched through: the one `YA_LINE_DOWNLOAD_MIRROR` names when it is on
/// this machine (tests, a local copy), else none. Nothing checks what a mirror serves for an
/// installer, so any other would be trusted with a program ya-line runs.
pub fn mirror_for_installers(mirror: Option<String>) -> Option<String> {
    mirror.filter(|m| http::is_loopback(http::host_of(m)))
}

/// Where a redirect leads, as an address of the original server (not of the mirror), when it may
/// be followed: HTTPS, to the address's own host or one the profile lists.
pub fn redirect_target(from: &str, location: &str, allowed: &[String]) -> Result<String, Failure> {
    let base = url::Url::parse(from).map_err(|e| failed(format!("{from}: {e}")))?;
    let target = base
        .join(location)
        .map_err(|e| failed(format!("a redirect to {location:?}: {e}")))?;
    let host = target.host_str().unwrap_or_default().to_ascii_lowercase();
    if target.scheme() != "https" {
        return Err(Failure::new(
            codes::APPLICATION_REDIRECT_REFUSED,
            format!("a redirect to {}://{host} is not HTTPS", target.scheme()),
        ));
    }
    let own = http::host_of(from).to_ascii_lowercase();
    if host != own && !allowed.iter().any(|a| a.eq_ignore_ascii_case(&host)) {
        return Err(Failure::new(
            codes::APPLICATION_REDIRECT_REFUSED,
            format!("a redirect to {host}, which the App profile does not list"),
        ));
    }
    Ok(target.into())
}

/// Downloads into `part`, following the redirects the profile allows; returns the SHA-256.
fn download(installer: &Installer, part: &Path, out: &mut Out) -> Result<String, Failure> {
    let mirror = mirror_for_installers(http::mirror());
    // The redirect rules apply to the addresses of the original servers, mirrored or not.
    let mut address = installer.url.clone();
    let mut hops = 0;
    let response = loop {
        let url = http::mirrored(&address, mirror.as_deref()).map_err(failed)?;
        let agent = http::agent(&url, Redirects::Return).map_err(failed)?;
        let response = match agent.get(&url).call() {
            Ok(response) => response,
            Err(ureq::Error::Status(code, response)) => {
                return Err(failed(http::refused(
                    code,
                    response.status_text(),
                    &address,
                    mirror.as_deref(),
                )));
            }
            Err(ureq::Error::Transport(e)) => return Err(failed(http::unanswered(&e, &url))),
        };
        if !(300..400).contains(&response.status()) {
            break response;
        }
        hops += 1;
        if hops > MAX_REDIRECTS {
            return Err(failed(format!("more than {MAX_REDIRECTS} redirects")));
        }
        let location = response
            .header("Location")
            .ok_or_else(|| failed("a redirect without a Location"))?
            .to_owned();
        address = redirect_target(&address, &location, &installer.redirect_hosts)?;
    };
    if response.status() != 200 {
        return Err(failed(http::refused(
            response.status(),
            response.status_text(),
            &address,
            mirror.as_deref(),
        )));
    }
    let total: u64 = response
        .header("Content-Length")
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(0);
    if total > MAX_SIZE {
        return Err(failed(format!(
            "the installer would be {total} bytes, more than the {MAX_SIZE} accepted"
        )));
    }
    let mut file = File::create(part).map_err(|e| cache_failed(part, &e))?;
    let mut progress = Progress::new(progress::Step::Download, total);
    progress.set(0, out);
    let mut hasher = Sha256::new();
    let mut body = response.into_reader();
    let mut buf = vec![0; CHUNK];
    let mut done: u64 = 0;
    loop {
        let n = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                progress.finish(out);
                return Err(failed(format!(
                    "the transfer stopped after {done} bytes: {e}"
                )));
            }
        };
        done += n as u64;
        if done > MAX_SIZE || (total > 0 && done > total) {
            progress.finish(out);
            return Err(failed(format!(
                "the server sent more than the {} bytes expected",
                if total > 0 { total } else { MAX_SIZE }
            )));
        }
        file.write_all(&buf[..n])
            .map_err(|e| cache_failed(part, &e))?;
        hasher.update(&buf[..n]);
        progress.set(done, out);
    }
    file.sync_all().map_err(|e| cache_failed(part, &e))?;
    progress.finish(out);
    if total > 0 && done < total {
        return Err(failed(format!(
            "the transfer ended after {done} of {total} bytes"
        )));
    }
    if done == 0 {
        return Err(failed("the server sent an empty file"));
    }
    Ok(hex(&hasher.finalize()))
}

/// The SHA-256 of a file.
fn digest_of(path: &Path) -> Result<String, Failure> {
    let mut file = File::open(path).map_err(|e| cache_failed(path, &e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; CHUNK];
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(cache_failed(path, &e)),
        };
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_mirror_on_this_machine_serves_installers() {
        for kept in [
            "http://127.0.0.1:8080",
            "https://localhost/m",
            "http://[::1]:9/x",
        ] {
            assert_eq!(
                mirror_for_installers(Some(kept.into())).as_deref(),
                Some(kept)
            );
        }
        for dropped in ["https://mirror.example/m", "https://10.0.0.1/m"] {
            assert_eq!(mirror_for_installers(Some(dropped.into())), None);
        }
        assert_eq!(mirror_for_installers(None), None);
    }

    #[test]
    fn installers_are_kept_under_a_safe_name() {
        assert_eq!(
            file_name("https://example.org/dl/LineInst.exe?x=1#y"),
            "LineInst.exe"
        );
        assert_eq!(file_name("https://example.org/a b%20.exe"), "a_b_20.exe");
        assert_eq!(file_name("https://example.org/"), "installer.exe");
        assert_eq!(file_name("https://example.org/.."), "installer.exe");
    }

    #[test]
    fn redirects_go_only_to_listed_hosts_over_https() {
        let allowed = vec!["cdn.example".to_owned()];
        let from = "https://dl.example/app/setup.exe";
        assert_eq!(
            redirect_target(from, "/v2/setup.exe", &allowed).unwrap(),
            "https://dl.example/v2/setup.exe"
        );
        assert_eq!(
            redirect_target(from, "https://CDN.example/x/setup.exe", &allowed).unwrap(),
            "https://cdn.example/x/setup.exe"
        );
        assert_eq!(
            redirect_target(from, "//cdn.example/y.exe", &allowed).unwrap(),
            "https://cdn.example/y.exe"
        );
        let refused =
            redirect_target(from, "https://elsewhere.example/x.exe", &allowed).unwrap_err();
        assert_eq!(refused.code, codes::APPLICATION_REDIRECT_REFUSED);
        assert!(
            refused.reason.contains("elsewhere.example"),
            "{}",
            refused.reason
        );
        let plain = redirect_target(from, "http://cdn.example/x.exe", &allowed).unwrap_err();
        assert_eq!(plain.code, codes::APPLICATION_REDIRECT_REFUSED);
        // A look-alike is another host.
        let alike =
            redirect_target(from, "https://cdn.example.evil.example/x", &allowed).unwrap_err();
        assert_eq!(alike.code, codes::APPLICATION_REDIRECT_REFUSED);
    }
}
