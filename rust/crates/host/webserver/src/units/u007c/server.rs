//! Native web-server routing, admission, resource, and index-rendering service.
//!
//! Rust migration of `packages/host/webserver/src/index.ts`, behind narrow
//! documented facades for Peers, event hooks, HTTP resources, and upgrades.
//! The route/match/admission/read semantics are the externally stable contract;
//! socket ownership is supplied by the host integration layer through the same
//! resource and upgrade traits.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use dsh_prelude::serde::{Deserialize, Serialize};
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;

use super::injections::{IndexInjection, render_index_injections};

/// Boxed future used by route resources and upgrade handlers.
pub type BoxedWebFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// Narrow Peer facade consumed by this package. The protocol owner supplies
/// the identity and cancellation state; webserver only inspects liveness and
/// passes the value through to routes and injection collectors.
#[derive(Debug, Clone)]
pub struct WebPeer {
    /// Stable remote Peer identity.
    pub id: String,
    /// Live/dead state of the remote peer.
    pub signal: CancellationToken,
}

/// A route permits anonymous access, requires a live Peer, or refuses all access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebAuthPolicy {
    Anonymous,
    Required,
    Deny,
}

/// Socket cancellation/liveness inputs shared by socket-backed and synthetic requests.
#[derive(Debug, Clone)]
pub struct WebAuthRequest {
    /// Lower-case header names are canonical, but lookup is case-insensitive.
    pub headers: Vec<(String, String)>,
    pub method: Option<String>,
    /// Request target resolved against the placeholder origin, as in the oracle.
    pub url: String,
    pub transport: WebTransport,
    pub signal: Option<CancellationToken>,
    pub socket_destroyed: bool,
}

impl WebAuthRequest {
    /// Read one header case-insensitively; repeated values are joined with commas.
    pub fn header(&self, name: &str) -> Option<String> {
        let mut values = self
            .headers
            .iter()
            .filter(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str());
        let first = values.next()?;
        Some(values.fold(first.to_owned(), |mut joined, value| {
            joined.push_str(", ");
            joined.push_str(value);
            joined
        }))
    }
}

/// HTTP or upgrade transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebTransport {
    Http,
    Upgrade,
}

/// First authorization decision; authenticated access requires a live Peer.
#[derive(Debug, Clone)]
pub enum WebAdmission {
    Allow { peer: Option<WebPeer> },
    Deny { status: u16 },
}

impl WebAdmission {
    pub fn allow(peer: Option<WebPeer>) -> Self {
        Self::Allow { peer }
    }
    pub fn deny(status: u16) -> Self {
        debug_assert!(matches!(status, 401 | 403 | 503));
        Self::Deny { status }
    }
}

/// Fixed route policy or a synchronous policy selector.
#[derive(Clone)]
pub enum WebAuthenticationRule {
    Fixed(WebAuthPolicy),
    Selector(Arc<dyn Fn(&WebAuthRequest) -> WebAuthPolicy + Send + Sync + 'static>),
}

impl fmt::Debug for WebAuthenticationRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(policy) => f.debug_tuple("Fixed").field(policy).finish(),
            Self::Selector(_) => f.write_str("Selector(..)"),
        }
    }
}

impl Default for WebAuthenticationRule {
    fn default() -> Self {
        Self::Fixed(WebAuthPolicy::Required)
    }
}

impl From<WebAuthPolicy> for WebAuthenticationRule {
    fn from(policy: WebAuthPolicy) -> Self {
        Self::Fixed(policy)
    }
}

/// Route match kind: exact matches verbatim; prefix matches the path and every child.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebRouteKind {
    Exact,
    Prefix,
}

/// One HTTP response produced by a resource. Bodies are bytes in the core
/// contract; host adapters can stream large bodies without changing routing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebResponse {
    pub status: u16,
    pub status_text: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl WebResponse {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            status_text: None,
            headers: Vec::new(),
            body: body.into(),
        }
    }
    pub fn empty(status: u16) -> Self {
        Self::new(status, Vec::new())
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// Fetch-like resource request passed to a resource.
#[derive(Debug, Clone)]
pub struct WebResourceRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub signal: Option<CancellationToken>,
    /// Socket peer/authority facts as observed by the HTTP owner. Handler-style
    /// plugin routes receive these through the node:http facade; resource-style
    /// Fetch routes do not depend on them. They are optional because in-process
    /// readers and tests have no socket.
    pub remote_addr: Option<String>,
    pub local_addr: Option<String>,
}

/// Answers one GET or HEAD request with a response and its admitted Peer.
pub type WebResource =
    Arc<dyn Fn(WebResourceRequest, Option<WebPeer>) -> BoxedWebFuture<WebResponse> + Send + Sync>;

/// Convenience constructor for an asynchronous resource closure.
pub fn resource<F, Fut>(f: F) -> WebResource
where
    F: Fn(WebResourceRequest, Option<WebPeer>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = WebResponse> + Send + 'static,
{
    Arc::new(move |request, peer| Box::pin(f(request, peer)))
}

/// One named route answered by a resource.
#[derive(Clone)]
pub struct WebResourceRoute {
    pub kind: WebRouteKind,
    /// Absolute pathname, no trailing slash.
    pub path: String,
    pub resource: WebResource,
    pub auth: WebAuthenticationRule,
}

impl fmt::Debug for WebResourceRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebResourceRoute")
            .field("kind", &self.kind)
            .field("path", &self.path)
            .field("auth", &self.auth)
            .finish_non_exhaustive()
    }
}

/// One command the upgrade protocol owner sends toward the transport.
///
/// `End` is the oracle Duplex half-close: no more protocol bytes are written,
/// while transport bytes may still arrive. `Destroy` tears the transport down
/// immediately. Commands are carried over bounded channels; a full channel
/// applies backpressure to the protocol owner instead of buffering without
/// limit.
#[derive(Debug)]
pub enum WebUpgradeSocketCommand {
    Write(Vec<u8>),
    End,
    Destroy,
}

/// Number of read or write chunks one upgraded connection may queue in each
/// direction. Socket reads are at most 16 KiB in the host integration, so the
/// steady-state queue is bounded at roughly 1 MiB per direction per connection
/// plus the chunks currently inside the two tasks. Memory decision: overload
/// must slow the peer through TCP backpressure or wait in the protocol owner;
/// it must never grow an unbounded process-local queue.
pub const WEB_UPGRADE_SOCKET_BUFFER_CHUNKS: usize = 64;

/// Transport control state shared with the IO driver. This deliberately does
/// not own either byte queue: when every protocol facade is dropped the queues
/// must close instead of being kept alive by transport error bookkeeping.
struct UpgradeSocketShared {
    transport_error: Mutex<Option<String>>,
    destroyed: AtomicBool,
    read_paused: AtomicBool,
    resume_read: Notify,
}

struct UpgradeSocketState {
    outbound: mpsc::Sender<WebUpgradeSocketCommand>,
    inbound: tokio::sync::Mutex<mpsc::Receiver<Vec<u8>>>,
    shared: Arc<UpgradeSocketShared>,
}

/// Transport endpoint owned by the socket integration. Dropping it closes the
/// protocol owner's read side; dropping the command receiver closes writes.
pub struct WebUpgradeSocketIo {
    /// Transport-to-protocol byte channel. Sending awaits when the bounded
    /// queue is full, which is the transport backpressure point.
    pub inbound: mpsc::Sender<Vec<u8>>,
    /// Protocol-to-transport command channel.
    pub outbound: mpsc::Receiver<WebUpgradeSocketCommand>,
    /// Terminal transport-failure control owned by the IO driver.
    pub control: WebUpgradeSocketTransportControl,
}

/// Transport-owner handle used to publish a terminal socket error out of band.
/// The error is retained once per connection (one bounded diagnostic string);
/// publishing also resumes a paused protocol reader so close cannot deadlock
/// behind flow control.
#[derive(Clone)]
pub struct WebUpgradeSocketTransportControl {
    shared: Arc<UpgradeSocketShared>,
}

impl WebUpgradeSocketTransportControl {
    pub fn fail(&self, error: String) {
        *self
            .shared
            .transport_error
            .lock()
            .expect("web upgrade transport error poisoned") = Some(error);
        self.shared.destroyed.store(true, Ordering::SeqCst);
        self.shared.read_paused.store(false, Ordering::SeqCst);
        self.shared.resume_read.notify_waiters();
    }
}

