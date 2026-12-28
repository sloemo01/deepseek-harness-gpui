//! Process-per-program Node provider for the `ptcRuntime` service.
//!
//! Each program runs in a fresh Node child (`worker.js`, passed with `-e`) that
//! exchanges one JSON object per line with the host: program `tools.<name>(args)`
//! calls arrive as `call` lines and are answered through the run's
//! [`PtcBindingFunction`]s. A non-`danger-full-access` policy wraps the child's
//! argv with the local sandbox chain; when that chain cannot enforce the mode
//! the run settles as a `sandbox-unavailable` failure and nothing is spawned.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use dsh_ptc_runtime_ptc_runtime::units::u107b::{
    ImageAttachmentRef, PtcAbortSignal, PtcBindingFunction, PtcBindingValue, PtcOutput,
    PtcProgramFormat, PtcRunFailure,
    PtcRunFailureKind, PtcRunRequest, PtcRunResult, PtcRunSandbox, PtcRunSpec, PtcRuntime,
    PtcRuntimeError, PtcRuntimeErrorCode, PtcRuntimeTimeout, PtcTimeoutMs, SandboxEnforcement,
    SandboxExecutionPolicy, SandboxMode,
};
use dsh_prelude::async_trait;
use dsh_sandbox_sandbox::units::u110b as sandbox;
use dsh_sandbox_sandbox_local::units::u110b::{LocalSandboxPolicy, LocalSandboxProvider};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// The worker program, evaluated with `node -e`.
const WORKER_SOURCE: &str = include_str!("worker.js");

/// Deployment-varying limits for [`NodePtcRuntime`].
#[derive(Debug, Clone)]
pub struct NodeRuntimeConfig {
    /// Node executable; resolved on `PATH` when relative.
    pub executable: PathBuf,
    /// Elapsed deadline applied when a program names none, in milliseconds.
    pub timeout_ms: f64,
    /// Largest accepted `timeoutMs`, in milliseconds.
    pub max_timeout_ms: f64,
    /// Combined cap on captured program output bytes.
    pub max_output_bytes: usize,
    /// V8 old-generation heap limit in MiB.
    pub max_old_generation_size_mb: u32,
    /// Standing file policy mode reported by [`PtcRuntime::sandbox_mode`].
    pub default_mode: SandboxMode,
    /// Time to wait after `stop` before killing the child, in milliseconds.
    pub grace_ms: u64,
}

impl Default for NodeRuntimeConfig {
    fn default() -> Self {
        Self {
            executable: PathBuf::from("node"),
            timeout_ms: 120_000.0,
            max_timeout_ms: 600_000.0,
            max_output_bytes: 67_108_864,
            max_old_generation_size_mb: 512,
            default_mode: SandboxMode::WorkspaceWrite,
            grace_ms: 3_000,
        }
    }
}

const EXECUTION_INSTRUCTIONS: &str = "The program is the body of an async TypeScript function; only erasable syntax is accepted, with no enum or namespaces. Type annotations are advisory. Top-level await and return are supported. Show selected text with inspect(...values); console output is captured too. Each call runs in a fresh Node process. Node APIs are available through await import(...). Relative paths use the supplied working directory; process.env starts empty. Direct filesystem access follows this execution's sandbox policy.";

/// Node provider that confines each program through the local sandbox chain.
pub struct NodePtcRuntime {
    config: NodeRuntimeConfig,
    sandbox: Arc<LocalSandboxProvider>,
}

impl NodePtcRuntime {
    /// Build a provider over an explicit sandbox chain.
    pub fn new(config: NodeRuntimeConfig, sandbox: Arc<LocalSandboxProvider>) -> Self {
        Self { config, sandbox }
    }

    fn fail(
        &self,
        kind: PtcRunFailureKind,
        message: String,
        output: Vec<PtcOutput>,
        sandbox: Option<PtcRunSandbox>,
        truncated: bool,
    ) -> PtcRunResult {
        PtcRunResult {
            sandbox,
            value: None,
            output,
            output_truncated: truncated.then_some(true),
            error: Some(PtcRunFailure { kind, message }),
        }
    }
}

