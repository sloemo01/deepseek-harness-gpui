//! Canonical public HTTP(S) root parsing for prefix-stripping deployments.

/// Parsed advertised root. `href` is normalized to end in `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicUrl {
    pub href: String,
    pub protocol: String,
    pub host: String,
    pub port: Option<u16>,
    pub pathname: String,
}

fn contains_ascii_control_or_space(value: &str) -> bool {
    value.bytes().any(|byte| byte <= 0x20 || byte == 0x7f)
}

fn split_authority(rest: &str) -> &str {
    let end = rest
        .char_indices()
        .find_map(|(index, character)| matches!(character, '/' | '\\').then_some(index))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Parse and canonicalize the advertised public HTTP(S) root.
///
/// This preserves the TypeScript fence before URL normalization: no ASCII
/// whitespace/control characters, no query/fragment, no userinfo (not even an
/// empty user), a nonempty host, and only absolute `http:` or `https:` roots.
pub fn parse_public_url(value: &str, label: &str) -> Result<PublicUrl, String> {
    if contains_ascii_control_or_space(value) {
        return Err(format!(
            "{label} must not contain ASCII whitespace or control characters"
        ));
    }
    let lower = value.to_ascii_lowercase();
    let scheme_len = if lower.starts_with("http://") {
        7
    } else if lower.starts_with("https://") {
        8
    } else {
        return Err(format!(
            "{label} must be an absolute http or https URL of the form http(s)://host[/prefix]"
        ));
    };
    if value.contains('?') || value.contains('#') {
        return Err(format!(
            "{label} must not include a query or fragment (? or #)"
        ));
    }
    let rest = &value[scheme_len..];
    let authority = split_authority(rest);
    if authority.is_empty() {
        return Err(format!(
            "{label} must name a host after http:// or https://"
        ));
    }
    if authority.contains('@') {
        return Err(format!(
            "{label} must not include credentials (a username or password before @, including an empty user)"
        ));
    }
    let mut parsed = url::Url::parse(value)
        .map_err(|_| format!("{label} must be an absolute http or https URL"))?;
    if !parsed.path().ends_with('/') {
        let path = format!("{}/", parsed.path());
        parsed.set_path(&path);
    }
    Ok(PublicUrl {
        href: parsed.as_str().to_owned(),
        protocol: parsed.scheme().to_owned(),
        host: parsed
            .host()
            .map(|host| host.to_string())
            .unwrap_or_default(),
        port: parsed.port(),
        pathname: parsed.path().to_owned(),
    })
}

/// Convenience production-label wrapper.
pub fn parse_config_public_url(value: &str) -> Result<PublicUrl, String> {
    parse_public_url(value, "publicUrl")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_trailing_slash_and_default_port() {
        let url = parse_public_url("https://Example.com:443/ui", "publicUrl").unwrap();
        assert_eq!(url.href, "https://example.com/ui/");
    }

    #[test]
    fn rejects_credentials_query_and_space() {
        for value in [
            "https://@example/",
            "https://u:p@example/",
            "https://example/?x",
            "https://example/ a",
        ] {
            assert!(parse_public_url(value, "publicUrl").is_err(), "{value}");
        }
    }

    #[test]
    fn dot_segments_are_normalized() {
        let url = parse_public_url("http://example.com/a/../ui", "x").unwrap();
        assert_eq!(url.href, "http://example.com/ui/");
    }

    #[test]
    fn whatwg_host_and_port_spellings_are_canonicalized() {
        for (input, expected) in [
            ("http://0x7f.0.0.1/", "http://127.0.0.1/"),
            ("https://%65xample.com/", "https://example.com/"),
            ("https://example.com:0443/ui", "https://example.com/ui/"),
            ("https://example:/", "https://example/"),
            ("HTTPS://Example.COM\\ui", "https://example.com/ui/"),
        ] {
            assert_eq!(
                parse_public_url(input, "x").unwrap().href,
                expected,
                "{input}"
            );
        }
    }
}
