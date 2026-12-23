//! Host routes for Session log export: registration paths, query validation,
//! and the exact Fetch responses the oracle produces.
//!
//! Ported from `packages/session-query/session-log-export/src/{index,routes}.ts`.
//! Both routes are registered through the Connection Fetch surface with
//! `methods: ['GET', 'HEAD']` and a buffered request body, so a wrong method is
//! answered by the Fetch bridge's own `404 not found` before either handler runs.

use crate::units::u030b::archive::{SessionLogZipEntry, session_log_zip_filename, write_zip};

/// Absolute registration path of the ZIP download route.
pub const SESSION_LOG_EXPORT_PATH: &str = "/api/session.export";
/// Browser-relative form of [`SESSION_LOG_EXPORT_PATH`].
pub const SESSION_LOG_EXPORT_ROUTE: &str = "api/session.export";
/// Absolute registration path of the Markdown copy route.
pub const SESSION_MARKDOWN_EXPORT_PATH: &str = "/api/session.markdown";
/// Browser-relative form of [`SESSION_MARKDOWN_EXPORT_PATH`].
pub const SESSION_MARKDOWN_EXPORT_ROUTE: &str = "api/session.markdown";

/// Content type a Fetch `Response` gives a string body.
const TEXT_CONTENT_TYPE: &str = "text/plain;charset=UTF-8";
/// Content type the Markdown copy route answers with.
const MARKDOWN_CONTENT_TYPE: &str = "text/markdown; charset=utf-8";
/// Content type of the ZIP download route.
const ZIP_CONTENT_TYPE: &str = "application/zip";

/// Refusal shared by both routes when `sessionId` is absent or empty.
pub const MISSING_SESSION_ID_TEXT: &str = "missing or invalid sessionId query parameter";
/// Refusal when the Session does not exist.
pub const SESSION_NOT_FOUND_TEXT: &str = "session not found";
/// Refusal when the ZIP route's injected services are absent.
pub const ZIP_UNAVAILABLE_TEXT: &str = "session log export is unavailable: missing session-query, session-persistence, or attachments service";
/// Refusal when the root log cannot be flushed or read.
pub const ZIP_READ_FAILED_TEXT: &str = "session log export failed to read the stored log";
/// Refusal when the Markdown route's injected service is absent.
pub const MARKDOWN_UNAVAILABLE_TEXT: &str = "session markdown export is unavailable: missing session-query service";
/// Refusal when the Markdown route cannot read the stored log.
pub const MARKDOWN_READ_FAILED_TEXT: &str = "session markdown export failed to read the stored log";
/// Answer of the Fetch bridge for a method the route did not register.
pub const WRONG_METHOD_TEXT: &str = "not found";

/// One export request as the Fetch surface presents it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportRequest {
    /// Upper-case HTTP method.
    pub method: String,
    /// Absolute request URL, query included.
    pub url: String,
}

impl ExportRequest {
    /// Construct a request for one method and URL.
    pub fn new(method: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            url: url.into(),
        }
    }

    /// Whether the request may reach a route handler.
    pub fn admits_method(&self) -> bool {
        self.method == "GET" || self.method == "HEAD"
    }
}

/// One export response before it reaches the socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response headers in insertion order.
    pub headers: Vec<(String, String)>,
    /// Response bytes; empty for a HEAD response.
    pub body: Vec<u8>,
}

impl ExportResponse {
    /// A plain-text response, carrying the content type Fetch assigns a string body.
    pub fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: vec![(
                "content-type".to_owned(),
                TEXT_CONTENT_TYPE.to_owned(),
            )],
            body: body.as_bytes().to_vec(),
        }
    }

    /// Add or replace one header.
    pub fn with_header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.set_header(name, value);
        self
    }

    /// Add or replace one header in place.
    pub fn set_header(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self
            .headers
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
        {
            Some(slot) => slot.1 = value,
            None => self.headers.push((name.to_owned(), value)),
        }
    }

    /// Read one header, case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Drop the body for a HEAD request while keeping the status and headers.
    pub fn into_head(mut self) -> Self {
        self.body.clear();
        self
    }

    /// Answer one request, dropping the body when the caller sent HEAD.
    pub fn for_method(self, method: &str) -> Self {
        if method == "HEAD" { self.into_head() } else { self }
    }
}

