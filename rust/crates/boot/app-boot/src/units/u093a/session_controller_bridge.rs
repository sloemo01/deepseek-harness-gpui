//! Worker projection owner for the oracle `ctx.sessionController` service.
//!
//! The browser/desktop backend owns the canonical cold Session operations,
//! but it opens only after profile boot. This module therefore publishes a
//! small native service object before activation (enough for Cordis injection
//! and for the worker bridge to know that the service exists), answers worker
//! projection calls through a late-bound backend facade, and reports a clear
//! temporary failure while the backend is still being composed.
//!
//! Only the fork-tree operations needed by host-side plugins are projected
//! here: `list`, `projections`, and `rename`. In particular `inspect` is not
//! part of the oracle `sessionController` API and must remain an unknown
//! operation.
//!
//! Bridge transport contract: the worker sends the operation request object
//! directly as `params` (`{"sessionId","title"}` for rename, `{"sessionId"}`
//! for projections, and the reserved list request object for list). The
//! oracle cancellation signal cannot cross the JSON transport; cancellation
//! remains worker-local, as it is for the other host-service projections.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dsh_api_session_controller::units::u003::remote::CancelToken;
use dsh_api_session_controller::units::u003::wire::{
    SessionAttachmentRequest, SessionCancelRequest, SessionCreateRequest, SessionForkRequest,
    SessionPageRequest, SessionProjectionsRequest, SessionPromptRequest, SessionRenameRequest,
    SessionSearchRequest, SessionSelectModelRequest, SessionStateRequest, SessionUpdateQueueRequest,
    SessionWaitRequest,
};
use dsh_cordis::js_bridge::{JsHostServiceHandler, NodeJsBridge};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::serde_json::{self, Value};

/// Cordis service key consumed by oracle plugins as `ctx.sessionController`.
pub const SESSION_CONTROLLER_SERVICE_KEY: &str = "sessionController";

const PREFIX: &str = "sessionController/";

/// Upper bound on one pulled batch. Batches cap by bytes, never frame count:
/// a `follow` opening snapshot can be megabytes on one frame, and such a
/// frame always ships alone, exactly matching the oracle transport where one
/// iteration yields one value regardless of size.
const STREAM_BATCH_BYTE_CAP: usize = 1024 * 1024;

/// One host-side stream: an unbounded frame queue with a terminal state,
/// mirroring the oracle's unbounded `ControlQueue` semantics. Frames are
/// never dropped silently; a worker that stops pulling simply leaves the
/// queue growing until it closes or the worker exit sweep runs.
pub struct StreamEntry {
    state: Mutex<StreamEntryState>,
    notify: tokio::sync::Notify,
    close_token: CancelToken,
}

struct StreamEntryState {
    frames: VecDeque<Value>,
    terminal: Option<Result<(), String>>,
}

impl StreamEntry {
    fn new() -> Self {
        Self {
            state: Mutex::new(StreamEntryState {
                frames: VecDeque::new(),
                terminal: None,
            }),
            notify: tokio::sync::Notify::new(),
            close_token: CancelToken::new(),
        }
    }
}

/// Producing end handed to the backend when it opens a stream. The pump the
/// backend spawns pushes frames and settles exactly one terminal state.
pub struct StreamSink {
    entry: Arc<StreamEntry>,
}

impl StreamSink {
    pub fn push(&self, frame: Value) {
        let mut state = self.entry.state.lock().unwrap();
        if state.terminal.is_some() {
            return;
        }
        state.frames.push_back(frame);
        drop(state);
        self.entry.notify.notify_one();
    }

    pub fn end(&self) {
        self.settle(Ok(()));
    }

    pub fn error(&self, text: String) {
        self.settle(Err(text));
    }

    fn settle(&self, outcome: Result<(), String>) {
        let mut state = self.entry.state.lock().unwrap();
        if state.terminal.is_some() {
            return;
        }
        state.terminal = Some(outcome);
        drop(state);
        self.entry.notify.notify_waiters();
    }

    /// Cancelled when the worker closes the stream; backend pumps must stop.
    pub fn close_token(&self) -> CancelToken {
        self.entry.close_token.clone()
    }
}

