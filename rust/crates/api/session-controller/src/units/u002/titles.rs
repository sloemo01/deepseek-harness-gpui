//! Production session-title generation backend.
//!
//! Oracle ownership is mirrored here because the Rust title service is not a
//! cordis runtime: a live user message immediately schedules deterministic
//! fallback derivation, while the first prompt additionally schedules one
//! model-derived replacement once the matching request header exposes the
//! exact route. The observer never appends synchronously because `LiveSession`
//! forbids reentrant observer appends; each commit is deferred onto Tokio.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use dsh_core::events::{EventEnvelope, Message, MessageRole};
use dsh_core_agent::{Agent, AgentLifecycleEdge, CancelCause, CancelSource, LiveAgentRegistry};
use dsh_core_agent_loop::{
    ModelAdapter, ModelMessage, ModelRequest, ModelRoute, RequestHeader, StepPosition, StreamChunk,
};
use dsh_prelude::{
    futures::StreamExt,
    serde_json::{Value, json},
    tokio, tracing,
};
use dsh_session_session_title::units::u037c::{
    fallback_session_title, normalize_session_title, truncate_title_utf8,
};
use dsh_session_session_title_first_prompt_llm::units::u025c::{
    FirstPromptConfig, FirstPromptUserMessage, frame_messages, system_prompt, title_from_output,
};

const PROVIDER_ID: &str = "first-prompt";
const TITLE_TIMEOUT: Duration = Duration::from_millis(60_000);
const MAX_TITLE_BYTES: usize = 80;
const MAX_INPUT_BYTES: usize = 4096;
const MAX_OUTPUT_TOKENS: u64 = 4096;

/// Process-local title backend bounded by the live-agent registry. Session
/// state is removed on the disposed edge; observer ids are RAII-owned by the
/// state and explicitly detached there. No cached transcript exists: state
/// keeps only the first eligible prompt, counts, route, and generation flags.
pub struct SessionTitleBackend {
    model: Arc<dyn ModelAdapter>,
    sessions: Mutex<HashMap<String, Arc<TitleSessionState>>>,
}

struct TitleSessionState {
    agent: Arc<Agent>,
    observer_id: Mutex<Option<u64>>,
    inner: Mutex<TitleState>,
    backend: Weak<SessionTitleBackend>,
}

#[derive(Default)]
struct TitleState {
    first: Option<(u64, String)>,
    user_count: u64,
    route: Option<ModelRoute>,
    has_title: bool,
    user_pinned: bool,
    fallback_started: bool,
    provider_started: bool,
    provider_succeeded: bool,
}

