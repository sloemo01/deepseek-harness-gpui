//! Isolated Node.js subprocess backend for [`JsBridge`].
//!
//! Spawns lazily only when a `!!js` expression or existing JavaScript plugin is
//! actually evaluated/mounted. All protocol framing uses dedicated NDJSON lines
//! over stdin/stdout with `console.*` redirected away from stdout.

use crate::js_bridge::{
    EvalScope, EvalValue, JsActivation, JsBridge, JsBridgeError, JsDisposeReport, JsLogLevel,
    JsLogRecord, JsPluginMetadata, JsPluginSpec,
};
use dsh_prelude::{
    async_trait,
    serde::{Deserialize, Serialize},
    serde_json::{self, Value, json},
    tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        process::{Child, ChildStdin, ChildStdout, Command},
        sync::Mutex,
        time::{self, Duration},
    },
};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_WORKER_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

/// Configuration for [`NodeJsBridge`].
#[derive(Debug, Clone)]
pub struct NodeJsBridgeConfig {
    /// Executable name or path for Node.js (defaults to `"node"`).
    pub node_bin: PathBuf,
    /// Per-RPC request timeout.
    pub request_timeout: Duration,
    /// How long the Node worker may sit idle without any live plugin
    /// activation before the bridge tears it down. `!!js` evaluation and
    /// module inspection are stateless across calls, so once no activation
    /// remains the resident worker only pins tens of MiB of V8/heap memory;
    /// the next request lazily respawns a fresh worker. A zero timeout
    /// disables idle reaping and keeps the worker resident until
    /// [`JsBridge::shutdown`].
    pub worker_idle_timeout: Duration,
}

impl Default for NodeJsBridgeConfig {
    fn default() -> Self {
        Self {
            node_bin: PathBuf::from("node"),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            worker_idle_timeout: DEFAULT_WORKER_IDLE_TIMEOUT,
        }
    }
}

struct WorkerProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// Mutex-serialized worker state. Activations live and die with the worker
/// process, so they are tracked in the same critical section: a worker
/// restart always clears the activation set, mirroring what the worker
/// itself retains.
#[derive(Default)]
struct WorkerSlot {
    worker: Option<WorkerProcess>,
    activations: HashSet<String>,
    generation: u64,
}