/// Narrow canonical backend surface used by the worker projection.
///
/// Implementations must return exactly the JSON values the corresponding
/// BrowserBackend Remote methods produce. Inputs are decoded once at the
/// bridge boundary so implementors share the canonical wire types rather
/// than a parallel argument vocabulary.
#[dsh_prelude::async_trait]
pub trait SessionControllerBackend: Send + Sync {
    async fn list(&self) -> Result<Value, String>;

    async fn projections(&self, request: SessionProjectionsRequest) -> Result<Value, String>;

    async fn rename(&self, request: SessionRenameRequest) -> Result<Value, String>;

    async fn prompt(&self, request: SessionPromptRequest) -> Result<Value, String>;

    async fn cancel(&self, request: SessionCancelRequest) -> Result<Value, String>;

    async fn fork(&self, request: SessionForkRequest) -> Result<Value, String>;

    async fn create(&self, request: SessionCreateRequest) -> Result<Value, String>;

    /// One step of a plugin's `forkSession`: `forkSource`, `forkSession` or `forkPublish`.
    async fn fork_step(&self, step: &str, _request: Value) -> Result<Value, String> {
        Err(format!("sessionController {step} is not yet composed"))
    }

    async fn select_model(&self, request: SessionSelectModelRequest) -> Result<Value, String>;

    async fn search(&self, request: SessionSearchRequest) -> Result<Value, String>;

    async fn attachment(&self, request: SessionAttachmentRequest) -> Result<Value, String>;

    async fn update_queue(&self, request: SessionUpdateQueueRequest) -> Result<Value, String>;

    async fn page(&self, request: SessionPageRequest) -> Result<Value, String>;

    async fn events(&self, request: SessionPageRequest) -> Result<Value, String>;

    async fn model_catalog(&self) -> Result<Value, String>;

    /// Select the first available account model when no provider API key is
    /// configured; the oracle retains the existing default otherwise.
    async fn initialize_default_model(&self) -> Result<Value, String>;

    /// Resolve or resume one ordinary Session. The oracle returns a tagged
    /// result rather than throwing, so the success value is either
    /// `{"agent": facts}` or `{"error": {code, message, details}}`.
    async fn resolve_agent(&self, session_id: String) -> Result<Value, String>;

    async fn state(&self, request: SessionStateRequest) -> Result<Value, String>;

    async fn wait(&self, request: SessionWaitRequest) -> Result<Value, String>;

    /// Open one streaming operation, pumping frames into `sink` until the
    /// stream ends, errors, or the sink's close token cancels. Validation
    /// failures surface as the returned error so they reject the worker's
    /// first pull, exactly as the oracle's async generators reject the first
    /// `next()`.
    async fn open_stream(
        &self,
        operation: &str,
        request: Value,
        sink: StreamSink,
    ) -> Result<(), String>;
}

/// Native `sessionController` service object published before activation.
///
/// This is deliberately a Rust marker/bridge object rather than a serialized
/// `JsServiceValue`: only its presence crosses into worker evaluation scopes,
/// so worker code cannot mistake it for a methodless plain-object service.
/// The backend slot is nonblocking and late-bound; installing it is a single
/// atomic publication and calls never hold a lock across `.await`.
#[derive(Default)]
pub struct SessionControllerBridgeService {
    backend: OnceLock<Arc<dyn SessionControllerBackend>>,
    backend_notify: tokio::sync::Notify,
    streams: Mutex<HashMap<String, Arc<StreamEntry>>>,
    stream_counter: AtomicU64,
}

impl SessionControllerBridgeService {
    /// Install the backend exactly once. The boolean is false if another
    /// backend was already installed; the losing adapter is dropped.
    pub fn install_backend(&self, backend: Arc<dyn SessionControllerBackend>) -> bool {
        let installed = self.backend.set(backend).is_ok();
        if installed {
            self.backend_notify.notify_waiters();
        }
        installed
    }

    pub fn backend_installed(&self) -> bool {
        self.backend.get().is_some()
    }

