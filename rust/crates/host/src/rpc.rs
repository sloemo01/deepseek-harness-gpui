//! JSON unary Connection transport. Oracle: `packages/client/connection/src/{rpc,rpc-host,rpc-schema}.ts`.

use crate::{HostState, Phase};
use axum::{
    body::Bytes,
    extract::ws::{CloseFrame, Message as AxumMessage, WebSocket, WebSocketUpgrade},
    extract::{DefaultBodyLimit, FromRequest, Request, State},
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use dsh_api_gateway::unary::{
    API_PATH, RpcAttachment, RpcResult as WireRpcResult, ServerResponse, check_unary_http,
    parse_body, parse_client_request,
};
use dsh_api_gateway::units::u001::error::RemoteFailure as GatewayFailure;
use dsh_api_gateway::units::u001::host_api::{CarrierUnaryResult, TypertGatewayRuntime};
use dsh_api_gateway::units::u001::stream_server::{
    RemoteStreamMuxServerOptions, RemoteStreamOpener, serve_remote_stream_mux_framed,
};
use dsh_api_gateway::units::u001::types::{
    CancelToken, Interactions, PeerScope, Principal, PrincipalKind, RemoteUplinkWindow,
};
use dsh_api_gateway::units::u001::uplink::UplinkInbox;
use dsh_core::{PeerId, RpcId};
use dsh_host_webserver::units::u007c::WebServer;
use dsh_prelude::{
    async_trait,
    serde_json::{Map, Value},
};
use futures::stream::{self, BoxStream};
use futures::{Sink, Stream, StreamExt};
use std::{
    collections::HashMap,
    pin::Pin,
    sync::Arc,
    task::{Context as TaskContext, Poll},
};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::{self, Message as WireMessage};
use tokio_util::sync::CancellationToken;

pub const REMOTE_STREAM_MUX_PATH: &str = "/api/remote.mux";
// packages/client/connection/src/http-bridge.ts
const MAX_REQUEST_BODY_BYTES: usize = 300 * 1024 * 1024;

pub(crate) fn demand_full_surface(state: &HostState, kind: &str, endpoint: &str) {
    if state.request_full_surface() {
        tracing::info!(kind, endpoint, "profile activation demanded");
    }
}

/// Admission owns transport trust and credentials. No verifier means no Peer.
pub trait Admission: Send + Sync {
    fn admit(&self, headers: &HeaderMap, method: &Method, uri: &Uri) -> Result<PeerId, Rejection>;

    /// The signal that ends the caller's open connections, if its sign-in can
    /// be withdrawn. Read it before [`Self::admit`], so that a withdrawal
    /// between the two is not missed.
    fn ended(&self, _headers: &HeaderMap) -> Option<CancellationToken> {
        None
    }
}

/// Run `connection` until it finishes or its caller's sign-in is withdrawn.
pub(crate) async fn until_ended(
    ended: Option<CancellationToken>,
    connection: impl Future<Output = ()>,
) {
    match ended {
        Some(ended) => {
            ended.run_until_cancelled(connection).await;
        }
        None => connection.await,
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Rejection {
    Unauthorized,
    Forbidden,
    Unavailable,
}

/// Lifetime of one admitted RPC. Peer identity never comes from request JSON.
pub struct Invocation {
    pub peer: PeerId,
    request: watch::Receiver<()>,
    host: watch::Receiver<Phase>,
}

impl Invocation {
    pub async fn cancelled(&self) {
        let mut request = self.request.clone();
        let mut host = self.host.clone();
        tokio::select! {
            _ = request.changed() => {},
            _ = host.wait_for(|phase| phase.is_ending()) => {},
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemoteFailure {
    pub code: String,
    pub message: String,
    pub details: Map<String, Value>,
}

impl std::fmt::Display for RemoteFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RemoteFailure {}

pub type RemoteResult = Result<Option<Value>, RemoteFailure>;

/// An answer and the raw bytes that travel beside it.
pub type RemoteBytesResult = Result<(Option<Value>, Vec<RpcAttachment>), RemoteFailure>;

/// The unary transport handles framing; the service owns argument validation,
/// Peer capability policy, and the value or structured failure it returns.
#[async_trait]
pub trait RemoteEndpoint: Send + Sync {
    async fn call(&self, invocation: Invocation, payload: Option<Value>) -> RemoteResult;

    /// The same call for a client that takes raw bytes. An endpoint that sends
    /// some answers here.
    async fn call_with_bytes(
        &self,
        invocation: Invocation,
        payload: Option<Value>,
    ) -> RemoteBytesResult {
        Ok((self.call(invocation, payload).await?, Vec::new()))
    }
}

/// An endpoint a staged Host serves before its full Remote surface is
/// installed. It answers when it can; `None` defers the request to the full
/// surface's endpoint of the same name.
#[async_trait]
pub trait EarlyEndpoint: Send + Sync {
    async fn try_call(&self, payload: &Option<Value>) -> Option<RemoteResult>;
}

#[derive(Default)]
pub struct RpcRouter {
    admission: Option<Arc<dyn Admission>>,
    endpoints: HashMap<String, Arc<dyn RemoteEndpoint>>,
    gateway: Option<Arc<TypertGatewayRuntime>>,
    /// Served only while this is the early router of a staged Host.
    early_endpoints: HashMap<String, Arc<dyn EarlyEndpoint>>,
    /// Streams served only while this is the early router of a staged Host.
    early_gateway: Option<(Arc<TypertGatewayRuntime>, Vec<String>)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RpcRegistrationError {
    Invalid(String),
    Duplicate(String),
}

impl std::fmt::Display for RpcRegistrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(endpoint) => write!(f, "invalid RPC endpoint {endpoint:?}"),
            Self::Duplicate(endpoint) => {
                write!(f, "RPC endpoint {endpoint:?} is already registered")
            }
        }
    }
}

impl std::error::Error for RpcRegistrationError {}

impl RpcRouter {
    pub fn admission(&self) -> Option<&Arc<dyn Admission>> {
        self.admission.as_ref()
    }

    pub fn new(admission: Arc<dyn Admission>) -> Self {
        Self {
            admission: Some(admission),
            ..Self::default()
        }
    }

    /// Attach the canonical Typert gateway owner used by `/api/remote.mux`.
    /// Unary endpoints remain explicit registrations; this attachment owns only
    /// the WebSocket stream carrier.
    pub fn with_gateway(mut self, gateway: Arc<TypertGatewayRuntime>) -> Self {
        self.gateway = Some(gateway);
        self
    }

    pub fn gateway(&self) -> Option<&Arc<TypertGatewayRuntime>> {
        self.gateway.as_ref()
    }

    /// The gateway, if a plugin offers `endpoint` and the app itself does not.
    fn plugin_gateway(&self, endpoint: &str) -> Option<Arc<TypertGatewayRuntime>> {
        self.gateway
            .as_ref()
            .filter(|gateway| gateway.claims_plugin_endpoint(endpoint))
            .cloned()
    }

    /// The gateway, if it answers a plain request to `endpoint`: a plugin's
    /// method runs, and a stream of the app is refused by name.
    fn unary_gateway(&self, endpoint: &str) -> Option<Arc<TypertGatewayRuntime>> {
        let streams = |gateway: &&Arc<TypertGatewayRuntime>| gateway.streams_endpoint(endpoint);
        self.plugin_gateway(endpoint)
            .or_else(|| self.gateway.as_ref().filter(streams).cloned())
    }

    /// Serve `endpoint` from `handler` while this router is the early router
    /// of a staged Host; see [`EarlyEndpoint`].
    pub fn register_early(
        &mut self,
        endpoint: impl Into<String>,
        handler: Arc<dyn EarlyEndpoint>,
    ) -> Result<(), RpcRegistrationError> {
        let endpoint = endpoint.into();
        if !valid_endpoint(&endpoint) || endpoint == "remote.mux" {
            return Err(RpcRegistrationError::Invalid(endpoint));
        }
        if self.early_endpoints.contains_key(&endpoint) {
            return Err(RpcRegistrationError::Duplicate(endpoint));
        }
        self.early_endpoints.insert(endpoint, handler);
        Ok(())
    }

    /// Open the mux streams named in `endpoints` on `gateway` while this
    /// router is the early router of a staged Host; other streams wait for
    /// the full surface. Each opened stream lives for its own lifetime.
    pub fn with_early_streams(
        mut self,
        gateway: Arc<TypertGatewayRuntime>,
        endpoints: Vec<String>,
    ) -> Self {
        self.early_gateway = Some((gateway, endpoints));
        self
    }

    /// Whether one unary endpoint is registered on this router. Coverage
    /// assertions use this structural check instead of invoking endpoints
    /// whose real effects (pickers, workspace mutation) a test must not trigger.
    pub fn has_endpoint(&self, endpoint: &str) -> bool {
        self.endpoints.contains_key(endpoint)
    }

    pub fn register(
        &mut self,
        endpoint: impl Into<String>,
        handler: Arc<dyn RemoteEndpoint>,
    ) -> Result<(), RpcRegistrationError> {
        use std::collections::hash_map::Entry;
        let endpoint = endpoint.into();
        if !valid_endpoint(&endpoint) || endpoint == "remote.mux" {
            return Err(RpcRegistrationError::Invalid(endpoint));
        }
        match self.endpoints.entry(endpoint) {
            Entry::Occupied(entry) => Err(RpcRegistrationError::Duplicate(entry.key().clone())),
            Entry::Vacant(entry) => {
                entry.insert(handler);
                Ok(())
            }
        }
    }
}

/// How often a request that waits for a route looks for a Remote method.
const REMOTE_METHOD_POLL: std::time::Duration = std::time::Duration::from_millis(25);

/// Whether a plugin adds a route for `path` within a short wait. A Remote
/// method, which a starting plugin may add as well, is no route to wait for.
async fn route_arrives(state: &HostState, webserver: &WebServer, path: &str) -> bool {
    let endpoint = path
        .strip_prefix(API_PATH)
        .and_then(|path| path.strip_prefix('/'));
    let known = |router: &RpcRouter| {
        endpoint.is_some_and(|endpoint| {
            router.endpoints.contains_key(endpoint) || router.plugin_gateway(endpoint).is_some()
        })
    };
    let remote = async {
        while !state.with_router(known) {
            tokio::time::sleep(REMOTE_METHOD_POLL).await;
        }
    };
    tokio::select! {
        biased;
        () = remote => false,
        arrives = webserver.route_arrives(path) => arrives,
    }
}

fn valid_endpoint(endpoint: &str) -> bool {
    endpoint.split('/').all(|segment| {
        !matches!(segment, "" | "." | "..")
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_$.-".contains(&byte))
    })
}

pub(crate) async fn handle(State(state): State<Arc<HostState>>, request: Request) -> Response {
    // A staged Host serves only its early endpoints before the full surface is
    // installed; every other request waits for that surface.
    if state.pending() {
        if request.method() == Method::POST {
            let endpoint = request
                .uri()
                .path()
                .strip_prefix(API_PATH)
                .and_then(|path| path.strip_prefix('/'))
                .map(str::to_owned);
            let early = endpoint.as_deref().is_some_and(|endpoint| {
                state.remote.early_endpoints.contains_key(endpoint)
                    || state.remote.has_endpoint(endpoint)
            });
            if !early {
                let endpoint = endpoint.as_deref().unwrap_or("<unknown>");
                if !state.passive_full_surface(endpoint) {
                    demand_full_surface(&state, "unary", endpoint);
                }
                state.settled().await;
            }
        } else {
            let endpoint = format!("webserver:{}", request.uri().path());
            if !state.passive_full_surface(&endpoint) {
                demand_full_surface(&state, "webserver", &endpoint);
            }
            state.settled().await;
        }
    }
    // Oracle `/api` is one webserver prefix route whose exact Fetch routes and
    // longer plugin prefixes win inside the webserver table. The Rust host keeps
    // a native unary adapter for endpoints that have no webserver owner, but it
    // must not shadow an explicitly registered plugin route such as
    // `/api/bili-duty` or `/api/dsh-free-search-settings/describe`. The host has
    // no connection of its own here, so each one is for a plugin.
    if let Some(webserver) = state.webserver() {
        let path = request.uri().path().to_owned();
        if crate::is_upgrade_request(request.headers())
            || webserver.has_named_route(&path)
            || route_arrives(&state, &webserver, &path).await
        {
            return crate::serve_webserver_route(state, request).await;
        }
    }
    let (parts, body) = request.into_parts();
    let uri = parts.uri.clone();
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    // Oracle order: the webserver authorizes the route before its handler runs,
    // so admission precedes every endpoint, media-type, and body check; denials
    // carry `Cache-Control: no-store` and the oracle's reason-specific body.
    let peer = match state.admission() {
        Some(admission) => admission.admit(&parts.headers, &parts.method, &parts.uri),
        None => Err(Rejection::Unauthorized),
    };
    let no_store = [(header::CACHE_CONTROL, "no-store")];
    let peer = match peer {
        Ok(peer) => peer,
        Err(Rejection::Unauthorized) => {
            return (StatusCode::UNAUTHORIZED, no_store, "unauthorized").into_response();
        }
        Err(Rejection::Forbidden) => {
            return (StatusCode::FORBIDDEN, no_store, "forbidden").into_response();
        }
        Err(Rejection::Unavailable) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                no_store,
                "authentication unavailable",
            )
                .into_response();
        }
    };
    // Oracle order: the bridge refuses an over-cap Content-Length before the
    // fetch handler validates method, endpoint, or media type. A malformed
    // Content-Length is NaN in the oracle comparison and falls through to the
    // streaming cap below, exactly as an unparsable value does here.
    let declared_length = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    if declared_length.is_some_and(|length| length > MAX_REQUEST_BODY_BYTES as u64) {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            [(header::CONNECTION, "close")],
        )
            .into_response();
    }
    let endpoint = match check_unary_http(API_PATH, parts.method.as_str(), uri.path(), content_type)
    {
        Ok(endpoint) => endpoint,
        Err(rejection) => {
            let status = StatusCode::from_u16(rejection.status()).unwrap();
            return (status, rejection.body()).into_response();
        }
    };
    let early = state
        .pending()
        .then(|| state.remote.early_endpoints.get(endpoint).cloned())
        .flatten();
    let full = match early {
        Some(_) => None,
        None => state.with_router(|router| router.endpoints.get(endpoint).cloned()),
    };
    // Looked up per request: plugins come and go while the app runs.
    let plugin = match (&early, &full) {
        (None, None) => state.with_router(|router| router.unary_gateway(endpoint)),
        _ => None,
    };
    if (early.is_none() && full.is_none() && plugin.is_none()) || parts.method != Method::POST {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let mut request = Request::from_parts(parts, body);
    DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES).apply(&mut request);
    let bytes = match Bytes::from_request(request, &()).await {
        Ok(bytes) => bytes,
        Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                [(header::CONNECTION, "close")],
            )
                .into_response();
        }
        Err(_) => return (StatusCode::BAD_REQUEST, "body is not JSON").into_response(),
    };
    let message = match parse_body(&bytes) {
        Ok(message) => message,
        Err(rejection) => {
            let status = StatusCode::from_u16(rejection.status()).unwrap();
            return (status, rejection.body()).into_response();
        }
    };
    let client_request = match parse_client_request(&message, endpoint) {
        Ok(request) => request,
        Err(response) => return wire_response(response),
    };
    let id = RpcId::from(client_request.rpc_id.as_str());
    let host = state.lifecycle.subscribe();
    if host.borrow().is_ending() {
        return (StatusCode::SERVICE_UNAVAILABLE, "service unavailable").into_response();
    }
    let (_request_lifetime, request) = watch::channel(());
    if let Some(gateway) = plugin {
        let invocation = Invocation {
            peer: peer.clone(),
            request,
            host,
        };
        return call_plugin(
            &gateway,
            endpoint,
            &peer,
            &client_request.payload,
            invocation,
            &id,
        )
        .await;
    }
    let payload = Some(client_request.payload);
    let handler = match (full, early) {
        (Some(handler), _) => handler,
        (None, Some(early)) => {
            if let Some(result) = early.try_call(&payload).await {
                return response(id, result.map(|value| (value, Vec::new())));
            }
            if !state.passive_full_surface(endpoint) {
                demand_full_surface(&state, "unary", endpoint);
            }
            state.settled().await;
            match state.with_router(|router| router.endpoints.get(endpoint).cloned()) {
                Some(handler) => handler,
                None => return (StatusCode::NOT_FOUND, "not found").into_response(),
            }
        }
        (None, None) => unreachable!("rejected above"),
    };
    let result = handler
        .call_with_bytes(
            Invocation {
                peer,
                request,
                host,
            },
            payload,
        )
        .await;
    response(id, result)
}

