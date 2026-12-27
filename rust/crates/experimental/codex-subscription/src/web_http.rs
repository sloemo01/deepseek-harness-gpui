//! Subscription search and page reads (codex-search.js:75–176, codex-fetch.js:34–148).
//! Only the fixed ChatGPT endpoint receives subscription credentials. Codes decide
//! which reader the worker tries next, so they follow the original exactly.
use super::{Area, Subscription, USER_AGENT};
use crate::{
    accounts::{Access, AccountError},
    failure::{self, Kind},
    tools::{self, Page},
};
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::time::Duration;

const URL: &str = "https://chatgpt.com/backend-api/codex/alpha/search";
const LIMIT: usize = 4 * 1024 * 1024;
/// Both attempts of one page read together.
const FETCH_WAIT: Duration = Duration::from_secs(30);
/// The original leaves a search to the caller's own limit; a stuck one still ends.
const SEARCH_WAIT: Duration = Duration::from_secs(120);
const RENEW: &str = "ChatGPT sign-in needs to be renewed";

/// A `WebError`: what the model reads, and the code that picks the next reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebFailure {
    pub code: &'static str,
    pub message: String,
}
fn fail(code: &'static str, message: impl Into<String>) -> WebFailure {
    WebFailure {
        code,
        message: message.into(),
    }
}

fn network(error: &reqwest::Error) -> bool {
    error.is_connect() || error.is_timeout() || error.is_request() || error.is_body()
}

/// `authFailureMessage` (http-failure.js:77–87).
fn access(status: u16, headers: &HeaderMap, body: &[u8]) -> Option<(Kind, String)> {
    let raw = String::from_utf8_lossy(body);
    let json = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    let kind = match failure::body_message(&json)
        .or(Some(raw.as_ref()))
        .and_then(failure::restriction)
    {
        Some(kind) => kind,
        None if status == 401 => Kind::SignIn,
        None if status == 403 && failure::blocked(headers, &raw) => Kind::Blocked,
        None if status == 403 => Kind::AccessDenied,
        None => return None,
    };
    let message = match kind {
        Kind::SignIn => RENEW.to_owned(),
        kind => kind.advice("en")?,
    };
    Some((kind, message))
}

fn refused(tool: &str, status: u16, headers: &HeaderMap, body: &[u8]) -> WebFailure {
    let fetch = tool == tools::FETCH;
    match access(status, headers, body) {
        Some((Kind::SignIn, message)) => fail("WEB_PROVIDER_CREDENTIAL_MISSING", message),
        Some((Kind::DeviceLimit | Kind::PurchaseLimit, message)) if fetch => {
            fail("WEB_PERMISSION_DENIED", message)
        }
        Some((_, message)) => fail("WEB_PROVIDER_ERROR", message),
        None => fail(
            "WEB_PROVIDER_ERROR",
            format!(
                "Codex {} request failed (HTTP {status})",
                if fetch { "webpage" } else { "search" }
            ),
        ),
    }
}

impl Subscription {
    async fn web_access(&self) -> Result<Access, WebFailure> {
        self.accounts.active().await.map_err(|error| match error {
            AccountError::SignedOut => fail(
                "WEB_PROVIDER_CREDENTIAL_MISSING",
                "ChatGPT subscription is not signed in",
            ),
            AccountError::Expired => fail("WEB_PROVIDER_CREDENTIAL_MISSING", RENEW),
            AccountError::Network => fail(
                "WEB_FETCH_NETWORK_ERROR",
                "Could not read ChatGPT subscription sign-in",
            ),
            _ => fail(
                "WEB_FETCH_INTERNAL_ERROR",
                "Could not read ChatGPT subscription sign-in",
            ),
        })
    }

    async fn web_post(
        &self,
        account: &Access,
        body: &Value,
    ) -> Result<(u16, HeaderMap, Vec<u8>), reqwest::Error> {
        let mut response = self
            .client
            .post(URL)
            .bearer_auth(&account.token)
            .header("chatgpt-account-id", &account.account_id)
            .header("accept", "application/json")
            .header("originator", "pi")
            .header("user-agent", USER_AGENT)
            .json(body)
            .send()
            .await?;
        let mut bytes = Vec::new();
        // A body past the limit stays cut off, and then does not parse.
        while bytes.len() <= LIMIT
            && let Some(chunk) = response.chunk().await?
        {
            bytes.extend_from_slice(&chunk);
        }
        Ok((
            response.status().as_u16(),
            response.headers().clone(),
            bytes,
        ))
    }

