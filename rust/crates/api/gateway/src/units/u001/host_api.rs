//! Carrier-facing composition of dynamic dispatch and Gateway-owned streams.
//!
//! `TypertGatewayRuntime` is the native equivalent of the public `TypertGateway`
//! surface: unary invocation, logical stream opening, `$events` routing, and
//! carrier-safe failure projection. HTTP envelope emission and upgrade admission
//! remain owned by the connection/webserver migration units.

use crate::units::u001::error::RemoteFailure;
use crate::units::u001::gateway::TypertGatewayDispatcher;
use crate::units::u001::host_events::RemoteEventBroker;
use crate::units::u001::protocol::{REMOTE_EVENT_RESULT_ENDPOINT, REMOTE_EVENT_STREAM_ENDPOINT};
use crate::units::u001::types::{
    CancelToken, InvokeRemoteRequest, JsonObject, PeerScope, PendingRemoteEventInfo, PrincipalKind,
    RemoteUplinkWindow,
};
use crate::units::u001::uplink::UplinkInbox;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Weak};
use tokio::sync::watch;

/// Result of a carrier unary call before the Connection envelope is emitted.
#[derive(Clone, Debug, PartialEq)]
pub enum CarrierUnaryResult {
    /// A present JSON value, with byte positions represented by null metadata placeholders.
    Value {
        /// JSON metadata value.
        value: Value,
        /// Canonical Connection multipart attachment rows.
        attachments: Vec<crate::unary::RpcAttachment>,
    },
    /// The business method returned the native equivalent of `undefined`; the
    /// Connection envelope omits the optional `value` field for this case.
    Absent,
}

type Items = BoxStream<'static, Result<Option<Value>, RemoteFailure>>;

/// Endpoints of the app that plugins answer in its place, with who does.
pub type StandIns = HashMap<String, String>;

/// Remote methods that live outside the dispatcher: those of plugins. The set
/// changes while the app runs.
#[async_trait]
pub trait PluginRemotes: Send + Sync {
    /// Whether a plugin offers `endpoint`, or withdrew its strict definition.
    fn claims(&self, endpoint: &str) -> bool;

    /// The app's own endpoints that a plugin took over.
    fn stand_ins(&self) -> Option<watch::Receiver<StandIns>> {
        None
    }

    /// Invoke one unary method.
    async fn invoke(
        &self,
        request: InvokeRemoteRequest,
    ) -> Result<CarrierUnaryResult, RemoteFailure>;

    /// Open one stream method.
    async fn stream(
        &self,
        request: InvokeRemoteRequest,
        uplink: UplinkInbox,
    ) -> Result<Items, RemoteFailure>;
}

struct Plugins {
    remotes: Arc<dyn PluginRemotes>,
    stand_ins: Option<watch::Receiver<StandIns>>,
    /// For streams that outlive the call that opened them.
    runtime: Weak<TypertGatewayRuntime>,
}

/// Combined Host dispatcher consumed by WebSocket and in-process carriers.
pub struct TypertGatewayRuntime {
    /// Dynamic Remote-method dispatcher.
    pub dispatcher: TypertGatewayDispatcher,
    /// Forwarded-event broker.
    pub events: RemoteEventBroker,
    plugins: OnceLock<Plugins>,
}

impl TypertGatewayRuntime {
    /// Construct a runtime from its two behavior owners.
    pub fn new(dispatcher: TypertGatewayDispatcher, events: RemoteEventBroker) -> Self {
        Self {
            dispatcher,
            events,
            plugins: OnceLock::new(),
        }
    }

    /// Let carriers reach the Remote methods of plugins too. False if they already can.
    pub fn attach_plugins(self: &Arc<Self>, remotes: Arc<dyn PluginRemotes>) -> bool {
        let stand_ins = remotes.stand_ins();
        self.plugins.set(Plugins { remotes, stand_ins, runtime: Arc::downgrade(self) }).is_ok()
    }