/// Protocol-owner facade of one upgraded byte stream.
///
/// The type is deliberately byte-stream oriented, matching the oracle's
/// `node:stream.Duplex` contract rather than a WebSocket frame contract. The
/// host integration owns actual socket IO; mirrored legacy handlers consume
/// and produce exactly these bytes. `Clone` handles share command/write
/// authority, while only one consumer can read because the receiver is mutex
/// owned. RAII cleanup comes from dropping both halves: transport drop closes
/// reads, and protocol facade drop eventually closes the command channel.
pub struct WebUpgradeSocket {
    id: String,
    state: Arc<UpgradeSocketState>,
}

impl fmt::Debug for WebUpgradeSocket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebUpgradeSocket")
            .field("id", &self.id)
            .field("destroyed", &self.destroyed())
            .finish()
    }
}

impl WebUpgradeSocket {
    /// Stable per-connection id used by the compatibility bridge.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Read the next transport chunk, `None` after peer EOF, or a terminal
    /// transport error. EOF deliberately does not mark the socket destroyed:
    /// oracle Duplex half-close leaves the write direction alive.
    pub async fn read(&self) -> Result<Option<Vec<u8>>, String> {
        let mut inbound = self.state.inbound.lock().await;
        match inbound.recv().await {
            Some(bytes) => Ok(Some(bytes)),
            None => {
                let error = self
                    .state
                    .shared
                    .transport_error
                    .lock()
                    .expect("web upgrade transport error poisoned")
                    .clone();
                match error {
                    Some(error) => {
                        self.mark_destroyed();
                        Err(error)
                    }
                    None => Ok(None),
                }
            }
        }
    }

    /// Stop the mirrored consumer from taking inbound transport bytes. The
    /// bounded channel and TCP receive window absorb the peer while paused.
    pub fn pause_read(&self) {
        self.state.shared.read_paused.store(true, Ordering::SeqCst);
    }

    /// Allow the mirrored consumer to take inbound transport bytes again.
    pub fn resume_read(&self) {
        self.state.shared.read_paused.store(false, Ordering::SeqCst);
        self.state.shared.resume_read.notify_waiters();
    }

    /// Wait until the read side is flowing. The notification is enabled before
    /// the second paused check so a resume racing the wait cannot be lost.
    pub async fn wait_read_resumed(&self) {
        loop {
            let notified = self.state.shared.resume_read.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self.state.shared.read_paused.load(Ordering::SeqCst) {
                break;
            }
            notified.await;
        }
    }

    /// Terminal transport errors are out-of-band so a full or paused byte
    /// channel cannot prevent close propagation. Ordinary EOF remains ordered
    /// after every queued byte because the sender simply closes.
    pub fn transport_control(&self) -> WebUpgradeSocketTransportControl {
        WebUpgradeSocketTransportControl {
            shared: self.state.shared.clone(),
        }
    }

    /// Queue bytes toward the transport. Awaiting the send is the bounded
    /// backpressure point; a failure means the transport half is gone.
    pub async fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        if self.destroyed() {
            return Err("web upgrade socket is destroyed".to_owned());
        }
        self.state
            .outbound
            .send(WebUpgradeSocketCommand::Write(bytes))
            .await
            .map_err(|_| "web upgrade socket transport is closed".to_owned())
    }

    /// Half-close writes while keeping the read side alive, matching Duplex `end`.
    pub async fn end(&self) -> Result<(), String> {
        if self.destroyed() {
            return Err("web upgrade socket is destroyed".to_owned());
        }
        self.state
            .outbound
            .send(WebUpgradeSocketCommand::End)
            .await
            .map_err(|_| "web upgrade socket transport is closed".to_owned())
    }

    /// Destroy the transport immediately. This is idempotent from the facade's
    /// perspective; only the first command is meaningful to the transport.
    pub async fn destroy(&self) -> Result<(), String> {
        if self
            .state
            .shared
            .destroyed
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(());
        }
        self.state
            .outbound
            .send(WebUpgradeSocketCommand::Destroy)
            .await
            .map_err(|_| "web upgrade socket transport is closed".to_owned())
    }

    /// Whether destroy was requested or the transport has been marked dead.
    pub fn destroyed(&self) -> bool {
        self.state.shared.destroyed.load(Ordering::SeqCst)
    }

    /// Mark the transport dead after the IO owner exits. This is idempotent
    /// and lets writers fail fast instead of queueing bytes nobody can drain.
    pub fn mark_destroyed(&self) {
        self.state.shared.destroyed.store(true, Ordering::SeqCst);
    }
}

/// Create the protocol facade and transport endpoint for one accepted upgrade.
pub fn web_upgrade_socket_pair() -> (WebUpgradeSocketIo, Arc<WebUpgradeSocket>) {
    let (inbound_tx, inbound_rx) = mpsc::channel(WEB_UPGRADE_SOCKET_BUFFER_CHUNKS);
    let (outbound_tx, outbound_rx) = mpsc::channel(WEB_UPGRADE_SOCKET_BUFFER_CHUNKS);
    let id = uuid::Uuid::new_v4().to_string();
    let shared = Arc::new(UpgradeSocketShared {
        transport_error: Mutex::new(None),
        destroyed: AtomicBool::new(false),
        read_paused: AtomicBool::new(false),
        resume_read: Notify::new(),
    });
    let state = Arc::new(UpgradeSocketState {
        outbound: outbound_tx,
        inbound: tokio::sync::Mutex::new(inbound_rx),
        shared: shared.clone(),
    });
    (
        WebUpgradeSocketIo {
            inbound: inbound_tx,
            outbound: outbound_rx,
            control: WebUpgradeSocketTransportControl { shared },
        },
        Arc::new(WebUpgradeSocket { id, state }),
    )
}

/// One admitted exact-path upgrade invocation: oracle request/admission facts
/// plus the live byte-stream facade and bytes already read past the headers.
#[derive(Clone)]
pub struct WebUpgradeInvocation {
    pub request: WebAuthRequest,
    pub peer: Option<WebPeer>,
    pub socket: Arc<WebUpgradeSocket>,
    pub head: Vec<u8>,
}

/// Downstream half of one upgrade waterfall step. Calling it delegates to the
/// next listener and finally the registered protocol handler; not calling it
/// means the current listener owns the socket, exactly as the oracle waterfall.
pub type WebUpgradeNext =
    Arc<dyn Fn(WebUpgradeInvocation) -> BoxedWebFuture<()> + Send + Sync + 'static>;

/// One admitted-upgrade listener in oracle `webserver/upgrade` order. The
/// listener may own the socket itself or invoke the supplied next delegate,
/// including performing cleanup after that delegate completes.
pub type WebUpgradeHook =
    Arc<dyn Fn(WebUpgradeInvocation, WebUpgradeNext) -> BoxedWebFuture<()> + Send + Sync + 'static>;

/// One exact-path HTTP upgrade registration. The handler owns protocol
/// negotiation and the byte stream after dispatch, exactly as the oracle's
/// node `Duplex` handler does; host integration supplies the stream.
pub struct WebUpgradeRoute {
    pub path: String,
    pub handler: Arc<dyn Fn(WebUpgradeInvocation) -> BoxedWebFuture<()> + Send + Sync>,
    pub auth: WebAuthenticationRule,
}

/// TLS material for the HTTPS listener.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TlsConfig {
    pub cert_file: String,
    pub key_file: String,
}

/// Web server listen, TLS, and compression configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebServerConfig {
    /// Concrete IPv4 or IPv6 literal. Wildcard addresses are rejected.
    pub host: String,
    /// Listen port; zero requests an OS-assigned port.
    pub port: u16,
    pub tls: Option<TlsConfig>,
    #[serde(default = "default_compression")]
    pub compression: WebCompression,
    #[serde(default = "default_compression_level")]
    pub compression_level: u8,
    #[serde(default = "default_compression_threshold_bytes")]
    pub compression_threshold_bytes: usize,
}

fn default_compression() -> WebCompression {
    WebCompression::None
}
fn default_compression_level() -> u8 {
    1
}
fn default_compression_threshold_bytes() -> usize {
    1024
}

/// Response compression mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebCompression {
    None,
    Gzip,
}

