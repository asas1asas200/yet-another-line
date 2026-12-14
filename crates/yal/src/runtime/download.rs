//! Downloads that resume, report progress and are verified against a SHA-256 before anything
//! uses them.
//!
//! A download goes to `<name>.part` in the download directory and is renamed to `<name>` only
//! once its checksum matches. An interrupted download is continued with a range request; a server
//! that ignores the range sends the whole file again. `YAL_DOWNLOAD_MIRROR` sends every request
//! to a mirror instead: `https://HOST/PATH` is fetched from `MIRROR/HOST/PATH`. The checksum is
//! verified all the same, and a mirror may speak plain HTTP only on this machine.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::codes;
use crate::out::{Failure, Out};
use crate::progress::Progress;

/// The variable that names a mirror for every download.
pub const MIRROR_VAR: &str = "YAL_DOWNLOAD_MIRROR";

const CHUNK: usize = 64 * 1024;

/// What to download.
#[derive(Debug, Clone, Copy)]
pub struct Download<'a> {
    /// The address, `https://` only.
    pub url: &'a str,
    /// The expected SHA-256, lowercase hexadecimal.
    pub sha256: &'a str,
    /// The expected size: no more is accepted.
    pub size: u64,
}

impl Download<'_> {
    /// The file name it is kept under: the checksum's start and the address's last segment, so
    /// files of different builds never mix.
    fn file_name(&self) -> String {
        let last = self
            .url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty() && !s.starts_with('.'))
            .unwrap_or("download");
        let safe: String = last
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{}-{safe}", &self.sha256[..16.min(self.sha256.len())])
    }
}

fn failed(reason: impl Into<String>) -> Failure {
    Failure::new(codes::RUNTIME_DOWNLOAD_FAILED, reason)
}

/// A failure of the download directory rather than of the transfer.
fn cache_failed(path: &Path, e: &std::io::Error) -> Failure {
    Failure::new(
        codes::RUNTIME_CACHE_FAILED,
        format!("{}: {e}", path.display()),
    )
}

/// Downloads into `dir` and verifies the result; returns the complete file. A complete file left
/// by an earlier run is verified and used without downloading again.
pub fn fetch(download: &Download<'_>, dir: &Path, out: &mut Out) -> Result<PathBuf, Failure> {
    fs::create_dir_all(dir).map_err(|e| cache_failed(dir, &e))?;
    let name = download.file_name();
    let complete = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    if complete.is_file() {
        if digest_of(&complete, out)? == download.sha256 {
            return Ok(complete);
        }
        let _ = fs::remove_file(&complete);
    }
    let url = mirrored(download.url, std::env::var(MIRROR_VAR).ok().as_deref())?;
    let mut restarted = false;
    loop {
        match transfer(download, &url, &part, out)? {
            Transfer::Done => break,
            // The server could not continue the partial file; start once from the beginning.
            Transfer::Restart if !restarted => {
                restarted = true;
                fs::remove_file(&part).map_err(|e| cache_failed(&part, &e))?;
            }
            Transfer::Restart => return Err(failed("the server cannot resume the download")),
        }
    }
    let actual = digest_of(&part, out)?;
    if actual != download.sha256 {
        let _ = fs::remove_file(&part);
        return Err(Failure::new(
            codes::RUNTIME_CHECKSUM_MISMATCH,
            format!("expected SHA-256 {}, got {actual}", download.sha256),
        ));
    }
    fs::rename(&part, &complete).map_err(|e| cache_failed(&complete, &e))?;
    Ok(complete)
}

enum Transfer {
    Done,
    Restart,
}

/// Fetches the rest of `part`.
fn transfer(
    download: &Download<'_>,
    url: &str,
    part: &Path,
    out: &mut Out,
) -> Result<Transfer, Failure> {
    let have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if have > 0 && download.size == have {
        return Ok(Transfer::Done);
    }
    let agent = agent(url)?;
    let mut request = agent.get(url);
    if have > 0 {
        request = request.set("Range", &format!("bytes={have}-"));
    }
    let response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(416, _)) if have > 0 => return Ok(Transfer::Restart),
        Err(ureq::Error::Status(code, response)) => {
            return Err(failed(format!(
                "the server answered {code} {} for {}",
                response.status_text(),
                host_of(url)
            )));
        }
        Err(e) => return Err(failed(e.to_string())),
    };
    let start = match response.status() {
        206 => {
            let range = response.header("Content-Range").unwrap_or_default();
            if !range.starts_with(&format!("bytes {have}-")) {
                return Ok(Transfer::Restart);
            }
            have
        }
        _ => 0,
    };
    let total = download.size;
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(start == 0)
        .append(start > 0)
        .open(part)
        .map_err(|e| cache_failed(part, &e))?;
    let mut progress = Progress::new("download", total);
    progress.set(start, out);
    let mut body = response.into_reader();
    let mut buf = vec![0; CHUNK];
    let mut done = start;
    loop {
        let n = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let _ = file.flush();
                progress.finish(out);
                return Err(failed(format!(
                    "the transfer stopped after {done} bytes: {e}"
                )));
            }
        };
        file.write_all(&buf[..n])
            .map_err(|e| cache_failed(part, &e))?;
        done += n as u64;
        if done > total {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(Failure::new(
                codes::RUNTIME_CHECKSUM_MISMATCH,
                format!("the server sent more than the expected {total} bytes"),
            ));
        }
        progress.set(done, out);
    }
    file.sync_all().map_err(|e| cache_failed(part, &e))?;
    progress.finish(out);
    if done < total {
        return Err(failed(format!(
            "the transfer ended after {done} of {total} bytes"
        )));
    }
    Ok(Transfer::Done)
}

