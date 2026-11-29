//! Production session-title generation backend.
//!
//! Oracle ownership is mirrored here because the Rust title service is not a
//! cordis runtime: a live user message immediately schedules deterministic
//! fallback derivation, while the first prompt additionally schedules one
//! model-derived replacement once a later request header exposes the exact
//! route. The observer never appends synchronously because `LiveSession`
//! forbids reentrant observer appends; each commit is deferred onto Tokio.
//!
//! Memory and lifetime bounds are deliberate: per-session state contains only
//! the first eligible prompt, flags, one fallback serialization
//! mutex, and one provider cancellation owner. At most one fallback task and
//! one provider task are spawned for a session. User pinning and session
//! disposal cancel the provider owner, observer registration is detached with
//! the session, and streamed blocks live only for the bounded auxiliary
//! request that produced them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use dsh_core::events::{EventEnvelope, Message, MessageRole};
use dsh_core_agent::{
    Agent, AgentLifecycleEdge, CancelCause, CancelSource, Cancellation, LiveAgentRegistry,
};
#[cfg(test)]
use dsh_core_agent_loop::StreamChunk;
use dsh_core_agent_loop::{
    ContentBlock, FinishReason, ModelAdapter, ModelMessage, ModelRequest, ModelRoute,
    RequestHeader, StepPosition, units::u029a::BlockAssembler,
};
use dsh_prelude::{
    futures::StreamExt,
    serde_json::{Value, json},
    tokio, tracing,
    uuid::Uuid,
};
use dsh_session_session_title::units::u037c::{fallback_session_title, normalize_session_title};
use dsh_session_session_title_first_prompt_llm::units::u025c::{
    FirstPromptBlock, FirstPromptConfig, FirstPromptFinish, FirstPromptResponse, FirstPromptRoute,
    FirstPromptUserMessage, NAME, frame_messages, system_prompt, title_from_response,
};

use crate::units::u002::catalog::LlmRegistryFacade;

const TITLE_PROVIDER_ID: &str = NAME;
const FALLBACK_MAX_WORDS: usize = 5;
const FALLBACK_MAX_BYTES: usize = 40;
const TITLE_TIMEOUT: Duration = Duration::from_millis(60_000);
pub(crate) const MAX_TITLE_BYTES: usize = 80;
const MAX_INPUT_BYTES: usize = 4096;
const MAX_OUTPUT_TOKENS: u32 = 4096;
const SESSION_TITLE_TIMEOUT_CODE: &str = "SESSION_TITLE_TIMEOUT";

/// Process-local title backend bounded by the live-agent registry. Session
/// state is removed on the disposed edge; observer ids are RAII-owned by the
/// state and explicitly detached there. No cached transcript exists: state
/// keeps only the first eligible prompt, counts, and generation flags.
pub struct SessionTitleBackend {
    model: Arc<dyn ModelAdapter>,
    title_llm: Option<Arc<dyn LlmRegistryFacade>>,
    sessions: Mutex<HashMap<String, Arc<TitleSessionState>>>,
}

struct TitleSessionState {
    agent: Arc<Agent>,
    observer_id: Mutex<Option<u64>>,
    inner: Mutex<TitleState>,
    fallback_lock: tokio::sync::Mutex<()>,
    backend: Weak<SessionTitleBackend>,
}

#[derive(Default)]
struct TitleState {
    first: Option<(u64, String)>,
    user_count: u64,
    has_title: bool,
    user_pinned: bool,
    fallback_started: bool,
    provider_pending: bool,
    provider_started: bool,
    provider_succeeded: bool,
    active_cancel: Option<CancelSource>,
}

enum TitleTrigger {
    Fallback,
    Provider {
        first: (u64, String),
        route: ModelRoute,
        cancellation: Cancellation,
    },
}

impl SessionTitleBackend {
    /// Install generation for every live agent created through `registry`.
    /// The lifecycle observer captures the backend weakly, so dropping the
    /// host-owned backend cannot retain model clients or per-session state.
    pub fn install(registry: &LiveAgentRegistry, model: Arc<dyn ModelAdapter>) -> Arc<Self> {
        Self::install_with_llm_registry(registry, model, None)
    }

    /// Install generation with exact model-metadata resolution for the
    /// oracle's first-supported reasoning-effort control.
    pub fn install_with_llm_registry(
        registry: &LiveAgentRegistry,
        model: Arc<dyn ModelAdapter>,
        title_llm: Option<Arc<dyn LlmRegistryFacade>>,
    ) -> Arc<Self> {
        let backend = Arc::new(Self {
            model,
            title_llm,
            sessions: Mutex::new(HashMap::new()),
        });
        let weak = Arc::downgrade(&backend);
        registry.observe_lifecycle(move |agent, edge| {
            let Some(backend) = weak.upgrade() else {
                return;
            };
            match edge {
                AgentLifecycleEdge::Created => backend.attach(agent.clone()),
                AgentLifecycleEdge::Disposed => backend.detach(agent.id().as_str()),
            }
        });
        backend
    }

