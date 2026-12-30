use crate::{CancelCause, Cancellation, units::u029a::AssistantStreamRecord};
use dsh_core::{SessionId, SessionSeq, ToolCallId, events::Message};
use dsh_prelude::shared::{SharedJson, SharedText};
use dsh_prelude::{async_trait, futures::future::BoxFuture, futures::stream::BoxStream, serde_json::Value};
use serde::{Deserialize, Serialize};

/// Structured facts owned by the service that produced the failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code}: {message}")]
pub struct Failure {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(flatten)]
    pub provider: Box<ProviderFailureDetails>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderFailureDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_retry_after_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offload_images: Option<u64>,
    /// Thrown by a plugin around the model call: the worker's key of the error.
    /// Unlike a provider's failure it is never asked about or retried.
    #[serde(skip)]
    pub thrown: Option<String>,
}

impl Failure {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            name: None,
            provider: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepPosition {
    pub turn: u64,
    pub step: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TurnEndReason {
    Completed,
    MaxTokens,
    Blocked,
    Aborted { reason: CancelCause },
    Error { error: Failure },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkStage {
    StepAdmission,
    ToolAdmission,
    Model,
    ToolExecution,
    ToolDisposal,
}

/// The driver reports each failure once and still commits the open step and
/// turn boundaries, so a later turn can start after any failure.
#[derive(Debug, thiserror::Error)]
pub enum TurnError {
    #[error("a turn is already active")]
    Busy,
    #[error("the agent loop is closed")]
    Closed,
    #[error("run_turn requires a Tokio runtime")]
    NoRuntime,
    #[error("the next turn number exceeds the session limit")]
    TurnLimit,
    #[error("the turn worker stopped unexpectedly")]
    WorkerStopped(#[source] dsh_prelude::tokio::task::JoinError),
    #[error("turn {position:?} failed at {stage:?}: {failure}")]
    Work {
        position: StepPosition,
        stage: WorkStage,
        #[source]
        failure: Failure,
    },
    #[error("session effect {operation} failed: {failure}")]
    Session {
        operation: &'static str,
        #[source]
        failure: Failure,
    },
    #[error("{primary}; subsequent settlement also failed: {settlement}")]
    Settlement {
        #[source]
        primary: Box<TurnError>,
        settlement: Box<TurnError>,
    },
}

impl TurnError {
    pub(crate) fn failure(&self) -> &Failure {
        match self {
            Self::Work { failure, .. } | Self::Session { failure, .. } => failure,
            Self::Settlement { primary, .. } => primary.failure(),
            _ => unreachable!("only work and session errors are reported by the driver"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRoute {
    pub provider: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
}

/// A prompt batch containing only system, developer, and user messages.
pub struct TurnInput {
    pub route: ModelRoute,
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    pub name: String,
    pub description: SharedText,
    pub parameters: SharedJson,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub defer_loading: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestHeader {
    pub config: ModelRoute,
    /// Which resolved controls the adapter supplied because the proposed route
    /// left them unset; absent when it supplied none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter_defaults: Option<AdapterDefaults>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolDefinition>,
}

/// Request controls resolved from adapter defaults rather than the proposal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterDefaults {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reasoning_effort: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub max_tokens: bool,
}

impl AdapterDefaults {
    /// Defaults the adapter filled in between `proposed` and `effective`.
    pub fn between(proposed: &ModelRoute, effective: &ModelRoute) -> Option<Self> {
        let defaults = Self {
            reasoning_effort: proposed.reasoning_effort.is_none()
                && effective.reasoning_effort.is_some(),
            max_tokens: proposed.max_tokens.is_none() && effective.max_tokens.is_some(),
        };
        (defaults.reasoning_effort || defaults.max_tokens).then_some(defaults)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderReason {
    Initial,
    Resume,
    Change,
    Series,
}

/// An owned snapshot. Its messages come exclusively from the committed session projection.
#[derive(Clone)]
pub struct ModelRequest {
    pub session_id: SessionId,
    pub position: StepPosition,
    pub header: RequestHeader,
    pub messages: Vec<ModelMessage>,
    /// The Session's tool declarations over time, for a request that continues it.
    pub tool_history: Option<SharedJson>,
}

/// A projected message with the metadata needed to replay an assistant
/// response or correlate a tool result with its provider-issued call id.
#[derive(Clone)]
pub struct ModelMessage {
    pub message: Message,
    pub replay_state: Option<ReplayState>,
    pub tool_call_id: Option<ToolCallId>,
    pub is_error: bool,
}

impl From<Message> for ModelMessage {
    fn from(message: Message) -> Self {
        Self {
            message,
            replay_state: None,
            tool_call_id: None,
            is_error: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolRequest {
    pub id: ToolCallId,
    pub name: String,
    /// Raw provider arguments. The tool adapter owns schema validation.
    pub arguments: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockType {
    Text,
    Reasoning,
    ToolCall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ContentBlock {
    Text { text: String },
    Reasoning { text: String },
    ToolCall(ToolRequest),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum FinishReason {
    Stop,
    ToolCalls,
    MaxTokens {
        /// The cap the reply was cut at, when the model call lowered the
        /// configured one to the room left in the context window.
        #[serde(default, rename = "maxTokens", skip_serializing_if = "Option::is_none")]
        max_tokens: Option<u64>,
    },
    Aborted { failure: Failure },
    Error { failure: Failure },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayState {
    pub response: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<Value>>,
}

/// Durable payload recorded before one provider-routed retry wait.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmRetryEvent {
    pub retry_id: String,
    pub turn: u64,
    pub step: u64,
    pub provider: String,
    pub mode: String,
    pub policy_key: String,
    pub retry: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_retries: Option<u64>,
    pub delay_ms: f64,
    pub failure: Failure,
}

/// Durable transition recorded after one retry delay completes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmRetryStartedEvent {
    pub retry_id: String,
    pub turn: u64,
    pub step: u64,
    pub retry: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum StreamChunk {
    BlockStart {
        index: u64,
        block_type: BlockType,
    },
    TextDelta {
        index: u64,
        text: String,
    },
    ReasoningDelta {
        index: u64,
        text: String,
    },
    ToolCallDelta {
        index: u64,
        id: ToolCallId,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        arguments_delta: String,
    },
    BlockEnd {
        index: u64,
        block: ContentBlock,
    },
    Usage {
        usage: TokenUsage,
    },
    Finish {
        reason: FinishReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        replay_state: Option<ReplayState>,
    },
}

/// Attempt identities are local to one attached session driver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttemptId(pub(crate) String);

impl AttemptId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AssistantFrame {
    Start {
        attempt_id: AttemptId,
        revision: u64,
        #[serde(flatten)]
        position: StepPosition,
    },
    Chunk {
        attempt_id: AttemptId,
        revision: u64,
        index: usize,
        time: i64,
        chunk: StreamChunk,
    },
    End {
        attempt_id: AttemptId,
        revision: u64,
        index: usize,
        outcome: AssistantSettlement,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AssistantSettlement {
    Committed {
        event_type: AssistantEventType,
        seq: SessionSeq,
    },
    Abandoned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssistantEventType {
    #[serde(rename = "assistant/message")]
    Message,
    #[serde(rename = "assistant/attempt")]
    Attempt,
}

#[derive(Debug)]
pub struct AssistantMessage {
    pub position: StepPosition,
    pub route: ModelRoute,
    pub blocks: Vec<ContentBlock>,
    pub interrupted: bool,
    pub usage: Option<TokenUsage>,
    pub replay_state: Option<ReplayState>,
    pub stream: Vec<AssistantStreamRecord>,
}

/// Cancellation outcome for a call whose tool body never started.
pub const TOOL_ABORTED_BEFORE_DISPATCH: &str = "ABORTED_BEFORE_DISPATCH";

/// A model-visible tool failure with the exact content and durable error
/// identity settled by the tool pipeline or by conservative recovery.
#[derive(Debug, Clone)]
pub struct ToolError {
    pub message: String,
    pub name: Option<String>,
    pub code: Option<String>,
    pub reason: Option<String>,
    pub content: Vec<Value>,
    pub meta: Option<Value>,
}

impl ToolError {
    pub fn new(message: impl Into<String>, content: Vec<Value>) -> Self {
        Self {
            message: message.into(),
            name: None,
            code: None,
            reason: None,
            content,
            meta: None,
        }
    }

    pub fn with_info(
        message: impl Into<String>,
        name: impl Into<String>,
        code: impl Into<String>,
        reason: Option<String>,
        content: Vec<Value>,
    ) -> Self {
        Self {
            message: message.into(),
            name: Some(name.into()),
            code: Some(code.into()),
            reason,
            content,
            meta: None,
        }
    }
}

#[derive(Debug)]
pub enum ToolOutcome {
    Success { output: Value, concludes_turn: bool },
    Failed(ToolError),
    Interrupted,
}

/// Model-visible outcome after dispatch or conservative recovery of a pending call.
#[derive(Debug)]
pub enum ToolResult {
    Output(Value),
    Error(ToolError),
}

#[derive(Debug)]
pub enum TurnEvent {
    TurnStart {
        turn: u64,
    },
    StepStart(StepPosition),
    Input {
        position: StepPosition,
        message: Message,
    },
    RequestHeader {
        header: RequestHeader,
        reason: HeaderReason,
        starts_series: bool,
    },
    /// The offered tools differ from those of the previous header, by name.
    ToolsChanged {
        position: StepPosition,
        header_seq: SessionSeq,
        added: Vec<String>,
        removed: Vec<String>,
    },
    AssistantMessage(AssistantMessage),
    AssistantAttempt {
        position: StepPosition,
        stream: Vec<AssistantStreamRecord>,
    },
    LlmRetry(LlmRetryEvent),
    LlmRetryStarted(LlmRetryStartedEvent),
    ToolCall {
        position: StepPosition,
        call: ToolRequest,
    },
    ToolResult {
        position: StepPosition,
        call_id: ToolCallId,
        call_seq: Option<SessionSeq>,
        result: ToolResult,
    },
    StepEnd(StepPosition),
    TurnEnd {
        turn: u64,
        reason: TurnEndReason,
    },
}

impl TurnEvent {
    pub fn kind(&self) -> &'static str {
        use dsh_core::events::MessageRole;
        match self {
            Self::TurnStart { .. } => "turn/start",
            Self::StepStart(_) => "step/start",
            Self::Input { message, .. } => match message.role {
                MessageRole::System => "system/message",
                MessageRole::Developer => "developer/message",
                MessageRole::User => "user/message",
                MessageRole::Assistant => "assistant/message",
                MessageRole::Tool => "tool/result",
            },
            Self::RequestHeader { .. } => "request/header",
            Self::ToolsChanged { .. } => "developer/message",
            Self::AssistantMessage(_) => "assistant/message",
            Self::AssistantAttempt { .. } => "assistant/attempt",
            Self::LlmRetry(_) => "llm/retry",
            Self::LlmRetryStarted(_) => "llm/retry-started",
            Self::ToolCall { .. } => "tool/call",
            Self::ToolResult { .. } => "tool/result",
            Self::StepEnd(_) => "step/end",
            Self::TurnEnd { .. } => "turn/end",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PreStepDecision {
    Reject,
    Enter {
        messages: Vec<Message>,
        starts_request_series: bool,
    },
}

#[derive(Clone)]
pub struct PreStepHookInput {
    pub position: StepPosition,
    pub messages: Vec<Message>,
    pub signal: Cancellation,
    pub model_selection: ModelRoute,
}

#[derive(Clone)]
pub struct RequestHookInput {
    pub position: StepPosition,
    pub signal: Cancellation,
}

#[derive(Clone)]
pub struct RequestErrorHookInput {
    pub position: StepPosition,
    pub provider: String,
    pub failure: Failure,
    pub retry_policy: Option<Value>,
    pub signal: Cancellation,
}

/// One finished model request, told before its reply is logged. A failed one
/// is already logged as an attempt.
#[derive(Clone)]
pub struct RequestFinishHookInput {
    pub position: StepPosition,
    pub attempt_id: AttemptId,
    /// The call config the request was sent with.
    pub config: ModelRoute,
    pub reason: FinishReason,
    pub usage: Option<TokenUsage>,
    /// Epoch milliseconds around the request and the reading of its stream.
    pub start_time: i64,
    pub end_time: i64,
    pub retry_policy: Option<Value>,
    pub signal: Cancellation,
}

/// Runs once the discarded attempt is logged, before the request goes out
/// again. Told `false`, it only drops what it holds.
pub type BeforeResend = Box<dyn FnOnce(bool) -> BoxFuture<'static, Result<(), Failure>> + Send>;

/// A listener's wish to send the finished request again.
pub struct RequestFinishRetry {
    pub before_resend: Option<BeforeResend>,
}

impl RequestFinishRetry {
    pub(crate) async fn prepare(self, send: bool) -> Result<(), Failure> {
        match self.before_resend {
            Some(before_resend) => before_resend(send).await,
            None => Ok(()),
        }
    }
}

/// A reply cut at an output cap that the model call had lowered.
#[derive(Clone)]
pub struct CutReplyHookInput {
    pub position: StepPosition,
    pub signal: Cancellation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestErrorAction {
    Retry,
}

#[derive(Clone)]
pub struct TurnStoppingHookInput {
    pub turn: u64,
    pub signal: Cancellation,
}

/// Turn-scoped orchestration hooks. Implementations compose listener chains;
/// these methods are the terminal decisions consumed by the driver.
#[async_trait]
pub trait TurnHooks: Send + Sync {
    async fn pre_step(
        &self,
        input: PreStepHookInput,
        fallback_messages: Vec<Message>,
    ) -> Result<PreStepDecision, Failure> {
        let _ = input;
        Ok(PreStepDecision::Enter {
            messages: fallback_messages,
            starts_request_series: false,
        })
    }

    async fn request(
        &self,
        input: RequestHookInput,
        proposed: ModelRoute,
    ) -> Result<ModelRoute, Failure> {
        let _ = input;
        Ok(proposed)
    }

    async fn request_error(
        &self,
        input: RequestErrorHookInput,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        let _ = input;
        Ok(None)
    }

    /// Told of every finished model request. An answer discards its reply and
    /// sends the request again.
    async fn request_finish(
        &self,
        input: RequestFinishHookInput,
    ) -> Result<Option<RequestFinishRetry>, Failure> {
        let _ = input;
        Ok(None)
    }

    /// Whether to discard a cut reply and send its request again. The reply
    /// is kept and ends the turn otherwise.
    async fn resend_cut_reply(&self, input: CutReplyHookInput) -> bool {
        let _ = input;
        false
    }

    /// Runs once the discarded reply is logged, before the request goes out again.
    async fn before_resend(&self, input: CutReplyHookInput) {
        let _ = input;
    }

    async fn turn_stopping(&self, input: TurnStoppingHookInput) -> Result<(), Failure> {
        let _ = input;
        Ok(())
    }
}

pub struct NoopTurnHooks;

#[async_trait]
impl TurnHooks for NoopTurnHooks {}

#[derive(Debug)]
pub struct BatchToolOutcome {
    pub call_id: ToolCallId,
    pub outcome: ToolOutcome,
}

/// Ordered settlement for one batch. `events_committed` means the executor has
/// already durably committed the matching `tool/call`/`tool/result` records.
#[derive(Debug)]
pub struct StepToolBatch {
    pub outcomes: Vec<BatchToolOutcome>,
    pub concluded: bool,
    pub additional_contexts: Vec<Message>,
    pub events_committed: bool,
    pub scheduler_failure: Option<Failure>,
}

/// Commit/projection boundary supplied by the owning Session.
#[async_trait]
pub trait TurnSession: Send + Sync {
    /// Returns the committed sequence only after the committed view includes the event.
    /// Failure makes the committed boundary uncertain and stops further writes by this driver.
    async fn commit(&self, event: TurnEvent) -> Result<SessionSeq, Failure>;
    async fn current_header(&self) -> Result<Option<RequestHeader>, Failure>;
    async fn model_messages(&self) -> Result<Vec<ModelMessage>, Failure>;
    /// Oracle `Session.toolHistory()`.
    async fn tool_history(&self) -> Result<Option<SharedJson>, Failure> {
        Ok(None)
    }

    /// Persist changed route metadata after admitting an attempt.
    async fn record_request_context(
        &self,
        _route: &ModelRoute,
        _context_window: Option<u64>,
        _system_prompt_in_history: bool,
    ) -> Result<(), Failure> {
        Ok(())
    }

    /// Why no step can run at all, such as an agent without a model.
    fn step_refusal(&self) -> Option<Failure> {
        None
    }

    /// Give back the input claimed for a step that never started.
    async fn return_claimed_input(&self) -> Result<(), Failure> {
        Ok(())
    }

    /// The model of the next step, given the one of the step before it. A switch
    /// during a turn applies to the steps that follow.
    fn step_route(&self, previous: &ModelRoute) -> ModelRoute {
        previous.clone()
    }

    /// Session-owned additions offered to the pre-step waterfall fallback.
    /// Implementations can use this seam to assemble prompt-scoped context.
    async fn prepare_step_input(
        &self,
        _position: StepPosition,
        claimed: Vec<Message>,
    ) -> Result<Vec<Message>, Failure> {
        Ok(claimed)
    }

    /// Admits system-prompt/runtime-context/input state for one model attempt.
    /// The default preserves the original input-only behavior.
    async fn admit_model_attempt(
        &self,
        position: StepPosition,
        messages: &[Message],
        first_attempt: bool,
    ) -> Result<(), Failure> {
        if first_attempt {
            for message in messages {
                self.commit(TurnEvent::Input {
                    position,
                    message: message.clone(),
                })
                .await?;
            }
        }
        Ok(())
    }

    /// Generation of the committed surface used to decide series headers.
    fn surface_content_generation(&self) -> Result<u64, Failure> {
        Ok(0)
    }

    /// Remove the complete pending next-step input batch for the upcoming step.
    /// The oracle's durable inbox claim is atomic with its splice commits; the
    /// owner must not include next-turn followups in this batch. The driver
    /// calls this only after the previous step has settled.
    async fn claim_step_input(&self, position: StepPosition) -> Result<Vec<Message>, Failure>;

    /// Record an error result for each tool call of the failed open step that
    /// has none. The driver calls this before it commits `step/end`.
    async fn settle_open_tool_calls(&self) -> Result<(), Failure> {
        Ok(())
    }

    /// Ordered transient notification. The observer must return promptly and without panicking.
    fn publish_assistant_frame(&self, frame: AssistantFrame);

    /// Reports an execution failure even if the caller stopped awaiting the turn.
    fn report_turn_error(&self, turn: u64, error: &TurnError);
}

pub type ModelStream = BoxStream<'static, Result<StreamChunk, Failure>>;

/// Picks a reasoning effort from the resolved model's supported effort ids,
/// listed in the route's declared order; `None` keeps the route's own effort.
pub type ReasoningEffortSelector = dyn Fn(&[String]) -> Option<String> + Send + Sync;

#[async_trait]
pub trait ModelAdapter: Send + Sync {
    /// Binds the route before admitting model-visible input. During cancellation,
    /// preparation returns only after its own pending work has settled.
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure>;

    /// Binds the route after `select` chooses its reasoning effort from the
    /// resolved model's supported efforts, as the oracle's `prepareCall`
    /// configure callback does. Defaults and validation apply to the result.
    /// An adapter without model reasoning metadata prepares the route as given.
    async fn prepare_selecting_effort(
        &self,
        route: &ModelRoute,
        select: &ReasoningEffortSelector,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        let _ = select;
        self.prepare(route, signal).await
    }
}

pub trait PreparedModel: Send + Sync {
    /// Effective route and resolved controls for the request header.
    fn route(&self) -> &ModelRoute;

    /// Capacity of the prepared route, when the adapter advertises one.
    fn context_window(&self) -> Option<u64> {
        None
    }

    /// Whether the route incorporates updated system instructions in the
    /// conversation history (`systemPromptUpdate: "in-history"`).
    fn system_prompt_in_history(&self) -> bool {
        false
    }

    /// Resolved request-error retry policy supplied by the adapter, when any.
    fn retry_policy(&self) -> Option<Value> {
        None
    }

    /// Opens one stream. Pending provider work lives in the stream and is released
    /// when it is dropped, including cancellation between chunks.
    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        signal: Cancellation,
    ) -> Result<ModelStream, Failure>;
}

#[async_trait]
pub trait ToolResolver: Send + Sync {
    /// Owns route-specific admission. An error leaves no step resources acquired.
    async fn resolve(
        &self,
        position: StepPosition,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn StepTools>, Failure>;
}

#[async_trait]
pub trait StepTools: Send + Sync {
    fn definitions(&self) -> &[ToolDefinition];

    /// Enforces step admission and tool authorization before running the call.
    /// Returns after the call settles. Expected per-tool errors are model-visible
    /// outcomes. An infrastructure error leaves the outcome unknown.
    async fn execute(
        &self,
        call: &ToolRequest,
        signal: &Cancellation,
    ) -> Result<ToolOutcome, Failure>;

    /// Whether this step executor owns canonical bounded batch settlement.
    fn supports_parallel_batch(&self) -> bool {
        false
    }

    /// Executes one model-ordered batch. Implementations that return
    /// `events_committed` must commit every call/result in model order.
    async fn execute_batch(
        &self,
        _calls: &[ToolRequest],
        _signal: &Cancellation,
    ) -> Result<StepToolBatch, Failure> {
        Err(Failure::new(
            "TOOL_BATCH_UNSUPPORTED",
            "this step tool executor does not support canonical batch execution",
        ))
    }

    /// Releases this step's admission resources and waits for their cleanup.
    /// Failure reports cleanup errors after all owned work has settled.
    async fn dispose(self: Box<Self>) -> Result<(), Failure>;
}