impl SessionTitleBackend {
    /// Install generation for every live agent created through `registry`.
    /// The lifecycle observer captures the backend weakly, so dropping the
    /// host-owned backend cannot retain model clients or per-session state.
    pub fn install(registry: &LiveAgentRegistry, model: Arc<dyn ModelAdapter>) -> Arc<Self> {
        let backend = Arc::new(Self {
            model,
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
            backend: Arc::downgrade(self),
        });
        // Cold replay establishes the same latest-wins facts the oracle folds.
        for event in agent.events() {
            state.fold_event(&event);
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
                    inner.first = Some((event.seq.get(), text.clone()));
                }
                let first_prompt = inner.user_count == 1
                    && !inner.user_pinned
                    && !inner.provider_started
                    && !inner.provider_succeeded
                    && !self.agent.header().is_seeded
                    && self.agent.header().origin
                        != Some(dsh_core::session_header::SessionOrigin::Subagent);
                if !inner.has_title && !inner.fallback_started {
                    inner.fallback_started = true;
                    trigger = Some(TitleTrigger::Fallback);
                }
                if first_prompt {
                    trigger = trigger.or(Some(TitleTrigger::MaybeProvider));
                }
            }
            "request/header" => {
                if let Some(route) = event
                    .data
                    .get("header")
                    .and_then(|header| header.get("config"))
                    .and_then(route_from_config)
                {
                    inner.route = Some(route);
                    trigger = Some(TitleTrigger::MaybeProvider);
                }
            }
            "session/title" => {
                inner.has_title = true;
                if event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    == Some("user")
                {
                    inner.user_pinned = true;
                }
                if event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    == Some("provider")
                {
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
                TitleTrigger::MaybeProvider => state.maybe_generate().await,
            }
        });
    }

    async fn commit_fallback(&self) {
        let first = {
            let inner = self.inner.lock().expect("title state poisoned");
            if inner.has_title {
                None
            } else {
                inner.first.clone()
            }
        };
        let Some((seq, text)) = first else { return };
        let title = fallback_session_title(&text, 5, 40);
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
            tracing::debug!(
                session = self.agent.id().as_str(),
                "session title fallback append skipped"
            );
        }
    }

    async fn maybe_generate(self: &Arc<Self>) {
        let (first, route) = {
            let mut inner = self.inner.lock().expect("title state poisoned");
            if inner.provider_started || inner.provider_succeeded || inner.user_pinned {
                return;
            }
            let (Some(first), Some(route)) = (inner.first.clone(), inner.route.clone()) else {
                return;
            };
            inner.provider_started = true;
            (first, route)
        };
        let result = generate_with_model(
            self.backend.upgrade().map(|backend| backend.model.clone()),
            &self.agent,
            first,
            route,
        )
        .await;
        match result {
            Ok((title, seq, model)) => {
                let title = truncate_title_utf8(
                    &normalize_session_title(&title, MAX_TITLE_BYTES),
                    MAX_TITLE_BYTES,
                );
                if !title.is_empty() {
                    if let Err(error) = self.agent.append_event(
                        "session/title",
                        json!({
                            "title": title,
                            "messageSeqs": [seq],
                            "source": {
                                "kind": "provider",
                                "provider": PROVIDER_ID,
                                "model": model,
                            },
                        }),
                    ) {
                        tracing::debug!(%error, session = self.agent.id().as_str(), "session title provider append skipped");
                    }
                }
            }
            Err(error) => {
                // Automatic generation is contained like the oracle service:
                // a failed auxiliary request is logged and never fails the turn.
                tracing::debug!(%error, session = self.agent.id().as_str(), "session title generation failed");
            }
        }
    }
}

