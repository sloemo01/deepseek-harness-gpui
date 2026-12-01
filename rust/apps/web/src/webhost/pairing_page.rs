use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use dsh_client_remote_connection::units::u134b::{PairingRecovery, render_pairing_script};

use super::WebHostState;

#[derive(Clone)]
pub(super) struct Document;

pub(super) const CONTENT_SECURITY_POLICY: &str = concat!(
    "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; ",
    "form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
);

pub(super) fn document(method: &Method) -> Response<Body> {
    let mut response = (
        StatusCode::UNAUTHORIZED,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        if method == Method::HEAD {
            ""
        } else {
            include_str!("pairing_page.html")
        },
    )
        .into_response();
    response.extensions_mut().insert(Document);
    response
}

pub(super) async fn script(
    State(state): State<Arc<WebHostState>>,
    request: Request<Body>,
) -> Response<Body> {
    let (Some(admission), Some(pairing)) = (state.admission(), state.pairing()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let target = request
        .uri()
        .path_and_query()
        .map_or("/", |value| value.as_str());
    if !admission.is_trusted(request.method(), target, request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let body = match *request.method() {
        Method::GET => render_pairing_script(PairingRecovery {
            request_ttl_ms: pairing.request_ttl_ms(),
            poll_interval_ms: pairing.poll_interval_ms(),
            ..PairingRecovery::default()
        }) + include_str!("pairing_token.js"),
        Method::HEAD => String::new(),
        _ => {
            return (
                StatusCode::METHOD_NOT_ALLOWED,
                [(header::ALLOW, "GET, HEAD")],
            )
                .into_response();
        }
    };
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}
