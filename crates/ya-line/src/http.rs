//! What every download shares: the HTTP client with its proxy and TLS choices, and the mirror that
//! `YA_LINE_DOWNLOAD_MIRROR` names. Callers turn a refusal into their own error code.
//!
//! `YA_LINE_DOWNLOAD_MIRROR` sends every request to a mirror instead: `https://HOST/PATH` is
//! fetched from `MIRROR/HOST/PATH`. A mirror may speak plain HTTP only on this machine, where tests
//! and a local copy run.

use std::sync::Arc;
use std::time::Duration;

/// The variable that names a mirror for every download.
pub const MIRROR_VAR: &str = "YA_LINE_DOWNLOAD_MIRROR";

/// The mirror `YA_LINE_DOWNLOAD_MIRROR` names, if any.
pub fn mirror() -> Option<String> {
    std::env::var(MIRROR_VAR).ok().filter(|m| !m.is_empty())
}

/// Why a server refused a request for `url`, as a reason: the status and the host. When a mirror
/// answered in the server's place, the reason says so and names the mirror's host, so that a
/// refusal by a mirror, such as a test's local server, is not taken for one by the server itself.
pub fn refused(code: u16, text: &str, url: &str, mirror: Option<&str>) -> String {
    match mirror.filter(|m| !m.is_empty()) {
        Some(mirror) => format!(
            "the mirror {MIRROR_VAR} names ({}) answered {code} {text} for {}",
            host_of(mirror),
            host_of(url)
        ),
        None => format!("the server answered {code} {text} for {}", host_of(url)),
    }
}

/// Why nothing answered a request for `url`, as a reason: the host and what failed. The client's
/// own message has what the logs and the Diagnostic report are not to hold: the whole address, with
/// the credentials a mirror's can carry, and a proxy's, when its name does not resolve.
pub fn unanswered(e: &ureq::Transport, url: &str) -> String {
    unanswered_by(e, url, |name| std::env::var(name).ok())
}

/// [`unanswered`], given a way to read environment variables.
fn unanswered_by(e: &ureq::Transport, url: &str, var: impl Fn(&str) -> Option<String>) -> String {
    let host = host_of(url);
    if e.kind() == ureq::ErrorKind::Dns && proxy_for(url, var).is_some() {
        return format!("{host}: the proxy's name could not be resolved");
    }
    let said = e.to_string();
    let address = e.url().map(|url| format!("{url}: ")).unwrap_or_default();
    format!("{host}: {}", said.strip_prefix(&address).unwrap_or(&said))
}

/// The address to fetch: the mirror's when one is set. A mirror is HTTPS, or plain HTTP on this
/// machine. An address whose host is under `.invalid`, which no network resolves (RFC 6761), as
/// the Stand-in's installer's and a development build's Compatibility list's are, is fetched from
/// a mirror only: without one it is refused at once, and no resolver is asked for it.
pub fn mirrored(url: &str, mirror: Option<&str>) -> Result<String, String> {
    let Some(mirror) = mirror.filter(|m| !m.is_empty()) else {
        let host = host_of(url);
        if is_invalid(host) {
            return Err(format!(
                "{host} is under .invalid, which only a mirror answers ({MIRROR_VAR})"
            ));
        }
        return Ok(url.to_owned());
    };
    let allowed = mirror.starts_with("https://")
        || (mirror.starts_with("http://") && is_loopback(host_of(mirror)));
    if !allowed {
        return Err(format!(
            "{MIRROR_VAR} must be an https:// address, or http:// on this machine"
        ));
    }
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    Ok(format!("{}/{rest}", mirror.trim_end_matches('/')))
}

/// The host part of an address, without user or port.
pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    if let Some(v6) = host.strip_prefix('[') {
        return v6.split(']').next().unwrap_or_default();
    }
    host.split(':').next().unwrap_or_default()
}

/// Whether a host is under `.invalid`, the domain no network resolves (RFC 6761).
fn is_invalid(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "invalid" || host.ends_with(".invalid")
}

/// Whether a host is this machine.
pub fn is_loopback(host: &str) -> bool {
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

/// Whether the client follows redirects itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redirects {
    /// It follows them, HTTPS to HTTPS only: for downloads verified against a checksum.
    Follow,
    /// It returns them, so the caller decides where it may go.
    Return,
}

/// The client for an address, named `ya-line/<version>`.
pub fn agent(url: &str, redirects: Redirects) -> Result<ureq::Agent, String> {
    agent_as(
        url,
        redirects,
        concat!("ya-line/", env!("CARGO_PKG_VERSION")),
    )
}

