//! The reserved `run_code` transport (`packages/core/tool-executor-ptc/src/ptc.ts`).
//!
//! A program calls its admitted tools through nested executions. Starts are
//! submission-ordered, consecutive concurrency-safe calls overlap up to
//! `max_parallel_sub_calls`, an exclusive call waits for the pool to drain and
//! holds its barrier until its commit, and results commit in submission order.
//! Every started sub-call appends `tool/ptc-dispatch-start` and exactly one
//! `tool/ptc-dispatch` inside the open `run_code` call; only the outer curated
//! result enters model history.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_core_tools::units::u022b::{
    ContentBlock, DefineToolOptions, HarnessError, ScheduledToolDispatch, ScheduledToolPreparation,
    TOOL_ABORTED, ToolCallKind, ToolCallView, ToolContextUnavailableError, ToolDefinition,
    ToolExecutionInput, ToolExecutionMode, ToolExecutionPipeline, ToolExecutionResult,
    ToolRunContext, ToolSchema, ToolSignal, UserMessage, define_tool, tool_args_error,
};
use dsh_llm_llm::units::u085b::MessageSource;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_ptc_runtime_ptc_runtime::units::u107b::{
    JavaScriptObjectMap, PtcAbortController, PtcBindingErrorClass, PtcBindingFunction,
    PtcBindingNamespace, PtcBindingOutcome, PtcBindingValue, PtcInspectableData,
    PtcInspectableValue, PtcOutput, PtcRunFailureKind, PtcRunRequest, PtcRunSandbox, PtcRuntime,
    PtcTimeoutMs, SandboxExecutionPolicy, SandboxMode,
};
use dsh_sandbox_sandbox::units::u110b::{ESCALATION_TARGETS, validate_escalation_args};
use tokio::sync::{Notify, oneshot};

/// Program execution limits (`Config` in `config.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunCodeConfig {
    /// Nested tool-call attempts per minute of resolved runtime timeout, including failed calls.
    pub max_sub_calls_per_minute: usize,
    /// Maximum overlapping concurrency-safe program sub-calls.
    pub max_parallel_sub_calls: usize,
}

impl Default for RunCodeConfig {
    fn default() -> Self {
        Self {
            max_sub_calls_per_minute: 1024,
            max_parallel_sub_calls: 10,
        }
    }
}

impl RunCodeConfig {
    /// Reject zero limits, as the TypeScript schema's `natural().min(1)` does.
    pub fn validate(&self) -> Result<(), HarnessError> {
        if self.max_sub_calls_per_minute == 0 || self.max_parallel_sub_calls == 0 {
            return Err(HarnessError::type_error(
                "tool-executor-ptc: maxSubCallsPerMinute and maxParallelSubCalls must be at least 1",
            ));
        }
        Ok(())
    }
}

/// Failure of the program run itself; code `CODE_RUN_FAILED` or `CODE_RUN_UNAVAILABLE`.
pub fn code_run_failed(message: impl Into<String>) -> HarnessError {
    HarnessError::named("CodeRunFailedError", message, "CODE_RUN_FAILED")
}

/// Host services the transport reads on each call.
#[async_trait]
pub trait PtcHost: Send + Sync {
    /// The mounted TypeScript provider.
    fn runtime(&self) -> Result<Arc<dyn PtcRuntime>, HarnessError>;

    /// Standing file policy for a confined runtime. Fails with the
    /// "confined PTC runtime requires sandboxPolicy" context error when no
    /// policy service is composed.
    fn sandbox_policy(
        &self,
        agent: Option<&Arc<Agent>>,
    ) -> Result<SandboxExecutionPolicy, HarnessError>;

    /// Approve a wider mode for one complete program execution.
    async fn approve_escalation(
        &self,
        exec: &ToolRunContext,
        requested_mode: &str,
        justification: &str,
        effective_mode: SandboxMode,
    ) -> Result<SandboxMode, HarnessError>;
}

/// Fixed pieces of one transport.
pub struct RunCodeEnvironment {
    pub host: Arc<dyn PtcHost>,
    pub pipeline: Arc<ToolExecutionPipeline>,
    /// Visible definitions for the calling agent, projected into the program's `tools` namespace.
    pub visible_tools: Arc<dyn Fn(&ToolRunContext) -> Vec<ToolSchema> + Send + Sync>,
    pub config: RunCodeConfig,
}

