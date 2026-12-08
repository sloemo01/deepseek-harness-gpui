//! Native compaction wiring for one live Agent.
//!
//! The replay-aware engine in `dsh-compaction-compaction-basic` works against an
//! in-memory `Session` facade. This module binds it to the durable Agent log and
//! the composer's model adapter:
//!
//! - [`DurableSessionBridge`] rebuilds the facade from the Agent's events and
//!   writes every appended event through to the Agent, so `compaction/start`,
//!   `compaction/summary`, the replacement `user/message` and `compaction/end`
//!   reach the log at the same points as the TypeScript transaction.
//! - [`AgentTokenMeter`] prices the surface with `dsh-llm-token-meter`.
//! - [`AdapterStreamProvider`] and [`AdapterModelInfo`] run summaries and
//!   capacity lookups through the composer's [`ModelAdapter`].
//! - [`CompactionPreStepListener`] and [`CompactionRequestErrorListener`] are the
//!   `agent/pre-step` pressure and `agent/request-error` overflow listeners.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use dsh_compaction_compaction_basic::units::u032a::{
    BasicCompactionConfig, BasicCompactionEngine, CancellationToken as CompactToken,
    CompactionError, CompactionTransactionResult, CompactionTrigger, EpochHeader as CompactHeader,
    FinishReason as CompactFinish, GenerateOptions, HarnessError, LlmStreamProvider,
    ManualCompactionError, ManualCompactionErrorCode, Message as CompactMessage, ModelContextInfo,
    ModelInfoProvider, Session as FacadeSession, SessionEvent as FacadeEvent,
    StreamChunk as CompactChunk, SummaryRoute, SurfaceOp, TokenMeasurement as CompactMeasurement,
    TokenMeter as CompactMeter, TokenNode, TokenUsage as CompactUsage,
    ToolResultPruner as CompactPruner, resolve_target_policy,
};
use dsh_compaction_compaction_tool_result_pruner::units::u025a::{
    ShadowPriceData, ToolResultPruneConfig, ToolResultPruneSession, ToolResultPruner,
    ToolResultSurfaceEvent,
};
use dsh_core::events::EventEnvelope;
use dsh_core_agent::{Agent, CancelSource, Cancellation};
use dsh_core_agent_loop::{
    Failure, ModelAdapter, ModelMessage, ModelRequest, ModelRoute, PreStepDecision,
    PreStepHookInput, RequestErrorAction, RequestErrorHookInput, RequestHeader, StepPosition,
    StreamChunk, ToolDefinition,
};
use dsh_llm_token_meter::units::u090b::{
    EpochHeader as MeterHeader, TokenMeter as RealMeter, TokenMeterEvent,
};
use dsh_prelude::async_trait;
use dsh_prelude::futures::stream::BoxStream;
use dsh_prelude::futures::{StreamExt, stream};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;

use super::composer::{PreStepListener, PreStepNext, RequestErrorListener, RequestErrorNext};

/// Compaction configuration published by the `compaction-basic` plugin as the
/// `compaction` service and consumed by the turn composition.
#[derive(Default)]
pub struct CompactionSettings {
    /// Basic compaction policy.
    pub config: BasicCompactionConfig,
    /// Tool-result pruning policy; `None` while no pruner plugin is mounted.
    pub prune: Mutex<Option<ToolResultPruneConfig>>,
    /// Per-agent resolvers that have bound these settings, for manual `/compact`.
    hosts: Mutex<Vec<std::sync::Weak<CompactionHost>>>,
}

impl CompactionSettings {
    /// Settings with a validated configuration and no pruner.
    pub fn new(config: BasicCompactionConfig) -> Self {
        Self {
            config,
            prune: Mutex::new(None),
            hosts: Mutex::new(Vec::new()),
        }
    }

    fn register_host(&self, host: &Arc<CompactionHost>) {
        let mut hosts = self.hosts.lock().expect("compaction hosts poisoned");
        hosts.retain(|existing| existing.strong_count() > 0);
        if !hosts
            .iter()
            .any(|existing| std::ptr::eq(existing.as_ptr(), Arc::as_ptr(host)))
        {
            hosts.push(Arc::downgrade(host));
        }
    }