    /// Whether only a plugin answers `endpoint`. A method of the app comes first.
    pub fn claims_plugin_endpoint(&self, endpoint: &str) -> bool {
        self.plugin_owner(endpoint).is_some()
    }

    /// Whether the app serves `endpoint` only as a stream.
    pub fn streams_endpoint(&self, endpoint: &str) -> bool {
        self.dispatcher.streams_endpoint(endpoint)
    }

    fn plugin_owner(&self, endpoint: &str) -> Option<&Arc<dyn PluginRemotes>> {
        let plugins = &self.plugins.get()?.remotes;
        let events = [REMOTE_EVENT_STREAM_ENDPOINT, REMOTE_EVENT_RESULT_ENDPOINT];
        (!events.contains(&endpoint)
            && !self.dispatcher.claims_endpoint(endpoint)
            && plugins.claims(endpoint))
        .then_some(plugins)
    }

    /// Where a plugin may answer this call in place of the app. A plugin hands
    /// a guest's call on to the app, so it goes there at once.
    fn shared(&self, request: &InvokeRemoteRequest) -> Option<(&Plugins, &watch::Receiver<StandIns>)> {
        let plugins = self.plugins.get()?;
        let stand_ins = plugins.stand_ins.as_ref()?;
        (request.peer.principal.kind == PrincipalKind::Owner).then_some((plugins, stand_ins))
    }

    /// Returns when a plugin takes `endpoint` over.
    pub async fn taken_over(&self, endpoint: &str) {
        let stand_ins = self.plugins.get().and_then(|plugins| plugins.stand_ins.clone());
        if let Some(mut stand_ins) = stand_ins
            && stand_ins.wait_for(|now| now.contains_key(endpoint)).await.is_ok()
        {
            return;
        }
        std::future::pending().await
    }

    async fn open_shared(
        &self,
        plugins: &Plugins,
        stand_ins: &watch::Receiver<StandIns>,
        request: InvokeRemoteRequest,
        uplink: UplinkInbox,
    ) -> Result<SharedStream, RemoteFailure> {
        let endpoint = request.endpoint();
        let owner = stand_ins.borrow().get(&endpoint).cloned();
        let taken = match owner {
            Some(_) => answered(&endpoint, plugins.remotes.stream(request.clone(), uplink.clone()).await),
            None => None,
        };
        let stream = match taken {
            Some(stream) => stream?,
            None => self.dispatcher.stream(request.clone(), Some(uplink.clone())).await?,
        };
        Ok(SharedStream { runtime: plugins.runtime.clone(), stand_ins: stand_ins.clone(), request, uplink, owner, stream, begun: false })
    }

    /// Whether this endpoint is claimed by a live/withdrawn definition or the Gateway itself.
    pub fn claims_endpoint(&self, endpoint: &str) -> bool {
        self.dispatcher.claims_endpoint(endpoint)
    }

    /// Whether an answering owner event stream is live.
    pub fn has_live_client(&self) -> bool {
        self.events.has_live_client()
    }

    /// Detached metadata for unsettled forwarded events.
    pub fn pending_remote_events(&self) -> Vec<PendingRemoteEventInfo> {
        self.events.pending_remote_events()
    }

