//! Host-side Connection admission seam from `rpc-host.ts` and `authentication.ts`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use dsh_client_connection_trust::{
    ConnectionTrustRequest, assert_trusted_authority, is_remote_authority,
    is_trusted_api_request_with_protocol,
};
use dsh_host_webserver::units::u007c::{
    WebAdmission, WebAuthPolicy, WebAuthRequest, WebEntryUrl, WebPeer, WebServer,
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
        Self::with_id(uuid::Uuid::new_v4().to_string(), principal, interactions)
    }

    /// A Peer whose identity its login method assigned.
    pub fn with_id(
        id: impl Into<String>,
        principal: Value,
        interactions: crate::units::u139b::ConnectionInteractions,
    ) -> Self {
        Self {
            id: id.into(),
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
            principal_kind: self.principal.get("kind").and_then(|kind| kind.as_str()).map(str::to_owned),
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
    id: u64,
    provider: Arc<dyn HostAuthenticationProvider>,
}

/// Registration withdrawal matching the oracle's effect-owned provider seat.
pub struct HostAuthenticationRegistration {
    registry: Weak<Mutex<Vec<ProviderEntry>>>,
    id: u64,
}

impl HostAuthenticationRegistration {
    /// Identity for [`ConnectionAuthentication::authenticate_except`].
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Drop for HostAuthenticationRegistration {
    fn drop(&mut self) {
        let Some(registry) = self.registry.upgrade() else {
            return;
        };
        let mut entries = registry.lock().expect("connection authentication poisoned");
        if let Some(index) = entries.iter().position(|entry| entry.id == self.id) {
            entries.remove(index);
        }
    }
}

/// Credential verifier registry whose provider order is registration order.
pub struct ConnectionAuthentication {
    providers: Arc<Mutex<Vec<ProviderEntry>>>,
    next_registration: AtomicU64,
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
            next_registration: AtomicU64::new(1),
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
        let id = self.next_registration.fetch_add(1, Ordering::SeqCst);
        self.providers
            .lock()
            .expect("connection authentication poisoned")
            .push(ProviderEntry { id, provider });
        HostAuthenticationRegistration {
            registry: Arc::downgrade(&self.providers),
            id,
        }
    }

    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        self.providers
            .lock()
            .expect("connection authentication poisoned")
            .clear();
    }

    fn contains_provider(&self, id: u64) -> bool {
        self.providers
            .lock()
            .expect("connection authentication poisoned")
            .iter()
            .any(|entry| entry.id == id)
    }

    /// Verify credentials without applying a source policy. The first live
    /// Peer wins; provider failures are logged and produce 503 when no later
    /// provider succeeds.
    pub fn authenticate(&self, request: &ConnectionTrustRequest) -> HostPeerAdmission {
        self.authenticate_except(request, None)
    }

    /// [`Self::authenticate`] without one provider, for that provider's own
    /// process asking what the others decide.
    pub fn authenticate_except(
        &self,
        request: &ConnectionTrustRequest,
        skip: Option<u64>,
    ) -> HostPeerAdmission {
        if self.disposed.load(Ordering::SeqCst) || request.aborted || request.socket_destroyed {
            return HostPeerAdmission::Rejection(401);
        }
        let mut failed = false;
        let entries = self
            .providers
            .lock()
            .expect("connection authentication poisoned")
            .clone();
        for entry in entries {
            if skip == Some(entry.id) || !self.contains_provider(entry.id) {
                continue;
            }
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
                Ok(Some(peer)) if peer.is_live() && self.contains_provider(entry.id) => {
                    return HostPeerAdmission::Peer(peer);
                }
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
            id: self.id,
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
    /// Construct after validating the oracle's trustedHosts config boundary.
    pub fn try_new(trusted_hosts: Vec<String>) -> Result<Arc<Self>, String> {
        for entry in &trusted_hosts {
            assert_trusted_authority(entry)?;
        }
        Ok(Self::new(trusted_hosts))
    }

    /// Construct the service. As in the oracle, validation belongs to the
    /// plugin/config load boundary rather than this transport constructor.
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

    /// The configured authorities, as written.
    pub fn trusted_hosts(&self) -> &[String] {
        &self.trusted_hosts
    }

    /// Whether any validated authority names a non-loopback remote host.
    pub fn allows_remote_authorities(&self) -> bool {
        self.trusted_hosts
            .iter()
            .any(|entry| is_remote_authority(entry))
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

    /// Whether the request passes the Host/Origin checks.
    pub fn is_trusted(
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

/// Select the oracle token-bearing login entry for one base URL. The entry
/// must stay on the same origin and path and carry exactly one non-empty
/// `token` query parameter; malformed URLs are configuration/contribution
/// errors rather than negative matches.
pub fn select_token_entry_url(
    base_url: &str,
    entries: &[WebEntryUrl],
) -> Result<Option<String>, String> {
    let root = reqwest::Url::parse(base_url).map_err(|error| error.to_string())?;
    for entry in entries {
        let url = reqwest::Url::parse(&entry.url).map_err(|error| error.to_string())?;
        let same_origin = url.scheme() == root.scheme()
            && url.host_str() == root.host_str()
            && url.port() == root.port();
        if !same_origin || url.path() != root.path() {
            continue;
        }
        let tokens: Vec<_> = url
            .query_pairs()
            .filter(|(name, _)| name == "token")
            .collect();
        if tokens.len() == 1 && !tokens[0].1.is_empty() {
            return Ok(Some(entry.url.clone()));
        }
    }
    Ok(None)
}

/// Collect `webserver/entry-url` contributions and select the oracle token
/// login URL used by remote-connection's credential access row.
pub fn token_login_url(webserver: &WebServer, base_url: &str) -> Result<Option<String>, String> {
    let entries = webserver.collect_entry_urls(base_url);
    select_token_entry_url(base_url, &entries)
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

#[cfg(test)]
mod tests {
    use super::*;

    struct PeerProvider {
        peer: Arc<HostPeer>,
        calls: Mutex<usize>,
    }

    impl PeerProvider {
        fn new() -> Self {
            Self {
                peer: Arc::new(HostPeer::owner(
                    crate::units::u139b::ConnectionInteractions::Answer,
                )),
                calls: Mutex::new(0),
            }
        }
    }

    impl HostAuthenticationProvider for PeerProvider {
        fn authenticate(
            &self,
            _request: &ConnectionTrustRequest,
        ) -> Result<Option<Arc<HostPeer>>, String> {
            *self.calls.lock().expect("provider calls poisoned") += 1;
            Ok(Some(self.peer.clone()))
        }
    }

    struct SelfWithdrawingProvider {
        peer: Arc<HostPeer>,
        registration: Mutex<Option<HostAuthenticationRegistration>>,
    }

    impl HostAuthenticationProvider for SelfWithdrawingProvider {
        fn authenticate(
            &self,
            _request: &ConnectionTrustRequest,
        ) -> Result<Option<Arc<HostPeer>>, String> {
            let registration = self
                .registration
                .lock()
                .expect("self-withdrawing registration poisoned")
                .take();
            drop(registration);
            Ok(Some(self.peer.clone()))
        }
    }

    #[test]
    fn withdrawn_provider_is_skipped_before_invocation() {
        let authentication = ConnectionAuthentication::new();
        let provider = Arc::new(PeerProvider::new());
        let registration = authentication.register(provider.clone());
        drop(registration);
        assert!(matches!(
            authentication.authenticate(&ConnectionTrustRequest::default()),
            HostPeerAdmission::Rejection(401)
        ));
        assert_eq!(*provider.calls.lock().expect("provider calls poisoned"), 0);
    }

    #[test]
    fn provider_result_is_ignored_when_registration_withdraws_during_verification() {
        let authentication = ConnectionAuthentication::new();
        let provider = Arc::new(SelfWithdrawingProvider {
            peer: Arc::new(HostPeer::owner(
                crate::units::u139b::ConnectionInteractions::Answer,
            )),
            registration: Mutex::new(None),
        });
        let registration = authentication.register(provider.clone());
        *provider
            .registration
            .lock()
            .expect("self-withdrawing registration poisoned") = Some(registration);
        assert!(matches!(
            authentication.authenticate(&ConnectionTrustRequest::default()),
            HostPeerAdmission::Rejection(401)
        ));
    }

    #[test]
    fn host_service_validates_authorities_and_reports_remote_allowance() {
        assert!(HostConnectionService::try_new(vec!["bad host".to_owned()]).is_err());
        let loopback = HostConnectionService::try_new(vec!["127.0.0.1:3080".to_owned()]).unwrap();
        assert!(!loopback.allows_remote_authorities());
        let remote = HostConnectionService::try_new(vec!["harness.internal".to_owned()]).unwrap();
        assert!(remote.allows_remote_authorities());
    }

    #[test]
    fn token_entry_selection_requires_same_origin_path_and_one_non_empty_token() {
        fn entry(url: &str) -> WebEntryUrl {
            WebEntryUrl {
                label: "token".into(),
                url: url.into(),
                open: true,
            }
        }
        let entries = vec![
            entry("http://127.0.0.1:3080/other?token=wrong-path"),
            entry("http://127.0.0.1:3080/?token="),
            entry("http://127.0.0.1:3080/?token=first&token=second"),
            entry("https://127.0.0.1:3080/?token=wrong-scheme"),
            entry("http://127.0.0.1:3080/?token=accepted"),
        ];
        assert_eq!(
            select_token_entry_url("http://127.0.0.1:3080/", &entries).unwrap(),
            Some("http://127.0.0.1:3080/?token=accepted".to_owned())
        );
        assert_eq!(
            select_token_entry_url("http://127.0.0.1:3080/", &entries[..4]).unwrap(),
            None
        );
        assert!(select_token_entry_url("not a url", &entries).is_err());
        assert!(select_token_entry_url("http://127.0.0.1:3080/", &[entry("not a url")]).is_err());
        assert_eq!(
            select_token_entry_url(
                "http://example.com/",
                &[entry("http://example.com:80/?token=accepted")],
            )
            .unwrap(),
            Some("http://example.com:80/?token=accepted".to_owned())
        );
        assert_eq!(
            select_token_entry_url(
                "https://example.com/",
                &[entry("https://example.com:443/?token=accepted")],
            )
            .unwrap(),
            Some("https://example.com:443/?token=accepted".to_owned())
        );
    }
}