    /// The engine bound to the Agent with session id `agent_id`, once the agent has resolved these settings.
    pub fn engine_for_agent(&self, agent_id: &str) -> Option<Arc<NativeCompaction>> {
        let hosts: Vec<_> = self
            .hosts
            .lock()
            .expect("compaction hosts poisoned")
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .collect();
        hosts
            .into_iter()
            .find(|host| host.agent.id().as_str() == agent_id)
            .and_then(|host| host.current())
    }

    /// Record the pruner policy once the pruner plugin mounts.
    pub fn set_prune(&self, prune: ToolResultPruneConfig) {
        *self.prune.lock().expect("compaction prune poisoned") = Some(prune);
    }

    fn prune(&self) -> Option<ToolResultPruneConfig> {
        *self.prune.lock().expect("compaction prune poisoned")
    }
}

/// Resolves the compaction engine for one Agent at each hook call: the host
/// profile's service first, otherwise the service mounted by the Agent's preset.
pub struct CompactionHost {
    agent: Arc<Agent>,
    model: Arc<dyn ModelAdapter>,
    fixed: Option<Arc<CompactionSettings>>,
    presets: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
    image_offload: Option<Arc<super::image_offload::ImageOffloadRecovery>>,
    cache: Mutex<
        Option<(
            Arc<CompactionSettings>,
            Option<ToolResultPruneConfig>,
            Arc<NativeCompaction>,
        )>,
    >,
}

impl CompactionHost {
    /// Bind the resolver for one Agent.
    pub fn new(
        agent: Arc<Agent>,
        model: Arc<dyn ModelAdapter>,
        fixed: Option<Arc<CompactionSettings>>,
        presets: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
        image_offload: Option<Arc<super::image_offload::ImageOffloadRecovery>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            agent,
            model,
            fixed,
            presets,
            image_offload,
            cache: Mutex::new(None),
        })
    }

    /// The engine for the currently mounted settings, or `None` when compaction is not mounted.
    pub fn current(self: &Arc<Self>) -> Option<Arc<NativeCompaction>> {
        let settings = self.fixed.clone().or_else(|| {
            let presets = self.presets.as_ref()?;
            let service = presets
                .service_for_scope(self.agent.scope_key().id(), "compaction")
                .ok()??;
            service.downcast::<CompactionSettings>().ok()
        })?;
        settings.register_host(self);
        let prune = settings.prune();
        let mut cache = self.cache.lock().expect("compaction cache poisoned");
        if let Some((cached, cached_prune, engine)) = cache.as_ref()
            && Arc::ptr_eq(cached, &settings)
            && *cached_prune == prune
        {
            return Some(engine.clone());
        }
        match NativeCompaction::new(
            self.agent.clone(),
            self.model.clone(),
            &settings.config,
            prune,
            Arc::new(super::image_offload::ImageOffloadSummaryRecovery {
                agent: self.agent.clone(),
                fixed: self.image_offload.clone(),
                presets: self.presets.clone(),
            }),
        ) {
            Ok(engine) => {
                *cache = Some((settings, prune, engine.clone()));
                Some(engine)
            }
            Err(error) => {
                warn(format!("invalid compaction configuration: {error}"));
                None
            }
        }
    }
}

/// Failure code the provider adapter reports for a canonical context overflow.
pub const CONTEXT_WINDOW_EXCEEDED_CODE: &str = "CONTEXT_WINDOW_EXCEEDED";

fn warn(message: impl std::fmt::Display) {
    eprintln!("[compaction] {message}");
}

fn to_facade_event(event: &EventEnvelope) -> FacadeEvent {
    let mut extra = std::collections::BTreeMap::new();
    extra.insert("time".to_owned(), json!(event.time));
    FacadeEvent {
        seq: event.seq.get() as i64,
        event_type: event.kind.clone(),
        data: event.data.clone(),
        surface_op: event
            .surface_op
            .clone()
            .and_then(|op| serde_json::from_value::<SurfaceOp>(op).ok()),
        source_event_seqs: event
            .source_event_seqs
            .as_ref()
            .and_then(|seqs| serde_json::from_value(seqs.clone()).ok())
            .unwrap_or_default(),
        extra,
    }
}

