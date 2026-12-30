//! Browser-facing Axum host assembly.
//!
//! This module composes the integrated webserver, frontend-static,
//! authentication-token, and Typert Gateway owners. It does not implement a
//! second protocol: unary requests use the canonical Connection envelope and
//! streams use the Gateway mux at `/api/remote.mux`.

mod account_callback;
pub mod admission;
pub mod assets;
mod bundle_detail_api;
pub mod file_api;
pub mod desktop_browser;
mod image_proxy_api;
mod market_detail_api;
pub mod pairing_api;
mod html_preview;
mod office_live_api;
mod pdf_api;
mod phone_door;
pub mod phones;
#[cfg(unix)]
pub mod claude_code;
#[cfg(unix)]
pub mod subagent_door;
mod open_in_app_api;
mod plugin_index_api;
mod plugin_routes;
pub mod page_globals;
mod pairing_page;
pub mod voice_page;
pub mod present_api;
pub mod remote_events;
pub mod remote_mux;
pub mod security;
pub mod unary_api;
pub mod upload_api;

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::{Json, Router, extract::State, routing::get};
use dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime;
use dsh_api_gateway::units::u001::stream_server::RemoteStreamMuxServerOptions;
use dsh_bundle_web_app::units::u099c::{WebAppConfig, WebServerFacts, validate_web_mount};
use dsh_client_connection_trust::assert_trusted_authority;
use dsh_client_file_upload::units::u167a::{FILE_UPLOAD_PATH, FileUploadIntake};
use dsh_host::{Lifecycle, TlsListener, load_tls_server_config};
use dsh_host_authentication_token::units::u010c::{
    CapturedResponse, Config as AuthenticationConfig, CredentialProviderFacade, ProcessOwner,
    ResponseHeaderValue,
};
use dsh_host_webserver::units::u007c::WebGate;
use dsh_host_webserver::units::u007c::{
    READY_MARKUP, RegistrationGuard, TlsConfig as WebTlsConfig, WebCompression, WebServer,
    WebServerConfig,
};
use serde_json::{Value, json};

use admission::AdmissionController;

pub use assets::{
    APPLE_TOUCH_ICON_FILE, BootConfigInjectionHook, ConsumedManifestIcon, FAVICON_DARK_FILE,
    FAVICON_LIGHT_FILE, WEB_ASSET_MANIFEST_FILE, WebAssetError, WebAssetManifest, WebAssets,
    WebIconPurpose, WebManifestIcon, boot_config_injection, boot_config_injection_hook,
    dynamic_boot_config_injection_hook, host_boot_config, load_web_assets,
    oracle_web_asset_manifest, parse_icon_sizes, parse_web_asset_manifest,
    prepend_boot_config_injection, register_boot_config_injection,
    register_dynamic_boot_config_injection, validate_fixed_favicons, validate_index_asset_links,
};
pub use security::{
    WEB_SHELL_CSP, WEB_SHELL_SECURITY_HEADERS, WebSecurityHeaders, inline_style_boot_error,
    validate_no_unsafe_inline, validate_shell_html,
};

use assets::AssetService;

/// Browser host configuration. Bind addresses remain concrete literals;
/// wildcard exposure is rejected before a socket is opened.
#[derive(Clone, Debug)]
pub struct WebHostConfig {
    pub bind: SocketAddr,
    pub dist_index: Option<String>,
    pub tls: Option<WebTlsConfig>,
    pub trusted_hosts: Vec<String>,
    pub cookie_max_age_days: u64,
    pub websocket: RemoteStreamMuxServerOptions,
    pub app: WebAppConfig,
}

impl Default for WebHostConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 3080)),
            dist_index: None,
            tls: None,
            trusted_hosts: Vec::new(),
            cookie_max_age_days: 30,
            websocket: RemoteStreamMuxServerOptions {
                // Axum 0.8 exposes no permessage-deflate negotiation control.
                // The host therefore explicitly runs without the extension;
                // `validate` rejects attempts to claim otherwise.
                compression: false,
                ..RemoteStreamMuxServerOptions::default()
            },
            app: WebAppConfig::default(),
        }
    }
}

