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
    JsLlmTopologyHandler, JsLogLevel, JsLogRecord, JsPluginMetadata, JsPluginSpec, JsToolExecFacts,
    JsToolInvocationHost, JsToolInvokeOutcome, JsWebIndexTapCapture, JsWebRouteCapture,
    JsWebRouteMirror, JsWebRouteRequest, JsWebRouteResponse, JsWebUpgradeSocketSink,
};
use base64::Engine as _;
use sha2::Digest as _;
use dsh_prelude::{
    async_trait,
    serde::{Deserialize, Serialize},
    serde_json::{self, Value, json},
    tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        process::{Child, ChildStdin, Command},
        sync::{Mutex, MutexGuard, oneshot},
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
    pub config_eval_anchor: Option<PathBuf>,
}

impl Default for NodeJsBridgeConfig {
    fn default() -> Self {
        Self {
            node_bin: PathBuf::from("node"),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            // V8 otherwise retains a large young generation in every mostly
            // idle plugin worker. Four MiB semi-spaces keep the worker's
            // footprint proportional to the plugin heap it really uses.
            node_args: vec!["--max-semi-space-size=4".into()],
            config_eval_anchor: None,
        }
    }
}

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

type PendingWebRoutes = Arc<std::sync::Mutex<Vec<JsWebRouteCapture>>>;
type PendingWebDisposals = Arc<std::sync::Mutex<Vec<String>>>;

/// Worker topology frames can race activation commit across the process
/// boundary. Keep a small replay log until the composition arms the mirror;
/// 512 is far above legitimate plugin route counts and bounds a malfunctioning
/// worker's native memory growth.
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

/// Tell every host-service owner the worker is gone. Owners release what they
/// hold for the worker idempotently, so the reaping caller and the reader's
/// end-of-stream may both report the same exit.
/// Worker-originated asynchronous notification frames (`ctx.emit`-plane
/// events and guard pushes such as `guard/lateViolation`). Receives the raw
/// notify payload object; delivery is best-effort on the reader task.
pub type JsNotifyHandler = Arc<dyn Fn(Value) + Send + Sync>;

fn notify_handlers_worker_exited(
    extra: &std::sync::Mutex<Vec<Arc<dyn JsHostServiceHandler>>>,
    primary: &std::sync::Mutex<Option<Arc<dyn JsHostServiceHandler>>>,
) {
    let mut handlers: Vec<Arc<dyn JsHostServiceHandler>> =
        extra.lock().map(|handlers| handlers.clone()).unwrap_or_default();
    if let Some(primary) = primary.lock().ok().and_then(|handler| handler.clone()) {
        handlers.push(primary);
    }
    for handler in handlers {
        handler.worker_exited();
    }
}

fn worker_script_error(error: std::io::Error) -> JsBridgeError {
    JsBridgeError::BridgeUnavailable {
        operation: "spawn_node_worker",
        reason: format!("could not write the private worker module: {error}"),
    }
}

fn cordis_cache_root() -> PathBuf {
    let home = std::env::var_os("DSH_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|home| PathBuf::from(home).join(".dsh"))
        })
        .unwrap_or_else(std::env::temp_dir);
    home.join("cache").join("cordis")
}

