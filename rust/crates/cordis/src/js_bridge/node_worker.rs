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
    JsBridgeError, JsDisposeReport, JsLogLevel, JsLogRecord, JsPluginMetadata, JsPluginSpec,
    JsToolExecFacts, JsToolInvokeOutcome,
};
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
    approval_handler: Arc<std::sync::Mutex<Option<Arc<dyn JsApprovalHandler>>>>,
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
            approval_handler: Arc::new(std::sync::Mutex::new(None)),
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

    fn spawn_worker(&self) -> Result<WorkerProcess, JsBridgeError> {
        let mut cmd = Command::new(&self.config.node_bin);
        cmd.args(&self.config.node_args)
            .args(["--input-type=module", "-e", WORKER_SCRIPT])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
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

        let stdin = Arc::new(Mutex::new(stdin));
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let reader_stdin = stdin.clone();
        let approval_handler = self.approval_handler.clone();
        let reader = tokio::spawn(async move {
            let mut lines = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match lines.read_line(&mut line).await {
                    Ok(0) | Err(_) => {
                        // Worker exited or the pipe broke: fail every pending
                        // request so callers never hang.
                        reader_pending.lock().await.clear();
                        return;
                    }
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let Ok(frame) = serde_json::from_str::<Value>(trimmed) else {
                            continue;
                        };
                        if frame.get("serviceCall").is_some() {
                            let Some(call_id) = frame
                                .get("serviceCall")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                            else {
                                continue;
                            };
                            let handler = approval_handler
                                .lock()
                                .expect("js approval handler poisoned")
                                .clone();
                            let stdin = reader_stdin.clone();
                            tokio::spawn(async move {
                                let response = match frame.get("service").and_then(Value::as_str) {
                                    Some("approval/request") => {
                                        let parsed = serde_json::from_value::<JsApprovalRequest>(
                                            frame.get("params").cloned().unwrap_or(Value::Null),
                                        );
                                        match (handler, parsed) {
                                            (Some(handler), Ok(request)) => {
                                                match handler.request(request).await {
                                                    Ok(outcome) => {
                                                        json!({"serviceCall": call_id, "ok": true, "result": outcome})
                                                    }
                                                    Err(message) => {
                                                        json!({"serviceCall": call_id, "ok": false, "error": {"message": message}})
                                                    }
                                                }
                                            }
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
                                    _ => {
                                        json!({"serviceCall": call_id, "ok": false, "error": {"message": "unknown worker service call"}})
                                    }
                                };
                                let mut line = response.to_string();
                                line.push('\n');
                                let mut stdin = stdin.lock().await;
                                let _ = stdin.write_all(line.as_bytes()).await;
                                let _ = stdin.flush().await;
                            });
                            continue;
                        }
                        if frame.get("notify").is_some() {
                            tracing::debug!(frame = %trimmed, "cordis js worker event");
                            continue;
                        }
                        let Some(id) = frame.get("id").and_then(Value::as_u64) else {
                            continue;
                        };
                        if let Some(sender) = reader_pending.lock().await.remove(&id) {
                            let _ = sender.send(frame);
                        }
                    }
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
    prompt_section_captures: Vec<crate::js_bridge::JsPromptSectionCapture>,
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
            prompt_section_captures: parsed.prompt_section_captures,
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

    async fn invoke_tool(
        &self,
        callback_id: &str,
        invocation_id: &str,
        args: Value,
        facts: JsToolExecFacts,
    ) -> Result<JsToolInvokeOutcome, JsBridgeError> {
        // Tool bodies legitimately outrun the control-plane timeout; size the
        // budget from the captured timeoutMs facet where available, bounded
        // well above the oracle default tool budget.
        let timeout = Duration::from_secs(300);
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
            .await?;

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
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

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
const pendingInjects = [];
const lifecycleListeners = new Map();

function servicePresent(name, scopeServices) {
  if (serviceRegistry[name] !== undefined) return true;
  if (scopeServices && Object.prototype.hasOwnProperty.call(scopeServices, name)) return true;
  return false;
}

function firePendingInjects() {
  for (let index = pendingInjects.length - 1; index >= 0; index -= 1) {
    const pending = pendingInjects[index];
    if (pending.deps.every((dep) => servicePresent(dep, pending.scopeServices))) {
      pendingInjects.splice(index, 1);
      try {
        pending.callback(pending.ctx);
      } catch (error) {
        writeErr(`cordis inject callback failed: ${error?.message ?? error}`);
      }
    }
  }
}

function emitLifecycle(event, args) {
  const listeners = lifecycleListeners.get(event);
  if (!listeners) return;
  for (const listener of [...listeners]) {
    try {
      listener(...args);
    } catch (error) {
      writeErr(`cordis listener for ${event} failed: ${error?.message ?? error}`);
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
// Bridge projections of native services.
//
// `tools` and `systemPrompt` are owned natively in the Rust runtime. Inside
// the worker they appear as capture projections implementing the exact oracle
// service surface plugins consume; registrations are mirrored into the native
// runtime through the activation report and invocation RPCs.
// ---------------------------------------------------------------------------

const toolCallbacks = new Map();
const promptCallbacks = new Map();
let nextCallbackId = 1;
let currentActivation = null;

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
      toolCallbacks.set(callbackId, definition);
      registrations.set(definition.name, { definition, callbackId });
      const activation = currentActivation;
      if (activation) {
        activation.toolCaptures.push({
          callbackId,
          name: definition.name,
          description: typeof definition.description === 'string' ? definition.description : '',
          parameters: sanitizeJson(definition.parameters ?? {}),
          outputSchema: sanitizeJson(definition.output?.schema ?? {}),
          timeoutMs: typeof definition.timeoutMs === 'number' ? definition.timeoutMs : undefined,
          deferLoading: definition.deferLoading === true ? true : undefined,
          hasRender: typeof definition.output?.render === 'function',
        });
        activation.disposers.push(() => {
          toolCallbacks.delete(callbackId);
          registrations.delete(definition.name);
        });
      }
      return () => {
        toolCallbacks.delete(callbackId);
        registrations.delete(definition.name);
      };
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

function makeSystemPromptProjection() {
  const sectionOrders = new Map();
  return {
    __bridgeProjection: 'systemPrompt',
    section(spec) {
      if (!spec || typeof spec !== 'object') {
        throw new TypeError('systemPrompt.section expects a section spec');
      }
      const callbackId = `prompt-cb-${nextCallbackId++}`;
      promptCallbacks.set(callbackId, spec);
      const activation = currentActivation;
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
      };
    },
    getSectionOrder(key) {
      if (!sectionOrders.has(key)) {
        sectionOrders.set(key, sectionOrders.size + 1);
      }
      return sectionOrders.get(key);
    },
    tools(callback) {
      const activation = currentActivation;
      if (typeof callback === 'function' && activation) {
        activation.promptSectionCaptures.push({
          callbackId: `prompt-cb-${nextCallbackId++}`,
          name: 'tools',
          order: undefined,
          staticText: undefined,
          retirement: undefined,
        });
      }
      return () => {};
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

function installBridgeProjections(scope, scopeServices) {
  const names = scope?.serviceNames ?? [];
  if (names.includes('tools') && serviceRegistry.tools === undefined) {
    serviceRegistry.tools = makeToolsProjection();
    serviceOwners.set('tools', 'bridge-projection');
  }
  if (names.includes('systemPrompt') && serviceRegistry.systemPrompt === undefined) {
    serviceRegistry.systemPrompt = makeSystemPromptProjection();
    serviceOwners.set('systemPrompt', 'bridge-projection');
  }
  if (names.includes('approval') && serviceRegistry.approval === undefined) {
    serviceRegistry.approval = makeApprovalProjection();
    serviceOwners.set('approval', 'bridge-projection');
  }
}

function makeContextView(scope, effectiveEnv) {
  const { dshHomePath, dshPath } = makePathHelpers(scope, effectiveEnv);
  const services = Object.assign(Object.create(null), scope?.services ?? {});
  const serviceNames = new Set(scope?.serviceNames ?? []);
  const ctxObj = Object.create(null);
  ctxObj.dshHomePath = dshHomePath;
  ctxObj.dshPath = dshPath;
  for (const [k, v] of Object.entries(services)) {
    ctxObj[k] = v;
  }
  const lookup = (name) => {
    if (serviceRegistry[name] !== undefined) return serviceRegistry[name];
    if (Object.prototype.hasOwnProperty.call(services, name)) return services[name];
    if (serviceNames.has(name)) return {};
    return undefined;
  };
  ctxObj.get = (name) => lookup(name);
  ctxObj.ctx = ctxObj;
  return { ctxObj, dshHomePath, dshPath, services, serviceNames, lookup };
}

const rawEval = new Function('__scope', '__expr', 'with (__scope) { return eval(__expr); }');

function handleEval(params) {
  const { expr, scope } = params;
  const effectiveEnv = Object.assign({}, process.env, scope?.env ?? {});
  const scopedProcess = makeScopedProcess(scope, effectiveEnv);
  const { ctxObj } = makeContextView(scope, effectiveEnv);
  const evalScope = new Proxy(ctxObj, {
    has(target, prop) {
      if (prop === 'process' || prop === 'ctx') return true;
      return prop in target;
    },
    get(target, prop) {
      if (prop === 'process') return scopedProcess;
      if (prop === 'ctx') return target;
      if (prop === 'tools' || prop === 'systemPrompt') return ctxObj.get(prop);
      return target[prop];
    },
  });
  const value = rawEval(evalScope, expr);
  if (value === undefined) {
    return { value: null, isUndefined: true };
  }
  return { value: sanitizeJson(value), isUndefined: false };
}

function sanitizeJson(value) {
  // Service instances are cyclic object graphs (instance -> ctx -> registry ->
  // instance). Cycles and non-serializable facades collapse to null rather
  // than recursing, matching the oracle's lossless-JSON publication rule for
  // values that cross the runtime boundary.
  const seen = new WeakSet();
  const sanitize = (input, depth) => {
    if (input === undefined) return null;
    if (input === null || typeof input === 'boolean' || typeof input === 'number' || typeof input === 'string') {
      return input;
    }
    if (typeof input === 'function') return null;
    if (depth > 32) return null;
    if (typeof input === 'object') {
      if (seen.has(input)) return null;
      seen.add(input);
      try {
        if (Array.isArray(input)) {
          return input.map((item) => sanitize(item, depth + 1));
        }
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
  if (specifier.startsWith('file://')) return specifier;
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
  const { ctxObj, services } = makeContextView(scope, effectiveEnv);
  const providedServices = Object.create(null);
  const activation = {
    disposers: [],
    logs: [],
    active: true,
    toolCaptures: [],
    promptSectionCaptures: [],
  };
  const pendingEffects = [];

  const registerDisposer = (fn) => {
    if (typeof fn !== 'function') return;
    if (!activation.active) {
      Promise.resolve().then(() => fn()).catch(() => {});
      return;
    }
    activation.disposers.push(fn);
  };

  const collectEffectResult = async (result) => {
    const resolved = await result;
    if (typeof resolved === 'function') {
      registerDisposer(resolved);
    } else if (resolved && typeof resolved[Symbol.iterator] === 'function') {
      for (const item of resolved) {
        if (typeof item === 'function') registerDisposer(item);
      }
    } else if (resolved && typeof resolved[Symbol.asyncIterator] === 'function') {
      for await (const item of resolved) {
        if (typeof item === 'function') registerDisposer(item);
      }
    }
  };

  const formatLog = (args) => args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join(' ');

  const pluginCtx = Object.assign(ctxObj, {
    provide(key, value) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      providedServices[key] = sanitizeJson(value);
      serviceRegistry[key] = value;
      serviceOwners.set(key, activationId);
      ctxObj[key] = value;
      const unpublish = () => {
        delete providedServices[key];
        if (serviceOwners.get(key) === activationId) {
          delete serviceRegistry[key];
          serviceOwners.delete(key);
        }
        delete ctxObj[key];
      };
      registerDisposer(unpublish);
      firePendingInjects();
      return unpublish;
    },
    effect(callback) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      const result = callback();
      if (result && (typeof result.then === 'function' || typeof result[Symbol.asyncIterator] === 'function')) {
        pendingEffects.push(collectEffectResult(result));
      } else if (typeof result === 'function') {
        registerDisposer(result);
      } else if (result && typeof result[Symbol.iterator] === 'function') {
        for (const item of result) {
          if (typeof item === 'function') registerDisposer(item);
        }
      }
      return () => {};
    },
    inject(deps, callback) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      const list = Array.isArray(deps) ? deps : Object.keys(deps ?? {});
      if (list.every((dep) => servicePresent(dep, services))) {
        const previous = currentActivation;
        currentActivation = activation;
        try {
          callback(pluginCtx);
        } finally {
          currentActivation = previous;
        }
      } else {
        pendingInjects.push({ deps: list, callback, activationId, ctx: pluginCtx, scopeServices: services });
      }
      return () => {};
    },
    on(event, listener) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      if (event === 'dispose' && typeof listener === 'function') {
        registerDisposer(listener);
        return () => {};
      }
      if (typeof listener !== 'function') return () => {};
      if (!lifecycleListeners.has(event)) lifecycleListeners.set(event, []);
      const listeners = lifecycleListeners.get(event);
      listeners.push(listener);
      const unsubscribe = () => {
        const index = listeners.indexOf(listener);
        if (index >= 0) listeners.splice(index, 1);
      };
      registerDisposer(unsubscribe);
      return unsubscribe;
    },
    emit(event, ...args) {
      emitLifecycle(event, args);
      notifyHost(event, args);
    },
    waterfall(event, ...args) {
      // Mirrors vendor/cordis waterfall dispatch: listeners wrap the final
      // continuation, either short-circuiting with a value or deferring
      // through next().
      const final = typeof args[args.length - 1] === 'function' ? args.pop() : () => undefined;
      const listeners = [...(lifecycleListeners.get(event) ?? [])];
      const run = (index) => {
        if (index >= listeners.length) return final(...args);
        return listeners[index](...args, () => run(index + 1));
      };
      return run(0);
    },
    async parallel(event, ...args) {
      const listeners = [...(lifecycleListeners.get(event) ?? [])];
      await Promise.all(listeners.map((listener) => listener(...args)));
    },
    async serial(event, ...args) {
      const listeners = [...(lifecycleListeners.get(event) ?? [])];
      for (const listener of listeners) {
        await listener(...args);
      }
    },
    async bail(event, ...args) {
      const listeners = [...(lifecycleListeners.get(event) ?? [])];
      for (const listener of listeners) {
        const result = await listener(...args);
        if (result !== undefined) return result;
      }
      return undefined;
    },
    reflect: {
      // cordis Service-class constructors register through ctx.reflect.provide;
      // the live instance (with methods) enters the shared worker registry
      // exactly like a plain ctx.provide.
      provide(key, instance) {
        return pluginCtx.provide(key, instance);
      },
    },
    root: undefined,
    logger: {
      debug: (...args) => activation.logs.push({ level: 'debug', message: formatLog(args) }),
      info: (...args) => activation.logs.push({ level: 'info', message: formatLog(args) }),
      warn: (...args) => activation.logs.push({ level: 'warn', message: formatLog(args) }),
      error: (...args) => activation.logs.push({ level: 'error', message: formatLog(args) }),
    },
  });

  // Service property access (ctx.tools, ctx.fs, ...) resolves the shared
  // worker registry before the activation's static scope copies: a service
  // provided live inside the worker must never be shadowed by the sanitized
  // JSON projection of the same service republished through the native scope.
  const ctxMethodNames = new Set([
    'provide', 'effect', 'inject', 'on', 'emit', 'waterfall', 'parallel', 'serial', 'bail', 'reflect', 'logger', 'root',
    'get', 'ctx', 'dshHomePath', 'dshPath',
  ]);
  const proxiedCtx = new Proxy(pluginCtx, {
    get(target, prop) {
      if (typeof prop === 'string' && !ctxMethodNames.has(prop)) {
        if (serviceRegistry[prop] !== undefined) return serviceRegistry[prop];
        if (!(prop in target)) {
          const resolved = target.get(prop);
          if (resolved !== undefined) return resolved;
        }
      }
      const value = target[prop];
      return value;
    },
  });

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

  try {
    let applyResult;
    const previous = currentActivation;
    currentActivation = activation;
    try {
      if (typeof plugin === 'function') {
        if (Object.prototype.hasOwnProperty.call(plugin, 'apply') && typeof plugin.apply === 'function') {
          applyResult = plugin.apply(proxiedCtx, resolvedConfig);
        } else if (isClassConstructor(plugin)) {
          const instance = new plugin(proxiedCtx, resolvedConfig);
          applyResult = instance?.[Symbol.for('cordis.init')]?.();
        } else {
          applyResult = plugin(proxiedCtx, resolvedConfig);
        }
      } else if (plugin && typeof plugin.apply === 'function') {
        applyResult = plugin.apply(proxiedCtx, resolvedConfig);
      } else {
        throw new TypeError(`invalid plugin export for ${specifier}: expected function, class, or { apply }`);
      }
    } finally {
      currentActivation = previous;
    }
    await applyResult;
    if (pendingEffects.length > 0) {
      await Promise.all(pendingEffects);
    }
  } catch (error) {
    activation.active = false;
    await runDisposers(activation);
    const err = new Error(error?.message ?? String(error));
    err.__bridgeKind = 'apply';
    err.stack = error?.stack;
    throw err;
  }

  activations.set(activationId, activation);
  return {
    activationId,
    resolvedName,
    declaredInject,
    providedServices,
    effectCount: activation.disposers.length,
    logs: activation.logs.splice(0),
    toolCaptures: activation.toolCaptures,
    promptSectionCaptures: activation.promptSectionCaptures,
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
  const execShim = Object.assign({}, facts, {
    signal: controller.signal,
    deferContext(context) {
      deferredContexts.push(sanitizeJson(context));
    },
    concludeTurn() {
      concludesTurn = true;
    },
  });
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
    } else if (method === 'invoke') {
      result = await handleInvoke(params);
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
