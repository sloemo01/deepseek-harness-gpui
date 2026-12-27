//! codex-images.js:196–262, codex-image-decode.js:16–205, http-failure.js:54–92.
//! One paid image request and what its failure says. Response text reaches a
//! message only as a short plain-text refusal reason.
use super::{Area, Subscription, USER_AGENT};
use crate::{
    accounts::AccountError,
    failure,
    locale::text,
    tools::{Failure, Fault, decode},
};
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::time::Duration;

const ENVELOPE: u64 = 1024 * 1024;
const REFUSAL_BODY: usize = 16 * 1024;
const WAIT: Duration = Duration::from_secs(300);

/// One decoded image and what the service reported about it.
pub struct Generated {
    pub data: Vec<u8>,
    pub model: Option<String>,
    pub background: Option<String>,
    pub quality: Option<String>,
}

fn operation(editing: bool) -> &'static str {
    if editing { "edit" } else { "generation" }
}

fn network(error: &reqwest::Error) -> (Fault, &'static str) {
    if error.is_connect() {
        (
            if error.is_timeout() {
                Fault::Timeout
            } else {
                Fault::Service
            },
            ": could not connect to the image service",
        )
    } else if error.is_timeout() {
        (
            Fault::Timeout,
            ": the image service did not finish within 5 minutes",
        )
    } else {
        (Fault::Service, ": the connection closed unexpectedly")
    }
}