    /// The oracle activates plugins only after its services exist, so a
    /// worker call can never arrive before the backend. The native boot
    /// publishes the bridge earlier; parking the call until installation
    /// reproduces the oracle ordering exactly instead of surfacing a window
    /// the oracle does not have. The notify future is registered before the
    /// second lookup so an installation between them cannot be missed.
    async fn backend_parked(&self) -> Arc<dyn SessionControllerBackend> {
        loop {
            let notified = self.backend_notify.notified();
            if let Some(backend) = self.backend.get() {
                return backend.clone();
            }
            notified.await;
        }
    }

    pub async fn list(&self) -> Result<Value, String> {
        self.backend_parked().await.list().await
    }

    pub async fn projections(&self, request: SessionProjectionsRequest) -> Result<Value, String> {
        self.backend_parked().await.projections(request).await
    }

    pub async fn rename(&self, request: SessionRenameRequest) -> Result<Value, String> {
        self.backend_parked().await.rename(request).await
    }

    pub async fn prompt(&self, request: SessionPromptRequest) -> Result<Value, String> {
        self.backend_parked().await.prompt(request).await
    }

    pub async fn cancel(&self, request: SessionCancelRequest) -> Result<Value, String> {
        self.backend_parked().await.cancel(request).await
    }

    pub async fn fork(&self, request: SessionForkRequest) -> Result<Value, String> {
        self.backend_parked().await.fork(request).await
    }

    pub async fn create(&self, request: SessionCreateRequest) -> Result<Value, String> {
        self.backend_parked().await.create(request).await
    }

    pub async fn fork_step(&self, step: &str, request: Value) -> Result<Value, String> {
        self.backend_parked().await.fork_step(step, request).await
    }

    pub async fn select_model(&self, request: SessionSelectModelRequest) -> Result<Value, String> {
        self.backend_parked().await.select_model(request).await
    }

    pub async fn search(&self, request: SessionSearchRequest) -> Result<Value, String> {
        self.backend_parked().await.search(request).await
    }

    pub async fn attachment(&self, request: SessionAttachmentRequest) -> Result<Value, String> {
        self.backend_parked().await.attachment(request).await
    }

    pub async fn update_queue(&self, request: SessionUpdateQueueRequest) -> Result<Value, String> {
        self.backend_parked().await.update_queue(request).await
    }

    pub async fn page(&self, request: SessionPageRequest) -> Result<Value, String> {
        self.backend_parked().await.page(request).await
    }

    pub async fn events(&self, request: SessionPageRequest) -> Result<Value, String> {
        self.backend_parked().await.events(request).await
    }

    pub async fn model_catalog(&self) -> Result<Value, String> {
        self.backend_parked().await.model_catalog().await
    }

    pub async fn initialize_default_model(&self) -> Result<Value, String> {
        self.backend_parked().await.initialize_default_model().await
    }

    pub async fn resolve_agent(&self, session_id: String) -> Result<Value, String> {
        self.backend_parked().await.resolve_agent(session_id).await
    }

    pub async fn state(&self, request: SessionStateRequest) -> Result<Value, String> {
        self.backend_parked().await.state(request).await
    }

    pub async fn wait(&self, request: SessionWaitRequest) -> Result<Value, String> {
        self.backend_parked().await.wait(request).await
    }

    /// Open one streaming operation. The oracle's async generators validate
    /// on the first pull, so validation failures reject this open call and
    /// the worker's generator surfaces them from its first `next()`.
    pub async fn open_stream(&self, operation: &str, request: Value) -> Result<Value, String> {
        let backend = self.backend_parked().await.clone();
        let entry = Arc::new(StreamEntry::new());
        let sink = StreamSink {
            entry: Arc::clone(&entry),
        };
        backend.open_stream(operation, request, sink).await?;
        let id = format!(
            "stream-{}",
            self.stream_counter.fetch_add(1, Ordering::SeqCst)
        );
        self.streams
            .lock()
            .unwrap()
            .insert(id.clone(), entry);
        Ok(serde_json::json!({ "streamId": id }))
    }

