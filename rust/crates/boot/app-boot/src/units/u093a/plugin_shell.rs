//! `ctx.shell` for worker plugins: the worker's rc.3 `shell` service runs its
//! commands through the native bash executor this profile composed.
//!
//! The worker sends `shell/*` host calls; a run is held here by id until the
//! worker releases it. Output reads and kill stay available while another call
//! waits for the run's result.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio::sync::OnceCell;
use dsh_shell_bash_sandbox::units::u112b::{
    BashExecRequest, BashRunResult, CollectedOutput, SandboxBashExecutor, SandboxExecutionPolicy,
    SandboxedBashExecution, ShellSandboxInfo,
};
use dsh_shell_shell::{ExpiryPolicy, ShellConfig};
use dsh_subprocess_subprocess::{CancellationToken, OutputStream};

/// The composed bash executor and the defaults its `resolve` applies.
struct Composed {
    executor: Arc<SandboxBashExecutor>,
    defaults: Value,
}

static COMPOSED: RwLock<Option<Arc<Composed>>> = RwLock::new(None);
static RUNS: Mutex<Option<HashMap<u64, Arc<Run>>>> = Mutex::new(None);
static NEXT_RUN: AtomicU64 = AtomicU64::new(1);

struct Run {
    execution: SandboxedBashExecution,
    cancellation: CancellationToken,
    result: OnceCell<Result<Value, String>>,
}

/// Record the profile's bash executor for worker plugins.
pub(super) fn register(executor: Arc<SandboxBashExecutor>, config: &ShellConfig) {
    let defaults = json!({
        "timeoutMs": config.timeout.as_millis() as f64,
        "maxTimeoutMs": config.max_timeout.as_millis() as f64,
        "stdoutMaxBytes": config.output_limit as f64,
        "workdir": config.cwd.to_string_lossy(),
    });
    *COMPOSED.write().expect("plugin shell poisoned") = Some(Arc::new(Composed { executor, defaults }));
}

/// The composed executor's request defaults, which every worker activation
/// scope carries as `shellDefaults` so `shell.resolve` answers synchronously.
pub(super) fn defaults_value() -> Value {
    composed().map_or(Value::Null, |composed| composed.defaults.clone())
}

fn composed() -> Result<Arc<Composed>, String> {
    COMPOSED
        .read()
        .expect("plugin shell poisoned")
        .clone()
        .ok_or_else(|| "shell: no bash executor is composed in this profile".to_owned())
}

fn run(params: &Value) -> Result<Arc<Run>, String> {
    let id = params.get("id").and_then(Value::as_u64).ok_or("shell: missing run id")?;
    RUNS.lock()
        .expect("plugin shell runs poisoned")
        .get_or_insert_with(HashMap::new)
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("shell: run {id} is not open"))
}

fn duration_ms(value: Option<&Value>) -> Option<Duration> {
    value.and_then(Value::as_f64).filter(|ms| ms.is_finite() && *ms > 0.0).map(|ms| Duration::from_millis(ms as u64))
}

fn string_map(value: Option<&Value>) -> std::collections::BTreeMap<std::ffi::OsString, std::ffi::OsString> {
    value
        .and_then(Value::as_object)
        .map(|map| map.iter().filter_map(|(key, value)| Some((key.into(), value.as_str()?.into()))).collect())
        .unwrap_or_default()
}

/// rc.3 `ShellSandboxInfo`: `enforcement` and `runnerFailed` are optional and
/// left out when absent or false.
fn sandbox_value(info: Option<ShellSandboxInfo>) -> Value {
    let Some(info) = info else {
        return Value::Null;
    };
    let mut value = json!({ "mode": info.mode, "denied": info.denied });
    if let Some(enforcement) = info.enforcement {
        value["enforcement"] = json!(enforcement);
    }
    if info.runner_failed {
        value["runnerFailed"] = json!(true);
    }
    value
}

fn output_value(output: CollectedOutput) -> Value {
    let mut value = json!({ "text": output.text, "truncated": output.truncated });
    if let Some(path) = output.spill_path {
        value["spillPath"] = json!(path.to_string_lossy());
    }
    value
}

/// rc.3 `SandboxExecutionPolicy` from a worker spec; `None` when the spec
/// carries none, so the executor applies its composed default.
fn sandbox_policy(value: Option<&Value>) -> Result<Option<SandboxExecutionPolicy>, String> {
    let Some(policy) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let mode = policy
        .get("mode")
        .and_then(Value::as_str)
        .ok_or("shell: spec.sandboxPolicy.mode must be a string")?
        .parse()
        .map_err(|_| "shell: spec.sandboxPolicy.mode is not a sandbox mode".to_owned())?;
    let workspace_root = policy
        .get("workspaceRoot")
        .and_then(Value::as_str)
        .ok_or("shell: spec.sandboxPolicy.workspaceRoot must be a string")?;
    let additional_writable_roots = policy
        .get("additionalWritableRoots")
        .and_then(Value::as_array)
        .map(|roots| roots.iter().filter_map(Value::as_str).map(Into::into).collect())
        .unwrap_or_default();
    Ok(Some(SandboxExecutionPolicy {
        mode,
        workspace_root: workspace_root.into(),
        additional_writable_roots,
        session_id: policy.get("sessionId").and_then(Value::as_str).map(str::to_owned),
    }))
}