/// Rebuilds the engine's Session facade from the Agent log and writes new events through.
pub struct DurableSessionBridge;

impl DurableSessionBridge {
    /// Snapshot the Agent log into a facade whose appends are durable.
    pub fn open(agent: &Arc<Agent>) -> FacadeSession {
        let events: Vec<FacadeEvent> = agent.events().iter().map(to_facade_event).collect();
        let session = FacadeSession::from_events(agent.id().as_str().to_owned(), events);
        if let Some(header) = agent
            .request_header()
            .and_then(|value| serde_json::from_value::<CompactHeader>(value).ok())
        {
            session.set_request_header(header);
        }
        let projector = agent.clone();
        session.set_message_projector(Arc::new(move |event: &FacadeEvent| {
            let seq = usize::try_from(event.seq).ok()?;
            let live = projector.session();
            let durable = live.events_from(seq, 1).into_iter().next()?;
            if durable.seq.get() as i64 != event.seq {
                return None;
            }
            live.derive_event_message(&durable).ok()
        }));
        let reader = agent.clone();
        session.set_event_sync(Arc::new(move |from| {
            reader.events().iter().skip(from).map(to_facade_event).collect()
        }));
        let writer = agent.clone();
        session.set_event_sink(Arc::new(move |event: &FacadeEvent| {
            let committed = match &event.surface_op {
                Some(op) => writer.append_surface_event(
                    &event.event_type,
                    event.data.clone(),
                    serde_json::to_value(op).map_err(|error| error.to_string())?,
                    (!event.source_event_seqs.is_empty()).then(|| json!(event.source_event_seqs)),
                ),
                None => writer.append_event(&event.event_type, event.data.clone()),
            }
            .map_err(|error| error.to_string())?;
            Ok(committed.seq.get() as i64)
        }));
        session
    }
}

/// Token meter backed by the replay-aware `dsh-llm-token-meter` service.
pub struct AgentTokenMeter {
    meter: Mutex<RealMeter>,
}

impl Default for AgentTokenMeter {
    fn default() -> Self {
        Self {
            meter: Mutex::new(RealMeter::default()),
        }
    }
}

impl CompactMeter for AgentTokenMeter {
    fn measure(
        &self,
        session: &FacadeSession,
        header: Option<&CompactHeader>,
    ) -> CompactMeasurement {
        let events: Vec<TokenMeterEvent> = session
            .events()
            .into_iter()
            .map(|event| {
                let time = event
                    .extra
                    .get("time")
                    .and_then(Value::as_i64)
                    .unwrap_or(event.seq);
                TokenMeterEvent {
                    kind: event.event_type,
                    seq: event.seq as u64,
                    time,
                    data: event.data,
                    surface_op: event
                        .surface_op
                        .and_then(|op| serde_json::to_value(op).ok()),
                    source_event_seqs: (!event.source_event_seqs.is_empty())
                        .then(|| json!(event.source_event_seqs)),
                    ignorable: None,
                }
            })
            .collect();
        let meter_header = header
            .and_then(|header| serde_json::to_value(header).ok())
            .and_then(|value| serde_json::from_value::<MeterHeader>(value).ok());
        let measured = self.meter.lock().expect("token meter poisoned").measure(
            &session.id(),
            &events,
            meter_header.as_ref(),
        );
        match measured {
            Ok(measurement) => CompactMeasurement {
                total_tokens: measurement.total_tokens.ceil() as u64,
                nodes: measurement
                    .nodes
                    .iter()
                    .map(|node| TokenNode {
                        seq: node.seq as i64,
                        tokens: node.tokens.ceil() as u64,
                        heuristic_tokens: node.heuristic_tokens,
                    })
                    .collect(),
            },
            Err(error) => {
                warn(format!("token meter failed: {error}"));
                CompactMeasurement::default()
            }
        }
    }

    fn estimate_message(&self, message: &CompactMessage) -> u64 {
        serde_json::to_value(message)
            .ok()
            .and_then(|value| serde_json::from_value(value).ok())
            .map(|message| {
                self.meter
                    .lock()
                    .expect("token meter poisoned")
                    .estimate_message(&message)
            })
            .unwrap_or(0)
    }
}

