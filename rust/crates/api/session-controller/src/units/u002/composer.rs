//! Production turn-execution composition over the live Agent, agent-loop driver,
//! canonical tool registry, and OpenAI-compatible streaming provider client.
//!
//! This module is the bridge between independently migrated planes. It deliberately
//! keeps provider wire handling in `dsh-llm-llm`, tool policy in `dsh-core-tools`,
//! durable session validation in `dsh-core-session`, and turn mechanics in
//! `dsh-core-agent-loop`; the code here owns only adaptation and composition.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use dsh_cordis::js_bridge::{
    JsBridge, JsBridgeError, JsPreStepInvocation, JsNativePrompt, JsPromptContext, JsSessionSuffix,
    JsToolInvocationHost,
};
use dsh_core::events::{EventEnvelope, MessageRole};
use dsh_core::{SessionSeq, events::Message as LoopMessage};
use dsh_core_agent::units::u031b::{AgentRuntimeStatus, ModelSelection, model_switch_notice, switch_notice_applies};
use dsh_core_agent::{Agent, CancelCause, Cancellation, InboxTarget, UserMessage};
use dsh_core_agent_loop::units::u029a::{
    ContextSnapshotSection as RuntimeSnapshotSection, RuntimeContextProjection,
};
use dsh_core_agent_loop::{
    AgentLoop, AssistantFrame, CutReplyHookInput, Failure, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
    PreStepDecision, PreStepHookInput, PreparedModel, RequestErrorAction, RequestErrorHookInput, RequestFinishHookInput, RequestFinishRetry,
    RequestHeader, RequestHookInput, StepPosition, StepTools, StreamChunk, ToolDefinition,
    ToolError, ToolOutcome, ToolRequest, ToolResolver, ToolResult, TurnEndReason, TurnError,
    TurnEvent, TurnHooks, TurnInput, TurnSession, TurnStoppingHookInput,
};
use dsh_core_scope::units::u041a::{ScopeGraph, ScopeKey};
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_core_session::units::u023b::RequestContext;
use dsh_core_system_prompt::units::u042a::{
    AssembledSection, PromptAssembly, RenderedSection, SectionAdmissions, SystemAdmission,
    SystemMessageDraft, SystemPrompt, SystemPromptSectionState, assemble_system_admission,
    fold_section_admissions, interpolate_prompt_text, render_context_sections, sort_sections,
};
use dsh_core_tools::units::u022a::{ToolExecutorRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{
    ResolvedToolSet, TOOL_ABORTED, TOOL_ABORTED_BEFORE_DISPATCH, ToolBatchError, ToolBatchInput,
    ToolBatchLog, ToolBatchResult, ToolCallBlock, ToolExecutionInput, ToolExecutionResult,
    ToolSignal,
};
use dsh_deliverables_workspace_changes::units::u040a::WorkspaceChangesRegistry;
use dsh_llm_llm::chat_completions::{
    ChatApiKey, ChatCompletions, ChatConfig, ChatEvent, FinishReason as ChatFinishReason,
    ProviderError, ProviderErrorKind, RetryPolicy,
};
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use dsh_plan_plan_mode::units::u032b::{EXIT_PLAN_MODE, runtime::{PlanModeService, SERVICE as PLAN_MODE_SERVICE}};
use dsh_goal_goal::units::u039b::rounds::{self, GoalRounds, driver as goal_driver};
use dsh_prelude::async_trait;
use dsh_prelude::futures::channel::mpsc;
use dsh_prelude::futures::{SinkExt, StreamExt, stream};
use dsh_prelude::serde_json::{Map, Value, json};
use dsh_prelude::shared::SharedJson;
use dsh_prelude::tokio;
use dsh_prelude::uuid::Uuid;
use tokio_util::sync::CancellationToken;

use super::agent_program::{AgentProgram, ProgramHooks, ProgramModel, ProgramTools, Served};

mod profile_model;
mod progress;

fn failure(code: impl Into<String>, message: impl Into<String>) -> Failure {
    Failure::new(code, message)
}

fn session_failure(error: impl std::fmt::Display) -> Failure {
    failure("SESSION_WRITE_FAILED", error.to_string())
}

fn content_value(content: &Value) -> Value {
    match content {
        Value::String(text) => json!([{ "type": "text", "text": text }]),
        Value::Array(_) => content.clone(),
        other => json!([{ "type": "text", "text": other.to_string() }]),
    }
}

fn default_source(role: MessageRole) -> Value {
    match role {
        MessageRole::System => json!({ "kind": "system-prompt" }),
        MessageRole::Developer => json!({ "kind": "agent-loop" }),
        MessageRole::User => json!({ "kind": "user" }),
        MessageRole::Assistant => json!({ "kind": "model" }),
        MessageRole::Tool => json!({ "kind": "tool" }),
    }
}

/// Canonical durable message carried through the loop contract. Metadata is
/// optional in the generic contract, but production composition always fills it.
pub fn canonical_loop_message(message: &LoopMessage) -> Value {
    let role = match message.role {
        MessageRole::System => "system",
        MessageRole::Developer => "developer",
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::Tool => "tool",
    };
    json!({
        "id": message.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string()),
        "role": role,
        "content": content_value(&message.content),
        "source": message.source.clone().unwrap_or_else(|| default_source(message.role)),
    })
}

/// Convert one durable inbox user message into loop input without dropping its
/// stable identity or RPC provenance.
pub fn loop_message_from_user(value: &Value) -> Result<LoopMessage, Failure> {
    let role = value.get("role").and_then(Value::as_str).unwrap_or("user");
    if role != "user" {
        return Err(failure(
            "INVALID_INBOX_MESSAGE",
            "the agent inbox accepted a non-user message",
        ));
    }
    let content = value
        .get("content")
        .cloned()
        .ok_or_else(|| failure("INVALID_INBOX_MESSAGE", "inbox message has no content"))?;
    Ok(LoopMessage {
        role: MessageRole::User,
        content,
        id: value.get("id").and_then(Value::as_str).map(str::to_owned),
        source: value.get("source").cloned(),
        name: None,
    })
}

fn compact_stream(
    stream: &[dsh_core_agent_loop::AssistantStreamRecord],
) -> Result<Vec<Value>, Failure> {
    stream
        .iter()
        .map(|record| {
            dsh_prelude::serde_json::to_value(record).map_err(|error| {
                failure(
                    "STREAM_SERIALIZATION_FAILED",
                    format!("failed to serialize assistant stream record: {error}"),
                )
            })
        })
        .collect()
}

fn position(position: StepPosition) -> (u64, u64) {
    (position.turn, position.step)
}

fn header_payload(
    header: &RequestHeader,
    reason: dsh_core_agent_loop::HeaderReason,
    starts_series: bool,
) -> Value {
    let mut config = Map::new();
    config.insert("provider".into(), header.config.provider.clone().into());
    config.insert("model".into(), header.config.model.clone().into());
    // Key order follows the resolved call config (`maxTokens` before `reasoningEffort`).
    if let Some(max_tokens) = header.config.max_tokens {
        config.insert("maxTokens".into(), max_tokens.into());
    }
    if let Some(effort) = &header.config.reasoning_effort {
        config.insert("reasoningEffort".into(), effort.clone().into());
    }
    let mut header_value = Map::new();
    header_value.insert("config".into(), Value::Object(config));
    if let Some(defaults) = header.adapter_defaults {
        header_value.insert(
            "adapterDefaults".into(),
            dsh_prelude::serde_json::to_value(defaults).unwrap_or(Value::Null),
        );
    }
    if !header.tools.is_empty() {
        header_value.insert(
            "tools".into(),
            dsh_prelude::serde_json::to_value(&header.tools).unwrap_or(Value::Null),
        );
    }
    let mut payload = json!({
        "header": Value::Object(header_value),
        "reason": match reason {
            dsh_core_agent_loop::HeaderReason::Initial => "initial",
            dsh_core_agent_loop::HeaderReason::Resume => "resume",
            dsh_core_agent_loop::HeaderReason::Change => "change",
            dsh_core_agent_loop::HeaderReason::Series => "series",
        },
    });
    if starts_series {
        payload["startsSeries"] = Value::Bool(true);
    }
    payload
}

fn tool_output_parts(output: &Value) -> (Vec<Value>, Option<Value>) {
    if let Some(object) = output.as_object()
        && let Some(content) = object.get("content").and_then(Value::as_array)
    {
        return (
            content.clone(),
            object.get("meta").cloned().filter(|meta| !meta.is_null()),
        );
    }
    if let Some(content) = output.as_array() {
        return (content.clone(), None);
    }
    let text = output
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| output.to_string());
    (vec![json!({ "type": "text", "text": text })], None)
}

fn tool_result_payload(
    position_value: StepPosition,
    call_id: &str,
    result: &ToolResult,
    next_seq: u64,
) -> Result<Value, Failure> {
    let (turn, step) = position(position_value);
    let (content, is_error, error, meta) = match result {
        ToolResult::Output(output) => {
            let (content, meta) = tool_output_parts(output);
            (content, false, None, meta)
        }
        ToolResult::Error(tool_failure) => {
            let info = tool_failure.code.as_ref().map(|code| {
                let mut info = Map::new();
                info.insert(
                    "name".into(),
                    tool_failure
                        .name
                        .clone()
                        .unwrap_or_else(|| "HarnessError".into())
                        .into(),
                );
                info.insert("code".into(), code.clone().into());
                if let Some(reason) = &tool_failure.reason {
                    info.insert("reason".into(), reason.clone().into());
                }
                Value::Object(info)
            });
            (
                tool_failure.content.clone(),
                true,
                info,
                tool_failure.meta.clone(),
            )
        }
    };
    let mut data = Map::new();
    data.insert("turn".into(), turn.into());
    data.insert("step".into(), step.into());
    let recovery = matches!(
        error
            .as_ref()
            .and_then(|info| info.get("code"))
            .and_then(Value::as_str),
        Some("TOOL_OUTCOME_UNKNOWN" | "TOOL_NOT_STARTED")
    );
    let message_id = if recovery {
        format!("interrupted-tool-result-{call_id}-{next_seq}")
    } else {
        Uuid::new_v4().to_string()
    };
    data.insert(
        "message".into(),
        json!({
            "id": message_id,
            "role": "tool",
            "content": content,
            "source": { "kind": "tool", "callId": call_id },
            "toolCallId": call_id,
            "isError": is_error,
        }),
    );
    if let Some(error) = error {
        data.insert("error".into(), error);
    }
    if let Some(meta) = meta {
        data.insert("meta".into(), meta);
    }
    Ok(Value::Object(data))
}

fn event_payload(
    event: &TurnEvent,
    next_seq: u64,
) -> Result<(String, Value, Option<Value>, Option<Value>), Failure> {
    let append = Some(json!("append"));
    Ok(match event {
        TurnEvent::TurnStart { turn } => ("turn/start".into(), json!({ "turn": turn }), None, None),
        TurnEvent::TurnEnd { turn, reason } => (
            "turn/end".into(),
            json!({
                "turn": turn,
                "reason": dsh_prelude::serde_json::to_value(reason).map_err(|error| failure("TURN_EVENT_SERIALIZATION_FAILED", error.to_string()))?,
            }),
            None,
            None,
        ),
        TurnEvent::StepStart(position_value) | TurnEvent::StepEnd(position_value) => {
            let (turn, step) = position(*position_value);
            (
                if matches!(event, TurnEvent::StepStart(_)) {
                    "step/start"
                } else {
                    "step/end"
                }
                .into(),
                json!({ "turn": turn, "step": step }),
                None,
                None,
            )
        }
        TurnEvent::Input {
            position: position_value,
            message,
        } => {
            let (turn, step) = position(*position_value);
            let canonical = canonical_loop_message(message);
            match message.role {
                MessageRole::User => ("user/message".into(), canonical, append, None),
                MessageRole::Developer => (
                    "developer/message".into(),
                    json!({ "turn": turn, "step": step, "message": canonical }),
                    append,
                    None,
                ),
                MessageRole::System => (
                    "system/message".into(),
                    json!({ "turn": turn, "step": step, "message": canonical }),
                    append,
                    None,
                ),
                MessageRole::Assistant | MessageRole::Tool => {
                    return Err(failure(
                        "INVALID_INPUT_ROLE",
                        "turn input cannot write assistant or tool messages",
                    ));
                }
            }
        }
        TurnEvent::RequestHeader {
            header,
            reason,
            starts_series,
        } => (
            "request/header".into(),
            header_payload(header, *reason, *starts_series),
            None,
            None,
        ),
        TurnEvent::ToolsChanged {
            position: position_value,
            header_seq,
            added,
            removed,
        } => {
            let (turn, step) = position(*position_value);
            let block = |kind: &str, name: &String| json!({ "type": kind, "toolName": name });
            let content: Vec<Value> = added
                .iter()
                .map(|name| block("tool-addition", name))
                .chain(removed.iter().map(|name| block("tool-removal", name)))
                .collect();
            let mut data = json!({
                "turn": turn,
                "step": step,
                "message": {
                    "id": Uuid::new_v4().to_string(),
                    "role": "developer",
                    "content": content,
                    "source": { "kind": "tool-registry" },
                },
            });
            // The header resolves the definitions of added tools only.
            if !added.is_empty() {
                data["headerSeq"] = json!(header_seq.get());
            }
            ("developer/message".into(), data, append, None)
        }
        TurnEvent::AssistantMessage(message) => {
            let (turn, step) = position(message.position);
            let mut source = Map::new();
            source.insert("kind".into(), "model".into());
            source.insert("provider".into(), message.route.provider.clone().into());
            source.insert("model".into(), message.route.model.clone().into());
            if let Some(replay) = &message.replay_state {
                source.insert(
                    "replayState".into(),
                    dsh_prelude::serde_json::to_value(replay).map_err(|error| {
                        failure("REPLAY_SERIALIZATION_FAILED", error.to_string())
                    })?,
                );
            }
            let mut data = Map::new();
            data.insert("turn".into(), turn.into());
            data.insert("step".into(), step.into());
            data.insert(
                "message".into(),
                json!({
                    "id": Uuid::new_v4().to_string(),
                    "role": "assistant",
                    "content": dsh_prelude::serde_json::to_value(&message.blocks).map_err(|error| failure("ASSISTANT_CONTENT_SERIALIZATION_FAILED", error.to_string()))?,
                    "source": Value::Object(source),
                }),
            );
            data.insert("stream".into(), compact_stream(&message.stream)?.into());
            if let Some(usage) = &message.usage {
                data.insert(
                    "usage".into(),
                    dsh_prelude::serde_json::to_value(usage).map_err(|error| {
                        failure("USAGE_SERIALIZATION_FAILED", error.to_string())
                    })?,
                );
            }
            if message.interrupted {
                data.insert("interrupted".into(), true.into());
            }
            (
                "assistant/message".into(),
                Value::Object(data),
                append,
                None,
            )
        }
        TurnEvent::AssistantAttempt {
            position: position_value,
            stream,
        } => {
            let (turn, step) = position(*position_value);
            (
                "assistant/attempt".into(),
                json!({ "turn": turn, "step": step, "stream": compact_stream(stream)? }),
                None,
                None,
            )
        }
        TurnEvent::ToolCall {
            position: position_value,
            call,
        } => {
            let (turn, step) = position(*position_value);
            (
                "tool/call".into(),
                json!({
                    "turn": turn,
                    "step": step,
                    "callId": call.id.as_str(),
                    "name": call.name,
                    "arguments": call.arguments,
                }),
                None,
                None,
            )
        }
        TurnEvent::LlmRetry(data) => (
            "llm/retry".into(),
            dsh_prelude::serde_json::to_value(data)
                .map_err(|error| failure("RETRY_SERIALIZATION_FAILED", error.to_string()))?,
            None,
            None,
        ),
        TurnEvent::LlmRetryStarted(data) => (
            "llm/retry-started".into(),
            dsh_prelude::serde_json::to_value(data)
                .map_err(|error| failure("RETRY_SERIALIZATION_FAILED", error.to_string()))?,
            None,
            None,
        ),
        TurnEvent::ToolResult {
            position: position_value,
            call_id,
            call_seq,
            result,
        } => (
            "tool/result".into(),
            tool_result_payload(*position_value, call_id.as_str(), result, next_seq)?,
            append,
            call_seq.map(|seq| json!([seq.get()])),
        ),
    })
}

fn parse_route(config: &Value) -> Result<ModelRoute, String> {
    Ok(ModelRoute {
        provider: config
            .get("provider")
            .and_then(Value::as_str)
            .ok_or("request/header config.provider must be a string")?
            .to_owned(),
        model: config
            .get("model")
            .and_then(Value::as_str)
            .ok_or("request/header config.model must be a string")?
            .to_owned(),
        reasoning_effort: config
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned),
        max_tokens: config.get("maxTokens").and_then(Value::as_u64),
    })
}

type TurnErrorObserver = Box<dyn Fn(u64, &TurnError) + Send + Sync>;

/// Process-local assistant-frame fanout for a production `TurnSession`.
#[derive(Default)]
pub struct AssistantFrameHub {
    observers: Mutex<Vec<Box<dyn Fn(AssistantFrame) + Send + Sync>>>,
    errors: Mutex<Vec<String>>,
    error_observers: Mutex<Vec<TurnErrorObserver>>,
}

impl AssistantFrameHub {
    pub fn observe(&self, observer: impl Fn(AssistantFrame) + Send + Sync + 'static) {
        self.observers
            .lock()
            .expect("assistant frame observers poisoned")
            .push(Box::new(observer));
    }

    /// Subscribe to failed Turns, given the Turn's number and its error.
    pub fn observe_errors(&self, observer: impl Fn(u64, &TurnError) + Send + Sync + 'static) {
        self.error_observers
            .lock()
            .expect("turn error observers poisoned")
            .push(Box::new(observer));
    }

    pub fn turn_errors(&self) -> Vec<String> {
        self.errors
            .lock()
            .expect("assistant turn errors poisoned")
            .clone()
    }

    fn publish(&self, frame: AssistantFrame) {
        for observer in self
            .observers
            .lock()
            .expect("assistant frame observers poisoned")
            .iter()
        {
            observer(frame.clone());
        }
    }

    fn report(&self, turn: u64, error: &TurnError) {
        self.errors
            .lock()
            .expect("assistant turn errors poisoned")
            .push(format!("turn {turn}: {error}"));
        for observer in self
            .error_observers
            .lock()
            .expect("turn error observers poisoned")
            .iter()
        {
            observer(turn, error);
        }
    }
}

