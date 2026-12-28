//! `GET /api/plugin-manager/index`: the install-time plugin index as the Host
//! wrote it. The Mac app reads the file; its browser version asks for it here.

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, Response, StatusCode, header};
use axum::response::IntoResponse;

use super::WebHostState;

pub(super) const PATH: &str = "/api/plugin-manager/index";

pub(super) async fn handle(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _) = request.into_parts();
    if let Err(response) = super::present_api::authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    let Some(backend) = state.backend().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    tokio::task::spawn_blocking(move || answer(&backend.inventory_profile_dir()))
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn answer(profile_dir: &Path) -> Response<Body> {
    match dsh_host_plugin_inventory::tier_index::read_binary(profile_dir) {
        Ok(Some(index)) => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")],
            index.to_vec(),
        )
            .into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::warn!("the plugin index cannot be read: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_plugin_inventory::tier_index::BINARY_FILE;

    #[tokio::test]
    async fn the_index_goes_out_as_the_host_wrote_it() {
        let profile = tempfile::tempdir().unwrap();
        assert_eq!(answer(profile.path()).status(), StatusCode::NOT_FOUND);
        std::fs::write(profile.path().join(BINARY_FILE), b"index bytes").unwrap();
        let response = answer(profile.path());
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = axum::body::to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(&body[..], b"index bytes");
    }
}
