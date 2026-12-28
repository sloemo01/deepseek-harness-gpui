//! Worker projection owner for rc.3 plugin services that are thin wrappers
//! over a Remote namespace the desktop Host already serves.
//!
//! In rc.3 a service such as `ctx.workspaceController` is one class whose
//! methods carry `@Remote` decorators: plugins call the methods in-process and
//! the Web client calls the same methods over the Gateway. The desktop Host
//! serves those Remote namespaces natively (`apps/web/src/backend.rs`), so the
//! plugin side needs no second implementation. This module publishes the
//! service keys before activation and answers worker calls by invoking the
//! Host's own dispatcher as the owner Peer, exactly what an in-process rc.3
//! caller is.
//!
//! The dispatcher opens only after profile boot; calls that arrive earlier
//! park until [`RemoteServiceBridge::install_gateway`] runs, as rc.3 activates
//! plugins only after their services exist. A composition that never installs
//! one (a surface without a Remote dispatcher) fails each call after
//! [`GATEWAY_WAIT`] with `gateway/unavailable` instead of leaving it pending.
//!
//! Bridge transport contract (`remote/<op>`):
//! - `invoke` `{namespace, method, args}` returns the method's value;
//! - `stream/open` `{namespace, method, args}` returns `{streamId}`;
//! - `stream/next` `{streamId}` long-polls `{frames, done?, error?}`, each
//!   frame `{value}`, or `{}` for an item without a value;
//! - `stream/close` `{streamId}` ends the stream and cancels the method.
//!
//! Failures cross as the JSON text `{code, message, data}`, which the worker
//! turns back into an `Error` carrying `code` and `details`. Only the
//! namespaces in [`REMOTE_SERVICE_NAMESPACES`] are dispatched through the gateway.
//! Optional recovery calls are gated separately by the active native row.
//! `typertGateway/<op>` serves the plugins' own gateway; see [`gateway`].
//! The other way round, [`page_calls`] gives the app's page the Remote methods
//! that plugins offer.

mod gateway;
mod page_calls;
pub mod recovery;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime;
use dsh_api_gateway::units::u001::types::{CancelToken, InvokeRemoteRequest, PeerScope};
use dsh_api_gateway::units::u001::uplink::UplinkInbox;
use dsh_cordis::js_bridge::{JsHostServiceHandler, NodeJsBridge};
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_host_directory_picker::units::u011a::service::{DIRECTORY_PICKER_SERVICE_KEY, DirectoryPicker};
use dsh_prelude::futures::StreamExt;
use dsh_prelude::serde_json::{self, Map, Value, json};
use dsh_prelude::tokio;
use tokio::sync::mpsc;

/// Plugin service keys this bridge publishes, each with its Remote namespace.
pub const REMOTE_SERVICE_NAMESPACES: &[(&str, &str)] = &[
    ("workspaceController", "workspace"),
    ("settingsController", "settings"),
    ("credentialsController", "credentials"),
    ("directoryPickerController", "directoryPicker"),
    ("sessionStatus", "sessionStatus"),
    ("modelController", "models"),
    ("sessionSkillCatalog", "skills"),
    ("pluginRegistryProbe", "pluginRegistryProbe"),
    ("messageFeedback", "messageFeedback"),
    ("jobController", "job"),
    ("terminalController", "terminal"),
];

/// Remote methods the worker may call while blocked. Each runs in native code
/// that never waits for the worker.
const BLOCKING_METHODS: &[(&str, &str)] = &[("job", "kill"), ("terminal", "environment"), ("terminal", "list"),
    ("settings", "describe"), ("pluginManager", "listVersionExemptions")];

/// Single Remote methods a worker service calls without publishing its
/// namespace as a plugin service.
const SINGLE_METHODS: &[(&str, &str)] = &[("commands", "execute"), ("pluginManager", "listVersionExemptions"),
    ("agentPresets", "select")];

const PREFIX: &str = "remote/";
const TERMINALS: &str = "terminalController/";
const NO_TERMINALS: &str = "this DSH surface serves no terminals for plugins";

/// How long a call waits for the Host dispatcher before failing.
pub const GATEWAY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Upper bound on one pulled batch, by serialized bytes; a larger single frame
/// ships alone.
const STREAM_BATCH_BYTE_CAP: usize = 1024 * 1024;

type Frame = Result<Value, RemoteFailure>;

