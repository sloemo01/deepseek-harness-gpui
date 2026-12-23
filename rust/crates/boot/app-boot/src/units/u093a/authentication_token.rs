//! Production composition adapter for `packages/host/authentication-token`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dsh_client_connection::{
    ConnectionAuthentication, HostAuthenticationProvider, HostConnectionService, HostPeer,
};
use dsh_cordis::{Context, Plugin};
use dsh_credentials_credentials::units::u007a::{
    CredentialKey, CredentialProvider, parse_credential_key,
};
use dsh_host_authentication_token::units::u010c::{
    ApiPeerHandle, AuthenticatedPeer, AuthenticationTokenError, AuthenticationTokenRuntime,
    CapturedResponse, Config, ConnectionIndexRequest, ConnectionInteractions,
    ConnectionTrustRequest, CredentialProviderFacade, CredentialRecord, IndexRouteAction, PeerId,
    ProcessOwner, RequestHeaders, ResponseHeaderValue,
};
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebEntryUrl, WebResourceRequest, WebResourceRoute,
    WebResponse, WebRouteKind, WebServer, resource,
};
use dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    futures::future::BoxFuture,
    serde_json::{self, Value},
};
use dsh_vendor_loader::units::u101b::NativeFactory;

fn to_token_record(
    record: dsh_credentials_credentials::units::u007a::CredentialRecord,
) -> CredentialRecord {
    match record {
        dsh_credentials_credentials::units::u007a::CredentialRecord::ApiKey { key, env } => {
            CredentialRecord::ApiKey { key, env }
        }
        dsh_credentials_credentials::units::u007a::CredentialRecord::Grant { payload } => {
            CredentialRecord::Grant { payload }
        }
    }
}

fn from_token_record(
    record: CredentialRecord,
) -> dsh_credentials_credentials::units::u007a::CredentialRecord {
    match record {
        CredentialRecord::ApiKey { key, env } => {
            dsh_credentials_credentials::units::u007a::CredentialRecord::ApiKey { key, env }
        }
        CredentialRecord::Grant { payload } => {
            dsh_credentials_credentials::units::u007a::CredentialRecord::Grant { payload }
        }
    }
}

pub struct CredentialAdapter {
    provider: Arc<dyn CredentialProvider>,
}

impl CredentialAdapter {
    pub fn new(provider: Arc<dyn CredentialProvider>) -> Self {
        Self { provider }
    }
}

#[async_trait]
impl CredentialProviderFacade for CredentialAdapter {
    async fn modify_record(
        &self,
        key: &str,
        mutate: &mut (
                 dyn FnMut(
            Option<CredentialRecord>,
        ) -> Result<Option<CredentialRecord>, AuthenticationTokenError>
                     + Send
             ),
    ) -> Result<Option<CredentialRecord>, AuthenticationTokenError> {
        let key: CredentialKey = parse_credential_key(key)
            .map_err(|error| AuthenticationTokenError::new(error.to_string()))?;
        let mutation_error = Arc::new(Mutex::new(None::<String>));
        let captured_error = mutation_error.clone();
        let result = self
            .provider
            .modify_record(&key, &mut move |current| {
                let current = current.map(to_token_record);
                let replacement = match mutate(current) {
                    Ok(replacement) => replacement,
                    Err(error) => {
                        *captured_error
                            .lock()
                            .expect("credential mutation error poisoned") = Some(error.to_string());
                        None
                    }
                };
                let replacement = replacement.map(from_token_record);
                Box::pin(async move { replacement }) as BoxFuture<'_, Option<_>>
            })
            .await
            .map_err(|error| AuthenticationTokenError::new(error.to_string()))?;
        if let Some(error) = mutation_error
            .lock()
            .expect("credential mutation error poisoned")
            .take()
        {
            return Err(AuthenticationTokenError::new(error));
        }
        Ok(result.map(to_token_record))
    }
}

fn token_request_from_web(request: &WebResourceRequest) -> ConnectionTrustRequest {
    let mut headers = RequestHeaders::new();
    for (name, value) in &request.headers {
        if let Some(existing) = headers.get(name).map(str::to_owned) {
            headers.insert(name, format!("{existing}, {value}"));
        } else {
            headers.insert(name, value.clone());
        }
    }
    let target = url::Url::parse(&request.url)
        .ok()
        .map(|url| {
            let mut target = url.path().to_owned();
            if let Some(query) = url.query() {
                target.push('?');
                target.push_str(query);
            }
            target
        })
        .unwrap_or_else(|| request.url.clone());
    ConnectionTrustRequest {
        headers,
        signal_aborted: request
            .signal
            .as_ref()
            .is_some_and(tokio_util::sync::CancellationToken::is_cancelled),
        socket_destroyed: false,
        method: Some(request.method.clone()),
        url: Some(target),
    }
}

