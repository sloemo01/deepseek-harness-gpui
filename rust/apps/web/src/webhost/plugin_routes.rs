//! HTTP dispatch to the booted profile's plugin route table.
//!
//! Plugins register exact, prefix, and Connection Fetch or RPC routes on the
//! profile's `webServer`. The host authenticates the caller with its own
//! admission controller and hands the admitted Peer to that table, which
//! enforces each route's policy. Upgrade routes (plugin WebSockets) are
//! admitted the same way and then switch protocols.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{Response, StatusCode};
use axum::response::IntoResponse;
use dsh_api_gateway::unary::DEFAULT_MAX_REQUEST_BODY_BYTES;
use dsh_host_webserver::units::u007c::{
    WebAuthRequest, WebGate, WebPeer, WebResourceRequest, WebServer, WebTransport,
};

use super::WebHostState;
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
        remote_addr: dsh_host::caller(&parts.extensions),
        local_addr: None,
    };
    super::assets::web_response(server.serve_admitted(request, peer).await).await
}

/// Let the plugins that listen to every web request see one that no plugin
/// route names; the request comes back when none of them answers it. Requests
/// to the host's own `/api` routes do not pass here.
pub(super) async fn offer(
    server: &WebServer,
    parts: Parts,
    body: Body,
) -> Result<Response<Body>, (Parts, Body)> {
    let Ok(body) = to_bytes(body, DEFAULT_MAX_REQUEST_BODY_BYTES).await else {
        return Ok((StatusCode::PAYLOAD_TOO_LARGE, "request body too large").into_response());
    };
    let request = WebResourceRequest {
        method: parts.method.as_str().to_owned(),
        url: parts
            .uri
            .path_and_query()
            .map_or_else(|| parts.uri.path().to_owned(), |value| value.as_str().to_owned()),
        headers: super::admission::headers_vec(&parts.headers),
        body: body.to_vec(),
        signal: None,
        remote_addr: dsh_host::caller(&parts.extensions),
        local_addr: None,
    };
    match server.run_request_hooks(&request).await {
        Some(response) => Ok(super::assets::web_response(response).await),
        None => Err((parts, Body::from(body))),
    }
}

/// Let the plugins that listen at `gate` see a request the host has admitted
/// for `peer`; their answer, if one refuses it.
pub(super) async fn refused(
    server: &WebServer,
    gate: WebGate,
    method: &axum::http::Method,
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
    body: &[u8],
    peer: Option<&WebPeer>,
    caller: Option<String>,
) -> Option<Response<Body>> {
    let request = WebResourceRequest {
        method: method.as_str().to_owned(),
        url: uri.path_and_query().map_or_else(|| uri.path().to_owned(), |value| value.as_str().to_owned()),
        headers: super::admission::headers_vec(headers),
        body: body.to_vec(),
        signal: None,
        remote_addr: caller,
        local_addr: None,
    };
    let response = server.pass_gate(gate, &request, peer).await?;
    Some(super::assets::web_response(response).await)
}

/// The plugin route table when this request asks to switch protocols at an
/// upgrade route of a plugin, which may lie below `/api` too.
pub(super) fn upgrade_owner(state: &WebHostState, parts: &Parts) -> Option<Arc<WebServer>> {
    if !dsh_host::is_upgrade(&parts.headers) {
        return None;
    }
    state.plugin_upgrade_owner(parts.uri.path()).cloned()
}

/// Switch protocols for one request whose path names a plugin upgrade route.
/// The caller is authenticated as for HTTP routes; the route's own rule then
/// decides whether that Peer, or an anonymous caller, may connect.
pub(super) async fn upgrade(
    admission: &AdmissionController,
    server: Arc<WebServer>,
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
    let facts = WebAuthRequest {
        headers: super::admission::headers_vec(request.headers()),
        method: Some(request.method().as_str().to_owned()),
        url: format!("http://x{target}"),
        transport: WebTransport::Upgrade,
        signal: None,
        socket_destroyed: false,
        remote_addr: dsh_host::caller(request.extensions()),
    };
    // One the route itself refuses gets its answer below, unseen by plugins.
    if server.has_gate(WebGate::Upgrade)
        && let Some(route) = server.upgrade_route(request.uri().path())
        && WebServer::admit_peer(&route.auth, &facts, peer.clone()).is_ok()
    {
        let (method, uri, headers) = (request.method(), request.uri(), request.headers());
        let caller = facts.remote_addr;
        if let Some(refused) = refused(&server, WebGate::Upgrade, method, uri, headers, &[], peer.as_ref(), caller).await {
            return refused;
        }
    }
    dsh_host::serve_admitted_webserver_upgrade(server, request, peer).await
}