    /// Long-poll one batch: parks until at least one frame is queued or the
    /// stream terminates, then drains everything ready within the byte cap.
    /// A single oversize frame always ships alone.
    pub async fn stream_next(&self, stream_id: &str) -> Result<Value, String> {
        let Some(entry) = self.streams.lock().unwrap().get(stream_id).cloned() else {
            // An unknown stream is over, not an error: close and pull race,
            // and the oracle iterator simply completes.
            return Ok(serde_json::json!({ "frames": [], "done": true }));
        };
        loop {
            let notified = entry.notify.notified();
            {
                let mut state = entry.state.lock().unwrap();
                if !state.frames.is_empty() {
                    let mut frames = Vec::new();
                    let mut bytes = 0usize;
                    while let Some(front) = state.frames.pop_front() {
                        bytes += front.to_string().len();
                        frames.push(front);
                        if bytes >= STREAM_BATCH_BYTE_CAP {
                            break;
                        }
                        if state.frames.is_empty() {
                            break;
                        }
                    }
                    let terminal = if state.frames.is_empty() {
                        state.terminal.as_ref().map(|outcome| match outcome {
                            Ok(()) => Ok(()),
                            Err(text) => Err(text.clone()),
                        })
                    } else {
                        None
                    };
                    let mut result = serde_json::json!({ "frames": frames, "done": false });
                    if let Some(outcome) = terminal {
                        match outcome {
                            Ok(()) => {
                                result["done"] = Value::Bool(true);
                            }
                            Err(text) => {
                                result["error"] = Value::String(text);
                            }
                        }
                    }
                    return Ok(result);
                }
                if let Some(outcome) = state.terminal.as_ref() {
                    return Ok(match outcome {
                        Ok(()) => serde_json::json!({ "frames": [], "done": true }),
                        Err(text) => serde_json::json!({ "frames": [], "error": text }),
                    });
                }
            }
            notified.await;
        }
    }

    /// Close one stream: idempotent, resolves any parked pull as done, and
    /// cancels the backend pump. The frames queued so far are discarded,
    /// matching the oracle's queue drop on abort.
    pub fn stream_close(&self, stream_id: &str) {
        let entry = self.streams.lock().unwrap().remove(stream_id);
        if let Some(entry) = entry {
            entry.close_token.cancel();
            entry.notify.notify_waiters();
        }
    }

    /// End every stream, used when the owning worker exits.
    pub fn sweep_streams(&self) {
        let entries: Vec<Arc<StreamEntry>> =
            self.streams.lock().unwrap().drain().map(|(_, e)| e).collect();
        for entry in entries {
            entry.close_token.cancel();
            entry.notify.notify_waiters();
        }
    }
}

/// Host-side owner of worker `sessionController` projection operations.
pub struct SessionControllerBridgeHandler {
    service: Arc<SessionControllerBridgeService>,
}

impl SessionControllerBridgeHandler {
    pub fn new(service: Arc<SessionControllerBridgeService>) -> Self {
        Self { service }
    }