const DESCRIPTION_PARAM: &str = "Clear, concise description of what this program does in active voice, 5-10 words (shown in the UI). Examples: \"Count TODO markers across packages\"; \"Read failing test and its fixture\"; \"Rename config key in every cordis.yml\".";
const ESCALATION_GUIDANCE: &str = " A sandbox escalation approves this complete program for one execution only. Nested tools retain their own policies and approvals. Request wider access only after evidence of a denial. Earlier effects may already have completed: inspect them before explicitly retrying. Programs are never replayed automatically.";

fn escalation_guidance(runtime: Option<&Arc<dyn PtcRuntime>>) -> &'static str {
    match runtime {
        Some(runtime) if runtime.sandbox_mode().is_some() => ESCALATION_GUIDANCE,
        _ => "",
    }
}

fn is_function_body(runtime: Option<&Arc<dyn PtcRuntime>>) -> bool {
    runtime.is_none_or(|runtime| {
        runtime.program_format()
            == dsh_ptc_runtime_ptc_runtime::units::u107b::PtcProgramFormat::FunctionBody
    })
}

/// Tool description for one program format (`runCodeFlavor`).
fn flavor_description(function_body: bool) -> String {
    let program = if function_body {
        "the BODY of an async function (erasable syntax only; top-level `await` and `return` work)"
    } else {
        "the program to execute"
    };
    format!(
        "Execute a TypeScript program against the available tools. Takes two required arguments: `code`, {program}, and `description`, a short summary of what the program does. Call tools as `await tools.name(args)` per the declarations in the system prompt. Show selected text and images with inspect(...values)."
    )
}

fn code_description(function_body: bool) -> &'static str {
    if function_body {
        "The program: the body of an async TypeScript function."
    } else {
        "The TypeScript program to execute, following this tool's execution instructions."
    }
}

fn parameters(runtime: Option<&Arc<dyn PtcRuntime>>) -> Value {
    let mut spec = json!({
        "code": {"type": "string", "required": true, "description": code_description(is_function_body(runtime))},
        "description": {"type": "string", "required": true, "description": DESCRIPTION_PARAM},
    });
    let object = spec.as_object_mut().expect("object literal");
    if let Some(timeout) = runtime.and_then(|runtime| runtime.timeout()) {
        object.insert("timeoutMs".into(), json!({"type": "number", "description": format!(
            "Positive elapsed-time budget in milliseconds, including nested tool and approval waits. Default {}; capped at {}. Zero does not disable the deadline.",
            timeout.default_ms, timeout.max_ms)}));
    }
    if runtime.is_some_and(|runtime| runtime.sandbox_mode().is_some()) {
        let targets: Vec<&str> = ESCALATION_TARGETS.iter().map(|mode| mode.as_str()).collect();
        object.insert("sandbox_permissions".into(), json!({"type": "string", "enum": targets, "description": "Wider sandbox mode for this complete program execution; requires justification and approval."}));
        object.insert("justification".into(), json!({"type": "string", "description": "Reason this complete program needs wider access, shown to the user for approval. Use the language of the user’s current request."}));
    }
    spec
}

