//! Product attribution and RFC 9110 user-agent construction.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttributionIdentity {
    pub product: String,
    pub version: String,
    pub url: String,
    pub suffix: Option<String>,
}

impl Default for AttributionIdentity {
    fn default() -> Self {
        Self::harness(std::env::var("DSH_USER_AGENT_SUFFIX").ok())
    }
}

impl AttributionIdentity {
    /// The native release with an optional launcher product or product/version.
    pub fn harness(suffix: Option<String>) -> Self {
        Self {
            product: "deepseek-harness".into(),
            // The native product release, not the adapter crate's placeholder version.
            version: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../VERSION"))
                .trim()
                .into(),
            url: "https://github.com/deepseek-ai/deepseek-harness".into(),
            suffix: suffix.filter(|value| valid_product_suffix(value)),
        }
    }
}

/// RFC 9110 product token: one or more token characters excluding separators.
pub fn valid_product_token(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '!' | '#'
                        | '$'
                        | '%'
                        | '&'
                        | '\''
                        | '*'
                        | '+'
                        | '-'
                        | '.'
                        | '^'
                        | '_'
                        | '`'
                        | '|'
                        | '~'
                )
        })
}

/// RFC 9110 product with one optional version, as in `dsh-profile/web`.
pub fn valid_product_suffix(value: &str) -> bool {
    match value.split_once('/') {
        Some((product, version)) => valid_product_token(product) && valid_product_token(version),
        None => valid_product_token(value),
    }
}

/// Exact `product/version (+url)[ suffix]` header value.
pub fn attribution_user_agent(identity: &AttributionIdentity) -> String {
    let base = format!(
        "{}/{} (+{})",
        identity.product, identity.version, identity.url
    );
    match &identity.suffix {
        Some(suffix) if valid_product_suffix(suffix) => format!("{base} {suffix}"),
        _ => base,
    }
}

/// Harness identity for provider transports without a caller-supplied identity.
pub fn harness_user_agent() -> String {
    attribution_user_agent(&AttributionIdentity::default())
}

#[test]
fn native_release_attribution_preserves_suffix_and_custom_identity() {
    let mut identity = AttributionIdentity::harness(Some("desktop/1".into()));
    assert_eq!(identity.version, "0.4.0-rc.2");
    assert!(valid_product_suffix("desktop"));
    for invalid in ["", "a/", "/b", "a/b/c", "a b", "a\r\nb"] {
        assert!(!valid_product_suffix(invalid));
    }
    assert_eq!(attribution_user_agent(&identity),
        "deepseek-harness/0.4.0-rc.2 (+https://github.com/deepseek-ai/deepseek-harness) desktop/1");
    identity.product = "custom".into();
    identity.version = "1.2.3".into();
    identity.url = "https://example.invalid".into();
    identity.suffix = None;
    assert_eq!(attribution_user_agent(&identity), "custom/1.2.3 (+https://example.invalid)");
}