impl WebHostConfig {
    /// Ephemeral loopback configuration for tests and supervised desktop use.
    pub fn ephemeral() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            ..Self::default()
        }
    }

    fn host_text(&self) -> String {
        self.bind.ip().to_string()
    }

    fn webserver_config(&self) -> WebServerConfig {
        WebServerConfig {
            host: self.host_text(),
            port: self.bind.port(),
            tls: self.tls.clone(),
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        }
    }

    fn validate(&self) -> Result<(), WebHostError> {
        dsh_host_webserver::units::u007c::validate_config(&self.webserver_config())?;
        for entry in &self.trusted_hosts {
            assert_trusted_authority(entry).map_err(WebHostError::InvalidTrustedHost)?;
        }
        AuthenticationConfig::resolve(Some(self.cookie_max_age_days))?;
        if self.websocket.compression {
            return Err(WebHostError::UnsupportedCompression);
        }
        let facts = WebServerFacts {
            host: self.host_text(),
            protocol: if self.tls.is_some() {
                "https:"
            } else {
                "http:"
            }
            .to_owned(),
            origin: String::new(),
        };
        validate_web_mount(&self.app, &facts).map_err(WebHostError::InvalidMount)?;
        Ok(())
    }
}

/// Host assembly failures are configuration or lifecycle failures, never
/// silent partially authenticated composition.
#[derive(Debug, thiserror::Error)]
pub enum WebHostError {
    #[error(transparent)]
    Webserver(#[from] dsh_host_webserver::units::u007c::WebServerError),
    #[error("{0}")]
    InvalidTrustedHost(String),
    #[error(transparent)]
    Authentication(#[from] dsh_host_authentication_token::units::u010c::AuthenticationTokenError),
    #[error("{0}")]
    InvalidMount(String),
    #[error("webhost: static fallback registration failed: {0}")]
    StaticRegistration(String),
    #[error(
        "webhost: permessage-deflate is not configurable through Axum 0.8; set websocket.compression to false"
    )]
    UnsupportedCompression,
}

struct BoundLifecycle<'a>(&'a Lifecycle);

impl Drop for BoundLifecycle<'_> {
    fn drop(&mut self) {
        self.0.mark_stopped();
    }
}

/// Shared state behind the Axum router. Optional seats make the composition
/// seam explicit: an isolated shell contains only lifecycle/health, while the
/// browser product adds admission, assets, unary RPC, and the Remote mux.
pub struct WebHostState {
    config: WebHostConfig,
    lifecycle: Lifecycle,
    webserver: Arc<WebServer>,
    admission: Option<Arc<AdmissionController>>,
    gateway: Option<Arc<TypertGatewayRuntime>>,
    file_uploads: Option<Arc<dyn FileUploadIntake>>,
    assets: Option<Arc<AssetService>>,
    pairing: std::sync::OnceLock<Arc<crate::pairing::PairingRequests>>,
    backend: std::sync::OnceLock<Arc<crate::backend::BrowserBackend>>,
    /// The booted profile's `webServer` route table, where plugins register
    /// their HTTP routes; requests naming one of its routes are served there.
    plugin_routes: std::sync::OnceLock<Arc<WebServer>>,
    _static_seat: tokio::sync::Mutex<Option<RegistrationGuard>>,
    _boot_config_seat: Option<RegistrationGuard>,
    _strict_index_seat: Option<RegistrationGuard>,
}

impl WebHostState {
    /// Construct the isolated shell used to prove the router composition seam
    /// before product routes are installed.
    pub fn isolated(config: WebHostConfig) -> Result<Arc<Self>, WebHostError> {
        Self::compose(config, None, None, None).map(|(state, _)| state)
    }

    /// Construct the browser host around its canonical Gateway runtime and
    /// credential provider. The authentication unit owns key generation,
    /// cookie cryptography, token exchange, and cookie retention.
    pub async fn production(
        config: WebHostConfig,
        gateway: Arc<TypertGatewayRuntime>,
        process_owner: &ProcessOwner,
        credentials: &dyn CredentialProviderFacade,
    ) -> Result<Arc<Self>, WebHostError> {
        let admission = AdmissionController::create(&config, process_owner, credentials).await?;
        Self::compose(config, Some(gateway), Some(admission), None).map(|(state, _)| state)
    }

    /// Construct with an existing admission owner; integration tests use this
    /// to inject deterministic clocks and peer fixtures without reimplementing
    /// cryptographic behavior.
    pub fn with_admission(
        config: WebHostConfig,
        gateway: Option<Arc<TypertGatewayRuntime>>,
        admission: Option<Arc<AdmissionController>>,
    ) -> Result<Arc<Self>, WebHostError> {
        Self::compose(config, gateway, admission, None).map(|(state, _)| state)
    }