/// The SHA-256 of a file, reporting progress as `verify`.
fn digest_of(path: &Path, out: &mut Out) -> Result<String, Failure> {
    let mut file = File::open(path).map_err(|e| cache_failed(path, &e))?;
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut progress = Progress::new("verify", total);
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
        progress.add(n as u64, out);
    }
    progress.finish(out);
    Ok(hex(&hasher.finalize()))
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The address to fetch: the mirror's when `YAL_DOWNLOAD_MIRROR` is set. A mirror is HTTPS, or
/// plain HTTP on this machine, where the tests and a local copy run.
fn mirrored(url: &str, mirror: Option<&str>) -> Result<String, Failure> {
    let Some(mirror) = mirror.filter(|m| !m.is_empty()) else {
        return Ok(url.to_owned());
    };
    let allowed = mirror.starts_with("https://")
        || (mirror.starts_with("http://") && is_loopback(host_of(mirror)));
    if !allowed {
        return Err(failed(format!(
            "{MIRROR_VAR} must be an https:// address, or http:// on this machine"
        )));
    }
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    Ok(format!("{}/{rest}", mirror.trim_end_matches('/')))
}

/// The host part of an address, without user or port.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    if let Some(v6) = host.strip_prefix('[') {
        return v6.split(']').next().unwrap_or_default();
    }
    host.split(':').next().unwrap_or_default()
}