fn result_value(result: BashRunResult) -> Value {
    json!({
        "exitCode": result.exit_code,
        "signal": result.signal.map(super::sandbox_factories::signal_name),
        "timedOut": result.timed_out,
        "aborted": result.aborted,
        "timeoutMs": result.timeout.as_millis() as f64,
        "stdout": output_value(result.stdout),
        "stderr": output_value(result.stderr),
        "sandbox": sandbox_value(result.sandbox),
    })
}

/// Handle one `shell/*` host call; `None` for any other service.
pub(super) async fn call(service: &str, params: &Value) -> Option<Result<Value, String>> {
    let outcome = match service {
        "shell/defaults" => composed().map(|composed| composed.defaults.clone()),
        "shell/execute" => execute(params).await,
        "shell/wait" => match run(params) {
            Ok(run) => wait(&run).await,
            Err(error) => Err(error),
        },
        "shell/read" => run(params).map(|run| {
            let read = run.execution.read_output();
            json!({
                "read": { "delta": read.delta, "lossy": read.lossy },
                "sandbox": sandbox_value(run.execution.sandbox()),
                "settled": run.result.initialized(),
            })
        }),
        "shell/observed" => run(params).map(|run| {
            let stream = |name: &str, stream: OutputStream| {
                let offset = params.get(name).and_then(Value::as_u64).unwrap_or(0);
                let read = run.execution.observed_output(stream, offset);
                json!({
                    "bytes": read.bytes,
                    "nextOffset": read.next_offset,
                    "lossy": read.lossy,
                    "spillPath": run.execution.spill_path(stream).map(|path| path.to_string_lossy().into_owned()),
                })
            };
            json!({
                "stdout": stream("stdout", OutputStream::Stdout),
                "stderr": stream("stderr", OutputStream::Stderr),
            })
        }),
        "shell/kill" => run(params).map(|run| Value::Bool(run.execution.kill())),
        "shell/abort" => run(params).map(|run| {
            run.cancellation.cancel();
            Value::Null
        }),
        "shell/release" => {
            if let Some(id) = params.get("id").and_then(Value::as_u64) {
                RUNS.lock().expect("plugin shell runs poisoned").get_or_insert_with(HashMap::new).remove(&id);
            }
            Ok(Value::Null)
        }
        _ => return None,
    };
    Some(outcome)
}

async fn execute(params: &Value) -> Result<Value, String> {
    let composed = composed()?;
    let spec = params.get("spec").ok_or("shell: execute needs a spec")?;
    let command = spec.get("command").and_then(Value::as_str).ok_or("shell: spec.command must be a string")?;
    let cancellation = CancellationToken::default();
    let request = BashExecRequest {
        command: command.to_owned(),
        workdir: spec.get("workdir").and_then(Value::as_str).map(Into::into),
        timeout: duration_ms(spec.get("timeoutMs")),
        on_expiry: match spec.get("onExpiry").and_then(Value::as_str) {
            Some("none") => ExpiryPolicy::None,
            _ => ExpiryPolicy::Kill,
        },
        stdout_max_bytes: spec
            .get("stdoutMaxBytes")
            .and_then(Value::as_f64)
            .filter(|bytes| bytes.is_finite() && *bytes > 0.0)
            .map(|bytes| bytes as usize),
        cancellation: cancellation.clone(),
        stdin: spec.get("stdin").and_then(Value::as_str).map(|text| text.as_bytes().to_vec()),
        env: string_map(spec.get("env")),
        dsh_env: string_map(spec.get("dshEnv")),
        sandbox_policy: sandbox_policy(spec.get("sandboxPolicy"))?,
    };
    let resolved = composed.executor.resolve(request).map_err(|error| error.to_string())?;
    let execution = composed.executor.execute(resolved).await.map_err(|error| error.to_string())?;
    let id = NEXT_RUN.fetch_add(1, Ordering::Relaxed);
    let sandbox = sandbox_value(execution.sandbox());
    let run = Arc::new(Run { execution, cancellation, result: OnceCell::new() });
    RUNS.lock().expect("plugin shell runs poisoned").get_or_insert_with(HashMap::new).insert(id, run.clone());
    // The run settles even when no caller waits, so `done` and a late
    // `result()` see the same outcome.
    dsh_prelude::tokio::spawn(async move {
        let _ = wait(&run).await;
    });
    Ok(json!({ "id": id, "sandbox": sandbox }))
}

async fn wait(run: &Run) -> Result<Value, String> {
    run.result
        .get_or_init(|| async {
            run.execution.clone().result().await.map(result_value).map_err(|error| error.to_string())
        })
        .await
        .clone()
}

/// Runs still open for the worker, for its idle pin.
pub(super) fn open_runs() -> usize {
    RUNS.lock()
        .expect("plugin shell runs poisoned")
        .as_ref()
        .map_or(0, |runs| runs.values().filter(|run| !run.result.initialized()).count())
}

/// The worker that owned every run is gone: stop live runs and drop them all.
pub(super) fn release_all() {
    let runs = RUNS.lock().expect("plugin shell runs poisoned").take();
    for run in runs.into_iter().flat_map(HashMap::into_values) {
        if !run.result.initialized() {
            run.cancellation.cancel();
            run.execution.kill();
        }
    }
}