/// Validated ZIP request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipQuery {
    /// Root Session to export.
    pub session_id: String,
    /// Whether subagent descendant logs are included.
    pub include_descendants: bool,
}

/// Validated Markdown request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownQuery {
    /// Session to render as Markdown.
    pub session_id: String,
}

/// Read one query parameter exactly as `URLSearchParams.get` does: the first
/// occurrence, percent-decoded, with `+` meaning space.
pub fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?').map(|(_, query)| query)?;
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

/// Percent-decode one query component; malformed escapes are kept verbatim.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = (bytes[index + 1] as char).to_digit(16);
                let low = (bytes[index + 2] as char).to_digit(16);
                match (high, low) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Validate one ZIP request.
///
/// # Errors
/// Returns the 400 response the route answers with when `sessionId` is absent or
/// empty, or when `includeDescendants` is present but neither `true` nor `false`.
pub fn parse_zip_query(url: &str) -> Result<ZipQuery, ExportResponse> {
    let session_id = query_param(url, "sessionId").unwrap_or_default();
    let include_descendants = match query_param(url, "includeDescendants") {
        None => false,
        Some(value) if value == "true" => true,
        Some(value) if value == "false" => false,
        Some(_) => return Err(ExportResponse::text(400, MISSING_SESSION_ID_TEXT)),
    };
    if session_id.is_empty() {
        return Err(ExportResponse::text(400, MISSING_SESSION_ID_TEXT));
    }
    Ok(ZipQuery {
        session_id,
        include_descendants,
    })
}

/// Validate one Markdown request.
///
/// # Errors
/// Returns the 400 response the route answers with when `sessionId` is absent or empty.
pub fn parse_markdown_query(url: &str) -> Result<MarkdownQuery, ExportResponse> {
    let session_id = query_param(url, "sessionId").unwrap_or_default();
    if session_id.is_empty() {
        return Err(ExportResponse::text(400, MISSING_SESSION_ID_TEXT));
    }
    Ok(MarkdownQuery { session_id })
}

/// The successful Markdown copy response.
pub fn markdown_response(markdown: &str) -> ExportResponse {
    ExportResponse {
        status: 200,
        headers: vec![(
            "content-type".to_owned(),
            MARKDOWN_CONTENT_TYPE.to_owned(),
        )],
        body: markdown.as_bytes().to_vec(),
    }
}

/// The 404 answer for a Session neither live nor stored.
pub fn not_found_response() -> ExportResponse {
    ExportResponse::text(404, SESSION_NOT_FOUND_TEXT)
}

/// The 500 answer for a missing injected service on either route.
pub fn unavailable_response(markdown: bool) -> ExportResponse {
    ExportResponse::text(
        500,
        if markdown {
            MARKDOWN_UNAVAILABLE_TEXT
        } else {
            ZIP_UNAVAILABLE_TEXT
        },
    )
}

/// The 500 answer for a root log that could not be flushed or read.
pub fn read_failed_response(markdown: bool) -> ExportResponse {
    ExportResponse::text(
        500,
        if markdown {
            MARKDOWN_READ_FAILED_TEXT
        } else {
            ZIP_READ_FAILED_TEXT
        },
    )
}

/// The 404 answer the Fetch bridge gives a method the route did not register.
pub fn wrong_method_response() -> ExportResponse {
    ExportResponse::text(404, WRONG_METHOD_TEXT)
}

