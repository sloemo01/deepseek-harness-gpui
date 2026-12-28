use super::types::{
    AbortController, AbortSignal, ContentBlock, SubagentResult, SubagentStopReason,
    SubprocessOutcome, limit_subagent_diagnostic, normalize_subagent_diagnostic,
};
use super::wire::{
    AsyncInput, AsyncOutput, CodexAppServerWire, CodexPermissionMode, CodexSession, WireCategory,
    WireError, WireStage,
};
use async_trait::async_trait;
use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Mutex as AsyncMutex, oneshot, watch};
use uuid::Uuid;

/// Default POSIX grace between subprocess termination tiers.
pub const DEFAULT_DISPOSE_GRACE_MS: u64 = 3_000;
pub const MAX_TIMER_DELAY_MS: u64 = 2_147_483_647;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodexFailureStage {
    Initialize,
    ThreadStart,
    TurnStart,
    Turn,
    Process,
    Teardown,
}

impl CodexFailureStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Initialize => "initialize",
            Self::ThreadStart => "thread-start",
            Self::TurnStart => "turn-start",
            Self::Turn => "turn",
            Self::Process => "process",
            Self::Teardown => "teardown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodexFailureCategory {
    Limit,
    AccessPolicy,
    Service,
    Transport,
    ProductError,
    InvalidResult,
    Process,
    Unknown,
}

impl CodexFailureCategory {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Limit => "limit",
            Self::AccessPolicy => "access-policy",
            Self::Service => "service",
            Self::Transport => "transport",
            Self::ProductError => "product-error",
            Self::InvalidResult => "invalid-result",
            Self::Process => "process",
            Self::Unknown => "unknown",
        }
    }
}

impl From<WireCategory> for CodexFailureCategory {
    fn from(value: WireCategory) -> Self {
        match value {
            WireCategory::Limit => Self::Limit,
            WireCategory::AccessPolicy => Self::AccessPolicy,
            WireCategory::Service => Self::Service,
            WireCategory::Transport => Self::Transport,
            WireCategory::ProductError => Self::ProductError,
            WireCategory::InvalidResult => Self::InvalidResult,
            WireCategory::Unknown => Self::Unknown,
        }
    }
}

impl From<WireStage> for CodexFailureStage {
    fn from(value: WireStage) -> Self {
        match value {
            WireStage::TurnStart => Self::TurnStart,
            WireStage::Turn => Self::Turn,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexFailureFacts {
    pub stage: CodexFailureStage,
    pub category: CodexFailureCategory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<SubprocessOutcome>,
}

/// Exact stable diagnostic envelope; causes are deliberately not included.
pub fn failure_diagnostic(facts: &CodexFailureFacts) -> String {
    let mut fields = vec![
        "product: Codex".to_string(),
        format!("stage: {}", facts.stage.as_str()),
        format!("category: {}", facts.category.as_str()),
    ];
    if let Some(status) = facts.http_status {
        fields.push(format!("HTTP status: {status}"));
    }
    if let Some(outcome) = &facts.outcome {
        if let Some(code) = outcome.exit_code {
            fields.push(format!("exit code: {code}"));
        }
        if let Some(signal) = &outcome.signal {
            fields.push(format!("signal: {signal}"));
        }
    }
    format!("Product subagent failure ({})", fields.join("; "))
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodexRunFailure {
    pub facts: CodexFailureFacts,
    pub message: String,
    pub cause: Option<String>,
}

impl CodexRunFailure {
    pub fn new(facts: CodexFailureFacts) -> Self {
        let message = format!("subagent-codex: {}", failure_diagnostic(&facts));
        Self {
            facts,
            message,
            cause: None,
        }
    }

    pub fn with_cause(facts: CodexFailureFacts, cause: impl Into<String>) -> Self {
        let mut failure = Self::new(facts);
        failure.cause = Some(cause.into());
        failure
    }
}

impl std::fmt::Display for CodexRunFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for CodexRunFailure {}

#[derive(Debug, Clone, PartialEq)]
pub enum CodexStartError {
    Message(String),
    Run(CodexRunFailure),
    Aggregate {
        failure: CodexRunFailure,
        cleanup: CodexRunFailure,
        message: String,
    },
}

impl std::fmt::Display for CodexStartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Message(message) => f.write_str(message),
            Self::Run(failure) => f.write_str(&failure.message),
            Self::Aggregate { message, .. } => f.write_str(message),
        }
    }
}
impl std::error::Error for CodexStartError {}

/// Hide an unpublished Host failure behind fixed safe startup facts.
pub fn codex_startup_failure(cause: impl Into<String>) -> CodexRunFailure {
    CodexRunFailure::with_cause(
        CodexFailureFacts {
            stage: CodexFailureStage::Initialize,
            category: CodexFailureCategory::Unknown,
            http_status: None,
            outcome: None,
        },
        cause,
    )
}

fn parse_codex_package_bin(package_json: &Path) -> Result<PathBuf, String> {
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(package_json)
            .map_err(|error| format!("failed to read {}: {error}", package_json.display()))?,
    )
    .map_err(|error| format!("failed to parse {}: {error}", package_json.display()))?;
    let bin = manifest
        .pointer("/bin/codex")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("{} has no bin.codex entry", package_json.display()))?;
    Ok(package_json
        .parent()
        .ok_or_else(|| format!("{} has no parent", package_json.display()))?
        .join(bin))
}

/// Resolve the package-local JavaScript wrapper selected by the installed
/// `@openai/codex` manifest. Rust cannot use Node's `createRequire` resolution
/// directly, so the migration seam searches installation roots; application
/// packaging is expected to place `node_modules/@openai/codex` beside the app
/// or below the process working directory.
pub fn resolve_codex_package_bin() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(explicit) = std::env::var("DSH_CODEX_PACKAGE_JSON") {
        candidates.push(PathBuf::from(explicit));
    }
    for root in [std::env::current_exe().ok(), std::env::current_dir().ok()]
        .into_iter()
        .flatten()
    {
        for ancestor in root.ancestors() {
            candidates.push(ancestor.join("node_modules/@openai/codex/package.json"));
            candidates.push(
                ancestor.join(
                    "packages/subagent/subagent-codex/node_modules/@openai/codex/package.json",
                ),
            );
        }
    }
    let mut errors = Vec::new();
    for candidate in candidates {
        if candidate.is_file() {
            return parse_codex_package_bin(&candidate);
        }
        errors.push(candidate.display().to_string());
    }
    Err(format!(
        "subagent-codex: unable to resolve @openai/codex/package.json (searched {})",
        errors.join(", ")
    ))
}