fn token_request_from_trust(
    request: &dsh_client_connection_trust::ConnectionTrustRequest,
) -> ConnectionTrustRequest {
    let mut headers = RequestHeaders::new();
    for (name, value) in &request.headers {
        headers.insert(name, value.clone());
    }
    ConnectionTrustRequest {
        headers,
        signal_aborted: request.aborted,
        socket_destroyed: request.socket_destroyed,
        method: request.method.clone(),
        url: request.url.clone(),
    }
}

fn captured_to_web(captured: CapturedResponse) -> WebResponse {
    let mut response = WebResponse::new(
        captured.status.unwrap_or(500),
        captured.body.unwrap_or_default().into_bytes(),
    );
    if let Some(headers) = captured.headers {
        for (name, value) in headers {
            match value {
                ResponseHeaderValue::Single(value) => {
                    response.headers.push((name.clone(), value));
                }
                ResponseHeaderValue::Multiple(values) => {
                    for value in values {
                        response.headers.push((name.clone(), value));
                    }
                }
            }
        }
    }
    response
}

struct TokenProvider {
    runtime: Arc<Mutex<AuthenticationTokenRuntime>>,
    owner_peer: Arc<HostPeer>,
    api_peers: Arc<Mutex<HashMap<String, Arc<HostPeer>>>>,
    secure: bool,
}

impl HostAuthenticationProvider for TokenProvider {
    fn authenticate(
        &self,
        request: &dsh_client_connection_trust::ConnectionTrustRequest,
    ) -> Result<Option<Arc<HostPeer>>, String> {
        let request = token_request_from_trust(request);
        let authenticated = self
            .runtime
            .lock()
            .expect("authentication-token runtime poisoned")
            .authenticate(&request, self.secure);
        Ok(match authenticated {
            None => None,
            Some(AuthenticatedPeer::Owner) => Some(self.owner_peer.clone()),
            Some(AuthenticatedPeer::Api(handle)) => self
                .api_peers
                .lock()
                .expect("authentication-token api peers poisoned")
                .get(handle.id().as_str())
                .cloned(),
        })
    }
}

pub struct AuthenticationTokenPlugin {
    config: Config,
}

pub struct AuthenticationProcessOwnerProvider {
    owner: ProcessOwner,
}

impl AuthenticationProcessOwnerProvider {
    pub fn new() -> Self {
        Self {
            owner: ProcessOwner::new(),
        }
    }
}

impl std::fmt::Debug for AuthenticationProcessOwnerProvider {
    fn fmt(&self, format: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        format
            .debug_struct("AuthenticationProcessOwnerProvider")
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Plugin for AuthenticationProcessOwnerProvider {
    fn name(&self) -> &'static str {
        "authentication-process-owner-provider"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("authentication.processOwner", Arc::new(self.owner.clone()))?;
        Ok(())
    }
}

#[async_trait]
impl Plugin for AuthenticationTokenPlugin {
    fn name(&self) -> &'static str {
        "authentication-token"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let connection = ctx
            .get::<HostConnectionService>("connection")
            .ok_or_else(|| anyhow!("authentication-token: missing required service connection"))?;
        let authentication = ctx
            .get::<ConnectionAuthentication>("connection.authentication")
            .ok_or_else(|| {
                anyhow!("authentication-token: missing required service connection.authentication")
            })?;
        let process_owner = ctx
            .get::<ProcessOwner>("authentication.processOwner")
            .unwrap_or_else(|| Arc::new(ProcessOwner::new()));
        let credentials = ctx
            .get::<HarnessCredentialService>("credentials")
            .ok_or_else(|| anyhow!("authentication-token: missing required service credentials"))?;
        let webserver = ctx.get::<WebServer>("webServer");
        let secure = webserver
            .as_deref()
            .is_some_and(|server| server.protocol() == "https:");
        let adapter = CredentialAdapter::new(credentials.0.clone());
        let runtime =
            AuthenticationTokenRuntime::create(process_owner.as_ref(), &adapter, self.config)
                .await
                .map_err(|error| anyhow!(error.to_string()))?;
        let runtime = Arc::new(Mutex::new(runtime));
        let owner_peer = connection
            .create_peer(dsh_client_connection::units::u139b::ConnectionInteractions::Answer)
            .map_err(dsh_prelude::anyhow::Error::msg)?;
        let api_peers = Arc::new(Mutex::new(HashMap::<String, Arc<HostPeer>>::new()));

        let provider = Arc::new(TokenProvider {
            runtime: runtime.clone(),
            owner_peer: owner_peer.clone(),
            api_peers: api_peers.clone(),
            secure,
        });
        let registration = authentication.register(provider);
        ctx.effect(move || async move {
            drop(registration);
        })?;

