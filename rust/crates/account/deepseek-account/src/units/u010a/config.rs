//! Deployment configuration of the DeepSeek account service.
//!
//! Mirrors `Config` in `packages/account/deepseek-account/src/index.ts`: every
//! platform origin, deadline, retry bound, and Host-only header is resolved
//! explicitly, and the two credential records the service stores are typed
//! here so a record read never has to trust an unvalidated payload.

use std::collections::BTreeMap;
use std::fmt;

use dsh_prelude::serde::{Deserialize, Serialize};

use super::{AccountLinks, AccountStatus, AccountView, PlatformAuthError, SignInAttemptView};

/// Platform origin serving `auth-api` and browser pages.
pub const DEFAULT_PLATFORM_ORIGIN: &str = "https://platform.deepseek.com";
/// Harness API origin for account notifications.
pub const DEFAULT_HARNESS_ORIGIN: &str = "https://harness.deepseek.com";
/// Exact inference origin allowed to receive the account token.
pub const DEFAULT_INFERENCE_ORIGIN: &str = "https://api.deepseek.com";
pub const DEFAULT_REQUEST_TIMEOUT_MS: u64 = 30_000;
pub const DEFAULT_BALANCE_TIMEOUT_MS: u64 = 30_000;
pub const DEFAULT_LOGOUT_MAX_RETRIES: u32 = 5;
pub const DEFAULT_LOGOUT_RETRY_DELAY_MS: u64 = 1_000;
pub const DEFAULT_ATTEMPT_TIMEOUT_MS: u64 = 600_000;
/// Retry bounds the oracle schema admits.
pub const MAX_LOGOUT_RETRIES: u32 = 5;
/// Largest deadline the oracle schema admits for one platform request.
pub const MAX_PLATFORM_DEADLINE_MS: u64 = 120_000;
/// Largest deadline the oracle schema admits for one local sign-in attempt.
pub const MAX_ATTEMPT_DEADLINE_MS: u64 = 3_600_000;

/// Native desktop identity sent to the Platform, or `None` for the web client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopPlatform {
    Darwin,
    Win32,
}

/// Wire configuration: every field is optional and defaults resolve here.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct WireConfig {
    pub platform_origin: Option<String>,
    pub harness_origin: Option<String>,
    pub desktop_platform: Option<DesktopPlatform>,
    pub embedded_page_dist: Option<String>,
    pub inference_origin: Option<String>,
    pub allow_loopback_http: Option<bool>,
    pub rewrite_browser_origin: Option<bool>,
    pub request_headers: Option<BTreeMap<String, String>>,
    pub account_request_headers: Option<BTreeMap<String, String>>,
    pub request_timeout_ms: Option<u64>,
    pub balance_timeout_ms: Option<u64>,
    pub logout_max_retries: Option<u64>,
    pub logout_retry_delay_ms: Option<u64>,
    pub attempt_timeout_ms: Option<u64>,
}

/// A rejected configuration value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Fully resolved deployment configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    pub platform_origin: String,
    pub harness_origin: String,
    pub desktop_platform: Option<DesktopPlatform>,
    pub embedded_page_dist: String,
    pub inference_origin: String,
    pub allow_loopback_http: bool,
    pub rewrite_browser_origin: bool,
    pub request_headers: BTreeMap<String, String>,
    pub account_request_headers: BTreeMap<String, String>,
    pub request_timeout_ms: u64,
    pub balance_timeout_ms: u64,
    pub logout_max_retries: u32,
    pub logout_retry_delay_ms: u64,
    pub attempt_timeout_ms: u64,
}

/// Header names the platform request seams own; a configured deployment header
/// may not replace them.
const RESERVED_HEADERS: [&str; 7] = [
    "authorization",
    "x-dsh-auth-token",
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "content-type",
];

fn split_origin(value: &str) -> Option<(&str, &str, Option<&str>, Option<&str>)> {
    let (scheme, rest) = value.split_once("://")?;
    let rest = rest.split('#').next().unwrap_or(rest);
    let (rest, fragment) = (rest, None::<&str>);
    let (rest, query) = match rest.split_once('?') {
        Some((head, query)) => (head, Some(query)),
        None => (rest, None),
    };
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, Some(path)),
        None => (rest, None),
    };
    Some((scheme, authority, path, query.or(fragment)))
}

