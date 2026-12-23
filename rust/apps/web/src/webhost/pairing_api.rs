//! Anonymous pairing routes (`/pairing/request`, `/pairing/status`,
//! `/pairing/cancel`), ported from the oracle's `pairing-routes.ts`.
//! Admission is the trusted-host fence only; an approved ticket receives an
//! owner browser cookie.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use dsh_host_authentication_token::units::u010c::{ConnectionIndexRequest, RequestHeaders};
use serde_json::{Value, json};

use super::WebHostState;
use super::admission::headers_vec;
use crate::pairing::PollResult;

const MAX_BODY_BYTES: usize = 1024;

fn send(status: StatusCode, body: Value, extra: &[(header::HeaderName, String)]) -> Response<Body> {
    let mut response = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store");
    for (name, value) in extra {
        response = response.header(name, value);
    }
    response
        .body(Body::from(body.to_string()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn is_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

fn is_secret(value: &str) -> bool {
    value.len() == 43
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Handle one anonymous pairing operation.
pub async fn handle(
    State(state): State<Arc<WebHostState>>,
    Path(operation): Path<String>,
    request: Request<Body>,
) -> Response<Body> {
    let (Some(admission), Some(pairing)) = (state.admission().cloned(), state.pairing().cloned())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !matches!(operation.as_str(), "request" | "status" | "cancel") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(peer)| peer.ip().to_string());
    let (parts, body) = request.into_parts();
    if parts.method != Method::POST {
        return send(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({"status": "invalid"}),
            &[(header::ALLOW, "POST".to_owned())],
        );
    }
    let target = parts
        .uri
        .path_and_query()
        .map(|value| value.as_str().to_owned())
        .unwrap_or_else(|| parts.uri.path().to_owned());
    if !admission.is_trusted(&parts.method, &target, &parts.headers) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    let json_content = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"));
    if !json_content {
        return send(StatusCode::BAD_REQUEST, json!({"status": "invalid"}), &[]);
    }
    let Ok(bytes) = to_bytes(body, MAX_BODY_BYTES).await else {
        return send(
            StatusCode::PAYLOAD_TOO_LARGE,
            json!({"status": "invalid"}),
            &[(header::CONNECTION, "close".to_owned())],
        );
    };
    let input = serde_json::from_slice::<Value>(&bytes).ok().and_then(|value| {
        let object = value.as_object()?;
        if object.len() != 2 {
            return None;
        }
        let id = object.get("id")?.as_str()?.to_owned();
        let secret = object.get("secret")?.as_str()?.to_owned();
        (is_uuid(&id) && is_secret(&secret)).then_some((id, secret))
    });
    let Some((id, secret)) = input else {
        return send(StatusCode::BAD_REQUEST, json!({"status": "invalid"}), &[]);
    };
    let Some(authority) = authority_of(&parts.headers, admission.secure()) else {
        return send(StatusCode::BAD_REQUEST, json!({"status": "invalid"}), &[]);
    };
    if operation == "request" {
        // Plain-TCP listeners report the peer; the TLS listener does not.
        let source = peer;
        return match pairing.create(&authority, source, &id, &secret) {
            Some(ticket) => send(StatusCode::OK, ticket, &[]),
            None => send(StatusCode::TOO_MANY_REQUESTS, json!({"status": "busy"}), &[]),
        };
    }
    let mut headers = RequestHeaders::new();
    for (name, value) in headers_vec(&parts.headers) {
        headers.insert(name, value);
    }
    let index_request = ConnectionIndexRequest {
        headers,
        signal_aborted: false,
        socket_destroyed: false,
        method: Some(parts.method.as_str().to_owned()),
        url: Some(target),
    };
    let result = pairing.poll(&id, &secret, &authority, operation == "cancel", || {
        admission.issue_browser_cookie(&index_request)
    });
    match result {
        PollResult::Completed { set_cookie } => send(
            StatusCode::OK,
            json!({"status": "completed"}),
            &[(header::SET_COOKIE, set_cookie)],
        ),
        PollResult::Status(status) => {
            let code = match status {
                "slow-down" => StatusCode::TOO_MANY_REQUESTS,
                "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::OK,
            };
            send(code, json!({"status": status}), &[])
        }
    }
}

/// Origin the ticket is bound to, matching the oracle's `webServer.protocol`
/// plus the validated `Host` header.
fn authority_of(headers: &HeaderMap, secure: bool) -> Option<String> {
    let host = headers.get(header::HOST)?.to_str().ok()?;
    let url = reqwest::Url::parse(&format!(
        "{}//{host}",
        if secure { "https:" } else { "http:" }
    ))
    .ok()?;
    Some(url.origin().ascii_serialization())
}