    pub async fn web_search(
        &self,
        query: &str,
        session: &str,
        model: &str,
    ) -> Result<Value, WebFailure> {
        let attempt = self.evidence.start(Area::Search);
        let result = self.search(query, session, model).await;
        match &result {
            Ok(_) => attempt.finish(true),
            Err(failure) => attempt.fail(failure.code, None),
        }
        result
    }

    async fn search(&self, query: &str, session: &str, model: &str) -> Result<Value, WebFailure> {
        let prefs = self.tool_settings();
        let mode = prefs["searchMode"].as_str().unwrap_or("live");
        if mode == "disabled" {
            return Err(fail(
                "WEB_PROVIDER_UNAVAILABLE",
                "Codex search is disabled in subscription settings",
            ));
        }
        let account = self.web_access().await?;
        let body = tools::search_command(query, session, model, mode);
        let broken = || fail("WEB_PROVIDER_ERROR", "Codex search request failed");
        let work = async {
            for attempt in 0..2 {
                let (status, headers, bytes) =
                    self.web_post(&account, &body).await.map_err(|_| broken())?;
                if (200..300).contains(&status) {
                    let value = serde_json::from_slice(&bytes).map_err(|_| {
                        fail(
                            "WEB_PROVIDER_ERROR",
                            "Codex returned an unreadable search response",
                        )
                    })?;
                    return tools::filtered_search(&value, &prefs["searchDomains"]).ok_or_else(
                        || {
                            fail(
                                "WEB_PROVIDER_ERROR",
                                "Codex returned a malformed search response",
                            )
                        },
                    );
                }
                if attempt > 0
                    || !matches!(status, 500 | 502 | 503 | 504)
                    || access(status, &headers, &bytes).is_some()
                {
                    return Err(refused(tools::SEARCH, status, &headers, &bytes));
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            Err(broken())
        };
        tokio::time::timeout(SEARCH_WAIT, work)
            .await
            .unwrap_or_else(|_| Err(broken()))
    }

    pub async fn web_fetch(
        &self,
        url: &str,
        session: &str,
        model: &str,
    ) -> Result<Value, WebFailure> {
        let attempt = self.evidence.start(Area::Search);
        let result = self.read_page(url, session, model).await;
        match &result {
            Ok(_) => attempt.finish(true),
            Err(failure) => attempt.fail(failure.code, None),
        }
        result
    }

    async fn read_page(&self, url: &str, session: &str, model: &str) -> Result<Value, WebFailure> {
        let url = tools::http(url).ok_or_else(|| {
            fail(
                "WEB_INVALID_URL",
                "Codex webpage reading requires an HTTP or HTTPS URL without credentials",
            )
        })?;
        let account = self.web_access().await?;
        let body = tools::fetch_command(url.as_str(), session, model);
        let work = async {
            let mut attempt = 0;
            loop {
                attempt += 1;
                let (status, headers, bytes) =
                    self.web_post(&account, &body).await.map_err(|error| {
                        fail(
                            if network(&error) {
                                "WEB_FETCH_NETWORK_ERROR"
                            } else {
                                "WEB_FETCH_INTERNAL_ERROR"
                            },
                            "Codex webpage request failed",
                        )
                    })?;
                let retry = if (200..300).contains(&status) {
                    let value = serde_json::from_slice(&bytes).map_err(|_| {
                        fail(
                            "WEB_PROVIDER_ERROR",
                            "Codex returned an unreadable webpage response",
                        )
                    })?;
                    match tools::page(&value) {
                        Page::Read(page) => return Ok(page),
                        Page::Transient if attempt == 1 => true,
                        page => return Err(unreadable(&page, &url)),
                    }
                } else {
                    attempt == 1
                        && matches!(status, 500 | 502 | 503 | 504)
                        && access(status, &headers, &bytes).is_none()
                };
                if !retry {
                    return Err(refused(tools::FETCH, status, &headers, &bytes));
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        };
        tokio::time::timeout(FETCH_WAIT, work)
            .await
            .unwrap_or_else(|_| Err(fail("WEB_FETCH_TIMEOUT", "Codex webpage request timed out")))
    }
}

fn unreadable(page: &Page, url: &url::Url) -> WebFailure {
    match page {
        Page::TimedOut => fail(
            "WEB_FETCH_TIMEOUT",
            "Codex webpage service timed out fetching this page. Try another page, or change the webpage provider in settings.",
        ),
        Page::Refused => fail("WEB_PERMISSION_DENIED", "Codex webpage access was refused"),
        Page::Inaccessible if learn_markdown(url) => fail(
            "WEB_PROVIDER_ERROR",
            "Codex could not open the Microsoft Learn Markdown URL. Remove only the accept=text/markdown parameter and try again.",
        ),
        _ => fail(
            "WEB_PROVIDER_ERROR",
            "Codex could not read this webpage. Try another page, or change the webpage provider in settings.",
        ),
    }
}

fn learn_markdown(url: &url::Url) -> bool {
    let mut accept = url.query_pairs().filter(|(key, _)| key == "accept");
    url.host_str() == Some("learn.microsoft.com")
        && accept
            .next()
            .is_some_and(|(_, value)| value == "text/markdown")
        && accept.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    // tests/codex-fetch.test.mjs and tests/codex-search.test.mjs: codes pick the next reader.
    #[test]
    fn refusals_name_their_reason_and_only_limits_stop_the_reading_order() {
        let mut html = HeaderMap::new();
        html.insert("content-type", HeaderValue::from_static("text/html"));
        html.insert("server", HeaderValue::from_static("cloudflare"));
        let none = HeaderMap::new();
        let limit = br#"{"error":{"message":"Device limit reached."}}"#;
        for (status, headers, body, fetch, search) in [
            (
                401,
                &none,
                &b""[..],
                "WEB_PROVIDER_CREDENTIAL_MISSING",
                "WEB_PROVIDER_CREDENTIAL_MISSING",
            ),
            (
                403,
                &none,
                b"{}",
                "WEB_PROVIDER_ERROR",
                "WEB_PROVIDER_ERROR",
            ),
            (
                403,
                &html,
                b"<html>",
                "WEB_PROVIDER_ERROR",
                "WEB_PROVIDER_ERROR",
            ),
            (
                403,
                &none,
                limit,
                "WEB_PERMISSION_DENIED",
                "WEB_PROVIDER_ERROR",
            ),
            (451, &none, b"", "WEB_PROVIDER_ERROR", "WEB_PROVIDER_ERROR"),
        ] {
            assert_eq!(
                refused(tools::FETCH, status, headers, body).code,
                fetch,
                "{status}"
            );
            assert_eq!(
                refused(tools::SEARCH, status, headers, body).code,
                search,
                "{status}"
            );
        }
        assert_eq!(
            refused(tools::FETCH, 451, &none, b"").message,
            "Codex webpage request failed (HTTP 451)"
        );
        assert_eq!(refused(tools::SEARCH, 401, &none, b"").message, RENEW);
        let messages = [&none, &html].map(|h| refused(tools::FETCH, 403, h, b"").message);
        assert_ne!(messages[0], messages[1]);
    }

    #[test]
    fn unreadable_pages_say_what_to_do() {
        let learn = |raw: &str| {
            unreadable(&Page::Inaccessible, &raw.parse().unwrap())
                .message
                .contains("Microsoft Learn")
        };
        assert!(learn("https://learn.microsoft.com/a?accept=text/markdown"));
        assert!(!learn(
            "https://learn.microsoft.com/a?accept=text/markdown&accept=x"
        ));
        assert!(!learn("https://example.org/a?accept=text/markdown"));
        let page: url::Url = "https://example.org".parse().unwrap();
        assert_eq!(
            unreadable(&Page::Refused, &page).code,
            "WEB_PERMISSION_DENIED"
        );
        assert_eq!(unreadable(&Page::TimedOut, &page).code, "WEB_FETCH_TIMEOUT");
        assert_eq!(
            unreadable(&Page::Transient, &page).code,
            "WEB_PROVIDER_ERROR"
        );
    }
}