fn render_output(value: &Value, guidance: &str, tool_name: &str) -> Vec<ContentBlock> {
    let mut content = Vec::new();
    let logs: String = value
        .get("logs")
        .and_then(Value::as_array)
        .map(|logs| logs.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !logs.is_empty() {
        content.push(ContentBlock::text_block(logs));
    }
    let mut details = Vec::new();
    if value.get("outputTruncated").and_then(Value::as_bool) == Some(true) {
        details.push("Program completed. Output was truncated; read current state for missing information without repeating completed actions.".to_owned());
    }
    let sandbox = value.get("sandbox");
    if sandbox.and_then(|sandbox| sandbox.get("enforcement")).and_then(Value::as_str)
        == Some("partial")
    {
        details.push("File sandbox enforcement is partial on this host.".to_owned());
    }
    if sandbox.and_then(|sandbox| sandbox.get("denied")).and_then(Value::as_bool) == Some(true) {
        let mode = sandbox
            .and_then(|sandbox| sandbox.get("mode"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        details.push(format!("The {mode} file sandbox denied an operation.{guidance}"));
    }
    if !details.is_empty() {
        content.push(ContentBlock::text_block(details.join("\n")));
    }
    if content.is_empty() {
        content.push(ContentBlock::text_block(format!("({tool_name} completed with no output)")));
    }
    content
}

/// Outcome handed back to a waiting binding.
enum DispatchOutcome {
    Failed(String),
    Succeeded { value: Value, content: Vec<ContentBlock> },
}

struct Pending {
    name: String,
    input: ToolExecutionInput,
    sub_call_id: String,
    logged_args: Value,
    reply: oneshot::Sender<DispatchOutcome>,
}

type Parked = Arc<Mutex<Option<(ToolRunContext, ScheduledToolDispatch)>>>;

struct Started {
    pending: Pending,
    parked: Parked,
    exclusive: bool,
}

/// State shared by one program's bindings and its scheduler lane.
struct Run {
    tool_name: String,
    exec: ToolRunContext,
    pipeline: Arc<ToolExecutionPipeline>,
    config: RunCodeConfig,
    signal: ToolSignal,
    attempts: AtomicUsize,
    max_sub_calls: AtomicUsize,
    limit_error: Mutex<Option<String>>,
    queue: Mutex<VecDeque<Pending>>,
    wake: Notify,
    closing: AtomicBool,
    in_flight: AtomicUsize,
}

impl Run {
    fn append(&self, kind: &str, data: Value) {
        let Some(agent) = &self.exec.agent else {
            return;
        };
        let _ = agent.session().append(SessionEventInput {
            kind: kind.to_owned(),
            data,
            surface_op: None,
            source_event_seqs: None,
            ignorable: None,
            time: None,
        });
    }

    fn over(&self) -> bool {
        self.signal.aborted()
    }

    fn over_reason(&self) -> String {
        self.signal
            .reason()
            .map(|reason| reason.message)
            .unwrap_or_default()
    }

    /// The single ordered lane: commits the head-of-line settled dispatch,
    /// then starts the next queued entry when its slot is free.
    async fn drive(self: Arc<Self>) {
        let mut commits: VecDeque<Started> = VecDeque::new();
        let mut exclusive_active = false;
        loop {
            let notified = self.wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let head_ready = commits
                .front()
                .is_some_and(|head| head.parked.lock().expect("parked poisoned").is_some());
            if head_ready {
                let started = commits.pop_front().expect("head exists");
                let (exec, outcome) = started
                    .parked
                    .lock()
                    .expect("parked poisoned")
                    .take()
                    .expect("parked outcome");
                self.commit(started.pending, exec, outcome).await;
                if started.exclusive {
                    exclusive_active = false;
                }
                continue;
            }
            let next = self.queue.lock().expect("queue poisoned").pop_front();
            if let Some(entry) = next {
                if self.over() {
                    let _ = entry.reply.send(DispatchOutcome::Failed(format!(
                        "{} run is over ({}); {} tool call abandoned",
                        self.tool_name,
                        self.over_reason(),
                        entry.name
                    )));
                    continue;
                }
                let exclusive = self.pipeline.execution_mode(&entry.input)
                    == ToolExecutionMode::Exclusive;
                let in_flight = self.in_flight.load(Ordering::SeqCst);
                let capacity = !exclusive_active
                    && if exclusive {
                        in_flight == 0
                    } else {
                        in_flight < self.config.max_parallel_sub_calls
                    };
                if !capacity {
                    self.queue.lock().expect("queue poisoned").push_front(entry);
                } else {
                    exclusive_active |= exclusive;
                    let started = self.start(entry, exclusive).await;
                    commits.push_back(started);
                    continue;
                }
            }
            let idle = commits.is_empty()
                && self.queue.lock().expect("queue poisoned").is_empty()
                && self.in_flight.load(Ordering::SeqCst) == 0;
            if idle && self.closing.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }

    /// Ordered stage: append the start event, run prepare, launch the body.
    async fn start(self: &Arc<Self>, pending: Pending, exclusive: bool) -> Started {
        self.append(
            "tool/ptc-dispatch-start",
            json!({
                "rootCallId": self.exec.root_call_id,
                "parentCallId": self.exec.call_id,
                "subCallId": pending.sub_call_id,
                "name": pending.name,
                "arguments": pending.logged_args,
            }),
        );
        let parked: Parked = Arc::new(Mutex::new(None));
        match self.pipeline.prepare(pending.input.clone()).await {
            ScheduledToolPreparation::Dispatch { exec } => {
                self.in_flight.fetch_add(1, Ordering::SeqCst);
                let run = self.clone();
                let slot = parked.clone();
                tokio::spawn(async move {
                    let outcome = run.pipeline.dispatch(exec.clone()).await;
                    *slot.lock().expect("parked poisoned") = Some((exec, outcome));
                    run.in_flight.fetch_sub(1, Ordering::SeqCst);
                    run.wake.notify_one();
                });
            }
            ScheduledToolPreparation::PostResult { exec, result } => {
                *parked.lock().expect("parked poisoned") =
                    Some((exec, ScheduledToolDispatch::PostResult { result }));
            }
            ScheduledToolPreparation::FinalResult { exec, result } => {
                *parked.lock().expect("parked poisoned") =
                    Some((exec, ScheduledToolDispatch::FinalResult { result }));
            }
        }
        Started { pending, parked, exclusive }
    }

    /// Ordered stage: post-execute, context deferral, settle event, reply.
    async fn commit(&self, pending: Pending, exec: ToolRunContext, outcome: ScheduledToolDispatch) {
        let result = self.pipeline.complete(exec, outcome).await;
        let has_images = result
            .content
            .iter()
            .any(|block| matches!(block, ContentBlock::Image { .. }));
        if !result.is_error && has_images {
            self.exec.defer_context(UserMessage::new(
                format!("ptc-images-{}", pending.sub_call_id),
                result.content.clone(),
                MessageSource::Other(json!({"kind": "ptc-mode"})),
            ));
        }
        for context in &result.additional_contexts {
            self.exec.defer_context(context.clone());
        }
        if result.concludes_turn == Some(true) {
            self.exec.conclude_turn();
        }
        self.append("tool/ptc-dispatch", dispatch_event(&self.exec, &pending, &result));
        let _ = pending.reply.send(if result.is_error {
            DispatchOutcome::Failed(
                result
                    .error
                    .as_ref()
                    .map(|error| error.message.clone())
                    .unwrap_or_default(),
            )
        } else {
            DispatchOutcome::Succeeded {
                value: result.value.clone().unwrap_or(Value::Null),
                content: result.content.clone(),
            }
        });
    }
}

fn dispatch_event(exec: &ToolRunContext, pending: &Pending, result: &ToolExecutionResult) -> Value {
    let mut event = json!({
        "rootCallId": exec.root_call_id,
        "parentCallId": exec.call_id,
        "subCallId": pending.sub_call_id,
        "name": pending.name,
        "arguments": pending.logged_args,
        "isError": result.is_error,
        "content": result.content.iter().map(|block| serde_json_value(block)).collect::<Vec<_>>(),
    });
    let object = event.as_object_mut().expect("object literal");
    if let Some(info) = result.error.as_ref().and_then(|error| error.info.as_ref()) {
        object.insert("error".into(), serde_json_value(info));
    }
    if let Some(meta) = &result.meta {
        object.insert("meta".into(), meta.clone());
    }
    event
}

fn serde_json_value<T: dsh_prelude::serde::Serialize>(value: &T) -> Value {
    dsh_prelude::serde_json::to_value(value).unwrap_or(Value::Null)
}

fn inspectable(value: &Value, content: &[ContentBlock]) -> Option<PtcInspectableValue> {
    if !content.iter().all(|block| matches!(block, ContentBlock::Text { .. })) {
        return None;
    }
    let text = content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    match PtcBindingValue::from(value.clone()) {
        PtcBindingValue::Object(values) => Some(PtcInspectableValue::new(PtcInspectableData::Object(values), text)),
        PtcBindingValue::Array(values) => Some(PtcInspectableValue::new(PtcInspectableData::Array(values), text)),
        _ => None,
    }
}

async fn call_binding(run: Arc<Run>, schema: ToolSchema, raw: Value) -> Result<PtcBindingOutcome, String> {
    let name = schema.name.clone();
    if run.over() {
        return Err(format!(
            "{} run is over ({}); {name} not dispatched",
            run.tool_name,
            run.over_reason()
        ));
    }
    // Count before validation and queuing so repeated failed calls also exhaust the allowance.
    let attempt = run.attempts.fetch_add(1, Ordering::SeqCst) + 1;
    let limit = run.max_sub_calls.load(Ordering::SeqCst);
    if attempt > limit {
        let message = format!(
            "{} exceeded its limit of {limit} tool calls ({} per minute of its timeout); call {attempt} was not dispatched. The {} program may contain an infinite loop. Check loop termination or split the work into smaller {} calls.",
            run.tool_name, run.config.max_sub_calls_per_minute, run.tool_name, run.tool_name
        );
        *run.limit_error.lock().expect("limit poisoned") = Some(message.clone());
        run.signal.abort(HarnessError::abort(message.clone(), TOOL_ABORTED));
        return Err(message);
    }
    if raw.is_null() {
        return Err("tool arguments must be lossless JSON (call the tool with an arguments object, e.g. `{}`)".into());
    }
    let sub_call_id = format!("{}:ptc:{attempt}", run.exec.call_id);
    let (reply, outcome) = oneshot::channel();
    let input = ToolExecutionInput {
        call_id: sub_call_id.clone(),
        root_call_id: Some(run.exec.root_call_id.clone()),
        name: name.clone(),
        schema: Some(schema),
        arguments: raw.clone(),
        agent: run.exec.agent.clone(),
        tool_set: run.exec.tool_set.clone(),
        parent: Some(run.exec.token),
        signal: run.signal.clone(),
    };
    run.queue.lock().expect("queue poisoned").push_back(Pending {
        name: name.clone(),
        input,
        sub_call_id,
        logged_args: raw,
        reply,
    });
    run.wake.notify_one();
    let outcome = outcome.await.unwrap_or_else(|_| {
        DispatchOutcome::Failed(format!("{} run is over; {name} tool call abandoned", run.tool_name))
    });
    if run.over() {
        return Err(format!(
            "{} run is over ({}); {name} result discarded",
            run.tool_name,
            run.over_reason()
        ));
    }
    match outcome {
        DispatchOutcome::Failed(message) => Err(message),
        DispatchOutcome::Succeeded { value, content } => Ok(match inspectable(&value, &content) {
            Some(inspectable) => PtcBindingOutcome::Inspectable(inspectable),
            None => PtcBindingOutcome::from(value),
        }),
    }
}

fn failure_text(
    kind: PtcRunFailureKind,
    message: &str,
    limit: Option<&str>,
    logs: &str,
    sandbox: Option<&PtcRunSandbox>,
    guidance: &str,
    truncated: bool,
) -> String {
    let logs_text = if logs.is_empty() { String::new() } else { format!("\nCaptured output:\n{logs}") };
    let sandbox_text = sandbox.map_or(String::new(), |sandbox| {
        format!(
            "{}File sandbox: {}{}{}.",
            if logs_text.ends_with('\n') { "" } else { "\n" },
            sandbox.mode.as_str(),
            sandbox.enforcement.map_or(String::new(), |e| format!("; enforcement: {}", e.as_str())),
            if sandbox.denied { "; operation denied" } else { "" },
        )
    });
    let body = match limit {
        Some(limit) if limit != message => format!("{limit}\n{message}"),
        _ => message.to_owned(),
    };
    format!(
        "code run failed ({}): {body}{logs_text}{sandbox_text}{}{}",
        kind.as_str(),
        if sandbox.is_some_and(|sandbox| sandbox.denied) { guidance } else { "" },
        if truncated { "\nOutput was truncated." } else { "" },
    )
}

/// Build the `run_code` transport definition for one environment.
///
/// The runtime is read once for schema text; each call re-reads it through the host.
pub fn create_run_code_transport(
    tool_name: &str,
    environment: RunCodeEnvironment,
) -> Result<ToolDefinition, HarnessError> {
    environment.config.validate()?;
    let schema_runtime = environment.host.runtime().ok();
    let guidance_runtime = schema_runtime.clone();
    let environment = Arc::new(environment);
    let name = tool_name.to_owned();
    let mut description = flavor_description(is_function_body(schema_runtime.as_ref()));
    if let Some(runtime) = &schema_runtime {
        let instructions = runtime.execution_instructions();
        if !instructions.is_empty() {
            description.push(' ');
            description.push_str(instructions);
        }
    }
    description.push_str(" Each program starts in the Session's current directory. Running programs keep their initial directory.");
    description.push_str(escalation_guidance(schema_runtime.as_ref()));
    let render_name = name.clone();
    let mut definition = define_tool(DefineToolOptions {
        name: name.clone(),
        description,
        parameters: parameters(schema_runtime.as_ref()),
        output_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "logs": {"type": "array", "required": true, "items": {"type": "string"}},
                "outputTruncated": {"type": "boolean"},
                "sandbox": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "mode": {"type": "string", "required": true, "enum": ["read-only", "workspace-write", "danger-full-access"]},
                        "denied": {"type": "boolean", "required": true},
                        "enforcement": {"type": "string", "enum": ["full", "partial"]},
                    },
                },
            },
        }),
        render: Arc::new(move |_args, value| {
            Ok(render_output(value, escalation_guidance(guidance_runtime.as_ref()), &render_name))
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |args, exec| {
            let environment = environment.clone();
            let name = name.clone();
            Box::pin(async move { execute_program(environment, name, args, exec).await })
        }),
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|args| {
            let title = args.get("description")?.as_str()?.to_owned();
            let mut view = ToolCallView::generic(title);
            if let ToolCallView::Generic(generic) = &mut view {
                generic.kind = Some(ToolCallKind::Execute);
                generic.raw_input = args.get("code").cloned();
            }
            Some(view)
        })),
        present_result: None,
    })?;
    definition.timeout_ms = None;
    Ok(definition)
}