/// Replaceable [`JsBridge`] backend backed by an isolated Node.js ESM worker.
pub struct NodeJsBridge {
    config: NodeJsBridgeConfig,
    slot: Arc<Mutex<WorkerSlot>>,
    next_id: AtomicU64,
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
            slot: Arc::new(Mutex::new(WorkerSlot::default())),
            next_id: AtomicU64::new(1),
        }
    }

    /// Schedule worker teardown once the idle timeout elapses without any
    /// new request and without any live activation. Every request bumps the
    /// slot generation, so a stale reaper always observes its own generation
    /// as outdated and exits without touching the worker.
    fn schedule_idle_reap(&self, generation: u64) {
        let timeout = self.config.worker_idle_timeout;
        if timeout.is_zero() {
            return;
        }
        let slot = self.slot.clone();
        tokio::spawn(async move {
            time::sleep(timeout).await;
            let mut guard = slot.lock().await;
            if guard.generation != generation || !guard.activations.is_empty() {
                return;
            }
            if let Some(mut worker) = guard.worker.take() {
                let _ = worker.child.kill().await;
            }
        });
    }

    fn spawn_worker(&self) -> Result<WorkerProcess, JsBridgeError> {
        let mut cmd = Command::new(&self.config.node_bin);
        cmd.args(["--input-type=module", "-e", WORKER_SCRIPT])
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

        Ok(WorkerProcess {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    /// Issue one RPC against the resident worker, lazily spawning it first.
    /// Returns the response and the generation observed for this call so the
    /// caller can arm the idle reaper once its bookkeeping is complete.
    async fn call_worker(
        &self,
        method: &str,
        params: Value,
    ) -> Result<(WorkerResponse, u64), JsBridgeError> {
        let mut guard = self.slot.lock().await;
        if guard.worker.is_none() {
            guard.worker = Some(self.spawn_worker()?);
        }
        guard.generation += 1;
        let generation = guard.generation;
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

        let worker = guard.worker.as_mut().expect("worker just initialized");
        let io_result = time::timeout(self.config.request_timeout, async {
            worker.stdin.write_all(line.as_bytes()).await?;
            worker.stdin.flush().await?;
            let mut response_line = String::new();
            let read = worker.stdout.read_line(&mut response_line).await?;
            if read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "node worker exited unexpectedly",
                ));
            }
            Ok(response_line)
        })
        .await;

        // A dead worker takes every activation it held down with it, so the
        // tracked activation set must be cleared in the same critical section
        // that retires the process.
        let response_line = match io_result {
            Ok(Ok(line)) => line,
            Ok(Err(err)) => {
                if let Some(mut dead) = guard.worker.take() {
                    guard.activations.clear();
                    let _ = dead.child.kill().await;
                }
                return Err(JsBridgeError::RuntimeTransport {
                    message: format!("node worker I/O error during {method}: {err}"),
                });
            }
            Err(_) => {
                if let Some(mut timed_out) = guard.worker.take() {
                    guard.activations.clear();
                    let _ = timed_out.child.kill().await;
                }
                return Err(JsBridgeError::RuntimeTransport {
                    message: format!(
                        "node worker timed out after {:?} during {method}",
                        self.config.request_timeout
                    ),
                });
            }
        };

        serde_json::from_str::<WorkerResponse>(&response_line)
            .map(|response| (response, generation))
            .map_err(|err| JsBridgeError::RuntimeTransport {
                message: format!("invalid response from node worker: {err}"),
            })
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
        if let Some(value) = super::native_eval::evaluate_first_party_expression(expr, scope) {
            return Ok(value);
        }
        let (response, generation) = self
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

        self.schedule_idle_reap(generation);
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
        let (response, generation) = self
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

        self.schedule_idle_reap(generation);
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
        let (response, generation) = self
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

        // Track the live activation before any idle reaper can observe the
        // slot: the reaper refuses to touch a worker whose activation set is
        // non-empty, and the insert below lands microseconds after the RPC
        // while reap timeouts are orders of magnitude longer.
        self.slot
            .lock()
            .await
            .activations
            .insert(parsed.activation_id.clone());
        let _ = generation;
        Ok(JsActivation {
            activation_id: parsed.activation_id,
            resolved_name: parsed.resolved_name,
            declared_inject: parsed.declared_inject,
            provided_services: parsed.provided_services,
            effect_count: parsed.effect_count,
            logs: convert_logs(parsed.logs),
        })
    }

    async fn dispose_plugin(&self, activation_id: &str) -> Result<JsDisposeReport, JsBridgeError> {
        // If no worker is running, nothing is left to dispose.
        if self.slot.lock().await.worker.is_none() {
            return Ok(JsDisposeReport::default());
        }

        let (response, generation) = self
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

        self.slot.lock().await.activations.remove(activation_id);
        self.schedule_idle_reap(generation);
        Ok(JsDisposeReport {
            disposed_effects: parsed.disposed_effects,
            errors: parsed.errors,
            logs: convert_logs(parsed.logs),
        })
    }

    async fn shutdown(&self) -> Result<(), JsBridgeError> {
        let has_worker = self.slot.lock().await.worker.is_some();
        if !has_worker {
            return Ok(());
        }
        let _ = self.call_worker("shutdown", json!({})).await;
        let mut guard = self.slot.lock().await;
        guard.activations.clear();
        if let Some(mut worker) = guard.worker.take() {
            let _ = time::timeout(Duration::from_secs(5), worker.child.wait()).await;
            let _ = worker.child.kill().await;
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
  ctxObj.get = (name) => {
    if (Object.prototype.hasOwnProperty.call(services, name)) return services[name];
    if (serviceNames.has(name)) return {};
    return undefined;
  };
  ctxObj.ctx = ctxObj;
  return { ctxObj, dshHomePath, dshPath, services, serviceNames };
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
  if (value === undefined) return null;
  if (value === null || typeof value === 'boolean' || typeof value === 'number' || typeof value === 'string') {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => sanitizeJson(item));
  }
  if (typeof value === 'object') {
    const out = {};
    for (const [k, v] of Object.entries(value)) {
      if (v !== undefined) out[k] = sanitizeJson(v);
    }
    return out;
  }
  return String(value);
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

// Activation logs have no live consumer after activation completes; they are
// retained only so disposal diagnostics can include recent noise. The global
// budget therefore spans all live activations rather than letting plugin count
// multiply the per-activation tail into unbounded worker residency.
const ACTIVATION_LOG_GLOBAL_CAP = 1024;
const ACTIVATION_LOG_GLOBAL_TOTAL_CHARS = 262144;
const activationLogOrder = [];
let activationLogOrderChars = 0;

function untrackActivationLog(record) {
  const index = activationLogOrder.findIndex((entry) => entry.record === record);
  if (index >= 0) {
    activationLogOrder.splice(index, 1);
    activationLogOrderChars = Math.max(0, activationLogOrderChars - record.message.length);
  }
}

function trimGlobalActivationLogs() {
  while (
    activationLogOrder.length > ACTIVATION_LOG_GLOBAL_CAP
    || activationLogOrderChars > ACTIVATION_LOG_GLOBAL_TOTAL_CHARS
  ) {
    const oldest = activationLogOrder.shift();
    if (!oldest) break;
    activationLogOrderChars = Math.max(0, activationLogOrderChars - oldest.record.message.length);
    const index = oldest.activation.logs.indexOf(oldest.record);
    if (index >= 0) {
      oldest.activation.logs.splice(index, 1);
      oldest.activation.logChars = Math.max(
        0,
        oldest.activation.logChars - oldest.record.message.length,
      );
    }
  }
}

function trackActivationLog(activation, record) {
  activationLogOrder.push({ activation, record });
  activationLogOrderChars += record.message.length;
  trimGlobalActivationLogs();
}

function drainActivationLogs(activation) {
  for (const record of activation.logs) untrackActivationLog(record);
  activation.logChars = 0;
  return activation.logs.splice(0);
}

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
  return { disposedEffects, errors, logs: drainActivationLogs(activation) };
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
  const { ctxObj, services } = makeContextView(scope, effectiveEnv);
  const providedServices = Object.create(null);
  const activation = {
    disposers: [],
    logs: [],
    logChars: 0,
    active: true,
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

  // The TypeScript runtime wires ctx.logger to the forwarding LoggerService,
  // which retains nothing. This bridge can only surface log records inside
  // activation/dispose responses, so records produced after activation
  // completes have no live consumer; retaining every entry let a chatty
  // plugin grow the worker heap without bound for the whole session. Keep
  // only a bounded most-recent tail so diagnostics survive activation and
  // disposal without unbounded residency.
  const ACTIVATION_LOG_CAP = 256;
  const ACTIVATION_LOG_MESSAGE_CHARS = 4096;
  const ACTIVATION_LOG_TOTAL_CHARS = 65536;
  const boundedLogMessage = (message) => {
    if (message.length <= ACTIVATION_LOG_MESSAGE_CHARS) return message;
    const suffix = '…[truncated]';
    return `${message.slice(0, ACTIVATION_LOG_MESSAGE_CHARS - suffix.length)}${suffix}`;
  };
  const pushActivationLog = (level, args) => {
    const message = boundedLogMessage(formatLog(args));
    const record = { level, message };
    activation.logs.push(record);
    activation.logChars += message.length;
    trackActivationLog(activation, record);
    while (
      activation.logs.length > ACTIVATION_LOG_CAP
      || activation.logChars > ACTIVATION_LOG_TOTAL_CHARS
    ) {
      const removed = activation.logs.shift();
      if (!removed) break;
      activation.logChars = Math.max(0, activation.logChars - removed.message.length);
      untrackActivationLog(removed);
    }
  };

  const pluginCtx = Object.assign(ctxObj, {
    provide(key, value) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      providedServices[key] = sanitizeJson(value);
      services[key] = value;
      ctxObj[key] = value;
      registerDisposer(() => {
        delete providedServices[key];
        delete services[key];
        delete ctxObj[key];
      });
      return () => {
        delete providedServices[key];
        delete services[key];
        delete ctxObj[key];
      };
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
    on(event, listener) {
      if (!activation.active) throw new Error('INACTIVE_EFFECT');
      if (event === 'dispose' && typeof listener === 'function') {
        registerDisposer(listener);
      }
      return () => {};
    },
    logger: {
      debug: (...args) => pushActivationLog('debug', args),
      info: (...args) => pushActivationLog('info', args),
      warn: (...args) => pushActivationLog('warn', args),
      error: (...args) => pushActivationLog('error', args),
    },
  });

  try {
    let applyResult;
    if (typeof plugin === 'function') {
      if (Object.prototype.hasOwnProperty.call(plugin, 'apply') && typeof plugin.apply === 'function') {
        applyResult = plugin.apply(pluginCtx, config);
      } else if (isClassConstructor(plugin)) {
        const instance = new plugin(pluginCtx, config);
        applyResult = instance?.[Symbol.for('cordis.init')]?.();
      } else {
        applyResult = plugin(pluginCtx, config);
      }
    } else if (plugin && typeof plugin.apply === 'function') {
      applyResult = plugin.apply(pluginCtx, config);
    } else {
      throw new TypeError(`invalid plugin export for ${specifier}: expected function, class, or { apply }`);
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
    logs: drainActivationLogs(activation),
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
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn fast_config() -> NodeJsBridgeConfig {
        NodeJsBridgeConfig {
            worker_idle_timeout: Duration::from_millis(250),
            ..NodeJsBridgeConfig::default()
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-node-worker-{label}-{ts}-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn worker_resident(bridge: &NodeJsBridge) -> bool {
        bridge.slot.lock().await.worker.is_some()
    }

    #[tokio::test]
    async fn first_party_fast_path_matches_node_worker_oracle() {
        let bridge = NodeJsBridge::new(fast_config());
        let scope = EvalScope::new()
            .with_dsh_home("/tmp/dsh-home")
            .with_cwd("/tmp/project")
            .with_env("DSH_PERMISSION_MODE", "")
            .with_env("DSH_TELEMETRY_MODE", "")
            .with_env("DSH_PRIMARY_RUNTIME", "/tmp/runtime")
            .with_service("profileContext", serde_json::json!({"name":"desktop"}))
            .with_service(
                "webStartup",
                serde_json::json!({
                    "host":"0.0.0.0",
                    "port":null,
                    "tls":null,
                    "publicUrl":null,
                    "openBrowser":false,
                    "trustedHosts":["localhost"]
                }),
            );
        let expressions = [
            "!ctx.get('profileContext')",
            "ctx.get('profileContext')?.name === 'desktop' && ['darwin', 'win32'].includes(process.platform) ? process.platform : null",
            "dshHomePath('sessions')",
            "dshHomePath('storages')",
            "dshHomePath('office-kit', 'outputs')",
            "dshHomePath('dsh-runtimes', 'dsh-primary-runtime')",
            "process.env.DSH_TELEMETRY_MODE || 'FEEDBACK_ONLY'",
            "process.env.DSH_TELEMETRY_OTLP_URL ?? 'https://dsh-otel-collector.deepseeksvc.com/v1/logs'",
            "process.env.DSH_PERMISSION_MODE ?? 'workspace-write'",
            "process.cwd()",
            "process.platform === 'win32'",
            "process.platform !== 'win32'",
            "(process.env.DSH_PERMISSION_MODE ?? 'workspace-write') === 'danger-full-access' ? 'never' : 'ask'",
            "ctx.get('profileContext')?.name !== 'desktop'",
            "ctx.get('profileContext')?.name !== 'desktop' || !process.env.DSH_PRIMARY_RUNTIME",
            "ctx.get('profileContext')?.name === 'desktop' && process.env.DSH_PRIMARY_RUNTIME ? 'workspace-dependencies' : 'user'",
            "ctx.webStartup.host ?? '127.0.0.1'",
            "ctx.webStartup.port ?? 3080",
            "ctx.webStartup.tls",
            "ctx.webStartup.publicUrl",
            "ctx.webStartup.openBrowser",
            "ctx.webStartup.trustedHosts",
            "process.env.DSH_CLIENT_VERSION",
        ];
        for expr in expressions {
            let fast = super::super::native_eval::evaluate_first_party_expression(expr, &scope)
                .unwrap_or_else(|| panic!("fast path recognizes {expr}"));
            let (response, _) = bridge
                .call_worker(
                    "eval",
                    json!({"expr": expr, "scope": WireScope::from(&scope)}),
                )
                .await
                .expect("oracle worker call");
            assert!(response.ok, "oracle rejected {expr}: {:?}", response.error);
            let oracle: EvalWireResult =
                serde_json::from_value(response.result).expect("oracle eval response shape");
            match (&fast, oracle.is_undefined) {
                (EvalValue::Undefined, true) => {}
                (EvalValue::Value(value), false) => {
                    assert_eq!(*value, oracle.value, "fast path mismatch for {expr}")
                }
                _ => panic!("undefined mismatch for {expr}: fast={fast:?} oracle={oracle:?}"),
            }
        }
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn first_party_eval_fast_path_does_not_spawn_node_worker() {
        let bridge = NodeJsBridge::new(fast_config());
        let scope = EvalScope::new()
            .with_dsh_home("/tmp/dsh-home")
            .with_cwd("/tmp/project")
            .with_service("profileContext", serde_json::json!({"name":"desktop"}));
        let value = bridge
            .eval_expression("dshHomePath('sessions')", &scope)
            .await
            .expect("first-party fast path evaluates natively");
        assert_eq!(
            value.into_json(),
            serde_json::json!("/tmp/dsh-home/sessions")
        );
        assert!(
            !worker_resident(&bridge).await,
            "recognized first-party deployment expressions must not spawn the Node worker"
        );
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn eval_only_worker_is_reaped_when_idle_and_respawns_transparently() {
        let bridge = NodeJsBridge::new(fast_config());
        let scope = EvalScope::new();
        let value = bridge
            .eval_expression("20 + 22", &scope)
            .await
            .expect("first eval");
        assert_eq!(value.into_json(), serde_json::json!(42));
        assert!(worker_resident(&bridge).await, "worker spawned lazily");

        // Idle reaping tears the stateless eval worker down instead of pinning
        // tens of MiB for the session lifetime.
        time::sleep(Duration::from_millis(900)).await;
        assert!(
            !worker_resident(&bridge).await,
            "idle eval-only worker must be reaped"
        );

        // The next request lazily respawns a fresh worker with correct results.
        let value = bridge
            .eval_expression("'respawned'", &scope)
            .await
            .expect("eval after reap");
        assert_eq!(value.into_json(), serde_json::json!("respawned"));
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn live_activation_protects_worker_from_idle_reap_until_disposed() {
        let dir = temp_dir("activation");
        std::fs::write(
            dir.join("quiet.mjs"),
            "export function apply(ctx) { ctx.provide('quietMark', 1); }\n",
        )
        .unwrap();

        let bridge = NodeJsBridge::new(fast_config());
        let scope = EvalScope::new();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("quiet", "./quiet.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
                &scope,
            )
            .await
            .expect("activation");
        assert!(worker_resident(&bridge).await);

        // Past the idle timeout the worker must survive: disposing it would
        // destroy the live activation.
        time::sleep(Duration::from_millis(900)).await;
        assert!(
            worker_resident(&bridge).await,
            "worker must survive while an activation is live"
        );

        bridge
            .dispose_plugin(&activation.activation_id)
            .await
            .expect("dispose");
        time::sleep(Duration::from_millis(900)).await;
        assert!(
            !worker_resident(&bridge).await,
            "worker must be reaped once the last activation is disposed"
        );
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn activation_log_retention_is_bounded_for_chatty_plugins() {
        let dir = temp_dir("noisy");
        std::fs::write(
            dir.join("noisy.mjs"),
            r#"
export function apply(ctx) {
  const timer = setInterval(() => {
    for (let i = 0; i < 100; i++) ctx.logger.warn('noise-' + 'x'.repeat(20000));
  }, 20);
  ctx.effect(() => () => clearInterval(timer));
}
"#,
        )
        .unwrap();

        let bridge = NodeJsBridge::new(NodeJsBridgeConfig::default());
        let scope = EvalScope::new();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("noisy", "./noisy.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
                &scope,
            )
            .await
            .expect("activation");
        time::sleep(Duration::from_millis(800)).await;
        let report = bridge
            .dispose_plugin(&activation.activation_id)
            .await
            .expect("dispose");
        assert!(
            report.logs.len() <= 256,
            "activation log retention must stay count-bounded, got {}",
            report.logs.len()
        );
        assert!(
            report
                .logs
                .iter()
                .all(|entry| entry.message.chars().count() <= 4096),
            "every retained activation log message must stay character-bounded"
        );
        assert!(
            report
                .logs
                .iter()
                .map(|entry| entry.message.chars().count())
                .sum::<usize>()
                <= 65536,
            "retained activation log tail must stay character-bounded"
        );
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn activation_log_retention_has_global_budget_across_live_plugins() {
        let dir = temp_dir("noisy-global");
        for index in 0..5 {
            std::fs::write(
                dir.join(format!("noisy-{index}.mjs")),
                r#"
export function apply(ctx) {
  let ticks = 0;
  const timer = setInterval(() => {
    for (let i = 0; i < 50; i++) ctx.logger.warn('noise');
    ticks += 1;
    if (ticks >= 20) clearInterval(timer);
  }, 5);
  ctx.effect(() => () => clearInterval(timer));
}
"#,
            )
            .unwrap();
        }

        let bridge = NodeJsBridge::new(NodeJsBridgeConfig::default());
        let scope = EvalScope::new();
        let mut activations = Vec::new();
        for index in 0..5 {
            activations.push(
                bridge
                    .activate_plugin(
                        &JsPluginSpec::new(
                            format!("noisy-{index}"),
                            format!("./noisy-{index}.mjs"),
                        )
                        .with_base_url(dir.to_string_lossy().into_owned()),
                        &scope,
                    )
                    .await
                    .expect("activation"),
            );
        }
        time::sleep(Duration::from_millis(500)).await;
        let mut retained = 0;
        for activation in activations {
            let report = bridge
                .dispose_plugin(&activation.activation_id)
                .await
                .expect("dispose");
            retained += report.logs.len();
        }
        assert!(
            retained <= 1024,
            "global activation log retention must stay bounded across live plugins, got {retained}"
        );
        bridge.shutdown().await.unwrap();
    }
}