/// Accept HTTPS platform endpoints, or explicitly configured loopback HTTP.
/// The message names the field so a rejected deployment option is actionable.
pub fn resolve_platform_origin(
    value: &str,
    allow_loopback_http: bool,
    field: &str,
) -> Result<String, ConfigError> {
    let rejected = || {
        ConfigError(format!(
            "account: {field} must be an HTTPS origin or explicitly enabled loopback HTTP origin"
        ))
    };
    let (scheme, authority, path, search) = split_origin(value).ok_or_else(rejected)?;
    if path.is_some_and(|path| !path.is_empty()) || search.is_some() {
        return Err(rejected());
    }
    if authority.is_empty() || authority.contains('@') {
        return Err(rejected());
    }
    let host = authority.rsplit_once(':').map_or(authority, |(host, _)| host);
    let loopback = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    let scheme_ok = scheme == "https" || (allow_loopback_http && loopback && scheme == "http");
    if !scheme_ok {
        return Err(rejected());
    }
    Ok(format!("{scheme}://{authority}"))
}

/// Validate the inference origin: an HTTP(S) origin with no credentials, path,
/// query, or fragment.
pub fn inference_origin(value: &str) -> Result<String, ConfigError> {
    let rejected = || {
        ConfigError(
            "account: inferenceOrigin must be an HTTP(S) origin without credentials, path, query or fragment"
                .into(),
        )
    };
    let (scheme, authority, path, search) = split_origin(value).ok_or_else(rejected)?;
    if !matches!(scheme, "http" | "https") || path.is_some() || search.is_some() {
        return Err(rejected());
    }
    if authority.is_empty() || authority.contains('@') {
        return Err(rejected());
    }
    Ok(format!("{scheme}://{authority}"))
}

fn deadline(
    field: &str,
    value: Option<u64>,
    default: u64,
    maximum: u64,
) -> Result<u64, ConfigError> {
    match value.unwrap_or(default) {
        value if (1..=maximum).contains(&value) => Ok(value),
        _ => Err(ConfigError(format!(
            "account: {field} must be a number between 1 and {maximum}"
        ))),
    }
}

/// Validate Host-only deployment headers. The oracle reports both header maps
/// through the same `requestHeaders` diagnostic, so the field name is fixed.
fn headers(values: BTreeMap<String, String>) -> Result<BTreeMap<String, String>, ConfigError> {
    let mut resolved: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in values {
        let key = name.to_ascii_lowercase();
        if RESERVED_HEADERS.contains(&key.as_str()) || resolved.contains_key(&key) {
            return Err(ConfigError(
                "account: requestHeaders contains a reserved or duplicate header".into(),
            ));
        }
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
            || value.bytes().any(|byte| byte == 0 || byte == b'\r' || byte == b'\n')
        {
            return Err(ConfigError(
                "account: requestHeaders contains an invalid header".into(),
            ));
        }
        resolved.insert(key, value);
    }
    Ok(resolved)
}

