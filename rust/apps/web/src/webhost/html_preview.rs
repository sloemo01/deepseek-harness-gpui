//! The frames that show workspace HTML files.
//!
//! The document is fixed and holds no workspace content: the client sends it
//! one page by message. Its own policy replaces the shell's, which a `blob:`
//! or `srcdoc` frame would inherit, and keeps the page in an opaque origin
//! even when the address is opened outside the client.

use std::sync::LazyLock;

use axum::body::Body;
use axum::http::{HeaderValue, Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use base64::Engine as _;
use sha2::{Digest as _, Sha256};

/// Runs the scripts of the page.
pub(super) const INTERACTIVE_PATH: &str = "/preview/html/interactive";
/// Shows the page without scripts or network resources.
pub(super) const STATIC_PATH: &str = "/preview/html/static";

const DOCUMENT: &str = include_str!("html_preview.html");

static INTERACTIVE_POLICY: HeaderValue = HeaderValue::from_static(
    "sandbox allow-scripts; default-src * data: blob: 'unsafe-inline' 'unsafe-eval'; \
     frame-ancestors 'self'",
);

/// Admits the document's own script by its hash and no other.
static STATIC_POLICY: LazyLock<HeaderValue> = LazyLock::new(|| {
    let script = DOCUMENT
        .split_once("<script>")
        .and_then(|(_, rest)| rest.split_once("</script>"))
        .map_or("", |(script, _)| script);
    let hash = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(script));
    HeaderValue::from_str(&format!(
        "sandbox allow-scripts; default-src 'none'; script-src 'sha256-{hash}'; \
         style-src 'unsafe-inline'; img-src data:; font-src data:; media-src data:; \
         form-action 'none'; base-uri 'none'; frame-ancestors 'self'"
    ))
    .expect("a policy of ASCII directives is a header value")
});

/// Marks a response whose policy is its own.
#[derive(Clone)]
pub(super) struct Policy(pub(super) HeaderValue);

pub(super) async fn handle(request: Request<Body>) -> Response<Body> {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let policy = if request.uri().path() == INTERACTIVE_PATH {
        INTERACTIVE_POLICY.clone()
    } else {
        STATIC_POLICY.clone()
    };
    let mut response = (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        DOCUMENT,
    )
        .into_response();
    response.extensions_mut().insert(Policy(policy));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_frames_are_sandboxed_without_the_application_origin() {
        for policy in [INTERACTIVE_POLICY.clone(), STATIC_POLICY.clone()] {
            let policy = policy.to_str().expect("ASCII policy");
            assert!(policy.starts_with("sandbox allow-scripts;"), "{policy}");
            assert!(policy.ends_with("frame-ancestors 'self'"), "{policy}");
            assert!(!policy.contains("allow-same-origin"), "{policy}");
        }
        assert!(
            !STATIC_POLICY
                .to_str()
                .expect("ASCII policy")
                .contains("script-src 'unsafe")
        );
    }
}