/// The client for an address, named `client` in its requests and in what it asks of a proxy.
pub fn agent_as(url: &str, redirects: Redirects, client: &str) -> Result<ureq::Agent, String> {
    let mut builder = ureq::AgentBuilder::new()
        .tls_config(Arc::new(tls_config()?))
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .user_agent(client)
        // The proxy is chosen below, with NO_PROXY honoured; ureq's own choice ignores NO_PROXY
        // and may be switched on by another crate's features.
        .try_proxy_from_env(false)
        // Only the mirror may be plain HTTP, and nothing may redirect from HTTPS to HTTP.
        .https_only(url.starts_with("https://"));
    if redirects == Redirects::Return {
        builder = builder.redirects(0);
    }
    if let Some(proxy) = proxy_for(url, |name| std::env::var(name).ok()) {
        builder = builder.proxy(http_proxy(&proxy)?);
    }
    Ok(builder.build())
}

/// An HTTP proxy from its setting. A SOCKS proxy is refused, not bypassed: ya-line does not speak
/// SOCKS, and going around a proxy the user set would be worse than failing.
fn http_proxy(setting: &str) -> Result<ureq::Proxy, String> {
    if setting.to_ascii_lowercase().starts_with("socks") {
        return Err("SOCKS proxies are not supported: name an HTTP proxy in HTTPS_PROXY".into());
    }
    ureq::Proxy::new(setting).map_err(|e| format!("the proxy setting cannot be used: {e}"))
}

/// TLS with the Host's certificate authorities, so a proxy's own authority is honoured; with
/// the bundled Mozilla list when the Host offers none.
fn tls_config() -> Result<rustls::ClientConfig, String> {
    let mut roots = rustls::RootCertStore::empty();
    if let Ok(certs) = rustls_native_certs::load_native_certs() {
        roots.add_parsable_certificates(certs);
    }
    if roots.is_empty() {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    // ring is deprecated in rustls for lacking post-quantum key exchange. ya-line keeps it: it
    // builds into the static binary without the extra toolchain aws-lc needs, and what ya-line pins
    // is verified against a SHA-256 whatever the channel.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_refusal_says_whether_the_mirror_or_the_server_answered() {
        let url = "https://github.com/o/r/a.tar.xz";
        assert_eq!(
            refused(404, "Not Found", url, None),
            "the server answered 404 Not Found for github.com"
        );
        assert_eq!(
            refused(404, "Not Found", url, Some("")),
            "the server answered 404 Not Found for github.com"
        );
        assert_eq!(
            refused(404, "Not Found", url, Some("http://127.0.0.1:8080/")),
            "the mirror YA_LINE_DOWNLOAD_MIRROR names (127.0.0.1) answered 404 Not Found for \
             github.com"
        );
    }

    #[test]
    fn a_failure_names_neither_the_proxy_nor_the_credentials_of_a_mirror() {
        let url = "https://user:secret@files.example/x";
        let proxy = "http://proxy.corp.example:3128";
        // What fails when no name resolves, with the proxy and without.
        let failure = |agent: ureq::AgentBuilder| {
            let agent = agent
                .try_proxy_from_env(false)
                .resolver(|_: &str| Err(std::io::Error::other("no such name")))
                .build();
            match agent.get(url).call() {
                Err(ureq::Error::Transport(e)) => e,
                other => panic!("{other:?}"),
            }
        };
        let proxied = ureq::AgentBuilder::new().proxy(ureq::Proxy::new(proxy).unwrap());
        assert_eq!(
            unanswered_by(&failure(proxied), url, |name| {
                (name == "https_proxy").then(|| proxy.to_owned())
            }),
            "files.example: the proxy's name could not be resolved"
        );
        assert_eq!(
            unanswered_by(&failure(ureq::AgentBuilder::new()), url, |_| None),
            "files.example: Dns Failed: resolve dns name 'files.example:443': no such name"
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
            let reason = mirrored(url, Some(bad)).unwrap_err();
            assert!(reason.contains(MIRROR_VAR), "{bad}: {reason}");
        }
    }

    #[test]
    fn a_host_under_invalid_is_asked_of_a_mirror_only() {
        for url in [
            "https://stand-in.ya-line.invalid/stand-in-setup.exe",
            "https://A.INVALID./x",
            "https://invalid/x",
        ] {
            let reason = mirrored(url, None).unwrap_err();
            assert!(
                reason.contains(".invalid") && reason.contains(MIRROR_VAR),
                "{url}: {reason}"
            );
            assert!(mirrored(url, Some("")).is_err(), "{url}");
            assert!(
                mirrored(url, Some("http://127.0.0.1:8080")).is_ok(),
                "{url}"
            );
            assert!(
                mirrored(url, Some("https://mirror.example/m")).is_ok(),
                "{url}"
            );
        }
        // A name that merely contains the word is another.
        for url in ["https://invalid.example/x", "https://notinvalid/x"] {
            assert_eq!(mirrored(url, None).unwrap(), url);
        }
    }

    #[test]
    fn only_http_proxies_are_used() {
        assert!(http_proxy("http://proxy.example:3128").is_ok());
        assert!(http_proxy("proxy.example:3128").is_ok());
        for socks in ["socks5://proxy.example:1080", "SOCKS4://p:1", "socks://p:1"] {
            let reason = http_proxy(socks).unwrap_err();
            assert!(reason.contains("SOCKS"), "{socks}");
        }
    }
}