/// Shared cancellation slot refreshed by each hook call and read by the model seams.
#[derive(Clone, Default)]
pub struct SignalSlot(Arc<Mutex<Option<Cancellation>>>);

impl SignalSlot {
    fn set(&self, signal: Cancellation) {
        *self.0.lock().expect("signal slot poisoned") = Some(signal);
    }

    fn get(&self) -> Cancellation {
        self.0
            .lock()
            .expect("signal slot poisoned")
            .clone()
            .unwrap_or_else(|| CancelSource::new().1)
    }
}

fn failure_value(failure: &Failure) -> Value {
    let mut value = json!({ "code": failure.code, "message": failure.message });
    if let Some(count) = failure.provider.offload_images {
        value["offloadImages"] = json!(count);
    }
    value
}

fn harness_error(failure: &Failure) -> HarnessError {
    let mut error = HarnessError::new(failure.message.clone(), failure.code.clone());
    error.offload_images = failure.provider.offload_images;
    error
}

/// One-shot summarization stream over the composer's [`ModelAdapter`].
pub struct AdapterStreamProvider {
    model: Arc<dyn ModelAdapter>,
    agent: Arc<Agent>,
    signal: SignalSlot,
}

fn convert<T: serde::de::DeserializeOwned>(value: &impl serde::Serialize) -> Option<T> {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| serde_json::from_value(value).ok())
}

fn map_chunk(chunk: StreamChunk) -> Option<CompactChunk> {
    let value = serde_json::to_value(&chunk).ok()?;
    if value.get("type").and_then(Value::as_str) == Some("finish") {
        let reason = value.get("reason").cloned().unwrap_or(Value::Null);
        let kind = reason.get("kind").and_then(Value::as_str).unwrap_or("stop");
        let finish = match reason.get("failure") {
            Some(failure) => CompactFinish::failure(kind, failure.clone()),
            None => CompactFinish {
                kind: kind.to_owned(),
                failure: None,
                extra: Default::default(),
            },
        };
        return Some(CompactChunk::Finish {
            reason: finish,
            replay_state: value.get("replayState").cloned(),
        });
    }
    if let Some(usage) = value.get("usage")
        && value.get("type").and_then(Value::as_str) == Some("usage")
    {
        return serde_json::from_value::<CompactUsage>(usage.clone())
            .ok()
            .map(|usage| CompactChunk::Usage { usage });
    }
    serde_json::from_value(value).ok()
}

impl LlmStreamProvider for AdapterStreamProvider {
    fn stream(&self, options: GenerateOptions) -> BoxStream<'static, CompactChunk> {
        let model = self.model.clone();
        let session_id = self.agent.id();
        let signal = self.signal.get();
        let route = ModelRoute {
            provider: options.provider.clone(),
            model: options.model.clone(),
            reasoning_effort: None,
            max_tokens: options.max_tokens,
        };
        stream::once(async move {
            let failed = |failure: Failure| {
                stream::iter(vec![CompactChunk::Finish {
                    reason: CompactFinish::failure("error", failure_value(&failure)),
                    replay_state: None,
                }])
                .boxed()
            };
            let prepared = match model.prepare(&route, &signal).await {
                Ok(prepared) => prepared,
                Err(error) => return failed(error),
            };
            let tools: Vec<ToolDefinition> = options
                .tools
                .iter()
                .flatten()
                .filter_map(|tool| serde_json::from_value(tool.clone()).ok())
                .collect();
            let messages = options
                .messages
                .iter()
                .filter_map(|message| {
                    let value = serde_json::to_value(message).ok()?;
                    let tool_call_id = value
                        .get("source")
                        .and_then(|source| source.get("callId"))
                        .and_then(Value::as_str)
                        .map(Into::into);
                    let is_error = value.get("isError").and_then(Value::as_bool) == Some(true);
                    Some(ModelMessage {
                        message: serde_json::from_value(value).ok()?,
                        replay_state: None,
                        tool_call_id: if message.role == "tool" {
                            tool_call_id
                        } else {
                            None
                        },
                        is_error,
                    })
                })
                .collect();
            let request = ModelRequest {
                session_id,
                position: StepPosition { turn: 0, step: 0 },
                header: RequestHeader {
                    config: route,
                    adapter_defaults: None,
                    tools,
                },
                messages,
            };
            match prepared.stream(request, signal) {
                Ok(chunks) => chunks
                    .filter_map(|chunk| async move {
                        match chunk {
                            Ok(chunk) => map_chunk(chunk),
                            Err(failure) => Some(CompactChunk::Finish {
                                reason: CompactFinish::failure("error", failure_value(&failure)),
                                replay_state: None,
                            }),
                        }
                    })
                    .boxed(),
                Err(error) => failed(error),
            }
        })
        .flatten()
        .boxed()
    }
}