    /// Construct with the canonical upload intake seat installed. The upload
    /// service owner supplies the implementation; the web host owns only its
    /// authenticated exact transport route.
    pub fn with_admission_and_uploads(
        config: WebHostConfig,
        gateway: Option<Arc<TypertGatewayRuntime>>,
        admission: Option<Arc<AdmissionController>>,
        file_uploads: Option<Arc<dyn FileUploadIntake>>,
    ) -> Result<Arc<Self>, WebHostError> {
        Self::compose(config, gateway, admission, file_uploads).map(|(state, _)| state)
    }

    fn compose(
        config: WebHostConfig,
        gateway: Option<Arc<TypertGatewayRuntime>>,
        admission: Option<Arc<AdmissionController>>,
        file_uploads: Option<Arc<dyn FileUploadIntake>>,
    ) -> Result<(Arc<Self>, Option<Arc<AssetService>>), WebHostError> {
        config.validate()?;
        let webserver = WebServer::new(config.webserver_config())?;
        let mut static_seat = None;
        let mut assets = None;
        let mut boot_config_seat = None;
        let mut strict_index_seat = None;
        if let Some(dist_index) = config.dist_index.clone() {
            boot_config_seat = Some(assets::register_dynamic_boot_config_injection(&webserver));
            // The lower webserver compatibility renderer always appends the
            // oracle's inline readiness settlement. This host's product CSP is
            // strict and the Rust/WASM entry is directly module-loaded, so the
            // browser host strips that executable compatibility tail after row
            // rendering while preserving the non-executable boot JSON element.
            strict_index_seat =
                Some(webserver.tap_index(Arc::new(|html| html.replace(READY_MARKUP, ""))));
            let installed = AssetService::install(webserver.clone(), dist_index)
                .map_err(WebHostError::StaticRegistration)?;
            assets = Some(installed.service);
            static_seat = Some(installed.seat);
        }
        let state = Arc::new(Self {
            config,
            lifecycle: Lifecycle::default(),
            webserver,
            admission,
            gateway,
            file_uploads,
            assets: assets.clone(),
            pairing: std::sync::OnceLock::new(),
            backend: std::sync::OnceLock::new(),
            plugin_routes: std::sync::OnceLock::new(),
            _static_seat: tokio::sync::Mutex::new(static_seat),
            _boot_config_seat: boot_config_seat,
            _strict_index_seat: strict_index_seat,
        });
        Ok((state, assets))
    }

    pub fn config(&self) -> &WebHostConfig {
        &self.config
    }

    pub fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    pub fn is_ready(&self) -> bool {
        self.lifecycle.is_ready()
    }

    pub(crate) fn webserver(&self) -> &Arc<WebServer> {
        &self.webserver
    }

    pub(crate) fn admission(&self) -> Option<&Arc<AdmissionController>> {
        self.admission.as_ref()
    }

    pub(crate) fn gateway(&self) -> Option<&Arc<TypertGatewayRuntime>> {
        self.gateway.as_ref()
    }

    pub(crate) fn file_uploads(&self) -> Option<&Arc<dyn FileUploadIntake>> {
        self.file_uploads.as_ref()
    }

    /// Install the pairing pool the anonymous `/pairing/*` routes serve.
    pub fn install_pairing(&self, pairing: Arc<crate::pairing::PairingRequests>) {
        let _ = self.pairing.set(pairing);
    }

    /// Install the backend that resolves presented-file coordinates.
    pub fn install_backend(&self, backend: Arc<crate::backend::BrowserBackend>) {
        let _ = self.backend.set(backend);
    }

    /// Install the booted profile's plugin route table.
    pub fn install_plugin_routes(&self, server: Arc<WebServer>) {
        let _ = self.plugin_routes.set(server);
    }

    /// The plugin route table when `pathname` names one of its exact or prefix
    /// routes.
    pub(crate) fn plugin_route_owner(&self, pathname: &str) -> Option<&Arc<WebServer>> {
        self.plugin_routes
            .get()
            .filter(|server| server.has_named_route(pathname))
    }

    /// The plugin route table while a plugin listens to every web request.
    pub(crate) fn plugin_request_listener(&self) -> Option<&Arc<WebServer>> {
        self.plugin_routes
            .get()
            .filter(|server| server.has_request_hooks())
    }

    /// The plugin route table while a plugin listens at `gate`.
    pub(crate) fn plugin_gate(&self, gate: WebGate) -> Option<&Arc<WebServer>> {
        self.plugin_routes.get().filter(|server| server.has_gate(gate))
    }

