use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Query, Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use super::WebHostState;

#[derive(Deserialize)]
struct ImageQuery {
    document: String,
    path: String,
}

pub(super) async fn handle(State(state): State<Arc<WebHostState>>, request: Request) -> Response {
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
    let peer = match admission
        .authenticate_api(&parts.method, target, &parts.headers)
        .await
    {
        Ok(peer) => peer,
        Err(response) => return response,
    };
    if peer.gateway.principal.kind != dsh_api_gateway::units::u001::types::PrincipalKind::Owner {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(Query(query)) = Query::<ImageQuery>::try_from_uri(&parts.uri) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(backend) = state.backend() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match backend
        .plugin_market
        .image(&query.document, &query.path)
        .await
    {
        Ok(Some((media, body))) => Response::builder()
            .header(header::CONTENT_TYPE, media)
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::CONTENT_SECURITY_POLICY, "sandbox")
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(true) => StatusCode::PAYLOAD_TOO_LARGE.into_response(),
        Ok(None) | Err(false) => StatusCode::NOT_FOUND.into_response(),
    }
}