fn incoming_ws(message: AxumMessage) -> Option<WireMessage> {
    match message {
        AxumMessage::Text(text) => Some(WireMessage::Text(text.as_str().into())),
        AxumMessage::Binary(bytes) => Some(WireMessage::Binary(bytes)),
        AxumMessage::Ping(bytes) => Some(WireMessage::Ping(bytes)),
        AxumMessage::Pong(bytes) => Some(WireMessage::Pong(bytes)),
        AxumMessage::Close(frame) => Some(WireMessage::Close(frame.map(|frame| {
            tungstenite::protocol::CloseFrame {
                code: tungstenite::protocol::frame::coding::CloseCode::from(frame.code),
                reason: frame.reason.as_str().into(),
            }
        }))),
    }
}

fn outgoing_ws(message: WireMessage) -> Option<AxumMessage> {
    match message {
        WireMessage::Text(text) => Some(AxumMessage::Text(text.as_str().into())),
        WireMessage::Binary(bytes) => Some(AxumMessage::Binary(bytes)),
        WireMessage::Ping(bytes) => Some(AxumMessage::Ping(bytes)),
        WireMessage::Pong(bytes) => Some(AxumMessage::Pong(bytes)),
        WireMessage::Close(frame) => Some(AxumMessage::Close(frame.map(|frame| CloseFrame {
            code: frame.code.into(),
            reason: frame.reason.as_str().into(),
        }))),
        WireMessage::Frame(_) => None,
    }
}

