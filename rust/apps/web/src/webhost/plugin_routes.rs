//! HTTP dispatch to the booted profile's plugin route table.
//!
//! Plugins register exact, prefix, and Connection Fetch or RPC routes on the
//! profile's `webServer`. The host authenticates the caller with its own
//! admission controller and hands the admitted Peer to that table, which
//! enforces each route's policy. Upgrade routes (plugin WebSockets) are
//! admitted the same way and then switch protocols.

use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{Response, StatusCode};
use axum::response::IntoResponse;
use dsh_api_gateway::unary::DEFAULT_MAX_REQUEST_BODY_BYTES;
use dsh_host_webserver::units::u007c::{WebResourceRequest, WebServer};

use super::admission::AdmissionController;

/// Serve one request whose path names a plugin route. A request without a
/// valid credential reaches the table without a Peer, so anonymous routes
/// still answer and required routes answer 401.
pub(super) async fn serve(
    admission: &AdmissionController,
    server: &WebServer,
    parts: Parts,
    body: Body,
) -> Response<Body> {
    let target = parts
        .uri
        .path_and_query()
        .map(|value| value.as_str().to_owned())
        .unwrap_or_else(|| parts.uri.path().to_owned());
    let peer = admission
        .authenticate_api(&parts.method, &target, &parts.headers)
        .await
        .ok()
        .map(|peer| peer.web);
    let Ok(body) = to_bytes(body, DEFAULT_MAX_REQUEST_BODY_BYTES).await else {
        return (StatusCode::PAYLOAD_TOO_LARGE, "request body too large").into_response();
    };
    let request = WebResourceRequest {
        method: parts.method.as_str().to_owned(),
        url: target,
        headers: super::admission::headers_vec(&parts.headers),
        body: body.to_vec(),
        signal: None,
        remote_addr: None,
        local_addr: None,
    };
    super::assets::web_response(server.serve_admitted(request, peer).await, false).await
}

/// Switch protocols for one request whose path names a plugin upgrade route.
/// The caller is authenticated as for HTTP routes; the route's own rule then
/// decides whether that Peer, or an anonymous caller, may connect.
pub(super) async fn upgrade(
    admission: &AdmissionController,
    server: std::sync::Arc<WebServer>,
    request: axum::http::Request<Body>,
) -> Response<Body> {
    let target = request
        .uri()
        .path_and_query()
        .map(|value| value.as_str().to_owned())
        .unwrap_or_else(|| request.uri().path().to_owned());
    let peer = admission
        .authenticate_api(request.method(), &target, request.headers())
        .await
        .ok()
        .map(|peer| peer.web);
    dsh_host::serve_admitted_webserver_upgrade(server, request, peer).await
}
