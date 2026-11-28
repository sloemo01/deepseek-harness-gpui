//! Browser-trust fence defending the local HTTP API from DNS rebinding and
//! cross-site browser requests. Oracle:
//! `packages/client/connection/src/api-request-trust.ts` and
//! `packages/client/connection/src/loopback-hostname.ts`.
//!
//! The fence binds every request: over plain HTTP a browser attaches neither
//! Origin nor Fetch-Metadata to reads, so an unmarked request may still be a
//! rebound browser read and Host is the one header rebinding cannot forge.

use axum::http::HeaderMap;
use url::Url;

/// Whether a normalized URL hostname names the local loopback authority.
/// IPv6 literals retain brackets, as WHATWG hostnames do.
pub fn is_loopback_hostname(hostname: &str) -> bool {
    if hostname == "localhost" || hostname == "[::1]" {
        return true;
    }
    let parts: Vec<&str> = hostname.split('.').collect();
    parts.len() == 4
        && parts[0] == "127"
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 3
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && part.parse::<u8>().is_ok()
        })
}

/// One parsed bare authority: the WHATWG hostname (IPv6 bracketed) and the
/// port exactly as normalized under the parse scheme, where scheme-default
/// ports are stripped.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Authority {
    hostname: String,
    port: Option<u16>,
}

fn hostname_of(url: &Url) -> String {
    match url.host() {
        Some(url::Host::Ipv6(address)) => format!("[{address}]"),
        Some(_) => url.host_str().unwrap_or_default().to_owned(),
        None => String::new(),
    }
}

/// Normalized URL of a bare authority, or `None` when unparsable. The scheme's
/// default port is the one stripped, as in the oracle's special-scheme parse.
fn parse_authority(authority: &str, scheme: &str) -> Option<Url> {
    Url::parse(&format!("{scheme}//{authority}")).ok()
}

fn authority_parts(url: &Url) -> Authority {
    Authority {
        hostname: hostname_of(url),
        port: url.port(),
    }
}

/// Canonical form of a configured authority: `hostname` when no port was
/// written, else `hostname:port`. The port is judged from parses under both
/// special schemes, so a written `:80` or `:443` still counts as explicit.
fn canonical_authority(entry: &str, entry_url: &Url) -> String {
    let port = entry_url.port().or_else(|| {
        let other = if entry_url.scheme() == "http" {
            "https:"
        } else {
            "http:"
        };
        parse_authority(entry, other).and_then(|url| url.port())
    });
    let hostname = hostname_of(entry_url);
    match port {
        Some(port) => format!("{hostname}:{port}"),
        None => hostname,
    }
}

/// Assert one configured trustedHosts entry is a bare authority in canonical
/// form. Anything parsing would silently rewrite is refused as a typo that
/// must fail loudly instead of being ignored until requests 403.
pub fn assert_trusted_authority(entry: &str) -> Result<(), String> {
    let valid = parse_authority(entry, "http:")
        .is_some_and(|entry_url| canonical_authority(entry, &entry_url) == entry.to_lowercase());
    if valid {
        Ok(())
    } else {
        Err(format!(
            "client-connection: trustedHosts entry {entry:?} is not a bare host[:port] authority"
        ))
    }
}

/// Whether the request authority matches a trustedHosts entry. An entry with
/// an explicit port matches that exact authority; a port-less entry matches
/// the hostname on any port. Both sides compare through WHATWG normalization,
/// so case and a redundant scheme-default port never decide trust.
fn is_trusted_authority(host: &Authority, trusted_hosts: &[String], scheme: &str) -> bool {
    trusted_hosts.iter().any(|entry| {
        let Some(entry_url) = parse_authority(entry, scheme) else {
            return false;
        };
        let parts = authority_parts(&entry_url);
        if canonical_authority(entry, &entry_url) == parts.hostname {
            parts.hostname == host.hostname
        } else {
            parts == *host
        }
    })
}

/// Whether a parsed authority names the deployment's own bind address.
/// Matching ignores the port, like a port-less entry, and any `%zone` id.
fn is_bind_address_authority(host: &Authority, bind_host: Option<&str>) -> bool {
    let Some(bind) = bind_host else {
        return false;
    };
    let address = bind.split('%').next().unwrap_or(bind);
    let bracketed = address.contains(':') && !address.starts_with('[');
    let authority = if bracketed {
        format!("[{address}]")
    } else {
        address.to_owned()
    };
    parse_authority(&authority, "http:").is_some_and(|url| hostname_of(&url) == host.hostname)
}

/// Compare Host under the Origin's HTTP(S) scheme so default ports normalize
/// consistently. The transport may remain HTTP behind an HTTPS proxy.
fn is_same_authority_origin(origin: &str, host_header: &str) -> bool {
    let Ok(origin_url) = Url::parse(origin) else {
        return false;
    };
    let scheme = match origin_url.scheme() {
        "http" => "http:",
        "https" => "https:",
        _ => return false,
    };
    let Some(host_url) = parse_authority(host_header, scheme) else {
        return false;
    };
    authority_parts(&origin_url) == authority_parts(&host_url)
}

/// Deployment source policy inputs owned by the socket launcher.
#[derive(Debug, Clone, Default)]
pub struct TrustFence {
    /// Non-loopback authorities this deployment serves: exact `host:port`, or
    /// port-less `host` matching any port.
    pub trusted_hosts: Vec<String>,
    /// The listener's own bind IP literal, accepted on any port independently
    /// of `trusted_hosts`.
    pub bind_host: Option<String>,
    /// Listener protocol for default Host ports: `http:` or `https:`.
    pub protocol: String,
}