/// One open stream: frames pumped from the dispatcher, and the token that
/// cancels the method.
struct RemoteStream {
    frames: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<Frame>>>,
    cancel: CancelToken,
    /// Items a plugin sends to the method.
    uplink: Option<UplinkInbox>,
}

impl RemoteStream {
    fn stop(&self, reason: &str) {
        self.cancel.cancel(reason);
        if let Some(uplink) = &self.uplink {
            uplink.close();
        }
    }
}

/// Late-bound access to the Host dispatcher for plugin service projections.
pub struct RemoteServiceBridge {
    gateway: OnceLock<Arc<TypertGatewayRuntime>>,
    gateway_notify: tokio::sync::Notify,
    peer: PeerScope,
    terminals: OnceLock<Arc<dyn JsHostServiceHandler>>,
    gateway_wait: std::time::Duration,
    streams: Mutex<HashMap<String, RemoteStream>>,
    stream_counter: AtomicU64,
    /// Stop signals of running unary calls, by the worker's call id.
    calls: Mutex<HashMap<String, CancelToken>>,
    plugins: OnceLock<Arc<page_calls::PluginPageRemotes>>,
}

impl Default for RemoteServiceBridge {
    fn default() -> Self {
        Self {
            gateway: OnceLock::new(),
            gateway_notify: tokio::sync::Notify::new(),
            peer: PeerScope::owner(),
            terminals: OnceLock::new(),
            gateway_wait: GATEWAY_WAIT,
            streams: Mutex::new(HashMap::new()),
            stream_counter: AtomicU64::new(0),
            calls: Mutex::default(),
            plugins: OnceLock::new(),
        }
    }
}

impl RemoteServiceBridge {
    #[cfg(test)]
    fn with_gateway_wait(gateway_wait: std::time::Duration) -> Self {
        Self {
            gateway_wait,
            ..Self::default()
        }
    }

    /// Install the Host dispatcher once. False if one was already installed.
    pub fn install_gateway(&self, gateway: Arc<TypertGatewayRuntime>) -> bool {
        let installed = self.gateway.set(gateway).is_ok();
        if installed {
            self.gateway_notify.notify_waiters();
            self.attach_plugins();
        }
        installed
    }

    /// Let the app's page reach the Remote methods of plugins in `bridge`.
    pub fn serve_plugins(&self, bridge: &Arc<NodeJsBridge>) {
        let _ = self.plugins.set(Arc::new(page_calls::PluginPageRemotes(Arc::downgrade(bridge))));
        self.attach_plugins();
    }

    fn attach_plugins(&self) {
        if let (Some(gateway), Some(plugins)) = (self.gateway.get(), self.plugins.get()) {
            gateway.attach_plugins(plugins.clone());
        }
    }

    /// Install the owner of `terminalController/*` calls: the terminals a
    /// plugin opens for an Agent belong to the Host's own terminal controller.
    pub fn install_terminals(&self, terminals: Arc<dyn JsHostServiceHandler>) -> bool {
        self.terminals.set(terminals).is_ok()
    }

    async fn gateway_parked(&self) -> Result<Arc<TypertGatewayRuntime>, String> {
        let wait = async {
            loop {
                let notified = self.gateway_notify.notified();
                if let Some(gateway) = self.gateway.get() {
                    return gateway.clone();
                }
                notified.await;
            }
        };
        tokio::time::timeout(self.gateway_wait, wait).await.map_err(|_| {
            failure_text(&RemoteFailure::new(
                "gateway/unavailable",
                "This DSH surface serves no Remote dispatcher for plugin services",
            ))
        })
    }