/// The successful ZIP download response for one root Session.
///
/// # Errors
/// Returns the 500 response the route answers with when the archive cannot be written.
pub fn zip_response(session_id: &str, entries: &[SessionLogZipEntry]) -> ExportResponse {
    match write_zip(entries) {
        Ok(body) => ExportResponse {
            status: 200,
            headers: vec![
                ("content-type".to_owned(), ZIP_CONTENT_TYPE.to_owned()),
                (
                    "content-disposition".to_owned(),
                    format!(
                        "attachment; filename=\"{}\"",
                        session_log_zip_filename(session_id)
                    ),
                ),
            ],
            body,
        },
        Err(_) => read_failed_response(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_paths_are_the_oracle_document_relative_forms() {
        assert_eq!(SESSION_LOG_EXPORT_PATH, "/api/session.export");
        assert_eq!(SESSION_LOG_EXPORT_ROUTE, "api/session.export");
        assert_eq!(SESSION_MARKDOWN_EXPORT_PATH, "/api/session.markdown");
        assert_eq!(SESSION_MARKDOWN_EXPORT_ROUTE, "api/session.markdown");
    }

    #[test]
    fn query_params_decode_percent_and_plus_like_url_search_params() {
        assert_eq!(
            query_param("http://h/api/session.export?sessionId=abc", "sessionId"),
            Some("abc".into())
        );
        assert_eq!(
            query_param("http://h/api/session.export?a=1&sessionId=x%2Dy+z", "sessionId"),
            Some("x-y z".into())
        );
        // A repeated parameter resolves to its first occurrence.
        assert_eq!(
            query_param("http://h/x?sessionId=one&sessionId=two", "sessionId"),
            Some("one".into())
        );
        // A bare name is present with an empty value.
        assert_eq!(
            query_param("http://h/x?includeDescendants", "includeDescendants"),
            Some(String::new())
        );
        assert_eq!(query_param("http://h/x", "sessionId"), None);
        // A malformed escape is kept verbatim rather than dropped.
        assert_eq!(query_param("http://h/x?s=%zz", "s"), Some("%zz".into()));
    }

    #[test]
    fn zip_query_validation_matches_the_oracle() {
        assert_eq!(
            parse_zip_query("http://h/api/session.export?sessionId=s-1").unwrap(),
            ZipQuery {
                session_id: "s-1".into(),
                include_descendants: false
            }
        );
        assert!(
            parse_zip_query("http://h/api/session.export?sessionId=s-1&includeDescendants=true")
                .unwrap()
                .include_descendants
        );
        for url in [
            "http://h/api/session.export",
            "http://h/api/session.export?sessionId=",
            "http://h/api/session.export?sessionId=s-1&includeDescendants=yes",
            "http://h/api/session.export?sessionId=s-1&includeDescendants",
        ] {
            let response = parse_zip_query(url).expect_err(url);
            assert_eq!(response.status, 400, "{url}");
            assert_eq!(response.body, MISSING_SESSION_ID_TEXT.as_bytes());
            assert_eq!(response.header("content-type"), Some(TEXT_CONTENT_TYPE));
        }
    }

    #[test]
    fn markdown_query_validation_matches_the_oracle() {
        assert_eq!(
            parse_markdown_query("http://h/api/session.markdown?sessionId=s-1").unwrap(),
            MarkdownQuery {
                session_id: "s-1".into()
            }
        );
        let response =
            parse_markdown_query("http://h/api/session.markdown").expect_err("no sessionId");
        assert_eq!(response.status, 400);
        assert_eq!(response.body, MISSING_SESSION_ID_TEXT.as_bytes());
    }

    #[test]
    fn a_successful_zip_answer_carries_the_oracle_headers() {
        let entries = crate::units::u030b::archive::session_log_zip_entries("log".into(), vec![]);
        let response = zip_response("s/1", &entries);
        assert_eq!(response.status, 200);
        assert_eq!(response.header("content-type"), Some("application/zip"));
        assert_eq!(
            response.header("content-disposition"),
            Some("attachment; filename=\"dsh-session-s_1.zip\"")
        );
        assert_eq!(&response.body[..4], b"PK\x03\x04");
    }

    #[test]
    fn head_and_wrong_method_answers_keep_the_status_and_drop_the_body() {
        let response = markdown_response("# Session").for_method("HEAD");
        assert_eq!(response.status, 200);
        assert_eq!(response.header("content-type"), Some(MARKDOWN_CONTENT_TYPE));
        assert!(response.body.is_empty());
        let wrong = wrong_method_response();
        assert_eq!(wrong.status, 404);
        assert_eq!(wrong.body, b"not found");
        assert!(!ExportRequest::new("POST", "/api/session.export").admits_method());
        assert!(ExportRequest::new("HEAD", "/api/session.markdown").admits_method());
    }

    #[test]
    fn stable_refusals_are_the_oracle_texts() {
        assert_eq!(
            unavailable_response(false).body,
            b"session log export is unavailable: missing session-query, session-persistence, or attachments service"
        );
        assert_eq!(
            unavailable_response(true).body,
            b"session markdown export is unavailable: missing session-query service"
        );
        assert_eq!(
            read_failed_response(false).body,
            b"session log export failed to read the stored log"
        );
        assert_eq!(
            read_failed_response(true).body,
            b"session markdown export failed to read the stored log"
        );
        assert_eq!(not_found_response().body, b"session not found");
    }
}