    async fn dispatch(&self, method: &str, params: Value) -> Result<Value, String> {
        match method {
            // The oracle list request is reserved and intentionally unused.
            "list" => self.service.list().await,
            "projections" => {
                let request = from_json(params, "sessionController projections request")?;
                self.service.projections(request).await
            }
            "rename" => {
                let request = from_json(params, "sessionController rename request")?;
                self.service.rename(request).await
            }
            "prompt" => {
                let request = from_json(params, "sessionController prompt request")?;
                self.service.prompt(request).await
            }
            "cancel" => {
                let request = from_json(params, "sessionController cancel request")?;
                self.service.cancel(request).await
            }
            "fork" => {
                let request = from_json(params, "sessionController fork request")?;
                self.service.fork(request).await
            }
            "create" => {
                let request = from_json(params, "sessionController create request")?;
                self.service.create(request).await
            }
            "forkSource" | "forkSession" | "forkPublish" => self.service.fork_step(method, params).await,
            "selectModel" => {
                let request = from_json(params, "sessionController selectModel request")?;
                self.service.select_model(request).await
            }
            "search" => {
                let request = from_json(params, "sessionController search request")?;
                self.service.search(request).await
            }
            "attachment" => {
                let request = from_json(params, "sessionController attachment request")?;
                self.service.attachment(request).await
            }
            "updateQueue" => {
                let request = from_json(params, "sessionController updateQueue request")?;
                self.service.update_queue(request).await
            }
            "page" => {
                let request = from_json(params, "sessionController page request")?;
                self.service.page(request).await
            }
            "events" => {
                let request = from_json(params, "sessionController events request")?;
                self.service.events(request).await
            }
            "modelCatalog" => self.service.model_catalog().await,
            "initializeDefaultModel" => self.service.initialize_default_model().await,
            "resolveAgent" => {
                let session_id = params
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "sessionController resolveAgent requires sessionId".to_owned())?;
                self.service.resolve_agent(session_id.to_owned()).await
            }
            "state" => {
                let request = from_json(params, "sessionController state request")?;
                self.service.state(request).await
            }
            "wait" => {
                let request = from_json(params, "sessionController wait request")?;
                self.service.wait(request).await
            }
            "follow" | "control" | "observeEvent" | "observeProjections" | "observeState" => {
                self.service.open_stream(method, params).await
            }
            "stream/next" => {
                let stream_id = params
                    .get("streamId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "stream/next requires streamId".to_owned())?;
                self.service.stream_next(stream_id).await
            }
            "stream/close" => {
                if let Some(stream_id) = params.get("streamId").and_then(Value::as_str) {
                    self.service.stream_close(stream_id);
                }
                Ok(Value::Null)
            }
            other => Err(format!("unknown sessionController operation {other}")),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for SessionControllerBridgeHandler {
    fn worker_exited(&self) {
        self.service.sweep_streams();
    }

    /// The stopped worker's streams end with it; a replayed row opens new
    /// ones on demand.
    fn worker_suspended(&self) {
        self.service.sweep_streams();
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        self.dispatch(method, params).await.map(Some)
    }
}

/// Activation provider installing the service object and its worker-call
/// handler before any profile row can activate.
pub struct SessionControllerBridgeProvider {
    pub bridge: Arc<NodeJsBridge>,
    pub service: Arc<SessionControllerBridgeService>,
}

impl SessionControllerBridgeProvider {
    pub fn new(bridge: Arc<NodeJsBridge>, service: Arc<SessionControllerBridgeService>) -> Self {
        Self { bridge, service }
    }
}

#[dsh_prelude::async_trait]
impl Plugin for SessionControllerBridgeProvider {
    fn name(&self) -> &'static str {
        "session-controller-bridge"
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        // The concrete Rust object records native-service presence without
        // serializing a fake methodless object into worker scopes. Publish
        // before registering the handler so a collision cannot leave a
        // partially installed projection owner behind.
        ctx.provide(SESSION_CONTROLLER_SERVICE_KEY, self.service.clone())?;
        self.bridge
            .add_host_service_handler(Arc::new(SessionControllerBridgeHandler::new(
                self.service.clone(),
            )));
        Ok(())
    }
}

fn from_json<T: serde::de::DeserializeOwned>(value: Value, what: &str) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("invalid {what}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    struct MockBackend {
        calls: Mutex<Vec<Value>>,
        list_value: Value,
        projections_value: Value,
        rename_value: Value,
        prompt_value: Value,
    }

    impl MockBackend {
        fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                list_value: json!({"items": [{"sessionId": "s-1"}]}),
                projections_value: json!({"kind": "sequenced", "asOfSeq": 7, "values": {}}),
                rename_value: json!({"title": "renamed", "seq": 8}),
                prompt_value: json!({"accepted": true}),
            }
        }
    }

    #[dsh_prelude::async_trait]
    impl SessionControllerBackend for MockBackend {
        async fn list(&self) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({"op": "list"}));
            Ok(self.list_value.clone())
        }

        async fn projections(&self, request: SessionProjectionsRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({
                "op": "projections",
                "sessionId": request.session_id.as_str(),
            }));
            Ok(self.projections_value.clone())
        }

        async fn rename(&self, request: SessionRenameRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({
                "op": "rename",
                "sessionId": request.session_id.as_str(),
                "title": request.title,
            }));
            Ok(self.rename_value.clone())
        }

        async fn prompt(&self, request: SessionPromptRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({
                "op": "prompt",
                "sessionId": request.session_id.as_str(),
                "requestId": request.request_id.as_str(),
            }));
            Ok(self.prompt_value.clone())
        }

        async fn cancel(&self, request: SessionCancelRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({
                "op": "cancel",
                "sessionId": request.session_id.as_str(),
            }));
            Ok(json!({"accepted": true}))
        }

        async fn fork(&self, request: SessionForkRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({
                "op": "fork",
                "sessionId": request.session_id.as_str(),
                "atSeq": request.at_seq,
            }));
            Ok(json!({"sessionId": "s-1-fork"}))
        }

        async fn create(&self, request: SessionCreateRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(json!({"op": "create"}));
            Ok(json!({"sessionId": "s-new"}))
        }

        async fn select_model(&self, _request: SessionSelectModelRequest) -> Result<Value, String> {
            Ok(json!({}))
        }

        async fn search(&self, _request: SessionSearchRequest) -> Result<Value, String> {
            Ok(json!({"items": []}))
        }

        async fn attachment(&self, _request: SessionAttachmentRequest) -> Result<Value, String> {
            Ok(json!({}))
        }

        async fn update_queue(&self, _request: SessionUpdateQueueRequest) -> Result<Value, String> {
            Ok(json!({}))
        }

        async fn page(&self, _request: SessionPageRequest) -> Result<Value, String> {
            Ok(json!({"events": []}))
        }

        async fn events(&self, _request: SessionPageRequest) -> Result<Value, String> {
            Ok(json!({"events": []}))
        }

        async fn model_catalog(&self) -> Result<Value, String> {
            Ok(json!({"groups": []}))
        }

        async fn initialize_default_model(&self) -> Result<Value, String> {
            Ok(Value::Null)
        }

        async fn resolve_agent(&self, session_id: String) -> Result<Value, String> {
            self.calls
                .lock()
                .unwrap()
                .push(json!({"op": "resolveAgent", "sessionId": session_id}));
            Ok(json!({"agent": {"id": session_id, "scopeKey": "scope-1"}}))
        }

        async fn state(&self, _request: SessionStateRequest) -> Result<Value, String> {
            Ok(json!({"cursor": -1, "active": false, "running": false, "pendingInput": []}))
        }

        async fn wait(&self, _request: SessionWaitRequest) -> Result<Value, String> {
            Ok(json!({"reason": "idle"}))
        }

        async fn open_stream(
            &self,
            operation: &str,
            _request: Value,
            sink: StreamSink,
        ) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(json!({"op": "openStream", "operation": operation}));
            sink.push(json!({"frame": 1}));
            sink.end();
            Ok(())
        }
    }

    fn harness() -> (
        Arc<SessionControllerBridgeService>,
        SessionControllerBridgeHandler,
        Arc<MockBackend>,
    ) {
        let service = Arc::new(SessionControllerBridgeService::default());
        let backend = Arc::new(MockBackend::new());
        assert!(service.install_backend(backend.clone()));
        let handler = SessionControllerBridgeHandler::new(service.clone());
        (service, handler, backend)
    }

    #[tokio::test]
    async fn handler_delegates_fork_tree_and_prompt_operations() {
        let (_service, handler, backend) = harness();

        let list = handler
            .call("sessionController/list", json!({}))
            .await
            .expect("list succeeds")
            .expect("list is claimed");
        assert_eq!(list, backend.list_value);

        let projections = handler
            .call("sessionController/projections", json!({"sessionId": "s-1"}))
            .await
            .expect("projections succeeds")
            .expect("projections is claimed");
        assert_eq!(projections, backend.projections_value);

        let renamed = handler
            .call(
                "sessionController/rename",
                json!({"sessionId": "s-1", "title": "renamed"}),
            )
            .await
            .expect("rename succeeds")
            .expect("rename is claimed");
        assert_eq!(renamed, backend.rename_value);

        let prompted = handler
            .call(
                "sessionController/prompt",
                json!({
                    "requestId": "r-1",
                    "sessionId": "s-1",
                    "mode": "queue",
                    "content": [{"type": "text", "text": "hello"}],
                }),
            )
            .await
            .expect("prompt succeeds")
            .expect("prompt is claimed");
        assert_eq!(prompted, backend.prompt_value);

        assert_eq!(
            backend.calls.lock().unwrap().as_slice(),
            &[
                json!({"op": "list"}),
                json!({"op": "projections", "sessionId": "s-1"}),
                json!({"op": "rename", "sessionId": "s-1", "title": "renamed"}),
                json!({"op": "prompt", "sessionId": "s-1", "requestId": "r-1"}),
            ]
        );
    }

    #[tokio::test]
    async fn calls_before_backend_installation_park_until_install() {
        let service = Arc::new(SessionControllerBridgeService::default());
        let handler = SessionControllerBridgeHandler::new(service.clone());
        assert!(!service.backend_installed());

        let parked = tokio::spawn({
            let handler = SessionControllerBridgeHandler::new(service.clone());
            async move { handler.call("sessionController/list", json!({})).await }
        });
        // The oracle has no temporary-unavailable window: the call must not
        // resolve while the backend is absent.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!parked.is_finished());
        let backend = Arc::new(MockBackend::new());
        assert!(service.install_backend(backend.clone()));
        let value = parked
            .await
            .expect("parked task completes")
            .expect("call succeeds after install")
            .expect("operation is ours");
        assert_eq!(value, json!({"items": [{"sessionId": "s-1"}]}));
    }

    #[tokio::test]
    async fn stream_transport_pulls_batches_and_terminates() {
        let (service, handler, _backend) = harness();
        let opened = handler
            .call("sessionController/follow", json!({"address": {"sessionId": "s-1"}}))
            .await
            .expect("open succeeds")
            .expect("operation is ours");
        let stream_id = opened["streamId"].as_str().unwrap().to_owned();

        // The mock pump pushed one frame and ended; the first pull must carry
        // the frame and completion in one batch.
        let batch = handler
            .call("sessionController/stream/next", json!({"streamId": stream_id}))
            .await
            .expect("pull succeeds")
            .expect("operation is ours");
        assert_eq!(batch["frames"], json!([{"frame": 1}]));
        assert_eq!(batch["done"], json!(true));

        // Close is idempotent and unknown streams pull as done, never error.
        handler
            .call("sessionController/stream/close", json!({"streamId": stream_id}))
            .await
            .expect("close succeeds");
        handler
            .call("sessionController/stream/close", json!({"streamId": stream_id}))
            .await
            .expect("second close is idempotent");
        let unknown = handler
            .call("sessionController/stream/next", json!({"streamId": "stream-never"}))
            .await
            .expect("unknown pull succeeds")
            .expect("operation is ours");
        assert_eq!(unknown, json!({"frames": [], "done": true}));
        let _ = service;
    }

    async fn foreign_and_unknown_operations_are_not_session_controller_methods() {
        let (_service, handler, _backend) = harness();
        assert_eq!(
            handler
                .call("sessionPersistence/list", json!({}))
                .await
                .expect("foreign operation is not an error"),
            None
        );

        for operation in ["sessionController/inspect", "sessionController/notAMethod"] {
            let error = handler
                .call(operation, json!({}))
                .await
                .expect_err("unknown operations are rejected");
            assert!(
                error.starts_with("unknown sessionController operation "),
                "{operation}: {error}"
            );
        }
    }

    #[tokio::test]
    async fn provider_publishes_the_native_service_before_activation() {
        let service = Arc::new(SessionControllerBridgeService::default());
        let provider = SessionControllerBridgeProvider::new(
            Arc::new(NodeJsBridge::default()),
            service.clone(),
        );
        let mut runtime = Runtime::new();
        runtime
            .mount(&provider)
            .await
            .expect("sessionController bridge provider mounts");

        let provided = runtime
            .get::<SessionControllerBridgeService>(SESSION_CONTROLLER_SERVICE_KEY)
            .expect("sessionController service is provided");
        assert!(Arc::ptr_eq(&provided, &service));
        assert!(
            runtime
                .service_names()
                .iter()
                .any(|name| name == SESSION_CONTROLLER_SERVICE_KEY),
            "the worker activation scope must observe the native service name"
        );
        runtime.shutdown().await;
    }
}
