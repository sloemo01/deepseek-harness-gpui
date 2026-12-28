//! Embeddable Rust Host and its launch lifecycle.
//!
//! The `server` feature carries the HTTP Host. The lifecycle modules are
//! server-independent so the desktop shell can supervise a Host child without
//! linking the server implementation.

pub mod authentication;
pub mod control;
pub mod desktop_runtime;
pub mod flow;
pub mod instance;
pub mod lifecycle;
pub mod login_shell;
pub mod open_files;
pub mod shutdown;
pub mod supervisor;

#[cfg(feature = "server")]
pub mod rpc;
#[cfg(feature = "server")]
pub mod tls;

pub use lifecycle::{Generation, Lifecycle, NeverReady, Phase};
#[cfg(feature = "server")]
pub use tls::{TlsConfig, TlsListener, load_tls_server_config};

#[cfg(feature = "server")]
pub use server::*;

#[cfg(feature = "server")]
mod server {
    use crate::{TlsConfig, TlsListener, lifecycle::Lifecycle, load_tls_server_config, rpc};
    use axum::{
        Json, Router,
        extract::{Request, State},
        middleware::Next,
        response::{IntoResponse, Response},
        routing::get,
    };
    use base64::Engine as _;
    use dsh_client_connection_trust::{
        API_PATH, ConnectionTrustRequest, assert_trusted_authority,
        is_trusted_api_request_with_protocol,
    };
    use dsh_prelude::serde_json::{Value, json};
    use sha1::{Digest, Sha1};
    use std::{
        collections::{HashMap, HashSet},
        future::Future,
        io,
        net::SocketAddr,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[derive(Debug, Clone)]
    pub struct HostOptions {
        pub bind: SocketAddr,
        pub tls: Option<TlsConfig>,
        pub trusted_hosts: Vec<String>,
    }

    impl Default for HostOptions {
        fn default() -> Self {
            // packages/bundle/web-app/cordis.patch.yml
            Self {
                bind: SocketAddr::from(([127, 0, 0, 1], 3080)),
                tls: None,
                trusted_hosts: Vec::new(),
            }
        }
    }

    impl HostOptions {
        /// Owned ephemeral loopback listener used by the desktop Host child.
        /// See `apps/desktop-host/src/index.ts`.
        pub fn desktop() -> Self {
            Self {
                bind: SocketAddr::from(([127, 0, 0, 1], 0)),
                ..Self::default()
            }
        }
    }

    struct BoundHost<'a>(&'a Lifecycle);