/// Fixed package-local app-server command, independent of the host `PATH`.
/// `DSH_NODE_EXECUTABLE` is the native packaging seam for the value that was
/// `process.execPath` in the TypeScript host; otherwise PATH lookup is used.
pub fn codex_app_server_argv() -> Result<Vec<String>, String> {
    let node = std::env::var("DSH_NODE_EXECUTABLE").unwrap_or_else(|_| "node".into());
    let wrapper = resolve_codex_package_bin()?;
    Ok(vec![
        node,
        wrapper.to_string_lossy().into_owned(),
        "app-server".into(),
        "--stdio".into(),
    ])
}

/// Validate and preserve the one-shot task before crossing the process boundary.
pub fn text_task(prompt: &[ContentBlock]) -> Result<Vec<String>, String> {
    if prompt.is_empty() {
        return Err("subagent-codex: the one-shot task must contain only text blocks".into());
    }
    let mut texts = Vec::new();
    for block in prompt {
        if block.type_name != "text" {
            return Err("subagent-codex: the one-shot task must contain only text blocks".into());
        }
        texts.push(block.text.clone());
    }
    if texts.iter().all(|text| text.trim().is_empty()) {
        return Err("subagent-codex: the one-shot task must not be empty".into());
    }
    Ok(texts)
}

/// Narrow facade over the cross-lane subprocess service. Implementations must
/// own termination of the whole managed process range, exactly as the
/// TypeScript `ctx.subprocess` seam does.
#[async_trait]
pub trait CodexProcessControl: Send + Sync {
    /// Request termination of the entire managed process range, idempotently.
    fn terminate(&self);
    /// Wait for process-range quiescence. `Some(duration)` is a bounded wait
    /// and returns false on timeout; `None` waits without a caller deadline.
    async fn wait_for_exit(&self, timeout: Option<Duration>) -> Result<bool, String>;
    /// Terminal process outcome, or the subprocess-owner failure. Repeated
    /// calls observe the same terminal value.
    async fn done(&self) -> Result<SubprocessOutcome, String>;
}

/// Interactive child object supplied by the subprocess seam.
pub struct CodexChild {
    pub stdin: AsyncOutput,
    pub stdout: AsyncInput,
    pub stderr: AsyncInput,
    pub control: Arc<dyn CodexProcessControl>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexStdioSpec {
    pub stdin: String,
    pub stdout: String,
    pub stderr: String,
}

impl Default for CodexStdioSpec {
    fn default() -> Self {
        Self {
            stdin: "pipe".into(),
            stdout: "pipe".into(),
            stderr: "pipe".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodexSpawnSpec {
    pub argv: Vec<String>,
    pub cwd: String,
    pub stdio: CodexStdioSpec,
    pub grace_ms: f64,
    pub env: BTreeMap<String, String>,
}

pub type CodexSpawnCallback =
    Arc<dyn Fn(CodexSpawnSpec) -> Result<CodexChild, String> + Send + Sync>;
pub type CodexErrorSink = Arc<dyn Fn(CodexRunFailure, SubagentStopReason) + Send + Sync>;

/// Fully resolved inputs for one Codex app-server run.
pub struct CodexRunSpec {
    pub argv: Vec<String>,
    pub cwd: String,
    pub model: Option<String>,
    pub permission_mode: CodexPermissionMode,
    /// Sign-in and thread policy the host owns; without it the child uses its own.
    pub session: Option<CodexSession>,
    pub env: BTreeMap<String, String>,
    pub dispose_grace_ms: f64,
    pub spawn: CodexSpawnCallback,
    pub on_error: Option<CodexErrorSink>,
}

/// Narrow migration facade for the shared start request. The parent Agent is
/// intentionally absent here because its Rust cross-lane API does not exist;
/// callers must already have resolved cwd and cancellation.
pub struct SubagentStartRequest {
    pub prompt: Vec<ContentBlock>,
    pub signal: AbortSignal,
}

#[derive(Clone)]
struct ProcessTerminal {
    facts: CodexFailureFacts,
    cause: Option<String>,
}

impl ProcessTerminal {
    fn failure(&self) -> CodexRunFailure {
        match &self.cause {
            Some(cause) => CodexRunFailure::with_cause(self.facts.clone(), cause.clone()),
            None => CodexRunFailure::new(self.facts.clone()),
        }
    }
}

#[derive(Clone)]
struct ProcessWatcher {
    sender: watch::Sender<Option<ProcessTerminal>>,
}

impl ProcessWatcher {
    fn start(control: Arc<dyn CodexProcessControl>) -> Self {
        let (sender, _) = watch::channel(None);
        let task_sender = sender.clone();
        tokio::spawn(async move {
            let terminal = match control.done().await {
                Ok(outcome) => ProcessTerminal {
                    facts: CodexFailureFacts {
                        stage: CodexFailureStage::Process,
                        category: CodexFailureCategory::Process,
                        http_status: None,
                        outcome: Some(outcome),
                    },
                    cause: None,
                },
                Err(error) => ProcessTerminal {
                    facts: CodexFailureFacts {
                        stage: CodexFailureStage::Process,
                        category: CodexFailureCategory::Unknown,
                        http_status: None,
                        outcome: None,
                    },
                    cause: Some(error),
                },
            };
            let _ = task_sender.send(Some(terminal));
        });
        Self { sender }
    }

    fn current(&self) -> Option<ProcessTerminal> {
        self.sender.borrow().clone()
    }

    async fn wait(&self) -> ProcessTerminal {
        if let Some(terminal) = self.current() {
            return terminal;
        }
        let mut receiver = self.sender.subscribe();
        let _ = receiver.wait_for(Option::is_some).await;
        receiver
            .borrow()
            .clone()
            .expect("terminal after notification")
    }
}

/// Close the private wire, terminate the managed range, and wait for the
/// subprocess owner to prove it is quiescent.
pub async fn dispose_codex_child(
    wire: &Arc<CodexAppServerWire>,
    control: &Arc<dyn CodexProcessControl>,
) -> Result<(), CodexRunFailure> {
    wire.close();

    let capture_control = control.clone();
    let mut capture = tokio::spawn(async move { capture_control.done().await.ok() });
    // A concurrently closed stdin does not change range ownership below.
    let _ = wire.end_input().await;
    control.terminate();
    if let Err(error) = control.wait_for_exit(None).await {
        tokio::task::yield_now().await;
        let outcome = (&mut capture).now_or_never().and_then(Result::ok).flatten();
        capture.abort();
        return Err(CodexRunFailure::with_cause(
            CodexFailureFacts {
                stage: CodexFailureStage::Teardown,
                category: CodexFailureCategory::Unknown,
                http_status: None,
                outcome,
            },
            error,
        ));
    }
    capture.abort();
    let _ = control.done().await;
    Ok(())
}

const STDERR_TAIL: usize = 4_000;

/// The last "Error:" line Codex printed while starting, so a failed start says why.
pub fn start_failure_reason(stderr: &str) -> Option<String> {
    let is_error = |line: &&str| {
        let word = line.get(..5).is_some_and(|word| word.eq_ignore_ascii_case("error"));
        word && !line[5..].starts_with(|next: char| next.is_alphanumeric() || next == '_')
    };
    let lines = || stderr.lines().map(str::trim).filter(|line| !line.is_empty());
    let line = lines().rfind(is_error).or_else(|| lines().next_back())?;
    let reason = match line.get(..6) {
        Some(label) if label.eq_ignore_ascii_case("error:") => line[6..].trim_start(),
        _ => line,
    };
    Some(reason.chars().take(300).collect())
}

/// Pass the child's stderr on to the Host's, or keep only its end in `tail`.
fn forward_stderr(
    mut stderr: AsyncInput,
    mut stop: watch::Receiver<bool>,
    tail: Option<Arc<Mutex<Vec<u8>>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut chunk = [0u8; 8192];
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                read = stderr.read(&mut chunk) => {
                    match read {
                        Ok(0) | Err(_) => break,
                        Ok(count) => {
                            if let Some(tail) = &tail {
                                let mut tail = tail.lock().expect("stderr tail poisoned");
                                tail.extend_from_slice(&chunk[..count]);
                                let excess = tail.len().saturating_sub(STDERR_TAIL);
                                tail.drain(..excess);
                                continue;
                            }
                            // Stderr is an observation sink, never a failure authority.
                            let _ = tokio::io::stderr().write_all(&chunk[..count]).await;
                        }
                    }
                }
            }
        }
    })
}

