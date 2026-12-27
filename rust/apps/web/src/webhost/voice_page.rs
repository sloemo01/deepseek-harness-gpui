//! The document a native window runs a voice call in, and its script. The
//! browser client loads the same script into its own page.
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;

use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind, WebServer, WebServerError,
    resource,
};

use super::{WebHostState, security::APP_PERMISSIONS_POLICY};

pub(super) const PATH: &str = "/gpui/voice.html";
pub(super) const SCRIPT_PATH: &str = "/gpui/voice.js";

/// Marks the document, which alone may use the microphone.
#[derive(Clone)]
pub(super) struct Document;

pub(super) const CONTENT_SECURITY_POLICY: &str = concat!(
    "default-src 'none'; script-src 'self'; media-src data:; ",
    "form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
);

const PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>DSH voice</title></head>\
<body><script src=\"/gpui/voice.js\"></script></body></html>";
const SCRIPT: &str = concat!("(() => {\n", include_str!("voice_orb.js"), include_str!("voice_call.js"), "})()\n");

/// The media type and text of `path`, one of the two above.
fn content(path: &str) -> (&'static str, &'static str) {
    if path == SCRIPT_PATH {
        ("text/javascript; charset=utf-8", SCRIPT)
    } else {
        ("text/html; charset=utf-8", PAGE)
    }
}

/// Serve the page and its script from the desktop Host, to its window alone.
/// Both stay for as long as `server` does.
pub fn register(server: &WebServer) -> Result<(), WebServerError> {
    for path in [PATH, SCRIPT_PATH] {
        let guard = server.register_handler_resource(WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: path.to_owned(),
            resource: resource(move |request, _| async move {
                if !matches!(request.method.as_str(), "GET" | "HEAD") {
                    return WebResponse::empty(405).header("allow", "GET, HEAD");
                }
                let (kind, body) = content(path);
                WebResponse::new(200, body)
                    .header("content-type", kind)
                    .header("cache-control", "no-cache")
                    .header("content-security-policy", CONTENT_SECURITY_POLICY)
                    .header("permissions-policy", APP_PERMISSIONS_POLICY)
                    .header("referrer-policy", "no-referrer")
                    .header("x-content-type-options", "nosniff")
                    .header("x-frame-options", "DENY")
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        })?;
        std::mem::forget(guard);
    }
    Ok(())
}

pub(super) async fn handle(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let Some(admission) = state.admission() else { return StatusCode::NOT_FOUND.into_response() };
    let target = request.uri().path_and_query().map_or("/", |value| value.as_str());
    if !admission.is_trusted(request.method(), target, request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "GET, HEAD")]).into_response();
    }
    let script = request.uri().path() == SCRIPT_PATH;
    let (kind, body) = content(request.uri().path());
    let mut response = ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-cache")], body).into_response();
    if !script {
        response.extensions_mut().insert(Document);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::{WebAdmission, WebPeer, WebResourceRequest};

    /// The desktop Host has routes of its own, apart from the browser's.
    #[tokio::test]
    async fn the_desktop_host_serves_the_page_to_an_admitted_window_alone() {
        let config = serde_json::json!({ "host": "127.0.0.1", "port": 0, "tls": null });
        let server = WebServer::new(serde_json::from_value(config).unwrap()).unwrap();
        register(&server).unwrap();
        let request = |path: &str| WebResourceRequest {
            method: "GET".into(),
            url: path.into(),
            headers: vec![],
            body: vec![],
            signal: None,
            remote_addr: None,
            local_addr: None,
        };
        assert_ne!(server.serve_http(request(PATH)).await.status, 200);
        let peer = WebPeer { id: "window".into(), signal: Default::default(), principal_kind: None };
        let _admit = server.on_authorize(std::sync::Arc::new(move |_, _| Some(WebAdmission::allow(Some(peer.clone())))));
        let page = server.serve_http(request(PATH)).await;
        assert_eq!(page.status, 200);
        assert!(String::from_utf8(page.body).unwrap().contains(SCRIPT_PATH));
        let header = |name: &str| page.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
        assert_eq!(header("content-security-policy"), Some(CONTENT_SECURITY_POLICY));
        assert!(header("permissions-policy").unwrap().contains("microphone=(self)"));
        let script = server.serve_http(request(SCRIPT_PATH)).await;
        assert!(String::from_utf8(script.body).unwrap().contains("dshVoice"));
    }
}