type Deferred<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send>>;
/// A provider may reject replay or supply a cancellable wait before ordinary backoff.
pub enum ProviderRecovery {
    Delegate,
    Stop,
    Scheduled {
        delay_ms: u64,
        wait: Deferred<bool>,
        /// What the transcript says instead of the failure.
        reason: Option<String>,
        attempt: u64,
        limit: u64,
    },
}
/// The failed request a provider may recover.
pub struct RecoveryRequest {
    pub provider: String,
    pub code: String,
    pub session: String,
    pub turn: u64,
    pub step: u64,
}
type RecoveryHook = Arc<dyn Fn(RecoveryRequest) -> Deferred<ProviderRecovery> + Send + Sync>;

/// Production request-error recovery delegated to the oracle llm-retry executor.
struct DurableRequestRetryListener {
    agent: Arc<Agent>,
    recovery: Option<RecoveryHook>,
    executor: dsh_llm_llm_retry::LlmRetryExecutor,
}

#[async_trait]
impl RequestErrorListener for DurableRequestRetryListener {
    async fn call(
        &self,
        input: RequestErrorHookInput,
        next: RequestErrorNext,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        if let Some(recover) = &self.recovery {
            let decision = tokio::select! {
                biased;
                _ = input.signal.cancelled() => return Ok(None),
                result = recover(RecoveryRequest {
                    provider: input.provider.clone(),
                    code: input.failure.code.clone(),
                    session: self.agent.session().id().to_string(),
                    turn: input.position.turn,
                    step: input.position.step,
                }) => result,
            };
            match decision {
                ProviderRecovery::Stop => return Ok(None),
                ProviderRecovery::Delegate => (),
                ProviderRecovery::Scheduled { delay_ms, wait, reason, attempt, limit } => {
                    let id = Uuid::new_v4().to_string();
                    let position = input.position;
                    self.agent.append_event("llm/retry", json!({
                        "turn":position.turn, "step":position.step, "provider":input.provider,
                        "retryId":id, "policyKey":id, "retry":attempt, "maxRetries":limit,
                        "mode":"normal", "delayMs":delay_ms,
                        "failure":{
                            "code":input.failure.code,
                            "message":reason.as_ref().unwrap_or(&input.failure.message)
                        }
                    })).map_err(session_failure)?;
                    tokio::select! {
                        biased;
                        _ = input.signal.cancelled() => return Ok(None),
                        ready = wait => if !ready { return Ok(None); },
                    }
                    self.agent.append_event("llm/retry-started", json!({
                        "turn":position.turn, "step":position.step, "retryId":id, "retry":attempt
                    })).map_err(session_failure)?;
                    return Ok(Some(RequestErrorAction::Retry));
                }
            }
        }
        self.executor.recover(input, next.run()).await
    }
}

#[async_trait]
pub trait PreStepListener: Send + Sync {
    async fn call(
        &self,
        input: PreStepHookInput,
        next: PreStepNext,
    ) -> Result<PreStepDecision, Failure>;
}

pub struct PreStepNext {
    listeners: Vec<Arc<dyn PreStepListener>>,
    index: usize,
    input: PreStepHookInput,
    fallback: Vec<LoopMessage>,
}

impl PreStepNext {
    pub async fn run(self) -> Result<PreStepDecision, Failure> {
        if let Some(listener) = self.listeners.get(self.index).cloned() {
            let next = Self {
                listeners: self.listeners,
                index: self.index + 1,
                input: self.input.clone(),
                fallback: self.fallback,
            };
            return listener.call(self.input, next).await;
        }
        Ok(PreStepDecision::Enter {
            messages: self.fallback,
            starts_request_series: false,
        })
    }
}

#[async_trait]
pub trait RequestListener: Send + Sync {
    async fn call(&self, input: RequestHookInput, next: RequestNext)
    -> Result<ModelRoute, Failure>;
}

pub struct RequestNext {
    listeners: Vec<Arc<dyn RequestListener>>,
    index: usize,
    input: RequestHookInput,
    proposed: ModelRoute,
}

impl RequestNext {
    pub async fn run(self) -> Result<ModelRoute, Failure> {
        if let Some(listener) = self.listeners.get(self.index).cloned() {
            let next = Self {
                listeners: self.listeners,
                index: self.index + 1,
                input: self.input.clone(),
                proposed: self.proposed,
            };
            return listener.call(self.input, next).await;
        }
        Ok(self.proposed)
    }
}

#[async_trait]
pub trait RequestErrorListener: Send + Sync {
    async fn call(
        &self,
        input: RequestErrorHookInput,
        next: RequestErrorNext,
    ) -> Result<Option<RequestErrorAction>, Failure>;
}

pub struct RequestErrorNext {
    listeners: Vec<Arc<dyn RequestErrorListener>>,
    index: usize,
    input: RequestErrorHookInput,
}

impl RequestErrorNext {
    pub async fn run(self) -> Result<Option<RequestErrorAction>, Failure> {
        if let Some(listener) = self.listeners.get(self.index).cloned() {
            let next = Self {
                listeners: self.listeners,
                index: self.index + 1,
                input: self.input.clone(),
            };
            return listener.call(self.input, next).await;
        }
        Ok(None)
    }
}

/// Told of every finished model request; the first that asks to send it again decides.
#[async_trait]
pub trait RequestFinishListener: Send + Sync {
    async fn call(&self, input: RequestFinishHookInput) -> Result<Option<RequestFinishRetry>, Failure>;
}

/// Decides about a reply cut at an output cap that the model call had lowered.
#[async_trait]
pub trait CutReplyListener: Send + Sync {
    /// Whether to discard the reply and send its request again.
    async fn resend(&self, input: &CutReplyHookInput) -> bool;
    /// Runs before the request this listener asked for goes out again.
    async fn before_resend(&self, input: &CutReplyHookInput);
}

#[async_trait]
pub trait TurnStoppingListener: Send + Sync {
    /// A continuation listener may queue input before any turn finalizer runs.
    /// Return true only after queuing input for the current turn's next step.
    fn continue_turn(&self, _input: &TurnStoppingHookInput) -> Result<bool, Failure> {
        Ok(false)
    }

    async fn call(&self, input: TurnStoppingHookInput) -> Result<(), Failure>;
}

#[derive(Default)]
struct HookState {
    next_id: u64,
    pre_step: Vec<(u64, Option<ScopeKey>, Arc<dyn PreStepListener>)>,
    request: Vec<(u64, Option<ScopeKey>, Arc<dyn RequestListener>)>,
    request_error: Vec<(u64, Option<ScopeKey>, Arc<dyn RequestErrorListener>)>,
    cut_reply: Vec<(u64, Option<ScopeKey>, Arc<dyn CutReplyListener>)>,
    request_finish: Vec<(u64, Option<ScopeKey>, Arc<dyn RequestFinishListener>)>,
    turn_stopping: Vec<(u64, Option<ScopeKey>, Arc<dyn TurnStoppingListener>)>,
}

/// Agent-scoped orchestration dispatcher. Registration handles are RAII-owned;
/// dropping one removes exactly that listener and prevents unbounded growth.
pub struct AgentHookDispatcher {
    dispatch_scope: Option<ScopeKey>,
    graph: ScopeGraph,
    state: Arc<Mutex<HookState>>,
}

pub enum HookKind {
    PreStep,
    Request,
    RequestError,
    CutReply,
    RequestFinish,
    TurnStopping,
}

pub struct HookRegistration {
    state: Arc<Mutex<HookState>>,
    kind: HookKind,
    id: u64,
    active: AtomicBool,
}

impl HookRegistration {
    pub fn dispose(&self) -> bool {
        if self.active.swap(false, Ordering::SeqCst) {
            let mut state = self.state.lock().expect("hook registry poisoned");
            match self.kind {
                HookKind::PreStep => state.pre_step.retain(|(id, _, _)| *id != self.id),
                HookKind::Request => state.request.retain(|(id, _, _)| *id != self.id),
                HookKind::RequestError => state.request_error.retain(|(id, _, _)| *id != self.id),
                HookKind::CutReply => state.cut_reply.retain(|(id, _, _)| *id != self.id),
                HookKind::RequestFinish => state.request_finish.retain(|(id, _, _)| *id != self.id),
                HookKind::TurnStopping => state.turn_stopping.retain(|(id, _, _)| *id != self.id),
            }
            true
        } else {
            false
        }
    }
}

impl Drop for HookRegistration {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl AgentHookDispatcher {
    pub fn new(dispatch_scope: Option<ScopeKey>, graph: ScopeGraph) -> Self {
        Self {
            dispatch_scope,
            graph,
            state: Arc::new(Mutex::new(HookState::default())),
        }
    }

    pub fn register_pre_step(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<dyn PreStepListener>,
    ) -> HookRegistration {
        let mut state = self.state.lock().expect("hook registry poisoned");
        state.next_id += 1;
        let id = state.next_id;
        state.pre_step.push((id, scope, listener));
        drop(state);
        HookRegistration {
            state: self.state.clone(),
            kind: HookKind::PreStep,
            id,
            active: AtomicBool::new(true),
        }
    }

    pub fn register_request(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<dyn RequestListener>,
    ) -> HookRegistration {
        let mut state = self.state.lock().expect("hook registry poisoned");
        state.next_id += 1;
        let id = state.next_id;
        state.request.push((id, scope, listener));
        drop(state);
        HookRegistration {
            state: self.state.clone(),
            kind: HookKind::Request,
            id,
            active: AtomicBool::new(true),
        }
    }

    pub fn register_request_error(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<dyn RequestErrorListener>,
    ) -> HookRegistration {
        let mut state = self.state.lock().expect("hook registry poisoned");
        state.next_id += 1;
        let id = state.next_id;
        state.request_error.push((id, scope, listener));
        drop(state);
        HookRegistration {
            state: self.state.clone(),
            kind: HookKind::RequestError,
            id,
            active: AtomicBool::new(true),
        }
    }

    pub fn register_cut_reply(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<dyn CutReplyListener>,
    ) -> HookRegistration {
        let mut state = self.state.lock().expect("hook registry poisoned");
        state.next_id += 1;
        let id = state.next_id;
        state.cut_reply.push((id, scope, listener));
        drop(state);
        HookRegistration {
            state: self.state.clone(),
            kind: HookKind::CutReply,
            id,
            active: AtomicBool::new(true),
        }
    }

    pub fn register_request_finish(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<dyn RequestFinishListener>,
    ) -> HookRegistration {
        let mut state = self.state.lock().expect("hook registry poisoned");
        state.next_id += 1;
        let id = state.next_id;
        state.request_finish.push((id, scope, listener));
        drop(state);
        HookRegistration {
            state: self.state.clone(),
            kind: HookKind::RequestFinish,
            id,
            active: AtomicBool::new(true),
        }
    }

    pub fn register_turn_stopping(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<dyn TurnStoppingListener>,
    ) -> HookRegistration {
        let mut state = self.state.lock().expect("hook registry poisoned");
        state.next_id += 1;
        let id = state.next_id;
        state.turn_stopping.push((id, scope, listener));
        drop(state);
        HookRegistration {
            state: self.state.clone(),
            kind: HookKind::TurnStopping,
            id,
            active: AtomicBool::new(true),
        }
    }

    fn admitted<T: ?Sized>(&self, entries: &[(u64, Option<ScopeKey>, Arc<T>)]) -> Vec<Arc<T>> {
        entries
            .iter()
            .filter(|(_, scope, _)| self.graph.admits(self.dispatch_scope, *scope))
            .map(|(_, _, listener)| listener.clone())
            .collect()
    }
}

#[async_trait]
impl TurnHooks for AgentHookDispatcher {
    async fn pre_step(
        &self,
        input: PreStepHookInput,
        fallback_messages: Vec<LoopMessage>,
    ) -> Result<PreStepDecision, Failure> {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.pre_step)
        };
        PreStepNext {
            listeners,
            index: 0,
            input: input.clone(),
            fallback: fallback_messages,
        }
        .run()
        .await
    }

    async fn request(
        &self,
        input: RequestHookInput,
        proposed: ModelRoute,
    ) -> Result<ModelRoute, Failure> {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.request)
        };
        RequestNext {
            listeners,
            index: 0,
            input,
            proposed,
        }
        .run()
        .await
    }

    async fn request_error(
        &self,
        input: RequestErrorHookInput,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.request_error)
        };
        RequestErrorNext {
            listeners,
            index: 0,
            input,
        }
        .run()
        .await
    }

    async fn request_finish(
        &self,
        input: RequestFinishHookInput,
    ) -> Result<Option<RequestFinishRetry>, Failure> {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.request_finish)
        };
        for listener in listeners {
            if let Some(retry) = listener.call(input.clone()).await? {
                return Ok(Some(retry));
            }
        }
        Ok(None)
    }

    async fn resend_cut_reply(&self, input: CutReplyHookInput) -> bool {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.cut_reply)
        };
        for listener in listeners {
            if listener.resend(&input).await {
                return true;
            }
        }
        false
    }

    async fn before_resend(&self, input: CutReplyHookInput) {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.cut_reply)
        };
        for listener in listeners {
            listener.before_resend(&input).await;
        }
    }

    async fn turn_stopping(&self, input: TurnStoppingHookInput) -> Result<(), Failure> {
        let listeners = {
            let state = self.state.lock().expect("hook registry poisoned");
            self.admitted(&state.turn_stopping)
        };
        for listener in &listeners {
            if listener.continue_turn(&input)? {
                return Ok(());
            }
        }
        for listener in listeners {
            listener.call(input.clone()).await?;
        }
        Ok(())
    }
}

/// How much of one Session's log the JavaScript worker has mirrored, and for
/// which worker generation. A restarted worker starts with an empty mirror, so
/// a cursor from another generation counts as zero.
#[derive(Default)]
pub(super) struct JsSessionCursor(Mutex<(u64, usize)>);

impl JsSessionCursor {
    /// First event index the worker's mirror is missing for `generation`.
    fn start(&self, generation: u64, events: usize) -> usize {
        let (mirrored_generation, mirrored) = *self.0.lock().expect("js session cursor poisoned");
        if mirrored_generation == generation {
            mirrored.min(events)
        } else {
            0
        }
    }

    pub(super) fn suffix(
        &self,
        agent: &Agent,
        events: &[EventEnvelope],
        generation: u64,
    ) -> Result<JsSessionSuffix, Failure> {
        let start = self.start(generation, events.len());
        Self::suffix_of(agent, &events[start..], generation)
    }

    /// The unmirrored suffix for `generation`, copied from the log's tail
    /// only, with the log length it brings the mirror to.
    pub(super) fn tail(&self, agent: &Agent, generation: u64) -> Result<(JsSessionSuffix, usize), Failure> {
        let start = self.start(generation, agent.event_count());
        let events = agent.events_from(start);
        let end = start + events.len();
        Ok((Self::suffix_of(agent, &events, generation)?, end))
    }

    fn suffix_of(agent: &Agent, unmirrored: &[EventEnvelope], generation: u64) -> Result<JsSessionSuffix, Failure> {
        let session_events = unmirrored
            .iter()
            .map(dsh_prelude::serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| {
                failure(
                    "JS_PRE_STEP_SERIALIZATION_FAILED",
                    format!("failed to serialize session event mirror suffix: {error}"),
                )
            })?;
        let header = agent.header();
        Ok(JsSessionSuffix {
            session_cwd: header.cwd,
            parent_session_id: header.parent_session.map(|id| id.to_string()),
            delegation_depth: header.delegation_depth,
            session_events,
            inherited_event_count: Some(agent.inherited_event_count().get()),
            worker_generation: Some(generation),
        })
    }

    pub(super) fn sent(&self, generation: u64, events: usize) {
        *self.0.lock().expect("js session cursor poisoned") = (generation, events);
    }
}

impl dsh_core_tools::units::u022a::js_mirror::WorkerLogTail for JsSessionCursor {
    fn unmirrored(&self, agent: &Agent, generation: u64) -> Option<(Vec<dsh_prelude::serde_json::Value>, usize)> {
        let (suffix, end) = self.tail(agent, generation).ok()?;
        Some((suffix.session_events, end))
    }

    fn mirrored(&self, generation: u64, end: usize) {
        self.sent(generation, end);
    }
}

/// Whether a bridge call failed only because the worker restarted after its
/// session suffix was computed; the caller recomputes it once.
pub(super) fn worker_restarted(error: &JsBridgeError) -> bool {
    matches!(error, JsBridgeError::WorkerRestarted { .. })
}

/// Native waterfall adapter for oracle `agent/pre-step` listeners captured in
/// the JavaScript compatibility worker. The worker is a listener host only:
/// durable writes, fallback construction, and final decision validation stay
/// in the native loop. The mirrored event suffix is reconciled by sequence;
/// per-composer state is one cursor, not an unbounded duplicate cache.
struct JsPreStepBridgeListener {
    bridge: Arc<dyn JsBridge>,
    agent: Arc<Agent>,
    session: Arc<LiveAgentTurnSession>,
    preset_registry: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
    mirror: Arc<JsSessionCursor>,
}

#[async_trait]
impl PreStepListener for JsPreStepBridgeListener {
    async fn call(
        &self,
        input: PreStepHookInput,
        next: PreStepNext,
    ) -> Result<PreStepDecision, Failure> {
        let downstream = next.run().await?;
        let PreStepDecision::Enter {
            messages: fallback_messages,
            starts_request_series,
        } = downstream
        else {
            return Ok(PreStepDecision::Reject);
        };
        let events = self.agent.events();
        let model_selection = dsh_prelude::serde_json::to_value(&input.model_selection).map_err(
            |error| {
                failure(
                    "JS_PRE_STEP_SERIALIZATION_FAILED",
                    format!("failed to serialize model selection: {error}"),
                )
            },
        )?;
        let messages: Vec<Value> = input.messages.iter().map(canonical_loop_message).collect();
        let fallback: Vec<Value> = fallback_messages
            .iter()
            .map(canonical_loop_message)
            .collect();
        let mut retried = false;
        let (generation, outcome) = loop {
            let generation = self.bridge.worker_generation();
            let invocation = self.invocation(
                &events,
                generation,
                input.position,
                model_selection.clone(),
                messages.clone(),
                fallback.clone(),
                false,
            )?;
            match self
                .bridge
                .invoke_agent_pre_step(invocation, Arc::new(PreStepSessionHost))
                .await
            {
                Ok(outcome) => break (generation, outcome),
                Err(error) if worker_restarted(&error) && !retried => retried = true,
                Err(error) => return Err(super::js_hooks::hook_failure("agent/pre-step", error)),
            }
        };
        self.mirror.sent(generation, events.len());
        let decision = outcome.decision;
        match decision.get("kind").and_then(Value::as_str) {
            Some("reject") => Ok(PreStepDecision::Reject),
            Some("enter") => {
                let messages = decision
                    .get("messages")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        failure(
                            "JS_PRE_STEP_INVALID_DECISION",
                            "enter decision has no messages array",
                        )
                    })?
                    .iter()
                    .map(loop_message_from_user)
                    .collect::<Result<Vec<_>, _>>()?;
                self.session
                    .merge_worker_prompt(
                        outcome.prompt_sections,
                        outcome.runtime_contexts,
                        outcome.runtime_context_suppressed,
                    )?;
                Ok(PreStepDecision::Enter {
                    messages,
                    starts_request_series: decision
                        .get("startsRequestSeries")
                        .and_then(Value::as_bool)
                        .unwrap_or(starts_request_series),
                })
            }
            other => Err(failure(
                "JS_PRE_STEP_INVALID_DECISION",
                format!("agent pre-step waterfall returned invalid kind {other:?}"),
            )),
        }
    }
}