struct AxumMuxSocket {
    socket: WebSocket,
    /// Resolves once the caller's sign-in is withdrawn, which ends the socket.
    ended: Pin<Box<dyn Future<Output = ()> + Send>>,
}

impl Unpin for AxumMuxSocket {}

impl Stream for AxumMuxSocket {
    type Item = Result<WireMessage, axum::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Option<Self::Item>> {
        if self.ended.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        loop {
            return match Pin::new(&mut self.socket).poll_next(cx) {
                Poll::Ready(Some(Ok(message))) => match incoming_ws(message) {
                    Some(message) => Poll::Ready(Some(Ok(message))),
                    None => continue,
                },
                Poll::Ready(Some(Err(error))) => Poll::Ready(Some(Err(error))),
                Poll::Ready(None) => Poll::Ready(None),
                Poll::Pending => Poll::Pending,
            };
        }
    }
}

impl Sink<WireMessage> for AxumMuxSocket {
    type Error = axum::Error;

    fn poll_ready(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<Result<(), Self::Error>> {
        Pin::new(&mut self.socket).poll_ready(cx)
    }

    fn start_send(mut self: Pin<&mut Self>, item: WireMessage) -> Result<(), Self::Error> {
        let Some(item) = outgoing_ws(item) else {
            return Ok(());
        };
        Pin::new(&mut self.socket).start_send(item)
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<Result<(), Self::Error>> {
        Pin::new(&mut self.socket).poll_flush(cx)
    }

    fn poll_close(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<Result<(), Self::Error>> {
        Pin::new(&mut self.socket).poll_close(cx)
    }
}

/// Serve the canonical Remote stream mux for the desktop shell's authenticated
/// owner Peer. The unary route owns endpoint registration; this upgrade owns
/// only long-lived streams such as `session/follow`, `session/control`, and
/// `$events` fan-out.
pub(crate) async fn handle_remote_mux(
    State(state): State<Arc<HostState>>,
    method: Method,
    headers: HeaderMap,
    uri: Uri,
    ws: WebSocketUpgrade,
) -> Response {
    let Some(gateway) = stream_opener(&state) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let ended = state
        .admission()
        .and_then(|admission| admission.ended(&headers));
    let peer = match state.admission() {
        Some(admission) => admission.admit(&headers, &method, &uri),
        None => Err(Rejection::Unauthorized),
    };
    let peer = match peer {
        Ok(peer) => peer,
        Err(Rejection::Unauthorized) => {
            return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
        }
        Err(Rejection::Forbidden) => return (StatusCode::FORBIDDEN, "forbidden").into_response(),
        Err(Rejection::Unavailable) => {
            return (StatusCode::SERVICE_UNAVAILABLE, "service unavailable").into_response();
        }
    };
    let peer = owner_peer(&peer);
    let mut options = RemoteStreamMuxServerOptions::default();
    options.compression = false;
    ws.write_buffer_size(128 * 1024)
        // No per-socket write cap: the gateway's outbox bounds the backlog
        // between frames like the oracle's `backlogDrained`, and one frame
        // larger than the outbox (a long Session's snapshot) must still send.
        .max_write_buffer_size(usize::MAX)
        .on_upgrade(move |socket| async move {
            let ended = Box::pin(until_ended(ended, std::future::pending()));
            serve_remote_stream_mux_framed(AxumMuxSocket { socket, ended }, gateway, peer, options)
                .await;
        })
        .into_response()
}

/// The stream opener for one mux connection: the serving router's gateway, or
/// for a staged Host still composing, an opener that waits for the full
/// surface before opening each stream.
fn stream_opener(state: &Arc<HostState>) -> Option<Arc<dyn RemoteStreamOpener>> {
    if state.pending() {
        return Some(Arc::new(StagedOpener {
            state: state.clone(),
        }));
    }
    state.with_router(|router| {
        router
            .gateway()
            .cloned()
            .map(|gateway| gateway as Arc<dyn RemoteStreamOpener>)
    })
}

/// Opens each stream on the full surface once a staged Host installs it.
struct StagedOpener {
    state: Arc<HostState>,
}

#[async_trait]
impl RemoteStreamOpener for StagedOpener {
    async fn open(
        &self,
        endpoint: String,
        payload: Value,
        uplink: UplinkInbox,
        peer: PeerScope,
        control: CancelToken,
        window: RemoteUplinkWindow,
    ) -> Result<BoxStream<'static, Result<Option<Value>, GatewayFailure>>, GatewayFailure> {
        if self.state.pending()
            && let Some((gateway, endpoints)) = &self.state.remote.early_gateway
            && endpoints.contains(&endpoint)
        {
            let early = gateway
                .open(endpoint.clone(), payload, uplink, peer, control, window)
                .await?;
            let state = self.state.clone();
            let taken = async move {
                state.settled().await;
                let full = state.installed().and_then(|full| full.remote.gateway().cloned());
                match full {
                    Some(gateway) => gateway.taken_over(&endpoint).await,
                    None => std::future::pending().await,
                }
            };
            // Its client opens it again once a plugin answers here.
            let (first, rest) = early.into_future().await;
            return Ok(stream::iter(first).chain(rest.fuse().take_until(Box::pin(taken))).boxed());
        }
        if !self.state.passive_full_surface(&endpoint) {
            demand_full_surface(&self.state, "stream", &endpoint);
        }
        self.state.settled().await;
        let Some(gateway) = self
            .state
            .installed()
            .and_then(|installed| installed.remote.gateway().cloned())
        else {
            return Err(GatewayFailure::new(
                "gateway/unavailable",
                "the Host stopped before its Remote surface was ready",
            ));
        };
        gateway
            .open(endpoint, payload, uplink, peer, control, window)
            .await
    }
}

fn response(id: RpcId, result: RemoteBytesResult) -> Response {
    let result = match result {
        Ok((value, attachments)) => WireRpcResult::Ok { value, attachments },
        Err(RemoteFailure {
            code,
            message,
            details,
        }) => WireRpcResult::Err(dsh_api_gateway::error::RemoteFailure {
            code,
            message,
            details,
        }),
    };
    wire_response(ServerResponse {
        rpc_id: dsh_api_gateway::ids::RpcId::new_unchecked(id.as_str()),
        result,
    })
}

fn wire_response(response: ServerResponse) -> Response {
    let (media_type, body) = response.encode().into_http();
    ([(header::CONTENT_TYPE, media_type)], body).into_response()
}

/// Answer an endpoint only a plugin offers, as the owner whose page asked.
async fn call_plugin(
    gateway: &TypertGatewayRuntime,
    endpoint: &str,
    peer: &PeerId,
    payload: &Value,
    invocation: Invocation,
    id: &RpcId,
) -> Response {
    let signal = CancelToken::new();
    let peer = owner_peer(peer);
    let call = gateway.invoke_carrier(endpoint, payload, peer, signal.clone());
    tokio::pin!(call);
    let result = tokio::select! {
        result = &mut call => result,
        () = invocation.cancelled() => {
            signal.cancel("Host RPC invocation was cancelled");
            call.await
        }
    };
    let result = match result {
        Ok(CarrierUnaryResult::Value { value, attachments }) => WireRpcResult::Ok {
            value: Some(value),
            attachments,
        },
        Ok(CarrierUnaryResult::Absent) => WireRpcResult::Ok {
            value: None,
            attachments: Vec::new(),
        },
        Err(GatewayFailure {
            code,
            message,
            details,
        }) => WireRpcResult::Err(dsh_api_gateway::error::RemoteFailure {
            code,
            message,
            details,
        }),
    };
    wire_response(ServerResponse {
        rpc_id: dsh_api_gateway::ids::RpcId::new_unchecked(id.as_str()),
        result,
    })
}

fn owner_peer(peer: &PeerId) -> PeerScope {
    PeerScope::with_id(
        peer.as_str().to_owned(),
        Principal {
            kind: PrincipalKind::Owner,
            id: None,
        },
        Interactions::Answer,
        CancelToken::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher;
    use dsh_api_gateway::units::u001::host_api::PluginRemotes;
    use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
    use dsh_api_gateway::units::u001::types::InvokeRemoteRequest;
    use dsh_host_webserver::units::u007c::{WebCompression, WebServerConfig};
    use dsh_prelude::serde_json::{from_slice, json};
    use tower::Service;

    struct Admit;
    impl Admission for Admit {
        fn admit(&self, _: &HeaderMap, _: &Method, _: &Uri) -> Result<PeerId, Rejection> {
            Ok(PeerId::from("test-peer"))
        }
    }

    struct Echo;
    #[async_trait]
    impl RemoteEndpoint for Echo {
        async fn call(&self, invocation: Invocation, payload: Option<Value>) -> RemoteResult {
            assert_eq!(invocation.peer.as_str(), "test-peer");
            Ok(payload)
        }
    }

    async fn request(state: Arc<HostState>, body: Value) -> Response {
        crate::router(state)
            .call(
                Request::builder()
                    .method("POST")
                    .uri("/api/fixture/echo")
                    .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn json_body(response: Response) -> Value {
        assert_eq!(response.status(), StatusCode::OK);
        from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    }

    struct Tagged(&'static str);
    #[async_trait]
    impl RemoteEndpoint for Tagged {
        async fn call(&self, _: Invocation, _: Option<Value>) -> RemoteResult {
            Ok(Some(json!(self.0)))
        }
    }

    async fn call(state: Arc<HostState>, method: &str) -> Response {
        let body = json!({"type":"client-request","rpcId":"r1","method":method,"payload":null});
        crate::router(state)
            .call(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/{method}"))
                    .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn get(state: Arc<HostState>, path: &str) -> Response {
        crate::router(state)
            .call(
                Request::builder()
                    .method("GET")
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    fn tagged(endpoints: &[(&str, &'static str)]) -> RpcRouter {
        let mut router = RpcRouter::new(Arc::new(Admit));
        for (endpoint, tag) in endpoints {
            router.register(*endpoint, Arc::new(Tagged(tag))).unwrap();
        }
        router
    }

    fn value_of(body: Value) -> Value {
        body["result"]["value"].clone()
    }

    /// A plugin that offers its methods from `since` on.
    struct LatePlugin {
        since: tokio::time::Instant,
    }

    #[async_trait]
    impl PluginRemotes for LatePlugin {
        fn claims(&self, endpoint: &str) -> bool {
            endpoint.starts_with("notes/") && tokio::time::Instant::now() >= self.since
        }

        async fn invoke(
            &self,
            request: InvokeRemoteRequest,
        ) -> Result<CarrierUnaryResult, GatewayFailure> {
            Ok(CarrierUnaryResult::Value {
                value: json!([request.endpoint(), request.peer.id]),
                attachments: Vec::new(),
            })
        }

        async fn stream(
            &self,
            _: InvokeRemoteRequest,
            _: UplinkInbox,
        ) -> Result<BoxStream<'static, Result<Option<Value>, GatewayFailure>>, GatewayFailure>
        {
            unreachable!("only unary calls here")
        }
    }

    /// Admits everyone until the sign-in is withdrawn.
    struct Withdrawable(CancellationToken);
    impl Admission for Withdrawable {
        fn admit(&self, _: &HeaderMap, _: &Method, _: &Uri) -> Result<PeerId, Rejection> {
            if self.0.is_cancelled() {
                Err(Rejection::Unauthorized)
            } else {
                Ok(PeerId::from("phone"))
            }
        }

        fn ended(&self, _: &HeaderMap) -> Option<CancellationToken> {
            Some(self.0.clone())
        }
    }

    #[tokio::test]
    async fn a_withdrawn_sign_in_ends_the_open_page_connection() {
        let gateway = Arc::new(TypertGatewayRuntime::new(
            TypertGatewayDispatcher::new(),
            RemoteEventBroker::new(None),
        ));
        let sign_in = CancellationToken::new();
        let router = RpcRouter::new(Arc::new(Withdrawable(sign_in.clone()))).with_gateway(gateway);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!(
            "ws://{}{REMOTE_STREAM_MUX_PATH}",
            listener.local_addr().unwrap()
        );
        let app = crate::router(Arc::new(HostState::new(router)));
        tokio::spawn(async move { axum::serve(listener, app).await });

        let (mut page, _) = tokio_tungstenite::connect_async(&address).await.unwrap();
        let quiet = tokio::time::timeout(std::time::Duration::from_millis(200), page.next()).await;
        assert!(quiet.is_err(), "it stays open: {quiet:?}");
        sign_in.cancel();
        let ends = async { while let Some(Ok(_)) = page.next().await {} };
        tokio::time::timeout(std::time::Duration::from_secs(5), ends)
            .await
            .expect("the connection ends");
        assert!(tokio_tungstenite::connect_async(&address).await.is_err());
    }

    /// The connections of plugins lie below `/api` as well as beside it, and a
    /// page may ask for one before its plugin has registered it.
    #[tokio::test]
    async fn plugin_connections_below_api_open_by_their_own_rule() {
        use dsh_host_webserver::units::u007c::{
            WebAuthPolicy, WebAuthenticationRule, WebUpgradeInvocation, WebUpgradeRoute,
        };
        let webserver = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        webserver.open_to_late_routes();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let state = HostState::new(RpcRouter::default()).with_webserver(webserver.clone());
        let app = crate::router(Arc::new(state));
        tokio::spawn(async move { axum::serve(listener, app).await });

        for path in ["/api/view/live", "/view/live"] {
            let open = tokio::spawn(tokio_tungstenite::connect_async(format!("ws://{address}{path}")));
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            assert!(!open.is_finished(), "{path} waits for its plugin");
            let route = webserver
                .register_upgrade(WebUpgradeRoute {
                    path: path.into(),
                    handler: Arc::new(|invocation: WebUpgradeInvocation| {
                        Box::pin(async move { invocation.socket.write(b"\x81\x02hi".to_vec()).await.unwrap() })
                    }),
                    auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
                })
                .unwrap();
            let (mut page, _) = open.await.unwrap().unwrap();
            let heard = tokio::time::timeout(std::time::Duration::from_secs(5), page.next()).await;
            assert_eq!(heard.unwrap().unwrap().unwrap().into_text().unwrap().as_str(), "hi");
            drop(route);
        }
    }

    /// Requests wait for routes of plugins that are still starting. A Remote
    /// method of a plugin is answered at once, or as soon as it is there.
    #[tokio::test(start_paused = true)]
    async fn a_plugins_remote_method_is_no_route_to_wait_for() {
        use std::time::Duration;
        let webserver = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        let gateway = Arc::new(TypertGatewayRuntime::new(
            TypertGatewayDispatcher::new(),
            RemoteEventBroker::new(None),
        ));
        let started = tokio::time::Instant::now();
        let since = started + Duration::from_millis(500);
        assert!(gateway.attach_plugins(Arc::new(LatePlugin { since })));
        let router = tagged(&[("notes/count", "the app")]).with_gateway(gateway);
        webserver.open_to_late_routes();
        let state = Arc::new(HostState::new(router).with_webserver(webserver));
        let answer = async |endpoint: &str| {
            let body = json!({"type":"client-request","rpcId":"r1","method":endpoint,"payload":{"args":{}}});
            let request = Request::builder()
                .method("POST")
                .uri(format!("/api/{endpoint}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap();
            crate::router(state.clone()).call(request).await.unwrap()
        };

        assert_eq!(
            value_of(json_body(answer("notes/count").await).await),
            json!("the app")
        );
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(
            value_of(json_body(answer("notes/add").await).await),
            json!(["notes/add", "test-peer"])
        );
        assert!(started.elapsed() < Duration::from_millis(600));
        let waited = started.elapsed();
        assert_eq!(
            value_of(json_body(answer("notes/add").await).await)[0],
            "notes/add"
        );
        assert_eq!(started.elapsed(), waited);
        assert_eq!(answer("other/add").await.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn staged_state_serves_early_endpoints_and_holds_the_rest_until_installed() {
        let (state, installer) = HostState::staged(tagged(&[("fixture/early", "early")]));
        let state = Arc::new(state);
        assert_eq!(
            value_of(json_body(call(state.clone(), "fixture/early").await).await),
            json!("early")
        );
        let waiting = tokio::spawn(call(state.clone(), "fixture/late"));
        tokio::task::yield_now().await;
        assert!(!waiting.is_finished());
        installer.install(
            tagged(&[("fixture/early", "full"), ("fixture/late", "full")]),
            None,
        );
        assert_eq!(
            value_of(json_body(waiting.await.unwrap()).await),
            json!("full")
        );
        // The full surface alone serves every endpoint once installed.
        assert_eq!(
            value_of(json_body(call(state.clone(), "fixture/early").await).await),
            json!("full")
        );
        assert_eq!(
            call(state, "fixture/missing").await.status(),
            StatusCode::NOT_FOUND
        );
    }

    struct Deferring(Option<&'static str>);
    #[async_trait]
    impl EarlyEndpoint for Deferring {
        async fn try_call(&self, _: &Option<Value>) -> Option<RemoteResult> {
            self.0.map(|tag| Ok(Some(json!(tag))))
        }
    }

    #[tokio::test]
    async fn early_endpoints_answer_or_defer_to_the_full_surface() {
        let mut early = tagged(&[]);
        early
            .register_early("fixture/answers", Arc::new(Deferring(Some("early"))))
            .unwrap();
        early
            .register_early("fixture/defers", Arc::new(Deferring(None)))
            .unwrap();
        let (state, installer) = HostState::staged(early);
        let state = Arc::new(state);
        assert_eq!(
            value_of(json_body(call(state.clone(), "fixture/answers").await).await),
            json!("early")
        );
        let deferred = tokio::spawn(call(state.clone(), "fixture/defers"));
        tokio::task::yield_now().await;
        assert!(!deferred.is_finished());
        installer.install(
            tagged(&[("fixture/answers", "full"), ("fixture/defers", "full")]),
            None,
        );
        assert_eq!(
            value_of(json_body(deferred.await.unwrap()).await),
            json!("full")
        );
        // Early endpoints never shadow the installed surface.
        assert_eq!(
            value_of(json_body(call(state, "fixture/answers").await).await),
            json!("full")
        );
    }

    #[tokio::test]
    async fn deferred_requests_demand_the_full_surface() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let mut early = tagged(&[]);
        early
            .register_early("fixture/answers", Arc::new(Deferring(Some("early"))))
            .unwrap();
        early
            .register_early("fixture/defers", Arc::new(Deferring(None)))
            .unwrap();
        let demands = Arc::new(AtomicUsize::new(0));
        let demanded = demands.clone();
        let (state, installer) = HostState::staged(early);
        let state = Arc::new(
            state
                .with_full_surface_demand(move || {
                    demanded.fetch_add(1, Ordering::Relaxed);
                })
                .with_passive_full_surface_endpoints([
                    "fixture/passive",
                    "webserver:/api/present.host",
                ]),
        );
        assert_eq!(
            value_of(json_body(call(state.clone(), "fixture/answers").await).await),
            json!("early")
        );
        assert_eq!(demands.load(Ordering::Relaxed), 0);
        let passive = tokio::spawn(call(state.clone(), "fixture/passive"));
        let passive_web = tokio::spawn(get(state.clone(), "/api/present.host"));
        tokio::task::yield_now().await;
        assert_eq!(demands.load(Ordering::Relaxed), 0);
        let deferred = tokio::spawn(call(state.clone(), "fixture/defers"));
        tokio::task::yield_now().await;
        assert_eq!(demands.load(Ordering::Relaxed), 1);
        installer.install(
            tagged(&[("fixture/defers", "full"), ("fixture/passive", "full")]),
            None,
        );
        assert_eq!(
            value_of(json_body(deferred.await.unwrap()).await),
            json!("full")
        );
        assert_eq!(
            value_of(json_body(passive.await.unwrap()).await),
            json!("full")
        );
        assert_eq!(passive_web.await.unwrap().status(), StatusCode::NOT_FOUND);
        let _ = call(state, "fixture/missing").await;
        assert_eq!(demands.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn abandoned_stage_releases_waiting_requests_as_not_found() {
        let (state, installer) = HostState::staged(tagged(&[("fixture/early", "early")]));
        let state = Arc::new(state);
        let waiting = tokio::spawn(call(state.clone(), "fixture/late"));
        tokio::task::yield_now().await;
        drop(installer);
        assert_eq!(waiting.await.unwrap().status(), StatusCode::NOT_FOUND);
        assert_eq!(
            value_of(json_body(call(state, "fixture/early").await).await),
            json!("early")
        );
    }

    #[tokio::test]
    async fn staged_streams_wait_for_the_full_surface_and_fail_when_abandoned() {
        let (state, installer) = HostState::staged(tagged(&[]));
        let state = Arc::new(state);
        let opener = stream_opener(&state).expect("a staged state always has an opener");
        drop(installer);
        let uplink = UplinkInbox::new(1024, "fixture/follow", CancelToken::new(), |_| {});
        let failure = opener
            .open(
                "fixture/follow".into(),
                Value::Null,
                uplink,
                PeerScope::with_id(
                    "test-peer".to_owned(),
                    Principal {
                        kind: PrincipalKind::Owner,
                        id: None,
                    },
                    Interactions::Answer,
                    CancelToken::new(),
                ),
                CancelToken::new(),
                RemoteUplinkWindow {
                    max_bytes: 1024,
                    frame_overhead_bytes: 0,
                },
            )
            .await
            .err()
            .expect("an abandoned stage refuses streams");
        assert_eq!(failure.code, "gateway/unavailable");
    }

    /// Raw bytes reach the client as parts beside the answer.
    #[tokio::test]
    async fn bytes_of_an_answer_travel_beside_it() {
        use dsh_api_gateway::unary::PathSegment;
        struct File;
        #[async_trait]
        impl RemoteEndpoint for File {
            async fn call(&self, _invocation: Invocation, _payload: Option<Value>) -> RemoteResult {
                unreachable!("the link asks for the bytes")
            }
            async fn call_with_bytes(
                &self,
                _invocation: Invocation,
                _payload: Option<Value>,
            ) -> RemoteBytesResult {
                let path = vec![PathSegment::Key("data".into())];
                let bytes = Bytes::from_static(b"abc\x00\xff");
                Ok((Some(json!({"data": null})), vec![RpcAttachment { path, bytes }]))
            }
        }
        let mut remote = RpcRouter::new(Arc::new(Admit));
        remote.register("fixture/echo", Arc::new(File)).unwrap();
        let body =
            json!({"type":"client-request","rpcId":"r1","method":"fixture/echo","payload":null});
        let answer = request(Arc::new(HostState::new(remote)), body).await;
        let kind = answer.headers()[header::CONTENT_TYPE].to_str().unwrap().to_owned();
        assert!(kind.starts_with("multipart/form-data; boundary="), "{kind}");
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        assert!(body.windows(5).any(|part| part == b"abc\x00\xff"));
    }

    #[tokio::test]
    async fn unary_transport_admits_peers_and_echoes_correlation() {
        let body =
            json!({"type":"client-request","rpcId":"r1","method":"fixture/echo","payload":null});
        assert_eq!(
            request(Arc::new(HostState::default()), body.clone())
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let mut remote = RpcRouter::new(Arc::new(Admit));
        remote.register("fixture/echo", Arc::new(Echo)).unwrap();
        assert!(matches!(
            remote.register("fixture/echo", Arc::new(Echo)),
            Err(RpcRegistrationError::Duplicate(_))
        ));
        let state = Arc::new(HostState::new(remote));
        assert_eq!(
            json_body(request(state.clone(), body).await).await,
            json!({"type":"server-response","rpcId":"r1","result":{"ok":true,"value":null}})
        );
        let failure = json_body(
            request(
                state,
                json!({
                    "type":"client-request","rpcId":"r2","method":"other","payload":null
                }),
            )
            .await,
        )
        .await;
        assert_eq!(
            failure,
            json!({"type":"server-response","rpcId":"r2","result":{"ok":false,
                "error":{"code":"gateway/bad-request","message":"method \"other\" does not match endpoint \"fixture/echo\"","details":{"issues":[]}}
            }})
        );
    }
}