    fn attach(self: &Arc<Self>, agent: Arc<Agent>) {
        let id = agent.id().as_str().to_owned();
        if self
            .sessions
            .lock()
            .expect("title sessions poisoned")
            .contains_key(&id)
        {
            return;
        }
        let state = Arc::new(TitleSessionState {
            agent: agent.clone(),
            observer_id: Mutex::new(None),
            inner: Mutex::new(TitleState::default()),
            fallback_lock: tokio::sync::Mutex::new(()),
            backend: Arc::downgrade(self),
        });
        // Cold replay establishes the same latest-wins facts the oracle folds.
        // Its triggers are deliberately ignored: inherited events are seed
        // facts, not newly committed prompts.
        for event in agent.events() {
            let _ = state.fold_event(&event);
        }
        {
            // Mutable generation scheduling is process-local and does not survive
            // activation. Keep durable facts from replay (first input, counts,
            // titles, pins), but discard pending/started bookkeeping synthesized
            // while folding that prefix; the next live user message can still
            // materialize the oracle fallback from the retained first input.
            let mut inner = state.inner.lock().expect("title state poisoned");
            inner.fallback_started = false;
            inner.provider_pending = false;
            inner.provider_started = false;
            inner.active_cancel = None;
        }
        let observed = state.clone();
        let observer_id = agent.session().observe(Arc::new(move |event| {
            observed.handle_committed(event);
        }));
        *state.observer_id.lock().expect("title observer poisoned") = Some(observer_id);
        self.sessions
            .lock()
            .expect("title sessions poisoned")
            .insert(id, state);
    }

    fn detach(&self, id: &str) {
        let Some(state) = self
            .sessions
            .lock()
            .expect("title sessions poisoned")
            .remove(id)
        else {
            return;
        };
        if let Some(cancel) = state
            .inner
            .lock()
            .expect("title state poisoned")
            .active_cancel
            .take()
        {
            cancel.cancel(CancelCause::Disposed);
        }
        if let Some(observer) = state
            .observer_id
            .lock()
            .expect("title observer poisoned")
            .take()
        {
            state.agent.session().unobserve(observer);
        }
    }
}