impl JsPreStepBridgeListener {
    /// Build one worker invocation carrying the unmirrored session-event suffix.
    #[allow(clippy::too_many_arguments)]
    fn invocation(
        &self,
        events: &[EventEnvelope],
        generation: u64,
        position: StepPosition,
        model_selection: Value,
        messages: Vec<Value>,
        fallback_messages: Vec<Value>,
        runtime_context_only: bool,
    ) -> Result<JsPreStepInvocation, Failure> {
        let suffix = self.mirror.suffix(&self.agent, events, generation)?;
        Ok(JsPreStepInvocation {
            agent_id: self.agent.id().as_str().to_owned(),
            scope_key: self.agent.scope_key().id().to_string(),
            session_cwd: suffix.session_cwd,
            parent_session_id: suffix.parent_session_id,
            delegation_depth: suffix.delegation_depth,
            next_step_inbox: self
                .agent
                .inbox_state()
                .next_step
                .into_iter()
                .map(UserMessage::into_value)
                .collect(),
            turn: position.turn,
            step: position.step,
            model_selection,
            messages,
            fallback_messages,
            session_events: suffix.session_events,
            inherited_event_count: suffix.inherited_event_count,
            routing_key: self.preset_registry.as_ref().and_then(|registry| {
                registry.generation_key_for_scope(self.agent.scope_key().id())
            }),
            runtime_context_only,
            native_prompt: self.session.native_prompt(),
            worker_generation: suffix.worker_generation,
        })
    }

    /// Re-project the bridged runtime-context snapshot for one request retry.
    /// A compaction between attempts shadows the retained snapshot, so the
    /// worker returns a fresh message; otherwise it returns none.
    async fn retry_runtime_context(
        &self,
        position: StepPosition,
    ) -> Result<Vec<LoopMessage>, Failure> {
        let Some(selection) = self.agent.request_header_config() else {
            return Ok(Vec::new());
        };
        let events = self.agent.events();
        let mut retried = false;
        let (generation, outcome) = loop {
            let generation = self.bridge.worker_generation();
            let invocation = self.invocation(
                &events,
                generation,
                position,
                selection.clone(),
                Vec::new(),
                Vec::new(),
                true,
            )?;
            match self
                .bridge
                .invoke_agent_pre_step(invocation, Arc::new(PreStepSessionHost))
                .await
            {
                Ok(outcome) => break (generation, outcome),
                Err(error) if worker_restarted(&error) && !retried => retried = true,
                Err(error) => return Err(super::js_hooks::hook_failure("agent/pre-step", error)),
            }
        };
        self.mirror.sent(generation, events.len());
        outcome
            .decision
            .get("messages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|message| {
                message
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    == Some("runtime-context")
            })
            .map(loop_message_from_user)
            .collect()
    }
}

/// A step's listeners reach the live Agent through the worker's own services.
struct PreStepSessionHost;

#[async_trait]
impl JsToolInvocationHost for PreStepSessionHost {
    async fn invoke_service(&self, service: &str, method: &str, _: Value) -> Result<Value, String> {
        Err(format!("{service}.{method} is not available to agent/pre-step listeners"))
    }
}

/// Runtime context the selected provider adds to an Agent's prompt, or the
/// reason it cannot serve the selection.
pub type ProviderContext = Arc<
    dyn Fn(
            &Agent,
            &dsh_core_agent::units::u031b::ModelSelection,
        ) -> Result<Vec<dsh_core_system_prompt::units::u042a::AssembledContext>, Failure>
        + Send
        + Sync,
>;

/// Production commit/projection boundary over the exact live Agent session log.
pub struct LiveAgentTurnSession {
    agent: Arc<Agent>,
    frames: Arc<AssistantFrameHub>,
    system_prompt: Arc<SystemPrompt>,
    provider_context: Option<ProviderContext>,
    js_runtime_context: bool,
    js_retry: Mutex<Option<Weak<JsPreStepBridgeListener>>>,
    prompt_capture: Mutex<Option<PromptCapture>>,
    workspace_changes: Option<Arc<WorkspaceChangesRegistry>>,
    /// The running Turn's stop signal, so waits inside commits end on Stop.
    turn_signal: Mutex<Option<Cancellation>>,
    served: Option<Arc<Served>>,
    preset_registry: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
}

struct PromptCapture {
    sections: Vec<RenderedSection>,
    /// Every Host runtime context by name, empty ones included.
    contexts: Vec<JsPromptContext>,
    /// The nonempty runtime contexts after plugins added theirs.
    presented: Option<Vec<JsPromptContext>>,
    /// Only required runtime contexts belong in this prompt.
    runtime_context_suppressed: bool,
}

impl PromptCapture {
    fn of(assembly: &PromptAssembly) -> Result<Self, Failure> {
        let mut texts: HashMap<String, String> = runtime_sections(assembly)?
            .into_iter()
            .map(|section| (section.name, section.text))
            .collect();
        Ok(Self {
            sections: rendered_sections(assembly)?,
            contexts: assembly
                .contexts
                .iter()
                .map(|context| JsPromptContext {
                    name: context.name.clone(),
                    text: texts.remove(&context.name).unwrap_or_default(),
                    interpolate: false,
                    required: context.required == Some(true),
                })
                .collect(),
            presented: None,
            runtime_context_suppressed: assembly.runtime_context_suppressed,
        })
    }

    fn native_prompt(&self) -> JsNativePrompt {
        JsNativePrompt {
            sections: self.sections.iter().map(assembled_section).collect(),
            contexts: self.contexts.clone(),
            runtime_context_suppressed: self.runtime_context_suppressed,
        }
    }

    /// The runtime contexts of a request whose Host contexts now read
    /// `current`: what plugins presented, or, when a Host context changed
    /// since, the current Host contexts followed by the plugins' own. With
    /// contexts suppressed, one that was not presented stays out.
    fn runtime(&self, current: Vec<RuntimeSnapshotSection>) -> Vec<RuntimeSnapshotSection> {
        let Some(presented) = &self.presented else {
            return current;
        };
        let unchanged = self
            .contexts
            .iter()
            .filter(|context| !context.text.is_empty())
            .map(|context| (&context.name, &context.text))
            .eq(current.iter().map(|section| (&section.name, &section.text)));
        let plugins = presented
            .iter()
            .filter(|context| {
                unchanged || !self.contexts.iter().any(|native| native.name == context.name)
            })
            .map(|context| RuntimeSnapshotSection {
                name: context.name.clone(),
                text: context.text.clone(),
            });
        if unchanged {
            plugins.collect()
        } else {
            current
                .into_iter()
                .filter(|section| {
                    !self.runtime_context_suppressed
                        || presented.iter().any(|context| context.name == section.name)
                })
                .chain(plugins)
                .collect()
        }
    }
}

/// A rendered section in the plugin API's assembled-section form.
fn assembled_section(section: &RenderedSection) -> Value {
    let (text, replacement, retire) = match section {
        RenderedSection::Active { text, replacement, .. } => (text, replacement.clone(), None),
        RenderedSection::Retired { notice, .. } => (notice, None, Some(true)),
    };
    json!(AssembledSection {
        name: section.name().to_owned(),
        order: section.order(),
        text: text.clone(),
        interpolate: Some(false),
        complete: section.is_complete().then_some(true),
        replacement,
        retire,
    })
}

impl LiveAgentTurnSession {
    pub fn new(agent: Arc<Agent>, frames: Arc<AssistantFrameHub>) -> Self {
        Self::with_system_prompt(agent, frames, Arc::new(SystemPrompt::new()))
    }

    pub fn with_system_prompt(
        agent: Arc<Agent>,
        frames: Arc<AssistantFrameHub>,
        system_prompt: Arc<SystemPrompt>,
    ) -> Self {
        Self {
            agent,
            frames,
            system_prompt,
            provider_context: None,
            js_runtime_context: false,
            js_retry: Mutex::new(None),
            prompt_capture: Mutex::new(None),
            workspace_changes: None,
            turn_signal: Mutex::new(None),
            served: None,
            preset_registry: None,
        }
    }

    fn native_runtime_sections(
        &self,
        assembly: &PromptAssembly,
    ) -> Result<Option<Vec<RuntimeSnapshotSection>>, Failure> {
        let sections = runtime_sections(assembly)?;
        let capture = self
            .prompt_capture
            .lock()
            .expect("prompt capture lock poisoned");
        let presented = capture.as_ref().is_some_and(|capture| capture.presented.is_some());
        let sections = match capture.as_ref() {
            Some(capture) => capture.runtime(sections),
            None => sections,
        };
        Ok((presented || !self.js_runtime_context || !sections.is_empty()).then_some(sections))
    }

    fn native_prompt(&self) -> Option<JsNativePrompt> {
        self.prompt_capture
            .lock()
            .expect("prompt capture lock poisoned")
            .as_ref()
            .map(PromptCapture::native_prompt)
    }

    /// Take the prompt plugins presented. Without `contexts` the worker saw
    /// none of the Host's contributions and `sections` are only its own.
    fn merge_worker_prompt(
        &self,
        sections: Vec<Value>,
        contexts: Option<Vec<JsPromptContext>>,
        runtime_context_suppressed: bool,
    ) -> Result<(), Failure> {
        if sections.is_empty() && contexts.is_none() {
            return Ok(());
        }
        let mut capture = self
            .prompt_capture
            .lock()
            .expect("prompt capture lock poisoned");
        let Some(capture) = capture.as_mut() else {
            return Err(failure(
                "SYSTEM_PROMPT_ASSEMBLY_FAILED",
                "missing native prompt capture",
            ));
        };
        let presented = contexts.is_some();
        capture.presented = contexts;
        capture.runtime_context_suppressed |= runtime_context_suppressed;
        if !presented && capture.sections.iter().any(RenderedSection::is_complete) {
            return Ok(());
        }
        let assembly = PromptAssembly {
            sections: sections
                .into_iter()
                .map(dsh_prelude::serde_json::from_value::<AssembledSection>)
                .collect::<Result<_, _>>()
                .map_err(|error| failure("SYSTEM_PROMPT_ASSEMBLY_FAILED", error.to_string()))?,
            contexts: Vec::new(),
            variables: Default::default(),
            runtime_context_suppressed: false,
        };
        let mut worker = rendered_sections(&assembly)?;
        if presented {
            capture.sections = worker;
            return Ok(());
        }
        worker.retain(|section| {
            !capture
                .sections
                .iter()
                .any(|native| native.name() == section.name())
        });
        let complete = worker
            .iter()
            .filter(|section| section.is_complete())
            .count();
        match complete {
            0 => capture.sections.extend(worker),
            1 => {
                capture.sections = worker
                    .into_iter()
                    .filter(RenderedSection::is_complete)
                    .collect();
            }
            _ => {
                return Err(failure(
                    "SYSTEM_PROMPT_ASSEMBLY_FAILED",
                    "multiple complete prompt sections",
                ));
            }
        }
        sort_sections(&mut capture.sections);
        Ok(())
    }
}

fn rendered_sections(assembly: &PromptAssembly) -> Result<Vec<RenderedSection>, Failure> {
    assembly
        .sections
        .iter()
        .map(|section| {
            let text = if section.interpolate == Some(false) {
                section.text.clone()
            } else {
                interpolate_prompt_text(
                    &section.text,
                    &section.name,
                    &assembly.variables,
                    "section",
                )
                .map_err(|error| failure("SYSTEM_PROMPT_ASSEMBLY_FAILED", error))?
            };
            if section.retire == Some(true) {
                Ok(RenderedSection::Retired {
                    name: section.name.clone(),
                    order: section.order,
                    notice: text.trim().to_owned(),
                    complete: section.complete == Some(true),
                })
            } else {
                Ok(RenderedSection::Active {
                    name: section.name.clone(),
                    order: section.order,
                    text: text.trim().to_owned(),
                    replacement: section
                        .replacement
                        .as_deref()
                        .map(str::trim)
                        .filter(|notice| !notice.is_empty())
                        .map(str::to_owned),
                    complete: section.complete == Some(true),
                })
            }
        })
        .collect()
}

fn runtime_sections(assembly: &PromptAssembly) -> Result<Vec<RuntimeSnapshotSection>, Failure> {
    render_context_sections(assembly)
        .map_err(|error| failure("SYSTEM_PROMPT_ASSEMBLY_FAILED", error))
        .map(|sections| {
            sections
                .into_iter()
                .map(|section| RuntimeSnapshotSection {
                    name: section.name,
                    text: section.text,
                })
                .collect()
        })
}

fn runtime_context_message(
    projected: &dsh_core_agent_loop::units::u029a::ProjectedReminder,
) -> LoopMessage {
    LoopMessage {
        role: MessageRole::User,
        content: json!([{ "type": "text", "text": projected.text }]),
        id: Some(Uuid::new_v4().to_string()),
        source: Some(json!({
            "kind": "runtime-context",
            "form": "snapshot",
            "sections": projected.sections,
        })),
        name: None,
    }
}

fn restore_runtime_projection(agent: &Agent) -> Result<RuntimeContextProjection, Failure> {
    let visible = agent
        .session()
        .surface_nodes()
        .map_err(|error| failure("INVALID_SESSION_HISTORY", error.to_string()))?
        .into_iter()
        .map(|seq| seq.get())
        .collect::<std::collections::HashSet<_>>();
    let events = agent.events();
    let owned = events.iter().rev().filter_map(|event| {
        if event.kind != "user/message" {
            return None;
        }
        let source = event
            .data
            .get("message")
            .unwrap_or(&event.data)
            .get("source")?;
        if source.get("kind").and_then(Value::as_str) != Some("runtime-context") {
            return None;
        }
        let sections = source
            .get("sections")
            .cloned()
            .map(dsh_prelude::serde_json::from_value::<Vec<RuntimeSnapshotSection>>)
            .transpose()
            .ok()
            .flatten();
        Some((event.seq.get(), sections))
    });
    Ok(RuntimeContextProjection::restore(owned, |seq| {
        visible.contains(&seq)
    }))
}

fn projected_runtime_context(
    agent: &Agent,
    sections: &[RuntimeSnapshotSection],
) -> Result<Option<dsh_core_agent_loop::units::u029a::ProjectedReminder>, Failure> {
    Ok(restore_runtime_projection(agent)?.project(sections))
}

fn parse_system_draft(message: &Value) -> Option<SystemMessageDraft> {
    let source = message.get("source")?;
    if source.get("kind").and_then(Value::as_str) != Some("system-prompt") {
        return None;
    }
    let content = message
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| {
                    if block.get("type").and_then(Value::as_str) == Some("text") {
                        block.get("text").and_then(Value::as_str).map(str::to_owned)
                    } else {
                        block.as_str().map(str::to_owned)
                    }
                })
                .collect::<Vec<_>>()
        })?;
    let sections = source
        .get("sections")
        .cloned()
        .map(dsh_prelude::serde_json::from_value::<Vec<SystemPromptSectionState>>)
        .transpose()
        .ok()
        .flatten()
        .unwrap_or_default();
    Some(SystemMessageDraft {
        content,
        sections,
        complete: source.get("complete").and_then(Value::as_bool) == Some(true),
        reset: source.get("reset").and_then(Value::as_bool) == Some(true),
    })
}

fn section_admissions(agent: &Agent) -> SectionAdmissions {
    let mut state = SectionAdmissions::default();
    for event in agent.events() {
        let draft = if event.kind == "system/message" {
            event.data.get("message").and_then(parse_system_draft)
        } else {
            None
        };
        state = fold_section_admissions(&state, &event.kind, draft.as_ref());
    }
    state
}

fn system_draft_message(draft: &SystemMessageDraft) -> Value {
    let mut source = Map::new();
    source.insert("kind".into(), "system-prompt".into());
    if draft.complete {
        source.insert("complete".into(), true.into());
    }
    if draft.reset {
        source.insert("reset".into(), true.into());
    }
    source.insert(
        "sections".into(),
        dsh_prelude::serde_json::to_value(&draft.sections).unwrap_or(Value::Null),
    );
    json!({
        "id": Uuid::new_v4().to_string(),
        "role": "system",
        "content": draft.content.iter().map(|text| json!({ "type": "text", "text": text })).collect::<Vec<_>>(),
        "source": Value::Object(source),
    })
}

impl LiveAgentTurnSession {
    fn program_answers(&self) -> bool {
        self.served.as_ref().is_some_and(|served| served.answers(&self.agent))
    }

    fn progress_updates_enabled(&self) -> bool {
        if self.program_answers() || self.agent.is_subagent() {
            return false;
        }
        let preset = self.preset_registry.as_ref()
            .and_then(|registry| registry.composed_preset_for_scope(self.agent.scope_key().id()))
            .or_else(|| self.agent.header().agent_preset);
        if matches!(preset.as_deref(), Some("chat" | "minimal")) {
            return false;
        }
        self.prompt_capture.lock().expect("prompt capture lock poisoned").as_ref().is_some_and(|capture| {
            capture.sections.iter().any(|section| matches!(section,
                RenderedSection::Active { name, text, .. } if name == "behavior:progress-updates" && !text.is_empty()))
        })
    }