/// Context capacity lookup through the composer's model adapter.
pub struct AdapterModelInfo {
    model: Arc<dyn ModelAdapter>,
    signal: SignalSlot,
}

#[async_trait]
impl ModelInfoProvider for AdapterModelInfo {
    async fn resolve_model_info(
        &self,
        provider: &str,
        model: &str,
        _signal: Option<&CompactToken>,
    ) -> Result<ModelContextInfo, HarnessError> {
        let route = ModelRoute {
            provider: provider.to_owned(),
            model: model.to_owned(),
            reasoning_effort: None,
            max_tokens: None,
        };
        let prepared = self
            .model
            .prepare(&route, &self.signal.get())
            .await
            .map_err(|failure| harness_error(&failure))?;
        Ok(ModelContextInfo {
            context_window: prepared.context_window(),
            default_max_tokens: None,
        })
    }
}

struct PruneFacade<'a>(&'a FacadeSession);

impl ToolResultPruneSession for PruneFacade<'_> {
    fn surface_nodes(&self) -> Vec<u64> {
        self.0
            .surface_nodes()
            .into_iter()
            .map(|seq| seq as u64)
            .collect()
    }

    fn tool_result_event_at(&self, seq: u64) -> Option<ToolResultSurfaceEvent> {
        let event = self.0.event_at(seq as i64)?;
        if event.event_type != "tool/result" {
            return None;
        }
        let message = self.0.derive_event_message(&event)?;
        Some(ToolResultSurfaceEvent {
            seq,
            data: event.data,
            message: convert(&message)?,
        })
    }

    fn append_shadow_price(&mut self, data: ShadowPriceData) -> u64 {
        self.0
            .append("compaction/prune", json!(data), None, Vec::new())
            .seq as u64
    }

    fn append_tool_result_replacement(
        &mut self,
        original_seq: u64,
        data: Value,
    ) -> Result<u64, String> {
        let seq = original_seq as i64;
        Ok(self
            .0
            .append(
                "tool/result",
                data,
                Some(SurfaceOp::replace(seq, seq)),
                vec![seq],
            )
            .seq as u64)
    }
}

/// Model-free tool-result pruner bound to the engine's token meter.
pub struct NativePruner {
    pruner: ToolResultPruner,
    meter: Arc<AgentTokenMeter>,
}

impl CompactPruner for NativePruner {
    fn prune_session(&self, session: &FacadeSession) {
        let mut facade = PruneFacade(session);
        let meter = &self.meter;
        if let Err(error) = self.pruner.prune_session(&mut facade, |message| {
            convert(message)
                .map(|message: CompactMessage| meter.estimate_message(&message))
                .unwrap_or(0)
        }) {
            warn(format!("tool-result pruning failed: {error}"));
        }
    }
}

#[derive(Default)]
struct OverflowState {
    retries: u64,
    /// Event count when the counter last changed; a later assistant message resets it.
    marked_len: usize,
}

/// Compaction engine and recovery state for one Agent.
pub struct NativeCompaction {
    agent: Arc<Agent>,
    engine: BasicCompactionEngine,
    signal: SignalSlot,
    overflow: Mutex<OverflowState>,
    warned_targets: Mutex<HashSet<String>>,
}

