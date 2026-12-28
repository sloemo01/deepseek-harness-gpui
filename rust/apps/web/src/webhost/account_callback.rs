//! `/oauth/callback`: the browser's return from DeepSeek Platform sign-in.
//!
//! The route sits outside admission because Platform navigates here
//! cross-site; the account attempt's state parameter authenticates it.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Method, Request, Response, StatusCode, header};
use rand::RngCore;

use super::WebHostState;
use crate::account_backend::CallbackReply;
use crate::backend::BrowserBackend;

/// Marks a response that carries its own content security policy.
#[derive(Clone)]
pub(super) struct Policy(pub HeaderValue);

pub(super) async fn handle(
    State(state): State<Arc<WebHostState>>,
    request: Request<Body>,
) -> Response<Body> {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let query = request.uri().query().unwrap_or_default();
    let get = request.method() == Method::GET;
    let answered = match state.backend() {
        Some(backend) => answer(backend, host, get, query).await,
        None => None,
    };
    answered.unwrap_or_else(|| {
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::NOT_FOUND;
        no_store(&mut response);
        response
    })
}

/// Answer the browser's return, or `None` when no attempt waits on this `host`.
pub(super) async fn answer(
    backend: &BrowserBackend,
    host: &str,
    get: bool,
    query: &str,
) -> Option<Response<Body>> {
    let response = Response::builder();
    let mut response = match backend.account.callback(host, get, query).await? {
        CallbackReply::Status(status) => response.status(status),
        CallbackReply::Empty => response.status(StatusCode::NO_CONTENT),
        CallbackReply::Completed(location) => response
            .status(StatusCode::FOUND)
            .header(header::LOCATION, location),
        CallbackReply::Failed { chinese } => return Some(failure_page(chinese)),
    }
    .body(Body::empty())
    .expect("static callback response");
    no_store(&mut response);
    Some(response)
}

/// `GET /api/account/avatar`: the signed-in profile picture, served from this
/// origin because the shell's content security policy admits no Platform images.
pub(super) async fn avatar(
    State(state): State<Arc<WebHostState>>,
    request: axum::extract::Request,
) -> Response<Body> {
    let (parts, _) = request.into_parts();
    let target = parts.uri.path();
    let refused = |status| {
        Response::builder()
            .status(status)
            .body(Body::empty())
            .expect("static avatar response")
    };
    let Some(admission) = state.admission() else {
        return refused(StatusCode::NOT_FOUND);
    };
    if !admission.is_trusted(&parts.method, target, &parts.headers) {
        return refused(StatusCode::FORBIDDEN);
    }
    match admission
        .authenticate_api(&parts.method, target, &parts.headers)
        .await
    {
        Ok(peer)
            if peer.gateway.principal.kind
                == dsh_api_gateway::units::u001::types::PrincipalKind::Owner => {}
        Ok(_) => return refused(StatusCode::FORBIDDEN),
        Err(response) => return response,
    }
    let picture = match state.backend() {
        Some(backend) => backend.account.avatar().await,
        None => None,
    };
    let Some((kind, bytes)) = picture else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::empty())
            .expect("static avatar response");
    };
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "sandbox")
        .body(Body::from(bytes))
        .expect("avatar response");
    no_store(&mut response);
    response
}

/// A page that closes the tab Platform returned to.
fn failure_page(chinese: bool) -> Response<Body> {
    let mut bytes = [0_u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    use base64::Engine as _;
    let nonce = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let (lang, message) = if chinese {
        ("zh-CN", "登录失败，请关闭此标签页并在原页面重试。")
    } else {
        (
            "en",
            "Sign-in failed. Close this tab and try again in the original tab.",
        )
    };
    let body = format!(
        "<!doctype html><html lang=\"{lang}\"><meta charset=\"utf-8\"><title>{message}</title>\
         <body><p>{message}</p><script nonce=\"{nonce}\">window.close()</script></body></html>"
    );
    let policy = format!("default-src 'none'; script-src 'nonce-{nonce}'; frame-ancestors 'none'");
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from(body))
        .expect("static callback page");
    no_store(&mut response);
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        response.extensions_mut().insert(Policy(policy));
    }
    response
}

fn no_store(response: &mut Response<Body>) {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}