enum StartupRace<T> {
    Operation(Result<T, WireError>),
    Process(CodexRunFailure),
}

async fn race_startup<F, T>(operation: F, watcher: &ProcessWatcher) -> StartupRace<T>
where
    F: std::future::Future<Output = Result<T, WireError>>,
{
    tokio::pin!(operation);
    let process = watcher.wait();
    tokio::pin!(process);
    tokio::select! {
        result = &mut operation => StartupRace::Operation(result),
        terminal = &mut process => StartupRace::Process(terminal.failure()),
    }
}

enum StartupCause {
    Run(CodexRunFailure),
    Other(String),
}

impl StartupCause {
    fn outcome(&self) -> Option<SubprocessOutcome> {
        match self {
            Self::Run(failure) => failure.facts.outcome.clone(),
            Self::Other(_) => None,
        }
    }
    fn message(&self) -> String {
        match self {
            Self::Run(failure) => failure.message.clone(),
            Self::Other(message) => message.clone(),
        }
    }
}

fn startup_cause<T>(race: StartupRace<T>) -> Option<StartupCause> {
    match race {
        StartupRace::Operation(Ok(_)) => None,
        StartupRace::Operation(Err(error)) => Some(StartupCause::Other(error.message)),
        StartupRace::Process(failure) => Some(StartupCause::Run(failure)),
    }
}

fn record_failure_diagnostic(
    wire: &CodexAppServerWire,
    facts: &CodexFailureFacts,
    slot: &Arc<Mutex<Option<String>>>,
) -> String {
    let failure = failure_diagnostic(facts);
    let diagnostic = match wire.collect_diagnostic() {
        Some(permission) => format!("{failure}\n{permission}"),
        None => failure,
    };
    *slot.lock().expect("diagnostic poisoned") = Some(diagnostic.clone());
    diagnostic
}

fn with_process_outcome(
    mut facts: CodexFailureFacts,
    watcher: &ProcessWatcher,
) -> CodexFailureFacts {
    if let Some(outcome) = watcher
        .current()
        .and_then(|terminal| terminal.facts.outcome)
    {
        facts.outcome = Some(outcome);
    }
    facts
}

struct AttemptContext {
    wire: Arc<CodexAppServerWire>,
    watcher: ProcessWatcher,
    texts: Vec<String>,
    local_signal: AbortSignal,
    control: Arc<dyn CodexProcessControl>,
    dispose_grace_ms: f64,
    diagnostic_slot: Arc<Mutex<Option<String>>>,
}

enum AttemptError {
    Run(CodexRunFailure),
    Wire(WireError),
}

