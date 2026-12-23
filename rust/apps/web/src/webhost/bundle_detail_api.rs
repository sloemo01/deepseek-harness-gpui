use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tracing::Instrument;

use super::WebHostState;

#[derive(Deserialize)]
struct Query {
    bundle: String,
    document: String,
    path: String,
}

#[tracing::instrument(name = "bundle_detail_file", level = "debug", skip_all)]
pub async fn handle(State(state): State<Arc<WebHostState>>, request: Request) -> Response {
    tracing::debug!("entered route");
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
    tracing::debug!("authenticating");
    let authentication = admission
        .authenticate_api(&parts.method, target, &parts.headers)
        .instrument(tracing::debug_span!("authenticate"))
        .await;
    tracing::debug!(
        authorized = authentication.is_ok(),
        "authentication finished"
    );
    if let Err(response) = authentication {
        return response;
    }
    let Ok(axum::extract::Query(query)) = axum::extract::Query::<Query>::try_from_uri(&parts.uri)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(manager) = state
        .backend()
        .and_then(|backend| backend.plugin_detail_manager())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let read = tracing::debug_span!("image_read");
    tracing::debug!("queued image read");
    let response = match tokio::task::spawn_blocking(move || {
        read.in_scope(|| {
            tracing::debug!("reading image");
            let result =
                manager.read_bundle_detail_image(&query.bundle, &query.document, &query.path);
            tracing::debug!("image read finished");
            result
        })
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
    };
    tracing::debug!(status = %response.status(), "returning response to HTTP server");
    response
}