/// Errors produced by configuration and registry operations.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum WebServerError {
    #[error("webserver: host {0:?} is not a concrete IPv4 or IPv6 address literal")]
    HostNotLiteral(String),
    #[error(
        "webserver: host {0:?} is an unspecified (wildcard) address, which is not supported: binding every interface would expose remote code execution to the network; bind one concrete IPv4 or IPv6 address of a local interface instead"
    )]
    WildcardHost(String),
    #[error("webserver: duplicate {kind:?} route {path:?}")]
    DuplicateRoute { kind: WebRouteKind, path: String },
    #[error("webserver: duplicate upgrade route {0:?}")]
    DuplicateUpgradeRoute(String),
    #[error("webserver: fallback already registered")]
    FallbackRegistered,
    #[error("webserver: bind address {0:?} carries an interface zone id, which no URL can express")]
    ZonedBindAddress(String),
    #[error("webserver: origin read before the listener bound a port")]
    OriginBeforeListen,
    #[error("webserver: compression level {0} is outside 0 through 9")]
    CompressionLevel(u8),
}

fn split_zone(host: &str) -> (&str, Option<&str>) {
    match host.split_once('%') {
        Some((address, zone)) => (address, Some(zone)),
        None => (host, None),
    }
}

/// Rewrite a dotted-quad IPv6 tail as two hex groups, matching the oracle's
/// workaround for differing `ipaddr.js` and `getaddrinfo` mixed-notation parsing.
fn with_hex_tail(host: &str) -> String {
    let Some(colon) = host.rfind(':') else {
        return host.to_owned();
    };
    let tail = &host[colon + 1..];
    let parts = tail.split('.').collect::<Vec<_>>();
    if parts.len() != 4 || !parts.iter().all(|part| part.parse::<u8>().is_ok()) {
        return host.to_owned();
    }
    let numbers = parts
        .iter()
        .map(|part| part.parse::<u8>().expect("validated octet"))
        .collect::<Vec<_>>();
    let high = ((u16::from(numbers[0])) << 8) | u16::from(numbers[1]);
    let low = ((u16::from(numbers[2])) << 8) | u16::from(numbers[3]);
    format!("{}:{high:x}:{low:x}", &host[..colon])
}

fn parse_ip_literal(host: &str) -> Option<IpAddr> {
    let (bare, _) = split_zone(host);
    let normalized = with_hex_tail(bare);
    let parsed = normalized.parse::<IpAddr>().ok()?;
    Some(match parsed {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        v4 @ IpAddr::V4(_) => v4,
    })
}

fn wildcard(parsed: IpAddr) -> bool {
    match parsed {
        IpAddr::V4(v4) => v4 == Ipv4Addr::UNSPECIFIED,
        IpAddr::V6(v6) => v6 == Ipv6Addr::UNSPECIFIED,
    }
}

/// Whether a bind address requests every interface at once.
pub fn is_wildcard_host(host: &str) -> bool {
    parse_ip_literal(host).is_some_and(wildcard)
}

/// Whether a bind address names the local loopback authority. IPv4 loopback is
/// all of 127/8; IPv6 is `::1`; IPv4-mapped forms normalize to IPv4 first.
pub fn is_loopback_host(host: &str) -> bool {
    parse_ip_literal(host).is_some_and(|address| address.is_loopback())
}

/// Canonical text of the address a bind literal names.
pub fn normalize_bind_address(host: &str) -> Result<String, WebServerError> {
    let parsed =
        parse_ip_literal(host).ok_or_else(|| WebServerError::HostNotLiteral(host.into()))?;
    Ok(parsed.to_string())
}

/// URL host form of a bind address. Non-loopback zones have no URL form.
pub fn bind_url_host(host: &str) -> Result<Option<String>, WebServerError> {
    let (bare, zone) = split_zone(host);
    let loopback = is_loopback_host(bare);
    if !loopback && zone.is_some() {
        return Ok(None);
    }
    let text = if loopback {
        normalize_bind_address(bare)?
    } else {
        host.to_owned()
    };
    Ok(Some(match text.parse::<IpAddr>() {
        Ok(IpAddr::V6(_)) => format!("[{text}]"),
        _ => text,
    }))
}

/// Validate configured host and compression values at plugin-load time.
pub fn validate_config(config: &WebServerConfig) -> Result<(), WebServerError> {
    if parse_ip_literal(&config.host).is_none() {
        return Err(WebServerError::HostNotLiteral(config.host.clone()));
    }
    if is_wildcard_host(&config.host) {
        return Err(WebServerError::WildcardHost(config.host.clone()));
    }
    if config.compression_level > 9 {
        return Err(WebServerError::CompressionLevel(config.compression_level));
    }
    Ok(())
}

type AuthorizeHook =
    Arc<dyn Fn(&WebAuthRequest, WebAuthPolicy) -> Option<WebAdmission> + Send + Sync>;

/// Fallible response produced by one request-waterfall listener or continuation.
pub type WebRequestHookFuture = BoxedWebFuture<Result<WebResponse, anyhow::Error>>;
type WebRequestFallback =
    Arc<dyn Fn(Arc<WebResourceRequest>) -> BoxedWebFuture<WebResponse> + Send + Sync>;

/// A pre-dispatch request listener in the oracle's `webserver/request`
/// waterfall. Calling the consumed continuation delegates to the next listener
/// or the route dispatch; dropping it vetoes downstream dispatch. The response
/// value returned by the continuation can be inspected or rewritten before the
/// listener returns, which is the response-value form of the oracle's mutable
/// `ServerResponse` postprocessing. Rust's move semantics make the oracle's
/// `next() called multiple times` misuse unrepresentable.
pub type WebRequestHook =
    Arc<dyn Fn(Arc<WebResourceRequest>, WebRequestNext) -> WebRequestHookFuture + Send + Sync>;

/// One-shot continuation for the request waterfall. Ownership is moved on
/// every dispatch step, so a chain retains one snapshot of the listener table
/// and no intermediate listener list is copied again. The request itself is
/// reference counted: middleware composition must not duplicate a large body
/// once per listener, and the single innermost clone is the route resource's
/// owned-input boundary.
pub struct WebRequestNext {
    hooks: Vec<WebRequestHook>,
    index: usize,
    request: Arc<WebResourceRequest>,
    fallback: WebRequestFallback,
}

impl WebRequestNext {
    /// Invoke the next listener, or route dispatch after the last listener.
    pub fn run(self) -> WebRequestHookFuture {
        let Self {
            hooks,
            index,
            request,
            fallback,
        } = self;
        if let Some(hook) = hooks.get(index).cloned() {
            let next = Self {
                hooks,
                index: index + 1,
                request: request.clone(),
                fallback,
            };
            hook(request, next)
        } else {
            Box::pin(async move { Ok(fallback(request).await) })
        }
    }
}

/// Fallible result of one upgrade-waterfall listener or continuation.
pub type WebUpgradeHookFuture = BoxedWebFuture<Result<(), anyhow::Error>>;
type WebUpgradeFallback =
    Arc<dyn Fn(Arc<WebUpgradeInvocation>) -> WebUpgradeHookFuture + Send + Sync>;

/// A pre-dispatch upgrade listener in the oracle's `webserver/upgrade`
/// waterfall. Dropping the continuation vetoes the protocol handler; moving it
/// into `run` delegates exactly once.
pub type WebUpgradeHook =
    Arc<dyn Fn(Arc<WebUpgradeInvocation>, WebUpgradeNext) -> WebUpgradeHookFuture + Send + Sync>;

/// One-shot continuation for the upgrade waterfall. The invocation is shared
/// by reference-counted ownership so middleware composition does not duplicate
/// the socket facade or the already-read head bytes.
pub struct WebUpgradeNext {
    hooks: Vec<WebUpgradeHook>,
    index: usize,
    invocation: Arc<WebUpgradeInvocation>,
    fallback: WebUpgradeFallback,
}

impl WebUpgradeNext {
    /// Invoke the next listener, or the upgrade protocol handler after the last listener.
    pub fn run(self) -> WebUpgradeHookFuture {
        let Self {
            hooks,
            index,
            invocation,
            fallback,
        } = self;
        if let Some(hook) = hooks.get(index).cloned() {
            let next = Self {
                hooks,
                index: index + 1,
                invocation: invocation.clone(),
                fallback,
            };
            hook(invocation, next)
        } else {
            (fallback)(invocation)
        }
    }
}

type IndexInjectionHook = Arc<dyn Fn(&mut Vec<IndexInjection>, &WebPeer) + Send + Sync>;