    impl Drop for BoundHost<'_> {
        fn drop(&mut self) {
            self.0.mark_stopped();
        }
    }

    type WebServer = dsh_host_webserver::units::u007c::WebServer;

    pub struct HostState {
        pub(crate) remote: rpc::RpcRouter,
        pub(crate) lifecycle: Lifecycle,
        /// The composition's `webServer` service. When present, requests no
        /// Host-native route matches dispatch through its route tables — the
        /// oracle's single listener serving both Host and plugin routes.
        pub(crate) webserver: Option<Arc<WebServer>>,
        /// Present for a staged state: `remote` is then the early router and
        /// the full surface arrives through [`HostInstaller::install`].
        pub(crate) stage: Option<tokio::sync::watch::Receiver<Stage>>,
        /// Runs the first time a request needs the full surface of a staged Host.
        pub(crate) full_surface_demand: Option<Arc<dyn Fn() + Send + Sync>>,
        pub(crate) full_surface_demanded: AtomicBool,
        /// Ambient startup queries/listeners that may wait for activation but
        /// must not themselves cause it.
        pub(crate) passive_full_surface_endpoints: HashSet<String>,
    }

    /// The full Remote surface installed into a staged [`HostState`].
    pub(crate) struct Installed {
        pub(crate) remote: rpc::RpcRouter,
        pub(crate) webserver: Option<Arc<WebServer>>,
    }

    #[derive(Clone)]
    pub(crate) enum Stage {
        Pending,
        Installed(Arc<Installed>),
        /// The installer was dropped without installing (boot failed).
        Abandoned,
    }

    /// Installs the full Remote surface into a staged [`HostState`] exactly
    /// once. Dropping it uninstalled abandons the stage: requests waiting for
    /// the full surface then fail as for an unknown endpoint.
    pub struct HostInstaller {
        stage: tokio::sync::watch::Sender<Stage>,
    }

    impl HostInstaller {
        /// Serve every endpoint, stream and webserver route from `remote` and
        /// `webserver` from now on, and release requests waiting for them.
        pub fn install(self, remote: rpc::RpcRouter, webserver: Option<Arc<WebServer>>) {
            self.stage
                .send_replace(Stage::Installed(Arc::new(Installed { remote, webserver })));
        }
    }

    impl Drop for HostInstaller {
        fn drop(&mut self) {
            self.stage.send_if_modified(|stage| {
                if matches!(stage, Stage::Pending) {
                    *stage = Stage::Abandoned;
                    true
                } else {
                    false
                }
            });
        }
    }

    impl HostState {
        pub fn new(remote: rpc::RpcRouter) -> Self {
            Self {
                remote,
                lifecycle: Lifecycle::default(),
                webserver: None,
                stage: None,
                full_surface_demand: None,
                full_surface_demanded: AtomicBool::new(false),
                passive_full_surface_endpoints: HashSet::new(),
            }
        }

        /// A state that serves `early`'s endpoints while the full surface is
        /// still being composed. Any other request waits until the returned
        /// installer installs the full surface (or is dropped), and from then
        /// on every request is served by the full surface alone. `early`'s
        /// admission policy applies until then.
        pub fn staged(early: rpc::RpcRouter) -> (Self, HostInstaller) {
            let (stage, receiver) = tokio::sync::watch::channel(Stage::Pending);
            let mut state = Self::new(early);
            state.stage = Some(receiver);
            (state, HostInstaller { stage })
        }

        /// Invoke `demand` when a request needs the full surface of a staged
        /// Host. Staged launchers use this to start deferred composition work
        /// exactly when a dynamic route, stream, or plugin asset requires it.
        pub fn with_full_surface_demand(
            mut self,
            demand: impl Fn() + Send + Sync + 'static,
        ) -> Self {
            self.full_surface_demand = Some(Arc::new(demand));
            self
        }

        /// Mark ambient endpoints whose cold-start use must not wake the
        /// deferred profile. The desktop launcher owns this endpoint policy.
        pub fn with_passive_full_surface_endpoints(
            mut self,
            endpoints: impl IntoIterator<Item = impl Into<String>>,
        ) -> Self {
            self.passive_full_surface_endpoints = endpoints.into_iter().map(Into::into).collect();
            self
        }

        pub(crate) fn passive_full_surface(&self, endpoint: &str) -> bool {
            self.passive_full_surface_endpoints.contains(endpoint)
        }

        /// Request deferred full-surface work. Returns true only for the call
        /// that first opens that demand; concurrent waiting requests share it.
        pub(crate) fn request_full_surface(&self) -> bool {
            if !self.pending() || self.full_surface_demand.is_none() {
                return false;
            }
            if self.full_surface_demanded.swap(true, Ordering::AcqRel) {
                return false;
            }
            if let Some(demand) = &self.full_surface_demand {
                demand();
            }
            true
        }

        /// The installed full surface of a staged state, if any yet.
        pub(crate) fn installed(&self) -> Option<Arc<Installed>> {
            match self.stage.as_ref().map(|stage| stage.borrow().clone()) {
                Some(Stage::Installed(installed)) => Some(installed),
                _ => None,
            }
        }

        /// Whether a staged state is still waiting for its full surface.
        pub(crate) fn pending(&self) -> bool {
            self.stage
                .as_ref()
                .is_some_and(|stage| matches!(*stage.borrow(), Stage::Pending))
        }

        /// Wait until a staged state is installed or abandoned.
        pub(crate) async fn settled(&self) {
            if let Some(stage) = &self.stage {
                let mut stage = stage.clone();
                let _ = stage
                    .wait_for(|stage| !matches!(stage, Stage::Pending))
                    .await;
            }
        }

        /// The router serving requests now: the installed full surface, or
        /// this state's own router.
        pub(crate) fn with_router<R>(&self, read: impl FnOnce(&rpc::RpcRouter) -> R) -> R {
            match self.installed() {
                Some(installed) => read(&installed.remote),
                None => read(&self.remote),
            }
        }

        /// The webserver serving plugin routes now.
        pub(crate) fn current_webserver(&self) -> Option<Arc<WebServer>> {
            match self.installed() {
                Some(installed) => installed.webserver.clone(),
                None if self.stage.is_some() => None,
                None => self.webserver.clone(),
            }
        }

        /// Bind the composition's `webServer` service so unmatched requests
        /// dispatch through its registered plugin routes.
        pub fn with_webserver(
            mut self,
            webserver: Arc<dsh_host_webserver::units::u007c::WebServer>,
        ) -> Self {
            self.webserver = Some(webserver);
            self
        }

        /// The `webServer` service socket dispatch consults, when bound.
        pub fn webserver(&self) -> Option<Arc<WebServer>> {
            self.current_webserver()
        }

        pub fn lifecycle(&self) -> &Lifecycle {
            &self.lifecycle
        }

        pub fn is_ready(&self) -> bool {
            self.lifecycle.is_ready()
        }

        /// The RPC admission policy, so a launcher can verify its own credential
        /// is accepted before announcing readiness.
        pub fn admission(&self) -> Option<Arc<dyn rpc::Admission>> {
            self.with_router(|router| router.admission().cloned())
        }
    }

    impl Default for HostState {
        fn default() -> Self {
            Self::new(rpc::RpcRouter::default())
        }
    }

    pub fn router(state: Arc<HostState>) -> Router {
        let mut router = Router::new()
            .route("/health", get(health))
            .route("/api/remote.mux", get(rpc::handle_remote_mux))
            .route("/api/{*endpoint}", axum::routing::any(rpc::handle));
        if state.webserver.is_some() || state.stage.is_some() {
            router = router.fallback(handle_webserver_route);
        }
        router.with_state(state)
    }

    fn header_value<'a>(headers: &'a axum::http::HeaderMap, name: &str) -> Option<&'a str> {
        headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The caller's socket address, `ip:port`, when the listener tells it.
    pub fn caller(extensions: &axum::http::Extensions) -> Option<String> {
        extensions.get::<axum::extract::ConnectInfo<SocketAddr>>().map(|caller| caller.0.to_string())
    }

    pub(crate) fn is_upgrade_request(headers: &axum::http::HeaderMap) -> bool {
        header_value(headers, "upgrade").is_some()
            && header_value(headers, "connection").is_some_and(|value| {
                value
                    .to_ascii_lowercase()
                    .split(',')
                    .any(|part| part.trim() == "upgrade")
            })
    }

    fn websocket_accept(key: &str) -> String {
        const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
        let mut hash = Sha1::new();
        hash.update(key.as_bytes());
        hash.update(GUID.as_bytes());
        base64::engine::general_purpose::STANDARD.encode(hash.finalize())
    }

    /// Drive one hyper-upgraded byte stream. Both directions use the bounded
    /// channels owned by `WebUpgradeSocket`; when the protocol side is slow,
    /// this read task waits and the peer is slowed by TCP backpressure rather
    /// than by unbounded host memory growth. Dropping the IO half is the RAII
    /// close signal for the mirrored protocol owner.
    async fn drive_upgraded_socket(
        upgraded: hyper::upgrade::Upgraded,
        io: dsh_host_webserver::units::u007c::WebUpgradeSocketIo,
        ended: Option<tokio_util::sync::CancellationToken>,
    ) {
        let upgraded = hyper_util::rt::TokioIo::new(upgraded);
        let (mut reader, mut writer) = tokio::io::split(upgraded);
        let inbound = io.inbound;
        let mut outbound = io.outbound;
        let mut read_task = tokio::spawn(async move {
            let mut buffer = [0_u8; 16 * 1024];
            loop {
                match reader.read(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        if inbound.send(buffer[..read].to_vec()).await.is_err() {
                            break;
                        }
                    }
                }
            }
            // Dropping inbound here closes the protocol owner's read side.
        });
        let mut write_task = tokio::spawn(async move {
            while let Some(command) = outbound.recv().await {
                match command {
                    dsh_host_webserver::units::u007c::WebUpgradeSocketCommand::Write(bytes) => {
                        if writer.write_all(&bytes).await.is_err() {
                            break;
                        }
                    }
                    dsh_host_webserver::units::u007c::WebUpgradeSocketCommand::End => {
                        let _ = writer.shutdown().await;
                    }
                    dsh_host_webserver::units::u007c::WebUpgradeSocketCommand::Destroy => break,
                }
            }
            let _ = writer.shutdown().await;
        });
        tokio::select! {
            _ = &mut read_task => write_task.abort(),
            _ = &mut write_task => read_task.abort(),
            () = rpc::until_ended(ended, std::future::pending()) => {
                read_task.abort();
                write_task.abort();
            }
        }
    }

    /// Dispatch a socket upgrade through the webserver's exact upgrade table.
    ///
    /// hyper/axum owns the HTTP/1.1 101 response because it is the server
    /// implementation. The worker-side Duplex projection consumes the oracle
    /// ws library's duplicate response head before tunnelling, so every byte
    /// after that head is exactly the byte stream the oracle handler writes
    /// and reads. This preserves raw-stream upgrade transport rather than
    /// narrowing the contract to WebSocket frames.
    async fn handle_webserver_upgrade(
        webserver: Arc<dsh_host_webserver::units::u007c::WebServer>,
        mut request: Request,
        ended: Option<tokio_util::sync::CancellationToken>,
    ) -> Response {
        let upgrade_future = hyper::upgrade::on(&mut request);
        let (parts, _body) = request.into_parts();
        let target = parts
            .uri
            .path_and_query()
            .map(|value| value.as_str().to_owned())
            .unwrap_or_else(|| parts.uri.path().to_owned());
        let url = format!("http://x{target}");
        let pathname = dsh_host_webserver::units::u007c::url_pathname(&url);
        webserver.upgrade_arrives(&pathname).await;
        let Some(route) = webserver.upgrade_route(&pathname) else {
            return axum::http::StatusCode::NOT_FOUND.into_response();
        };
        let mut headers = Vec::new();
        for (name, value) in &parts.headers {
            let Ok(value) = value.to_str() else { continue };
            headers.push((name.as_str().to_owned(), value.to_owned()));
        }
        let auth_request = dsh_host_webserver::units::u007c::WebAuthRequest {
            headers: headers.clone(),
            method: Some(parts.method.as_str().to_owned()),
            url: url.clone(),
            transport: dsh_host_webserver::units::u007c::WebTransport::Upgrade,
            signal: None,
            socket_destroyed: false,
            remote_addr: caller(&parts.extensions),
        };
        let peer = match webserver.authorize(&auth_request, &route.auth) {
            dsh_host_webserver::units::u007c::WebAdmission::Deny { status } => {
                let body = match status {
                    401 => "unauthorized",
                    503 => "authentication unavailable",
                    _ => "forbidden",
                };
                return Response::builder()
                    .status(
                        axum::http::StatusCode::from_u16(status)
                            .unwrap_or(axum::http::StatusCode::FORBIDDEN),
                    )
                    .header("cache-control", "no-store")
                    .body(axum::body::Body::from(body))
                    .unwrap_or_else(|_| axum::http::StatusCode::FORBIDDEN.into_response());
            }
            dsh_host_webserver::units::u007c::WebAdmission::Allow { peer } => peer,
        };

        accept_upgrade(webserver, route, auth_request, peer, &parts.headers, upgrade_future, ended)
    }

    /// Answer one upgrade whose caller is already admitted: the response is
    /// the 101 switch, and once the connection is handed over the route's
    /// listener waterfall and protocol handler own the byte stream.
    fn accept_upgrade(
        webserver: Arc<dsh_host_webserver::units::u007c::WebServer>,
        route: Arc<dsh_host_webserver::units::u007c::WebUpgradeRoute>,
        auth_request: dsh_host_webserver::units::u007c::WebAuthRequest,
        peer: Option<dsh_host_webserver::units::u007c::WebPeer>,
        headers: &axum::http::HeaderMap,
        upgrade_future: hyper::upgrade::OnUpgrade,
        ended: Option<tokio_util::sync::CancellationToken>,
    ) -> Response {
        let (io, socket) = dsh_host_webserver::units::u007c::web_upgrade_socket_pair();
        let invocation = dsh_host_webserver::units::u007c::WebUpgradeInvocation {
            request: auth_request,
            peer,
            socket: socket.clone(),
            head: Vec::new(),
        };
        let dispatch_server = webserver;
        tokio::spawn(async move {
            match upgrade_future.await {
                Ok(upgraded) => {
                    tokio::spawn(drive_upgraded_socket(upgraded, io, ended));
                    // Oracle `webserver/upgrade`: admitted upgrades pass through
                    // the listener waterfall before their protocol handler.
                    dispatch_server.dispatch_upgrade(route, invocation).await;
                }
                Err(error) => {
                    socket.mark_destroyed();
                    tracing::warn!(%error, "web upgrade transport failed before socket ownership");
                }
            }
        });

        let upgrade_protocol = header_value(headers, "upgrade")
            .unwrap_or("websocket")
            .to_owned();
        let mut builder = Response::builder()
            .status(axum::http::StatusCode::SWITCHING_PROTOCOLS)
            .header("connection", "upgrade")
            .header("upgrade", upgrade_protocol.as_str());
        if upgrade_protocol.eq_ignore_ascii_case("websocket")
            && let Some(key) = header_value(headers, "sec-websocket-key")
        {
            builder = builder.header("sec-websocket-accept", websocket_accept(key));
        }
        builder
            .body(axum::body::Body::empty())
            .unwrap_or_else(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }

    /// Dispatch a plugin upgrade route for an embedding host that authenticates
    /// callers itself (the Web host's admission controller). The route's own
    /// authentication rule still applies to the supplied Peer.
    pub async fn serve_admitted_webserver_upgrade(
        webserver: Arc<dsh_host_webserver::units::u007c::WebServer>,
        mut request: Request,
        peer: Option<dsh_host_webserver::units::u007c::WebPeer>,
    ) -> Response {
        let upgrade_future = hyper::upgrade::on(&mut request);
        let (parts, _body) = request.into_parts();
        let target = parts
            .uri
            .path_and_query()
            .map(|value| value.as_str().to_owned())
            .unwrap_or_else(|| parts.uri.path().to_owned());
        let url = format!("http://x{target}");
        let pathname = dsh_host_webserver::units::u007c::url_pathname(&url);
        let Some(route) = webserver.upgrade_route(&pathname) else {
            return axum::http::StatusCode::NOT_FOUND.into_response();
        };
        let auth_request = dsh_host_webserver::units::u007c::WebAuthRequest {
            headers: parts
                .headers
                .iter()
                .filter_map(|(name, value)| {
                    Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
                })
                .collect(),
            method: Some(parts.method.as_str().to_owned()),
            url,
            transport: dsh_host_webserver::units::u007c::WebTransport::Upgrade,
            signal: None,
            socket_destroyed: false,
            remote_addr: caller(&parts.extensions),
        };
        match dsh_host_webserver::units::u007c::WebServer::admit_peer(&route.auth, &auth_request, peer) {
            Ok(peer) => accept_upgrade(webserver, route, auth_request, peer, &parts.headers, upgrade_future, None),
            Err(status) => Response::builder()
                .status(
                    axum::http::StatusCode::from_u16(status)
                        .unwrap_or(axum::http::StatusCode::FORBIDDEN),
                )
                .header("cache-control", "no-store")
                .body(axum::body::Body::from(if status == 401 { "unauthorized" } else { "forbidden" }))
                .unwrap_or_else(|_| axum::http::StatusCode::FORBIDDEN.into_response()),
        }
    }

    /// Whether `headers` ask to switch protocols.
    pub fn is_upgrade(headers: &axum::http::HeaderMap) -> bool {
        is_upgrade_request(headers)
    }

    /// Socket dispatch for host-webserver plugin routes. The oracle's listener
    /// answers every request through the `webServer` service's tables; this
    /// fallback is the same dispatch for every path the Host-native routes do
    /// not claim. Oracle: the request listener in
    /// `packages/host/webserver/src/index.ts`.
    async fn handle_webserver_route(
        State(state): State<Arc<HostState>>,
        request: Request,
    ) -> Response {
        serve_webserver_route(state, request).await
    }

    fn streamed_file_body(file: tokio::fs::File, len: u64) -> axum::body::Body {
        axum::body::Body::from_stream(tokio_util::io::ReaderStream::with_capacity(
            file.take(len),
            4096,
        ))
    }

    /// Dispatch one request through the composition webserver. This is shared
    /// by the Axum fallback and by `/api` dispatch when a plugin route is a
    /// longer/more specific match than the host-native unary transport.
    pub(crate) async fn serve_webserver_route(state: Arc<HostState>, request: Request) -> Response {
        if state.pending() {
            let endpoint = format!("webserver:{}", request.uri().path());
            if !state.passive_full_surface(&endpoint) {
                rpc::demand_full_surface(&state, "webserver", &endpoint);
            }
            state.settled().await;
        }
        let Some(webserver) = state.current_webserver() else {
            return axum::http::StatusCode::NOT_FOUND.into_response();
        };
        let ended = state.admission().and_then(|admission| admission.ended(request.headers()));
        if is_upgrade_request(request.headers()) {
            return handle_webserver_upgrade(webserver, request, ended).await;
        }
        let (parts, body) = request.into_parts();
        let target = parts
            .uri
            .path_and_query()
            .map(|value| value.as_str().to_owned())
            .unwrap_or_else(|| parts.uri.path().to_owned());
        // Oracle: the request target resolves against a placeholder origin;
        // the client's authority stays only in the `host` header.
        let url = format!("http://x{target}");
        let mut headers = Vec::new();
        for (name, value) in &parts.headers {
            let Ok(value) = value.to_str() else {
                continue;
            };
            headers.push((name.as_str().to_owned(), value.to_owned()));
        }
        let body = match axum::body::to_bytes(body, 64 * 1024 * 1024).await {
            Ok(bytes) => bytes.to_vec(),
            Err(_) => return axum::http::StatusCode::BAD_REQUEST.into_response(),
        };
        let response = webserver
            .serve_http(dsh_host_webserver::units::u007c::WebResourceRequest {
                method: parts.method.as_str().to_owned(),
                url,
                headers,
                body,
                signal: None,
                remote_addr: caller(&parts.extensions),
                local_addr: None,
            })
            .await;
        let dsh_host_webserver::units::u007c::WebResponse {
            status,
            headers,
            body,
            body_file,
            body_stream,
            ..
        } = response;
        let body = if let Some(stream) = body_stream {
            // An event stream has no end of its own, and the Host cannot stop before it has one.
            let mut phase = state.lifecycle.subscribe();
            let stopping = async move {
                rpc::until_ended(ended, async { drop(phase.wait_for(|phase| phase.is_ending()).await) }).await
            };
            let pieces = futures::stream::poll_fn(move |cx| stream.poll_piece(cx));
            axum::body::Body::from_stream(futures::StreamExt::take_until(pieces, Box::pin(stopping)))
        } else if let Some(file) = body_file {
            match tokio::fs::File::open(&file.path).await {
                Ok(opened) => streamed_file_body(opened, file.len),
                Err(_) => return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        } else {
            axum::body::Body::from(body)
        };
        let status = axum::http::StatusCode::from_u16(status)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        let mut builder = Response::builder().status(status);
        for (name, value) in headers {
            if let (Ok(name), Ok(value)) = (
                axum::http::HeaderName::try_from(name.as_str()),
                axum::http::HeaderValue::from_str(&value),
            ) {
                builder = builder.header(name, value);
            }
        }
        builder
            .body(body)
            .unwrap_or_else(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }

    #[derive(Clone)]
    struct ApiTrustFence {
        trusted_hosts: Arc<Vec<String>>,
        bind_host: String,
        protocol: &'static str,
    }

    fn trust_headers(request: &Request) -> HashMap<String, String> {
        let mut headers = HashMap::new();
        for (name, value) in request.headers() {
            let Ok(value) = value.to_str() else {
                continue;
            };
            headers
                .entry(name.as_str().to_owned())
                .and_modify(|existing: &mut String| {
                    existing.push_str(", ");
                    existing.push_str(value);
                })
                .or_insert_with(|| value.to_owned());
        }
        headers
    }

    async fn trust_api_requests(
        State(fence): State<ApiTrustFence>,
        request: Request,
        next: Next,
    ) -> Response {
        let path = request.uri().path();
        if path != API_PATH && !path.starts_with("/api/") {
            return next.run(request).await;
        }
        let trust_request = ConnectionTrustRequest {
            headers: trust_headers(&request),
            method: Some(request.method().as_str().to_owned()),
            url: Some(request.uri().to_string()),
            aborted: false,
            socket_destroyed: false,
        };
        if is_trusted_api_request_with_protocol(
            &trust_request,
            &fence.trusted_hosts,
            Some(&fence.bind_host),
            fence.protocol,
        ) {
            next.run(request).await
        } else {
            (axum::http::StatusCode::FORBIDDEN, "forbidden").into_response()
        }
    }

    async fn health(State(state): State<Arc<HostState>>) -> Json<Value> {
        Json(json!({ "ok": true, "booted": state.is_ready() }))
    }

    /// Resolve an oracle bind literal — one concrete IPv4 or IPv6 address with
    /// an optional `%zone` interface selector — into the socket address the
    /// listener binds. Oracle: `parseIpLiteral` in
    /// packages/host/webserver/src/index.ts; the value handed to `listen`
    /// keeps its zone. DNS names are not bind addresses: the oracle rejects
    /// them at config load, and so does this resolution.
    pub fn resolve_bind_address(host: &str, port: u16) -> io::Result<SocketAddr> {
        use std::net::IpAddr;
        let not_literal = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "webserver: host {} is not a concrete IPv4 or IPv6 address literal",
                    dsh_prelude::serde_json::to_string(host).unwrap_or_else(|_| host.to_owned())
                ),
            )
        };
        let (address, zone) = match host.split_once('%') {
            Some((address, zone)) => (address, Some(zone)),
            None => (host, None),
        };
        if zone.is_some_and(|zone| zone.is_empty() || zone.contains('%')) {
            return Err(not_literal());
        }
        let ip: IpAddr = address.parse().map_err(|_| not_literal())?;
        match (ip, zone) {
            (IpAddr::V4(v4), None) => Ok(SocketAddr::new(IpAddr::V4(v4), port)),
            (IpAddr::V4(_), Some(_)) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "webserver: host {host:?} carries an interface zone id, which only scoped IPv6 literals support"
                ),
            )),
            (IpAddr::V6(v6), zone) => {
                let scope = match zone {
                    None => 0,
                    Some(zone) => resolve_zone_id(zone).ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("webserver: host {host:?} names an interface zone this host cannot resolve"),
                        )
                    })?,
                };
                Ok(SocketAddr::V6(std::net::SocketAddrV6::new(
                    v6, port, 0, scope,
                )))
            }
        }
    }

    #[cfg(unix)]
    fn resolve_zone_id(zone: &str) -> Option<u32> {
        if zone.bytes().all(|byte| byte.is_ascii_digit()) {
            return zone.parse().ok();
        }
        let name = std::ffi::CString::new(zone).ok()?;
        let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
        (index != 0).then_some(index)
    }

    #[cfg(not(unix))]
    fn resolve_zone_id(zone: &str) -> Option<u32> {
        zone.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| zone.parse().ok())?
    }

    pub async fn serve(options: HostOptions, state: Arc<HostState>) -> io::Result<()> {
        serve_until(options, state, std::future::pending()).await
    }

    /// Publish readiness only after binding; stop new RPCs and notify in-flight
    /// handlers before waiting for HTTP drain. See `apps/cli/src/profile-boot.ts`.
    pub async fn serve_until(
        options: HostOptions,
        state: Arc<HostState>,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> io::Result<()> {
        if options.bind.ip().is_unspecified() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "wildcard bind address is not supported",
            ));
        }
        if state.lifecycle.phase() != crate::Phase::Starting {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Host has already been started",
            ));
        }
        for entry in &options.trusted_hosts {
            if let Err(message) = assert_trusted_authority(entry) {
                state.lifecycle.mark_stopped();
                return Err(io::Error::new(io::ErrorKind::InvalidInput, message));
            }
        }
        let tls_config = match options.tls.as_ref().map(load_tls_server_config).transpose() {
            Ok(config) => config,
            Err(error) => {
                state.lifecycle.mark_stopped();
                return Err(error);
            }
        };
        let protocol = if tls_config.is_some() {
            "https:"
        } else {
            "http:"
        };
        let trust_fence = ApiTrustFence {
            trusted_hosts: Arc::new(options.trusted_hosts.clone()),
            bind_host: options.bind.ip().to_string(),
            protocol,
        };
        let mut shutdown = Box::pin(shutdown);
        let listener = tokio::select! {
            biased;
            _ = &mut shutdown => {
                state.lifecycle.mark_stopped();
                return Ok(());
            }
            listener = tokio::net::TcpListener::bind(options.bind) => match listener {
                Ok(listener) => listener,
                Err(error) => {
                    state.lifecycle.mark_stopped();
                    return Err(error);
                }
            },
        };
        let address = listener.local_addr()?;
        if !state.lifecycle.mark_ready(address) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Host has already been started",
            ));
        }
        let _bound = BoundHost(&state.lifecycle);
        tracing::info!(bind = %address, protocol, "dsh host ready");
        let stopping = state.clone();
        let app = router(state.clone()).layer(axum::middleware::from_fn_with_state(
            trust_fence,
            trust_api_requests,
        ));
        let shutdown = async move {
            shutdown.await;
            stopping.lifecycle.mark_stopping();
        };
        if let Some(tls_config) = tls_config {
            axum::serve(TlsListener::new(listener, tls_config), app)
                .with_graceful_shutdown(shutdown)
                .await
        } else {
            axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .with_graceful_shutdown(shutdown)
                .await
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::Phase;
        use tokio::sync::oneshot;

        async fn raw_http(address: SocketAddr, request: &str) -> String {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).await.unwrap();
            String::from_utf8_lossy(&response).into_owned()
        }

        #[tokio::test]
        async fn unmatched_requests_dispatch_through_webserver_route_tables() {
            use dsh_host_webserver::units::u007c::{
                WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind,
                WebServer, WebServerConfig, resource,
            };
            let server = WebServer::new(WebServerConfig {
                host: "127.0.0.1".into(),
                port: 0,
                tls: None,
                compression: dsh_host_webserver::units::u007c::WebCompression::None,
                compression_level: 1,
                compression_threshold_bytes: 1024,
            })
            .unwrap();
            let anonymous = WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous);
            let _seat = server
                .register(WebResourceRoute {
                    kind: WebRouteKind::Exact,
                    path: "/plugin/route".into(),
                    resource: resource(|request, _| async move {
                        WebResponse::new(200, format!("caller {}", request.remote_addr.unwrap_or_default()).into_bytes())
                            .header("content-type", "text/plain")
                    }),
                    auth: anonymous,
                })
                .unwrap();
            let _api_seat = server
                .register_handler_resource(WebResourceRoute {
                    kind: WebRouteKind::Exact,
                    path: "/api/plugin-route".into(),
                    resource: resource(|_, _| async {
                        WebResponse::new(200, b"plugin-api-served".to_vec())
                            .header("content-type", "text/plain")
                    }),
                    auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
                })
                .unwrap();
            let state = Arc::new(HostState::default().with_webserver(server));
            let (stop, shutdown) = oneshot::channel::<()>();
            let host = tokio::spawn(serve_until(
                HostOptions::desktop(),
                state.clone(),
                async move {
                    let _ = shutdown.await;
                },
            ));
            let address =
                tokio::time::timeout(std::time::Duration::from_secs(5), state.lifecycle().ready())
                    .await
                    .unwrap()
                    .unwrap();

            // A registered plugin route serves through the Host listener.
            let response = raw_http(
                address,
                "GET /plugin/route HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            )
            .await;
            assert!(response.starts_with("HTTP/1.1 200"), "{response}");
            // With the address the caller really has.
            let caller = response.rsplit_once("caller 127.0.0.1:").map(|(_, port)| port.parse::<u16>());
            assert!(matches!(caller, Some(Ok(port)) if port != 0), "{response}");

            // The oracle method contract for resource routes is enforced.
            let response = raw_http(
                address,
                "POST /plugin/route HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
            assert!(response.starts_with("HTTP/1.1 405"), "{response}");

            // Unmatched paths answer 404 while no fallback seat is claimed.
            let response = raw_http(
                address,
                "GET /nowhere HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            )
            .await;
            assert!(response.starts_with("HTTP/1.1 404"), "{response}");

            // An explicit plugin route below /api is a more specific owner than
            // the host-native unary transport: it reaches the webserver table
            // before unary admission rather than being swallowed by /api/{*endpoint}.
            let response = raw_http(
                address,
                "POST /api/plugin-route HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
            assert!(response.starts_with("HTTP/1.1 200"), "{response}");
            assert!(response.ends_with("plugin-api-served"), "{response}");

            // Host-native routes still win over the plugin dispatch fallback.
            let response = raw_http(
                address,
                "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            )
            .await;
            assert!(response.starts_with("HTTP/1.1 200"), "{response}");

            stop.send(()).unwrap();
            host.await.unwrap().unwrap();
        }

        #[tokio::test]
        async fn streamed_file_body_honors_the_validated_len() {
            let directory = std::env::temp_dir().join(format!(
                "dsh-host-file-body-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&directory).unwrap();
            let path = directory.join("asset.wasm");
            let contents = vec![b'x'; 128 * 1024 + 17];
            std::fs::write(&path, &contents).unwrap();
            let validated_len = 96 * 1024 + 5;

            let file = tokio::fs::File::open(&path).await.unwrap();
            let body = streamed_file_body(file, validated_len as u64);
            let bytes = axum::body::to_bytes(body, contents.len()).await.unwrap();

            assert_eq!(bytes.as_ref(), &contents[..validated_len]);
            std::fs::remove_dir_all(directory).unwrap();
        }

        #[tokio::test]
        async fn readiness_is_published_after_bind_and_cleared_at_shutdown() {
            let state = Arc::new(HostState::default());
            assert!(!state.is_ready());
            let (stop, shutdown) = oneshot::channel::<()>();
            let host = tokio::spawn(serve_until(
                HostOptions::desktop(),
                state.clone(),
                async move {
                    let _ = shutdown.await;
                },
            ));
            let address =
                tokio::time::timeout(std::time::Duration::from_secs(5), state.lifecycle().ready())
                    .await
                    .unwrap()
                    .unwrap();
            assert_ne!(address.port(), 0);
            assert!(state.is_ready());
            stop.send(()).unwrap();
            host.await.unwrap().unwrap();
            assert!(!state.is_ready());
            assert_eq!(state.lifecycle().phase(), Phase::Stopped);
        }

        #[tokio::test]
        async fn cancellation_before_bind_never_reports_ready() {
            let state = Arc::new(HostState::default());
            serve_until(HostOptions::desktop(), state.clone(), async {})
                .await
                .unwrap();
            assert_eq!(state.lifecycle().ready().await, Err(crate::NeverReady));
            let again = serve_until(HostOptions::desktop(), state, async {}).await;
            assert_eq!(again.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        }

        fn openssl_fixture(
            name: &str,
        ) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
            let directory = std::env::temp_dir().join(format!(
                "dsh-host-tls-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&directory).unwrap();
            let cert = directory.join("cert.pem");
            let key = directory.join("key.pem");
            let ca_key = directory.join("ca-key.pem");
            let ca_cert = directory.join("ca.pem");
            let csr = directory.join("server.csr");
            let extensions = directory.join("server.ext");
            std::fs::write(
                &extensions,
                "subjectAltName=DNS:localhost,IP:127.0.0.1\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\n",
            )
            .unwrap();
            let openssl = |args: &[&str]| {
                let output = std::process::Command::new("openssl")
                    .args(args)
                    .current_dir(&directory)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "openssl fixture failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            };
            openssl(&[
                "req",
                "-x509",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:P-256",
                "-nodes",
                "-days",
                "1",
                "-subj",
                "/CN=dsh-test-ca",
                "-addext",
                "basicConstraints=critical,CA:TRUE",
                "-keyout",
                "ca-key.pem",
                "-out",
                "ca.pem",
            ]);
            openssl(&[
                "req",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:P-256",
                "-nodes",
                "-subj",
                "/CN=localhost",
                "-keyout",
                "key.pem",
                "-out",
                "server.csr",
            ]);
            openssl(&[
                "x509",
                "-req",
                "-in",
                "server.csr",
                "-CA",
                "ca.pem",
                "-CAkey",
                "ca-key.pem",
                "-CAcreateserial",
                "-out",
                "cert.pem",
                "-days",
                "1",
                "-extfile",
                "server.ext",
            ]);
            assert!(
                cert.exists()
                    && key.exists()
                    && ca_cert.exists()
                    && ca_key.exists()
                    && csr.exists()
            );
            (directory, cert, key)
        }

        async fn start_host(
            options: HostOptions,
        ) -> (
            Arc<HostState>,
            SocketAddr,
            oneshot::Sender<()>,
            tokio::task::JoinHandle<io::Result<()>>,
        ) {
            let state = Arc::new(HostState::default());
            let (stop, shutdown) = oneshot::channel::<()>();
            let host = tokio::spawn(serve_until(options, state.clone(), async move {
                let _ = shutdown.await;
            }));
            let address =
                tokio::time::timeout(std::time::Duration::from_secs(5), state.lifecycle().ready())
                    .await
                    .unwrap()
                    .unwrap();
            (state, address, stop, host)
        }

        async fn raw_http_status(address: SocketAddr, host: &str) -> String {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream
                .write_all(
                    format!(
                        "GET /api/trust-test HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).await.unwrap();
            String::from_utf8_lossy(&response)
                .split_whitespace()
                .nth(1)
                .unwrap_or("missing")
                .to_owned()
        }

        fn tls_connector(ca_pems: &[Vec<u8>]) -> tokio_rustls::TlsConnector {
            let mut roots = rustls::RootCertStore::empty();
            for pem in ca_pems {
                for certificate in rustls_pemfile::certs(&mut pem.as_slice()) {
                    roots.add(certificate.unwrap()).unwrap();
                }
            }
            let client_config = rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
            tokio_rustls::TlsConnector::from(Arc::new(client_config))
        }

        fn first_certificate_der(pem: &[u8]) -> Vec<u8> {
            let mut cursor = pem;
            rustls_pemfile::certs(&mut cursor)
                .next()
                .expect("fixture certificate")
                .unwrap()
                .as_ref()
                .to_vec()
        }

        async fn tls_peer_certificate(address: SocketAddr, ca_pems: &[Vec<u8>]) -> Vec<u8> {
            let connector = tls_connector(ca_pems);
            let tcp = tokio::net::TcpStream::connect(address).await.unwrap();
            let server_name = rustls::pki_types::ServerName::try_from("localhost")
                .unwrap()
                .to_owned();
            let tls = connector.connect(server_name, tcp).await.unwrap();
            let (_, session) = tls.get_ref();
            session
                .peer_certificates()
                .expect("server certificate chain")
                .first()
                .expect("leaf certificate")
                .as_ref()
                .to_vec()
        }

        #[tokio::test]
        async fn trusted_host_fence_is_enforced_before_rpc_admission() {
            let options = HostOptions {
                trusted_hosts: vec!["harness.internal".to_owned()],
                ..HostOptions::desktop()
            };
            let (_state, address, stop, host) = start_host(options).await;
            assert_eq!(raw_http_status(address, "evil.example").await, "403");
            assert_ne!(raw_http_status(address, "harness.internal").await, "403");
            assert_ne!(
                raw_http_status(address, &format!("127.0.0.1:{}", address.port())).await,
                "403"
            );
            stop.send(()).unwrap();
            host.await.unwrap().unwrap();
        }

        #[tokio::test]
        async fn malformed_tls_material_fails_before_readiness() {
            let missing = HostOptions {
                tls: Some(TlsConfig {
                    cert_file: "/definitely/missing/dsh-cert.pem".to_owned(),
                    key_file: "/definitely/missing/dsh-key.pem".to_owned(),
                }),
                ..HostOptions::desktop()
            };
            let state = Arc::new(HostState::default());
            let error = serve_until(missing, state.clone(), async {})
                .await
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
            assert!(
                error.to_string().starts_with(
                    "webserver: cannot read tls.certFile /definitely/missing/dsh-cert.pem: "
                ),
                "{}",
                error
            );
            assert_eq!(state.lifecycle().ready().await, Err(crate::NeverReady));

            let relative_cert = format!(
                "dsh-host-definitely-missing-cert-{}-{}.pem",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let relative_error = load_tls_server_config(&TlsConfig {
                cert_file: relative_cert.clone(),
                key_file: "dsh-host-definitely-missing-key.pem".to_owned(),
            })
            .unwrap_err();
            let resolved_relative = std::path::absolute(&relative_cert).unwrap();
            assert!(
                relative_error.to_string().contains(&format!(
                    "webserver: cannot read tls.certFile {}:",
                    resolved_relative.display()
                )),
                "{}",
                relative_error
            );

            let (_directory, cert, key) = openssl_fixture("empty");
            std::fs::write(&cert, " \n\t").unwrap();
            let error = load_tls_server_config(&TlsConfig {
                cert_file: cert.to_string_lossy().into_owned(),
                key_file: key.to_string_lossy().into_owned(),
            })
            .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert_eq!(
                error.to_string(),
                format!("webserver: tls.certFile {} is empty", cert.display())
            );

            std::fs::write(&cert, "not a PEM certificate").unwrap();
            let invalid_error = load_tls_server_config(&TlsConfig {
                cert_file: cert.to_string_lossy().into_owned(),
                key_file: key.to_string_lossy().into_owned(),
            })
            .unwrap_err()
            .to_string();
            assert!(
                invalid_error.starts_with(&format!(
                    "webserver: tls.certFile {} and tls.keyFile {} are not a usable certificate and key pair: ",
                    cert.display(),
                    key.display()
                )),
                "{invalid_error}"
            );

            let (_directory_a, cert_a, _key_a) = openssl_fixture("mismatch-a");
            let (_directory_b, _cert_b, key_b) = openssl_fixture("mismatch-b");
            let error = load_tls_server_config(&TlsConfig {
                cert_file: cert_a.to_string_lossy().into_owned(),
                key_file: key_b.to_string_lossy().into_owned(),
            })
            .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            let message = error.to_string();
            assert!(
                message.starts_with(&format!(
                    "webserver: tls.certFile {} and tls.keyFile {} are not a usable certificate and key pair: ",
                    cert_a.display(),
                    key_b.display()
                )),
                "{message}"
            );
            assert!(!message.contains("PRIVATE KEY"), "{message}");
        }

        #[tokio::test]
        async fn tls_listener_accepts_https_and_does_not_answer_plain_http() {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (directory, cert, key) = openssl_fixture("serve");
            let options = HostOptions {
                tls: Some(TlsConfig {
                    cert_file: cert.to_string_lossy().into_owned(),
                    key_file: key.to_string_lossy().into_owned(),
                }),
                ..HostOptions::desktop()
            };
            let (_state, address, stop, host) = start_host(options).await;

            let cert_pem = std::fs::read(directory.join("ca.pem")).unwrap();
            let mut roots = rustls::RootCertStore::empty();
            for cert in rustls_pemfile::certs(&mut cert_pem.as_slice()) {
                roots.add(cert.unwrap()).unwrap();
            }
            let client_config = rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
            let connector = tokio_rustls::TlsConnector::from(Arc::new(client_config));
            let tcp = tokio::net::TcpStream::connect(address).await.unwrap();
            let server_name = rustls::pki_types::ServerName::try_from("localhost")
                .unwrap()
                .to_owned();
            let mut tls = connector.connect(server_name, tcp).await.unwrap();
            tls.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let mut response = Vec::new();
            tls.read_to_end(&mut response).await.unwrap();
            assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 200"));

            let mut plain = tokio::net::TcpStream::connect(address).await.unwrap();
            plain
                .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let mut plaintext_response = Vec::new();
            let _ = plain.read_to_end(&mut plaintext_response).await;
            assert!(
                !String::from_utf8_lossy(&plaintext_response).starts_with("HTTP/1.1"),
                "plaintext HTTP unexpectedly received an HTTP response"
            );

            stop.send(()).unwrap();
            host.await.unwrap().unwrap();
        }

        #[tokio::test]
        async fn tls_material_is_read_once_until_listener_reload() {
            let (directory_a, cert, key) = openssl_fixture("reload-a");
            let (directory_b, replacement_cert, replacement_key) = openssl_fixture("reload-b");
            let first_pem = std::fs::read(&cert).unwrap();
            let second_pem = std::fs::read(&replacement_cert).unwrap();
            let first_der = first_certificate_der(&first_pem);
            let second_der = first_certificate_der(&second_pem);
            assert_ne!(first_der, second_der);
            let trust = vec![
                std::fs::read(directory_a.join("ca.pem")).unwrap(),
                std::fs::read(directory_b.join("ca.pem")).unwrap(),
            ];
            let options = HostOptions {
                tls: Some(TlsConfig {
                    cert_file: cert.to_string_lossy().into_owned(),
                    key_file: key.to_string_lossy().into_owned(),
                }),
                ..HostOptions::desktop()
            };

            let (_state, address, stop, host) = start_host(options.clone()).await;
            std::fs::copy(&replacement_cert, &cert).unwrap();
            std::fs::copy(&replacement_key, &key).unwrap();
            assert_eq!(tls_peer_certificate(address, &trust).await, first_der);
            stop.send(()).unwrap();
            host.await.unwrap().unwrap();

            let (_state, address, stop, host) = start_host(options).await;
            assert_eq!(tls_peer_certificate(address, &trust).await, second_der);
            stop.send(()).unwrap();
            host.await.unwrap().unwrap();
        }

        #[tokio::test]
        async fn tls_handshake_timeout_closes_stalled_tcp_connection() {
            use axum::serve::Listener as _;
            use tokio::io::AsyncReadExt;

            let (_directory, cert, key) = openssl_fixture("handshake-timeout");
            let config = load_tls_server_config(&TlsConfig {
                cert_file: cert.to_string_lossy().into_owned(),
                key_file: key.to_string_lossy().into_owned(),
            })
            .unwrap();
            let tcp = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let address = tcp.local_addr().unwrap();
            let mut listener = TlsListener::with_handshake_timeout(
                tcp,
                config,
                std::time::Duration::from_millis(25),
            );
            let accepting = tokio::spawn(async move { listener.accept().await });
            let mut stalled = tokio::net::TcpStream::connect(address).await.unwrap();
            let mut byte = [0_u8; 1];
            let read =
                tokio::time::timeout(std::time::Duration::from_secs(2), stalled.read(&mut byte))
                    .await
                    .expect("stalled handshake was not timed out")
                    .unwrap();
            assert_eq!(read, 0);
            accepting.abort();
        }
    }
}
