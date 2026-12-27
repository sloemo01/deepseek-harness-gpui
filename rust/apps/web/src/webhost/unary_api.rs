//! Canonical unary `POST /api/<endpoint>` bridge.

use std::sync::Arc;

use super::WebHostState;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{HeaderValue, Request, Response, StatusCode, header};
use axum::response::IntoResponse;
use dsh_api_gateway::error::RemoteFailure as WireRemoteFailure;
use dsh_api_gateway::ids::RpcId;
use dsh_host_webserver::units::u007c::WebGate;
use dsh_api_gateway::unary::{
    API_PATH, DEFAULT_MAX_REQUEST_BODY_BYTES, RpcResult, ServerResponse, UnaryHttpRejection,
    check_unary_http, parse_body, parse_client_request,
};

fn rejection_response(rejection: UnaryHttpRejection) -> Response<Body> {
    let mut response = (
        StatusCode::from_u16(rejection.status()).unwrap(),
        rejection.body(),
    )
        .into_response();
    if rejection.closes_connection() {
        response
            .headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    response
}

fn wire_failure(failure: dsh_api_gateway::units::u001::error::RemoteFailure) -> WireRemoteFailure {
    WireRemoteFailure {
        code: failure.code,
        message: failure.message,
        details: failure.details,
    }
}

fn server_response(response: ServerResponse) -> Response<Body> {
    let (media_type, body) = response.encode().into_http();
    ([(header::CONTENT_TYPE, media_type)], body).into_response()
}

/// Reconciled unary path: root Connection envelopes and failure shapes are
/// parsed/framed here, while method dispatch is the canonical u001
/// TypertGatewayRuntime. No parallel REST or SSE protocol is introduced.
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
    let Some(gateway) = state.gateway().cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !admission.is_trusted(&parts.method, &target, &parts.headers) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    if let Some(server) = super::plugin_routes::upgrade_owner(&state, &parts) {
        return super::plugin_routes::upgrade(&admission, server, Request::from_parts(parts, body)).await;
    }
    if let Some(server) = state.plugin_route_owner(parts.uri.path()).cloned() {
        return super::plugin_routes::serve(&admission, &server, parts, body).await;
    }
    let peer = match admission
        .authenticate_api(&parts.method, &target, &parts.headers)
        .await
    {
        Ok(peer) => peer,
        Err(response) => return response,
    };
    let body = match state.plugin_gate(WebGate::Api) {
        Some(server) => {
            let Ok(bytes) = to_bytes(body, DEFAULT_MAX_REQUEST_BODY_BYTES).await else {
                return rejection_response(UnaryHttpRejection::PayloadTooLarge);
            };
            let refused = super::plugin_routes::refused(
                server, WebGate::Api, &parts.method, &parts.uri, &parts.headers, &bytes, Some(&peer.web),
                dsh_host::caller(&parts.extensions),
            );
            if let Some(refused) = refused.await {
                return refused;
            }
            Body::from(bytes)
        }
        None => body,
    };

    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let endpoint = match check_unary_http(
        API_PATH,
        parts.method.as_str(),
        parts.uri.path(),
        content_type,
    ) {
        Ok(endpoint) => endpoint.to_owned(),
        Err(rejection) => return rejection_response(rejection),
    };

    if let Some(length) = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        && length > DEFAULT_MAX_REQUEST_BODY_BYTES
    {
        return rejection_response(UnaryHttpRejection::PayloadTooLarge);
    }
    let bytes = match to_bytes(body, DEFAULT_MAX_REQUEST_BODY_BYTES + 1).await {
        Ok(bytes) if bytes.len() <= DEFAULT_MAX_REQUEST_BODY_BYTES => bytes,
        _ => return rejection_response(UnaryHttpRejection::PayloadTooLarge),
    };
    let body_json = match parse_body(&bytes) {
        Ok(value) => value,
        Err(rejection) => return rejection_response(rejection),
    };
    let request = match parse_client_request(&body_json, &endpoint) {
        Ok(request) => request,
        Err(response) => return server_response(response),
    };

    let result = gateway
        .invoke_carrier(
            &endpoint,
            &request.payload,
            peer.gateway.clone(),
            peer.gateway.signal.clone(),
        )
        .await;
    let result = match result {
        Ok(dsh_api_gateway::units::u001::host_api::CarrierUnaryResult::Value {
            value,
            attachments,
        }) => RpcResult::Ok {
            value: Some(value),
            attachments,
        },
        Ok(dsh_api_gateway::units::u001::host_api::CarrierUnaryResult::Absent) => RpcResult::Ok {
            value: None,
            attachments: Vec::new(),
        },
        Err(failure) => RpcResult::Err(wire_failure(failure)),
    };
    server_response(ServerResponse {
        rpc_id: RpcId::new_unchecked(request.rpc_id.as_str()),
        result,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Map, json};

    #[test]
    fn failure_conversion_preserves_wire_fields() {
        let mut details = Map::new();
        details.insert("endpoint".into(), json!("a/b"));
        let failure = wire_failure(
            dsh_api_gateway::units::u001::error::RemoteFailure::with_details(
                "gateway/test",
                "message",
                details,
            ),
        );
        assert_eq!(failure.code, "gateway/test");
        assert_eq!(failure.message, "message");
        assert_eq!(failure.details["endpoint"], json!("a/b"));
    }

    #[test]
    fn oversize_rejection_closes_connection() {
        let response = rejection_response(UnaryHttpRejection::PayloadTooLarge);
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(response.headers()[header::CONNECTION], "close");
    }
}

#[cfg(test)]
mod host_tests {
    use super::*;
    use crate::webhost::admission::AdmissionController;
    use crate::webhost::{WebHostConfig, WebHostState, router};
    use async_trait::async_trait;
    use axum::body::Body;
    use axum::http::header;
    use axum::http::{Request, StatusCode};
    use dsh_api_gateway::units::u001::gateway::{
        RegisteredRemoteMethod, RemoteMethodHandler, TypertGatewayDispatcher,
    };
    use dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime;
    use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
    use dsh_api_gateway::units::u001::types::{
        InvocationDescriptor, InvocationReceiver, TypertCodec,
    };
    use dsh_host_authentication_token::units::u010c::{
        AuthenticationTokenRuntime, Config as AuthConfig, CredentialProviderFacade,
        InMemoryCredentialProvider, ProcessOwner,
    };
    use dsh_host_webserver::units::u007c::{
        WebAuthPolicy, WebAuthenticationRule, WebCompression, WebServer, WebServerConfig, WebUpgradeRoute,
    };
    use serde_json::json;
    use tower::Service;
    use url::Url;

    struct Echo;

    #[async_trait]
    impl RemoteMethodHandler for Echo {
        async fn invoke(
            &self,
            _args: Vec<serde_json::Value>,
            _invocation: Arc<dsh_api_gateway::units::u001::gateway::GatewayInvocation>,
        ) -> Result<serde_json::Value, dsh_api_gateway::units::u001::error::RemoteFailure> {
            Ok(json!({"answer": 42}))
        }
    }

    struct Binary;

    #[async_trait]
    impl RemoteMethodHandler for Binary {
        async fn invoke(
            &self,
            _args: Vec<serde_json::Value>,
            _invocation: Arc<dsh_api_gateway::units::u001::gateway::GatewayInvocation>,
        ) -> Result<serde_json::Value, dsh_api_gateway::units::u001::error::RemoteFailure> {
            Ok(json!({"file":{"data":null}}))
        }

        async fn invoke_binary(
            &self,
            args: Vec<serde_json::Value>,
            invocation: Arc<dsh_api_gateway::units::u001::gateway::GatewayInvocation>,
        ) -> Result<
            (
                serde_json::Value,
                Vec<dsh_api_gateway::unary::RpcAttachment>,
            ),
            dsh_api_gateway::units::u001::error::RemoteFailure,
        > {
            Ok((
                self.invoke(args, invocation).await?,
                vec![dsh_api_gateway::unary::RpcAttachment {
                    path: vec![
                        dsh_api_gateway::unary::PathSegment::Key("file".into()),
                        dsh_api_gateway::unary::PathSegment::Key("data".into()),
                    ],
                    bytes: bytes::Bytes::from_static(b"abc\x00\xff"),
                }],
            ))
        }
    }

    fn gateway_runtime() -> Arc<TypertGatewayRuntime> {
        let mut dispatcher = TypertGatewayDispatcher::new();
        dispatcher.register(RegisteredRemoteMethod {
            descriptor: InvocationDescriptor {
                id: "test/echo".into(),
                service: "test".into(),
                namespace: "test".into(),
                method: "echo".into(),
                implementation: None,
                mode: None,
                invocation: InvocationReceiver::Direct,
                parameters: Vec::new(),
                uplink: None,
                cancellation: false,
                result: TypertCodec::SrcJson,
                scope: None,
            },
            resources: Vec::new(),
            handler: Arc::new(Echo),
        });
        dispatcher.register(RegisteredRemoteMethod {
            descriptor: InvocationDescriptor {
                id: "test/binary".into(),
                service: "test".into(),
                namespace: "test".into(),
                method: "binary".into(),
                implementation: None,
                mode: None,
                invocation: InvocationReceiver::Direct,
                parameters: Vec::new(),
                uplink: None,
                cancellation: false,
                result: TypertCodec::SrcJson,
                scope: None,
            },
            resources: Vec::new(),
            handler: Arc::new(Binary),
        });
        Arc::new(TypertGatewayRuntime::new(
            dispatcher,
            RemoteEventBroker::new(None),
        ))
    }

    async fn fixture() -> (axum::Router, String) {
        fixture_with_plugins(None).await
    }

    async fn fixture_with_plugins(plugins: Option<Arc<WebServer>>) -> (axum::Router, String) {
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
        let state =
            WebHostState::with_admission(config, Some(gateway_runtime()), Some(admission)).unwrap();
        if let Some(plugins) = plugins {
            state.install_plugin_routes(plugins);
        }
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
        (router, cookie)
    }

    fn rpc_request(path: &str, cookie: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(path)
            .header(header::HOST, "127.0.0.1:3080")
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).unwrap()))
            .unwrap()
    }

    /// Plugins put their WebSockets below `/api` as well as beside it.
    #[tokio::test]
    async fn plugin_connections_below_api_switch_protocols_by_their_own_rule() {
        let plugins = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        let anonymous = WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous);
        let _routes = [("/api/view/live", anonymous), ("/api/shell/live", WebAuthenticationRule::default())]
            .map(|(path, auth)| {
                let handler = Arc::new(|_invocation| Box::pin(async {}) as _);
                plugins.register_upgrade(WebUpgradeRoute { path: path.into(), handler, auth }).unwrap()
            });
        let (mut router, cookie) = fixture_with_plugins(Some(plugins)).await;
        let mut status = async |path: &str, cookie: Option<&str>| {
            let mut request = Request::builder()
                .uri(path)
                .header(header::HOST, "127.0.0.1:3080")
                .header(header::CONNECTION, "Upgrade")
                .header(header::UPGRADE, "websocket")
                .header("sec-websocket-version", "13")
                .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==");
            if let Some(cookie) = cookie {
                request = request.header(header::COOKIE, cookie);
            }
            router.call(request.body(Body::empty()).unwrap()).await.unwrap().status()
        };
        assert_eq!(status("/api/view/live", None).await, StatusCode::SWITCHING_PROTOCOLS);
        assert_eq!(status("/api/shell/live", None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/api/shell/live", Some(&cookie)).await, StatusCode::SWITCHING_PROTOCOLS);
        assert_ne!(status("/api/other/live", Some(&cookie)).await, StatusCode::SWITCHING_PROTOCOLS);
    }

    #[tokio::test]
    async fn unary_dispatch_echoes_rpc_id_and_canonical_success_shape() {
        let (mut router, cookie) = fixture().await;
        let response = router
            .call(rpc_request(
                "/api/test/echo",
                &cookie,
                json!({"type":"client-request","rpcId":"r-1","method":"test/echo","payload":{"args":{}}}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            std::str::from_utf8(&body).unwrap(),
            r#"{"type":"server-response","rpcId":"r-1","result":{"ok":true,"value":{"answer":42}}}"#
        );
    }

    #[tokio::test]
    async fn byte_result_is_multipart_and_reconstructed_by_connection_client() {
        let (mut router, cookie) = fixture().await;
        let response = router
            .call(rpc_request(
                "/api/test/binary",
                &cookie,
                json!({"type":"client-request","rpcId":"r-bin","method":"test/binary","payload":{"args":{}}}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(content_type.starts_with("multipart/form-data; boundary="));
        let body = axum::body::to_bytes(response.into_body(), 8192)
            .await
            .unwrap()
            .to_vec();
        let browser = dsh_client_web::webclient::transport::wire::parse_multipart_response(
            &body,
            &content_type,
        )
        .unwrap();
        assert_eq!(browser.rpc_id, "r-bin");
        let dsh_client_web::webclient::transport::wire::UnaryResult::Ok {
            value:
                Some(dsh_client_web::webclient::transport::wire::WireValue::Object(browser_value)),
        } = browser.result
        else {
            panic!("browser multipart response must contain an object value")
        };
        let Some(dsh_client_web::webclient::transport::wire::WireValue::Object(browser_file)) =
            browser_value.get("file")
        else {
            panic!("browser multipart response must contain file")
        };
        assert_eq!(
            browser_file.get("data"),
            Some(
                &dsh_client_web::webclient::transport::wire::WireValue::Bytes(
                    b"abc\x00\xff".to_vec()
                )
            )
        );

        let transport = dsh_client_connection::units::u139b::RpcTransportResponse {
            status: 200,
            headers: std::collections::HashMap::from([("content-type".into(), content_type)]),
            body,
        };
        let parsed =
            dsh_client_connection::units::u139b::parse_binary_response(&transport).unwrap();
        assert_eq!(parsed.rpc_id.as_str(), "r-bin");
        let dsh_client_connection::units::u139b::ClientRpcResult::Ok { value } = parsed.result
        else {
            panic!("binary response must succeed")
        };
        let dsh_client_connection::units::u139b::ClientValue::Object(value) = value else {
            panic!("binary response value must be an object")
        };
        let Some(dsh_client_connection::units::u139b::ClientValue::Object(file)) =
            value.get("file")
        else {
            panic!("binary response must contain file")
        };
        assert_eq!(
            file.get("data"),
            Some(&dsh_client_connection::units::u139b::ClientValue::Bytes(
                b"abc\x00\xff".to_vec()
            ))
        );
    }

    #[tokio::test]
    async fn method_mismatch_is_envelope_failure_not_http_failure() {
        let (mut router, cookie) = fixture().await;
        let response = router
            .call(rpc_request(
                "/api/test/echo",
                &cookie,
                json!({"type":"client-request","rpcId":"r-2","method":"test/other","payload":{"args":{}}}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        assert!(text.contains(r#""rpcId":"r-2""#));
        assert!(text.contains(r#""code":"gateway/bad-request""#));
        assert!(text.contains("does not match endpoint"));
    }

    #[tokio::test]
    async fn http_level_rejections_match_the_oracle_shapes() {
        let (mut router, cookie) = fixture().await;
        let get = Request::builder()
            .uri("/api/test/echo")
            .header(header::HOST, "127.0.0.1:3080")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        let response = router.call(get).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(&body[..], b"not found");

        let mut wrong_type = rpc_request("/api/test/echo", &cookie, json!({}));
        wrong_type
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
        let response = router.call(wrong_type).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(&body[..], b"content type must be application/json");

        let malformed = Request::builder()
            .method("POST")
            .uri("/api/test/echo")
            .header(header::HOST, "127.0.0.1:3080")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{"))
            .unwrap();
        let response = router.call(malformed).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(&body[..], b"body is not JSON");
    }

    /// The turn-change routes are the page's own, not remote calls.
    #[tokio::test]
    async fn turn_change_routes_check_the_visitor_then_the_coordinates() {
        let (mut router, cookie) = fixture().await;
        for (uri, signed_in, status, text) in [
            ("/api/changes.summary?sessionId=s&seq=1", false, StatusCode::UNAUTHORIZED, None),
            ("/api/changes.diff?sessionId=s&seq=1&index=0", false, StatusCode::UNAUTHORIZED, None),
            ("/api/changes.open?sessionId=s&seq=1&index=0", false, StatusCode::UNAUTHORIZED, None),
            ("/api/changes.summary?sessionId=s", true, StatusCode::BAD_REQUEST, Some("Invalid change summary coordinates.")),
            ("/api/changes.summary?sessionId=s&seq=1", true, StatusCode::NOT_FOUND, Some("Change summary unavailable.")),
            ("/api/changes.diff?sessionId=s&seq=1", true, StatusCode::BAD_REQUEST, Some("Invalid changed file coordinates.")),
            ("/api/changes.diff?sessionId=s&seq=1&index=0", true, StatusCode::NOT_FOUND, Some("Change comparison unavailable.")),
            ("/api/changes.open?sessionId=s&seq=1&index=0&action=erase", true, StatusCode::BAD_REQUEST, Some("Invalid file action.")),
        ] {
            let mut request = Request::builder().uri(uri).header(header::HOST, "127.0.0.1:3080");
            if signed_in {
                request = request.header(header::COOKIE, &cookie);
            }
            let response = router.call(request.body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), status, "{uri}");
            if let Some(text) = text {
                let body = to_bytes(response.into_body(), 1024).await.unwrap();
                assert_eq!(&body[..], text.as_bytes(), "{uri}");
            }
        }
    }

    #[tokio::test]
    async fn declared_oversize_body_is_413_and_connection_close() {
        let (mut router, cookie) = fixture().await;
        let request = Request::builder()
            .method("POST")
            .uri("/api/test/echo")
            .header(header::HOST, "127.0.0.1:3080")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CONTENT_LENGTH, DEFAULT_MAX_REQUEST_BODY_BYTES + 1)
            .body(Body::empty())
            .unwrap();
        let response = router.call(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(response.headers()[header::CONNECTION], "close");
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert!(body.is_empty());
    }
}