fn private_directory(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Materialize the worker below a content-addressed stable path. Node's
/// compile cache keys compiled files by path, so a random temporary name makes
/// every worker pay the same parse and compile cost again.
fn cached_worker_script(
    cache_root: &std::path::Path,
    worker_script: &str,
) -> std::io::Result<PathBuf> {
    let scripts = cache_root.join("worker-scripts");
    private_directory(&scripts)?;
    let digest = sha2::Sha256::digest(worker_script.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let script = scripts.join(format!("worker-{digest}.mjs"));
    if script.is_file() {
        return Ok(script);
    }
    static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);
    let temporary = scripts.join(format!(
        ".worker-{}-{}.mjs",
        std::process::id(),
        NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&temporary, worker_script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
    }
    match std::fs::rename(&temporary, &script) {
        Ok(()) => Ok(script),
        Err(_) if script.is_file() => {
            let _ = std::fs::remove_file(&temporary);
            Ok(script)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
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
    web_route_mirror: Arc<std::sync::Mutex<Option<(Arc<dyn JsWebRouteMirror>, Arc<dyn JsBridge>)>>>,
    pending_web_routes: PendingWebRoutes,
    pending_web_disposals: PendingWebDisposals,
    host_service_handler: Arc<std::sync::Mutex<Option<Arc<dyn JsHostServiceHandler>>>>,
    notify_handler: Arc<std::sync::Mutex<Option<JsNotifyHandler>>>,
    /// Prefix-scoped owners installed before boot settles (for example the
    /// `sessionPersistence/…` projection owner). Consulted ahead of the
    /// primary handler for worker service calls only.
    extra_host_service_handlers: Arc<std::sync::Mutex<Vec<Arc<dyn JsHostServiceHandler>>>>,
    /// Decides which Loader rows may mount without importing their module.
    activation_policy: Arc<std::sync::Mutex<Option<Arc<dyn super::JsActivationPolicy>>>>,
    /// Deferred rows by target id; stand-in callback ids route through them.
    lazy_targets: Arc<std::sync::Mutex<HashMap<String, Arc<dyn super::JsLazyTarget>>>>,
    upgrade_sockets: Arc<std::sync::Mutex<HashMap<String, Arc<dyn JsWebUpgradeSocketSink>>>>,
}

impl Default for NodeJsBridge {
    fn default() -> Self {
        Self::new(NodeJsBridgeConfig::default())
    }
}

impl NodeJsBridge {
    async fn deepseek_auth_snapshot(
        &self,
        route: Option<&Value>,
    ) -> Result<Option<Value>, JsBridgeError> {
        let owner = self
            .host_service_handler
            .lock()
            .expect("host service handler poisoned")
            .clone();
        match owner {
            Some(owner) => owner
                .call("deepseekAuth/snapshot", json!({ "route": route }))
                .await
                .map_err(|message| JsBridgeError::RuntimeTransport { message }),
            None => Ok(None),
        }
    }

    pub fn new(config: NodeJsBridgeConfig) -> Self {
        Self {
            config,
            worker: Mutex::new(None),
            next_id: AtomicU64::new(1),
            invocation_hosts: Arc::new(Mutex::new(HashMap::new())),
            approval_handler: Arc::new(std::sync::Mutex::new(None)),
            llm_topology_handler: Arc::new(std::sync::Mutex::new(None)),
            web_route_mirror: Arc::new(std::sync::Mutex::new(None)),
            pending_web_routes: Arc::new(std::sync::Mutex::new(Vec::new())),
            pending_web_disposals: Arc::new(std::sync::Mutex::new(Vec::new())),
            host_service_handler: Arc::new(std::sync::Mutex::new(None)),
            notify_handler: Arc::new(std::sync::Mutex::new(None)),
            extra_host_service_handlers: Arc::new(std::sync::Mutex::new(Vec::new())),
            activation_policy: Arc::new(std::sync::Mutex::new(None)),
            lazy_targets: Arc::new(std::sync::Mutex::new(HashMap::new())),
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

    /// Install the consumer of worker-originated notify frames. Composition
    /// wires it after boot; guard pushes (for example `guard/lateViolation`)
    /// must reach the lazy-recording invalidation rather than die in the
    /// reader task.
    pub fn set_notify_handler(&self, handler: Option<JsNotifyHandler>) {
        *self
            .notify_handler
            .lock()
            .expect("js notify handler poisoned") = handler;
    }

    /// Add a prefix-scoped owner for worker service calls. Unlike
    /// [`Self::set_host_service_handler`] it may be installed before boot
    /// settles, so rows calling the service during activation are answered.
    /// Owners return `Ok(None)` for operations they do not own.
    pub fn add_host_service_handler(&self, handler: Arc<dyn JsHostServiceHandler>) {
        self.extra_host_service_handlers
            .lock()
            .expect("js extra host service handlers poisoned")
            .push(handler);
    }

    /// Tell every host-service owner the worker is gone.
    fn notify_worker_exited(&self) {
        notify_handlers_worker_exited(
            &self.extra_host_service_handlers,
            &self.host_service_handler,
        );
    }

    /// The policy and the exact file `activate` would import for a row the
    /// policy may defer; `None` without a policy or for an eager row.
    async fn deferrable_entry(
        &self,
        specifier: &str,
        base_url: Option<&str>,
    ) -> Option<(Arc<dyn super::JsActivationPolicy>, PathBuf)> {
        let policy = self.activation_policy.lock().ok()?.clone()?;
        if !policy.may_defer(specifier) {
            return None;
        }
        tracing::debug!(specifier, "lazy-load probe: resolving the row's entry");
        let response = self
            .call_worker(
                "resolveEntry",
                json!({ "specifier": specifier, "baseUrl": base_url }),
            )
            .await
            .ok()?;
        if !response.ok {
            return None;
        }
        let path = PathBuf::from(response.result.get("path")?.as_str()?);
        Some((policy, path))
    }

    /// The live callback behind a deferred row's stand-in id, activating the
    /// row on first use; any other id is returned unchanged.
    async fn live_callback_id(&self, callback_id: &str) -> Result<String, JsBridgeError> {
        let Some((target, placeholder)) = super::parse_lazy_callback_id(callback_id) else {
            return Ok(callback_id.to_owned());
        };
        let handler = self
            .lazy_targets
            .lock()
            .ok()
            .and_then(|targets| targets.get(target).cloned())
            .ok_or_else(|| JsBridgeError::RuntimeTransport {
                message: format!("deferred row {target} is no longer mounted"),
            })?;
        handler.live_callback(placeholder).await
    }

    /// Install the policy [`JsBridge::inert_module`] consults; without one
    /// every row imports its module.
    pub fn set_activation_policy(&self, policy: Arc<dyn super::JsActivationPolicy>) {
        *self
            .activation_policy
            .lock()
            .expect("js activation policy poisoned") = Some(policy);
    }

    /// Activity of every registered lazy target for host cool/recycle
    /// decisions: `(target, activity)` pairs in no particular order.
    pub fn lazy_target_activity(&self) -> Vec<(String, super::JsLazyTargetActivity)> {
        self.lazy_targets
            .lock()
            .map(|targets| {
                targets
                    .iter()
                    .map(|(target, row)| (target.clone(), row.activity()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Invoke one worker-owned callback operation (for example
    /// `invokeAuthorizationFlow`) and return its result or error message.
    pub async fn invoke_worker_callback(
        &self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        let response = self
            .call_worker_with_timeout(method, params, timeout)
            .await
            .map_err(|error| error.to_string())?;
        if response.ok {
            Ok(response.result)
        } else {
            Err(response
                .error
                .map(|error| error.message)
                .unwrap_or_else(|| format!("{method} failed")))
        }
    }

    /// Call a worker function registered by a projection (see
    /// `registerWorkerFunction`). Returns the value, or the thrown error's
    /// message and optional `code`.
    pub async fn call_worker_function(
        &self,
        fn_id: &str,
        args: Vec<Value>,
        timeout: Option<Duration>,
    ) -> Result<Value, (String, Option<String>)> {
        let reply = self
            .invoke_worker_callback(
                "invokeWorkerFunction",
                json!({ "fnId": fn_id, "args": args }),
                timeout,
            )
            .await
            .map_err(|message| (message, None))?;
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(reply.get("value").cloned().unwrap_or(Value::Null));
        }
        Err((
            reply
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("worker function failed")
                .to_owned(),
            reply.get("code").and_then(Value::as_str).map(str::to_owned),
        ))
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
        let eval_anchor =
            serde_json::to_string(&self.config.config_eval_anchor).map_err(|error| {
                JsBridgeError::BridgeUnavailable {
                    operation: "spawn_node_worker",
                    reason: error.to_string(),
                }
            })?;
        let worker_script = WORKER_SCRIPT
            .replace("__DSH_ELECTRON_SHIM_SOURCE_JSON__", &shim_json)
            .replace("__DSH_CONFIG_EVAL_ANCHOR_JSON__", &eval_anchor);
        let cache_root = cordis_cache_root();
        let script = cached_worker_script(&cache_root, &worker_script).map_err(worker_script_error)?;
        if std::env::var_os("NODE_COMPILE_CACHE").is_none() {
            let compile_cache = cache_root.join("node-compile-cache");
            private_directory(&compile_cache).map_err(worker_script_error)?;
            cmd.env("NODE_COMPILE_CACHE", compile_cache);
        }
        cmd.args(&self.config.node_args)
            .arg(script.as_os_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Plugin console output is diagnostic product output in the oracle's
            // single process. stdout is the bridge protocol, so the worker
            // redirects console methods to stderr; forwarding that stream keeps
            // activation failures and plugin diagnostics visible instead of
            // silently discarding them. It must not be inherited: Node sets
            // O_NONBLOCK on a piped stderr, the flag is shared with this
            // process, and a later `eprintln!` here then panics with EAGAIN.
            .stderr(Stdio::piped())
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

        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| JsBridgeError::RuntimeTransport {
                message: "node worker stderr pipe unavailable".to_owned(),
            })?;
        // Ends at worker exit, when the pipe reaches end of file.
        tokio::spawn(async move {
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::stderr()).await;
        });

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let stdin = Arc::new(Mutex::new(stdin));
        let reader_stdin = stdin.clone();
        let reader_hosts = self.invocation_hosts.clone();
        let approval_handler = self.approval_handler.clone();
        let llm_topology_handler = self.llm_topology_handler.clone();
        let web_route_mirror = self.web_route_mirror.clone();
        let pending_web_routes = self.pending_web_routes.clone();
        let pending_web_disposals = self.pending_web_disposals.clone();
        let host_service_handler = self.host_service_handler.clone();
        let extra_host_service_handlers = self.extra_host_service_handlers.clone();
        let upgrade_sockets = self.upgrade_sockets.clone();
        let notify_handler = self.notify_handler.clone();
        let lazy_targets = self.lazy_targets.clone();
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
            // Worker exit invalidates every live lazy activation: the rows
            // return to their stand-ins and re-wake into the fresh worker on
            // next use instead of translating to dead callback ids.
            async fn reset_lazy_targets(
                targets: &Arc<std::sync::Mutex<HashMap<String, Arc<dyn super::JsLazyTarget>>>>,
            ) {
                let targets: Vec<Arc<dyn super::JsLazyTarget>> = targets
                    .lock()
                    .map(|targets| targets.values().cloned().collect())
                    .unwrap_or_default();
                for target in targets {
                    target.reset_for_worker_exit().await;
                }
            }
            let mut lines = BufReader::new(stdout);
            let mut line: Vec<u8> = Vec::new();
            let mut overlong = false;
            loop {
                let (take, newline) = {
                    match lines.fill_buf().await {
                        Ok(fill) if fill.is_empty() => {
                            // Worker exited or the pipe broke: release what the
                            // worker held host-side (an idle worker's death is
                            // otherwise noticed only at the next call), then
                            // fail every pending request so callers never hang.
                            notify_handlers_worker_exited(
                                &extra_host_service_handlers,
                                &host_service_handler,
                            );
                            reset_lazy_targets(&lazy_targets).await;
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
                            notify_handlers_worker_exited(
                                &extra_host_service_handlers,
                                &host_service_handler,
                            );
                            reset_lazy_targets(&lazy_targets).await;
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
                    tokio::spawn(async move {
                        answer_host_invoke(frame, hosts, stdin).await;
                    });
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
                    let web_mirror = web_route_mirror
                        .lock()
                        .expect("js web route mirror poisoned")
                        .clone();
                    let primary_host_handler = host_service_handler
                        .lock()
                        .expect("js host service handler poisoned")
                        .clone();
                    let host_handler = chain_host_service_handlers(
                        extra_host_service_handlers
                            .lock()
                            .expect("js extra host service handlers poisoned")
                            .clone(),
                        primary_host_handler,
                    );
                    let stdin = reader_stdin.clone();
                    let pending_routes = pending_web_routes.clone();
                    let pending_disposals = pending_web_disposals.clone();
                    let upgrade_sockets = upgrade_sockets.clone();
                    tokio::spawn(async move {
                        answer_service_call(
                            frame,
                            handler,
                            llm_handler,
                            web_mirror,
                            pending_routes,
                            pending_disposals,
                            host_handler,
                            upgrade_sockets,
                            stdin,
                        )
                        .await;
                    });
                    continue;
                }
                if let Some(notify) = frame.get("notify") {
                    // Asynchronous worker-originated events (`ctx.emit` in
                    // plugin code) and guard pushes. Delivered to the
                    // installed consumer — the lazy-recording invalidation
                    // owns `guard/lateViolation`; the wider event plane is a
                    // separate interop lane.
                    tracing::debug!(frame = %frame, "cordis js worker event");
                    let consumer = notify_handler
                        .lock()
                        .expect("js notify handler poisoned")
                        .clone();
                    if let Some(consumer) = consumer {
                        consumer(notify.clone());
                    }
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
        timeout: impl Into<Option<Duration>>,
    ) -> Result<WorkerResponse, JsBridgeError> {
        let mut guard = self.worker.lock().await;
        if guard.is_none() {
            *guard = Some(self.spawn_worker()?);
        }
        self.call_running_worker(guard, method, params, timeout.into())
            .await
    }

    async fn call_running_worker(
        &self,
        mut guard: MutexGuard<'_, Option<WorkerProcess>>,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<WorkerResponse, JsBridgeError> {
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
                drop(guard);
                self.notify_worker_exited();
            }
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("node worker write error during {method}: {err}"),
            });
        }

        let received = match timeout {
            Some(timeout) => time::timeout(timeout, receiver).await.map_err(|_| timeout),
            None => Ok(receiver.await),
        };
        let frame = match received {
            Ok(Ok(frame)) => frame,
            Ok(Err(_)) => {
                // Reader task died — the worker exited underneath us.
                let mut guard = self.worker.lock().await;
                if let Some(mut dead) = guard.take() {
                    dead.kill().await;
                    drop(guard);
                    self.notify_worker_exited();
                }
                return Err(JsBridgeError::RuntimeTransport {
                    message: format!("node worker exited during {method}"),
                });
            }
            Err(timeout) => {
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
    /// Name and code of a thrown `HarnessError`.
    #[serde(default)]
    harness: Option<(String, String)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireScope<'a> {
    env: &'a BTreeMap<String, String>,
    cwd: Option<String>,
    dsh_home: Option<String>,
    services: &'a BTreeMap<String, Value>,
    service_names: &'a [String],
    isolation_realms: &'a BTreeMap<String, String>,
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
            isolation_realms: &scope.isolation_realms,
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
    other_effects: Option<usize>,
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
    #[serde(default)]
    agent_preset_captures: Vec<Value>,
    #[serde(default)]
    guard_verdict: Option<crate::js_bridge::JsGuardVerdict>,
    #[serde(default)]
    capture_order: Vec<crate::js_bridge::JsCaptureOrderEntry>,
    #[serde(default)]
    listener_records: Vec<crate::js_bridge::JsListenerRecord>,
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
    fn add_host_service_handler(&self, handler: Arc<dyn JsHostServiceHandler>) {
        NodeJsBridge::add_host_service_handler(self, handler);
    }

    fn backend_name(&self) -> &'static str {
        "node-subprocess-v1"
    }

    fn set_llm_topology_handler(&self, handler: Option<Arc<dyn JsLlmTopologyHandler>>) {
        *self
            .llm_topology_handler
            .lock()
            .expect("js llm topology handler poisoned") = handler;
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

    async fn push_event(&self, name: &str, args: Value) {
        NodeJsBridge::push_event(self, name, args).await;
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
                harness: None,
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

    async fn inert_module(
        &self,
        specifier: &str,
        base_url: Option<&str>,
    ) -> Option<JsPluginMetadata> {
        let (policy, path) = self.deferrable_entry(specifier, base_url).await?;
        let name = policy.inert(&path)?;
        Some(JsPluginMetadata {
            specifier: specifier.to_owned(),
            resolved_name: name.unwrap_or_else(|| specifier.to_owned()),
            declared_inject: Vec::new(),
            has_default_export: false,
        })
    }

    async fn lazy_module(
        &self,
        row: &str,
        specifier: &str,
        base_url: Option<&str>,
        config: &Value,
    ) -> Option<super::JsLazyModule> {
        let policy = self.activation_policy.lock().ok()?.clone()?;
        if !policy.has_snapshot(row) {
            return None;
        }
        let (policy, path) = self.deferrable_entry(specifier, base_url).await?;
        let key = policy.lazy_key(&path, row, specifier, config)?;
        let snapshot = policy.load_snapshot(&key)?;
        Some(super::JsLazyModule { key, snapshot })
    }

    async fn record_lazy(
        &self,
        row: &str,
        specifier: &str,
        base_url: Option<&str>,
        config: &Value,
        activation: &JsActivation,
    ) {
        let Some(snapshot) = super::lazy_snapshot_of(activation) else {
            return;
        };
        let Some((policy, path)) = self.deferrable_entry(specifier, base_url).await else {
            return;
        };
        if let Some(key) = policy.lazy_key(&path, row, specifier, config) {
            policy.store_snapshot(&key, &snapshot);
        }
    }

    fn promote_lazy(&self, key: &str) {
        let policy = self.activation_policy.lock().ok().and_then(|policy| policy.clone());
        if let Some(policy) = policy {
            policy.promote(key);
        }
    }

    fn register_lazy_target(&self, target: &str, handler: Arc<dyn super::JsLazyTarget>) {
        if let Ok(mut targets) = self.lazy_targets.lock() {
            targets.insert(target.to_owned(), handler);
        }
    }

    fn unregister_lazy_target(&self, target: &str) {
        if let Ok(mut targets) = self.lazy_targets.lock() {
            targets.remove(target);
        }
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
        // Plugin preparation owns its own deadlines; the oracle loader has no separate activation timeout.
        let response = self
            .call_worker_with_timeout(
                "activate",
                json!({
                    "activationId": activation_id,
                    "id": spec.id,
                    "specifier": spec.specifier,
                    "baseUrl": spec.base_url,
                    "config": spec.config,
                    "inject": spec.inject,
                    "scope": WireScope::from(scope),
                }),
                None,
            )
            .await?;

        if !response.ok {
            let err = response.error.unwrap_or(WorkerError {
                kind: "apply".to_owned(),
                message: "unknown plugin activation failure".to_owned(),
                stack: None,
                specifier: Some(spec.specifier.clone()),
                harness: None,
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
            other_effects: parsed.other_effects,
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
            agent_preset_captures: parsed.agent_preset_captures,
            guard_verdict: parsed.guard_verdict,
            capture_order: parsed.capture_order,
            listener_records: parsed.listener_records,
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

    async fn unavailable_agent_tools(
        &self,
        agent_id: &str,
        routing_key: Option<u64>,
        model_selection: Value,
        session: crate::js_bridge::JsSessionSuffix,
    ) -> Result<Vec<String>, JsBridgeError> {
        let deepseek_auth = self
            .deepseek_auth_snapshot(model_selection.get("provider"))
            .await?;
        let response = self
            .call_worker(
                "resolveAgentTools",
                json!({
                    "agentId": agent_id,
                    "routingKey": routing_key,
                    "modelSelection": model_selection,
                    "deepseekAuth": deepseek_auth,
                    "session": session,
                }),
            )
            .await?;
        if !response.ok {
            return Err(JsBridgeError::RuntimeTransport {
                message: response.error.map_or_else(
                    || "agent tool readiness check failed".to_owned(),
                    |error| error.message,
                ),
            });
        }
        serde_json::from_value(response.result).map_err(|error| JsBridgeError::RuntimeTransport {
            message: format!("malformed agent tool readiness response: {error}"),
        })
    }

    async fn invoke_waterfall(
        &self,
        invocation_id: &str,
        name: &str,
        input: Value,
        fallback: Value,
    ) -> Result<Value, JsBridgeError> {
        let response = self
            .call_worker_with_timeout(
                "invokeWaterfall",
                json!({
                    "invocationId": invocation_id,
                    "name": name,
                    "input": input,
                    "fallback": fallback,
                }),
                Duration::from_secs(120),
            )
            .await?;
        if !response.ok {
            return Err(JsBridgeError::RuntimeTransport {
                message: response.error.map_or_else(
                    || "worker waterfall invocation failed".to_owned(),
                    |error| error.message,
                ),
            });
        }
        // The worker fallback is `undefined` when no listener decides, which
        // serializes to null on the wire — exactly the chain-final value the
        // trait contracts for.
        Ok(response.result)
    }

    async fn invoke_agent_pre_step(
        &self,
        invocation: crate::js_bridge::JsPreStepInvocation,
        host: Arc<dyn JsToolInvocationHost>,
    ) -> Result<crate::js_bridge::JsPreStepOutcome, JsBridgeError> {
        let owner = self
            .host_service_handler
            .lock()
            .expect("host service handler poisoned")
            .clone();
        let native_runtime_contexts = match owner {
            Some(owner) => owner
                .call(
                    "permissions/runtimeContexts",
                    json!({
                        "agentId": invocation.agent_id,
                        "scopeKey": invocation.scope_key,
                    }),
                )
                .await
                .map_err(|message| JsBridgeError::RuntimeTransport { message })?,
            None => None,
        };
        let invocation_id = format!("pre-step-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        self.invocation_hosts
            .lock()
            .await
            .insert(invocation_id.clone(), host);
        let response = self
            .call_worker_with_timeout(
                "invokePreStep",
                json!({
                    "invocationId": invocation_id,
                    "agentId": invocation.agent_id,
                    "sessionCwd": invocation.session_cwd,
                    "parentSessionId": invocation.parent_session_id,
                    "delegationDepth": invocation.delegation_depth,
                    "nextStepInbox": invocation.next_step_inbox,
                    "turn": invocation.turn,
                    "step": invocation.step,
                    "modelSelection": invocation.model_selection,
                    "messages": invocation.messages,
                    "fallbackMessages": invocation.fallback_messages,
                    "nativeRuntimeContexts": native_runtime_contexts,
                    "sessionEvents": invocation.session_events,
                    "inheritedEventCount": invocation.inherited_event_count,
                    "routingKey": invocation.routing_key,
                    "runtimeContextOnly": invocation.runtime_context_only,
                }),
                Duration::from_secs(120),
            )
            .await;
        self.invocation_hosts.lock().await.remove(&invocation_id);
        let response = response?;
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

    async fn set_web_app_url(&self, url: &str) -> Result<(), JsBridgeError> {
        let response = self
            .call_worker("setWebAppUrl", json!({ "url": url }))
            .await?;
        if !response.ok {
            return Err(JsBridgeError::RuntimeTransport {
                message: response.error.map_or_else(
                    || "Web App URL projection failed".to_owned(),
                    |error| error.message,
                ),
            });
        }
        Ok(())
    }

    async fn invoke_tool(
        &self,
        callback_id: &str,
        invocation_id: &str,
        args: Value,
        facts: JsToolExecFacts,
        host: Option<Arc<dyn JsToolInvocationHost>>,
    ) -> Result<JsToolInvokeOutcome, JsBridgeError> {
        let live = self.live_callback_id(callback_id).await?;
        let callback_id = live.as_str();
        let deepseek_auth = self
            .deepseek_auth_snapshot(
                facts
                    .agent
                    .as_ref()
                    .and_then(|agent| agent.pointer("/session/requestContext/provider")),
            )
            .await?;
        let policy_owner = self
            .host_service_handler
            .lock()
            .expect("host service handler poisoned")
            .clone();
        let sandbox_policy = if let Some(owner) = policy_owner {
            let agent = facts.agent.as_ref();
            owner
                .call(
                    "sandboxPolicy/toolSnapshot",
                    json!({
                        "agentId": agent.and_then(|agent| agent.get("id")),
                        "scopeKey": agent.and_then(|agent| agent.get("scopeKey")),
                    }),
                )
                .await
                .ok()
                .flatten()
        } else {
            None
        };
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
                    "sandboxPolicy": sandbox_policy,
                    "deepseekAuth": deepseek_auth,
                }),
                // A tool may wait for the user for any length of time. The
                // caller ends the call with `abort_invocation`.
                None,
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
                harness: None,
            });
            return Err(JsBridgeError::CallbackFailed {
                message: err.message,
                identity: err.harness,
            });
        }

        serde_json::from_value::<JsToolInvokeOutcome>(response.result).map_err(|err| {
            JsBridgeError::RuntimeTransport {
                message: format!("malformed invoke response: {err}"),
            }
        })
    }

    async fn invoke_cordis_inspect(
        &self,
        invocation_id: &str,
        request: Value,
    ) -> Result<Value, JsBridgeError> {
        let response = self
            .call_worker_with_timeout(
                "invokeCordisInspect",
                json!({ "invocationId": invocation_id, "request": request }),
                Duration::from_secs(120),
            )
            .await?;
        if !response.ok {
            return Err(JsBridgeError::RuntimeTransport {
                message: response
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "Cordis inspection failed".to_owned()),
            });
        }
        Ok(response.result)
    }

    async fn invoke_command(
        &self,
        callback_id: &str,
        invocation_id: &str,
        facts: JsCommandInvocationFacts,
    ) -> Result<Value, JsBridgeError> {
        let live = self.live_callback_id(callback_id).await?;
        let callback_id = live.as_str();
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
                harness: None,
            });
            return Err(JsBridgeError::CallbackFailed {
                message: err.message,
                identity: err.harness,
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
                harness: None,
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
                harness: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("web upgrade invocation failed: {}", err.message),
            });
        }
        Ok(())
    }

    async fn collect_desktop_index_injections(
        &self,
        peer_id: &str,
    ) -> Result<Vec<Value>, JsBridgeError> {
        let guard = self.worker.lock().await;
        if guard.is_none() {
            return Ok(Vec::new());
        }
        let response = self
            .call_running_worker(
                guard,
                "collectDesktopIndexInjections",
                json!({ "id": peer_id }),
                Some(self.config.request_timeout),
            )
            .await?;
        if !response.ok {
            return Err(JsBridgeError::RuntimeTransport {
                message: response.error.map_or_else(
                    || "desktop index injection failed".to_owned(),
                    |error| error.message,
                ),
            });
        }
        serde_json::from_value(response.result).map_err(|error| JsBridgeError::RuntimeTransport {
            message: format!("malformed desktop index injections: {error}"),
        })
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
                harness: None,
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
        let live = self.live_callback_id(callback_id).await?;
        let callback_id = live.as_str();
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
                harness: None,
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

    async fn project_tool_meta(
        &self,
        callback_id: &str,
        args: Value,
        value: Value,
    ) -> Result<Value, JsBridgeError> {
        let live = self.live_callback_id(callback_id).await?;
        let callback_id = live.as_str();
        let response = self
            .call_worker(
                "invoke",
                json!({
                    "callbackId": callback_id,
                    "kind": "presentationMeta",
                    "args": args,
                    "value": value,
                }),
            )
            .await?;
        if response.ok {
            Ok(response.result)
        } else {
            Err(JsBridgeError::RuntimeTransport {
                message: response
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "unknown tool metadata projection failure".to_owned()),
            })
        }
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
                harness: None,
            });
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("llm adapter {operation} failed: {}", err.message),
            });
        }
        Ok(response.result)
    }

    async fn invoke_model_fetch(
        &self,
        operation: &str,
        payload: Value,
    ) -> Result<Value, JsBridgeError> {
        // A worker that never started has no `llm/stream` listener; do not
        // start one for a model call.
        if operation == "begin" && self.worker.lock().await.is_none() {
            return Ok(json!({ "passthrough": true }));
        }
        let timeout = match operation {
            "next" | "send" => Duration::from_secs(24 * 60 * 60),
            "close" => Duration::from_secs(5),
            _ => Duration::from_secs(300),
        };
        let response = self
            .call_worker_with_timeout(
                "modelFetch",
                json!({ "operation": operation, "payload": payload }),
                timeout,
            )
            .await?;
        if !response.ok {
            let message = response
                .error
                .map(|error| error.message)
                .unwrap_or_else(|| "unknown model fetch failure".to_owned());
            return Err(JsBridgeError::RuntimeTransport {
                message: format!("model fetch {operation} failed: {message}"),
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
            self.notify_worker_exited();
        }
        Ok(())
    }
}

async fn answer_host_invoke(
    frame: Value,
    hosts: Arc<Mutex<HashMap<String, Arc<dyn JsToolInvocationHost>>>>,
    stdin: Arc<Mutex<ChildStdin>>,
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
                Some(host) => host.invoke_service(&service, &method, args).await,
                None => Err(format!(
                    "tool invocation host unavailable for {invocation_id}"
                )),
            }
        }
        _ => Err("malformed host invocation frame".to_owned()),
    };
    let Some(request_id) = request_id else {
        return;
    };
    let response = match outcome {
        Ok(result) => {
            json!({ "hostResult": { "requestId": request_id, "ok": true, "result": result } })
        }
        Err(error) => {
            json!({ "hostResult": { "requestId": request_id, "ok": false, "error": error } })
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

/// Worker service-call owner consulting prefix-scoped owners first, then the
/// primary owner; the first owner that claims the operation answers it.
struct ChainedHostServiceHandler(Vec<Arc<dyn JsHostServiceHandler>>);

#[async_trait]
impl JsHostServiceHandler for ChainedHostServiceHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        for owner in &self.0 {
            if let Some(result) = owner.call(service, params.clone()).await? {
                return Ok(Some(result));
            }
        }
        Ok(None)
    }
}

fn chain_host_service_handlers(
    mut extras: Vec<Arc<dyn JsHostServiceHandler>>,
    primary: Option<Arc<dyn JsHostServiceHandler>>,
) -> Option<Arc<dyn JsHostServiceHandler>> {
    if extras.is_empty() {
        return primary;
    }
    extras.extend(primary);
    Some(Arc::new(ChainedHostServiceHandler(extras)))
}

async fn answer_service_call(
    frame: Value,
    handler: Option<Arc<dyn JsApprovalHandler>>,
    llm_handler: Option<Arc<dyn JsLlmTopologyHandler>>,
    web_mirror: Option<(Arc<dyn JsWebRouteMirror>, Arc<dyn JsBridge>)>,
    pending_web_routes: PendingWebRoutes,
    pending_web_disposals: PendingWebDisposals,
    host_handler: Option<Arc<dyn JsHostServiceHandler>>,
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
            let outcome = match &host_handler {
                Some(host) => host.call(&service, params).await,
                None => Ok(None),
            };
            match outcome {
                Ok(Some(result)) => {
                    json!({"serviceCall": call_id, "ok": true, "result": result})
                }
                Ok(None) => {
                    json!({"serviceCall": call_id, "ok": false, "error": {"message": format!("unknown worker service call {service}")}})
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
        harness: None,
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
import { AsyncLocalStorage, createHook } from 'node:async_hooks';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { Duplex, Readable } from 'node:stream';
import { spawn as nodeSpawn } from 'node:child_process';

const configEvalAnchor = __DSH_CONFIG_EVAL_ANCHOR_JSON__;

const writeRaw = process.stdout.write.bind(process.stdout);

const writeErr = (...args) => {
  try {
    process.stderr.write(args.map((a) => {
      if (typeof a === 'string') return a;
      if (!(a instanceof Error)) return JSON.stringify(a);
      return [a, ...(a.errors ?? [])].map((error) => error?.stack ?? String(error)).join('\n');
    }).join(' ') + '\n');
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

// ---------------------------------------------------------------------------
// Guard fs interception (advisor audit part 3). Monkeypatching cannot work —
// named imports of builtins snapshot their bindings — so the interception
// lives in the module loader: bare fs specifiers resolve to shim modules
// whose read methods run the guard check before delegating. The shims import
// the real fs through the same hooks; the parentURL exemption breaks the
// recursion. Sync reads leave no async_hooks trace at all, and even async
// reads complete before settle — this is the only interception point that
// sees them.
// ---------------------------------------------------------------------------
const GUARD_FS_SHIM_METHODS = [
  'readFileSync', 'readdirSync', 'existsSync', 'statSync', 'lstatSync', 'realpathSync', 'accessSync',
  'readFile', 'readdir', 'stat', 'lstat', 'realpath', 'access',
];
const GUARD_FS_PROMISES_METHODS = ['readFile', 'readdir', 'stat', 'lstat', 'realpath', 'access'];

// Shared preamble both shims use: descriptor-faithful wrapping. The guard
// must be invisible beyond the path check — fs consumers rely on own
// properties (realpathSync.native, promisify.custom), non-enumerable
// constants (F_OK and friends), function name/length, and the module
// object’s prototype. Anything less breaks real plugins (dsh-fs-sandbox
// failed activation when .native vanished), and a guard that breaks
// activation is worse than no guard.
const GUARD_FS_WRAP_HELPER = `
function __dshWrapFsMethod(real, name, check, seen) {
  if (seen.has(real)) return seen.get(real);
  const wrapped = function (...args) { check(args[0]); return real.apply(this, args); };
  seen.set(real, wrapped);
  for (const key of Reflect.ownKeys(real)) {
    if (key === 'length' || key === 'name' || key === 'arguments' || key === 'caller' || key === 'prototype') continue;
    const desc = Object.getOwnPropertyDescriptor(real, key);
    if (!desc) continue;
    if (typeof desc.value === 'function') desc.value = __dshWrapFsMethod(desc.value, key, check, seen);
    Object.defineProperty(wrapped, key, desc);
  }
  try {
    Object.defineProperty(wrapped, 'name', { value: name, configurable: true });
    Object.defineProperty(wrapped, 'length', { value: real.length, configurable: true });
  } catch { /* display-only */ }
  return wrapped;
}
function __dshCloneFsModule(realFs, methods, check) {
  const clone = Object.create(Object.getPrototypeOf(realFs));
  Object.defineProperties(clone, Object.getOwnPropertyDescriptors(realFs));
  const seen = new Map();
  for (const method of methods) {
    const desc = Object.getOwnPropertyDescriptor(realFs, method);
    if (desc && typeof desc.value === 'function') {
      Object.defineProperty(clone, method, { ...desc, value: __dshWrapFsMethod(desc.value, method, check, seen) });
    }
  }
  return clone;
}
`;

function buildFsGuardShimSource(methods, spec) {
  const lines = [
    `import realFs, * as ns from ${JSON.stringify(spec)};`,
    'const check = globalThis.__dshGuardFsCheck ?? (() => undefined);',
    GUARD_FS_WRAP_HELPER,
    `export * from ${JSON.stringify(spec)};`,
    'const seen = new Map();',
  ];
  for (const method of methods) {
    lines.push(`export function ${method}(...args) { check(args[0]); return ns.${method}(...args); }`);
    // Own properties of the original travel onto the wrapper, function-valued
    // ones (.native, promisify.custom) wrapped so the check still runs.
    lines.push(`for (const key of Reflect.ownKeys(ns.${method})) { if (key === 'length' || key === 'name' || key === 'arguments' || key === 'caller') continue; const desc = Object.getOwnPropertyDescriptor(ns.${method}, key); if (!desc) continue; if (typeof desc.value === 'function') desc.value = (...args) => { check(args[0]); return Object.getOwnPropertyDescriptor(ns.${method}, key).value(...args); }; try { Object.defineProperty(${method}, key, desc); } catch { /* non-configurable */ } }`);
  }
  // The default export is a descriptor-faithful clone of the real module
  // object with the guarded methods replaced — constants, prototype, and
  // non-enumerables intact.
  lines.push(`export default __dshCloneFsModule(realFs, ${JSON.stringify(methods)}, check);`);
  return lines.join('\n') + '\n';
}

let cjsShimFsPath;
let cjsShimPromisesFsPath;
function installFsGuard() {
  let fsShimHref;
  let promisesShimHref;
  try {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dsh-fs-guard-'));
    const fsShimPath = path.join(dir, 'fs-guard.mjs');
    const promisesShimPath = path.join(dir, 'fs-promises-guard.mjs');
    fs.writeFileSync(fsShimPath, buildFsGuardShimSource(GUARD_FS_SHIM_METHODS, 'node:fs'), { mode: 0o600 });
    fs.writeFileSync(promisesShimPath, buildFsGuardShimSource(GUARD_FS_PROMISES_METHODS, 'node:fs/promises'), { mode: 0o600 });
    process.once('exit', () => {
      try { fs.rmSync(dir, { recursive: true, force: true }); } catch {
        // Best-effort shutdown cleanup, same contract as the electron shim.
      }
    });
    fsShimHref = pathToFileURL(fsShimPath).href;
    promisesShimHref = pathToFileURL(promisesShimPath).href;
    // CJS consumers cannot use the ESM shims; they get a wrapper module whose
    // read methods run the same check. The _load patch passes the wrapper's
    // own require of the real fs through by parent filename, breaking the
    // recursion exactly as the ESM parentURL exemption does.
    const cjsShimPath = path.join(dir, 'fs-guard.cjs');
    const cjsPromisesShimPath = path.join(dir, 'fs-promises-guard.cjs');
    fs.writeFileSync(cjsShimPath, [
      "const realFs = require('node:fs');",
      'const check = globalThis.__dshGuardFsCheck ?? (() => undefined);',
      GUARD_FS_WRAP_HELPER,
      `module.exports = __dshCloneFsModule(realFs, ${JSON.stringify(GUARD_FS_SHIM_METHODS)}, check);`,
      '',
    ].join('\n'), { mode: 0o600 });
    // require('fs/promises') is its own module in CJS — without a redirect it
    // slips past the guard entirely.
    fs.writeFileSync(cjsPromisesShimPath, [
      "const realPromises = require('node:fs/promises');",
      'const check = globalThis.__dshGuardFsCheck ?? (() => undefined);',
      GUARD_FS_WRAP_HELPER,
      `module.exports = __dshCloneFsModule(realPromises, ${JSON.stringify(GUARD_FS_PROMISES_METHODS)}, check);`,
      '',
    ].join('\n'), { mode: 0o600 });
    // macOS symlinks /tmp to /private/tmp, so the parent filename the loader
    // reports is the realpath — comparing against the written path would
    // miss and recurse into the half-built wrapper.
    try {
      cjsShimFsPath = fs.realpathSync(cjsShimPath);
    } catch {
      cjsShimFsPath = cjsShimPath;
    }
    try {
      cjsShimPromisesFsPath = fs.realpathSync(cjsPromisesShimPath);
    } catch {
      cjsShimPromisesFsPath = cjsPromisesShimPath;
    }
  } catch (error) {
    writeErr('dsh: fs guard shim materialization failed:', error?.message ?? error);
    return;
  }
  try {
    if (typeof NodeModuleApi.registerHooks === 'function') {
      NodeModuleApi.registerHooks({
        resolve(specifier, context, next) {
          // The shim's own import of the real module must pass through, or
          // the redirect recurses forever.
          if ((specifier === 'fs' || specifier === 'node:fs') && context.parentURL !== fsShimHref) {
            return { url: fsShimHref, shortCircuit: true };
          }
          if ((specifier === 'fs/promises' || specifier === 'node:fs/promises')
            && context.parentURL !== fsShimHref && context.parentURL !== promisesShimHref) {
            return { url: promisesShimHref, shortCircuit: true };
          }
          return next(specifier, context);
        },
      });
    }
  } catch (error) {
    writeErr('dsh: fs guard ESM hooks unavailable:', error?.message ?? error);
  }
  // Chain after whatever _load patches exist (the electron shim's, when
  // present); delegation preserves them.
  const priorLoad = NodeModule._load;
  NodeModule._load = function (request, parent, isMain) {
    const shimParents = new Set([cjsShimFsPath, cjsShimPromisesFsPath]);
    if ((request === 'fs' || request === 'node:fs') && cjsShimFsPath !== undefined) {
      if (!parent || !shimParents.has(parent.filename)) {
        return priorLoad.call(this, cjsShimFsPath, parent, isMain);
      }
    }
    if ((request === 'fs/promises' || request === 'node:fs/promises') && cjsShimPromisesFsPath !== undefined) {
      if (!parent || !shimParents.has(parent.filename)) {
        return priorLoad.call(this, cjsShimPromisesFsPath, parent, isMain);
      }
    }
    return priorLoad.call(this, request, parent, isMain);
  };
}

installFsGuard();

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
const presetScopeContext = Symbol('presetScopeContext');
const presetScopes = new Map();

function presetScopeOf(ctx) {
  return ctx?.[presetScopeContext];
}

function retainPresetScope(key, activation) {
  if (key === undefined) return undefined;
  let scope = presetScopes.get(key);
  if (scope === undefined) {
    scope = { key, users: 0, services: new Map(), isolatedServices: new Map(), oracleKey: {} };
    presetScopes.set(key, scope);
  }
  scope.users++;
  activation.disposers.push(() => {
    if (--scope.users === 0) presetScopes.delete(key);
  });
  return scope;
}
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
const CORDIS_TRACKER_SYMBOL = Symbol.for('cordis.tracker');

function tracePresetService(ctx, value) {
  const property = value?.[CORDIS_TRACKER_SYMBOL]?.property;
  if (!property) return value;
  return new Proxy(value, {
    get(target, prop, receiver) {
      return prop === property ? ctx : Reflect.get(target, prop, receiver);
    },
  });
}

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

function scopedLabelStore(registry, label) {
  let store = registry.get(label);
  if (!store) {
    store = new Map();
    registry.set(label, store);
  }
  return store;
}

function scopedServiceStore(ctx, name, create = false) {
  const label = isolationLabel(ctx, name, create);
  const rootLabel = getWorkerRootContext()[CORDIS_ISOLATE_SYMBOL][name];
  if (hasIsolationBoundary(ctx, name) || label !== rootLabel) {
    if (label === undefined) return undefined;
    const registry = presetScopeOf(ctx)?.isolatedServices ?? scopedServiceRegistry;
    return create ? scopedLabelStore(registry, label) : registry.get(label);
  }
  return presetScopeOf(ctx)?.services;
}

function serviceForCaller(ctx, name, value) {
  if (name !== 'skills' || !value?.[Symbol.for('cordis.tracker')]) return value;
  const scope = presetScopeOf(ctx);
  if (scope === undefined) return value;
  return new Proxy(value, {
    get(target, prop, receiver) {
      if (prop === 'ctx') return ctx;
      const member = Reflect.get(target, prop, receiver);
      if (typeof member !== 'function' || !['list', 'snapshot', 'get'].includes(prop)) return member;
      return (...args) => {
        const offset = prop === 'get' ? 1 : 0;
        const options = args[offset] ?? {};
        const subject = options.scope;
        const key = subject && 'routingKey' in subject
          ? presetScopes.get(subject.routingKey)?.oracleKey
          : subject ?? scope.oracleKey;
        args[offset] = { ...options, scope: key };
        return Reflect.apply(member, receiver, args);
      };
    },
  });
}

function serviceRecordInScope(ctx, name) {
  const scoped = scopedServiceStore(ctx, name)?.get(name);
  if (scoped) return { present: true, value: scoped.value, scoped: true };
  if (hasIsolationBoundary(ctx, name)) return { present: false, value: undefined, scoped: true };
  if (serviceOwners.has(name)) return { present: true, value: serviceRegistry[name], scoped: false };
  return { present: false, value: undefined, scoped: false };
}

// Flag-by-default service interception (advisor audit part 1): a deny-list
// fails open, so every service method a plugin reaches during apply notes a
// violation unless the exact surface is replay-safe. Replay-safe means the
// stand-in machinery can serve the registration from data: tools, commands
// and static prompt sections — the SERVICE_MAP surfaces. Allow-listed calls
// run inside a suppression scope so their internal follow-on service calls
// do not flag; plugin code they callback into synchronously is the accepted
// blind spot, not the reverse.
const GUARD_ALLOWED_SERVICE_CALLS = new Set([
  'tools.register',
  'commands.register',
  'systemPrompt.section',
]);
// Logging during apply is replay-safe: the lines surface at wake instead of
// boot, an accepted observability difference — without this exemption the
// near-universal loaded-log idiom would collapse the asleep tier.
function guardServiceCallAllowed(surface) {
  return GUARD_ALLOWED_SERVICE_CALLS.has(surface) || surface.startsWith('logger.');
}
const serviceCallSuppression = new AsyncLocalStorage();
const guardWrappedServices = new WeakMap();

function guardWrapService(name, service) {
  if (!service || (typeof service !== 'object' && typeof service !== 'function')) return service;
  const cached = guardWrappedServices.get(service);
  if (cached) return cached;
  const methodCache = new Map();
  const wrapped = new Proxy(service, {
    get(target, prop, receiver) {
      const value = Reflect.get(target, prop, target);
      if (typeof value !== 'function' || typeof prop !== 'string') return value;
      if (methodCache.has(prop)) return methodCache.get(prop);
      const surface = `${name}.${prop}`;
      const method = function (...args) {
        const activation = activationContext.getStore();
        const suppressed = serviceCallSuppression.getStore() === true;
        const allowed = guardServiceCallAllowed(surface);
        if (!suppressed && !allowed && activation?.guardLive) {
          noteGuardViolation(`service:${surface}`);
        }
        // Untracked services keep the raw receiver for private-field methods;
        // tracked services are cordis' explicit caller-context surface and
        // must see the trace proxy as `this`.
        const receiver = target?.[CORDIS_TRACKER_SYMBOL] ? (this ?? target) : target;
        const invoke = () => Reflect.apply(value, receiver, args);
        if (allowed && !suppressed) return serviceCallSuppression.run(true, invoke);
        return invoke();
      };
      methodCache.set(prop, method);
      return method;
    },
  });
  guardWrappedServices.set(service, wrapped);
  return wrapped;
}

function lookupScopedService(ctx, name) {
  const scoped = scopedServiceStore(ctx, name)?.get(name);
  if (scoped) return guardWrapService(name, scoped.value);
  // An own isolate entry is a hard lookup boundary in cordis: even when the
  // label coincidentally matches an ancestor label, the child does not fall
  // back to an injected ancestor implementation.
  if (hasIsolationBoundary(ctx, name)) return undefined;
  return guardWrapService(name, serviceRegistry[name]);
}

function publishScopedService(ctx, name, value, owner) {
  const store = scopedServiceStore(ctx, name, true);
  if (store !== undefined) {
    if (store.has(name)) throw new Error(`service "${name}" has been registered`);
    store.set(name, { value, owner });
    const unpublish = () => {
      const current = store?.get(name);
      if (current?.owner !== owner) return false;
      store.delete(name);
      if (store.size === 0) {
        const label = isolationLabel(ctx, name);
        const registry = presetScopeOf(ctx)?.isolatedServices ?? scopedServiceRegistry;
        if (registry.get(label) === store) registry.delete(label);
      }
      return true;
    };
    unpublish.scoped = true;
    return unpublish;
  }
  if (serviceOwners.has(name)) throw new Error(`service "${name}" has been registered`);
  serviceRegistry[name] = value;
  serviceOwners.set(name, owner);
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
  const scoped = scopedServiceStore(ctx, name)?.get(name);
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
  const scoped = scopedServiceStore(ctx, name)?.get(name);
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
        return listenerCallbackContext.run(true, () => activationContext.run(hook.activation, () => Reflect.apply(hook.callback, this, args)));
      };
    });
  return [thisArg, callbacks, name];
}

function registerEventListener(name, listener, options, ctx) {
  if (typeof listener !== 'function') return () => false;
  const normalized = normalizeListenerOptions(options);
  const hook = { ctx, callback: listener, activation: activationContext.getStore(), ...normalized };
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
    const [thisArg, callbacks, name] = resolveEventDispatch('waterfall', args);
    const fallback = args.pop() ?? (() => undefined);
    let inner = fallback;
    const invocation = invocationContext.getStore();
    const request = args[0];
    if (name === 'user-questions/request' && invocation?.invocationId
        && request?.agent && request.agent === invocation.exec?.agent) {
      const { agent, signal, ...payload } = request;
      inner = async () => {
        signal?.throwIfAborted();
        const outcome = await hostInvoke('waterfall', name, { ...payload, callId: invocation.exec.callId });
        if (outcome?.error) {
          throw Object.assign(new Error(outcome.error.message), outcome.error);
        }
        return outcome?.value ?? fallback();
      };
    }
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
    if (invocation?.captureFileIntents && args[1] === invocation.exec
        && (name === 'fs/write-intent' || name === 'fs/edit-intent' || name === 'fs/delete-intent')) {
      return Promise.resolve(dispatch()).then(async intent => {
        await hostInvoke('filesystem', 'captureIntent', serviceRegistry.fs.processPath(request));
        return intent;
      });
    }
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
    if (pending.activation && !pending.activation.active) {
      pending.settle?.(null, new Error('injection owner disposed before dependencies resolved'));
      return;
    }
    // AsyncLocalStorage carries the owning activation across every await and
    // timer spawned inside the body, so deferred captures attribute to the
    // same fiber instead of depending on synchronous global-restore timing.
    activationContext.run(pending.activation ?? null, () => {
      const finish = (error) => {
        if (error) {
          if (pending.fiber) pending.fiber.state = FIBER_STATE.FAILED;
          pending.settle?.(null, error);
          writeErr(`cordis inject callback failed: ${error?.message ?? error}`);
        } else {
          if (pending.fiber) pending.fiber.state = FIBER_STATE.ACTIVE;
          pending.settle?.(pending.fiber, null);
        }
      };
      try {
        if (pending.fiber) pending.fiber.state = FIBER_STATE.LOADING;
        const result = pending.callback(Object.create(pending.ctx));
        if (result && typeof result.then === 'function') {
          // Oracle inject bodies may be async fibers. Their eventual rejection is
          // a plugin activation diagnostic, never a worker-process fatal
          // unhandled rejection: one plugin must not take every other plugin's
          // live callbacks down with it.
          Promise.resolve(result).then(() => finish(null), finish);
        } else {
          finish(null);
        }
      } catch (error) {
        finish(error);
      }
    });
  });
}

// Oracle `ctx.inject` is `ctx.plugin({ inject, apply })`: it returns a fiber
// whose promise settles when the injection body finishes, not a bare disposer.
function makeInjectionFiber(pending) {
  let settle;
  const settled = new Promise((resolve, reject) => {
    settle = (fiber, error) => (error ? reject(error) : resolve(fiber));
  });
  // The returned thenable must stay observable without crashing the worker
  // when nobody awaits it; oracle fiber failures surface as diagnostics.
  settled.catch(() => {});
  pending.settle = settle;
  const fiber = {
    uid: nextLoaderFiberUid++,
    state: FIBER_STATE.PENDING,
    parent: pending.ctx?.fiber,
    inject: Object.create(null),
    async await() { return settled; },
  };
  pending.fiber = fiber;
  const wrapped = Object.create(fiber);
  wrapped.then = (onFulfilled, onRejected) => settled.then(onFulfilled, onRejected);
  wrapped.catch = (onRejected) => settled.catch(onRejected);
  wrapped.finally = (onFinally) => settled.finally(onFinally);
  return wrapped;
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
let workerInputClosed = false;

function workerInputClosedError() {
  return new Error('worker stdin closed before the host response');
}

function hostServiceCall(service, params) {
  if (workerInputClosed) return Promise.reject(workerInputClosedError());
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
    pending.reject(nativeServiceError(frame.error?.message ?? 'native service call failed'));
  }
  return true;
}

// Rebuild the oracle's coded RemoteError shape: host wire failures cross as a
// JSON envelope carrying the exact code and data; plain strings stay plain.
function nativeServiceError(text) {
  let coded;
  try {
    const parsed = JSON.parse(text);
    if (parsed && typeof parsed === 'object' && typeof parsed.code === 'string' && typeof parsed.message === 'string') {
      coded = parsed;
    }
  } catch {
    coded = undefined;
  }
  if (!coded) return new Error(text);
  const error = new Error(coded.message);
  error.code = coded.code;
  // The oracle's RemoteError carries `details`, never `data` — including an
  // empty object when the throwing site passed one.
  if (coded.data && typeof coded.data === 'object') {
    error.details = coded.data;
  }
  return error;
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
const agentCreation = new WeakMap();
const agentFactsById = new Map();
const subagentMirror = {
  links: new Map(),
  providers: new Map(),
  maxActive: 0,
  maxDepth: undefined,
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

function mirrorSessionFacts(agentId, invocation) {
  const agent = mirrorAgent(agentId);
  const session = agent.session;
  if (Number.isSafeInteger(invocation.inheritedEventCount)) {
    session.inheritedEventCount = invocation.inheritedEventCount;
  }
  const facts = agentFactsById.get(agentId) ?? {};
  session.header = {
    ...session.header,
    parentSession: invocation.parentSessionId ?? facts.parentSessionId ?? session.header.parentSession,
    delegationDepth: invocation.delegationDepth ?? facts.delegationDepth ?? session.header.delegationDepth,
    cwd: invocation.sessionCwd ?? facts.cwd ?? session.header.cwd,
  };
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
    session.turnBoundary = undefined;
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

const SUBAGENT_DELEGATION_CONTEXT = 'You are a delegated subagent: your permission scope was fixed when you were started and cannot be '
  + 'widened from inside this session — operations that require approval are rejected automatically. '
  + 'When the task needs access beyond that scope, do not retry the denied operation; state the '
  + 'limitation in your reply so the delegating agent can handle it. Messages from other agents begin with '
  + '"Agent <name> sent a message:". Other user messages come from the human user, who reads this conversation '
  + 'directly. You can still message other agents to coordinate, but answer the human user in your reply.';

function mirrorAgent(id) {
  const existing = agentMirror.get(id);
  if (existing !== undefined) return existing;
  const facts = agentFactsById.get(id) ?? {};
  const disposers = new Set();
  const listeners = new Map();
  const agent = {
    id,
    options: {},
    session: {
      id,
      header: {
        id,
        // A root Session's header has no parentSession; the host sends null.
        parentSession: facts.parentSessionId ?? undefined,
        delegationDepth: facts.delegationDepth,
        cwd: facts.cwd,
        origin: facts.isSubagent ? 'subagent' : undefined,
      },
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
      requestContext() {
        const invocation = invocationContext.getStore();
        if (invocation?.agentId === id && invocation.requestContext !== undefined) {
          return invocation.requestContext;
        }
        return this.events.findLast((event) => event?.type === 'request/context')?.data;
      },
      requestHeader() {
        return this.events.findLast((event) => event?.type === 'request/header')?.data?.header ?? null;
      },
      append(kind, data) {
        const invocation = invocationContext.getStore();
        if (invocation?.agentId !== id || !invocation.appendSessionEvent) {
          throw new Error('session append is only available during its mirrored pre-step');
        }
        invocation.appendSessionEvent(kind, data);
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
  Object.defineProperty(agent, 'inbox', { get() {
    // Pre-steps edit the next-step queue. Tool calls and event listeners read
    // the pending queues the native host pushes on every inbox change.
    const invocation = invocationContext.getStore();
    return (invocation?.agentId === id ? invocation.inbox : undefined) ?? inboxMirrorOf(id);
  } });
  agent.ctx = {
    fiber: { uid: id, assertActive: assertBridgeFiberActive },
    effect(disposer) {
      if (typeof disposer === 'function') disposers.add(disposer);
    },
    on(event, listener) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(listener);
      return () => listeners.get(event)?.delete(listener);
    },
    tools: {
      get(name) {
        return serviceRegistry.tools?.get(name, agent);
      },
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
    inject(names, apply) {
      this.fiber.assertActive();
      const effects = [];
      const scope = Object.fromEntries(names.map((name) => {
        if (name === 'systemPrompt' && serviceRegistry.systemPrompt !== undefined) {
          const registry = serviceRegistry.systemPrompt;
          return [name, {
            getSectionOrder: registry.getSectionOrder,
            section(spec) {
              const dispose = registry.sectionForAgent(agent, spec);
              effects.push(dispose);
              return dispose;
            },
          }];
        }
        if (name === 'tools' && serviceRegistry.tools !== undefined) return [name, this.tools];
        throw new Error(`agent scope cannot inject "${name}"`);
      }));
      const release = () => {
        disposers.delete(release);
        for (const effect of effects.splice(0).reverse()) effect();
      };
      disposers.add(release);
      try {
        const ready = Promise.resolve(apply(scope)).catch((error) => {
          release();
          throw error;
        });
        return Object.assign(ready, { async dispose() { release(); } });
      } catch (error) {
        release();
        throw error;
      }
    },
    __dispose() {
      this.fiber.uid = null;
      for (const dispose of [...disposers]) {
        try { dispose(); } catch { /* disposal containment */ }
      }
      disposers.clear();
      listeners.clear();
    },
  };
  agentMirror.set(id, agent);
  if (facts.isSubagent && serviceRegistry.systemPrompt?.contextForAgent !== undefined) {
    // The delegation-scope statement the TypeScript child composition mounts.
    const dispose = serviceRegistry.systemPrompt.contextForAgent(agent, {
      name: 'subagent:delegation',
      order: PROMPT_CONTEXT_ORDERS.SUBAGENT_DELEGATION,
      text: SUBAGENT_DELEGATION_CONTEXT,
    });
    disposers.add(dispose);
  }
  return agent;
}

function agentEventReceiver(agent) {
  return {
    [CORDIS_FILTER_SYMBOL](ctx) {
      const scope = presetScopeOf(ctx);
      return scope === undefined || scope.key === agent.routingKey;
    },
  };
}

function announceAgent(agent) {
  let ready = agentCreation.get(agent);
  if (ready === undefined) {
    ready = Promise.resolve().then(() =>
      workerEvents.parallel(agentEventReceiver(agent), 'agent/created', { agent }));
    agentCreation.set(agent, ready);
    void ready.catch((error) => console.error('profile agent/created', error));
  }
  return ready;
}

function disposeMirroredAgent(agent) {
  agent.ctx.__dispose();
  if (agentCreation.has(agent)) {
    void workerEvents.parallel(agentEventReceiver(agent), 'agent/disposed', { agent })
      .catch((error) => console.error('profile agent/disposed', error));
  }
}

function applyAgentFacts(facts) {
  const previous = agentFactsById.get(facts.id);
  if (previous !== undefined && previous.scopeKey !== facts.scopeKey) {
    const agent = agentMirror.get(facts.id);
    if (agent !== undefined) disposeMirroredAgent(agent);
    agentMirror.delete(facts.id);
  }
  agentFactsById.set(facts.id, facts);
  const agent = agentMirror.get(facts.id);
  if (agent !== undefined) {
    agent.session.header.parentSession = facts.parentSessionId ?? undefined;
    agent.session.header.delegationDepth = facts.delegationDepth;
    agent.session.header.cwd = facts.cwd;
    agent.session.header.origin = facts.isSubagent ? 'subagent' : undefined;
  }
}

function applyAgentSnapshot(roster) {
  if (!Array.isArray(roster)) return;
  const seen = new Set();
  for (const facts of roster) {
    if (!facts || typeof facts.id !== 'string') continue;
    seen.add(facts.id);
    applyAgentFacts(facts);
    void announceAgent(mirrorAgent(facts.id));
  }
  for (const [id, agent] of [...agentMirror]) {
    if (seen.has(id)) continue;
    disposeMirroredAgent(agent);
    agentMirror.delete(id);
    agentFactsById.delete(id);
    inboxMirror.delete(id);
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
      name: child.name,
      path: child.path ?? undefined,
    });
  }
  const providers = new Map();
  for (const provider of snapshot.providers ?? []) {
    if (!provider || typeof provider.name !== 'string') continue;
    const previous = subagentMirror.providers.get(provider.name);
    // The oracle's in-process providers implement `prepareContinuable`; the
    // native host owns continuation, so a continuable provider is mirrored
    // with a marker function that only declares the capability.
    const mirrored = provider.continuable === true
      ? { ...provider, prepareContinuable: () => Promise.reject(new Error('continuable creation is owned by the native subagent host')) }
      : provider;
    providers.set(provider.name, sameJson(previous, provider) ? previous : mirrored);
  }
  subagentMirror.providers = providers;
  subagentMirror.maxActive = typeof snapshot.maxActive === 'number' ? snapshot.maxActive : 0;
  subagentMirror.maxDepth = snapshot.maxDepth;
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

const inboxMirror = new Map();

function inboxMirrorOf(id) {
  let view = inboxMirror.get(id);
  if (view === undefined) {
    view = { nextStep: [], nextTurn: [] };
    inboxMirror.set(id, view);
  }
  return view;
}

// `agents/inbox`: the native pending queues of one live agent after a change;
// `inserted` carries the message whose insertion raised the oracle's
// `agent/inbox/inserted` event.
function applyAgentInbox(args) {
  if (!args || typeof args.agentId !== 'string') return;
  const view = inboxMirrorOf(args.agentId);
  view.nextStep = Array.isArray(args.nextStep) ? args.nextStep : [];
  view.nextTurn = Array.isArray(args.nextTurn) ? args.nextTurn : [];
  const agent = agentMirror.get(args.agentId);
  if (agent !== undefined && args.inserted !== undefined && args.inserted !== null) {
    void workerEvents.parallel(agentEventReceiver(agent), 'agent/inbox/inserted', { agent, message: args.inserted })
      .catch((error) => console.error('agent/inbox/inserted', error));
  }
}

function applyPushEvent(event) {
  if (!event || typeof event.name !== 'string') return;
  if (event.name === 'agents/inbox') {
    applyAgentInbox(event.args);
    return;
  }
  if (event.name === 'tools/result') {
    deliverToolResult(event.args);
    return;
  }
  if (event.name === 'loader/entry') {
    applyLoaderEntryState(event.args);
    return;
  }
  if (event.name === 'agents/snapshot') applyAgentSnapshot(event.args);
  else if (event.name === 'subagents/snapshot') applySubagentSnapshot(event.args);
  else if (event.name === 'webUpgradeSocket') deliverUpgradeSocketEvent(event.args);
}

// Mirrors packages/core/agent/src/projection.ts `turnBoundaryProjectionDefinition`.
function foldTurnBoundary(events) {
  const state = { openTurnStartSeq: null, lastStepStartSeq: null, lastStepBoundary: null, lastTurn: 0 };
  for (const event of events) {
    switch (event?.type) {
      case 'turn/start':
        state.openTurnStartSeq = event.seq;
        state.lastTurn = event.data.turn;
        break;
      case 'turn/end':
        state.openTurnStartSeq = null;
        break;
      case 'step/start':
        state.lastStepStartSeq = event.seq;
        state.lastStepBoundary = { kind: 'start', seq: event.seq };
        break;
      case 'step/end':
        state.lastStepBoundary = { kind: 'end', seq: event.seq };
        break;
      default:
        break;
    }
  }
  return state;
}

// Read-only `sessions` view over the agent mirror: the Host owns Session
// creation and persistence, so a legacy plugin can look up the Sessions this
// worker has mirrored (id and header) but cannot create, fork or flush one.
function makeSessionsProjection() {
  return {
    flush(session) {
      const id = session?.header?.id ?? session?.id;
      return hostServiceCall('sessions/flush', { id }).then((flushed) => flushed === true);
    },
    get(id) {
      return agentMirror.get(id)?.session;
    },
    list() {
      return [...agentMirror.values()].map((agent) => agent.session);
    },
  };
}

function makeAgentsProjection() {
  return {
    __bridgeProjection: 'agents',
    turnBoundaryOf(session) {
      // Tool invocations carry the native fold; pre-step mirrors fold the
      // committed events they received.
      return session?.turnBoundary ?? foldTurnBoundary(session?.events ?? []);
    },
    list() {
      return [...agentMirror.values()];
    },
    get(id) {
      return agentMirror.get(agentIdOf(id) ?? '');
    },
    currentInitiator() {
      const invocation = invocationContext.getStore();
      return invocation?.exec?.agent ?? agentMirror.get(invocation?.agentId);
    },
  };
}

// The native host answers a delivery with a receipt; the service returns the id.
function messageIdOf(receipt) {
  return typeof receipt === 'string' ? receipt : receipt?.messageId;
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
      }).then(messageIdOf);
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
      return { running: active, limit: subagentMirror.maxActive };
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
      }).then(messageIdOf);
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
      const unavailable = () => Object.assign(new Error('subagent tree access requires the exact live caller'), {
        name: 'SubagentError',
        code: 'UNAUTHORIZED',
      });
      if (agentMirror.get(agent?.id) !== agent || agent === undefined) throw unavailable();
      const link = subagentMirror.links.get(agent.id);
      if (link === undefined) {
        if (agentFactsById.get(agent.id)?.isSubagent || agent.session.header.parentSession) throw unavailable();
        return { self: 'lead' };
      }
      if (!agentMirror.has(link.rootId)) throw unavailable();
      // Mirrors oracle `agentAddress`: `lead` for the root path, the path when
      // every link is named, otherwise the Session id.
      const address = (path, id) => (path === '' ? 'lead' : path ?? id);
      const parentPath = link.parentId === link.rootId ? '' : subagentMirror.links.get(link.parentId)?.path;
      return { self: address(link.path, agent.id), parent: address(parentPath, link.parentId) };
    },
    listDescendants(rootSessionId, signal) {
      signal?.throwIfAborted();
      return hostServiceCall('subagents/listDescendants', { rootId: agentIdOf(rootSessionId) });
    },
    list() {
      return [...subagentMirror.providers.keys()];
    },
    getProvider(name) {
      return subagentMirror.providers.get(name);
    },
    get maxActiveSubagents() {
      return subagentMirror.maxActive;
    },
    resolveMaxDepth(configured) {
      return configured === 'provider-managed' ? undefined : configured ?? subagentMirror.maxDepth;
    },
  };
}

// Read side of the native `agentTeams` service. Task mutations stay native.
function makeAgentTeamsProjection() {
  return {
    __bridgeProjection: 'agentTeams',
    isEnabled(agent) {
      const { session } = serviceRegistry.subagents.rootOf(agent);
      const mode = session.events.findLast((event) =>
        event.type === 'team/mode' && event.seq >= (session.inheritedEventCount ?? 0));
      return mode?.data.enabled === true;
    },
  };
}

// ---------------------------------------------------------------------------
// Registration-time JSON Schema subset validation.
//
// Worker plugins execute in JavaScript, so the bridge cannot delegate this
// author-error check to serde_json without losing the oracle's realm rules.
// This is a worker-local transliteration of packages/core/tools/src/json-schema.ts:
// it validates only the schema subset accepted at tools.register time, collects
// violations iteratively (deep schemas must not depend on the JS call stack),
// and rejects lossy/exotic data rather than accepting keywords the runtime will
// not enforce.
// ---------------------------------------------------------------------------

class HarnessError extends Error {
  constructor(message, code, options) {
    super(message, options);
    this.code = code;
    this.name = new.target.name;
  }
}

class JsonSchemaError extends HarnessError {
  constructor(violations) {
    super(`unsupported JSON schema: ${violations.join('; ')}`, 'UNSUPPORTED_SCHEMA');
    this.name = 'JsonSchemaError';
    this.violations = violations;
  }
}

const CONSTRAINT_KEYWORDS = new Set([
  'type',
  'oneOf',
  'properties',
  'required',
  'additionalProperties',
  'items',
  'enum',
  'const',
]);
const ANNOTATION_KEYWORDS = new Set(['description', 'title', 'default', 'examples']);
const SCHEMA_TYPES = ['object', 'array', 'string', 'number', 'integer', 'boolean', 'null'];
const ONE_OF_SIBLING_KEYWORDS = ['properties', 'required', 'additionalProperties', 'items', 'enum', 'const'];

function assertNever(value, context) {
  const rendered = JSON.stringify(value) ?? String(value);
  throw new Error(`unreachable variant${context ? ` in ${context}` : ''}: ${rendered}`);
}

// The schema-record check mirrors the oracle exactly. In particular it accepts
// intrinsics from another vm realm but rejects forged prototypes, class
// instances, arrays, hidden keys, and symbol-keyed records.
function hasSchemaIntrinsicConstructor(prototype, name) {
  const descriptor = Object.getOwnPropertyDescriptor(prototype, 'constructor');
  const constructor = descriptor?.value;
  if (typeof constructor !== 'function') return false;
  try {
    return constructor.name === name
      && constructor.prototype === prototype
      && Function.prototype.toString.call(constructor) === `function ${name}() { [native code] }`;
  } catch {
    return false;
  }
}

function isSchemaIntrinsicObjectPrototype(value) {
  return Object.getPrototypeOf(value) === null && hasSchemaIntrinsicConstructor(value, 'Object');
}

function isPlainJsonRecord(value) {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  try {
    const prototype = Object.getPrototypeOf(value);
    return prototype === null
      || typeof prototype === 'object' && isSchemaIntrinsicObjectPrototype(prototype);
  } catch {
    return false;
  }
}

function hasPlainSchemaArrayPrototype(value) {
  const prototype = Object.getPrototypeOf(value);
  if (!Array.isArray(prototype) || !hasSchemaIntrinsicConstructor(prototype, 'Array')) return false;
  const objectPrototype = Object.getPrototypeOf(prototype);
  return typeof objectPrototype === 'object'
    && objectPrototype !== null
    && isSchemaIntrinsicObjectPrototype(objectPrototype);
}

function hasOnlyEnumerableStringKeys(value) {
  try {
    return Reflect.ownKeys(value)
      .every(key => typeof key === 'string' && Object.prototype.propertyIsEnumerable.call(value, key));
  } catch {
    return false;
  }
}

function isJsonSchemaRecord(value) {
  return isPlainJsonRecord(value) && hasOnlyEnumerableStringKeys(value);
}

function isPlainJsonArray(value) {
  if (!Array.isArray(value)) return false;
  try {
    if (!hasPlainSchemaArrayPrototype(value) || Reflect.ownKeys(value).length !== value.length + 1) return false;
    for (let index = 0; index < value.length; index++) {
      if (!Object.hasOwn(value, index)) return false;
    }
    return true;
  } catch {
    return false;
  }
}

// Lossless JSON annotation validation is the realm-agnostic iterative walker
// from packages/util/values/src/index.ts. Its constructor identity comparison
// intentionally follows the host engine representation; the schema subset
// checker above intentionally follows the oracle's fixed native-source string.
function hasJsonIntrinsicConstructor(prototype, name) {
  const descriptor = Object.getOwnPropertyDescriptor(prototype, 'constructor');
  const constructor = descriptor?.value;
  if (typeof constructor !== 'function') return false;
  try {
    return constructor.name === name
      && constructor.prototype === prototype
      && Function.prototype.toString.call(constructor) === Function.prototype.toString.call(name === 'Array' ? Array : Object);
  } catch {
    return false;
  }
}

function isJsonIntrinsicObjectPrototype(value) {
  return Object.getPrototypeOf(value) === null && hasJsonIntrinsicConstructor(value, 'Object');
}

function hasPlainJsonArrayPrototype(value) {
  const prototype = Object.getPrototypeOf(value);
  if (!Array.isArray(prototype) || !hasJsonIntrinsicConstructor(prototype, 'Array')) return false;
  const objectPrototype = Object.getPrototypeOf(prototype);
  return typeof objectPrototype === 'object'
    && objectPrototype !== null
    && isJsonIntrinsicObjectPrototype(objectPrototype);
}

function hasPlainJsonObjectPrototype(value) {
  const prototype = Object.getPrototypeOf(value);
  return prototype === null
    || typeof prototype === 'object' && isJsonIntrinsicObjectPrototype(prototype);
}

function enumerableJsonStringKeys(value) {
  const keys = Reflect.ownKeys(value);
  if (keys.some(key => typeof key !== 'string' || !Object.prototype.propertyIsEnumerable.call(value, key))) return undefined;
  return keys;
}

function walkJsonValue(value, detach) {
  const ancestors = new Set();
  let root;
  let parent;
  const assign = (item) => {
    if (parent === undefined) {
      if (detach) root = item;
    } else if (parent.kind === 'array') {
      if (parent.target !== undefined) parent.target[parent.key] = item;
    } else if (parent.target !== undefined) {
      Object.defineProperty(parent.target, parent.key, {
        value: item,
        enumerable: true,
        configurable: true,
        writable: true,
      });
    }
  };

  const frames = [];
  let current = value;
  for (;;) {
    if (current === null) {
      assign(null);
    } else if (typeof current === 'boolean' || typeof current === 'string') {
      assign(current);
    } else if (typeof current === 'number') {
      if (!Number.isFinite(current) || Object.is(current, -0)) return undefined;
      assign(current);
    } else {
      if (typeof current !== 'object') return undefined;
      if (ancestors.has(current)) return undefined;
      if (Array.isArray(current)) {
        if (!hasPlainJsonArrayPrototype(current)) return undefined;
        const length = current.length;
        if (Reflect.ownKeys(current).length !== length + 1) return undefined;
        const target = detach ? [] : undefined;
        if (target !== undefined) assign(target);
        let indices;
        if (!Number.isInteger(length)) {
          indices = [];
          for (let index = length - 1; index >= 0; index--) indices.push(index);
        }
        frames.push({ kind: 'array', source: current, length: indices?.length ?? length, index: 0, key: 0, indices, target });
      } else {
        if (!hasPlainJsonObjectPrototype(current)) return undefined;
        const keys = enumerableJsonStringKeys(current);
        if (keys === undefined) return undefined;
        const target = detach ? {} : undefined;
        if (target !== undefined) assign(target);
        frames.push({ kind: 'object', source: current, keys, index: 0, key: '', target });
      }
      ancestors.add(current);
    }

    for (;;) {
      const frame = frames.at(-1);
      if (frame === undefined) return detach ? root : true;
      const length = frame.kind === 'array' ? frame.length : frame.keys.length;
      if (frame.index >= length) {
        ancestors.delete(frame.source);
        frames.pop();
        continue;
      }
      const index = frame.index++;
      parent = frame;
      if (frame.kind === 'array') {
        const key = frame.indices === undefined ? index : frame.indices[frame.indices.length - index - 1];
        if (key === undefined) return undefined;
        if (!Object.prototype.hasOwnProperty.call(frame.source, key)) return undefined;
        frame.key = key;
        current = frame.source[key];
      } else {
        const key = frame.keys[index];
        if (key === undefined) return undefined;
        frame.key = key;
        current = frame.source[key];
      }
      break;
    }
  }
}

function isJsonValue(value) {
  return walkJsonValue(value, false) === true;
}

function isJsonNumber(value) {
  return typeof value === 'number' && Number.isFinite(value) && !Object.is(value, -0);
}

function scalarMatches(type, value) {
  switch (type) {
    case 'string': return typeof value === 'string';
    case 'number': return isJsonNumber(value);
    case 'integer': return isJsonNumber(value) && Number.isInteger(value);
    case 'boolean': return typeof value === 'boolean';
    case 'null': return value === null;
    default: return assertNever(type, 'JsonSchemaType');
  }
}

function checkObjectSchemaTail(node, path, properties, violations) {
  const hasRequired = Object.hasOwn(node, 'required');
  const required = hasRequired ? node.required : undefined;
  if (hasRequired) {
    if (!isPlainJsonArray(required) || required.some(entry => typeof entry !== 'string')) {
      violations.push(`${path}.required must be an array of strings`);
    } else {
      const declared = isJsonSchemaRecord(properties) ? properties : {};
      for (const key of required) {
        if (!Object.hasOwn(declared, key)) violations.push(`${path}.required names "${key}" which is not in properties`);
      }
    }
  }
  if (Object.hasOwn(node, 'additionalProperties') && typeof node.additionalProperties !== 'boolean') {
    violations.push(`${path}.additionalProperties must be a boolean`);
  }
}

function checkSchemaNode(root, rootPath, violations, seen) {
  const tasks = [{ kind: 'enter', node: root, path: rootPath }];
  for (let task = tasks.pop(); task !== undefined; task = tasks.pop()) {
    if (task.kind === 'leave') {
      seen.delete(task.node);
      continue;
    }
    if (task.kind === 'one-of-tail') {
      for (const key of ONE_OF_SIBLING_KEYWORDS) {
        if (Object.hasOwn(task.node, key)) violations.push(`${task.path}.${key} is not supported beside oneOf`);
      }
      continue;
    }
    if (task.kind === 'object-tail') {
      checkObjectSchemaTail(task.node, task.path, task.properties, violations);
      continue;
    }

    const { node, path } = task;
    if (!isJsonSchemaRecord(node)) {
      violations.push(`${path} must be a schema object`);
      continue;
    }
    if (seen.has(node)) {
      violations.push(`${path} is circular`);
      continue;
    }
    seen.add(node);
    tasks.push({ kind: 'leave', node });

    for (const key of Object.keys(node)) {
      if (CONSTRAINT_KEYWORDS.has(key)) continue;
      if (ANNOTATION_KEYWORDS.has(key)) {
        try {
          if (!isJsonValue(node[key])) violations.push(`${path}.${key} annotation must be lossless JSON data`);
        } catch {
          violations.push(`${path}.${key} annotation must be lossless JSON data`);
        }
        continue;
      }
      violations.push(`${path}.${key} is not a supported keyword (subset: type/oneOf/properties/required/additionalProperties/items/enum/const + annotations)`);
    }
    if (Object.hasOwn(node, 'description') && typeof node.description !== 'string') {
      violations.push(`${path}.description must be a string`);
    }
    if (Object.hasOwn(node, 'title') && typeof node.title !== 'string') {
      violations.push(`${path}.title must be a string`);
    }

    const hasType = Object.hasOwn(node, 'type');
    const hasOneOf = Object.hasOwn(node, 'oneOf');
    if (hasType && hasOneOf) {
      violations.push(`${path} cannot declare both type and oneOf`);
      continue;
    }
    if (!hasType && !hasOneOf) {
      for (const key of ONE_OF_SIBLING_KEYWORDS) {
        if (Object.hasOwn(node, key)) violations.push(`${path}.${key} requires type or oneOf`);
      }
      continue;
    }

    if (hasOneOf) {
      const oneOf = node.oneOf;
      tasks.push({ kind: 'one-of-tail', node, path });
      if (!isPlainJsonArray(oneOf) || oneOf.length < 2) {
        violations.push(`${path}.oneOf must be an array of at least two schemas`);
      } else {
        for (let index = oneOf.length - 1; index >= 0; index--) {
          tasks.push({ kind: 'enter', node: oneOf[index], path: `${path}.oneOf[${index}]` });
        }
      }
      continue;
    }

    const type = node.type;
    if (typeof type !== 'string' || !SCHEMA_TYPES.includes(type)) {
      violations.push(Array.isArray(type)
        ? `${path}.type must be a single type string (type arrays are not supported)`
        : `${path}.type must be one of ${SCHEMA_TYPES.join('/')}`);
      continue;
    }
    const schemaType = type;
    const allowedFor = {
      properties: ['object'],
      required: ['object'],
      additionalProperties: ['object'],
      items: ['array'],
      enum: ['string', 'number', 'integer', 'boolean', 'null'],
      const: ['string', 'number', 'integer', 'boolean', 'null'],
    };
    for (const [key, types] of Object.entries(allowedFor)) {
      if (Object.hasOwn(node, key) && !types.includes(schemaType)) {
        violations.push(`${path}.${key} is not supported on type "${schemaType}"`);
      }
    }

    switch (schemaType) {
      case 'object': {
        const properties = Object.hasOwn(node, 'properties') ? node.properties : undefined;
        tasks.push({ kind: 'object-tail', node, path, properties });
        if (Object.hasOwn(node, 'properties')) {
          if (!isJsonSchemaRecord(properties)) {
            violations.push(`${path}.properties must be an object of schemas`);
          } else {
            const entries = Object.entries(properties);
            for (let index = entries.length - 1; index >= 0; index--) {
              const entry = entries[index];
              if (entry === undefined) continue;
              tasks.push({ kind: 'enter', node: entry[1], path: `${path}.properties.${entry[0]}` });
            }
          }
        }
        break;
      }
      case 'array': {
        if (Object.hasOwn(node, 'items')) tasks.push({ kind: 'enter', node: node.items, path: `${path}.items` });
        break;
      }
      case 'string':
      case 'number':
      case 'integer':
      case 'boolean':
      case 'null': {
        const hasEnum = Object.hasOwn(node, 'enum');
        const allowed = hasEnum ? node.enum : undefined;
        const enumValid = isPlainJsonArray(allowed)
          && allowed.length > 0
          && allowed.every(entry => scalarMatches(schemaType, entry));
        if (hasEnum && !enumValid) {
          violations.push(`${path}.enum must be a non-empty array of ${schemaType} values`);
        }
        const hasConst = Object.hasOwn(node, 'const');
        const declaredConst = hasConst ? node.const : undefined;
        const constValid = scalarMatches(schemaType, declaredConst);
        if (hasConst) {
          if (!constValid) {
            violations.push(`${path}.const must be a ${schemaType} value`);
          } else if (enumValid && !allowed.includes(declaredConst)) {
            violations.push(`${path}.const must be one of ${path}.enum when both are declared`);
          }
        }
        break;
      }
      default: assertNever(schemaType, 'JsonSchemaType');
    }
  }
}

function assertSupportedJsonSchema(schema) {
  const violations = [];
  checkSchemaNode(schema, 'schema', violations, new Set());
  if (violations.length > 0) throw new JsonSchemaError(violations);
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
const activationContext = new AsyncLocalStorage();

// On-demand loader runtime guard (design: ON-DEMAND-LOADER.md step c). Two
// interception points: ctx methods note violations directly on the activation
// record, and an async_hooks hook attributes live Node resources to the
// activating plugin. Anything live at settle promotes the plugin to resident.
const GUARD_RESOURCE_EFFECTS = {
  Timeout: 'node.timer',
  Immediate: 'node.timer',
  TCPSOCKETWRAP: 'node.socket',
  TCPWRAP: 'node.socket',
  TCPSERVERWRAP: 'node.server',
  UDPWRAP: 'node.socket',
  PIPEWRAP: 'node.childProcess',
  FSEVENTWRAP: 'node.fsWatch',
  FSWATCHER: 'node.fsWatch',
  STATWATCHER: 'node.fsWatch',
  CHILDPROCESS: 'node.childProcess',
  PROCESSWRAP: 'node.childProcess',
  WORKER: 'node.worker',
};
const GUARD_NETWORK_TYPES = new Set(['TCPSOCKETWRAP', 'TCPWRAP', 'UDPWRAP', 'TLSWRAP']);
const guardResourceOwners = new Map();
const guardHook = createHook({
  init(asyncId, type) {
    if (type === 'PROMISE') return;
    const store = activationContext.getStore();
    if (store?.guardLive) {
      store.guardResources.set(asyncId, type);
      guardResourceOwners.set(asyncId, store);
      if (GUARD_NETWORK_TYPES.has(type) && !store.guardViolations.includes('node.networkUse')) {
        store.guardViolations.push('node.networkUse');
      }
    }
  },
  destroy(asyncId) {
    const owner = guardResourceOwners.get(asyncId);
    if (owner) {
      owner.guardResources.delete(asyncId);
      guardResourceOwners.delete(asyncId);
    }
  },
});
let guardHookRefcount = 0;
function guardHookAcquire() {
  if (guardHookRefcount++ === 0) guardHook.enable();
}
function guardHookRelease() {
  if (guardHookRefcount > 0 && --guardHookRefcount === 0) guardHook.disable();
}
// Records one apply-time listener registration for the session-lazy slot
// machinery: ordinal across every on/once call of the activation, the
// context kind (only the row's own entry context is replayable), and a
// disposed flag the unsubscribe flips so pre-settle disposals drop out.
function recordListenerRegistration(activation, event, options, once, contextKind) {
  if (!activation?.guardLive) return null;
  const normalized = options && typeof options === 'object' ? options : { prepend: options };
  const record = {
    event: typeof event === 'string' ? event : null,
    symbolEvent: typeof event !== 'string',
    prepend: normalized.prepend === true,
    global: normalized.global === true,
    once: once === true,
    // Whether the registration happened in the synchronous part of apply.
    // Slot ordering is exact for these; post-await registrations take the
    // row's slot position as the best available approximation (spec:
    // SESSION-LAZY-LISTENER-SLOTS.md part 1).
    sync: activation.applySyncPhase === true,
    ordinal: activation.listenerRecords.length,
    contextKind,
    disposed: false,
  };
  activation.listenerRecords.push(record);
  return record;
}

// once() delegates to on() synchronously; the marker threads the once-ness
// into the listener record without leaking an unknown option key downstream.
let onceDelegationActive = false;

// Reads inside the plugin's own package tree are registration-time asset
// loads and stay clean; anything reaching outside pins resident because the
// recording would freeze file-derived registrations with no key covering
// them. Writes self-heal because apply runs at wake — only reads decide
// what the recording freezes.
globalThis.__dshGuardFsCheck = (rawPath) => {
  const activation = activationContext.getStore();
  if (activation?.guardLive && guardFsPathOutsidePackage(rawPath, activation.packageDir)) {
    noteGuardViolation('node.fsReadOutside');
  }
};

function guardFsPathOutsidePackage(rawPath, packageDir) {
  if (typeof rawPath !== 'string' || packageDir === undefined) return false;
  let resolved;
  try {
    resolved = path.resolve(rawPath);
  } catch {
    return false;
  }
  const withSep = packageDir.endsWith(path.sep) ? packageDir : packageDir + path.sep;
  return resolved !== packageDir && !resolved.startsWith(withSep);
}

// Captured registrations cross the bridge through sanitizeJson, which drops
// functions silently. A function member outside the positions the wake-on-use
// machinery carries means the recording serves a mutated definition — the
// advisor's priority 3 — so the plugin stays resident. allowedPaths are
// dot-joined member paths relative to the definition root.
function guardScanCaptureFunctions(value, allowedPaths, surface, path = '', seen = new Set(), depth = 0) {
  if (!value || typeof value !== 'object' || depth > 6 || seen.has(value)) return;
  seen.add(value);
  for (const key of Object.keys(value)) {
    // Read descriptors, not values: capture payloads may carry accessor
    // properties whose invocation is itself observable (the oracle reads each
    // exactly once, at capture time). Scanning must never invoke them.
    const descriptor = Object.getOwnPropertyDescriptor(value, key);
    if (!descriptor || !('value' in descriptor)) continue;
    const member = descriptor.value;
    const memberPath = path === '' ? key : `${path}.${key}`;
    if (typeof member === 'function') {
      if (!allowedPaths.has(memberPath)) {
        noteGuardViolation(`capture:${surface}.functionMember`);
      }
      continue;
    }
    if (member && typeof member === 'object') {
      guardScanCaptureFunctions(member, allowedPaths, surface, memberPath, seen, depth + 1);
    }
  }
}

function noteGuardViolation(name) {
  const store = activationContext.getStore();
  if (!store) return;
  if (store.guardLive) {
    if (!store.guardViolations.includes(name)) store.guardViolations.push(name);
    return;
  }
  // Post-settle flagged calls mean the recording missed data — classically
  // the fire-and-forget continuation that registers after finishGuard. The
  // activation frame is already sent, so the host learns through this push
  // and must discard the recording and classify the row resident.
  if (!store.committed || listenerCallbackContext.getStore() === true) return;
  if ((store.guardVerdict?.violations ?? []).includes(name)) return;
  store.lateViolations ??= [];
  if (store.lateViolations.includes(name)) return;
  store.lateViolations.push(name);
  writeRaw(JSON.stringify({
    id: 0,
    notify: { event: 'guard/lateViolation', args: [{ activationId: store.activationId, violation: name }] },
  }) + '\n');
}
function guardSnapshotProcess() {
  const listeners = Object.create(null);
  for (const name of process.eventNames()) listeners[name] = process.listenerCount(name);
  return { listeners, globals: Object.getOwnPropertyNames(globalThis).length };
}
function finishGuard(activation) {
  if (!activation.guardLive) return;
  activation.guardLive = false;
  guardHookRelease();
  const violations = new Set(activation.guardViolations);
  for (const type of activation.guardResources.values()) {
    const effect = GUARD_RESOURCE_EFFECTS[type];
    if (effect) violations.add(effect);
  }
  const before = activation.guardBefore;
  if (before) {
    for (const name of process.eventNames()) {
      if (process.listenerCount(name) > (before.listeners[name] ?? 0)) {
        violations.add('process.listener');
        break;
      }
    }
    if (Object.getOwnPropertyNames(globalThis).length > before.globals) violations.add('globalThis.write');
  }
  activation.guardVerdict = {
    resident: violations.size > 0,
    violations: [...violations].sort(),
  };
}
const invocationContext = new AsyncLocalStorage();
// True while a listener callback runs. Late violations inside listener
// callbacks never indicate an incomplete recording: session-lazy rows wake
// before the first event they could react to, and asleep-tier rows have no
// listeners at all, so the callback cannot fire while the recording serves.
const listenerCallbackContext = new AsyncLocalStorage();
const pendingHostInvocations = new Map();
let nextHostInvocationId = 1;

function rejectPendingHostInteractions() {
  const error = workerInputClosedError();
  for (const pending of pendingServiceCalls.values()) pending.reject(error);
  pendingServiceCalls.clear();
  for (const pending of pendingHostInvocations.values()) pending.reject(error);
  pendingHostInvocations.clear();
}

function hostInvoke(service, method, args) {
  const store = invocationContext.getStore();
  if (!store?.invocationId) {
    return Promise.reject(new Error(`cannot invoke native ${service}.${method} outside a mirrored tool execution`));
  }
  if (workerInputClosed) return Promise.reject(workerInputClosedError());
  const requestId = nextHostInvocationId++;
  return new Promise((resolve, reject) => {
    pendingHostInvocations.set(requestId, { resolve, reject });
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
    } catch (error) {
      pendingHostInvocations.delete(requestId);
      reject(error);
    }
  });
}

function settleHostInvocation(frame) {
  const pending = pendingHostInvocations.get(frame.requestId);
  if (!pending) return;
  pendingHostInvocations.delete(frame.requestId);
  if (frame.ok) pending.resolve(frame.result);
  else pending.reject(new Error(typeof frame.error === 'string' ? frame.error : 'native service invocation failed'));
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

// On-demand loader asleep-owner machinery (step d). An asleep plugin's
// registrations are served by data-only stand-ins; executing one wakes the
// owner through the host, the real activation replaces the stand-ins, and
// the invoking call re-dispatches to the live registration.
const asleepOwners = new Map();
async function wakeAsleepOwner(ownerKey) {
  const state = asleepOwners.get(ownerKey);
  if (!state) return;
  if (!state.promise) {
    state.promise = (async () => {
      // Slot adoption: stand-ins stay installed while the owner activates —
      // the real registrations replace them in place at the same positions,
      // so the surface never flashes empty and registration order is
      // preserved exactly. Only stand-ins the activation did not adopt are
      // disposed afterwards; their disappearance means the recording was
      // stale, which the host's capture comparison already treats as
      // invalidating.
      try {
        // The wake budget is part of the approved loader design: a first use
        // may wait at most two seconds, then fails retriably rather than
        // hanging the turn on a host that never answers.
        let budget;
        const timeout = new Promise((_, reject) => {
          budget = setTimeout(() => reject(new Error(`wake of ${ownerKey} exceeded the 2s budget`)), 2000);
        });
        try {
          await Promise.race([hostServiceCall('loader/wakePlugin', { ownerId: ownerKey }), timeout]);
        } finally {
          clearTimeout(budget);
        }
      } catch (error) {
        // Nothing was disposed — the surface is intact as-is. Reset so a
        // later invoke retries the wake.
        state.promise = null;
        throw error;
      }
      if (state.cancelled) {
        // Unregistered mid-wake: nothing to dispose (already gone) and the
        // owner must stay forgotten — the wake's activation will collide or
        // be disposed host-side.
        throw new Error(`wake of ${ownerKey} was cancelled by unregister`);
      }
      for (const dispose of state.disposers.splice(0)) dispose();
      asleepOwners.delete(ownerKey);
    })();
  }
  await state.promise;
}

function makeToolsProjection() {
  const global = new Map();
  const scoped = new Map();
  const executors = new Map();
  const guards = new Map();
  const restrictions = new Map();
  const readyTools = new WeakMap();
  const currentChecks = new WeakMap();
  const scopeOf = (scope) => scope?.routingKey ?? scope ?? activationContext.getStore()?.commandScope;
  const registered = (scope) => {
    const layer = scoped.get(scopeOf(scope));
    return new Map([...global, ...(layer ?? [])]);
  };
  const definitions = (scope) => {
    const entries = registered(scope);
    const readiness = readyTools.get(scope);
    for (const [name, record] of entries) {
      if (record.when !== undefined && readiness?.get(record) !== true) entries.delete(name);
    }
    const key = scopeOf(scope);
    const active = restrictions.get(key);
    if (active?.length) {
      const own = scoped.get(key);
      for (const name of [...entries.keys()]) {
        if (own?.has(name)) continue;
        let visible = true;
        for (const rule of active) {
          if (rule.allow !== undefined && !rule.allow.includes(name)) visible = false;
          if (rule.deny !== undefined && rule.deny.includes(name)) visible = false;
        }
        if (!visible) entries.delete(name);
      }
    }
    return entries;
  };
  const selectExecutor = (scope) => {
    const key = scopeOf(scope);
    const record = executors.get(key) ?? executors.get(undefined);
    if (!record?.executor) throw new Error('Tool executor is unavailable');
    return record.executor;
  };
  return {
    __bridgeProjection: 'tools',
    // Bridge-internal: installs a data-only stand-in for an asleep owner's
    // captured tool. Reads (list/schema/description) are served as data;
    // execute and render wake the owner and re-dispatch to the live tool.
    installStandIn(capture, ownerKey) {
      const key = capture.routingKey ?? undefined;
      const registrationsAtInstall = key === undefined ? global : (scoped.get(key) ?? new Map());
      if (registrationsAtInstall.has(capture.name)) return () => false;
      const callbackId = `tool-standin-${nextCallbackId++}`;
      // Registrations are looked up at call time: the install-time map object
      // may have been dropped from `scoped` when it momentarily emptied, and
      // the real registration must be found wherever it lives now.
      const registrationsNow = () => key === undefined ? global : scoped.get(key);
      const wakeThenReal = async (member, args) => {
        await wakeAsleepOwner(ownerKey);
        const real = registrationsNow()?.get(capture.name);
        if (!real || real.callbackId === callbackId) {
          throw new Error(`tool "${capture.name}" did not become live after waking its plugin`);
        }
        // The triggering invoke already runs inside handleInvoke's
        // invocationContext wrapper — the same context every live dispatch
        // gets — so the delegation needs no further wrapping.
        return member === 'execute'
          ? real.definition.execute(...args)
          : real.definition.output.render(...args);
      };
      const definition = {
        name: capture.name,
        description: capture.description,
        parameters: capture.parameters,
        output: {
          schema: capture.outputSchema ?? {},
        },
        execute: (...args) => wakeThenReal('execute', args),
      };
      // Shape fidelity: output.render exists exactly when the capture says
      // the original had it — an always-present render changes behavior for
      // consumers that feature-detect.
      if (capture.hasRender !== false) definition.output.render = (...args) => wakeThenReal('render', args);
      if (capture.hasPresentationMeta === true) {
        definition.output.presentationMeta = async (...args) => {
          await wakeAsleepOwner(ownerKey);
          const real = registrationsNow()?.get(capture.name);
          if (!real || real.callbackId === callbackId) throw new Error(`tool "${capture.name}" did not become live after waking its plugin`);
          return real.definition.output.presentationMeta?.(...args);
        };
      }
      if (typeof capture.timeoutMs === 'number') definition.timeoutMs = capture.timeoutMs;
      if (capture.deferLoading === true) definition.deferLoading = true;
      registrationsAtInstall.set(capture.name, { definition, callbackId, when: undefined, standIn: ownerKey });
      if (key !== undefined) scoped.set(key, registrationsAtInstall);
      toolCallbacks.set(callbackId, definition);
      return () => {
        // The stand-in's own callback slot is always released — an adopted
        // slot's real registration lives under its own callback id, and a
        // stale stand-in callback would otherwise stay invokeable forever.
        toolCallbacks.delete(callbackId);
        // Adoption check: once the real registration owns the registrations
        // slot the callback id differs and the slot stays untouched.
        const registrations = registrationsNow();
        if (!registrations || registrations.get(capture.name)?.callbackId !== callbackId) return true;
        registrations.delete(capture.name);
        if (key !== undefined && !registrations.size) scoped.delete(key);
        return true;
      };
    },
    async resolveRoute(agent, modelSelection, deepseekAuth) {
      const readiness = new Map();
      currentChecks.set(agent, readiness);
      const conditional = [...registered(agent)].filter(([, record]) => record.when !== undefined);
      const decisions = await Promise.all(conditional.map(async ([name, record]) => {
        let available = false;
        try {
          available = await invocationContext.run(
            { agentId: agent.id, requestContext: modelSelection, deepseekAuth },
            () => record.when({ agent, modelSelection }),
          ) === true;
        } catch (error) {
          console.error(`cannot resolve availability of ${name} on ${modelSelection.provider}`, error);
        }
        readiness.set(record, available);
        return available ? undefined : name;
      }));
      if (currentChecks.get(agent) === readiness) readyTools.set(agent, readiness);
      return decisions.filter((name) => name !== undefined);
    },
    register(definition, options) {
      if (!definition || typeof definition !== 'object') {
        throw new TypeError('tools.register expects a tool definition object');
      }
      if (typeof definition.name !== 'string' || definition.name.length === 0) {
        throw new TypeError('tools.register definition requires a name');
      }
      // Oracle rule (packages/core/tools ToolRegistry.register): a tool must
      // declare output { schema, render, presentationMeta? }, its schema must
      // stay inside the enforced subset, timeoutMs must be positive finite
      // when present, and it may not take the reserved run_code name.
      const output = definition.output;
      if (output === undefined || output === null || typeof output !== 'object'
        || typeof output.render !== 'function'
        || (output.presentationMeta !== undefined && typeof output.presentationMeta !== 'function')) {
        throw new TypeError(`tool "${definition.name}" must declare output { schema, render, presentationMeta? }`);
      }
      const outputSchema = output.schema;
      assertSupportedJsonSchema(outputSchema);
      if (definition.timeoutMs !== undefined
        && (typeof definition.timeoutMs !== 'number' || !Number.isFinite(definition.timeoutMs) || definition.timeoutMs <= 0)) {
        throw new TypeError(`tool "${definition.name}" timeoutMs must be a positive finite number`);
      }
      if (definition.name === 'run_code') {
        throw new Error('tool name "run_code" is reserved for the PTC mode presentation transport and cannot be registered or shadowed');
      }
      // SERVICE_MAP demote conditions: `when` is a synchronous availability
      // predicate no stand-in can answer, and a non-string description is
      // captured as '' with content lost — either pins the plugin resident.
      if (definition.when !== undefined) noteGuardViolation('capture:tools.when');
      if (definition.description !== undefined && typeof definition.description !== 'string') {
        noteGuardViolation('capture:tools.description');
      }
      guardScanCaptureFunctions(definition, new Set(['execute', 'when', 'output.render', 'output.presentationMeta']), 'tools');
      const activation = activationContext.getStore();
      const key = activation?.commandScope;
      const registrations = key === undefined ? global : (scoped.get(key) ?? new Map());
      const existing = registrations.get(definition.name);
      if (existing !== undefined) {
        // Slot adoption: during an owner's wake its real registration meets
        // its own stand-in and replaces the slot in place — same position,
        // no collision, no gap in the surface. Any other overlap is the
        // oracle's already-registered error.
        if (!(existing.standIn !== undefined && activation?.asleepOwnerId === existing.standIn)) {
          throw new Error(`tool "${definition.name}" is already registered (for a per-agent variant, register through that agent's \`agent.ctx\` instead)`);
        }
      }
      const callbackId = `tool-cb-${nextCallbackId++}`;
      toolCallbacks.set(callbackId, definition);
      registrations.set(definition.name, { definition, callbackId, when: options?.when });
      if (key !== undefined) scoped.set(key, registrations);
      const dispose = () => {
        if (registrations.get(definition.name)?.callbackId !== callbackId) return;
        toolCallbacks.delete(callbackId);
        registrations.delete(definition.name);
        if (key !== undefined && !registrations.size) scoped.delete(key);
      };
      if (activation) {
        recordCaptureOrder(activation, 'tool', definition.name);
        activation.toolCaptures.push({
          callbackId,
          routingKey: key,
          name: definition.name,
          description: typeof definition.description === 'string' ? definition.description : '',
          parameters: sanitizeJson(definition.parameters ?? {}),
          outputSchema: sanitizeJson(outputSchema),
          timeoutMs: typeof definition.timeoutMs === 'number' ? definition.timeoutMs : undefined,
          deferLoading: definition.deferLoading === true ? true : undefined,
          hasRender: typeof definition.output?.render === 'function',
          hasPresentationMeta: typeof definition.output?.presentationMeta === 'function',
          hasWhen: typeof options?.when === 'function',
        });
        activation.disposers.push(dispose);
        bookkeepingDisposers.add(dispose);
      }
      return dispose;
    },
    get(name, scope) {
      return definitions(scope).get(name)?.definition;
    },
    has(name, scope) {
      return definitions(scope).has(name);
    },
    getAll(scope) {
      return [...definitions(scope).values()].map(record => record.definition);
    },
    *entries(scope) {
      for (const [name, record] of definitions(scope)) {
        yield [name, record.definition];
      }
    },
    setExecutor(executor) {
      const activation = activationContext.getStore();
      const key = activation?.commandScope;
      if (executors.get(key)?.executor) throw new Error('Only one tool executor may be registered in each scope');
      const disposers = [];
      try {
        for (const section of executor.sections ?? []) {
          disposers.push(serviceRegistry.systemPrompt.section({
            ...section,
            text: ({ scope, toolSet }) => {
              if (selectExecutor(scope) !== executor) return '';
              return typeof section.text === 'function'
                ? section.text(toolSet?.definitions ?? [...definitions(scope).values()].map(record => record.definition))
                : section.text;
            },
          }));
        }
      } catch (error) {
        for (const dispose of disposers.reverse()) dispose();
        throw error;
      }
      const record = { executor };
      executors.set(key, record);
      const dispose = () => {
        if (!record.executor) return;
        record.executor = undefined;
        for (const dispose of disposers.reverse()) dispose();
      };
      activation?.disposers.push(dispose);
      return dispose;
    },
    selectExecutor,
    async execute(input) {
      return selectExecutor(input.agent).execute(input);
    },
    restrict(filter) {
      const activation = activationContext.getStore();
      const key = activation?.commandScope;
      const rule = {
        allow: Array.isArray(filter?.allow) ? [...filter.allow] : undefined,
        deny: Array.isArray(filter?.deny) ? [...filter.deny] : undefined,
      };
      const list = restrictions.get(key) ?? [];
      list.push(rule);
      restrictions.set(key, list);
      let active = true;
      return () => {
        if (!active) return false;
        active = false;
        const index = list.indexOf(rule);
        if (index >= 0) list.splice(index, 1);
        if (!list.length) restrictions.delete(key);
        return true;
      };
    },
    guard(guard) {
      if (typeof guard !== 'function') throw new TypeError('tools.guard expects a function');
      const activation = activationContext.getStore();
      const key = activation?.commandScope;
      const layer = guards.get(key) ?? [];
      guards.set(key, layer);
      layer.push(guard);
      const dispose = () => {
        const at = layer.indexOf(guard);
        if (at >= 0) layer.splice(at, 1);
        if (!layer.length && guards.get(key) === layer) guards.delete(key);
      };
      activation?.disposers.push(dispose);
      return dispose;
    },
    checkGuards(exec) {
      const scope = scopeOf(exec.agent);
      for (const layer of [guards.get(undefined), scope === undefined ? undefined : guards.get(scope)]) {
        for (const guard of layer ?? []) {
          const denial = guard(exec);
          if (denial !== undefined) return typeof denial === 'string' ? { reason: denial } : denial;
        }
      }
      return undefined;
    },
  };
}

function makeCommandsProjection() {
  const global = new Map();
  const scoped = new Map();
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
      guardScanCaptureFunctions(definition, new Set(['handler']), 'commands');
      const activation = activationContext.getStore();
      const routingKey = activation?.commandScope;
      const registrations = routingKey === undefined ? global : scoped.get(routingKey) ?? new Map();
      if (registrations.has(definition.name)) {
        // Slot adoption during the owner's wake — see tools.register.
        const activation = activationContext.getStore();
        const existing = registrations.get(definition.name);
        if (!(existing?.standIn !== undefined && activation?.asleepOwnerId === existing.standIn)) {
          if (routingKey !== undefined) throw new Error(`command "${definition.name}" is already registered in this scope`);
          throw new Error(`command "${definition.name}" is already registered (for a per-agent variant, mount a command-injected plugin under that agent's \`agent.ctx\`)`);
        }
      }
      const callbackId = `command-cb-${nextCallbackId++}`;
      commandCallbacks.set(callbackId, { definition, activation });
      registrations.set(definition.name, { definition, callbackId });
      if (routingKey !== undefined) scoped.set(routingKey, registrations);
      const dispose = () => {
        if (registrations.get(definition.name)?.callbackId !== callbackId) return;
        commandCallbacks.delete(callbackId);
        registrations.delete(definition.name);
        if (routingKey !== undefined && registrations.size === 0) scoped.delete(routingKey);
      };
      if (activation) {
        recordCaptureOrder(activation, 'command', typeof definition.name === 'string' ? definition.name : '');
        activation.commandCaptures.push({
          callbackId,
          routingKey,
          definitionId: typeof definition.definitionId === 'string' ? definition.definitionId : undefined,
          name: definition.name,
          description: definition.description,
          input: sanitizeJson(definition.input),
          recordInput: definition.recordInput === false ? false : undefined,
        });
        activation.disposers.push(dispose);
        bookkeepingDisposers.add(dispose);
      }
      return dispose;
    },
    registerFileReceiptResolver(resolver) {
      noteGuardViolation('capture:commands.fileReceiptResolver');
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
    list(agent) {
      const layer = scoped.get(agent?.routingKey ?? activationContext.getStore()?.commandScope);
      return Object.freeze([...new Map([...global, ...(layer ?? [])]).values()]
        .map((record) => Object.freeze(descriptor(record.definition)))
        .sort((left, right) => left.name < right.name ? -1 : 1));
    },
    find(agent, name) {
      const layer = scoped.get(agent?.routingKey ?? activationContext.getStore()?.commandScope);
      return (layer?.get(name) ?? global.get(name))?.definition;
    },
    // Execution enters through the native mirrored registry in production.
    // The worker projection exposes registration/discovery during activation;
    // it is never a second execution authority.
    // Bridge-internal: data-only stand-in for an asleep owner's captured
    // command. Listing/description/input schema read as data; the handler
    // wakes the owner and re-dispatches to the live registration.
    installStandIn(capture, ownerKey) {
      const routingKey = capture.routingKey ?? undefined;
      const registrationsAtInstall = routingKey === undefined ? global : scoped.get(routingKey) ?? new Map();
      if (registrationsAtInstall.has(capture.name)) return () => false;
      const callbackId = `command-standin-${nextCallbackId++}`;
      const registrationsNow = () => routingKey === undefined ? global : scoped.get(routingKey);
      const definition = {
        ...(capture.definitionId === undefined ? {} : { definitionId: capture.definitionId }),
        name: capture.name,
        description: capture.description,
        ...(capture.input === undefined ? {} : { input: capture.input }),
        handler: async (...args) => {
          await wakeAsleepOwner(ownerKey);
          const real = registrationsNow()?.get(capture.name);
          if (!real || real.callbackId === callbackId) {
            throw new Error(`command "${capture.name}" did not become live after waking its plugin`);
          }
          return real.definition.handler(...args);
        },
      };
      registrationsAtInstall.set(capture.name, { definition, callbackId, standIn: ownerKey });
      if (routingKey !== undefined) scoped.set(routingKey, registrationsAtInstall);
      commandCallbacks.set(callbackId, { definition, activation: undefined });
      return () => {
        commandCallbacks.delete(callbackId);
        const registrations = registrationsNow();
        if (!registrations || registrations.get(capture.name)?.callbackId !== callbackId) return true;
        registrations.delete(capture.name);
        if (routingKey !== undefined && registrations.size === 0) scoped.delete(routingKey);
        return true;
      };
    },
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
  const scopeOf = (scope) => scope?.routingKey ?? scope ?? activationContext.getStore()?.commandScope;
  const visibleNamed = (layers, scope) => new Map([
    ...(layers.get(undefined) ?? []),
    ...(layers.get(scopeOf(scope)) ?? []),
    ...(typeof scope === 'object' && scope !== null ? layers.get(scope) ?? [] : []),
  ]);
  const variables = new Map();
  const suppressed = new Set();
  const listeners = new Set();
  let version = 0;
  const changed = () => {
    version += 1;
    for (const listener of [...listeners]) listener(version);
  };
  const registerNamed = (layers, kind, item, agent) => {
    if (!item || typeof item !== 'object') {
      throw new TypeError(`systemPrompt.${kind} expects an object`);
    }
    if (typeof item.name !== 'string' || item.name.length === 0) {
      throw new TypeError(`prompt ${kind} name must be a non-empty string`);
    }
    if (!Number.isFinite(item.order)) {
      throw new TypeError(`prompt ${kind} "${item.name}" order must be a finite number`);
    }
    const activation = agent === undefined ? activationContext.getStore() : undefined;
    const key = agent ?? activation?.commandScope;
    let map = layers.get(key);
    if (!map) {
      map = new Map();
      layers.set(key, map);
    }
    if (map.has(item.name)) {
      // Slot adoption: the waking owner's real registration meets its own
      // data-identical stand-in and replaces it in place; Map re-set keeps
      // the position and the stand-in's dispose no-ops on the identity check.
      if (!(map.get(item.name)?.standIn !== undefined && activation?.asleepOwnerId === map.get(item.name).standIn)) {
        throw new Error(`prompt ${kind} name conflict: "${item.name}"`);
      }
    }
    map.set(item.name, item);
    changed();
    let disposed = false;
    const dispose = () => {
      if (disposed) return;
      disposed = true;
      if (map.get(item.name) === item) map.delete(item.name);
      if (map.size === 0) layers.delete(key);
      changed();
    };
    activation?.disposers.push(dispose);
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
    // Bridge-internal: a staticText section is pure data, so the stand-in is
    // the oracle-identical registration itself; no wake is ever needed for
    // reads. Dynamic sections are resident-only upstream and never arrive.
    installStandIn(capture, ownerKey) {
      if (typeof capture?.staticText !== 'string') return () => false;
      return registerNamed(sections, 'section', {
        name: capture.name,
        order: capture.order,
        text: capture.staticText,
        retirement: capture.retirement,
        standIn: ownerKey,
      });
    },
    sectionForAgent(agent, spec) {
      return registerNamed(sections, 'section', spec, agent);
    },
    section(spec) {
      // SERVICE_MAP demote: a non-static text is evaluated on every model
      // request — no stand-in can answer it, so the plugin stays resident.
      if (spec && typeof spec === 'object' && spec.text !== undefined && typeof spec.text !== 'string') {
        noteGuardViolation('capture:systemPrompt.dynamicText');
      }
      const dispose = registerNamed(sections, 'section', spec);
      const callbackId = `prompt-cb-${nextCallbackId++}`;
      promptCallbacks.set(callbackId, spec);
      const activation = activationContext.getStore();
      if (activation) {
        recordCaptureOrder(activation, 'promptSection', typeof spec.name === 'string' ? spec.name : '');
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
    contextForAgent(agent, context) {
      return registerNamed(contexts, 'context', context, agent);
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
      const visible = visibleNamed(contexts);
      if (name !== undefined) {
        const context = visible.get(name);
        if (context === undefined) throw new Error(`prompt context "${name}" is not registered`);
        context.refreshAt = Date.now();
      } else {
        for (const context of visible.values()) context.refreshAt = Date.now();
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
      for (const spec of visibleNamed(sections, input.scope).values()) addSpec('section', spec);
      const effectiveContexts = visibleNamed(contexts, input.scope);
      for (const spec of input.nativeRuntimeContexts ?? []) effectiveContexts.set(spec.name, spec);
      for (const spec of effectiveContexts.values()) addSpec('context', spec);
      const byOrder = (a, b) => a.order - b.order || String(a.name).localeCompare(String(b.name));
      completeSections.sort(byOrder);
      // Runtime contexts keep registration order within one order value.
      runtimeContexts.sort((a, b) => a.order - b.order);
      const blocks = [];
      const assembledSections = [];
      const assembledContexts = [];
      const toolCallbacks = [...promptCallbacks.values()].map((spec) => spec.tools).filter((tool) => typeof tool === 'function');
      const inputWithContext = { ...input, contexts: contextValues, sections: completeSections, runtimeContexts };
      for (const spec of completeSections) {
        let text = await resolveText(spec.text, inputWithContext);
        text = spec.interpolate === false ? text : interpolate(text, contextValues);
        assembledSections.push({
          name: spec.name,
          order: spec.order,
          text,
          interpolate: false,
          complete: spec.complete,
          replacement: spec.replacement,
          retire: spec.retire,
        });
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
      return { text: blocks.join('\n\n'), tools, sections: assembledSections, contexts: assembledContexts, variables: contextValues };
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

// Process-local port of @deepseek-ai/dsh-jobs-local: in-memory job registry
// with owner fencing, a chunk-boundary output ring, kill/wait lifecycle, and
// settlement driven by the producer's done promise. Ring retention is
// unbounded rather than byte-trimmed, so lossy is always false within a job's
// lifetime; behavior is oracle-identical for jobs below the oracle's 256KiB
// retention cap.
function makeJobsProjection() {
  const jobs = new Map();
  const listeners = new Set();
  const MAX_CONCURRENT_PER_OWNER = 10;
  const TERMINAL = new Set(['completed', 'killed', 'failed']);
  const isTerminal = (status) => TERMINAL.has(status);
  const byteLen = (text) => Buffer.byteLength(text, 'utf8');
  const shortId = () => {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') return crypto.randomUUID().slice(0, 8);
    return Math.random().toString(16).slice(2, 10);
  };
  const emit = (event) => {
    for (const listener of [...listeners]) {
      try { listener(event); } catch (listenerError) { void listenerError; }
    }
  };
  const viewOf = (rec) => {
    const view = {
      id: rec.id,
      kind: rec.kind,
      label: rec.label,
      status: rec.status,
      startedAt: rec.startedAt,
      output: { total: rec.total, earliest: rec.earliest },
    };
    if (rec.owner !== undefined) view.owner = rec.owner;
    if (rec.outputLimitBytes !== undefined) view.outputLimitBytes = rec.outputLimitBytes;
    if (rec.progress !== undefined) view.progress = rec.progress;
    if (rec.detail !== undefined) view.detail = rec.detail;
    if (rec.exitCode !== undefined) view.exitCode = rec.exitCode;
    if (rec.finishedAt !== undefined) view.finishedAt = rec.finishedAt;
    return view;
  };
  const expectJob = (id, caller) => {
    const rec = jobs.get(id);
    if (rec === undefined || (rec.owner !== undefined && caller !== rec.owner)) {
      throw new Error(`unknown or foreign job: ${String(id)}`);
    }
    return rec;
  };
  const settle = (rec, outcome) => {
    if (isTerminal(rec.status)) return;
    const status = typeof outcome?.status === 'string' ? outcome.status : 'failed';
    rec.status = TERMINAL.has(status) ? status : 'failed';
    rec.finishedAt = Date.now();
    let detail = typeof outcome?.detail === 'string' ? outcome.detail : undefined;
    if (rec.status === 'killed' && rec.killReason !== undefined) {
      detail = detail === undefined ? rec.killReason : `${rec.killReason}: ${detail}`;
    }
    if (detail !== undefined) rec.detail = detail;
    if (typeof outcome?.exitCode === 'number') rec.exitCode = outcome.exitCode;
    if (typeof outcome?.result === 'string') rec.result = outcome.result;
    rec.progress = undefined;
    for (const waiter of [...rec.waiters]) waiter();
    rec.waiters.clear();
    emit({ type: 'settled', job: viewOf(rec) });
  };
  return {
    __bridgeProjection: 'jobs',
    events: {
      on(listener) {
        listeners.add(listener);
        let active = true;
        return () => {
          if (!active) return false;
          active = false;
          return listeners.delete(listener);
        };
      },
    },
    start(spec) {
      if (spec === null || typeof spec !== 'object') throw new TypeError('jobs.start spec must be an object');
      const kind = spec.kind;
      if (typeof kind !== 'string' || kind.length === 0) throw new TypeError('jobs.start spec.kind must be a non-empty string');
      if (typeof spec.label !== 'string' || spec.label.length === 0) throw new TypeError('jobs.start spec.label must be a non-empty string');
      if (typeof spec.run !== 'function') throw new TypeError('jobs.start spec.run must be a function');
      const owner = spec.owner === undefined ? undefined : String(spec.owner);
      let running = 0;
      for (const rec of jobs.values()) {
        if (rec.owner === owner && !isTerminal(rec.status)) running += 1;
      }
      if (running >= MAX_CONCURRENT_PER_OWNER) {
        throw new Error(`too many concurrent jobs for owner ${owner ?? '(unowned)'}: ${running}`);
      }
      const id = `${kind}-${shortId()}`;
      const rec = {
        id,
        kind,
        label: spec.label,
        owner,
        outputLimitBytes: typeof spec.outputLimitBytes === 'number' ? spec.outputLimitBytes : undefined,
        status: 'running',
        progress: undefined,
        detail: undefined,
        exitCode: undefined,
        result: undefined,
        startedAt: Date.now(),
        finishedAt: undefined,
        killReason: undefined,
        settleCause: undefined,
        chunks: [],
        total: 0,
        earliest: 0,
        modelCursor: 0,
        resultDelivered: false,
        waiters: new Set(),
        hooks: undefined,
      };
      const handle = {
        id,
        append(text, options) {
          if (typeof text !== 'string' || text.length === 0) return;
          rec.chunks.push({ at: rec.total, channel: options?.channel ?? 'stdout', text });
          rec.total += byteLen(text);
          emit({ type: 'output', id, total: rec.total });
        },
        updateProgress(line) {
          rec.progress = typeof line === 'string' ? line : undefined;
        },
      };
      const hooks = spec.run(handle);
      if (hooks === null || typeof hooks !== 'object' || typeof hooks.cancel !== 'function' || typeof hooks.done?.then !== 'function') {
        throw new TypeError('jobs.start spec.run must return hooks with cancel() and a done promise');
      }
      rec.hooks = hooks;
      jobs.set(id, rec);
      emit({ type: 'registered', job: viewOf(rec) });
      hooks.done.then(
        (outcome) => settle(rec, outcome ?? {}),
        (error) => settle(rec, { status: 'failed', detail: error instanceof Error ? error.message : String(error) }),
      );
      return id;
    },
    get(id, caller) {
      return viewOf(expectJob(id, caller));
    },
    list(caller) {
      const out = [];
      for (const rec of jobs.values()) {
        if (rec.owner === undefined || rec.owner === caller) out.push(viewOf(rec));
      }
      return out;
    },
    read(id, caller) {
      const rec = expectJob(id, caller);
      const chunks = [];
      for (const chunk of rec.chunks) {
        if (chunk.at + byteLen(chunk.text) > rec.modelCursor) chunks.push({ ...chunk });
      }
      rec.modelCursor = rec.total;
      const out = { chunks, lossy: rec.modelCursor < rec.earliest, job: viewOf(rec) };
      if (isTerminal(rec.status) && !rec.resultDelivered && rec.result !== undefined) {
        out.result = rec.result;
        rec.resultDelivered = true;
      }
      return out;
    },
    readAt(id, from, caller) {
      const rec = expectJob(id, caller);
      if (!Number.isInteger(from) || from < 0) throw new TypeError('jobs.readAt offset must be a non-negative integer');
      const chunks = [];
      for (const chunk of rec.chunks) {
        if (chunk.at + byteLen(chunk.text) > from) chunks.push({ ...chunk });
      }
      return { chunks, next: rec.total, lossy: from < rec.earliest };
    },
    kill(id, caller, reason) {
      const rec = expectJob(id, caller);
      if (isTerminal(rec.status)) return 'already-finished';
      rec.hooks.cancel(reason);
      rec.killReason = typeof reason === 'string' ? reason : undefined;
      rec.settleCause = 'kill';
      if (rec.status === 'running') rec.status = 'stopping';
      return 'requested';
    },
    async wait(id, timeoutMs, caller, signal) {
      const rec = expectJob(id, caller);
      if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) throw new TypeError('jobs.wait timeoutMs must be a positive finite number');
      if (isTerminal(rec.status)) return viewOf(rec);
      if (signal?.aborted) throw new Error('jobs.wait aborted');
      return await new Promise((resolve, reject) => {
        let finished = false;
        const cleanup = () => {
          clearTimeout(timer);
          rec.waiters.delete(onSettle);
          signal?.removeEventListener?.('abort', onAbort);
        };
        const finish = (fn, value) => {
          if (finished) return;
          finished = true;
          cleanup();
          fn(value);
        };
        const onSettle = () => finish(resolve, viewOf(rec));
        const timer = setTimeout(() => {
          const error = new Error(`job ${id} did not settle within ${timeoutMs}ms`);
          error.code = 'TASK_WAIT_TIMEOUT';
          finish(reject, error);
        }, timeoutMs);
        const onAbort = () => finish(reject, new Error('jobs.wait aborted'));
        rec.waiters.add(onSettle);
        signal?.addEventListener?.('abort', onAbort, { once: true });
      });
    },
    remove(id, caller) {
      const rec = expectJob(id, caller);
      if (!isTerminal(rec.status)) {
        throw new Error(`job ${id} is still ${rec.status}; kill it and wait for settlement before removing it`);
      }
      jobs.delete(id);
    },
  };
}

function makeWorkingDirectoryProjection(scope) {
  const defaultDirectory = scope?.cwd ?? process.cwd();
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
      return await hostInvoke('workingDirectory', 'ensure', { agent });
    },
    async set(agent, path, signal) {
      if (signal?.aborted) throw signal.reason ?? new Error('This operation was aborted');
      if (agent === undefined || agent === null) {
        throw new TypeError('workingDirectory.set requires an agent');
      }
      return await hostInvoke('workingDirectory', 'set', { agent, path });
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
  const activation = activationContext.getStore();
  const capture = {
    callbackId,
    kind,
    path,
    auth: capturedAuth,
    resourceStyle,
  };
  // Route handlers run inside this worker when a request arrives, so a
  // registered route is live presence until wake-on-web-request exists.
  noteGuardViolation('ctx.webRoute');
  // Initial activation captures are mirrored atomically by the host. After
  // the activation frame has committed, oracle registration still commits
  // immediately, so the worker pushes the same capture through the topology
  // service instead of waiting for a snapshot that will never be retaken.
  let mirroredLive = false;
  if (activation && !activation.committed) {
    recordCaptureOrder(activation, 'webRoute', typeof capture?.path === 'string' ? capture.path : '');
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
    noteGuardViolation('capture:webUpgrade');
    recordCaptureOrder(activation, 'webUpgrade', typeof path === 'string' ? path : '');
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
    noteGuardViolation('capture:webIndexTap');
    recordCaptureOrder(activation, 'webIndexTap', '');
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
        noteGuardViolation('capture:llmAdapter');
        recordCaptureOrder(activation, 'llmAdapter', '');
        activation.llmAdapterCaptures.push(record.capture);
        activation.disposers.push(dispose);
        bookkeepingDisposers.add(dispose);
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
        noteGuardViolation('capture:llmDirectory');
        recordCaptureOrder(activationContext.getStore(), 'llmDirectory', '');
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

function makeConnectionProjection() {
  const validEndpointSegment = (segment) => /^[A-Za-z0-9_$.-]+$/.test(segment) && segment !== '.' && segment !== '..';
  const endpointFromApiPath = (path) => {
    if (typeof path !== 'string' || !path.startsWith('/api/')) return undefined;
    const endpoint = path.slice('/api/'.length);
    const segments = endpoint.split('/');
    if (segments.some((segment) => segment === '' || !validEndpointSegment(segment))) return undefined;
    return endpoint;
  };
  return {
    __bridgeProjection: 'connection',
    admit(request) {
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
    rpc: {
      // Mirrors packages/client/connection/src/rpc-host.ts register() and
      // rpcFetchHandler(): one authenticated absolute channel prefix whose
      // POST `<channel>/<endpoint>` requests carry a client-request envelope.
      handle(channel, rpcHandler) {
        if (typeof channel !== 'string' || !/^\/[A-Za-z0-9._~-]+$/.test(channel) || channel === '/api') {
          throw new Error(`connection: invalid or reserved RPC channel ${JSON.stringify(channel)}`);
        }
        if (typeof rpcHandler !== 'function') {
          throw new TypeError('connection.rpc.handle requires a handler function');
        }
        const respond = (res, status, body, type = 'application/json') => {
          res.writeHead(status, { 'content-type': type });
          res.end(type === 'application/json' ? JSON.stringify(body) : body);
        };
        const failure = (rpcId, message, issues = []) => ({
          type: 'server-response',
          rpcId,
          result: { ok: false, error: { code: 'gateway/bad-request', message, details: { issues } } },
        });
        const handler = async (req, res) => {
          const pathname = (() => {
            try { return new URL(req.url, 'http://127.0.0.1').pathname; } catch { return ''; }
          })();
          const endpoint = pathname.startsWith(`${channel}/`) ? pathname.slice(channel.length + 1) : undefined;
          if (req.method !== 'POST' || endpoint === undefined
            || endpoint.split('/').some((segment) => !validEndpointSegment(segment))) {
            respond(res, 404, 'not found', 'text/plain');
            return;
          }
          const mediaType = String(req.headers?.['content-type'] ?? '').split(';', 1)[0].trim().toLowerCase();
          if (mediaType !== 'application/json') {
            respond(res, 415, 'content type must be application/json', 'text/plain');
            return;
          }
          const chunks = [];
          for await (const chunk of req) chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
          let message;
          try {
            message = JSON.parse(Buffer.concat(chunks).toString('utf8'));
          } catch {
            respond(res, 400, 'body is not JSON', 'text/plain');
            return;
          }
          const rpcId = typeof message?.rpcId === 'string' ? message.rpcId : '';
          if (message?.type !== 'client-request' || rpcId === '' || typeof message.method !== 'string'
            || message.payload === null || typeof message.payload !== 'object') {
            respond(res, 200, failure(rpcId, 'invalid client-request message'));
            return;
          }
          if (message.method !== endpoint) {
            respond(res, 200, failure(rpcId, `method ${JSON.stringify(message.method)} does not match endpoint ${JSON.stringify(endpoint)}`));
            return;
          }
          const abort = new AbortController();
          res.on?.('close', () => { if (!res.writableEnded) abort.abort(); });
          let result;
          try {
            result = await rpcHandler(endpoint, message.payload, abort.signal, req?.[BRIDGE_WEB_PEER]);
          } catch (error) {
            respond(res, 500, `handler failure: ${String(error)}`, 'text/plain');
            return;
          }
          const { attachments: _attachments, ...settled } = result ?? {};
          respond(res, 200, { type: 'server-response', rpcId, result: settled });
        };
        const dispose = captureWebRoute('prefix', channel, { handler }, false, 'required');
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

function makeDeepSeekAuthProjection() {
  const snapshot = () => {
    const facts = invocationContext.getStore()?.deepseekAuth;
    if (!facts) throw new Error('native DeepSeek auth snapshot is unavailable for this operation');
    return facts;
  };
  const routeKind = route => {
    const facts = snapshot();
    return route !== undefined && route === facts.route ? (facts.kind ?? undefined) : undefined;
  };
  const kinds = request => {
    if (request.billing && request.billing !== 'auto') return [request.billing];
    const route = routeKind(request.route);
    if (route === 'account') return ['account', 'api-key'];
    if (route === 'api-key') return ['api-key'];
    return ['api-key', 'account'];
  };
  const authCall = async (method, params, signal) => {
    signal?.throwIfAborted();
    const result = await hostServiceCall('deepseekAuth/' + method, params);
    signal?.throwIfAborted();
    if (result == null) return undefined;
    if (method !== 'configured' && result.reference === null) delete result.reference;
    return result;
  };
  return {
    __bridgeProjection: 'deepseekAuth',
    routeKind,
    candidates(request) {
      const { bindings } = snapshot();
      return kinds(request).filter(kind => request.accepts.includes(kind)).flatMap(kind => {
        const override = request.connections?.[kind];
        const binding = bindings[kind];
        if (!override && binding?.unresolved) {
          return [{ kind, unresolved: binding.unresolved, error: new Error(binding.error) }];
        }
        try {
          const origin = override ? new URL(override.baseURL).origin : binding?.origin;
          if (origin === undefined) return [];
          let endpoint;
          if ('path' in request.destination) {
            endpoint = origin + request.destination.path;
          } else {
            const destination = new URL(request.destination.url);
            if (origin !== destination.origin || destination.username || destination.password) return [];
            endpoint = request.destination.url;
          }
          const reference = kind === 'api-key'
            ? (override ? override.reference ?? 'DEEPSEEK_API_KEY' : binding.reference ?? undefined)
            : undefined;
          const params = { request, kind, endpoint, reference };
          return [{
            kind, endpoint, reference,
            configured: () => authCall('configured', params),
            resolve: signal => authCall('resolve', params, signal),
          }];
        } catch (error) {
          return [{ kind, unresolved: 'connection', error }];
        }
      });
    },
    authorize(request, signal) {
      return authCall('authorize', { request }, signal);
    },
  };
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
    async deleteRecord(key) {
      await hostServiceCall('credentials/deleteRecord', { key });
    },
    async modifyRecord(key, mutate) {
      if (typeof mutate !== 'function') throw new TypeError('credentials.modifyRecord expects a mutate function');
      const fnId = registerWorkerFunction((current) => mutate(current === null ? undefined : current));
      try {
        return await optional(hostServiceCall('credentials/modifyRecord', { key, fnId }));
      } finally {
        workerFunctions.delete(fnId);
      }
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

function assertBridgeFiberActive() {
  if (this.uid !== null) return;
  throw Object.assign(new Error('cannot create effect on inactive context'), { code: 'INACTIVE_EFFECT' });
}

function bridgeInjectMap(names) {
  const inject = Object.create(null);
  for (const name of Array.isArray(names) ? names : []) {
    if (typeof name === 'string' && name.length > 0) inject[name] = null;
  }
  return inject;
}

function setBridgeFiberState(fiber, state) {
  const oldState = fiber.state;
  if (oldState === state) return;
  fiber.state = state;
  workerEvents.emit('internal/status', fiber, oldState);
}

function makePendingBridgeFiber(entry, injectNames) {
  const fiber = {
    uid: nextLoaderFiberUid++,
    state: FIBER_STATE.PENDING,
    parent: getWorkerRootContext(),
    runtime: {
      name: entry.options?.name,
      Config: undefined,
      callback: undefined,
    },
    config: entry.options?.config,
    rawConfig: entry.options?.config,
    effectiveConfig: undefined,
    ctx: entry.ctx,
    entry,
    inject: bridgeInjectMap(injectNames),
    assertActive: assertBridgeFiberActive,
    async await() {},
    async dispose() {
      setBridgeFiberState(fiber, FIBER_STATE.DISPOSED);
      fiber.uid = null;
    },
  };
  return fiber;
}

function applyLoaderEntryState(row) {
  if (!row || typeof row !== 'object' || row.fiberState !== 'pending') return;
  const id = typeof row.id === 'string' && row.id.length > 0 ? row.id : undefined;
  if (id === undefined) return;
  const entry = loaderEntries.get(id);
  if (!entry) return;
  let fiber = entry.fiber;
  if (!fiber || fiber.uid === null || fiber.state === FIBER_STATE.DISPOSED) {
    fiber = makePendingBridgeFiber(entry, row.inject);
    entry.fiber = fiber;
  } else {
    fiber.inject = bridgeInjectMap(row.inject);
  }
  setBridgeFiberState(fiber, FIBER_STATE.PENDING);
}

const loaderEntries = new Map();
const activationLoaderEntries = new Map();
// Preset-mounted rows are real loader entries held in a per-mount private
// store, mirroring the oracle's PresetTree (agent-preset-registry/mount.ts):
// they never appear in the composition loader's entries() surface, and each
// mount's ids are independent of every other mount's.
const presetEntryStores = new Map();
function presetEntryStoreFor(key) {
  if (key === undefined || key === null) return null;
  let store = presetEntryStores.get(key);
  if (!store) {
    store = new Map();
    presetEntryStores.set(key, store);
  }
  return store;
}
let nextLoaderFiberUid = 1;
let bridgeLoaderBaseUrl;

const includeEntryReference = Object.freeze({ id: 'include' });
const bridgeIncludeParent = {
  tree: { ctx: { fiber: { entry: includeEntryReference } } },
  ctx: { fiber: { entry: includeEntryReference } },
  data: [],
};

function registerBridgeLoaderEntry(activationId, id, name, config, scopeKey) {
  const presetStore = presetEntryStoreFor(scopeKey);
  const store = presetStore ?? loaderEntries;
  const options = {
    id: typeof id === 'string' && id.length > 0 ? id : activationId,
    name,
    config: config === undefined ? {} : config,
  };
  const prior = store.get(options.id);
  if (prior) {
    const previousOptions = prior.options;
    prior.options = options;
    prior.name = name;
    if (!presetStore) {
      const index = bridgeIncludeParent.data.indexOf(previousOptions);
      if (index < 0) bridgeIncludeParent.data.push(options);
      else bridgeIncludeParent.data[index] = options;
    }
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
  if (!presetStore) bridgeIncludeParent.data.push(options);
  store.set(options.id, entry);
  activationLoaderEntries.set(activationId, entry);
  return entry;
}

// Raw composed entry configs, pulled once per worker from the host the first
// time any activation needs them. Repeating the map inside every row's scope
// would serialize the full set once per row per boot for no reader.
let loaderEntryConfigs = null;
let loaderEntryConfigsPromise = null;
async function ensureLoaderEntryConfigs() {
  if (loaderEntryConfigs !== null) return;
  if (!loaderEntryConfigsPromise) {
    loaderEntryConfigsPromise = hostServiceCall('loader/entryConfigs', {})
      .then((map) => {
        loaderEntryConfigs = map && typeof map === 'object' && !Array.isArray(map) ? map : {};
      })
      .catch(() => {
        loaderEntryConfigs = {};
      });
  }
  await loaderEntryConfigsPromise;
}

function hydrateBridgeLoaderEntries(scope) {
  const rows = scope?.services?.loader?.entries;
  if (!Array.isArray(rows)) return;
  const presetStore = presetEntryStoreFor(scope?.services?.agentPresetRoutingScope);
  const store = presetStore ?? loaderEntries;
  for (const row of rows) {
    if (!row || typeof row !== 'object') continue;
    const id = typeof row.id === 'string' && row.id.length > 0 ? row.id : undefined;
    if (id === undefined || store.has(id)) continue;
    const patchId = typeof row.patchId === 'string' && row.patchId.length > 0 ? row.patchId : id;
    const name = typeof row.name === 'string' ? row.name : '';
    const options = {
      id: patchId,
      name,
      disabled: row.disabled === true,
    };
    // The oracle exposes the raw composed entry config on options, with
    // `!!js` subtrees still as `__jsExpr` objects; entries that declared no
    // config key keep it absent rather than empty.
    const pulledConfig = loaderEntryConfigs !== null ? loaderEntryConfigs[patchId] : undefined;
    if (pulledConfig !== undefined) {
      options.config = pulledConfig;
    }
    // Rows that never activate in the worker (native entries) still carry a
    // fiber context in the oracle, and derivation consumers read its baseUrl
    // to resolve relative plugin paths. The stand-in binds the loader base
    // lazily because hydration precedes base-url configuration; a real fiber
    // context replaces it wholesale if the entry activates here.
    const ctxStandIn = Object.create(null);
    Object.defineProperty(ctxStandIn, 'baseUrl', {
      get: () => bridgeLoaderBaseUrl,
      enumerable: true,
    });
    const entry = {
      id,
      name,
      options,
      parent: bridgeIncludeParent,
      subgroup: undefined,
      subtree: undefined,
      disabled: row.disabled === true,
      fiber: undefined,
      ctx: ctxStandIn,
      _initTask: Promise.resolve(),
    };
    if (!presetStore) bridgeIncludeParent.data.push(options);
    store.set(id, entry);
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

function attachBridgeFiber(entry, activationId, pluginCtx, proxiedCtx, plugin, configSchema, resolvedConfig, declaredInject) {
  const reusable = entry.fiber && entry.fiber.uid !== null && entry.fiber.state === FIBER_STATE.PENDING ? entry.fiber : undefined;
  const fiber = reusable ?? {
    uid: nextLoaderFiberUid++,
    state: FIBER_STATE.PENDING,
    async await() {},
    async dispose() {},
  };
  Object.assign(fiber, {
    state: FIBER_STATE.PENDING,
    parent: getWorkerRootContext(),
    runtime: {
      name: entry.options.name,
      Config: configSchema,
      callback: plugin,
    },
    config: entry.options.config,
    rawConfig: entry.options.config,
    effectiveConfig: undefined,
    ctx: proxiedCtx,
    entry,
    inject: bridgeInjectMap(declaredInject),
    assertActive: assertBridgeFiberActive,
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
  });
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
  setBridgeFiberState(entry.fiber, FIBER_STATE.DISPOSED);
  entry.fiber.uid = null;
}

function makeBridgeLoaderProjection() {
  return {
    name: 'loader',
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
    fiber: { uid: 0, state: FIBER_STATE.ACTIVE, parent: root, ctx: root, assertActive: assertBridgeFiberActive },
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
  // No string `root` property: oracle cordis exposes the root context only
  // through the `Context.root` symbol, so a plugin reading `ctx.root` must hit
  // the resolution path (and throw without inject) exactly as the oracle does.
  root[CORDIS_ROOT_SYMBOL] = root;
  root[CORDIS_ISOLATE_SYMBOL] = Object.create(null);
  root[CORDIS_INTERCEPT_SYMBOL] = Object.create(null);
  workerRootContext = root;
  return root;
}

// ---------------------------------------------------------------------------
// `subprocess` projection.
//
// Bridged plugins (the glob and grep tools) spawn commands through
// `ctx.subprocess.spawn(spec)`. The worker runs the command with Node's
// `child_process` and exposes the oracle handle surface for the stdio modes
// they use: bounded collection keeping the output tail, raw pipes, inherit.
// ---------------------------------------------------------------------------

function subprocessScrubbedEnv(overrides) {
  const base = {};
  for (const [name, value] of Object.entries(process.env)) {
    if (value !== undefined && !/(KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL)/iu.test(name) && !name.toUpperCase().startsWith('DSH_')) base[name] = value;
  }
  if (process.platform !== 'win32') {
    for (const [name, value] of Object.entries(overrides ?? {})) {
      if (value === undefined) delete base[name];
      else base[name] = value;
    }
    return base;
  }
  for (const [name, value] of Object.entries(overrides ?? {})) {
    const normalized = name.toUpperCase();
    for (const inherited of Object.keys(base)) {
      if (inherited.toUpperCase() === normalized) delete base[inherited];
    }
    if (value !== undefined) base[name] = value;
  }
  return base;
}

function collectOutput(stream, maxBytes) {
  let retained = Buffer.alloc(0);
  let total = 0;
  stream.on('data', (chunk) => {
    total += chunk.length;
    retained = Buffer.concat([retained, chunk]);
    if (retained.length > maxBytes) retained = retained.subarray(retained.length - maxBytes);
  });
  return {
    readFrom(fromByte) {
      const dropped = total - retained.length;
      const lossy = fromByte < dropped;
      const start = lossy ? 0 : fromByte - dropped;
      return { text: retained.subarray(start).toString('utf8'), nextOffset: total, lossy };
    },
  };
}

async function subprocessExecutableFile(candidate) {
  try {
    if (!(await fs.promises.stat(candidate)).isFile()) return false;
    await fs.promises.access(candidate, fs.constants.X_OK);
    return true;
  } catch {
    // Missing and inaccessible PATH candidates fall through to the final miss.
    return false;
  }
}

function subprocessEnvironmentValue(env, name) {
  const exact = env[name];
  if (exact !== undefined || process.platform !== 'win32') return exact;
  const normalized = name.toUpperCase();
  return Object.entries(env).find(([key]) => key.toUpperCase() === normalized)?.[1];
}

function subprocessExecutableCandidates(command, env) {
  const pathValue = subprocessEnvironmentValue(env, 'PATH') ?? '';
  const extensions = process.platform === 'win32' && path.extname(command) === ''
    ? (subprocessEnvironmentValue(env, 'PATHEXT') ?? '.COM;.EXE;.BAT;.CMD').split(';')
    : [''];
  return pathValue.split(path.delimiter).flatMap((directory) =>
    extensions.map((extension) => path.resolve(process.cwd(), directory, command + extension)));
}

function subprocessThrowIfAborted(signal) {
  if (!signal) return;
  if (typeof signal.throwIfAborted === 'function') {
    signal.throwIfAborted();
    return;
  }
  if (signal.aborted) throw signal.reason ?? new Error('The operation was aborted');
}

function subprocessExecutableNotFound(message) {
  const error = new Error(message);
  error.name = 'SubprocessExecutableNotFoundError';
  error.code = 'SUBPROCESS_EXECUTABLE_NOT_FOUND';
  return error;
}

const authorizationFlows = new Map();
// Worker functions the host may call back while it owns an operation (a
// credential mutator under the store lock, an authorization interaction).
const workerFunctions = new Map();

function registerWorkerFunction(fn) {
  const fnId = `wfn-${nextCallbackId++}`;
  workerFunctions.set(fnId, fn);
  return fnId;
}

async function handleInvokeWorkerFunction(params) {
  const fn = workerFunctions.get(params?.fnId);
  if (typeof fn !== 'function') {
    return { ok: false, message: `worker function ${params?.fnId} is no longer available`, code: 'GONE' };
  }
  try {
    const value = await fn(...(Array.isArray(params.args) ? params.args : []));
    return { ok: true, value: value === undefined ? null : sanitizeJson(value) };
  } catch (error) {
    return {
      ok: false,
      message: error?.message ?? String(error),
      code: typeof error?.code === 'string' ? error.code : undefined,
    };
  }
}

function makeSessionPersistenceProjection() {
  // Oracle `SessionPersistence` surface; operations cross to the native
  // backend. Handles are owned host-side and addressed by handleId.
  const wrapHandle = (facts) => {
    let closed = false;
    // The opening plugin owns the handle: after its own teardown (which may
    // still flush or close it), dispose closes a handle it left open, so the
    // native writer and its session lock are released.
    const owner = activationContext.getStore();
    let closeOnDispose;
    const call = (op, params) => hostServiceCall(`sessionPersistence/handle/${op}`, { handleId: facts.handleId, ...params });
    const handle = {
      id: facts.id,
      header: facts.header,
      inheritedEventCount: facts.inheritedEventCount,
      access: facts.access,
      read(offset, length) {
        return call('read', { offset, length });
      },
      append(events) {
        return call('append', { events }).then(() => undefined);
      },
      flush() {
        return call('flush', {}).then(() => undefined);
      },
      close() {
        if (closed) return Promise.resolve();
        closed = true;
        owner?.ownedResources?.delete(closeOnDispose);
        return call('close', {}).then(() => undefined);
      },
    };
    if (typeof Symbol.asyncDispose === 'symbol') {
      handle[Symbol.asyncDispose] = () => handle.close();
    }
    closeOnDispose = () => handle.close().catch(() => undefined);
    ownActivationResource(owner, closeOnDispose);
    return handle;
  };
  return {
    create(header, options) {
      return hostServiceCall('sessionPersistence/create', {
        header,
        inheritedEventCount: options?.inheritedEventCount,
        parentSource: options?.parentSource,
      }).then(wrapHandle);
    },
    open(id, access) {
      return hostServiceCall('sessionPersistence/open', { id, access }).then(wrapHandle);
    },
    flush() {
      return hostServiceCall('sessionPersistence/flush', {}).then(() => undefined);
    },
    stat(id) {
      return hostServiceCall('sessionPersistence/stat', { id }).then((snapshot) => snapshot ?? undefined);
    },
    list() {
      return hostServiceCall('sessionPersistence/list', {});
    },
  };
}

function makeSessionControllerProjection() {
  // Only the cold fork-tree operations needed by worker plugins cross here.
  // In particular `inspect` is not an oracle SessionController method and is
  // deliberately absent. AbortSignal cannot cross the JSON transport: once a
  // request is sent the host operation continues, so cancellation can only
  // settle this worker caller locally.
  const abortReason = (signal) => signal?.reason ?? new Error('This operation was aborted');
  const throwIfAborted = (signal) => {
    if (!signal) return;
    if (typeof signal.throwIfAborted === 'function') {
      signal.throwIfAborted();
      return;
    }
    if (signal.aborted) throw abortReason(signal);
  };
  const withLocalCancellation = (start, signal) => {
    let operation;
    try {
      throwIfAborted(signal);
      operation = start();
    } catch (error) {
      return Promise.reject(error);
    }
    if (!signal || typeof signal.addEventListener !== 'function') {
      return operation.then((value) => {
        throwIfAborted(signal);
        return value;
      });
    }
    return new Promise((resolve, reject) => {
      let settled = false;
      const onAbort = () => {
        if (settled) return;
        settled = true;
        signal.removeEventListener?.('abort', onAbort);
        reject(abortReason(signal));
      };
      const settle = (callback, value) => {
        if (settled) return;
        settled = true;
        signal.removeEventListener?.('abort', onAbort);
        callback(value);
      };
      signal.addEventListener('abort', onAbort, { once: true });
      operation.then(
        (value) => {
          if (settled) return;
          try {
            throwIfAborted(signal);
          } catch (error) {
            settle(reject, error);
            return;
          }
          settle(resolve, value);
        },
        (error) => settle(reject, error),
      );
    });
  };
  return {
    list(request = {}, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/list', request), signal);
    },
    projections(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/projections', request), signal);
    },
    rename(request) {
      return hostServiceCall('sessionController/rename', request);
    },
    prompt(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/prompt', request), signal);
    },
    cancel(request) {
      return hostServiceCall('sessionController/cancel', request);
    },
    fork(request) {
      return hostServiceCall('sessionController/fork', request);
    },
    create(request) {
      return hostServiceCall('sessionController/create', request);
    },
    selectModel(request) {
      return hostServiceCall('sessionController/selectModel', request);
    },
    search(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/search', request), signal);
    },
    attachment(request) {
      return hostServiceCall('sessionController/attachment', request);
    },
    updateQueue(request) {
      return hostServiceCall('sessionController/updateQueue', request);
    },
    page(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/page', request), signal);
    },
    events(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/events', request), signal);
    },
    modelCatalog() {
      return hostServiceCall('sessionController/modelCatalog', {});
    },
    initializeDefaultModel() {
      return hostServiceCall('sessionController/initializeDefaultModel', {});
    },
    state(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/state', request), signal);
    },
    wait(request, signal) {
      return withLocalCancellation(() => hostServiceCall('sessionController/wait', request), signal);
    },
    async resolveAgent(sessionId) {
      const result = await hostServiceCall('sessionController/resolveAgent', { sessionId });
      if (result && result.error) {
        const failure = new Error(result.error.message ?? 'session resolution failed');
        if (typeof result.error.code === 'string') failure.code = result.error.code;
        const details = result.error.details ?? result.error.data;
        if (details && typeof details === 'object' && Object.keys(details).length > 0) failure.details = details;
        return { error: failure };
      }
      const facts = result && result.agent;
      if (!facts || typeof facts.id !== 'string') {
        return { error: Object.assign(new Error('session resolution returned no agent'), { code: 'gateway/internal' }) };
      }
      applyAgentFacts(facts);
      // The oracle's resolveAgent returns the live Agent whose session log is
      // complete at resolution time; feed the carried events through the same
      // sequence-reconciled mirror path pre-step invocations use.
      if (Array.isArray(result.events) && result.events.length > 0) {
        applySessionEventsToMirror(facts.id, { sessionEvents: result.events });
      }
      return { agent: mirrorAgent(facts.id) };
    },
    follow: streamGenerator('follow'),
    control: streamGenerator('control'),
    observeEvent: streamGenerator('observeEvent'),
    observeProjections: streamGenerator('observeProjections'),
    observeState: streamGenerator('observeState'),
  };
}

// Oracle streaming methods are async generators: calling them performs no
// work, validation failures reject the first next(), abort settles the
// parked pull locally, and return() closes the host stream. The pull
// transport mirrors that exactly: the generator body opens on first pull,
// batches arrive frame-order intact, and the finally close is fire-and-forget.
function streamGenerator(operation) {
  return async function* streamMethod(request, signal) {
    const opened = await withLocalCancellation(
      () => hostServiceCall(`sessionController/${operation}`, request ?? {}),
      signal,
    );
    const streamId = opened.streamId;
    try {
      for (;;) {
        if (signal?.aborted) return;
        const batch = await withLocalCancellation(
          () => hostServiceCall('sessionController/stream/next', { streamId }),
          signal,
        );
        for (const frame of batch.frames ?? []) yield frame;
        if (batch.error) throw nativeServiceError(batch.error);
        if (batch.done) return;
      }
    } finally {
      hostServiceCall('sessionController/stream/close', { streamId }).catch(() => {});
    }
  };
}

function makeSubprocessProjection() {
  return {
    __bridgeProjection: 'subprocess',
    async resolveExecutable(command, env, signal) {
      if (command.length === 0) throw new Error('subprocess-local: executable must be non-empty');
      subprocessThrowIfAborted(signal);
      const environment = subprocessScrubbedEnv(env);
      const absolute = path.isAbsolute(command);
      if (!absolute && (command.includes('/') || (process.platform === 'win32' && command.includes('\\')))) {
        throw new Error(
          `subprocess-local: command ${JSON.stringify(command)} is a relative path; use an absolute path or a bare PATH name`,
        );
      }
      const candidates = absolute ? [command] : subprocessExecutableCandidates(command, environment);
      for (const candidate of candidates) {
        subprocessThrowIfAborted(signal);
        const executable = await subprocessExecutableFile(candidate);
        subprocessThrowIfAborted(signal);
        if (executable) return candidate;
      }
      subprocessThrowIfAborted(signal);
      throw subprocessExecutableNotFound(absolute
        ? `subprocess-local: command ${JSON.stringify(command)} is not an executable file`
        : `subprocess-local: command ${JSON.stringify(command)} was not found on PATH`);
    },
    spawn(spec) {
      const [program, ...argv] = spec.argv;
      const mode = (value) => (value === 'pipe' ? 'pipe' : value === 'inherit' ? 'inherit' : 'pipe');
      const stdin = spec.stdio.stdin === 'ignore' ? 'ignore' : 'pipe';
      const child = nodeSpawn(program, argv, {
        cwd: spec.cwd,
        env: subprocessScrubbedEnv(spec.env),
        stdio: [stdin, mode(spec.stdio.stdout), mode(spec.stdio.stderr)],
      });
      const collected = {};
      for (const name of ['stdout', 'stderr']) {
        const output = spec.stdio[name];
        if (output !== null && typeof output === 'object' && child[name]) {
          collected[name] = collectOutput(child[name], output.maxBytes);
        }
      }
      if (typeof spec.stdio.stdin === 'object' && child.stdin) child.stdin.end(spec.stdio.stdin.data);
      const exited = new Promise((resolve) => child.once('close', (exitCode, signal) => resolve({ exitCode, signal })));
      const failed = new Promise((_resolve, reject) => child.once('error', reject));
      const done = Promise.race([exited, failed]);
      void done.catch(() => undefined);
      let escalation;
      const terminate = () => {
        if (child.exitCode !== null || child.signalCode !== null) return;
        child.kill('SIGTERM');
        escalation ??= setTimeout(() => child.kill('SIGKILL'), spec.graceMs);
        escalation.unref?.();
      };
      if (spec.signal) {
        if (spec.signal.aborted) terminate();
        else spec.signal.addEventListener('abort', terminate, { once: true });
      }
      void done.then(() => clearTimeout(escalation), () => clearTimeout(escalation));
      return {
        stdin: spec.stdio.stdin === 'pipe' ? child.stdin : undefined,
        stdout: spec.stdio.stdout === 'pipe' ? child.stdout : undefined,
        stderr: spec.stdio.stderr === 'pipe' ? child.stderr : undefined,
        control: undefined,
        collected,
        done,
        terminate,
        async waitForExit() {
          await done.catch(() => undefined);
          return true;
        },
      };
    },
  };
}

function installBridgeProjections(scope, scopeServices) {
  const startupHost = scope?.services?.webStartup?.host;
  if (typeof startupHost === 'string' && startupHost.length > 0) {
    bridgeBindHost = startupHost;
  }
  const names = scope?.serviceNames ?? [];
  if (names.includes('sandboxPolicy') && scope?.services?.sandboxPolicyDefaults !== undefined) {
    const defaults = scope.services.sandboxPolicyDefaults;
    serviceRegistry.sandboxPolicy = {
      __bridgeProjection: 'sandboxPolicy',
      defaultMode: defaults.mode,
      workspaceRoot: defaults.workspaceRoot,
      additionalWritableRoots: defaults.additionalWritableRoots,
      resolve({ session, mode } = {}) {
        const policy = session === undefined ? defaults : invocationContext.getStore()?.sandboxPolicy;
        if (policy == null || (session !== undefined && policy.sessionId !== session.id)) {
          throw new Error('native sandbox policy snapshot unavailable for the calling session');
        }
        return {
          mode: mode ?? policy.mode,
          workspaceRoot: policy.workspaceRoot,
          additionalWritableRoots: [...policy.additionalWritableRoots],
          ...(session === undefined ? {} : { sessionId: policy.sessionId }),
        };
      },
    };
    serviceOwners.set('sandboxPolicy', 'bridge-projection');
  }
  if (names.includes('authorization') && serviceRegistry.authorization === undefined) {
    serviceRegistry.authorization = makeAuthorizationProjection();
    serviceOwners.set('authorization', 'bridge-projection');
  }
  if (names.includes('sessionPersistence') && serviceRegistry.sessionPersistence === undefined) {
    serviceRegistry.sessionPersistence = makeSessionPersistenceProjection();
    serviceOwners.set('sessionPersistence', 'bridge-projection');
  }
  if (names.includes('sessionController') && serviceRegistry.sessionController === undefined) {
    serviceRegistry.sessionController = makeSessionControllerProjection();
    serviceOwners.set('sessionController', 'bridge-projection');
  }
  if (names.includes('subprocess') && serviceRegistry.subprocess === undefined) {
    serviceRegistry.subprocess = makeSubprocessProjection();
    serviceOwners.set('subprocess', 'bridge-projection');
  }
  if (names.includes('tools') && serviceRegistry.tools === undefined) {
    serviceRegistry.tools = makeToolsProjection();
    serviceOwners.set('tools', 'bridge-projection');
  }
  if (names.includes('agentPresets') && serviceRegistry.agentPresets === undefined) {
    serviceRegistry.agentPresets = makeAgentPresetsProjection();
    serviceOwners.set('agentPresets', 'bridge-projection');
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
  if (names.includes('jobs') && serviceRegistry.jobs === undefined) {
    serviceRegistry.jobs = makeJobsProjection();
    serviceOwners.set('jobs', 'bridge-projection');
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
    serviceRegistry['connection.authentication'] = {};
    serviceOwners.set('connection.authentication', 'bridge-projection');
  }
  if (names.includes('webServer') && serviceRegistry.webServer === undefined) {
    serviceRegistry.webServer = makeWebServerProjection(scope);
    serviceOwners.set('webServer', 'bridge-projection');
  }
  if (names.includes('webApp') && serviceRegistry.webApp === undefined) {
    serviceRegistry.webApp = {
      getAdvertisedUrl() {
        if (webAppUrl === undefined) throw new Error('Web App listener is not ready');
        return webAppUrl;
      },
    };
    serviceOwners.set('webApp', 'bridge-projection');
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
  if (names.includes('deepseekAuth') && serviceRegistry.deepseekAuth === undefined) {
    serviceRegistry.deepseekAuth = makeDeepSeekAuthProjection();
    serviceOwners.set('deepseekAuth', 'bridge-projection');
  }
  if (names.includes('loader') && serviceRegistry.loader === undefined) {
    serviceRegistry.loader = getWorkerRootContext().loader;
    serviceOwners.set('loader', 'bridge-projection');
  }
  if (names.includes('agents') && serviceRegistry.agents === undefined) {
    serviceRegistry.agents = makeAgentsProjection();
    serviceOwners.set('agents', 'bridge-projection');
  }
  if (names.includes('sessions') && serviceRegistry.sessions === undefined) {
    serviceRegistry.sessions = makeSessionsProjection();
    serviceOwners.set('sessions', 'bridge-projection');
  }
  if (names.includes('subagents') && serviceRegistry.subagents === undefined) {
    serviceRegistry.subagents = makeSubagentsProjection();
    serviceOwners.set('subagents', 'bridge-projection');
  }
  if (names.includes('agentTeams') && serviceRegistry.agentTeams === undefined) {
    serviceRegistry.agentTeams = makeAgentTeamsProjection();
    serviceOwners.set('agentTeams', 'bridge-projection');
  }
  if (scope?.services?.subagentSnapshot !== undefined) {
    applySubagentSnapshot(scope.services.subagentSnapshot);
  }
  // Hydrate the agent/subagent mirror once per worker. Mutations arrive as
  // host pushes afterwards; this pull covers everything admitted before the
  // worker spawned.
  if ((serviceRegistry.agents !== undefined || serviceRegistry.subagents !== undefined || serviceRegistry.sessions !== undefined) && !mirrorHydrationRequested) {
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

// Oracle `ctx.agentPresets.register(definition)`. The definition is captured on
// the registering activation and registered natively once apply commits, so
// the preset lives exactly as long as the plugin; the returned disposer is
// therefore a no-op until then.
function makeAgentPresetsProjection() {
  return {
    __bridgeProjection: 'agentPresets',
    async register(definition) {
      const activation = activationContext.getStore();
      if (!activation || activation.committed) {
        throw new Error('agentPresets.register is supported only while a plugin applies');
      }
      if (definition === null || typeof definition !== 'object' || typeof definition.id !== 'string') {
        throw new TypeError('agentPresets.register expects a preset definition with a string id');
      }
      guardScanCaptureFunctions(definition, new Set(), 'agentPresets');
      recordCaptureOrder(activation, 'agentPreset', typeof definition?.id === 'string' ? definition.id : '');
      activation.agentPresetCaptures.push(sanitizeJson(definition));
      return async () => {};
    },
  };
}

function makeContextView(scope, effectiveEnv) {
  const { dshHomePath, dshPath } = makePathHelpers(scope, effectiveEnv);
  const services = Object.assign(Object.create(null), scope?.services ?? {});
  const serviceNames = new Set(scope?.serviceNames ?? []);
  const ctxObj = Object.create(null);
  ctxObj.dshHomePath = dshHomePath;
  ctxObj.dshPath = dshPath;
  ctxObj.baseUrl = bridgeLoaderBaseUrl;
  const lookup = (name) => {
    if (Object.hasOwn(scope?.isolationRealms ?? {}, name)) {
      const label = scope.isolationRealms[name];
      return scopedServiceRegistry.get(label)?.get(name)?.value;
    }
    // Every projected service is method-based in the oracle; a sanitized
    // scope copy is methodless transport data (loader entry hydration, child
    // scope snapshots) and can never be the oracle service value. Live worker
    // provisions and bridge projections therefore always win over it; the
    // scope copy remains the fallback for data-only services, which have no
    // bridge projection. Deliberate shadows still win through own properties
    // on injected child contexts, never through this lookup.
    if (serviceRegistry[name] !== undefined) return serviceRegistry[name];
    // A plugin may read a native service with `ctx.get` without declaring it
    // in `inject`; install that service's bridge projection on first read.
    if (Object.prototype.hasOwnProperty.call(services, name) || serviceNames.has(name)) {
      installBridgeProjections({ ...scope, serviceNames: [name] });
      if (serviceRegistry[name] !== undefined) return serviceRegistry[name];
    }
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

async function handleEval(params) {
  const { expr, scope } = params;
  const effectiveEnv = Object.assign({}, process.env, scope?.env ?? {});
  const scopedProcess = makeScopedProcess(scope, effectiveEnv);
  installBridgeProjections(scope);
  // Enablement expressions observe the same entries activation does; hydrate
  // too early without configs and the dedupe would freeze configless entries.
  if (Array.isArray(scope?.services?.loader?.entries) && scope.services.loader.entries.length > 0) {
    await ensureLoaderEntryConfigs();
  }
  hydrateBridgeLoaderEntries(scope);
  configureBridgeLoaderBaseUrl(scope);
  const { ctxObj } = makeContextView(scope, effectiveEnv);
  if (configEvalAnchor !== null) ctxObj.baseUrl = pathToFileURL(configEvalAnchor).href;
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

/** The file `handleActivate` would import, resolved without importing it. */
function handleResolveEntry(params) {
  const target = resolveSpecifier(params.specifier, params.baseUrl);
  return { path: typeof target === 'string' && target.startsWith('file://') ? fileURLToPath(target) : null };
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
/** Disposers that only undo a registration or loader bookkeeping. */
const bookkeepingDisposers = new WeakSet();

/** Tie a host resource the row left open to its activation; released after the row's own disposers. */
function ownActivationResource(activation, release) {
  if (activation === undefined || activation === null) return;
  (activation.ownedResources ??= new Set()).add(release);
}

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
  // Session handles and credential flows the row left open outlive no
  // plugin. Swept last so the row's own teardown still finds them open.
  const owned = activation.ownedResources ? [...activation.ownedResources] : [];
  activation.ownedResources?.clear();
  for (const release of owned) {
    try {
      await release();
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
  const entryInject = extractInject(params.inject);
  // The package tree the guard's fs rule measured against: the entry file's
  // own directory subtree. URL specifiers resolve through fileURLToPath;
  // anything unparsable leaves the rule inactive for this row.
  let packageDir;
  try {
    const entryPath = typeof specifier === 'string' && specifier.startsWith('file:')
      ? fileURLToPath(specifier)
      : specifier;
    if (typeof entryPath === 'string') packageDir = path.dirname(path.resolve(entryPath));
  } catch {
    packageDir = undefined;
  }
  const activation = {
    activationId,
    asleepOwnerId: typeof params.asleepOwnerId === 'string' ? params.asleepOwnerId : undefined,
    packageDir,
    disposers: [],
    commandScope: scope?.services?.agentPresetRoutingScope,
    logs: [],
    active: true,
    captureOrder: [],
    nextCaptureSeq: 1,
    toolCaptures: [],
    commandCaptures: [],
    promptSectionCaptures: [],
    webRouteCaptures: [],
    committed: false,
    webIndexTapCaptures: [],
    llmAdapterCaptures: [],
    llmDirectoryCaptures: [],
    webUpgradeCaptures: [],
    agentPresetCaptures: [],
    guardViolations: [],
    listenerRecords: [],
    guardResources: new Map(),
    guardLive: true,
    guardBefore: guardSnapshotProcess(),
  };
  guardHookAcquire();
  // The import runs inside the activation context so module top-level side
  // effects attribute to this plugin; outside it they would belong to nobody.
  let ns;
  try {
    ns = await activationContext.run(activation, () => importPluginModule(specifier, baseUrl));
  } catch (error) {
    activation.guardLive = false;
    guardHookRelease();
    throw error;
  }
  const plugin = unwrapExports(ns);
  const resolvedName = (typeof plugin?.name === 'string' && plugin.name)
    || (typeof ns?.name === 'string' && ns.name)
    || specifier;
  const declaredInject = extractInject(plugin?.inject ?? ns?.inject);

  const effectiveEnv = Object.assign({}, process.env, scope?.env ?? {});
  installBridgeProjections(scope);
  // Pull only when this scope actually carries entries to hydrate: a scope
  // without rows hydrates nothing, and hand-driven protocol peers never
  // answer the pull at all.
  if (Array.isArray(scope?.services?.loader?.entries) && scope.services.loader.entries.length > 0) {
    await ensureLoaderEntryConfigs();
  }
  hydrateBridgeLoaderEntries(scope);
  configureBridgeLoaderBaseUrl(scope, baseUrl);
  const { ctxObj, services, serviceNames, lookup } = makeContextView(scope, effectiveEnv);
  const providedServices = Object.create(null);
  const isolationRealms = Object.assign(Object.create(null), scope?.isolationRealms);
  const shouldCaptureService = (ctx, key, scoped) =>
    !scoped || (Object.hasOwn(isolationRealms, key) && isolationLabel(ctx, key) === isolationRealms[key])
    || (presetScopeOf(ctx) !== undefined && !hasIsolationBoundary(ctx, key) && !serviceNames.has(key));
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
      noteGuardViolation('ctx.provide');
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      if (typeof key !== 'string' || key.length === 0) throw new TypeError('provide expects a service name');
      if (contextProps[key] && contextProps[key].type !== 'service') {
        throw new Error(`property "${key}" is already declared as ${contextProps[key].type}`);
      }
      contextProps[key] = { type: 'service' };
      const receiver = this && this !== pluginCtx ? this : (serviceHostCtx ?? pluginCtx);
      const unpublishScope = publishScopedService(receiver, key, value, activationId);
      const capture = shouldCaptureService(receiver, key, unpublishScope.scoped);
      if (capture) providedServices[key] = sanitizeJson(value);
      // Availability predicates are part of the oracle service record. The
      // bridge has no passive dependent loader to poll them, but retaining the
      // predicate keeps the surface inspectable and preserves the argument contract.
      if (check !== undefined && typeof check !== 'function') {
        throw new TypeError('provide check expects a function');
      }
      bookkeepingDisposers.add(unpublishScope);
      const removeRegistration = registerDisposer(unpublishScope);
      let unpublished = false;
      const unpublish = () => {
        if (unpublished) return false;
        unpublished = true;
        if (capture) delete providedServices[key];
        removeRegistration();
        return unpublishScope();
      };
      firePendingInjects();
      workerEvents.emit(receiver, 'internal/service', key, value);
      return unpublish;
    },
    get(name) {
      const scoped = lookupScopedService(this, name);
      const value = scoped !== undefined || hasIsolationBoundary(this, name) ? scoped : lookup(name);
      const invocation = invocationContext.getStore();
      if (name === 'workingDirectory' && value !== undefined && invocation?.workingDirectory) {
        return invocation.workingDirectory;
      }
      return activation.commandScope === undefined ? value : tracePresetService(this, serviceForCaller(this, name, value));
    },
    set(name, value) {
      noteGuardViolation('ctx.set');
      return writeServiceValue(this, name, value, activationId);
    },
    accessor(name, options) {
      noteGuardViolation('ctx.accessor');
      return pluginCtx.reflect.accessor(name, options);
    },
    mixin(source, mixins) {
      noteGuardViolation('ctx.mixin');
      return pluginCtx.reflect.mixin(source, mixins);
    },
    extend(meta) {
      noteGuardViolation('ctx.extend');
      return extendCordisContext(this, meta);
    },
    isolate(name, label) {
      return isolateCordisContext(this, name, label);
    },
    intercept(name, config) {
      noteGuardViolation('ctx.intercept');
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
      noteGuardViolation('ctx.inject');
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      const list = Array.isArray(deps) ? deps : Object.keys(deps ?? {});
      const hostCtx = this ?? serviceHostCtx ?? pluginCtx;
      const pending = { deps: list, callback, activationId, activation, ctx: hostCtx, scopeServices: services, serviceNames };
      const fiber = makeInjectionFiber(pending);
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
      return fiber;
    },
    plugin(nestedPlugin, config) {
      noteGuardViolation('ctx.plugin');
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      // Oracle Fiber nesting derives the child context from the object plugin()
      // was invoked on: an isolated or extended receiver confines the child's
      // provides and lookups to its own boundary instead of the activation root.
      const invokingCtx = this;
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
        commandScope: activation.commandScope,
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
        agentPresetCaptures: activation.agentPresetCaptures,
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
      const childBase = Object.create(invokingCtx);
      childBase.logger = childLogger;
      childBase.provide = function (key, value, check) {
        noteGuardViolation('ctx.provide');
        if (!childActivation.active) throw new Error('INACTIVE_EFFECT');
        if (typeof key !== 'string' || key.length === 0) throw new TypeError('provide expects a service name');
        if (check !== undefined && typeof check !== 'function') throw new TypeError('provide check expects a function');
        if (contextProps[key] && contextProps[key].type !== 'service') {
          throw new Error(`property "${key}" is already declared as ${contextProps[key].type}`);
        }
        contextProps[key] = { type: 'service' };
        // Isolated or extended receivers publish through their own chain, so
        // child.isolate(name).provide(name) confines exactly like the oracle.
        const receiver = this !== undefined && this !== childBase ? this : childProxy;
        const unpublishScope = publishScopedService(receiver, key, value, activationId);
        const capture = shouldCaptureService(receiver, key, unpublishScope.scoped);
        if (capture) providedServices[key] = sanitizeJson(value);
        let unpublished = false;
        const unpublish = () => {
          if (unpublished) return false;
          unpublished = true;
          if (capture) delete providedServices[key];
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
        noteGuardViolation(`ctx.on:${typeof event === 'string' ? event : String(event)}`);
        const normalized = normalizeListenerOptions(options);
        const listenerRecord = recordListenerRegistration(activation, event, normalized, onceDelegationActive, 'nested');
        const replacement = workerEvents.bail(childProxy, 'internal/listener', event, listener, normalized);
        if (replacement) return replacement;
        const innerUnsubscribe = registerEventListener(event, pluginCtx.reflect.bind(listener), normalized, childProxy);
        const unsubscribe = () => {
          if (listenerRecord) listenerRecord.disposed = true;
          return innerUnsubscribe();
        };
        childDisposerRegister(unsubscribe);
        return unsubscribe;
      };
      childBase.once = (event, listener, options) => {
        noteGuardViolation(`ctx.once:${typeof event === 'string' ? event : String(event)}`);
        let dispose = () => false;
        onceDelegationActive = true;
        try {
          dispose = childBase.on(event, function (...args) {
            dispose();
            return listener.apply(this, args);
          }, options);
        } finally {
          onceDelegationActive = false;
        }
        return dispose;
      };
      childBase.inject = function (deps, injectCallback) {
        noteGuardViolation('ctx.inject');
        if (!childActivation.active) throw new Error('INACTIVE_EFFECT');
        const list = Array.isArray(deps) ? deps : Object.keys(deps ?? {});
        const pending = { deps: list, callback: injectCallback, activationId, activation: childActivation, ctx: this ?? childProxy, scopeServices: services, serviceNames };
        const fiber = makeInjectionFiber(pending);
        if (list.every((dep) => servicePresent(dep, services, serviceNames, this ?? childProxy))) {
          scheduleInjectCallback(pending);
        } else {
          pendingInjects.push(pending);
          childDisposerRegister(() => forgetPendingInject(pending));
        }
        return fiber;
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
        parent: { fiber: invokingCtx?.fiber ?? pluginCtx.fiber },
        entry: pluginCtx.fiber?.entry,
        inject: Object.create(null),
        assertActive: assertBridgeFiberActive,
        async await() { return childReady; },
        async dispose() { await disposeChild(); },
      };
      childBase.fiber = childFiber;
      const unregisterChildRuntime = registerRuntimeFiber(nestedPlugin, childFiber);
      const childProxy = new Proxy(childBase, {
        get(target, prop, receiver) {
          if (prop === 'reflect') return makeBoundReflectFacade(receiver);
          if (typeof prop === 'string' && Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
          if (typeof prop === 'string') {
            const def = contextProps[prop];
            if (def?.type === 'accessor') {
              return def.get.call(receiver, receiver, new Error(`cannot get property "${prop}" without inject`));
            }
            const scoped = lookupScopedService(receiver, prop);
            if (scoped !== undefined || hasIsolationBoundary(receiver, prop)) return serviceForCaller(receiver, prop, scoped);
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
      childFiber.ctx = childProxy;
      let childDisposed = false;
      var disposeChild = async () => {
        if (childDisposed) return;
        childDisposed = true;
        childActivation.active = false;
        childFiber.state = FIBER_STATE.DISPOSED;
        childFiber.uid = null;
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
          // Same sync-phase bracketing as the row apply: the validateConfig
          // await above guarantees this window never overlaps the parent's
          // own synchronous phase, so sharing the flag is safe.
          activation.applySyncPhase = true;
          let applyResult;
          try {
            if (!isClassConstructor(callback)) {
              applyResult = callback.length >= 2
                ? callback(childProxy, resolvedConfig)
                : callback(childProxy);
            } else {
              const instance = new callback(childProxy, resolvedConfig);
              applyResult = instance?.[Symbol.for('cordis.init')]?.();
            }
          } finally {
            // A throwing nested apply must not leak the phase into the
            // parent's later continuations.
            activation.applySyncPhase = false;
          }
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
      noteGuardViolation(`ctx.on:${typeof event === 'string' ? event : String(event)}`);
      const normalized = normalizeListenerOptions(options);
      const receiver = serviceHostCtx ?? pluginCtx;
      // The service-host proxy is still the row's own entry context; only
      // isolate/intercept products are foreign to slot replay.
      const listenerRecord = recordListenerRegistration(activation, event, normalized, onceDelegationActive, receiver === pluginCtx || receiver === serviceHostCtx ? 'entry' : 'foreign');
      const replacement = workerEvents.bail(receiver, 'internal/listener', event, listener, normalized);
      if (replacement) return replacement;
      const innerUnsubscribe = registerEventListener(event, pluginCtx.reflect.bind(listener), normalized, receiver);
      const unsubscribe = () => {
        if (listenerRecord) listenerRecord.disposed = true;
        return innerUnsubscribe();
      };
      registerDisposer(unsubscribe);
      return unsubscribe;
    },
    once(event, listener, options) {
      noteGuardViolation(`ctx.once:${typeof event === 'string' ? event : String(event)}`);
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      let dispose = () => false;
      onceDelegationActive = true;
      try {
        dispose = pluginCtx.on(event, function (...args) {
          dispose();
          return listener.apply(this, args);
        }, options);
      } finally {
        onceDelegationActive = false;
      }
      return dispose;
    },
    emit(...args) {
      // Advisor rule: any dispatch during apply reaches listeners that in the
      // oracle would not exist yet once rows sleep — pinning resident.
      noteGuardViolation('ctx.emit');
      workerEvents.emit(...args);
      const name = typeof args[0] === 'object' || typeof args[0] === 'function' ? args[1] : args[0];
      notifyHost(name, args.slice(typeof args[0] === 'object' || typeof args[0] === 'function' ? 2 : 1));
    },
    waterfall(...args) {
      noteGuardViolation('ctx.emit');
      return workerEvents.waterfall(...args);
    },
    async parallel(...args) {
      noteGuardViolation('ctx.emit');
      return workerEvents.parallel(...args);
    },
    async serial(...args) {
      noteGuardViolation('ctx.emit');
      return workerEvents.serial(...args);
    },
    bail(...args) {
      noteGuardViolation('ctx.emit');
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
        noteGuardViolation('ctx.set');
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
    // No string `root` property: oracle cordis exposes the root context only
    // through the `Context.root` symbol (vendor/cordis context.ts), so a
    // plugin reading `ctx.root` hits the resolution path and throws without an
    // inject declaration — the oracle-faithful outcome the market sweep
    // observes for auto-update.
    logger: loggerService,
    [CORDIS_ROOT_SYMBOL]: getWorkerRootContext(),
    [CORDIS_ISOLATE_SYMBOL]: isolationRealms,
    [CORDIS_INTERCEPT_SYMBOL]: Object.create(null),
  });

  // Oracle binds one ReflectService per Context (context.ts:80), so a service
  // constructor's ctx.reflect.provide publishes through the fiber's own
  // isolation chain. The bridge keeps one shared reflect object on the
  // activation root; the facade rebinds the scope-sensitive verbs to the
  // accessing receiver instead.
  const makeBoundReflectFacade = (receiver) => {
    const facade = Object.create(pluginCtx.reflect);
    facade.provide = (key, instance, check) => receiver.provide(key, instance, check);
    facade.get = (name, strict = true) => {
      const value = receiver.get(name);
      if (!strict || value === undefined) return value;
      const owner = serviceOwnerInScope(receiver, name);
      if (owner === 'cordis-core' || owner === 'bridge-projection') return value;
      const ownerActivation = typeof owner === 'string' ? activations.get(owner) : undefined;
      return ownerActivation && !ownerActivation.active ? undefined : value;
    };
    facade.set = (name, value) => writeServiceValue(receiver, name, value, activationId);
    facade.notify = (names, filter) => {
      firePendingInjects();
      for (const name of names) {
        const value = pluginCtx.get.call(receiver, name);
        if (typeof filter === 'function' && !filter(receiver, name)) continue;
        workerEvents.emit(receiver, 'internal/service', name, value);
      }
    };
    return facade;
  };

  // Service property access (ctx.tools, ctx.fs, ...) follows the oracle proxy
  // order: own context properties (including a scoped service boundary's
  // deliberate shadow) win first, then the live worker registry, then the
  // serializable service facts supplied in the activation scope.
  // `root` is deliberately absent: oracle cordis exposes the root context only
  // through the `Context.root` symbol, so a string `ctx.root` read hits the
  // resolution path and throws without an inject declaration.
  const ctxMethodNames = new Set([
    'provide', 'effect', 'inject', 'on', 'once', 'emit', 'waterfall', 'parallel', 'serial', 'bail', 'reflect', 'logger', 'fiber', 'set', 'accessor', 'mixin', 'extend', 'isolate', 'intercept', 'runtime', 'registry',
    'get', 'ctx', 'dshHomePath', 'dshPath',
  ]);
  const proxiedCtx = new Proxy(pluginCtx, {
    get(target, prop, receiver) {
      if (prop === 'reflect') return makeBoundReflectFacade(receiver);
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
          // Oracle reflect.ts: an unresolvable property in a fibered context
          // throws instead of yielding undefined — lenient undefined here let
          // activating plugins survive reads the oracle rejects.
          throw error;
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

  const presetScope = retainPresetScope(activation.commandScope, activation);
  pluginCtx[presetScopeContext] = presetScope;
  const loaderEntry = registerBridgeLoaderEntry(activationId, params.id, resolvedName, config ?? {}, activation.commandScope);
  activation.loaderEntry = loaderEntry;
  const fiberInject = [...declaredInject];
  for (const name of entryInject) {
    if (!fiberInject.includes(name)) fiberInject.push(name);
  }
  attachBridgeFiber(loaderEntry, activationId, pluginCtx, proxiedCtx, plugin, configSchema, resolvedConfig, fiberInject);
  const unregisterRuntime = registerRuntimeFiber(plugin, pluginCtx.fiber);
  if (unregisterRuntime) {
    bookkeepingDisposers.add(unregisterRuntime);
    registerDisposer(unregisterRuntime);
  }

  try {
    loaderEntry.fiber.effectiveConfig = resolvedConfig;
    setBridgeFiberState(loaderEntry.fiber, FIBER_STATE.LOADING);
    let applyCtx = proxiedCtx;
    const target = presetScope === undefined ? undefined : resolveSpecifier(specifier, baseUrl);
    if (target?.startsWith('file:')) {
      let scopeTarget;
      try {
        scopeTarget = createRequire(target).resolve('@deepseek-ai/dsh-scope');
      } catch (error) {
        if (error?.code !== 'MODULE_NOT_FOUND') throw error;
      }
      if (scopeTarget) {
        const { createScope } = await import(pathToFileURL(scopeTarget).href);
        applyCtx = createScope(proxiedCtx, presetScope.oracleKey).ctx;
        serviceHostCtx = applyCtx;
        loaderEntry.ctx = loaderEntry.fiber.ctx = applyCtx;
      }
    }
    let applyResult;
    // The activation owns every capture whose registering call descends from
    // this apply, including continuations after the body's own awaits;
    // oracle registrations commit against the fiber regardless of timing.
    activation.applySyncPhase = true;
    activationContext.run(activation, () => {
      if (typeof plugin === 'function') {
        if (Object.prototype.hasOwnProperty.call(plugin, 'apply') && typeof plugin.apply === 'function') {
          applyResult = plugin.apply(applyCtx, resolvedConfig);
        } else if (isClassConstructor(plugin)) {
          const instance = new plugin(applyCtx, resolvedConfig);
          applyResult = instance?.[Symbol.for('cordis.init')]?.();
        } else {
          applyResult = plugin(applyCtx, resolvedConfig);
        }
      } else if (plugin && typeof plugin.apply === 'function') {
        applyResult = plugin.apply(applyCtx, resolvedConfig);
      } else {
        throw new TypeError(`invalid plugin export for ${specifier}: expected function, class, or { apply }`);
      }
    });
    activation.applySyncPhase = false;
    await applyResult;
    if (pendingEffects.length > 0) {
      await Promise.all(pendingEffects);
    }
    setBridgeFiberState(loaderEntry.fiber, FIBER_STATE.ACTIVE);
    finishGuard(activation);
  } catch (error) {
    finishGuard(activation);
    activation.active = false;
    if (loaderEntry.fiber) {
      setBridgeFiberState(loaderEntry.fiber, FIBER_STATE.FAILED);
      loaderEntry.fiber.uid = null;
    }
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
    otherEffects: activation.disposers.filter((disposer) => !bookkeepingDisposers.has(disposer)).length,
    logs: activation.logs.splice(0),
    toolCaptures: activation.toolCaptures,
    commandCaptures: activation.commandCaptures,
    promptSectionCaptures: activation.promptSectionCaptures,
    webRouteCaptures: activation.webRouteCaptures,
    webIndexTapCaptures: activation.webIndexTapCaptures,
    llmAdapterCaptures: activation.llmAdapterCaptures,
    llmDirectoryCaptures: activation.llmDirectoryCaptures,
    webUpgradeCaptures: activation.webUpgradeCaptures,
    agentPresetCaptures: activation.agentPresetCaptures,
    guardVerdict: activation.guardVerdict,
    captureOrder: activation.captureOrder,
    // Pre-settle-disposed registrations drop out of the recording entirely;
    // the slot machinery replays only what the plugin kept.
    listenerRecords: (activation.listenerRecords ?? []).filter((record) => !record.disposed),
  };
}

// Every capture push funnels here so the recording can reconstruct the exact
// registration order across capture kinds — ordering decides precedence when
// names overlap, and callback ids only exist for invocable captures.
function recordCaptureOrder(activation, kind, name) {
  if (!activation || !Array.isArray(activation.captureOrder)) return;
  activation.captureOrder.push({ kind, name: typeof name === 'string' ? name : '', sequence: activation.nextCaptureSeq++ });
}

function installAsleepStandIns(state, params) {
  let installed = 0;
  // The projection is shared across activations and created lazily on first
  // use; an asleep registration can arrive before any activation needed it.
  if ((params.tools ?? []).length > 0 && serviceRegistry.tools === undefined) {
    serviceRegistry.tools = makeToolsProjection();
    serviceOwners.set('tools', 'bridge-projection');
  }
  // Oracle parity: a name another registration already holds is an error,
  // never a silent skip. All collisions are validated before any
  // installation — a half-installed surface from a mid-loop throw would
  // diverge exactly like the partial activation the oracle never commits.
  for (const capture of params.tools ?? []) {
    if (typeof serviceRegistry.tools?.has === 'function' && serviceRegistry.tools.has(capture.name, capture.routingKey)) {
      throw new Error(`tool "${capture.name}" is already registered`);
    }
  }
  for (const capture of params.tools ?? []) {
    if (serviceRegistry.tools?.installStandIn === undefined) break;
    state.disposers.push(serviceRegistry.tools.installStandIn(capture, params.ownerId));
    installed += 1;
  }
  if ((params.commands ?? []).length > 0 && serviceRegistry.commands === undefined) {
    serviceRegistry.commands = makeCommandsProjection();
    serviceOwners.set('commands', 'bridge-projection');
  }
  for (const capture of params.commands ?? []) {
    if (serviceRegistry.commands?.installStandIn === undefined) break;
    state.disposers.push(serviceRegistry.commands.installStandIn(capture, params.ownerId));
    installed += 1;
  }
  if ((params.promptSections ?? []).length > 0 && serviceRegistry.systemPrompt === undefined) {
    serviceRegistry.systemPrompt = makeSystemPromptProjection();
    serviceOwners.set('systemPrompt', 'bridge-projection');
  }
  for (const capture of params.promptSections ?? []) {
    if (serviceRegistry.systemPrompt?.installStandIn === undefined) break;
    state.disposers.push(serviceRegistry.systemPrompt.installStandIn(capture, params.ownerId));
    installed += 1;
  }
  return installed;
}

function handleRegisterAsleep(params) {
  const { ownerId } = params;
  if (typeof ownerId !== 'string' || ownerId.length === 0) throw new TypeError('registerAsleep requires an ownerId');
  if (asleepOwners.has(ownerId)) throw new Error(`owner ${ownerId} is already registered asleep`);
  const state = { disposers: [], promise: null, params, cancelled: false };
  let installed = installAsleepStandIns(state, params);
  // The row must look exactly as awake in the loader surface: an asleep
  // plugin is oracle-invisibly absent only in memory, never in entries.
  if (typeof params.entryId === 'string') {
    const entry = loaderEntries.get(params.entryId);
    if (entry && !entry.fiber) {
      entry.fiber = {
        state: FIBER_STATE.ACTIVE,
        uid: null,
        entry,
        asleep: true,
        listeners: { clear() {} },
      };
      entry._initTask = entry._initTask ?? Promise.resolve();
    }
  }
  asleepOwners.set(ownerId, state);
  return { ownerId, installed };
}

function handleUnregisterAsleep(params) {
  const { ownerId } = params;
  const state = asleepOwners.get(ownerId);
  if (!state) return { ownerId, removed: false };
  // Cancellation is checked when an in-flight wake settles: a plugin the host
  // disabled mid-wake must not end up active, and its stand-ins must not be
  // reinstalled from orphaned state.
  state.cancelled = true;
  for (const dispose of state.disposers.splice(0)) dispose();
  // The fake fiber must not outlive the asleep registration — the row would
  // otherwise keep a uid-null fiber that nothing can dispose.
  const entryId = state.params?.entryId;
  if (typeof entryId === 'string') {
    const entry = loaderEntries.get(entryId);
    if (entry?.fiber?.asleep === true) entry.fiber = undefined;
  }
  asleepOwners.delete(ownerId);
  return { ownerId, removed: true };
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

async function handleInvokeCordisInspect({ invocationId, request }) {
  const inspect = serviceRegistry.cordisInspect;
  if (!inspect) throw new Error('Cordis inspection is unavailable');
  if (request.kind === 'list') return { data: sanitizeJson(inspect.list()) };
  if (request.kind !== 'query') throw new Error('unknown Cordis inspection operation');
  const controller = new AbortController();
  activeInvocations.set(invocationId, controller);
  try {
    const { platform, provider, method, input, agent } = request;
    const result = await inspect.query(platform, provider, method, input, agent, controller.signal);
    return { data: sanitizeJson(result) };
  } catch (error) {
    return { error: { message: error?.message ?? String(error), code: error?.code, name: error?.name } };
  } finally {
    activeInvocations.delete(invocationId);
  }
}
// Exec objects of bridged tool calls, kept until the native `tools/result`
// arrives so listeners see the same object identity the tool saw.
const toolExecByCallId = new Map();

function deliverToolResult(args) {
  if (!args || typeof args.callId !== 'string') return;
  const exec = toolExecByCallId.get(args.callId) ?? { callId: args.callId, name: args.name };
  toolExecByCallId.delete(args.callId);
  // Listeners append durable events (for example `deliverables/presented`)
  // after the tool settled, outside any pre-step.
  const agentId = typeof args.agentId === 'string' ? args.agentId : undefined;
  const context = {
    agentId,
    appendSessionEvent(kind, data) {
      void hostServiceCall('agents/appendEvent', { agentId, kind, data })
        .catch((error) => console.error('tools/result session append', error));
    },
  };
  void invocationContext.run(context, () => workerEvents.parallel({}, 'tools/result', exec, args.result ?? {}))
    .catch((error) => console.error('tools/result', error));
}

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
  if (kind === 'presentationMeta') {
    return sanitizeJson(definition.output?.presentationMeta?.(args, value)) ?? null;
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
  const execShim = Object.assign({}, facts, {
    rootCallId: facts.rootCallId ?? facts.callId,
    arguments: args,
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
  delete execShim.captureFileIntents;
  if (typeof facts.callId === 'string') toolExecByCallId.set(facts.callId, execShim);
  const invokeBody = async () => {
    try {
      const agentFacts = facts.agent ?? undefined;
      let agent;
      if (agentFacts && typeof agentFacts === 'object') {
        const sessionFacts = agentFacts.session ?? {};
        if (serviceOwners.get('agents') === 'bridge-projection' && agentFacts.scopeKey) {
          const live = await hostServiceCall('agents/resolveToolAgent', {
            agentId: agentFacts.id,
            scopeKey: agentFacts.scopeKey,
          });
          if (!live) throw new Error('the calling agent is no longer live');
          applyAgentFacts(live);
          agent = mirrorAgent(live.id);
          agent.session.id = sessionFacts.id;
          agent.session.workingDirectory = sessionFacts.workingDirectory;
          agent.session.header.id = sessionFacts.header?.id;
          agent.session.turnBoundary = sessionFacts.turnBoundary ?? undefined;
        } else {
          const session = Object.assign({}, sessionFacts);
          session.requestContext = () => sessionFacts.requestContext ?? undefined;
          agent = Object.assign({}, agentFacts, { session });
        }
        agent.session.requestHeader = () => sessionFacts.requestHeader ?? null;
      }
      controller.signal.throwIfAborted();
      execShim.agent = agent;
      const workingDirectory = invocationId && agent ? makeWorkingDirectoryProjection({ cwd: facts.cwd }) : undefined;
      const result = await invocationContext.run(
        { invocationId, exec: execShim, agentId: agent?.id, requestContext: facts.agent?.session?.requestContext ?? undefined,
          workingDirectory, sandboxPolicy: params.sandboxPolicy, deepseekAuth: params.deepseekAuth,
          captureFileIntents: facts.captureFileIntents },
        () => definition.execute(args, execShim),
      );
      return {
        value: sanitizeJson(result),
        deferredContexts,
        concludesTurn,
      };
    } catch (error) {
      if (error?.name === 'SandboxEscalationError' && error.code === 'SANDBOX_ESCALATION_REJECTED') {
        return { sandboxRejection: error.message };
      }
      throw error;
    } finally {
      if (invocationId) {
        activeInvocations.delete(invocationId);
      }
    }
  };
  return await invokeBody();
}

async function handleInvokeCommand(params) {
  const { callbackId, invocationId, facts } = params;
  const record = commandCallbacks.get(callbackId);
  if (!record || record.activation?.active === false) {
    throw new Error(`unknown command callback ${callbackId}: the registering plugin has been disposed or never mirrored`);
  }
  const { definition } = record;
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
    const result = await activationContext.run(record.activation, () => definition.handler(invocation));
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
let webAppUrl;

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
  // The canonical native facade exposes identity, liveness and the admitted
  // principal's kind. Rehydrate exactly those facts in the oracle's object
  // shape; interaction and disposal authority remain host-owned.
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
  const peer = {
    id: typeof facts.id === 'string' ? facts.id : '',
    signal,
  };
  if (typeof facts.principalKind === 'string') peer.principal = Object.freeze({ kind: facts.principalKind });
  return peer;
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

// Native model requests made while a plugin listens on `llm/stream`. The
// listeners run as the oracle's waterfall around the call; the terminal
// performs the native provider's HTTP request through `globalThis.fetch`, so
// fetch interceptors installed by those listeners see and may rewrite it.
const modelFetchScopes = new Map();
let nextModelFetchScope = 1;

async function handleModelFetch(params) {
  const { operation, payload } = params ?? {};
  if (operation === 'begin') {
    if (!(lifecycleListeners.get('llm/stream')?.length)) return { passthrough: true };
    const scopeId = `model-fetch-${nextModelFetchScope++}`;
    const controller = new AbortController();
    let deliver;
    const requested = new Promise((resolve) => { deliver = resolve; });
    const terminal = () => (async function* modelFetchTerminal() {
      const request = await requested;
      if (!request) return;
      if (typeof request.adapterStream === 'function') {
        // A plugin-registered provider adapter streams inside the listener chain.
        yield* request.adapterStream();
        return;
      }
      const response = await globalThis.fetch(request.url, {
        method: request.method,
        headers: request.headers,
        body: request.bodyBase64 === undefined ? undefined : Buffer.from(request.bodyBase64, 'base64'),
        signal: controller.signal,
      });
      yield { [MODEL_FETCH_HEAD]: true, status: response.status, headers: [...response.headers.entries()] };
      if (response.body) {
        for await (const chunk of response.body) yield { [MODEL_FETCH_CHUNK]: Buffer.from(chunk) };
      }
    })();
    const options = { ...(payload?.options ?? {}), signal: controller.signal };
    const iterable = await workerEvents.waterfall(null, 'llm/stream', options, terminal);
    const iterator = iterable[Symbol.asyncIterator]();
    modelFetchScopes.set(scopeId, { deliver, controller, iterator });
    return { scopeId };
  }
  const state = modelFetchScopes.get(payload?.scopeId);
  if (operation === 'close') {
    if (!state) return {};
    modelFetchScopes.delete(payload.scopeId);
    state.deliver(undefined);
    state.controller.abort();
    await state.iterator.return?.();
    return {};
  }
  if (!state) throw new Error(`unknown model fetch scope ${payload?.scopeId}`);
  if (operation === 'send') {
    state.deliver(payload.request);
    const first = await state.iterator.next();
    if (first.done || first.value?.[MODEL_FETCH_HEAD] !== true) {
      throw new Error('an llm/stream listener replaced the model stream; the native provider request was not sent');
    }
    return { status: first.value.status, headers: first.value.headers };
  }
  if (operation === 'next') {
    const next = await state.iterator.next();
    if (next.done) return { done: true };
    const chunk = next.value?.[MODEL_FETCH_CHUNK];
    if (!Buffer.isBuffer(chunk)) throw new Error('an llm/stream listener yielded a value that is not a response chunk');
    return { done: false, chunkBase64: chunk.toString('base64') };
  }
  throw new Error(`unknown model fetch operation ${operation}`);
}
const MODEL_FETCH_HEAD = Symbol('modelFetchHead');
const MODEL_FETCH_CHUNK = Symbol('modelFetchChunk');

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
    const scope = payload?.scopeId === undefined ? undefined : modelFetchScopes.get(payload.scopeId);
    if (scope) {
      // Run the adapter as the terminal of the call's open llm/stream
      // listener chain, so listeners wrap this provider like any other.
      const options = { ...(payload?.options ?? {}), signal: scope.controller.signal };
      scope.deliver({ adapterStream: () => record.adapter.stream(options) });
      llmStreamStates.set(streamId, { callbackId, controller: scope.controller, iterator: scope.iterator });
      return { streamId };
    }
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
  // `undefined`: no snapshot ever existed; `null`: none is retained, because a
  // replacement surface event (compaction) cited the retained message.
  let retained;
  for (const event of session.events ?? []) {
    if (event?.type === 'user/message' && event.data?.source?.kind === 'runtime-context') {
      retained = { seq: event.seq, sections: event.data.source.sections ?? [] };
    } else if (retained
      && (event?.surfaceOp?.op === 'replace' || event?.surfaceOp?.replace !== undefined)
      && Array.isArray(event.sourceEventSeqs)
      && event.sourceEventSeqs.includes(retained.seq)) {
      retained = null;
    }
  }
  const previous = retained?.sections;
  if (retained === undefined && sections.length === 0) return undefined;
  if (previous !== undefined && sameJson(previous, sections)) return undefined;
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

function preStepInbox(nextStep, edits) {
  return {
    nextStep,
    prepend(target, message) {
      if (target !== 'next-step') throw new Error(`unsupported pre-step inbox target ${target}`);
      nextStep.unshift(message);
      edits.push({ kind: 'prepend', message });
    },
    replace(id, message) {
      const index = nextStep.findIndex((pending) => pending.id === id);
      if (index < 0) return false;
      nextStep[index] = message;
      edits.push({ kind: 'replace', id, message });
      return true;
    },
    remove(id) {
      const index = nextStep.findIndex((pending) => pending.id === id);
      if (index < 0) return false;
      nextStep.splice(index, 1);
      edits.push({ kind: 'remove', id });
      return true;
    },
  };
}

// Generic host-driven event waterfall: the native side enters the worker's
// event plane exactly as the oracle's in-process emitters do, so listeners
// registered by plugins decide in oracle order. The null fallback yields
// undefined when no listener decides, serialized as null on the wire.
async function handleInvokeWaterfall(params) {
  const controller = new AbortController();
  const invocationId = params.invocationId;
  if (typeof invocationId === 'string') activeInvocations.set(invocationId, controller);
  try {
    // The fallback is part of the invocation contract, not a worker choice:
    // the oracle emitter owns each event's default (tools/pre-execute falls
    // back to {kind:'allow'}), so the host passes it through verbatim.
    return await invocationContext.run(
      { invocationId, waterfall: params.name },
      () => workerEvents.waterfall(null, params.name, params.input, () => params.fallback),
    );
  } finally {
    if (typeof invocationId === 'string') activeInvocations.delete(invocationId);
  }
}

async function handleInvokePreStep(params) {
  const session = applySessionEventsToMirror(params.agentId, params);
  const agent = mirrorAgent(params.agentId);
  agent.routingKey = params.routingKey ?? undefined;
  await announceAgent(agent);
  const controller = new AbortController();
  const invocationId = params.invocationId;
  let appends = Promise.resolve();
  const inboxEdits = [];
  const inbox = preStepInbox(params.nextStepInbox ?? [], inboxEdits);
  const invocation = {
    agentId: agent.id,
    invocationId,
    inbox,
    appendSessionEvent(kind, data) {
      const eventData = sanitizeJson(data);
      appends = appends.then(async () => {
        const sessionEvents = await hostInvoke('session', 'append', { kind, data: eventData, from: session.seq });
        applySessionEventsToMirror(agent.id, { sessionEvents });
      });
      void appends.catch(() => undefined);
    },
  };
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
    // Listeners compare claimed messages by identity (`messages.includes(message)`);
    // keep the fallback entries that are claimed messages as the same objects.
    const claimedMessages = payload.messages;
    let fallbackMessages = (params.fallbackMessages ?? []).map((message) =>
      claimedMessages.find((claimed) => claimed?.id !== undefined && claimed.id === message?.id) ?? message);
    let promptSections = [];
    if (serviceRegistry.systemPrompt !== undefined) {
      const assembly = await invocationContext.run(invocation, () => serviceRegistry.systemPrompt.assemble({
        agent,
        session,
        scope: agent,
        signal: controller.signal,
        modelSelection: params.modelSelection,
        nativeRuntimeContexts: params.nativeRuntimeContexts,
        values: { model: params.modelSelection?.model, provider: params.modelSelection?.provider },
      }));
      await appends;
      promptSections = assembly.sections;
      if (!fallbackMessages.some((message) => message?.source?.kind === 'runtime-context')) {
        const runtime = projectRuntimeContextMessage(session, runtimeContextSectionsFromAssembly(assembly));
        if (runtime !== undefined) fallbackMessages.push(runtime);
      }
    }
    const fallback = () => ({
      kind: 'enter',
      messages: fallbackMessages,
      startsRequestSeries: false,
    });
    if (params.runtimeContextOnly === true) {
      // A request retry re-projects only the runtime-context snapshot, as the
      // oracle's per-attempt `runtimeContext.project(sections)`; other
      // `agent/pre-step` listeners already ran for this step.
      await appends;
      return { decision: sanitizeJson(fallback()), inboxEdits: [], promptSections: sanitizeJson(promptSections) };
    }
    const decision = await invocationContext.run(invocation, () =>
      workerEvents.waterfall(agentEventReceiver(agent), 'agent/pre-step', payload, fallback));
    if (session?.seq !== undefined) {
      // Ensure worker session projections observed the complete suffix before
      // any listener state is serialized back through the decision path.
      session.seq = Math.max(session.seq, session.events.length);
    }
    return { decision: sanitizeJson(decision), inboxEdits: sanitizeJson(inboxEdits), promptSections: sanitizeJson(promptSections) };
  } finally {
    try {
      await appends;
    } finally {
      if (typeof invocationId === 'string') activeInvocations.delete(invocationId);
    }
  }
}

async function handleInvokeAuthorizationFlow(params) {
  const { callbackId, sessionId, invocationId, method } = params;
  const flow = authorizationFlows.get(callbackId);
  if (!flow) throw new Error(`unknown authorization flow ${callbackId}: the registering plugin has been disposed`);
  const controller = new AbortController();
  if (invocationId) activeInvocations.set(invocationId, controller);
  const call = (op, extra) => hostServiceCall(`authorization/session/${op}`, { sessionId, ...extra });
  const session = {
    method,
    signal: controller.signal,
    commit(record) {
      return call('commit', { record: sanitizeJson(record) }).then(() => undefined);
    },
    notify(notice) {
      call('notify', { notice: sanitizeJson(notice) }).catch(() => undefined);
    },
    prompt(prompt) {
      return call('prompt', { prompt: sanitizeJson(prompt) });
    },
  };
  try {
    await flow.run(session);
    return null;
  } finally {
    if (invocationId) activeInvocations.delete(invocationId);
  }
}

function makeAuthorizationProjection() {
  // Oracle `AuthorizationService.registerFlow`: the runner stays in the
  // worker; the native service owns the registry and attempts. Synchronous
  // queries (`list`, `describe`) have no worker projection.
  return {
    registerFlow(flow) {
      if (!flow || typeof flow.run !== 'function') {
        throw new TypeError('authorization.registerFlow expects a flow with run()');
      }
      const callbackId = `auth-flow-${nextCallbackId++}`;
      authorizationFlows.set(callbackId, flow);
      const registered = hostServiceCall('authorization/registerFlow', {
        callbackId,
        key: flow.key,
        label: flow.label,
        methods: sanitizeJson(flow.methods),
      });
      registered.catch((error) => {
        authorizationFlows.delete(callbackId);
        process.stderr.write(`authorization.registerFlow(${flow.key}) failed: ${error?.message ?? error}\n`);
      });
      let disposed = false;
      const dispose = () => {
        if (disposed) return;
        disposed = true;
        authorizationFlows.delete(callbackId);
        registered
          .then(() => hostServiceCall('authorization/unregisterFlow', { callbackId }))
          .catch(() => undefined);
      };
      // A flow outlives no plugin: the registering activation withdraws it
      // after its own teardown even when the row never calls the disposer.
      ownActivationResource(activationContext.getStore(), dispose);
      return dispose;
    },
    cancel(key) {
      hostServiceCall('authorization/cancel', { key }).catch(() => undefined);
    },
    begin(request) {
      const interaction = request?.interaction ?? {};
      const notifyId = registerWorkerFunction((notice) => { interaction.notify?.(notice); });
      const promptId = registerWorkerFunction((prompt) => interaction.prompt(prompt));
      const beginId = `auth-begin-${nextCallbackId++}`;
      const signal = request?.signal;
      const onAbort = () => { hostServiceCall('authorization/abortBegin', { beginId }).catch(() => undefined); };
      signal?.addEventListener?.('abort', onAbort, { once: true });
      return hostServiceCall('authorization/begin', {
        beginId,
        key: request?.key,
        method: request?.method,
        notifyId,
        promptId,
        aborted: signal?.aborted === true,
      }).finally(() => {
        signal?.removeEventListener?.('abort', onAbort);
        workerFunctions.delete(notifyId);
        workerFunctions.delete(promptId);
      });
    },
  };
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

const STDIN_CLOSE_SHUTDOWN_GRACE_MS = 5000;
let workerShutdownPromise;

function handleShutdown() {
  if (!workerShutdownPromise) {
    workerShutdownPromise = (async () => {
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
    })();
  }
  return workerShutdownPromise;
}

let stdinCloseShutdownStarted = false;
function shutdownAfterStdinClose() {
  // Both the stdin-close hook and the parent-liveness backstop can fire for
  // one host death; only the first runs the teardown.
  if (stdinCloseShutdownStarted) return;
  stdinCloseShutdownStarted = true;
  // Protocol and diagnostic output also belong to the closed host pipes.
  // Swallow asynchronous EPIPEs here so a disposal-time log cannot preempt
  // the rest of teardown by crashing the worker.
  process.stdout.on('error', () => {});
  process.stderr.on('error', () => {});
  // EOF means no host response can ever arrive, even for a call already in
  // flight. Unblock those callers before disposal so one dead host dependency
  // cannot starve every later disposer behind the force-exit watchdog.
  workerInputClosed = true;
  rejectPendingHostInteractions();
  // A suspended promise cannot make progress after the last active handle is
  // gone, so the worker may exit naturally then. Keep only plugin-owned handles
  // from extending this orphan past a bounded grace period.
  const forceExit = setTimeout(() => process.exit(0), STDIN_CLOSE_SHUTDOWN_GRACE_MS);
  forceExit.unref();
  handleShutdown().catch((error) => {
    writeErr('dsh: worker shutdown after stdin close failed:', error?.message ?? error);
  }).finally(() => {
    clearTimeout(forceExit);
    process.exit(0);
  });
}

const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });
// stdin is the host-owned control pipe. The kernel closes it when the host
// dies; plugin-owned timers, servers, or subprocesses otherwise keep Node
// alive after that EOF. Reuse the explicit shutdown path so teardown remains
// reverse-ordered even when the close races an in-flight shutdown request.
rl.once('close', shutdownAfterStdinClose);

// Backstop for the cases where stdin EOF never arrives — for example a host
// crash that leaves a descendant of the pipe chain alive. When the worker is
// reparented to launchd (ppid 1) its original host is gone, so the same
// shutdown path runs.
const parentLivenessWatch = setInterval(() => {
  if (process.ppid === 1) {
    clearInterval(parentLivenessWatch);
    if (!workerInputClosed) shutdownAfterStdinClose();
  }
}, 2000);
parentLivenessWatch.unref();

// Each plugin can carry its own copy of the class, so the base class is
// recognized by name.
function harnessIdentity(error) {
  if (!(error instanceof Error) || typeof error.code !== 'string') return undefined;
  for (let proto = Object.getPrototypeOf(error); proto; proto = Object.getPrototypeOf(proto)) {
    if (/^HarnessError(\$\d+)?$/.test(proto.constructor?.name ?? '')) return [error.name, error.code];
  }
  return undefined;
}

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
      result = await handleEval(params);
    } else if (method === 'inspect') {
      result = await handleInspect(params);
    } else if (method === 'resolveEntry') {
      result = handleResolveEntry(params);
    } else if (method === 'activate') {
      result = await handleActivate(params);
    } else if (method === 'registerAsleep') {
      result = handleRegisterAsleep(params);
    } else if (method === 'unregisterAsleep') {
      result = handleUnregisterAsleep(params);
    } else if (method === 'dispose') {
      result = await handleDispose(params);
    } else if (method === 'resolveAgentTools') {
      // Availability predicates read Session projections, so the mirror has to
      // be current before they run.
      applySessionEventsToMirror(params.agentId, params.session ?? {});
      const agent = mirrorAgent(params.agentId);
      agent.routingKey = params.routingKey ?? undefined;
      result = await serviceRegistry.tools?.resolveRoute(agent, params.modelSelection, params.deepseekAuth) ?? [];
    } else if (method === 'invokePreStep') {
      result = await handleInvokePreStep(params);
    } else if (method === 'invokeWaterfall') {
      result = await handleInvokeWaterfall(params);
    } else if (method === 'setWebAppUrl') {
      webAppUrl = params.url;
      result = null;
    } else if (method === 'invoke') {
      result = await handleInvoke(params);
    } else if (method === 'invokeCordisInspect') {
      result = await handleInvokeCordisInspect(params);
    } else if (method === 'invokeCommand') {
      result = await handleInvokeCommand(params);
    } else if (method === 'invokeWorkerFunction') {
      result = await handleInvokeWorkerFunction(params);
    } else if (method === 'invokeAuthorizationFlow') {
      result = await handleInvokeAuthorizationFlow(params);
    } else if (method === 'invokeWebRoute') {
      result = await handleInvokeWebRoute(params);
    } else if (method === 'invokeWebUpgrade') {
      result = await handleInvokeWebUpgrade(params);
    } else if (method === 'collectDesktopIndexInjections') {
      const rows = [];
      const peer = { id: params.id, principal: { kind: 'owner' } };
      workerEvents.emit('webserver/index-inject', rows, peer);
      result = rows;
    } else if (method === 'invokeWebIndexTap') {
      result = await handleInvokeWebIndexTap(params);
    } else if (method === 'invokeLlmAdapter') {
      result = await handleInvokeLlmAdapter(params);
    } else if (method === 'modelFetch') {
      result = await handleModelFetch(params);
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
        harness: harnessIdentity(error),
      },
    }) + '\n');
  }
});
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn worker_script_cache_paths_are_stable_and_content_addressed() {
        let directory = probe_dir("worker-script-cache");
        let first = cached_worker_script(&directory, "one").unwrap();
        assert_eq!(first, cached_worker_script(&directory, "one").unwrap());
        assert_eq!(fs::read_to_string(&first).unwrap(), "one");
        let second = cached_worker_script(&directory, "two").unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read_to_string(&second).unwrap(), "two");
        fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn desktop_index_injections_follow_plugin_activation() {
        let bridge = NodeJsBridge::default();
        assert!(
            bridge
                .collect_desktop_index_injections("owner")
                .await
                .unwrap()
                .is_empty()
        );
        assert!(bridge.worker.lock().await.is_none());

        let directory = probe_dir("desktop-index");
        let plugin = directory.join("index.mjs");
        fs::write(
            &plugin,
            r#"
export function apply(ctx) {
  ctx.on('webserver/index-inject', (rows, peer) => {
    if (peer.principal.kind === 'owner') {
      rows.push({ kind: 'global', name: 'widgetPeer', value: peer.id });
    }
  });
}
"#).unwrap();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("desktop-index", plugin.to_string_lossy().into_owned()),
                &EvalScope::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            bridge.collect_desktop_index_injections("owner").await.unwrap(),
            vec![json!({ "kind": "global", "name": "widgetPeer", "value": "owner" })],
        );
        bridge.dispose_plugin(&activation.activation_id).await.unwrap();
        assert!(bridge.collect_desktop_index_injections("owner").await.unwrap().is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn cordis_inspect_calls_the_live_worker_registry() {
        let bridge = NodeJsBridge::default();
        let directory = probe_dir("inspect");
        let plugin = directory.join("inspect.mjs");
        fs::write(
            &plugin,
            r#"
export function apply(ctx) {
  ctx.provide('cordisInspect', {
    list() { return [{ id: 'live-provider' }]; },
    async query(platform, provider, method, input, agent, signal) {
      signal.throwIfAborted();
      if (method !== 'read') {
        throw Object.assign(new Error('Unknown method'), { code: 'INSPECT_METHOD_NOT_FOUND' });
      }
      return { platform, provider, input, agentId: agent.id };
    },
  });
}
"#,
        )
        .unwrap();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("inspect", plugin.to_string_lossy().into_owned()),
                &EvalScope::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            bridge
                .invoke_cordis_inspect("inspect-test", json!({ "kind": "list" }))
                .await
                .unwrap()["data"],
            json!([{ "id": "live-provider" }])
        );
        let mut request = json!({
            "kind": "query", "platform": "host", "provider": "live-provider", "method": "read", "input": 42,
            "agent": { "id": "agent" },
        });
        let result = bridge
            .invoke_cordis_inspect("inspect-test", request.clone())
            .await
            .unwrap();
        assert_eq!(
            result["data"],
            json!({ "platform": "host", "provider": "live-provider", "input": 42, "agentId": "agent" })
        );
        request["method"] = json!("missing");
        let result = bridge
            .invoke_cordis_inspect("inspect-test", request)
            .await
            .unwrap();
        assert_eq!(result["error"]["code"], "INSPECT_METHOD_NOT_FOUND");
        bridge
            .dispose_plugin(&activation.activation_id)
            .await
            .unwrap();
        assert!(
            bridge
                .invoke_cordis_inspect("inspect-test", json!({ "kind": "list" }))
                .await
                .is_err()
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn web_app_advertises_the_listener_url_to_plugins() {
        let bridge = NodeJsBridge::default();
        let scope = EvalScope {
            service_names: vec!["webApp".to_owned()],
            ..EvalScope::default()
        };
        bridge
            .set_web_app_url("https://example.test:8943/web/")
            .await
            .unwrap();
        let value = bridge
            .eval_expression("ctx.webApp.getAdvertisedUrl()", &scope)
            .await
            .unwrap();
        assert_eq!(
            value,
            EvalValue::Value(json!("https://example.test:8943/web/"))
        );
    }

    #[tokio::test]
    async fn eval_installs_session_projection_listeners_without_an_activation() {
        let bridge = NodeJsBridge::default();
        let scope = EvalScope {
            service_names: vec!["sessionProjections".to_owned()],
            ..EvalScope::default()
        };
        let result = bridge
            .eval_expression("typeof ctx.sessionProjections.register", &scope)
            .await
            .unwrap();
        assert_eq!(result, EvalValue::Value(serde_json::json!("function")));
    }

    // Oracle vendor/cordis/src/reflect.ts: a direct property read that no
    // service resolves throws `cannot get property "<name>" without inject` —
    // the market auto-update plugin's `ctx.root ?? ctx` crashes there and must
    // crash identically here. The lenient service read stays available through
    // the explicit `ctx.get(name)` path.
    #[tokio::test]
    async fn direct_read_of_unresolvable_property_throws_oracle_inject_error() {
        let dir = probe_dir("inject-strictness");
        for (name, read) in [
            ("root-reader", "ctx.root"),
            ("missing-service-reader", "ctx.noSuchServiceAnywhere"),
        ] {
            fs::write(
                dir.join(format!("{name}.mjs")),
                format!("export function apply(ctx) {{ const value = {read}; ctx.provide('survived', value); }}"),
            )
            .unwrap();
            let bridge = NodeJsBridge::default();
            let outcome = bridge
                .activate_plugin(
                    &JsPluginSpec::new(name, format!("./{name}.mjs"))
                        .with_base_url(dir.to_string_lossy().into_owned()),
                    &EvalScope::new(),
                )
                .await;
            let error = outcome.err().unwrap_or_else(|| panic!("{name} activation must fail"));
            assert!(
                error.to_string().contains("without inject"),
                "{name} error must carry the oracle inject message: {error}"
            );
            bridge.shutdown().await;
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn explicit_service_get_stays_lenient_for_unprovided_names() {
        let bridge = NodeJsBridge::default();
        let result = bridge
            .eval_expression("ctx.get('noSuchServiceAnywhere') ?? 'lenient'", &EvalScope::new())
            .await
            .unwrap();
        assert_eq!(result, EvalValue::Value(json!("lenient")));
    }

    #[tokio::test]
    async fn tracked_service_methods_receive_the_scoped_caller_context() {
        let directory = probe_dir("scoped-service-receiver");
        let scope_package = directory.join("node_modules/@deepseek-ai/dsh-scope");
        fs::create_dir_all(&scope_package).unwrap();
        fs::write(
            scope_package.join("package.json"),
            r#"{"name":"@deepseek-ai/dsh-scope","type":"module","main":"index.js"}"#,
        )
        .unwrap();
        fs::write(
            scope_package.join("index.js"),
            r#"
export function createScope(ctx, key) {
  return { ctx: ctx.extend({ scopedProbeKey: key }) };
}
"#,
        )
        .unwrap();
        fs::write(
            directory.join("provider.mjs"),
            r#"
export function apply(ctx) {
  const service = {
    ctx: undefined,
    register() {
      return this.ctx === service.ctx ? 'global' : 'scoped';
    },
  };
  service.ctx = ctx;
  Object.defineProperty(service, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
  ctx.provide('scopedProbe', service);
}
"#,
        )
        .unwrap();
        fs::write(
            directory.join("consumer.mjs"),
            r#"
export function apply(ctx) {
  if (ctx.scopedProbe.register() !== 'scoped') {
    throw new Error('tracked service method did not receive the scoped caller context');
  }
}
"#,
        )
        .unwrap();

        let bridge = NodeJsBridge::default();
        bridge
            .activate_plugin(
                &JsPluginSpec::new("provider", "./provider.mjs")
                    .with_base_url(directory.to_string_lossy().into_owned()),
                &EvalScope::new(),
            )
            .await
            .unwrap();
        let mut scope = EvalScope::new();
        scope.services.insert("agentPresetRoutingScope".to_owned(), json!(11));
        bridge
            .activate_plugin(
                &JsPluginSpec::new("consumer", "./consumer.mjs")
                    .with_base_url(directory.to_string_lossy().into_owned()),
                &scope,
            )
            .await
            .unwrap();
        bridge.shutdown().await.unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn activation_waits_for_slow_apply_beyond_the_control_timeout() {
        let bridge = NodeJsBridge::new(NodeJsBridgeConfig {
            request_timeout: std::time::Duration::from_millis(30),
            ..NodeJsBridgeConfig::default()
        });
        let directory = probe_dir("slow-activation");
        let plugin = directory.join("slow.mjs");
        fs::write(
            &plugin,
            r#"
export async function apply(ctx) {
  await new Promise((resolve) => setTimeout(resolve, 150));
  ctx.provide('slowActivationFinished', true);
}
"#,
        )
        .unwrap();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("slow", plugin.to_string_lossy().into_owned()),
                &EvalScope::new(),
            )
            .await
            .unwrap();
        bridge.dispose_plugin(&activation.activation_id).await.unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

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

    fn write_worker_script(directory: &std::path::Path) -> PathBuf {
        let shim_json =
            serde_json::to_string(ELECTRON_SHIM_CJS).expect("electron shim source is valid utf-8");
        let script = WORKER_SCRIPT
            .replace("__DSH_ELECTRON_SHIM_SOURCE_JSON__", &shim_json)
            .replace("__DSH_CONFIG_EVAL_ANCHOR_JSON__", "null");
        let path = directory.join("worker-under-test.mjs");
        fs::write(&path, script).unwrap();
        path
    }

    fn write_worker_frame(stdin: &mut std::process::ChildStdin, frame: Value) {
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
    }

    fn activation_frame(id: u64, activation_id: &str, specifier: &std::path::Path) -> Value {
        json!({
            "id": id,
            "method": "activate",
            "params": {
                "activationId": activation_id,
                "id": activation_id,
                "specifier": specifier.to_string_lossy(),
                "config": {},
                "scope": { "services": { "sessions": {} }, "serviceNames": [], "env": {} },
            },
        })
    }

    fn worker_line_reader(
        stdout: std::process::ChildStdout,
    ) -> std::sync::mpsc::Receiver<Result<String, String>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender
                    .send(line.map_err(|error| error.to_string()))
                    .is_err()
                {
                    break;
                }
            }
        });
        receiver
    }

    fn read_activation_response(
        receiver: &std::sync::mpsc::Receiver<Result<String, String>>,
        id: u64,
    ) {
        loop {
            let line = receiver
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("timed out waiting for worker activation response")
                .expect("worker stdout reader failed");
            let frame: Value = serde_json::from_str(&line).unwrap();
            if frame.get("id").and_then(Value::as_u64) == Some(id) {
                assert_eq!(
                    frame.get("ok").and_then(Value::as_bool),
                    Some(true),
                    "worker activation {id} failed: {frame}"
                );
                return;
            }
        }
    }

    struct TestWorkerChild(std::process::Child);

    impl Drop for TestWorkerChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn wait_for_worker_exit(
        child: &mut std::process::Child,
        timeout: std::time::Duration,
    ) -> Option<std::process::ExitStatus> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                return Some(status);
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// EOF on the host-owned control pipe is the host-death signal. This test
    /// intentionally leaves a Node timer registered: before the close handler
    /// existed, that ordinary plugin-owned handle kept the worker alive
    /// forever after its Rust parent disappeared.
    #[test]
    fn worker_exits_after_stdin_eof_and_disposes_in_reverse_activation_order() {
        let directory = probe_dir("stdin-close-order");
        let script = write_worker_script(&directory);
        let order_path = directory.join("dispose-order.txt");
        let write_plugin = |name: &str| {
            let path = directory.join(format!("{name}.mjs"));
            fs::write(
                &path,
                r#"
import fs from 'node:fs';
export const name = '__NAME__';
export function apply(ctx) {
  const timer = setInterval(() => {}, 1000);
  ctx.on('dispose', async () => {
    clearInterval(timer);
    try { await ctx.sessions.flush({ id: '__NAME__' }); } catch {}
    fs.appendFileSync(process.env.DSH_WORKER_CLOSE_ORDER_FILE, '__NAME__\n');
  });
}
"#
                .replace("__NAME__", name),
            )
            .unwrap();
            path
        };
        let first = write_plugin("first");
        let second = write_plugin("second");

        let mut child = TestWorkerChild(
            std::process::Command::new("node")
                .arg(&script)
                .env("DSH_WORKER_CLOSE_ORDER_FILE", &order_path)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        let receiver = worker_line_reader(child.0.stdout.take().unwrap());
        for (id, activation_id, specifier) in [(1, "first", &first), (2, "second", &second)] {
            write_worker_frame(&mut stdin, activation_frame(id, activation_id, specifier));
            read_activation_response(&receiver, id);
        }
        drop(stdin);

        let Some(status) = wait_for_worker_exit(&mut child.0, std::time::Duration::from_secs(3))
        else {
            panic!("worker survived stdin EOF while a plugin owned an active handle");
        };
        assert!(status.success(), "worker exited unsuccessfully: {status}");
        assert_eq!(
            fs::read_to_string(&order_path).unwrap(),
            "second\nfirst\n",
            "stdin EOF must reuse reverse-order plugin disposal"
        );
        let _ = fs::remove_dir_all(&directory);
    }

    /// A disposer can be suspended on work that will never settle once the
    /// host is gone (most often a host-service call). Cleanup still gets first
    /// chance, but the orphaned worker must remain bounded rather than trading
    /// one indefinite leak for another.
    #[test]
    fn worker_stdin_eof_bounds_hung_plugin_disposal() {
        let directory = probe_dir("stdin-close-hung-disposer");
        let script = write_worker_script(&directory);
        let plugin = directory.join("hanging.mjs");
        fs::write(
            &plugin,
            r#"
export function apply(ctx) {
  setInterval(() => {}, 1000);
  ctx.on('dispose', () => new Promise(() => {}));
}
"#,
        )
        .unwrap();
        let mut child = TestWorkerChild(
            std::process::Command::new("node")
                .arg(&script)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        let receiver = worker_line_reader(child.0.stdout.take().unwrap());
        write_worker_frame(&mut stdin, activation_frame(1, "hanging", &plugin));
        read_activation_response(&receiver, 1);
        drop(stdin);

        let Some(status) = wait_for_worker_exit(&mut child.0, std::time::Duration::from_secs(8))
        else {
            panic!("a hanging disposer kept the orphaned worker alive past its bounded grace");
        };
        assert!(status.success(), "worker exited unsuccessfully: {status}");
        let _ = fs::remove_dir_all(&directory);
    }


    /// Exercise the exact shipped worker module realm. The service projection
    /// itself is module-local, and the direct host-operation contract cannot be
    /// observed faithfully once the production transport serializes it.
    #[test]
    fn session_controller_projection_uses_direct_host_operations() {
        let directory = probe_dir("session-controller-projection");
        let script = write_worker_script(&directory);
        let driver = r#"
try {
  installBridgeProjections({ services: {}, serviceNames: [], env: {} });
  if (serviceRegistry.sessionController !== undefined) {
    throw new Error('sessionController installed without its native service name');
  }
  const view = makeContextView({ services: {}, serviceNames: ['sessionController'], env: {} }, {});
  if (serviceRegistry.sessionController !== undefined) {
    throw new Error('sessionController installed before its first lazy lookup');
  }
  const controller = view.ctxObj.get('sessionController');
  if (controller === undefined || serviceRegistry.sessionController !== controller
      || view.ctxObj.get('sessionController') !== controller
      || serviceOwners.get('sessionController') !== 'bridge-projection') {
    throw new Error('serviceNames did not lazily install one shared sessionController projection');
  }
  if (!sameJson(Object.keys(controller).sort(), ['attachment', 'cancel', 'control', 'create', 'events', 'follow', 'fork', 'initializeDefaultModel', 'list', 'modelCatalog', 'observeEvent', 'observeProjections', 'observeState', 'page', 'projections', 'prompt', 'rename', 'resolveAgent', 'search', 'selectModel', 'state', 'updateQueue', 'wait'])
      || typeof controller.list !== 'function'
      || typeof controller.projections !== 'function'
      || typeof controller.rename !== 'function'
      || typeof controller.prompt !== 'function'
      || typeof controller.cancel !== 'function'
      || typeof controller.fork !== 'function'
      || 'inspect' in controller) {
    throw new Error('sessionController must expose exactly the projected request operations, without inspect');
  }

  const calls = [];
  const capture = (service, params) => {
    calls.push({ service, params: JSON.parse(JSON.stringify(params)) });
  };
  hostServiceCall = async (service, params) => {
    capture(service, params);
    if (service === 'sessionController/list') return { items: [{ sessionId: 's-1', title: 'one' }] };
    if (service === 'sessionController/projections') return { kind: 'sequenced', asOfSeq: 7, values: {} };
    if (service === 'sessionController/rename') return { title: 'renamed', seq: 8 };
    if (service === 'sessionController/prompt') return { accepted: true };
    throw new Error('unexpected host service operation ' + service);
  };
  const listed = await controller.list(undefined, new AbortController().signal);
  const projected = await controller.projections({ sessionId: 's-1' }, new AbortController().signal);
  const renamed = await controller.rename({ sessionId: 's-1', title: 'renamed' });
  const prompted = await controller.prompt(
    { requestId: 'r-1', sessionId: 's-1', mode: 'queue', content: [{ type: 'text', text: 'hello' }] },
    new AbortController().signal,
  );
  if (!sameJson(listed, { items: [{ sessionId: 's-1', title: 'one' }] })
      || !sameJson(projected, { kind: 'sequenced', asOfSeq: 7, values: {} })
      || !sameJson(renamed, { title: 'renamed', seq: 8 })
      || !sameJson(prompted, { accepted: true })) {
    throw new Error('sessionController projection changed a host result');
  }
  if (calls.length !== 4
      || calls[0].service !== 'sessionController/list' || !sameJson(calls[0].params, {})
      || calls[1].service !== 'sessionController/projections' || !sameJson(calls[1].params, { sessionId: 's-1' })
      || calls[2].service !== 'sessionController/rename' || !sameJson(calls[2].params, { sessionId: 's-1', title: 'renamed' })
      || calls[3].service !== 'sessionController/prompt'
      || !sameJson(calls[3].params, { requestId: 'r-1', sessionId: 's-1', mode: 'queue', content: [{ type: 'text', text: 'hello' }] })) {
    throw new Error('sessionController projection did not send direct operation params: ' + JSON.stringify(calls));
  }

  let finishHostOperation;
  let hostOperationContinued = false;
  hostServiceCall = (service, params) => {
    capture(service, params);
    return new Promise((resolve) => { finishHostOperation = resolve; })
      .then((value) => {
        hostOperationContinued = true;
        return value;
      });
  };
  const abort = new AbortController();
  const pending = controller.list({}, abort.signal);
  const observed = pending.then(
    () => 'resolved',
    (error) => error === abort.signal.reason ? 'aborted' : 'wrong rejection',
  );
  if (typeof finishHostOperation !== 'function') {
    throw new Error('list did not start its host operation');
  }
  abort.abort();
  if ((await observed) !== 'aborted') {
    throw new Error('AbortSignal did not settle the worker caller locally');
  }
  finishHostOperation({ items: [] });
  await new Promise((resolve) => setTimeout(resolve, 0));
  if (!hostOperationContinued) {
    throw new Error('worker-local cancellation stopped the underlying host operation promise');
  }

  const callsBeforePreabort = calls.length;
  const preaborted = new AbortController();
  preaborted.abort();
  let preabortError;
  try {
    await controller.projections({ sessionId: 'preaborted' }, preaborted.signal);
  } catch (error) {
    preabortError = error;
  }
  if (preabortError !== preaborted.signal.reason || calls.length !== callsBeforePreabort) {
    throw new Error('a pre-aborted signal must reject before starting the host operation');
  }

  console.log('session-controller-projection-assertions-passed');
  process.exit(0);
} catch (error) {
  console.error(error?.stack ?? error);
  process.exit(1);
}
"#;
        let mut harness = fs::read_to_string(&script).unwrap();
        harness.push('\n');
        harness.push_str(driver);
        fs::write(&script, harness).unwrap();
        let mut harness_child = std::process::Command::new("node")
            .arg(&script)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn sessionController worker harness");
        // Keep the host control pipe open; stdin EOF is intentionally a
        // worker-shutdown signal in the exact shipped module.
        let harness_stdin = harness_child
            .stdin
            .take()
            .expect("sessionController harness stdin pipe");
        let output = harness_child
            .wait_with_output()
            .expect("wait for sessionController worker harness");
        drop(harness_stdin);
        assert!(
            output.status.success(),
            "sessionController worker harness failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("session-controller-projection-assertions-passed")
        );
        let _ = fs::remove_dir_all(&directory);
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
  const scopedPlugin = 'data:text/javascript,' + encodeURIComponent(`
    export function apply(ctx, config) {
      ctx.fiber.assertActive();
      ctx.provide('presetService', config.value);
      ctx.commands.register({
        name: 'preset-test',
        description: config.value,
        handler: () => config.value,
      });
    }
  `);
  const scopedConsumer = 'data:text/javascript,' + encodeURIComponent(`
    export function apply(ctx, config) {
      if (ctx.presetService !== config.value || ctx.get('presetService') !== config.value)
        throw new Error('consumer observed another preset service');
      if (ctx.commands.find(undefined, 'preset-test')?.description !== config.value)
        throw new Error('consumer observed another preset command');
    }
  `);
  const publish = (id, specifier, key, value) => handleActivate({
    activationId: id, id, specifier, config: { value },
    scope: {
      ...scope,
      services: key === undefined ? {} : { agentPresetRoutingScope: key },
      serviceNames: ['commands'],
    },
  });
  await publish('global-test', scopedPlugin, undefined, 'global');
  const firstPreset = await publish('preset-first', scopedPlugin, 1, 'first');
  const firstFiber = activations.get('preset-first').loaderEntry.fiber;
  const rootFiber = firstFiber.parent.fiber;
  if (rootFiber.parent.fiber !== rootFiber) throw new Error('bridge fiber ancestry has no root');
  await publish('preset-second', scopedPlugin, 2, 'second');
  await publish('preset-consumer', scopedConsumer, 2, 'second');
  const callbackId = firstPreset.commandCaptures[0].callbackId;
  if (await handleInvokeCommand({ callbackId }) !== 'first') throw new Error('wrong preset callback');
  await handleDispose({ activationId: 'preset-first' });
  try {
    firstFiber.assertActive();
    throw new Error('disposed fiber remained active');
  } catch (error) {
    if (error.code !== 'INACTIVE_EFFECT') throw error;
  }
  if (commandCallbacks.has(callbackId) || presetScopes.has(1)) throw new Error('disposed preset leaked');
  serviceRegistry.tools = makeToolsProjection();
  serviceRegistry.systemPrompt = makeSystemPromptProjection();
  let disposedAgent;
  const stopCreated = registerEventListener('agent/created', ({ agent }) =>
    agent.ctx.inject(['systemPrompt', 'tools'], ({ systemPrompt, tools }) => {
      systemPrompt.section({
        name: 'context:file-reference', order: 900,
        text: () => tools.get('read') ? 'reference prompt' : '',
        retirement: 'reference prompt retired',
      });
    }));
  const stopDisposed = registerEventListener('agent/disposed', ({ agent }) => { disposedAgent = agent; });
  applyAgentSnapshot([{ id: 'agent-fiber-test' }]);
  const announced = mirrorAgent('agent-fiber-test');
  await announceAgent(announced);
  const sectionsFor = async (scope) => (await serviceRegistry.systemPrompt.assemble({ scope })).sections;
  if ((await sectionsFor(announced))[0]?.text !== '' || (await sectionsFor(2)).length !== 0) {
    throw new Error('file-reference prompts must be local and require read');
  }
  const removeRead = serviceRegistry.tools.register({ name: 'read', output: { schema: {}, render: () => [] } });
  let bareRejected = false;
  try { serviceRegistry.tools.register({ name: 'bare_tool' }); } catch (error) {
    bareRejected = String(error?.message).includes('must declare output');
  }
  if (!bareRejected || serviceRegistry.tools.has('bare_tool')) {
    throw new Error('a tool without output { render } must be refused as the oracle refuses it');
  }

  const validOutputSchema = {
    type: 'object',
    title: 'Valid output',
    description: 'exercises every supported node kind',
    default: { mode: 'a', values: [1, true, null] },
    examples: [{ mode: 'b', payload: 2 }],
    properties: {
      mode: { type: 'string', enum: ['a', 'b'], const: 'a' },
      count: { type: 'integer' },
      payload: { oneOf: [{ type: 'number' }, { type: 'null' }], description: 'optional scalar union' },
      flags: { type: 'array', items: { type: 'boolean' } },
    },
    required: ['mode'],
    additionalProperties: false,
  };
  assertSupportedJsonSchema(validOutputSchema);

  const schemaViolations = (schema) => {
    try {
      assertSupportedJsonSchema(schema);
    } catch (error) {
      if (error instanceof JsonSchemaError) return error.violations;
      throw error;
    }
    throw new Error('expected schema rejection');
  };
  const unsupportedKeyword = 'is not a supported keyword (subset: type/oneOf/properties/required/additionalProperties/items/enum/const + annotations)';
  const orderedInvalidObject = {
    type: 'object',
    properties: {
      invalid: { type: 'array', properties: {} },
      scalar: { type: 'string', enum: [] },
    },
    required: ['missing'],
    additionalProperties: 'no',
  };
  const schemaCases = [
    [{ type: 'string', $ref: '#/definitions/x' }, [`schema.$ref ${unsupportedKeyword}`]],
    [{ type: ['string', 'null'] }, ['schema.type must be a single type string (type arrays are not supported)']],
    [{ type: 'json' }, ['schema.type must be one of object/array/string/number/integer/boolean/null']],
    [{ oneOf: [{ type: 'string' }] }, ['schema.oneOf must be an array of at least two schemas']],
    [{ type: 'string', oneOf: [{ type: 'string' }, { type: 'null' }] }, ['schema cannot declare both type and oneOf']],
    [{ oneOf: [{ type: 'string' }, { type: 'null' }], items: { type: 'string' } }, ['schema.items is not supported beside oneOf']],
    [{ required: ['x'] }, ['schema.required requires type or oneOf']],
    [{ type: 'object', properties: { present: { type: 'string' } }, required: ['missing'] }, ['schema.required names "missing" which is not in properties']],
    [{ type: 'object', additionalProperties: 'yes' }, ['schema.additionalProperties must be a boolean']],
    [{ type: 'number', enum: [Number.NaN] }, ['schema.enum must be a non-empty array of number values']],
    [{ type: 'number', const: -0 }, ['schema.const must be a number value']],
    [{ type: 'string', enum: ['a'], const: 'b' }, ['schema.const must be one of schema.enum when both are declared']],
    [{ default: Number.POSITIVE_INFINITY }, ['schema.default annotation must be lossless JSON data']],
    [orderedInvalidObject, [
      'schema.properties.invalid.properties is not supported on type "array"',
      'schema.properties.scalar.enum must be a non-empty array of string values',
      'schema.required names "missing" which is not in properties',
      'schema.additionalProperties must be a boolean',
    ]],
  ];
  for (const [schema, expected] of schemaCases) {
    const violations = schemaViolations(schema);
    if (!sameJson(violations, expected)) {
      throw new Error(`schema violations differ:\nactual ${JSON.stringify(violations)}\nexpected ${JSON.stringify(expected)}`);
    }
  }

  const circularSchema = { type: 'object' };
  circularSchema.properties = { self: circularSchema };
  if (!sameJson(schemaViolations(circularSchema), ['schema.properties.self is circular'])) {
    throw new Error('an active-path schema cycle must be rejected at its exact path');
  }
  const reusedLeaf = { type: 'string' };
  assertSupportedJsonSchema({ type: 'object', properties: { first: reusedLeaf, second: reusedLeaf } });

  const { runInNewContext } = await import('node:vm');
  const crossRealmSchema = runInNewContext(`({
    type: 'object',
    properties: { value: { type: 'string', enum: ['x'] } },
    required: ['value'],
    default: { value: 'x' },
    examples: [[{ value: 'x' }]],
  })`);
  assertSupportedJsonSchema(crossRealmSchema);

  let deepSchema = { type: 'string' };
  for (let index = 0; index < 5000; index++) deepSchema = { oneOf: [deepSchema, { type: 'null' }] };
  assertSupportedJsonSchema(deepSchema);

  const registrationViolations = ['schema.required names "missing" which is not in properties'];
  let registrationError;
  try {
    serviceRegistry.tools.register({
      name: 'bad-schema-tool',
      output: {
        schema: { type: 'object', properties: { present: { type: 'string' } }, required: ['missing'] },
        render: () => [],
      },
    });
  } catch (error) {
    registrationError = error;
  }
  if (!(registrationError instanceof JsonSchemaError)
      || registrationError.name !== 'JsonSchemaError'
      || registrationError.code !== 'UNSUPPORTED_SCHEMA'
      || registrationError.message !== `unsupported JSON schema: ${registrationViolations.join('; ')}`
      || !sameJson(registrationError.violations, registrationViolations)
      || !sameJson(harnessIdentity(registrationError), ['JsonSchemaError', 'UNSUPPORTED_SCHEMA'])
      || serviceRegistry.tools.has('bad-schema-tool')) {
    throw new Error('tools.register must surface JsonSchemaError facts without a partial registration');
  }
  let orderingError;
  try {
    serviceRegistry.tools.register({
      name: 'schema-ordering-probe',
      timeoutMs: 0,
      output: { schema: { type: 'json' }, render: () => [] },
    });
  } catch (error) {
    orderingError = error;
  }
  if (!(orderingError instanceof JsonSchemaError) || serviceRegistry.tools.has('schema-ordering-probe')) {
    throw new Error('schema subset validation must run before timeout validation');
  }

  let schemaReads = 0;
  const captureActivation = { commandScope: undefined, toolCaptures: [], disposers: [] };
  const disposeCaptureProbe = activationContext.run(captureActivation, () => serviceRegistry.tools.register({
    name: 'schema-capture-probe',
    output: {
      get schema() {
        schemaReads += 1;
        return { type: 'string' };
      },
      render: () => [],
    },
  }));
  disposeCaptureProbe();
  bookkeepingDisposers.delete(disposeCaptureProbe);
  if (schemaReads !== 1
      || captureActivation.toolCaptures[0]?.outputSchema?.type !== 'string'
      || serviceRegistry.tools.has('schema-capture-probe')) {
    throw new Error('tool output schemas must be read once and carried into the activation capture');
  }

  const section = (await sectionsFor(announced))[0];
  if (section?.text !== 'reference prompt' || section?.retire !== undefined) {
    throw new Error('file-reference prompt did not follow read availability');
  }
  removeRead();
  const agents = makeAgentsProjection();
  const removeSearch = serviceRegistry.tools.register({ name: 'web_search', output: { schema: {}, render: () => [] } }, {
    when: async ({ agent, modelSelection }) => {
      await Promise.resolve();
      const initiator = agents.currentInitiator();
      return initiator === agent && initiator.session.requestContext()?.provider === modelSelection.provider
        && modelSelection.provider === 'ready-route';
    },
  });
  const tools = serviceRegistry.tools;
  const other = mirrorAgent('other-readiness-test');
  if (!sameJson(await tools.resolveRoute(announced, { provider: 'unready-route' }), ['web_search'])
      || tools.has('web_search', announced)
      || (await tools.resolveRoute(other, { provider: 'ready-route' })).length !== 0
      || !tools.has('web_search', other)
      || tools.has('web_search', announced)
      || (await tools.resolveRoute(announced, { provider: 'ready-route' })).length !== 0
      || !tools.has('web_search', announced)
      || agents.currentInitiator() !== undefined) {
    throw new Error('conditional tools must follow each agent’s selected route');
  }
  removeSearch();
  agentFactsById.set('child-context-test', { id: 'child-context-test', isSubagent: true, parentSessionId: 'root-context-test' });
  const childAgent = mirrorAgent('child-context-test');
  const rootAgent = mirrorAgent('root-context-test');
  const delegated = async (agent) => (await serviceRegistry.systemPrompt.assemble({ scope: agent }))
    .contexts.some(entry => entry.name === 'subagent:delegation');
  if (!await delegated(childAgent) || await delegated(rootAgent)) {
    throw new Error('only a subagent mirror carries the delegation context');
  }
  childAgent.ctx.__dispose();
  if (await delegated(childAgent)) throw new Error('disposing a subagent mirror must withdraw its delegation context');
  const removeGuard = tools.guard(exec => (exec.name === 'denied' ? 'no' : undefined));
  const removeStructured = tools.guard(exec => (exec.name === 'coded' ? { reason: 'r', code: 'c' } : undefined));
  if (tools.checkGuards({ name: 'denied' })?.reason !== 'no' || tools.checkGuards({ name: 'coded' })?.code !== 'c'
      || tools.checkGuards({ name: 'fine' }) !== undefined) {
    throw new Error('tools.guard must deny monotonically with string or structured reasons');
  }
  removeGuard();
  removeStructured();
  if (tools.checkGuards({ name: 'denied' }) !== undefined) throw new Error('tools.guard disposer must remove the guard');
  installBridgeProjections({ serviceNames: ['deepseekAuth'], services: {} });
  const auth = serviceRegistry.deepseekAuth;
  const removeDeepSeekProbe = tools.register({ name: 'deepseek-probe', output: { schema: {}, render: () => [] } }, {
    when: ({ modelSelection }) => {
      const request = { consumer: 'test', route: modelSelection.provider,
        billing: 'auto', accepts: ['api-key', 'account'], destination: { path: '/search' } };
      const candidates = auth.candidates(request);
      if (candidates[0]?.endpoint !== 'https://official.example/search'
          || candidates[0]?.reference !== 'TEST_KEY'
          || auth.candidates({ ...request, destination: { url: 'https://other.example/search' } }).length !== 0
          || auth.candidates({ ...request, destination: { url: 'https://other.example/search' },
            connections: { 'api-key': { baseURL: 'https://other.example' } } })[0]?.reference !== 'DEEPSEEK_API_KEY') {
        throw new Error('DeepSeek request lost its snapshot binding or override');
      }
      return candidates.length === 1;
    },
  });
  const bindings = { 'api-key': { origin: 'https://official.example', reference: 'TEST_KEY' },
    account: { origin: 'https://account.example' } };
  const [official, otherRoute] = await Promise.all([
    tools.resolveRoute(announced, { provider: 'official' }, { route: 'official', kind: 'api-key', bindings }),
    tools.resolveRoute(other, { provider: 'nim' }, { route: 'nim', kind: null, bindings }),
  ]);
  if (official.length !== 0 || !sameJson(otherRoute, ['deepseek-probe'])) {
    throw new Error('DeepSeek projection must isolate concurrent route snapshots');
  }
  removeDeepSeekProbe();
  const agentFiber = mirrorAgent('agent-fiber-test').ctx.fiber;
  agentFiber.assertActive();
  const session = applySessionEventsToMirror('agent-fiber-test', { sessionCwd: '/session/workspace' });
  if (session.header.cwd !== '/session/workspace') throw new Error('native session cwd was not mirrored');
  const defaults = { mode: 'read-only', workspaceRoot: '/default', additionalWritableRoots: [] };
  installBridgeProjections({
    serviceNames: ['sandboxPolicy'],
    services: { sandboxPolicyDefaults: defaults },
  });
  const sandbox = serviceRegistry.sandboxPolicy;
  const standing = { mode: 'workspace-write', workspaceRoot: '/session/workspace',
    additionalWritableRoots: ['/granted'], sessionId: session.id };
  await invocationContext.run({ sandboxPolicy: standing }, async () => {
    await Promise.resolve();
    if (!sameJson(sandbox.resolve({ session }), standing)
        || sandbox.resolve({ session, mode: 'danger-full-access' }).mode !== 'danger-full-access'
        || sandbox.resolve({ session }).mode !== 'workspace-write'
        || !sameJson(sandbox.resolve(), defaults)) {
      throw new Error('the per-call sandbox policy must not mutate the standing policy');
    }
    try {
      sandbox.resolve({ session: { id: 'different-session' } });
      throw new Error('another session received the per-call policy');
    } catch (error) {
      if (error.message !== 'native sandbox policy snapshot unavailable for the calling session') throw error;
    }
  });
  mirrorSessionFacts('agent-fiber-test', { delegationDepth: 1 });
  if (session.header.cwd !== '/session/workspace') throw new Error('mirrored session cwd was lost');
  if (session.header.id !== 'agent-fiber-test') throw new Error('mirrored session header must carry the Session id');
  agentFactsById.set('root-null-parent-test', { id: 'root-null-parent-test', parentSessionId: null });
  if (mirrorAgent('root-null-parent-test').session.header.parentSession !== undefined) {
    throw new Error('a root session header must not carry a null parentSession');
  }
  if (session.header.delegationDepth !== 1 || mirrorAgent('agent-fiber-test').options === undefined) {
    throw new Error('delegation depth must be readable from the agent mirror');
  }
  applyAgentSnapshot([{ id: 'agent-fiber-test' }, { id: 'child-fiber-test', isSubagent: true }]);
  applySubagentSnapshot({ children: [{
    childId: 'child-fiber-test', parentId: 'agent-fiber-test', rootId: 'agent-fiber-test',
  }] });
  const subagents = makeSubagentsProjection();
  if (subagents.namesOf(mirrorAgent('agent-fiber-test')).self !== 'lead'
      || !sameJson(subagents.namesOf(mirrorAgent('child-fiber-test')), { self: 'child-fiber-test', parent: 'lead' })) {
    throw new Error('subagent names must be resolved synchronously from the mirror');
  }
  const snapshot = { providers: [{ name: 'spawn', capabilities: { depthLimit: true } }], maxActive: 8, maxDepth: 1 };
  applySubagentSnapshot(snapshot);
  const provider = subagents.getProvider('spawn');
  applySubagentSnapshot(JSON.parse(JSON.stringify(snapshot)));
  if (provider === undefined || provider !== subagents.getProvider('spawn')
      || subagents.resolveMaxDepth() !== 1 || subagents.resolveMaxDepth('provider-managed') !== undefined
      || subagents.maxActiveSubagents !== 8) {
    throw new Error('subagent providers must retain their identity across mirror updates');
  }
  applySubagentSnapshot({});
  applyAgentSnapshot([]);
  if ((await sectionsFor(announced)).length !== 0 || disposedAgent === undefined) {
    throw new Error('the removed agent must dispose its prompt and publish its disposal');
  }
  stopCreated();
  stopDisposed();
  try {
    agentFiber.assertActive();
    throw new Error('removed agent fiber remained active');
  } catch (error) {
    if (error.code !== 'INACTIVE_EFFECT') throw error;
  }
  await publish('preset-consumer-after-disposal', scopedConsumer, 2, 'second');
  await handleDispose({ activationId: 'preset-second' });
  await publish('preset-consumer-global-fallback', scopedConsumer, 2, 'global');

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
  const addPrompt = (text) => {
    prompt.section({ name: 'tool:read', order: 1000, text });
    prompt.context({ name: 'subagent:identity', order: 100, text });
  };
  addPrompt('root');
  const first = { commandScope: 11, disposers: [], promptSectionCaptures: [] };
  const second = { commandScope: 12, disposers: [], promptSectionCaptures: [] };
  activationContext.run(first, () => addPrompt('first'));
  activationContext.run(second, () => addPrompt('second'));
  let sameScopeRejected = false;
  try {
    activationContext.run(first, () => addPrompt('duplicate'));
  } catch (error) {
    sameScopeRejected = error.message.includes('prompt section name conflict');
  }
  if (!sameScopeRejected
      || (await prompt.assemble({ scope: 11 })).text !== 'first\n\nfirst'
      || (await prompt.assemble({ scope: 12 })).text !== 'second\n\nsecond'
      || (await prompt.assemble()).text !== 'root\n\nroot') {
    throw new Error('prompt registrations did not isolate by preset scope');
  }
  for (const dispose of first.disposers.reverse()) dispose();
  if ((await prompt.assemble({ scope: 11 })).text !== 'root\n\nroot'
      || (await prompt.assemble({ scope: 12 })).text !== 'second\n\nsecond') {
    throw new Error('disposed prompt registrations leaked across preset scopes');
  }
  const policyContexts = [
    { name: 'approval:policy', order: 115, text: 'ask', interpolate: false },
    { name: 'sandbox:policy', order: 110, text: 'read-only', interpolate: false },
  ];
  const assembly = await prompt.assemble({ scope: 12, nativeRuntimeContexts: policyContexts });
  if (runtimeContextSectionsFromAssembly(assembly).map(({ name }) => name).join(',')
      !== 'subagent:identity,sandbox:policy,approval:policy'
      || (await prompt.assemble({ scope: 12 })).contexts.length !== 1) {
    throw new Error('native policy contexts were not ordered or leaked into a later assembly');
  }
  serviceRegistry.cordisInspect = {
    list: () => [{ id: 'tools', platform: 'host' }],
    async query(platform, provider, method, input, agent, signal) {
      if (method === 'unknown') throw Object.assign(new Error('unknown method'), { code: 'INSPECT_METHOD_NOT_FOUND' });
      return { platform, provider, method, input, agent, aborted: signal.aborted };
    },
  };
  const directory = await handleInvokeCordisInspect({ request: { kind: 'list' } });
  const query = { kind: 'query', platform: 'host', provider: 'tools', method: 'list', input: null, agent: { id: 'agent', routingKey: 12 } };
  const result = await handleInvokeCordisInspect({ invocationId: 'inspect-test', request: query });
  const failure = await handleInvokeCordisInspect({ invocationId: 'inspect-test-error', request: { ...query, method: 'unknown' } });
  if (directory.data[0].id !== 'tools' || result.data.agent.routingKey !== 12
      || result.data.aborted || failure.error.code !== 'INSPECT_METHOD_NOT_FOUND'
      || activeInvocations.size !== 0) {
    throw new Error('Cordis inspection bridge lost provider, agent, or error facts');
  }

  serviceRegistry.agents = makeAgentsProjection();
  serviceOwners.set('agents', 'bridge-projection');
  const live = { id: 'live-agent', scopeKey: '1', isSubagent: true };
  hostServiceCall = async (service, params) =>
    service === 'agents/resolveToolAgent' && params.agentId === live.id && params.scopeKey === live.scopeKey
      ? { ...live } : null;
  toolCallbacks.set('agent-identity-test', {
    execute(_args, exec) {
      return exec.agent === serviceRegistry.agents.get(live.id) && exec.agent.session.header.origin === 'subagent';
    },
  });
  const invocation = {
    callbackId: 'agent-identity-test',
    invocationId: 'agent-identity-invocation',
    exec: { agent: { id: live.id, scopeKey: live.scopeKey } },
  };
  if (!(await handleInvoke(invocation)).value) throw new Error('tool agent did not match the roster');
  const previousAgent = serviceRegistry.agents.get(live.id);
  live.scopeKey = '2';
  let staleRejected = false;
  try {
    await handleInvoke(invocation);
  } catch (error) {
    staleRejected = error.message.includes('no longer live');
  }
  invocation.exec.agent.scopeKey = live.scopeKey;
  if (!staleRejected || !(await handleInvoke(invocation)).value
      || previousAgent === serviceRegistry.agents.get(live.id) || activeInvocations.size !== 0) {
    throw new Error('tool agent identity survived its generation');
  }
  const answer = { answers: [{ id: 'pick', selected: ['Alpha'] }] };
  hostInvoke = async (service, name, request) => {
    if (service !== 'waterfall' || name !== 'user-questions/request'
        || request.agent || request.signal || request.callId !== 'test-call') {
      throw new Error('invalid scoped waterfall projection');
    }
    return { value: answer };
  };
  const localCalls = [];
  const remove = registerEventListener('user-questions/request', (_request, next) => {
    localCalls.push('before-forwarding');
    return next();
  });
  toolCallbacks.set('question-waterfall-test', {
    async execute(_args, exec) {
      return await workerEvents.waterfall({}, 'user-questions/request', {
        agent: exec.agent, signal: exec.signal, questions: [{ id: 'pick', question: 'Pick one' }],
      }, () => { throw new Error('unexpected delegation'); });
    },
  });
  const question = await handleInvoke({
    ...invocation, callbackId: 'question-waterfall-test',
    exec: { ...invocation.exec, callId: 'test-call' },
  });
  remove();
  if (question.value.answers?.[0]?.selected?.[0] !== 'Alpha' || localCalls.length !== 1) {
    throw new Error('scoped Host waterfall did not settle after local listeners');
  }
  toolCallbacks.set('turn-boundary-test', {
    execute(_args, exec) {
      return serviceRegistry.agents.turnBoundaryOf(exec.agent.session);
    },
  });
  const boundary = { openTurnStartSeq: 4, lastStepStartSeq: 6, lastStepBoundary: { kind: 'start', seq: 6 }, lastTurn: 2 };
  const withBoundary = await handleInvoke({
    ...invocation, callbackId: 'turn-boundary-test',
    exec: { agent: { id: live.id, scopeKey: live.scopeKey, session: { turnBoundary: boundary } } },
  });
  if (!sameJson(withBoundary.value, boundary)) throw new Error('tool session lost the native turn boundary');
  const folded = foldTurnBoundary([
    { type: 'turn/start', seq: 1, data: { turn: 1 } }, { type: 'step/start', seq: 2 },
    { type: 'step/end', seq: 3 }, { type: 'turn/end', seq: 4 },
  ]);
  if (folded.openTurnStartSeq !== null || folded.lastTurn !== 1 || folded.lastStepBoundary.kind !== 'end') {
    throw new Error('mirrored events must fold to the oracle turn boundary');
  }
  const inserted = [];
  const stopInserted = registerEventListener('agent/inbox/inserted', ({ agent, message }) => {
    // `wait_agent` reads the queue here, outside any tool call of its own.
    inserted.push([agent.id, message.id, agent.inbox.nextStep.length]);
  });
  toolCallbacks.set('inbox-test', {
    execute(_args, exec) {
      return exec.agent.inbox.nextStep.map((message) => message.id);
    },
  });
  applyPushEvent({ name: 'agents/inbox', args: {
    agentId: live.id, nextStep: [{ id: 'm1' }], nextTurn: [], inserted: { id: 'm1' },
  } });
  const inboxRead = await handleInvoke({ ...invocation, callbackId: 'inbox-test' });
  await new Promise((resolve) => setTimeout(resolve, 0));
  stopInserted();
  if (!sameJson(inboxRead.value, ['m1']) || !sameJson(inserted, [[live.id, 'm1', 1]])) {
    throw new Error('tool calls must read the pushed inbox and receive agent/inbox/inserted');
  }
  if (messageIdOf({ messageId: 'm1' }) !== 'm1') throw new Error('a delivery must return its message id');
  const settled = [];
  const stopResult = registerEventListener('tools/result', (exec, result) => { settled.push([exec, result.isError]); });
  toolCallbacks.set('tool-result-test', { execute: () => 'ok' });
  const resultExec = { callId: 'result-call' };
  let seenExec;
  toolCallbacks.set('tool-result-test', { execute(_args, exec) { seenExec = exec; return 'ok'; } });
  await handleInvoke({ ...invocation, callbackId: 'tool-result-test', exec: { ...invocation.exec, callId: 'result-call' } });
  applyPushEvent({ name: 'tools/result', args: { callId: 'result-call', name: 'probe', result: { isError: false } } });
  await new Promise((resolve) => setTimeout(resolve, 0));
  stopResult();
  if (settled.length !== 1 || settled[0][0] !== seenExec || settled[0][1] !== false || resultExec === undefined) {
    throw new Error('tools/result must reach listeners with the exec object the tool saw');
  }
  applyAgentSnapshot([{ id: 'cap-root' }]);
  applySubagentSnapshot({ children: [{ childId: 'cap-kid', parentId: 'cap-root', rootId: 'cap-root' }], maxActive: 4 });
  if (!sameJson(makeSubagentsProjection().capacityOf(mirrorAgent('cap-root')), { running: 1, limit: 4 })) {
    throw new Error('subagent capacity must report running and limit');
  }
  const spawned = await makeSubprocessProjection().spawn({
    argv: ['node', '-e', "process.stdout.write('x'.repeat(10)); process.exit(1)"], cwd: '/tmp', graceMs: 100,
    stdio: { stdin: 'ignore', stdout: { maxBytes: 4 }, stderr: { maxBytes: 4 } },
  });
  const spawnOutcome = await spawned.done;
  const tail = spawned.collected.stdout.readFrom(0);
  if (spawnOutcome.exitCode !== 1 || tail.text !== 'xxxx' || !tail.lossy || tail.nextOffset !== 10) {
    throw new Error('subprocess projection must collect the output tail and report the exit');
  }
  try {
    await (await makeSubprocessProjection().spawn({
      argv: ['/nonexistent/dsh-rg'], cwd: '/tmp', graceMs: 100,
      stdio: { stdin: 'ignore', stdout: { maxBytes: 4 }, stderr: { maxBytes: 4 } },
    })).done;
    throw new Error('a missing executable must reject');
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  const resolveDir = fs.mkdtempSync(path.join(os.tmpdir(), 'dsh-subprocess-resolve-'));
  const probeName = process.platform === 'win32' ? 'probe.exe' : 'probe';
  fs.writeFileSync(path.join(resolveDir, probeName), '#!/bin/sh\nexit 0\n', { mode: 0o755 });
  const resolveEnv = { PATH: resolveDir, PATHEXT: '.EXE' };
  const resolved = await makeSubprocessProjection().resolveExecutable('probe', resolveEnv);
  if (resolved !== path.join(resolveDir, probeName)) {
    throw new Error(`subprocess resolveExecutable returned ${resolved}`);
  }
  try {
    await makeSubprocessProjection().resolveExecutable('missing/probe', resolveEnv);
    throw new Error('a relative executable path must reject');
  } catch (error) {
    if (!error.message.includes('is a relative path')) throw error;
  }
  try {
    await makeSubprocessProjection().resolveExecutable('definitely-missing-dsh-probe', resolveEnv);
    throw new Error('a missing PATH executable must reject');
  } catch (error) {
    if (error.code !== 'SUBPROCESS_EXECUTABLE_NOT_FOUND') throw error;
  }
  process.env.DSH_TEST_LEAK = 'leak';
  const scrubbed = await makeSubprocessProjection().spawn({
    argv: ['node', '-e', "process.stdout.write(process.env.DSH_TEST_LEAK ? 'leak' : 'clean')"],
    cwd: '/tmp', graceMs: 100,
    stdio: { stdin: 'ignore', stdout: { maxBytes: 16 }, stderr: { maxBytes: 16 } },
  });
  delete process.env.DSH_TEST_LEAK;
  await scrubbed.done;
  if (scrubbed.collected.stdout.readFrom(0).text !== 'clean') {
    throw new Error('subprocess children must not inherit DSH_* environment entries');
  }
  delete serviceRegistry.sessions;
  serviceOwners.delete('sessions');
  const undeclared = makeContextView({ services: { sessions: {} }, serviceNames: ['sessions'], env: {} }, {}).ctxObj;
  if (typeof undeclared.get('sessions')?.get !== 'function') {
    throw new Error('ctx.get of an undeclared native service must return its bridge projection');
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
            .replace("__DSH_ELECTRON_SHIM_SOURCE_JSON__", &shim_json)
            .replace("__DSH_CONFIG_EVAL_ANCHOR_JSON__", "null");
        // The script exceeds Linux's per-argument limit, so it runs from a file.
        let script_dir = tempfile::tempdir().expect("worker harness directory");
        let script_path = script_dir.path().join("worker-memory-harness.mjs");
        std::fs::write(&script_path, &script).expect("write worker memory harness");
        let mut harness_child = std::process::Command::new("node")
            .arg(&script_path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn node worker memory harness");
        // `wait_with_output` closes any stdin still owned by the child. Hold
        // the pipe here instead: worker stdin EOF now means host death, while
        // this direct module harness drives no stdin protocol at all.
        let harness_stdin = harness_child
            .stdin
            .take()
            .expect("worker harness stdin pipe");
        let output = harness_child
            .wait_with_output()
            .expect("wait for node worker memory harness");
        drop(harness_stdin);
        assert!(
            output.status.success(),
            "worker memory harness failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("worker-memory-assertions-passed")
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