    fn assemble_prompt(&self) -> Result<PromptAssembly, Failure> {
        let mut assembly = self
            .system_prompt
            .assemble(Some(self.agent.scope_key()))
            .map_err(|error| failure("SYSTEM_PROMPT_ASSEMBLY_FAILED", error.to_string()))?;
        if let Some(selection) = self.agent.model_current() {
            if let Some(read) = &self.provider_context {
                let provided = read(&self.agent, &selection)?;
                let suppressed = assembly.runtime_context_suppressed;
                assembly.contexts.extend(
                    provided.into_iter().filter(|context| !suppressed || context.required == Some(true)),
                );
            }
            assembly
                .variables
                .entry("provider".into())
                .or_insert(Some(selection.provider));
            assembly
                .variables
                .entry("model".into())
                .or_insert(Some(selection.model));
        }
        Ok(assembly)
    }

    fn commit_system_draft(
        &self,
        position: StepPosition,
        draft: &SystemMessageDraft,
        surface_op: Value,
        source_event_seqs: Option<Value>,
    ) -> Result<(), Failure> {
        let (turn, step) = (position.turn, position.step);
        self.agent
            .append_surface_event(
                "system/message",
                json!({
                    "turn": turn,
                    "step": step,
                    "message": system_draft_message(draft),
                }),
                surface_op,
                source_event_seqs,
            )
            .map_err(session_failure)?;
        Ok(())
    }

    fn admit_system_updates(
        &self,
        position: StepPosition,
        sections: &[RenderedSection],
        retry: bool,
    ) -> Result<(), Failure> {
        let state = section_admissions(&self.agent);
        if retry && !state.needs_rebuild {
            return Ok(());
        }
        let admission = assemble_system_admission(&state, sections)
            .map_err(|error| failure("SYSTEM_PROMPT_ASSEMBLY_FAILED", error.to_string()))?;
        match admission {
            SystemAdmission::Append(drafts) => {
                let surface_empty = self
                    .agent
                    .session()
                    .surface_nodes()
                    .map_err(|error| failure("INVALID_SESSION_HISTORY", error.to_string()))?
                    .is_empty();
                let mut drafts = drafts;
                if drafts.is_empty() && surface_empty {
                    drafts.push(SystemMessageDraft {
                        content: Vec::new(),
                        sections: Vec::new(),
                        complete: false,
                        reset: false,
                    });
                }
                for draft in drafts {
                    self.commit_system_draft(position, &draft, json!("append"), None)?;
                }
            }
            SystemAdmission::Rebuild(draft) => {
                let systems = self
                    .agent
                    .session()
                    .system_surface_nodes()
                    .map_err(|error| failure("INVALID_SESSION_HISTORY", error.to_string()))?;
                let mut iter = systems.iter();
                let head = iter.next().copied();
                for node in iter {
                    if node.is_empty {
                        continue;
                    }
                    let seq = node.seq.get();
                    let empty = SystemMessageDraft {
                        content: Vec::new(),
                        sections: Vec::new(),
                        complete: false,
                        reset: false,
                    };
                    self.commit_system_draft(
                        position,
                        &empty,
                        json!({ "op": "replace", "startSeq": seq, "endSeq": seq }),
                        Some(json!([seq])),
                    )?;
                }
                if let Some(head) = head {
                    let seq = head.seq.get();
                    self.commit_system_draft(
                        position,
                        &draft,
                        json!({ "op": "replace", "startSeq": seq, "endSeq": seq }),
                        Some(json!([seq])),
                    )?;
                } else {
                    self.commit_system_draft(position, &draft, json!("append"), None)?;
                }
            }
        }
        Ok(())
    }
}

/// The model the agent runs on now.
fn selected_route(agent: &Agent) -> Option<ModelRoute> {
    let selection = agent.model_current()?;
    Some(ModelRoute {
        provider: selection.provider,
        model: selection.model,
        reasoning_effort: selection.reasoning_effort,
        max_tokens: agent.options().max_tokens,
    })
}

#[async_trait]
impl TurnSession for LiveAgentTurnSession {
    fn step_refusal(&self) -> Option<Failure> {
        self.agent.model_current().is_none().then(|| {
            failure(
                "UNKNOWN",
                format!(
                    "agent \"{}\" has no provider/model: set AgentOptions.provider and AgentOptions.model or record a model selection",
                    self.agent.id()
                ),
            )
        })
    }

    async fn return_claimed_input(&self) -> Result<(), Failure> {
        self.agent.return_claim().map_err(session_failure)?;
        // Stop may keep human input, but a continuation cannot reopen work.
        let inbox = self.agent.inbox_state();
        for message in inbox.next_step.iter().chain(&inbox.next_turn) {
            if progress::is_continuation(message.as_value()) {
                self.agent.remove_inbox_message(message.id()).map_err(session_failure)?;
            }
        }
        Ok(())
    }

    fn step_route(&self, previous: &ModelRoute) -> ModelRoute {
        selected_route(&self.agent).unwrap_or_else(|| previous.clone())
    }

    async fn record_request_context(
        &self,
        route: &ModelRoute,
        context_window: Option<u64>,
        system_prompt_in_history: bool,
    ) -> Result<(), Failure> {
        let context = RequestContext {
            provider: route.provider.clone(),
            model: route.model.clone(),
            context_window,
            system_prompt_update: system_prompt_in_history
                .then_some(dsh_core_session::units::u023b::SystemPromptUpdate::InHistory),
        };
        let session = self.agent.session();
        if session.request_context().map_err(session_failure)?.as_ref() == Some(&context) {
            return Ok(());
        }
        self.agent
            .append_event("request/context", json!(context))
            .map_err(session_failure)?;
        Ok(())
    }

    async fn commit(&self, event: TurnEvent) -> Result<SessionSeq, Failure> {
        // LiveSession validates a dense, zero-based sequence on load and append.
        let next_seq = self.agent.session().len() as u64;
        let (kind, data, surface_op, source_event_seqs) = event_payload(&event, next_seq)?;
        let committed = if surface_op.is_some() {
            self.agent.append_surface_event(
                &kind,
                data,
                surface_op.expect("checked"),
                source_event_seqs,
            )
        } else {
            self.agent.append_event(&kind, data)
        }
        .map_err(session_failure)?;
        if matches!(event, TurnEvent::StepStart(_) | TurnEvent::TurnEnd { .. }) {
            self.agent.settle_claim();
        }
        if matches!(event, TurnEvent::TurnStart { .. })
            && let Some(changes) = &self.workspace_changes
        {
            let started = std::time::Instant::now();
            let signal = self.turn_signal.lock().expect("turn signal lock poisoned").clone();
            let session_id = self.agent.id().to_string();
            let settle = changes.settle_session(&session_id);
            match signal {
                // Stop ends the Turn even while the folder snapshot is running.
                Some(signal) => tokio::select! {
                    biased;
                    _ = signal.cancelled() => {}
                    () = settle => {}
                },
                None => settle.await,
            }
            let elapsed = started.elapsed();
            if elapsed >= std::time::Duration::from_secs(2) {
                eprintln!(
                    "[agent] session \"{}\": turn start folder snapshot took {} ms",
                    self.agent.id(),
                    elapsed.as_millis()
                );
            }
        }
        Ok(committed.seq)
    }

    async fn current_header(&self) -> Result<Option<RequestHeader>, Failure> {
        for event in self.agent.events().iter().rev() {
            if event.kind != "request/header" {
                continue;
            }
            let header = event
                .data
                .get("header")
                .cloned()
                .unwrap_or(event.data.clone().into());
            let config = header.get("config").cloned().ok_or_else(|| {
                failure("INVALID_SESSION_HISTORY", "request/header has no config")
            })?;
            let tools = header
                .get("tools")
                .and_then(Value::as_array)
                .map(|tools| {
                    tools
                        .iter()
                        .cloned()
                        .map(dsh_prelude::serde_json::from_value)
                        .collect::<Result<Vec<ToolDefinition>, _>>()
                })
                .transpose()
                .map_err(|error| {
                    failure(
                        "INVALID_SESSION_HISTORY",
                        format!("request/header tools are invalid: {error}"),
                    )
                })?
                .unwrap_or_default();
            return Ok(Some(RequestHeader {
                config: parse_route(&config)
                    .map_err(|error| failure("INVALID_SESSION_HISTORY", error))?,
                adapter_defaults: header
                    .get("adapterDefaults")
                    .cloned()
                    .and_then(|value| dsh_prelude::serde_json::from_value(value).ok())
                    .filter(|defaults: &dsh_core_agent_loop::AdapterDefaults| {
                        defaults.reasoning_effort || defaults.max_tokens
                    }),
                tools,
            }));
        }
        Ok(None)
    }

    async fn prepare_step_input(
        &self,
        _position: StepPosition,
        claimed: Vec<LoopMessage>,
    ) -> Result<Vec<LoopMessage>, Failure> {
        if self.program_answers() {
            return Ok(claimed);
        }
        let assembly = self.assemble_prompt()?;
        *self
            .prompt_capture
            .lock()
            .expect("prompt capture lock poisoned") = Some(PromptCapture::of(&assembly)?);
        let mut messages = claimed;
        if let Some(sections) = self.native_runtime_sections(&assembly)?
            && let Some(projected) = projected_runtime_context(&self.agent, &sections)?
        {
            messages.push(runtime_context_message(&projected));
        }
        Ok(messages)
    }

    async fn admit_model_attempt(
        &self,
        position: StepPosition,
        messages: &[LoopMessage],
        first_attempt: bool,
    ) -> Result<(), Failure> {
        if self.program_answers() {
            for message in messages.iter().filter(|_| first_attempt) {
                self.commit(TurnEvent::Input { position, message: message.clone() }).await?;
            }
            return Ok(());
        }
        let captured = self
            .prompt_capture
            .lock()
            .expect("prompt capture lock poisoned")
            .as_ref()
            .map(|capture| capture.sections.clone());
        let sections = match captured {
            Some(sections) => sections,
            None => rendered_sections(&self.assemble_prompt()?)?,
        };
        self.admit_system_updates(position, &sections, !first_attempt)?;

        let native_runtime = self.native_runtime_sections(&self.assemble_prompt()?)?;
        let mut admitted_runtime = false;
        if first_attempt {
            for message in messages {
                let is_runtime = message
                    .source
                    .as_ref()
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    == Some("runtime-context");
                if is_runtime && let Some(sections) = &native_runtime {
                    admitted_runtime = true;
                    if let Some(projected) = projected_runtime_context(&self.agent, sections)? {
                        self.commit(TurnEvent::Input {
                            position,
                            message: runtime_context_message(&projected),
                        })
                        .await?;
                    }
                } else {
                    self.commit(TurnEvent::Input {
                        position,
                        message: message.clone(),
                    })
                    .await?;
                }
            }
        }
        if (!first_attempt || !admitted_runtime)
            && let Some(sections) = &native_runtime
            && let Some(projected) = projected_runtime_context(&self.agent, sections)?
        {
            self.commit(TurnEvent::Input {
                position,
                message: runtime_context_message(&projected),
            })
            .await?;
        }
        if !first_attempt && native_runtime.is_none() {
            // Bridged runtime-context contributions come from the worker; a
            // compaction between attempts requires a fresh snapshot.
            let listener = self
                .js_retry
                .lock()
                .expect("js retry lock poisoned")
                .as_ref()
                .and_then(Weak::upgrade);
            if let Some(listener) = listener {
                for message in listener.retry_runtime_context(position).await? {
                    self.commit(TurnEvent::Input { position, message }).await?;
                }
            }
        }
        Ok(())
    }

    fn surface_content_generation(&self) -> Result<u64, Failure> {
        self.agent
            .session()
            .surface_content_generation()
            .map_err(|error| failure("INVALID_SESSION_HISTORY", error.to_string()))
    }

    async fn claim_step_input(&self, position: StepPosition) -> Result<Vec<LoopMessage>, Failure> {
        let target = if position.step == 1 {
            InboxTarget::NextTurn
        } else {
            InboxTarget::NextStep
        };
        let claimed = self
            .agent
            .claim_inbox(target, position.turn)
            .map_err(session_failure)?;
        claimed
            .iter()
            .filter(|message| {
                // A crash may leave an injected note in the durable inbox.
                let value = message.as_value();
                !progress::is_continuation(value) || (position.step > 1
                    && value.pointer("/source/turn").and_then(Value::as_u64) == Some(position.turn))
            })
            .map(|message| loop_message_from_user(message.as_value()))
            .collect()
    }

    async fn settle_open_tool_calls(&self) -> Result<(), Failure> {
        let mut recovery = dsh_core_session::units::u023a::ToolCallRecovery::default();
        for event in self.agent.events() {
            recovery.observe(&event);
        }
        for event in recovery.results() {
            self.agent
                .append_surface_event(
                    &event.kind,
                    event.data.into(),
                    event.surface_op.expect("a tool result is a surface event"),
                    event.source_event_seqs,
                )
                .map_err(session_failure)?;
        }
        Ok(())
    }

    async fn tool_history(&self) -> Result<Option<SharedJson>, Failure> {
        super::tool_history(&self.agent)
    }

    async fn model_messages(&self) -> Result<Vec<dsh_core_agent_loop::ModelMessage>, Failure> {
        let messages = self
            .agent
            .session()
            .derive_messages()
            .map_err(|error| failure("INVALID_SESSION_HISTORY", error.to_string()))?;
        let mut projected = Vec::new();
        for value in messages {
            let role = match value.get("role").and_then(Value::as_str) {
                Some("system") => MessageRole::System,
                Some("developer") => MessageRole::Developer,
                Some("user") => MessageRole::User,
                Some("assistant") => MessageRole::Assistant,
                Some("tool") => MessageRole::Tool,
                other => {
                    return Err(failure(
                        "INVALID_SESSION_HISTORY",
                        format!("surface message has unknown role {other:?}"),
                    ));
                }
            };
            let replay_state = value
                .get("source")
                .and_then(|source| source.get("replayState"))
                .cloned()
                .and_then(|value| dsh_prelude::serde_json::from_value(value).ok());
            projected.push(dsh_core_agent_loop::ModelMessage {
                message: LoopMessage {
                    role,
                    content: value
                        .get("content")
                        .cloned()
                        .unwrap_or(Value::Array(vec![])),
                    id: value.get("id").and_then(Value::as_str).map(str::to_owned),
                    source: value.get("source").cloned(),
                    name: None,
                },
                replay_state,
                tool_call_id: value
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .map(Into::into),
                is_error: value.get("isError").and_then(Value::as_bool) == Some(true),
            });
        }
        Ok(projected)
    }

    fn publish_assistant_frame(&self, frame: AssistantFrame) {
        self.frames.publish(frame);
    }

    fn report_turn_error(&self, turn: u64, error: &TurnError) {
        eprintln!("[agent] turn {turn} of session \"{}\" failed: {error}", self.agent.id());
        self.frames.report(turn, error);
    }
}

/// Process-local API-key resolution for one model preparation. Implementors
/// are the composition root's credential service; resolving per preparation
/// preserves credential updates without caching secrets in the adapter.
#[async_trait]
pub trait ModelApiKeyResolver: Send + Sync {
    async fn resolve_api_key(&self, reference: &str) -> Result<Option<String>, String>;
}

/// Endpoint-published context capacities for validated NVIDIA NIM harness
/// routes the installed pi-ai catalog does not describe. Each value is the
/// capacity the endpoint itself publishes, not a guess:
/// `build.nvidia.com/nvidia/nemotron-3.5-bolt-e4b` documents "Maximum context
/// length for this WCE endpoint: up to 64K tokens".
fn nvidia_nim_endpoint_context_window(route: &ModelRoute) -> Option<u64> {
    if route.provider != "nvidia-nim" {
        return None;
    }
    match route.model.as_str() {
        "nvidia/nemotron-3.5-bolt-e4b" => Some(64 * 1024),
        _ => None,
    }
}

/// Production model adapter over the validated OpenAI Chat Completions streaming client.
pub struct OpenAiCompletionsModelAdapter {
    provider: String,
    base_url: String,
    api_key_env: String,
    api_key_resolver: Option<Arc<dyn ModelApiKeyResolver>>,
    model_catalog: Option<Arc<LlmRuntime>>,
    retry: RetryPolicy,
    read_timeout: std::time::Duration,
}

impl OpenAiCompletionsModelAdapter {
    pub fn new(
        provider: impl Into<String>,
        base_url: impl Into<String>,
        api_key_env: impl Into<String>,
    ) -> Self {
        Self {
            provider: provider.into(),
            base_url: base_url.into(),
            api_key_env: api_key_env.into(),
            api_key_resolver: None,
            model_catalog: None,
            retry: RetryPolicy {
                max_retries: 0,
                ..RetryPolicy::default()
            },
            read_timeout: std::time::Duration::from_secs(300),
        }
    }

    /// Resolve this adapter's key reference through the composing host's
    /// credential service before falling back to the process environment.
    pub fn with_api_key_resolver(mut self, resolver: Arc<dyn ModelApiKeyResolver>) -> Self {
        self.api_key_resolver = Some(resolver);
        self
    }

    pub fn with_model_catalog(mut self, catalog: Arc<LlmRuntime>) -> Self {
        self.model_catalog = Some(catalog);
        self
    }