/// The service's id for this image call, kept so a report can be traced.
fn support_id(headers: &HeaderMap) -> String {
    headers
        .get("x-codex-imagegen-request-id")
        .and_then(|id| id.to_str().ok())
        .filter(|id| {
            (1..=80).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
        .map(|id| format!(" (request {id})"))
        .unwrap_or_default()
}

fn refusal_reason(body: &Value) -> Option<&str> {
    ["/error/message", "/detail", "/error/code"]
        .iter()
        .filter_map(|at| body.pointer(at)?.as_str())
        .map(str::trim)
        .find(|reason| {
            (1..=160).contains(&reason.chars().count())
                && reason
                    .chars()
                    .all(|c| c.is_alphanumeric() || " .,:;'()_-".contains(c))
        })
}

fn limit(body: &Value, now: i64) -> String {
    let error = &body["error"];
    let positive = |key: &str| error[key].as_i64().filter(|n| *n > 0);
    let Some(seconds) = positive("resets_at")
        .map(|at| at.saturating_sub(now))
        .or_else(|| positive("resets_in_seconds"))
    else {
        return "Codex image generation quota is unavailable".into();
    };
    let minutes = ((seconds.max(0) + 59) / 60).max(1);
    let wait = if minutes >= 120 {
        format!("{} hours", (minutes + 30) / 60)
    } else {
        format!("{minutes} minutes")
    };
    format!("Codex image generation limit reached; it resets in about {wait}")
}

/// Why the service refused an image request.
fn refused(
    status: u16,
    headers: &HeaderMap,
    body: &[u8],
    request: &Value,
    lang: &str,
    now: i64,
) -> Failure {
    let editing = request.get("images").is_some();
    let raw = String::from_utf8_lossy(body);
    let json = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    let id = support_id(headers);
    if let Some(advice) = failure::body_message(&json)
        .and_then(failure::restriction)
        .and_then(|kind| kind.advice(lang))
    {
        return Failure::new(Fault::Denied, advice);
    }
    match status {
        401 => Failure::new(Fault::Auth, "ChatGPT sign-in needs to be renewed"),
        403 if failure::blocked(headers, &raw) => {
            Failure::new(Fault::Denied, text(lang, "resetBlocked"))
        }
        403 => {
            let operation = if editing { "editing" } else { "generation" };
            let reason = refusal_reason(&json)
                .map(|reason| format!(": {reason}"))
                .unwrap_or_default();
            Failure::new(
                Fault::Denied,
                format!(
                    "ChatGPT refused Codex image {operation} for this account (HTTP 403{reason}). The sign-in itself is fine, so signing in again will not help: this account's plan or workspace may not include Codex image generation{id}"
                ),
            )
        }
        429 => Failure::new(Fault::Service, format!("{}{id}", limit(&json, now))),
        400 if request.get("output_format").is_some()
            && raw
                .to_ascii_lowercase()
                .contains("gif output is not enabled for this request") =>
        {
            Failure::new(
                Fault::Unavailable,
                format!(
                    "GIF generation is not yet available through this Codex subscription connection. Try ChatGPT Images in the browser.{id}"
                ),
            )
        }
        _ => Failure::new(
            Fault::Service,
            format!(
                "Codex image {} failed (HTTP {status}){id}",
                operation(editing)
            ),
        ),
    }
}

fn received(body: &[u8], gif: bool, maximum: u64) -> Result<Generated, Failure> {
    let value: Value = serde_json::from_slice(body).map_err(|_| {
        Failure::new(
            Fault::Malformed,
            "Codex returned an unreadable image response",
        )
    })?;
    let reported = |key: &str| {
        value[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Ok(Generated {
        data: decode(&value, gif, maximum)?,
        model: reported("model"),
        background: reported("background"),
        quality: reported("quality"),
    })
}

impl Subscription {
    /// Send one image request. It is paid work, so it is never sent twice.
    pub async fn generate_image(
        &self,
        call: &str,
        body: Value,
        maximum: u64,
    ) -> Result<Generated, Failure> {
        let attempt = self.evidence.start(Area::Image);
        let result = self.request_image(call, body, maximum).await;
        match &result {
            Ok(_) => attempt.finish(true),
            Err(failure) => attempt.fail(&format!("{:?}", failure.fault), None),
        }
        result
    }
    async fn request_image(
        &self,
        call: &str,
        body: Value,
        maximum: u64,
    ) -> Result<Generated, Failure> {
        let editing = body.get("images").is_some();
        let gif = body.get("output_format").is_some();
        let account = self.accounts.active().await.map_err(|e| match e {
            AccountError::SignedOut | AccountError::Expired => Fault::Auth,
            AccountError::Network => Fault::Service,
            AccountError::Unavailable | AccountError::Malformed => Fault::Denied,
            _ => Fault::Changed,
        })?;
        let same = async || match self.accounts.selected_id().await {
            Ok(Some(id)) if id == account.id => Ok(()),
            _ => Err(Failure::from(Fault::Changed)),
        };
        same().await?;
        let endpoint = if editing { "edits" } else { "generations" };
        let mut response = self
            .client
            .post(format!(
                "https://chatgpt.com/backend-api/codex/images/{endpoint}"
            ))
            .bearer_auth(&account.token)
            .header("chatgpt-account-id", &account.account_id)
            .header("accept", "application/json")
            .header("originator", "pi")
            .header("user-agent", USER_AGENT)
            .header("x-codex-image-turn-id", call)
            .timeout(WAIT)
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                let (fault, reason) = network(&error);
                Failure::new(
                    fault,
                    format!("Codex image {} request failed{reason}", operation(editing)),
                )
            })?;
        let status = response.status();
        let limit = if status.is_success() {
            usize::try_from(maximum.div_ceil(3) * 4 + ENVELOPE).unwrap_or(usize::MAX)
        } else {
            REFUSAL_BODY
        };
        let mut bytes = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() <= limit => {
                    bytes.extend_from_slice(&chunk);
                }
                Ok(Some(_)) if status.is_success() => {
                    return Err(Failure::new(
                        Fault::Malformed,
                        "Codex image response exceeds the image size limit",
                    ));
                }
                Err(error) if status.is_success() => {
                    let (fault, reason) = network(&error);
                    return Err(Failure::new(
                        fault,
                        format!(
                            "Codex image {} response was interrupted{reason}{}",
                            operation(editing),
                            support_id(response.headers())
                        ),
                    ));
                }
                // A refusal is explained by its status and what was read of its body.
                _ => break,
            }
        }
        if !status.is_success() {
            return Err(refused(
                status.as_u16(),
                response.headers(),
                &bytes,
                &body,
                &(self.language)(),
                chrono::Utc::now().timestamp(),
            ));
        }
        received(&bytes, gif, maximum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::json;

    fn headers(rows: &[(&'static str, &'static str)]) -> HeaderMap {
        rows.iter()
            .map(|(k, v)| {
                (
                    reqwest::header::HeaderName::from_static(k),
                    reqwest::header::HeaderValue::from_static(v),
                )
            })
            .collect()
    }
    fn message(status: u16, rows: &[(&'static str, &'static str)], body: &str) -> String {
        refused(
            status,
            &headers(rows),
            body.as_bytes(),
            &json!({}),
            "en",
            1_000,
        )
        .message
        .unwrap_or_default()
    }

    #[test]
    fn a_failure_names_its_status_and_request() {
        assert_eq!(
            message(
                502,
                &[("x-codex-imagegen-request-id", "ig_1.a-b")],
                "secret"
            ),
            "Codex image generation failed (HTTP 502) (request ig_1.a-b)"
        );
        assert_eq!(
            message(500, &[("x-codex-imagegen-request-id", "has space")], ""),
            "Codex image generation failed (HTTP 500)"
        );
        let edit = refused(503, &HeaderMap::new(), b"", &json!({"images":[]}), "en", 0);
        assert_eq!(
            edit.message.as_deref(),
            Some("Codex image edit failed (HTTP 503)")
        );
    }

    #[test]
    fn limits_say_when_they_reset() {
        for (body, expected) in [
            (
                r#"{"error":{"resets_at":1061}}"#,
                "limit reached; it resets in about 2 minutes",
            ),
            (
                r#"{"error":{"resets_in_seconds":10800}}"#,
                "limit reached; it resets in about 3 hours",
            ),
            (
                r#"{"error":{"resets_at":5}}"#,
                "limit reached; it resets in about 1 minutes",
            ),
            ("not json", "quota is unavailable"),
        ] {
            assert_eq!(
                message(429, &[], body),
                format!("Codex image generation {expected}")
            );
        }
    }

    #[test]
    fn refusals_separate_the_account_from_the_network() {
        let account = message(403, &[], r#"{"detail":"Plan not eligible."}"#);
        assert!(
            account.contains("(HTTP 403: Plan not eligible.)"),
            "{account}"
        );
        let unsafe_text = message(403, &[], r#"{"detail":"<b>token=1</b>"}"#);
        assert!(unsafe_text.contains("(HTTP 403)"), "{unsafe_text}");
        let network = message(
            403,
            &[("content-type", "text/html"), ("server", "cloudflare")],
            "<html>",
        );
        assert_eq!(network, text("en", "resetBlocked"));
        assert_eq!(
            message(400, &[], r#"{"error":{"message":"Device limit reached."}}"#),
            text("en", "deviceLimit")
        );
        assert_eq!(
            refused(401, &HeaderMap::new(), b"", &json!({}), "en", 0).fault,
            Fault::Auth
        );
    }

    #[test]
    fn a_successful_body_still_explains_what_is_wrong() {
        let png = STANDARD.encode(b"\x89PNG\r\n\x1a\nrest");
        let body = |value: Value| serde_json::to_vec(&value).unwrap_or_default();
        let ok = received(
            &body(json!({"model":"gpt-image-2","quality":" ","data":[{"b64_json":png}]})),
            false,
            100,
        );
        assert!(ok.is_ok_and(|image| {
            image.model.as_deref() == Some("gpt-image-2") && image.quality.is_none()
        }));
        let cases = [
            (
                b"{".to_vec(),
                100,
                "Codex returned an unreadable image response",
            ),
            (
                body(json!({"data":[]})),
                100,
                "Codex returned no image data",
            ),
            (
                body(json!({"data":[{"b64_json":"%%%%"}]})),
                100,
                "Codex returned an invalid base64 PNG",
            ),
            (
                body(json!({"data":[{"b64_json":"AAAA"}]})),
                100,
                "Codex returned an invalid PNG",
            ),
            (
                body(json!({"data":[{"b64_json":png}]})),
                4,
                "Codex image exceeds the image size limit",
            ),
        ];
        for (bytes, maximum, expected) in cases {
            let failure = received(&bytes, false, maximum)
                .err()
                .and_then(|f| f.message);
            assert_eq!(failure.as_deref(), Some(expected));
        }
    }
}
