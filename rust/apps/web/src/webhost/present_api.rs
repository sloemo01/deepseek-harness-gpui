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

/// Query values, plus `sessionId`, `seq` and, where asked, `index`.
fn changed_file(
    uri: &axum::http::Uri,
    indexed: bool,
) -> Option<(std::collections::HashMap<String, String>, String, u64, usize)> {
    let query: std::collections::HashMap<String, String> =
        url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()).into_owned().collect();
    let number = |name: &str| {
        coordinate(query.get(name).map(String::as_str)).filter(|value| *value <= 9_007_199_254_740_991)
    };
    let id = query.get("sessionId").filter(|id| !id.is_empty())?.clone();
    let seq = number("seq")? as u64;
    let index = if indexed { number("index")? as usize } else { 0 };
    Some((query, id, seq, index))
}

/// `GET /api/changes.summary`: the files one turn changed.
pub async fn changes_summary(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    if parts.method != Method::GET {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let Some((_, id, seq, _)) = changed_file(&parts.uri, false) else {
        return text(StatusCode::BAD_REQUEST, "Invalid change summary coordinates.");
    };
    let Some(changes) = state.backend().and_then(|backend| backend.workspace_changes()) else {
        return text(StatusCode::NOT_FOUND, "Change summary unavailable.");
    };
    changes.settle_session(&id).await;
    match changes.summary(&id, seq) {
        Some(mut summary) => {
            summary.snapshot = None;
            json_response(serde_json::to_value(summary).unwrap_or_default())
        }
        None => text(StatusCode::NOT_FOUND, "Change summary unavailable."),
    }
}

/// `GET /api/changes.diff`: one listed file before and after its turn.
pub async fn changes_diff(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    if parts.method != Method::GET {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let Some((_, id, seq, index)) = changed_file(&parts.uri, true) else {
        return text(StatusCode::BAD_REQUEST, "Invalid changed file coordinates.");
    };
    let Some(changes) = state.backend().and_then(|backend| backend.workspace_changes()) else {
        return text(StatusCode::NOT_FOUND, "Change comparison unavailable.");
    };
    match changes.diff(&id, seq, index, &Default::default()).await {
        Ok(Some(diff)) => json_response(serde_json::to_value(diff).unwrap_or_default()),
        Ok(None) => text(StatusCode::NOT_FOUND, "Change comparison unavailable."),
        Err(_) => text(StatusCode::INTERNAL_SERVER_ERROR, "Change comparison unavailable."),
    }
}

/// `GET|POST /api/changes.open`: handlers for, or the open/reveal of, one changed file.
pub async fn changes_open(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    if !matches!(parts.method, Method::GET | Method::POST) {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let query = url::form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes());
    let action = match query.into_owned().find(|(name, _)| name == "action") {
        None => FileAction::Open,
        Some((_, action)) if action == "open" => FileAction::Open,
        Some((_, action)) if action == "reveal" => FileAction::Reveal,
        Some(_) => return text(StatusCode::BAD_REQUEST, "Invalid file action."),
    };
    let Some((query, id, seq, index)) = changed_file(&parts.uri, true) else {
        return text(StatusCode::BAD_REQUEST, "Invalid changed file coordinates.");
    };
    if !present_host::available() {
        return text(StatusCode::CONFLICT, "Host desktop unavailable.");
    }
    let changes = state.backend().and_then(|backend| backend.workspace_changes());
    let Some(summary) = changes.and_then(|changes| changes.summary(&id, seq)) else {
        return text(StatusCode::NOT_FOUND, "Change summary unavailable.");
    };
    let Some(file) = summary.files.get(index) else {
        return text(StatusCode::NOT_FOUND, "Changed file not found in this summary.");
    };
    let root = std::path::Path::new(&summary.cwd);
    let Ok((path, _)) = crate::workspace_files::WorkspaceFilesHost::locate_file(root, &file.path) else {
        return text(StatusCode::NOT_FOUND, "Changed file unavailable.");
    };
    let Ok(path) = present_host::host_path(&path.to_string_lossy()) else {
        return text(StatusCode::UNPROCESSABLE_ENTITY, "Path has no verified Host path.");
    };
    if parts.method == Method::GET {
        return match present_host::applications(&path).await {
            Ok(list) => json_response(list),
            Err(_) => text(StatusCode::INTERNAL_SERVER_ERROR, "Changed file unavailable."),
        };
    }
    let application = query.get("application").map(String::as_str);
    match present_host::open(&path, action, application).await {
        Ok(()) => (StatusCode::NO_CONTENT, [(header::CACHE_CONTROL, "no-store")]).into_response(),
        Err(_) => text(StatusCode::INTERNAL_SERVER_ERROR, "Changed file unavailable."),
    }
}