async fn execute_program(
    environment: Arc<RunCodeEnvironment>,
    tool_name: String,
    args: Value,
    exec: ToolRunContext,
) -> Result<Value, HarnessError> {
    let string = |key: &str| args.get(key).and_then(Value::as_str).map(str::to_owned);
    let code = string("code").unwrap_or_default();
    let description = string("description").unwrap_or_default();
    if description.trim().is_empty() {
        return Err(tool_args_error(&["invalid description: expected a non-empty string".into()]));
    }
    let runtime = environment.host.runtime()?;
    let sandbox_permissions = string("sandbox_permissions");
    let justification = string("justification");
    if runtime.sandbox_mode().is_none() && (sandbox_permissions.is_some() || justification.is_some()) {
        return Err(tool_args_error(&["sandbox_permissions and justification are not available for this PTC runtime".into()]));
    }
    validate_escalation_args(sandbox_permissions.as_deref(), justification.as_deref()).map_err(|error| {
        let error = error.into_harness_error();
        HarnessError { message: error.message().into(), code: Some(error.code), name: Some(error.name), reason: None }
    })?;
    let timeout = match args.get("timeoutMs") {
        None | Some(Value::Null) => PtcTimeoutMs::ProviderDefault,
        Some(value) => {
            if runtime.timeout().is_none() {
                return Err(tool_args_error(&["timeoutMs is not available for this PTC runtime".into()]));
            }
            match value.as_f64() {
                Some(ms) if ms.is_finite() && ms > 0.0 => PtcTimeoutMs::Budget(ms),
                _ => return Err(tool_args_error(&["invalid timeoutMs: expected a positive finite number".into()])),
            }
        }
    };
    let mut policy = if runtime.sandbox_mode().is_some() {
        Some(environment.host.sandbox_policy(exec.agent.as_ref())?)
    } else {
        None
    };
    if let (Some(requested), Some(reason), Some(confined)) = (&sandbox_permissions, &justification, &policy) {
        let approved = environment
            .host
            .approve_escalation(&exec, requested, reason, confined.mode)
            .await?;
        if let Some(policy) = &mut policy {
            policy.mode = approved;
        }
    }
    let cwd = exec
        .agent
        .as_ref()
        .and_then(|agent| agent.header().cwd.clone())
        .or_else(|| policy.as_ref().map(|policy| policy.workspace_root.clone()));
    if exec.signal().aborted() {
        return Err(HarnessError::abort("tool call aborted", TOOL_ABORTED));
    }

    let run = Arc::new(Run {
        tool_name: tool_name.clone(),
        exec: exec.clone(),
        pipeline: environment.pipeline.clone(),
        config: environment.config,
        signal: ToolSignal::new(),
        attempts: AtomicUsize::new(0),
        max_sub_calls: AtomicUsize::new(usize::MAX),
        limit_error: Mutex::new(None),
        queue: Mutex::new(VecDeque::new()),
        wake: Notify::new(),
        closing: AtomicBool::new(false),
        in_flight: AtomicUsize::new(0),
    });
    // Follow the outer signal in; the run-scoped signal also fires when the run settles.
    let outer = exec.signal();
    let follow = {
        let run = run.clone();
        tokio::spawn(async move {
            outer.wait().await;
            let reason = outer
                .reason()
                .unwrap_or_else(|| HarnessError::abort("tool call aborted", TOOL_ABORTED));
            run.signal.abort(reason);
        })
    };
    let controller = PtcAbortController::new();
    let forward = {
        let run = run.clone();
        let controller = controller.clone();
        tokio::spawn(async move {
            run.signal.wait().await;
            controller.abort_with_reason(run.over_reason());
        })
    };

    let mut functions = JavaScriptObjectMap::new();
    for schema in (environment.visible_tools)(&exec) {
        let run = run.clone();
        let schema_for_call = schema.clone();
        functions.insert(
            schema.name.clone(),
            PtcBindingFunction::new(move |args| {
                call_binding(run.clone(), schema_for_call.clone(), args)
            }),
        );
    }
    let driver = tokio::spawn(run.clone().drive());
    let request = PtcRunRequest {
        program: code,
        discard_completion: Some(true),
        state_owner: None,
        bindings: vec![PtcBindingNamespace {
            global: "tools".into(),
            functions,
            error_class: Some(PtcBindingErrorClass {
                name: "ToolCallError".into(),
                member_name_property: "toolName".into(),
            }),
        }],
        cwd,
        timeout_ms: timeout,
        sandbox_policy: policy,
        signal: Some(controller.signal()),
    };
    let outcome = match runtime.resolve(request) {
        Ok(spec) => {
            let max = match spec.timeout_ms {
                None => usize::MAX,
                Some(ms) => (ms / 60_000.0 * run.config.max_sub_calls_per_minute as f64).floor() as usize,
            };
            run.max_sub_calls.store(max, Ordering::SeqCst);
            runtime.run(spec).await
        }
        Err(error) => Err(error),
    };
    // Abort sub-dispatches and drain every in-flight dispatch before closing the call.
    run.signal.abort(HarnessError::abort(format!("{tool_name} settled"), TOOL_ABORTED));
    run.closing.store(true, Ordering::SeqCst);
    run.wake.notify_one();
    let _ = driver.await;
    for entry in run.queue.lock().expect("queue poisoned").drain(..) {
        drop(entry);
    }
    follow.abort();
    forward.abort();

    let result = match outcome {
        Ok(result) => result,
        Err(error) => {
            return Err(HarnessError::harness(error.message().to_owned(), error.code().as_str()));
        }
    };
    let logs: String = result
        .output
        .iter()
        .filter_map(|block| match block {
            PtcOutput::Text { text } => Some(text.as_str()),
            PtcOutput::Image { .. } => None,
        })
        .collect();
    let truncated = result.output_truncated == Some(true);
    if let Some(error) = &result.error {
        let limit = run.limit_error.lock().expect("limit poisoned").clone();
        if error.kind == PtcRunFailureKind::Abort && exec.signal().aborted() && limit.is_none() {
            let message = format!("tool call aborted{}", if truncated { "\nOutput was truncated." } else { "" });
            return Err(HarnessError::abort(message, TOOL_ABORTED));
        }
        let guidance = escalation_guidance(Some(&runtime));
        return Err(code_run_failed(failure_text(
            error.kind, &error.message, limit.as_deref(), &logs, result.sandbox.as_ref(), guidance, truncated,
        )));
    }
    let mut value = json!({"logs": result.output.iter().filter_map(|block| match block {
        PtcOutput::Text { text } => Some(text.clone()),
        PtcOutput::Image { .. } => None,
    }).collect::<Vec<_>>()});
    let object = value.as_object_mut().expect("object literal");
    if truncated {
        object.insert("outputTruncated".into(), json!(true));
    }
    if let Some(sandbox) = &result.sandbox {
        object.insert("sandbox".into(), serde_json_value(sandbox));
    }
    Ok(value)
}

/// The reserved transport name's error when a runtime or policy service is not composed.
pub fn context_unavailable(message: &str) -> HarnessError {
    ToolContextUnavailableError::new(message).into_harness_error()
}

#[cfg(test)]
mod tests;
