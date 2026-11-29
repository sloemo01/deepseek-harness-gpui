//! Browser-trust fence defending the local HTTP API from DNS rebinding and
//! cross-site browser requests.

use std::collections::HashMap;
use std::fmt::Write as _;

/// Route prefix owning every API request (`/api` and `/api/<anything>`).
pub const API_PATH: &str = "/api";

/// Whether a normalized URL hostname names loopback. IPv6 literals retain brackets.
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
                && part.bytes().all(|b| b.is_ascii_digit())
                && part.parse::<u8>().is_ok()
        })
}

/// Request headers in lowercase-keyed normalized form.
#[derive(Clone, Debug, Default)]
pub struct ConnectionTrustRequest {
    pub headers: HashMap<String, String>,
    pub method: Option<String>,
    pub url: Option<String>,
    pub aborted: bool,
    pub socket_destroyed: bool,
}

impl ConnectionTrustRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

fn parse_authority(authority: &str, scheme: &str) -> Option<url::Url> {
    if !matches!(scheme, "http:" | "https:") {
        return None;
    }
    url::Url::parse(&format!("{scheme}//{authority}")).ok()
}

fn hostname(url: &url::Url) -> String {
    url.host().map(|host| host.to_string()).unwrap_or_default()
}

/// Normalized URL authority with a redundant scheme-default port omitted,
/// matching JavaScript's `URL.host` for HTTP(S).
fn normalized_host(url: &url::Url) -> String {
    let host = hostname(url);
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    }
}

/// Canonical configured authority. Parsing under both special schemes detects
/// an explicitly written scheme-default port, which remains an exact-port grant
/// even though URL normalization omits it from `host`.
fn canonical_authority(entry: &str, entry_url: &url::Url) -> String {
    let opposite_scheme = if entry_url.scheme() == "http" {
        "https:"
    } else {
        "http:"
    };
    let explicit_port = entry_url
        .port()
        .or_else(|| parse_authority(entry, opposite_scheme).and_then(|opposite| opposite.port()));
    match explicit_port {
        Some(port) => format!("{}:{port}", hostname(entry_url)),
        None => hostname(entry_url),
    }
}