impl NativeCompaction {
    /// Build the engine over `model`; fails at load for invalid compaction configuration.
    pub fn new(
        agent: Arc<Agent>,
        model: Arc<dyn ModelAdapter>,
        config: &BasicCompactionConfig,
        prune: Option<ToolResultPruneConfig>,
        recovery: Arc<dyn dsh_compaction_compaction_basic::units::u032a::SummaryRecovery>,
    ) -> Result<Arc<Self>, String> {
        let signal = SignalSlot::default();
        let meter = Arc::new(AgentTokenMeter::default());
        let llm = Arc::new(AdapterStreamProvider {
            model: model.clone(),
            agent: agent.clone(),
            signal: signal.clone(),
        });
        let model_info = Arc::new(AdapterModelInfo {
            model,
            signal: signal.clone(),
        });
        let mut engine = BasicCompactionEngine::new(
            config,
            meter.clone(),
            llm,
            model_info,
            None::<SummaryRoute>,
        )
        .map_err(|error| error.to_string())?;
        engine.set_summary_recovery(recovery);
        if let Some(prune) = prune {
            engine.set_tool_result_pruner(Arc::new(NativePruner {
                pruner: ToolResultPruner::new(prune)?,
                meter,
            }));
        }
        Ok(Arc::new(Self {
            agent,
            engine,
            signal,
            overflow: Mutex::new(OverflowState::default()),
            warned_targets: Mutex::new(HashSet::new()),
        }))
    }

    /// Whether the config enables the automatic listeners.
    pub fn auto(&self) -> bool {
        self.engine.config.auto
    }

    fn token(signal: &Cancellation) -> (CompactToken, tokio::task::JoinHandle<()>) {
        let token = CompactToken::default();
        let watcher = {
            let token = token.clone();
            let signal = signal.clone();
            tokio::spawn(async move {
                signal.cancelled().await;
                token.cancel();
            })
        };
        (token, watcher)
    }

    async fn run(&self, trigger: CompactionTrigger, signal: &Cancellation) -> Result<bool, String> {
        self.signal.set(signal.clone());
        let session = DurableSessionBridge::open(&self.agent);
        let (token, watcher) = Self::token(signal);
        let result = self
            .engine
            .compact_if_needed(&session, trigger, token)
            .await;
        watcher.abort();
        if let Some(error) = session.take_sink_error() {
            return Err(format!("durable session write failed: {error}"));
        }
        result
            .map(|result| result.is_some())
            .map_err(|error| error.to_string())
    }
}

/// Why a manual compaction did not complete.
#[derive(Debug)]
pub enum ManualFailure {
    /// An expected, human-presentable failure.
    Expected(ManualCompactionError),
    /// Any other failure; the command surfaces it as an unexpected error.
    Unexpected(String),
}