impl ResolvedConfig {
    /// Resolve every omitted deployment choice, then validate in the oracle
    /// constructor's order.
    pub fn resolve(config: WireConfig) -> Result<Self, ConfigError> {
        let allow_loopback_http = config.allow_loopback_http.unwrap_or(false);
        let platform_origin = resolve_platform_origin(
            &config
                .platform_origin
                .unwrap_or_else(|| DEFAULT_PLATFORM_ORIGIN.into()),
            allow_loopback_http,
            "platformOrigin",
        )?;
        let harness_origin = resolve_platform_origin(
            &config
                .harness_origin
                .unwrap_or_else(|| DEFAULT_HARNESS_ORIGIN.into()),
            allow_loopback_http,
            "harnessOrigin",
        )?;
        let inference_origin = inference_origin(
            &config
                .inference_origin
                .unwrap_or_else(|| DEFAULT_INFERENCE_ORIGIN.into()),
        )?;
        let request_headers = headers(config.request_headers.unwrap_or_default())?;
        let account_headers = headers(config.account_request_headers.unwrap_or_default())?;
        let mut account_request_headers = request_headers.clone();
        for (name, value) in &account_headers {
            account_request_headers.insert(name.clone(), value.clone());
        }
        if let Some(cookie) = account_headers.get("cookie") {
            let merged = super::merge_platform_cookies(
                request_headers.get("cookie").map_or("", String::as_str),
                cookie,
            );
            account_request_headers.insert("cookie".into(), merged);
        }
        let logout_max_retries = match config.logout_max_retries.unwrap_or(5) {
            value if value <= 5 => value as u32,
            _ => {
                return Err(ConfigError(format!(
                    "account: logoutMaxRetries must be a number between 0 and {MAX_LOGOUT_RETRIES}"
                )));
            }
        };
        Ok(Self {
            platform_origin,
            harness_origin,
            desktop_platform: config.desktop_platform,
            embedded_page_dist: config.embedded_page_dist.unwrap_or_default(),
            inference_origin,
            allow_loopback_http,
            rewrite_browser_origin: config.rewrite_browser_origin.unwrap_or(false),
            request_headers,
            account_request_headers,
            request_timeout_ms: deadline(
                "requestTimeoutMs",
                config.request_timeout_ms,
                DEFAULT_REQUEST_TIMEOUT_MS,
                MAX_PLATFORM_DEADLINE_MS,
            )?,
            balance_timeout_ms: deadline(
                "balanceTimeoutMs",
                config.balance_timeout_ms,
                DEFAULT_BALANCE_TIMEOUT_MS,
                MAX_PLATFORM_DEADLINE_MS,
            )?,
            logout_max_retries,
            logout_retry_delay_ms: deadline(
                "logoutRetryDelayMs",
                config.logout_retry_delay_ms,
                DEFAULT_LOGOUT_RETRY_DELAY_MS,
                60_000,
            )?,
            attempt_timeout_ms: deadline(
                "attemptTimeoutMs",
                config.attempt_timeout_ms,
                DEFAULT_ATTEMPT_TIMEOUT_MS,
                MAX_ATTEMPT_DEADLINE_MS,
            )?,
        })
    }

    /// Browser links the account view publishes. They never carry a token.
    pub fn links(&self) -> AccountLinks {
        AccountLinks {
            usage_url: format!("{}/usage", self.platform_origin),
            top_up_url: format!("{}/top_up", self.platform_origin),
        }
    }

    /// Logout retry policy for one sign-out.
    pub fn logout_policy(&self) -> super::LogoutRetryPolicy {
        super::LogoutRetryPolicy {
            max_retries: self.logout_max_retries,
            delay_ms: self.logout_retry_delay_ms,
            request_timeout_ms: self.request_timeout_ms,
        }
    }
}

/// The stored grant a signed-in account carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantRecord {
    pub version: u8,
    pub token: String,
    pub issuer: String,
}

/// The device identity created on first sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub id: String,
}

impl GrantRecord {
    /// Parse a stored payload, rejecting a wrong version, an empty token, or a
    /// non-URL issuer as a storage failure.
    pub fn parse(payload: &dsh_prelude::serde_json::Value) -> Result<Self, PlatformAuthError> {
        let record: Self = dsh_prelude::serde_json::from_value(payload.clone())
            .map_err(|_| PlatformAuthError::storage())?;
        if record.version != 1
            || record.token.is_empty()
            || !(record.issuer.starts_with("https://") || record.issuer.starts_with("http://"))
        {
            return Err(PlatformAuthError::storage());
        }
        Ok(record)
    }
}

impl DeviceRecord {
    /// Parse a stored device payload; a non-UUID identifier is a storage failure.
    pub fn parse(payload: &dsh_prelude::serde_json::Value) -> Result<Self, PlatformAuthError> {
        let record: Self = dsh_prelude::serde_json::from_value(payload.clone())
            .map_err(|_| PlatformAuthError::storage())?;
        let bytes = record.id.as_bytes();
        let grouped = bytes.len() == 36
            && bytes.iter().enumerate().all(|(index, byte)| match index {
                8 | 13 | 18 | 23 => *byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            });
        if !grouped {
            return Err(PlatformAuthError::storage());
        }
        Ok(record)
    }
}

/// One stored record as the credential service hands it over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRecord {
    pub kind: String,
    pub payload: dsh_prelude::serde_json::Value,
}

impl StoredRecord {
    fn grant(&self) -> Result<GrantRecord, PlatformAuthError> {
        if self.kind != "grant" {
            return Err(PlatformAuthError::storage());
        }
        GrantRecord::parse(&self.payload)
    }
}