/// One externally openable application entry URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebEntryUrl {
    pub label: String,
    pub url: String,
    pub open: bool,
}

type EntryUrlHook = Arc<dyn Fn(&str, &mut Vec<WebEntryUrl>) + Send + Sync>;
/// Synchronous native transform registered through the oracle-shaped `tapIndex` facade.
type SyncIndexTap = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// Asynchronous transform used when the owning JavaScript closure lives behind
/// the compatibility bridge. The oracle contract itself remains synchronous
/// html-in/html-out; only the cross-process invocation is asynchronous.
pub type AsyncIndexTap =
    Arc<dyn Fn(String) -> BoxedWebFuture<Result<String, anyhow::Error>> + Send + Sync>;

#[derive(Default)]
struct Tables {
    exact: HashMap<String, WebResourceRoute>,
    prefixes: HashMap<String, WebResourceRoute>,
    upgrades: HashMap<String, Arc<WebUpgradeRoute>>,
    fallback: Option<WebResourceRoute>,
    /// Routes mirrored from oracle raw `handler` registrations. The migration
    /// facade represents every route as a resource closure, but the oracle
    /// method contract differs: a raw handler sees every method, while a
    /// resource answers only GET/HEAD. The fallback seat's marker key is the
    /// empty path it is stored under.
    handler_routes: HashSet<(WebRouteKind, String)>,
    // Hook rows carry monotonically allocated registration tokens. Disposal
    // is identity-based, as in the oracle: removing an earlier listener must
    // never strand a later one because its vector position shifted. The vec
    // lengths are bounded by live plugin registrations; removal physically
    // drops the row rather than tombstoning it, so repeated mount/unmount
    // cycles cannot grow retained memory.
    next_hook_id: u64,
    authorize_hooks: Vec<(u64, AuthorizeHook)>,
    request_hooks: Vec<(u64, WebRequestHook)>,
    entry_url_hooks: Vec<(u64, EntryUrlHook)>,
    injection_hooks: Vec<(u64, IndexInjectionHook)>,
    index_taps: Vec<(u64, AsyncIndexTap)>,
    upgrade_hooks: Vec<(u64, WebUpgradeHook)>,
}

/// Registration disposer. Dropping it removes the contribution; `dispose` is
/// explicit and equivalent. Repeated disposal is a no-op.
///
/// The one-shot cleanup itself only needs to be `Send`: ownership is
/// synchronized here so a guard stored in shared host state can be `Sync`
/// without requiring every captured cleanup closure to be shareable.
pub struct RegistrationGuard {
    remove: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl fmt::Debug for RegistrationGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RegistrationGuard(..)")
    }
}

impl RegistrationGuard {
    fn new(remove: impl FnOnce() + Send + 'static) -> Self {
        Self {
            remove: Mutex::new(Some(Box::new(remove))),
        }
    }

    fn take_remove(&mut self) -> Option<Box<dyn FnOnce() + Send>> {
        match self.remove.get_mut() {
            Ok(remove) => remove.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }

    pub fn dispose(mut self) {
        if let Some(remove) = self.take_remove() {
            remove();
        }
    }
}

impl Drop for RegistrationGuard {
    fn drop(&mut self) {
        if let Some(remove) = self.take_remove() {
            remove();
        }
    }
}

/// The browser HTTP carrier service: route registration, authorization,
/// in-process resource reads, index injection, and configuration validation.
pub struct WebServer {
    config: WebServerConfig,
    tables: Arc<Mutex<Tables>>,
    listened_port: Mutex<Option<u16>>,
}

impl fmt::Debug for WebServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebServer")
            .field("config", &self.config)
            .field("listened_port", &self.listened_port)
            .finish_non_exhaustive()
    }
}

impl WebServer {
    /// Construct and validate the service. Misconfiguration fails here, before
    /// a socket is opened, matching the oracle's load-time Config validation.
    pub fn new(config: WebServerConfig) -> Result<Arc<Self>, WebServerError> {
        validate_config(&config)?;
        Ok(Arc::new(Self {
            config,
            tables: Arc::new(Mutex::new(Tables::default())),
            listened_port: Mutex::new(None),
        }))
    }

    pub fn port(&self) -> Option<u16> {
        *self
            .listened_port
            .lock()
            .expect("webserver port mutex poisoned")
    }

    /// Test/host-integration hook recording the bound port after listen.
    pub fn set_listened_port(&self, port: u16) {
        *self
            .listened_port
            .lock()
            .expect("webserver port mutex poisoned") = Some(port);
    }

    pub fn host(&self) -> &str {
        &self.config.host
    }