impl NativeCompaction {
    /// Force one useful idle-session compaction (the `/compact` command).
    /// `cancel` is the command request's signal.
    pub async fn compact_now(
        self: &Arc<Self>,
        command_id: String,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Option<CompactionTransactionResult>, ManualFailure> {
        let this = self.clone();
        let outcome = self
            .agent
            .run_maintenance(move |agent_signal| async move {
                this.signal.set(agent_signal.clone());
                let session = DurableSessionBridge::open(&this.agent);
                let (token, watcher) = Self::token(&agent_signal);
                let external = {
                    let token = token.clone();
                    tokio::spawn(async move {
                        cancel.cancelled().await;
                        token.cancel();
                    })
                };
                let result = this
                    .engine
                    .compact_now(
                        &session,
                        token,
                        Some(command_id),
                        None::<fn() -> std::future::Ready<Result<(), HarnessError>>>,
                    )
                    .await;
                watcher.abort();
                external.abort();
                (result, session.take_sink_error())
            })
            .await;
        match outcome {
            Err(error) => Err(ManualFailure::Expected(ManualCompactionError::new(
                ManualCompactionErrorCode::Busy,
                format!(
                    "manual compaction requires an idle agent with no waking queued work: {error}"
                ),
            ))),
            Ok((_, Some(error))) => Err(ManualFailure::Expected(ManualCompactionError::new(
                ManualCompactionErrorCode::Persistence,
                format!("durable session write failed: {error}"),
            ))),
            Ok((Ok(result), None)) => Ok(result),
            Ok((Err(CompactionError::Manual(error)), None)) => Err(ManualFailure::Expected(error)),
            Ok((Err(error), None)) => Err(ManualFailure::Unexpected(error.to_string())),
        }
    }
}

/// `agent/pre-step`: compact when replayed pressure crosses the threshold, then continue.
pub struct CompactionPreStepListener(pub Arc<CompactionHost>);

#[async_trait]
impl PreStepListener for CompactionPreStepListener {
    async fn call(
        &self,
        input: PreStepHookInput,
        next: PreStepNext,
    ) -> Result<PreStepDecision, Failure> {
        if input.signal.cause().is_none()
            && let Some(compaction) = self.0.current()
            && compaction.auto()
            && let Err(message) = compaction
                .run(CompactionTrigger::Pressure, &input.signal)
                .await
        {
            let mut warned = compaction.warned_targets.lock().expect("warned poisoned");
            if !message.contains("no context capacity") || warned.insert(message.clone()) {
                warn(format!(
                    "step compaction failed: {message}; continuing the turn"
                ));
            }
        }
        next.run().await
    }
}

/// `agent/request-error`: recover one provider-confirmed context overflow by compacting and retrying.
pub struct CompactionRequestErrorListener(pub Arc<CompactionHost>);

#[async_trait]
impl RequestErrorListener for CompactionRequestErrorListener {
    async fn call(
        &self,
        input: RequestErrorHookInput,
        next: RequestErrorNext,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        let Some(this) = self.0.current().filter(|compaction| compaction.auto()) else {
            return next.run().await;
        };
        let this = &this;
        if input.failure.code != CONTEXT_WINDOW_EXCEEDED_CODE || input.signal.cause().is_some() {
            return next.run().await;
        }
        let events = this.agent.events();
        let header = this
            .agent
            .request_header()
            .and_then(|value| serde_json::from_value::<CompactHeader>(value).ok());
        let Some(header) =
            header.filter(|h| !h.config.provider.is_empty() && !h.config.model.is_empty())
        else {
            return next.run().await;
        };
        let policy = resolve_target_policy(
            &this.engine.config,
            &dsh_compaction_compaction_basic::units::u032a::RouteTarget {
                provider: header.config.provider.clone(),
                model: header.config.model.clone(),
            },
        );
        let retries = {
            let mut state = this.overflow.lock().expect("overflow poisoned");
            if events
                .iter()
                .skip(state.marked_len)
                .any(|event| event.kind == "assistant/message")
            {
                state.retries = 0;
            }
            state.retries
        };
        if retries >= policy.max_overflow_retries {
            return next.run().await;
        }
        let generation_before = FacadeGeneration::of(&this.agent);
        let outcome = this
            .run(CompactionTrigger::ContextOverflow, &input.signal)
            .await;
        let progressed = FacadeGeneration::of(&this.agent) > generation_before;
        let cancelled = input.signal.cause().is_some();
        let retry = |this: &Arc<NativeCompaction>| {
            let mut state = this.overflow.lock().expect("overflow poisoned");
            state.retries = retries + 1;
            state.marked_len = this.agent.events().len();
            Ok(Some(RequestErrorAction::Retry))
        };
        match outcome {
            Err(message) if !cancelled && progressed => {
                warn(format!(
                    "context-overflow compaction failed after durable surface progress: {message}; retrying from the replacement surface"
                ));
                retry(this)
            }
            Err(message) => {
                warn(format!(
                    "context-overflow compaction failed: {message}; {}",
                    if cancelled {
                        "cancellation prevents retry"
                    } else {
                        "preserving the original request error"
                    }
                ));
                next.run().await
            }
            Ok(_) if cancelled || !progressed => next.run().await,
            Ok(_) => retry(this),
        }
    }
}

/// Count of surface replacements durably recorded for an Agent.
struct FacadeGeneration;

impl FacadeGeneration {
    fn of(agent: &Arc<Agent>) -> u64 {
        agent
            .events()
            .iter()
            .filter(|event| {
                event
                    .surface_op
                    .as_ref()
                    .and_then(|op| op.get("op"))
                    .and_then(Value::as_str)
                    == Some("replace")
            })
            .count() as u64
    }
}