/// Read the current grant exactly as the oracle's `readCurrentGrant`: absent is
/// signed out, a malformed record is a storage failure, and a grant issued by
/// another environment is a protocol failure rather than a forwarded token.
pub fn read_current_grant(
    record: Option<&StoredRecord>,
    platform_origin: &str,
) -> Result<Option<GrantRecord>, PlatformAuthError> {
    let Some(record) = record else {
        return Ok(None);
    };
    let grant = record.grant()?;
    if grant.issuer != platform_origin {
        return Err(PlatformAuthError::protocol());
    }
    Ok(Some(grant))
}

/// Startup check on a stored grant: `true` keeps it, `false` requires deleting
/// a grant issued by another environment.
pub fn retain_stored_grant(
    record: Option<&StoredRecord>,
    platform_origin: &str,
) -> Result<bool, PlatformAuthError> {
    let Some(record) = record else {
        return Ok(true);
    };
    Ok(record.grant()?.issuer == platform_origin)
}

/// Whether `url` may receive the stored account token.
///
/// The token is released only for the configured inference origin, never for a
/// development mock, and never for a grant from another environment.
pub fn resolve_inference_token(
    record: Option<&StoredRecord>,
    url: &str,
    inference_origin: &str,
    platform_origin: &str,
    closed: bool,
    removing: bool,
) -> Result<Option<String>, PlatformAuthError> {
    if closed || removing {
        return Ok(None);
    }
    let Some((_scheme, authority, _path, _search)) = split_origin(url) else {
        return Ok(None);
    };
    if authority.contains('@') || format!("{_scheme}://{authority}") != inference_origin {
        return Ok(None);
    }
    let Some(record) = record else {
        return Ok(None);
    };
    let grant = record.grant()?;
    if grant.token.starts_with("dsh_mock_") {
        return Ok(None);
    }
    if inference_origin == DEFAULT_INFERENCE_ORIGIN {
        let issuer = split_origin(&grant.issuer)
            .map(|(_scheme, authority, _, _)| authority.to_string())
            .unwrap_or_default();
        let host = issuer.rsplit_once(':').map_or(issuer.as_str(), |(host, _)| host);
        if matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
            return Ok(None);
        }
    } else if grant.issuer != platform_origin {
        return Ok(None);
    }
    Ok(Some(grant.token))
}