fn is_loopback(host: &str) -> bool {
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Whether `NO_PROXY` exempts `host`: `*`, the host itself, or a domain it is in.
fn no_proxy_covers(no_proxy: &str, host: &str) -> bool {
    no_proxy.split(',').map(str::trim).any(|entry| {
        let entry = entry.trim_start_matches('.');
        let entry = if entry.starts_with('[') {
            entry
        } else {
            entry.split(':').next().unwrap_or_default()
        };
        entry == "*"
            || (!entry.is_empty()
                && (host.eq_ignore_ascii_case(entry)
                    || host
                        .to_ascii_lowercase()
                        .ends_with(&format!(".{}", entry.to_ascii_lowercase()))))
    })
}

/// The proxy for an address, from the usual variables; none for loopback and `NO_PROXY` hosts.
fn proxy_for(url: &str, var: impl Fn(&str) -> Option<String>) -> Option<String> {
    let host = host_of(url);
    if is_loopback(host) {
        return None;
    }
    if let Some(no_proxy) = var("no_proxy").or_else(|| var("NO_PROXY"))
        && no_proxy_covers(&no_proxy, host)
    {
        return None;
    }
    let names: [&str; 4] = if url.starts_with("https://") {
        ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"]
    } else {
        ["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"]
    };
    names
        .iter()
        .find_map(|name| var(name).filter(|v| !v.is_empty()))
}

fn agent(url: &str) -> Result<ureq::Agent, Failure> {
    let mut builder = ureq::AgentBuilder::new()
        .tls_config(Arc::new(tls_config()?))
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .user_agent(concat!("yal/", env!("CARGO_PKG_VERSION")))
        // The proxy is chosen below, with NO_PROXY honoured; ureq's own choice ignores NO_PROXY
        // and may be switched on by another crate's features.
        .try_proxy_from_env(false)
        // Only the mirror may be plain HTTP, and nothing may redirect from HTTPS to HTTP.
        .https_only(url.starts_with("https://"));
    if let Some(proxy) = proxy_for(url, |name| std::env::var(name).ok()) {
        builder = builder.proxy(http_proxy(&proxy)?);
    }
    Ok(builder.build())
}

/// An HTTP proxy from its setting. A SOCKS proxy is refused, not bypassed: yal does not speak
/// SOCKS, and going around a proxy the user set would be worse than failing.
fn http_proxy(setting: &str) -> Result<ureq::Proxy, Failure> {
    if setting.to_ascii_lowercase().starts_with("socks") {
        return Err(failed(
            "SOCKS proxies are not supported: name an HTTP proxy in HTTPS_PROXY",
        ));
    }
    ureq::Proxy::new(setting).map_err(|e| failed(format!("the proxy setting cannot be used: {e}")))
}

/// TLS with the Host's certificate authorities, so a proxy's own authority is honoured; with
/// the bundled Mozilla list when the Host offers none.
fn tls_config() -> Result<rustls::ClientConfig, Failure> {
    let mut roots = rustls::RootCertStore::empty();
    if let Ok(certs) = rustls_native_certs::load_native_certs() {
        roots.add_parsable_certificates(certs);
    }
    if roots.is_empty() {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    // ring is deprecated in rustls for lacking post-quantum key exchange. yal keeps it: what it
    // downloads is verified against a pinned SHA-256 whatever the channel, and ring builds into
    // the static binary without the extra toolchain aws-lc needs.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| failed(format!("TLS: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_carry_the_checksum_and_stay_inside_the_directory() {
        let d = Download {
            url: "https://example.org/a/../wine-1.0.tar.xz",
            sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            size: 1,
        };
        assert_eq!(d.file_name(), "0123456789abcdef-wine-1.0.tar.xz");
        let odd = Download {
            url: "https://example.org/..",
            ..d
        };
        assert_eq!(odd.file_name(), "0123456789abcdef-download");
    }

    #[test]
    fn hosts_are_read_from_addresses() {
        assert_eq!(host_of("https://example.org/x"), "example.org");
        assert_eq!(host_of("https://user:pw@example.org:8443/x"), "example.org");
        assert_eq!(host_of("http://[::1]:80/x"), "::1");
        assert_eq!(host_of("http://127.0.0.1:9/x"), "127.0.0.1");
    }

    #[test]
    fn proxies_follow_the_usual_variables() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        let vars = env(&[
            ("HTTPS_PROXY", "http://proxy:3128"),
            ("NO_PROXY", "internal.example, .corp.example,localhost"),
        ]);
        assert_eq!(
            proxy_for("https://github.com/a", vars).as_deref(),
            Some("http://proxy:3128")
        );
        assert_eq!(proxy_for("https://internal.example/a", vars), None);
        assert_eq!(proxy_for("https://dl.corp.example/a", vars), None);
        assert_eq!(proxy_for("http://127.0.0.1:8080/a", vars), None);
        assert_eq!(proxy_for("http://plain.example/a", vars), None);
        let all = env(&[("all_proxy", "http://p:1"), ("no_proxy", "*")]);
        assert_eq!(proxy_for("https://github.com/a", all), None);
        let only_all = env(&[("ALL_PROXY", "http://p:1")]);
        assert_eq!(
            proxy_for("http://plain.example/a", only_all).as_deref(),
            Some("http://p:1")
        );
    }

    #[test]
    fn a_mirror_speaks_https_or_plain_http_on_this_machine() {
        let url = "https://github.com/o/r/a.tar.xz";
        assert_eq!(mirrored(url, None).unwrap(), url);
        assert_eq!(mirrored(url, Some("")).unwrap(), url);
        assert_eq!(
            mirrored(url, Some("http://127.0.0.1:8080/")).unwrap(),
            "http://127.0.0.1:8080/github.com/o/r/a.tar.xz"
        );
        assert_eq!(
            mirrored(url, Some("https://mirror.example/m")).unwrap(),
            "https://mirror.example/m/github.com/o/r/a.tar.xz"
        );
        assert!(mirrored(url, Some("http://[::1]:9")).is_ok());
        assert!(mirrored(url, Some("http://localhost:9")).is_ok());
        for bad in ["http://mirror.example", "ftp://127.0.0.1", "127.0.0.1:8080"] {
            let failure = mirrored(url, Some(bad)).unwrap_err();
            assert_eq!(failure.code, codes::RUNTIME_DOWNLOAD_FAILED, "{bad}");
        }
    }

    #[test]
    fn only_http_proxies_are_used() {
        assert!(http_proxy("http://proxy.example:3128").is_ok());
        assert!(http_proxy("proxy.example:3128").is_ok());
        for socks in ["socks5://proxy.example:1080", "SOCKS4://p:1", "socks://p:1"] {
            let failure = http_proxy(socks).unwrap_err();
            assert_eq!(failure.code, codes::RUNTIME_DOWNLOAD_FAILED, "{socks}");
            assert!(failure.reason.contains("SOCKS"), "{socks}");
        }
    }

    #[test]
    fn hex_is_lowercase() {
        assert_eq!(hex(&[0, 15, 255]), "000fff");
    }
}
