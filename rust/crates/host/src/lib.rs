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
pub mod shutdown;
pub mod supervisor;

#[cfg(feature = "server")]
pub mod fence;
#[cfg(feature = "server")]
pub mod rpc;
#[cfg(feature = "server")]
pub mod tls;

pub use lifecycle::{Generation, Lifecycle, NeverReady, Phase};

#[cfg(feature = "server")]
pub use server::*;

#[cfg(feature = "server")]
mod server {
    use crate::{lifecycle::Lifecycle, rpc};
    use axum::{Json, Router, extract::State, routing::get};
    use dsh_prelude::serde_json::{Value, json};
    use std::{future::Future, io, net::SocketAddr, sync::Arc};

    #[derive(Debug, Clone)]
    pub struct HostOptions {
        pub bind: SocketAddr,
        /// PEM certificate chain and unencrypted private key supplied together.
        /// Oracle: `tls` in `packages/host/webserver/src/index.ts`.
        pub tls: Option<crate::tls::TlsFiles>,
    }

    impl Default for HostOptions {
        fn default() -> Self {
            // packages/bundle/web-app/cordis.patch.yml
            Self {
                bind: SocketAddr::from(([127, 0, 0, 1], 3080)),
                tls: None,
            }
        }
    }

    impl HostOptions {
        /// Owned ephemeral loopback listener used by the desktop Host child.
        /// See `apps/desktop-host/src/index.ts`.
        pub fn desktop() -> Self {
            Self {
                bind: SocketAddr::from(([127, 0, 0, 1], 0)),
                tls: None,
            }
        }
    }

    struct BoundHost<'a>(&'a Lifecycle);

    impl Drop for BoundHost<'_> {
        fn drop(&mut self) {
            self.0.mark_stopped();
        }
    }

    pub struct HostState {
        pub(crate) remote: rpc::RpcRouter,
        pub(crate) lifecycle: Lifecycle,
        pub(crate) fence: crate::fence::TrustFence,
    }

    impl HostState {
        pub fn new(remote: rpc::RpcRouter) -> Self {
            Self {
                remote,
                lifecycle: Lifecycle::default(),
                fence: crate::fence::TrustFence::default(),
            }
        }

        /// Deployment source policy the `/api` fence enforces before credential
        /// admission. Oracle: `isTrustedApiRequest` inputs in rpc-host.ts.
        pub fn with_fence(mut self, fence: crate::fence::TrustFence) -> Self {
            self.fence = fence;
            self
        }

        pub fn fence(&self) -> &crate::fence::TrustFence {
            &self.fence
        }

        pub fn lifecycle(&self) -> &Lifecycle {
            &self.lifecycle
        }

        pub fn is_ready(&self) -> bool {
            self.lifecycle.is_ready()
        }

        /// The RPC admission policy, so a launcher can verify its own credential
        /// is accepted before announcing readiness.
        pub fn admission(&self) -> Option<&Arc<dyn rpc::Admission>> {
            self.remote.admission()
        }
    }

    impl Default for HostState {
        fn default() -> Self {
            Self::new(rpc::RpcRouter::default())
        }
    }

    pub fn router(state: Arc<HostState>) -> Router {
        Router::new()
            .route("/health", get(health))
            .route("/api/remote.mux", get(rpc::handle_remote_mux))
            .route("/api/{*endpoint}", axum::routing::any(rpc::handle))
            .with_state(state)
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
        // TLS material is read once, before the listener binds: an unreadable
        // or empty file, invalid PEM, or a mismatched key rejects startup
        // rather than falling back to plain HTTP.
        // packages/host/webserver/src/index.ts `[Service.init]`.
        let acceptor = match options
            .tls
            .as_ref()
            .map(crate::tls::tls_acceptor)
            .transpose()
        {
            Ok(acceptor) => acceptor,
            Err(error) => {
                state.lifecycle.mark_stopped();
                return Err(error);
            }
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
        tracing::info!(bind = %address, "dsh host ready");
        let stopping = state.clone();
        let app = router(state.clone());
        match acceptor {
            None => {
                axum::serve(listener, app)
                    .with_graceful_shutdown(async move {
                        shutdown.await;
                        stopping.lifecycle.mark_stopping();
                    })
                    .await
            }
            Some(acceptor) => {
                crate::tls::serve_tls(listener, acceptor, app, async move {
                    shutdown.await;
                    stopping.lifecycle.mark_stopping();
                })
                .await
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::Phase;
        use tokio::sync::oneshot;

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
        async fn api_fence_denies_untrusted_authorities_before_admission() {
            use axum::body::{Body, to_bytes};
            use axum::http::{Request, StatusCode, header};
            use tower::Service;

            let fence = crate::fence::TrustFence::for_listener(
                "127.0.0.1",
                false,
                vec!["app.example".to_owned()],
            );
            let state = Arc::new(HostState::default().with_fence(fence));
            let post = |host: &str| {
                Request::builder()
                    .method("POST")
                    .uri("/api/fixture/echo")
                    .header(header::HOST, host)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        dsh_prelude::serde_json::json!({
                            "type":"client-request","rpcId":"r","method":"fixture/echo","payload":null
                        })
                        .to_string(),
                    ))
                    .unwrap()
            };
            // An untrusted authority is 403 with no-store before any credential
            // check — the oracle's exact fence ordering.
            let mut app = router(state.clone());
            let denied = app.call(post("evil.example")).await.unwrap();
            assert_eq!(denied.status(), StatusCode::FORBIDDEN);
            assert_eq!(
                denied.headers().get(header::CACHE_CONTROL).unwrap(),
                "no-store"
            );
            let body = to_bytes(denied.into_body(), 1024).await.unwrap();
            assert_eq!(&body[..], b"forbidden");

            // Loopback, the bind literal, and trusted authorities pass the fence;
            // with no credential admission installed they reach the 401 owner.
            for authority in [
                "127.0.0.1:3080",
                "localhost",
                "app.example",
                "app.example:8443",
            ] {
                let mut app = router(state.clone());
                let response = app.call(post(authority)).await.unwrap();
                assert_eq!(
                    response.status(),
                    StatusCode::UNAUTHORIZED,
                    "{authority} must pass the fence and reach admission"
                );
            }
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
    }
}
