//! Authenticated raw-byte file upload route adapter.
//!
//! The route behavior itself lives in `dsh-client-file-upload`; this module only
//! adapts Axum's authenticated HTTP request/response and streaming body without
//! buffering the upload in the web server.

use std::sync::Arc;

use super::WebHostState;
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind, WebServer,
    WebServerError, owner_resource,
};
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Request, Response, StatusCode};
use axum::response::IntoResponse;
use dsh_client_file_upload::units::u167a::{
    FILE_UPLOAD_PATH, FileUploadIntake, UploadHttpRequest, byte_stream_from_bytes,
    handle_file_upload_http,
};
use futures::StreamExt;

/// Serves uploads on a desktop Host's webserver, whose general `/api` handler
/// takes JSON only. `uploads` is read for each request, since the Session
/// backend is built after its routes; until it is there the answer is 503.
/// The route stays for the life of the server.
pub fn register(
    server: &WebServer,
    uploads: impl Fn() -> Option<Arc<dyn FileUploadIntake>> + Send + Sync + 'static,
) -> Result<(), WebServerError> {
    let uploads = Arc::new(uploads);
    let guard = server.register_handler_resource(WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: FILE_UPLOAD_PATH.to_owned(),
        resource: owner_resource(move |request| {
            let uploads = uploads.clone();
            async move {
                let Some(uploads) = uploads() else {
                    return WebResponse::text(503, "Sessions are not ready.")
                        .header("cache-control", "no-store");
                };
                let Ok(url) = reqwest::Url::parse(&request.url) else {
                    return WebResponse::text(400, "invalid request URL");
                };
                let body = byte_stream_from_bytes(request.body.into());
                let mut upload = UploadHttpRequest::new(request.method, url, body);
                for (name, value) in request.headers {
                    upload = upload.header(&name, value);
                }
                let answer = handle_file_upload_http(uploads.as_ref(), upload).await;
                answer
                    .headers
                    .iter()
                    .fold(WebResponse::new(answer.status, answer.body), |response, (name, value)| {
                        response.header(name, value)
                    })
            }
        }),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
    })?;
    std::mem::forget(guard);
    Ok(())
}