    fn request(&self, params: &Value, signal: Option<CancelToken>) -> Result<InvokeRemoteRequest, String> {
        let namespace = params
            .get("namespace")
            .and_then(Value::as_str)
            .ok_or_else(|| "remote call requires namespace".to_owned())?;
        let single = SINGLE_METHODS.iter().any(|(ns, method)| *ns == namespace && params["method"] == *method);
        if !single && !REMOTE_SERVICE_NAMESPACES.iter().any(|(_, allowed)| *allowed == namespace) {
            return Err(failure_text(&RemoteFailure::new(
                "gateway/method-unknown",
                format!("Remote namespace {namespace} is not projected to plugins"),
            )));
        }
        let method = params
            .get("method")
            .and_then(Value::as_str)
            .ok_or_else(|| "remote call requires method".to_owned())?;
        let args = match params.get("args") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(args)) => args.clone(),
            Some(_) => return Err("remote call args must be an object".to_owned()),
        };
        Ok(InvokeRemoteRequest {
            namespace: namespace.to_owned(),
            method: method.to_owned(),
            args,
            uplink_window: None,
            peer: self.peer.clone(),
            signal,
        })
    }

    /// Invoke one unary method.
    pub async fn invoke(&self, params: Value) -> Result<Value, String> {
        let call_id = params["callId"].as_str().map(str::to_owned);
        let signal = call_id.as_ref().map(|_| CancelToken::new());
        let request = self.request(&params, signal.clone())?;
        if let Some((id, signal)) = call_id.clone().zip(signal) {
            self.calls.lock().unwrap().insert(id, signal);
        }
        let outcome = async {
            let gateway = self.gateway_parked().await?;
            gateway
                .dispatcher
                .invoke(request)
                .await
                .map_err(|failure| failure_text(&failure))
        }
        .await;
        if let Some(id) = call_id {
            self.calls.lock().unwrap().remove(&id);
        }
        outcome
    }

    fn cancel_call(&self, params: &Value) {
        let signal = params["callId"].as_str().and_then(|id| self.calls.lock().unwrap().remove(id));
        if let Some(signal) = signal {
            signal.cancel("the calling plugin aborted this call");
        }
    }

    /// Open one stream method; frames queue until pulled.
    pub async fn open_stream(&self, params: Value) -> Result<Value, String> {
        let cancel = CancelToken::new();
        let request = self.request(&params, Some(cancel.clone()))?;
        let gateway = self.gateway_parked().await?;
        let source = gateway
            .dispatcher
            .stream(request, None)
            .await
            .map_err(|failure| failure_text(&failure))?;
        self.relay(source, cancel, None)
    }

    fn relay(
        &self,
        mut source: impl dsh_prelude::futures::Stream<Item = Result<Option<Value>, RemoteFailure>>
            + Unpin + Send + 'static,
        cancel: CancelToken,
        uplink: Option<UplinkInbox>,
    ) -> Result<Value, String> {
        let (sender, receiver) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(item) = source.next().await {
                let ended = item.is_err();
                // An absent value is a real item (rc.3 yields `undefined`), so
                // each frame says whether it carries one.
                let frame = item.map(|value| match value {
                    Some(value) => json!({ "value": value }),
                    None => json!({}),
                });
                if sender.send(frame).is_err() || ended {
                    return;
                }
            }
        });
        let id = format!("remote-stream-{}", self.stream_counter.fetch_add(1, Ordering::SeqCst));
        self.streams.lock().unwrap().insert(
            id.clone(),
            RemoteStream {
                frames: Arc::new(tokio::sync::Mutex::new(receiver)),
                cancel,
                uplink,
            },
        );
        Ok(json!({ "streamId": id }))
    }

    /// Long-poll one batch: waits for a frame or the end, then drains what is
    /// ready within the byte cap.
    pub async fn stream_next(&self, stream_id: &str) -> Result<Value, String> {
        let Some(frames) = self
            .streams
            .lock()
            .unwrap()
            .get(stream_id)
            .map(|stream| Arc::clone(&stream.frames))
        else {
            return Ok(json!({ "frames": [], "done": true }));
        };
        let mut receiver = frames.lock().await;
        let mut batch = Vec::new();
        let mut bytes = 0usize;
        let mut next = receiver.recv().await;
        loop {
            match next {
                None => {
                    self.forget(stream_id);
                    return Ok(json!({ "frames": batch, "done": true }));
                }
                Some(Err(failure)) => {
                    self.forget(stream_id);
                    return Ok(json!({ "frames": batch, "error": failure_text(&failure) }));
                }
                Some(Ok(frame)) => {
                    bytes += frame.to_string().len();
                    batch.push(frame);
                }
            }
            if bytes >= STREAM_BATCH_BYTE_CAP {
                break;
            }
            match receiver.try_recv() {
                Ok(item) => next = Some(item),
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => next = None,
            }
        }
        Ok(json!({ "frames": batch, "done": false }))
    }

    fn forget(&self, stream_id: &str) {
        self.streams.lock().unwrap().remove(stream_id);
    }

    /// Close one stream and cancel its method. Idempotent.
    pub fn stream_close(&self, stream_id: &str) {
        if let Some(stream) = self.streams.lock().unwrap().remove(stream_id) {
            stream.stop("the plugin closed the stream");
        }
    }

    /// Close every stream, used when the owning worker exits or suspends.
    pub fn sweep_streams(&self) {
        for (_, stream) in self.streams.lock().unwrap().drain() {
            stream.stop("the plugin worker stopped");
        }
    }
}