fn sandbox_mode(mode: SandboxMode) -> sandbox::SandboxMode {
    match mode {
        SandboxMode::ReadOnly => sandbox::SandboxMode::ReadOnly,
        SandboxMode::WorkspaceWrite => sandbox::SandboxMode::WorkspaceWrite,
        SandboxMode::DangerFullAccess => sandbox::SandboxMode::DangerFullAccess,
    }
}

fn enforcement(value: sandbox::Enforcement) -> SandboxEnforcement {
    match value {
        sandbox::Enforcement::Full => SandboxEnforcement::Full,
        sandbox::Enforcement::Partial => SandboxEnforcement::Partial,
    }
}

/// Images handed to one program. The worker names an image by its index here.
type ProgramImages = Arc<std::sync::Mutex<Vec<ImageAttachmentRef>>>;

/// The JSON sent to the worker for `value`, with null in place of each image.
///
/// JSON cannot carry an image, so `placed` receives one entry per image: where
/// it belongs in the value (`at`), its id, and the fields a program may read.
fn wire_value(
    value: &PtcBindingValue,
    at: &mut Vec<Value>,
    images: &ProgramImages,
    placed: &mut Vec<Value>,
) -> Value {
    match value {
        PtcBindingValue::Null => Value::Null,
        PtcBindingValue::Bool(value) => Value::Bool(*value),
        PtcBindingValue::Number(value) => Value::Number(value.clone()),
        PtcBindingValue::String(value) => Value::String(value.clone()),
        PtcBindingValue::Array(values) => {
            let mut array = Vec::new();
            for (index, value) in values.iter().enumerate() {
                at.push(json!(index));
                array.push(wire_value(value, at, images, placed));
                at.pop();
            }
            Value::Array(array)
        }
        PtcBindingValue::Object(values) => {
            let mut object = serde_json::Map::new();
            for (key, value) in values {
                at.push(json!(key));
                object.insert(key.clone(), wire_value(value, at, images, placed));
                at.pop();
            }
            Value::Object(object)
        }
        PtcBindingValue::Image(image) => {
            let attachment = image.attachment();
            let id = {
                let mut images = images.lock().expect("program images poisoned");
                images.push(attachment.clone());
                images.len() - 1
            };
            placed.push(json!({
                "at": at,
                "id": id,
                "attachmentId": attachment.attachment_id,
                "path": image.path(),
                "width": attachment.width,
                "height": attachment.height,
            }));
            Value::Null
        }
    }
}

/// Everything the child reported before it settled.
enum Event {
    Line(String),
    Closed,
}

#[async_trait]
impl PtcRuntime for NodePtcRuntime {
    fn language(&self) -> &str {
        "typescript"
    }

    fn isolation(&self) -> &str {
        "process"
    }

    fn program_format(&self) -> PtcProgramFormat {
        PtcProgramFormat::FunctionBody
    }

    fn execution_instructions(&self) -> &str {
        EXECUTION_INSTRUCTIONS
    }

    fn sandbox_mode(&self) -> Option<SandboxMode> {
        Some(self.config.default_mode)
    }

    fn timeout(&self) -> Option<PtcRuntimeTimeout> {
        Some(PtcRuntimeTimeout {
            default_ms: self.config.timeout_ms,
            max_ms: self.config.max_timeout_ms,
        })
    }

    fn resolve(&self, request: PtcRunRequest) -> Result<PtcRunSpec, PtcRuntimeError> {
        let invalid = |message: &str| {
            PtcRuntimeError::new(message, PtcRuntimeErrorCode::InvalidArgument)
        };
        let policy = request
            .sandbox_policy
            .clone()
            .ok_or_else(|| invalid("ptc-runtime-node: run requires a resolved sandbox policy"))?;
        let cwd = request.cwd.clone().unwrap_or_else(|| policy.workspace_root.clone());
        let timeout_ms = match request.timeout_ms {
            PtcTimeoutMs::NoDeadline => None,
            other => {
                let wanted = other.or_provider_default(self.config.timeout_ms);
                wanted.map(|ms| ms.min(self.config.max_timeout_ms))
            }
        };
        if let Some(ms) = timeout_ms
            && (!ms.is_finite() || ms <= 0.0)
        {
            return Err(invalid("ptc-runtime-node: timeoutMs must be positive and finite"));
        }
        Ok(PtcRunSpec::resolve(request, cwd, timeout_ms))
    }