async fn codex_attempt(ctx: AttemptContext) -> Result<SubagentResult, CodexRunFailure> {
    let run_turn = ctx.wire.run_turn(&ctx.texts, &ctx.local_signal);
    tokio::pin!(run_turn);
    let process = ctx.watcher.wait();
    tokio::pin!(process);
    let attempted = tokio::select! {
        result = &mut run_turn => result.map_err(AttemptError::Wire),
        terminal = &mut process => {
            // Frames already queued by the exiting app-server remain authoritative.
            // The TypeScript process-failure chain waits one I/O turn before it
            // rejects, so a terminal frame queued behind process exit still wins.
            tokio::task::yield_now().await;
            match (&mut run_turn).now_or_never() {
                Some(result) => result.map_err(AttemptError::Wire),
                None => Err(AttemptError::Run(terminal.failure())),
            }
        },
    };

    let terminal = match attempted {
        Ok(terminal) => terminal,
        Err(error) => {
            // Give stderr data already queued one turn to reach the Host before settlement.
            tokio::task::yield_now().await;
            let ended_before_terminal = ctx.wire.ended_before_terminal();
            if ended_before_terminal
                && ctx.watcher.current().is_none()
                && !ctx.local_signal.aborted()
            {
                let timeout = Duration::from_millis(ctx.dispose_grace_ms.ceil() as u64);
                if matches!(ctx.control.wait_for_exit(Some(timeout)).await, Ok(true)) {
                    let _ = ctx.control.done().await;
                }
            }
            let (facts, failure) = match error {
                AttemptError::Run(failure) => {
                    let facts = failure.facts.clone();
                    (facts, failure)
                }
                AttemptError::Wire(error) => {
                    let facts = if ended_before_terminal {
                        ctx.watcher.current().map(|terminal| terminal.facts.clone())
                    } else {
                        None
                    }
                    .unwrap_or_else(|| {
                        let wire_facts = ctx.wire.collect_failure().unwrap_or(
                            super::wire::CodexWireFailureFacts {
                                stage: WireStage::Turn,
                                category: WireCategory::Unknown,
                                http_status: None,
                            },
                        );
                        with_process_outcome(
                            CodexFailureFacts {
                                stage: wire_facts.stage.into(),
                                category: wire_facts.category.into(),
                                http_status: wire_facts.http_status,
                                outcome: None,
                            },
                            &ctx.watcher,
                        )
                    });
                    (
                        facts.clone(),
                        CodexRunFailure::with_cause(facts, error.message),
                    )
                }
            };
            record_failure_diagnostic(&ctx.wire, &facts, &ctx.diagnostic_slot);
            return Err(failure);
        }
    };

    if terminal.stop_reason == SubagentStopReason::Completed {
        return Ok(terminal);
    }
    // Let stderr already queued with the terminal frame reach the Host before
    // the non-completed result settles.
    tokio::task::yield_now().await;
    let wire_facts = ctx
        .wire
        .collect_failure()
        .unwrap_or(super::wire::CodexWireFailureFacts {
            stage: WireStage::Turn,
            category: WireCategory::Unknown,
            http_status: None,
        });
    let facts = with_process_outcome(
        CodexFailureFacts {
            stage: wire_facts.stage.into(),
            category: wire_facts.category.into(),
            http_status: wire_facts.http_status,
            outcome: None,
        },
        &ctx.watcher,
    );
    let diagnostic = record_failure_diagnostic(&ctx.wire, &facts, &ctx.diagnostic_slot);
    Ok(SubagentResult {
        diagnostic: Some(diagnostic),
        ..terminal
    })
}

pub type SharedSubagentResult = Shared<BoxFuture<'static, SubagentResult>>;
type SharedTeardownResult = Result<(), CodexRunFailure>;
type AbortListenerHolder = Arc<AsyncMutex<Option<tokio::task::JoinHandle<()>>>>;

struct DisposalState {
    started: AtomicBool,
    done: watch::Sender<Option<SharedTeardownResult>>,
}

/// Backend execution handle owned by the activation registry.
pub struct SubagentRun {
    pub id: String,
    pub result: SharedSubagentResult,
    abort_listener: AbortListenerHolder,
    local_cancel: AbortController,
    wire: Arc<CodexAppServerWire>,
    teardown: Arc<dyn Fn() -> BoxFuture<'static, SharedTeardownResult> + Send + Sync>,
    disposal: Arc<DisposalState>,
}

impl SubagentRun {
    fn request_cancel(&self) {
        if self.local_cancel.signal().aborted() {
            return;
        }
        self.local_cancel
            .abort_error("subagent-codex: run cancelled locally");
        self.wire.interrupt();
    }

    /// Cancel remaining work, reach child quiescence, and release resources.
    /// Concurrent and repeated calls share the first teardown.
    pub async fn dispose(&self) -> SharedTeardownResult {
        if self
            .disposal
            .started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            if let Some(listener) = self.abort_listener.lock().await.take() {
                listener.abort();
            }
            self.request_cancel();
            let result = (self.teardown.as_ref())().await;
            let _ = self.disposal.done.send(Some(result.clone()));
            result
        } else {
            let mut receiver = self.disposal.done.subscribe();
            let _ = receiver.wait_for(Option::is_some).await;
            receiver
                .borrow()
                .clone()
                .expect("disposal result after notification")
        }
    }
}