fn failure_text(failure: &RemoteFailure) -> String {
    json!({ "code": failure.code, "message": failure.message, "data": failure.details }).to_string()
}

/// Host-side owner of `remote/*` worker calls.
pub struct RemoteServiceBridgeHandler {
    services: WeakServices,
    bridge: Arc<RemoteServiceBridge>,
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for RemoteServiceBridgeHandler {
    fn worker_exited(&self) {
        self.bridge.sweep_streams();
        if let Some(terminals) = self.bridge.terminals.get() {
            terminals.worker_exited();
        }
    }

    fn worker_suspended(&self) {
        self.bridge.sweep_streams();
        if let Some(terminals) = self.bridge.terminals.get() {
            terminals.worker_suspended();
        }
    }

    fn idle_pin(&self) -> Option<String> {
        self.bridge.terminals.get()?.idle_pin()
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service == "sessionAutoResume/current" {
            return Some(Ok(self.recovery(params).map_or(Value::Null, |row| row.marker.clone())));
        }
        if service.starts_with(TERMINALS) {
            return match self.bridge.terminals.get() {
                Some(terminals) => terminals.call_sync(service, params),
                None => Some(Err(NO_TERMINALS.to_owned())),
            };
        }
        if let Some(operation) = service.strip_prefix(gateway::PREFIX) {
            return self.bridge.read_gateway(operation).map(Ok);
        }
        if service != "remote/invoke" {
            return None;
        }
        if params["namespace"] == "sessionAutoResume" {
            return Some(self.recovery_decide(params));
        }
        let allowed = BLOCKING_METHODS
            .iter()
            .any(|(namespace, method)| params["namespace"] == *namespace && params["method"] == *method);
        if !allowed {
            return Some(Err("this Remote method cannot be called synchronously".to_owned()));
        }
        Some(match tokio::runtime::Handle::try_current() {
            Ok(runtime) => runtime.block_on(self.bridge.invoke(params.clone())),
            Err(error) => Err(error.to_string()),
        })
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service.starts_with(TERMINALS) {
            return match self.bridge.terminals.get() {
                Some(terminals) => terminals.call(service, params).await,
                None => Err(NO_TERMINALS.to_owned()),
            };
        }
        if let Some(operation) = service.strip_prefix(gateway::PREFIX) {
            return self.bridge.call_gateway(operation, &params).await.map(Some);
        }
        let Some(operation) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        let stream_id = || {
            params
                .get("streamId")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("{service} requires streamId"))
        };
        let result = match operation {
            "invoke" => self.bridge.invoke(params.clone()).await,
            "cancel" => {
                self.bridge.cancel_call(&params);
                Ok(Value::Null)
            }
            "stream/open" if params["namespace"] == "sessionAutoResume" => self.recovery_watch(&params),
            "stream/open" => self.bridge.open_stream(params.clone()).await,
            "stream/next" => self.bridge.stream_next(&stream_id()?).await,
            "stream/close" => {
                self.bridge.stream_close(&stream_id()?);
                Ok(Value::Null)
            }
            other => Err(format!("unknown remote operation {other}")),
        };
        result.map(Some)
    }
}

/// Answers `directoryPicker/capability` with the kind the composed picker
/// serves; its operations go through the `directoryPicker` Remote.
struct DirectoryPickerBridgeHandler(WeakServices);

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for DirectoryPickerBridgeHandler {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "directoryPicker/capability").then(|| {
            self.0
                .get::<DirectoryPicker>(DIRECTORY_PICKER_SERVICE_KEY)
                .map(|picker| json!(picker.capability().kind()))
                .ok_or_else(|| "the directory picker is not running".to_owned())
        })
    }
}

/// Tell running plugins about every service that starts after them. Keys
/// provided while a push is pending travel with it.
fn announce_services(ctx: &Context, bridge: &Arc<NodeJsBridge>) -> dsh_prelude::anyhow::Result<()> {
    let keys = Arc::new(Mutex::new(Vec::<String>::new()));
    let pending = Arc::new(AtomicBool::new(false));
    let bridge = Arc::downgrade(bridge);
    ctx.on_any_service(move |key| {
        keys.lock().unwrap().push(key.to_owned());
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        if pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let (keys, pending, bridge) = (keys.clone(), pending.clone(), bridge.clone());
        runtime.spawn(async move {
            pending.store(false, Ordering::SeqCst);
            // Every key so far: an earlier push is dropped while no worker runs.
            let names = json!(*keys.lock().unwrap());
            if let Some(bridge) = bridge.upgrade() {
                bridge.push_event("services/provided", names).await;
            }
        });
    })?;
    Ok(())
}