    async fn run(&self, spec: PtcRunSpec) -> Result<PtcRunResult, PtcRuntimeError> {
        let Some(policy) = spec.sandbox_policy.clone() else {
            return Err(PtcRuntimeError::new(
                "ptc-runtime-node: run requires a resolved sandbox policy",
                PtcRuntimeErrorCode::InvalidArgument,
            ));
        };
        let mut sandbox_report = PtcRunSandbox {
            mode: policy.mode,
            denied: false,
            enforcement: None,
        };
        let mut argv: Vec<std::ffi::OsString> = vec![
            self.config.executable.clone().into_os_string(),
            format!("--max-old-space-size={}", self.config.max_old_generation_size_mb).into(),
            "--no-warnings".into(),
            "-e".into(),
            WORKER_SOURCE.into(),
        ];
        let mut denial_signatures = Vec::new();
        if policy.mode != SandboxMode::DangerFullAccess {
            let local = LocalSandboxPolicy {
                mode: sandbox_mode(policy.mode),
                workspace_root: PathBuf::from(&policy.workspace_root),
                additional_writable_roots: policy
                    .additional_writable_roots
                    .iter()
                    .flatten()
                    .map(PathBuf::from)
                    .collect(),
                session_id: policy.session_id.as_ref().map(|id| id.as_str().to_owned()),
            };
            match self.sandbox.confine_detailed(&argv, &local, None) {
                Ok(confined) => {
                    sandbox_report.enforcement = Some(enforcement(confined.enforcement));
                    denial_signatures = confined.denial_signatures;
                    argv = confined.argv;
                }
                Err(error) => {
                    return Ok(self.fail(
                        PtcRunFailureKind::SandboxUnavailable,
                        error.to_string(),
                        Vec::new(),
                        Some(sandbox_report),
                        false,
                    ));
                }
            }
        }

        let mut command = Command::new(&argv[0]);
        command
            .args(&argv[1..])
            .current_dir(&spec.cwd)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // Its own group, so what the program starts ends with it.
        #[cfg(unix)]
        command.process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                return Ok(self.fail(
                    PtcRunFailureKind::SandboxUnavailable,
                    format!("failed to start {}: {error}", argv[0].to_string_lossy()),
                    Vec::new(),
                    Some(sandbox_report),
                    false,
                ));
            }
        };
        let _group = ProgramGroup(child.id());
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let mut stderr = child.stderr.take().expect("stderr is piped");

        let (events, mut inbox) = mpsc::unbounded_channel::<Event>();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if events.send(Event::Line(line)).is_err() {
                    return;
                }
            }
            let _ = events.send(Event::Closed);
        });
        let stderr_tail = Arc::new(std::sync::Mutex::new(String::new()));
        let stderr_sink = stderr_tail.clone();
        let tail_cap = self.config.max_output_bytes.min(1 << 20);
        tokio::spawn(async move {
            let mut buffer = [0u8; 4096];
            while let Ok(read) = stderr.read(&mut buffer).await {
                if read == 0 {
                    return;
                }
                let mut tail = stderr_sink.lock().expect("stderr tail poisoned");
                tail.push_str(&String::from_utf8_lossy(&buffer[..read]));
                if tail.len() > tail_cap {
                    let cut = tail.floor_char_boundary(tail.len() - tail_cap);
                    tail.drain(..cut);
                }
            }
        });

        let tool_names: Vec<String> = spec
            .bindings
            .iter()
            .flat_map(|namespace| namespace.functions.keys().cloned())
            .collect();
        let functions: Vec<(String, PtcBindingFunction)> = spec
            .bindings
            .iter()
            .flat_map(|namespace| namespace.functions.iter().cloned())
            .collect();
        let run_line = dsh_prelude::node_line(
            json!({"t":"run","code":spec.program,"tools":tool_names,"cwd":spec.cwd}).to_string(),
        );
        if stdin.write_all(format!("{run_line}\n").as_bytes()).await.is_err() {
            return Ok(self.fail(
                PtcRunFailureKind::WorkerExit,
                "worker closed before the program started".into(),
                Vec::new(),
                Some(sandbox_report),
                false,
            ));
        }

        let signal = spec.signal.clone();
        let deadline = async {
            match spec.timeout_ms {
                Some(ms) => tokio::time::sleep(Duration::from_secs_f64(ms / 1000.0)).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(deadline);
        let aborted = async {
            match &signal {
                Some(signal) => signal.aborted().await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(aborted);

        let images = ProgramImages::default();
        let mut output: Vec<PtcOutput> = Vec::new();
        let mut captured = 0usize;
        let mut truncated = false;
        let mut done: Option<Value> = None;
        let mut failure: Option<PtcRunFailure> = None;
        // Written apart from the loop below: a program that is busy does not
        // read, and the timeout and Stop must still be seen meanwhile.
        let (answers, mut answered) = mpsc::unbounded_channel::<Option<String>>();
        tokio::spawn(async move {
            while let Some(answer) = answered.recv().await {
                let stop = answer.is_none();
                let line = dsh_prelude::node_line(answer.unwrap_or_else(|| "{\"t\":\"stop\"}\n".into()));
                if stdin.write_all(line.as_bytes()).await.is_err() || stop {
                    return;
                }
            }
        });
        let mut stop_kind: Option<(PtcRunFailureKind, String)> = None;
        let mut closed = false;
        while done.is_none() && failure.is_none() && stop_kind.is_none() && !closed {
            tokio::select! {
                biased;
                () = &mut aborted => {
                    let reason = signal.as_ref().and_then(PtcAbortSignal::reason).unwrap_or_default();
                    stop_kind = Some((PtcRunFailureKind::Abort, reason));
                }
                () = &mut deadline => {
                    stop_kind = Some((PtcRunFailureKind::Timeout, format!("program timed out after {} ms", spec.timeout_ms.unwrap_or_default())));
                }
                event = inbox.recv() => {
                    let Some(Event::Line(line)) = event else { closed = true; continue };
                    let Ok(message) = serde_json::from_str::<Value>(&line) else {
                        stop_kind = Some((PtcRunFailureKind::Protocol, "worker sent malformed output".into()));
                        continue;
                    };
                    match message.get("t").and_then(Value::as_str) {
                        Some("ready") => {}
                        Some("log") => {
                            let text = message.get("text").and_then(Value::as_str).unwrap_or_default();
                            let room = self.config.max_output_bytes.saturating_sub(captured);
                            if text.len() > room {
                                let cut = text.floor_char_boundary(room);
                                if cut > 0 {
                                    output.push(PtcOutput::Text { text: text[..cut].to_owned() });
                                }
                                captured = self.config.max_output_bytes;
                                truncated = true;
                            } else {
                                captured += text.len();
                                output.push(PtcOutput::Text { text: text.to_owned() });
                            }
                        }
                        Some("image") => {
                            let id = message.get("id").and_then(Value::as_u64).and_then(|id| usize::try_from(id).ok());
                            let attachment = id.and_then(|id| images.lock().expect("program images poisoned").get(id).cloned());
                            let Some(attachment) = attachment else {
                                stop_kind = Some((PtcRunFailureKind::Protocol, "invalid program image".into()));
                                continue;
                            };
                            // The output holds a reference, not the picture's bytes.
                            let size = json!(attachment).to_string().len();
                            if size > self.config.max_output_bytes.saturating_sub(captured) {
                                captured = self.config.max_output_bytes;
                                truncated = true;
                            } else {
                                captured += size;
                                output.push(PtcOutput::Image { attachment });
                            }
                        }
                        Some("call") => {
                            let id = message.get("id").cloned().unwrap_or(Value::Null);
                            let name = message.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                            let args = message.get("args").cloned().unwrap_or(Value::Null);
                            let Some((_, function)) = functions.iter().find(|(key, _)| *key == name) else {
                                let _ = answers.send(Some(format!("{}\n", json!({"t":"result","id":id,"ok":false,"message":format!("unknown tool {name}")}))));
                                continue;
                            };
                            let function = function.clone();
                            let answers = answers.clone();
                            let images = images.clone();
                            tokio::spawn(async move {
                                let reply = match function.call(args).await {
                                    Ok(outcome) => {
                                        let text = outcome.inspection_text().map(str::to_owned);
                                        let mut placed = Vec::new();
                                        let value = wire_value(&outcome.program_value(), &mut Vec::new(), &images, &mut placed);
                                        json!({"t":"result","id":id,"ok":true,"value":value,"text":text,"images":placed})
                                    }
                                    Err(message) => json!({"t":"result","id":id,"ok":false,"message":message}),
                                };
                                let _ = answers.send(Some(format!("{reply}\n")));
                            });
                        }
                        Some("done") => done = Some(message.get("value").cloned().unwrap_or(Value::Null)),
                        Some("error") => {
                            let text = message.get("message").and_then(Value::as_str).unwrap_or_default().to_owned();
                            failure = Some(PtcRunFailure { kind: PtcRunFailureKind::Exception, message: text });
                        }
                        _ => stop_kind = Some((PtcRunFailureKind::Protocol, "worker sent an unknown message".into())),
                    }
                }
            }
        }
        let _ = answers.send(None);
        let status = tokio::time::timeout(Duration::from_millis(self.config.grace_ms), child.wait()).await;
        let exit_code = match status {
            Ok(Ok(status)) => status.code(),
            _ => {
                let _ = child.kill().await;
                None
            }
        };
        let stderr_text = stderr_tail.lock().expect("stderr tail poisoned").clone();

        if let Some((kind, message)) = stop_kind {
            return Ok(self.fail(kind, message, output, Some(sandbox_report), truncated));
        }
        if let Some(value) = done {
            return Ok(PtcRunResult {
                sandbox: Some(sandbox_report),
                value: Some(value),
                output,
                output_truncated: truncated.then_some(true),
                error: None,
            });
        }
        let (kind, message) = match failure {
            Some(failure) => (failure.kind, failure.message),
            None => {
                let detail = if stderr_text.trim().is_empty() {
                    String::new()
                } else {
                    format!(": {}", stderr_text.trim())
                };
                (
                    PtcRunFailureKind::WorkerExit,
                    format!("worker exited with {}{detail}", exit_code.map_or("a signal".to_owned(), |code| format!("code {code}"))),
                )
            }
        };
        let lowered = format!("{message}\n{stderr_text}").to_lowercase();
        if denial_signatures.iter().any(|signature| lowered.contains(&signature.to_lowercase())) {
            sandbox_report.denied = true;
        }
        Ok(self.fail(kind, message, output, Some(sandbox_report), truncated))
    }
}

/// Resolve the policy a run uses when its caller supplies none.
pub fn standing_policy(mode: SandboxMode, workspace_root: &str) -> SandboxExecutionPolicy {
    SandboxExecutionPolicy {
        mode,
        workspace_root: workspace_root.to_owned(),
        additional_writable_roots: None,
        session_id: None,
    }
}

/// The process group of one program. Dropping it, also when the run itself is
/// dropped, ends every process the program left behind.
struct ProgramGroup(Option<u32>);

impl Drop for ProgramGroup {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(group) = self
            .0
            .and_then(|id| rustix::process::Pid::from_raw(id as i32))
        {
            // Nothing is left of most groups by now.
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
    }
}

#[cfg(test)]
mod tests;