    /// The plugin route table when `pathname` names one of its upgrade routes.
    pub(crate) fn plugin_upgrade_owner(&self, pathname: &str) -> Option<&Arc<WebServer>> {
        self.plugin_routes
            .get()
            .filter(|server| server.upgrade_route(pathname).is_some())
    }

    pub(crate) fn backend(&self) -> Option<&Arc<crate::backend::BrowserBackend>> {
        self.backend.get()
    }

    pub(crate) fn pairing(&self) -> Option<&Arc<crate::pairing::PairingRequests>> {
        self.pairing.get()
    }

    pub(crate) fn assets(&self) -> Option<&Arc<AssetService>> {
        self.assets.as_ref()
    }
}

/// Install process tracing once for the web host. Repeated calls are ignored
/// because embedding applications may already own the global subscriber.
pub fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("dsh_app_web=info,dsh_host=info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

/// Compose the Axum router. `/health` is the only unconditional route; every
/// product route appears only when its owning seat is present.
pub fn router(state: Arc<WebHostState>) -> Router {
    let mut router = Router::new().route("/health", get(health));
    if state.gateway().is_some() {
        router = router.route("/oauth/callback", axum::routing::any(account_callback::handle));
    }
    if state.admission().is_some() {
        router = router
            .route("/connect", get(admission::handle_connect))
            .route(
                "/pairing/client.js",
                axum::routing::any(pairing_page::script),
            )
            .route(
                "/pairing/{operation}",
                axum::routing::any(pairing_api::handle),
            );
    }
    if state.admission().is_some() && state.file_uploads().is_some() {
        router = router.route(FILE_UPLOAD_PATH, axum::routing::any(upload_api::handle));
    }
    if state.admission().is_some() && state.gateway().is_some() {
        router = router
            .route("/api/remote.mux", get(remote_mux::handle))
            .route("/api/plugin-manager/detail-file", get(bundle_detail_api::handle))
            .route(plugin_index_api::PATH, get(plugin_index_api::handle))
            .route(
                dsh_boot_plugin_market::units::u099b::service::DETAIL_FILE_PATH,
                get(market_detail_api::handle),
            )
            .route("/api/markdown-image", get(image_proxy_api::handle))
            .route(file_api::PATH, axum::routing::any(file_api::handle))
            .route("/api/account/avatar", get(account_callback::avatar))
            .route("/api/present.host", axum::routing::any(present_api::host))
            .route(open_in_app_api::APPS_PATH, axum::routing::any(open_in_app_api::apps))
            .route(open_in_app_api::OPEN_PATH, axum::routing::any(open_in_app_api::open))
            .route("/api/present.open", axum::routing::any(present_api::open))
            .route("/api/changes.summary", axum::routing::any(present_api::changes_summary))
            .route("/api/changes.diff", axum::routing::any(present_api::changes_diff))
            .route("/api/changes.open", axum::routing::any(present_api::changes_open))
            .route("/api/workspace-file.pdf", axum::routing::any(pdf_api::handle))
            .route(office_live_api::PATH, axum::routing::any(office_live_api::handle))
            .route("/api/{*endpoint}", axum::routing::any(unary_api::handle));
    }
    if state.assets().is_some() && state.admission().is_some() {
        for path in [html_preview::INTERACTIVE_PATH, html_preview::STATIC_PATH] {
            router = router.route(path, axum::routing::any(html_preview::handle));
        }
        for path in [voice_page::PATH, voice_page::SCRIPT_PATH] {
            router = router.route(path, axum::routing::any(voice_page::handle));
        }
        router = router.fallback(assets::handle);
    }
    router
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            security::apply,
        ))
        .with_state(state)
}

async fn health(State(state): State<Arc<WebHostState>>) -> Json<Value> {
    Json(json!({ "ok": true, "booted": state.is_ready() }))
}

/// Serve until process shutdown. Readiness is published only after binding;
/// shutdown first stops admission of new work, then drains Axum connections.
pub async fn serve(state: Arc<WebHostState>) -> io::Result<()> {
    serve_until(state, std::future::pending()).await
}