        if let Some(webserver) = webserver {
            let connect_runtime = runtime.clone();
            let connect_peers = api_peers.clone();
            let connect_connection = connection.clone();
            let connect = resource(move |request, _peer| {
                let runtime = connect_runtime.clone();
                let api_peers = connect_peers.clone();
                let connection = connect_connection.clone();
                async move {
                    let auth_request: ConnectionIndexRequest = token_request_from_web(&request);
                    let mut captured = CapturedResponse::default();
                    let result = runtime
                        .lock()
                        .expect("authentication-token runtime poisoned")
                        .authorize_connect(
                            &auth_request,
                            &mut captured,
                            secure,
                            false,
                            |interactions| {
                                let host_interactions = match interactions {
                                    ConnectionInteractions::Answer => {
                                        dsh_client_connection::units::u139b::ConnectionInteractions::Answer
                                    }
                                    ConnectionInteractions::None => {
                                        dsh_client_connection::units::u139b::ConnectionInteractions::None
                                    }
                                };
                                let host_peer = connection
                                    .create_peer(host_interactions)
                                    .expect("connection disposed while admitting /connect");
                                let id = PeerId::new(host_peer.id().to_owned());
                                api_peers
                                    .lock()
                                    .expect("authentication-token api peers poisoned")
                                    .insert(id.as_str().to_owned(), host_peer.clone());
                                let removal_peers = api_peers.clone();
                                let removal_id = id.as_str().to_owned();
                                host_peer.on_dispose(move || {
                                    removal_peers
                                        .lock()
                                        .expect("authentication-token api peers poisoned")
                                        .remove(&removal_id);
                                });
                                Arc::new(ApiPeerHandle::new(id, interactions))
                            },
                        );
                    match result {
                        Ok(()) => captured_to_web(captured),
                        Err(error) => WebResponse::new(500, error.to_string().into_bytes()),
                    }
                }
            });
            let guard = webserver
                .register_handler_resource(WebResourceRoute {
                    kind: WebRouteKind::Exact,
                    path: "/connect".to_owned(),
                    resource: connect,
                    auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
                })
                .map_err(|error| anyhow!(error.to_string()))?;
            ctx.effect(move || async move {
                guard.dispose();
            })?;

            let index_runtime = runtime.clone();
            let request_guard = webserver.on_request(Arc::new(move |request| {
                let runtime = index_runtime.clone();
                Box::pin(async move {
                    let auth_request: ConnectionIndexRequest = token_request_from_web(&request);
                    let mut captured = CapturedResponse::default();
                    let action = runtime
                        .lock()
                        .expect("authentication-token runtime poisoned")
                        .route_index_request(&auth_request, &mut captured, secure, false);
                    match action {
                        Ok(IndexRouteAction::Handled) => Some(captured_to_web(captured)),
                        Ok(IndexRouteAction::Halt) => Some(WebResponse::empty(499)),
                        Ok(IndexRouteAction::Delegate) => None,
                        Err(_) => Some(WebResponse::empty(500)),
                    }
                })
            }));
            ctx.effect(move || async move {
                request_guard.dispose();
            })?;

            let entry_runtime = runtime.clone();
            let entry_guard = webserver.on_entry_url(Arc::new(move |base_url, entries| {
                if let Ok(entry) = entry_runtime
                    .lock()
                    .expect("authentication-token runtime poisoned")
                    .entry_url(base_url)
                {
                    entries.push(WebEntryUrl {
                        label: entry.label,
                        url: entry.url,
                        open: entry.open,
                    });
                }
            }));
            ctx.effect(move || async move {
                entry_guard.dispose();
            })?;
        }

        let shutdown_runtime = runtime.clone();
        let shutdown_owner = owner_peer.clone();
        let shutdown_api_peers = api_peers.clone();
        ctx.effect(move || async move {
            shutdown_runtime
                .lock()
                .expect("authentication-token runtime poisoned")
                .guard_mut()
                .begin_shutdown();
            shutdown_owner.dispose();
            let peers: Vec<_> = shutdown_api_peers
                .lock()
                .expect("authentication-token api peers poisoned")
                .values()
                .cloned()
                .collect();
            for peer in peers {
                peer.dispose();
            }
        })?;
        Ok(())
    }
}

pub struct AuthenticationTokenFactory([String; 3]);

impl AuthenticationTokenFactory {
    pub fn new() -> Self {
        Self([
            "connection".into(),
            "connection.authentication".into(),
            "credentials".into(),
        ])
    }
}

impl NativeFactory for AuthenticationTokenFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: Config = serde_json::from_value(config)?;
        Ok(Arc::new(AuthenticationTokenPlugin { config }))
    }
}
