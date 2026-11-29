//! Host-side Connection admission seam from `rpc-host.ts` and `authentication.ts`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use dsh_client_connection_trust::{ConnectionTrustRequest, is_trusted_api_request_with_protocol};
use dsh_host_webserver::units::u007c::{
    WebAdmission, WebAuthPolicy, WebAuthRequest, WebPeer, WebServer,
};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// One party admitted to this Host. The principal remains opaque JSON because
/// Typert protocol owners merge their own principal kinds into that union.
pub struct HostPeer {
    id: String,
    principal: Value,
    interactions: crate::units::u139b::ConnectionInteractions,
    signal: CancellationToken,
    dispose_callbacks: Mutex<DisposeCallbacks>,
}

struct DisposeCallbacks {
    callbacks: Vec<Box<dyn FnOnce() + Send>>,
    drained: bool,
}

impl std::fmt::Debug for HostPeer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostPeer")
            .field("id", &self.id)
            .field("principal", &self.principal)
            .field("interactions", &self.interactions)
            .field("live", &self.is_live())
            .finish_non_exhaustive()
    }
}

impl HostPeer {
    pub fn new(
        principal: Value,
        interactions: crate::units::u139b::ConnectionInteractions,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            principal,
            interactions,
            signal: CancellationToken::new(),
            dispose_callbacks: Mutex::new(DisposeCallbacks {
                callbacks: Vec::new(),
                drained: false,
            }),
        }
    }

    pub fn owner(interactions: crate::units::u139b::ConnectionInteractions) -> Self {
        Self::new(serde_json::json!({ "kind": "owner" }), interactions)
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn principal(&self) -> &Value {
        &self.principal
    }

    pub fn interactions(&self) -> crate::units::u139b::ConnectionInteractions {
        self.interactions
    }

    pub fn is_live(&self) -> bool {
        !self.signal.is_cancelled()
    }

    /// Register one disposal callback. Callbacks are one-shot and run in
    /// registration order after cancellation is visible.
    pub fn on_dispose(&self, callback: impl FnOnce() + Send + 'static) {
        let mut state = self
            .dispose_callbacks
            .lock()
            .expect("host peer callbacks poisoned");
        if state.drained {
            drop(state);
            callback();
        } else {
            state.callbacks.push(Box::new(callback));
        }
    }

    pub fn dispose(&self) {
        let callbacks = {
            let mut state = self
                .dispose_callbacks
                .lock()
                .expect("host peer callbacks poisoned");
            if state.drained {
                return;
            }
            state.drained = true;
            self.signal.cancel();
            std::mem::take(&mut state.callbacks)
        };
        for callback in callbacks {
            callback();
        }
    }

    pub fn web_peer(&self) -> WebPeer {
        WebPeer {
            id: self.id.clone(),
            signal: self.signal.clone(),
            principal: Some(self.principal.clone()),
            interactions: Some(
                match self.interactions {
                    crate::units::u139b::ConnectionInteractions::Answer => "answer",
                    crate::units::u139b::ConnectionInteractions::None => "none",
                }
                .to_owned(),
            ),
        }
    }
}

/// Credential verification result; rejection statuses are exactly the oracle's
/// 401 for no accepted live credential and 503 for verification failure.
#[derive(Debug, Clone)]
pub enum HostPeerAdmission {
    Peer(Arc<HostPeer>),
    Rejection(u16),
}

/// Ordered credential verifier. A provider returns `None` when it does not
/// accept the request; an error is a verification failure, not a negative match.
pub trait HostAuthenticationProvider: Send + Sync {
    fn authenticate(
        &self,
        request: &ConnectionTrustRequest,
    ) -> Result<Option<Arc<HostPeer>>, String>;
}

struct ProviderEntry {
    provider: Arc<dyn HostAuthenticationProvider>,
}

/// Registration withdrawal matching the oracle's effect-owned provider seat.
pub struct HostAuthenticationRegistration {
    registry: Weak<Mutex<Vec<ProviderEntry>>>,
    provider: Weak<dyn HostAuthenticationProvider>,
}

impl Drop for HostAuthenticationRegistration {
    fn drop(&mut self) {
        let Some(registry) = self.registry.upgrade() else {
            return;
        };
        let mut entries = registry.lock().expect("connection authentication poisoned");
        let withdrawn = self.provider.upgrade();
        if let Some(index) = entries.iter().position(|entry| {
            withdrawn
                .as_ref()
                .is_some_and(|provider| Arc::ptr_eq(&entry.provider, provider))
        }) {
            entries.remove(index);
        }
    }
}

/// Credential verifier registry whose provider order is registration order.
pub struct ConnectionAuthentication {
    providers: Arc<Mutex<Vec<ProviderEntry>>>,
    disposed: AtomicBool,
}

impl Default for ConnectionAuthentication {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionAuthentication {
    pub fn new() -> Self {
        Self {
            providers: Arc::new(Mutex::new(Vec::new())),
            disposed: AtomicBool::new(false),
        }
    }

    pub fn register(
        &self,
        provider: Arc<dyn HostAuthenticationProvider>,
    ) -> HostAuthenticationRegistration {
        if self.disposed.load(Ordering::SeqCst) {
            panic!("connection: authentication registry is disposed");
        }
        let weak_provider = Arc::downgrade(&provider);
        self.providers
            .lock()
            .expect("connection authentication poisoned")
            .push(ProviderEntry { provider });
        HostAuthenticationRegistration {
            registry: Arc::downgrade(&self.providers),
            provider: weak_provider,
        }
    }

    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        self.providers
            .lock()
            .expect("connection authentication poisoned")
            .clear();
    }