impl TitleSessionState {
    fn fold_event(&self, event: &EventEnvelope) -> Option<TitleTrigger> {
        let mut trigger = None;
        let mut inner = self.inner.lock().expect("title state poisoned");
        match event.kind.as_str() {
            "user/message" => {
                if event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    != Some("user")
                {
                    return None;
                }
                let text = text_content(event.data.get("content"));
                if normalize_session_title(&text, usize::MAX).is_empty() {
                    return None;
                }
                inner.user_count += 1;
                if inner.first.is_none() {
                    inner.first = Some((event.seq.get(), text));
                }
                let first_prompt = inner.user_count == 1
                    && !inner.has_title
                    && !inner.user_pinned
                    && !self.agent.header().is_seeded
                    && self.agent.header().origin
                        != Some(dsh_core::session_header::SessionOrigin::Subagent);
                if !inner.has_title && !inner.fallback_started {
                    inner.fallback_started = true;
                    trigger = Some(TitleTrigger::Fallback);
                }
                if first_prompt {
                    inner.provider_pending = true;
                }
            }
            "request/header" => {
                if let Some(route) = event
                    .data
                    .get("header")
                    .and_then(|header| header.get("config"))
                    .and_then(route_from_config)
                {
                    let header_seq = event.seq.get();
                    if inner.provider_pending
                        && !inner.provider_started
                        && !inner.provider_succeeded
                        && !inner.user_pinned
                        && inner
                            .first
                            .as_ref()
                            .is_some_and(|(first_seq, _)| header_seq > *first_seq)
                    {
                        let first = inner
                            .first
                            .clone()
                            .expect("provider pending implies a first prompt");
                        inner.provider_pending = false;
                        inner.provider_started = true;
                        let (source, cancellation) = CancelSource::new();
                        inner.active_cancel = Some(source);
                        trigger = Some(TitleTrigger::Provider {
                            first,
                            route,
                            cancellation,
                        });
                    }
                }
            }
            "session/title" => {
                inner.has_title = true;
                let source_kind = event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str);
                if source_kind == Some("user") {
                    inner.user_pinned = true;
                    inner.provider_pending = false;
                    if let Some(cancel) = inner.active_cancel.take() {
                        cancel.cancel(CancelCause::User);
                    }
                }
                if source_kind == Some("provider") {
                    inner.provider_pending = false;
                    inner.provider_succeeded = true;
                }
            }
            _ => {}
        }
        trigger
    }

    fn handle_committed(self: &Arc<Self>, event: &EventEnvelope) {
        let Some(trigger) = self.fold_event(event) else {
            return;
        };
        let state = self.clone();
        tokio::spawn(async move {
            match trigger {
                TitleTrigger::Fallback => state.commit_fallback().await,
                TitleTrigger::Provider {
                    first,
                    route,
                    cancellation,
                } => state.generate(first, route, cancellation).await,
            }
        });
    }

    async fn commit_fallback(&self) {
        // Fallback publication is single-threaded per session without holding
        // the state lock across the reentrant session append.
        let _serialization = self.fallback_lock.lock().await;
        let first = {
            let inner = self.inner.lock().expect("title state poisoned");
            if inner.has_title {
                None
            } else {
                inner.first.clone()
            }
        };
        let Some((seq, text)) = first else {
            return;
        };
        let title = fallback_session_title(&text, FALLBACK_MAX_WORDS, FALLBACK_MAX_BYTES);
        if title.is_empty() {
            return;
        }
        if self
            .agent
            .append_event(
                "session/title",
                json!({
                    "title": title,
                    "messageSeqs": [seq],
                    "source": { "kind": "fallback" },
                }),
            )
            .is_err()
        {
            tracing::warn!(
                session = self.agent.id().as_str(),
                "session title fallback append skipped"
            );
        }
    }

    fn finish_generation(&self) {
        self.inner
            .lock()
            .expect("title state poisoned")
            .active_cancel = None;
    }

    async fn generate(
        self: &Arc<Self>,
        first: (u64, String),
        route: ModelRoute,
        cancellation: Cancellation,
    ) {
        // The oracle's provider invocation ensures the fallback first. This is
        // also the ordering point that prevents the independent fallback task
        // and provider task from racing into duplicate fallback appends.
        self.commit_fallback().await;
        if cancellation.cause().is_some() {
            self.finish_generation();
            return;
        }
        let backend = self.backend.upgrade();
        let result = generate_with_model(
            backend.as_ref().map(|backend| backend.model.clone()),
            backend
                .as_ref()
                .and_then(|backend| backend.title_llm.clone()),
            &self.agent,
            first,
            route,
            cancellation.clone(),
        )
        .await;
        match result {
            Ok((title, seq, model)) => {
                if cancellation.cause().is_some() {
                    self.finish_generation();
                    return;
                }
                let title = normalize_session_title(&title, MAX_TITLE_BYTES);
                let can_commit = {
                    let inner = self.inner.lock().expect("title state poisoned");
                    !inner.user_pinned && inner.provider_started && !inner.provider_succeeded
                };
                if can_commit && !title.is_empty() {
                    if let Err(error) = self.agent.append_event(
                        "session/title",
                        json!({
                            "title": title,
                            "messageSeqs": [seq],
                            "source": {
                                "kind": "provider",
                                "provider": TITLE_PROVIDER_ID,
                                "model": model,
                            },
                        }),
                    ) {
                        tracing::warn!(
                            %error,
                            session = self.agent.id().as_str(),
                            "session title provider append skipped"
                        );
                    }
                }
            }
            Err(error) => {
                // Automatic generation is contained like the oracle service:
                // a failed auxiliary request is logged and never fails the turn.
                if cancellation.cause().is_none() {
                    tracing::warn!(
                        %error,
                        session = self.agent.id().as_str(),
                        "session title generation failed"
                    );
                }
            }
        }
        self.finish_generation();
    }
}

