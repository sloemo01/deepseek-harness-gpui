//! `GET /api/workspace-file.pdf`: the page sizes of a Session workspace's PDF,
//! or with `page` and `scale` the image of one page, or with `text` the text
//! lines of one page. Word and PowerPoint files are converted first.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Method, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use serde_json::json;
use tokio::sync::Semaphore;

use super::WebHostState;
use super::present_api::{authorize, json_response, text};
use crate::office_preview;
use crate::pdf_preview::{self, PdfFailure};

/// Documents are read and drawn one at a time, which bounds their memory.
static DRAWING: Semaphore = Semaphore::const_new(1);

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
    if parts.method != Method::GET {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    let query: HashMap<String, String> =
        url::form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
    let (Some(session), Some(path)) = (query.get("sessionId"), query.get("path")) else {
        return text(StatusCode::BAD_REQUEST, "Invalid file address.");
    };
    let text_page = match query.get("text").map(|page| page.parse::<usize>()) {
        None => None,
        Some(Ok(page)) => Some(page),
        Some(Err(_)) => return text(StatusCode::BAD_REQUEST, "Invalid page."),
    };
    let page = match (query.get("page"), query.get("scale")) {
        (None, None) => None,
        (Some(page), Some(scale)) => match (page.parse::<usize>(), scale.parse::<f32>()) {
            (Ok(page), Ok(scale)) if scale.is_finite() && scale > 0.0 => Some((page, scale)),
            _ => return text(StatusCode::BAD_REQUEST, "Invalid page."),
        },
        _ => return text(StatusCode::BAD_REQUEST, "Invalid page."),
    };
    // The part of the page to draw, in pixels at `scale`.
    let part = match ["x", "y", "w", "h"].map(|key| query.get(key).map(|value| value.parse::<u32>())) {
        [None, None, None, None] => None,
        [Some(Ok(x)), Some(Ok(y)), Some(Ok(w)), Some(Ok(h))] => Some([x, y, w, h]),
        _ => return text(StatusCode::BAD_REQUEST, "Invalid page."),
    };
    let Ok(file) = backend.workspace_document_path(session, path).await else {
        return text(StatusCode::NOT_FOUND, "File unavailable.");
    };
    let document = match office_preview::format(&file) {
        None => None,
        Some(format) => match office_preview::convert(&file, format).await {
            Ok(document) => Some(document),
            Err(failure) => return refused(&format!("office-{}", failure.code()), ""),
        },
    };
    let file = document.as_ref().map_or(file, |document| document.pdf());
    let Ok(_turn) = DRAWING.acquire().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let drawn = tokio::task::spawn_blocking(move || match page {
        None if text_page.is_some() => {
            pdf_preview::page_text(&file, text_page.unwrap_or_default())
                .map(|lines| json_response(json!({ "lines": lines })))
        }
        None => pdf_preview::page_sizes(&file).map(|pages| {
            let fonts = document.map(|document| document.missing_fonts.clone());
            json_response(json!({ "pages": pages, "missingFonts": fonts.unwrap_or_default() }))
        }),
        Some((page, scale)) => part
            .map_or_else(
                || pdf_preview::page_image(&file, page, scale),
                |part| pdf_preview::page_region(&file, page, scale, part),
            )
            .map(|png| {
                (
                    [
                        (header::CONTENT_TYPE, "image/png"),
                        (header::CACHE_CONTROL, "no-store"),
                    ],
                    png,
                )
                    .into_response()
            }),
    })
    .await
    .unwrap_or_else(|error| Err(PdfFailure::Invalid(error.to_string())));
    drawn.unwrap_or_else(|failure| match failure {
        PdfFailure::Password => refused("password", ""),
        PdfFailure::Invalid(message) => refused("invalid", &message),
    })
}

fn refused(code: &str, message: &str) -> Response<Body> {
    let mut response = json_response(json!({ "code": code, "message": message }));
    *response.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
    response
}