    /// Verify credentials without applying a source policy. The first live
    /// Peer wins; provider failures are logged and produce 503 when no later
    /// provider succeeds.
    pub fn authenticate(&self, request: &ConnectionTrustRequest) -> HostPeerAdmission {
        if self.disposed.load(Ordering::SeqCst) || request.aborted || request.socket_destroyed {
            return HostPeerAdmission::Rejection(401);
        }
        let mut failed = false;
        for entry in self
            .providers
            .lock()
            .expect("connection authentication poisoned")
            .clone()
        {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                entry.provider.authenticate(request)
            }));
            let result = match result {
                Ok(result) => result,
                Err(_) => Err("provider panicked".to_owned()),
            };
            if self.disposed.load(Ordering::SeqCst) || request.aborted || request.socket_destroyed {
                return HostPeerAdmission::Rejection(401);
            }
            match result {
                Ok(Some(peer)) if peer.is_live() => return HostPeerAdmission::Peer(peer),
                Ok(Some(_)) | Ok(None) => {}
                Err(error) => {
                    tracing::warn!("Connection authentication provider failed: {error}");
                    failed = true;
                }
            }
        }
        HostPeerAdmission::Rejection(if failed { 503 } else { 401 })
    }
}

// ProviderEntry is not Clone because trait objects are not; cloning the Arc is
// all the iteration needs, so implement it manually.
impl Clone for ProviderEntry {
    fn clone(&self) -> Self {
        Self {
            provider: self.provider.clone(),
        }
    }
}

/// Host Connection transport owner. RPC registration lanes mount channels on
/// this same object; this type owns the oracle's central source checks and
/// credential decisions either way.
pub struct HostConnectionService {
    authentication: Arc<ConnectionAuthentication>,
    browser_peer: Arc<HostPeer>,
    trusted_hosts: Vec<String>,
    disposed: AtomicBool,
}

impl HostConnectionService {
    pub fn new(trusted_hosts: Vec<String>) -> Arc<Self> {
        Arc::new(Self {
            authentication: Arc::new(ConnectionAuthentication::new()),
            browser_peer: Arc::new(HostPeer::owner(
                crate::units::u139b::ConnectionInteractions::Answer,
            )),
            trusted_hosts,
            disposed: AtomicBool::new(false),
        })
    }

    pub fn authentication(&self) -> Arc<ConnectionAuthentication> {
        self.authentication.clone()
    }

    pub fn browser_peer(&self) -> Arc<HostPeer> {
        self.browser_peer.clone()
    }

    pub fn create_peer(
        &self,
        interactions: crate::units::u139b::ConnectionInteractions,
    ) -> Result<Arc<HostPeer>, String> {
        if self.disposed.load(Ordering::SeqCst) {
            return Err("connection: cannot create a Peer after disposal".to_owned());
        }
        Ok(Arc::new(HostPeer::owner(interactions)))
    }

    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        self.browser_peer.dispose();
        self.authentication.dispose();
    }

    fn is_trusted(
        &self,
        request: &ConnectionTrustRequest,
        bind_host: Option<&str>,
        protocol: &str,
    ) -> bool {
        is_trusted_api_request_with_protocol(request, &self.trusted_hosts, bind_host, protocol)
    }

    /// Apply the carrier source policy and accept the first successful provider.
    pub fn admit(
        &self,
        request: &ConnectionTrustRequest,
        bind_host: Option<&str>,
        protocol: &str,
    ) -> HostPeerAdmission {
        if !self.is_trusted(request, bind_host, protocol) {
            return HostPeerAdmission::Rejection(403);
        }
        if self.disposed.load(Ordering::SeqCst) {
            return HostPeerAdmission::Rejection(401);
        }
        self.authentication.authenticate(request)
    }

    /// Compose the oracle `webserver/authorize` bail listener on one native
    /// WebServer. Anonymous admission still passes the active source checks;
    /// required admission must produce a live Peer.
    pub fn install_webserver_admission(
        self: &Arc<Self>,
        webserver: &Arc<WebServer>,
    ) -> dsh_host_webserver::units::u007c::RegistrationGuard {
        let connection = self.clone();
        let server = webserver.clone();
        webserver.on_authorize(Arc::new(move |request, policy| {
            let facts = trust_request_from_web(request);
            if !connection.is_trusted(&facts, Some(server.host()), server.protocol()) {
                return Some(WebAdmission::deny(403));
            }
            if policy == WebAuthPolicy::Anonymous {
                return Some(WebAdmission::allow(None));
            }
            match connection.admit(&facts, Some(server.host()), server.protocol()) {
                HostPeerAdmission::Peer(peer) => Some(WebAdmission::allow(Some(peer.web_peer()))),
                HostPeerAdmission::Rejection(status) => Some(WebAdmission::deny(status)),
            }
        }))
    }
}

/// Convert the webserver's wire facade into the trust fence's normalized
/// lowercase lookup table, joining repeated headers exactly like Fetch Headers.
pub fn trust_request_from_web(request: &WebAuthRequest) -> ConnectionTrustRequest {
    let mut headers = HashMap::new();
    for (name, value) in &request.headers {
        let name = name.to_ascii_lowercase();
        headers
            .entry(name)
            .and_modify(|existing: &mut String| {
                existing.push_str(", ");
                existing.push_str(value);
            })
            .or_insert_with(|| value.clone());
    }
    ConnectionTrustRequest {
        headers,
        method: request.method.clone(),
        url: Some(request.url.clone()),
        aborted: request
            .signal
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled),
        socket_destroyed: request.socket_destroyed,
    }
}