    async fn resolve_context_window(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Option<u64>, Failure> {
        // The endpoint's own published capacity for a validated harness route
        // is a fact about the endpoint and wins over every catalog answer:
        // the installed pi-ai catalog does not describe these models at all,
        // so the catalog can only substitute its `defaultContextWindow` guess
        // (1M against the endpoint's enforced 64K), and an explicit entry that
        // contradicts the endpoint's enforced ceiling is a misconfiguration.
        if let Some(endpoint) = nvidia_nim_endpoint_context_window(route) {
            return Ok(Some(endpoint));
        }
        if let Some(catalog) = &self.model_catalog {
            let providers = catalog.list_providers();
            let provider = if providers
                .iter()
                .any(|provider| provider.id == route.provider)
            {
                Some(route.provider.as_str())
            } else if route.provider == "nvidia-nim"
                && providers.iter().any(|provider| provider.id == "nvidia")
            {
                Some("nvidia")
            } else {
                None
            };
            if let Some(provider) = provider {
                let cancel = CancellationToken::new();
                let resolve =
                    catalog.resolve_model_info(provider, &route.model, Some(cancel.clone()));
                tokio::pin!(resolve);
                let info = tokio::select! {
                    info = &mut resolve => info,
                    _ = signal.cancelled() => {
                        cancel.cancel();
                        let _ = resolve.await;
                        return Err(failure("ABORTED", "model preparation was cancelled"));
                    }
                };
                if let Some(context_window) = info
                    .ok()
                    .and_then(|info| info.context)
                    .map(|context| context.context_window as u64)
                {
                    return Ok(Some(context_window));
                }
            }
        }
        // Routes the endpoint table does not describe keep truthful absence
        // when no catalog resolves them: no denominator is better than an
        // invented one.
        Ok(None)
    }

    /// The validated NVIDIA NIM fast-model route used by the end-to-end smoke.
    pub fn nvidia_nim() -> Self {
        Self::new(
            "nvidia-nim",
            "https://integrate.api.nvidia.com/v1",
            "NVIDIA_NIM_API_KEY",
        )
    }
}

fn provider_failure(error: &ProviderError) -> Failure {
    let code = match error.kind {
        ProviderErrorKind::Configuration => "INVALID_CONFIG".to_owned(),
        ProviderErrorKind::Auth => "AUTH".to_owned(),
        ProviderErrorKind::Quota => "QUOTA".to_owned(),
        ProviderErrorKind::RateLimit => "RATE_LIMIT".to_owned(),
        ProviderErrorKind::ContextLength => "CONTEXT_WINDOW_EXCEEDED".to_owned(),
        ProviderErrorKind::InvalidRequest => "INVALID_REQUEST".to_owned(),
        ProviderErrorKind::Server => "SERVER".to_owned(),
        ProviderErrorKind::Network => "TRANSPORT".to_owned(),
        ProviderErrorKind::Timeout => "TIMEOUT".to_owned(),
        ProviderErrorKind::Parse => "MALFORMED_RESPONSE".to_owned(),
        ProviderErrorKind::EmptyResponse => "EMPTY_RESPONSE".to_owned(),
        ProviderErrorKind::Cancelled => "ABORTED".to_owned(),
    };
    let mut failure = failure(code, error.to_string());
    failure.provider.status = error.status;
    failure.provider.provider_retry_after_ms =
        error.retry_after.map(|delay| delay.as_millis() as u64);
    failure
}

#[async_trait]
impl ModelAdapter for OpenAiCompletionsModelAdapter {
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &dsh_core_agent_loop::Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        if signal.cause().is_some() {
            return Err(failure("ABORTED", "model preparation was cancelled"));
        }
        if route.provider != self.provider {
            return Err(failure(
                "NO_ADAPTER",
                format!(
                    "no OpenAI completions adapter for provider \"{}\"",
                    route.provider
                ),
            ));
        }
        let resolved_key = match &self.api_key_resolver {
            Some(resolver) => resolver
                .resolve_api_key(&self.api_key_env)
                .await
                .map_err(|error| failure("CREDENTIALS", error))?,
            None => None,
        };
        let client = ChatCompletions::new(ChatConfig {
            base_url: self.base_url.clone(),
            model: route.model.clone(),
            api_key_env: self.api_key_env.clone(),
            api_key: resolved_key.map(ChatApiKey::new),
            retry: self.retry,
            read_timeout: self.read_timeout,
        })
        .map_err(|error| provider_failure(&error))?;
        Ok(Box::new(OpenAiPreparedModel {
            route: route.clone(),
            client: Arc::new(client),
            context_window: self.resolve_context_window(route, signal).await?,
        }))
    }
}

struct OpenAiPreparedModel {
    route: ModelRoute,
    client: Arc<ChatCompletions>,
    context_window: Option<u64>,
}

fn block_text(block: &Value) -> Option<String> {
    match block.get("type").and_then(Value::as_str) {
        Some("text" | "reasoning") => block.get("text").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

fn content_parts(content: &Value) -> (String, Vec<Value>) {
    let mut text = String::new();
    let mut calls = Vec::new();
    match content {
        Value::String(value) => text.push_str(value),
        Value::Array(blocks) => {
            for block in blocks {
                if let Some(part) = block_text(block) {
                    text.push_str(&part);
                } else if block.get("type").and_then(Value::as_str) == Some("tool-call") {
                    calls.push(block.clone());
                }
            }
        }
        other => text.push_str(&other.to_string()),
    }
    (text, calls)
}

fn openai_message(message: &dsh_core_agent_loop::ModelMessage) -> Value {
    let (text, calls) = content_parts(&message.message.content);
    let role = match message.message.role {
        MessageRole::System => "system",
        MessageRole::Developer => "developer",
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::Tool => "tool",
    };
    let mut wire = Map::new();
    wire.insert("role".into(), role.into());
    wire.insert("content".into(), text.into());
    if role == "tool"
        && let Some(call_id) = &message.tool_call_id
    {
        wire.insert("tool_call_id".into(), call_id.as_str().into());
    }
    if role == "assistant" && !calls.is_empty() {
        wire.insert(
            "tool_calls".into(),
            calls
                .iter()
                .map(|call| {
                    json!({
                        "id": call.get("id").cloned().unwrap_or(Value::Null),
                        "type": "function",
                        "function": {
                            "name": call.get("name").cloned().unwrap_or(Value::Null),
                            "arguments": call.get("arguments").cloned().unwrap_or_else(|| json!("{}")),
                        }
                    })
                })
                .collect::<Vec<_>>()
                .into(),
        );
    }
    Value::Object(wire)
}

fn tool_wire(tool: &ToolDefinition) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.description,
            "parameters": tool.parameters,
        }
    })
}

fn provider_failure_chunk(kind: ProviderErrorKind) -> dsh_core_agent_loop::FinishReason {
    let code = match kind {
        ProviderErrorKind::InvalidRequest => "INVALID_REQUEST",
        ProviderErrorKind::Cancelled => "ABORTED",
        _ => "SERVER",
    };
    let failure = failure(code, kind.to_string());
    if kind == ProviderErrorKind::Cancelled {
        dsh_core_agent_loop::FinishReason::Aborted { failure }
    } else {
        dsh_core_agent_loop::FinishReason::Error { failure }
    }
}

impl PreparedModel for OpenAiPreparedModel {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn context_window(&self) -> Option<u64> {
        self.context_window
    }

