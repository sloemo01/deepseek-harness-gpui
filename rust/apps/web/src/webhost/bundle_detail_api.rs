use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::WebHostState;

#[derive(Deserialize)]
struct Query {
    bundle: String,
    document: String,
    path: String,
}

pub async fn handle(State(state): State<Arc<WebHostState>>, request: Request) -> Response {
    let (parts, _) = request.into_parts();
    let target = parts
        .uri
        .path_and_query()
        .map_or(parts.uri.path(), |value| value.as_str());
    let Some(admission) = state.admission() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !admission.is_trusted(&parts.method, target, &parts.headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Err(response) = admission
        .authenticate_api(&parts.method, target, &parts.headers)
        .await
    {
        return response;
    }
    let Ok(axum::extract::Query(query)) = axum::extract::Query::<Query>::try_from_uri(&parts.uri)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(manager) = state.backend().and_then(|backend| backend.plugin_manager()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::task::spawn_blocking(move || {
        manager.read_bundle_detail_image(&query.bundle, &query.document, &query.path)
    })
    .await
    {
        Ok(Ok(Some(image))) => Response::builder()
            .header(header::CONTENT_TYPE, image.media_type)
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::CONTENT_SECURITY_POLICY, "sandbox")
            .body(Body::from(image.body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Err(error)) if error.reason.as_str() == "too-large" => {
            StatusCode::PAYLOAD_TOO_LARGE.into_response()
        }
        Ok(Err(_)) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