/// Project the published account state. `attempt` is hidden once the
/// credential is gone, so a signed-out view cannot report a stale success.
pub fn account_view(
    has_credential: bool,
    attempt: Option<SignInAttemptView>,
    links: AccountLinks,
) -> AccountView {
    let attempt = match (has_credential, attempt) {
        (false, Some(attempt)) if attempt.phase == super::SignInAttemptPhase::Succeeded => None,
        (_, attempt) => attempt,
    };
    AccountView {
        status: if has_credential {
            AccountStatus::CredentialStored
        } else {
            AccountStatus::SignedOut
        },
        links,
        attempt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn wire(value: dsh_prelude::serde_json::Value) -> WireConfig {
        dsh_prelude::serde_json::from_value(value).expect("config decodes")
    }

    #[test]
    fn omitted_deployment_choices_resolve_to_the_documented_defaults() {
        let config = ResolvedConfig::resolve(wire(json!({}))).unwrap();
        assert_eq!(config.platform_origin, "https://platform.deepseek.com");
        assert_eq!(config.harness_origin, "https://harness.deepseek.com");
        assert_eq!(config.inference_origin, "https://api.deepseek.com");
        assert_eq!(config.desktop_platform, None);
        assert_eq!(config.embedded_page_dist, "");
        assert!(!config.allow_loopback_http);
        assert!(!config.rewrite_browser_origin);
        assert_eq!(config.request_timeout_ms, 30_000);
        assert_eq!(config.balance_timeout_ms, 30_000);
        assert_eq!(config.logout_max_retries, 5);
        assert_eq!(config.logout_retry_delay_ms, 1_000);
        assert_eq!(config.attempt_timeout_ms, 600_000);
        assert_eq!(
            config.links().usage_url,
            "https://platform.deepseek.com/usage"
        );
        assert_eq!(
            config.links().top_up_url,
            "https://platform.deepseek.com/top_up"
        );
        assert_eq!(config.logout_policy().max_retries, 5);
        assert_eq!(config.logout_policy().request_timeout_ms, 30_000);
    }

    #[test]
    fn platform_origins_accept_https_and_enabled_loopback_http_only() {
        assert_eq!(
            resolve_platform_origin("https://example.test/", false, "platformOrigin").unwrap(),
            "https://example.test"
        );
        assert_eq!(
            resolve_platform_origin("http://127.0.0.1:8080", true, "platformOrigin").unwrap(),
            "http://127.0.0.1:8080"
        );
        for rejected in [
            "http://127.0.0.1:8080",
            "https://example.test/path",
            "https://example.test?query=1",
            "ftp://example.test",
        ] {
            let error = resolve_platform_origin(rejected, false, "platformOrigin").unwrap_err();
            assert_eq!(
                error.0,
                "account: platformOrigin must be an HTTPS origin or explicitly enabled loopback HTTP origin"
            );
        }
        assert_eq!(
            resolve_platform_origin("http://example.test", true, "harnessOrigin")
                .unwrap_err()
                .0,
            "account: harnessOrigin must be an HTTPS origin or explicitly enabled loopback HTTP origin"
        );
    }

    #[test]
    fn inference_origin_must_be_a_bare_http_origin() {
        assert_eq!(
            inference_origin("https://api.example.test").unwrap(),
            "https://api.example.test"
        );
        for rejected in [
            "https://api.example.test/v1",
            "https://api.example.test?x=1",
            "https://user:secret@api.example.test",
        ] {
            assert_eq!(
                inference_origin(rejected).unwrap_err().0,
                "account: inferenceOrigin must be an HTTP(S) origin without credentials, path, query or fragment"
            );
        }
    }

    #[test]
    fn reserved_headers_and_duplicate_names_are_rejected() {
        let error = ResolvedConfig::resolve(wire(json!({
            "requestHeaders": { "authorization": "Bearer x" },
        })))
        .err()
        .expect("reserved header rejected");
        assert_eq!(
            error.0,
            "account: requestHeaders contains a reserved or duplicate header"
        );
        let error = ResolvedConfig::resolve(wire(json!({
            "requestHeaders": { "X-Trace": "a", "x-trace": "b" },
        })))
        .err()
        .expect("duplicate header rejected");
        assert_eq!(
            error.0,
            "account: requestHeaders contains a reserved or duplicate header"
        );
        let error = ResolvedConfig::resolve(wire(json!({
            "requestHeaders": { "x trace": "a" },
        })))
        .err()
        .expect("invalid header name rejected");
        assert_eq!(
            error.0,
            "account: requestHeaders contains an invalid header"
        );
    }

    #[test]
    fn account_headers_override_deployment_headers_and_merge_cookies() {
        let config = ResolvedConfig::resolve(wire(json!({
            "requestHeaders": { "cookie": "a=1; Theme=light", "x-deployment": "one" },
            "accountRequestHeaders": { "cookie": "a=2", "x-account": "two" },
        })))
        .unwrap();
        assert_eq!(config.request_headers["x-deployment"], "one");
        assert_eq!(config.account_request_headers["x-account"], "two");
        assert_eq!(
            config.account_request_headers["cookie"],
            "a=2; Theme=light"
        );
    }

    #[test]
    fn deadlines_and_retries_keep_their_schema_bounds() {
        let config = ResolvedConfig::resolve(wire(json!({
            "requestTimeoutMs": 1,
            "balanceTimeoutMs": 120_000,
            "logoutMaxRetries": 0,
            "attemptTimeoutMs": 3_600_000,
        })))
        .unwrap();
        assert_eq!(config.request_timeout_ms, 1);
        assert_eq!(config.balance_timeout_ms, 120_000);
        assert_eq!(config.logout_max_retries, 0);
        assert_eq!(config.attempt_timeout_ms, 3_600_000);
        for rejected in [
            json!({ "requestTimeoutMs": 0 }),
            json!({ "requestTimeoutMs": 120_001 }),
            json!({ "logoutRetryDelayMs": 0 }),
            json!({ "attemptTimeoutMs": 3_600_001 }),
            json!({ "logoutMaxRetries": 6 }),
        ] {
            assert!(
                ResolvedConfig::resolve(wire(rejected.clone())).is_err(),
                "{rejected}"
            );
        }
    }

    fn grant(issuer: &str, token: &str) -> StoredRecord {
        StoredRecord {
            kind: "grant".into(),
            payload: json!({ "version": 1, "token": token, "issuer": issuer }),
        }
    }

    #[test]
    fn a_grant_from_another_environment_is_refused_not_forwarded() {
        let record = grant("https://other.test", "token");
        assert_eq!(
            read_current_grant(Some(&record), "https://platform.deepseek.com")
                .err()
                .expect("foreign grant rejected")
                .kind,
            "protocol"
        );
        assert_eq!(
            retain_stored_grant(Some(&record), "https://platform.deepseek.com").unwrap(),
            false
        );
        assert_eq!(read_current_grant(None, "https://platform.deepseek.com").unwrap(), None);
        assert_eq!(
            retain_stored_grant(Some(&grant("https://platform.deepseek.com", "t")), "https://platform.deepseek.com")
                .unwrap(),
            true
        );
    }

    #[test]
    fn malformed_records_are_storage_failures() {
        for payload in [
            json!({ "version": 2, "token": "t", "issuer": "https://platform.deepseek.com" }),
            json!({ "version": 1, "token": "", "issuer": "https://platform.deepseek.com" }),
            json!({ "version": 1, "token": "t", "issuer": "not a url" }),
            json!({ "version": 1, "token": "t" }),
        ] {
            let record = StoredRecord { kind: "grant".into(), payload };
            assert_eq!(
                read_current_grant(Some(&record), "https://platform.deepseek.com")
                    .err()
                    .expect("malformed grant rejected")
                    .kind,
                "storage"
            );
        }
        let wrong_kind = StoredRecord {
            kind: "api-key".into(),
            payload: json!({ "key": "x" }),
        };
        assert_eq!(
            read_current_grant(Some(&wrong_kind), "https://platform.deepseek.com")
                .err()
                .unwrap()
                .kind,
            "storage"
        );
        assert!(DeviceRecord::parse(&json!({ "id": "3f2504e0-4f89-41d3-9a0c-0305e82c3301" })).is_ok());
        assert!(DeviceRecord::parse(&json!({ "id": "not-a-uuid" })).is_err());
    }

    #[test]
    fn the_token_is_released_only_for_the_configured_inference_origin() {
        let record = grant("https://platform.deepseek.com", "grant-token");
        let origin = "https://api.deepseek.com";
        assert_eq!(
            resolve_inference_token(
                Some(&record),
                "https://api.deepseek.com/v1/chat",
                origin,
                "https://platform.deepseek.com",
                false,
                false,
            )
            .unwrap()
            .as_deref(),
            Some("grant-token")
        );
        for url in [
            "https://evil.test/v1",
            "https://api.deepseek.com.evil.test",
            "https://user:pass@api.deepseek.com/v1",
        ] {
            assert_eq!(
                resolve_inference_token(
                    Some(&record),
                    url,
                    origin,
                    "https://platform.deepseek.com",
                    false,
                    false,
                )
                .unwrap(),
                None,
                "{url}"
            );
        }
        assert_eq!(
            resolve_inference_token(
                Some(&record),
                "https://api.deepseek.com/v1",
                origin,
                "https://platform.deepseek.com",
                true,
                false,
            )
            .unwrap(),
            None
        );
        let mock = grant("http://127.0.0.1:9", "dsh_mock_abc");
        assert_eq!(
            resolve_inference_token(
                Some(&mock),
                "https://api.deepseek.com/v1",
                origin,
                "https://platform.deepseek.com",
                false,
                false,
            )
            .unwrap(),
            None
        );
        let local = grant("http://127.0.0.1:9", "real-token");
        assert_eq!(
            resolve_inference_token(
                Some(&local),
                "https://api.deepseek.com/v1",
                origin,
                "https://platform.deepseek.com",
                false,
                false,
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn a_signed_out_view_hides_a_succeeded_attempt() {
        let links = AccountLinks {
            usage_url: "u".into(),
            top_up_url: "t".into(),
        };
        let succeeded = SignInAttemptView {
            id: "attempt".into(),
            phase: super::super::SignInAttemptPhase::Succeeded,
            authorize_url: None,
            expires_at: None,
            error_code: None,
        };
        let view = account_view(false, Some(succeeded.clone()), links.clone());
        assert_eq!(view.status, AccountStatus::SignedOut);
        assert_eq!(view.attempt, None);
        let view = account_view(true, Some(succeeded), links);
        assert_eq!(view.status, AccountStatus::CredentialStored);
        assert!(view.attempt.is_some());
    }
}