fn text_content(content: Option<&Value>) -> String {
    content
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The title provider captures only the oracle's model identity pair. Main-turn
/// reasoning effort and output-token controls are per-turn policy, never facts
/// inherited by the auxiliary title request.
fn route_from_config(config: &Value) -> Option<ModelRoute> {
    Some(ModelRoute {
        provider: config.get("provider").and_then(Value::as_str)?.to_owned(),
        model: config.get("model").and_then(Value::as_str)?.to_owned(),
        reasoning_effort: None,
        max_tokens: None,
    })
}

fn first_prompt_blocks(blocks: &[ContentBlock]) -> Vec<FirstPromptBlock> {
    blocks
        .iter()
        .map(|block| match block {
            ContentBlock::Text { text } => FirstPromptBlock::Text(text.clone()),
            ContentBlock::ToolCall(_) => FirstPromptBlock::ToolCall,
            ContentBlock::Reasoning { .. } => FirstPromptBlock::Other,
        })
        .collect()
}

fn terminal_finish(finish: FinishReason) -> Result<FirstPromptFinish, String> {
    match finish {
        FinishReason::Stop => Ok(FirstPromptFinish::Stop),
        FinishReason::ToolCalls => Ok(FirstPromptFinish::ToolCalls),
        FinishReason::MaxTokens => Ok(FirstPromptFinish::MaxTokens),
        FinishReason::Aborted { failure } | FinishReason::Error { failure } => Err(failure.message),
    }
}

async fn generate_with_model(
    model: Option<Arc<dyn ModelAdapter>>,
    title_llm: Option<Arc<dyn LlmRegistryFacade>>,
    agent: &Arc<Agent>,
    first: (u64, String),
    mut route: ModelRoute,
    cancellation: Cancellation,
) -> Result<(String, u64, Value), String> {
    if cancellation.cause().is_some() {
        return Err("title generation aborted".to_owned());
    }
    let model = model.ok_or_else(|| "session title backend is disposed".to_owned())?;
    let config = FirstPromptConfig {
        target_words: 5,
        target_cjk_characters: 10,
        max_input_bytes: MAX_INPUT_BYTES,
        max_output_tokens: MAX_OUTPUT_TOKENS,
        timeout_ms: TITLE_TIMEOUT.as_millis() as u64,
        provider: None,
        model: None,
    };
    let input = frame_messages(&[FirstPromptUserMessage {
        seq: first.0,
        text: first.1.clone(),
    }]);
    let input_bytes = input.len();
    if input_bytes > MAX_INPUT_BYTES {
        return Err(format!(
            "session-title-llm: input is {input_bytes} bytes, exceeding maxInputBytes {MAX_INPUT_BYTES}"
        ));
    }
    let system = system_prompt(&config);
    route.max_tokens = Some(u64::from(MAX_OUTPUT_TOKENS));
    route.reasoning_effort = None;
    // The oracle records exactly one user message in `messages`; the system
    // prompt is a separate request field. Native `ModelRequest` has no separate
    // system field, so the adapter input below carries it as a leading system
    // message while the durable audit keeps the oracle shape.
    let auxiliary_user = Message {
        role: MessageRole::User,
        content: json!([{ "type": "text", "text": input }]),
        id: Some(Uuid::new_v4().to_string()),
        source: Some(json!({"kind":"dsh-session-title-llm"})),
        name: None,
    };
    let auxiliary_user_json =
        dsh_prelude::serde_json::to_value(&auxiliary_user).map_err(|error| error.to_string())?;

    let (timeout_source, timeout_cancellation) = CancelSource::new();
    let linked = timeout_cancellation.linked_with(cancellation);
    let operation = {
        let agent = agent.clone();
        let mut route = route.clone();
        let linked = linked.clone();
        let system = system.clone();
        let auxiliary_user_json = auxiliary_user_json.clone();
        async move {
            if linked.cause().is_some() {
                return Err("title generation aborted".to_owned());
            }
            if let Some(llm) = title_llm {
                let resolved = llm
                    .resolve_model_info(&route.provider, &route.model)
                    .await
                    .map_err(|error| {
                        format!(
                            "session-title-llm: failed to resolve {}/{}: {error}",
                            route.provider, route.model
                        )
                    })?;
                if linked.cause().is_some() {
                    return Err("title generation aborted".to_owned());
                }
                route.reasoning_effort = resolved.reasoning.and_then(|reasoning| {
                    reasoning.efforts.into_iter().next().map(|effort| effort.id)
                });
            }
            let prepared = model
                .prepare(&route, &linked)
                .await
                .map_err(|error| error.to_string())?;
            if linked.cause().is_some() {
                return Err("title generation aborted".to_owned());
            }
            // Durable audit after route preparation and immediately before
            // dispatch, matching the oracle's model-visible request record.
            let mut audit = json!({
                "titleProvider": TITLE_PROVIDER_ID,
                "messageSeqs": [first.0],
                "route": { "provider": route.provider.clone(), "model": route.model.clone() },
                "system": system.clone(),
                "messages": [auxiliary_user_json],
                "maxTokens": MAX_OUTPUT_TOKENS,
            });
            if let Some(effort) = &route.reasoning_effort {
                audit
                    .as_object_mut()
                    .expect("title audit object")
                    .insert("reasoningEffort".to_owned(), json!(effort));
            }
            agent
                .append_event("session/title-llm-request", audit)
                .map_err(|error| error.to_string())?;
            if linked.cause().is_some() {
                return Err("title generation aborted".to_owned());
            }

            let system_message = Message {
                role: MessageRole::System,
                content: json!([{ "type":"text", "text": system }]),
                id: Some(Uuid::new_v4().to_string()),
                source: Some(json!({"kind":"system-prompt"})),
                name: None,
            };
            let request = ModelRequest {
                session_id: agent.id(),
                position: StepPosition { turn: 0, step: 0 },
                header: RequestHeader {
                    config: route.clone(),
                    tools: Vec::new(),
                },
                messages: vec![
                    ModelMessage::from(system_message),
                    ModelMessage::from(auxiliary_user),
                ],
            };
            let mut stream = prepared
                .stream(request, linked.clone())
                .map_err(|error| error.to_string())?;
            let mut assembler = BlockAssembler::new();
            while let Some(chunk) = stream.next().await {
                if linked.cause().is_some() {
                    return Err("title generation aborted".to_owned());
                }
                assembler.push(&chunk.map_err(|error| error.to_string())?);
            }
            if linked.cause().is_some() {
                return Err("title generation aborted".to_owned());
            }
            let finish = terminal_finish(assembler.finish_reason())?;
            let response = FirstPromptResponse {
                blocks: first_prompt_blocks(&assembler.blocks()),
                finish,
                model: FirstPromptRoute {
                    provider: route.provider.clone(),
                    model: route.model.clone(),
                },
            };
            let title =
                title_from_response(&response, |text| normalize_session_title(text, usize::MAX))
                    .map_err(|error| error.to_string())?;
            Ok::<_, String>((title, route))
        }
    };
    let result = match tokio::time::timeout(TITLE_TIMEOUT, operation).await {
        Ok(result) => result?,
        Err(_) => {
            timeout_source.cancel(CancelCause::Hook {
                reason: SESSION_TITLE_TIMEOUT_CODE.to_owned(),
            });
            return Err("session title model request timed out".to_owned());
        }
    };
    Ok((
        result.0,
        first.0,
        json!({"provider": result.1.provider, "model": result.1.model}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u002::catalog::{
        LlmModelListEntry, LlmProviderInfo, LlmResolvedModel, LlmResolvedReasoning,
    };
    use crate::units::u002::wire::ModelReasoningEffort;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_agent_loop::{Failure, ModelStream, PreparedModel};
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_prelude::async_trait;
    use dsh_prelude::futures::stream;
    use dsh_prelude::serde_json::json;
    use dsh_prelude::tokio::sync::Notify;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct ProbeModel {
        chunks: Vec<StreamChunk>,
        gated: bool,
        started: Arc<Notify>,
        release: Arc<Notify>,
        cancellation_observed: Arc<AtomicBool>,
        requests: Arc<Mutex<Vec<ModelRequest>>>,
        prepares: Arc<AtomicUsize>,
    }

    impl ProbeModel {
        fn immediate(chunks: Vec<StreamChunk>) -> Arc<Self> {
            Arc::new(Self {
                chunks,
                gated: false,
                started: Arc::new(Notify::new()),
                release: Arc::new(Notify::new()),
                cancellation_observed: Arc::new(AtomicBool::new(false)),
                requests: Arc::new(Mutex::new(Vec::new())),
                prepares: Arc::new(AtomicUsize::new(0)),
            })
        }

        fn gated(chunks_after_release: Vec<StreamChunk>) -> Arc<Self> {
            Arc::new(Self {
                chunks: chunks_after_release,
                gated: true,
                started: Arc::new(Notify::new()),
                release: Arc::new(Notify::new()),
                cancellation_observed: Arc::new(AtomicBool::new(false)),
                requests: Arc::new(Mutex::new(Vec::new())),
                prepares: Arc::new(AtomicUsize::new(0)),
            })
        }
    }

    #[async_trait]
    impl ModelAdapter for ProbeModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            self.prepares.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(ProbePrepared {
                route: route.clone(),
                chunks: self.chunks.clone(),
                gated: self.gated,
                started: self.started.clone(),
                release: self.release.clone(),
                cancellation_observed: self.cancellation_observed.clone(),
                requests: self.requests.clone(),
            }))
        }
    }

    struct ProbePrepared {
        route: ModelRoute,
        chunks: Vec<StreamChunk>,
        gated: bool,
        started: Arc<Notify>,
        release: Arc<Notify>,
        cancellation_observed: Arc<AtomicBool>,
        requests: Arc<Mutex<Vec<ModelRequest>>>,
    }

    impl PreparedModel for ProbePrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }

        fn stream(
            self: Box<Self>,
            request: ModelRequest,
            signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            self.requests
                .lock()
                .expect("probe requests poisoned")
                .push(request);
            self.started.notify_one();
            if !self.gated {
                return Ok(Box::pin(stream::iter(
                    self.chunks
                        .into_iter()
                        .map(Ok::<_, Failure>)
                        .collect::<Vec<_>>(),
                )));
            }
            let release = self.release.clone();
            let cancellation_observed = self.cancellation_observed.clone();
            let chunks = self.chunks;
            let tail = stream::once(async move {
                release.notified().await;
                if signal.cause().is_some() {
                    cancellation_observed.store(true, Ordering::SeqCst);
                }
                chunks
            })
            .flat_map(|chunks| {
                stream::iter(chunks.into_iter().map(Ok::<_, Failure>).collect::<Vec<_>>())
            });
            Ok(Box::pin(tail))
        }
    }

    struct ProbeLlm;

    #[async_trait]
    impl LlmRegistryFacade for ProbeLlm {
        fn list_providers(&self) -> Vec<LlmProviderInfo> {
            vec![LlmProviderInfo {
                id: "main-route".into(),
                name: "Main route".into(),
            }]
        }

        async fn list_models(&self, _provider: &str) -> Result<Vec<LlmModelListEntry>, String> {
            Ok(Vec::new())
        }

        async fn resolve_model_info(
            &self,
            provider: &str,
            model: &str,
        ) -> Result<LlmResolvedModel, String> {
            assert_eq!((provider, model), ("main-route", "chat-model"));
            Ok(LlmResolvedModel {
                reasoning: Some(LlmResolvedReasoning {
                    efforts: vec![
                        ModelReasoningEffort {
                            id: "off".into(),
                            name: "Off".into(),
                            description: None,
                        },
                        ModelReasoningEffort {
                            id: "high".into(),
                            name: "High".into(),
                            description: None,
                        },
                    ],
                    default_effort: Some("high".into()),
                }),
                input_modalities: None,
            })
        }
    }

    fn activate(registry: &LiveAgentRegistry, id: &str) -> Arc<Agent> {
        let session = LiveSession::new(SessionHeader::new(SessionId::from(id), 0), Vec::new())
            .expect("session");
        registry
            .activate(session, AgentOptions::default())
            .expect("agent")
    }

    fn append_user(agent: &Arc<Agent>, text: &str) -> u64 {
        agent
            .append_surface_event(
                "user/message",
                json!({
                    "id": format!("m-{}", text.len()),
                    "role": "user",
                    "source": {"kind":"user"},
                    "content": [{"type":"text","text":text}]
                }),
                json!("append"),
                None,
            )
            .expect("user message")
            .seq
            .get()
    }

    fn append_header(agent: &Arc<Agent>, provider: &str, model: &str) -> u64 {
        agent
            .append_event(
                "request/header",
                json!({
                    "header": {"config": {
                        "provider": provider,
                        "model": model,
                        "reasoningEffort": "high",
                        "maxTokens": 999
                    }},
                    "reason": "initial"
                }),
            )
            .expect("request header")
            .seq
            .get()
    }

    async fn wait_for(mut condition: impl FnMut() -> bool) {
        for _ in 0..200 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(condition(), "condition did not become true");
    }

    fn events_of_kind(agent: &Arc<Agent>, kind: &str) -> Vec<EventEnvelope> {
        agent
            .events()
            .into_iter()
            .filter(|event| event.kind == kind)
            .collect()
    }

    fn title_events(agent: &Arc<Agent>) -> Vec<EventEnvelope> {
        events_of_kind(agent, "session/title")
    }

    fn success_chunks(text: &str) -> Vec<StreamChunk> {
        vec![
            StreamChunk::TextDelta {
                index: 0,
                text: text.to_owned(),
            },
            StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: None,
            },
        ]
    }

    #[tokio::test]
    async fn first_eligible_prompt_commits_exact_fallback_without_a_route() {
        let registry = LiveAgentRegistry::new();
        let model = ProbeModel::immediate(success_chunks("Unused"));
        let _backend = SessionTitleBackend::install(&registry, model);
        let agent = activate(&registry, "title-fallback");
        let seq = append_user(&agent, "  Build\nlog-backed session titles please now  ");

        wait_for(|| !title_events(&agent).is_empty()).await;

        let titles = title_events(&agent);
        assert_eq!(titles.len(), 1);
        assert_eq!(
            titles[0].data["title"],
            "Build log-backed session titles please"
        );
        assert_eq!(titles[0].data["messageSeqs"], json!([seq]));
        assert_eq!(titles[0].data["source"], json!({"kind":"fallback"}));
        assert!(events_of_kind(&agent, "session/title-llm-request").is_empty());
    }

    #[tokio::test]
    async fn provider_replaces_fallback_and_records_oracle_request_shape() {
        let registry = LiveAgentRegistry::new();
        let model = ProbeModel::immediate(success_chunks("**Generated Title**\ncommentary"));
        let probe = model.clone();
        let _backend = SessionTitleBackend::install(&registry, model);
        let agent = activate(&registry, "title-provider");
        let user_seq = append_user(&agent, "Explain asynchronous title generation");
        wait_for(|| !title_events(&agent).is_empty()).await;
        append_header(&agent, "main-route", "chat-model");

        wait_for(|| {
            title_events(&agent)
                .last()
                .is_some_and(|event| event.data["source"]["kind"] == json!("provider"))
        })
        .await;

        let titles = title_events(&agent);
        assert_eq!(titles.len(), 2);
        let provider = titles.last().expect("provider title");
        assert_eq!(provider.data["title"], "Generated Title");
        assert_eq!(provider.data["messageSeqs"], json!([user_seq]));
        assert_eq!(
            provider.data["source"],
            json!({
                "kind":"provider",
                "provider":"session-title-first-prompt-llm",
                "model":{"provider":"main-route","model":"chat-model"}
            })
        );

        let audits = events_of_kind(&agent, "session/title-llm-request");
        assert_eq!(audits.len(), 1);
        let audit = &audits[0].data;
        assert_eq!(
            audit["titleProvider"],
            json!("session-title-first-prompt-llm")
        );
        assert_eq!(audit["messageSeqs"], json!([user_seq]));
        assert_eq!(
            audit["route"],
            json!({"provider":"main-route","model":"chat-model"})
        );
        assert_eq!(audit["maxTokens"], json!(MAX_OUTPUT_TOKENS));
        assert!(audit.get("reasoningEffort").is_none());
        let messages = audit["messages"].as_array().expect("audit messages");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], json!("user"));
        assert_eq!(
            messages[0]["source"],
            json!({"kind":"dsh-session-title-llm"})
        );
        assert!(messages[0]["id"].as_str().is_some_and(|id| !id.is_empty()));
        let framed = messages[0]["content"][0]["text"]
            .as_str()
            .expect("framed input");
        assert!(framed.starts_with("Generate the session title from this JSON array"));
        assert!(framed.contains("Explain asynchronous title generation"));

        let requests = probe.requests.lock().expect("probe requests poisoned");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].header.config.provider, "main-route");
        assert_eq!(requests[0].header.config.model, "chat-model");
        assert_eq!(requests[0].header.config.max_tokens, Some(4096));
        assert_eq!(requests[0].header.config.reasoning_effort, None);
        assert_eq!(requests[0].messages.len(), 2);
        assert_eq!(requests[0].messages[0].message.role, MessageRole::System);
        assert_eq!(requests[0].messages[1].message.role, MessageRole::User);
        assert_eq!(
            requests[0]
                .messages
                .get(1)
                .and_then(|message| message.message.source.as_ref())
                .and_then(|source| source.get("kind"))
                .and_then(Value::as_str),
            Some("dsh-session-title-llm")
        );

        let persisted = dsh_prelude::serde_json::to_value(provider).expect("title wire");
        assert_eq!(persisted["type"], json!("session/title"));
        assert_eq!(persisted["data"]["messageSeqs"], json!([user_seq]));
    }

    #[tokio::test]
    async fn preexisting_route_does_not_count_until_a_later_header() {
        let registry = LiveAgentRegistry::new();
        let model = ProbeModel::immediate(success_chunks("Routed Title"));
        let probe = model.clone();
        let _backend = SessionTitleBackend::install(&registry, model);
        let agent = activate(&registry, "title-stale-route");
        append_header(&agent, "main-route", "chat-model");
        append_user(&agent, "A first prompt after an unrelated header");
        wait_for(|| !title_events(&agent).is_empty()).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(events_of_kind(&agent, "session/title-llm-request").is_empty());
        assert_eq!(probe.prepares.load(Ordering::SeqCst), 0);

        append_header(&agent, "main-route", "chat-model");
        wait_for(|| !events_of_kind(&agent, "session/title-llm-request").is_empty()).await;
        assert_eq!(probe.prepares.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn user_pin_cancels_in_flight_generation_and_wins_late_result() {
        let registry = LiveAgentRegistry::new();
        let model = ProbeModel::gated(success_chunks("Late Provider Title"));
        let probe = model.clone();
        let _backend = SessionTitleBackend::install(&registry, model);
        let agent = activate(&registry, "title-pin");
        append_user(&agent, "Generate this title");
        wait_for(|| !title_events(&agent).is_empty()).await;
        append_header(&agent, "main-route", "chat-model");

        wait_for(|| {
            !probe
                .requests
                .lock()
                .expect("probe requests poisoned")
                .is_empty()
        })
        .await;
        agent
            .append_event(
                "session/title",
                json!({
                    "title":"User pinned",
                    "messageSeqs":[],
                    "source":{"kind":"user"}
                }),
            )
            .expect("pin");
        probe.release.notify_one();
        wait_for(|| probe.cancellation_observed.load(Ordering::SeqCst)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;

        let titles = title_events(&agent);
        assert_eq!(titles.len(), 2);
        assert_eq!(titles[1].data["title"], "User pinned");
        assert_eq!(titles[1].data["source"], json!({"kind":"user"}));
        assert!(
            titles
                .iter()
                .all(|event| event.data["source"]["kind"] != json!("provider")),
            "stale provider result must not overwrite the pin"
        );
    }

    #[tokio::test]
    async fn tool_calls_and_max_tokens_are_rejected_like_the_oracle_provider() {
        for (name, chunks) in [
            (
                "max-tokens",
                vec![
                    StreamChunk::TextDelta {
                        index: 0,
                        text: "Truncated title".into(),
                    },
                    StreamChunk::Finish {
                        reason: FinishReason::MaxTokens,
                        replay_state: None,
                    },
                ],
            ),
            (
                "tool-calls",
                vec![
                    StreamChunk::ToolCallDelta {
                        index: 0,
                        id: dsh_core::ToolCallId::from("call-1"),
                        name: Some("unexpected".into()),
                        arguments_delta: "{}".into(),
                    },
                    StreamChunk::Finish {
                        reason: FinishReason::Stop,
                        replay_state: None,
                    },
                ],
            ),
        ] {
            let registry = LiveAgentRegistry::new();
            let model = ProbeModel::immediate(chunks);
            let _backend = SessionTitleBackend::install(&registry, model);
            let agent = activate(&registry, &format!("title-reject-{name}"));
            append_user(&agent, "Generate this title");
            wait_for(|| !title_events(&agent).is_empty()).await;
            append_header(&agent, "main-route", "chat-model");
            wait_for(|| !events_of_kind(&agent, "session/title-llm-request").is_empty()).await;
            tokio::time::sleep(Duration::from_millis(30)).await;

            let titles = title_events(&agent);
            assert_eq!(titles.len(), 1, "{name} must leave only the fallback");
            assert_eq!(titles[0].data["source"], json!({"kind":"fallback"}));
        }
    }

    #[tokio::test]
    async fn exact_model_metadata_selects_first_supported_reasoning_effort() {
        let registry = LiveAgentRegistry::new();
        let model = ProbeModel::immediate(success_chunks("Least Effort Title"));
        let probe = model.clone();
        let agent = activate(&registry, "title-reasoning-effort");
        let llm: Arc<dyn LlmRegistryFacade> = Arc::new(ProbeLlm);
        let (_source, cancellation) = CancelSource::new();

        let (title, seq, _) = generate_with_model(
            Some(model),
            Some(llm),
            &agent,
            (7, "Generate a title".into()),
            ModelRoute {
                provider: "main-route".into(),
                model: "chat-model".into(),
                reasoning_effort: None,
                max_tokens: None,
            },
            cancellation,
        )
        .await
        .expect("title generation");

        assert_eq!(title, "Least Effort Title");
        assert_eq!(seq, 7);
        let requests = probe.requests.lock().expect("probe requests poisoned");
        assert_eq!(
            requests[0].header.config.reasoning_effort.as_deref(),
            Some("off")
        );
        drop(requests);
        let audits = events_of_kind(&agent, "session/title-llm-request");
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].data["reasoningEffort"], json!("off"));
    }

    #[tokio::test]
    async fn input_over_the_oracle_byte_cap_is_rejected_not_truncated() {
        let registry = LiveAgentRegistry::new();
        let model = ProbeModel::immediate(success_chunks("Unused"));
        let probe = model.clone();
        let agent = activate(&registry, "title-input-cap");
        let (_source, cancellation) = CancelSource::new();
        let error = generate_with_model(
            Some(model),
            None,
            &agent,
            (1, "x".repeat(MAX_INPUT_BYTES)),
            ModelRoute {
                provider: "main-route".into(),
                model: "chat-model".into(),
                reasoning_effort: None,
                max_tokens: None,
            },
            cancellation,
        )
        .await
        .expect_err("oversized input is rejected");

        assert!(error.contains("exceeding maxInputBytes"));
        assert!(events_of_kind(&agent, "session/title-llm-request").is_empty());
        assert_eq!(probe.prepares.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn delta_only_stream_assembles_and_missing_finish_is_stop() {
        let mut assembler = BlockAssembler::new();
        assembler.push(&StreamChunk::TextDelta {
            index: 0,
            text: "First".into(),
        });
        assembler.push(&StreamChunk::TextDelta {
            index: 1,
            text: "Second".into(),
        });
        assert_eq!(assembler.finish_reason(), FinishReason::Stop);
        let response = FirstPromptResponse {
            blocks: first_prompt_blocks(&assembler.blocks()),
            finish: FirstPromptFinish::Stop,
            model: FirstPromptRoute {
                provider: "p".into(),
                model: "m".into(),
            },
        };
        assert_eq!(
            title_from_response(&response, |text| normalize_session_title(text, usize::MAX))
                .expect("title"),
            "First Second"
        );
    }
}
