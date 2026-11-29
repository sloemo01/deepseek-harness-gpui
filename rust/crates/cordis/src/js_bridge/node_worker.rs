//! Isolated Node.js subprocess backend for [`JsBridge`].
//!
//! Spawns lazily only when a `!!js` expression or existing JavaScript plugin is
//! actually evaluated/mounted. All protocol framing uses dedicated NDJSON lines
//! over stdin/stdout with `console.*` redirected away from stdout.
//!
//! Transport concurrency: worker requests are multiplexed — a single reader
//! task dispatches responses by id while a write mutex serializes stdin. This
//! is required for oracle-faithful tool interop: a long-running tool `execute`
//! must not block a concurrent cooperative `abortInvoke`, and activations must
//! not serialize against in-flight invocations.

use crate::js_bridge::{
    EvalScope, EvalValue, JsActivation, JsApprovalHandler, JsApprovalRequest, JsBridge,
    JsBridgeError, JsCommandInvocationFacts, JsDisposeReport, JsHostServiceHandler,
    JsHostSurfaceRegistration, JsLlmTopologyHandler, JsLogLevel, JsLogRecord, JsPluginMetadata,
    JsPluginSpec, JsToolCapture, JsToolExecFacts, JsToolInvocationHost, JsToolInvokeOutcome,
    JsToolMirror, JsWebIndexTapCapture, JsWebRouteCapture, JsWebRouteMirror, JsWebRouteRequest,
    JsWebRouteResponse, JsWebUpgradeSocketSink,
};
use base64::Engine as _;
use dsh_prelude::{
    async_trait,
    serde::{Deserialize, Serialize},
    serde_json::{self, Value, json},
    tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        process::{Child, ChildStdin, Command},
        sync::{Mutex, oneshot},
        task::JoinHandle,
        time::{self, Duration},
    },
};
use std::{
    collections::BTreeMap,
    collections::HashMap,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    sync::atomic::{AtomicU64, Ordering},
};

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Upper bound on one newline-delimited worker frame. Legitimate frames carry
/// tool schemas and bounded service facts — kilobytes, not megabytes — while a
/// runaway worker serialization grows without limit. 32 MiB is two orders of
/// magnitude above the largest legitimate activation report the bounded
/// worker-side sanitizer can produce (16384 nodes of small JSON), so crossing
/// it means the worker is malfunctioning and the frame is a transport fault.
const MAX_WORKER_FRAME_BYTES: usize = 32 * 1024 * 1024;

/// Configuration for [`NodeJsBridge`].
#[derive(Debug, Clone)]
pub struct NodeJsBridgeConfig {
    /// Executable name or path for Node.js (defaults to `"node"`).
    pub node_bin: PathBuf,
    /// Per-RPC request timeout for control-plane methods (eval, inspect,
    /// activate, dispose). Tool invocations size their own timeout from the
    /// captured `timeoutMs` facet plus this margin.
    pub request_timeout: Duration,
    /// Extra `node` arguments, e.g. `--experimental-strip-types` or loader
    /// hooks for workspace resolution in source checkouts.
    pub node_args: Vec<String>,
}

impl Default for NodeJsBridgeConfig {
    fn default() -> Self {
        Self {
            node_bin: PathBuf::from("node"),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            node_args: Vec::new(),
        }
    }
}

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;
type HostInvocationCancellations = Arc<Mutex<HashMap<u64, oneshot::Sender<()>>>>;

type PendingWebRoutes = Arc<std::sync::Mutex<Vec<JsWebRouteCapture>>>;
type PendingWebDisposals = Arc<std::sync::Mutex<Vec<String>>>;
type PendingToolCaptures = Arc<std::sync::Mutex<Vec<JsToolCapture>>>;
type PendingToolDisposals = Arc<std::sync::Mutex<Vec<String>>>;

/// Worker topology frames can race activation commit across the process
/// boundary. Keep a small replay log until the composition arms each mirror;
/// 512 is far above legitimate plugin route/tool counts and bounds a
/// malfunctioning worker's native memory growth. Replayed entries are removed
/// as soon as their mirror is armed, so the queue does not grow with runtime
/// registrations.
const MAX_PENDING_WEB_TOPOLOGY_EVENTS: usize = 512;

struct WorkerProcess {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: PendingMap,
    reader: JoinHandle<()>,
}

impl WorkerProcess {
    async fn kill(&mut self) {
        self.reader.abort();
        let _ = self.child.kill().await;
        self.pending.lock().await.clear();
    }
}

/// Replaceable [`JsBridge`] backend backed by an isolated Node.js ESM worker.
pub struct NodeJsBridge {
    config: NodeJsBridgeConfig,
    worker: Mutex<Option<WorkerProcess>>,
    next_id: AtomicU64,
    invocation_hosts: Arc<Mutex<HashMap<String, Arc<dyn JsToolInvocationHost>>>>,
    approval_handler: Arc<std::sync::Mutex<Option<Arc<dyn JsApprovalHandler>>>>,
    llm_topology_handler: Arc<std::sync::Mutex<Option<Arc<dyn JsLlmTopologyHandler>>>>,
    tool_mirror: Arc<std::sync::Mutex<Option<(Arc<dyn JsToolMirror>, Arc<dyn JsBridge>)>>>,
    pending_tool_captures: PendingToolCaptures,
    pending_tool_disposals: PendingToolDisposals,
    web_route_mirror: Arc<std::sync::Mutex<Option<(Arc<dyn JsWebRouteMirror>, Arc<dyn JsBridge>)>>>,
    pending_web_routes: PendingWebRoutes,
    pending_web_disposals: PendingWebDisposals,
    host_service_handler: Arc<std::sync::Mutex<Option<Arc<dyn JsHostServiceHandler>>>>,
    host_surface_handlers: Arc<std::sync::Mutex<Vec<Arc<dyn JsHostServiceHandler>>>>,
    upgrade_sockets: Arc<std::sync::Mutex<HashMap<String, Arc<dyn JsWebUpgradeSocketSink>>>>,
}

impl Default for NodeJsBridge {
    fn default() -> Self {
        Self::new(NodeJsBridgeConfig::default())
    }
}

impl NodeJsBridge {
    pub fn new(config: NodeJsBridgeConfig) -> Self {
        Self {
            config,
            worker: Mutex::new(None),
            next_id: AtomicU64::new(1),
            invocation_hosts: Arc::new(Mutex::new(HashMap::new())),
            approval_handler: Arc::new(std::sync::Mutex::new(None)),
            llm_topology_handler: Arc::new(std::sync::Mutex::new(None)),
            tool_mirror: Arc::new(std::sync::Mutex::new(None)),
            pending_tool_captures: Arc::new(std::sync::Mutex::new(Vec::new())),
            pending_tool_disposals: Arc::new(std::sync::Mutex::new(Vec::new())),
            web_route_mirror: Arc::new(std::sync::Mutex::new(None)),
            pending_web_routes: Arc::new(std::sync::Mutex::new(Vec::new())),
            pending_web_disposals: Arc::new(std::sync::Mutex::new(Vec::new())),
            host_service_handler: Arc::new(std::sync::Mutex::new(None)),
            host_surface_handlers: Arc::new(std::sync::Mutex::new(Vec::new())),
            upgrade_sockets: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }

    /// Install the native approval owner used for worker-originated escalation asks.
    /// Composition mounts tools before execution begins, so setting this after boot is
    /// still ahead of every model-triggered tool invocation.
    pub fn set_approval_handler(&self, handler: Option<Arc<dyn JsApprovalHandler>>) {
        *self
            .approval_handler
            .lock()
            .expect("js approval handler poisoned") = handler;
    }

    /// Install the native owner answering worker-projection service operations
    /// (`subagents/…`, `agents/…`). Composition installs it after boot, ahead
    /// of every plugin operation that crosses the bridge.
    pub fn set_host_service_handler(&self, handler: Option<Arc<dyn JsHostServiceHandler>>) {
        *self
            .host_service_handler
            .lock()
            .expect("js host service handler poisoned") = handler;
    }

    /// Push one mirror-maintenance event into the worker outside any
    /// request/response pair. Worker projections apply these to their local
    /// mirror so oracle-synchronous reads (`agents.list`, tree residency)
    /// observe the same state the native registries publish. No-op when the
    /// worker has not been spawned.
    pub async fn push_event(&self, name: &str, args: Value) {
        let frame = {
            let worker = self.worker.lock().await;
            let Some(worker) = worker.as_ref() else {
                return;
            };
            (worker.stdin.clone(),)
        };
        let Ok(mut line) =
            serde_json::to_string(&json!({"pushEvent": {"name": name, "args": args}}))
        else {
            return;
        };
        line.push('\n');
        let mut stdin = frame.0.lock().await;
        if stdin.write_all(line.as_bytes()).await.is_ok() {
            let _ = stdin.flush().await;
        }
    }

    fn spawn_worker(&self) -> Result<WorkerProcess, JsBridgeError> {
        let mut cmd = Command::new(&self.config.node_bin);
        // The Electron compatibility shim ships inside the worker script as a
        // JSON-encoded string literal; the worker materializes it to a
        // worker-private module file at startup so both the CJS and ESM
        // resolution interception can point at a real module.
        let shim_json =
            serde_json::to_string(ELECTRON_SHIM_CJS).expect("electron shim source is valid utf-8");
        let worker_script = WORKER_SCRIPT.replace("__DSH_ELECTRON_SHIM_SOURCE_JSON__", &shim_json);
        cmd.args(&self.config.node_args)
            .args(["--input-type=module", "-e", &worker_script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Plugin console output is diagnostic product output in the oracle's
            // single process. stdout is the bridge protocol, so the worker
            // redirects console methods to stderr; inheriting that stream keeps
            // activation failures and plugin diagnostics visible instead of
            // silently discarding them.
            .stderr(Stdio::inherit())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|err| JsBridgeError::BridgeUnavailable {
                operation: "spawn_node_worker",
                reason: format!(
                    "failed to launch Node.js ({}): {err}",
                    self.config.node_bin.display()
                ),
            })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| JsBridgeError::RuntimeTransport {
                message: "node worker stdin pipe unavailable".to_owned(),
            })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| JsBridgeError::RuntimeTransport {
                message: "node worker stdout pipe unavailable".to_owned(),
            })?;

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let stdin = Arc::new(Mutex::new(stdin));
        let reader_stdin = stdin.clone();
        let reader_hosts = self.invocation_hosts.clone();
        let host_cancellations: HostInvocationCancellations = Arc::new(Mutex::new(HashMap::new()));
        let reader_host_cancellations = host_cancellations.clone();
        let approval_handler = self.approval_handler.clone();
        let llm_topology_handler = self.llm_topology_handler.clone();
        let tool_mirror = self.tool_mirror.clone();
        let pending_tool_captures = self.pending_tool_captures.clone();
        let pending_tool_disposals = self.pending_tool_disposals.clone();
        let web_route_mirror = self.web_route_mirror.clone();
        let pending_web_routes = self.pending_web_routes.clone();
        let pending_web_disposals = self.pending_web_disposals.clone();
        let host_service_handler = self.host_service_handler.clone();
        let host_surface_handlers = self.host_surface_handlers.clone();
        let upgrade_sockets = self.upgrade_sockets.clone();
        let reader = tokio::spawn(async move {
            // Frames are newline-delimited JSON. The worker bounds its own
            // serialized output, but the host must never buffer an unbounded
            // line: one runaway frame otherwise multiplies the worker's own
            // memory explosion into the host process (observed: host RSS
            // ballooning past 8 GiB before readiness while one oversized
            // activation frame was still being written). Any frame beyond
            // this budget is a transport fault handled exactly like worker
            // death: every pending request fails and the caller retires the
            // worker.
            let mut lines = BufReader::new(stdout);
            let mut line: Vec<u8> = Vec::new();
            let mut overlong = false;
            loop {
                let (take, newline) = {
                    match lines.fill_buf().await {
                        Ok(fill) if fill.is_empty() => {
                            // Worker exited or the pipe broke: fail every pending
                            // request so callers never hang.
                            reader_pending.lock().await.clear();
                            return;
                        }
                        Ok(fill) => {
                            let newline = fill.iter().position(|byte| *byte == b'\n');
                            let take = newline.map_or(fill.len(), |index| index + 1);
                            if !overlong {
                                let content = newline.map_or(take, |index| index);
                                if line.len() + content <= MAX_WORKER_FRAME_BYTES {
                                    line.extend_from_slice(&fill[..content]);
                                } else {
                                    overlong = true;
                                    line.clear();
                                }
                            }
                            (take, newline.is_some())
                        }
                        Err(_) => {
                            reader_pending.lock().await.clear();
                            return;
                        }
                    }
                };
                lines.consume(take);
                if !newline {
                    continue;
                }
                if overlong {
                    tracing::error!(
                        budget = MAX_WORKER_FRAME_BYTES,
                        "cordis js worker frame exceeded the memory budget; retiring worker"
                    );
                    reader_pending.lock().await.clear();
                    return;
                }
                let frame = {
                    let trimmed = String::from_utf8_lossy(&line);
                    let trimmed = trimmed.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        serde_json::from_str::<Value>(trimmed).ok()
                    }
                };
                line.clear();
                let Some(frame) = frame else {
                    continue;
                };
                if frame.get("hostInvoke").is_some() {
                    let hosts = reader_hosts.clone();
                    let stdin = reader_stdin.clone();
                    let cancellations = reader_host_cancellations.clone();
                    let request_id = frame
                        .get("hostInvoke")
                        .and_then(|invoke| invoke.get("requestId"))
                        .and_then(Value::as_u64);
                    let (cancel_tx, cancel_rx) = oneshot::channel();
                    if let Some(request_id) = request_id {
                        reader_host_cancellations
                            .lock()
                            .await
                            .insert(request_id, cancel_tx);
                    }
                    tokio::spawn(async move {
                        answer_host_invoke(frame, hosts, stdin, cancel_rx).await;
                        if let Some(request_id) = request_id {
                            cancellations.lock().await.remove(&request_id);
                        }
                    });
                    continue;
                }
                if frame.get("hostInvokeAbort").is_some() {
                    if let Some(request_id) = frame
                        .get("hostInvokeAbort")
                        .and_then(|abort| abort.get("requestId"))
                        .and_then(Value::as_u64)
                    {
                        if let Some(cancel) =
                            reader_host_cancellations.lock().await.remove(&request_id)
                        {
                            let _ = cancel.send(());
                        }
                    }
                    continue;
                }
                if frame.get("serviceCall").is_some() {
                    let handler = approval_handler
                        .lock()
                        .expect("js approval handler poisoned")
                        .clone();
                    let llm_handler = llm_topology_handler
                        .lock()
                        .expect("js llm topology handler poisoned")
                        .clone();
                    let tool_mirror = tool_mirror.lock().expect("js tool mirror poisoned").clone();
                    let pending_tool_captures = pending_tool_captures.clone();
                    let pending_tool_disposals = pending_tool_disposals.clone();
                    let web_mirror = web_route_mirror
                        .lock()
                        .expect("js web route mirror poisoned")
                        .clone();
                    let host_handler = host_service_handler
                        .lock()
                        .expect("js host service handler poisoned")
                        .clone();
                    let stdin = reader_stdin.clone();
                    let pending_routes = pending_web_routes.clone();
                    let pending_disposals = pending_web_disposals.clone();
                    let upgrade_sockets = upgrade_sockets.clone();
                    let host_surfaces = host_surface_handlers.clone();
                    tokio::spawn(async move {
                        answer_service_call(
                            frame,
                            handler,
                            llm_handler,
                            tool_mirror,
                            pending_tool_captures,
                            pending_tool_disposals,
                            web_mirror,
                            pending_routes,
                            pending_disposals,
                            host_handler,
                            host_surfaces,
                            upgrade_sockets,
                            stdin,
                        )
                        .await;
                    });
                    continue;
                }
                if frame.get("notify").is_some() {
                    // Asynchronous worker-originated event emission
                    // (`ctx.emit` inside plugin code). The native
                    // event-plane projection is a separate interop
                    // lane; until then the frames are traced, never
                    // dropped silently.
                    tracing::debug!(frame = %frame, "cordis js worker event");
                    continue;
                }
                let Some(id) = frame.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                if let Some(sender) = reader_pending.lock().await.remove(&id) {
                    let _ = sender.send(frame);
                }
            }
        });

        Ok(WorkerProcess {
            child,
            stdin,
            pending,
            reader,
        })
    }

    /// Multiplexed request/response against the worker. Transport failures
    /// (EOF, write errors) retire the worker; per-request timeouts leave the
    /// worker alive because a slow plugin or tool body is not a transport
    /// fault.
    async fn call_worker_with_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<WorkerResponse, JsBridgeError> {
        let mut guard = self.worker.lock().await;
        if guard.is_none() {
            *guard = Some(self.spawn_worker()?);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        let mut line =
            serde_json::to_string(&request).map_err(|err| JsBridgeError::RuntimeTransport {
                message: format!("failed to serialize bridge request: {err}"),
            })?;
        line.push('\n');

        let worker = guard.as_mut().expect("worker just initialized");
        let (sender, receiver) = oneshot::channel();
        worker.pending.lock().await.insert(id, sender);
        let stdin = worker.stdin.clone();
        let pending = worker.pending.clone();
        // Release the worker lock before awaiting so concurrent requests
        // multiplex; the write itself stays serialized through the stdin mutex.
        drop(guard);

        let write_result = {
            let mut stdin = stdin.lock().await;
            match stdin.write_all(line.as_bytes()).await {
                Ok(()) => stdin.flush().await,
                Err(err) => Err(err),
            }
        };
        if let Err(err) = write_result {
            pending.lock().await.remove(&id);
            let mut guard = self.worker.lock().await;
            if let Some(mut dead) = guard.take() {
                dead.kill().await;
            }
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("node worker write error during {method}: {err}"),
            });
        }

        let frame = match time::timeout(timeout, receiver).await {
            Ok(Ok(frame)) => frame,
            Ok(Err(_)) => {
                // Reader task died — the worker exited underneath us.
                let mut guard = self.worker.lock().await;
                if let Some(mut dead) = guard.take() {
                    dead.kill().await;
                }
                return Err(JsBridgeError::RuntimeTransport {
                    message: format!("node worker exited during {method}"),
                });
            }
            Err(_) => {
                pending.lock().await.remove(&id);
                return Err(JsBridgeError::RuntimeTransport {
                    message: format!("node worker timed out after {timeout:?} during {method}"),
                });
            }
        };

        serde_json::from_value::<WorkerResponse>(frame).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("invalid response from node worker: {err}"),
            }
        })
    }

    async fn call_worker(
        &self,
        method: &str,
        params: Value,
    ) -> Result<WorkerResponse, JsBridgeError> {
        self.call_worker_with_timeout(method, params, self.config.request_timeout)
            .await
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkerResponse {
    ok: bool,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    error: Option<WorkerError>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkerError {
    #[serde(default)]
    kind: String,
    message: String,
    #[serde(default)]
    stack: Option<String>,
    #[serde(default)]
    specifier: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireScope<'a> {
    env: &'a BTreeMap<String, String>,
    cwd: Option<String>,
    dsh_home: Option<String>,
    services: &'a BTreeMap<String, Value>,
    service_names: &'a [String],
}

impl<'a> From<&'a EvalScope> for WireScope<'a> {
    fn from(scope: &'a EvalScope) -> Self {
        Self {
            env: &scope.env,
            cwd: scope.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()),
            dsh_home: scope
                .dsh_home
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            services: &scope.services,
            service_names: &scope.service_names,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EvalWireResult {
    value: Value,
    #[serde(default)]
    is_undefined: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InspectWireResult {
    resolved_name: String,
    #[serde(default)]
    declared_inject: Vec<String>,
    has_default_export: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivateWireResult {
    activation_id: String,
    resolved_name: String,
    #[serde(default)]
    declared_inject: Vec<String>,
    #[serde(default)]
    provided_services: BTreeMap<String, Value>,
    #[serde(default)]
    effect_count: usize,
    #[serde(default)]
    logs: Vec<WireLogRecord>,
    #[serde(default)]
    tool_captures: Vec<crate::js_bridge::JsToolCapture>,
    #[serde(default)]
    command_captures: Vec<crate::js_bridge::JsCommandCapture>,
    #[serde(default)]
    prompt_section_captures: Vec<crate::js_bridge::JsPromptSectionCapture>,
    #[serde(default)]
    web_route_captures: Vec<crate::js_bridge::JsWebRouteCapture>,
    #[serde(default)]
    web_index_tap_captures: Vec<JsWebIndexTapCapture>,
    #[serde(default)]
    llm_adapter_captures: Vec<crate::js_bridge::JsLlmAdapterCapture>,
    #[serde(default)]
    llm_directory_captures: Vec<crate::js_bridge::JsLlmDirectoryCapture>,
    #[serde(default)]
    web_upgrade_captures: Vec<crate::js_bridge::JsWebUpgradeCapture>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisposeWireResult {
    #[serde(default)]
    disposed_effects: usize,
    #[serde(default)]
    errors: Vec<String>,
    #[serde(default)]
    logs: Vec<WireLogRecord>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireLogRecord {
    level: String,
    message: String,
}

fn convert_logs(logs: Vec<WireLogRecord>) -> Vec<JsLogRecord> {
    logs.into_iter()
        .map(|entry| JsLogRecord {
            level: match entry.level.as_str() {
                "debug" => JsLogLevel::Debug,
                "warn" => JsLogLevel::Warn,
                "error" => JsLogLevel::Error,
                _ => JsLogLevel::Info,
            },
            message: entry.message,
        })
        .collect()
}

#[async_trait]
impl JsBridge for NodeJsBridge {
    fn backend_name(&self) -> &'static str {
        "node-subprocess-v1"
    }

    fn register_host_surface(
        &self,
        handler: Arc<dyn JsHostServiceHandler>,
    ) -> Result<JsHostSurfaceRegistration, String> {
        let mut handlers = self
            .host_surface_handlers
            .lock()
            .expect("js host service surfaces poisoned");
        if handlers.len() >= 128 {
            return Err("js host service surface budget exhausted".to_owned());
        }
        handlers.push(handler.clone());
        let index = handlers.len() - 1;
        let registry = self.host_surface_handlers.clone();
        drop(handlers);
        Ok(JsHostSurfaceRegistration::new(move || {
            let mut handlers = registry.lock().expect("js host service surfaces poisoned");
            if handlers
                .get(index)
                .is_some_and(|current| Arc::ptr_eq(current, &handler))
            {
                handlers.remove(index);
            } else if let Some(index) = handlers
                .iter()
                .position(|current| Arc::ptr_eq(current, &handler))
            {
                handlers.remove(index);
            }
        }))
    }

    async fn invoke_service_callback(
        &self,
        callback_id: &str,
        args: Value,
    ) -> Result<Value, JsBridgeError> {
        let response = self
            .call_worker(
                "invokeServiceCallback",
                json!({ "callbackId": callback_id, "args": args }),
            )
            .await?;
        if response.ok {
            Ok(response.result)
        } else {
            Err(JsBridgeError::RuntimeTransport {
                message: response
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "worker service callback failed".to_owned()),
            })
        }
    }

    fn set_llm_topology_handler(&self, handler: Option<Arc<dyn JsLlmTopologyHandler>>) {
        *self
            .llm_topology_handler
            .lock()
            .expect("js llm topology handler poisoned") = handler;
    }

    fn set_tool_mirror(&self, mirror: Arc<dyn JsToolMirror>, bridge: Arc<dyn JsBridge>) {
        let pending_captures = {
            let mut pending = self
                .pending_tool_captures
                .lock()
                .expect("pending tool topology poisoned");
            std::mem::take(&mut *pending)
        };
        let pending_disposals = {
            let mut pending = self
                .pending_tool_disposals
                .lock()
                .expect("pending tool topology poisoned");
            std::mem::take(&mut *pending)
        };
        *self.tool_mirror.lock().expect("js tool mirror poisoned") =
            Some((mirror.clone(), bridge.clone()));
        for capture in pending_captures {
            if pending_disposals
                .iter()
                .any(|id| id == &capture.callback_id)
            {
                continue;
            }
            if let Err(error) = mirror.mirror_tool(&capture, bridge.clone()) {
                tracing::error!(%error, callback_id = %capture.callback_id, "failed to replay pending tool topology");
            }
        }
        for callback_id in pending_disposals {
            if let Err(error) = mirror.dispose_tool(&callback_id) {
                tracing::debug!(%error, %callback_id, "pending tool disposal had no live registration");
            }
        }
    }

    fn set_web_route_mirror(&self, mirror: Arc<dyn JsWebRouteMirror>, bridge: Arc<dyn JsBridge>) {
        let pending_routes = {
            let mut pending = self
                .pending_web_routes
                .lock()
                .expect("pending web route topology poisoned");
            std::mem::take(&mut *pending)
        };
        let pending_disposals = {
            let mut pending = self
                .pending_web_disposals
                .lock()
                .expect("pending web route topology poisoned");
            std::mem::take(&mut *pending)
        };
        for capture in pending_routes {
            if pending_disposals
                .iter()
                .any(|id| id == &capture.callback_id)
            {
                continue;
            }
            if let Err(error) = mirror.mirror_route(&capture, bridge.clone()) {
                tracing::error!(%error, callback_id = %capture.callback_id, "failed to replay pending web route topology");
            }
        }
        for callback_id in pending_disposals {
            if let Err(error) = mirror.dispose_capture(&callback_id) {
                tracing::debug!(%error, %callback_id, "pending web route disposal had no live registration");
            }
        }
        *self
            .web_route_mirror
            .lock()
            .expect("js web route mirror poisoned") = Some((mirror, bridge));
    }

    fn attach_web_upgrade_socket(
        &self,
        socket_id: &str,
        socket: Arc<dyn JsWebUpgradeSocketSink>,
    ) -> Result<(), String> {
        let mut sockets = self
            .upgrade_sockets
            .lock()
            .expect("js upgrade sockets poisoned");
        if sockets.contains_key(socket_id) {
            return Err(format!("duplicate web upgrade socket tunnel {socket_id}"));
        }
        sockets.insert(socket_id.to_owned(), socket);
        Ok(())
    }

    fn detach_web_upgrade_socket(&self, socket_id: &str) {
        self.upgrade_sockets
            .lock()
            .expect("js upgrade sockets poisoned")
            .remove(socket_id);
    }

    async fn push_web_upgrade_socket_event(
        &self,
        socket_id: &str,
        event: &str,
        payload: Option<String>,
    ) -> Result<(), JsBridgeError> {
        self.push_event(
            "webUpgradeSocket",
            json!({
                "socketId": socket_id,
                "event": event,
                "dataBase64": if event == "data" { payload.clone() } else { None },
                "errorMessage": if event == "error" { payload } else { None },
            }),
        )
        .await;
        Ok(())
    }

    async fn eval_expression(
        &self,
        expr: &str,
        scope: &EvalScope,
    ) -> Result<EvalValue, JsBridgeError> {
        let response = self
            .call_worker(
                "eval",
                json!({
                    "expr": expr,
                    "scope": WireScope::from(scope),
                }),
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "eval".to_owned(),
                message: "unknown evaluation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::ExpressionEval {
                expr: expr.to_owned(),
                message: err.message,
                stack: err.stack,
                location: None,
            });
        }

        let parsed: EvalWireResult = serde_json::from_value(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed eval response: {err}"),
            }
        })?;

        Ok(if parsed.is_undefined {
            EvalValue::Undefined
        } else {
            EvalValue::Value(parsed.value)
        })
    }

    async fn inspect_plugin(
        &self,
        specifier: &str,
        base_url: Option<&str>,
    ) -> Result<JsPluginMetadata, JsBridgeError> {
        let response = self
            .call_worker(
                "inspect",
                json!({
                    "specifier": specifier,
                    "baseUrl": base_url,
                }),
            )
            .await?;

        if !response.ok {
            return Err(map_import_error(specifier, response.error));
        }

        let parsed: InspectWireResult = serde_json::from_value(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed inspect response: {err}"),
            }
        })?;

        Ok(JsPluginMetadata {
            specifier: specifier.to_owned(),
            resolved_name: parsed.resolved_name,
            declared_inject: parsed.declared_inject,
            has_default_export: parsed.has_default_export,
        })
    }

    async fn activate_plugin(
        &self,
        spec: &JsPluginSpec,
        scope: &EvalScope,
    ) -> Result<JsActivation, JsBridgeError> {
        let activation_id = format!("js-act-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let response = self
            .call_worker(
                "activate",
                json!({
                    "activationId": activation_id,
                    "id": spec.id,
                    "specifier": spec.specifier,
                    "baseUrl": spec.base_url,
                    "config": spec.config,
                    "scope": WireScope::from(scope),
                }),
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "apply".to_owned(),
                message: "unknown plugin activation failure".to_owned(),
                stack: None,
                specifier: Some(spec.specifier.clone()),
            });
            return match err.kind.as_str() {
                "module_not_found" => Err(JsBridgeError::ModuleNotFound {
                    specifier: err.specifier.unwrap_or_else(|| spec.specifier.clone()),
                    message: err.message,
                    location: None,
                }),
                "import" => Err(JsBridgeError::PluginImport {
                    specifier: err.specifier.unwrap_or_else(|| spec.specifier.clone()),
                    message: err.message,
                    stack: err.stack,
                }),
                _ => Err(JsBridgeError::PluginApply {
                    plugin_id: spec.id.clone(),
                    specifier: spec.specifier.clone(),
                    message: err.message,
                    stack: err.stack,
                }),
            };
        }

        let parsed: ActivateWireResult =
            serde_json::from_value(response.result).map_err(|err| {
                JsBridgeError::RuntimeTransport {
                    message: format!("malformed activate response: {err}"),
                }
            })?;

        Ok(JsActivation {
            activation_id: parsed.activation_id,
            resolved_name: parsed.resolved_name,
            declared_inject: parsed.declared_inject,
            provided_services: parsed.provided_services,
            effect_count: parsed.effect_count,
            logs: convert_logs(parsed.logs),
            tool_captures: parsed.tool_captures,
            command_captures: parsed.command_captures,
            prompt_section_captures: parsed.prompt_section_captures,
            web_route_captures: parsed.web_route_captures,
            web_index_tap_captures: parsed.web_index_tap_captures,
            llm_adapter_captures: parsed.llm_adapter_captures,
            llm_directory_captures: parsed.llm_directory_captures,
            web_upgrade_captures: parsed.web_upgrade_captures,
        })
    }

    async fn dispose_plugin(&self, activation_id: &str) -> Result<JsDisposeReport, JsBridgeError> {
        // If no worker is running, nothing is left to dispose.
        if self.worker.lock().await.is_none() {
            return Ok(JsDisposeReport::default());
        }

        let response = self
            .call_worker(
                "dispose",
                json!({
                    "activationId": activation_id,
                }),
            )
            .await?;

        if !response.ok {
            let message = response
                .error
                .map(|err| err.message)
                .unwrap_or_else(|| "unknown dispose failure".to_owned());
            return Err(JsBridgeError::PluginDispose {
                plugin_id: activation_id.to_owned(),
                message,
            });
        }

        let parsed: DisposeWireResult = serde_json::from_value(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed dispose response: {err}"),
            }
        })?;

        Ok(JsDisposeReport {
            disposed_effects: parsed.disposed_effects,
            errors: parsed.errors,
            logs: convert_logs(parsed.logs),
        })
    }

    async fn invoke_agent_pre_step(
        &self,
        invocation: crate::js_bridge::JsPreStepInvocation,
    ) -> Result<crate::js_bridge::JsPreStepOutcome, JsBridgeError> {
        let invocation_id = format!("pre-step-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let response = self
            .call_worker_with_timeout(
                "invokePreStep",
                json!({
                    "invocationId": invocation_id,
                    "agentId": invocation.agent_id,
                    "turn": invocation.turn,
                    "step": invocation.step,
                    "modelSelection": invocation.model_selection,
                    "messages": invocation.messages,
                    "fallbackMessages": invocation.fallback_messages,
                    "sessionEvents": invocation.session_events,
                    "inheritedEventCount": invocation.inherited_event_count,
                    "routingKey": invocation.routing_key,
                }),
                Duration::from_secs(120),
            )
            .await?;
        if !response.ok {
            return Err(JsBridgeError::RuntimeTransport {
                message: response
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "agent pre-step invocation failed".to_owned()),
            });
        }
        serde_json::from_value(response.result).map_err(|err| JsBridgeError::RuntimeTransport {
            message: format!("malformed agent pre-step response: {err}"),
        })
    }

    async fn invoke_tool(
        &self,
        callback_id: &str,
        invocation_id: &str,
        args: Value,
        facts: JsToolExecFacts,
        host: Option<Arc<dyn JsToolInvocationHost>>,
    ) -> Result<JsToolInvokeOutcome, JsBridgeError> {
        // Tool bodies legitimately outrun the control-plane timeout; size the
        // budget from the captured timeoutMs facet where available, bounded
        // well above the oracle default tool budget.
        let timeout = Duration::from_secs(300);
        if let Some(host) = host {
            self.invocation_hosts
                .lock()
                .await
                .insert(invocation_id.to_owned(), host);
        }
        let response = self
            .call_worker_with_timeout(
                "invoke",
                json!({
                    "callbackId": callback_id,
                    "invocationId": invocation_id,
                    "kind": "execute",
                    "args": args,
                    "exec": facts,
                }),
                timeout,
            )
            .await;
        self.invocation_hosts.lock().await.remove(invocation_id);
        let response = response?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invoke".to_owned(),
                message: "unknown tool invocation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("tool invocation failed: {}", err.message),
            });
        }

        serde_json::from_value::<JsToolInvokeOutcome>(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed invoke response: {err}"),
            }
        })
    }

    async fn invoke_command(
        &self,
        callback_id: &str,
        invocation_id: &str,
        facts: JsCommandInvocationFacts,
    ) -> Result<Value, JsBridgeError> {
        // Command handlers can invoke the external history CLI; size them like
        // tool executions rather than control-plane frames. Cancellation uses
        // the same invocation correlation id as tool execution.
        let response = self
            .call_worker_with_timeout(
                "invokeCommand",
                json!({
                    "callbackId": callback_id,
                    "invocationId": invocation_id,
                    "facts": facts,
                }),
                Duration::from_secs(300),
            )
            .await?;
        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invokeCommand".to_owned(),
                message: "unknown command invocation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("command invocation failed: {}", err.message),
            });
        }
        Ok(response.result)
    }

    async fn abort_invocation(
        &self,
        invocation_id: &str,
        reason: Option<String>,
    ) -> Result<(), JsBridgeError> {
        if self.worker.lock().await.is_none() {
            return Ok(());
        }
        let _ = self
            .call_worker_with_timeout(
                "abortInvoke",
                json!({
                    "invocationId": invocation_id,
                    "reason": reason,
                }),
                Duration::from_secs(5),
            )
            .await;
        Ok(())
    }

    async fn invoke_web_route(
        &self,
        callback_id: &str,
        request: JsWebRouteRequest,
    ) -> Result<JsWebRouteResponse, JsBridgeError> {
        // Route bodies are buffered in the migration host facade, so one
        // invocation sizes like a tool execution rather than a control-plane
        // call: slow plugin logic must not trip the control-plane timeout,
        // while a route that never settles still fails instead of hanging the
        // socket exchange forever.
        let response = self
            .call_worker_with_timeout(
                "invokeWebRoute",
                json!({
                    "callbackId": callback_id,
                    "request": request,
                }),
                Duration::from_secs(300),
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invokeWebRoute".to_owned(),
                message: "unknown web route invocation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("web route invocation failed: {}", err.message),
            });
        }

        serde_json::from_value::<JsWebRouteResponse>(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed invokeWebRoute response: {err}"),
            }
        })
    }

    async fn invoke_web_upgrade(
        &self,
        callback_id: &str,
        request: crate::js_bridge::JsWebUpgradeRequest,
    ) -> Result<(), JsBridgeError> {
        // An upgrade handler owns its protocol negotiation for the socket's
        // lifetime, so the invocation sizes like a route execution rather
        // than a control-plane call.
        let response = self
            .call_worker_with_timeout(
                "invokeWebUpgrade",
                json!({
                    "callbackId": callback_id,
                    "request": request,
                }),
                Duration::from_secs(300),
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invokeWebUpgrade".to_owned(),
                message: "unknown web upgrade invocation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("web upgrade invocation failed: {}", err.message),
            });
        }
        Ok(())
    }

    async fn invoke_web_index_tap(
        &self,
        callback_id: &str,
        html: &str,
    ) -> Result<String, JsBridgeError> {
        let response = self
            .call_worker(
                "invokeWebIndexTap",
                json!({
                    "callbackId": callback_id,
                    "html": html,
                }),
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invokeWebIndexTap".to_owned(),
                message: "unknown web index tap invocation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("web index tap invocation failed: {}", err.message),
            });
        }

        serde_json::from_value::<String>(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed invokeWebIndexTap response: {err}"),
            }
        })
    }

    async fn render_tool(
        &self,
        callback_id: &str,
        args: Value,
        value: Value,
    ) -> Result<Value, JsBridgeError> {
        let response = self
            .call_worker(
                "invoke",
                json!({
                    "callbackId": callback_id,
                    "kind": "render",
                    "args": args,
                    "value": value,
                }),
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invoke".to_owned(),
                message: "unknown tool render failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("tool render failed: {}", err.message),
            });
        }
        Ok(response
            .result
            .get("content")
            .cloned()
            .unwrap_or(Value::Null))
    }

    async fn invoke_llm_adapter(
        &self,
        callback_id: &str,
        operation: &str,
        payload: Value,
    ) -> Result<Value, JsBridgeError> {
        let timeout = match operation {
            "streamNext" => Duration::from_secs(24 * 60 * 60),
            "streamClose" => Duration::from_secs(5),
            _ => Duration::from_secs(300),
        };
        let response = self
            .call_worker_with_timeout(
                "invokeLlmAdapter",
                json!({
                    "callbackId": callback_id,
                    "operation": operation,
                    "payload": payload,
                }),
                timeout,
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "invokeLlmAdapter".to_owned(),
                message: "unknown llm adapter invocation failure".to_owned(),
                stack: None,
                specifier: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("llm adapter {operation} failed: {}", err.message),
            });
        }
        Ok(response.result)
    }

    async fn shutdown(&self) -> Result<(), JsBridgeError> {
        let has_worker = self.worker.lock().await.is_some();
        if !has_worker {
            return Ok(());
        }
        let _ = self.call_worker("shutdown", json!({})).await;
        if let Some(mut worker) = self.worker.lock().await.take() {
            let _ = time::timeout(Duration::from_secs(5), worker.child.wait()).await;
            worker.kill().await;
        }
        Ok(())
    }
}

async fn answer_host_invoke(
    frame: Value,
    hosts: Arc<Mutex<HashMap<String, Arc<dyn JsToolInvocationHost>>>>,
    stdin: Arc<Mutex<ChildStdin>>,
    cancellation: oneshot::Receiver<()>,
) {
    let invoke = frame.get("hostInvoke").cloned().unwrap_or(Value::Null);
    let request_id = invoke.get("requestId").and_then(Value::as_u64);
    let invocation_id = invoke
        .get("invocationId")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let service = invoke
        .get("service")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let method = invoke
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let args = invoke.get("args").cloned().unwrap_or(Value::Null);
    let outcome = match (request_id, invocation_id) {
        (Some(_), Some(invocation_id)) => {
            let host = hosts.lock().await.get(&invocation_id).cloned();
            match host {
                Some(host) => {
                    host.invoke_service(&service, &method, args, cancellation)
                        .await
                }
                None => Err(crate::js_bridge::JsHostInvokeError::plain(format!(
                    "tool invocation host unavailable for {invocation_id}"
                ))),
            }
        }
        _ => Err(crate::js_bridge::JsHostInvokeError::plain(
            "malformed host invocation frame",
        )),
    };
    let Some(request_id) = request_id else {
        return;
    };
    let response = match outcome {
        Ok(result) => {
            json!({ "hostResult": { "requestId": request_id, "ok": true, "result": result } })
        }
        Err(error) => {
            json!({ "hostResult": { "requestId": request_id, "ok": false, "error": {
                "message": error.message,
                "name": error.name,
                "code": error.code,
            } } })
        }
    };
    let Ok(mut line) = serde_json::to_string(&response) else {
        return;
    };
    line.push('\n');
    let mut stdin = stdin.lock().await;
    if stdin.write_all(line.as_bytes()).await.is_ok() {
        let _ = stdin.flush().await;
    }
}

async fn answer_service_call(
    frame: Value,
    handler: Option<Arc<dyn JsApprovalHandler>>,
    llm_handler: Option<Arc<dyn JsLlmTopologyHandler>>,
    tool_mirror: Option<(Arc<dyn JsToolMirror>, Arc<dyn JsBridge>)>,
    pending_tool_captures: PendingToolCaptures,
    pending_tool_disposals: PendingToolDisposals,
    web_mirror: Option<(Arc<dyn JsWebRouteMirror>, Arc<dyn JsBridge>)>,
    pending_web_routes: PendingWebRoutes,
    pending_web_disposals: PendingWebDisposals,
    host_handler: Option<Arc<dyn JsHostServiceHandler>>,
    host_surfaces: Arc<std::sync::Mutex<Vec<Arc<dyn JsHostServiceHandler>>>>,
    upgrade_sockets: Arc<std::sync::Mutex<HashMap<String, Arc<dyn JsWebUpgradeSocketSink>>>>,
    stdin: Arc<Mutex<ChildStdin>>,
) {
    let Some(call_id) = frame
        .get("serviceCall")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return;
    };
    let service_name = frame.get("service").and_then(Value::as_str).unwrap_or("");
    if let Some(operation) = service_name.strip_prefix("webUpgradeSocket/") {
        let params = frame.get("params").cloned().unwrap_or(Value::Null);
        let socket_id = params.get("socketId").and_then(Value::as_str).unwrap_or("");
        let socket = upgrade_sockets
            .lock()
            .expect("js upgrade sockets poisoned")
            .get(socket_id)
            .cloned();
        let outcome = match (socket, operation) {
            (Some(socket), "write") => {
                let bytes = params
                    .get("dataBase64")
                    .and_then(Value::as_str)
                    .and_then(|encoded| {
                        base64::engine::general_purpose::STANDARD
                            .decode(encoded)
                            .ok()
                    })
                    .ok_or_else(|| "invalid web upgrade socket write projection".to_owned());
                match bytes {
                    Ok(bytes) => socket.write(bytes).await,
                    Err(message) => Err(message),
                }
            }
            (Some(socket), "end") => socket.end().await,
            (Some(socket), "destroy") => socket.destroy().await,
            (Some(socket), "pause") => socket.pause().await,
            (Some(socket), "resume") => socket.resume().await,
            (None, _) => Err("web upgrade socket transport is closed".to_owned()),
            (Some(_), other) => Err(format!("unknown web upgrade socket operation {other}")),
        };
        if operation == "destroy" && outcome.is_ok() {
            upgrade_sockets
                .lock()
                .expect("js upgrade sockets poisoned")
                .remove(socket_id);
        }
        let response = match outcome {
            Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
            Err(message) => {
                json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
            }
        };
        let Ok(mut line) = serde_json::to_string(&response) else {
            return;
        };
        line.push('\n');
        let mut stdin = stdin.lock().await;
        if stdin.write_all(line.as_bytes()).await.is_ok() {
            let _ = stdin.flush().await;
        }
        return;
    }

    let response = match frame.get("service").and_then(Value::as_str) {
        Some("approval/request") => {
            let parsed = serde_json::from_value::<JsApprovalRequest>(
                frame.get("params").cloned().unwrap_or(Value::Null),
            );
            match (handler, parsed) {
                (Some(handler), Ok(request)) => match handler.request(request).await {
                    Ok(outcome) => {
                        json!({"serviceCall": call_id, "ok": true, "result": outcome})
                    }
                    Err(message) => {
                        json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                    }
                },
                (_, Err(error)) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": format!("invalid approval request projection: {error}")}})
                }
                (None, _) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": "approval service is unavailable"}})
                }
            }
        }
        Some("approval/cancel") => {
            if let (Some(handler), Some(request_id)) = (
                handler,
                frame
                    .get("params")
                    .and_then(|params| params.get("requestId"))
                    .and_then(Value::as_str),
            ) {
                handler.cancel(request_id);
            }
            json!({"serviceCall": call_id, "ok": true, "result": Value::Null})
        }
        Some("tools/registerTool") => {
            let parsed = serde_json::from_value::<JsToolCapture>(
                frame.get("params").cloned().unwrap_or(Value::Null),
            );
            let outcome = match (tool_mirror.as_ref(), parsed) {
                (Some((mirror, bridge)), Ok(capture)) => {
                    mirror.mirror_tool(&capture, bridge.clone())
                }
                (_, Err(error)) => Err(format!("invalid tool topology projection: {error}")),
                (None, Ok(capture)) => {
                    let mut pending = pending_tool_captures
                        .lock()
                        .expect("pending tool topology poisoned");
                    if pending.len() >= MAX_PENDING_WEB_TOPOLOGY_EVENTS {
                        Err("pending tool topology budget exhausted".to_owned())
                    } else {
                        pending.retain(|existing| existing.callback_id != capture.callback_id);
                        pending.push(capture);
                        Ok(())
                    }
                }
            };
            match outcome {
                Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
        Some("tools/disposeTool") => {
            let callback_id = frame
                .get("params")
                .and_then(|params| params.get("callbackId"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let outcome = match (tool_mirror.as_ref(), callback_id) {
                (Some((mirror, _)), Some(callback_id)) => mirror.dispose_tool(&callback_id),
                (_, None) => Err("invalid tool disposal projection".to_owned()),
                (None, Some(callback_id)) => {
                    pending_tool_captures
                        .lock()
                        .expect("pending tool topology poisoned")
                        .retain(|capture| capture.callback_id != callback_id);
                    let mut pending = pending_tool_disposals
                        .lock()
                        .expect("pending tool topology poisoned");
                    if pending.len() >= MAX_PENDING_WEB_TOPOLOGY_EVENTS {
                        Err("pending tool topology budget exhausted".to_owned())
                    } else {
                        pending.push(callback_id);
                        Ok(())
                    }
                }
            };
            match outcome {
                Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
        Some("llm/replaceAdapter") => {
            let parsed = serde_json::from_value::<crate::js_bridge::JsLlmAdapterCapture>(
                frame.get("params").cloned().unwrap_or(Value::Null),
            );
            let outcome = match (llm_handler, parsed) {
                (Some(handler), Ok(capture)) => handler.replace_adapter(&capture),
                (_, Err(error)) => Err(format!("invalid llm adapter topology projection: {error}")),
                (None, _) => Err("llm topology service is unavailable".to_owned()),
            };
            match outcome {
                Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
        Some("llm/disposeAdapter") => {
            let callback_id = frame
                .get("params")
                .and_then(|params| params.get("callbackId"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let outcome = match (llm_handler, callback_id) {
                (Some(handler), Some(callback_id)) => handler.dispose_adapter(&callback_id),
                (_, None) => Err("invalid llm adapter disposal projection".to_owned()),
                (None, _) => Err("llm topology service is unavailable".to_owned()),
            };
            match outcome {
                Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
        Some("web/registerRoute") => {
            let parsed = serde_json::from_value::<JsWebRouteCapture>(
                frame.get("params").cloned().unwrap_or(Value::Null),
            );
            let outcome = match (web_mirror.as_ref(), parsed) {
                (Some((mirror, bridge)), Ok(capture)) => {
                    mirror.mirror_route(&capture, bridge.clone())
                }
                (_, Err(error)) => Err(format!("invalid web route topology projection: {error}")),
                (None, Ok(capture)) => {
                    let mut pending = pending_web_routes
                        .lock()
                        .expect("pending web route topology poisoned");
                    if pending.len() >= MAX_PENDING_WEB_TOPOLOGY_EVENTS {
                        Err("pending web route topology budget exhausted".to_owned())
                    } else {
                        pending.retain(|existing| existing.callback_id != capture.callback_id);
                        pending.push(capture);
                        Ok(())
                    }
                }
            };
            match outcome {
                Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
        Some("web/disposeRoute") => {
            let callback_id = frame
                .get("params")
                .and_then(|params| params.get("callbackId"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let outcome = match (web_mirror.as_ref(), callback_id) {
                (Some((mirror, _)), Some(callback_id)) => mirror.dispose_capture(&callback_id),
                (_, None) => Err("invalid web route disposal projection".to_owned()),
                (None, Some(callback_id)) => {
                    pending_web_routes
                        .lock()
                        .expect("pending web route topology poisoned")
                        .retain(|capture| capture.callback_id != callback_id);
                    let mut pending = pending_web_disposals
                        .lock()
                        .expect("pending web route topology poisoned");
                    if pending.len() >= MAX_PENDING_WEB_TOPOLOGY_EVENTS {
                        Err("pending web route topology budget exhausted".to_owned())
                    } else {
                        pending.push(callback_id);
                        Ok(())
                    }
                }
            };
            match outcome {
                Ok(()) => json!({"serviceCall": call_id, "ok": true, "result": Value::Null}),
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
        other => {
            let service = other.unwrap_or("").to_owned();
            let params = frame.get("params").cloned().unwrap_or(Value::Null);
            let surfaces = host_surfaces
                .lock()
                .expect("js host service surfaces poisoned")
                .clone();
            let mut outcome = Ok(None);
            for surface in surfaces {
                match surface.call(&service, params.clone()).await {
                    Ok(Some(result)) => {
                        outcome = Ok(Some(result));
                        break;
                    }
                    Ok(None) => {}
                    Err(message) => {
                        outcome = Err(message);
                        break;
                    }
                }
            }
            if matches!(outcome, Ok(None)) {
                outcome = match &host_handler {
                    Some(host) => host.call(&service, params).await,
                    None => Ok(None),
                };
            }
            match outcome {
                Ok(Some(result)) => {
                    json!({"serviceCall": call_id, "ok": true, "result": result})
                }
                Ok(None) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": "unknown worker service call"}})
                }
                Err(message) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                }
            }
        }
    };
    let Ok(mut line) = serde_json::to_string(&response) else {
        return;
    };
    line.push('\n');
    let mut stdin = stdin.lock().await;
    if stdin.write_all(line.as_bytes()).await.is_ok() {
        let _ = stdin.flush().await;
    }
}

fn map_import_error(specifier: &str, error: Option<WorkerError>) -> JsBridgeError {
    let err = error.unwrap_or(WorkerError {
        kind: "import".to_owned(),
        message: "unknown import failure".to_owned(),
        stack: None,
        specifier: Some(specifier.to_owned()),
    });
    if err.kind == "module_not_found" {
        JsBridgeError::ModuleNotFound {
            specifier: err.specifier.unwrap_or_else(|| specifier.to_owned()),
            message: err.message,
            location: None,
        }
    } else {
        JsBridgeError::PluginImport {
            specifier: err.specifier.unwrap_or_else(|| specifier.to_owned()),
            message: err.message,
            stack: err.stack,
        }
    }
}

/// Electron main-process compatibility shim materialized by the worker into
/// a worker-private module file and installed as the resolution target for the
/// bare `electron` specifier in both the CJS (`require`) and ESM (`import`)
/// paths. The shim combines real OS-backed `shell` operations, the Electron 44
/// promise-based clipboard contract, and fail-loud stubs for the unavailable
/// window/IPC/application surface; see the file header for exact contracts and
/// memory bounds.
const ELECTRON_SHIM_CJS: &str = include_str!("electron_shim.cjs");

/// Embedded ESM worker script executed by `NodeJsBridge`.
///
/// Mirrors:
/// - `vendor/loader/src/config/utils.ts` (`evaluate`)
/// - `vendor/loader/src/index.ts` (`unwrapExports`)
/// - `vendor/loader/src/config/tree.ts` (`ModuleNotFoundError` classification)
/// - `packages/util/home-paths/src/index.ts` (`dshHomePath`, `dshPath`)
/// - `vendor/cordis/src/fiber.ts` (LIFO `ctx.effect` disposal & rollback)
/// - `vendor/cordis/src/context.ts` service sharing: one worker-global
///   service registry with per-activation ownership, `ctx.inject` deferred
///   activation, and `ctx.on`/`emit` lifecycle delivery
/// - `packages/core/tools/src/index.ts` registration capture: the worker
///   materializes bridge projections of the native `tools`/`systemPrompt`
///   services whose registrations mirror back into the native runtime while
///   the oracle callback closures stay live in this process.
const WORKER_SCRIPT: &str = r#"
import { createInterface } from 'node:readline';
import { EventEmitter } from 'node:events';
import * as NodeModuleApi from 'node:module';
import { createRequire, isBuiltin, Module as NodeModule } from 'node:module';
import { AsyncLocalStorage } from 'node:async_hooks';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { format as formatNode } from 'node:util';
import { Duplex, Readable } from 'node:stream';

const writeRaw = process.stdout.write.bind(process.stdout);
const writeErr = (...args) => {
  try {
    process.stderr.write(args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join(' ') + '\n');
  } catch {
    // ignore stderr failures
  }
};
console.log = writeErr;
console.info = writeErr;
console.warn = writeErr;
console.error = writeErr;
console.debug = writeErr;

// ---------------------------------------------------------------------------
// Cordis logger surface (vendor/cordis/src/logger.ts).
//
// The worker keeps the oracle's one-process logger service semantics: loggers
// are lightweight named facades, every severity fan-outs structured Message
// objects to registered exporter sinks, and exporter registration is a fiber
// effect. Two independent bounded memories are intentional: the oracle-shaped
// service buffer retains at most 1000 structured messages, while each bridge
// activation's diagnostic report retains at most 1000 rendered lines. Custom
// exporter queues belong to the plugin that registered them; the bridge never
// spools messages elsewhere, so slow sinks apply natural synchronous
// backpressure to the logging plugin exactly as they do in the oracle.
// ---------------------------------------------------------------------------

const LOGGER_LEVELS = { error: 0, warn: 1, info: 2, debug: 3 };
const LOGGER_TYPES = ['error', 'info', 'warn', 'debug'];
const LOGGER_BUFFER_LIMIT = 1000;
const C16 = [6, 2, 3, 4, 5, 1];
const C256 = [
  20, 21, 26, 27, 32, 33, 38, 39, 40, 41, 42, 43, 44, 45, 56, 57, 62,
  63, 68, 69, 74, 75, 76, 77, 78, 79, 80, 81, 92, 93, 98, 99, 112, 113,
  129, 134, 135, 148, 149, 160, 161, 162, 163, 164, 165, 166, 167, 168,
  169, 170, 171, 172, 173, 178, 179, 184, 185, 196, 197, 198, 199, 200,
  201, 202, 203, 204, 205, 206, 207, 208, 209, 214, 215, 220, 221,
];

function pushBounded(list, item, limit) {
  list.push(item);
  const overflow = list.length - limit;
  if (overflow === 1) list.shift();
  else if (overflow > 1) list.splice(0, overflow);
}

function hyphenate(source) {
  const output = [];
  let state = 'delim';
  for (let i = 0; i < source.length; i++) {
    const code = source.charCodeAt(i);
    if (code >= 65 && code <= 90) {
      if (state === 'upper') {
        const next = source.charCodeAt(i + 1);
        if (next >= 97 && next <= 122) output.push(45);
        output.push(code + 32);
      } else {
        if (state !== 'delim') output.push(45);
        output.push(code + 32);
      }
      state = 'upper';
    } else if (code >= 97 && code <= 122) {
      output.push(code);
      state = 'lower';
    } else if (code === 45 || code === 95) {
      if (state !== 'delim') output.push(45);
      state = 'delim';
    } else {
      output.push(code);
    }
  }
  return String.fromCharCode(...output);
}

function resolveFiberDisplayName(fiber, fallback = 'root') {
  let current = fiber;
  while (current) {
    if (current.runtime?.name) return current.runtime.name;
    const next = current.parent?.fiber ?? current.parent;
    if (!next || next === current) break;
    current = next;
  }
  return fallback;
}

function loggerColor(exporter, code, value, decoration = '') {
  if (!exporter.colors) return '' + value;
  return `\u001b[3${code < 8 ? code : '8;5;' + code}${exporter.colors >= 2 ? decoration : ''}m${value}\u001b[0m`;
}

function loggerCode(name, level) {
  let hash = 0;
  for (let i = 0; i < name.length; i++) {
    hash = ((hash << 3) - hash) + name.charCodeAt(i) + 13;
    hash |= 0;
  }
  const colors = !level ? [] : level >= 2 ? C256 : C16;
  return colors[Math.abs(hash) % colors.length];
}

const defaultLoggerFormatters = {
  s: (value) => String(value),
  d: (value) => Math.trunc(Number(value)),
  i: (value) => Math.trunc(Number(value)),
  f: (value) => Number(value),
  o: (value) => JSON.stringify(value),
  O: (value) => JSON.stringify(value),
  c: () => '',
  C: (value, exporter, message) => loggerColor(exporter, loggerCode(message.name, exporter.colors), value),
};

function formatLoggerMessage(exporter, message) {
  const args = message.args.slice();
  if (args[0] instanceof Error) {
    args[0] = args[0].stack || args[0].message;
    args.unshift('%s');
  } else if (typeof args[0] !== 'string') {
    args.unshift('%o');
  }

  let format = args.shift();
  format = format.replace(/%([a-zA-Z%])/g, (match, char) => {
    if (match === '%%') return '%';
    const formatter = exporter.formatters?.[char] ?? defaultLoggerFormatters[char];
    if (typeof formatter === 'function') {
      const value = args.shift();
      return formatter(value, exporter, message);
    }
    return match;
  });

  const objectFormatter = exporter.formatters?.o ?? defaultLoggerFormatters.o;
  for (let arg of args) {
    if (typeof arg === 'object' && arg) {
      arg = objectFormatter(arg, exporter, message);
    }
    format += ' ' + arg;
  }

  const { maxLength = 10240 } = exporter;
  return format.split(/\r?\n/g).map((line) => {
    return line.slice(0, maxLength) + (line.length > maxLength ? '...' : '');
  }).join('\n');
}

function isAggregateLogError(error) {
  return error instanceof Error && Array.isArray(error.errors);
}

const bridgeLoggerState = {
  snMessage: 0,
  snExporter: 0,
  exporters: new Map(),
  buffer: [],
  bufferSize: LOGGER_BUFFER_LIMIT,
};

function exportLoggerMessage(logger, type, args, sinks) {
  if (args.length === 1 && args[0] instanceof Error) {
    if (args[0].cause) {
      exportLoggerMessage(logger, type, [args[0].cause], sinks);
    } else if (isAggregateLogError(args[0]) && args[0].errors.length) {
      for (const error of args[0].errors) {
        exportLoggerMessage(logger, type, [error], sinks);
      }
      return;
    }
  }

  const level = LOGGER_LEVELS[type];
  const sn = ++bridgeLoggerState.snMessage;
  const ts = Date.now();
  for (const exporter of sinks()) {
    const targetLevel = exporter.levels?.[logger.name] ?? exporter.levels?.default ?? logger.level ?? LOGGER_LEVELS.info;
    if (targetLevel < level) continue;
    const message = { sn, ts, type, level, name: logger.name, ...logger.meta, args };
    exporter.export(message);
  }
}

function makeLoggerFacade(service, options) {
  const logger = {
    name: options.name,
    meta: options.meta,
    level: options.level,
  };
  for (const type of LOGGER_TYPES) {
    logger[type] = (...args) => exportLoggerMessage(logger, type, args, service.activeSinks);
  }
  return logger;
}

function createLoggerService({ fallbackName, fiberRef, interceptRef, isActive, registerEffect, capture }) {
  const captureExporter = {
    export(message) {
      const rendered = formatLoggerMessage(captureExporter, message);
      capture({
        level: message.type,
        message: message.name ? `${message.name}: ${rendered}` : rendered,
      });
    },
  };
  const service = {
    activeSinks() {
      return [captureExporter, ...bridgeLoggerState.exporters.values()];
    },
  };
  const loggerService = (name) => {
    const intercept = interceptRef?.()?.logger ?? {};
    const fiber = fiberRef?.();
    const resolvedName = name ?? intercept.name ?? hyphenate(fallbackName() ?? 'root');
    return makeLoggerFacade(service, {
      name: resolvedName,
      level: intercept.level,
      meta: { fiber: fiber && typeof WeakRef === 'function' ? new WeakRef(fiber) : fiber },
    });
  };
  for (const type of LOGGER_TYPES) {
    Object.defineProperty(loggerService, type, {
      value: (...args) => loggerService()[type](...args),
      writable: true,
      configurable: true,
    });
  }
  Object.defineProperty(loggerService, 'exporter', {
    value(exporter) {
      if (!isActive()) throw new Error('INACTIVE_EFFECT');
      const id = ++bridgeLoggerState.snExporter;
      bridgeLoggerState.exporters.set(id, exporter);
      let disposed = false;
      const dispose = () => {
        if (disposed) return;
        disposed = true;
        bridgeLoggerState.exporters.delete(id);
      };
      registerEffect(dispose);
      return dispose;
    },
    writable: true,
    configurable: true,
  });
  loggerService.buffer = bridgeLoggerState.buffer;
  Object.defineProperty(loggerService, 'bufferSize', {
    get: () => bridgeLoggerState.bufferSize,
    set: (value) => {
      bridgeLoggerState.bufferSize = value;
    },
    configurable: true,
  });
  loggerService.exporters = bridgeLoggerState.exporters;
  return loggerService;
}

// Install the oracle service's built-in bounded buffer exporter. It has no id
// removal API because it belongs to the root service for the worker lifetime.
bridgeLoggerState.exporters.set(++bridgeLoggerState.snExporter, {
  export(message) {
    pushBounded(bridgeLoggerState.buffer, message, bridgeLoggerState.bufferSize);
  },
});

// ---------------------------------------------------------------------------
// Electron compatibility surface.
//
// Oracle facts (ts-oracle `apps/desktop/src/host-process.ts` and
// `node-environment.ts`): plugins run in the Electron binary's
// ELECTRON_RUN_AS_NODE mode, which is a plain Node.js runtime. This worker is
// likewise plain Node.js, so `process.versions.electron` deliberately remains
// undefined. The bare `electron` specifier is intercepted only to provide the
// headless-meaningful compatibility module: real OS-backed shell operations,
// the Electron 44 clipboard contract, and fail-loud stubs for lifecycle,
// window, and IPC surfaces that cannot exist in this host.
// ---------------------------------------------------------------------------
const ELECTRON_SHIM_SOURCE = __DSH_ELECTRON_SHIM_SOURCE_JSON__;
let electronCompatHooks;

function installElectronCompat() {
  if (typeof ELECTRON_SHIM_SOURCE !== 'string' || ELECTRON_SHIM_SOURCE.length === 0) return;
  let shimPath;
  try {
    // The module file is worker-private RAII state: one small file per live
    // worker, written before any plugin load and removed on normal worker
    // exit. This avoids both a shared mutable cache and cross-worker pruning
    // races. If the kernel terminates the worker with SIGKILL the worst-case
    // residue is one bounded shim file in the system temporary directory.
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dsh-electron-compat-'));
    shimPath = path.join(dir, 'electron.cjs');
    fs.writeFileSync(shimPath, ELECTRON_SHIM_SOURCE, { mode: 0o600 });
    process.once('exit', () => {
      try { fs.rmSync(dir, { recursive: true, force: true }); } catch {
        // Shutdown cleanup is best-effort; the file is bounded and non-executable data.
      }
    });
  } catch (error) {
    writeErr('dsh: electron compatibility shim materialization failed:', error?.message ?? error);
    return;
  }

  // CJS interception: exact bare specifier only. The real electron module has
  // no subpath exports relevant to this compatibility surface.
  const originalLoad = NodeModule._load;
  NodeModule._load = function (request, parent, isMain) {
    if (request === 'electron') return originalLoad.call(this, shimPath, parent, isMain);
    return originalLoad.call(this, request, parent, isMain);
  };

  // ESM interception. Prefer Node's synchronous in-process hook registration so
  // a fast inspect/activate message cannot race a worker-thread hook startup;
  // retain the data-URL registration path for older supported Node runtimes.
  try {
    const shimHref = pathToFileURL(shimPath).href;
    if (typeof NodeModuleApi.registerHooks === 'function') {
      // Keep the handle reachable for the worker lifetime; the object owns
      // explicit deregistration in Node's hook API.
      electronCompatHooks = NodeModuleApi.registerHooks({
        resolve(specifier, context, next) {
          if (specifier === 'electron') return { url: shimHref, shortCircuit: true };
          return next(specifier, context);
        },
      });
    } else {
      const hooksSource = 'export async function resolve(specifier, context, next) {\n' +
        '  if (specifier === \'electron\') return { url: ' + JSON.stringify(shimHref) + ', shortCircuit: true };\n' +
        '  return next(specifier, context);\n' +
        '}\n';
      NodeModuleApi.register('data:text/javascript,' + encodeURIComponent(hooksSource));
    }
  } catch (error) {
    writeErr('dsh: electron compatibility ESM hooks unavailable:', error?.message ?? error);
  }
}

installElectronCompat();

function expandTilde(input) {
  if (input === '~') return os.homedir();
  if (input.startsWith('~/') || input.startsWith('~\\')) {
    return path.join(os.homedir(), input.slice(2));
  }
  return input;
}

function resolveDshHome(configured, env) {
  const raw = typeof configured === 'string' && configured.trim() !== ''
    ? configured
    : (typeof env.DSH_HOME === 'string' && env.DSH_HOME.trim() !== '' ? env.DSH_HOME : undefined);
  if (raw !== undefined) {
    return path.resolve(expandTilde(raw.trim()));
  }
  return path.resolve(path.join(os.homedir(), '.dsh'));
}

function makePathHelpers(scope, effectiveEnv) {
  const defaultHome = scope?.dshHome ?? undefined;
  const dshHomePath = (...segments) => path.join(resolveDshHome(defaultHome, effectiveEnv), ...segments);
  const dshPath = (location, ...segments) => {
    if (typeof location === 'string') {
      return path.join(resolveDshHome(defaultHome, effectiveEnv), location, ...segments);
    }
    return path.join(resolveDshHome(location?.dshHome ?? defaultHome, effectiveEnv), location.category, ...segments);
  };
  return { dshHomePath, dshPath };
}

function makeScopedProcess(scope, effectiveEnv) {
  const cwdOverride = scope?.cwd ?? undefined;
  return new Proxy(process, {
    get(target, prop, receiver) {
      if (prop === 'env') return effectiveEnv;
      if (prop === 'cwd') return () => cwdOverride ?? target.cwd();
      const value = Reflect.get(target, prop, receiver);
      return typeof value === 'function' ? value.bind(target) : value;
    },
  });
}

// ---------------------------------------------------------------------------
// Worker-global cordis service runtime.
//
// Mirrors vendor/cordis service semantics for plugins co-resident in this
// worker: services provided by one plugin are visible to every other plugin,
// ownership is per activation, and `ctx.inject` callbacks fire once their
// dependency set is fully present.
// ---------------------------------------------------------------------------

const serviceRegistry = Object.create(null);
const serviceOwners = new Map();
// Oracle isolation labels are symbols. Scoped provisions live outside the
// root serviceRegistry so an isolated child neither overwrites nor observes
// the parent scope accidentally. The outer map is bounded by live scope
// labels and entries are removed when their owning activation is disposed.
const scopedServiceRegistry = new Map();
const contextProps = Object.create(null);
// Runtime records are retained only while at least one fiber is live;
// registerRuntimeFiber removes empty records during activation teardown.
const pluginRuntimes = new Map();
const pendingInjects = [];
const lifecycleListeners = new Map();
const CORDIS_ROOT_SYMBOL = Symbol.for('cordis.root');
const CORDIS_EFFECT_SYMBOL = Symbol.for('cordis.effect');
const CORDIS_ISOLATE_SYMBOL = Symbol.for('cordis.isolate');
const CORDIS_INTERCEPT_SYMBOL = Symbol.for('cordis.intercept');
const CORDIS_FILTER_SYMBOL = Symbol.for('cordis.filter');
const CORDIS_SHADOW_SYMBOL = Symbol.for('cordis.shadow');

function ownOrInherited(object, key) {
  return object != null && key in object;
}

function contextIsolateTable(ctx) {
  return ctx?.[CORDIS_ISOLATE_SYMBOL] ?? getWorkerRootContext()[CORDIS_ISOLATE_SYMBOL];
}

function isolationLabel(ctx, name, create = false) {
  const rootTable = getWorkerRootContext()[CORDIS_ISOLATE_SYMBOL];
  if (create && rootTable[name] === undefined) rootTable[name] = Symbol(name);
  const table = contextIsolateTable(ctx);
  return ownOrInherited(table, name) ? table[name] : rootTable[name];
}

function hasIsolationBoundary(ctx, name) {
  const table = ctx?.[CORDIS_ISOLATE_SYMBOL];
  return table != null && Object.prototype.hasOwnProperty.call(table, name);
}

function scopedLabelStore(label) {
  let store = scopedServiceRegistry.get(label);
  if (!store) {
    store = new Map();
    scopedServiceRegistry.set(label, store);
  }
  return store;
}

function serviceRecordInScope(ctx, name) {
  const label = isolationLabel(ctx, name);
  const scoped = label === undefined ? undefined : scopedServiceRegistry.get(label)?.get(name);
  if (scoped) return { present: true, value: scoped.value, scoped: true };
  if (hasIsolationBoundary(ctx, name)) return { present: false, value: undefined, scoped: true };
  if (serviceOwners.has(name)) return { present: true, value: serviceRegistry[name], scoped: false };
  return { present: false, value: undefined, scoped: false };
}

function lookupScopedService(ctx, name) {
  const label = isolationLabel(ctx, name);
  const scoped = label === undefined ? undefined : scopedServiceRegistry.get(label)?.get(name);
  if (scoped) return scoped.value;
  // An own isolate entry is a hard lookup boundary in cordis: even when the
  // label coincidentally matches an ancestor label, the child does not fall
  // back to an injected ancestor implementation.
  if (hasIsolationBoundary(ctx, name)) return undefined;
  return serviceRegistry[name];
}

function publishScopedService(ctx, name, value, owner) {
  const label = isolationLabel(ctx, name, true);
  const rootLabel = getWorkerRootContext()[CORDIS_ISOLATE_SYMBOL][name];
  if (hasIsolationBoundary(ctx, name) || label !== rootLabel) {
    const store = scopedLabelStore(label);
    if (store.has(name)) throw new Error(`service "${name}" has been registered`);
    store.set(name, { value, owner });
    const unpublish = () => {
      const store = scopedServiceRegistry.get(label);
      const current = store?.get(name);
      if (current?.owner !== owner) return false;
      store.delete(name);
      if (store.size === 0) scopedServiceRegistry.delete(label);
      return true;
    };
    unpublish.scoped = true;
    return unpublish;
  }
  if (serviceOwners.has(name)) throw new Error(`service "${name}" has been registered`);
  serviceRegistry[name] = value;
  serviceOwners.set(name, owner);
  if (name === 'typert') installTypertRegistryMirror(value);
  const unpublish = () => {
    if (serviceOwners.get(name) !== owner) return false;
    delete serviceRegistry[name];
    serviceOwners.delete(name);
    return true;
  };
  unpublish.scoped = false;
  return unpublish;
}

function writeServiceValue(ctx, name, value, owner) {
  const label = isolationLabel(ctx, name);
  const scoped = label === undefined ? undefined : scopedServiceRegistry.get(label)?.get(name);
  if (scoped) {
    if (scoped.owner !== owner) throw new Error(`cannot set property "${name}" in multiple fibers`);
    scoped.value = value;
    return true;
  }
  if (!serviceOwners.has(name)) throw new Error(`cannot set property "${name}" without provide`);
  if (serviceOwners.get(name) !== owner) throw new Error(`cannot set property "${name}" in multiple fibers`);
  serviceRegistry[name] = value;
  return true;
}

function serviceOwnerInScope(ctx, name) {
  const label = isolationLabel(ctx, name);
  const scoped = label === undefined ? undefined : scopedServiceRegistry.get(label)?.get(name);
  if (scoped) return scoped.owner;
  return serviceOwners.get(name);
}

function normalizePluginRuntime(plugin) {
  const callback = typeof plugin === 'function'
    ? plugin
    : plugin && typeof plugin.apply === 'function'
      ? plugin.apply
      : undefined;
  if (!callback) return undefined;
  let runtime = pluginRuntimes.get(callback);
  if (!runtime) {
    const fibers = [];
    runtime = {
      name: plugin.name === 'apply' ? undefined : plugin.name,
      fibers,
      callback,
      Config: plugin.Config,
    };
    pluginRuntimes.set(callback, runtime);
  }
  return runtime;
}

function registerRuntimeFiber(plugin, fiber) {
  const runtime = normalizePluginRuntime(plugin);
  if (!runtime) return undefined;
  runtime.fibers.push(fiber);
  fiber.runtime = runtime;
  return () => {
    const index = runtime.fibers.indexOf(fiber);
    if (index >= 0) runtime.fibers.splice(index, 1);
    if (runtime.fibers.length === 0) pluginRuntimes.delete(runtime.callback);
  };
}

function makeRegistryService(getCtx) {
  return {
    get counter() {
      return nextLoaderFiberUid++;
    },
    get size() {
      return pluginRuntimes.size;
    },
    resolve(plugin) {
      try {
        if (typeof plugin === 'function') return plugin;
        if (plugin && typeof plugin.apply === 'function') return plugin.apply;
      } catch {}
      return undefined;
    },
    get(plugin) {
      const key = this.resolve(plugin);
      return key && pluginRuntimes.get(key);
    },
    has(plugin) {
      const key = this.resolve(plugin);
      return !!key && pluginRuntimes.has(key);
    },
    delete(plugin) {
      const key = this.resolve(plugin);
      const runtime = key && pluginRuntimes.get(key);
      if (!runtime) return undefined;
      pluginRuntimes.delete(key);
      for (const fiber of [...runtime.fibers]) void fiber.dispose?.();
      return runtime;
    },
    keys() { return pluginRuntimes.keys(); },
    values() { return pluginRuntimes.values(); },
    entries() { return pluginRuntimes.entries(); },
    forEach(callback) { return pluginRuntimes.forEach(callback); },
    inject(deps, callback) { return getCtx().inject(deps, callback); },
    plugin(plugin, config) { return getCtx().plugin(plugin, config); },
  };
}

function isBailed(value) {
  return value !== null && value !== false && value !== undefined;
}

function normalizeListenerOptions(options) {
  if (options && typeof options === 'object') return options;
  return { prepend: options };
}

function resolveEventDispatch(type, args) {
  const thisArg = typeof args[0] === 'object' || typeof args[0] === 'function' ? args.shift() : null;
  const name = args.shift();
  if ((typeof name !== 'string' || !name.startsWith('internal/')) && lifecycleListeners.get('internal/dispatch')?.length) {
    workerEvents.emit('internal/dispatch', type, name, args, thisArg);
  }
  const filter = thisArg?.[CORDIS_FILTER_SYMBOL];
  const callbacks = [...(lifecycleListeners.get(name) ?? [])]
    .filter((hook) => hook.global || !filter || filter.call(thisArg, hook.ctx))
    .map((hook) => {
      if (hook.activation === undefined) return hook.callback;
      // Oracle listener execution resumes the registering fiber. Registrations
      // made by a lazy `internal/service` listener therefore belong to that
      // listener's activation, not to whichever provider activation emitted
      // the service binding.
      return function (...args) {
        const previous = currentActivation;
        currentActivation = hook.activation;
        try {
          return Reflect.apply(hook.callback, this, args);
        } finally {
          currentActivation = previous;
        }
      };
    });
  return [thisArg, callbacks, name];
}

function registerEventListener(name, listener, options, ctx) {
  if (typeof listener !== 'function') return () => false;
  const normalized = normalizeListenerOptions(options);
  const hook = { ctx, callback: listener, activation: currentActivation, ...normalized };
  const hooks = lifecycleListeners.get(name) ?? [];
  if (!lifecycleListeners.has(name)) lifecycleListeners.set(name, hooks);
  if (normalized.prepend) hooks.unshift(hook);
  else hooks.push(hook);
  return () => {
    const current = lifecycleListeners.get(name);
    if (!current) return false;
    const index = current.indexOf(hook);
    if (index < 0) return false;
    current.splice(index, 1);
    if (current.length === 0) lifecycleListeners.delete(name);
    return true;
  };
}

const workerEvents = {
  dispatch(type, args) {
    const [thisArg, callbacks] = resolveEventDispatch(type, args);
    return callbacks.map((callback) => callback.bind(thisArg));
  },
  async parallel(...args) {
    const [thisArg, callbacks, name] = resolveEventDispatch('parallel', args);
    const results = await Promise.allSettled(callbacks.map(async (callback) => Reflect.apply(callback, thisArg, args)));
    const errors = results.filter((result) => result.status === 'rejected');
    if (!errors.length) return;
    const label = typeof name === 'symbol' ? String(name) : `"${name}"`;
    throw new AggregateError(errors.map((error) => error.reason), `one or more listeners of event ${label} failed`);
  },
  emit(...args) {
    const [thisArg, callbacks] = resolveEventDispatch('emit', args);
    for (const callback of callbacks) Reflect.apply(callback, thisArg, args);
  },
  async serial(...args) {
    const [thisArg, callbacks] = resolveEventDispatch('serial', args);
    for (const callback of callbacks) {
      const result = await Reflect.apply(callback, thisArg, args);
      if (isBailed(result)) return result;
    }
    return undefined;
  },
  bail(...args) {
    const [thisArg, callbacks] = resolveEventDispatch('bail', args);
    for (const callback of callbacks) {
      const result = Reflect.apply(callback, thisArg, args);
      if (isBailed(result)) return result;
    }
    return undefined;
  },
  waterfall(...args) {
    const [thisArg, callbacks] = resolveEventDispatch('waterfall', args);
    const inner = args.pop() ?? (() => undefined);
    const pending = [...callbacks];
    const dispatch = () => {
      const callback = pending.shift();
      if (!callback) return inner();
      let called = false;
      const next = () => {
        if (called) throw new Error('next() called multiple times');
        called = true;
        return dispatch();
      };
      return Reflect.apply(callback, thisArg, [...args, next]);
    };
    return dispatch();
  },
  on(name, listener, options) {
    const dispose = registerEventListener(name, listener, options, activationContext.getStore()?.ctx ?? null);
    if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
    return dispose;
  },
  once(name, listener, options) {
    let dispose = () => false;
    dispose = this.on(name, function (...args) {
      dispose();
      return listener.apply(this, args);
    }, options);
    return dispose;
  },
};
serviceRegistry.events = workerEvents;
serviceOwners.set('events', 'cordis-core');

function forgetPendingInject(pending) {
  const index = pendingInjects.indexOf(pending);
  if (index >= 0) pendingInjects.splice(index, 1);
}

function servicePresent(name, scopeServices, serviceNames, ctx) {
  // Injection is a live-service dependency, not topology knowledge. Native
  // service names cross in serviceNames so `!!js` feature tests can observe
  // the composition, but their objects do not exist inside this worker unless
  // an explicit bridge projection was installed or a legacy plugin publishes
  // the service here. Treating the bare name as present fired callbacks with
  // the `{}` lookup placeholder before the real legacy provider activated.
  void serviceNames;
  if (ctx !== undefined) return serviceRecordInScope(ctx, name).present;
  if (serviceOwners.has(name)) return true;
  if (scopeServices && Object.prototype.hasOwnProperty.call(scopeServices, name)) return true;
  return false;
}

function scheduleInjectCallback(pending) {
  // Fiber._reload yields once before executing a dependency body, so injection
  // never re-enters the still-running outer apply frame. Each callback runs on
  // the oracle fiber child (`parent.extend({ fiber })`), not the shared parent:
  // scoped service-boundary shadows are own properties of that child and must
  // not race with sibling injections.
  queueMicrotask(() => {
    if (pending.activation && !pending.activation.active) return;
    // AsyncLocalStorage carries the owning activation across every await and
    // timer spawned inside the body, so deferred captures attribute to the
    // same fiber instead of depending on synchronous global-restore timing.
    activationContext.run(pending.activation ?? null, () => {
      try {
        const result = pending.callback(Object.create(pending.ctx));
        if (result && typeof result.then === 'function') {
          // Oracle inject bodies may be async fibers. Their eventual rejection is
          // a plugin activation diagnostic, never a worker-process fatal
          // unhandled rejection: one plugin must not take every other plugin's
          // live callbacks down with it.
          Promise.resolve(result).catch((error) => {
            writeErr(`cordis async inject callback failed: ${error?.message ?? error}`);
          });
        }
      } catch (error) {
        writeErr(`cordis inject callback failed: ${error?.message ?? error}`);
      }
    });
  });
}

function firePendingInjects() {
  for (let index = pendingInjects.length - 1; index >= 0; index -= 1) {
    const pending = pendingInjects[index];
    if (pending.deps.every((dep) => servicePresent(dep, pending.scopeServices, pending.serviceNames, pending.ctx))) {
      pendingInjects.splice(index, 1);
      scheduleInjectCallback(pending);
    }
  }
}

function notifyHost(event, args) {
  writeRaw(JSON.stringify({ id: 0, notify: { event, args: sanitizeJson(args) } }) + '\n');
}

const pendingServiceCalls = new Map();
let nextServiceCallId = 1;

function hostServiceCall(service, params) {
  const serviceCall = `svc-${nextServiceCallId++}`;
  return new Promise((resolve, reject) => {
    pendingServiceCalls.set(serviceCall, { resolve, reject });
    writeRaw(JSON.stringify({ serviceCall, service, params: sanitizeJson(params) }) + '\n');
  });
}

function resolveServiceCall(frame) {
  const pending = pendingServiceCalls.get(frame.serviceCall);
  if (!pending) return true;
  pendingServiceCalls.delete(frame.serviceCall);
  if (frame.ok) {
    pending.resolve(frame.result);
  } else {
    pending.reject(new Error(frame.error?.message ?? 'native service call failed'));
  }
  return true;
}

// ---------------------------------------------------------------------------
// Agent-plane and subagent-plane mirror projections.
//
// In the oracle both services are live in-process objects: `ctx.agents` is the
// canonical live-Agent registry and `ctx.subagents` the activation-owned tree
// runtime. Object identity and oracle-synchronous reads (`rootOf`,
// `manager.resident`, `agents.list`) cannot cross the JSON transport, so the
// native host pushes roster/tree snapshots (`pushEvent` frames) whenever the
// canonical registries change and these projections maintain a local mirror.
// Operations forward to the native service, which re-resolves exact live
// identity facts against the canonical registry — preserving the oracle's
// authority rule that stale or forged Agent references are rejected.
// ---------------------------------------------------------------------------

const agentMirror = new Map();
const agentFactsById = new Map();
const subagentMirror = {
  links: new Map(),
  providers: new Map(),
  maxActive: 0,
};
const residentMirror = new Map();

function agentIdOf(value) {
  if (typeof value === 'string') return value;
  if (value && typeof value.id === 'string') return value.id;
  return undefined;
}

function wireSessionEvent(event) {
  const wire = { ...event };
  if (wire.kind !== undefined && wire.type === undefined) {
    wire.type = wire.kind;
    delete wire.kind;
  }
  return sanitizeJson(wire);
}

function mirroredSessionHeader(id, facts, current) {
  const published = facts.sessionHeader && typeof facts.sessionHeader === 'object'
    ? facts.sessionHeader
    : {};
  return {
    ...current,
    ...published,
    id: published.id ?? id,
    parentSession: facts.parentSessionId,
    cwd: facts.cwd,
  };
}

function mirrorSessionFacts(agentId, invocation) {
  const agent = mirrorAgent(agentId);
  const session = agent.session;
  if (Number.isSafeInteger(invocation.inheritedEventCount)) {
    session.inheritedEventCount = invocation.inheritedEventCount;
  }
  const facts = agentFactsById.get(agentId) ?? {};
  session.header = mirroredSessionHeader(agentId, facts, session.header);
  return { agent, session };
}

function applySessionEventsToMirror(agentId, invocation) {
  const { session } = mirrorSessionFacts(agentId, invocation);
  for (const raw of invocation.sessionEvents ?? []) {
    const event = wireSessionEvent(raw);
    if (!Number.isSafeInteger(event.seq)) continue;
    if (event.seq < session.events.length) {
      // Exact committed history is immutable. A repeated suffix is idempotent;
      // a changed prefix would indicate cross-generation mirror corruption, so
      // fail loudly rather than allowing projections to fold mixed history.
      const prior = session.events[event.seq];
      if (JSON.stringify(prior) !== JSON.stringify(event)) {
        throw new Error(`session event mirror conflict at seq ${event.seq}`);
      }
      continue;
    }
    if (event.seq !== session.events.length) {
      throw new Error(`session event mirror gap before seq ${event.seq}`);
    }
    session.events.push(event);
    session.seq = event.seq + 1;
    if (event.surfaceOp === 'append' || event.surfaceOp === undefined) {
      if (event.surfaceOp === 'append') session.surface.nodes.push(event.seq);
    } else if (typeof event.surfaceOp === 'object' && event.surfaceOp !== null) {
      const replace = event.surfaceOp.replace ?? event.surfaceOp.splice;
      if (replace && Number.isSafeInteger(replace.start) && Number.isSafeInteger(replace.end)) {
        session.surface.nodes = session.surface.nodes.filter((seq) => seq < replace.start || seq > replace.end);
      }
      if (event.surfaceOp === 'replace' || replace) session.surface.nodes.push(event.seq);
    }
    workerEvents.emit('session/event', session, event);
  }
  return session;
}

function mirrorAgent(id) {
  const existing = agentMirror.get(id);
  if (existing !== undefined) return existing;
  const facts = agentFactsById.get(id) ?? {};
  const disposers = new Set();
  const listeners = new Map();
  const agent = {
    id,
    session: {
      id,
      header: mirroredSessionHeader(id, facts, {}),
      inheritedEventCount: 0,
      seq: 0,
      events: [],
      surface: { nodes: [] },
      eventAt(seq) {
        return this.events[seq];
      },
      snapshotEvents(from = 0, to = this.seq) {
        return this.events.slice(from, to);
      },
    },
    followup(message) {
      return hostServiceCall('agents/message', { agentId: id, kind: 'followup', message });
    },
    steer(message) {
      return hostServiceCall('agents/message', { agentId: id, kind: 'steer', message });
    },
    inject(message) {
      return hostServiceCall('agents/message', { agentId: id, kind: 'inject', message });
    },
    whenIdle() {
      return hostServiceCall('agents/whenIdle', { agentId: id }).then(() => undefined);
    },
  };
  agent.ctx = {
    effect(disposer) {
      if (typeof disposer === 'function') disposers.add(disposer);
    },
    on(event, listener) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(listener);
      return () => listeners.get(event)?.delete(listener);
    },
    tools: {
      restrict(filter) {
        const ask = hostServiceCall('agents/restrictTools', { agentId: id, filter }).catch(() => undefined);
        let revoked = false;
        return () => {
          if (revoked) return;
          revoked = true;
          void ask.then((revocationId) => {
            if (typeof revocationId === 'string') {
              return hostServiceCall('agents/revokeToolsRestriction', { agentId: id, revocationId }).catch(() => undefined);
            }
            return undefined;
          });
        };
      },
    },
    __dispose() {
      for (const dispose of [...disposers]) {
        try { dispose(); } catch { /* disposal containment */ }
      }
      disposers.clear();
      listeners.clear();
    },
  };
  agentMirror.set(id, agent);
  return agent;
}

function applyAgentFacts(facts) {
  agentFactsById.set(facts.id, facts);
  const agent = agentMirror.get(facts.id);
  if (agent !== undefined) {
    agent.session.header = mirroredSessionHeader(facts.id, facts, agent.session.header);
  }
}

function applyAgentSnapshot(roster) {
  if (!Array.isArray(roster)) return;
  const seen = new Set();
  for (const facts of roster) {
    if (!facts || typeof facts.id !== 'string') continue;
    seen.add(facts.id);
    applyAgentFacts(facts);
    mirrorAgent(facts.id);
  }
  for (const [id, agent] of [...agentMirror]) {
    if (seen.has(id)) continue;
    agent.ctx.__dispose();
    agentMirror.delete(id);
    agentFactsById.delete(id);
  }
}

function applySubagentSnapshot(snapshot) {
  if (!snapshot || typeof snapshot !== 'object') return;
  subagentMirror.links.clear();
  for (const child of snapshot.children ?? []) {
    if (!child || typeof child.childId !== 'string') continue;
    subagentMirror.links.set(child.childId, {
      parentId: child.parentId,
      rootId: child.rootId,
      ancestors: Array.isArray(child.ancestors) ? [...child.ancestors] : [],
    });
  }
  subagentMirror.providers.clear();
  for (const provider of snapshot.providers ?? []) {
    if (!provider || typeof provider.name !== 'string') continue;
    subagentMirror.providers.set(provider.name, provider);
  }
  subagentMirror.maxActive = typeof snapshot.maxActive === 'number' ? snapshot.maxActive : 0;
  residentMirror.clear();
  for (const [childId, link] of subagentMirror.links) {
    const root = agentMirror.get(link.rootId);
    if (root === undefined) continue;
    residentMirror.set(childId, {
      root,
      childId,
      ancestors: [...link.ancestors],
      path: childId,
    });
  }
}

function applyPushEvent(event) {
  if (!event || typeof event.name !== 'string') return;
  if (event.name === 'agents/snapshot') applyAgentSnapshot(event.args);
  else if (event.name === 'subagents/snapshot') applySubagentSnapshot(event.args);
  else if (event.name === 'sessions/snapshot') applySessionSnapshot(event.args);
  else if (event.name === 'webUpgradeSocket') deliverUpgradeSocketEvent(event.args);
}

function makeAgentsProjection() {
  return {
    __bridgeProjection: 'agents',
    list() {
      return [...agentMirror.values()];
    },
    get(id) {
      return agentMirror.get(agentIdOf(id) ?? '');
    },
  };
}

function makeSubagentsProjection() {
  const manager = {
    resident: residentMirror,
    deliverToMember(root, childId, content, options) {
      return hostServiceCall('subagents/deliverToMember', {
        rootId: agentIdOf(root),
        childId: agentIdOf(childId),
        content,
        source: options?.source,
        delivery: options?.delivery,
      });
    },
    dispose(activation) {
      const childId = typeof activation === 'string'
        ? activation
        : activation?.childId ?? activation?.id;
      return hostServiceCall('subagents/disposeMember', { childId: agentIdOf(childId) });
    },
  };
  return {
    __bridgeProjection: 'subagents',
    manager,
    rootOf(caller) {
      const callerId = agentIdOf(caller);
      if (callerId === undefined || !agentMirror.has(callerId)) {
        throw new Error('subagent tree access requires the exact live caller');
      }
      let current = callerId;
      const seen = new Set();
      while (!seen.has(current)) {
        seen.add(current);
        const link = subagentMirror.links.get(current);
        if (link === undefined) {
          const agent = agentMirror.get(current);
          if (agent === undefined) {
            throw new Error('subagent tree access requires the exact live caller');
          }
          return agent;
        }
        current = link.parentId;
      }
      throw new Error('subagent parent cycle detected');
    },
    capacityOf(caller) {
      const root = this.rootOf(caller);
      let active = 0;
      for (const link of subagentMirror.links.values()) {
        if (link.rootId === root.id) active += 1;
      }
      return { active, max: subagentMirror.maxActive };
    },
    prompt(request) {
      return hostServiceCall('subagents/prompt', { request });
    },
    startActivation(spec) {
      return hostServiceCall('subagents/startActivation', { spec }).then((facts) => {
        const childId = typeof facts?.id === 'string' ? facts.id : undefined;
        const activation = Object.assign({}, facts, {
          result: childId === undefined
            ? Promise.reject(new Error('subagent activation receipt lacks a child id'))
            : hostServiceCall('subagents/activationResult', { childId }),
          dispose: () => hostServiceCall('subagents/disposeMember', { childId }),
        });
        void activation.result.catch(() => undefined);
        return activation;
      });
    },
    sendMessage(sender, targetId, content, options) {
      return hostServiceCall('subagents/sendMessage', {
        senderId: agentIdOf(sender),
        targetId: agentIdOf(targetId),
        content,
        options,
      });
    },
    interrupt(targetSessionId, authority) {
      void hostServiceCall('subagents/interrupt', {
        targetId: agentIdOf(targetSessionId),
        authority: authority?.kind,
        agentId: agentIdOf(authority?.agent),
      }).catch(() => undefined);
    },
    drainDescendants(parents) {
      return hostServiceCall('subagents/drainDescendants', {
        parentIds: (Array.isArray(parents) ? parents : [parents]).map(agentIdOf),
      });
    },
    drainChildren(parent, ids) {
      return hostServiceCall('subagents/drainChildren', {
        parentId: agentIdOf(parent),
        childIds: (Array.isArray(ids) ? ids : []).map(agentIdOf),
      });
    },
    waitForTreeWork(root) {
      return hostServiceCall('subagents/waitForTreeWork', { rootId: agentIdOf(root) });
    },
    resolveName(caller, name) {
      return hostServiceCall('subagents/resolveName', { callerId: agentIdOf(caller), name });
    },
    namesOf(agent) {
      return hostServiceCall('subagents/namesOf', { agentId: agentIdOf(agent) });
    },
    list() {
      return [...subagentMirror.providers.keys()];
    },
    getProvider(name) {
      return subagentMirror.providers.get(name);
    },
  };
}

// ---------------------------------------------------------------------------
// Live Session store mirror (`ctx.sessions`) and durable Session persistence
// bridge projection (`ctx.sessionPersistence`).
//
// Oracle `sessions.list`/`get` are synchronous reads over the live store, so
// the worker carries a fact mirror exactly like the agent plane: the native
// host pushes one full replacement snapshot whenever the canonical store
// changes, and the mirror objects are updated in place so references a plugin
// already holds keep observing the same oracle object identity. Live Session
// mutation and creation are owned by the native lifecycle; operations that
// cannot cross the process boundary fail loudly rather than silently
// succeeding against a copy. `sessionPersistence` operations are async in the
// oracle, so every method forwards to the native backend and open handles are
// remote objects keyed by a host-issued handle id; closing one releases the
// host-side handle exactly like the oracle close releases write ownership.
// ---------------------------------------------------------------------------

const sessionMirror = new Map();

function applySessionSnapshot(roster) {
  const seen = new Set();
  for (const facts of Array.isArray(roster) ? roster : []) {
    if (!facts || typeof facts.id !== 'string') continue;
    seen.add(facts.id);
    const existing = sessionMirror.get(facts.id);
    if (existing !== undefined) {
      existing.header = facts.header;
      if (Number.isSafeInteger(facts.inheritedEventCount)) {
        existing.inheritedEventCount = facts.inheritedEventCount;
      }
      continue;
    }
    sessionMirror.set(facts.id, {
      id: facts.id,
      header: facts.header,
      inheritedEventCount: Number.isSafeInteger(facts.inheritedEventCount) ? facts.inheritedEventCount : 0,
    });
  }
  for (const id of [...sessionMirror.keys()]) {
    if (!seen.has(id)) sessionMirror.delete(id);
  }
}

function sessionsBoundaryError(method) {
  return new Error(`sessions.${method} cannot cross the isolated worker boundary; the native host owns the live Session lifecycle`);
}

function makeSessionsProjection() {
  return {
    __bridgeProjection: 'sessions',
    list() {
      return [...sessionMirror.values()];
    },
    get(id) {
      return sessionMirror.get(typeof id === 'string' ? id : id?.id);
    },
    create() { throw sessionsBoundaryError('create'); },
    prepare() { throw sessionsBoundaryError('prepare'); },
    enter() { throw sessionsBoundaryError('enter'); },
    announce() { throw sessionsBoundaryError('announce'); },
    registerMessageProjection() { throw sessionsBoundaryError('registerMessageProjection'); },
  };
}

function projectPersistenceHandle(descriptor) {
  const handleId = descriptor.handleId;
  const handle = {
    id: descriptor.id,
    header: descriptor.header,
    inheritedEventCount: Number.isSafeInteger(descriptor.inheritedEventCount) ? descriptor.inheritedEventCount : 0,
    access: descriptor.access,
    read(offset, length, options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/handle', { handleId, op: 'read', offset, length });
    },
    append(events, options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/handle', { handleId, op: 'append', events }).then(() => undefined);
    },
    flush(options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/handle', { handleId, op: 'flush' }).then(() => undefined);
    },
    close() {
      return hostServiceCall('sessionPersistence/handle', { handleId, op: 'close' }).then(() => undefined);
    },
  };
  handle[Symbol.asyncDispose] = () => handle.close();
  return handle;
}

function makeSessionPersistenceProjection() {
  return {
    __bridgeProjection: 'sessionPersistence',
    identity: Symbol('sessionPersistence'),
    create(header, options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/create', {
        header,
        inheritedEventCount: options?.inheritedEventCount,
        parentSource: options?.parentSource,
      }).then(projectPersistenceHandle);
    },
    open(id, access, options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/open', { id, access }).then(projectPersistenceHandle);
    },
    flush() {
      return hostServiceCall('sessionPersistence/flush', {}).then(() => undefined);
    },
    stat(id, options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/stat', { id }).then((snapshot) => snapshot ?? undefined);
    },
    list(options) {
      if (options?.signal?.aborted) return Promise.reject(options.signal.reason ?? new Error('This operation was aborted'));
      return hostServiceCall('sessionPersistence/list', {});
    },
  };
}

// ---------------------------------------------------------------------------
// Bridge projections of native services.
//
// `tools` and `systemPrompt` are owned natively in the Rust runtime. Inside
// the worker they appear as capture projections implementing the exact oracle
// service surface plugins consume; registrations are mirrored into the native
// runtime through the activation report and invocation RPCs.
// ---------------------------------------------------------------------------

const toolCallbacks = new Map();
const commandCallbacks = new Map();
const promptCallbacks = new Map();
const webRouteCallbacks = new Map();
const webIndexTapCallbacks = new Map();
const llmAdapterCallbacks = new Map();
const llmStreamStates = new Map();
const webUpgradeCallbacks = new Map();
let nextCallbackId = 1;
let nextLlmStreamId = 1;
const invocationContext = new AsyncLocalStorage();
// Activation ownership must survive await continuations: legacy Service.init
// commonly registers effects after asynchronous credential setup. Node's
// async context preserves that owner without widening worker-global state.
// `currentActivation` remains the synchronous fallback for bridge callbacks
// entered outside an ALS scope.
const activationContext = new AsyncLocalStorage();
let currentActivation;
function owningBridgeActivation() {
  return activationContext.getStore() ?? currentActivation;
}
const pendingHostInvocations = new Map();
let nextHostInvocationId = 1;

function hostInvoke(service, method, args, signal) {
  const store = invocationContext.getStore();
  if (!store?.invocationId) {
    return Promise.reject(new Error(`cannot invoke native ${service}.${method} outside a mirrored tool execution`));
  }
  const requestId = nextHostInvocationId++;
  return new Promise((resolve, reject) => {
    const pending = { resolve, reject, signal: undefined, abortListener: undefined, abortedBeforeSend: false };
    if (signal instanceof AbortSignal) {
      const abortListener = () => {
        try {
          writeRaw(JSON.stringify({ hostInvokeAbort: { requestId } }) + '\n');
        } catch (error) {
          // Worker shutdown or a broken transport already fails the invocation.
          void error;
        }
      };
      pending.signal = signal;
      pending.abortListener = abortListener;
      pending.abortedBeforeSend = signal.aborted;
      signal.addEventListener('abort', abortListener, { once: true });
    }
    pendingHostInvocations.set(requestId, pending);
    try {
      writeRaw(JSON.stringify({
        hostInvoke: {
          requestId,
          invocationId: store.invocationId,
          service,
          method,
          args: sanitizeJson(args),
        },
      }) + '\n');
      if (pending.abortedBeforeSend) pending.abortListener();
    } catch (error) {
      if (pending.signal && pending.abortListener) pending.signal.removeEventListener('abort', pending.abortListener);
      pendingHostInvocations.delete(requestId);
      reject(error);
    }
  });
}

function hostInvocationError(error) {
  if (error && typeof error === 'object') {
    const failure = new Error(typeof error.message === 'string' && error.message.length > 0
      ? error.message
      : 'native service invocation failed');
    if (typeof error.name === 'string' && error.name.length > 0) failure.name = error.name;
    if (typeof error.code === 'string' && error.code.length > 0) failure.code = error.code;
    return failure;
  }
  return new Error(typeof error === 'string' ? error : 'native service invocation failed');
}

function settleHostInvocation(frame) {
  const pending = pendingHostInvocations.get(frame.requestId);
  if (!pending) return;
  pendingHostInvocations.delete(frame.requestId);
  if (pending.signal && pending.abortListener) pending.signal.removeEventListener('abort', pending.abortListener);
  if (frame.ok) pending.resolve(frame.result);
  else pending.reject(hostInvocationError(frame.error));
}

const BRIDGE_WEB_PEER = Symbol('dsh.bridge.webPeer');

function annotateWebPeer(req, peer) {
  Object.defineProperty(req, BRIDGE_WEB_PEER, {
    value: peer,
    enumerable: false,
    configurable: true,
  });
  // The trust contract re-presents the admitted request as {headers}; the
  // annotation travels with that object so the re-check sees the same
  // admission fact. Headers instances and plain header objects both accept
  // the non-enumerable property.
  const headers = req?.headers;
  if (headers !== null && (typeof headers === 'object' || typeof headers === 'function')) {
    try {
      Object.defineProperty(headers, BRIDGE_WEB_PEER, {
        value: peer,
        enumerable: false,
        configurable: true,
      });
    } catch {
      // A frozen headers object cannot carry the annotation; the request
      // itself still does.
    }
  }
  return req;
}

function makeToolsProjection() {
  const registrations = new Map();
  return {
    __bridgeProjection: 'tools',
    register(definition, options) {
      if (!definition || typeof definition !== 'object') {
        throw new TypeError('tools.register expects a tool definition object');
      }
      if (typeof definition.name !== 'string' || definition.name.length === 0) {
        throw new TypeError('tools.register definition requires a name');
      }
      if (registrations.has(definition.name)) {
        throw new Error(`tool "${definition.name}" is already registered (for a per-agent variant, register through that agent's \`agent.ctx\` instead)`);
      }
      const callbackId = `tool-cb-${nextCallbackId++}`;
      const capture = {
        callbackId,
        name: definition.name,
        description: typeof definition.description === 'string' ? definition.description : '',
        parameters: sanitizeJson(definition.parameters ?? {}),
        outputSchema: sanitizeJson(definition.output?.schema ?? {}),
        timeoutMs: typeof definition.timeoutMs === 'number' ? definition.timeoutMs : undefined,
        deferLoading: definition.deferLoading === true ? true : undefined,
        hasRender: typeof definition.output?.render === 'function',
      };
      toolCallbacks.set(callbackId, definition);
      registrations.set(definition.name, { definition, callbackId });
      const activation = owningBridgeActivation();
      if (activation && !activation.committed) {
        activation.toolCaptures.push(capture);
      } else {
        // Oracle registrations commit synchronously against the live registry.
        // Deferred inject callbacks deliberately restore their activation, so
        // `committed` is the serialization boundary: captures added after that
        // point can no longer ride the activation response and must use the
        // topology channel instead. The bridge transport is necessarily
        // asynchronous, but failure is loud in worker diagnostics instead of
        // silently leaving a worker-local registration.
        void hostServiceCall('tools/registerTool', capture).catch((error) => {
          writeErr(`dynamic tool registration ${definition.name} failed to reach the native registry:`, error?.message ?? String(error));
        });
      }
      let active = true;
      const dispose = () => {
        if (!active) return;
        active = false;
        toolCallbacks.delete(callbackId);
        registrations.delete(definition.name);
        void hostServiceCall('tools/disposeTool', { callbackId }).catch(() => {});
      };
      if (activation) activation.disposers.push(dispose);
      return dispose;
    },
    get(name, scope) {
      return registrations.get(name)?.definition;
    },
    has(name) {
      return registrations.has(name);
    },
    *entries() {
      for (const [name, record] of registrations) {
        yield [name, record.definition];
      }
    },
  };
}

function makeCommandsProjection() {
  const registrations = new Map();
  let fileReceiptResolver;
  const descriptor = (definition) => ({
    ...(definition.definitionId === undefined ? {} : { definitionId: definition.definitionId }),
    name: definition.name,
    description: definition.description,
    ...(definition.input === undefined ? {} : { input: sanitizeJson(definition.input) }),
  });
  return {
    __bridgeProjection: 'commands',
    register(definition) {
      if (!definition || typeof definition !== 'object') {
        throw new TypeError('commands.register expects a command definition object');
      }
      if (typeof definition.name !== 'string' || !/^[a-z][a-z0-9_-]*$/u.test(definition.name)) {
        throw new TypeError(`command name "${String(definition.name)}" must match /^[a-z][a-z0-9_-]*$/u`);
      }
      if (typeof definition.description !== 'string') {
        throw new TypeError(`command "${definition.name}" description must be a string`);
      }
      if (definition.description.trim().length === 0) {
        throw new TypeError(`command "${definition.name}" description must not be empty`);
      }
      if (definition.input !== undefined) {
        const input = definition.input;
        if (typeof input !== 'object' || input === null || typeof input.hint !== 'string') {
          throw new TypeError(`command "${definition.name}" input hint must be a string`);
        }
        if (input.hint.trim().length === 0) {
          throw new TypeError(`command "${definition.name}" input hint must not be empty`);
        }
        if (input.attachments !== undefined && typeof input.attachments !== 'boolean') {
          throw new TypeError(`command "${definition.name}" input attachments flag must be a boolean`);
        }
      }
      if (typeof definition.handler !== 'function') {
        throw new TypeError(`command "${definition.name}" handler must be a function`);
      }
      if (registrations.has(definition.name)) {
        throw new Error(`command "${definition.name}" is already registered (for a per-agent variant, mount a command-injected plugin under that agent's \`agent.ctx\`)`);
      }
      const callbackId = `command-cb-${nextCallbackId++}`;
      commandCallbacks.set(callbackId, definition);
      registrations.set(definition.name, { definition, callbackId });
      const activation = currentActivation;
      if (activation) {
        activation.commandCaptures.push({
          callbackId,
          definitionId: typeof definition.definitionId === 'string' ? definition.definitionId : undefined,
          name: definition.name,
          description: definition.description,
          input: sanitizeJson(definition.input),
          recordInput: definition.recordInput === false ? false : undefined,
        });
        activation.disposers.push(() => {
          commandCallbacks.delete(callbackId);
          registrations.delete(definition.name);
        });
      }
      return () => {
        commandCallbacks.delete(callbackId);
        registrations.delete(definition.name);
      };
    },
    registerFileReceiptResolver(resolver) {
      if (typeof resolver !== 'function') {
        throw new TypeError('commands.registerFileReceiptResolver expects a function');
      }
      if (fileReceiptResolver !== undefined) {
        throw new Error('commands: a file receipt resolver is already registered');
      }
      fileReceiptResolver = resolver;
      return () => {
        if (fileReceiptResolver === resolver) fileReceiptResolver = undefined;
      };
    },
    list(_agent) {
      return Object.freeze([...registrations.values()]
        .map((record) => Object.freeze(descriptor(record.definition)))
        .sort((left, right) => left.name < right.name ? -1 : 1));
    },
    find(_agent, name) {
      return registrations.get(name)?.definition;
    },
    // Execution enters through the native mirrored registry in production.
    // The worker projection exposes registration/discovery during activation;
    // it is never a second execution authority.
    async execute() {
      throw new Error('commands.execute is owned by the native mirrored command registry');
    },
  };
}

function makeSessionProjectionsProjection() {
  // Worker-local port of packages/session/session-projection. Projection
  // closures are JavaScript values and therefore live in this realm; the drive,
  // reference-counted sharing, watermark cells, checkpoints, and change-feed
  // semantics follow the oracle rather than treating registration as a no-op.
  const registrations = new Map();
  const listeners = new Set();
  const eventListeners = new Set();
  let summaryKeySet;
  const cursorBefore = (offset) => offset === 0 ? -1 : offset - 1;
  const snapshotEvents = (session, from = 0, to = session?.seq) => {
    if (typeof session?.snapshotEvents === 'function') return [...session.snapshotEvents(from, to)];
    const events = Array.isArray(session?.events) ? session.events : [];
    return events.slice(from, to === undefined ? undefined : to);
  };
  const eventAt = (session, seq) => {
    if (typeof session?.eventAt === 'function') return session.eventAt(seq);
    return Array.isArray(session?.events) ? session.events[seq] : undefined;
  };
  const buildCell = (def, header, inheritedEventCount, events) => {
    let state = def.init(header, inheritedEventCount);
    for (const event of events) state = def.apply(state, event);
    return { state, observedSeq: events.at(-1)?.seq ?? -1, views: [undefined, undefined] };
  };
  const advanceCell = (def, cell, session, throughSeq) => {
    if (cell.observedSeq >= throughSeq) return;
    for (let seq = cell.observedSeq + 1; seq <= throughSeq; seq += 1) {
      const event = eventAt(session, seq);
      if (event === undefined || event.seq !== seq) {
        throw new Error(`session projection ${JSON.stringify(def.key)} cannot advance across missing seq ${String(seq)}`);
      }
      const next = def.apply(cell.state, event);
      if (!Object.is(next, cell.state)) {
        cell.views[0] = cell.views[1];
        cell.views[1] = undefined;
      }
      cell.state = next;
      cell.observedSeq = seq;
    }
  };
  const cellFor = (registration, session) => {
    let cell = registration.cells.get(session);
    if (cell === undefined) {
      cell = buildCell(registration.def, session.header, session.inheritedEventCount, snapshotEvents(session));
      registration.cells.set(session, cell);
    } else {
      advanceCell(registration.def, cell, session, cursorBefore(session.seq));
    }
    return cell;
  };
  const viewCell = (registration, cell) => {
    const wire = registration.def.wire;
    if (wire === undefined) throw new Error(`session projection ${JSON.stringify(registration.def.key)} has no wire view`);
    return wire.viewSchema.parse(wire.view(cell.state));
  };
  const selectedKeys = (keys) => {
    if (keys === undefined) return undefined;
    return keys instanceof Set ? keys : new Set(keys);
  };
  const drive = (session, event) => {
    const observed = listeners.size > 0 || eventListeners.size > 0;
    const changes = [];
    try {
      for (const registration of registrations.values()) {
        if (registration.refs === 0) continue;
        let cell = registration.cells.get(session);
        if (cell !== undefined && cell.observedSeq >= event.seq) continue;
        if (cell === undefined) {
          cell = buildCell(
            registration.def,
            session.header,
            session.inheritedEventCount,
            snapshotEvents(session, 0, event.seq),
          );
          registration.cells.set(session, cell);
        } else {
          advanceCell(registration.def, cell, session, event.seq === 0 ? -1 : event.seq - 1);
        }
        const previousState = cell.state;
        const next = registration.def.apply(previousState, event);
        const changed = !Object.is(next, previousState);
        cell.state = next;
        cell.observedSeq = event.seq;
        const wire = registration.def.wire;
        if (changed && wire !== undefined) {
          const views = cell.views;
          views[0] = views[1];
          if (observed) {
            views[1] = wire.view(next);
            if (!Object.is(views[0], views[1])) {
              const value = wire.viewSchema.parse(views[1]);
              changes.push({ key: registration.def.key, val: value });
              for (const listener of [...listeners]) listener(session, registration.def.key, value, event.seq);
            }
          } else {
            views[1] = undefined;
          }
        }
      }
    } finally {
      if (changes.length > 0) {
        for (const listener of [...eventListeners]) listener(session, changes, event.seq);
      }
    }
  };
  registerEventListener('session/created', (session) => {
    if (session?.seq !== 0) return;
    for (const registration of registrations.values()) {
      if (registration.refs === 0 || registration.cells.has(session)) continue;
      registration.cells.set(session, {
        state: registration.def.init(session.header, session.inheritedEventCount),
        observedSeq: -1,
        views: [undefined, undefined],
      });
    }
  }, undefined, null);
  registerEventListener('session/event', (session, event) => {
    drive(session, event);
  }, undefined, null);

  const registry = {
    __bridgeProjection: 'sessionProjections',
    register(definition) {
      if (!definition || typeof definition !== 'object') {
        throw new TypeError('sessionProjections.register expects a projection definition');
      }
      const key = definition.key;
      let registration;
      let installError;
      try {
        if (!Number.isSafeInteger(definition.stateVersion) || definition.stateVersion < 0) {
          throw new Error(`session projection ${JSON.stringify(key)} stateVersion must be a non-negative integer, got ${String(definition.stateVersion)}`);
        }
        const wire = definition.wire === undefined ? undefined : {
          viewSchema: definition.wire.viewSchema,
          view: (state) => definition.wire.view(state),
          summary: definition.wire.summary !== false,
        };
        const erased = {
          key,
          stateSchema: definition.stateSchema,
          init: (header, inheritedEventCount) => definition.init(header, inheritedEventCount),
          apply: (state, event) => definition.apply(state, event),
          wire,
          stateVersion: definition.stateVersion,
        };
        const existing = registrations.get(key);
        if (existing === undefined || existing.refs === 0) {
          registration = { def: erased, cells: new WeakMap(), refs: 1 };
          registrations.set(key, registration);
          summaryKeySet = undefined;
        } else {
          if (existing.def.stateVersion !== erased.stateVersion) {
            throw new Error(`session projection key ${JSON.stringify(key)} is already registered at stateVersion ${String(existing.def.stateVersion)}; refusing to share it with stateVersion ${String(erased.stateVersion)}`);
          }
          if (existing.def.wire?.summary !== erased.wire?.summary) {
            throw new Error(`session projection key ${JSON.stringify(key)} is already registered with summary=${String(existing.def.wire?.summary)}; refusing to share it with summary=${String(erased.wire?.summary)}`);
          }
          existing.refs += 1;
          registration = existing;
        }
      } catch (error) {
        installError = error;
      }

      let released = false;
      const release = () => {
        if (released) return Promise.resolve();
        released = true;
        if (registration) {
          registration.refs -= 1;
          if (registration.refs === 0) summaryKeySet = undefined;
        }
        return Promise.resolve();
      };
      if (activationContext.getStore()) activationContext.getStore().disposers.push(release);
      const handle = {
        async dispose() { await release(); },
        stateOf(session) {
          if (!registration) throw installError;
          return cellFor(registration, session).state;
        },
        readerFor(session) { return () => handle.stateOf(session); },
      };
      const ready = installError
        ? Promise.reject(installError)
        : Promise.resolve().then(() => handle);
      const promise = {
        then(onFulfilled, onRejected) { return ready.then(onFulfilled, onRejected); },
        catch(onRejected) { return ready.catch(onRejected); },
        finally(onFinally) { return ready.finally(onFinally); },
        [Symbol.toStringTag]: 'Promise',
      };
      return Object.assign(function disposeProjection() { return release(); }, promise);
    },
    stateOf(session, key) {
      const registration = registrations.get(key);
      if (registration === undefined || registration.refs === 0) return undefined;
      for (const candidate of registrations.values()) {
        if (candidate.refs !== 0) cellFor(candidate, session);
      }
      return cellFor(registration, session).state;
    },
    onChanged(listener) {
      listeners.add(listener);
      const dispose = () => { listeners.delete(listener); };
      if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
      return dispose;
    },
    onEventChanged(listener) {
      eventListeners.add(listener);
      const dispose = () => { eventListeners.delete(listener); };
      if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
      return dispose;
    },
    snapshot(session, keys) {
      const values = {};
      const selected = selectedKeys(keys);
      for (const registration of registrations.values()) {
        if (registration.refs === 0 || registration.def.wire === undefined) continue;
        if (selected !== undefined && !selected.has(registration.def.key)) continue;
        values[registration.def.key] = viewCell(registration, cellFor(registration, session));
      }
      return { asOfSeq: cursorBefore(session.seq), values };
    },
    cachedSnapshot(session, keys) {
      const values = {};
      let asOfSeq;
      const selected = selectedKeys(keys);
      for (const registration of registrations.values()) {
        if (registration.refs === 0 || registration.def.wire === undefined) continue;
        if (selected !== undefined && !selected.has(registration.def.key)) continue;
        const cell = registration.cells.get(session);
        if (cell === undefined) continue;
        values[registration.def.key] = viewCell(registration, cell);
        if (asOfSeq === undefined || cell.observedSeq < asOfSeq) asOfSeq = cell.observedSeq;
      }
      return asOfSeq === undefined ? undefined : { asOfSeq, values };
    },
    summaryKeys() {
      if (summaryKeySet === undefined) {
        summaryKeySet = new Set();
        for (const registration of registrations.values()) {
          if (registration.refs === 0 || registration.def.wire === undefined || !registration.def.wire.summary) continue;
          summaryKeySet.add(registration.def.key);
        }
      }
      return summaryKeySet;
    },
    checkpoint(session) {
      const rows = {};
      for (const registration of registrations.values()) {
        const cell = registration.refs === 0 ? registration.cells.get(session) : cellFor(registration, session);
        if (cell === undefined) continue;
        rows[registration.def.key] = {
          ver: registration.def.stateVersion,
          seq: cell.observedSeq,
          val: structuredClone(cell.state),
        };
      }
      return rows;
    },
    restoreFloor(checkpoint) {
      let floor;
      for (const registration of registrations.values()) {
        if (registration.refs === 0) continue;
        const row = checkpoint?.[registration.def.key];
        const need = row !== undefined && row.ver === registration.def.stateVersion ? Math.max(row.seq + 1, 0) : 0;
        floor = floor === undefined ? need : Math.min(floor, need);
      }
      return floor === undefined ? undefined : Math.max(floor - 1, 0);
    },
    viewCheckpoint(checkpoint, keys) {
      const values = {};
      const selected = selectedKeys(keys);
      for (const registration of registrations.values()) {
        if (registration.refs === 0 || registration.def.wire === undefined) continue;
        if (selected !== undefined && !selected.has(registration.def.key)) continue;
        const row = checkpoint?.[registration.def.key];
        if (row === undefined || row.ver !== registration.def.stateVersion) continue;
        try {
          const state = registration.def.stateSchema.parse(row.val);
          values[registration.def.key] = registration.def.wire.viewSchema.parse(registration.def.wire.view(state));
        } catch {}
      }
      return values;
    },
    restore(checkpoint, events, baseSeq, header, inheritedEventCount) {
      const endSeq = events.at(-1)?.seq ?? cursorBefore(baseSeq);
      const beforeBase = cursorBefore(baseSeq);
      const values = {};
      const refreshed = {};
      for (const registration of registrations.values()) {
        if (registration.refs === 0) continue;
        const def = registration.def;
        const row = checkpoint?.[def.key];
        const usable = row !== undefined && row.ver === def.stateVersion && row.seq >= beforeBase && row.seq <= endSeq;
        if (!usable && baseSeq > 0) {
          throw new Error(`session projection ${JSON.stringify(def.key)} cannot restore from seq ${baseSeq}: its checkpoint row is missing, version-mismatched, or beyond the supplied log end; re-read from seq 0`);
        }
        let state = usable ? def.stateSchema.parse(row.val) : def.init(header, inheritedEventCount);
        const startIndex = (usable ? row.seq : beforeBase) - baseSeq + 1;
        for (let index = startIndex; index < events.length; index += 1) {
          const event = events[index];
          const expectedSeq = baseSeq + index;
          if (event === undefined || event.seq !== expectedSeq) {
            throw new Error(`session projection ${JSON.stringify(def.key)} cannot restore across missing seq ${String(expectedSeq)}`);
          }
          state = def.apply(state, event);
        }
        if (def.wire !== undefined) values[def.key] = def.wire.viewSchema.parse(def.wire.view(state));
        refreshed[def.key] = { ver: def.stateVersion, seq: endSeq, val: state };
      }
      return { snapshot: { asOfSeq: endSeq, values }, checkpoint: refreshed };
    },
    hydrate(session, checkpoint, events, baseSeq) {
      const restored = registry.restore(checkpoint, events, baseSeq, session.header, session.inheritedEventCount);
      for (const registration of registrations.values()) {
        if (registration.refs === 0) continue;
        const row = restored.checkpoint[registration.def.key];
        if (row === undefined) continue;
        const current = registration.cells.get(session);
        if (current !== undefined && current.observedSeq > row.seq) continue;
        registration.cells.set(session, { state: row.val, observedSeq: row.seq, views: [undefined, undefined] });
      }
      return restored.snapshot;
    },
  };
  return registry;
}

// Centrally allocated prompt placement tables from
// packages/core/system-prompt/src/index.ts. The oracle exposes a finite typed
// name space and indexes these constants directly; unknown names produce
// undefined rather than allocating a fresh order. Do not memoize dynamic keys:
// doing so both diverges from the oracle and grows worker memory without any
// lifecycle owner.
const PROMPT_SECTION_ORDERS = Object.freeze({
  HARNESS_IDENTITY: -1000,
  DEPLOYMENT_PERSONA_PREFIX: 0,
  PLAN_POLICY: 500,
  TEAM_POLICY: 600,
  PTC_ONLY: 800,
  FILE_REFERENCE: 900,
  TOOL_BASH: 1000,
  TOOL_PWSH: 1010,
  TOOL_READ: 1100,
  TOOL_WRITE: 1200,
  TOOL_EDIT: 1300,
  TOOL_APPLY_PATCH: 1350,
  TOOL_GLOB: 1400,
  TOOL_GREP: 1500,
  TOOL_JOBS: 1600,
  TOOL_PTY: 1700,
  TOOL_PTY_PANEL: 1710,
  TOOL_WEB_SEARCH: 2000,
  TOOL_WEB_FETCH: 2100,
  TOOL_LSP: 2200,
  TOOL_SESSION_QUERY: 2300,
  TOOL_GOAL: 2400,
  TOOL_SCHEDULE: 2500,
  TOOL_WORKFLOW: 2600,
  TOOL_RALPH: 2700,
  TOOL_SUBAGENT: 2800,
  TOOL_REPORT: 2900,
  TOOL_COMPUTER_USE: 3000,
  MCP_SERVERS: 3100,
  TOOLS_SDK: 5000,
  DELIVERABLE_FILE_REFERENCES: 9000,
  STRUCTURED_OUTPUT: 9900,
  HARNESS_SOURCE: 10000,
  WEB_SURFACE: 10100,
  DEPLOYMENT_PERSONA_SUFFIX: 10200,
});
const PROMPT_CONTEXT_ORDERS = Object.freeze({
  WORKING_DIRECTORY: 100,
  SANDBOX_POLICY: 110,
  APPROVAL_POLICY: 115,
  SUBAGENT_DELEGATION: 120,
  HARNESS_SOURCE: 200,
  WEB_SURFACE: 210,
  PLUGIN_CLIS: 220,
});

function makeSystemPromptProjection() {
  // JavaScript-visible counterpart of the oracle prompt registry. Sections and
  // contexts are still captured for native prompt assembly, while context,
  // variable, suppression, ordering, and refresh state remain queryable here so
  // plugin code observes the same registry contract.
  const sections = new Map();
  const contexts = new Map();
  const variables = new Map();
  const suppressed = new Set();
  const listeners = new Set();
  let version = 0;
  const changed = () => {
    version += 1;
    for (const listener of [...listeners]) listener(version);
  };
  const registerNamed = (map, kind, item) => {
    if (!item || typeof item !== 'object') {
      throw new TypeError(`systemPrompt.${kind} expects an object`);
    }
    if (typeof item.name !== 'string' || item.name.length === 0) {
      throw new TypeError(`prompt ${kind} name must be a non-empty string`);
    }
    if (!Number.isFinite(item.order)) {
      throw new TypeError(`prompt ${kind} "${item.name}" order must be a finite number`);
    }
    if (map.has(item.name)) {
      throw new Error(`prompt ${kind} name conflict: "${item.name}"`);
    }
    map.set(item.name, item);
    changed();
    let disposed = false;
    const dispose = () => {
      if (disposed) return;
      disposed = true;
      if (map.get(item.name) === item) map.delete(item.name);
      changed();
    };
    if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
    return dispose;
  };
  const resolveText = async (text, input) => {
    if (typeof text !== 'function') return text ?? '';
    let resolved = text;
    let depth = 0;
    while (typeof resolved === 'function') {
      if (depth >= 8) throw new Error('prompt section text exceeded dynamic resolution depth');
      resolved = resolved(input);
      if (resolved && typeof resolved.then === 'function') resolved = await resolved;
      depth += 1;
    }
    return resolved ?? '';
  };
  const interpolate = (text, values) => String(text).replace(/\{\{\s*([A-Za-z0-9_.-]+)\s*\}\}/g, (match, name) => {
    if (!Object.prototype.hasOwnProperty.call(values, name)) return match;
    const value = values[name];
    if (value === undefined || value === null) return '';
    if (value instanceof Date) return value.toISOString();
    return String(value);
  });
  const registry = {
    __bridgeProjection: 'systemPrompt',
    section(spec) {
      const dispose = registerNamed(sections, 'section', spec);
      const callbackId = `prompt-cb-${nextCallbackId++}`;
      promptCallbacks.set(callbackId, spec);
      const activation = activationContext.getStore();
      if (activation) {
        activation.promptSectionCaptures.push({
          callbackId,
          name: typeof spec.name === 'string' ? spec.name : '',
          order: typeof spec.order === 'number' ? spec.order : undefined,
          staticText: typeof spec.text === 'string' ? spec.text : undefined,
          retirement: typeof spec.retirement === 'string' ? spec.retirement : undefined,
        });
        activation.disposers.push(() => {
          promptCallbacks.delete(callbackId);
        });
      }
      return () => {
        promptCallbacks.delete(callbackId);
        dispose();
      };
    },
    context(context) {
      return registerNamed(contexts, 'context', context);
    },
    variable(name, spec) {
      if (typeof name !== 'string' || name.length === 0) {
        throw new TypeError('prompt variable name must be a non-empty string');
      }
      if (variables.has(name)) {
        throw new Error(`prompt variable name conflict: "${name}"`);
      }
      const registration = spec ?? {};
      variables.set(name, registration);
      changed();
      const dispose = () => {
        if (variables.get(name) === registration) variables.delete(name);
        changed();
      };
      if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
      return dispose;
    },
    getSectionOrder(key) {
      return PROMPT_SECTION_ORDERS[key];
    },
    getContextOrder(key) {
      return PROMPT_CONTEXT_ORDERS[key];
    },
    suppressRuntimeContext(name) {
      if (typeof name !== 'string' || name.length === 0) {
        throw new TypeError('suppressRuntimeContext expects a context name');
      }
      suppressed.add(name);
      changed();
    },
    refreshContext(name) {
      if (name !== undefined) {
        const context = contexts.get(name);
        if (context === undefined) throw new Error(`prompt context "${name}" is not registered`);
        context.refreshAt = Date.now();
      } else {
        for (const context of contexts.values()) context.refreshAt = Date.now();
      }
      changed();
    },
    onChanged(listener) {
      listeners.add(listener);
      const dispose = () => listeners.delete(listener);
      if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
      return dispose;
    },
    async assemble(input = {}) {
      const contextValues = Object.assign(Object.create(null), input.values ?? {});
      for (const [name, variable] of variables) {
        const declared = typeof variable === 'function' ? await resolveText(variable, input) : variable?.value;
        if (declared !== undefined) contextValues[name] = await resolveText(declared, input);
      }
      const completeSections = [];
      const runtimeContexts = [];
      const addSpec = (kind, spec) => {
        if (spec.suppress === true || suppressed.has(spec.name)) return;
        if (kind === 'context') runtimeContexts.push(spec);
        else completeSections.push(spec);
      };
      for (const spec of sections.values()) addSpec('section', spec);
      for (const spec of contexts.values()) addSpec('context', spec);
      const byOrder = (a, b) => a.order - b.order || String(a.name).localeCompare(String(b.name));
      completeSections.sort(byOrder);
      runtimeContexts.sort(byOrder);
      const blocks = [];
      const assembledContexts = [];
      const toolCallbacks = [...promptCallbacks.values()].map((spec) => spec.tools).filter((tool) => typeof tool === 'function');
      const inputWithContext = { ...input, contexts: contextValues, sections: completeSections, runtimeContexts };
      for (const spec of completeSections) {
        let text = await resolveText(spec.text, inputWithContext);
        text = spec.interpolate === false ? text : interpolate(text, contextValues);
        if (text.length > 0) blocks.push(text);
      }
      for (const spec of runtimeContexts) {
        const rawText = await resolveText(spec.text, inputWithContext);
        assembledContexts.push({ name: spec.name, text: rawText, interpolate: spec.interpolate });
        const text = spec.interpolate === false ? rawText : interpolate(rawText, contextValues);
        if (text.length > 0) blocks.push(text);
      }
      let tools;
      for (const callback of toolCallbacks) {
        const next = callback(tools);
        if (next !== undefined) tools = next;
      }
      return { text: blocks.join('\n\n'), tools, contexts: assembledContexts, variables: contextValues };
    },
    tools(callback) {
      if (typeof callback !== 'function') {
        throw new TypeError('systemPrompt.tools expects a callback');
      }
      const callbackId = `prompt-cb-${nextCallbackId++}`;
      promptCallbacks.set(callbackId, { name: 'tools', tools: callback });
      const dispose = () => {
        promptCallbacks.delete(callbackId);
        changed();
      };
      if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
      changed();
      return dispose;
    },
  };
  return registry;
}

function makeWorkingDirectoryProjection(scope) {
  const defaultDirectory = scope?.cwd ?? process.cwd();
  const publish = (agent, directory) => {
    if (typeof directory !== 'string') return;
    const session = agent?.session;
    if (session !== null && typeof session === 'object') {
      // `get` is synchronous in the oracle and reads the live committed
      // projection. The invocation-time Session object is the worker's live
      // projection of that same object, so successful host commits publish
      // back onto it; failed accesses deliberately publish nothing.
      session.workingDirectory = directory;
    }
  };
  const invoke = async (agent, method, args, signal) => {
    try {
      const directory = await hostInvoke('workingDirectory', method, args, signal);
      publish(agent, directory);
      return directory;
    } catch (error) {
      if (signal?.aborted) throw signal.reason ?? error;
      throw error;
    }
  };
  return {
    __bridgeProjection: 'workingDirectory',
    defaultDirectory,
    get(session) {
      return session?.workingDirectory ?? session?.header?.cwd ?? defaultDirectory;
    },
    async ensure(agent, signal) {
      if (signal?.aborted) throw signal.reason ?? new Error('This operation was aborted');
      if (agent === undefined || agent === null) {
        throw new TypeError('workingDirectory.ensure requires an agent');
      }
      return await invoke(agent, 'ensure', { agent }, signal);
    },
    async set(agent, path, signal) {
      if (signal?.aborted) throw signal.reason ?? new Error('This operation was aborted');
      if (agent === undefined || agent === null) {
        throw new TypeError('workingDirectory.set requires an agent');
      }
      return await invoke(agent, 'set', { agent, path }, signal);
    },
  };
}

function captureWebRoute(kind, path, route, resourceStyle, auth) {
  const callbackId = `web-route-cb-${nextCallbackId++}`;
  webRouteCallbacks.set(callbackId, route);
  // Oracle authPolicy: a missing rule defaults to 'required'. A function
  // selector cannot cross the bridge synchronously at admission time; the
  // conservative projection is 'required' so admission never widens beyond
  // what the selector could have decided.
  const capturedAuth = typeof auth === 'string' ? auth : 'required';
  const activation = owningBridgeActivation();
  const capture = {
    callbackId,
    kind,
    path,
    auth: capturedAuth,
    resourceStyle,
  };
  // Initial activation captures are mirrored atomically by the host. After
  // the activation frame has committed, oracle registration still commits
  // immediately, so the worker pushes the same capture through the topology
  // service instead of waiting for a snapshot that will never be retaken.
  let mirroredLive = false;
  if (activation && !activation.committed) {
    activation.webRouteCaptures.push(capture);
  } else {
    mirroredLive = true;
    hostServiceCall('web/registerRoute', capture).catch((error) => {
      writeErr(`web route topology registration failed: ${error?.message ?? error}`);
    });
  }
  let disposed = false;
  const disposeCapture = () => {
    if (disposed) return;
    disposed = true;
    webRouteCallbacks.delete(callbackId);
    if (mirroredLive || activation?.committed) {
      hostServiceCall('web/disposeRoute', { callbackId }).catch((error) => {
        writeErr(`web route topology disposal failed: ${error?.message ?? error}`);
      });
    }
  };
  if (activation) {
    activation.disposers.push(disposeCapture);
  }
  return disposeCapture;
}

function captureWebUpgrade(path, route, auth) {
  const callbackId = `web-upgrade-cb-${nextCallbackId++}`;
  webUpgradeCallbacks.set(callbackId, route);
  // Oracle authPolicy projection, identical to captureWebRoute: a missing
  // rule defaults to 'required' and a function selector projects to the
  // conservative 'required' because it cannot cross the bridge.
  const capturedAuth = typeof auth === 'string' ? auth : 'required';
  const activation = activationContext.getStore();
  if (activation) {
    activation.webUpgradeCaptures.push({
      callbackId,
      path,
      auth: capturedAuth,
    });
    activation.disposers.push(() => {
      webUpgradeCallbacks.delete(callbackId);
    });
  }
  return () => {
    webUpgradeCallbacks.delete(callbackId);
  };
}

function captureWebIndexTap(transform) {
  const callbackId = `web-index-tap-cb-${nextCallbackId++}`;
  webIndexTapCallbacks.set(callbackId, transform);
  const activation = activationContext.getStore();
  if (activation) {
    activation.webIndexTapCaptures.push({ callbackId });
    activation.disposers.push(() => {
      webIndexTapCallbacks.delete(callbackId);
    });
  }
  return () => {
    webIndexTapCallbacks.delete(callbackId);
  };
}

function applyCapturedIndexTaps(html) {
  let out = html;
  for (const transform of webIndexTapCallbacks.values()) {
    out = transform(out);
  }
  return out;
}

function makeLlmProjection() {
  // Worker-local port of packages/llm/llm's registry surface. Adapter objects
  // and their closures stay in this realm exactly as oracle plugin objects do;
  // only plain catalog facts ever leave the worker through other captures.
  const adapters = new Map();
  const directory = new Map();
  const discoveries = new Map();
  const defaultRetryableCodes = Object.freeze(['EMPTY_RESPONSE', 'RATE_LIMIT', 'SERVER', 'TIMEOUT', 'TRANSPORT']);
  const maxTimerDelayMs = 2147483647;

  const llmError = (message, code, facts = {}) => {
    const error = new Error(message);
    error.name = 'LlmError';
    error.code = code;
    error.failure = Object.freeze({ message, code, ...facts });
    return error;
  };

  const resolveBackoff = (config, path) => {
    if (config !== undefined) {
      for (const key of Object.keys(config)) {
        if (!['initialDelayMs', 'maxDelayMs', 'jitterRatio'].includes(key)) throw new Error(`${path}: unknown key "${key}"`);
      }
    }
    const initialDelayMs = config?.initialDelayMs ?? 500;
    const maxDelayMs = config?.maxDelayMs ?? 10000;
    const jitterRatio = config?.jitterRatio ?? 0.1;
    if (!Number.isFinite(initialDelayMs) || initialDelayMs <= 0 || initialDelayMs > maxTimerDelayMs) {
      throw new Error(`${path}.initialDelayMs must be a positive finite number no greater than ${maxTimerDelayMs}`);
    }
    if (!Number.isFinite(maxDelayMs) || maxDelayMs <= 0 || maxDelayMs > maxTimerDelayMs) {
      throw new Error(`${path}.maxDelayMs must be a positive finite number no greater than ${maxTimerDelayMs}`);
    }
    if (initialDelayMs > maxDelayMs) throw new Error(`${path}.initialDelayMs must be less than or equal to maxDelayMs`);
    if (!Number.isFinite(jitterRatio) || jitterRatio < 0 || jitterRatio > 1) {
      throw new Error(`${path}.jitterRatio must be between 0 and 1`);
    }
    return Object.freeze({ initialDelayMs, maxDelayMs, jitterRatio });
  };

  const resolveRetryPolicy = (config, path) => {
    if (config === undefined) {
      return Object.freeze({
        mode: 'normal',
        maxRetries: 5,
        retryableCodes: defaultRetryableCodes,
        ...resolveBackoff(undefined, `${path}.backoff`),
      });
    }
    for (const key of Object.keys(config)) {
      if (!['mode', 'maxRetries', 'retryableCodes', 'backoff'].includes(key)) throw new Error(`${path}: unknown key "${key}"`);
    }
    if (config.mode === 'normal') {
      const maxRetries = config.maxRetries ?? 5;
      const retryableCodes = config.retryableCodes ?? [...defaultRetryableCodes];
      if (!Number.isSafeInteger(maxRetries) || maxRetries < 0) throw new Error(`${path}.maxRetries must be a non-negative safe integer`);
      if (!Array.isArray(retryableCodes) || retryableCodes.length === 0) throw new Error(`${path}.retryableCodes must not be empty`);
      if (retryableCodes.some((code) => typeof code !== 'string' || code.length === 0)) {
        throw new Error(`${path}.retryableCodes must contain only non-empty strings`);
      }
      if (new Set(retryableCodes).size !== retryableCodes.length) throw new Error(`${path}.retryableCodes must not contain duplicates`);
      return Object.freeze({
        mode: 'normal',
        maxRetries,
        retryableCodes: Object.freeze([...retryableCodes]),
        ...resolveBackoff(config.backoff, `${path}.backoff`),
      });
    }
    if (config.mode === 'always') {
      return Object.freeze({ mode: 'always', ...resolveBackoff(config.backoff, `${path}.backoff`) });
    }
    throw new Error(`${path}.mode must be "normal" or "always"`);
  };

  const warnAdaptersListenerFailure = (error) => {
    writeErr('llm: an llm/adapters-updated listener failed');
    writeErr(error);
  };
  const emitAdaptersUpdated = () => {
    for (const listener of workerEvents.dispatch('emit', ['llm/adapters-updated'])) {
      try {
        const returned = listener();
        if (returned != null && typeof returned.then === 'function') {
          void Promise.resolve(returned).then(undefined, warnAdaptersListenerFailure);
        }
      } catch (error) {
        warnAdaptersListenerFailure(error);
      }
    }
  };

  const prepareRoutes = (providers, adapter, owned) => {
    const unique = new Set();
    const registrations = [];
    for (const provider of providers) {
      if (typeof provider !== 'string' || provider.length === 0) {
        throw llmError('adapter provider names must be non-empty', 'INVALID_ADAPTER');
      }
      if (unique.has(provider) || (adapters.has(provider) && !owned.has(provider))) {
        throw llmError(`an adapter for provider "${provider}" is already registered`, 'DUPLICATE_ADAPTER');
      }
      const info = adapter.providerInfo(provider);
      if (typeof info?.id !== 'string' || info.id !== provider || typeof info.name !== 'string' || info.name.length === 0) {
        throw llmError(`adapter metadata for provider "${provider}" must preserve its id and have a non-empty name`, 'INVALID_ADAPTER');
      }
      unique.add(provider);
      const retryPolicy = adapter.providerRetryPolicy?.(provider)
        ?? resolveRetryPolicy(undefined, `llm: provider "${provider}" retryPolicy`);
      registrations.push({ adapter, provider: { id: info.id, name: info.name }, retryPolicy });
    }
    return registrations;
  };

  const commitRoutes = (owned, registrations) => {
    for (const provider of owned) adapters.delete(provider);
    owned.clear();
    for (const registration of registrations) {
      adapters.set(registration.provider.id, registration);
      owned.add(registration.provider.id);
    }
    emitAdaptersUpdated();
  };

  const registration = (provider) => {
    const hit = adapters.get(provider);
    if (!hit) throw llmError(`no adapter registered for provider "${provider}"`, 'NO_ADAPTER');
    return hit;
  };

  const detachDirectoryEntry = (entry) => ({
    ...entry,
    settingsPath: [...entry.settingsPath],
    ...(entry.baseURLEnv === undefined ? {} : { baseURLEnv: [...entry.baseURLEnv] }),
    ...(entry.nativeAuth === undefined ? {} : { nativeAuth: { ...entry.nativeAuth, env: [...entry.nativeAuth.env] } }),
  });

  const detachedModalities = (modalities) => modalities === undefined ? undefined : [...modalities];
  const validateInputModalityList = (value) => Array.isArray(value) && value.every((item) => typeof item === 'string' && item.length > 0);

  const normalizeModelInfo = (route, model, resolved) => {
    const provider = route.provider.id;
    if (
      typeof resolved?.provider !== 'string' || resolved.provider !== provider
      || typeof resolved.id !== 'string' || resolved.id !== model
      || typeof resolved.name !== 'string' || resolved.name.length === 0
      || (resolved.description !== undefined && typeof resolved.description !== 'string')
    ) {
      throw llmError(`adapter returned invalid exact model metadata for provider "${provider}" model "${model}"`, 'INVALID_MODEL_INFO');
    }
    const context = resolved.context;
    if (context !== undefined && (!Number.isInteger(context.contextWindow) || context.contextWindow <= 0)) {
      throw llmError(`adapter returned invalid context metadata for provider "${provider}" model "${model}"`, 'INVALID_MODEL_CONTEXT');
    }
    if (resolved.inputModalities !== undefined && !validateInputModalityList(resolved.inputModalities)) {
      throw llmError(`adapter returned invalid exact model metadata for provider "${provider}" model "${model}"`, 'INVALID_MODEL_INFO');
    }
    if (resolved.systemPromptUpdate !== undefined && resolved.systemPromptUpdate !== 'in-history') {
      throw llmError(`adapter returned invalid system prompt update mode for provider "${provider}" model "${model}"`, 'INVALID_MODEL_INFO');
    }
    if (resolved.toolUpdate !== undefined && resolved.toolUpdate !== 'in-history' && resolved.toolUpdate !== 'addition-only') {
      throw llmError(`adapter returned invalid tool update mode for provider "${provider}" model "${model}"`, 'INVALID_MODEL_INFO');
    }
    const defaultMaxTokens = resolved.defaultMaxTokens;
    if (defaultMaxTokens !== undefined && (!Number.isSafeInteger(defaultMaxTokens) || defaultMaxTokens <= 0)) {
      throw llmError(`adapter returned invalid default maxTokens for provider "${provider}" model "${model}"`, 'INVALID_MODEL_MAX_TOKENS');
    }
    const info = {
      provider,
      id: model,
      name: resolved.name,
      ...(resolved.description === undefined ? {} : { description: resolved.description }),
      ...(resolved.inputModalities === undefined ? {} : { inputModalities: detachedModalities(resolved.inputModalities) }),
      ...(context === undefined ? {} : { context: { contextWindow: context.contextWindow } }),
      ...(defaultMaxTokens === undefined ? {} : { defaultMaxTokens }),
      ...(resolved.systemPromptUpdate === undefined ? {} : { systemPromptUpdate: resolved.systemPromptUpdate }),
      ...(resolved.toolUpdate === undefined ? {} : { toolUpdate: resolved.toolUpdate }),
    };
    const reasoning = resolved.reasoning;
    if (reasoning === undefined) return info;
    if (!Array.isArray(reasoning.efforts) || reasoning.efforts.length === 0) {
      throw llmError(`adapter returned invalid reasoning metadata for provider "${provider}" model "${model}"`, 'INVALID_MODEL_REASONING');
    }
    const seen = new Set();
    const efforts = reasoning.efforts.map((effort) => {
      if (
        typeof effort?.id !== 'string' || effort.id.length === 0
        || typeof effort.name !== 'string' || effort.name.length === 0
        || (effort.description !== undefined && typeof effort.description !== 'string')
        || seen.has(effort.id)
      ) {
        throw llmError(`adapter returned invalid or duplicate reasoning effort metadata for provider "${provider}" model "${model}"`, 'INVALID_MODEL_REASONING');
      }
      seen.add(effort.id);
      return { id: effort.id, name: effort.name, ...(effort.description === undefined ? {} : { description: effort.description }) };
    });
    if (reasoning.defaultEffort !== undefined && !seen.has(reasoning.defaultEffort)) {
      throw llmError(`adapter returned an unknown default reasoning effort for provider "${provider}" model "${model}"`, 'INVALID_MODEL_REASONING');
    }
    return { ...info, reasoning: { efforts, ...(reasoning.defaultEffort === undefined ? {} : { defaultEffort: reasoning.defaultEffort }) } };
  };

  const resolveModelInfoFor = async (route, model, signal) => {
    const resolved = await route.adapter.resolveModel(route.provider.id, model, signal);
    return normalizeModelInfo(route, model, resolved);
  };

  const resolveCallWithInfo = (config, info) => {
    const defaulted = config.maxTokens === undefined && info.defaultMaxTokens !== undefined
      ? { ...config, maxTokens: info.defaultMaxTokens }
      : config;
    const reasoning = info.reasoning;
    const requested = defaulted.reasoningEffort;
    let resolvedConfig = defaulted;
    if (reasoning === undefined) {
      if (requested !== undefined) {
        throw llmError(`provider "${config.provider}" model "${config.model}" does not support reasoning effort "${requested}"`, 'UNSUPPORTED_REASONING_EFFORT');
      }
    } else {
      const effective = requested ?? reasoning.defaultEffort;
      if (effective !== undefined) {
        if (!reasoning.efforts.some((effort) => effort.id === effective)) {
          throw llmError(`provider "${config.provider}" model "${config.model}" does not support reasoning effort "${effective}"`, 'UNSUPPORTED_REASONING_EFFORT');
        }
        if (requested !== effective) resolvedConfig = { ...defaulted, reasoningEffort: effective };
      }
    }
    return { config: resolvedConfig, ...(info.context === undefined ? {} : { context: info.context }), modelInfo: info };
  };

  const callConfigEquals = (options, config) => options
    && options.provider === config.provider
    && options.model === config.model
    && options.reasoningEffort === config.reasoningEffort
    && options.temperature === config.temperature
    && options.maxTokens === config.maxTokens
    && JSON.stringify(options.stop ?? null) === JSON.stringify(config.stop ?? null);

  const normalizeFailure = (error) => {
    if (error?.failure && typeof error.failure.message === 'string' && typeof error.failure.code === 'string') return error.failure;
    return { message: error?.message ?? String(error), code: error?.code ?? 'UNKNOWN' };
  };
  const adapterFailureChunk = (error, signal) => {
    const failure = normalizeFailure(error);
    return {
      type: 'finish',
      reason: signal?.aborted || failure.code === 'ABORTED' ? { kind: 'aborted', failure } : { kind: 'error', failure },
    };
  };

  async function* adapterStream(options, prepared) {
    let iterator;
    try {
      const route = prepared?.registration ?? registration(options.provider);
      const adapter = route.adapter;
      let modelInfo;
      let resolvedConfig;
      let dispatch;
      if (prepared === undefined) {
        const adapterCall = await adapter.prepareCall(options.provider, options.model, options.signal);
        modelInfo = normalizeModelInfo(route, options.model, adapterCall.model);
        resolvedConfig = resolveCallWithInfo(options, modelInfo).config;
        dispatch = (nextOptions) => adapterCall.stream(nextOptions);
      } else {
        modelInfo = prepared.modelInfo;
        resolvedConfig = prepared.config;
        dispatch = prepared.dispatch;
      }
      if (prepared !== undefined && !callConfigEquals(options, resolvedConfig)) {
        throw llmError('prepared LLM call config changed before adapter dispatch', 'INVALID_PREPARED_CALL');
      }
      const resolvedOptions = callConfigEquals(options, resolvedConfig) ? options : { ...options, ...resolvedConfig };
      const stream = dispatch(resolvedOptions);
      iterator = stream[Symbol.asyncIterator]();
    } catch (error) {
      yield adapterFailureChunk(error, options.signal);
      return;
    }

    let completed = false;
    try {
      for (;;) {
        let item;
        try {
          const next = await iterator.next();
          item = next.done ? { done: true } : { done: false, value: next.value };
        } catch (error) {
          completed = true;
          yield adapterFailureChunk(error, options.signal);
          return;
        }
        if (item.done) {
          completed = true;
          return;
        }
        yield item.value;
      }
    } finally {
      if (!completed) {
        const close = iterator.return?.bind(iterator);
        if (close) await close();
      }
    }
  }

  const streamWithRegistration = (options, prepared) => workerEvents.waterfall(
    runtime,
    'llm/stream',
    options,
    () => adapterStream(options, prepared),
  );

  const notifyAdapterTopology = (service, params) => {
    void hostServiceCall(service, params).catch(() => {});
  };

  const runtime = {
    __bridgeProjection: 'llm',
    registerAdapter(providers, adapter) {
      if (!Array.isArray(providers) || providers.length === 0) {
        throw llmError('an adapter must register at least one provider', 'INVALID_ADAPTER');
      }
      const owned = new Set();
      let released = false;
      const callbackId = `llm-cb-${nextCallbackId++}`;
      const record = { adapter, callbackId, capture: undefined };
      const commit = (next) => {
        const registrations = prepareRoutes(next, adapter, owned);
        commitRoutes(owned, registrations);
        if (record.capture) {
          record.capture.providers = registrations.map((entry) => entry.provider.id);
          record.capture.providerNames = Object.fromEntries(registrations.map((entry) => [entry.provider.id, entry.provider.name]));
          record.capture.retryPolicies = Object.fromEntries(registrations.map((entry) => [entry.provider.id, sanitizeJson(entry.retryPolicy)]));
          notifyAdapterTopology('llm/replaceAdapter', sanitizeJson(record.capture));
        }
      };
      record.capture = {
        callbackId,
        providers: [],
        providerNames: {},
        retryPolicies: {},
      };
      llmAdapterCallbacks.set(callbackId, record);
      try {
        commit(providers);
      } catch (error) {
        llmAdapterCallbacks.delete(callbackId);
        throw error;
      }
      const dispose = () => {
        if (released) return;
        released = true;
        for (const provider of owned) adapters.delete(provider);
        owned.clear();
        llmAdapterCallbacks.delete(callbackId);
        for (const [streamId, state] of llmStreamStates) {
          if (state.callbackId === callbackId) {
            state.controller.abort();
            void state.iterator.return?.().catch?.(() => {});
            llmStreamStates.delete(streamId);
          }
        }
        notifyAdapterTopology('llm/disposeAdapter', { callbackId });
        emitAdaptersUpdated();
      };
      const activation = activationContext.getStore();
      if (activation) {
        activation.llmAdapterCaptures.push(record.capture);
        activation.disposers.push(dispose);
      }
      const handle = () => dispose();
      handle.replace = (next) => {
        if (released) throw llmError('a disposed adapter registration cannot replace its routes', 'REGISTRATION_DISPOSED');
        commit(next);
      };
      return handle;
    },
    registration,
    listProviders() {
      return [...adapters.values()].map(({ provider }) => ({ ...provider }));
    },
    registerConfigurableProviders(entries) {
      if (!Array.isArray(entries) || entries.length === 0) {
        throw llmError('a configurable-provider registration must declare at least one provider', 'INVALID_DIRECTORY');
      }
      let held = [];
      let disposed = false;
      const capture = { entries: [] };
      const commit = (candidates) => {
        const detached = [];
        const own = new Set(held.map((entry) => entry.provider));
        for (const entry of candidates) {
          if (typeof entry?.provider !== 'string' || entry.provider.length === 0
            || typeof entry.displayName !== 'string' || entry.displayName.length === 0
            || typeof entry.settingsNs !== 'string' || entry.settingsNs.length === 0) {
            throw llmError('configurable providers need a non-empty provider, displayName, and settingsNs', 'INVALID_DIRECTORY');
          }
          if (!Array.isArray(entry.settingsPath) || entry.settingsPath.some((segment) => typeof segment !== 'string' || segment.length === 0)) {
            throw llmError(`configurable provider "${entry.provider}" has an empty settingsPath segment`, 'INVALID_DIRECTORY');
          }
          if ((directory.has(entry.provider) && !own.has(entry.provider)) || detached.some((seen) => seen.provider === entry.provider)) {
            throw llmError(`configurable provider "${entry.provider}" is already declared`, 'DUPLICATE_DIRECTORY');
          }
          detached.push(detachDirectoryEntry(entry));
        }
        for (const entry of held) directory.delete(entry.provider);
        held = detached;
        for (const entry of detached) directory.set(entry.provider, entry);
        capture.entries = sanitizeJson(detached);
        emitAdaptersUpdated();
      };
      commit(entries);
      const dispose = () => {
        if (disposed) return;
        disposed = true;
        for (const entry of held) directory.delete(entry.provider);
        held = [];
        emitAdaptersUpdated();
      };
      if (activationContext.getStore()) {
        activationContext.getStore().llmDirectoryCaptures.push(capture);
        activationContext.getStore().disposers.push(dispose);
      }
      const handle = () => dispose();
      handle.replace = (next) => {
        if (disposed) throw llmError('this configurable-provider registration was disposed', 'REGISTRATION_DISPOSED');
        commit(next);
      };
      return handle;
    },
    listConfigurableProviders() {
      return [...directory.values()].map(detachDirectoryEntry);
    },
    registerModelDiscovery(settingsNs, discover) {
      if (typeof settingsNs !== 'string' || settingsNs.length === 0) {
        throw llmError('model discovery needs a non-empty settings namespace', 'INVALID_DISCOVERY');
      }
      if (discoveries.has(settingsNs)) {
        throw llmError(`model discovery for "${settingsNs}" is already registered`, 'DUPLICATE_DISCOVERY');
      }
      discoveries.set(settingsNs, discover);
      const dispose = () => {
        if (discoveries.get(settingsNs) === discover) discoveries.delete(settingsNs);
      };
      if (activationContext.getStore()) activationContext.getStore().disposers.push(dispose);
      return dispose;
    },
    async discoverModels(settingsNs, request, signal) {
      const discover = discoveries.get(settingsNs);
      if (discover === undefined) throw llmError(`no model discovery is registered for "${settingsNs}"`, 'NO_DISCOVERY');
      if ((request?.provider ?? '').length === 0 && (request?.baseURL ?? '').length === 0) {
        throw llmError('model discovery needs a provider route or a baseURL', 'INVALID_DISCOVERY');
      }
      const discovered = await discover(request, signal);
      const seen = new Set();
      const models = [];
      for (const model of discovered ?? []) {
        if (typeof model?.id !== 'string' || model.id.length === 0 || seen.has(model.id)) continue;
        seen.add(model.id);
        models.push({
          id: model.id,
          ...(model.name === undefined ? {} : { name: model.name }),
          ...(model.contextWindow === undefined ? {} : { contextWindow: model.contextWindow }),
          ...(model.maxTokens === undefined ? {} : { maxTokens: model.maxTokens }),
          ...(model.inputModalities === undefined ? {} : { inputModalities: [...model.inputModalities] }),
        });
      }
      return models;
    },
    providerRetryPolicy(provider) {
      return registration(provider).retryPolicy;
    },
    imageRequestPricing(provider, model) {
      return adapters.get(provider)?.adapter.imageRequestPricing?.(provider, model);
    },
    imageRequestTarget(provider, model, image) {
      const target = registration(provider).adapter.imageRequestTarget(provider, model, image);
      return target === undefined ? target : { ...target };
    },
    fileRequestText(ref) {
      const id = typeof ref?.id === 'string' ? ref.id : typeof ref?.attachmentId === 'string' ? ref.attachmentId : 'unknown';
      return `[attached file: ${id}]`;
    },
    async listModels(provider) {
      const adapter = registration(provider).adapter;
      const models = await adapter.listModels(provider);
      const seen = new Set();
      return (models ?? []).map((model) => {
        if (
          typeof model?.provider !== 'string' || model.provider !== provider
          || typeof model.id !== 'string' || model.id.length === 0
          || typeof model.name !== 'string' || model.name.length === 0
          || (model.description !== undefined && typeof model.description !== 'string')
          || seen.has(model.id)
        ) {
          throw llmError(`adapter returned invalid or duplicate model metadata for provider "${provider}"`, 'INVALID_CATALOG');
        }
        seen.add(model.id);
        const badge = model.badge;
        return {
          provider: model.provider,
          id: model.id,
          name: model.name,
          ...(model.description === undefined ? {} : { description: model.description }),
          ...(model.inputModalities === undefined ? {} : { inputModalities: detachedModalities(model.inputModalities) }),
          ...(badge === undefined ? {} : { badge: { text: typeof badge.text === 'string' ? badge.text : { ...badge.text }, tone: badge.tone } }),
        };
      });
    },
    async resolveModelInfo(provider, model, signal) {
      return resolveModelInfoFor(registration(provider), model, signal);
    },
    async resolveCallConfig(config, signal) {
      const route = registration(config.provider);
      const info = await resolveModelInfoFor(route, config.model, signal);
      return resolveCallWithInfo(config, info).config;
    },
    async prepareCall(config, signal, configure) {
      signal?.throwIfAborted?.();
      const { provider, model, ...controls } = config;
      const route = registration(provider);
      const adapterCall = await route.adapter.prepareCall(provider, model, signal);
      signal?.throwIfAborted?.();
      const modelInfo = normalizeModelInfo(route, model, adapterCall.model);
      const proposed = configure === undefined ? config : { ...configure(structuredClone(controls), structuredClone(modelInfo)), provider, model };
      signal?.throwIfAborted?.();
      const resolved = resolveCallWithInfo(proposed, modelInfo);
      const resolvedConfig = Object.freeze(structuredClone(resolved.config));
      const context = resolved.context === undefined ? undefined : Object.freeze(structuredClone(resolved.context));
      const adapterDefaults = Object.freeze({
        ...(proposed.reasoningEffort === undefined && resolvedConfig.reasoningEffort !== undefined ? { reasoningEffort: true } : {}),
        ...(proposed.maxTokens === undefined && resolvedConfig.maxTokens !== undefined ? { maxTokens: true } : {}),
      });
      let dispatched = false;
      return Object.freeze({
        config: resolvedConfig,
        retryPolicy: route.retryPolicy,
        adapterDefaults,
        ...(context === undefined ? {} : { context }),
        ...(modelInfo.inputModalities === undefined ? {} : { inputModalities: Object.freeze([...modelInfo.inputModalities]) }),
        ...(modelInfo.systemPromptUpdate === undefined ? {} : { systemPromptUpdate: modelInfo.systemPromptUpdate }),
        ...(modelInfo.toolUpdate === undefined ? {} : { toolUpdate: modelInfo.toolUpdate }),
        stream: (options) => {
          if (dispatched) throw llmError('a prepared LLM call can only be dispatched once', 'INVALID_PREPARED_CALL');
          if (!callConfigEquals(options, resolvedConfig)) {
            throw llmError('prepared LLM call config changed before adapter dispatch', 'INVALID_PREPARED_CALL');
          }
          dispatched = true;
          return streamWithRegistration(options, {
            registration: route,
            config: resolvedConfig,
            modelInfo,
            dispatch: (nextOptions) => adapterCall.stream(nextOptions),
          });
        },
      });
    },
    stream(options) {
      return streamWithRegistration(options);
    },
  };
  return runtime;
}


// Generic worker-owned service callbacks. Projections register one entry per
// in-flight credential mutation or live authentication provider; activation
// disposers remove them, and the 1024-entry bound is backpressure against a
// runaway plugin because every legitimate registration is explicitly awaited
// or effect-owned.
const serviceCallbacks = new Map();
let nextServiceCallbackId = 1;
function registerServiceCallback(callback) {
  if (serviceCallbacks.size >= 1024) throw new Error('worker service callback budget exhausted');
  const callbackId = `service-callback-${nextServiceCallbackId++}`;
  serviceCallbacks.set(callbackId, callback);
  const owner = owningBridgeActivation();
  if (owner) owner.disposers.push(() => serviceCallbacks.delete(callbackId));
  return callbackId;
}
function unregisterServiceCallback(callbackId) {
  serviceCallbacks.delete(callbackId);
}
async function handleInvokeServiceCallback(params) {
  const callback = serviceCallbacks.get(params?.callbackId);
  if (!callback) throw new Error(`unknown worker service callback ${params?.callbackId}`);
  const args = Array.isArray(params?.args) ? params.args : [params?.args];
  return sanitizeJson(await callback(...args));
}

// ---------------------------------------------------------------------------
// Typert contribution mirror.
//
// In the oracle the registry, Gateway, and business Service share one process:
// `ctx.typert.register()` publishes descriptors and the Gateway later resolves
// the live Service object by key. The isolated worker already reproduces that
// service graph internally, but the native Gateway owns browser transport. This
// mirror therefore sends the lossless descriptor shape across the bridge while
// keeping method execution, strict codecs, and service identity in the worker.
// Registration and withdrawal use the existing bounded service-callback table;
// disposing the owning activation removes both, so no process-global remote
// method or closure outlives its Cordis fiber.
// ---------------------------------------------------------------------------

const mirroredTypertRegistries = new WeakSet();
let nextTypertRegistrationId = 1;

function typertEndpointOf(descriptor) {
  return `${descriptor?.namespace}/${descriptor?.method}`;
}

function assertTypertPlainObject(value, endpoint) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    const error = new Error(`typert gateway: ${endpoint}: args must be a plain object`);
    error.code = 'gateway/arguments-invalid';
    throw error;
  }
  const prototype = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null) {
    const error = new Error(`typert gateway: ${endpoint}: args must be a plain object`);
    error.code = 'gateway/arguments-invalid';
    throw error;
  }
}

function decodeTypertArgument(codec, value, endpoint, field) {
  try {
    if (codec?.mode === 'strict') {
      if (typeof codec.create !== 'function') throw new TypeError('strict codec has no create() factory');
      value = codec.create().parse(value);
    }
    JSON.stringify(value);
    return value;
  } catch (cause) {
    const error = new Error(`typert gateway: ${endpoint}: wire field ${JSON.stringify(field)} failed boundary validation`);
    error.code = 'gateway/input-invalid';
    error.details = { endpoint, field };
    error.cause = cause;
    throw error;
  }
}

function prepareTypertWorkerInvocation(descriptor, wireArgs) {
  const endpoint = typertEndpointOf(descriptor);
  assertTypertPlainObject(wireArgs, endpoint);
  const expected = new Set((descriptor.parameters ?? []).map((parameter) => parameter.wire));
  if (descriptor.invocation?.kind === 'context') expected.add(descriptor.invocation.wire);
  const actual = Reflect.ownKeys(wireArgs);
  const extra = actual.filter((key) => typeof key !== 'string' || !expected.has(key));
  const acceptsMissing = new Set((descriptor.parameters ?? [])
    .filter((parameter) => parameter.source === 'json'
      && (parameter.acceptsUndefined === true || parameter.codec?.mode === 'src-json'))
    .map((parameter) => parameter.wire));
  const missing = [...expected].filter((key) => !Object.hasOwn(wireArgs, key) && !acceptsMissing.has(key));
  if (extra.length || missing.length) {
    const clauses = [];
    if (missing.length) clauses.push(`missing ${missing.map((key) => JSON.stringify(key)).join(', ')}`);
    if (extra.length) clauses.push(`unexpected ${extra.map((key) => JSON.stringify(String(key))).join(', ')}`);
    const error = new Error(`typert gateway: ${endpoint}: args fields do not match the descriptor: ${clauses.join('; ')}`);
    error.code = 'gateway/arguments-invalid';
    error.details = { endpoint };
    throw error;
  }
  const validated = {};
  if (descriptor.invocation?.kind === 'context') validated[descriptor.invocation.wire] = wireArgs[descriptor.invocation.wire];
  for (const parameter of descriptor.parameters ?? []) {
    if (!Object.hasOwn(wireArgs, parameter.wire)) continue;
    validated[parameter.wire] = parameter.source === 'json'
      ? decodeTypertArgument(parameter.codec, wireArgs[parameter.wire], endpoint, parameter.wire)
      : wireArgs[parameter.wire];
  }
  return validated;
}

async function invokeMirroredTypertMethod(contribution, request) {
  const endpoint = request?.endpoint;
  const descriptor = (contribution.invocations ?? []).find((candidate) => typertEndpointOf(candidate) === endpoint);
  if (!descriptor) throw new Error(`typert gateway: ${endpoint}: no active Remote method exports this endpoint`);
  const validated = prepareTypertWorkerInvocation(descriptor, request?.args ?? {});
  if (descriptor.invocation?.kind !== 'direct') {
    const error = new Error(`typert gateway: ${endpoint}: Context receivers are unavailable through the isolated worker mirror`);
    error.code = 'gateway/context-unavailable';
    throw error;
  }
  const receiver = serviceRegistry[descriptor.service];
  if (!receiver || (typeof receiver !== 'object' && typeof receiver !== 'function')) {
    const error = new Error(`typert gateway: ${endpoint}: active Service ${JSON.stringify(descriptor.service)} is unavailable`);
    error.code = 'gateway/service-unavailable';
    throw error;
  }
  const implementation = descriptor.implementation ?? descriptor.method;
  const method = Reflect.get(receiver, implementation);
  if (typeof method !== 'function') {
    const error = new Error(`typert gateway: ${endpoint}: active Service ${JSON.stringify(descriptor.service)} has no callable method ${JSON.stringify(implementation)}`);
    error.code = 'gateway/method-unavailable';
    throw error;
  }
  const args = (descriptor.parameters ?? []).map((parameter) => validated[parameter.wire]);
  if (descriptor.cancellation !== undefined) {
    // The carrier cancellation token cannot be a live JavaScript AbortSignal
    // across JSON. Supply the oracle-shaped inert signal for the unary worker
    // call; transport cancellation still terminates the bridge invocation as a
    // carrier failure instead of committing a detached success.
    args.push(new AbortController().signal);
  }
  return await Reflect.apply(method, receiver, args);
}

function mirrorTypertContribution(contribution) {
  const registrationId = `typert-registration-${nextTypertRegistrationId++}`;
  const callbackId = registerServiceCallback((request) => invokeMirroredTypertMethod(contribution, request));
  const ready = hostServiceCall('typert/registerContribution', {
    registrationId,
    package: contribution.package,
    callbackId,
    invocations: contribution.invocations,
  }).catch((error) => {
    writeErr(`cordis typert contribution mirror failed: ${error?.message ?? error}`);
  });
  trackSurfaceRegistration(ready);
  let withdrawn = false;
  return () => {
    if (withdrawn) return;
    withdrawn = true;
    unregisterServiceCallback(callbackId);
    void hostServiceCall('typert/unregisterContribution', { registrationId }).catch(() => undefined);
  };
}

function installTypertRegistryMirror(registry) {
  if (!registry || (typeof registry !== 'object' && typeof registry !== 'function')) return;
  if (mirroredTypertRegistries.has(registry)) return;
  const original = registry.register;
  if (typeof original !== 'function') return;
  mirroredTypertRegistries.add(registry);
  Object.defineProperty(registry, 'register', {
    configurable: true,
    writable: true,
    value(contribution) {
      const dispose = original.call(this, contribution);
      if (contribution?.face !== 'host' || !Array.isArray(contribution.invocations) || contribution.invocations.length === 0) {
        return dispose;
      }
      const withdrawMirror = mirrorTypertContribution(contribution);
      let disposed = false;
      return function mirroredTypertDispose(...args) {
        if (disposed) return undefined;
        disposed = true;
        const outcome = dispose.apply(this, args);
        const withdraw = () => withdrawMirror();
        if (outcome && typeof outcome.then === 'function') {
          return Promise.resolve(outcome).then((value) => {
            withdraw();
            return value;
          }, (error) => {
            throw error;
          });
        }
        withdraw();
        return outcome;
      };
    },
  });
}

function trackSurfaceRegistration(promise) {
  const owner = owningBridgeActivation();
  if (!owner) return promise;
  if (!Array.isArray(owner.surfaceRegistrations)) owner.surfaceRegistrations = [];
  owner.surfaceRegistrations.push(promise);
  return promise;
}

function makePeerProjection(facts) {
  const controller = new AbortController();
  const listeners = new Set();
  const peer = {
    id: facts?.id ?? crypto.randomUUID(),
    principal: facts?.principal ?? { kind: 'owner' },
    interactions: facts?.interactions ?? 'answer',
    signal: controller.signal,
    onDispose(callback) {
      if (typeof callback !== 'function') return;
      if (controller.signal.aborted) queueMicrotask(callback);
      else listeners.add(callback);
    },
    async dispose() {
      if (controller.signal.aborted) return;
      controller.abort();
      for (const callback of [...listeners]) callback();
      listeners.clear();
    },
  };
  return peer;
}

// Oracle packages/client/connection/src/rpc-host.ts CHANNEL_PATTERN and
// ENDPOINT_SEGMENT_PATTERN: one leading slash, then a nonempty run of the
// admitted channel alphabet; endpoint segments exclude '.' and '..' at the
// use site exactly like the oracle endpointFromPath.
const CONNECTION_RPC_CHANNEL_PATTERN = /^\/[A-Za-z0-9._~-]+$/;
const CONNECTION_RPC_ENDPOINT_SEGMENT_PATTERN = /^[A-Za-z0-9_$.-]+$/;
// Oracle packages/client/connection/src/http-bridge.ts
// DEFAULT_MAX_REQUEST_BODY_BYTES: the aggregate image default after base64
// expansion plus envelope headroom, and the per-request resident bound because
// the carrier buffers every body in memory.
const CONNECTION_RPC_MAX_REQUEST_BODY_BYTES = 300 * 1024 * 1024;

function connectionRpcEndpointFromPath(channel, pathname) {
  if (typeof pathname !== 'string' || !pathname.startsWith(`${channel}/`)) return undefined;
  const endpoint = pathname.slice(channel.length + 1);
  const segments = endpoint.split('/');
  if (segments.some((segment) =>
    segment === '' || segment === '.' || segment === '..' || !CONNECTION_RPC_ENDPOINT_SEGMENT_PATTERN.test(segment))) {
    return undefined;
  }
  return endpoint;
}

function connectionRpcServerResponse(rpcId, result) {
  // Oracle rpc-host.ts fullResponse: failures and attachment-free successes
  // travel as one JSON server-response envelope; successes carrying binary
  // attachments reframe as multipart/form-data with the metadata part.
  // Oracle fullResponse reads result.ok unconditionally: a handler settling
  // without a result is a plugin defect that surfaces as the enclosing
  // handler-failure 500, never as a well-formed envelope.
  if (!result.ok) {
    return Response.json({ type: 'server-response', rpcId, result });
  }
  const { attachments, ...success } = result;
  const body = { type: 'server-response', rpcId, result: success };
  if (attachments === undefined || attachments.length === 0) return Response.json(body);
  const parts = new FormData();
  const attachmentMetadata = attachments.map((attachment, index) => {
    const part = `bytes-${index}`;
    parts.set(part, new Blob([new Uint8Array(attachment.bytes)]));
    return { path: [...attachment.path], codec: 'bytes', part };
  });
  parts.set('metadata', JSON.stringify({ ...body, attachments: attachmentMetadata }));
  return new Response(parts);
}

function connectionRpcErrorResponse(rpcId, error) {
  return connectionRpcServerResponse(rpcId, { ok: false, error });
}

function connectionRpcClientRequestIssues(body) {
  // Oracle clientRequestSchema (zod object, non-strict): the envelope type is
  // the literal 'client-request', rpcId and method are required strings, the
  // payload is unconstrained and may be absent, and unknown keys pass.
  const issues = [];
  if (body === null || typeof body !== 'object' || Array.isArray(body)) {
    issues.push({ code: 'invalid_type', expected: 'object', path: [], message: 'expected object' });
    return issues;
  }
  if (body.type !== 'client-request') {
    issues.push({ code: 'invalid_literal', expected: 'client-request', path: ['type'], message: 'expected client-request' });
  }
  if (typeof body.rpcId !== 'string') {
    issues.push({ code: 'invalid_type', expected: 'string', path: ['rpcId'], message: 'expected string' });
  }
  if (typeof body.method !== 'string') {
    issues.push({ code: 'invalid_type', expected: 'string', path: ['method'], message: 'expected string' });
  }
  return issues;
}

function makeConnectionRpcFetchHandler(channel, handler) {
  return {
    requestBodyMode: () => 'buffered',
    async fetch(request, peer) {
      const endpoint = connectionRpcEndpointFromPath(channel, new URL(request.url).pathname);
      if (request.method !== 'POST' || endpoint === undefined) {
        return new Response('not found', { status: 404 });
      }
      const mediaType = request.headers.get('content-type')?.split(';', 1)[0]?.trim().toLowerCase();
      if (mediaType !== 'application/json') {
        return new Response('content type must be application/json', { status: 415 });
      }
      let body;
      try {
        body = await request.json();
      } catch {
        return new Response('body is not JSON', { status: 400 });
      }
      const issues = connectionRpcClientRequestIssues(body);
      if (issues.length > 0) {
        const rawId = body && typeof body === 'object' ? body.rpcId : undefined;
        const rpcId = typeof rawId === 'string' ? rawId : 'invalid-request';
        return connectionRpcErrorResponse(rpcId, {
          code: 'gateway/bad-request',
          message: 'invalid client-request message',
          details: { issues },
        });
      }
      if (body.method !== endpoint) {
        return connectionRpcErrorResponse(body.rpcId, {
          code: 'gateway/bad-request',
          message: `method ${JSON.stringify(body.method)} does not match endpoint ${JSON.stringify(endpoint)}`,
          details: { issues: [] },
        });
      }
      try {
        const result = await handler(endpoint, body.payload, request.signal, peer);
        return connectionRpcServerResponse(body.rpcId, result);
      } catch (error) {
        return new Response(`handler failure: ${String(error)}`, { status: 500 });
      }
    },
  };
}

async function connectionRpcBridge(req, res, fetchHandler, peer) {
  // Oracle packages/client/connection/src/http-bridge.ts bridge(): client
  // close aborts through the response lifecycle, buffered bodies enforce the
  // carrier cap before allocation, and response writes respect backpressure.
  const abort = new AbortController();
  res.on('close', () => {
    if (!res.writableEnded) abort.abort();
  });
  const url = new URL(req.url ?? '/', 'http://dsh.internal');
  const method = req.method ?? 'GET';
  const headers = Object.fromEntries(
    Object.entries(req.headers ?? {}).filter(([, value]) => typeof value === 'string'),
  );
  const bodyMode = fetchHandler.requestBodyMode({ method, url });
  let request;
  if (bodyMode === 'buffered') {
    const declaredLength = (req.headers ?? {})['content-length'];
    if (declaredLength !== undefined && Number(declaredLength) > CONNECTION_RPC_MAX_REQUEST_BODY_BYTES) {
      res.writeHead(413, { connection: 'close' });
      res.end();
      req.destroy();
      return;
    }
    const chunks = [];
    let received = 0;
    for await (const chunk of req) {
      const buffer = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      received += buffer.byteLength;
      if (received > CONNECTION_RPC_MAX_REQUEST_BODY_BYTES) {
        res.writeHead(413, { connection: 'close' });
        res.end();
        req.destroy();
        return;
      }
      chunks.push(buffer);
    }
    request = new Request(url, {
      method,
      headers,
      ...(chunks.length > 0 ? { body: Buffer.concat(chunks) } : {}),
      signal: abort.signal,
    });
  } else {
    request = new Request(url, {
      method,
      headers,
      body: Readable.toWeb(req),
      signal: abort.signal,
      duplex: 'half',
    });
  }
  annotateWebPeer(request, req?.[BRIDGE_WEB_PEER]);
  const response = await fetchHandler.fetch(request, peer);
  const requestUnread = bodyMode === 'streaming' && !req.readableEnded;
  const responseHeaders = Object.fromEntries(response.headers.entries());
  res.writeHead(response.status, requestUnread ? { ...responseHeaders, connection: 'close' } : responseHeaders);
  if (response.body === null) {
    res.end();
    if (requestUnread) req.destroy();
    return;
  }
  for await (const chunk of response.body) {
    if (abort.signal.aborted) continue;
    if (!res.write(chunk) && !res.destroyed) {
      await new Promise((resolve) => {
        const done = () => {
          res.off('drain', done);
          res.off('close', done);
          resolve();
        };
        res.once('drain', done);
        res.once('close', done);
      });
    }
  }
  res.end();
  if (requestUnread) req.destroy();
}

function makeConnectionProjection() {
  const validEndpointSegment = (segment) => /^[A-Za-z0-9_$.-]+$/.test(segment) && segment !== '.' && segment !== '..';
  const endpointFromApiPath = (path) => {
    if (typeof path !== 'string' || !path.startsWith('/api/')) return undefined;
    const endpoint = path.slice('/api/'.length);
    const segments = endpoint.split('/');
    if (segments.some((segment) => segment === '' || !validEndpointSegment(segment))) return undefined;
    return endpoint;
  };
  const admit = (request) => {
    // The webserver authorization listener is connection.admit in the
    // oracle composition. Mirrored routes therefore carry the peer fact only
    // after exactly that decision; reusing it preserves the synchronous
    // oracle shape without a second credential verification. The contract
    // ConnectionTrustRequest shape is {headers}: plugins re-present the
    // admitted request's own headers object, which carries the same
    // annotation, so the re-check consults both.
    const peer = request?.[BRIDGE_WEB_PEER] ?? request?.headers?.[BRIDGE_WEB_PEER];
    if (!peer || typeof peer.id !== 'string' || peer.id.length === 0) {
      return { rejection: 401 };
    }
    return { peer };
  };
  return {
    __bridgeProjection: 'connection',
    admit,
    requestRejection(request) {
      const admission = admit(request);
      return 'rejection' in admission ? admission.rejection : undefined;
    },
    rpc: {
      handle(channel, handler) {
        if (!CONNECTION_RPC_CHANNEL_PATTERN.test(channel) || channel === '/api') {
          throw new Error(`connection: invalid or reserved RPC channel ${JSON.stringify(channel)}`);
        }
        if (typeof handler !== 'function') {
          throw new TypeError('connection.rpc.handle requires a handler function');
        }
        const webServer = serviceRegistry.webServer;
        if (webServer === undefined || typeof webServer.register !== 'function') {
          throw new Error('connection: RPC channels require a WebServer');
        }
        const fetchHandler = makeConnectionRpcFetchHandler(channel, handler);
        const dispose = webServer.register({
          kind: 'prefix',
          path: channel,
          auth: 'required',
          handler: async (req, res, peer) => {
            if (peer === undefined || res.destroyed) return;
            await connectionRpcBridge(req, res, fetchHandler, peer);
          },
        });
        return async () => {
          dispose();
        };
      },
      intercept(channel, matches, handler) {
        if (channel !== '/api') {
          throw new Error(`connection: invalid shared RPC channel ${JSON.stringify(channel)}`);
        }
        if (typeof matches !== 'function' || typeof handler !== 'function') {
          throw new TypeError('connection.rpc.intercept expects an endpoint matcher and handler');
        }
        throw new Error('connection: shared /api RPC interception is unavailable in the isolated JavaScript bridge');
      },
    },
    createPeer(options) {
      // Peer creation is local and synchronous in the oracle. The native host
      // materializes the corresponding transport Peer only if an
      // authentication provider returns this projection across the bridge.
      if (!options || typeof options !== 'object' || !options.principal) {
        throw new TypeError('connection.createPeer requires principal options');
      }
      return makePeerProjection(options);
    },
    authentication: {
      register(provider) {
        if (!provider || typeof provider.authenticate !== 'function') {
          throw new TypeError('connection.authentication.register requires an authenticate provider');
        }
        const callbackId = registerServiceCallback((request) => provider.authenticate(request));
        const registrationId = `connection-auth-${nextServiceCallbackId++}`;
        trackSurfaceRegistration(hostServiceCall('connection.authentication/register', { registrationId, callbackId }));
        return async () => {
          unregisterServiceCallback(callbackId);
          await hostServiceCall('connection.authentication/dispose', { registrationId }).catch(() => undefined);
        };
      },
      authenticate(request) {
        throw new Error('connection.authentication.authenticate is owned by the native host in this composition');
      },
    },
    fetch: {
      register(route) {
        // Mirrors packages/client/connection/src/rpc-host.ts assertFetchRoute:
        // exact routes live below /api, own a non-repeating non-empty method
        // set, and expose one Fetch closure. The node:http exchange adapts
        // back into a Fetch Request exactly like the oracle bridge() does.
        if (!route || typeof route !== 'object') {
          throw new TypeError('connection.fetch.register expects a route object');
        }
        if (endpointFromApiPath(route.path) === undefined) {
          throw new Error(`connection: invalid exact Fetch route ${JSON.stringify(route.path)}`);
        }
        if (!Array.isArray(route.methods) || route.methods.length === 0) {
          throw new Error(`connection: exact Fetch route ${JSON.stringify(route.path)} declares no methods`);
        }
        const methods = new Set(route.methods);
        if (methods.size !== route.methods.length) {
          throw new Error(`connection: exact Fetch route ${JSON.stringify(route.path)} repeats a method`);
        }
        for (const method of methods) {
          if (method !== 'GET' && method !== 'HEAD' && method !== 'POST') {
            throw new Error(`connection: exact Fetch route ${JSON.stringify(route.path)} declares unsupported method ${JSON.stringify(method)}`);
          }
        }
        if (route.requestBody !== 'buffered' && route.requestBody !== 'streaming') {
          throw new Error(`connection: exact Fetch route ${JSON.stringify(route.path)} declares invalid requestBody`);
        }
        if (typeof route.fetch !== 'function') {
          throw new TypeError('connection.fetch.register route requires a fetch function');
        }
        const handler = async (req, res) => {
          if (!methods.has(req.method)) {
            res.writeHead(404, { 'content-type': 'text/plain' });
            res.end('not found');
            return;
          }
          const headers = new Headers();
          for (const [name, raw] of Object.entries(req.headers ?? {})) {
            for (const value of Array.isArray(raw) ? raw : [raw]) {
              try { headers.append(name, String(value)); } catch { /* the socket already admitted this header */ }
            }
          }
          const chunks = [];
          for await (const chunk of req) chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
          const body = chunks.length === 0 ? undefined : Buffer.concat(chunks);
          const target = (() => {
            try { return new URL(req.url, 'http://127.0.0.1').href; } catch { return 'http://127.0.0.1/'; }
          })();
          const init = { method: req.method, headers };
          if (req.method !== 'GET' && req.method !== 'HEAD' && body !== undefined) init.body = body;
          const request = annotateWebPeer(new Request(target, init), req?.[BRIDGE_WEB_PEER]);
          const response = await route.fetch(request);
          const outHeaders = {};
          response.headers.forEach((value, name) => { outHeaders[name] = value; });
          res.writeHead(response.status, outHeaders);
          const bytes = Buffer.from(await response.arrayBuffer());
          res.end(bytes);
        };
        const dispose = captureWebRoute('exact', route.path, { handler }, false, 'required');
        return async () => {
          dispose();
        };
      },
    },
  };
}

function makeWebServerProjection(scope) {
  const startup = scope?.services?.webStartup ?? {};
  const configuredPort = typeof startup.port === 'number' ? startup.port : 3080;
  const host = typeof startup.host === 'string' && startup.host.length > 0 ? startup.host : '127.0.0.1';
  const protocol = startup.tls && typeof startup.tls === 'object' ? 'https:' : 'http:';
  const listenedPort = configuredPort === 0 ? undefined : configuredPort;
  return {
    __bridgeProjection: 'webServer',
    get port() { return listenedPort; },
    get host() { return host; },
    get protocol() { return protocol; },
    get origin() { return this.getOrigin(); },
    getOrigin() {
      if (listenedPort === undefined) throw new Error('webserver: origin read before the listener bound a port');
      const urlHost = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
      return `${protocol}//${urlHost}:${listenedPort}`;
    },
    register(route) {
      // Mirrors packages/host/webserver/src/index.ts register(): the route
      // shape is validated by the composition contract, duplicate paths throw.
      if (!route || typeof route !== 'object') {
        throw new TypeError('webServer.register expects a route object');
      }
      // Oracle register() performs no kind validation: route.kind === 'exact'
      // selects the exact table and every other value (including undefined)
      // lands in the prefix table. Mirror that instead of throwing.
      const kind = route.kind === 'exact' ? 'exact' : 'prefix';
      if (typeof route.path !== 'string' || route.path.length === 0) {
        throw new TypeError('webserver: route requires an absolute pathname');
      }
      if (typeof route.resource !== 'function' && typeof route.handler !== 'function') {
        throw new TypeError('webserver: route requires a resource or handler');
      }
      for (const [existingId, existing] of webRouteCallbacks) {
        if (existing.__bridgeKind === kind && existing.__bridgePath === route.path) {
          throw new Error(`webserver: duplicate ${kind} route ${JSON.stringify(route.path)}`);
        }
      }
      route.__bridgeKind = kind;
      route.__bridgePath = route.path;
      return captureWebRoute(kind, route.path, route, typeof route.resource === 'function', route.auth);
    },
    registerFallback(fallback) {
      // Oracle: the fallback seat takes a bare handler function or an object
      // declaring `handler` or `resource` plus auth; one owner only.
      if (fallback === undefined || fallback === null) {
        throw new TypeError('webServer.registerFallback expects a handler or fallback object');
      }
      for (const existing of webRouteCallbacks.values()) {
        if (existing.__bridgeKind === 'fallback') {
          throw new Error('webserver: fallback already registered');
        }
      }
      const isBareHandler = typeof fallback === 'function';
      const seat = isBareHandler ? { handler: fallback } : fallback;
      if (typeof seat.resource !== 'function' && typeof seat.handler !== 'function') {
        throw new TypeError('webserver: fallback requires a resource or handler');
      }
      seat.__bridgeKind = 'fallback';
      seat.__bridgePath = '';
      return captureWebRoute('fallback', '', seat, typeof seat.resource === 'function', seat.auth);
    },
    registerUpgrade(route) {
      // Mirrors packages/host/webserver/src/index.ts registerUpgrade(): one
      // exact pathname with a handler owning negotiation; duplicate paths
      // throw because one socket can have only one protocol owner.
      if (!route || typeof route !== 'object') {
        throw new TypeError('webServer.registerUpgrade expects a route object');
      }
      if (typeof route.path !== 'string' || route.path.length === 0) {
        throw new TypeError('webserver: upgrade route requires an absolute pathname');
      }
      if (typeof route.handler !== 'function') {
        throw new TypeError('webserver: upgrade route requires a handler');
      }
      for (const existing of webUpgradeCallbacks.values()) {
        if (existing.__bridgeUpgradePath === route.path) {
          throw new Error(`webserver: duplicate upgrade route ${JSON.stringify(route.path)}`);
        }
      }
      route.__bridgeUpgradePath = route.path;
      return captureWebUpgrade(route.path, route, route.auth);
    },
    tapIndex(transform) {
      // Oracle: registration order is the transform application order and the
      // disposer removes that registration. Valid transforms are synchronous
      // html-to-html functions; invalid values fail loudly at registration in
      // the bridge because they cannot be represented as an invocation callback.
      if (typeof transform !== 'function') {
        throw new TypeError('webServer.tapIndex expects a html-to-html transform function');
      }
      return captureWebIndexTap(transform);
    },
    applyIndexTaps(html) {
      return applyCapturedIndexTaps(String(html));
    },
  };
}

function makeSettingsProjection() {
  let nextPresentationOwner = 1;
  return {
    __bridgeProjection: 'settings',
    // Oracle SettingsForms.configure is synchronous and returns a disposer.
    // The native service owns the actual policy registration; the bridge owner
    // token is the worker-side equivalent of the oracle Fiber object identity.
    configure(presentation, owner) {
      if (!presentation || typeof presentation !== 'object' || Array.isArray(presentation)) {
        throw new TypeError('settings.configure expects a presentation object');
      }
      const ownerId = `worker-${process.pid}-${nextPresentationOwner++}`;
      void hostServiceCall('settings/configure', { presentation, ownerId }).catch((error) => {
        writeErr(`cordis settings.configure failed: ${error?.message ?? error}`);
      });
      return () => {
        void hostServiceCall('settings/disposeConfigure', { ownerId }).catch(() => undefined);
      };
    },
    replace(ns, section, expectedRevision) {
      return hostServiceCall('settings/replace', { ns, section, expectedRevision }).then(() => undefined);
    },
    update(ns, values) {
      return hostServiceCall('settings/update', { ns, values }).then(() => undefined);
    },
    mutate(ns, mutate) {
      throw new Error('settings.mutate cannot cross the isolated worker boundary; use settings.replace with the complete section');
    },
    describe(options) {
      return hostServiceCall('settings/describe', { options });
    },
    get writable() { return true; },
    get documentPath() { return undefined; },
    prepareDocument() {
      return hostServiceCall('settings/prepareDocument', {});
    },
  };
}

function makeTypertGatewayProjection() {
  const openWireStream = function(endpoint, payload, uplink, peer, signal, control, uplinkWindow) {
    return (async function* () {
      throw new Error('typert gateway wire streams are unavailable in the isolated worker carrier');
    })();
  };
  const invoke = (request) => hostServiceCall('typertGateway/invoke', { request });
  const dispatchRpc = (endpoint, payload, signal, peer) =>
    hostServiceCall('typertGateway/dispatchRpc', { endpoint, payload });
  const projection = {
    __bridgeProjection: 'typertGateway',
    invoke,
    dispatchRpc,
    openWireStream,
    wireStream: {
      open: openWireStream,
      failure(error) {
        const source = error instanceof Error ? error : new Error('The Harness Gateway rejected the request.');
        return {
          code: typeof source.code === 'string' ? source.code : 'internal',
          message: source.message,
          details: source.details && typeof source.details === 'object' ? source.details : {},
        };
      },
    },
    createPeer() { return projection; },
    async dispose() {},
  };
  return projection;
}


function makeCredentialsProjection() {
  const optional = (promise) => promise.then((value) => value === null ? undefined : value);
  return {
    __bridgeProjection: 'credentials',
    resolve(ref) {
      return optional(hostServiceCall('credentials/resolve', { ref }));
    },
    describe(ref) {
      return hostServiceCall('credentials/describe', { ref });
    },
    async set(ref, value) {
      await hostServiceCall('credentials/set', { ref, value });
    },
    async unset(ref) {
      await hostServiceCall('credentials/unset', { ref });
    },
    readRecord(key) {
      return optional(hostServiceCall('credentials/readRecord', { key }));
    },
    describeRecord(key) {
      return hostServiceCall('credentials/describeRecord', { key });
    },
    listRecords() {
      return hostServiceCall('credentials/listRecords', {});
    },
    async modifyRecord(key, mutate) {
      if (typeof mutate !== 'function') throw new TypeError('credentials.modifyRecord requires a mutation callback');
      const callbackId = registerServiceCallback((current) => mutate(current ?? undefined));
      try {
        return await hostServiceCall('credentials/modifyRecord', { key, callbackId });
      } finally {
        unregisterServiceCallback(callbackId);
      }
    },
    async deleteRecord(key) {
      await hostServiceCall('credentials/deleteRecord', { key });
    },
  };
}

function makeApprovalProjection() {
  return {
    __bridgeProjection: 'approval',
    async request(req) {
      if (!req || typeof req !== 'object') {
        throw new TypeError('approval.request expects an approval request object');
      }
      const agent = req.agent;
      const agentId = typeof agent?.id === 'string' ? agent.id : undefined;
      if (!agentId) {
        return 'unavailable';
      }
      const requestId = `approval-${nextServiceCallId}`;
      const ask = hostServiceCall('approval/request', {
        requestId,
        agentId,
        toolName: req.toolName,
        callId: typeof req.callId === 'string' ? req.callId : undefined,
        reason: typeof req.reason === 'string' ? req.reason : undefined,
        displayReason: req.displayReason,
      });
      if (!req.signal) return ask;
      return await new Promise((resolve) => {
        let settled = false;
        const finish = (outcome) => {
          if (settled) return;
          settled = true;
          resolve(outcome);
        };
        const abort = () => {
          finish('cancelled');
          hostServiceCall('approval/cancel', { requestId }).catch(() => {});
        };
        if (req.signal.aborted) {
          abort();
          return;
        }
        req.signal.addEventListener('abort', abort, { once: true });
        ask.then(
          (outcome) => finish(typeof outcome === 'string' ? outcome : 'unavailable'),
          () => finish('unavailable'),
        );
      });
    },
  };
}


// ---------------------------------------------------------------------------
// Loader/entry projections used by the oracle config-editor and settings
// services.
//
// The Rust host owns profile composition and activation order. This projection
// is therefore deliberately read-mostly: it materializes the bridge-visible
// entry/fiber objects in the same shapes ConfigEditor and SettingsForms read
// in the oracle, while profile mutation remains with the oracle configEditor
// implementation and its patch-file locking/reconciliation path.
// ---------------------------------------------------------------------------

const FIBER_STATE = Object.freeze({
  PENDING: 0,
  LOADING: 1,
  ACTIVE: 2,
  FAILED: 3,
  DISPOSED: 4,
  UNLOADING: 5,
});
const loaderEntries = new Map();
const activationLoaderEntries = new Map();
let nextLoaderFiberUid = 1;
let bridgeLoaderBaseUrl;

const includeEntryReference = Object.freeze({ id: 'include' });
const bridgeIncludeParent = {
  tree: { ctx: { fiber: { entry: includeEntryReference } } },
  ctx: { fiber: { entry: includeEntryReference } },
  data: [],
};

function registerBridgeLoaderEntry(activationId, id, name, config) {
  const options = {
    id: typeof id === 'string' && id.length > 0 ? id : activationId,
    name,
    config: config === undefined ? {} : config,
  };
  const prior = loaderEntries.get(options.id);
  if (prior) {
    const previousOptions = prior.options;
    prior.options = options;
    prior.name = name;
    const index = bridgeIncludeParent.data.indexOf(previousOptions);
    if (index < 0) bridgeIncludeParent.data.push(options);
    else bridgeIncludeParent.data[index] = options;
    activationLoaderEntries.set(activationId, prior);
    return prior;
  }
  const entry = {
    id: options.id,
    name,
    options,
    parent: bridgeIncludeParent,
    subgroup: undefined,
    subtree: undefined,
    disabled: false,
    fiber: undefined,
    ctx: null,
    _initTask: Promise.resolve(),
  };
  bridgeIncludeParent.data.push(options);
  loaderEntries.set(options.id, entry);
  activationLoaderEntries.set(activationId, entry);
  return entry;
}

function hydrateBridgeLoaderEntries(scope) {
  const rows = scope?.services?.loader?.entries;
  if (!Array.isArray(rows)) return;
  for (const row of rows) {
    if (!row || typeof row !== 'object') continue;
    const id = typeof row.id === 'string' && row.id.length > 0 ? row.id : undefined;
    if (id === undefined || loaderEntries.has(id)) continue;
    const patchId = typeof row.patchId === 'string' && row.patchId.length > 0 ? row.patchId : id;
    const name = typeof row.name === 'string' ? row.name : '';
    const options = {
      id: patchId,
      name,
      disabled: row.disabled === true,
    };
    const entry = {
      id,
      name,
      options,
      parent: bridgeIncludeParent,
      subgroup: undefined,
      subtree: undefined,
      disabled: row.disabled === true,
      fiber: undefined,
      ctx: null,
      _initTask: Promise.resolve(),
    };
    bridgeIncludeParent.data.push(options);
    loaderEntries.set(id, entry);
  }
}

function configureBridgeLoaderBaseUrl(scope, fallbackBaseUrl) {
  const profileDir = scope?.services?.profileContext?.dir;
  const source = typeof profileDir === 'string' && profileDir.length > 0
    ? profileDir
    : bridgeLoaderBaseUrl === undefined ? fallbackBaseUrl : undefined;
  if (typeof source === 'string' && source.length > 0) {
    bridgeLoaderBaseUrl = toBaseHref(source);
    if (workerRootContext) workerRootContext.baseUrl = bridgeLoaderBaseUrl;
  }
  return bridgeLoaderBaseUrl;
}

function attachBridgeFiber(entry, activationId, pluginCtx, proxiedCtx, plugin, configSchema, resolvedConfig) {
  const fiber = {
    uid: nextLoaderFiberUid++,
    state: FIBER_STATE.ACTIVE,
    runtime: {
      name: entry.options.name,
      Config: configSchema,
      callback: plugin,
    },
    config: entry.options.config,
    rawConfig: entry.options.config,
    effectiveConfig: resolvedConfig,
    ctx: proxiedCtx,
    entry,
    inject: Object.create(null),
    resolveConfig(candidate) {
      if (!configSchema || !configSchema['~standard'] || typeof configSchema['~standard'].validate !== 'function') {
        return candidate;
      }
      const validation = configSchema['~standard'].validate(candidate ?? {});
      if (validation && typeof validation.then === 'function') {
        throw new TypeError('Async config validation is not supported');
      }
      if (validation?.issues) {
        const issues = validation.issues.map((issue) => issue?.message ?? String(issue)).join('; ');
        const error = new TypeError(`invalid config: ${issues}`);
        error.issues = validation.issues;
        throw error;
      }
      return validation && 'value' in validation ? validation.value : candidate;
    },
    async await() {},
    async dispose() {},
  };
  entry.fiber = fiber;
  entry.ctx = proxiedCtx;
  pluginCtx.fiber = fiber;
  return fiber;
}

function markBridgeActivationDisposed(activationId) {
  const entry = activationLoaderEntries.get(activationId);
  // Loader entries are oracle-visible composition rows and intentionally
  // survive disposal. This reverse lookup is only activation bookkeeping:
  // retaining it per unique activation id leaks one strong entry reference
  // for every reload/failure in a long-lived worker.
  activationLoaderEntries.delete(activationId);
  if (!entry?.fiber) return;
  entry.fiber.state = FIBER_STATE.DISPOSED;
  entry.fiber.uid = null;
}

// Oracle vendor/loader/src/internal.ts `requireInternal`: `--expose-internals`
// first, then the builtin addon. Both paths are single lookups; nothing is
// retained per call.
function requireNodeInternal(id) {
  const require = createRequire(import.meta.url);
  if (process.execArgv.includes('--expose-internals')) {
    try {
      return require(id);
    } catch {
      // Some internals stay private under --expose-internals; the addon owns them.
    }
  }
  try {
    return require('node-addon-require-builtin').requireBuiltin(id);
  } catch {
    // Without the addon the caller reports the missing interface.
  }
}

let cachedNodeModuleLoader;
// Oracle `ModuleLoader.fromInternal`: shape is classified by which module-job
// API the loader owns, never by the Node version. The result is one cached
// process-lifetime reference to Node's own loader object.
function nodeModuleLoaderFromInternal() {
  if (cachedNodeModuleLoader) return cachedNodeModuleLoader;
  const [major] = process.versions.node.split('.').map(Number);
  if (major < 22) return undefined;
  const raw = requireNodeInternal('internal/modules/esm/loader')?.getOrInitializeCascadedLoader();
  if (!raw) return undefined;
  const version = typeof raw.getOrCreateModuleJob === 'function'
    ? 'v2'
    : typeof raw.getModuleJobForImport === 'function'
      ? 'v1'
      : undefined;
  if (!version) return undefined;
  cachedNodeModuleLoader = Object.assign(raw, { version });
  return cachedNodeModuleLoader;
}

function makeBridgeLoaderProjection() {
  return {
    name: 'loader',
    // Oracle vendor/loader `public internal = ModuleLoader.fromInternal()`:
    // one eager process-lifetime lookup; undefined exactly when internals are
    // unreachable, so consumers take their documented no-internals path.
    internal: nodeModuleLoaderFromInternal(),
    envData: Object.create(null),
    builtins: Object.create(null),
    *entries() {
      yield* loaderEntries.values();
    },
    async await() {
      // The host activates bridge rows serially. When oracle services ask the
      // loader to quiesce from inside the current row, the bridge-visible
      // entry store is already at its commit point; yielding one microtask
      // preserves oracle scheduling without inventing host-owned work here.
      await Promise.resolve();
    },
    resolve(id) {
      return loaderEntries.get(id);
    },
    resolveGroup(id) {
      return id === null || id === undefined ? [] : [];
    },
    locate(fiber) {
      // Mirrors vendor/loader/src/index.ts: walk fiber parents until the
      // owning loader entry and return its qualified string id (or undefined).
      let current = fiber;
      while (current) {
        if (current.entry) return current.entry.id;
        const next = current.parent?.fiber ?? current.parent;
        if (!next || next === current) return undefined;
        current = next;
      }
      return undefined;
    },
    unwrapExports,
    getTasks() {
      return [];
    },
    import(name, getOuterStack) {
      return importLoaderModule(this, name, getOuterStack);
    },
    getLocation(id, entryPath) {
      return Array.isArray(entryPath) ? [id, ...entryPath].join('/') : String(id ?? '');
    },
  };
}

function extendCordisContext(ctx, meta = {}) {
  const shadow = Object.getOwnPropertyDescriptor(ctx, CORDIS_SHADOW_SYMBOL)?.value;
  const self = Object.create(ctx);
  for (const prop of Reflect.ownKeys(meta)) {
    Object.defineProperty(self, prop, Object.getOwnPropertyDescriptor(meta, prop));
  }
  if (!shadow) return self;
  return Object.assign(Object.create(self), { [CORDIS_SHADOW_SYMBOL]: shadow });
}

function isolateCordisContext(ctx, name, label) {
  if (typeof name !== 'string' || name.length === 0) throw new TypeError('isolate expects a service name');
  const shadow = Object.create(contextIsolateTable(ctx));
  shadow[name] = label ?? Symbol(name);
  return extendCordisContext(ctx, { [CORDIS_ISOLATE_SYMBOL]: shadow });
}

function interceptCordisContext(ctx, name, config) {
  if (typeof name !== 'string' || name.length === 0) throw new TypeError('intercept expects a service name');
  const intercept = Object.create(ctx?.[CORDIS_INTERCEPT_SYMBOL] ?? null);
  intercept[name] = config;
  return extendCordisContext(ctx, { [CORDIS_INTERCEPT_SYMBOL]: intercept });
}

let workerRootContext = null;
function getWorkerRootContext() {
  if (workerRootContext) return workerRootContext;
  const root = Object.create(null);
  const rootLogger = createLoggerService({
    fallbackName: () => resolveFiberDisplayName(root.fiber),
    fiberRef: () => root.fiber,
    interceptRef: () => root[CORDIS_INTERCEPT_SYMBOL],
    isActive: () => true,
    registerEffect: () => {},
    capture: (entry) => writeErr(entry.message),
  });
  Object.assign(root, {
    loader: makeBridgeLoaderProjection(),
    logger: rootLogger,
    events: workerEvents,
    registry: undefined,
    baseUrl: '',
    get(name) {
      return lookupScopedService(root, name);
    },
    extend(meta) { return extendCordisContext(this, meta); },
    isolate(name, label) { return isolateCordisContext(this, name, label); },
    intercept(name, config) { return interceptCordisContext(this, name, config); },
    emit(event, ...args) {
      workerEvents.emit(event, ...args);
      notifyHost(event, args);
    },
  });
  root.registry = makeRegistryService(() => root);
  root[CORDIS_ROOT_SYMBOL] = root;
  root[CORDIS_ISOLATE_SYMBOL] = Object.create(null);
  root[CORDIS_INTERCEPT_SYMBOL] = Object.create(null);
  workerRootContext = root;
  return root;
}

function installBridgeProjections(scope, scopeServices) {
  const startupHost = scope?.services?.webStartup?.host;
  if (typeof startupHost === 'string' && startupHost.length > 0) {
    bridgeBindHost = startupHost;
  }
  const names = scope?.serviceNames ?? [];
  if (names.includes('tools') && serviceRegistry.tools === undefined) {
    serviceRegistry.tools = makeToolsProjection();
    serviceOwners.set('tools', 'bridge-projection');
  }
  if (names.includes('systemPrompt') && serviceRegistry.systemPrompt === undefined) {
    serviceRegistry.systemPrompt = makeSystemPromptProjection();
    serviceOwners.set('systemPrompt', 'bridge-projection');
  }
  if (names.includes('commands') && serviceRegistry.commands === undefined) {
    serviceRegistry.commands = makeCommandsProjection();
    serviceOwners.set('commands', 'bridge-projection');
  }
  if (names.includes('sessionProjections') && serviceRegistry.sessionProjections === undefined) {
    serviceRegistry.sessionProjections = makeSessionProjectionsProjection();
    serviceOwners.set('sessionProjections', 'bridge-projection');
  }
  if (names.includes('sessions') && serviceRegistry.sessions === undefined) {
    serviceRegistry.sessions = makeSessionsProjection();
    serviceOwners.set('sessions', 'bridge-projection');
  }
  if (names.includes('sessionPersistence') && serviceRegistry.sessionPersistence === undefined) {
    serviceRegistry.sessionPersistence = makeSessionPersistenceProjection();
    serviceOwners.set('sessionPersistence', 'bridge-projection');
  }
  if (names.includes('workingDirectory') && serviceRegistry.workingDirectory === undefined) {
    serviceRegistry.workingDirectory = makeWorkingDirectoryProjection(scope);
    serviceOwners.set('workingDirectory', 'bridge-projection');
  }
  if ((names.includes('connection') || names.includes('connection.authentication')) && serviceRegistry.connection === undefined) {
    serviceRegistry.connection = makeConnectionProjection();
    serviceOwners.set('connection', 'bridge-projection');
  }
  if (names.includes('connection.authentication') && serviceRegistry['connection.authentication'] === undefined) {
    serviceRegistry['connection.authentication'] = serviceRegistry.connection.authentication;
    serviceOwners.set('connection.authentication', 'bridge-projection');
  }
  if (names.includes('credentials') && serviceRegistry.credentials === undefined) {
    serviceRegistry.credentials = makeCredentialsProjection();
    serviceOwners.set('credentials', 'bridge-projection');
  }
  if (names.includes('webServer') && serviceRegistry.webServer === undefined) {
    serviceRegistry.webServer = makeWebServerProjection(scope);
    serviceOwners.set('webServer', 'bridge-projection');
  }
  if (names.includes('subprocess') && serviceRegistry.subprocess === undefined) {
    // Oracle spawn is synchronous because provider and caller share a process.
    // Across the worker boundary the child handle is optimistic: execution is
    // started asynchronously and spawn failure rejects `done`, while callers
    // retain the oracle-shaped handle they can pass to kill/wait logic.
    serviceRegistry.subprocess = {
      spawn(spec) {
        let killed = false;
        let processId;
        const wireSpec = { ...(spec ?? {}) };
        const signal = wireSpec.signal;
        delete wireSpec.signal;
        const requestKill = () => {
          killed = true;
          if (processId) void hostServiceCall('subprocess/kill', { processId }).catch(() => undefined);
        };
        const abort = () => requestKill();
        if (signal && typeof signal.addEventListener === 'function') {
          if (signal.aborted) queueMicrotask(abort);
          else signal.addEventListener('abort', abort, { once: true });
        }
        const started = hostServiceCall('subprocess/spawn', { spec: wireSpec }).then((handle) => {
          processId = handle?.processId;
          if (killed && processId) void hostServiceCall('subprocess/kill', { processId }).catch(() => undefined);
          return processId;
        });
        const done = started.then((id) => hostServiceCall('subprocess/wait', { processId: id }));
        const releaseSignal = () => {
          if (signal && typeof signal.removeEventListener === 'function') signal.removeEventListener('abort', abort);
        };
        done.then(releaseSignal, releaseSignal);
        return { done, kill: requestKill };
      },
    };
    serviceOwners.set('subprocess', 'bridge-projection');
  }
  if (names.includes('settings') && serviceRegistry.settings === undefined) {
    serviceRegistry.settings = makeSettingsProjection();
    serviceOwners.set('settings', 'bridge-projection');
  }
  if (names.includes('typertGateway') && serviceRegistry.typertGateway === undefined) {
    serviceRegistry.typertGateway = makeTypertGatewayProjection();
    serviceOwners.set('typertGateway', 'bridge-projection');
  }
  if (names.includes('connection') && serviceRegistry.connection === undefined) {
    serviceRegistry.connection = makeConnectionProjection();
    serviceOwners.set('connection', 'bridge-projection');
  }
  if (names.includes('llm') && serviceRegistry.llm === undefined) {
    serviceRegistry.llm = makeLlmProjection();
    serviceOwners.set('llm', 'bridge-projection');
  }
  if (names.includes('approval') && serviceRegistry.approval === undefined) {
    serviceRegistry.approval = makeApprovalProjection();
    serviceOwners.set('approval', 'bridge-projection');
  }
  if (names.includes('credentials') && serviceRegistry.credentials === undefined) {
    serviceRegistry.credentials = makeCredentialsProjection();
    serviceOwners.set('credentials', 'bridge-projection');
  }
  if (names.includes('loader') && serviceRegistry.loader === undefined) {
    serviceRegistry.loader = getWorkerRootContext().loader;
    serviceOwners.set('loader', 'bridge-projection');
  }
  if (names.includes('agents') && serviceRegistry.agents === undefined) {
    serviceRegistry.agents = makeAgentsProjection();
    serviceOwners.set('agents', 'bridge-projection');
  }
  if (names.includes('subagents') && serviceRegistry.subagents === undefined) {
    serviceRegistry.subagents = makeSubagentsProjection();
    serviceOwners.set('subagents', 'bridge-projection');
  }
  // Scope visibility is EITHER the serviceNames list or a sanitized services
  // copy: merged child-scope snapshots can carry the copy without extending
  // the names list, and either one means the host composition already places
  // the service inside this row scope. The copy itself is methodless transport
  // data, so the oracle service value can only ever be the live projection;
  // keying installation off both spellings keeps `ctx.get('sessions')` from
  // ever observing the transport copy in place of the service.
  const scopeHasServiceCopy = (name) => Object.prototype.hasOwnProperty.call(scope?.services ?? {}, name);
  if ((names.includes('sessionPersistence') || scopeHasServiceCopy('sessionPersistence')) && serviceRegistry.sessionPersistence === undefined) {
    serviceRegistry.sessionPersistence = makeSessionPersistenceProjection();
    serviceOwners.set('sessionPersistence', 'bridge-projection');
  }
  if ((names.includes('sessions') || scopeHasServiceCopy('sessions')) && serviceRegistry.sessions === undefined) {
    serviceRegistry.sessions = makeSessionsProjection();
    serviceOwners.set('sessions', 'bridge-projection');
    if (!sessionMirrorHydrationRequested) {
      sessionMirrorHydrationRequested = true;
      void hostServiceCall('sessions/snapshot', {}).then((roster) => {
        applySessionSnapshot(roster);
      }).catch(() => undefined);
    }
  }
  // Hydrate the agent/subagent mirror once per worker. Mutations arrive as
  // host pushes afterwards; this pull covers everything admitted before the
  // worker spawned.
  if ((serviceRegistry.agents !== undefined || serviceRegistry.subagents !== undefined) && !mirrorHydrationRequested) {
    mirrorHydrationRequested = true;
    void hostServiceCall('mirror/snapshot', {}).then((snapshot) => {
      if (snapshot && typeof snapshot === 'object') {
        applyAgentSnapshot(snapshot.agents);
        applySubagentSnapshot(snapshot.subagents);
      }
    }).catch(() => undefined);
  }
}

let mirrorHydrationRequested = false;
let sessionMirrorHydrationRequested = false;

function makeContextView(scope, effectiveEnv) {
  const { dshHomePath, dshPath } = makePathHelpers(scope, effectiveEnv);
  const services = Object.assign(Object.create(null), scope?.services ?? {});
  const serviceNames = new Set(scope?.serviceNames ?? []);
  const ctxObj = Object.create(null);
  ctxObj.dshHomePath = dshHomePath;
  ctxObj.dshPath = dshPath;
  ctxObj.baseUrl = bridgeLoaderBaseUrl;
  const lookup = (name) => {
    // Every projected service is method-based in the oracle; a sanitized
    // scope copy is methodless transport data (loader entry hydration, child
    // scope snapshots) and can never be the oracle service value. Live worker
    // provisions and bridge projections therefore always win over it; the
    // scope copy remains the fallback for data-only services, which have no
    // bridge projection. Deliberate shadows still win through own properties
    // on injected child contexts, never through this lookup.
    if (serviceRegistry[name] !== undefined) return serviceRegistry[name];
    if (Object.prototype.hasOwnProperty.call(services, name)) return services[name];
    if (serviceNames.has(name)) return {};
    return undefined;
  };
  ctxObj.get = (name) => lookup(name);
  // Oracle service reads are proxy-resolved context properties, never own
  // data/accessor properties on the context target. Keeping them own here
  // would both shadow live worker provisions and break scoped service-boundary
  // code that legitimately inspects and temporarily shadows a service on its
  // injected child context (the oracle permits exactly that ownership rule).
  ctxObj.ctx = ctxObj;
  return { ctxObj, dshHomePath, dshPath, services, serviceNames, lookup };
}

const rawEval = new Function('__scope', '__expr', 'with (__scope) { return eval(__expr); }');

function handleEval(params) {
  const { expr, scope } = params;
  const effectiveEnv = Object.assign({}, process.env, scope?.env ?? {});
  const scopedProcess = makeScopedProcess(scope, effectiveEnv);
  installBridgeProjections(scope);
  hydrateBridgeLoaderEntries(scope);
  configureBridgeLoaderBaseUrl(scope);
  const { ctxObj } = makeContextView(scope, effectiveEnv);
  const evalCtx = new Proxy(ctxObj, {
    get(target, prop) {
      if (typeof prop === 'string' && !(prop in target)) {
        const resolved = target.get(prop);
        if (resolved !== undefined) return resolved;
      }
      return target[prop];
    },
    has(target, prop) {
      if (prop in target) return true;
      return typeof prop === 'string' && target.get(prop) !== undefined;
    },
  });
  const evalScope = new Proxy(ctxObj, {
    has(target, prop) {
      if (prop === 'process' || prop === 'ctx') return true;
      if (prop in target) return true;
      return ctxObj.get(prop) !== undefined;
    },
    get(target, prop) {
      if (prop === 'process') return scopedProcess;
      if (prop === 'ctx') return evalCtx;
      if (prop in target) return target[prop];
      return ctxObj.get(prop);
    },
  });
  const value = rawEval(evalScope, expr);
  if (value === undefined) {
    return { value: null, isUndefined: true };
  }
  return { value: sanitizeJson(value), isUndefined: false };
}

// Upper bound on object/array expansions inside one sanitizeJson call. Cycle
// detection alone cannot contain acyclic object meshes: service instances are
// densely cross-referenced graphs, and expanding every shared reference per
// path multiplies nodes combinatorially. In the oracle services never cross a
// process boundary, so no faithful serialization exists for those graphs;
// values this large cannot be plain data and their remaining subtrees
// collapse to null, the same lossy semantic the depth cap already applies.
const SANITIZE_NODE_BUDGET = 16384;

function isPlainDataObject(input) {
  const proto = Object.getPrototypeOf(input);
  return proto === Object.prototype || proto === null;
}

function sanitizeJson(value) {
  // Values crossing the bridge are plain-data projections. Service instances
  // are class objects whose enumerable state is the runtime object graph
  // itself (instance -> ctx -> every other service -> their ctx): expanding
  // them per reference path multiplied activation frames quadratically across
  // the composition — observed as multi-MiB frames by the third dozen
  // activations growing into a multi-GiB boot-time memory explosion in both
  // the worker and the host. In the oracle those graphs are live object
  // references inside one process, which the worker already reproduces
  // through its own service registry; nothing a JSON copy of a class instance
  // could mean crosses the boundary faithfully, so non-plain objects collapse
  // to null while their service presence is still reported.
  const seen = new WeakSet();
  let budget = SANITIZE_NODE_BUDGET;
  const sanitize = (input, depth) => {
    if (input === undefined) return null;
    if (input === null || typeof input === 'boolean' || typeof input === 'number' || typeof input === 'string') {
      return input;
    }
    if (typeof input === 'function') return null;
    if (depth > 32) return null;
    if (typeof input === 'object') {
      if (budget <= 0) return null;
      budget -= 1;
      if (seen.has(input)) return null;
      seen.add(input);
      try {
        if (Array.isArray(input)) {
          return input.map((item) => sanitize(item, depth + 1));
        }
        if (!isPlainDataObject(input)) return null;
        const out = {};
        for (const [k, v] of Object.entries(input)) {
          if (typeof v === 'function') continue;
          if (v !== undefined) out[k] = sanitize(v, depth + 1);
        }
        return out;
      } finally {
        seen.delete(input);
      }
    }
    return String(input);
  };
  return sanitize(value, 0);
}

function toBaseHref(baseUrl) {
  if (!baseUrl) return pathToFileURL(path.join(process.cwd(), '__cordis__.yml')).href;
  if (baseUrl.startsWith('file://')) return baseUrl;
  const resolved = path.resolve(baseUrl);
  const href = pathToFileURL(resolved).href;
  return href.endsWith('/') ? href : `${href}/`;
}

function resolveSpecifier(specifier, baseUrl) {
  if (specifier.startsWith('file://') || isBuiltin(specifier)) return specifier;
  const baseHref = toBaseHref(baseUrl);
  if (specifier.startsWith('./') || specifier.startsWith('../')) {
    return new URL(specifier, baseHref).href;
  }
  if (path.isAbsolute(specifier) || /^[A-Za-z]:[\\/]/.test(specifier)) {
    return pathToFileURL(specifier).href;
  }
  try {
    const req = createRequire(baseHref);
    return pathToFileURL(req.resolve(specifier)).href;
  } catch {
    return specifier;
  }
}

function isDirectModuleNotFound(error, resolvedTarget) {
  if (error?.code !== 'ERR_MODULE_NOT_FOUND' || typeof error.message !== 'string') return false;
  const [first] = error.message.split('\n');
  const match = first.match(/^Cannot find (?:module|package) '(.*)' imported from (.*)$/);
  if (!match) return true;
  const target = match[1];
  const resolvedPath = resolvedTarget.startsWith('file://') ? fileURLToPath(resolvedTarget) : resolvedTarget;
  return target === resolvedTarget || target === resolvedPath || resolvedPath.endsWith(target);
}

function unwrapExports(exports) {
  if (exports === null || exports === undefined) return exports;
  let mod = exports.default ?? exports;
  if (mod && mod.__esModule) mod = mod.default ?? mod;
  return mod;
}

function extractInject(raw) {
  if (!raw) return [];
  if (Array.isArray(raw)) return raw.filter((v) => typeof v === 'string');
  if (typeof raw === 'object') return Object.keys(raw);
  return [];
}

function buildLoaderOuterStack(offset = 0) {
  const outerError = new Error();
  return () => outerError.stack.split('\n').slice(3 + offset);
}

function spliceLoaderErrorStack(info, reason, getOuterStack) {
  const innerLines = info.error.stack.split('\n');
  if (typeof reason?.stack !== 'string') {
    const outerError = new Error(reason);
    const lines = outerError.stack.split('\n');
    lines.splice(1, Infinity, ...getOuterStack());
    outerError.stack = lines.join('\n');
    throw outerError;
  }
  const lines = reason.stack.split('\n');
  let index = lines.indexOf(innerLines[2]);
  if (index === -1) throw reason;
  index -= info.offset;
  while (index > 0) {
    if (!lines[index - 1].endsWith(' (<anonymous>)')) break;
    index -= 1;
  }
  lines.splice(index, Infinity, ...getOuterStack());
  reason.stack = lines.join('\n');
  throw reason;
}

function composeLoaderError(task, getOuterStack = buildLoaderOuterStack()) {
  const info = { offset: 4, error: new Error() };
  return task.catch((reason) => spliceLoaderErrorStack(info, reason, getOuterStack));
}

class BridgeModuleNotFoundError extends Error {
  constructor(specifier, message) {
    super(message);
    this.name = 'ModuleNotFoundError';
    this.code = 'ERR_MODULE_NOT_FOUND';
    this.specifier = specifier;
  }
}

function parseLoaderModuleNotFound(error) {
  if (error?.code !== 'ERR_MODULE_NOT_FOUND' || typeof error.message !== 'string') return undefined;
  const [first, ...hints] = error.message.split('\n');
  const match = first.match(/^(Cannot find (?:module|package) '.*') imported from (.*)$/);
  if (!match) return undefined;
  return { description: match[1], parent: match[2], hints };
}

function importLoaderModule(loader, name, getOuterStack) {
  if (name.startsWith('cordis:')) {
    return loader.builtins[name.slice(7)];
  }
  if (process.platform === 'win32' && /^[A-Za-z]:[\\/]/.test(name)) {
    name = pathToFileURL(name).href;
  }
  const task = (async () => {
    const target = name.startsWith('.')
      ? new URL(name, bridgeLoaderBaseUrl).href
      : resolveSpecifier(name, bridgeLoaderBaseUrl);
    return await import(target);
  })();
  return composeLoaderError(task, getOuterStack).catch((error) => {
    const notFound = parseLoaderModuleNotFound(error);
    if (!notFound) throw error;
    const target = resolveSpecifier(name, bridgeLoaderBaseUrl);
    const direct = isDirectModuleNotFound(error, target);
    if (!direct) throw error;
    const result = new BridgeModuleNotFoundError(name, [notFound.description, ...notFound.hints].join('\n'));
    const frames = getOuterStack?.() ?? [];
    if (frames.length) result.stack = [`${result.name}: ${result.message}`, ...frames].join('\n');
    throw result;
  });
}

async function importPluginModule(specifier, baseUrl) {
  const target = resolveSpecifier(specifier, baseUrl);
  try {
    const ns = await import(target);
    return ns;
  } catch (error) {
    const kind = isDirectModuleNotFound(error, target) ? 'module_not_found' : 'import';
    const err = new Error(error?.message ?? String(error));
    err.__bridgeKind = kind;
    err.__bridgeSpecifier = specifier;
    err.stack = error?.stack;
    throw err;
  }
}

async function handleInspect(params) {
  const { specifier, baseUrl } = params;
  const ns = await importPluginModule(specifier, baseUrl);
  const plugin = unwrapExports(ns);
  const resolvedName = (typeof plugin?.name === 'string' && plugin.name)
    || (typeof ns?.name === 'string' && ns.name)
    || specifier;
  const declaredInject = extractInject(plugin?.inject ?? ns?.inject);
  return {
    resolvedName,
    declaredInject,
    hasDefaultExport: Boolean(ns && Object.prototype.hasOwnProperty.call(ns, 'default')),
  };
}

const activations = new Map();

async function runDisposers(activation) {
  const errors = [];
  let disposedEffects = 0;
  // Child plugin fibers are part of the owner's fiber list. Dispose them
  // before the owner's registrations, preserving cordis reverse-order cleanup.
  const children = Array.isArray(activation.children) ? activation.children.splice(0).reverse() : [];
  for (const disposeChild of children) {
    try {
      await disposeChild();
      disposedEffects += 1;
    } catch (error) {
      errors.push(error?.message ?? String(error));
    }
  }
  const disposers = activation.disposers.splice(0).reverse();
  for (const disposer of disposers) {
    try {
      await disposer();
      disposedEffects += 1;
    } catch (error) {
      errors.push(error?.message ?? String(error));
    }
  }
  return { disposedEffects, errors, logs: activation.logs.splice(0) };
}

function isClassConstructor(fn) {
  if (typeof fn !== 'function') return false;
  const src = Function.prototype.toString.call(fn);
  return /^class\s/.test(src);
}

async function handleActivate(params) {
  const { activationId, specifier, baseUrl, config, scope } = params;
  const ns = await importPluginModule(specifier, baseUrl);
  const plugin = unwrapExports(ns);
  const resolvedName = (typeof plugin?.name === 'string' && plugin.name)
    || (typeof ns?.name === 'string' && ns.name)
    || specifier;
  const declaredInject = extractInject(plugin?.inject ?? ns?.inject);

  const effectiveEnv = Object.assign({}, process.env, scope?.env ?? {});
  installBridgeProjections(scope);
  hydrateBridgeLoaderEntries(scope);
  configureBridgeLoaderBaseUrl(scope, baseUrl);
  const { ctxObj, services, serviceNames, lookup } = makeContextView(scope, effectiveEnv);
  const providedServices = Object.create(null);
  const activation = {
    disposers: [],
    logs: [],
    active: true,
    toolCaptures: [],
    commandCaptures: [],
    promptSectionCaptures: [],
    webRouteCaptures: [],
    committed: false,
    webIndexTapCaptures: [],
    llmAdapterCaptures: [],
    llmDirectoryCaptures: [],
    webUpgradeCaptures: [],
  };
  const pendingEffects = [];

  const registerDisposer = (fn) => {
    if (typeof fn !== 'function') return () => false;
    if (!activation.active) {
      Promise.resolve().then(() => fn()).catch(() => {});
      return () => false;
    }
    activation.disposers.push(fn);
    let registered = true;
    return () => {
      if (!registered) return false;
      registered = false;
      const index = activation.disposers.indexOf(fn);
      if (index < 0) return false;
      activation.disposers.splice(index, 1);
      return true;
    };
  };

  const collectEffectResult = async (result, collect = registerDisposer) => {
    const resolved = await result;
    if (typeof resolved === 'function') {
      collect(resolved);
    } else if (resolved && typeof resolved[Symbol.iterator] === 'function') {
      for (const item of resolved) {
        if (typeof item === 'function') collect(item);
      }
    } else if (resolved && typeof resolved[Symbol.asyncIterator] === 'function') {
      for await (const item of resolved) {
        if (typeof item === 'function') collect(item);
      }
    }
  };

  // Oracle logger service is itself callable; severity methods live directly
  // on the callable and delegate to a fresh fiber-named logger. Exporter sinks
  // receive the structured Message object before the bridge renders its bounded
  // activation diagnostic copy.
  const loggerService = createLoggerService({
    fallbackName: () => resolveFiberDisplayName(pluginCtx.fiber, resolvedName),
    fiberRef: () => pluginCtx.fiber,
    interceptRef: () => pluginCtx[CORDIS_INTERCEPT_SYMBOL],
    isActive: () => activation.active,
    registerEffect: registerDisposer,
    capture: (entry) => pushBounded(activation.logs, entry, LOGGER_BUFFER_LIMIT),
  });

  // Late-bound to the service-resolving proxy once constructed: oracle
  // inject callbacks receive the same context object apply received, so
  // `host.webServer` style property access resolves live worker services.
  let serviceHostCtx = null;
  const pluginCtx = Object.assign(ctxObj, {
    provide(key, value, check) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      if (typeof key !== 'string' || key.length === 0) throw new TypeError('provide expects a service name');
      if (contextProps[key] && contextProps[key].type !== 'service') {
        throw new Error(`property "${key}" is already declared as ${contextProps[key].type}`);
      }
      contextProps[key] = { type: 'service' };
      const receiver = this && this !== pluginCtx ? this : (serviceHostCtx ?? pluginCtx);
      const unpublishScope = publishScopedService(receiver, key, value, activationId);
      if (!unpublishScope.scoped) providedServices[key] = sanitizeJson(value);
      // Availability predicates are part of the oracle service record. The
      // bridge has no passive dependent loader to poll them, but retaining the
      // predicate keeps the surface inspectable and preserves the argument contract.
      if (check !== undefined && typeof check !== 'function') {
        throw new TypeError('provide check expects a function');
      }
      const removeRegistration = registerDisposer(unpublishScope);
      let unpublished = false;
      const unpublish = () => {
        if (unpublished) return false;
        unpublished = true;
        if (!unpublishScope.scoped) delete providedServices[key];
        removeRegistration();
        return unpublishScope();
      };
      firePendingInjects();
      workerEvents.emit(receiver, 'internal/service', key, value);
      return unpublish;
    },
    get(name) {
      const scoped = lookupScopedService(this, name);
      if (scoped !== undefined || hasIsolationBoundary(this, name)) return scoped;
      return lookup(name);
    },
    set(name, value) {
      return writeServiceValue(this, name, value, activationId);
    },
    accessor(name, options) {
      return pluginCtx.reflect.accessor(name, options);
    },
    mixin(source, mixins) {
      return pluginCtx.reflect.mixin(source, mixins);
    },
    extend(meta) {
      return extendCordisContext(this, meta);
    },
    isolate(name, label) {
      return isolateCordisContext(this, name, label);
    },
    intercept(name, config) {
      return interceptCordisContext(this, name, config);
    },
    effect(callback, label = 'anonymous') {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      const produced = [];
      let disposed = false;
      let disposalTask;
      const collect = (fn) => {
        if (typeof fn !== 'function') return;
        if (disposed) {
          Promise.resolve().then(() => fn()).catch(() => {});
          return;
        }
        const remove = registerDisposer(fn);
        produced.push({ fn, remove });
      };
      const result = callback();
      if (result && (typeof result.then === 'function' || typeof result[Symbol.asyncIterator] === 'function')) {
        pendingEffects.push(collectEffectResult(result, collect));
      } else if (typeof result === 'function') {
        collect(result);
      } else if (result && typeof result[Symbol.iterator] === 'function') {
        for (const item of result) collect(item);
      } else if (result !== undefined && result !== null) {
        throw new TypeError('Invalid effect');
      }
      const dispose = () => {
        if (disposed) return disposalTask;
        disposed = true;
        disposalTask = (async () => {
          for (const item of produced.splice(0).reverse()) {
            item.remove();
            await item.fn();
          }
        })();
        return disposalTask;
      };
      dispose[CORDIS_EFFECT_SYMBOL] = { label, children: [] };
      return dispose;
    },
    inject(deps, callback) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      const list = Array.isArray(deps) ? deps : Object.keys(deps ?? {});
      const hostCtx = serviceHostCtx ?? pluginCtx;
      const pending = { deps: list, callback, activationId, activation, ctx: hostCtx, scopeServices: services, serviceNames };
      if (list.every((dep) => servicePresent(dep, services, serviceNames, hostCtx))) {
        scheduleInjectCallback(pending);
      } else {
        pendingInjects.push(pending);
        // Oracle injection is a child fiber owned by this activation. If the
        // owner is disposed before its dependencies appear, the waiting fiber
        // must leave the global wait set instead of retaining the activation,
        // callback closure, and context for the worker lifetime.
        registerDisposer(() => forgetPendingInject(pending));
      }
      return () => {};
    },
    plugin(nestedPlugin, config) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      const callback = typeof nestedPlugin === 'function'
        ? nestedPlugin
        : nestedPlugin && typeof nestedPlugin.apply === 'function'
          ? nestedPlugin.apply
          : undefined;
      if (!callback) {
        throw new Error(`invalid plugin, expect function or object with an "apply" method, received ${typeof nestedPlugin}`);
      }
      const schema = nestedPlugin?.Config;
      const validateConfig = async (candidate) => {
        if (!schema) return candidate;
        if (typeof schema.parse === 'function') return schema.parse(candidate ?? {});
        const validate = schema['~standard']?.validate;
        if (typeof validate !== 'function') return candidate;
        const validation = await validate(candidate ?? {});
        if (validation?.issues) {
          const issues = validation.issues.map((issue) => issue?.message ?? String(issue)).join('; ');
          const error = new TypeError(`invalid config: ${issues}`);
          error.issues = validation.issues;
          throw error;
        }
        return validation && 'value' in validation ? validation.value : candidate;
      };

      const childActivation = {
        active: true,
        disposers: [],
        logs: activation.logs,
        toolCaptures: activation.toolCaptures,
        commandCaptures: activation.commandCaptures,
        promptSectionCaptures: activation.promptSectionCaptures,
        webRouteCaptures: activation.webRouteCaptures,
        webIndexTapCaptures: activation.webIndexTapCaptures,
        webUpgradeCaptures: activation.webUpgradeCaptures,
        llmAdapterCaptures: activation.llmAdapterCaptures,
        llmDirectoryCaptures: activation.llmDirectoryCaptures,
      };
      // A nested fiber belongs to the owner's activation frame: while the
      // owner is uncommitted the child's captures travel inside the same
      // frame, and once the owner commits the child's registrations commit
      // live exactly like the owner's own post-commit registrations. The
      // commit flag therefore delegates to the owner; without it every nested
      // capture takes the frame path forever (silently dropped once the frame
      // has been reported) and every nested disposal skips the native
      // topology disposal, orphaning the mirrored route so later invocations
      // fail with "unknown web route callback".
      Object.defineProperty(childActivation, 'committed', {
        get: () => activation.committed,
      });
      const childPendingEffects = [];
      const childLogger = createLoggerService({
        fallbackName: () => resolveFiberDisplayName(childFiber, nestedPlugin?.name ?? resolvedName),
        fiberRef: () => childFiber,
        interceptRef: () => childBase[CORDIS_INTERCEPT_SYMBOL],
        isActive: () => childActivation.active,
        registerEffect: (fn) => childDisposerRegister(fn),
        capture: (entry) => pushBounded(activation.logs, entry, LOGGER_BUFFER_LIMIT),
      });
      const childDisposerRegister = (fn) => {
        if (typeof fn !== 'function') return () => false;
        if (!childActivation.active) {
          Promise.resolve().then(() => fn()).catch(() => {});
          return () => false;
        }
        childActivation.disposers.push(fn);
        let registered = true;
        return () => {
          if (!registered) return false;
          registered = false;
          const index = childActivation.disposers.indexOf(fn);
          if (index < 0) return false;
          childActivation.disposers.splice(index, 1);
          return true;
        };
      };
      const collectChildEffect = async (result, collect = childDisposerRegister) => {
        const resolved = await result;
        if (typeof resolved === 'function') collect(resolved);
        else if (resolved && typeof resolved[Symbol.iterator] === 'function') {
          for (const item of resolved) if (typeof item === 'function') collect(item);
        } else if (resolved && typeof resolved[Symbol.asyncIterator] === 'function') {
          for await (const item of resolved) if (typeof item === 'function') collect(item);
        }
      };
      const childBase = Object.create(proxiedCtx);
      childBase.logger = childLogger;
      childBase.provide = (key, value, check) => {
        if (!childActivation.active) throw new Error('INACTIVE_EFFECT');
        if (typeof key !== 'string' || key.length === 0) throw new TypeError('provide expects a service name');
        if (check !== undefined && typeof check !== 'function') throw new TypeError('provide check expects a function');
        if (contextProps[key] && contextProps[key].type !== 'service') {
          throw new Error(`property "${key}" is already declared as ${contextProps[key].type}`);
        }
        contextProps[key] = { type: 'service' };
        const unpublishScope = publishScopedService(childProxy, key, value, activationId);
        if (!unpublishScope.scoped) providedServices[key] = sanitizeJson(value);
        let unpublished = false;
        const unpublish = () => {
          if (unpublished) return false;
          unpublished = true;
          if (!unpublishScope.scoped) delete providedServices[key];
          return unpublishScope();
        };
        childDisposerRegister(unpublish);
        firePendingInjects();
        workerEvents.emit(childProxy, 'internal/service', key, value);
        return unpublish;
      };
      childBase.effect = (effectCallback, label = 'anonymous') => {
        if (!childActivation.active) throw new Error('INACTIVE_EFFECT');
        const produced = [];
        let disposed = false;
        let disposalTask;
        const collect = (fn) => {
          if (typeof fn !== 'function') return;
          if (disposed) {
            Promise.resolve().then(() => fn()).catch(() => {});
            return;
          }
          const remove = childDisposerRegister(fn);
          produced.push({ fn, remove });
        };
        const result = effectCallback();
        if (result && (typeof result.then === 'function' || typeof result[Symbol.asyncIterator] === 'function')) {
          childPendingEffects.push(collectChildEffect(result, collect));
        } else if (typeof result === 'function') {
          collect(result);
        } else if (result && typeof result[Symbol.iterator] === 'function') {
          for (const item of result) collect(item);
        } else if (result !== undefined && result !== null) {
          throw new TypeError('Invalid effect');
        }
        const dispose = () => {
          if (disposed) return disposalTask;
          disposed = true;
          disposalTask = (async () => {
            for (const item of produced.splice(0).reverse()) {
              item.remove();
              await item.fn();
            }
          })();
          return disposalTask;
        };
        dispose[CORDIS_EFFECT_SYMBOL] = { label, children: [] };
        return dispose;
      };
      childBase.on = (event, listener, options) => {
        if (!childActivation.active) throw new Error('INACTIVE_EFFECT');
        if (event === 'dispose' && typeof listener === 'function') {
          childDisposerRegister(listener);
          return () => false;
        }
        const normalized = normalizeListenerOptions(options);
        const replacement = workerEvents.bail(childProxy, 'internal/listener', event, listener, normalized);
        if (replacement) return replacement;
        const unsubscribe = registerEventListener(event, pluginCtx.reflect.bind(listener), normalized, childProxy);
        childDisposerRegister(unsubscribe);
        return unsubscribe;
      };
      childBase.once = (event, listener, options) => {
        let dispose = () => false;
        dispose = childBase.on(event, function (...args) {
          dispose();
          return listener.apply(this, args);
        }, options);
        return dispose;
      };
      childBase.inject = (deps, injectCallback) => {
        if (!childActivation.active) throw new Error('INACTIVE_EFFECT');
        const list = Array.isArray(deps) ? deps : Object.keys(deps ?? {});
        const pending = { deps: list, callback: injectCallback, activationId, activation: childActivation, ctx: childProxy, scopeServices: services, serviceNames };
        if (list.every((dep) => servicePresent(dep, services, serviceNames, childProxy))) {
          scheduleInjectCallback(pending);
        } else {
          pendingInjects.push(pending);
          childDisposerRegister(() => forgetPendingInject(pending));
        }
        return () => {};
      };
      const childFiber = {
        uid: nextLoaderFiberUid++,
        state: FIBER_STATE.PENDING,
        runtime: {
          name: nestedPlugin?.name === 'apply' ? undefined : nestedPlugin?.name,
          Config: schema,
          callback: nestedPlugin,
        },
        config,
        rawConfig: config,
        parent: { fiber: pluginCtx.fiber },
        entry: pluginCtx.fiber?.entry,
        inject: Object.create(null),
        async await() { return childReady; },
        async dispose() { await disposeChild(); },
      };
      childBase.fiber = childFiber;
      const unregisterChildRuntime = registerRuntimeFiber(nestedPlugin, childFiber);
      const childProxy = new Proxy(childBase, {
        get(target, prop, receiver) {
          if (typeof prop === 'string' && Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
          if (typeof prop === 'string') {
            const def = contextProps[prop];
            if (def?.type === 'accessor') {
              return def.get.call(receiver, receiver, new Error(`cannot get property "${prop}" without inject`));
            }
            const scoped = lookupScopedService(receiver, prop);
            if (scoped !== undefined || hasIsolationBoundary(receiver, prop)) return scoped;
            if (serviceRegistry[prop] !== undefined) return serviceRegistry[prop];
          }
          return Reflect.get(target, prop, receiver);
        },
        set(target, prop, value, receiver) {
          if (typeof prop === 'string') {
            const def = contextProps[prop];
            if (def?.type === 'accessor') {
              if (!def.set) return false;
              return def.set.call(receiver, value, receiver, new Error(`cannot set property "${prop}" without provide`));
            }
            if (def?.type === 'service') return writeServiceValue(receiver, prop, value, activationId);
          }
          return Reflect.set(target, prop, value, receiver);
        },
        has(target, prop) {
          if (prop in target) return true;
          if (typeof prop === 'string' && contextProps[prop]) return true;
          return typeof prop === 'string' && lookupScopedService(target, prop) !== undefined;
        },
      });
      childBase.plugin = (pluginValue, pluginConfig) => pluginCtx.plugin(pluginValue, pluginConfig);
      let childDisposed = false;
      var disposeChild = async () => {
        if (childDisposed) return;
        childDisposed = true;
        childActivation.active = false;
        childFiber.state = FIBER_STATE.DISPOSED;
        unregisterChildRuntime?.();
        await runDisposers(childActivation);
        const index = activation.children.indexOf(disposeChild);
        if (index >= 0) activation.children.splice(index, 1);
      };
      if (!Array.isArray(activation.children)) activation.children = [];
      activation.children.push(disposeChild);

      const childReady = (async () => activationContext.run(childActivation, async () => {
        try {
          childFiber.state = FIBER_STATE.LOADING;
          const resolvedConfig = await validateConfig(config);
          childFiber.effectiveConfig = resolvedConfig;
          const applyResult = callback.length >= 2
            ? callback(childProxy, resolvedConfig)
            : callback(childProxy);
          if (applyResult && typeof applyResult.then === 'function') await applyResult;
          if (typeof applyResult === 'function') childDisposerRegister(applyResult);
          if (childPendingEffects.length > 0) await Promise.all(childPendingEffects);
          childFiber.state = FIBER_STATE.ACTIVE;
          return childFiber;
        } catch (error) {
          childFiber.state = FIBER_STATE.FAILED;
          await disposeChild();
          throw error;
        }
      }))();
      // cordis reports abandoned fiber failures through the runtime instead of
      // crashing the process. Keep the returned thenable rejecting for callers
      // that observe it, but mark one copy handled and retain diagnostics.
      childReady.catch((error) => {
        activation.logs.push({ level: 'error', message: `nested plugin failed: ${error?.message ?? String(error)}` });
      });
      childFiber.await = async () => childReady;
      const wrapped = Object.create(childFiber);
      wrapped.then = (onFulfilled, onRejected) => childReady.then(onFulfilled, onRejected);
      wrapped.catch = (onRejected) => childReady.catch(onRejected);
      wrapped.finally = (onFinally) => childReady.finally(onFinally);
      return wrapped;
    },
    on(event, listener, options) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      if (event === 'dispose' && typeof listener === 'function') {
        registerDisposer(listener);
        return () => false;
      }
      const normalized = normalizeListenerOptions(options);
      const receiver = serviceHostCtx ?? pluginCtx;
      const replacement = workerEvents.bail(receiver, 'internal/listener', event, listener, normalized);
      if (replacement) return replacement;
      const unsubscribe = registerEventListener(event, pluginCtx.reflect.bind(listener), normalized, receiver);
      registerDisposer(unsubscribe);
      return unsubscribe;
    },
    once(event, listener, options) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      let dispose = () => false;
      dispose = pluginCtx.on(event, function (...args) {
        dispose();
        return listener.apply(this, args);
      }, options);
      return dispose;
    },
    emit(...args) {
      workerEvents.emit(...args);
      const name = typeof args[0] === 'object' || typeof args[0] === 'function' ? args[1] : args[0];
      notifyHost(name, args.slice(typeof args[0] === 'object' || typeof args[0] === 'function' ? 2 : 1));
    },
    waterfall(...args) {
      return workerEvents.waterfall(...args);
    },
    async parallel(...args) {
      return workerEvents.parallel(...args);
    },
    async serial(...args) {
      return workerEvents.serial(...args);
    },
    bail(...args) {
      return workerEvents.bail(...args);
    },
    reflect: {
      props: contextProps,
      // cordis Service-class constructors register through ctx.reflect.provide;
      // the live instance (with methods) enters the shared worker registry
      // exactly like a plain ctx.provide.
      provide(key, instance, check) {
        return pluginCtx.provide(key, instance, check);
      },
      get(name, strict = true) {
        const value = pluginCtx.get(name);
        if (!strict || value === undefined) return value;
        const owner = serviceOwnerInScope(serviceHostCtx ?? pluginCtx, name);
        if (owner === 'cordis-core' || owner === 'bridge-projection') return value;
        const ownerActivation = typeof owner === 'string' ? activations.get(owner) : undefined;
        return ownerActivation && !ownerActivation.active ? undefined : value;
      },
      set(name, value) {
        return writeServiceValue(serviceHostCtx ?? pluginCtx, name, value, activationId);
      },
      accessor(name, options) {
        if (!activation.active) throw new Error('INACTIVE_EFFECT');
        if (name in contextProps) {
          throw new Error(`property "${name}" is already declared as ${contextProps[name].type}`);
        }
        if (!options || typeof options.get !== 'function') {
          throw new TypeError('accessor expects a get hook');
        }
        contextProps[name] = { type: 'accessor', ...options };
        const remove = registerDisposer(() => {
          if (contextProps[name]?.type === 'accessor') delete contextProps[name];
        });
        return () => {
          const existed = contextProps[name]?.type === 'accessor';
          if (existed) delete contextProps[name];
          remove();
          return existed;
        };
      },
      mixin(source, mixins) {
        if (!activation.active) throw new Error('INACTIVE_EFFECT');
        const entries = Array.isArray(mixins) ? mixins.map((key) => [key, key]) : Object.entries(mixins ?? {});
        const disposers = [];
        for (const [key, exposed] of entries) {
          disposers.push(this.accessor(exposed, {
            get(receiver) {
              const target = typeof source === 'string' ? (serviceHostCtx ?? pluginCtx).get(source) : source;
              if (target == null) return target;
              const value = Reflect.get(target, key, receiver ?? target);
              return typeof value === 'function' ? value.bind(target) : value;
            },
            set(value, receiver) {
              const target = typeof source === 'string' ? (serviceHostCtx ?? pluginCtx).get(source) : source;
              if (target == null) return false;
              return Reflect.set(target, key, value, receiver ?? target);
            },
          }));
        }
        return () => disposers.map((dispose) => dispose()).some(Boolean);
      },
      notify(names, filter) {
        firePendingInjects();
        for (const name of names) {
          const value = pluginCtx.get(name);
          if (typeof filter === 'function' && !filter(serviceHostCtx ?? pluginCtx, name)) continue;
          workerEvents.emit(serviceHostCtx ?? pluginCtx, 'internal/service', name, value);
        }
      },
      trace(value) {
        return value;
      },
      bind(callback) {
        return new Proxy(callback, {
          apply: (target, thisArg, args) => Reflect.apply(target, thisArg, args),
          construct: (target, args, newTarget) => Reflect.construct(target, args, newTarget),
        });
      },
    },
    events: {
      dispatch(type, args) { return workerEvents.dispatch(type, args); },
      parallel(...args) { return pluginCtx.parallel(...args); },
      emit(...args) { return pluginCtx.emit(...args); },
      serial(...args) { return pluginCtx.serial(...args); },
      bail(...args) { return pluginCtx.bail(...args); },
      waterfall(...args) { return pluginCtx.waterfall(...args); },
      on(...args) { return pluginCtx.on(...args); },
      once(...args) { return pluginCtx.once(...args); },
    },
    registry: undefined,
    runtime: undefined,
    root: undefined,
    logger: loggerService,
    [CORDIS_ROOT_SYMBOL]: getWorkerRootContext(),
    [CORDIS_ISOLATE_SYMBOL]: Object.create(null),
    [CORDIS_INTERCEPT_SYMBOL]: Object.create(null),
  });

  // Service property access (ctx.tools, ctx.fs, ...) follows the oracle proxy
  // order: own context properties (including a scoped service boundary's
  // deliberate shadow) win first, then the live worker registry, then the
  // serializable service facts supplied in the activation scope.
  const ctxMethodNames = new Set([
    'provide', 'effect', 'inject', 'on', 'once', 'emit', 'waterfall', 'parallel', 'serial', 'bail', 'reflect', 'logger', 'root', 'fiber', 'set', 'accessor', 'mixin', 'extend', 'isolate', 'intercept', 'runtime', 'registry',
    'get', 'ctx', 'dshHomePath', 'dshPath',
  ]);
  const proxiedCtx = new Proxy(pluginCtx, {
    get(target, prop, receiver) {
      if (typeof prop === 'string' && !ctxMethodNames.has(prop)) {
        if (Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
        const def = contextProps[prop];
        if (def?.type === 'accessor') {
          return def.get.call(receiver, receiver, new Error(`cannot get property "${prop}" without inject`));
        }
        const error = new Error(`cannot get property "${prop}" without inject`);
        return workerEvents.waterfall(receiver, 'internal/get', receiver, prop, error, () => {
          const resolved = target.get.call(receiver, prop);
          if (resolved !== undefined) return resolved;
          return undefined;
        });
      }
      return Reflect.get(target, prop, receiver);
    },
    set(target, prop, value, receiver) {
      if (typeof prop !== 'string' || prop.startsWith('_') || prop === 'prototype' || prop === 'then') {
        return Reflect.set(target, prop, value, receiver);
      }
      const def = contextProps[prop];
      if (def?.type === 'accessor') {
        if (!def.set) return false;
        return def.set.call(receiver, value, receiver, new Error(`cannot set property "${prop}" without provide`));
      }
      if (def?.type === 'service') {
        const error = new Error(`cannot set property "${prop}" without provide`);
        return workerEvents.waterfall(receiver, 'internal/set', receiver, prop, value, error, () => {
          return target.reflect.set.call(receiver, prop, value);
        });
      }
      return Reflect.set(target, prop, value, receiver);
    },
    has(target, prop) {
      if (prop in target) return true;
      if (typeof prop === 'string' && contextProps[prop]) return true;
      return typeof prop === 'string' && target.get(prop) !== undefined;
    },
  });
  Object.defineProperty(pluginCtx, 'runtime', {
    configurable: true,
    get() {
      return pluginCtx.fiber?.runtime;
    },
  });
  pluginCtx.registry = makeRegistryService(() => proxiedCtx);
  serviceHostCtx = proxiedCtx;

  // Oracle loader semantics (`vendor/loader/src/config/tree.ts`): the
  // plugin's declared schemastery `Config` schema validates and defaults the
  // row config before apply/construct.
  let resolvedConfig = config;
  const configSchema = (typeof plugin === 'function' ? plugin.Config : undefined)
    ?? plugin?.Config ?? ns?.Config;
  if (configSchema && configSchema['~standard'] && typeof configSchema['~standard'].validate === 'function') {
    // Mirrors vendor/cordis/src/fiber.ts resolveConfig: standard-schema
    // validation fills schemastery defaults and rejects invalid rows.
    const validation = configSchema['~standard'].validate(config ?? {});
    if (validation && typeof validation.then === 'function') {
      throw new TypeError('Async config validation is not supported');
    }
    if (validation?.issues) {
      const issues = validation.issues.map((issue) => issue?.message ?? String(issue)).join('; ');
      throw new TypeError(`invalid config for ${specifier}: ${issues}`);
    }
    if (validation && 'value' in validation) {
      resolvedConfig = validation.value;
    }
  }

  const loaderEntry = registerBridgeLoaderEntry(activationId, params.id, resolvedName, config ?? {});
  activation.loaderEntry = loaderEntry;
  attachBridgeFiber(loaderEntry, activationId, pluginCtx, proxiedCtx, plugin, configSchema, resolvedConfig);
  const unregisterRuntime = registerRuntimeFiber(plugin, pluginCtx.fiber);
  if (unregisterRuntime) registerDisposer(unregisterRuntime);

  try {
    let applyResult;
    const previous = currentActivation;
    currentActivation = activation;
    try {
      applyResult = activationContext.run(activation, () => {
        if (typeof plugin === 'function') {
          if (Object.prototype.hasOwnProperty.call(plugin, 'apply') && typeof plugin.apply === 'function') {
            return plugin.apply(proxiedCtx, resolvedConfig);
          }
          if (isClassConstructor(plugin)) {
            const instance = new plugin(proxiedCtx, resolvedConfig);
            return instance?.[Symbol.for('cordis.init')]?.();
          }
          return plugin(proxiedCtx, resolvedConfig);
        }
        if (plugin && typeof plugin.apply === 'function') {
          return plugin.apply(proxiedCtx, resolvedConfig);
        }
        throw new TypeError(`invalid plugin export for ${specifier}: expected function, class, or { apply }`);
      });
    } finally {
      currentActivation = previous;
    }
    await activationContext.run(activation, async () => {
      await applyResult;
      if (pendingEffects.length > 0) {
        await Promise.all(pendingEffects);
      }
      if (Array.isArray(activation.surfaceRegistrations) && activation.surfaceRegistrations.length > 0) {
        await Promise.all(activation.surfaceRegistrations);
      }
    });
  } catch (error) {
    activation.active = false;
    if (loaderEntry.fiber) loaderEntry.fiber.state = FIBER_STATE.FAILED;
    await runDisposers(activation);
    activationLoaderEntries.delete(activationId);
    const err = new Error(error?.message ?? String(error));
    err.__bridgeKind = 'apply';
    err.stack = error?.stack;
    throw err;
  }

  activation.committed = true;
  activations.set(activationId, activation);
  return {
    activationId,
    resolvedName,
    declaredInject,
    providedServices,
    effectCount: activation.disposers.length,
    logs: activation.logs.splice(0),
    toolCaptures: activation.toolCaptures,
    commandCaptures: activation.commandCaptures,
    promptSectionCaptures: activation.promptSectionCaptures,
    webRouteCaptures: activation.webRouteCaptures,
    webIndexTapCaptures: activation.webIndexTapCaptures,
    llmAdapterCaptures: activation.llmAdapterCaptures,
    llmDirectoryCaptures: activation.llmDirectoryCaptures,
    webUpgradeCaptures: activation.webUpgradeCaptures,
  };
}

async function handleDispose(params) {
  const { activationId } = params;
  const activation = activations.get(activationId);
  if (!activation) {
    return { disposedEffects: 0, errors: [], logs: [] };
  }
  activations.delete(activationId);
  activation.active = false;
  markBridgeActivationDisposed(activationId);
  return await runDisposers(activation);
}

// ---------------------------------------------------------------------------
// Tool callback invocation (Rust -> JS direction).
// ---------------------------------------------------------------------------

const activeInvocations = new Map();

async function handleInvoke(params) {
  const { callbackId, invocationId, kind, args, exec, value } = params;
  const definition = toolCallbacks.get(callbackId);
  if (!definition) {
    throw new Error(`unknown tool callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  if (kind === 'render') {
    if (typeof definition.output?.render !== 'function') {
      return { content: null };
    }
    const content = definition.output.render(args, value);
    return { content: sanitizeJson(content) };
  }
  if (typeof definition.execute !== 'function') {
    throw new Error(`tool callback ${callbackId} has no execute body`);
  }
  const controller = new AbortController();
  if (invocationId) {
    activeInvocations.set(invocationId, controller);
  }
  const deferredContexts = [];
  let concludesTurn = false;
  const facts = exec ?? {};
  const token = typeof facts.token === 'number' ? Symbol(`tool-exec-${facts.token}`) : Symbol('tool-exec');
  const parent = typeof facts.parent === 'number' ? Symbol(`tool-exec-${facts.parent}`) : undefined;
  const agentFacts = facts.agent ?? undefined;
  let agent = agentFacts;
  if (agentFacts && typeof agentFacts === 'object') {
    const sessionFacts = agentFacts.session && typeof agentFacts.session === 'object' ? agentFacts.session : {};
    const session = Object.assign({}, sessionFacts, {
      requestHeader() {
        return sessionFacts.requestHeader ?? null;
      },
    });
    agent = Object.assign({}, agentFacts, { session });
  }
  const execShim = Object.assign({}, facts, {
    rootCallId: facts.rootCallId ?? facts.callId,
    arguments: args,
    agent,
    token,
    parent,
    signal: controller.signal,
    deferContext(context) {
      deferredContexts.push(sanitizeJson(context));
    },
    concludeTurn() {
      concludesTurn = true;
    },
  });
  delete execShim.sessionId;
  delete execShim.cwd;
  const invokeBody = async () => {
    try {
      const result = await definition.execute(args, execShim);
      return {
        value: sanitizeJson(result),
        deferredContexts,
        concludesTurn,
      };
    } finally {
      if (invocationId) {
        activeInvocations.delete(invocationId);
      }
    }
  };
  return await invocationContext.run({ invocationId, exec: execShim }, invokeBody);
}

async function handleInvokeCommand(params) {
  const { callbackId, invocationId, facts } = params;
  const definition = commandCallbacks.get(callbackId);
  if (!definition) {
    throw new Error(`unknown command callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  if (typeof definition.handler !== 'function') {
    throw new Error(`command callback ${callbackId} has no handler`);
  }
  const controller = new AbortController();
  if (invocationId) activeInvocations.set(invocationId, controller);
  try {
    const commandFacts = facts ?? {};
    const invocation = {
      commandId: commandFacts.commandId,
      agent: commandFacts.agent,
      rawInput: commandFacts.rawInput ?? '',
      attachments: Object.freeze(Array.isArray(commandFacts.attachments) ? commandFacts.attachments : []),
      signal: controller.signal,
    };
    const result = await definition.handler(invocation);
    return sanitizeJson(result);
  } finally {
    if (invocationId) activeInvocations.delete(invocationId);
  }
}

// ---------------------------------------------------------------------------
// Web route invocation (Rust -> JS direction).
//
// Mirrors the oracle's serveResource exchange: the request becomes a Fetch
// `Request` whose URL is the request target resolved against a placeholder
// origin, and the resource's Fetch `Response` is serialized back. Raw handler
// routes run against a synthetic node request/response pair whose buffered
// completion is the exchange outcome; streaming responses never finish and
// therefore cannot cross the bridge, exactly the migration host facade's
// buffered-response shape.
// ---------------------------------------------------------------------------

async function serializeWebRouteResponse(response) {
  const headers = [];
  if (response.headers && typeof response.headers.forEach === 'function') {
    response.headers.forEach((value, name) => {
      // Fetch Headers join set-cookie; the oracle keeps each line separate.
      if (name === 'set-cookie' && typeof response.headers.getSetCookie === 'function') return;
      headers.push([name, value]);
    });
    if (typeof response.headers.getSetCookie === 'function') {
      for (const cookie of response.headers.getSetCookie()) {
        headers.push(['set-cookie', cookie]);
      }
    }
  }
  let bodyBase64;
  if (response.body !== null && response.body !== undefined) {
    const buffer = Buffer.from(await response.arrayBuffer());
    if (buffer.length > 0) bodyBase64 = buffer.toString('base64');
  }
  return {
    status: response.status ?? 200,
    statusText: typeof response.statusText === 'string' && response.statusText.length > 0 ? response.statusText : undefined,
    headers,
    bodyBase64,
  };
}

// The oracle default bind is loopback and the host rejects wildcard binds;
// an explicit --host always arrives in the webStartup scope and overrides
// this default in installBridgeProjections.
let bridgeBindHost = '127.0.0.1';

function isLoopbackBindHost(host) {
  return typeof host === 'string' && /^(127\.|localhost|\[?::1\]?)/i.test(host);
}

function makeSyntheticNodeExchange(method, target, headerList, bodyBytes, socketFacts = {}) {
  // Minimal node:http IncomingMessage/ServerResponse pair. Handler routes in
  // the oracle own the raw exchange; across the bridge the exchange is
  // buffered, so the synthetic response collects written bytes and settles
  // the invocation when the handler ends it.
  const headerObject = Object.create(null);
  for (const [name, value] of headerList) {
    const key = name.toLowerCase();
    if (headerObject[key] === undefined) headerObject[key] = value;
    else if (Array.isArray(headerObject[key])) headerObject[key].push(value);
    else headerObject[key] = [headerObject[key], value];
  }
  // Handlers consume the oracle's raw node request as a real stream. The host
  // has already bounded and buffered the body before crossing the bridge, so a
  // one-chunk Readable preserves `on('data')`/`on('end')`, resume/pause, async
  // iteration, and listener removal semantics without adding another unbounded copy.
  const loopbackBind = isLoopbackBindHost(bridgeBindHost);
  const socket = {
    destroyed: false,
    remoteAddress: typeof socketFacts.remoteAddr === 'string'
      ? socketFacts.remoteAddr
      : (loopbackBind ? '127.0.0.1' : undefined),
    localAddress: typeof socketFacts.localAddr === 'string'
      ? socketFacts.localAddr
      : (loopbackBind ? bridgeBindHost : undefined),
  };
  const req = Readable.from(
    bodyBytes !== undefined && bodyBytes.length > 0 ? [bodyBytes] : [],
    { objectMode: false },
  );
  // Readable.destroy is authoritative for the stream state and any supplied
  // error; mirror that destruction onto the oracle-visible socket as
  // IncomingMessage does for a destroyed raw request.
  const destroyRequest = req.destroy.bind(req);
  req.destroy = (error) => {
    socket.destroyed = true;
    return destroyRequest(error);
  };
  req.method = method;
  req.url = target;
  req.headers = headerObject;
  req.socket = socket;
  let resolveSettled;
  const settled = new Promise((resolve) => { resolveSettled = resolve; });
  const state = {
    status: 200,
    headers: [],
    headerIndex: new Map(),
    chunks: [],
    ended: false,
    headersSent: false,
    destroyed: false,
    finishEmitted: false,
    closeEmitted: false,
  };
  const emitter = new EventEmitter();
  const completeExchange = (closeOnly) => {
    if (!state.finishEmitted && closeOnly !== true) {
      state.finishEmitted = true;
      emitter.emit('finish');
    }
    if (!state.closeEmitted) {
      state.closeEmitted = true;
      emitter.emit('close');
    }
    resolveSettled();
  };
  const res = {
    get statusCode() { return state.status; },
    set statusCode(value) { state.status = value; },
    get headersSent() { return state.headersSent; },
    get writable() { return !state.destroyed && !state.ended; },
    get destroyed() { return state.destroyed; },
    get writableEnded() { return state.ended; },
    get writableFinished() { return state.finishEmitted; },
    get writableLength() { return 0; },
    get writableHighWaterMark() { return 16 * 1024; },
    setHeader(name, value) {
      const key = name.toLowerCase();
      const values = Array.isArray(value) ? value.map(String) : [String(value)];
      const existing = state.headerIndex.get(key);
      if (existing !== undefined) {
        state.headers[existing] = [key, values.join(', ')];
      } else {
        state.headerIndex.set(key, state.headers.length);
        for (const item of values) state.headers.push([key, item]);
      }
    },
    getHeader(name) {
      const at = state.headerIndex.get(name.toLowerCase());
      return at === undefined ? undefined : state.headers[at][1];
    },
    removeHeader(name) {
      const key = name.toLowerCase();
      const at = state.headerIndex.get(key);
      if (at !== undefined) {
        state.headers.splice(at, 1);
        state.headerIndex.delete(key);
        state.headerIndex.clear();
        state.headers.forEach(([n], index) => state.headerIndex.set(n, index));
      }
    },
    writeHead(status, headers) {
      state.status = status;
      state.headersSent = true;
      if (headers && typeof headers === 'object') {
        for (const [name, value] of Object.entries(headers)) {
          res.setHeader(name, value);
        }
      }
      return res;
    },
    flushHeaders() {
      state.headersSent = true;
    },
    write(chunk, encoding, callback) {
      if (typeof encoding === 'function') {
        callback = encoding;
        encoding = undefined;
      }
      if (chunk === undefined || chunk === null) {
        if (callback) queueMicrotask(callback);
        return true;
      }
      if (state.ended || state.destroyed) {
        const error = new Error('write after end');
        if (callback) queueMicrotask(() => callback(error));
        else queueMicrotask(() => emitter.emit('error', error));
        return false;
      }
      // node:http accepts strings, Buffer, every TypedArray, and DataView here.
      // Fetch response streams yield plain Uint8Array chunks rather than
      // Buffer; coercing those through String() would emit decimal byte lists.
      // Copy each chunk at the response boundary so retained wire bytes cannot
      // pin a larger backing ArrayBuffer owned by the producer.
      if (typeof chunk === 'string') {
        state.chunks.push(Buffer.from(chunk, typeof encoding === 'string' ? encoding : 'utf8'));
      } else if (chunk instanceof Uint8Array) {
        state.chunks.push(Buffer.from(chunk));
      } else if (ArrayBuffer.isView(chunk)) {
        state.chunks.push(Buffer.from(new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength)));
      } else {
        throw new TypeError('The "chunk" argument must be of type string or an instance of Buffer, TypedArray, or DataView.');
      }
      state.headersSent = true;
      // The invocation protocol itself is a whole-response envelope, so this
      // writable is the terminal sink rather than a proxy for a slower socket:
      // accepting a chunk is instantaneous. Returning true therefore is the
      // honest backpressure signal here; end-to-end streaming remains a mirror
      // architecture limitation documented at the route invocation boundary.
      if (callback) queueMicrotask(callback);
      return true;
    },
    end(chunk, encoding, callback) {
      if (typeof chunk === 'function') {
        callback = chunk;
        chunk = undefined;
      } else if (typeof encoding === 'function') {
        callback = encoding;
        encoding = undefined;
      }
      if (chunk !== undefined && chunk !== null) res.write(chunk, encoding);
      if (!state.ended) {
        state.ended = true;
        state.headersSent = true;
        queueMicrotask(() => completeExchange(false));
      }
      if (callback) queueMicrotask(callback);
      return res;
    },
    destroy(error) {
      if (!state.destroyed) {
        state.destroyed = true;
        state.ended = true;
        if (error instanceof Error) queueMicrotask(() => emitter.emit('error', error));
        queueMicrotask(() => completeExchange(true));
      }
      return res;
    },
    on(event, listener) { emitter.on(event, listener); return res; },
    once(event, listener) { emitter.once(event, listener); return res; },
    off(event, listener) { emitter.off(event, listener); return res; },
    removeListener(event, listener) { emitter.removeListener(event, listener); return res; },
    emit(event, ...args) { return emitter.emit(event, ...args); },
    listenerCount(event) { return emitter.listenerCount(event); },
  };
  return { req, res, state, settled };
}

async function handleInvokeWebIndexTap(params) {
  const { callbackId, html } = params;
  const transform = webIndexTapCallbacks.get(callbackId);
  if (!transform) {
    throw new Error(`unknown web index tap callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  const transformed = transform(typeof html === 'string' ? html : String(html ?? ''));
  if (typeof transformed !== 'string') {
    throw new TypeError('webServer.tapIndex transform must return a string');
  }
  return transformed;
}

const webUpgradeSockets = new Map();
const UPGRADE_SOCKET_HIGH_WATER_BYTES = 16 * 1024;

function deliverUpgradeSocketEvent(args) {
  const socketId = typeof args?.socketId === 'string' ? args.socketId : undefined;
  if (socketId === undefined) return;
  // Data can race the invocation frame when a peer writes immediately after
  // upgrade. Create the endpoint lazily so those bytes enter the same bounded
  // Readable queue instead of being dropped; the invocation reuses it and
  // installs its handshake projection before the handler can write.
  const socket = webUpgradeSockets.get(socketId) ?? makeBridgeUpgradeSocket(socketId);
  if (args?.event === 'data' && typeof args?.dataBase64 === 'string') {
    socket.__receiveData(Buffer.from(args.dataBase64, 'base64'));
  } else if (args?.event === 'end') {
    socket.__transportEnd();
  } else if (args?.event === 'error') {
    socket.__transportError(new Error(typeof args?.errorMessage === 'string' ? args.errorMessage : 'web upgrade transport failed'));
  }
}

function makeBridgeUpgradeSocket(socketId, options = {}) {
  const existing = webUpgradeSockets.get(socketId);
  if (existing !== undefined) {
    existing.__setSwallowHttpResponseHead(options.swallowHttpResponseHead === true);
    return existing;
  }

  // Real node:stream.Duplex projection of the native upgraded transport. Using
  // Node's stream machine is the oracle-faithful implementation: pipe/unpipe,
  // cork/uncork, write ordering, unshift, pause/resume, read(), finish/end,
  // error, and close semantics come from the same implementation the oracle
  // handler program was written against. Only the byte transport crosses the
  // bridge. Both Node queues use the normal 16 KiB stream high-water mark;
  // native channels are independently bounded, and pause/resume operations
  // propagate read backpressure instead of growing worker memory without limit.
  let swallowingHandshake = options.swallowHttpResponseHead === true;
  let handshakeBuffer = [];
  let userPaused = false;
  let transportPauseRequested = false;
  let socket;

  const requestPause = () => {
    if (transportPauseRequested || socket.destroyed) return;
    transportPauseRequested = true;
    void hostServiceCall('webUpgradeSocket/pause', { socketId }).catch(() => undefined);
  };
  const requestResume = () => {
    if (!transportPauseRequested || userPaused || socket.destroyed) return;
    transportPauseRequested = false;
    void hostServiceCall('webUpgradeSocket/resume', { socketId }).catch(() => undefined);
  };
  const asError = (error) => error instanceof Error ? error : new Error(String(error));

  socket = new Duplex({
    allowHalfOpen: true,
    autoDestroy: true,
    emitClose: true,
    readableHighWaterMark: UPGRADE_SOCKET_HIGH_WATER_BYTES,
    writableHighWaterMark: UPGRADE_SOCKET_HIGH_WATER_BYTES,
    read() {
      if (!userPaused) requestResume();
    },
    write(chunk, encoding, callback) {
      let data = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk, encoding);
      if (swallowingHandshake) {
        // hyper/axum has already emitted the HTTP 101 response needed to enter
        // the upgrade state. The oracle ws stack writes the same response into
        // its Duplex; consume exactly that response head here and forward every
        // byte after it, preserving raw post-upgrade protocol bytes end to end.
        handshakeBuffer.push(data);
        const joined = Buffer.concat(handshakeBuffer);
        const end = joined.indexOf('\r\n\r\n');
        if (end === -1) {
          callback();
          return;
        }
        data = joined.subarray(end + 4);
        swallowingHandshake = false;
        handshakeBuffer = [];
        if (data.length === 0) {
          callback();
          return;
        }
      }
      if (process.env.DSH_DEBUG_WEB_UPGRADE === '1') writeErr(`upgrade socket ${socketId} outbound ${data.length} ${data.subarray(0, 16).toString('hex')}`);
      hostServiceCall('webUpgradeSocket/write', {
        socketId,
        dataBase64: data.toString('base64'),
      }).then(() => {
        socket.bytesWritten += data.length;
        callback();
      }, (error) => {
        callback(asError(error));
      });
    },
    final(callback) {
      hostServiceCall('webUpgradeSocket/end', { socketId }).then(() => {
        callback();
      }, (error) => {
        callback(asError(error));
      });
    },
    destroy(error, callback) {
      void hostServiceCall('webUpgradeSocket/destroy', { socketId })
        .catch(() => undefined)
        .finally(() => callback(error));
    },
  });

  socket.bytesRead = 0;
  socket.bytesWritten = 0;
  // net.Socket tuning/lifetime methods used by upgrade consumers. Socket IO is
  // native-owned in this runtime, so these are chainable projections rather
  // than transport controls; ws checks and invokes setTimeout/setNoDelay here.
  socket.setTimeout = () => socket;
  socket.setNoDelay = () => socket;
  socket.setKeepAlive = () => socket;
  socket.ref = () => socket;
  socket.unref = () => socket;
  const streamPause = socket.pause.bind(socket);
  const streamResume = socket.resume.bind(socket);
  socket.pause = () => {
    userPaused = true;
    requestPause();
    streamPause();
    return socket;
  };
  socket.resume = () => {
    userPaused = false;
    streamResume();
    requestResume();
    return socket;
  };
  socket.__setSwallowHttpResponseHead = (value) => {
    swallowingHandshake = value === true;
    handshakeBuffer = [];
  };
  socket.__receiveData = (chunk) => {
    if (socket.destroyed || socket.readableEnded) return;
    socket.bytesRead += chunk.length;
    if (process.env.DSH_DEBUG_WEB_UPGRADE === '1') writeErr(`upgrade socket ${socketId} inbound ${chunk.length} ${chunk.subarray(0, 16).toString('hex')}`);
    try {
      if (!socket.push(chunk)) requestPause();
    } catch (error) {
      socket.destroy(asError(error));
    }
  };
  socket.__transportEnd = () => {
    if (socket.destroyed || socket.readableEnded) return;
    try {
      socket.push(null);
    } catch (error) {
      socket.destroy(asError(error));
    }
  };
  socket.__transportError = (error) => {
    if (!socket.destroyed) socket.destroy(error);
  };
  socket.__disposeBridgeSocket = () => {
    webUpgradeSockets.delete(socketId);
  };
  socket.once('close', () => {
    webUpgradeSockets.delete(socketId);
  });
  webUpgradeSockets.set(socketId, socket);
  return socket;
}

async function handleInvokeWebUpgrade(params) {
  const { callbackId, request: facts } = params;
  const route = webUpgradeCallbacks.get(callbackId);
  if (!route) {
    throw new Error(`unknown web upgrade callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  const method = typeof facts?.method === 'string' && facts.method.length > 0 ? facts.method : 'GET';
  const url = typeof facts?.url === 'string' ? facts.url : '/';
  const headerList = Array.isArray(facts?.headers) ? facts.headers : [];
  const target = (() => {
    try {
      const parsed = new URL(url);
      return `${parsed.pathname}${parsed.search}`;
    } catch {
      return url;
    }
  })();
  const headers = {};
  for (const [name, value] of headerList) {
    const key = String(name).toLowerCase();
    headers[key] = headers[key] === undefined ? String(value) : `${headers[key]}, ${value}`;
  }
  const req = {
    method,
    url: target,
    headers,
    complete: true,
    socket: null,
    on() { return req; },
    once() { return req; },
    off() { return req; },
    removeListener() { return req; },
  };
  const socketId = typeof facts?.socketId === 'string' && facts.socketId.length > 0 ? facts.socketId : `${callbackId}-detached`;
  const upgradeHeader = typeof headers.upgrade === 'string' ? headers.upgrade.toLowerCase() : '';
  const socket = makeBridgeUpgradeSocket(socketId, {
    swallowHttpResponseHead: upgradeHeader === 'websocket',
  });
  req.socket = socket;
  const upgradePeer = makeBridgePeer(facts?.peer);
  annotateWebPeer(req, upgradePeer);
  const head = typeof facts?.headBase64 === 'string' ? Buffer.from(facts.headBase64, 'base64') : Buffer.alloc(0);
  try {
    await route.handler(req, socket, head, upgradePeer);
  } finally {
    if (socket.destroyed) socket.__disposeBridgeSocket();
  }
  return {};
}

function makeBridgePeer(facts) {
  // Rehydrate exactly the facts supplied by the admitting host. Disposal
  // authority remains host-owned; absent principal or interaction facts stay
  // absent rather than being fabricated here.
  if (!facts || typeof facts !== 'object') return undefined;
  const aborted = facts.signalAborted === true;
  const signal = {
    get aborted() { return aborted; },
    throwIfAborted() {
      if (aborted) throw new Error('This operation was aborted');
    },
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() { return false; },
  };
  return {
    id: typeof facts.id === 'string' ? facts.id : '',
    signal,
    ...(facts.principal === undefined ? {} : { principal: facts.principal }),
    ...(facts.interactions === undefined ? {} : { interactions: facts.interactions }),
  };
}

async function handleInvokeWebRoute(params) {
  const { callbackId, request: facts } = params;
  const route = webRouteCallbacks.get(callbackId);
  if (!route) {
    throw new Error(`unknown web route callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  const method = typeof facts?.method === 'string' && facts.method.length > 0 ? facts.method : 'GET';
  const url = typeof facts?.url === 'string' ? facts.url : '/';
  const headerList = Array.isArray(facts?.headers) ? facts.headers : [];
  const bodyBytes = typeof facts?.bodyBase64 === 'string' ? Buffer.from(facts.bodyBase64, 'base64') : undefined;
  const peer = makeBridgePeer(facts?.peer);
  if (typeof route.resource === 'function') {
    const headers = new Headers();
    for (const [name, value] of headerList) {
      try {
        headers.append(name, value);
      } catch {
        // Headers rejects malformed names the socket layer already admitted.
      }
    }
    const init = { method, headers };
    if (method !== 'GET' && method !== 'HEAD' && bodyBytes !== undefined) {
      init.body = bodyBytes;
    }
    const request = annotateWebPeer(new Request(url, init), peer);
    const response = await route.resource(request, peer);
    return await serializeWebRouteResponse(response);
  }
  if (typeof route.handler === 'function') {
    const target = (() => {
      try {
        const parsed = new URL(url);
        return `${parsed.pathname}${parsed.search}`;
      } catch {
        return url;
      }
    })();
    const { req, res, state, settled } = makeSyntheticNodeExchange(method, target, headerList, bodyBytes, facts);
    annotateWebPeer(req, peer);
    let thrown;
    try {
      await route.handler(req, res, peer);
    } catch (error) {
      thrown = error;
    }
    if (thrown !== undefined) {
      writeErr(`web route handler failed: ${thrown?.message ?? thrown}`);
      if (!state.ended) {
        // Oracle: a handler failure before headers are written is a 400
        // last-resort response; the listener-level guard owns that mapping.
        return {
          status: 400,
          statusText: undefined,
          headers: [],
          bodyBase64: undefined,
        };
      }
    }
    await settled;
    const body = Buffer.concat(state.chunks);
    return {
      status: state.status,
      statusText: undefined,
      headers: state.headers,
      bodyBase64: body.length > 0 ? body.toString('base64') : undefined,
    };
  }
  throw new Error(`web route callback ${callbackId} has neither a resource nor a handler`);
}

async function handleInvokeLlmAdapter(params) {
  const { callbackId, operation, payload } = params;
  const record = llmAdapterCallbacks.get(callbackId);
  if (!record) {
    throw new Error(`unknown llm adapter callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  if (operation === 'listModels') {
    return { models: sanitizeJson(await record.adapter.listModels(payload?.provider)) };
  }
  if (operation === 'resolveModel') {
    return { model: sanitizeJson(await record.adapter.resolveModel(payload?.provider, payload?.model)) };
  }
  if (operation === 'streamStart') {
    const streamId = `llm-stream-${nextLlmStreamId++}`;
    const controller = new AbortController();
    const options = { ...(payload?.options ?? {}), signal: controller.signal };
    const stream = record.adapter.stream(options);
    const iterator = stream[Symbol.asyncIterator]();
    llmStreamStates.set(streamId, { callbackId, controller, iterator });
    return { streamId };
  }
  if (operation === 'streamNext') {
    const streamId = payload?.streamId;
    const state = llmStreamStates.get(streamId);
    if (!state) return { done: true };
    const next = await state.iterator.next();
    if (next.done) {
      llmStreamStates.delete(streamId);
      return { done: true };
    }
    return { done: false, chunk: sanitizeJson(next.value) };
  }
  if (operation === 'streamClose') {
    const streamId = payload?.streamId;
    const state = llmStreamStates.get(streamId);
    if (!state) return {};
    llmStreamStates.delete(streamId);
    state.controller.abort();
    await state.iterator.return?.();
    return {};
  }
  throw new Error(`unknown llm adapter operation ${operation}`);
}

function runtimeContextSectionsFromAssembly(assembly) {
  const variables = assembly?.variables ?? {};
  return (assembly?.contexts ?? [])
    .map((context) => ({
      name: context.name,
      text: context.interpolate === false ? context.text : interpolateRuntimeText(context.text, variables),
    }))
    .filter((section) => typeof section.text === 'string' && section.text.length > 0);
}

function interpolateRuntimeText(text, variables) {
  return String(text ?? '').replace(/\{\{\s*([A-Za-z0-9_.-]+)\s*\}\}/g, (match, name) => {
    if (!Object.prototype.hasOwnProperty.call(variables, name)) return match;
    const value = variables[name];
    return value === undefined || value === null ? '' : String(value);
  });
}

function sameJson(left, right) {
  return JSON.stringify(left) === JSON.stringify(right);
}

function projectRuntimeContextMessage(session, sections) {
  let retained;
  for (const event of session.events ?? []) {
    if (event?.type !== 'user/message') continue;
    const source = event.data?.source;
    if (source?.kind === 'runtime-context') retained = source.sections ?? [];
  }
  if (retained === undefined && sections.length === 0) return undefined;
  if (retained !== undefined && sameJson(retained, sections)) return undefined;
  const intro = retained === undefined
    ? 'The following information describes your current session:'
    : 'The following information describes your current session. It replaces earlier versions of this context, including any retained in conversation summaries.';
  const body = sections.map((section) => section.text).join('\n\n')
    .replace(/<\/system-reminder\s*>/gi, (tag) => `<\\${tag.slice(1)}`);
  const text = sections.length === 0
    ? '<system-reminder>\nCurrent runtime context: none. Earlier runtime-context snapshots no longer apply.\n</system-reminder>'
    : `<system-reminder>\n${intro}\n\n${body}\n</system-reminder>`;
  return {
    id: globalThis.crypto?.randomUUID?.() ?? `runtime-context-${Date.now()}`,
    role: 'user',
    content: [{ type: 'text', text }],
    source: { kind: 'runtime-context', form: 'snapshot', sections },
  };
}

async function handleInvokePreStep(params) {
  const session = applySessionEventsToMirror(params.agentId, params);
  const agent = mirrorAgent(params.agentId);
  const controller = new AbortController();
  const invocationId = params.invocationId;
  if (typeof invocationId === 'string') activeInvocations.set(invocationId, controller);
  try {
    const payload = {
      agent,
      turn: params.turn,
      step: params.step,
      messages: params.messages ?? [],
      signal: controller.signal,
      modelSelection: params.modelSelection,
    };
    // The native loop owns the downstream fallback because runtime-context is
    // projected there. This fallback is therefore the innermost waterfall
    // callback exactly as the oracle's agent loop constructs it.
    let fallbackMessages = [...(params.fallbackMessages ?? [])];
    if (!fallbackMessages.some((message) => message?.source?.kind === 'runtime-context')
        && serviceRegistry.systemPrompt !== undefined) {
      const assembly = await serviceRegistry.systemPrompt.assemble({
        agent,
        session,
        scope: agent,
        signal: controller.signal,
        modelSelection: params.modelSelection,
      });
      const runtime = projectRuntimeContextMessage(session, runtimeContextSectionsFromAssembly(assembly));
      if (runtime !== undefined) fallbackMessages.push(runtime);
    }
    const fallback = () => ({
      kind: 'enter',
      messages: fallbackMessages,
      startsRequestSeries: false,
    });
    const decision = await workerEvents.waterfall({}, 'agent/pre-step', payload, fallback);
    if (session?.seq !== undefined) {
      // Ensure worker session projections observed the complete suffix before
      // any listener state is serialized back through the decision path.
      session.seq = Math.max(session.seq, session.events.length);
    }
    return { decision: sanitizeJson(decision) };
  } finally {
    if (typeof invocationId === 'string') activeInvocations.delete(invocationId);
  }
}

async function handleAbortInvoke(params) {
  const { invocationId, reason } = params;
  const controller = activeInvocations.get(invocationId);
  if (controller) {
    try {
      controller.abort(reason instanceof Error ? reason : new Error(typeof reason === 'string' ? reason : 'This operation was aborted'));
    } catch {
      controller.abort();
    }
  }
  return {};
}

async function handleShutdown() {
  const ids = Array.from(activations.keys()).reverse();
  for (const id of ids) {
    const activation = activations.get(id);
    activations.delete(id);
    if (activation) {
      activation.active = false;
      await runDisposers(activation);
    }
    activationLoaderEntries.delete(id);
  }
  return {};
}

const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });

rl.on('line', async (line) => {
  if (!line.trim()) return;
  let req;
  try {
    req = JSON.parse(line);
  } catch (error) {
    writeRaw(JSON.stringify({ id: 0, ok: false, error: { kind: 'protocol', message: String(error) } }) + '\n');
    return;
  }
  if (req.pushEvent) {
    applyPushEvent(req.pushEvent);
    return;
  }
  if (req.hostResult) {
    settleHostInvocation(req.hostResult);
    return;
  }
  if (req.serviceCall !== undefined && req.method === undefined) {
    resolveServiceCall(req);
    return;
  }
  const { id, method, params } = req;
  try {
    let result;
    if (method === 'eval') {
      result = handleEval(params);
    } else if (method === 'inspect') {
      result = await handleInspect(params);
    } else if (method === 'activate') {
      result = await handleActivate(params);
    } else if (method === 'dispose') {
      result = await handleDispose(params);
    } else if (method === 'invokePreStep') {
      result = await handleInvokePreStep(params);
    } else if (method === 'invoke') {
      result = await handleInvoke(params);
    } else if (method === 'invokeServiceCallback') {
      result = await handleInvokeServiceCallback(params);
    } else if (method === 'invokeCommand') {
      result = await handleInvokeCommand(params);
    } else if (method === 'invokeWebRoute') {
      result = await handleInvokeWebRoute(params);
    } else if (method === 'invokeWebUpgrade') {
      result = await handleInvokeWebUpgrade(params);
    } else if (method === 'invokeWebIndexTap') {
      result = await handleInvokeWebIndexTap(params);
    } else if (method === 'invokeLlmAdapter') {
      result = await handleInvokeLlmAdapter(params);
    } else if (method === 'abortInvoke') {
      result = await handleAbortInvoke(params);
    } else if (method === 'shutdown') {
      result = await handleShutdown();
      writeRaw(JSON.stringify({ id, ok: true, result }) + '\n');
      process.exit(0);
    } else {
      throw new Error(`unknown bridge method: ${method}`);
    }
    writeRaw(JSON.stringify({ id, ok: true, result }) + '\n');
  } catch (error) {
    writeRaw(JSON.stringify({
      id,
      ok: false,
      error: {
        kind: error?.__bridgeKind ?? method,
        message: error?.message ?? String(error),
        stack: typeof error?.stack === 'string' ? error.stack : undefined,
        specifier: error?.__bridgeSpecifier,
      },
    }) + '\n');
  }
});
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn probe_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-electron-compat-{label}-{ts}-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The worker intercepts the bare `electron` specifier in both the CJS and
    /// ESM resolution paths and resolves it to the embedded compatibility
    /// shim: real OS-backed `shell`/`clipboard`, fail-loud stubs for the
    /// window/IPC/application surface, and no `process.versions.electron`
    /// pretense (oracle: plugins run in a plain Node.js runtime).
    #[tokio::test]
    async fn electron_specifier_resolves_to_the_compat_shim() {
        let dir = probe_dir("spec");
        let cjs_result = dir.join("cjs-result.json");
        let esm_result = dir.join("esm-result.json");
        fs::write(
            dir.join("cjs-probe.cjs"),
            format!(
                r#"
'use strict';
const electron = require('electron');
const results = {{}};
results.hasShell = typeof electron.shell?.openExternal === 'function';
results.hasClipboard = typeof electron.clipboard?.writeText === 'function';
try {{ electron.app.getPath('userData'); results.appFailLoud = false; }}
catch (error) {{ results.appFailLoud = error.code === 'ERR_ELECTRON_UNAVAILABLE'; }}
try {{ new electron.BrowserWindow(); results.browserWindowFailLoud = false; }}
catch (error) {{ results.browserWindowFailLoud = error.code === 'ERR_ELECTRON_UNAVAILABLE'; }}
results.versionsElectronUndefined = process.versions.electron === undefined;
require('node:fs').writeFileSync({:?}, JSON.stringify(results));
module.exports = {{ name: 'cjs-electron-probe', apply() {{}} }};
"#,
                cjs_result.to_string_lossy()
            ),
        )
        .unwrap();
        fs::write(
            dir.join("esm-probe.mjs"),
            format!(
                r#"
import electron, {{ shell, clipboard, ipcMain }} from 'electron';
import {{ writeFileSync }} from 'node:fs';
const results = {{}};
results.hasShell = typeof shell.openExternal === 'function';
results.hasClipboard = typeof clipboard.writeText === 'function';
results.defaultSameShell = electron.shell === shell;
results.hasIpcMain = typeof ipcMain.handle === 'function';
writeFileSync({:?}, JSON.stringify(results));
export const name = 'esm-electron-probe';
export function apply() {{}}
"#,
                esm_result.to_string_lossy()
            ),
        )
        .unwrap();

        let bridge = NodeJsBridge::default();
        for specifier in ["cjs-probe.cjs", "esm-probe.mjs"] {
            let path = dir.join(specifier);
            let metadata = bridge
                .inspect_plugin(&path.to_string_lossy(), None)
                .await
                .unwrap_or_else(|error| {
                    panic!("{specifier} must inspect through the shim: {error:?}")
                });
            assert!(metadata.resolved_name.contains("electron-probe"));
        }

        let cjs: Value = serde_json::from_slice(&fs::read(&cjs_result).unwrap()).unwrap();
        assert_eq!(cjs["hasShell"], json!(true));
        assert_eq!(cjs["hasClipboard"], json!(true));
        assert_eq!(cjs["appFailLoud"], json!(true));
        assert_eq!(cjs["browserWindowFailLoud"], json!(true));
        assert_eq!(cjs["versionsElectronUndefined"], json!(true));

        let esm: Value = serde_json::from_slice(&fs::read(&esm_result).unwrap()).unwrap();
        assert_eq!(esm["hasShell"], json!(true));
        assert_eq!(esm["hasClipboard"], json!(true));
        assert_eq!(esm["defaultSameShell"], json!(true));
        assert_eq!(esm["hasIpcMain"], json!(true));

        let _ = fs::remove_dir_all(&dir);
    }

    /// Probe the Electron 44 clipboard contract from real plugin modules. The
    /// oracle desktop pins Electron 44, whose clipboard surface is the
    /// promise-based W3C shape (`read`, `write`, `readText`, `writeText`,
    /// `has`, `clear`, `ClipboardItem`), not the removed pre-40 synchronous
    /// format-specific API.
    #[tokio::test]
    async fn electron_clipboard_surface_is_exposed_to_cjs_and_esm_probes() {
        let dir = probe_dir("surface");
        let cjs_result = dir.join("cjs-result.json");
        let esm_result = dir.join("esm-result.json");
        fs::write(
            dir.join("cjs-probe.cjs"),
            format!(
                r#"
'use strict';
const electron = require('electron');
const results = {{}};
results.methods = ['read', 'write', 'readText', 'writeText', 'has', 'clear']
  .map((name) => [name, typeof electron.clipboard?.[name]]);
results.clipboardItem = typeof electron.ClipboardItem;
results.selection = process.platform === 'linux'
  ? typeof electron.clipboard.selection?.readText
  : electron.clipboard.selection === undefined;
results.versionsElectron = process.versions.electron;
const item = new electron.ClipboardItem({{ 'text/plain': 'probe' }});
results.itemTypes = item.types;
results.itemTypeOfGetType = typeof item.getType;
require('node:fs').writeFileSync({:?}, JSON.stringify(results));
module.exports = {{ name: 'cjs-electron-clipboard-probe', apply() {{}} }};
"#,
                cjs_result.to_string_lossy()
            ),
        )
        .unwrap();
        fs::write(
            dir.join("esm-probe.mjs"),
            format!(
                r#"
import electron, {{ clipboard, ClipboardItem }} from 'electron';
import {{ writeFileSync }} from 'node:fs';
const results = {{}};
results.defaultSameClipboard = electron.clipboard === clipboard;
results.defaultSameClipboardItem = electron.ClipboardItem === ClipboardItem;
results.methods = ['read', 'write', 'readText', 'writeText', 'has', 'clear']
  .map((name) => [name, typeof clipboard?.[name]]);
const probeItem = new ClipboardItem({{ 'text/plain': 'probe' }});
results.itemText = await (await probeItem.getType('text/plain')).text();
writeFileSync({:?}, JSON.stringify(results));
export const name = 'esm-electron-clipboard-probe';
export function apply() {{}}
"#,
                esm_result.to_string_lossy()
            ),
        )
        .unwrap();

        let bridge = NodeJsBridge::default();
        for specifier in ["cjs-probe.cjs", "esm-probe.mjs"] {
            let path = dir.join(specifier);
            let metadata = bridge
                .inspect_plugin(&path.to_string_lossy(), None)
                .await
                .unwrap_or_else(|error| {
                    panic!("{specifier} must inspect through the shim: {error:?}")
                });
            assert!(metadata.resolved_name.contains("electron-clipboard-probe"));
        }

        let cjs: Value = serde_json::from_slice(&fs::read(&cjs_result).unwrap()).unwrap();
        assert_eq!(
            cjs["methods"],
            json!([
                ["read", "function"],
                ["write", "function"],
                ["readText", "function"],
                ["writeText", "function"],
                ["has", "function"],
                ["clear", "function"]
            ])
        );
        assert_eq!(cjs["clipboardItem"], json!("function"));
        assert_eq!(
            cjs["selection"],
            if cfg!(target_os = "linux") {
                json!("function")
            } else {
                json!(true)
            }
        );
        assert_eq!(cjs["versionsElectron"], Value::Null);
        assert_eq!(cjs["itemTypes"], json!(["text/plain"]));
        assert_eq!(cjs["itemTypeOfGetType"], json!("function"));

        let esm: Value = serde_json::from_slice(&fs::read(&esm_result).unwrap()).unwrap();
        assert_eq!(esm["defaultSameClipboard"], json!(true));
        assert_eq!(esm["defaultSameClipboardItem"], json!(true));
        assert_eq!(esm["itemText"], json!("probe"));
        assert_eq!(
            esm["methods"],
            json!([
                ["read", "function"],
                ["write", "function"],
                ["readText", "function"],
                ["writeText", "function"],
                ["has", "function"],
                ["clear", "function"]
            ])
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// Validate the real OS clipboard integration. This remains opt-in because
    /// the probe necessarily writes the workstation clipboard and headless
    /// Linux runners may not provide a clipboard tool.
    #[tokio::test]
    #[ignore = "writes the real workstation clipboard"]
    async fn electron_clipboard_roundtrips_text_and_formats_through_the_os() {
        let dir = probe_dir("live");
        let result_path = dir.join("clipboard-result.json");
        fs::write(
            dir.join("clipboard-probe.mjs"),
            format!(
                r#"
import {{ clipboard, ClipboardItem }} from 'electron';
import {{ writeFileSync }} from 'node:fs';
const probe = 'dsh-electron-clipboard-' + process.pid;
let before = null;
let result;
try {{
  before = await clipboard.readText().catch(() => null);
  await clipboard.writeText(probe);
  const text = await clipboard.readText();
  const hasText = await clipboard.has('text/plain');
  const rawTextFormat = process.platform === 'darwin'
    ? 'public.utf8-plain-text'
    : process.platform === 'win32' ? 'UnicodeText' : 'text/plain';
  const hasRawText = await clipboard.has('electron application/osclipboard;format="' + rawTextFormat + '"');
  await clipboard.write([new ClipboardItem({{
    'text/plain': probe + '-rich',
    'text/html': '<b>' + probe + '</b>',
  }})]);
  const items = await clipboard.read();
  const first = items[0];
  const html = first && first.types.includes('text/html')
    ? await (await first.getType('text/html')).text()
    : null;
  clipboard.clear();
  const cleared = await clipboard.readText();
  result = {{ probe, text, hasText, hasRawText, types: first?.types, html, cleared }};
}} catch (error) {{
  result = {{ error: error?.message ?? String(error) }};
}} finally {{
  if (typeof before === 'string' && before.length > 0) {{
    try {{ await clipboard.writeText(before); }} catch {{ /* best-effort clipboard restoration */ }}
  }}
}}
writeFileSync({:?}, JSON.stringify(result));
export const name = 'clipboard-live-probe';
export function apply() {{}}
"#,
                result_path.to_string_lossy()
            ),
        )
        .unwrap();
        let bridge = NodeJsBridge::default();
        bridge
            .inspect_plugin(&dir.join("clipboard-probe.mjs").to_string_lossy(), None)
            .await
            .unwrap();
        let result: Value = serde_json::from_slice(&fs::read(&result_path).unwrap()).unwrap();
        assert_eq!(result["error"], Value::Null);
        assert_eq!(result["text"], result["probe"]);
        assert_eq!(result["hasText"], json!(true));
        assert_eq!(result["hasRawText"], json!(true));
        assert!(
            result["types"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value == "text/plain")
        );
        assert_eq!(
            result["html"],
            json!(format!("<b>{}</b>", result["probe"].as_str().unwrap()))
        );
        assert_eq!(result["cleared"], json!(""));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Execute working-directory projection assertions inside the worker
    /// module realm. This covers bridge-transport behavior (live publication,
    /// structured errors, caller-signal forwarding) that a pure Rust facade test
    /// cannot observe.
    #[test]
    fn worker_working_directory_projection_regression() {
        let driver = r#"
const wd = makeWorkingDirectoryProjection({ cwd: '/default' });
const session = { id: 's', workingDirectory: '/before', header: { cwd: '/before' } };
const agent = { id: 'a', session };
try {
  const projectedHostInvoke = hostInvoke;
  hostInvoke = async () => '/after';
  const moved = await wd.set(agent, '/after');
  if (moved !== '/after') throw new Error('set result mismatch');
  if (wd.get(session) !== '/after') {
    throw new Error('synchronous get did not observe the committed directory');
  }
  hostInvoke = projectedHostInvoke;

  const structured = hostInvocationError({
    message: 'working-directory: directory does not exist: "missing"',
    name: 'WorkingDirectoryError',
    code: 'WORKING_DIRECTORY_NOT_FOUND',
  });
  if (structured.name !== 'WorkingDirectoryError') throw new Error('error name flattened');
  if (structured.code !== 'WORKING_DIRECTORY_NOT_FOUND') throw new Error('error code flattened');
  if (String(structured) !== 'WorkingDirectoryError: working-directory: directory does not exist: "missing"') {
    throw new Error('error String() shape mismatch: ' + String(structured));
  }

  let forwardedSignal;
  hostInvoke = async (_service, _method, _args, signal) => {
    forwardedSignal = signal;
    await new Promise((resolve) => setTimeout(resolve, 0));
    throw new Error('working-directory host invocation cancelled');
  };
  const controller = new AbortController();
  const reason = new Error('caller stopped directory access');
  const pending = wd.set(agent, '/never', controller.signal);
  controller.abort(reason);
  let rejection;
  try {
    await pending;
  } catch (error) {
    rejection = error;
  }
  hostInvoke = projectedHostInvoke;
  if (forwardedSignal !== controller.signal) throw new Error('caller signal was not forwarded');
  if (rejection !== reason) throw new Error('caller abort reason was not preserved exactly');

  const alreadyAborted = new AbortController();
  alreadyAborted.abort(new Error('aborted before invoke'));
  await invocationContext.run({ invocationId: 'wd-abort-frame' }, async () => {
    void hostInvoke('workingDirectory', 'set', { path: '/never' }, alreadyAborted.signal);
  });
  console.log('worker-working-directory-assertions-passed');
  process.exit(0);
} catch (error) {
  console.error(error?.stack ?? error);
  process.exit(1);
}
"#;
        let script = format!("{WORKER_SCRIPT}\n{driver}");
        let shim_json = serde_json::to_string(ELECTRON_SHIM_CJS).expect("shim json");
        let script = script.replace("__DSH_ELECTRON_SHIM_SOURCE_JSON__", &shim_json);
        let output = std::process::Command::new("node")
            .args(["--input-type=module", "-e", &script])
            .output()
            .expect("spawn node working-directory worker harness");
        assert!(
            output.status.success(),
            "worker working-directory harness failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("worker-working-directory-assertions-passed"));
        let frames: Vec<Value> = stdout
            .lines()
            .filter(|line| line.starts_with('{'))
            .map(|line| serde_json::from_str(line).expect("host frame is json"))
            .collect();
        let request_id = frames[0]["hostInvoke"]["requestId"]
            .as_u64()
            .expect("host invocation frame carries a correlation id");
        assert_eq!(
            frames[1]["hostInvokeAbort"]["requestId"].as_u64(),
            Some(request_id),
            "an already-aborted caller signal emits cancellation after, never before, its invocation frame"
        );
    }

    /// Execute assertions inside the worker module realm. The production
    /// request protocol cannot inspect module-local wait sets, so this harness
    /// appends assertions to the exact shipped script instead of adding a
    /// production-only introspection service.
    #[test]
    fn worker_releases_activation_scoped_maps_and_uses_finite_prompt_orders() {
        let waiting_plugin = r#"
export async function apply(ctx) {
  ctx.inject(['missing-root-service'], () => {});
  await ctx.plugin({
    name: 'nested-memory-test',
    apply(child) {
      child.inject(['missing-child-service'], () => {});
    },
  });
}
"#;
        let failing_plugin = r#"
export async function apply(ctx) {
  ctx.inject(['missing-failing-service'], () => {});
  await Promise.resolve();
  throw new Error('activation failure after registering an inject wait');
}
"#;
        let driver = [
            "const waitingSpecifier = 'data:text/javascript,' + encodeURIComponent(",
            &serde_json::to_string(waiting_plugin).unwrap(),
            ");\n",
            "const failingSpecifier = 'data:text/javascript,' + encodeURIComponent(",
            &serde_json::to_string(failing_plugin).unwrap(),
            ");\n",
            r#"
const scope = { services: {}, serviceNames: [], env: {} };
try {
  await handleActivate({
    activationId: 'activation-memory-test',
    id: 'activation-memory-test',
    specifier: waitingSpecifier,
    config: {},
    scope,
  });
  if (pendingInjects.filter((pending) => pending.activationId === 'activation-memory-test').length !== 2) {
    throw new Error('root and nested inject waits were not registered');
  }
  await handleDispose({ activationId: 'activation-memory-test' });
  if (pendingInjects.some((pending) => pending.activationId === 'activation-memory-test')) {
    throw new Error('disposed activation inject waits remained registered');
  }
  if (activationLoaderEntries.has('activation-memory-test')) {
    throw new Error('disposed activation loader bookkeeping remained registered');
  }
  if (!loaderEntries.has('activation-memory-test')) {
    throw new Error('oracle-visible loader entry was incorrectly removed');
  }

  let failed = false;
  try {
    await handleActivate({
      activationId: 'activation-memory-failure-test',
      id: 'activation-memory-failure-test',
      specifier: failingSpecifier,
      config: {},
      scope,
    });
  } catch {
    failed = true;
  }
  if (!failed) throw new Error('failing activation unexpectedly succeeded');
  if (pendingInjects.some((pending) => pending.activationId === 'activation-memory-failure-test')) {
    throw new Error('failed activation inject waits remained registered');
  }
  if (activationLoaderEntries.has('activation-memory-failure-test')) {
    throw new Error('failed activation loader bookkeeping remained registered');
  }

  const prompt = makeSystemPromptProjection();
  if (prompt.getSectionOrder('TOOL_BASH') !== 1000) {
    throw new Error('oracle section order mismatch');
  }
  if (prompt.getContextOrder('WORKING_DIRECTORY') !== 100) {
    throw new Error('oracle context order mismatch');
  }
  if (prompt.getSectionOrder('UNBOUNDED_DYNAMIC_KEY') !== undefined) {
    throw new Error('unknown section order allocated a dynamic cache entry');
  }
  if (prompt.getContextOrder('UNBOUNDED_DYNAMIC_KEY') !== undefined) {
    throw new Error('unknown context order allocated a dynamic cache entry');
  }
  console.log('worker-memory-assertions-passed');
  process.exit(0);
} catch (error) {
  console.error(error?.stack ?? error);
  process.exit(1);
}
"#,
        ]
        .concat();
        let shim_json =
            serde_json::to_string(ELECTRON_SHIM_CJS).expect("electron shim source is valid utf-8");
        let script = format!("{WORKER_SCRIPT}\n{driver}")
            .replace("__DSH_ELECTRON_SHIM_SOURCE_JSON__", &shim_json);
        let output = std::process::Command::new("node")
            .args(["--input-type=module", "-e", &script])
            .output()
            .expect("spawn node worker memory harness");
        assert!(
            output.status.success(),
            "worker memory harness failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("worker-memory-assertions-passed")
        );
    }
}

#[cfg(all(test, target_os = "macos"))]
mod electron_shell_tests {
    use super::*;
    use serde_json::Value;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn probe_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-electron-shell-{label}-{ts}-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_executable(path: &PathBuf, contents: &str) {
        fs::write(path, contents).unwrap();
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }

    fn js_string(value: &str) -> String {
        serde_json::to_string(value).unwrap()
    }

    /// The exact bare `electron` specifier resolves in both plugin module
    /// systems, and shell operations wait for real helper completion instead
    /// of reporting spawn success. The open/osascript executables are fake so
    /// this test validates command shape and promise contracts without opening
    /// Finder or mutating the workstation Trash.
    #[tokio::test]
    async fn electron_shell_specifier_and_macos_contracts_are_integrated() {
        let dir = probe_dir("integration");
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let open_log = dir.join("open.log");
        let osascript_log = dir.join("osascript.log");

        write_executable(
            &bin.join("open"),
            r#"#!/bin/sh
{
  printf 'INVOCATION'
  for arg do printf '\036%s' "$arg"; done
  printf '\n'
} >> "$FAKE_OPEN_LOG"
case "$FAKE_OPEN_MODE" in
  fail) echo 'The file /missing does not exist.' >&2; exit 1 ;;
  noapp) echo 'No application knows how to open URL x (Error Domain=NSOSStatusErrorDomain Code=-10814)' >&2; exit 1 ;;
  generic) echo 'helper exploded' >&2; exit 1 ;;
  *) exit 0 ;;
esac
"#,
        );
        write_executable(
            &bin.join("osascript"),
            r#"#!/bin/sh
for last do :; done
printf '%s\n' "$last" >> "$FAKE_OSASCRIPT_LOG"
if [ "$FAKE_TRASH_MODE" = fail ]; then
  echo '460:500: execution error: The file “missing” doesn’t exist. (-2700)' >&2
  exit 1
fi
exit 0
"#,
        );

        let cjs_result = dir.join("cjs-result.json");
        let cjs_probe = r#"
'use strict';
const fs = require('node:fs');
const electron = require('electron');
fs.writeFileSync(__CJS_RESULT_JSON__, JSON.stringify({
  hasShell: typeof electron.shell?.openExternal === 'function',
  hasOpenPath: typeof electron.shell?.openPath === 'function',
  hasReveal: typeof electron.shell?.showItemInFolder === 'function',
  hasTrash: typeof electron.shell?.trashItem === 'function',
}));
module.exports = { name: 'cjs-electron-shell-probe', apply() {} };
"#
        .replace(
            "__CJS_RESULT_JSON__",
            &js_string(&cjs_result.to_string_lossy()),
        );
        fs::write(dir.join("cjs-probe.cjs"), cjs_probe).unwrap();

        let esm_result = dir.join("esm-result.json");
        let esm_probe = r#"
import electron, { shell } from 'electron';
import fs from 'node:fs';
import path from 'node:path';

process.env.PATH = __FAKE_BIN_JSON__ + path.delimiter + process.env.PATH;
process.env.FAKE_OPEN_LOG = __OPEN_LOG_JSON__;
process.env.FAKE_OSASCRIPT_LOG = __OSASCRIPT_LOG_JSON__;

const results = { defaultSameShell: electron.shell === shell };
async function rejectionText(promise) {
  try {
    await promise;
    return '<resolved>';
  } catch (error) {
    return error?.message ?? String(error);
  }
}
function openInvocations() {
  if (!fs.existsSync(process.env.FAKE_OPEN_LOG)) return [];
  return fs.readFileSync(process.env.FAKE_OPEN_LOG, 'utf8')
    .trim()
    .split('\n')
    .filter(Boolean)
    .map((line) => line.replace(/^INVOCATION/, '').split('\x1e').slice(1));
}
async function waitForOpenInvocations(count) {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const invocations = openInvocations();
    if (invocations.length >= count) return invocations;
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  throw new Error('timed out waiting for open invocations');
}

process.env.FAKE_OPEN_MODE = 'success';
await shell.openExternal('dsh-vm4-test://relay', { activate: false });
results.openPathSuccess = await shell.openPath('relative-file');
results.relativeOpen = path.resolve('relative-file');
shell.showItemInFolder('relative-file');
await waitForOpenInvocations(3);

process.env.FAKE_OPEN_MODE = 'fail';
results.openPathFailure = await shell.openPath('/definitely-missing');
process.env.FAKE_OPEN_MODE = 'noapp';
results.openExternalNoApplication = await rejectionText(
  shell.openExternal('dsh-vm4-no-handler://x'),
);
process.env.FAKE_OPEN_MODE = 'generic';
results.openExternalFailure = await rejectionText(
  shell.openExternal('dsh-vm4-generic://x'),
);
results.openExternalInvalid = await rejectionText(shell.openExternal('not a url'));

process.env.FAKE_TRASH_MODE = 'success';
await shell.trashItem('/tmp/vm4-trash-target');
process.env.FAKE_TRASH_MODE = 'fail';
results.trashFailure = await rejectionText(shell.trashItem('/definitely-missing'));
await waitForOpenInvocations(6);
results.openInvocations = openInvocations();
results.trashInvocations = fs.readFileSync(process.env.FAKE_OSASCRIPT_LOG, 'utf8')
  .trim()
  .split('\n')
  .filter(Boolean);
results.relativeReveal = path.resolve('relative-file');

fs.writeFileSync(__ESM_RESULT_JSON__, JSON.stringify(results));
export const name = 'esm-electron-shell-probe';
export function apply() {}
"#
        .replace("__FAKE_BIN_JSON__", &js_string(&bin.to_string_lossy()))
        .replace("__OPEN_LOG_JSON__", &js_string(&open_log.to_string_lossy()))
        .replace(
            "__OSASCRIPT_LOG_JSON__",
            &js_string(&osascript_log.to_string_lossy()),
        )
        .replace(
            "__ESM_RESULT_JSON__",
            &js_string(&esm_result.to_string_lossy()),
        );
        fs::write(dir.join("esm-probe.mjs"), esm_probe).unwrap();

        let bridge = NodeJsBridge::default();
        for specifier in ["cjs-probe.cjs", "esm-probe.mjs"] {
            let path = dir.join(specifier);
            let metadata = bridge
                .inspect_plugin(&path.to_string_lossy(), None)
                .await
                .unwrap_or_else(|error| {
                    panic!("{specifier} must inspect through the shim: {error:?}")
                });
            assert!(metadata.resolved_name.contains("electron-shell-probe"));
        }

        let cjs: Value = serde_json::from_slice(&fs::read(&cjs_result).unwrap()).unwrap();
        assert_eq!(cjs["hasShell"], true);
        assert_eq!(cjs["hasOpenPath"], true);
        assert_eq!(cjs["hasReveal"], true);
        assert_eq!(cjs["hasTrash"], true);

        let esm: Value = serde_json::from_slice(&fs::read(&esm_result).unwrap()).unwrap();
        assert_eq!(esm["defaultSameShell"], true);
        assert_eq!(esm["openPathSuccess"], "");
        assert_eq!(esm["openPathFailure"], "Failed to open path");
        assert_eq!(
            esm["openExternalNoApplication"],
            "No application found to open URL"
        );
        assert_eq!(esm["openExternalFailure"], "Failed to open URL");
        assert_eq!(esm["openExternalInvalid"], "Invalid URL");
        assert_eq!(esm["trashFailure"], "The file “missing” doesn’t exist.");

        let invocations = esm["openInvocations"].as_array().unwrap();
        assert_eq!(
            invocations[0],
            serde_json::json!(["-g", "-u", "dsh-vm4-test://relay"])
        );
        assert_eq!(
            invocations[1],
            serde_json::json!(["--", esm["relativeOpen"].as_str().unwrap()])
        );
        assert_eq!(
            invocations[2],
            serde_json::json!(["-R", "--", esm["relativeReveal"].as_str().unwrap()])
        );
        assert_eq!(
            invocations[3],
            serde_json::json!(["--", "/definitely-missing"])
        );
        assert_eq!(
            invocations[4],
            serde_json::json!(["-u", "dsh-vm4-no-handler://x"])
        );
        assert_eq!(
            invocations[5],
            serde_json::json!(["-u", "dsh-vm4-generic://x"])
        );
        assert_eq!(
            esm["trashInvocations"],
            serde_json::json!(["/tmp/vm4-trash-target", "/definitely-missing"])
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// Workstation validation for the real macOS helpers. This deliberately
    /// stays opt-in: success can touch the user Trash and showItemInFolder can
    /// open Finder. It uses only a temporary file and an invalid URL scheme.
    #[tokio::test]
    #[ignore = "uses real macOS open/osascript/Finder integration"]
    async fn electron_shell_live_macos_helpers_validate() {
        let dir = probe_dir("live");
        let trash_target = dir.join("trash-me.txt");
        let reveal_target = dir.join("reveal-me.txt");
        fs::write(&trash_target, "electron shell live probe").unwrap();
        fs::write(&reveal_target, "electron shell reveal probe").unwrap();
        let result_path = dir.join("live-result.json");
        let probe = r#"
import { shell } from 'electron';
import fs from 'node:fs';

const results = {};
async function rejectionText(promise) {
  try {
    await promise;
    return '<resolved>';
  } catch (error) {
    return error?.message ?? String(error);
  }
}
results.openPathMissing = await shell.openPath(__DIR_JSON__ + '/missing-file');
results.openExternalNoApplication = await rejectionText(
  shell.openExternal('dsh-vm4-definitely-unregistered-scheme://x'),
);
shell.showItemInFolder(__REVEAL_TARGET_JSON__);
await shell.trashItem(__TRASH_TARGET_JSON__);
results.trashTargetExists = fs.existsSync(__TRASH_TARGET_JSON__);
results.completed = true;
fs.writeFileSync(__RESULT_JSON__, JSON.stringify(results));
export const name = 'live-electron-shell-probe';
export function apply() {}
"#
        .replace("__DIR_JSON__", &js_string(&dir.to_string_lossy()))
        .replace(
            "__REVEAL_TARGET_JSON__",
            &js_string(&reveal_target.to_string_lossy()),
        )
        .replace(
            "__TRASH_TARGET_JSON__",
            &js_string(&trash_target.to_string_lossy()),
        )
        .replace(
            "__RESULT_JSON__",
            &js_string(&result_path.to_string_lossy()),
        );
        fs::write(dir.join("live-probe.mjs"), probe).unwrap();

        let bridge = NodeJsBridge::default();
        bridge
            .inspect_plugin(&dir.join("live-probe.mjs").to_string_lossy(), None)
            .await
            .unwrap();
        let result: Value = serde_json::from_slice(&fs::read(&result_path).unwrap()).unwrap();
        assert_eq!(result["openPathMissing"], "Failed to open path");
        assert_eq!(
            result["openExternalNoApplication"],
            "No application found to open URL"
        );
        assert_eq!(result["trashTargetExists"], false);
        assert_eq!(result["completed"], true);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod electron_ipc_tests {
    use super::*;
    use crate::js_bridge::JsPluginSpec;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn probe_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-electron-ipc-{label}-{ts}-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_probe(
        dir: &std::path::Path,
        name: &str,
        template: &str,
        result_path: &std::path::Path,
    ) -> PathBuf {
        let result_json = serde_json::to_string(&result_path.to_string_lossy()).unwrap();
        let source = template.replace("__RESULT_PATH_JSON__", &result_json);
        let path = dir.join(name);
        fs::write(&path, source).unwrap();
        path
    }

    /// The oracle desktop uses ipcMain/ipcRenderer only inside its shell and
    /// preloads; plugin hosts run in ELECTRON_RUN_AS_NODE mode with no real
    /// window pair. This probe proves the bridge's explicit virtual endpoint
    /// pair still implements the channel semantics production plugins use:
    /// invoke/handle, send/on/event.reply, sendSync, listener removal,
    /// duplicate/missing handler behavior, and structured-clone isolation.
    #[tokio::test]
    async fn electron_ipc_semantics_are_available_to_cjs_and_esm_plugins() {
        let dir = probe_dir("surface");
        let cjs_result = dir.join("cjs-result.json");
        let cjs_template = r#"
'use strict';
const { ipcMain, ipcRenderer } = require('electron');
const { writeFileSync } = require('node:fs');
module.exports = {
  name: 'cjs-electron-ipc-probe',
  async apply() {
    const results = {
      types: [typeof ipcMain.handle, typeof ipcMain.on, typeof ipcRenderer.invoke, typeof ipcRenderer.send, typeof ipcRenderer.on],
    };
    const input = { nested: { count: 1 } };
    ipcMain.handle('cjs-invoke', async (event, value) => {
      results.invokeEventSenderSend = typeof event.sender?.send;
      results.invokeEventHasReply = 'reply' in event;
      results.invokeEventSenderFrame = event.senderFrame;
      value.nested.count += 1;
      return { echo: value };
    });
    const invoked = await ipcRenderer.invoke('cjs-invoke', input);
    results.invokeCount = invoked.echo.nested.count;
    results.inputUnchanged = input.nested.count === 1;
    results.invokeInputIsClone = invoked.echo !== input;
    try { ipcMain.handle('cjs-invoke', () => {}); }
    catch (error) { results.duplicateMessage = error.message; }

    ipcMain.on('cjs-send', (event, value) => {
      results.mainEventHasReply = typeof event.reply;
      event.reply('cjs-reply', { echo: value });
    });
    results.reply = await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('reply timeout')), 1000);
      ipcRenderer.once('cjs-reply', (_event, value) => {
        clearTimeout(timer);
        resolve(value);
      });
      ipcRenderer.send('cjs-send', { count: 2 });
    });

    ipcMain.once('cjs-sync', (event, value) => {
      event.returnValue = { echo: value };
    });
    results.sync = ipcRenderer.sendSync('cjs-sync', { count: 3 });

    let removedCalls = 0;
    const removed = () => { removedCalls += 1; };
    ipcMain.on('cjs-removed', removed);
    ipcMain.off('cjs-removed', removed);
    ipcRenderer.send('cjs-removed', {});
    await new Promise((resolve) => setImmediate(resolve));
    results.removedCalls = removedCalls;

    try { ipcRenderer.send('cjs-uncloneable', () => {}); }
    catch (error) { results.uncloneableName = error.name; }

    ipcMain.removeHandler('cjs-invoke');
    try { await ipcRenderer.invoke('cjs-invoke', {}); }
    catch (error) { results.missingMessage = error.message; }

    writeFileSync(__RESULT_PATH_JSON__, JSON.stringify(results));
  },
};
"#;
        let cjs_probe = write_probe(&dir, "cjs-probe.cjs", cjs_template, &cjs_result);
        let bridge = NodeJsBridge::default();
        bridge
            .activate_plugin(
                &JsPluginSpec::new("cjs-electron-ipc-probe", cjs_probe.to_string_lossy()),
                &EvalScope::default(),
            )
            .await
            .unwrap();
        let cjs: Value = serde_json::from_slice(&fs::read(&cjs_result).unwrap()).unwrap();
        assert_eq!(
            cjs["types"],
            json!(["function", "function", "function", "function", "function"])
        );
        assert_eq!(cjs["invokeEventSenderSend"], json!("function"));
        assert_eq!(cjs["invokeEventHasReply"], json!(false));
        assert_eq!(cjs["invokeEventSenderFrame"], Value::Null);
        assert_eq!(cjs["invokeCount"], json!(2));
        assert_eq!(cjs["inputUnchanged"], json!(true));
        assert_eq!(cjs["invokeInputIsClone"], json!(true));
        assert_eq!(
            cjs["duplicateMessage"],
            json!("Attempted to register a second handler for 'cjs-invoke'")
        );
        assert_eq!(cjs["mainEventHasReply"], json!("function"));
        assert_eq!(cjs["reply"], json!({"echo": {"count": 2}}));
        assert_eq!(cjs["sync"], json!({"echo": {"count": 3}}));
        assert_eq!(cjs["removedCalls"], json!(0));
        assert_eq!(cjs["uncloneableName"], json!("DataCloneError"));
        assert_eq!(
            cjs["missingMessage"],
            json!("No handler registered for 'cjs-invoke'")
        );

        let esm_result = dir.join("esm-result.json");
        let esm_template = r#"
import electron, { ipcMain, ipcRenderer } from 'electron';
import { writeFileSync } from 'node:fs';
const results = {
  defaultMainSame: electron.ipcMain === ipcMain,
  defaultRendererSame: electron.ipcRenderer === ipcRenderer,
};
ipcMain.handle('esm-invoke', (_event, value) => value + 1);
results.invoke = await ipcRenderer.invoke('esm-invoke', 41);
writeFileSync(__RESULT_PATH_JSON__, JSON.stringify(results));
export const name = 'esm-electron-ipc-probe';
export function apply() {}
"#;
        let esm_probe = write_probe(&dir, "esm-probe.mjs", esm_template, &esm_result);
        let bridge = NodeJsBridge::default();
        let metadata = bridge
            .inspect_plugin(&esm_probe.to_string_lossy(), None)
            .await
            .unwrap();
        assert_eq!(metadata.resolved_name, "esm-electron-ipc-probe");
        let esm: Value = serde_json::from_slice(&fs::read(&esm_result).unwrap()).unwrap();
        assert_eq!(esm["defaultMainSame"], json!(true));
        assert_eq!(esm["defaultRendererSame"], json!(true));
        assert_eq!(esm["invoke"], json!(42));

        let _ = fs::remove_dir_all(&dir);
    }

    /// Parent/manual validation hook for the no-NVIDIA live lane requirement:
    /// IPC itself is local and deterministic, so there is no model-provider
    /// live test to run. This ignored production probe is useful when a parent
    /// wants an explicit end-to-end worker activation transcript on a host with
    /// a real Node installation and desktop-like environment variables.
    #[tokio::test]
    #[ignore = "manual parent validation probe; IPC has no NVIDIA/model dependency"]
    async fn electron_ipc_live_worker_activation_probe() {
        let dir = probe_dir("live");
        let result = dir.join("live-result.json");
        let template = r#"
'use strict';
const { ipcMain, ipcRenderer } = require('electron');
const { writeFileSync } = require('node:fs');
module.exports = { name: 'electron-ipc-live-probe', async apply() {
  ipcMain.handle('live', (_event, value) => value);
  writeFileSync(__RESULT_PATH_JSON__, JSON.stringify(await ipcRenderer.invoke('live', { live: true })));
} };
"#;
        let probe = write_probe(&dir, "live-probe.cjs", template, &result);
        let bridge = NodeJsBridge::default();
        bridge
            .activate_plugin(
                &JsPluginSpec::new("electron-ipc-live-probe", probe.to_string_lossy()),
                &EvalScope::default(),
            )
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(&fs::read(&result).unwrap()).unwrap();
        assert_eq!(value, json!({"live": true}));
        let _ = fs::remove_dir_all(&dir);
    }
}