fn json_string(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for ch in value.chars() {
        match ch {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\u{08}' => quoted.push_str("\\b"),
            '\t' => quoted.push_str("\\t"),
            '\n' => quoted.push_str("\\n"),
            '\u{0c}' => quoted.push_str("\\f"),
            '\r' => quoted.push_str("\\r"),
            ch if ch <= '\u{1f}' => {
                write!(quoted, "\\u{:04x}", ch as u32).expect("writing to a string cannot fail");
            }
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

/// Validate one configured trustedHosts entry. It must be a bare host[:port]
/// authority in canonical form; URL rewriting is a loud configuration error.
pub fn assert_trusted_authority(entry: &str) -> Result<(), String> {
    let valid = parse_authority(entry, "http:")
        .is_some_and(|entry_url| canonical_authority(entry, &entry_url) == entry.to_lowercase());
    if valid {
        Ok(())
    } else {
        Err(format!(
            "client-connection: trustedHosts entry {} is not a bare host[:port] authority",
            json_string(entry),
        ))
    }
}

/// Whether a validated authority names a non-loopback remote host.
pub fn is_remote_authority(entry: &str) -> bool {
    parse_authority(entry, "http:").is_none_or(|url| !is_loopback_hostname(&hostname(&url)))
}

fn is_trusted_authority(host_url: &url::Url, trusted_hosts: &[String], protocol: &str) -> bool {
    trusted_hosts.iter().any(|entry| {
        let Some(entry_url) = parse_authority(entry, protocol) else {
            return false;
        };
        if canonical_authority(entry, &entry_url) == hostname(&entry_url) {
            hostname(&entry_url) == hostname(host_url)
        } else {
            normalized_host(&entry_url) == normalized_host(host_url)
        }
    })
}

fn is_bind_address_authority(host_url: &url::Url, bind_host: Option<&str>) -> bool {
    let Some(bind) = bind_host else {
        return false;
    };
    let address = bind.split('%').next().unwrap_or(bind);
    let address = if address.contains(':') {
        format!("[{address}]")
    } else {
        address.to_owned()
    };
    parse_authority(&address, "http:")
        .is_some_and(|bind_url| hostname(&bind_url) == hostname(host_url))
}

fn is_same_authority_origin(origin: &str, host: &str) -> bool {
    let Ok(origin_url) = url::Url::parse(origin) else {
        return false;
    };
    let scheme = match origin_url.scheme() {
        "http" => "http:",
        "https" => "https:",
        _ => return false,
    };
    let Some(host_url) = parse_authority(host, scheme) else {
        return false;
    };
    normalized_host(&origin_url) == normalized_host(&host_url)
}

/// Decide whether one request satisfies the deployment source policy using the
/// listener protocol for default Host ports.
pub fn is_trusted_api_request_with_protocol(
    request: &ConnectionTrustRequest,
    trusted_hosts: &[String],
    bind_host: Option<&str>,
    protocol: &str,
) -> bool {
    let Some(host_header) = request.header("host") else {
        return false;
    };
    let Some(host_url) = parse_authority(host_header, protocol) else {
        return false;
    };
    if !is_loopback_hostname(&hostname(&host_url))
        && !is_trusted_authority(&host_url, trusted_hosts, protocol)
        && !is_bind_address_authority(&host_url, bind_host)
    {
        return false;
    }
    if request.header("sec-fetch-site") == Some("cross-site") {
        return false;
    }
    let Some(origin) = request.header("origin") else {
        return true;
    };
    is_same_authority_origin(origin, host_header)
}

/// Decide whether one request satisfies the deployment source policy. This
/// wrapper preserves the oracle's HTTP default for callers without a mounted
/// Web carrier.
pub fn is_trusted_api_request(
    request: &ConnectionTrustRequest,
    trusted_hosts: &[String],
    bind_host: Option<&str>,
) -> bool {
    is_trusted_api_request_with_protocol(request, trusted_hosts, bind_host, "http:")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(headers: &[(&str, &str)]) -> ConnectionTrustRequest {
        ConnectionTrustRequest {
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            ..ConnectionTrustRequest::default()
        }
    }

    #[test]
    fn default_ports_normalize_by_listener_and_origin_scheme() {
        for (host, origin) in [
            ("harness.internal:443", "https://harness.internal"),
            ("harness.internal:443", "https://harness.internal:443"),
            ("harness.internal", "https://harness.internal:443"),
            ("harness.internal:80", "http://harness.internal"),
            ("harness.internal", "https://harness.internal"),
        ] {
            assert!(
                is_trusted_api_request(
                    &request(&[("host", host), ("origin", origin)]),
                    &["harness.internal".to_owned()],
                    None,
                ),
                "{host} {origin}"
            );
        }
        for (host, origin) in [
            ("harness.internal:443", "https://harness.internal:444"),
            ("harness.internal:80", "https://harness.internal"),
            ("harness.internal:443", "http://harness.internal"),
        ] {
            assert!(
                !is_trusted_api_request(
                    &request(&[("host", host), ("origin", origin)]),
                    &["harness.internal".to_owned()],
                    None,
                ),
                "{host} {origin}"
            );
        }
    }

    #[test]
    fn https_listener_default_port_admission_is_protocol_aware() {
        let trusted = vec!["harness.internal:443".to_owned()];
        let host = request(&[("host", "harness.internal")]);
        assert!(is_trusted_api_request_with_protocol(
            &host, &trusted, None, "https:",
        ));
        assert!(!is_trusted_api_request(&host, &trusted, None));
    }

    #[test]
    fn exact_and_portless_trusted_authorities_follow_whatwg_normalization() {
        let host = request(&[("host", "Harness.INTERNAL:3080")]);
        assert!(is_trusted_api_request(
            &host,
            &["harness.internal:3080".to_owned()],
            None,
        ));
        assert!(is_trusted_api_request(
            &host,
            &["harness.internal".to_owned()],
            None,
        ));
        assert!(!is_trusted_api_request(
            &host,
            &["harness.internal:9999".to_owned()],
            None,
        ));
    }

    #[test]
    fn ipv6_loopback_and_bind_literals_retain_whatwg_brackets() {
        assert!(is_loopback_hostname("[::1]"));
        assert!(!is_loopback_hostname("LOCALHOST"));
        assert!(is_trusted_api_request(
            &request(&[("host", "[::1]:3080")]),
            &[],
            Some("::1"),
        ));
        assert!(is_trusted_api_request(
            &request(&[("host", "[fd00::1]:3080")]),
            &[],
            Some("fd00::1"),
        ));
        assert!(!is_trusted_api_request(
            &request(&[("host", "[fd00::1]:3080")]),
            &[],
            Some("[fd00::1]"),
        ));
        assert!(!is_trusted_api_request(
            &request(&[("host", "[fe80::1]:3080")]),
            &[],
            Some("[fe80::1]%lo"),
        ));
        assert!(is_trusted_api_request(
            &request(&[("host", "[fe80::1]:3080")]),
            &[],
            Some("fe80::1%lo"),
        ));
        assert!(assert_trusted_authority("[::1]:3080").is_ok());
    }

    #[test]
    fn browser_markers_and_malformed_authorities_follow_the_oracle_fence() {
        assert!(!is_trusted_api_request(
            &request(&[("host", "127.0.0.1:3080"), ("sec-fetch-site", "cross-site"),]),
            &[],
            None,
        ));
        assert!(!is_trusted_api_request(
            &request(&[("host", "127.0.0.1:3080"), ("origin", "null")]),
            &[],
            None,
        ));
        assert!(is_trusted_api_request(
            &request(&[
                ("host", "LOCALHOST:3080"),
                ("origin", "http://LOCALHOST:3080")
            ]),
            &[],
            None,
        ));
        for host in ["", "bad host", "127.0.0.999", "128.0.0.1"] {
            assert!(!is_trusted_api_request(
                &request(&[("host", host), ("sec-fetch-site", "same-origin")]),
                &[],
                None,
            ));
        }
    }

    #[test]
    fn whitespace_in_an_unvalidated_exact_port_entry_stays_exact() {
        let trusted = vec!["harness.internal:3080 ".to_owned()];
        assert!(!is_trusted_api_request(
            &request(&[
                ("host", "harness.internal:9999"),
                ("origin", "http://harness.internal:9999"),
            ]),
            &trusted,
            None,
        ));
        assert!(is_trusted_api_request(
            &request(&[
                ("host", "harness.internal:3080"),
                ("origin", "http://harness.internal:3080"),
            ]),
            &trusted,
            None,
        ));
    }

    #[test]
    fn trusted_authority_errors_quote_entries_like_json_stringify() {
        assert_eq!(
            assert_trusted_authority("bad entry").unwrap_err(),
            "client-connection: trustedHosts entry \"bad entry\" is not a bare host[:port] authority",
        );
        assert_eq!(
            assert_trusted_authority("a\u{b}b").unwrap_err(),
            "client-connection: trustedHosts entry \"a\\u000bb\" is not a bare host[:port] authority",
        );
        assert_eq!(
            assert_trusted_authority("a\u{8}b").unwrap_err(),
            "client-connection: trustedHosts entry \"a\\bb\" is not a bare host[:port] authority",
        );
        assert_eq!(
            assert_trusted_authority("β").unwrap_err(),
            "client-connection: trustedHosts entry \"β\" is not a bare host[:port] authority",
        );
    }

    #[test]
    fn malformed_or_rewritten_trusted_entries_are_rejected() {
        for entry in [
            "bad entry",
            "harness.internal/path",
            "user@harness.internal",
            "harness.internal:",
            "harness.internal:080",
            "0x7f.0.0.1",
            "::1",
        ] {
            assert!(assert_trusted_authority(entry).is_err(), "{entry}");
        }
        for entry in [
            "harness.internal",
            "harness.internal:443",
            "[::1]",
            "127.0.0.1:3080",
        ] {
            assert!(assert_trusted_authority(entry).is_ok(), "{entry}");
        }
    }
}