    /// Invoke one unary carrier request. `$events/result` is Gateway-internal and
    /// returns an absent value exactly like the TypeScript `undefined` result.
    pub async fn invoke_carrier(
        &self,
        endpoint: &str,
        payload: &Value,
        peer: PeerScope,
        signal: CancelToken,
    ) -> Result<CarrierUnaryResult, RemoteFailure> {
        if endpoint == REMOTE_EVENT_RESULT_ENDPOINT {
            self.events.dispatch_event_result(payload, &peer)?;
            return Ok(CarrierUnaryResult::Absent);
        }
        let request = remote_request(endpoint, payload, peer, Some(signal), None)?;
        if let Some(plugins) = self.plugin_owner(endpoint) {
            require_owner(&request)?;
            return plugins.invoke(request).await;
        }
        if let Some((plugins, stand_ins)) = self.shared(&request) {
            let taken = stand_ins.borrow().contains_key(endpoint);
            if taken && let Some(result) = answered(endpoint, plugins.remotes.invoke(request.clone()).await) {
                return result;
            }
        }
        let (value, attachments, codec) = self
            .dispatcher
            .invoke_binary_with_result_codec(request)
            .await?;
        if codec.is_undefined(&value) {
            if !attachments.is_empty() {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "void Remote results cannot carry byte attachments",
                ));
            }
            return Ok(CarrierUnaryResult::Absent);
        }
        let encoded = codec
            .encode(value)
            .map_err(|message| RemoteFailure::new("gateway/internal", message))?;
        crate::unary::validate_attachment_placeholders(&encoded, &attachments)
            .map_err(|message| RemoteFailure::new("gateway/internal", message))?;
        Ok(CarrierUnaryResult::Value {
            value: encoded,
            attachments,
        })
    }

    /// Open one logical stream. `$events` is broker-owned; every other endpoint
    /// is dispatched as a Remote stream method.
    pub async fn open_wire_stream(
        &self,
        endpoint: &str,
        payload: &Value,
        uplink: UplinkInbox,
        peer: PeerScope,
        signal: CancelToken,
        uplink_window: Option<RemoteUplinkWindow>,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        if endpoint == REMOTE_EVENT_STREAM_ENDPOINT {
            // Gateway-owned event streams read no uplink. Closing it immediately
            // mirrors `releaseUplink`: later client items are dropped rather than buffered.
            uplink.close();
            let stream = self.events.open_remote_events(payload, peer, signal)?;
            return Ok(stream.map(|value| Ok(Some(value))).boxed());
        }
        let request = remote_request(endpoint, payload, peer, Some(signal), uplink_window)?;
        if let Some(plugins) = self.plugin_owner(endpoint) {
            require_owner(&request)?;
            return plugins.stream(request, uplink).await;
        }
        let Some((plugins, stand_ins)) = self.shared(&request) else {
            return self.dispatcher.stream(request, Some(uplink)).await;
        };
        let shared = self.open_shared(plugins, stand_ins, request, uplink).await?;
        Ok(stream::unfold(Some(shared), |shared| async move {
            let mut shared = shared?;
            let item = shared.next().await?;
            let more = item.is_ok().then_some(shared);
            Some((item, more))
        })
        .boxed())
    }

    /// Convert any stream/open failure to the stable carrier shape. Structured
    /// failures already use that shape in native Rust and pass through unchanged.
    pub fn failure(error: &RemoteFailure) -> RemoteFailure {
        error.clone()
    }
}

#[async_trait]
impl crate::units::u001::stream_server::RemoteStreamOpener for TypertGatewayRuntime {
    async fn open(
        &self,
        endpoint: String,
        payload: Value,
        uplink: UplinkInbox,
        peer: PeerScope,
        control: CancelToken,
        window: RemoteUplinkWindow,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        self.open_wire_stream(&endpoint, &payload, uplink, peer, control, Some(window))
            .await
    }
}

/// `None` if the plugin had ended, and no method ran. The app answers then. A
/// method that ran may fail with the same code, of another endpoint it asked.
fn answered<T>(endpoint: &str, result: Result<T, RemoteFailure>) -> Option<Result<T, RemoteFailure>> {
    let nobody = |failure: &RemoteFailure| {
        ["gateway/invocation-unavailable", "gateway/definition-unavailable"].contains(&failure.code.as_str())
            && failure.details.get("endpoint").and_then(Value::as_str) == Some(endpoint)
    };
    let ran = !matches!(&result, Err(failure) if nobody(failure));
    ran.then_some(result)
}