/// Activation provider publishing every key of [`REMOTE_SERVICE_NAMESPACES`]
/// and the `remote/*` handler before any profile row activates.
pub struct RemoteServiceBridgeProvider {
    pub bridge: Arc<NodeJsBridge>,
    pub service: Arc<RemoteServiceBridge>,
}

#[dsh_prelude::async_trait]
impl Plugin for RemoteServiceBridgeProvider {
    fn name(&self) -> &'static str {
        "remote-service-bridge"
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        for (key, _) in REMOTE_SERVICE_NAMESPACES {
            ctx.provide(key, self.service.clone())?;
        }
        self.service.serve_plugins(&self.bridge);
        self.bridge.add_host_service_handler(Arc::new(RemoteServiceBridgeHandler {
            bridge: self.service.clone(),
            services: ctx.weak_services(),
        }));
        self.bridge
            .add_host_service_handler(Arc::new(super::goals_bridge::GoalsBridgeHandler(
                ctx.weak_services(),
            )));
        self.bridge
            .add_host_service_handler(Arc::new(super::plan_factory::PlanModeHandler(
                ctx.weak_services(),
            )));
        self.bridge
            .add_host_service_handler(Arc::new(DirectoryPickerBridgeHandler(ctx.weak_services())));
        self.bridge
            .add_host_service_handler(Arc::new(super::connection_bridge::ConnectionBridgeHandler::new(
                ctx.weak_services(),
                &self.bridge,
            )));
        let plugins = Arc::new(super::connection_bridge::PluginShellEnv::new(&self.bridge));
        ctx.provide(super::connection_bridge::PLUGIN_SHELL_ENV_KEY, plugins.clone())?;
        self.bridge
            .add_host_service_handler(Arc::new(super::connection_bridge::ShellEnvBridgeHandler {
                services: ctx.weak_services(),
                plugins,
            }));
        announce_services(ctx, &self.bridge)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher;
    use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;

    fn bridge_over(dispatcher: TypertGatewayDispatcher) -> Arc<RemoteServiceBridge> {
        let bridge = Arc::new(RemoteServiceBridge::default());
        assert!(bridge.install_gateway(Arc::new(TypertGatewayRuntime::new(
            dispatcher,
            RemoteEventBroker::default(),
        ))));
        bridge
    }

    #[tokio::test]
    async fn a_namespace_outside_the_allowlist_is_refused_before_dispatch() {
        let bridge = bridge_over(TypertGatewayDispatcher::new());
        let error = bridge
            .invoke(json!({"namespace": "account", "method": "get", "args": {}}))
            .await
            .unwrap_err();
        let error: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(error["code"], "gateway/method-unknown");
    }

    #[tokio::test]
    async fn an_unknown_method_returns_the_dispatcher_failure_as_coded_text() {
        let bridge = bridge_over(TypertGatewayDispatcher::new());
        let error = bridge
            .invoke(json!({"namespace": "workspace", "method": "create", "args": {"request": {}}}))
            .await
            .unwrap_err();
        let error: Value = serde_json::from_str(&error).unwrap();
        assert!(error["code"].as_str().unwrap().starts_with("gateway/"), "{error}");
        assert!(error["message"].is_string());
    }

    #[tokio::test]
    async fn a_call_without_a_dispatcher_fails_after_the_wait() {
        let bridge = RemoteServiceBridge::with_gateway_wait(std::time::Duration::from_millis(20));
        let error = bridge
            .invoke(json!({"namespace": "workspace", "method": "create", "args": {}}))
            .await
            .unwrap_err();
        let error: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(error["code"], "gateway/unavailable");
    }

    #[tokio::test]
    async fn an_unknown_stream_reads_as_done() {
        let bridge = bridge_over(TypertGatewayDispatcher::new());
        assert_eq!(
            bridge.stream_next("remote-stream-9").await.unwrap(),
            json!({"frames": [], "done": true})
        );
        bridge.stream_close("remote-stream-9");
    }
}
