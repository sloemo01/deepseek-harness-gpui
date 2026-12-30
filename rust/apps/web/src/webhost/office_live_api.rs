//! `POST /api/office-live`: the live Office preview of a Session workspace's
//! file. `op=open&sessionId&path` starts it, `op=call&id&q` sends one request to
//! its engine, `op=status&id` asks whether it is still there and `op=close&id`
//! ends it.
//!
//! An answer is the length of a JSON object as a little-endian u32, the object,
//! and the pixels of a picture.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use serde_json::{Map, Value, json};

use super::WebHostState;
use super::present_api::{authorize, text};
use crate::office_live::{self, Failure, SLOT};

pub const PATH: &str = "/api/office-live";

pub async fn handle(
    State(state): State<Arc<WebHostState>>,
    request: Request<Body>,
) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) = authorize(&state, &parts.method, &parts.uri, &parts.headers).await {
        return response;
    }
    let Some(backend) = state.backend().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if parts.method != Method::POST {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let query: HashMap<String, String> =
        url::form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
    let id = query.get("id").and_then(|id| id.parse::<u64>().ok());
    let enabled = crate::plugin_inventory::bundle_enabled(
        &backend.inventory_profile_dir(),
        office_live::BUNDLE,
    );
    let op = query.get("op").map(String::as_str);
    if op == Some("close") || !enabled {
        if let Some(id) = id {
            SLOT.close(id);
        }
        return reply(flag("off"), Vec::new());
    }
    match (op, id) {
        (Some("open"), _) => {
            let (Some(session), Some(path)) = (query.get("sessionId"), query.get("path")) else {
                return text(StatusCode::BAD_REQUEST, "Invalid file address.");
            };
            let Ok(file) = backend.workspace_document_path(session, path).await else {
                return text(StatusCode::NOT_FOUND, "File unavailable.");
            };
            let Some(format) = office_live::format(&file) else {
                return text(StatusCode::BAD_REQUEST, "Not an Office document.");
            };
            let opened = async {
                let (launch, missing) = office_live::prepare(&file, format).await?;
                let (id, mut answer) = SLOT.open(launch, office_live::LIMITS).await?;
                answer.head.insert("id".into(), id.into());
                answer.head.insert("missingFonts".into(), missing.into());
                Ok::<_, Failure>(answer)
            }
            .await;
            match opened {
                Ok(answer) => reply(answer.head, answer.pixels),
                Err(failure) => refused(failure),
            }
        }
        (Some("call"), Some(id)) => {
            let asked = query
                .get("q")
                .and_then(|asked| serde_json::from_str::<Value>(asked).ok());
            let Some(control) = asked.as_ref().and_then(office_live::control) else {
                return text(StatusCode::BAD_REQUEST, "Invalid request.");
            };
            match SLOT.call(id, control).await {
                Ok(answer) => reply(answer.head, answer.pixels),
                Err(failure) => refused(failure),
            }
        }
        (Some("status"), Some(id)) => {
            let head = if SLOT.alive(id) {
                Map::new()
            } else {
                flag("gone")
            };
            reply(head, Vec::new())
        }
        _ => text(StatusCode::BAD_REQUEST, "Invalid request."),
    }
}

fn flag(name: &str) -> Map<String, Value> {
    Map::from_iter([(name.to_owned(), json!(true))])
}

fn refused(failure: Failure) -> Response<Body> {
    let flagged = match failure {
        Failure::Gone => "gone",
        Failure::Unavailable | Failure::Refused | Failure::Failed => "failed",
    };
    reply(flag(flagged), Vec::new())
}

fn reply(head: Map<String, Value>, pixels: Vec<u8>) -> Response<Body> {
    let head = Value::Object(head).to_string().into_bytes();
    let mut body = Vec::with_capacity(4 + head.len() + pixels.len());
    body.extend((head.len() as u32).to_le_bytes());
    body.extend(head);
    body.extend(pixels);
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}
