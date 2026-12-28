//! `GET|HEAD /api/file?path=…`: one file of this computer, by its absolute path.
//! The original's page draws the pictures an answer names by their path from it.
//! Only the owner may ask; everyone else gets 403.

use std::sync::{Arc, OnceLock};

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, Response, StatusCode};
use axum::response::IntoResponse;
use dsh_api_session_controller::units::u003::remote::CancelToken;
use dsh_api_session_controller::units::u010b::media_references::{
    LocalMediaFileSystem, MediaRequest, MediaUrl, SessionMediaReferences, serve_file,
};
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind, WebServer,
    WebServerError, owner_resource,
};

use super::WebHostState;
use crate::backend::BrowserBackend;

pub const PATH: &str = SessionMediaReferences::PATH;

/// The answer to one request of the owner. A file larger than `max_bytes`
/// answers 413.
async fn answer(method: String, url: String, max_bytes: u64) -> WebResponse {
    if !SessionMediaReferences::METHODS.contains(&method.as_str()) {
        return WebResponse::text(404, "not found");
    }
    let request = MediaRequest { method, url: MediaUrl::new(url), signal: CancelToken::new() };
    match serve_file(&request, &LocalMediaFileSystem, max_bytes).await {
        Ok(file) => {
            let refusal = file.status >= 400 && file.body.is_some();
            let mut response = WebResponse::new(file.status, file.body.unwrap_or_default());
            if refusal {
                response = response.header("content-type", "text/plain;charset=UTF-8");
            }
            file.headers.into_iter().fold(response, |response, (name, value)| response.header(name, value))
        }
        Err(error) => {
            tracing::warn!(%error, "a file for the page was not read");
            WebResponse::empty(500)
        }
    }
}

/// Serves the address on a desktop Host's webserver for the life of the server.
/// The Session backend, which knows the size limit, is read for each request
/// since it is built after its routes; until it is there the answer is 503.
pub fn register(
    server: &WebServer,
    backend: Arc<OnceLock<Arc<BrowserBackend>>>,
) -> Result<(), WebServerError> {
    register_with(server, move || backend.get().map(|backend| backend.max_picture_bytes()))
}

fn register_with(
    server: &WebServer,
    max_bytes: impl Fn() -> Option<u64> + Send + Sync + 'static,
) -> Result<(), WebServerError> {
    let guard = server.register_handler_resource(WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: PATH.to_owned(),
        resource: owner_resource(move |request| {
            let max_bytes = max_bytes();
            async move {
                match max_bytes {
                    Some(max_bytes) => answer(request.method, request.url, max_bytes).await,
                    None => WebResponse::text(503, "Sessions are not ready.").header("cache-control", "no-store"),
                }
            }
        }),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
    })?;
    std::mem::forget(guard);
    Ok(())
}

/// The same address of the browser version.
pub async fn handle(State(state): State<Arc<WebHostState>>, request: Request<Body>) -> Response<Body> {
    let (parts, _body) = request.into_parts();
    if let Err(response) =
        super::present_api::authorize(&state, &parts.method, &parts.uri, &parts.headers).await
    {
        return response;
    }
    let Some(backend) = state.backend().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let response = answer(parts.method.to_string(), parts.uri.to_string(), backend.max_picture_bytes()).await;
    super::assets::web_response(response).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::{WebAdmission, WebPeer, WebResourceRequest};

    fn header<'a>(response: &'a WebResponse, name: &str) -> Option<&'a str> {
        response.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    #[tokio::test]
    async fn the_owner_reads_a_picture_by_its_path_and_a_guest_does_not() {
        let folder = tempfile::tempdir().unwrap();
        let picture = folder.path().join("a cat & é.png");
        std::fs::write(&picture, b"picture").unwrap();
        std::fs::write(folder.path().join("large.png"), b"more than eight").unwrap();
        let config = serde_json::json!({ "host": "127.0.0.1", "port": 0, "tls": null });
        let server = WebServer::new(serde_json::from_value(config).unwrap()).unwrap();
        let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = ready.clone();
        register_with(&server, move || seen.load(std::sync::atomic::Ordering::SeqCst).then_some(8)).unwrap();
        let kind = Arc::new(std::sync::Mutex::new("guest"));
        let shown = kind.clone();
        let _admit = server.on_authorize(Arc::new(move |_, _| {
            let principal_kind = Some((*shown.lock().unwrap()).to_owned());
            Some(WebAdmission::allow(Some(WebPeer { id: "p".into(), signal: Default::default(), principal_kind })))
        }));
        let ask = |method: &str, query: String| {
            server.serve_http(WebResourceRequest {
                method: method.into(),
                url: format!("http://127.0.0.1:1{PATH}{query}"),
                headers: Vec::new(),
                body: Vec::new(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            })
        };
        let query = |name: &str| {
            let path = folder.path().join(name);
            let pairs = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("path", path.to_str().unwrap())
                .finish();
            format!("?{pairs}")
        };
        let named = query("a cat & é.png");
        let refused = ask("GET", named.clone()).await;
        assert_eq!((refused.status, refused.body), (403, b"forbidden".to_vec()));
        *kind.lock().unwrap() = "owner";
        assert_eq!(ask("GET", named.clone()).await.status, 503);
        ready.store(true, std::sync::atomic::Ordering::SeqCst);

        // The page's address names no version, so it is sent on to the one that does.
        let sent_on = ask("GET", format!("{named}&load=3")).await;
        assert_eq!(sent_on.status, 302);
        assert_eq!(header(&sent_on, "cache-control"), Some("private, no-store"));
        let versioned = header(&sent_on, "location").unwrap().to_owned();
        let shown = ask("GET", versioned.clone()).await;
        assert_eq!((shown.status, shown.body.as_slice()), (200, &b"picture"[..]));
        assert_eq!(header(&shown, "content-type"), Some("image/png"));
        assert_eq!(header(&shown, "content-security-policy"), Some("sandbox; default-src 'none'"));
        assert_eq!(header(&shown, "x-content-type-options"), Some("nosniff"));
        let head = ask("HEAD", versioned).await;
        assert_eq!((head.status, head.body.len(), header(&head, "content-length")), (200, 0, Some("7")));

        for (query, status, body) in [
            (String::new(), 400, "missing path"),
            ("?path=cat.png".to_owned(), 400, "absolute path required"),
            (query("none.png"), 404, "not found"),
            (query(""), 403, "not a regular file"),
            (query("large.png"), 413, "file exceeds byte limit"),
        ] {
            let answer = ask("GET", query).await;
            assert_eq!((answer.status, String::from_utf8(answer.body.clone()).unwrap().as_str()), (status, body));
            assert_eq!(header(&answer, "content-type"), Some("text/plain;charset=UTF-8"));
        }
        assert_eq!(ask("POST", named).await.status, 404);
    }
}