/// Handle the exact authenticated upload route before generic unary `/api` dispatch.
pub async fn handle(
    State(state): State<Arc<WebHostState>>,
    request: Request<Body>,
) -> Response<Body> {
    let (parts, body) = request.into_parts();
    let target = parts
        .uri
        .path_and_query()
        .map(|value| value.as_str().to_owned())
        .unwrap_or_else(|| parts.uri.path().to_owned());
    let Some(admission) = state.admission().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(uploads) = state.file_uploads().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !admission.is_trusted(&parts.method, &target, &parts.headers) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if let Err(response) = admission
        .authenticate_api(&parts.method, &target, &parts.headers)
        .await
    {
        return response;
    }

    // The JavaScript Request object carries an absolute URL. Only its query is
    // behavior-bearing here, so the loopback authority is a deterministic parse
    // carrier rather than a trust decision (trusted Host admission ran above).
    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|value| value.as_str())
        .unwrap_or(FILE_UPLOAD_PATH);
    let url = match reqwest::Url::parse(&format!("http://webhost.invalid{path_and_query}")) {
        Ok(url) => url,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid request URL").into_response(),
    };
    let headers = parts
        .headers
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_ascii_lowercase(), value.to_owned()))
        })
        .collect();
    let body = Box::pin(body.into_data_stream().map(|item| {
        item.map_err(|error| {
            dsh_client_file_upload::units::u167a::error::ByteStreamError::new(error)
        })
    }));
    let cancellation = dsh_client_file_upload::units::u167a::CancellationToken::new();
    struct CancelOnDrop(dsh_client_file_upload::units::u167a::CancellationToken);
    impl Drop for CancelOnDrop {
        fn drop(&mut self) {
            self.0.cancel();
        }
    }
    let _cancel_on_drop = CancelOnDrop(cancellation.clone());
    let mut request =
        UploadHttpRequest::new(parts.method.as_str(), url, body).with_signal(cancellation);
    request.headers = headers;
    let response = handle_file_upload_http(uploads.as_ref(), request).await;

    let mut out = Response::new(Body::from(response.body));
    *out.status_mut() =
        StatusCode::from_u16(response.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in response.headers {
        if let (Ok(name), Ok(value)) = (
            name.parse::<axum::http::HeaderName>(),
            HeaderValue::from_str(&value),
        ) {
            out.headers_mut().insert(name, value);
        }
    }
    // Every response passes through the shell security middleware; content-type
    // defaults are deliberately absent for oracle empty/plain-text rejections.
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::webhost::admission::AdmissionController;
    use crate::webhost::{WebHostConfig, WebHostState, router};
    use async_trait::async_trait;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, header};
    use dsh_client_file_upload::units::u167a::{
        AttachmentId, FileAttachmentRef, FileUploadIntake, FileUploadReceiptId, FileUploadValue,
        HostUploadResult, ImageUploadValue, SessionId, UploadImageStreamRequest,
        UploadStreamRequest,
    };
    use dsh_host_authentication_token::units::u010c::{
        AuthenticationTokenRuntime, Config as AuthConfig, CredentialProviderFacade,
        InMemoryCredentialProvider, ProcessOwner,
    };
    use futures::StreamExt;
    use std::sync::Mutex;
    use tower::Service;
    use url::Url;

    struct CaptureUploads {
        bytes: Mutex<Vec<u8>>,
        name: Mutex<Option<String>>,
    }

    #[async_trait]
    impl FileUploadIntake for CaptureUploads {
        async fn upload_stream(
            &self,
            request: UploadStreamRequest,
        ) -> HostUploadResult<FileUploadValue> {
            assert_eq!(request.session_id, SessionId::from("s1"));
            *self.name.lock().unwrap() = request.name;
            let mut data = request.data;
            while let Some(chunk) = data.next().await {
                self.bytes.lock().unwrap().extend_from_slice(
                    &chunk.map_err(
                        dsh_client_file_upload::units::u167a::HostUploadError::exception,
                    )?,
                );
            }
            Ok(FileUploadValue {
                receipt_id: FileUploadReceiptId::new("receipt-1"),
                file: FileAttachmentRef {
                    attachment_id: AttachmentId::new("sha256:test"),
                    name: "notes & refs.pdf".into(),
                    bytes: 5,
                },
            })
        }

        async fn upload_image_stream(
            &self,
            _request: UploadImageStreamRequest,
        ) -> HostUploadResult<ImageUploadValue> {
            unreachable!("file upload does not use image intake")
        }
    }

    async fn fixture() -> (axum::Router, String, Arc<CaptureUploads>) {
        let config = WebHostConfig::ephemeral();
        let credentials = InMemoryCredentialProvider::default();
        let runtime = AuthenticationTokenRuntime::create(
            &ProcessOwner::new(),
            &credentials as &dyn CredentialProviderFacade,
            AuthConfig::default(),
        )
        .await
        .unwrap();
        let launch = runtime.entry_url("http://127.0.0.1:3080").unwrap().url;
        let launch = Url::parse(&launch).unwrap();
        let token = launch
            .query_pairs()
            .find(|(name, _)| name == "token")
            .map(|(_, value)| value.into_owned())
            .unwrap();
        let admission = AdmissionController::from_runtime(&config, runtime);
        let uploads = Arc::new(CaptureUploads {
            bytes: Mutex::new(Vec::new()),
            name: Mutex::new(None),
        });
        let state = WebHostState::with_admission_and_uploads(
            config,
            None,
            Some(admission),
            Some(uploads.clone()),
        )
        .unwrap();
        let mut router = router(state);
        let connect = Request::builder()
            .uri(format!("/connect?token={token}"))
            .header(header::HOST, "127.0.0.1:3080")
            .body(Body::empty())
            .unwrap();
        let connect = router.call(connect).await.unwrap();
        assert_eq!(connect.status(), StatusCode::FOUND);
        let cookie = connect
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .next()
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        (router, cookie, uploads)
    }

    #[tokio::test]
    async fn exact_upload_route_streams_bytes_and_returns_oracle_json() {
        let (mut router, cookie, uploads) = fixture().await;
        let response = router
            .call(
                Request::builder()
                    .method("POST")
                    .uri("/api/session/uploadFileBinary?sessionId=s1&name=notes+%26+refs.pdf")
                    .header(header::HOST, "127.0.0.1:3080")
                    .header(header::COOKIE, cookie)
                    .header(
                        header::CONTENT_TYPE,
                        "application/octet-stream; boundary=ignored",
                    )
                    .body(Body::from(&b"abc\x00\xff"[..]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/json; charset=utf-8"
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["ok"], true);
        assert_eq!(json["value"]["receiptId"], "receipt-1");
        assert_eq!(&uploads.bytes.lock().unwrap()[..], b"abc\x00\xff");
        assert_eq!(
            uploads.name.lock().unwrap().as_deref(),
            Some("notes & refs.pdf")
        );
    }

    #[tokio::test]
    async fn exact_upload_route_preserves_validation_rejections() {
        let (mut router, cookie, _uploads) = fixture().await;
        let response = router
            .call(
                Request::builder()
                    .method("POST")
                    .uri("/api/session/uploadFileBinary?sessionId=s1")
                    .header(header::HOST, "127.0.0.1:3080")
                    .header(header::COOKIE, cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("x"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(&body[..], b"content type must be application/octet-stream");
    }

    #[tokio::test]
    async fn the_desktop_host_takes_raw_bytes_from_an_admitted_window() {
        use dsh_host_webserver::units::u007c::{WebAdmission, WebPeer, WebResourceRequest};
        let config = serde_json::json!({ "host": "127.0.0.1", "port": 0, "tls": null });
        let server = WebServer::new(serde_json::from_value(config).unwrap()).unwrap();
        let uploads = Arc::new(CaptureUploads {
            bytes: Mutex::new(Vec::new()),
            name: Mutex::new(None),
        });
        let backend: Arc<std::sync::OnceLock<Arc<dyn FileUploadIntake>>> = Arc::default();
        let slot = backend.clone();
        register(&server, move || slot.get().cloned()).unwrap();
        assert!(server.has_named_route(FILE_UPLOAD_PATH));
        let post = || {
            server.serve_http(WebResourceRequest {
                method: "POST".into(),
                url: format!("http://x{FILE_UPLOAD_PATH}?sessionId=s1&name=a+b.pdf"),
                headers: vec![("content-type".into(), "application/octet-stream".into())],
                body: b"bytes".to_vec(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            })
        };
        assert_ne!(post().await.status, 200);

        let kind = Arc::new(Mutex::new("guest"));
        let shown = kind.clone();
        let _admit = server.on_authorize(Arc::new(move |_, _| {
            let principal_kind = Some((*shown.lock().unwrap()).to_owned());
            Some(WebAdmission::allow(Some(WebPeer { id: "window".into(), signal: Default::default(), principal_kind })))
        }));
        assert_eq!(post().await.status, 403);
        *kind.lock().unwrap() = "owner";
        assert_eq!(post().await.status, 503);
        assert!(uploads.bytes.lock().unwrap().is_empty());

        let _ = backend.set(uploads.clone());
        let answer = post().await;
        assert_eq!(answer.status, 200);
        let answer: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(answer["value"]["receiptId"], "receipt-1");
        assert_eq!(*uploads.bytes.lock().unwrap(), b"bytes");
        assert_eq!(uploads.name.lock().unwrap().as_deref(), Some("a b.pdf"));
    }
}