impl TrustFence {
    pub fn for_listener(bind_host: &str, tls: bool, trusted_hosts: Vec<String>) -> Self {
        Self {
            trusted_hosts,
            bind_host: Some(bind_host.to_owned()),
            protocol: if tls { "https:" } else { "http:" }.to_owned(),
        }
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// Decide whether one request satisfies the deployment's source policy.
/// Oracle: `isTrustedApiRequest`.
pub fn is_trusted_api_request(headers: &HeaderMap, fence: &TrustFence) -> bool {
    // Host fence (DNS-rebinding defense), applied to every request: the
    // browser fills Host from the URL it believes it is talking to.
    let Some(host_header) = header(headers, "host") else {
        return false;
    };
    let scheme = if fence.protocol == "https:" {
        "https:"
    } else {
        "http:"
    };
    let Some(host_url) = parse_authority(host_header, scheme) else {
        return false;
    };
    let host = authority_parts(&host_url);
    if !is_loopback_hostname(&host.hostname)
        && !is_trusted_authority(&host, &fence.trusted_hosts, scheme)
        && !is_bind_address_authority(&host, fence.bind_host.as_deref())
    {
        return false;
    }
    // Cross-site fence: an explicit cross-site marker is refused regardless of
    // Origin.
    if header(headers, "sec-fetch-site") == Some("cross-site") {
        return false;
    }
    // Origin fence: when a browser attaches an Origin it must be exactly this
    // authority. Absent Origin is fine; the literal "null" fails to parse as
    // this listener's http(s) authority and is refused.
    let Some(origin) = header(headers, "origin") else {
        return true;
    };
    is_same_authority_origin(origin, host_header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(host: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("host", HeaderValue::from_str(host).unwrap());
        headers
    }

    fn fence(entries: &[&str]) -> TrustFence {
        TrustFence {
            trusted_hosts: entries.iter().map(|entry| (*entry).to_owned()).collect(),
            bind_host: Some("127.0.0.1".to_owned()),
            protocol: "http:".to_owned(),
        }
    }

    #[test]
    fn loopback_and_bind_authorities_pass_without_entries() {
        let fence = fence(&[]);
        assert!(is_trusted_api_request(&headers("127.0.0.1:3080"), &fence));
        assert!(is_trusted_api_request(&headers("localhost"), &fence));
        assert!(is_trusted_api_request(&headers("[::1]:3080"), &fence));
        assert!(!is_trusted_api_request(&headers("evil.example"), &fence));
        assert!(!is_trusted_api_request(&HeaderMap::new(), &fence));
    }

    #[test]
    fn trusted_entries_match_oracle_port_semantics() {
        let portless = fence(&["app.example"]);
        assert!(is_trusted_api_request(&headers("app.example"), &portless));
        assert!(is_trusted_api_request(
            &headers("app.example:8443"),
            &portless
        ));
        assert!(is_trusted_api_request(&headers("APP.EXAMPLE"), &portless));

        let exact = fence(&["app.example:8080"]);
        assert!(is_trusted_api_request(&headers("app.example:8080"), &exact));
        assert!(!is_trusted_api_request(&headers("app.example"), &exact));
        assert!(!is_trusted_api_request(
            &headers("app.example:8081"),
            &exact
        ));
        assert!(!is_trusted_api_request(
            &headers("other.example:8080"),
            &exact
        ));
    }

    #[test]
    fn scheme_default_ports_normalize_away() {
        // On an http listener, an explicitly written `:80` in an entry still
        // counts as explicit, so it matches only the exact `:80` authority —
        // which normalizes to the port-less form under the same scheme.
        let exact = fence(&["app.example:443"]);
        assert!(!is_trusted_api_request(&headers("app.example"), &exact));
        assert!(is_trusted_api_request(&headers("app.example:443"), &exact));
    }

    #[test]
    fn cross_site_and_foreign_origins_are_refused() {
        let fence = fence(&[]);
        let mut cross = headers("127.0.0.1:3080");
        cross.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        assert!(!is_trusted_api_request(&cross, &fence));

        let mut foreign = headers("127.0.0.1:3080");
        foreign.insert("origin", HeaderValue::from_static("http://evil.example"));
        assert!(!is_trusted_api_request(&foreign, &fence));

        let mut opaque = headers("127.0.0.1:3080");
        opaque.insert("origin", HeaderValue::from_static("null"));
        assert!(!is_trusted_api_request(&opaque, &fence));

        let mut same = headers("127.0.0.1:3080");
        same.insert("origin", HeaderValue::from_static("http://127.0.0.1:3080"));
        assert!(is_trusted_api_request(&same, &fence));
    }

    #[test]
    fn https_listener_normalizes_host_default_port() {
        let fence = TrustFence {
            trusted_hosts: vec!["app.example".to_owned()],
            bind_host: None,
            protocol: "https:".to_owned(),
        };
        // `app.example:443` on an https listener is the port-less authority.
        assert!(is_trusted_api_request(&headers("app.example:443"), &fence));
    }

    #[test]
    fn trusted_authority_validation_rejects_rewritten_forms() {
        assert!(assert_trusted_authority("app.example").is_ok());
        assert!(assert_trusted_authority("app.example:8080").is_ok());
        assert!(assert_trusted_authority("harness.internal/path").is_err());
        assert!(assert_trusted_authority("user@harness.internal").is_err());
        assert!(assert_trusted_authority("app.example:080").is_err());
        assert!(assert_trusted_authority("::1").is_err());
        assert!(assert_trusted_authority("[::1]").is_ok());
        assert!(assert_trusted_authority(" app.example").is_err());
    }
}
