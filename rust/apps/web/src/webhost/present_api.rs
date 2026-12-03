//! `/api/present.host` and `/api/present.open`: native file actions for
//! presented files, ported from the oracle's `registerPresentOpen`.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use serde_json::Value;

use super::WebHostState;
use crate::present_host::{self, FileAction};

pub(super) fn text(status: StatusCode, body: &'static str) -> Response<Body> {
    (status, [(header::CACHE_CONTROL, "no-store")], body).into_response()
}

pub(super) fn json_response(value: Value) -> Response<Body> {
    Response::builder()
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(value.to_string()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn coordinate(value: Option<&str>) -> Option<i64> {
    value
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse().ok())
}

pub(super) async fn authorize(
    state: &Arc<WebHostState>,
    method: &Method,
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
) -> Result<(), Response<Body>> {
    let Some(admission) = state.admission().cloned() else {
        return Err(StatusCode::NOT_FOUND.into_response());
    };
    let target = uri
        .path_and_query()
        .map(|value| value.as_str().to_owned())
        .unwrap_or_else(|| uri.path().to_owned());
    if !admission.is_trusted(method, &target, headers) {
        return Err((StatusCode::FORBIDDEN, "forbidden").into_response());
    }
    admission
        .authenticate_api(method, &target, headers)
        .await
        .map(|_| ())
}

/// `GET /api/present.host`: serving-desktop metadata.
pub async fn host(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    if parts.method != Method::GET {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    json_response(present_host::desktop())
}

/// `GET|POST /api/present.open`: handlers for, or the open/reveal of, one
/// declared file addressed by Session event coordinates.
pub async fn open(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    let Some(backend) = state.backend().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !matches!(parts.method, Method::GET | Method::POST) {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let query: std::collections::HashMap<String, String> = parts
        .uri
        .query()
        .map(|query| {
            url::form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect()
        })
        .unwrap_or_default();
    let action = match query.get("action").map(String::as_str).unwrap_or("open") {
        "open" => FileAction::Open,
        "reveal" => FileAction::Reveal,
        _ => return text(StatusCode::BAD_REQUEST, "Invalid file action."),
    };
    let (Some(id), Some(seq), Some(index)) = (
        query.get("sessionId").filter(|id| !id.is_empty()),
        coordinate(query.get("seq").map(String::as_str)),
        coordinate(query.get("index").map(String::as_str)),
    ) else {
        return text(StatusCode::BAD_REQUEST, "Invalid Presented file coordinates.");
    };
    if !present_host::available() {
        return text(StatusCode::CONFLICT, "Host desktop unavailable.");
    }
    let path = match backend.presented_file_path(id, seq, index as usize).await {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(error) => {
            let missing = matches!(
                error.code.as_str(),
                "session/not-found" | "workspace-file/not-found" | "workspace-file/not-regular-file"
            );
            return text(
                if missing {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::INTERNAL_SERVER_ERROR
                },
                "Presented file unavailable.",
            );
        }
    };
    if parts.method == Method::GET {
        return match present_host::applications(&path).await {
            Ok(list) => json_response(list),
            Err(_) => text(StatusCode::INTERNAL_SERVER_ERROR, "Presented file unavailable."),
        };
    }
    let application = query.get("application").map(String::as_str);
    match present_host::open(&path, action, application).await {
        Ok(()) => Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::CACHE_CONTROL, "no-store")
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(_) => text(StatusCode::INTERNAL_SERVER_ERROR, "Presented file unavailable."),
    }
}