/// Start the real `codex app-server --stdio` child and publish its one-shot run.
pub async fn start_codex_run(
    request: SubagentStartRequest,
    spec: CodexRunSpec,
) -> Result<SubagentRun, CodexStartError> {
    let texts = text_task(&request.prompt).map_err(CodexStartError::Message)?;
    if request.signal.aborted() {
        return Err(CodexStartError::Message(
            "subagent-codex: request was aborted before app-server startup".into(),
        ));
    }

    let owned = spec.session.is_some();
    let child = match (spec.spawn)(CodexSpawnSpec {
        argv: spec.argv.clone(),
        cwd: spec.cwd.clone(),
        stdio: CodexStdioSpec::default(),
        grace_ms: spec.dispose_grace_ms,
        env: spec.env.clone(),
    }) {
        Ok(child) => child,
        Err(error) => {
            return Err(CodexStartError::Run(CodexRunFailure::with_cause(
                CodexFailureFacts {
                    stage: CodexFailureStage::Initialize,
                    category: CodexFailureCategory::Unknown,
                    http_status: None,
                    outcome: None,
                },
                error,
            )));
        }
    };

    let wire = Arc::new(CodexAppServerWire::new(
        child.stdout,
        child.stdin,
        spec.permission_mode,
        spec.model.clone(),
        spec.session.clone(),
    ));
    let control = child.control;
    let (stderr_stop_sender, stderr_stop_receiver) = watch::channel(false);
    let stderr_tail = Arc::new(Mutex::new(Vec::new()));
    let _stderr_forwarder = forward_stderr(
        child.stderr,
        stderr_stop_receiver,
        owned.then(|| stderr_tail.clone()),
    );
    let stderr_stop_sender = Arc::new(stderr_stop_sender);

    let dispose_process = {
        let wire = wire.clone();
        let control = control.clone();
        let stderr_stop = stderr_stop_sender.clone();
        Arc::new(move || -> BoxFuture<'static, SharedTeardownResult> {
            let wire = wire.clone();
            let control = control.clone();
            let stderr_stop = stderr_stop.clone();
            Box::pin(async move {
                let result = dispose_codex_child(&wire, &control).await;
                // Let stderr already queued by process close reach the Host before
                // forwarding is detached.
                tokio::task::yield_now().await;
                let _ = stderr_stop.send(true);
                result
            })
        })
    };

    let watcher = ProcessWatcher::start(control.clone());
    let local_cancel = AbortController::new();
    let local_signal = local_cancel.signal();
    let abort_listener: AbortListenerHolder = Arc::new(AsyncMutex::new(None));
    let listener = {
        let external = request.signal.clone();
        let local_cancel = local_cancel.clone();
        let wire = wire.clone();
        tokio::spawn(async move {
            external.cancelled().await;
            if local_cancel.signal().aborted() {
                return;
            }
            local_cancel.abort_error("subagent-codex: run cancelled locally");
            wire.interrupt();
        })
    };
    *abort_listener.lock().await = Some(listener);

    let mut startup_stage = CodexFailureStage::Initialize;
    wire.start();
    let initialized = race_startup(wire.initialize(&request.signal), &watcher).await;
    let startup_failure = match startup_cause(initialized) {
        Some(cause) => Some(cause),
        None => {
            startup_stage = CodexFailureStage::ThreadStart;
            let started =
                race_startup(wire.start_thread(&spec.cwd, &request.signal), &watcher).await;
            startup_cause(started)
        }
    };

    if let Some(cause) = startup_failure {
        if let Some(listener) = abort_listener.lock().await.take() {
            listener.abort();
        }
        let cancelled_before_cleanup = local_signal.aborted();
        if matches!(cause, StartupCause::Other(_)) && !cancelled_before_cleanup {
            // Node reports stdout EOF before the child close that owns its outcome.
            tokio::task::yield_now().await;
        }
        let mut message = cause.message();
        if owned && startup_stage == CodexFailureStage::Initialize && !cancelled_before_cleanup {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let printed = stderr_tail.lock().expect("stderr tail poisoned").clone();
            if let Some(reason) = start_failure_reason(&String::from_utf8_lossy(&printed)) {
                message = format!("Codex subtask could not start: {reason}");
            }
        }
        let failure = CodexRunFailure::with_cause(
            CodexFailureFacts {
                stage: startup_stage,
                category: CodexFailureCategory::Unknown,
                http_status: None,
                outcome: cause.outcome().or_else(|| {
                    watcher
                        .current()
                        .and_then(|terminal| terminal.facts.outcome)
                }),
            },
            message,
        );
        if let Err(cleanup) = (dispose_process.as_ref())().await {
            return Err(CodexStartError::Aggregate {
                message: format!("{}; {}", failure.message, cleanup.message),
                failure,
                cleanup,
            });
        }
        if cancelled_before_cleanup || request.signal.aborted() {
            return Err(CodexStartError::Message(
                "subagent-codex: request was aborted before run publication".into(),
            ));
        }
        return Err(CodexStartError::Run(failure));
    }

    let diagnostic_slot = Arc::new(Mutex::new(None));
    let attempt_context = AttemptContext {
        wire: wire.clone(),
        watcher: watcher.clone(),
        texts,
        local_signal: local_signal.clone(),
        control: control.clone(),
        dispose_grace_ms: spec.dispose_grace_ms,
        diagnostic_slot: diagnostic_slot.clone(),
    };
    let (result_sender, result_receiver) = oneshot::channel();
    {
        let wire = wire.clone();
        let diagnostic_slot = diagnostic_slot.clone();
        let local_signal = local_signal.clone();
        let on_error = spec.on_error.clone();
        let abort_listener = abort_listener.clone();
        tokio::spawn(async move {
            let attempt = codex_attempt(attempt_context).await;
            let settled = match attempt {
                Ok(result) => {
                    if local_signal.aborted() {
                        SubagentResult::new(wire.collect_output(), SubagentStopReason::Aborted)
                    } else {
                        normalize_subagent_diagnostic(result)
                    }
                }
                Err(error) => {
                    if local_signal.aborted() {
                        SubagentResult::new(wire.collect_output(), SubagentStopReason::Aborted)
                    } else {
                        if let Some(sink) = on_error {
                            // Diagnostic sink failures cannot reject the run result.
                            let _ = catch_unwind(AssertUnwindSafe(|| {
                                sink(error.clone(), SubagentStopReason::Error)
                            }));
                        }
                        let diagnostic = diagnostic_slot
                            .lock()
                            .expect("diagnostic poisoned")
                            .as_deref()
                            .map(limit_subagent_diagnostic);
                        SubagentResult {
                            output: wire.collect_output(),
                            structured: None,
                            diagnostic,
                            stop_reason: SubagentStopReason::Error,
                        }
                    }
                }
            };
            if let Some(listener) = abort_listener.lock().await.take() {
                listener.abort();
            }
            let _ = result_sender.send(settled);
        });
    }
    let result = async move {
        result_receiver
            .await
            .expect("published Codex result task must not panic")
    }
    .boxed()
    .shared();

    Ok(SubagentRun {
        id: Uuid::new_v4().to_string(),
        result,
        abort_listener,
        local_cancel,
        wire,
        teardown: dispose_process,
        disposal: Arc::new(DisposalState {
            started: AtomicBool::new(false),
            done: watch::channel(None).0,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio::io::DuplexStream;

    #[test]
    fn text_task_preserves_blocks_and_rejects_exactly() {
        assert_eq!(
            text_task(&[ContentBlock::text("one"), ContentBlock::text("two")]).unwrap(),
            vec!["one".to_string(), "two".to_string()]
        );
        assert_eq!(
            text_task(&[]).unwrap_err(),
            "subagent-codex: the one-shot task must contain only text blocks"
        );
        assert_eq!(
            text_task(&[ContentBlock::other("reasoning")]).unwrap_err(),
            "subagent-codex: the one-shot task must contain only text blocks"
        );
        assert_eq!(
            text_task(&[ContentBlock::text(" \n ")]).unwrap_err(),
            "subagent-codex: the one-shot task must not be empty"
        );
    }

    #[test]
    fn diagnostic_field_order_and_labels_are_exact() {
        let facts = CodexFailureFacts {
            stage: CodexFailureStage::Turn,
            category: CodexFailureCategory::Transport,
            http_status: Some(503),
            outcome: Some(SubprocessOutcome {
                exit_code: Some(17),
                signal: Some("SIGTERM".into()),
            }),
        };
        assert_eq!(
            failure_diagnostic(&facts),
            "Product subagent failure (product: Codex; stage: turn; category: transport; HTTP status: 503; exit code: 17; signal: SIGTERM)"
        );
        assert_eq!(
            CodexRunFailure::new(facts.clone()).message,
            format!("subagent-codex: {}", failure_diagnostic(&facts))
        );
    }

    #[test]
    fn startup_failure_hides_cause_from_stable_message() {
        let failure = codex_startup_failure("host detail");
        assert_eq!(failure.cause.as_deref(), Some("host detail"));
        assert_eq!(
            failure.message,
            "subagent-codex: Product subagent failure (product: Codex; stage: initialize; category: unknown)"
        );
    }

    struct FakeControl {
        terminate_count: std::sync::atomic::AtomicUsize,
        terminal: watch::Sender<Option<Result<SubprocessOutcome, String>>>,
    }

    impl FakeControl {
        fn new() -> Self {
            Self {
                terminate_count: std::sync::atomic::AtomicUsize::new(0),
                terminal: watch::channel(None).0,
            }
        }
    }

    #[async_trait]
    impl CodexProcessControl for FakeControl {
        fn terminate(&self) {
            self.terminate_count.fetch_add(1, Ordering::SeqCst);
            if self.terminal.borrow().is_none() {
                let _ = self.terminal.send(Some(Ok(SubprocessOutcome {
                    exit_code: Some(0),
                    signal: None,
                })));
            }
        }

        async fn wait_for_exit(&self, timeout: Option<Duration>) -> Result<bool, String> {
            if self.terminal.borrow().is_some() {
                return Ok(true);
            }
            let wait = async {
                let mut receiver = self.terminal.subscribe();
                let _ = receiver.wait_for(Option::is_some).await;
                true
            };
            match timeout {
                None => Ok(wait.await),
                Some(timeout) => {
                    tokio::pin!(wait);
                    tokio::select! {
                        finished = &mut wait => Ok(finished),
                        _ = tokio::time::sleep(timeout) => Ok(false),
                    }
                }
            }
        }

        async fn done(&self) -> Result<SubprocessOutcome, String> {
            if let Some(result) = self.terminal.borrow().clone() {
                return result;
            }
            let mut receiver = self.terminal.subscribe();
            let _ = receiver.wait_for(Option::is_some).await;
            receiver
                .borrow()
                .clone()
                .expect("terminal after notification")
        }
    }

    fn fake_child() -> (tokio::io::DuplexStream, CodexChild, Arc<FakeControl>) {
        let (app, peer) = tokio::io::duplex(8192);
        let (app_in, app_out) = tokio::io::split(app);
        let control = Arc::new(FakeControl::new());
        (
            peer,
            CodexChild {
                stdin: Box::new(app_out),
                stdout: Box::new(app_in),
                stderr: Box::new(tokio::io::empty()),
                control: control.clone(),
            },
            control,
        )
    }

    async fn read_frame(peer: &mut tokio::io::DuplexStream) -> serde_json::Value {
        let mut bytes = Vec::new();
        loop {
            let mut byte = [0u8];
            peer.read_exact(&mut byte).await.expect("frame byte");
            if byte[0] == b'\n' {
                break;
            }
            bytes.push(byte[0]);
        }
        serde_json::from_slice(&bytes).expect("frame json")
    }

    async fn write_frames(peer: &mut tokio::io::DuplexStream, frames: &[serde_json::Value]) {
        for frame in frames {
            peer.write_all(frame.to_string().as_bytes()).await.unwrap();
            peer.write_all(b"\n").await.unwrap();
        }
    }

    fn install_fake_codex_package() {
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            let root =
                std::env::temp_dir().join(format!("dsh-codex-package-{}", std::process::id()));
            std::fs::create_dir_all(root.join("bin")).expect("create fake package");
            std::fs::write(
                root.join("package.json"),
                r#"{"bin":{"codex":"bin/codex.js"}}"#,
            )
            .expect("write fake manifest");
            std::fs::write(root.join("bin/codex.js"), "// test wrapper\n")
                .expect("write fake wrapper");
            // SAFETY: installed once before the lifecycle test uses argv resolution; every
            // test in this process uses the same throwaway package path and no credential data.
            unsafe {
                std::env::set_var("DSH_CODEX_PACKAGE_JSON", root.join("package.json"));
            }
        });
    }

    #[test]
    fn a_failed_start_names_the_last_error_line() {
        let reason = |stderr: &str| start_failure_reason(stderr);
        assert_eq!(
            reason("WARNING: helper binaries\nError: failed to initialize sqlite state runtime under X\n").as_deref(),
            Some("failed to initialize sqlite state runtime under X")
        );
        assert_eq!(reason(""), None);
        assert_eq!(reason("plain last line\n").as_deref(), Some("plain last line"));
        assert_eq!(reason(&format!("Error: {}", "x".repeat(500))).unwrap().len(), 300);
    }

    struct Account {
        workspace: Option<&'static str>,
        asked: Mutex<Vec<(Option<String>, bool)>>,
    }
    #[async_trait]
    impl super::super::wire::CodexAccount for Account {
        async fn tokens(
            &self,
            workspace: Option<&str>,
            refused: bool,
        ) -> Option<super::super::wire::CodexTokens> {
            self.asked.lock().unwrap().push((workspace.map(str::to_owned), refused));
            let account_id = self.workspace?;
            (workspace.is_none_or(|id| id == account_id)).then(|| super::super::wire::CodexTokens {
                access_token: if refused { "new" } else { "old" }.into(),
                account_id: account_id.into(),
            })
        }
    }

    struct Started {
        peer: DuplexStream,
        control: Arc<FakeControl>,
        specs: Arc<Mutex<Vec<CodexSpawnSpec>>>,
        run: tokio::task::JoinHandle<Result<SubagentRun, CodexStartError>>,
        _parent: AbortController,
    }
    fn start_owned(account: Arc<Account>, stderr: &'static str) -> Started {
        let (peer, mut child, control) = fake_child();
        child.stderr = Box::new(std::io::Cursor::new(stderr));
        let (child, specs) = (Mutex::new(Some(child)), Arc::new(Mutex::new(Vec::new())));
        let seen = specs.clone();
        let spec = CodexRunSpec {
            argv: vec!["node".into(), "codex.js".into(), "app-server".into()],
            session: Some(CodexSession {
                account,
                thread: json!({
                    "model":"gpt-5.6-luna","modelProvider":"openai","approvalPolicy":"never",
                    "sandbox":"read-only","serviceTier":"priority",
                    "config":{"features":{"apps":false},"model_reasoning_effort":"high"},
                })
                .as_object()
                .unwrap()
                .clone(),
            }),
            cwd: "/workspace".into(),
            model: Some("gpt-5.6-luna".into()),
            permission_mode: super::super::wire::CodexPermissionMode::Never,
            env: BTreeMap::from([("CODEX_HOME".into(), "/home/native".into())]),
            dispose_grace_ms: 1.0,
            spawn: Arc::new(move |spec| {
                seen.lock().unwrap().push(spec);
                Ok(child.lock().unwrap().take().unwrap())
            }),
            on_error: None,
        };
        let parent = AbortController::new();
        let request = SubagentStartRequest {
            prompt: vec![ContentBlock::text("task")],
            signal: parent.signal(),
        };
        let run = tokio::spawn(start_codex_run(request, spec));
        Started { peer, control, specs, run, _parent: parent }
    }
    /// Answers `initialize` and returns the sign-in request.
    async fn sign_in(peer: &mut DuplexStream) -> Value {
        let initialize = read_frame(peer).await;
        assert_eq!(initialize["params"]["capabilities"]["experimentalApi"], true);
        write_frames(peer, &[json!({"id":initialize["id"],"result":{}})]).await;
        assert_eq!(read_frame(peer).await["method"], "initialized");
        read_frame(peer).await
    }

    #[tokio::test]
    async fn the_host_signs_the_child_in_and_renews_only_the_same_account() {
        let account = Arc::new(Account { workspace: Some("a"), asked: Mutex::default() });
        let mut started = start_owned(account.clone(), "");
        let peer = &mut started.peer;
        let login = sign_in(peer).await;
        assert_eq!(login["method"], "account/login/start");
        assert_eq!(
            login["params"],
            json!({"type":"chatgptAuthTokens","accessToken":"old","chatgptAccountId":"a"})
        );
        write_frames(peer, &[json!({"id":login["id"],"result":{}})]).await;
        let thread = read_frame(peer).await;
        assert_eq!(
            thread["params"],
            json!({
                "cwd":"/workspace","ephemeral":true,"model":"gpt-5.6-luna","modelProvider":"openai",
                "approvalPolicy":"never","sandbox":"read-only","serviceTier":"priority",
                "config":{"features":{"apps":false},"model_reasoning_effort":"high"},
            })
        );
        write_frames(peer, &[json!({"id":thread["id"],"result":{
            "model":"gpt-5.6-luna","reasoningEffort":"high","thread":{"id":"t","ephemeral":true},
        }})])
        .await;
        let run = started.run.await.unwrap().expect("published");
        let turn = read_frame(peer).await;
        for (workspace, answer) in [
            (json!("a"), json!({"result":{"accessToken":"new","chatgptAccountId":"a"}})),
            (json!("b"), json!({"error":{"code":-32603,"message":super::super::wire::CODEX_ACCOUNT_ERROR}})),
        ] {
            write_frames(peer, &[json!({
                "id":7,"method":"account/chatgptAuthTokens/refresh",
                "params":{"reason":"unauthorized","previousAccountId":workspace},
            })])
            .await;
            let mut reply = read_frame(peer).await;
            for field in ["id", "jsonrpc"] {
                reply.as_object_mut().unwrap().remove(field);
            }
            assert_eq!(reply, answer);
        }
        assert_eq!(
            *account.asked.lock().unwrap(),
            [(None, false), (Some("a".into()), true), (Some("b".into()), true)]
        );
        // A refused renewal is the server's to report; the run itself goes on.
        write_frames(peer, &[
            json!({"id":turn["id"],"result":{"turn":{"id":"turn-1"}}}),
            json!({"method":"item/completed","params":{"threadId":"t","turnId":"turn-1","item":{"type":"agentMessage","text":"done","phase":"final_answer"}}}),
            json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"turn-1","status":"completed","error":null}}}),
        ])
        .await;
        assert_eq!(run.result.clone().await.output, vec![ContentBlock::text("done")]);
        let specs = format!("{:?}", started.specs.lock().unwrap());
        assert!(!specs.contains("old") && !specs.contains("new"), "{specs}");
    }

    #[tokio::test]
    async fn a_child_that_ignores_the_choice_or_cannot_sign_in_never_gets_the_task() {
        let cause = |error: CodexStartError| match error {
            CodexStartError::Run(failure) => failure.cause.unwrap(),
            other => panic!("{other}"),
        };
        for (answer, expected) in [
            (json!({"model":"other","reasoningEffort":"high"}), "Codex did not apply the selected subtask model"),
            (json!({"model":"gpt-5.6-luna","reasoningEffort":"low"}), "Codex did not apply the selected subtask reasoning effort"),
        ] {
            let account = Arc::new(Account { workspace: Some("a"), asked: Mutex::default() });
            let mut started = start_owned(account, "");
            let login = sign_in(&mut started.peer).await;
            write_frames(&mut started.peer, &[json!({"id":login["id"],"result":{}})]).await;
            let thread = read_frame(&mut started.peer).await;
            let mut result = answer;
            result["thread"] = json!({"id":"t","ephemeral":true});
            write_frames(&mut started.peer, &[json!({"id":thread["id"],"result":result})]).await;
            assert_eq!(cause(started.run.await.unwrap().err().unwrap()), expected);
            assert_eq!(started.control.terminate_count.load(Ordering::SeqCst), 1);
        }
        // Signed out: nothing is sent to the server.
        let account = Arc::new(Account { workspace: None, asked: Mutex::default() });
        let mut started = start_owned(account, "");
        let initialize = read_frame(&mut started.peer).await;
        write_frames(&mut started.peer, &[json!({"id":initialize["id"],"result":{}})]).await;
        assert_eq!(cause(started.run.await.unwrap().err().unwrap()), super::super::wire::CODEX_ACCOUNT_ERROR);
        assert_eq!(read_frame(&mut started.peer).await["method"], "initialized");
        // A child that stops at once says why.
        let account = Arc::new(Account { workspace: Some("a"), asked: Mutex::default() });
        let started = start_owned(account, "Error: failed to initialize sqlite state runtime\n");
        drop(started.peer);
        assert_eq!(
            cause(started.run.await.unwrap().err().unwrap()),
            "Codex subtask could not start: failed to initialize sqlite state runtime"
        );
    }

    #[tokio::test]
    async fn spawns_publishes_completes_and_disposes_once() {
        install_fake_codex_package();
        let (mut peer, child, control) = fake_child();
        let child_slot = Arc::new(Mutex::new(Some(child)));
        let spawn_specs = Arc::new(Mutex::new(Vec::new()));
        let spawn: CodexSpawnCallback = {
            let child_slot = child_slot.clone();
            let spawn_specs = spawn_specs.clone();
            Arc::new(move |spec| {
                spawn_specs.lock().expect("specs poisoned").push(spec);
                child_slot
                    .lock()
                    .expect("child poisoned")
                    .take()
                    .ok_or_else(|| "child already spawned".to_string())
            })
        };
        let controller = AbortController::new();
        let request = SubagentStartRequest {
            prompt: vec![ContentBlock::text("do the task")],
            signal: controller.signal(),
        };
        let spec = CodexRunSpec {
            argv: codex_app_server_argv().unwrap(),
            session: None,
            cwd: "/workspace".into(),
            model: Some("codex-test-model".into()),
            permission_mode: super::super::wire::CodexPermissionMode::Never,
            env: BTreeMap::from([("DSH_CODEX_INSTANCE".into(), "test".into())]),
            dispose_grace_ms: 11.25,
            spawn,
            on_error: None,
        };
        let starting = tokio::spawn(start_codex_run(request, spec));

        let initialize = read_frame(&mut peer).await;
        assert_eq!(initialize["method"], "initialize");
        assert_eq!(
            initialize["params"],
            json!({
                "clientInfo": {
                    "name": "deepseek-harness",
                    "title": "DeepSeek Harness",
                    "version": "0.0.1",
                },
                "capabilities": {
                    "experimentalApi": false,
                    "requestAttestation": false,
                },
            })
        );
        write_frames(
            &mut peer,
            &[json!({"id":initialize["id"],"result":{"userAgent":"codex-cli 0.153.4"}})],
        )
        .await;
        assert_eq!(
            read_frame(&mut peer).await,
            json!({"jsonrpc":"2.0","method":"initialized"})
        );
        let thread_start = read_frame(&mut peer).await;
        assert_eq!(
            thread_start["params"],
            json!({
                "cwd":"/workspace",
                "ephemeral":true,
                "model":"codex-test-model",
                "approvalPolicy":"never",
            })
        );
        write_frames(
            &mut peer,
            &[json!({"id":thread_start["id"],"result":{"thread":{"id":"thread-1","ephemeral":true}}})],
        )
        .await;
        let run = starting.await.expect("join startup").expect("published");

        let turn_start = read_frame(&mut peer).await;
        assert_eq!(turn_start["method"], "turn/start");
        assert_eq!(
            turn_start["params"]["input"],
            json!([{"type":"text","text":"do the task","text_elements":[]}])
        );
        write_frames(
            &mut peer,
            &[
                json!({"id":turn_start["id"],"result":{"turn":{"id":"turn-1"}}}),
                json!({"method":"item/completed","params":{"threadId":"thread-1","turnId":"turn-1","item":{"type":"agentMessage","text":"answer","phase":"final_answer"}}}),
                json!({"method":"turn/completed","params":{"threadId":"thread-1","turn":{"id":"turn-1","status":"completed","error":null}}}),
            ],
        )
        .await;
        let result = run.result.clone().await;
        assert_eq!(result.stop_reason, SubagentStopReason::Completed);
        assert_eq!(result.output, vec![ContentBlock::text("answer")]);
        assert_eq!(result.diagnostic, None);

        let (first, second) = tokio::join!(run.dispose(), run.dispose());
        first.expect("first dispose");
        second.expect("second dispose");
        assert_eq!(control.terminate_count.load(Ordering::SeqCst), 1);
        let specs = spawn_specs.lock().expect("specs poisoned");
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].cwd, "/workspace");
        assert_eq!(specs[0].grace_ms, 11.25);
        assert_eq!(specs[0].env["DSH_CODEX_INSTANCE"], "test");
        assert_eq!(specs[0].argv[2], "app-server");
        assert_eq!(specs[0].argv[3], "--stdio");
    }
}