#[derive(Clone, Copy)]
enum TitleTrigger {
    Fallback,
    MaybeProvider,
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

/// The logged main-request route. Like the oracle's `SessionTitleModelIdentity`
/// it keeps only provider and model: the title call picks its own effort.
fn route_from_config(config: &Value) -> Option<ModelRoute> {
    Some(ModelRoute {
        provider: config.get("provider").and_then(Value::as_str)?.to_owned(),
        model: config.get("model").and_then(Value::as_str)?.to_owned(),
        reasoning_effort: None,
        max_tokens: None,
    })
}

/// The oracle first-prompt provider's `selectReasoningEffort`: the route's
/// least supported effort, `model.reasoning.efforts[0]`.
fn least_reasoning_effort(efforts: &[String]) -> Option<String> {
    efforts.first().cloned()
}

async fn generate_with_model(
    model: Option<Arc<dyn ModelAdapter>>,
    agent: &Arc<Agent>,
    first: (u64, String),
    mut route: ModelRoute,
) -> Result<(String, u64, Value), String> {
    let model = model.ok_or_else(|| "session title backend is disposed".to_owned())?;
    let config = FirstPromptConfig {
        target_words: 5,
        target_cjk_characters: 10,
        max_input_bytes: MAX_INPUT_BYTES,
        max_output_tokens: MAX_OUTPUT_TOKENS as u32,
        timeout_ms: TITLE_TIMEOUT.as_millis() as u64,
        provider: None,
        model: None,
    };
    let mut input = frame_messages(&[FirstPromptUserMessage {
        seq: first.0,
        text: first.1.clone(),
    }]);
    if input.len() > MAX_INPUT_BYTES {
        input = truncate_title_utf8(&input, MAX_INPUT_BYTES);
    }
    let system = system_prompt(&config);
    route.reasoning_effort = None;
    route.max_tokens = Some(MAX_OUTPUT_TOKENS);

    // `messages` is intentionally the oracle payload shape rather than only
    // the flattened input string.
    let messages = vec![
        json!({"role":"system","content":system}),
        json!({"role":"user","content":input}),
    ];

    let (source, cancellation) = CancelSource::new();
    let first_seq = first.0;
    let operation = {
        let agent_id = agent.id();
        let agent = agent.clone();
        let route = route.clone();
        async move {
            let prepared = model
                .prepare_selecting_effort(&route, &least_reasoning_effort, &cancellation)
                .await
                .map_err(|error| error.to_string())?;
            // Durable audit event after preparation and before execution, with
            // the effort the prepared call resolved, as the oracle records it.
            let mut audit = json!({
                "titleProvider": PROVIDER_ID,
                "messageSeqs": [first_seq],
                "route": { "provider": route.provider, "model": route.model },
                "system": system,
                "messages": messages,
                "maxTokens": MAX_OUTPUT_TOKENS,
            });
            if let Some(effort) = &prepared.route().reasoning_effort {
                audit["reasoningEffort"] = Value::String(effort.clone());
            }
            agent
                .append_event("session/title-llm-request", audit)
                .map_err(|error| error.to_string())?;
            let request = ModelRequest {
                session_id: agent_id,
                position: StepPosition { turn: 0, step: 0 },
                header: RequestHeader {
                    config: prepared.route().clone(),
                    adapter_defaults: None,
                    tools: Vec::new(),
                },
                messages: vec![
                    ModelMessage::from(Message {
                        role: MessageRole::System,
                        content: json!([{ "type":"text", "text": system }]),
                        id: None,
                        source: Some(json!({"kind":"session-title"})),
                        name: None,
                    }),
                    ModelMessage::from(Message {
                        role: MessageRole::User,
                        content: json!([{ "type":"text", "text": input }]),
                        id: None,
                        source: Some(json!({"kind":"session-title"})),
                        name: None,
                    }),
                ],
                tool_history: None,
            };
            let mut stream = prepared
                .stream(request, cancellation)
                .map_err(|error| error.to_string())?;
            let mut output = String::new();
            let mut finish = None;
            while let Some(chunk) = stream.next().await {
                match chunk.map_err(|error| error.to_string())? {
                    StreamChunk::TextDelta { text, .. } => output.push_str(&text),
                    StreamChunk::Finish { reason, .. } => {
                        finish = Some(format!("{reason:?}"));
                        break;
                    }
                    _ => {}
                }
            }
            if finish.is_none() {
                return Err("title model stream ended without finish".to_owned());
            }
            Ok::<_, String>((output, route))
        }
    };
    let result = match tokio::time::timeout(TITLE_TIMEOUT, operation).await {
        Ok(result) => result?,
        Err(_) => {
            source.cancel(CancelCause::Hook {
                reason: "SESSION_TITLE_LLM_TIMEOUT".to_owned(),
            });
            return Err("session title model request timed out".to_owned());
        }
    };
    let title = title_from_output(&result.0);
    Ok((
        title,
        first.0,
        json!({"provider": result.1.provider, "model": result.1.model}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_route_drops_the_conversation_effort() {
        let route = route_from_config(&json!({
            "provider": "cmdcode",
            "model": "deepseek-v4.1",
            "reasoningEffort": "max",
            "maxTokens": 65536,
        }))
        .expect("route");
        assert_eq!(route.provider, "cmdcode");
        assert_eq!(route.model, "deepseek-v4.1");
        assert_eq!(route.reasoning_effort, None);
        assert_eq!(route.max_tokens, None);
    }

    #[test]
    fn title_effort_is_the_least_supported_one() {
        let efforts = ["off", "low", "max"].map(str::to_owned);
        assert_eq!(least_reasoning_effort(&efforts), Some("off".into()));
        assert_eq!(least_reasoning_effort(&[]), None);
    }
}