/// An open stream of the app's own endpoint. A plugin can take the endpoint
/// over, or end, in the meantime. The client opens a stream anew that ended
/// after its first item; before that item, it is opened anew here.
struct SharedStream {
    runtime: Weak<TypertGatewayRuntime>,
    stand_ins: watch::Receiver<StandIns>,
    request: InvokeRemoteRequest,
    uplink: UplinkInbox,
    owner: Option<String>,
    stream: Items,
    begun: bool,
}

impl SharedStream {
    async fn next(&mut self) -> Option<Result<Option<Value>, RemoteFailure>> {
        loop {
            let (endpoint, owner) = (self.request.endpoint(), self.owner.as_ref());
            let moved = async {
                if self.stand_ins.wait_for(|now| now.get(&endpoint) != owner).await.is_err() {
                    std::future::pending::<()>().await;
                }
            };
            tokio::select! {
                biased;
                () = moved => {}
                item = self.stream.next() => {
                    self.begun = true;
                    return item;
                }
            }
            let runtime = self.runtime.upgrade().filter(|_| !self.begun)?;
            let (plugins, stand_ins) = runtime.shared(&self.request)?;
            match runtime.open_shared(plugins, stand_ins, self.request.clone(), self.uplink.clone()).await {
                Ok(anew) => *self = anew,
                Err(failure) => return Some(Err(failure)),
            }
        }
    }
}

/// No plugin policy exists natively, so a guest reaches no plugin.
fn require_owner(request: &InvokeRemoteRequest) -> Result<(), RemoteFailure> {
    if request.peer.principal.kind == PrincipalKind::Owner {
        return Ok(());
    }
    let endpoint = request.endpoint();
    let mut details = JsonObject::new();
    details.insert("action".to_owned(), Value::String(endpoint.clone()));
    details.insert("reason".to_owned(), Value::String("no-allow".to_owned()));
    let message = format!("remote access: {endpoint}: access denied (no-allow)");
    Err(RemoteFailure::with_details(
        "remote-access/denied",
        message,
        details,
    ))
}

