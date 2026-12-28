//! `/open-in-app/apps` and `/open-in-app/open`: the open-in-app Host routes
//! (`@deepseek-ai/dsh-host-open-in-app`) the browser package addresses, over
//! the installed entries of the open-in-app catalog.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{Method, Request, Response, StatusCode};
use axum::response::IntoResponse;
use serde_json::{Value, json};

use super::WebHostState;
use super::present_api::{authorize, json_response, text};

/// Route path serving the installed application ids.
pub const APPS_PATH: &str = "/open-in-app/apps";
/// Route path launching one application on one directory.
pub const OPEN_PATH: &str = "/open-in-app/open";
/// Open-route request bodies are tiny JSON objects.
const OPEN_BODY_LIMIT: usize = 8 * 1024;

/// `GET /open-in-app/apps`: `{ apps: string[] }`, catalog ids in menu order.
pub async fn apps(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    if parts.method != Method::GET {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    json_response(apps_payload(&crate::directory_apps::applications().await))
}

/// The apps-route payload from `applications()` rows.
pub(crate) fn apps_payload(rows: &Value) -> Value {
    let ids = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    json!({ "apps": ids })
}

/// `POST /open-in-app/open` with `{ app, path }`: launch `app` on `path`.
pub async fn open(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    if parts.method != Method::POST {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let Ok(bytes) = to_bytes(body, OPEN_BODY_LIMIT).await else {
        return text(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large.");
    };
    let Some((app, path)) = open_payload(&bytes) else {
        return text(StatusCode::BAD_REQUEST, "Expected a JSON object with string app and path.");
    };
    match crate::directory_apps::open(&path, &app).await {
        Ok(()) => json_response(json!({ "ok": true })),
        Err(error) => (StatusCode::UNPROCESSABLE_ENTITY, error).into_response(),
    }
}

/// Validate one open-route body: a JSON object with string `app` and `path`.
pub(crate) fn open_payload(bytes: &[u8]) -> Option<(String, String)> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    Some((value.get("app")?.as_str()?.to_owned(), value.get("path")?.as_str()?.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_payload_lists_catalog_ids_in_order() {
        let rows = json!([{"id": "vscode", "name": "vscode"}, {"id": "finder"}]);
        assert_eq!(apps_payload(&rows), json!({"apps": ["vscode", "finder"]}));
        assert_eq!(apps_payload(&json!(null)), json!({"apps": []}));
    }

    #[test]
    fn open_payload_requires_string_app_and_path() {
        assert_eq!(
            open_payload(br#"{"app":"vscode","path":"/w"}"#),
            Some(("vscode".into(), "/w".into()))
        );
        assert_eq!(open_payload(br#"{"app":1,"path":"/w"}"#), None);
        assert_eq!(open_payload(b"[]"), None);
    }
}