    /// The protocol the listener speaks.
    pub fn protocol(&self) -> &'static str {
        if self.config.tls.is_some() {
            "https:"
        } else {
            "http:"
        }
    }

    /// The root URL local clients use to reach the bound listener.
    pub fn origin(&self) -> Result<String, WebServerError> {
        let Some(host) = bind_url_host(&self.config.host)? else {
            return Err(WebServerError::ZonedBindAddress(self.config.host.clone()));
        };
        let port = self.port().ok_or(WebServerError::OriginBeforeListen)?;
        Ok(format!("{}//{host}:{port}", self.protocol()))
    }

    /// Register a named resource route. Duplicate `(kind,path)` is a loud
    /// composition misconfiguration.
    pub fn register(&self, route: WebResourceRoute) -> Result<RegistrationGuard, WebServerError> {
        self.register_marked(route, false)
    }

    /// Register a named route whose owner is an oracle raw `handler`
    /// registration mirrored through the resource facade. Socket dispatch
    /// passes every method to it, matching the oracle's raw-handler contract;
    /// plain resource routes answer only GET/HEAD.
    pub fn register_handler_resource(
        &self,
        route: WebResourceRoute,
    ) -> Result<RegistrationGuard, WebServerError> {
        self.register_marked(route, true)
    }

    fn register_marked(
        &self,
        route: WebResourceRoute,
        handler_style: bool,
    ) -> Result<RegistrationGuard, WebServerError> {
        let tables = Arc::downgrade(&self.tables);
        let path = route.path.clone();
        let kind = route.kind;
        {
            let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
            let table = match kind {
                WebRouteKind::Exact => &mut tables.exact,
                WebRouteKind::Prefix => &mut tables.prefixes,
            };
            if table.contains_key(&path) {
                return Err(WebServerError::DuplicateRoute { kind, path });
            }
            table.insert(path.clone(), route);
            if handler_style {
                tables.handler_routes.insert((kind, path.clone()));
            }
        }
        Ok(RegistrationGuard::new(move || {
            if let Some(tables) = tables.upgrade()
                && let Ok(mut tables) = tables.lock()
            {
                tables.handler_routes.remove(&(kind, path.clone()));
                match kind {
                    WebRouteKind::Exact => tables.exact.remove(&path),
                    WebRouteKind::Prefix => tables.prefixes.remove(&path),
                };
            }
        }))
    }

    /// Register an exact-path upgrade route.
    pub fn register_upgrade(
        &self,
        route: WebUpgradeRoute,
    ) -> Result<RegistrationGuard, WebServerError> {
        let path = route.path.clone();
        let weak = Arc::downgrade(&self.tables);
        {
            let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
            if tables.upgrades.contains_key(&path) {
                return Err(WebServerError::DuplicateUpgradeRoute(path));
            }
            tables.upgrades.insert(path.clone(), Arc::new(route));
        }
        Ok(RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
            {
                tables.upgrades.remove(&path);
            }
        }))
    }

    /// Exact upgrade route for one pathname, when registered.
    pub fn upgrade_route(&self, pathname: &str) -> Option<Arc<WebUpgradeRoute>> {
        self.tables
            .lock()
            .expect("webserver route mutex poisoned")
            .upgrades
            .get(pathname)
            .cloned()
    }

    /// Claim the fallback seat. Only one owner can compose.
    pub fn register_fallback(
        &self,
        resource: WebResource,
        auth: WebAuthenticationRule,
    ) -> Result<RegistrationGuard, WebServerError> {
        self.register_fallback_marked(resource, auth, false)
    }

    /// Claim the fallback seat for an oracle raw `handler` fallback mirrored
    /// through the resource facade; socket dispatch passes every method to it.
    pub fn register_fallback_handler(
        &self,
        resource: WebResource,
        auth: WebAuthenticationRule,
    ) -> Result<RegistrationGuard, WebServerError> {
        self.register_fallback_marked(resource, auth, true)
    }

    fn register_fallback_marked(
        &self,
        resource: WebResource,
        auth: WebAuthenticationRule,
        handler_style: bool,
    ) -> Result<RegistrationGuard, WebServerError> {
        let weak = Arc::downgrade(&self.tables);
        {
            let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
            if tables.fallback.is_some() {
                return Err(WebServerError::FallbackRegistered);
            }
            if handler_style {
                tables
                    .handler_routes
                    .insert((WebRouteKind::Prefix, String::new()));
            }
            tables.fallback = Some(WebResourceRoute {
                kind: WebRouteKind::Prefix,
                path: String::new(),
                resource,
                auth,
            });
        }
        Ok(RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
            {
                tables
                    .handler_routes
                    .remove(&(WebRouteKind::Prefix, String::new()));
                tables.fallback = None;
            }
        }))
    }

    /// Add an authorization listener. The first decision returned in listener
    /// order wins, mirroring the oracle's bail event.
    pub fn on_authorize(&self, hook: AuthorizeHook) -> RegistrationGuard {
        let weak = Arc::downgrade(&self.tables);
        let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
        let id = tables.next_hook_id;
        tables.next_hook_id += 1;
        tables.authorize_hooks.push((id, hook));
        drop(tables);
        RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
                && let Some(at) = tables
                    .authorize_hooks
                    .iter()
                    .position(|(candidate, _)| *candidate == id)
            {
                tables.authorize_hooks.remove(at);
            }
        })
    }

    /// Add a pre-dispatch HTTP request listener to the oracle-shaped
    /// `webserver/request` waterfall. Listeners compose in registration order;
    /// each receives a one-shot continuation rather than an implicit delegate.
    pub fn on_request(&self, hook: WebRequestHook) -> RegistrationGuard {
        let weak = Arc::downgrade(&self.tables);
        let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
        let id = tables.next_hook_id;
        tables.next_hook_id += 1;
        tables.request_hooks.push((id, hook));
        drop(tables);
        RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
                && let Some(at) = tables
                    .request_hooks
                    .iter()
                    .position(|(candidate, _)| *candidate == id)
            {
                tables.request_hooks.remove(at);
            }
        })
    }

    /// Add an entry-url collector. Rows append in listener order for the base URL.
    pub fn on_entry_url(&self, hook: EntryUrlHook) -> RegistrationGuard {
        let weak = Arc::downgrade(&self.tables);
        let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
        let id = tables.next_hook_id;
        tables.next_hook_id += 1;
        tables.entry_url_hooks.push((id, hook));
        drop(tables);
        RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
                && let Some(at) = tables
                    .entry_url_hooks
                    .iter()
                    .position(|(candidate, _)| *candidate == id)
            {
                tables.entry_url_hooks.remove(at);
            }
        })
    }

    /// Add an admitted-upgrade waterfall listener. Listeners run in
    /// registration order before the matched protocol handler; each disposer
    /// removes only its own registration.
    pub fn on_upgrade(&self, hook: WebUpgradeHook) -> RegistrationGuard {
        let weak = Arc::downgrade(&self.tables);
        let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
        let id = tables.next_hook_id;
        tables.next_hook_id += 1;
        tables.upgrade_hooks.push((id, hook));
        drop(tables);
        RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
                && let Some(at) = tables
                    .upgrade_hooks
                    .iter()
                    .position(|(candidate, _)| *candidate == id)
            {
                tables.upgrade_hooks.remove(at);
            }
        })
    }

    /// Add a structured-index row collector. Rows append in listener order.
    pub fn on_index_inject(&self, hook: IndexInjectionHook) -> RegistrationGuard {
        let weak = Arc::downgrade(&self.tables);
        let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
        let id = tables.next_hook_id;
        tables.next_hook_id += 1;
        tables.injection_hooks.push((id, hook));
        drop(tables);
        RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
                && let Some(at) = tables
                    .injection_hooks
                    .iter()
                    .position(|(candidate, _)| *candidate == id)
            {
                tables.injection_hooks.remove(at);
            }
        })
    }

    /// Register a raw-HTML index transform. This is the oracle-shaped native
    /// facade; the service stores the same transform behind the async tap
    /// representation used by the cross-process JavaScript mirror.
    pub fn tap_index(&self, tap: SyncIndexTap) -> RegistrationGuard {
        let async_tap: AsyncIndexTap = Arc::new(move |html| {
            let transformed = tap(&html);
            Box::pin(async move { Ok(transformed) })
        });
        self.tap_index_async(async_tap)
    }

    /// Register a raw-HTML index transform whose implementation is
    /// asynchronous only because it crosses the compatibility-bridge process
    /// boundary. Taps still apply strictly in registration order, one complete
    /// document at a time, exactly as the oracle's synchronous chain does.
    pub fn tap_index_async(&self, tap: AsyncIndexTap) -> RegistrationGuard {
        let weak = Arc::downgrade(&self.tables);
        let mut tables = self.tables.lock().expect("webserver route mutex poisoned");
        let id = tables.next_hook_id;
        tables.next_hook_id += 1;
        tables.index_taps.push((id, tap));
        drop(tables);
        RegistrationGuard::new(move || {
            if let Some(tables) = weak.upgrade()
                && let Ok(mut tables) = tables.lock()
                && let Some(at) = tables
                    .index_taps
                    .iter()
                    .position(|(candidate, _)| *candidate == id)
            {
                tables.index_taps.remove(at);
            }
        })
    }

    fn auth_policy(auth: &WebAuthenticationRule, request: &WebAuthRequest) -> WebAuthPolicy {
        match auth {
            WebAuthenticationRule::Fixed(policy) => *policy,
            WebAuthenticationRule::Selector(selector) => selector(request),
        }
    }

    fn authorize_with_tables(
        tables: &Arc<Mutex<Tables>>,
        request: &WebAuthRequest,
        auth: &WebAuthenticationRule,
    ) -> WebAdmission {
        let policy = Self::auth_policy(auth, request);
        if policy == WebAuthPolicy::Deny {
            return WebAdmission::deny(403);
        }
        let hooks = tables
            .lock()
            .expect("webserver route mutex poisoned")
            .authorize_hooks
            .clone();
        let mut admission = hooks
            .iter()
            .find_map(|(_, hook)| hook(request, policy))
            .unwrap_or_else(|| match policy {
                WebAuthPolicy::Anonymous => WebAdmission::allow(None),
                WebAuthPolicy::Required | WebAuthPolicy::Deny => WebAdmission::deny(503),
            });
        if let WebAdmission::Allow { peer } = &admission {
            if policy == WebAuthPolicy::Required && peer.is_none() {
                admission = WebAdmission::deny(503);
            } else if peer.as_ref().is_some_and(|peer| peer.signal.is_cancelled()) {
                admission = WebAdmission::deny(401);
            }
        }
        admission
    }

    /// Admit a request synchronously. A deny policy never reaches listeners;
    /// required access with no live Peer is 503, and an aborted peer is 401.
    pub fn authorize(
        &self,
        request: &WebAuthRequest,
        auth: &WebAuthenticationRule,
    ) -> WebAdmission {
        Self::authorize_with_tables(&self.tables, request, auth)
    }

    fn responder_for_tables(
        tables: &Arc<Mutex<Tables>>,
        pathname: &str,
    ) -> Option<WebResourceRoute> {
        let tables = tables.lock().expect("webserver route mutex poisoned");
        if let Some(route) = tables.exact.get(pathname) {
            return Some(route.clone());
        }
        let mut best: Option<&WebResourceRoute> = None;
        for (prefix, route) in &tables.prefixes {
            if (pathname == prefix || pathname.starts_with(&format!("{prefix}/")))
                && best.is_none_or(|current| prefix.len() > current.path.len())
            {
                best = Some(route);
            }
        }
        best.cloned().or_else(|| tables.fallback.clone())
    }

    fn responder_for(&self, pathname: &str) -> Option<WebResourceRoute> {
        Self::responder_for_tables(&self.tables, pathname)
    }

    /// Whether an exact or prefix registration explicitly names this path.
    /// The fallback seat is deliberately excluded: host-native `/api` dispatch
    /// must be able to distinguish a real plugin/connection route from the
    /// fallback owner without reimplementing the oracle's longest-prefix match.
    pub fn has_named_route(&self, pathname: &str) -> bool {
        let tables = self.tables.lock().expect("webserver route mutex poisoned");
        tables.exact.contains_key(pathname)
            || tables
                .prefixes
                .keys()
                .any(|prefix| pathname == prefix || pathname.starts_with(&format!("{prefix}/")))
    }

    /// Read the response an HTTP request for the same URL would receive, as
    /// the resource computes it for `peer`, without an HTTP exchange. Method
    /// 405 is checked before matching. Only an explicit deny policy is enforced
    /// here because the caller has already admitted the reader.
    pub async fn read_resource(
        &self,
        request: WebResourceRequest,
        peer: WebPeer,
    ) -> Result<WebResponse, anyhow::Error> {
        if request.method != "GET" && request.method != "HEAD" {
            return Ok(WebResponse::empty(405).header("allow", "GET, HEAD"));
        }
        let pathname = url_pathname(&request.url);
        let Some(responder) = self.responder_for(&pathname) else {
            return Ok(WebResponse::empty(404));
        };
        // Oracle `readResource` answers only resource-owned responders. A
        // matched raw handler — including a handler occupying the fallback
        // seat — is 404 to an in-process read even though HTTP dispatch can
        // still reach that handler.
        if self
            .tables
            .lock()
            .expect("webserver route mutex poisoned")
            .handler_routes
            .contains(&(responder.kind, responder.path.clone()))
        {
            return Ok(WebResponse::empty(404));
        }
        let auth_request = WebAuthRequest {
            headers: request.headers.clone(),
            method: Some(request.method.clone()),
            url: request.url.clone(),
            transport: WebTransport::Http,
            signal: request.signal.clone(),
            socket_destroyed: false,
        };
        if Self::auth_policy(&responder.auth, &auth_request) == WebAuthPolicy::Deny {
            return Ok(WebResponse::empty(403));
        }
        let mut response = (responder.resource)(request.clone(), Some(peer)).await;
        if request.method == "HEAD" {
            response.body.clear();
        }
        Ok(response)
    }

    /// Serve one socket-backed HTTP exchange through the oracle's dispatch
    /// pipeline: exact then longest-prefix match, then the fallback seat,
    /// admission through the authorization hooks, and method enforcement for
    /// resource routes. The socket owner supplies the already-read body and
    /// the connection's liveness facts; streaming and upgrades stay with that
    /// owner. Oracle: the request listener in
    /// `packages/host/webserver/src/index.ts`.
    pub async fn serve_http(&self, request: WebResourceRequest) -> WebResponse {
        let request_hooks = self
            .tables
            .lock()
            .expect("webserver route mutex poisoned")
            .request_hooks
            .clone();
        for (_, hook) in request_hooks {
            if let Some(response) = hook(request.clone()).await {
                return response;
            }
        }
        let pathname = url_pathname(&request.url);
        let Some(responder) = Self::responder_for_tables(&tables, &pathname) else {
            return WebResponse::empty(404);
        };
        let auth_request = WebAuthRequest {
            headers: request.headers.clone(),
            method: Some(request.method.clone()),
            url: request.url.clone(),
            transport: WebTransport::Http,
            signal: request.signal.clone(),
            socket_destroyed: false,
        };
        match Self::authorize_with_tables(&tables, &auth_request, &responder.auth) {
            WebAdmission::Deny { status } => {
                let body = match status {
                    401 => "unauthorized",
                    503 => "authentication unavailable",
                    _ => "forbidden",
                };
                WebResponse::new(status, body.as_bytes().to_vec())
                    .header("cache-control", "no-store")
            }
            WebAdmission::Allow { peer } => {
                let handler_style = tables
                    .lock()
                    .expect("webserver route mutex poisoned")
                    .handler_routes
                    .contains(&(responder.kind, responder.path.clone()));
                if !handler_style && request.method != "GET" && request.method != "HEAD" {
                    return WebResponse::empty(405).header("allow", "GET, HEAD");
                }
                let mut response = (responder.resource)(request.clone(), peer).await;
                if request.method == "HEAD" {
                    response.body.clear();
                }
                response
            }
        }
    }

    /// Dispatch one admitted upgrade through the oracle waterfall and then
    /// its registered protocol handler. The composed chain is per dispatch and
    /// dropped when the socket operation settles; retained memory remains the
    /// bounded live-listener table rather than one chain per connection.
    pub async fn dispatch_upgrade(
        &self,
        route: Arc<WebUpgradeRoute>,
        invocation: WebUpgradeInvocation,
    ) {
        let hooks = self
            .tables
            .lock()
            .expect("webserver route mutex poisoned")
            .upgrade_hooks
            .clone();
        let handler = route.handler.clone();
        let mut next: WebUpgradeNext = Arc::new(move |invocation| {
            let handler = handler.clone();
            Box::pin(async move { handler(invocation).await })
        });
        for (_, hook) in hooks.into_iter().rev() {
            let downstream = next.clone();
            next = Arc::new(move |invocation| {
                let hook = hook.clone();
                let downstream = downstream.clone();
                Box::pin(async move { hook(invocation, downstream).await })
            });
        }
        next(invocation).await;
    }

    /// Collect browser entry URLs contributed by host integrations.
    pub fn collect_entry_urls(&self, base_url: &str) -> Vec<WebEntryUrl> {
        let hooks = self
            .tables
            .lock()
            .expect("webserver route mutex poisoned")
            .entry_url_hooks
            .clone();
        let mut entries = Vec::new();
        for (_, hook) in hooks {
            hook(base_url, &mut entries);
        }
        entries
    }

    /// Gather the structured injection table for one Peer, fresh per call.
    pub fn collect_index_injections(&self, peer: &WebPeer) -> Vec<IndexInjection> {
        let hooks = self
            .tables
            .lock()
            .expect("webserver route mutex poisoned")
            .injection_hooks
            .clone();
        let mut table = Vec::new();
        for (_, hook) in hooks {
            hook(&mut table, peer);
        }
        table
    }

    /// Apply raw index taps in registration order. A tap failure rejects the
    /// render exactly as the oracle's synchronous transform throw does.
    pub async fn apply_index_taps(&self, html: &str) -> Result<String, anyhow::Error> {
        let taps = self
            .tables
            .lock()
            .expect("webserver route mutex poisoned")
            .index_taps
            .clone();
        let mut out = html.to_owned();
        for (_, tap) in taps {
            out = tap(out).await?;
        }
        Ok(out)
    }

    /// Render one index body for one Peer: structured rows first, raw taps last.
    pub async fn render_index(&self, html: &str, peer: &WebPeer) -> Result<String, anyhow::Error> {
        self.apply_index_taps(&render_index_injections(
            html,
            &self.collect_index_injections(peer),
        ))
        .await
    }
}