/// Decode the universal `{ "args": { ... } }` Remote payload and endpoint.
pub fn remote_request(
    endpoint: &str,
    payload: &Value,
    peer: PeerScope,
    signal: Option<CancelToken>,
    uplink_window: Option<RemoteUplinkWindow>,
) -> Result<InvokeRemoteRequest, RemoteFailure> {
    if peer.signal.is_cancelled() {
        let mut details = dsh_prelude::serde_json::Map::new();
        details.insert("endpoint".to_owned(), Value::String(endpoint.to_owned()));
        return Err(RemoteFailure::with_details(
            "gateway/peer-disposed",
            format!("typert gateway: {endpoint}: the calling Peer has been disposed"),
            details,
        ));
    }
    let segments = endpoint.split('/').collect::<Vec<_>>();
    if segments.len() != 2 || segments[0].is_empty() || segments[1].is_empty() {
        return Err(RemoteFailure::new(
            "gateway/internal",
            format!("invalid Remote endpoint {endpoint:?}"),
        ));
    }
    let args = payload
        .as_object()
        .filter(|object| object.len() == 1)
        .and_then(|object| object.get("args"))
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| {
            RemoteFailure::new(
                "gateway/internal",
                "Remote payload must contain exactly one plain-object args field",
            )
        })?;
    Ok(InvokeRemoteRequest {
        namespace: segments[0].to_owned(),
        method: segments[1].to_owned(),
        args: args as JsonObject,
        uplink_window,
        peer,
        signal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u001::gateway::{GatewayInvocation, RegisteredRemoteMethod, RemoteMethodHandler};
    use crate::units::u001::types::{
        Interactions, InvocationDescriptor, InvocationReceiver, Principal, RemoteMethodMode, TypertCodec,
    };
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Both sides say who they are. A stream says so when it may, then waits.
    struct Side(&'static str, watch::Receiver<bool>);

    impl Side {
        fn items(&self) -> Items {
            let (name, mut speaks) = (self.0, self.1.clone());
            let first = async move {
                let _ = speaks.wait_for(|speaks| *speaks).await;
                Ok(Some(json!(name)))
            };
            stream::once(first).chain(stream::pending()).boxed()
        }
    }

    #[async_trait]
    impl RemoteMethodHandler for Side {
        async fn invoke(&self, _: Vec<Value>, _: Arc<GatewayInvocation>) -> Result<Value, RemoteFailure> {
            Ok(json!(self.0))
        }

        async fn open_stream(&self, _: Vec<Value>, _: Arc<GatewayInvocation>) -> Result<Items, RemoteFailure> {
            Ok(self.items())
        }
    }

    struct Plugin {
        side: Side,
        stand_ins: watch::Receiver<StandIns>,
        asked: AtomicUsize,
        refuses: OnceLock<(&'static str, &'static str)>,
    }

    impl Plugin {
        fn asked(&self, request: &InvokeRemoteRequest) -> Result<(), RemoteFailure> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            self.refuses.get().map_or(Ok(()), |(code, method)| {
                let details = [("endpoint".to_owned(), json!(format!("{}/{method}", request.namespace)))].into_iter().collect();
                Err(RemoteFailure::with_details(*code, "refused", details))
            })
        }
    }

    #[async_trait]
    impl PluginRemotes for Plugin {
        fn claims(&self, _: &str) -> bool {
            false
        }

        fn stand_ins(&self) -> Option<watch::Receiver<StandIns>> {
            Some(self.stand_ins.clone())
        }

        async fn invoke(&self, request: InvokeRemoteRequest) -> Result<CarrierUnaryResult, RemoteFailure> {
            self.asked(&request)?;
            Ok(CarrierUnaryResult::Value { value: json!(self.side.0), attachments: Vec::new() })
        }

        async fn stream(&self, request: InvokeRemoteRequest, _: UplinkInbox) -> Result<Items, RemoteFailure> {
            self.asked(&request)?;
            Ok(self.side.items())
        }
    }

    struct Fixture {
        gateway: Arc<TypertGatewayRuntime>,
        plugin: Arc<Plugin>,
        stand_ins: watch::Sender<StandIns>,
        plugin_speaks: watch::Sender<bool>,
    }

    impl Fixture {
        fn new() -> Self {
            let mut dispatcher = TypertGatewayDispatcher::new();
            for (method, mode) in [("list", None), ("follow", Some(RemoteMethodMode::Stream))] {
                dispatcher.register(RegisteredRemoteMethod {
                    descriptor: InvocationDescriptor {
                        id: format!("chat/{method}"),
                        service: "chat".to_owned(),
                        namespace: "chat".to_owned(),
                        method: method.to_owned(),
                        implementation: None,
                        mode,
                        invocation: InvocationReceiver::Direct,
                        parameters: Vec::new(),
                        uplink: None,
                        cancellation: false,
                        result: TypertCodec::SrcJson,
                        scope: None,
                    },
                    resources: Vec::new(),
                    handler: Arc::new(Side("app", watch::channel(true).1)),
                });
            }
            let gateway = Arc::new(TypertGatewayRuntime::new(dispatcher, RemoteEventBroker::new(None)));
            let (stand_ins, now) = watch::channel(StandIns::new());
            let (plugin_speaks, speaks) = watch::channel(true);
            let plugin = Arc::new(Plugin {
                side: Side("plugin", speaks),
                stand_ins: now,
                asked: AtomicUsize::new(0),
                refuses: OnceLock::new(),
            });
            assert!(gateway.attach_plugins(plugin.clone()));
            Self { gateway, plugin, stand_ins, plugin_speaks }
        }

        fn owned_by(&self, owner: Option<&str>) {
            let entry = |endpoint: &str| Some((endpoint.to_owned(), owner?.to_owned()));
            self.stand_ins.send_replace(["chat/list", "chat/follow"].into_iter().filter_map(entry).collect());
        }

        async fn list(&self, peer: PeerScope) -> Result<Value, RemoteFailure> {
            match self.gateway.invoke_carrier("chat/list", &json!({ "args": {} }), peer, CancelToken::new()).await? {
                CarrierUnaryResult::Value { value, .. } => Ok(value),
                CarrierUnaryResult::Absent => Ok(Value::Null),
            }
        }

        async fn follow(&self) -> Items {
            let uplink = UplinkInbox::new(1024, "chat/follow", CancelToken::new(), |_| {});
            let payload = json!({ "args": {} });
            self.gateway
                .open_wire_stream("chat/follow", &payload, uplink, PeerScope::owner(), CancelToken::new(), None)
                .await
                .unwrap()
        }
    }

    async fn next(items: &mut Items) -> Option<Value> {
        let item = tokio::time::timeout(std::time::Duration::from_secs(5), items.next()).await;
        item.expect("the stream does not hang").map(|item| item.unwrap().unwrap())
    }

    #[tokio::test]
    async fn a_plugin_answers_the_owner_for_the_app_while_it_stands_in() {
        let f = Fixture::new();
        assert_eq!(f.list(PeerScope::owner()).await.unwrap(), "app");
        assert_eq!(f.plugin.asked.load(Ordering::SeqCst), 0);
        f.owned_by(Some("one"));
        assert_eq!(f.list(PeerScope::owner()).await.unwrap(), "plugin");
        let principal = Principal { kind: PrincipalKind::Guest, id: None };
        let guest = PeerScope::with_id("guest", principal, Interactions::None, CancelToken::new());
        assert!(f.list(guest).await.is_err_and(|error| error.code == "remote-access/denied"));
        assert_eq!(f.plugin.asked.load(Ordering::SeqCst), 1);
        f.owned_by(None);
        assert_eq!(f.list(PeerScope::owner()).await.unwrap(), "app");

        // It may have ended a moment ago. Any other failure is its answer.
        let nobody = "gateway/invocation-unavailable";
        for (code, method, own) in [(nobody, "list", false), (nobody, "other", true), ("mine/gone", "list", true)] {
            let f = Fixture::new();
            f.owned_by(Some("one"));
            f.plugin.refuses.set((code, method)).unwrap();
            let answer = f.list(PeerScope::owner()).await;
            if own {
                assert_eq!(answer.unwrap_err().code, code);
            } else {
                assert_eq!(answer.unwrap(), "app");
            }
        }
        let f = Fixture::new();
        f.owned_by(Some("one"));
        f.plugin.refuses.set((nobody, "follow")).unwrap();
        assert_eq!(next(&mut f.follow().await).await.unwrap(), "app");
    }

    #[tokio::test]
    async fn a_stream_ends_when_another_side_takes_its_endpoint() {
        let f = Fixture::new();
        let mut app = f.follow().await;
        assert_eq!(next(&mut app).await.unwrap(), "app");
        f.owned_by(Some("one"));
        f.gateway.taken_over("chat/follow").await;
        assert_eq!(next(&mut app).await, None);
        let mut plugin = f.follow().await;
        assert_eq!(next(&mut plugin).await.unwrap(), "plugin");
        f.owned_by(Some("two"));
        assert_eq!(next(&mut plugin).await, None);

        // Without a first item its client would give up, so it goes on here.
        f.plugin_speaks.send_replace(false);
        let mut waiting = f.follow().await;
        let other = tokio::time::timeout(std::time::Duration::from_millis(20), waiting.next()).await;
        assert!(other.is_err());
        f.owned_by(None);
        assert_eq!(next(&mut waiting).await.unwrap(), "app");
    }
}