    fn retry_policy(&self) -> Option<Value> {
        Some(json!({ "mode": "normal" }))
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        signal: dsh_core_agent_loop::Cancellation,
    ) -> Result<ModelStream, Failure> {
        let mut body = Map::new();
        body.insert(
            "messages".into(),
            request
                .messages
                .iter()
                .map(openai_message)
                .collect::<Vec<_>>()
                .into(),
        );
        if !request.header.tools.is_empty() {
            body.insert(
                "tools".into(),
                request
                    .header
                    .tools
                    .iter()
                    .map(tool_wire)
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let max_tokens =
            profile_model::fitted_max_tokens(&request, self.route.max_tokens, self.context_window);
        let lowered = max_tokens.filter(|_| max_tokens < self.route.max_tokens);
        if let Some(max_tokens) = max_tokens {
            body.insert("max_tokens".into(), max_tokens.into());
        }
        if let Some(effort) = &self.route.reasoning_effort {
            body.insert("reasoning_effort".into(), effort.clone().into());
        }
        body.insert("stream_options".into(), json!({ "include_usage": true }));

        dsh_core_tools::trace::tool_chain_trace(
            "model_request",
            json!({
                "provider": self.route.provider.clone(),
                "model": self.route.model.clone(),
                "position": format!("{}/{}", request.position.turn, request.position.step),
                "tools": body.get("tools").cloned().unwrap_or(Value::Null),
                "tool_count": request.header.tools.len(),
                "messages": request.messages.iter().map(|message| json!({
                    "role": format!("{:?}", message.message.role),
                    "content_len": message.message.content.to_string().len(),
                })).collect::<Vec<_>>(),
            }),
        );

        let token = CancellationToken::new();
        let bridge_token = token.clone();
        let bridge = tokio::spawn(async move {
            signal.cancelled().await;
            bridge_token.cancel();
        });
        let (mut sender, receiver) = mpsc::channel::<Result<StreamChunk, Failure>>(64);
        let client = self.client.clone();
        let worker_token = token.clone();
        let worker = tokio::spawn(async move {
            let mut tool_ids = BTreeMap::<u32, String>::new();
            let stream = client.stream(body, worker_token);
            tokio::pin!(stream);
            while let Some(item) = stream.next().await {
                let chunks = match item {
                    Ok(ChatEvent::ReasoningDelta(text)) => {
                        vec![Ok(StreamChunk::ReasoningDelta { index: 0, text })]
                    }
                    Ok(ChatEvent::TextDelta(text)) => {
                        vec![Ok(StreamChunk::TextDelta { index: 1, text })]
                    }
                    Ok(ChatEvent::ToolCallDelta {
                        index,
                        id,
                        name,
                        arguments,
                    }) => {
                        let key = index;
                        let id = id
                            .filter(|id| !id.is_empty())
                            .or_else(|| tool_ids.get(&key).cloned())
                            .unwrap_or_else(|| format!("call-{key}"));
                        tool_ids.insert(key, id.clone());
                        vec![Ok(StreamChunk::ToolCallDelta {
                            index: u64::from(index) + 2,
                            id: id.into(),
                            name,
                            arguments_delta: arguments.unwrap_or_default(),
                        })]
                    }
                    Ok(ChatEvent::ToolCall(call)) => {
                        dsh_core_tools::trace::tool_chain_trace(
                            "model_tool_call",
                            json!({
                                "id": call.id.clone(),
                                "name": call.name.clone(),
                                "arguments": call.arguments.clone(),
                            }),
                        );
                        vec![Ok(StreamChunk::BlockEnd {
                            index: u64::from(call.index) + 2,
                            block: dsh_core_agent_loop::ContentBlock::ToolCall(ToolRequest {
                                id: call.id.into(),
                                name: call.name,
                                arguments: call.arguments,
                            }),
                        })]
                    }
                    Ok(ChatEvent::Usage(usage)) => vec![Ok(StreamChunk::Usage {
                        usage: dsh_core_agent_loop::TokenUsage {
                            input_tokens: usage.input_tokens,
                            output_tokens: usage.output_tokens,
                            total_tokens: usage.total_tokens,
                            cache_read_tokens: (usage.cache_read_tokens > 0)
                                .then_some(usage.cache_read_tokens),
                            cache_write_tokens: (usage.cache_write_tokens > 0)
                                .then_some(usage.cache_write_tokens),
                            reasoning_tokens: None,
                        },
                    })],
                    Ok(ChatEvent::Finish(reason)) => {
                        dsh_core_tools::trace::tool_chain_trace(
                            "model_finish",
                            json!({ "reason": format!("{reason:?}") }),
                        );
                        vec![Ok(StreamChunk::Finish {
                            reason: match reason {
                                ChatFinishReason::Stop => dsh_core_agent_loop::FinishReason::Stop,
                                ChatFinishReason::Length => {
                                    dsh_core_agent_loop::FinishReason::MaxTokens { max_tokens: lowered }
                                }
                                ChatFinishReason::ToolCalls => {
                                    dsh_core_agent_loop::FinishReason::ToolCalls
                                }
                                ChatFinishReason::ContentFilter => {
                                    provider_failure_chunk(ProviderErrorKind::InvalidRequest)
                                }
                                ChatFinishReason::Other(reason) => {
                                    dsh_core_agent_loop::FinishReason::Error {
                                        failure: failure(
                                            "PROVIDER_FINISH_UNKNOWN",
                                            format!(
                                                "provider finished with unsupported reason \"{reason}\""
                                            ),
                                        ),
                                    }
                                }
                            },
                            replay_state: None,
                        })]
                    }
                    Err(error) => {
                        dsh_core_tools::trace::tool_chain_trace(
                            "model_stream_error",
                            json!({
                                "kind": format!("{:?}", error.kind),
                                "message": error.to_string(),
                                "status": error.status,
                            }),
                        );
                        vec![Ok(StreamChunk::Finish {
                            reason: if error.kind == ProviderErrorKind::Cancelled {
                                dsh_core_agent_loop::FinishReason::Aborted {
                                    failure: provider_failure(&error),
                                }
                            } else {
                                dsh_core_agent_loop::FinishReason::Error {
                                    failure: provider_failure(&error),
                                }
                            },
                            replay_state: None,
                        })]
                    }
                };
                for chunk in chunks {
                    if sender.send(chunk).await.is_err() {
                        return;
                    }
                }
            }
        });
        let guard = CompletionGuard {
            token,
            bridge: Some(bridge),
            worker: Some(worker),
        };
        Ok(Box::pin(stream::unfold(
            (receiver, guard),
            |(mut receiver, guard)| async move {
                receiver.next().await.map(|item| (item, (receiver, guard)))
            },
        )))
    }
}

struct CompletionGuard {
    token: CancellationToken,
    bridge: Option<tokio::task::JoinHandle<()>>,
    worker: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for CompletionGuard {
    fn drop(&mut self) {
        self.token.cancel();
        if let Some(bridge) = self.bridge.take() {
            bridge.abort();
        }
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
    }
}

/// Production resolver over the canonical tool registration adapter.
pub struct CanonicalToolResolver {
    agent: Arc<Agent>,
    registry: Arc<ToolRegistry>,
    bridge: Option<Arc<dyn JsBridge>>,
    mirror: Arc<JsSessionCursor>,
    /// The worker generation that got the Host tools, and their fingerprint.
    offered: Mutex<Option<(u64, u64)>>,
    preset_registry: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
    plan_mode: Option<Arc<PlanModeService>>,
}

struct GoalPreStep {
    agent: Arc<Agent>,
    rounds: Arc<GoalRounds>,
}

#[async_trait]
impl PreStepListener for GoalPreStep {
    async fn call(&self, input: PreStepHookInput, next: PreStepNext) -> Result<PreStepDecision, Failure> {
        fn to_goal_messages(messages: &[LoopMessage]) -> Vec<goal_driver::UserMessage> {
            messages.iter().filter(|message| message.role == MessageRole::User)
                .filter_map(|message| dsh_prelude::serde_json::from_value(canonical_loop_message(message)).ok())
                .collect()
        }

        if !input.messages.iter().any(|message| message.source.as_ref().is_some_and(|source| source["kind"] == "goal")) {
            return next.run().await;
        }
        let signal = goal_driver::PreStepSignal::default();
        let mut downstream = None;
        let result = self.rounds.driver().pre_step(
            rounds::handle(self.agent.clone()),
            to_goal_messages(&input.messages),
            signal.clone(),
            || async {
                downstream = Some(next.run().await);
                if input.signal.cause().is_some() {
                    signal.abort();
                }
                match downstream.as_ref().expect("downstream decision") {
                    Ok(PreStepDecision::Reject) => Ok(goal_driver::PreStepDecision::Reject),
                    Ok(PreStepDecision::Enter { messages, starts_request_series }) => Ok(goal_driver::PreStepDecision::Enter {
                        messages: to_goal_messages(messages), starts_request_series: *starts_request_series,
                    }),
                    Err(error) => Err(dsh_prelude::anyhow::anyhow!(error.to_string())),
                }
            },
        ).await;
        if let Some(Err(error)) = downstream {
            return Err(error);
        }
        match result.map_err(|error| failure("GOAL_ROUND_FAILED", error.to_string()))? {
            goal_driver::PreStepDecision::Reject => Ok(PreStepDecision::Reject),
            goal_driver::PreStepDecision::Enter { starts_request_series, .. } => match downstream {
                Some(Ok(PreStepDecision::Enter { messages, .. })) => Ok(PreStepDecision::Enter { messages, starts_request_series }),
                _ => Err(failure("GOAL_ROUND_FAILED", "missing downstream goal round decision")),
            },
        }
    }
}

impl CanonicalToolResolver {
    pub fn new(agent: Arc<Agent>, registry: Arc<ToolRegistry>) -> Self {
        Self {
            agent,
            registry,
            bridge: None,
            mirror: Arc::default(),
            offered: Mutex::default(),
            preset_registry: None,
            plan_mode: None,
        }
    }
}

fn fingerprint(value: &dsh_prelude::serde_json::Value) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    value.to_string().hash(&mut hasher);
    hasher.finish()
}

#[async_trait]
impl ToolResolver for CanonicalToolResolver {
    async fn resolve(
        &self,
        position: StepPosition,
        route: &ModelRoute,
        signal: &dsh_core_agent_loop::Cancellation,
    ) -> Result<Box<dyn StepTools>, Failure> {
        if signal.cause().is_some() {
            return Err(failure("ABORTED", "tool admission was cancelled"));
        }
        let scope = Some(self.agent.scope_key());
        // The worker answers readiness only after the agent's pending
        // `agent.ctx` tool mirrors land, so read native definitions after it.
        let mut unavailable = Vec::new();
        if let Some(bridge) = &self.bridge {
            let routing_key = self.preset_registry.as_ref().and_then(|registry| {
                registry.generation_key_for_scope(self.agent.scope_key().id())
            });
            let selection = dsh_prelude::serde_json::to_value(route)
                .map_err(|error| failure("TOOL_ROUTE_INVALID", error.to_string()))?;
            // rc.3 plugins see host tools through `ctx.tools` (roots filter
            // them); the worker answers which of these the step must hide.
            let native_tools = dsh_prelude::serde_json::to_value(
                self.registry
                    .definitions_beneath_roots(scope)
                    .iter()
                    .filter(|tool| self.registry.available(&tool.name, &self.agent))
                    .map(|tool| tool.schema())
                    .collect::<Vec<_>>(),
            )
            .map_err(|error| failure("TOOL_ROUTE_INVALID", error.to_string()))?;
            // The worker keeps the list, which seldom changes between steps.
            let offered = fingerprint(&native_tools);
            let mut retried = false;
            loop {
                let generation = bridge.worker_generation();
                let known = *self.offered.lock().expect("offered tools poisoned") == Some((generation, offered));
                let (suffix, end) = self.mirror.tail(&self.agent, generation)?;
                match bridge
                    .unavailable_agent_tools(
                        self.agent.id().as_str(),
                        routing_key,
                        selection.clone(),
                        if known { dsh_prelude::serde_json::Value::Null } else { native_tools.clone() },
                        suffix,
                    )
                    .await
                {
                    Ok(tools) => {
                        unavailable = tools;
                        *self.offered.lock().expect("offered tools poisoned") = Some((generation, offered));
                        self.mirror.sent(generation, end);
                        break;
                    }
                    Err(error) if worker_restarted(&error) && !retried => retried = true,
                    Err(error) => {
                        return Err(failure("TOOL_ROUTE_READINESS_FAILED", error.to_string()));
                    }
                }
            }
        }
        let mut visible = self.registry.definitions(scope);
        visible.retain(|tool| self.registry.available(&tool.name, &self.agent));
        if visible.iter().any(|tool| tool.name == EXIT_PLAN_MODE)
            && let Some(plan) = plan_service(&self.agent, self.preset_registry.as_deref(), self.plan_mode.as_ref())
            && !plan.with_agent(&self.agent, |controller, session| controller.exit_tool_admitted(session))
                .map_err(|error| failure("PLAN_STATE_UNAVAILABLE", error.to_string()))?
        {
            visible.retain(|tool| tool.name != EXIT_PLAN_MODE);
        }
        visible.retain(|definition| !unavailable.contains(&definition.name));
        let tool_set = ResolvedToolSet::for_owner(visible.iter().cloned(), scope);
        self.registry
            .record_step_visible(self.agent.scope_key(), visible.clone());
        // The scope's executor decides what the model can call: the native
        // executor exposes every visible tool, PTC exposes `run_code` over them.
        let executor = self
            .registry
            .select_executor(scope)
            .map_err(|error| failure("TOOL_EXECUTOR_UNAVAILABLE", error.to_string()))?;
        let mut definitions: Vec<_> = executor
            .describe(&visible)
            .schemas
            .into_iter()
            .map(|schema| {
                ToolDefinition {
                    name: schema.name,
                    description: schema.description,
                    parameters: schema.parameters.into(),
                    defer_loading: schema.defer_loading,
                }
            })
            .collect();
        let registered = self.registry.definitions(scope);
        let offered: Vec<String> = definitions.iter().map(|tool| tool.name.clone()).collect();
        let known: Vec<&str> = registered.iter().map(|tool| tool.name.as_str())
            .chain(offered.iter().map(String::as_str))
            .collect();
        self.registry.tool_order().sort(&mut definitions, &known, |tool| tool.name.as_str());
        Ok(Box::new(CanonicalStepTools {
            agent: self.agent.clone(),
            registry: self.registry.clone(),
            tool_set,
            definitions,
            position,
        }))
    }
}

struct CanonicalStepTools {
    agent: Arc<Agent>,
    registry: Arc<ToolRegistry>,
    tool_set: ResolvedToolSet,
    definitions: Vec<ToolDefinition>,
    position: StepPosition,
}

fn tool_output_value(result: &ToolExecutionResult) -> Result<Value, Failure> {
    let mut output = Map::new();
    output.insert(
        "content".into(),
        dsh_prelude::serde_json::to_value(&result.content)
            .map_err(|error| failure("TOOL_RESULT_SERIALIZATION_FAILED", error.to_string()))?,
    );
    if let Some(meta) = &result.meta {
        output.insert("meta".into(), meta.clone());
    }
    Ok(Value::Object(output))
}

fn outcome_from_execution_result(
    result: ToolExecutionResult,
    cancelled: bool,
) -> Result<ToolOutcome, Failure> {
    if result.is_error {
        let info = result
            .error
            .as_ref()
            .and_then(|failure| failure.info.as_ref());
        if cancelled
            && matches!(
                info.map(|info| info.code.as_str()),
                Some(TOOL_ABORTED | TOOL_ABORTED_BEFORE_DISPATCH)
            )
        {
            return Ok(ToolOutcome::Interrupted);
        }
        let content = result
            .content
            .iter()
            .map(dsh_prelude::serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| failure("TOOL_RESULT_SERIALIZATION_FAILED", error.to_string()))?;
        let tool_failure = result
            .error
            .clone()
            .ok_or_else(|| failure("TOOL_RESULT_INVALID", "tool failure had no failure detail"))?;
        let mut error = if let Some(info) = info {
            ToolError::with_info(
                tool_failure.message,
                info.name.clone(),
                info.code.clone(),
                info.reason.clone(),
                content,
            )
        } else {
            ToolError::new(tool_failure.message, content)
        };
        error.meta = result.meta.clone();
        return Ok(ToolOutcome::Failed(error));
    }
    Ok(ToolOutcome::Success {
        output: tool_output_value(&result)?,
        concludes_turn: result.concludes_turn == Some(true),
    })
}

fn inject_additional_contexts(agent: &Agent, contexts: Vec<impl dsh_prelude::serde::Serialize>) {
    for context in contexts {
        if let Ok(value) = dsh_prelude::serde_json::to_value(&context)
            && let Ok(message) = UserMessage::from_value(value)
        {
            let _ = agent.inject(message);
        }
    }
}

fn finish_tool_batch(
    agent: &Agent,
    mut batch: ToolBatchResult,
    scheduler_failure: Option<Failure>,
) -> Result<dsh_core_agent_loop::StepToolBatch, Failure> {
    for result in &batch.results {
        let execution = &result.result;
        dsh_core_tools::trace::tool_chain_trace(
            "tool_outcome",
            json!({
                "call_id": result.call_id.as_str(),
                "is_error": execution.is_error,
                "error": execution.error.as_ref().map(|failure| failure.message.clone()),
                "concludes_turn": execution.concludes_turn,
                "content": dsh_prelude::serde_json::to_value(&execution.content)
                    .unwrap_or(Value::Null),
                "scheduler_failure": scheduler_failure.as_ref().map(|failure| failure.message.clone()),
            }),
        );
    }
    inject_additional_contexts(agent, std::mem::take(&mut batch.additional_contexts));
    let outcomes = batch
        .results
        .into_iter()
        .map(|result| {
            Ok(dsh_core_agent_loop::BatchToolOutcome {
                call_id: result.call_id.into(),
                outcome: outcome_from_execution_result(result.result, false)?,
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(dsh_core_agent_loop::StepToolBatch {
        outcomes,
        concluded: batch.concluded,
        additional_contexts: Vec::new(),
        events_committed: true,
        scheduler_failure,
    })
}

#[async_trait]
impl StepTools for CanonicalStepTools {
    fn definitions(&self) -> &[ToolDefinition] {
        &self.definitions
    }

    async fn execute(
        &self,
        call: &ToolRequest,
        signal: &dsh_core_agent_loop::Cancellation,
    ) -> Result<ToolOutcome, Failure> {
        let arguments = if call.arguments.trim().is_empty() {
            json!({})
        } else {
            dsh_prelude::serde_json::from_str(&call.arguments)
                .unwrap_or_else(|_| Value::String(call.arguments.clone()))
        };
        let tool_signal = ToolSignal::linked_with(signal.clone());
        let input = ToolExecutionInput {
            call_id: call.id.as_str().to_owned(),
            root_call_id: None,
            name: call.name.clone(),
            schema: None,
            arguments,
            agent: Some(self.agent.clone()),
            tool_set: Some(self.tool_set.clone()),
            parent: None,
            signal: tool_signal,
        };
        let mut result = self.registry.execute_input(input).await;
        inject_additional_contexts(&self.agent, std::mem::take(&mut result.additional_contexts));
        outcome_from_execution_result(result, signal.cause().is_some())
    }

    fn supports_parallel_batch(&self) -> bool {
        true
    }

    async fn execute_batch(
        &self,
        calls: &[ToolRequest],
        signal: &dsh_core_agent_loop::Cancellation,
    ) -> Result<dsh_core_agent_loop::StepToolBatch, Failure> {
        let blocks = calls
            .iter()
            .map(|call| {
                ToolCallBlock::new(
                    call.id.as_str().to_owned(),
                    call.name.clone(),
                    call.arguments.clone(),
                )
            })
            .collect::<Vec<_>>();
        let input = ToolBatchInput {
            calls: blocks,
            signal: ToolSignal::linked_with(signal.clone()),
            max_parallel_tool_calls: None,
            agent: Some(self.agent.clone()),
            tool_set: Some(self.tool_set.clone()),
            log: Some(ToolBatchLog {
                turn: self.position.turn,
                step: self.position.step,
            }),
        };
        dsh_core_tools::trace::tool_chain_trace(
            "tool_dispatch",
            json!({
                "position": format!("{}/{}", self.position.turn, self.position.step),
                "calls": input.calls.iter().map(|call| json!({
                    "id": call.id.clone(),
                    "name": call.name.clone(),
                    "arguments": call.arguments.clone(),
                })).collect::<Vec<_>>(),
                "admitted_tools": self.definitions.iter().map(|definition| definition.name.clone()).collect::<Vec<_>>(),
            }),
        );
        let result = self.registry.execute_batch(input).await;
        if let Err(error) = &result {
            dsh_core_tools::trace::tool_chain_trace(
                "tool_batch_error",
                json!({ "error": format!("{error:?}") }),
            );
        }
        let (batch, scheduler_failure) = match result {
            Ok(batch) => (batch, None),
            Err(ToolBatchError::InvalidMaxParallelToolCalls) => {
                return Err(failure(
                    "INVALID_MAX_PARALLEL_TOOL_CALLS",
                    "maxParallelToolCalls must be a positive integer",
                ));
            }
            Err(ToolBatchError::Unavailable(error)) => {
                let code = error
                    .code
                    .unwrap_or_else(|| "TOOL_EXECUTOR_UNAVAILABLE".to_owned());
                return Err(failure(code, error.message));
            }
            Err(ToolBatchError::Execution(error)) => (
                error.partial,
                Some(failure("TOOL_BATCH_EXECUTION", error.cause.to_string())),
            ),
        };
        finish_tool_batch(&self.agent, batch, scheduler_failure)
    }

    async fn dispose(self: Box<Self>) -> Result<(), Failure> {
        self.tool_set.dispose();
        Ok(())
    }
}

/// Shared production services needed to compose turns for every live agent.
#[derive(Clone)]
pub struct TurnCompositionServices {
    pub model: Arc<dyn ModelAdapter>,
    pub tool_registry: Arc<ToolRegistry>,
    pub provider_recovery: Option<RecoveryHook>,
    pub provider_context: Option<ProviderContext>,
    pub system_prompt: Arc<SystemPrompt>,
    default_executor: Option<Arc<ToolExecutorRegistration>>,
    js_bridge: Option<Arc<dyn JsBridge>>,
    preset_registry: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
    workspace_changes: Option<Arc<WorkspaceChangesRegistry>>,
    compaction: Option<Arc<super::compaction::CompactionSettings>>,
    pub(super) compaction_persistence: Option<Arc<dsh_session_session_persistence::SessionPersistenceRuntime>>,
    image_offload: Option<Arc<super::image_offload::ImageOffloadRecovery>>,
    plan_mode: Option<Arc<PlanModeService>>,
    goal_rounds: Option<Arc<GoalRounds>>,
    agent_program: Option<Arc<dyn AgentProgram>>,
}

fn plan_service(
    agent: &Agent,
    presets: Option<&dsh_preset_agent_preset_registry::units::u103b::Registry>,
    fallback: Option<&Arc<PlanModeService>>,
) -> Option<Arc<PlanModeService>> {
    presets.and_then(|presets| presets.service_for_scope(agent.scope_key().id(), PLAN_MODE_SERVICE).ok().flatten())
        .and_then(|service| service.downcast().ok())
        .or_else(|| fallback.cloned())
}

struct PlanPreStep {
    agent: Arc<Agent>,
    presets: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
    fallback: Option<Arc<PlanModeService>>,
}

#[async_trait]
impl PreStepListener for PlanPreStep {
    async fn call(&self, input: PreStepHookInput, next: PreStepNext) -> Result<PreStepDecision, Failure> {
        let mut decision = next.run().await?;
        if let PreStepDecision::Enter { ref mut messages, .. } = decision
            && input.signal.cause().is_none()
            && let Some(plan) = plan_service(&self.agent, self.presets.as_deref(), self.fallback.as_ref())
        {
            match plan.with_agent(&self.agent, |controller, session| controller.pre_step_flush(session, false, false)) {
                Ok(Some(message)) => {
                    let value = dsh_prelude::serde_json::to_value(message)
                        .map_err(|error| failure("PLAN_NARRATION_INVALID", error.to_string()))?;
                    messages.push(loop_message_from_user(&value)?);
                }
                Ok(None) => {}
                Err(error) => eprintln!("[plan-mode] could not commit pending selection: {error}"),
            }
        }
        Ok(decision)
    }
}

/// Tells the model, in the first step after a switch, which model wrote the
/// chat so far (rc.4 `installModelSelection`). It stands outside every other
/// listener, so the notice follows the step's input and precedes any context
/// snapshot. A plugin that composes its chats itself may have added one already.
struct ModelSwitchPreStep {
    agent: Arc<Agent>,
}

#[async_trait]
impl PreStepListener for ModelSwitchPreStep {
    async fn call(&self, input: PreStepHookInput, next: PreStepNext) -> Result<PreStepDecision, Failure> {
        let mut decision = next.run().await?;
        let PreStepDecision::Enter { ref mut messages, .. } = decision else {
            return Ok(decision);
        };
        let source = |message: &LoopMessage, key: &str, value: &str| {
            message.source.as_ref().is_some_and(|source| source[key] == value)
        };
        let Some(previous) = self
            .agent
            .request_header_config()
            .and_then(|config| dsh_prelude::serde_json::from_value::<ModelSelection>(config).ok())
        else {
            return Ok(decision);
        };
        let selected = ModelSelection {
            provider: input.model_selection.provider.clone(),
            model: input.model_selection.model.clone(),
            reasoning_effort: None,
        };
        if switch_notice_applies(
            false,
            input.signal.cause().is_some(),
            messages.len(),
            input.position.step,
            input.messages.len(),
            Some((&previous.provider, &previous.model)),
            &selected,
        ) && !messages.iter().any(|message| source(message, "kind", "model-selection"))
        {
            let notice = model_switch_notice(&Uuid::new_v4().to_string(), &previous, &selected);
            let at = messages.iter().position(|message| source(message, "form", "snapshot")).unwrap_or(messages.len());
            messages.insert(at, loop_message_from_user(&notice)?);
        }
        Ok(decision)
    }
}

struct WorkspaceTurnStopping {
    changes: Arc<WorkspaceChangesRegistry>,
    session_id: dsh_core::ids::SessionId,
}

#[async_trait]
impl TurnStoppingListener for WorkspaceTurnStopping {
    async fn call(&self, input: TurnStoppingHookInput) -> Result<(), Failure> {
        self.changes
            .turn_stopping(self.session_id.as_str(), input.turn)
            .await;
        Ok(())
    }
}

/// The model adapter for every provider registered in `runtime`.
/// `legacy_nim` answers for `nvidia-nim` while no provider has that name.
pub fn llm_runtime_model(
    runtime: Arc<LlmRuntime>,
    legacy_nim: OpenAiCompletionsModelAdapter,
) -> Arc<dyn ModelAdapter> {
    let legacy_nim = legacy_nim.with_model_catalog(runtime.clone());
    Arc::new(profile_model::ProfileModel {
        runtime,
        legacy_nim,
    })
}

impl TurnCompositionServices {
    pub fn with_llm_runtime(
        runtime: Arc<LlmRuntime>,
        tool_registry: Arc<ToolRegistry>,
        resolver: Arc<dyn ModelApiKeyResolver>,
    ) -> Self {
        let legacy_nim = OpenAiCompletionsModelAdapter::nvidia_nim().with_api_key_resolver(resolver);
        Self::new(llm_runtime_model(runtime, legacy_nim), tool_registry)
    }

    pub fn new(model: Arc<dyn ModelAdapter>, tool_registry: Arc<ToolRegistry>) -> Self {
        let default_executor =
            dsh_core_tool_executor_native::units::u024a::apply(&tool_registry, None)
                .ok()
                .map(Arc::new);
        Self {
            model,
            tool_registry,
            provider_recovery: None,
            provider_context: None,
            system_prompt: Arc::new(SystemPrompt::new()),
            default_executor,
            js_bridge: None,
            preset_registry: None,
            workspace_changes: None,
            compaction: None,
            compaction_persistence: None,
            image_offload: None,
            plan_mode: None,
            goal_rounds: None,
            agent_program: None,
        }
    }

    /// Lets a program answer the chats that select its provider.
    pub fn with_agent_program(mut self, program: Arc<dyn AgentProgram>) -> Self {
        self.agent_program = Some(program);
        self
    }

    pub fn with_plan_mode(mut self, service: Arc<PlanModeService>) -> Self {
        self.plan_mode = Some(service);
        self
    }

    pub fn with_goal_rounds(mut self, rounds: Arc<GoalRounds>) -> Self {
        self.goal_rounds = Some(rounds);
        self
    }

    /// Enable native compaction (pressure pre-step and context-overflow recovery).
    pub fn with_compaction(mut self, settings: Arc<super::compaction::CompactionSettings>) -> Self {
        self.compaction = Some(settings);
        self
    }

    /// Enable native image-offload recovery (`compaction-image-offload` row).
    pub fn with_image_offload(
        mut self,
        recovery: Arc<super::image_offload::ImageOffloadRecovery>,
    ) -> Self {
        self.image_offload = Some(recovery);
        self
    }

    pub fn with_workspace_changes(mut self, changes: Arc<WorkspaceChangesRegistry>) -> Self {
        self.workspace_changes = Some(changes);
        self
    }

    /// Attach the production JavaScript compatibility plane. Legacy oracle
    /// plugins own context-injection listeners until their native factories
    /// are complete; this seam invokes those listeners without letting the
    /// worker own turn control or durable writes.
    pub fn with_js_bridge(mut self, bridge: Arc<dyn JsBridge>) -> Self {
        self.js_bridge = Some(bridge);
        self
    }

    pub fn with_preset_registry(
        mut self,
        registry: Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>,
    ) -> Self {
        self.preset_registry = Some(registry);
        self
    }

    /// The agent-preset registry composed into this turn runtime, if any.
    pub fn preset_registry(
        &self,
    ) -> Option<&Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>> {
        self.preset_registry.as_ref()
    }

    pub fn with_system_prompt(mut self, system_prompt: Arc<SystemPrompt>) -> Self {
        self.system_prompt = system_prompt;
        self
    }

    pub fn nvidia_nim_smoke(tool_registry: Arc<ToolRegistry>) -> Self {
        Self::new(
            Arc::new(OpenAiCompletionsModelAdapter::nvidia_nim()),
            tool_registry,
        )
    }

    /// NVIDIA NIM composition whose key resolution is owned by the host's
    /// credential service, with process-environment fallback inside the client.
    pub fn nvidia_nim_with_api_key_resolver(
        tool_registry: Arc<ToolRegistry>,
        resolver: Arc<dyn ModelApiKeyResolver>,
        catalog: Option<Arc<LlmRuntime>>,
    ) -> Self {
        let mut adapter =
            OpenAiCompletionsModelAdapter::nvidia_nim().with_api_key_resolver(resolver);
        if let Some(catalog) = catalog {
            adapter = adapter.with_model_catalog(catalog);
        }
        Self::new(Arc::new(adapter), tool_registry)
    }
}

/// Whether this exact turn reached its durable terminal record. The oracle
/// reports a live `agent/error` before attempting the terminal append; a later
/// committed `turn/end` therefore supersedes the live failure, while a missing
/// terminal means the driver failure is still the authoritative outcome.
fn has_durable_turn_end(agent: &Agent, turn: u64) -> bool {
    // No secondary per-turn cache is retained for this rare error path; the
    // temporary event snapshot is dropped before the composer returns.
    agent.events().iter().rev().any(|event| {
        event.kind.as_str() == "turn/end"
            && event.data.get("turn").and_then(Value::as_u64) == Some(turn)
    })
}

/// React-loop-equivalent turn composer attached to one live Agent. It consumes
/// the durable inbox, opens the live phase seam, drives `AgentLoop`, and loops
/// honestly while queued input remains.
pub struct AgentTurnComposer {
    agent: Arc<Agent>,
    driver: Arc<AgentLoop>,
    session: Arc<LiveAgentTurnSession>,
    hooks: Arc<AgentHookDispatcher>,
    _retry_registration: HookRegistration,
    _plan_registration: Option<HookRegistration>,
    _model_switch_registration: Option<HookRegistration>,
    _progress_registration: Option<HookRegistration>,
    _progress_stopping_registration: Option<HookRegistration>,
    _goal_registration: Option<HookRegistration>,
    _compaction_registrations: Vec<HookRegistration>,
    _js_pre_step_registration: Option<HookRegistration>,
    _js_hook_registrations: Vec<HookRegistration>,
    _workspace_stopping_registration: Option<HookRegistration>,
    _default_executor: Option<Arc<ToolExecutorRegistration>>,
    driving: AtomicBool,
    /// A wake that arrived after the driver's last Turn and before it retired.
    missed_wake: Mutex<Option<dsh_core_agent::live::ScheduledWake>>,
    last_error: Mutex<Option<String>>,
}

impl AgentTurnComposer {
    pub fn install(agent: Arc<Agent>, services: TurnCompositionServices) -> Arc<Self> {
        let frames = Arc::new(AssistantFrameHub::default());
        let mut session = LiveAgentTurnSession::with_system_prompt(
            agent.clone(),
            frames,
            services.system_prompt.clone(),
        );
        session.provider_context = services.provider_context.clone();
        session.js_runtime_context = services.js_bridge.is_some();
        session.workspace_changes = services.workspace_changes.clone();
        session.preset_registry = services.preset_registry.clone();
        let served = services.agent_program.as_deref().map(|program| Served::open(program, &agent));
        session.served = served.clone();
        let session = Arc::new(session);
        let mut tools = CanonicalToolResolver::new(agent.clone(), services.tool_registry);
        tools.bridge = services.js_bridge.clone();
        tools.preset_registry = services.preset_registry.clone();
        tools.plan_mode = services.plan_mode.clone();
        let mirror = tools.mirror.clone();
        let log_tail: Arc<dyn dsh_core_tools::units::u022a::js_mirror::WorkerLogTail> = mirror.clone();
        dsh_core_tools::units::u022a::js_mirror::register_worker_log_tail(agent.id().as_str(), &log_tail);
        let tools = Arc::new(tools);
        let hooks = Arc::new(AgentHookDispatcher::new(
            Some(agent.scope_key()),
            services.system_prompt.scope_graph(),
        ));
        let retry_registration = hooks.register_request_error(
            Some(agent.scope_key()),
            Arc::new(DurableRequestRetryListener {
                agent: agent.clone(),
                recovery: services.provider_recovery.clone(),
                executor: dsh_llm_llm_retry::LlmRetryExecutor::new(agent.clone()),
            }),
        );
        // The outermost pre-step listener appends the reminder after every
        // other listener has decided what enters the request.
        let progress = (!agent.is_subagent()).then(|| Arc::new(progress::ProgressHooks::new(session.clone())));
        let progress_registration = progress.as_ref().map(|listener| {
            hooks.register_pre_step(Some(agent.scope_key()), listener.clone())
        });
        let progress_stopping_registration = progress.map(|listener| {
            hooks.register_turn_stopping(Some(agent.scope_key()), listener)
        });
        // As in the original, a subagent keeps the model it was given.
        let model_switch_registration = (!agent.is_subagent()).then(|| {
            hooks.register_pre_step(Some(agent.scope_key()), Arc::new(ModelSwitchPreStep { agent: agent.clone() }))
        });
        let goal_registration = services.goal_rounds.map(|rounds| {
            hooks.register_pre_step(Some(agent.scope_key()), Arc::new(GoalPreStep {
                agent: agent.clone(), rounds,
            }))
        });
        let plan_registration = (services.plan_mode.is_some() || services.preset_registry.is_some()).then(|| {
            hooks.register_pre_step(Some(agent.scope_key()), Arc::new(PlanPreStep {
                agent: agent.clone(), presets: services.preset_registry.clone(), fallback: services.plan_mode.clone(),
            }))
        });
        // Compaction registers before the JS pre-step bridge so its durable
        // surface replacement lands before later pre-step listeners read the log.
        let mut compaction_registrations = Vec::new();
        if services.compaction.is_some() || services.preset_registry.is_some() {
            let host = super::compaction::CompactionHost::with_persistence(
                agent.clone(),
                services.model.clone(),
                services.compaction.clone(),
                services.compaction_persistence.as_ref().map(Arc::downgrade),
                services.preset_registry.clone(),
                services.image_offload.clone(),
                services
                    .js_bridge
                    .clone()
                    .map(|bridge| super::js_hooks::JsLoopHooks::new(bridge, agent.clone(), mirror.clone())),
            );
            // `/compact` may be the agent's first compaction touch: bind the
            // resolver now instead of waiting for a model-step hook.
            let _ = host.current();
            compaction_registrations.push(hooks.register_pre_step(
                Some(agent.scope_key()),
                Arc::new(super::compaction::CompactionPreStepListener(host.clone())),
            ));
            compaction_registrations.push(hooks.register_request_error(
                Some(agent.scope_key()),
                Arc::new(super::compaction::CompactionRequestErrorListener(host.clone())),
            ));
            compaction_registrations.push(hooks.register_cut_reply(
                Some(agent.scope_key()),
                Arc::new(super::compaction::CompactionCutReplyListener(host)),
            ));
        }
        // Image offload follows the oracle waterfall: it runs downstream of
        // the retry listener, which passes non-retryable codes through, so an
        // offload retry spends no retry budget and logs no `llm/retry`.
        if services.image_offload.is_some() || services.preset_registry.is_some() {
            compaction_registrations.push(hooks.register_request_error(
                Some(agent.scope_key()),
                Arc::new(super::image_offload::ImageOffloadRequestErrorListener {
                    agent: agent.clone(),
                    fixed: services.image_offload.clone(),
                    presets: services.preset_registry.clone(),
                }),
            ));
        }
        let js_hook_registrations = services.js_bridge.as_ref().map_or_else(Vec::new, |bridge| {
            super::js_hooks::install(
                bridge.clone(),
                &agent,
                mirror.clone(),
                &hooks,
                &session.frames,
            )
        });
        let js_pre_step_registration = services.js_bridge.as_ref().map(|bridge| {
            let listener = Arc::new(JsPreStepBridgeListener {
                bridge: bridge.clone(),
                agent: agent.clone(),
                session: session.clone(),
                preset_registry: services.preset_registry.clone(),
                mirror,
            });
            *session.js_retry.lock().expect("js retry lock poisoned") =
                Some(Arc::downgrade(&listener));
            hooks.register_pre_step(Some(agent.scope_key()), listener)
        });
        let last_turn = agent.turn_boundary().last_turn;
        let workspace_stopping_registration = services.workspace_changes.map(|changes| {
            hooks.register_turn_stopping(
                Some(agent.scope_key()),
                Arc::new(WorkspaceTurnStopping {
                    changes,
                    session_id: agent.id(),
                }),
            )
        });
        let mut model = services.model;
        let mut tools: Arc<dyn ToolResolver> = tools;
        let mut turn_hooks: Arc<dyn TurnHooks> = hooks.clone();
        if let Some(served) = served {
            model = Arc::new(ProgramModel { served: served.clone(), own: model });
            tools = Arc::new(ProgramTools { served: served.clone(), session: session.clone(), own: tools });
            turn_hooks = Arc::new(ProgramHooks { served, agent: agent.clone(), own: hooks.clone() });
        }
        let driver = Arc::new(AgentLoop::new_with_hooks(
            agent.id(),
            last_turn,
            session.clone(),
            model,
            tools,
            turn_hooks,
        ));
        let composer = Arc::new(Self {
            agent,
            driver,
            session,
            hooks,
            _retry_registration: retry_registration,
            _plan_registration: plan_registration,
            _model_switch_registration: model_switch_registration,
            _progress_registration: progress_registration,
            _progress_stopping_registration: progress_stopping_registration,
            _goal_registration: goal_registration,
            _compaction_registrations: compaction_registrations,
            _js_pre_step_registration: js_pre_step_registration,
            _js_hook_registrations: js_hook_registrations,
            _workspace_stopping_registration: workspace_stopping_registration,
            _default_executor: services.default_executor,
            driving: AtomicBool::new(false),
            missed_wake: Mutex::new(None),
            last_error: Mutex::new(None),
        });
        let weak = Arc::downgrade(&composer);
        composer.agent.observe_wake(move || {
            if let Some(composer) = weak.upgrade() {
                composer.wake();
            }
        });
        composer
    }

    pub fn frames(&self) -> Arc<AssistantFrameHub> {
        self.session.frames.clone()
    }

    pub fn hooks(&self) -> Arc<AgentHookDispatcher> {
        self.hooks.clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .lock()
            .expect("composer error lock poisoned")
            .clone()
    }

    pub fn wake(self: &Arc<Self>) {
        let Some(reservation) = self.agent.reserve_driver_wake() else {
            return;
        };
        if self.driving.swap(true, Ordering::SeqCst) {
            // A running Turn claims new input itself.
            if self.agent.status() == AgentRuntimeStatus::Idle {
                *self.missed_wake.lock().expect("missed wake lock poisoned") = Some(reservation);
                // The driver can have retired before it could see this wake.
                let retired = !self.driving.load(Ordering::SeqCst);
                let unseen = retired.then(|| self.take_missed_wake()).flatten();
                if unseen.is_some() {
                    self.wake();
                }
            }
            return;
        }
        let composer = self.clone();
        if tokio::runtime::Handle::try_current().is_err() {
            self.driving.store(false, Ordering::SeqCst);
            *self
                .last_error
                .lock()
                .expect("composer error lock poisoned") =
                Some("turn execution requires a Tokio runtime".into());
            return;
        }
        let open = self.agent.open_driver();
        tokio::spawn(async move {
            let _open = open;
            drop(composer.take_missed_wake());
            let drained = composer.drive(reservation).await;
            composer.driving.store(false, Ordering::SeqCst);
            // Input a stopped or failed Turn left behind waits for the next wake.
            let missed = composer.take_missed_wake();
            if (drained || missed.is_some())
                && composer.agent.inbox_state().has_pending()
                && !composer.agent.is_disposed()
            {
                composer.wake();
            }
        });
    }

    fn take_missed_wake(&self) -> Option<dsh_core_agent::live::ScheduledWake> {
        self.missed_wake.lock().expect("missed wake lock poisoned").take()
    }

    /// Run Turns until the inbox is empty or one stops or fails. Returns whether
    /// the last Turn completed.
    async fn drive(self: &Arc<Self>, reservation: dsh_core_agent::live::ScheduledWake) -> bool {
        if self.agent.is_disposed() {
            return false;
        }
        let boundary = self.agent.turn_boundary();
        let turn = boundary.last_turn.saturating_add(1);
        let signal = match self.agent.begin_driver_turn(turn) {
            Ok(signal) => signal,
            Err(error) => {
                *self
                    .last_error
                    .lock()
                    .expect("composer error lock poisoned") = Some(error.to_string());
                return false;
            }
        };
        drop(reservation);
        let outcome = self.drive_continuous(signal).await;
        let committed_turn = self.agent.turn_boundary().last_turn;
        self.agent.end_driver_turn(committed_turn);
        match outcome {
            Ok(drained) => drained,
            Err(error) => {
                eprintln!("[agent] session \"{}\" stopped: {error}", self.agent.id());
                *self
                    .last_error
                    .lock()
                    .expect("composer error lock poisoned") = Some(error);
                false
            }
        }
    }

    /// Drain the queued tail inside the running phase admitted by `drive`.
    /// Oracle `ReactLoopAgent.kick` replaces only the per-turn abort controller
    /// between turns; it does not retire the driver or publish idle until the
    /// inbox is empty. The composer copies no tail into a side cache: each turn
    /// claims one durable inbox occurrence at a time, providing backpressure
    /// through the existing inbox rather than an unbounded driver buffer.
    /// A stopped or failed Turn retires the driver with its inbox intact and
    /// returns `Ok(false)`; a drained inbox returns `Ok(true)`.
    /// Returning `Err` records an untracked driver failure; durable turn
    /// terminals remain the product-visible outcome.
    async fn drive_continuous(&self, first_signal: Cancellation) -> Result<bool, String> {
        let mut signal = first_signal;
        loop {
            let boundary = self.agent.turn_boundary();
            let turn = boundary.last_turn.saturating_add(1);
            // Without a model the Turn opens and ends with that error.
            let route = selected_route(&self.agent).unwrap_or_default();
            *self
                .session
                .turn_signal
                .lock()
                .expect("turn signal lock poisoned") = Some(signal.clone());
            let result = self
                .driver
                .run_turn_with_cancellation(
                    TurnInput {
                        route,
                        messages: Vec::new(),
                    },
                    Some(signal.clone()),
                )
                .await;
            match result {
                Ok(
                    TurnEndReason::Completed | TurnEndReason::MaxTokens | TurnEndReason::Blocked,
                ) => {}
                // The durable terminal is the product-visible outcome, not an
                // untracked driver failure.
                Ok(TurnEndReason::Aborted { .. } | TurnEndReason::Error { .. }) => {
                    return Ok(false);
                }
                Err(_) if has_durable_turn_end(&self.agent, turn) => return Ok(false),
                Err(error) => return Err(error.to_string()),
            }
            if !self.agent.inbox_state().has_pending() {
                return Ok(true);
            }
            let next_turn = self.agent.turn_boundary().last_turn.saturating_add(1);
            signal = self
                .agent
                .renew_driver_turn(next_turn, true)
                .map_err(|error| error.to_string())?;
        }
    }
}

impl Drop for AgentTurnComposer {
    fn drop(&mut self) {
        self.driver.cancel(CancelCause::Disposed);
    }
}

/// Weak owner retained in Agent wake observers without creating a reference cycle.
pub type WeakAgentTurnComposer = Weak<AgentTurnComposer>;

#[cfg(test)]
mod tests {
    use super::{
        JsPromptContext, JsSessionCursor, LiveAgentTurnSession, PromptCapture, RuntimeSnapshotSection, TurnSession,
        tool_result_payload,
    };
    use dsh_core_agent::{Agent, units::u031b::AgentOptions};
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_prelude::tokio;
    use std::sync::Arc;
    use dsh_core_agent_loop::{StepPosition, ToolError, ToolResult};
    use dsh_prelude::serde_json::json;

    #[test]
    fn tool_error_payload_preserves_pipeline_content_identity_and_meta() {
        let content = vec![
            json!({ "type": "text", "text": "redacted failure" }),
            json!({ "type": "image", "data": "image-bytes" }),
        ];
        let mut failure = ToolError::with_info(
            "internal detail",
            "FixtureFailureError",
            "FIXTURE_FAILURE",
            Some("safe detail".into()),
            content.clone(),
        );
        failure.meta = Some(json!({ "presentation": "redacted" }));

        let payload = tool_result_payload(
            StepPosition { turn: 2, step: 3 },
            "fixture-call",
            &ToolResult::Error(failure),
            11,
        )
        .unwrap();

        assert_eq!(payload["turn"], json!(2));
        assert_eq!(payload["step"], json!(3));
        assert_eq!(payload["message"]["content"], json!(content));
        assert_eq!(payload["message"]["isError"], json!(true));
        assert_eq!(
            payload["error"],
            json!({
                "name": "FixtureFailureError",
                "code": "FIXTURE_FAILURE",
                "reason": "safe detail"
            })
        );
        assert_eq!(payload["meta"], json!({ "presentation": "redacted" }));
    }

    /// The next request would be refused if a call had no result.
    #[tokio::test]
    async fn a_failed_step_leaves_no_tool_call_without_a_result() {
        let header = dsh_core::session_header::SessionHeader {
            version: dsh_core::events::SESSION_FORMAT_VERSION,
            id: "failed-step".into(),
            created_at: 1,
            is_seeded: false,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        };
        let agent = Agent::compose(LiveSession::new(header, Vec::new()).unwrap(), AgentOptions::default()).unwrap();
        let position = json!({ "turn": 1, "step": 1 });
        agent.append_event("turn/start", json!({ "turn": 1 })).unwrap();
        agent.append_event("step/start", position).unwrap();
        agent
            .append_surface_event(
                "assistant/message",
                json!({ "turn": 1, "step": 1, "stream": [], "message": {
                    "id": "answer-1",
                    "source": { "kind": "model", "provider": "fixture", "model": "model" },
                    "role": "assistant",
                    "content": [{ "type": "tool-call", "id": "call-1", "name": "t", "arguments": "{}" }],
                }}),
                json!("append"),
                None,
            )
            .unwrap();
        let session = LiveAgentTurnSession::new(agent.clone(), Arc::default());
        session.settle_open_tool_calls().await.unwrap();
        session.settle_open_tool_calls().await.unwrap();
        let events = agent.events();
        let results: Vec<_> = events
            .iter()
            .filter(|event| event.kind == "tool/result")
            .collect();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].data["error"]["code"], json!("TOOL_NOT_STARTED"));
    }

    /// Test bridge whose readiness answer hides `hidden_tool`, the way an rc.3
    /// root or `tools.restrict` does; it records the host tools it was sent.
    struct HidingBridge {
        sent: std::sync::Mutex<Vec<dsh_prelude::serde_json::Value>>,
    }

    #[async_trait::async_trait]
    impl dsh_cordis::js_bridge::JsBridge for HidingBridge {
        fn backend_name(&self) -> &'static str {
            "hiding"
        }
        async fn dispose_plugin(
            &self,
            _: &str,
        ) -> Result<dsh_cordis::js_bridge::JsDisposeReport, dsh_cordis::js_bridge::JsBridgeError> {
            Ok(Default::default())
        }
        async fn shutdown(&self) -> Result<(), dsh_cordis::js_bridge::JsBridgeError> {
            Ok(())
        }
        async fn eval_expression(
            &self,
            _: &str,
            _: &dsh_cordis::js_bridge::EvalScope,
        ) -> Result<dsh_cordis::js_bridge::EvalValue, dsh_cordis::js_bridge::JsBridgeError> {
            unreachable!("tool readiness test bridge")
        }
        async fn inspect_plugin(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<dsh_cordis::js_bridge::JsPluginMetadata, dsh_cordis::js_bridge::JsBridgeError> {
            unreachable!("tool readiness test bridge")
        }
        async fn activate_plugin(
            &self,
            _: &dsh_cordis::js_bridge::JsPluginSpec,
            _: &dsh_cordis::js_bridge::EvalScope,
        ) -> Result<dsh_cordis::js_bridge::JsActivation, dsh_cordis::js_bridge::JsBridgeError> {
            unreachable!("tool readiness test bridge")
        }
        async fn unavailable_agent_tools(
            &self,
            _agent_id: &str,
            _routing_key: Option<u64>,
            _model_selection: dsh_prelude::serde_json::Value,
            native_tools: dsh_prelude::serde_json::Value,
            _session: dsh_cordis::js_bridge::JsSessionSuffix,
        ) -> Result<Vec<String>, dsh_cordis::js_bridge::JsBridgeError> {
            self.sent.lock().unwrap().push(native_tools);
            Ok(vec!["hidden_tool".into()])
        }
    }

    fn counting_tool(
        name: &str,
        runs: Arc<std::sync::atomic::AtomicUsize>,
    ) -> Arc<dsh_core_tools::units::u022b::ToolDefinition> {
        use dsh_core_tools::units::u022b::{ContentBlock, DefineToolOptions, define_tool};
        Arc::new(
            define_tool(DefineToolOptions {
                name: name.into(),
                description: format!("{name} for the readiness test"),
                parameters: json!({}),
                output_schema: json!({ "type": "string" }),
                render: Arc::new(|_args, value| {
                    Ok(vec![ContentBlock::text_block(value.as_str().unwrap_or("").to_owned())])
                }),
                presentation_meta: None,
                defer_loading: None,
                timeout_ms: None,
                is_concurrency_safe: None,
                execute: Arc::new(move |_args, _exec| {
                    let runs = runs.clone();
                    Box::pin(async move {
                        runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Ok(json!("ran"))
                    })
                }),
                project_content: None,
                finalize_content: None,
                present_call: None,
                present_result: None,
            })
            .expect("test tool"),
        )
    }

    /// A tool an rc.3 root or restriction hides is absent from the step the
    /// model sees, and a call naming it anyway is refused without running.
    #[tokio::test]
    async fn a_tool_the_plugin_side_hides_is_not_offered_and_a_call_to_it_is_refused() {
        use dsh_core_agent_loop::{ModelRoute, StepTools, ToolOutcome, ToolRequest, ToolResolver};
        let header = dsh_core::session_header::SessionHeader {
            version: dsh_core::events::SESSION_FORMAT_VERSION,
            id: "hidden-tool".into(),
            created_at: 1,
            is_seeded: false,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        };
        let agent = Agent::compose(LiveSession::new(header, Vec::new()).unwrap(), AgentOptions::default()).unwrap();
        let registry = Arc::new(dsh_core_tools::units::u022a::ToolRegistry::new());
        let kept_runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hidden_runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let _kept = registry.register(counting_tool("kept_tool", kept_runs.clone())).unwrap();
        let _hidden = registry.register(counting_tool("hidden_tool", hidden_runs.clone())).unwrap();
        let _executor = dsh_core_tool_executor_native::units::u024a::apply(&registry, None).unwrap();
        let bridge = Arc::new(HidingBridge { sent: Default::default() });
        let resolver = super::CanonicalToolResolver {
            agent: agent.clone(),
            registry: registry.clone(),
            bridge: Some(bridge.clone()),
            mirror: Arc::default(),
            offered: Default::default(),
            preset_registry: None,
            plan_mode: None,
        };
        let (_source, signal) = dsh_core_agent::CancelSource::new();
        let route = ModelRoute {
            provider: "fixture".into(),
            model: "model".into(),
            reasoning_effort: None,
            max_tokens: None,
        };
        let step = resolver
            .resolve(StepPosition { turn: 1, step: 1 }, &route, &signal)
            .await
            .unwrap_or_else(|failure| panic!("resolve failed: {failure:?}"));

        // The plugin side saw every host tool, so a root can filter them.
        let sent = bridge.sent.lock().unwrap().clone();
        let mut sent_names: Vec<_> = sent[0].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect();
        sent_names.sort();
        assert_eq!(sent_names, ["hidden_tool", "kept_tool"]);

        // A list the plugin side has is not sent again, and a changed one is.
        let next = |step| resolver.resolve(StepPosition { turn: 1, step }, &route, &signal);
        assert!(next(2).await.is_ok());
        let late = registry.register(counting_tool("late_tool", Arc::default())).unwrap();
        assert!(next(3).await.is_ok());
        drop(late);
        let lengths = bridge.sent.lock().unwrap().iter().map(|sent| sent.as_array().map(Vec::len)).collect::<Vec<_>>();
        assert_eq!(lengths, [Some(2), None, Some(3)]);

        let offered: Vec<_> = step.definitions().iter().map(|tool| tool.name.clone()).collect();
        assert!(offered.contains(&"kept_tool".to_owned()), "{offered:?}");
        assert!(!offered.contains(&"hidden_tool".to_owned()), "{offered:?}");

        let call = |name: &str| ToolRequest {
            id: dsh_core::ToolCallId::from(format!("call-{name}")),
            name: name.into(),
            arguments: "{}".into(),
        };
        let refused = step.execute(&call("hidden_tool"), &signal).await.unwrap();
        assert!(matches!(refused, ToolOutcome::Failed(_)), "{refused:?}");
        assert_eq!(hidden_runs.load(std::sync::atomic::Ordering::SeqCst), 0);
        let allowed = step.execute(&call("kept_tool"), &signal).await.unwrap();
        assert!(matches!(allowed, ToolOutcome::Success { .. }), "{allowed:?}");
        assert_eq!(kept_runs.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    /// A restarted worker mirrors nothing, so its first pre-step must carry
    /// the whole history; the old worker's cursor must never cut a suffix.
    /// A Host context that changes after plugins assembled the prompt returns
    /// with its new text, unless suppression had left it out.
    #[test]
    fn a_suppressed_host_context_does_not_return_when_it_changes() {
        let context = |name: &str| JsPromptContext {
            name: name.into(),
            text: "old".into(),
            interpolate: false,
            required: false,
        };
        let mut capture = PromptCapture {
            sections: Vec::new(),
            contexts: vec![context("cwd"), context("policy")],
            presented: Some(vec![context("cwd"), context("plugin")]),
            runtime_context_suppressed: true,
        };
        let current = || {
            ["cwd", "policy"]
                .map(|name| RuntimeSnapshotSection { name: name.into(), text: "new".into() })
                .to_vec()
        };
        let texts = |capture: &PromptCapture| {
            let sections = capture.runtime(current());
            sections.into_iter().map(|section| section.name + "=" + &section.text).collect::<Vec<_>>()
        };
        assert_eq!(texts(&capture), ["cwd=new", "plugin=old"]);
        capture.runtime_context_suppressed = false;
        assert_eq!(texts(&capture), ["cwd=new", "policy=new", "plugin=old"]);
    }

    #[test]
    fn js_session_cursor_resends_the_whole_history_after_a_worker_restart() {
        let cursor = JsSessionCursor::default();
        assert_eq!(cursor.start(0, 9), 0);
        cursor.sent(0, 4);
        assert_eq!(cursor.start(0, 9), 4);
        assert_eq!(cursor.start(0, 2), 2);
        assert_eq!(cursor.start(1, 9), 0);
        cursor.sent(1, 6);
        assert_eq!(cursor.start(1, 9), 6);
        cursor.sent(2, 0);
        assert_eq!(cursor.start(2, 9), 0);
    }

    #[test]
    fn recovery_error_payload_uses_deterministic_interrupted_id() {
        let text = "The tool call was interrupted before the Harness recorded it as started. Retry it if it is still needed.";
        let failure = ToolError::with_info(
            text,
            "ToolNotStartedError",
            "TOOL_NOT_STARTED",
            None,
            vec![json!({ "type": "text", "text": text })],
        );

        let payload = tool_result_payload(
            StepPosition { turn: 1, step: 1 },
            "missing-call",
            &ToolResult::Error(failure),
            17,
        )
        .unwrap();

        assert_eq!(
            payload["message"]["id"],
            json!("interrupted-tool-result-missing-call-17")
        );
        assert_eq!(
            payload["error"],
            json!({ "name": "ToolNotStartedError", "code": "TOOL_NOT_STARTED" })
        );
        assert!(payload.get("meta").is_none());
    }

    #[test]
    fn unstructured_tool_error_payload_omits_error_info() {
        let failure = ToolError::new(
            "plain failure",
            vec![json!({ "type": "text", "text": "Error: plain failure" })],
        );

        let payload = tool_result_payload(
            StepPosition { turn: 1, step: 1 },
            "plain-call",
            &ToolResult::Error(failure),
            5,
        )
        .unwrap();

        assert!(payload.get("error").is_none());
        assert_eq!(
            payload["message"]["content"],
            json!([{ "type": "text", "text": "Error: plain failure" }])
        );
    }

    /// Link (a) of the live tool chain: the request-payload conversion must
    /// advertise a mirrored legacy tool exactly as the oracle compiled it —
    /// the worker capture carries the `defineTool`-compiled JSON schema, and
    /// `tool_wire` projects it verbatim into the OpenAI function envelope.
    #[test]
    fn tool_wire_projects_compiled_parameters_into_openai_function_shape() {
        let compiled = json!({
            "type": "object",
            "properties": {
                "file_path": { "type": "string", "description": "Path to write." },
                "content": { "type": "string", "description": "Full UTF-8 text content to write." }
            },
            "required": ["file_path", "content"]
        });
        let definition = dsh_core_agent_loop::ToolDefinition {
            name: "write".into(),
            description: "Create or fully replace a UTF-8 text file.".into(),
            parameters: compiled.clone().into(),
            defer_loading: None,
        };

        let wire = super::tool_wire(&definition);

        assert_eq!(
            wire,
            json!({
                "type": "function",
                "function": {
                    "name": "write",
                    "description": "Create or fully replace a UTF-8 text file.",
                    "parameters": compiled,
                }
            })
        );
    }

    /// `request/context` is the wire contract the browser pressure gauge reads:
    /// the client folds `event.data.contextWindow` verbatim, so the projection
    /// must serialize the capacity camelCase and omit it only when the route
    /// advertises none.
    #[test]
    fn request_context_wire_shape_carries_camel_case_context_window() {
        use dsh_core_session::units::u023b::RequestContext;

        let with_window = RequestContext {
            provider: "nvidia-nim".into(),
            model: "nvidia/nemotron-3.5-bolt-e4b".into(),
            context_window: Some(1_000_000),
            system_prompt_update: None,
        };
        assert_eq!(
            json!(with_window),
            json!({
                "provider": "nvidia-nim",
                "model": "nvidia/nemotron-3.5-bolt-e4b",
                "contextWindow": 1_000_000,
            })
        );

        let without_window = RequestContext {
            provider: "nvidia-nim".into(),
            model: "nvidia/nemotron-3.5-bolt-e4b".into(),
            context_window: None,
            system_prompt_update: None,
        };
        let projected = json!(without_window);
        assert!(
            projected.get("contextWindow").is_none(),
            "a missing capacity must omit the key, not null it: {projected}"
        );
    }

    mod context_window_resolution {
        use std::sync::Arc;

        use dsh_core_agent::CancelSource;
        use dsh_core_agent_loop::ModelRoute;
        use dsh_llm_llm::units::u085b::types::{
            GenerateOptions, LlmModelContext, LlmResolvedModelInfo, StreamChunk,
        };
        use dsh_llm_llm::units::u085c::error::LlmError;
        use dsh_llm_llm::units::u085c::runtime::{LlmAdapter, LlmRuntime, LlmStream};
        use dsh_prelude::async_trait;
        use dsh_prelude::futures::StreamExt;
        use tokio_util::sync::CancellationToken;

        use crate::units::u002::composer::OpenAiCompletionsModelAdapter;

        struct CatalogStub {
            context_window: Option<f64>,
        }

        #[async_trait]
        impl LlmAdapter for CatalogStub {
            async fn resolve_model(
                &self,
                provider: &str,
                model: &str,
                _signal: Option<CancellationToken>,
            ) -> Result<LlmResolvedModelInfo, LlmError> {
                Ok(LlmResolvedModelInfo {
                    provider: provider.to_owned(),
                    id: model.to_owned(),
                    name: model.to_owned(),
                    description: None,
                    input_modalities: None,
                    badge: None,
                    context: self
                        .context_window
                        .map(|context_window| LlmModelContext { context_window }),
                    default_max_tokens: None,
                    reasoning: None,
                    system_prompt_update: None,
                    tool_update: None,
                })
            }

            fn stream(&self, _options: GenerateOptions) -> LlmStream {
                dsh_prelude::futures::stream::empty::<Result<StreamChunk, LlmError>>().boxed()
            }
        }

        fn route(provider: &str, model: &str) -> ModelRoute {
            ModelRoute {
                provider: provider.into(),
                model: model.into(),
                reasoning_effort: None,
                max_tokens: None,
            }
        }

        fn catalog_with(providers: &[&str], context_window: Option<f64>) -> Arc<LlmRuntime> {
            let runtime = Arc::new(LlmRuntime::new());
            let registration = runtime
                .register_adapter(
                    &providers
                        .iter()
                        .map(|provider| provider.to_string())
                        .collect::<Vec<_>>(),
                    Arc::new(CatalogStub { context_window }),
                )
                .expect("stub adapter registers");
            // Registration is effect-scoped: dropping the handle unregisters
            // the adapter. Tests keep it for the process lifetime.
            std::mem::forget(registration);
            runtime
        }

        /// The production NIM route is `nvidia-nim` while the catalog owns
        /// `nvidia`; the legacy adapter must resolve capacity through that
        /// alias or the gauge never receives a denominator. This exercises a
        /// model the endpoint table does not describe so the catalog path is
        /// the one under test.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn nvidia_nim_route_resolves_through_the_nvidia_catalog_alias() {
            let catalog = catalog_with(&["nvidia"], Some(262_144.0));
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim().with_model_catalog(catalog);
            let (_source, signal) = CancelSource::new();
            let resolved = adapter
                .resolve_context_window(
                    &route("nvidia-nim", "nvidia/nemotron-3.5-lightning-30b-a3b"),
                    &signal,
                )
                .await
                .expect("resolution succeeds");
            assert_eq!(resolved, Some(262_144));
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn exact_provider_registration_resolves_without_aliasing() {
            let catalog = catalog_with(&["acme"], Some(262_144.0));
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim().with_model_catalog(catalog);
            let (_source, signal) = CancelSource::new();
            let resolved = adapter
                .resolve_context_window(&route("acme", "acme/model"), &signal)
                .await
                .expect("resolution succeeds");
            assert_eq!(resolved, Some(262_144));
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn unregistered_route_yields_no_capacity() {
            let catalog = catalog_with(&["nvidia"], Some(1_000_000.0));
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim().with_model_catalog(catalog);
            let (_source, signal) = CancelSource::new();
            let resolved = adapter
                .resolve_context_window(&route("elsewhere", "x/y"), &signal)
                .await
                .expect("resolution succeeds");
            assert_eq!(resolved, None);
        }

        /// Without any catalog the harness still projects the capacity the
        /// endpoint itself publishes for its validated route — this is the
        /// standalone-deployment shape, where the gauge previously had no
        /// denominator at all.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn missing_catalog_uses_endpoint_published_capacity() {
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim();
            let (_source, signal) = CancelSource::new();
            let resolved = adapter
                .resolve_context_window(
                    &route("nvidia-nim", "nvidia/nemotron-3.5-bolt-e4b"),
                    &signal,
                )
                .await
                .expect("resolution succeeds");
            assert_eq!(resolved, Some(64 * 1024));
        }

        /// Models the endpoint table does not describe keep truthful absence:
        /// no denominator is better than an invented one.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn endpoint_undocumented_model_yields_no_capacity() {
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim();
            let (_source, signal) = CancelSource::new();
            let resolved = adapter
                .resolve_context_window(&route("nvidia-nim", "nvidia/other"), &signal)
                .await
                .expect("resolution succeeds");
            assert_eq!(resolved, None);
        }

        /// The endpoint's own published capacity wins over any catalog answer
        /// for the validated routes the table describes: the installed pi-ai
        /// catalog does not describe these models, so the catalog can only
        /// substitute its `defaultContextWindow` guess — 1M against the
        /// endpoint's enforced 64K ceiling.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn endpoint_published_capacity_wins_over_catalog_guess() {
            let catalog = catalog_with(&["nvidia"], Some(1_000_000.0));
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim().with_model_catalog(catalog);
            let (_source, signal) = CancelSource::new();
            let resolved = adapter
                .resolve_context_window(
                    &route("nvidia-nim", "nvidia/nemotron-3.5-bolt-e4b"),
                    &signal,
                )
                .await
                .expect("resolution succeeds");
            assert_eq!(resolved, Some(64 * 1024));
        }

        /// A catalog hit whose metadata carries no context falls through to
        /// the endpoint table for documented harness routes, and a model the
        /// table does not describe stays absent rather than projecting zero.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn catalog_hit_without_context_metadata_falls_through() {
            let catalog = catalog_with(&["nvidia"], None);
            let adapter = OpenAiCompletionsModelAdapter::nvidia_nim().with_model_catalog(catalog);
            let (_source, signal) = CancelSource::new();
            let documented = adapter
                .resolve_context_window(
                    &route("nvidia-nim", "nvidia/nemotron-3.5-bolt-e4b"),
                    &signal,
                )
                .await
                .expect("resolution succeeds");
            assert_eq!(documented, Some(64 * 1024));
            let undocumented = adapter
                .resolve_context_window(&route("nvidia-nim", "nvidia/other"), &signal)
                .await
                .expect("resolution succeeds");
            assert_eq!(undocumented, None);
        }
    }
}