pub async fn serve_until(
    state: Arc<WebHostState>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let bind = state.config.bind;
    if bind.ip().is_unspecified() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "wildcard bind address is not supported",
        ));
    }
    if state.lifecycle.phase() != dsh_host::Phase::Starting {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "web host has already been started",
        ));
    }
    let tls_config = match state.config.tls.as_ref().map(|tls| {
        load_tls_server_config(&dsh_host::TlsConfig {
            cert_file: tls.cert_file.clone(),
            key_file: tls.key_file.clone(),
        })
    }) {
        Some(Ok(config)) => Some(config),
        Some(Err(error)) => {
            state.lifecycle.mark_stopped();
            return Err(error);
        }
        None => None,
    };
    let mut shutdown = Box::pin(shutdown);
    let listener = tokio::select! {
        biased;
        _ = &mut shutdown => {
            state.lifecycle.mark_stopped();
            return Ok(());
        }
        listener = tokio::net::TcpListener::bind(bind) => match listener {
            Ok(listener) => listener,
            Err(error) => {
                state.lifecycle.mark_stopped();
                return Err(error);
            }
        },
    };
    let address = listener.local_addr()?;
    state.webserver.set_listened_port(address.port());
    if !state.lifecycle.mark_ready(address) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "web host has already been started",
        ));
    }
    let _bound = BoundLifecycle(&state.lifecycle);
    tracing::info!(bind = %address, "dsh web host ready");
    let stopping = state.clone();
    let stopping_admission = state.admission().cloned();
    let shutdown = async move {
        shutdown.await;
        stopping.lifecycle.mark_stopping();
        if let Some(admission) = stopping_admission {
            admission.shutdown().await;
        }
    };
    let app = router(state.clone());
    let result = if let Some(tls_config) = tls_config {
        axum::serve(TlsListener::new(listener, tls_config), app)
            .with_graceful_shutdown(shutdown)
            .await
    } else {
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(shutdown)
            .await
    };
    if let Some(admission) = state.admission() {
        admission.shutdown().await;
    }
    result
}

pub(crate) fn captured_response(response: CapturedResponse) -> axum::response::Response {
    use axum::http::{HeaderName, HeaderValue, StatusCode};
    let status = StatusCode::from_u16(response.status.unwrap_or(500))
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut builder = axum::response::Response::builder().status(status);
    if let Some(headers) = response.headers {
        for (name, value) in headers {
            let Ok(name) = HeaderName::try_from(name.as_str()) else {
                continue;
            };
            let values = match value {
                ResponseHeaderValue::Single(value) => vec![value],
                ResponseHeaderValue::Multiple(values) => values,
            };
            for value in values {
                if let Ok(value) = HeaderValue::from_str(&value) {
                    builder = builder.header(&name, value);
                }
            }
        }
    }
    builder
        .body(response.body.unwrap_or_default().into())
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

use axum::response::IntoResponse;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use tower::Service;

    #[tokio::test]
    async fn isolated_router_exposes_only_health() {
        let state = WebHostState::isolated(WebHostConfig::ephemeral()).unwrap();
        let mut router = router(state);
        let health_response = router
            .call(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health_response.status(), StatusCode::OK);
        let body = to_bytes(health_response.into_body(), 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["ok"], true);

        for path in ["/", "/connect", "/api/remote.mux", "/api/session/get"] {
            let response = router
                .call(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    #[tokio::test]
    async fn startup_publishes_ephemeral_bind_and_shutdown_stops() {
        let state = WebHostState::isolated(WebHostConfig::ephemeral()).unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let server_state = state.clone();
        let server = tokio::spawn(serve_until(server_state, async move {
            let _ = shutdown_rx.await;
        }));
        let address = state.lifecycle().ready().await.unwrap();
        assert_eq!(address.ip().to_string(), "127.0.0.1");
        assert_ne!(address.port(), 0);
        let _ = shutdown_tx.send(());
        server.await.unwrap().unwrap();
        assert_eq!(state.lifecycle().phase(), dsh_host::Phase::Stopped);
    }

    #[tokio::test]
    async fn tls_material_failure_is_fatal_before_web_readiness() {
        let mut config = WebHostConfig::ephemeral();
        config.tls = Some(WebTlsConfig {
            cert_file: "/definitely/missing/dsh-web-cert.pem".to_owned(),
            key_file: "/definitely/missing/dsh-web-key.pem".to_owned(),
        });
        let state = WebHostState::isolated(config).unwrap();
        let error = serve_until(state.clone(), async {}).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(
            error.to_string().starts_with(
                "webserver: cannot read tls.certFile /definitely/missing/dsh-web-cert.pem: "
            ),
            "{}",
            error
        );
        assert_eq!(state.lifecycle().ready().await, Err(dsh_host::NeverReady));
    }

    #[test]
    fn wildcard_bind_is_rejected_before_composition() {
        let mut config = WebHostConfig::ephemeral();
        config.bind = SocketAddr::from(([0, 0, 0, 0], 0));
        assert!(WebHostState::isolated(config).is_err());
    }
}