/// Extract the pathname of an absolute or origin-relative URL. Invalid input
/// is treated as `/`, matching the host's malformed-request containment layer.
pub fn url_pathname(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or("/");
    let absolute_rest = without_query
        .strip_prefix("http://")
        .or_else(|| without_query.strip_prefix("https://"));
    if let Some(rest) = absolute_rest {
        return match rest.find('/') {
            Some(at) => {
                let path = &rest[at..];
                if path.is_empty() {
                    "/".into()
                } else {
                    path.into()
                }
            }
            None => "/".into(),
        };
    }
    if without_query.is_empty() {
        "/".into()
    } else if without_query.starts_with('/') {
        without_query.into()
    } else {
        format!("/{without_query}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> WebServerConfig {
        WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        }
    }

    #[test]
    fn registration_guard_is_sync_with_send_once_cleanup() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RegistrationGuard>();

        let non_sync = std::cell::Cell::new(0);
        let removals = Arc::new(Mutex::new(0));
        let cleanup_removals = removals.clone();
        let guard = RegistrationGuard::new(move || {
            non_sync.set(non_sync.get() + 1);
            *cleanup_removals
                .lock()
                .expect("removal count mutex poisoned") += 1;
        });
        guard.dispose();
        assert_eq!(*removals.lock().expect("removal count mutex poisoned"), 1);
    }

    #[test]
    fn bind_address_semantics() {
        assert!(is_loopback_host("127.63.0.1"));
        assert!(is_loopback_host("::ffff:127.0.0.1"));
        assert!(is_wildcard_host("0.0.0.0"));
        assert!(is_wildcard_host("::"));
        assert!(!is_wildcard_host("::1"));
        assert_eq!(
            normalize_bind_address("::ffff:127.0.0.1").unwrap(),
            "127.0.0.1"
        );
    }

    #[tokio::test]
    async fn exact_then_longest_prefix_then_fallback() {
        let server = WebServer::new(config()).unwrap();
        let exact = resource(|_, _| async { WebResponse::new(200, b"exact".to_vec()) });
        let prefix = resource(|_, _| async { WebResponse::new(200, b"prefix".to_vec()) });
        let fallback = resource(|_, _| async { WebResponse::new(200, b"fallback".to_vec()) });
        let anonymous = WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous);
        let _a = server
            .register(WebResourceRoute {
                kind: WebRouteKind::Exact,
                path: "/a".into(),
                resource: exact,
                auth: anonymous.clone(),
            })
            .unwrap();
        let _b = server
            .register(WebResourceRoute {
                kind: WebRouteKind::Prefix,
                path: "/a".into(),
                resource: prefix,
                auth: anonymous.clone(),
            })
            .unwrap();
        let _fallback_guard = server.register_fallback(fallback, anonymous).unwrap();
        let peer = WebPeer {
            id: "p".into(),
            signal: CancellationToken::new(),
        };
        let read = |url: &str| WebResourceRequest {
            method: "GET".into(),
            url: url.into(),
            headers: vec![],
            body: vec![],
            signal: None,
            remote_addr: None,
            local_addr: None,
        };
        assert_eq!(
            server
                .read_resource(read("http://x/a"), peer.clone())
                .await
                .unwrap()
                .body,
            b"exact"
        );
        assert_eq!(
            server
                .read_resource(read("http://x/a/b"), peer.clone())
                .await
                .unwrap()
                .body,
            b"prefix"
        );
        assert_eq!(
            server
                .read_resource(read("http://x/other"), peer)
                .await
                .unwrap()
                .body,
            b"fallback"
        );
    }

    fn exchange() -> WebResourceRequest {
        WebResourceRequest {
            method: "GET".into(),
            url: "http://x/a".into(),
            headers: vec![],
            body: vec![],
            signal: None,
        }
    }

    fn anonymous_route(body: &'static [u8]) -> WebResourceRoute {
        WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: "/a".into(),
            resource: resource(move |_, _| async move { WebResponse::new(200, body.to_vec()) }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        }
    }

    #[tokio::test]
    async fn request_waterfall_composes_around_routes_in_registration_order() {
        let server = WebServer::new(config()).unwrap();
        let _route = server.register(anonymous_route(b"route")).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let outer_events = events.clone();
        let outer: WebRequestHook = Arc::new(move |_request, next| {
            let events = outer_events.clone();
            Box::pin(async move {
                events.lock().unwrap().push("outer-before");
                let mut response = next.run().await?;
                events.lock().unwrap().push("outer-after");
                response.body.extend_from_slice(b"+outer");
                Ok(response)
            })
        });
        let inner_events = events.clone();
        let inner: WebRequestHook = Arc::new(move |_request, next| {
            let events = inner_events.clone();
            Box::pin(async move {
                events.lock().unwrap().push("inner-before");
                let mut response = next.run().await?;
                events.lock().unwrap().push("inner-after");
                response.body.extend_from_slice(b"+inner");
                Ok(response)
            })
        });
        let _outer = server.on_request(outer);
        let _inner = server.on_request(inner);

        let response = server.serve_http(exchange()).await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"route+inner+outer");
        assert_eq!(
            *events.lock().unwrap(),
            vec!["outer-before", "inner-before", "inner-after", "outer-after"]
        );
    }

    #[tokio::test]
    async fn request_waterfall_veto_skips_downstream_and_route() {
        let server = WebServer::new(config()).unwrap();
        let hits = Arc::new(Mutex::new(0usize));
        let route_hits = hits.clone();
        let route = WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: "/a".into(),
            resource: resource(move |_, _| {
                let hits = route_hits.clone();
                async move {
                    *hits.lock().unwrap() += 1;
                    WebResponse::new(200, b"route".to_vec())
                }
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        };
        let _route = server.register(route).unwrap();
        let veto: WebRequestHook = Arc::new(move |_request, _next| {
            Box::pin(async move { Ok(WebResponse::new(418, b"veto".to_vec())) })
        });
        let _veto = server.on_request(veto);

        let response = server.serve_http(exchange()).await;
        assert_eq!(response.status, 418);
        assert_eq!(*hits.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn request_waterfall_errors_cross_async_next_and_answer_400() {
        let server = WebServer::new(config()).unwrap();
        let _route = server.register(anonymous_route(b"route")).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let outer_events = events.clone();
        let outer: WebRequestHook = Arc::new(move |_request, next| {
            let events = outer_events.clone();
            Box::pin(async move {
                events.lock().unwrap().push("outer-before");
                let outcome = next.run().await;
                events.lock().unwrap().push(if outcome.is_err() {
                    "outer-error"
                } else {
                    "outer-ok"
                });
                outcome
            })
        });
        let inner_events = events.clone();
        let inner: WebRequestHook = Arc::new(move |_request, _next| {
            let events = inner_events.clone();
            Box::pin(async move {
                events.lock().unwrap().push("inner");
                Err(anyhow::anyhow!("inner failed"))
            })
        });
        let _outer = server.on_request(outer);
        let _inner = server.on_request(inner);

        let response = server.serve_http(exchange()).await;
        assert_eq!(response.status, 400);
        assert!(response.body.is_empty());
        assert_eq!(
            *events.lock().unwrap(),
            vec!["outer-before", "inner", "outer-error"]
        );
    }

    #[tokio::test]
    async fn request_next_may_outlive_the_listener_future() {
        let server = WebServer::new(config()).unwrap();
        let hits = Arc::new(Mutex::new(0usize));
        let notify = Arc::new(tokio::sync::Notify::new());
        let route_hits = hits.clone();
        let route_notify = notify.clone();
        let route = WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: "/a".into(),
            resource: resource(move |_, _| {
                let hits = route_hits.clone();
                let notify = route_notify.clone();
                async move {
                    *hits.lock().unwrap() += 1;
                    notify.notify_one();
                    WebResponse::new(200, b"late".to_vec())
                }
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        };
        let _route = server.register(route).unwrap();
        let detach: WebRequestHook = Arc::new(move |_request, next| {
            Box::pin(async move {
                tokio::spawn(async move {
                    let _ = next.run().await;
                });
                Ok(WebResponse::new(202, b"early".to_vec()))
            })
        });
        let _detach = server.on_request(detach);

        let response = server.serve_http(exchange()).await;
        assert_eq!(response.status, 202);
        tokio::time::timeout(std::time::Duration::from_secs(2), notify.notified())
            .await
            .expect("detached continuation reaches the route");
        assert_eq!(*hits.lock().unwrap(), 1);
    }

    fn upgrade_invocation() -> WebUpgradeInvocation {
        let (_io, socket) = web_upgrade_socket_pair();
        WebUpgradeInvocation {
            request: WebAuthRequest {
                headers: vec![],
                method: Some("GET".into()),
                url: "http://x/socket".into(),
                transport: WebTransport::Upgrade,
                signal: None,
                socket_destroyed: false,
            },
            peer: None,
            socket,
            head: b"head".to_vec(),
        }
    }

    #[tokio::test]
    async fn upgrade_waterfall_composes_and_propagates_errors() {
        let server = WebServer::new(config()).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let handler_events = events.clone();
        let route = Arc::new(WebUpgradeRoute {
            path: "/socket".into(),
            handler: Arc::new(move |invocation| {
                let events = handler_events.clone();
                Box::pin(async move {
                    assert_eq!(invocation.head, b"head");
                    events.lock().unwrap().push("handler");
                })
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        });
        let hook_events = events.clone();
        let hook: WebUpgradeHook = Arc::new(move |_invocation, next| {
            let events = hook_events.clone();
            Box::pin(async move {
                events.lock().unwrap().push("middleware-before");
                next.run().await?;
                events.lock().unwrap().push("middleware-after");
                Ok(())
            })
        });
        let _hook = server.on_upgrade(hook);
        server
            .serve_upgrade(route, upgrade_invocation())
            .await
            .unwrap();
        assert_eq!(
            *events.lock().unwrap(),
            vec!["middleware-before", "handler", "middleware-after"]
        );

        let failing_server = WebServer::new(config()).unwrap();
        let failing: WebUpgradeHook = Arc::new(move |_invocation, _next| {
            Box::pin(async move { Err(anyhow::anyhow!("upgrade middleware failed")) })
        });
        let _failing = failing_server.on_upgrade(failing);
        let error = failing_server
            .serve_upgrade(
                Arc::new(WebUpgradeRoute {
                    path: "/socket".into(),
                    handler: Arc::new(|_invocation| Box::pin(async move {})),
                    auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
                }),
                upgrade_invocation(),
            )
            .await
            .expect_err("listener failure rejects the upgrade waterfall");
        assert!(error.to_string().contains("upgrade middleware failed"));
    }

    #[tokio::test]
    async fn upgrade_socket_pause_is_transport_backpressure_and_error_wakes_reader() {
        let (io, socket) = web_upgrade_socket_pair();
        io.inbound.send(b"held".to_vec()).await.unwrap();
        socket.pause_read();
        let paused_socket = socket.clone();
        let mut paused_read = tokio::spawn(async move {
            paused_socket.wait_read_resumed().await;
            paused_socket.read().await
        });
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), &mut paused_read)
                .await
                .is_err(),
            "paused transport read consumed bytes without flow-control demand"
        );
        socket.resume_read();
        assert_eq!(paused_read.await.unwrap().unwrap(), Some(b"held".to_vec()));

        let (io, socket) = web_upgrade_socket_pair();
        let control = socket.transport_control();
        socket.pause_read();
        control.fail("peer reset".into());
        drop(io.inbound);
        socket.wait_read_resumed().await;
        assert_eq!(socket.read().await.unwrap_err(), "peer reset");
    }

    #[tokio::test]
    async fn read_resource_never_answers_handler_owned_paths() {
        let server = WebServer::new(config()).unwrap();
        let anonymous = WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous);
        let handler_body = resource(|_, _| async { WebResponse::new(200, b"handler".to_vec()) });
        let fallback_body = resource(|_, _| async { WebResponse::new(200, b"fallback".to_vec()) });
        let _route = server
            .register_handler_resource(WebResourceRoute {
                kind: WebRouteKind::Exact,
                path: "/raw".into(),
                resource: handler_body,
                auth: anonymous.clone(),
            })
            .unwrap();
        let _fallback = server
            .register_fallback_handler(fallback_body, anonymous)
            .unwrap();
        let peer = WebPeer {
            id: "reader".into(),
            signal: CancellationToken::new(),
        };
        let read = |url: &str| WebResourceRequest {
            method: "GET".into(),
            url: url.into(),
            headers: vec![],
            body: vec![],
            signal: None,
        };
        assert_eq!(
            server
                .read_resource(read("http://x/raw"), peer.clone())
                .await
                .unwrap()
                .status,
            404
        );
        assert_eq!(
            server
                .read_resource(read("http://x/elsewhere"), peer)
                .await
                .unwrap()
                .status,
            404
        );
    }

    #[tokio::test]
    async fn upgrade_waterfall_wraps_the_protocol_handler_and_can_own_the_socket() {
        let server = WebServer::new(config()).unwrap();
        let events = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let handler_events = events.clone();
        let _route_guard = server
            .register_upgrade(WebUpgradeRoute {
                path: "/mux".into(),
                auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
                handler: Arc::new(move |_| {
                    let events = handler_events.clone();
                    Box::pin(async move {
                        events
                            .lock()
                            .expect("upgrade events mutex poisoned")
                            .push("handler");
                    })
                }),
            })
            .unwrap();
        let route = server.upgrade_route("/mux").expect("registered upgrade");
        let hook_events = events.clone();
        let middleware = server.on_upgrade(Arc::new(move |invocation, next| {
            let events = hook_events.clone();
            Box::pin(async move {
                events
                    .lock()
                    .expect("upgrade events mutex poisoned")
                    .push("before");
                next(invocation).await;
                events
                    .lock()
                    .expect("upgrade events mutex poisoned")
                    .push("after");
            })
        }));

        let invocation =
            |server_pair: &(WebUpgradeSocketIo, Arc<WebUpgradeSocket>)| WebUpgradeInvocation {
                request: WebAuthRequest {
                    headers: vec![],
                    method: Some("GET".into()),
                    url: "http://x/mux".into(),
                    transport: WebTransport::Upgrade,
                    signal: None,
                    socket_destroyed: false,
                },
                peer: None,
                socket: server_pair.1.clone(),
                head: vec![],
            };
        let pair = web_upgrade_socket_pair();
        server
            .dispatch_upgrade(route.clone(), invocation(&pair))
            .await;
        assert_eq!(
            *events.lock().expect("upgrade events mutex poisoned"),
            vec!["before", "handler", "after"]
        );

        // A later listener that does not delegate owns the exchange: the
        // protocol handler never runs, while the earlier listener still
        // completes its after-next cleanup exactly as the oracle waterfall does.
        let _veto = server.on_upgrade(Arc::new(|_invocation, _next| Box::pin(async {})));
        events
            .lock()
            .expect("upgrade events mutex poisoned")
            .clear();
        let pair = web_upgrade_socket_pair();
        server.dispatch_upgrade(route, invocation(&pair)).await;
        assert_eq!(
            *events.lock().expect("upgrade events mutex poisoned"),
            vec!["before", "after"]
        );
        middleware.dispose();
    }

    #[tokio::test]
    async fn listener_disposers_remove_their_own_hook_after_earlier_disposal() {
        let server = WebServer::new(config()).unwrap();
        let peer = WebPeer {
            id: "peer".into(),
            signal: CancellationToken::new(),
        };

        // Entry-url listeners are synchronous and make the positional-disposal
        // defect directly observable. Oracle disposers are identity based and
        // valid in any order.
        let first_entry = server.on_entry_url(Arc::new(|_, entries| {
            entries.push(WebEntryUrl {
                label: "first".into(),
                url: "http://first".into(),
                open: false,
            });
        }));
        let second_entry = server.on_entry_url(Arc::new(|_, entries| {
            entries.push(WebEntryUrl {
                label: "second".into(),
                url: "http://second".into(),
                open: false,
            });
        }));
        first_entry.dispose();
        second_entry.dispose();
        assert!(server.collect_entry_urls("http://x").is_empty());

        // The same independent-registration rule applies to asynchronous raw
        // index taps: disposal of the earlier tap must not strand the later one.
        let first_tap = server.tap_index(Arc::new(|html| format!("{html}<!--first-->")));
        let second_tap = server.tap_index(Arc::new(|html| format!("{html}<!--second-->")));
        first_tap.dispose();
        second_tap.dispose();
        assert_eq!(server.apply_index_taps("index").await.unwrap(), "index");

        // Authorization listeners are a bail chain. Once both registrations are
        // disposed a required route must fall back to the oracle's 503 denial,
        // not retain the later listener because its vector index shifted.
        let auth_peer = peer.clone();
        let first_auth = server.on_authorize(Arc::new(move |_, _| {
            Some(WebAdmission::allow(Some(auth_peer.clone())))
        }));
        let second_auth_peer = peer.clone();
        let second_auth = server.on_authorize(Arc::new(move |_, _| {
            Some(WebAdmission::allow(Some(second_auth_peer.clone())))
        }));
        first_auth.dispose();
        second_auth.dispose();
        let auth_request = WebAuthRequest {
            headers: vec![],
            method: Some("GET".into()),
            url: "http://x/".into(),
            transport: WebTransport::Http,
            signal: None,
            socket_destroyed: false,
        };
        assert!(matches!(
            server.authorize(&auth_request, &WebAuthenticationRule::default()),
            WebAdmission::Deny { status: 503 }
        ));

        // Request listeners delegate by returning None. Both disposals must
        // restore ordinary route dispatch rather than leaving the later veto.
        let first_request = server.on_request(Arc::new(|_| Box::pin(async { None })));
        let second_request = server.on_request(Arc::new(|_| {
            Box::pin(async { Some(WebResponse::empty(409)) })
        }));
        first_request.dispose();
        second_request.dispose();
        let response = server
            .serve_http(WebResourceRequest {
                method: "GET".into(),
                url: "http://x/missing".into(),
                headers: vec![],
                body: vec![],
                signal: None,
            })
            .await;
        assert_eq!(response.status, 404);
    }
}
