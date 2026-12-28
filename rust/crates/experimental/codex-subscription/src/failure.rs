//! Why ChatGPT refused a model request, and which failure code lets the host act
//! on it: model-retry-hint.js:42-80, http-failure.js, account-failover.js:41-91,
//! and pi-ai openai-codex-responses.js (mapCodexEvents, parseErrorResponse).
//!
//! The provider's own sentence is shown, shortened. It never becomes a `cause`:
//! failover stores that one, so it only ever holds facts this module wrote.
use crate::{failover::Load, locale::text};
use dsh_llm_llm::units::u085c::error::{
    LlmError, is_context_window_exceeded_error, is_quota_exceeded_error,
};
use dsh_llm_llm_pi_ai::units::u084c::stream::{classify_pi_ai_error, context_overflow_text};
use reqwest::header::HeaderMap;
use serde_json::Value;

/// Characters of a provider sentence a transcript keeps.
const SHOWN: usize = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    DeviceLimit,
    PurchaseLimit,
    SignIn,
    AccessDenied,
    /// A network layer in front of ChatGPT answered, not the account.
    Blocked,
    /// The request no longer fits the model; the host compacts and retries.
    Context,
    Quota,
    RateLimit,
    Server,
    Timeout,
    Transport,
    /// A completed answer without any content.
    Empty,
    Refused,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Self::DeviceLimit
            | Self::PurchaseLimit
            | Self::SignIn
            | Self::AccessDenied
            | Self::Blocked => "AUTH",
            Self::Context => "CONTEXT_WINDOW_EXCEEDED",
            Self::Quota => "QUOTA",
            Self::RateLimit => "RATE_LIMIT",
            Self::Server => "SERVER",
            Self::Timeout => "TIMEOUT",
            Self::Transport => "TRANSPORT",
            Self::Empty => "EMPTY_RESPONSE",
            Self::Refused => "CODEX_RESPONSE",
        }
    }
    /// Fixed advice that replaces the provider's text.
    pub fn advice(self, lang: &str) -> Option<String> {
        let key = match self {
            Self::DeviceLimit => "deviceLimit",
            Self::PurchaseLimit => "purchaseLimit",
            Self::AccessDenied => "accessDenied",
            Self::Blocked => "resetBlocked",
            // Name the service: this sentence stands alone in the transcript.
            Self::SignIn => return Some(format!("ChatGPT: {}", text(lang, "resetRenewLogin"))),
            _ => return None,
        };
        Some(text(lang, key).into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failure {
    pub kind: Kind,
    pub message: Option<String>,
    /// What account failover needs: the load wording, or when the allowance resets.
    pub cause: Option<String>,
    pub status: Option<u16>,
    pub retry_after_ms: Option<f64>,
}

impl From<Kind> for Failure {
    fn from(kind: Kind) -> Self {
        Self {
            kind,
            message: None,
            cause: None,
            status: None,
            retry_after_ms: None,
        }
    }
}

/// `openai-codex-responses.js:1249-1262`: one sentence for every spent allowance.
fn usage_limit(error: &Value, now_ms: i64) -> String {
    let plan = error["plan_type"]
        .as_str()
        .filter(|plan| (1..=40).contains(&plan.len()))
        .map(|plan| format!(" ({} plan)", plan.to_lowercase()))
        .unwrap_or_default();
    let wait = error["resets_at"]
        .as_i64()
        .map(|at| {
            let minutes = (at.saturating_mul(1000).saturating_sub(now_ms) as f64 / 60_000.).round();
            format!(" Try again in ~{} min.", minutes.max(0.))
        })
        .unwrap_or_default();
    format!("You have hit your ChatGPT usage limit{plan}.{wait}")
}

/// `restrictionMessage` (http-failure.js:24-40): only wording OpenAI documents.
pub(crate) fn restriction(message: &str) -> Option<Kind> {
    if message.len() > 8192 {
        return None;
    }
    let message = message.trim();
    let message = message.strip_prefix("Codex error:").unwrap_or(message);
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if message
        .strip_suffix(['.', '!'])
        .unwrap_or(&message)
        .eq_ignore_ascii_case("Device limit reached")
    {
        return Some(Kind::DeviceLimit);
    }
    (message.replace('’', "'")
        == "Too many subscriptions associated with this card or device. We can't complete this purchase.")
        .then_some(Kind::PurchaseLimit)
}

/// The sentence a JSON error body carries.
pub(crate) fn body_message(body: &Value) -> Option<&str> {
    ["/error/message", "/detail/message", "/detail", "/message"]
        .iter()
        .find_map(|at| body.pointer(at)?.as_str())
        .map(str::trim)
        .filter(|message| !message.is_empty())
}

fn challenge_text(body: &str) -> bool {
    let body = body.to_ascii_lowercase();
    [
        "just a moment",
        "cf-chl",
        "_cf_chl_opt",
        "attention required",
        "enable javascript and cookies",
        "challenge-platform",
    ]
    .iter()
    .any(|marker| body.contains(marker))
}

/// A 403 from the network layer in front of ChatGPT says nothing about the
/// account (`isBlockedByNetwork`, http-failure.js:61-74).
pub(crate) fn blocked(headers: &HeaderMap, body: &str) -> bool {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    if header("cf-mitigated").contains("challenge") {
        return true;
    }
    header("content-type").contains("html")
        && (header("server").contains("cloudflare") || challenge_text(body))
}

/// The same page without the 403 (`isChallengePage`).
fn challenge_page(body: &str) -> bool {
    let start = body.trim_start().to_ascii_lowercase();
    (start.starts_with("<!doctype") || start.starts_with("<html")) && challenge_text(body)
}

/// `USAGE_LIMIT_HINT` (account-failover.js:42), plus DSH's own quota wording.
fn spent(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["usage limit", "usage_limit", "usage-limit"]
        .iter()
        .any(|hint| {
            lower.match_indices(hint).any(|(at, _)| {
                let rest = &lower[at + hint.len()..];
                rest.starts_with(['_', '-'])
                    && rest[1..]
                        .trim_start_matches(['_', '-'])
                        .starts_with("reached")
                    || !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            })
        })
        || lower.contains("out of budget")
        || is_quota_exceeded_error(text)
}

/// Complete sentences that invite a retry (model-retry-hint.js:5-8). A longer
/// message that merely quotes one of them is a different failure.
fn invites_retry(message: &str) -> bool {
    const REQUEST: &str = "An error occurred while processing your request. You can retry your request, or contact us through our help center at help.openai.com if the error persists. Please include the request ID ";
    let message = message.trim();
    let message = message
        .strip_prefix("Codex error:")
        .unwrap_or(message)
        .trim();
    message == "Our servers are currently overloaded. Please try again later."
        || message
            .strip_prefix(REQUEST)
            .map(|tail| tail.strip_suffix('.').unwrap_or(tail))
            .and_then(|tail| tail.strip_suffix(" in your message"))
            .is_some_and(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
}

/// One line of provider text, short enough for a transcript.
fn shown(message: &str) -> Option<String> {
    let line = message
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.is_empty() {
        return None;
    }
    Some(match line.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    })
}

/// `providerRetryAfterMs` (model-retry-hint.js:11-22). A readable
/// `retry-after-ms` wins even when it says not to wait.
fn retry_after(headers: &HeaderMap, now_ms: i64) -> Option<f64> {
    const MAX: f64 = 9_007_199_254_740_991.;
    let read = |name: &str| Some(headers.get(name)?.to_str().ok()?.trim());
    let wait = |ms: f64| (ms > 0.).then_some(ms.min(MAX));
    match read("retry-after-ms") {
        Some("") => return None,
        Some(ms) => {
            if let Some(ms) = ms.parse::<f64>().ok().filter(|ms| ms.is_finite()) {
                return wait(ms);
            }
        }
        None => {}
    }
    let after = read("retry-after")?;
    match after.parse::<f64>() {
        Ok(seconds) if seconds.is_finite() => wait(seconds * 1000.),
        Ok(_) => None,
        Err(_) => {
            let at = chrono::DateTime::parse_from_rfc2822(after).ok()?;
            wait((at.timestamp_millis() - now_ms) as f64)
        }
    }
}

impl Failure {
    /// A request that never became a stream.
    pub fn http(status: u16, headers: &HeaderMap, body: &[u8], now_ms: i64) -> Self {
        let raw = String::from_utf8_lossy(body);
        let json = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
        let message = body_message(&json);
        let error = &json["error"];
        let name = error["code"]
            .as_str()
            .or_else(|| error["type"].as_str())
            .unwrap_or_default();
        let mut failure = Self::from(if let Some(kind) = message.and_then(restriction) {
            kind
        } else if status == 401 {
            Kind::SignIn
        } else if status == 403 && blocked(headers, &raw) || challenge_page(&raw) {
            Kind::Blocked
        } else if status == 403 {
            Kind::AccessDenied
        } else if status == 429 && error.is_object()
            || [
                "usage_limit_reached",
                "usage_not_included",
                "rate_limit_exceeded",
                "insufficient_quota",
                "quota_exceeded",
            ]
            .iter()
            .any(|code| name.to_ascii_lowercase().contains(code))
            || message.is_some_and(spent)
        {
            Kind::Quota
        } else if overflow(&format!("{name}: {}", message.unwrap_or_default())) {
            Kind::Context
        } else {
            match status {
                429 => Kind::RateLimit,
                408 => Kind::Timeout,
                500..=599 => Kind::Server,
                _ => Kind::Refused,
            }
        });
        failure.status = Some(status);
        failure.message = match failure.kind {
            Kind::Quota => Some(usage_limit(error, now_ms)),
            // Only a JSON sentence is worth showing; a raw body may be a page.
            _ => message
                .and_then(shown)
                .or_else(|| Some(format!("Codex request failed (HTTP {status})"))),
        };
        failure.cause = failure.evidence(error, message);
        if matches!(status, 429 | 503) && failure.kind != Kind::Quota {
            failure.retry_after_ms = retry_after(headers, now_ms);
        }
        failure
    }

    /// An `error`, `response.failed` or `response.cancelled` event. `started`
    /// says whether the stream already produced output: the two sentences that
    /// invite a retry then keep their evidence but are not replayed on their own.
    pub fn event(event: &Value, started: bool) -> Self {
        let top = event["type"] == "error";
        let nested = event
            .pointer("/response/error")
            .or_else(|| event.get("error"))
            .filter(|error| error.is_object())
            .unwrap_or(event);
        let message = event["message"]
            .as_str()
            .filter(|_| top)
            .or_else(|| nested["message"].as_str())
            .map(str::trim)
            .filter(|message| !message.is_empty());
        let codes = [
            event["code"].as_str().filter(|_| top),
            nested["code"].as_str(),
            nested["type"].as_str().filter(|kind| *kind != "error"),
        ];
        let has = |names: &[&str]| codes.iter().flatten().any(|code| names.contains(code));
        let name = codes.iter().flatten().next().copied();
        let line = if top {
            message
                .or(name)
                .map(|detail| format!("Codex error: {detail}"))
        } else {
            message.map(str::to_owned)
        }
        .unwrap_or_else(|| "Codex response failed".into());
        let text = message.unwrap_or_default();

        let kind = if let Some(kind) = restriction(text) {
            kind
        } else if has(&[
            "invalid_api_key",
            "invalid_token",
            "authentication_error",
            "token_expired",
        ]) {
            Kind::SignIn
        } else if has(&["permission_denied", "access_denied"]) {
            Kind::AccessDenied
        } else if has(&[
            "usage_limit_reached",
            "usage_not_included",
            "insufficient_quota",
            "quota_exceeded",
            "QUOTA",
            "ACCOUNT_QUOTA",
            "QUOTA_EXCEEDED",
        ]) || spent(text)
        {
            Kind::Quota
        } else if overflow(&format!("{}: {text}", name.unwrap_or_default())) {
            Kind::Context
        } else if event["type"] == "response.cancelled"
            || event["response"]["status"] == "cancelled"
            || has(&[
                "invalid_request_error",
                "invalid_request",
                "ABORTED",
                "AUTH",
                "INVALID_REQUEST",
            ])
        {
            Kind::Refused
        } else if has(&["rate_limit_exceeded", "RATE_LIMIT"]) {
            // A burst limit inside a stream passes in seconds; it is not a spent
            // allowance. Over HTTP the same code is.
            Kind::RateLimit
        } else if invites_retry(text) || has(&["server_error", "server_overloaded"]) {
            if started { Kind::Refused } else { Kind::Server }
        } else {
            match classify_pi_ai_error(&line) {
                "RATE_LIMIT" => Kind::RateLimit,
                "TIMEOUT" => Kind::Timeout,
                "TRANSPORT" => Kind::Transport,
                _ => Kind::Refused,
            }
        };
        let mut failure = Self::from(kind);
        failure.message = shown(&line);
        failure.cause = failure.evidence(nested, message);
        failure
    }

    /// `Response incomplete: content_filter` (openai-responses-shared.js:687-701).
    pub fn incomplete(reason: &str) -> Self {
        Self {
            message: shown(&format!("Response incomplete: {reason}")),
            ..Kind::Refused.into()
        }
    }

    /// The connection failed. A dropped or silent stream can be sent again even
    /// after output: the loop discards the unfinished answer first.
    pub fn network(error: Option<&reqwest::Error>) -> Self {
        let mut source = error.map(|error| error as &(dyn std::error::Error + 'static));
        let mut reason = None;
        while let Some(error) = source {
            // Never the error's own text, which can name hosts and addresses.
            if let Some(io) = error.downcast_ref::<std::io::Error>() {
                reason = Some(io.kind().to_string());
            }
            source = error.source();
        }
        let reason = reason.unwrap_or_else(|| {
            if error.is_some_and(reqwest::Error::is_connect) {
                "could not connect to ChatGPT".into()
            } else {
                "the connection closed before the response finished".into()
            }
        });
        Self {
            message: Some(format!("Network transport failure: {reason}")),
            ..Kind::Transport.into()
        }
    }

    pub fn silent(idle: std::time::Duration) -> Self {
        Self {
            message: Some(format!(
                "Codex sent nothing for {} minutes",
                idle.as_secs() / 60
            )),
            ..Kind::Timeout.into()
        }
    }

    fn evidence(&self, error: &Value, message: Option<&str>) -> Option<String> {
        match self.kind {
            Kind::Quota => error["resets_at"].as_i64().map(crate::failover::resets),
            Kind::Server | Kind::RateLimit | Kind::Refused => message
                .and_then(Load::read)
                .map(|load| load.as_str().to_owned()),
            _ => None,
        }
    }

    pub fn into_error(self, lang: &str) -> LlmError {
        let message = self
            .kind
            .advice(lang)
            .or(self.message)
            .unwrap_or_else(|| text(lang, "runtimeFailed").into());
        let mut error = LlmError::new(message, self.kind.code());
        if let Some(status) = self.status {
            error = error.status(status.into());
        }
        if let Some(ms) = self.retry_after_ms {
            error = error.provider_retry_after_ms(ms);
        }
        error.cause = self.cause;
        error
    }
}

fn overflow(text: &str) -> bool {
    context_overflow_text(text) || is_context_window_exceeded_error(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_llm_llm::units::u085b::retry_policy::DEFAULT_RETRYABLE_CODES;
    use serde_json::json;

    const OVERLOADED: &str = "Our servers are currently overloaded. Please try again later.";
    const INVITED: &str = "An error occurred while processing your request. You can retry your request, or contact us through our help center at help.openai.com if the error persists. Please include the request ID req_abc-123 in your message.";

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()))
            .collect::<HeaderMap>()
    }
    fn http(status: u16, pairs: &[(&'static str, &str)], body: &str) -> Failure {
        Failure::http(status, &headers(pairs), body.as_bytes(), 0)
    }
    fn said(message: &str) -> Failure {
        Failure::event(&json!({"type":"error","message":message}), false)
    }
    fn retried(kind: Kind) -> bool {
        DEFAULT_RETRYABLE_CODES.contains(&kind.code())
    }

    // tests/model-retry-hint.test.mjs:26-34, 110-112.
    #[test]
    fn retry_after_reads_milliseconds_seconds_and_dates() {
        let read = |pairs: &[(&'static str, &str)]| retry_after(&headers(pairs), 0);
        assert_eq!(
            read(&[("retry-after-ms", "250"), ("retry-after", "9")]),
            Some(250.)
        );
        assert_eq!(read(&[("retry-after", "1.5")]), Some(1500.));
        assert_eq!(
            read(&[("retry-after", "Thu, 01 Jan 1970 00:00:03 GMT")]),
            Some(3000.)
        );
        assert_eq!(
            read(&[("retry-after-ms", "bad"), ("retry-after", "2")]),
            Some(2000.)
        );
        assert_eq!(
            read(&[("retry-after-ms", "1e100")]),
            Some(9_007_199_254_740_991.)
        );
        for value in ["", "bad-date", "-2", "0", "Infinity"] {
            assert_eq!(read(&[("retry-after", value)]), None, "{value}");
        }
        for value in ["0", "", "-1"] {
            let pairs = [("retry-after-ms", value), ("retry-after", "9")];
            assert_eq!(read(&pairs), None, "{value}");
        }
    }

    // tests/model-retry-hint.test.mjs:36-43, 99-105.
    #[test]
    fn http_failures_keep_the_delay_only_when_waiting_helps() {
        let limited = http(429, &[("retry-after", "2")], "HTTP 429 rate limit");
        assert_eq!(
            (limited.kind, limited.retry_after_ms),
            (Kind::RateLimit, Some(2000.))
        );
        let busy = r#"{"error":{"message":"Service temporarily overloaded"}}"#;
        let down = http(503, &[("retry-after", "2")], busy);
        assert_eq!(
            (down.kind, down.retry_after_ms),
            (Kind::Server, Some(2000.))
        );
        assert_eq!(
            down.message.as_deref(),
            Some("Service temporarily overloaded")
        );
        assert_eq!(down.cause.as_deref(), Some("capacity"));
        assert_eq!(
            http(500, &[("retry-after", "2")], busy).retry_after_ms,
            None
        );
        for code in [
            "usage_limit_reached",
            "rate_limit_exceeded",
            "usage_not_included",
        ] {
            let body = json!({"error":{"code":code,"message":"Provider refusal","plan_type":"Plus","resets_at":14_220}});
            let spent = http(429, &[("retry-after", "2")], &body.to_string());
            assert_eq!((spent.kind, spent.retry_after_ms), (Kind::Quota, None));
            assert_eq!(
                spent.message.as_deref(),
                Some("You have hit your ChatGPT usage limit (plus plan). Try again in ~237 min.")
            );
            assert_eq!(spent.cause.as_deref(), Some("resets-at:14220"));
        }
        // Any refusal object under a 429 reads the same way; other statuses need the code.
        assert_eq!(http(429, &[], r#"{"error":{}}"#).kind, Kind::Quota);
        assert_eq!(http(400, &[], r#"{"error":{}}"#).kind, Kind::Refused);
        assert_eq!(
            http(403, &[], r#"{"error":{"code":"usage_limit_reached"}}"#).kind,
            Kind::AccessDenied
        );
    }

    // tests/http-failure.test.mjs:7-42.
    #[test]
    fn sign_in_access_and_network_blocks_are_told_apart() {
        let html = [
            ("content-type", "text/html; charset=UTF-8"),
            ("server", "cloudflare"),
        ];
        let page = "\n  <!DOCTYPE html><html><title>Just a moment...</title>cf-chl</html>";
        for (failure, kind) in [
            (http(401, &[], "{}"), Kind::SignIn),
            (http(403, &[], "{}"), Kind::AccessDenied),
            (http(403, &html, "<html>1020</html>"), Kind::Blocked),
            (
                http(403, &[("cf-mitigated", "challenge")], ""),
                Kind::Blocked,
            ),
            (http(503, &[], page), Kind::Blocked),
            // An outage behind the same network stays an outage.
            (http(502, &html, "<html>Bad gateway</html>"), Kind::Server),
            (
                http(403, &[], r#"{"detail":"Device limit reached."}"#),
                Kind::DeviceLimit,
            ),
        ] {
            assert_eq!(failure.kind, kind);
            let status = failure.status;
            let error = failure.into_error("en");
            assert!(!error.message().contains('<'), "{status:?}");
            if kind != Kind::Server {
                assert_eq!(error.code(), "AUTH");
                // The transcript shows this text because it names the service.
                assert!(error.message().contains("ChatGPT"));
            }
        }
    }

    #[test]
    fn the_providers_sentence_is_shown_and_never_becomes_a_cause() {
        let refused = http(
            400,
            &[],
            r#"{"detail":"The model is not supported\nwhen using Codex"}"#,
        );
        assert_eq!(refused.kind, Kind::Refused);
        assert_eq!(
            refused.message.as_deref(),
            Some("The model is not supported when using Codex")
        );
        assert_eq!(refused.cause, None);
        assert_eq!(
            http(502, &[], "upstream secret").message.as_deref(),
            Some("Codex request failed (HTTP 502)")
        );
        assert_eq!(shown(&"é".repeat(900)).unwrap().chars().count(), SHOWN + 1);
        assert_eq!(
            Failure::event(&json!({"type":"response.failed","response":{}}), false)
                .message
                .as_deref(),
            Some("Codex response failed")
        );
        assert_eq!(
            Failure::event(&json!({"type":"error","code":"unsupported_value"}), false)
                .message
                .as_deref(),
            Some("Codex error: unsupported_value")
        );
    }

    // stream.ts:88-101 and error.ts:141.
    #[test]
    fn an_oversized_request_asks_for_compaction() {
        let failed = |error: Value| {
            Failure::event(
                &json!({"type":"response.failed","response":{"error":error}}),
                true,
            )
            .kind
        };
        assert_eq!(
            failed(json!({"code":"context_length_exceeded","message":"Too big"})),
            Kind::Context
        );
        assert_eq!(
            failed(json!({"message":"Your input exceeds the context window of this model."})),
            Kind::Context
        );
        assert_eq!(
            http(
                400,
                &[],
                r#"{"error":{"message":"Your input exceeds the context window of this model."}}"#
            )
            .kind,
            Kind::Context
        );
        assert_eq!(Kind::Context.code(), "CONTEXT_WINDOW_EXCEEDED");
    }

    // tests/model-retry-hint.test.mjs:134-197.
    #[test]
    fn only_complete_invitations_before_output_are_sent_again() {
        for message in [OVERLOADED, INVITED] {
            assert_eq!(said(message).kind, Kind::Server);
            assert_eq!(said(&format!("Codex error: {message}")).kind, Kind::Server);
            let event = json!({"type":"error","message":message});
            let late = Failure::event(&event, true);
            assert!(!retried(late.kind));
            assert!(late.cause.is_some(), "another account may still take it");
        }
        for message in [
            "Unsupported parameter: invented_setting",
            "Invalid request: Our servers are currently overloaded. Please try again later.",
            "overloaded",
        ] {
            assert_eq!(said(message).kind, Kind::Refused, "{message}");
        }
        for code in ["invalid_request_error", "ABORTED", "AUTH"] {
            let event = json!({"type":"error","code":code,"message":OVERLOADED});
            assert_eq!(Failure::event(&event, false).kind, Kind::Refused);
        }
    }

    // tests/account-failover.test.mjs:437-449.
    #[test]
    fn spent_allowances_bursts_and_load_are_different_failures() {
        for message in [
            "You have hit your ChatGPT usage limit.",
            "You have hit your ChatGPT usage limit (team plan). Try again in ~237 min.",
            "The usage limit has been reached",
            "usage_limit_reached",
            "You exceeded your current quota",
        ] {
            assert_eq!(said(message).kind, Kind::Quota, "{message}");
        }
        assert_ne!(said("usage limits apply to this model").kind, Kind::Quota);
        let burst = Failure::event(
            &json!({"type":"error","code":"rate_limit_exceeded","message":"Rate limit reached for requests"}),
            true,
        );
        assert_eq!(burst.kind, Kind::RateLimit);
        assert!(retried(burst.kind));
        let full = said("Selected model is at capacity.");
        assert_eq!(
            (full.kind, full.cause.as_deref()),
            (Kind::Refused, Some("capacity"))
        );
        assert_eq!(said("Device limit reached.").kind, Kind::DeviceLimit);
    }

    #[test]
    fn a_lost_connection_is_retried() {
        for kind in [Kind::Transport, Kind::Timeout, Kind::Empty, Kind::Server] {
            assert!(retried(kind));
        }
        for kind in [Kind::Refused, Kind::Quota, Kind::SignIn, Kind::Context] {
            assert!(!retried(kind));
        }
        assert_eq!(
            Failure::silent(std::time::Duration::from_secs(600))
                .into_error("en")
                .message(),
            "Codex sent nothing for 10 minutes"
        );
        assert_eq!(Failure::network(None).kind, Kind::Transport);
    }
}
