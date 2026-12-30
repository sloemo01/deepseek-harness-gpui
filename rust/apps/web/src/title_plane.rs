//! Host composition of the oracle's session-title plane: the `title` and
//! `titleInput` session projections, the log-backed [`SessionTitleService`],
//! its shipped `session-title-first-prompt-llm` provider over the composed
//! OpenAI-completions route, and the live-event driver that schedules,
//! generates, and streams titles for every live agent.
//!
//! Oracle anchors: `packages/session/session-title/src/index.ts` (service,
//! projections, fallback cadence), `packages/session/session-title-llm`
//! (auxiliary request execution), and
//! `packages/session/session-title-first-prompt-llm` (prompt construction and
//! output interpretation). The pure folds and prompt logic live in the owning
//! crates; this module is only the host composition the oracle expresses as
//! Cordis plugin wiring.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};

use dsh_api_session_controller::units::u002::composer::ModelApiKeyResolver;
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_llm_llm::chat_completions::{
    ChatApiKey, ChatCompletions, ChatConfig, ChatEvent, FinishReason, RetryPolicy,
};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{
    ProjectionDefinition, ProjectionEvent, ProjectionWire,
};
use dsh_session_session_title::units::u037c::{
    LiveTitleSession, LiveTitleSessionStore, SessionTitleAutomaticMode, SessionTitleConfig,
    SessionTitleProvider, SessionTitleProviderRequest, SessionTitleProviderResult,
    SessionTitleService, SessionTitleSnapshot, SessionTitleSource, TitleLogger, TitleSession,
    fallback_session_title, normalize_session_title,
    session_title_user_message_of, title_event_of,
};
use dsh_session_session_title_first_prompt_llm::units::u025c::{
    FirstPromptConfig, FirstPromptUserMessage, first_message, frame_messages, message_seqs_of,
    resolve_config, system_prompt, title_from_output,
};
use dsh_experimental_session_title_all_prompts_llm::units::u081a as all_prompts;

use crate::backend::BackendModelApiKeyResolver;
use crate::auxiliary_model::{self, Rows};

/// Shipped oracle config of the `session-title` plugin
/// (`packages/bundle/base/cordis.patch.yml`).
const FALLBACK_MAX_WORDS: usize = 5;
const FALLBACK_MAX_BYTES: usize = 40;
const MAX_TITLE_BYTES: usize = 80;

/// Shipped oracle config of the `session-title-first-prompt-llm` plugin.
const TARGET_WORDS: u32 = 5;
const TARGET_CJK_CHARACTERS: u32 = 10;
const MAX_INPUT_BYTES: usize = 4096;
const MAX_OUTPUT_TOKENS: u32 = 4096;
const TIMEOUT_MS: u64 = 60_000;

/// Registered provider identity recorded with generated titles.
const TITLE_PROVIDER_ID: &str = "session-title-first-prompt-llm";

/// Shipped oracle config of the `session-title-all-prompts-llm` plugin
/// (`packages/experimental/session-titles-bundle/cordis.patch.yml`): the
/// first-prompt values except the output ceiling.
const ALL_PROMPTS_MAX_OUTPUT_TOKENS: u32 = 64;
/// Provider identity of the conversation-following titles.
const ALL_PROMPTS_PROVIDER_ID: &str = "session-title-all-prompts-llm";
/// Bundle whose profile layer swaps `session-title-llm` for the all-prompts
/// provider ("Conversation-following titles" in Plugins).
pub const TITLES_BUNDLE: &str = "@deepseek-ai/dsh-experimental-session-titles-bundle";

/// The packages of the two providers.
const FIRST_PROMPT_PACKAGE: &str = "@deepseek-ai/dsh-session-title-first-prompt-llm";
const ALL_PROMPTS_PACKAGE: &str = "@deepseek-ai/dsh-session-title-all-prompts-llm";

/// Which oracle title provider the profile selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleStrategy {
    /// `session-title-first-prompt-llm`: one title from the first human message.
    FirstPrompt,
    /// `session-title-all-prompts-llm`: re-titled on every human prompt,
    /// anchored on the current provider title.
    AllPrompts,
    /// Neither: their rows are off, so only a plugin may title chats.
    Off,
}

impl TitleStrategy {
    /// The strategy the profile in `profile_dir` selects.
    pub fn of_profile(profile_dir: &std::path::Path) -> Self {
        // Without rows to read, the bundle list alone decides.
        let selected = if crate::plugin_inventory::bundle_enabled(profile_dir, TITLES_BUNDLE) {
            Self::AllPrompts
        } else {
            Self::FirstPrompt
        };
        let Ok(rows) = crate::plugin_inventory::composed_rows(profile_dir) else { return selected };
        let rows = dsh_vendor_include::units::u102a::flatten(&rows);
        let mut titles = rows
            .iter()
            .map(|(_, entry)| &entry.options)
            .filter_map(|row| match row["name"].as_str()? {
                FIRST_PROMPT_PACKAGE => Some((Self::FirstPrompt, row)),
                ALL_PROMPTS_PACKAGE => Some((Self::AllPrompts, row)),
                _ => None,
            })
            .peekable();
        if titles.peek().is_none() {
            return selected;
        }
        titles
            .find(|(_, row)| !crate::plugin_inventory::disabled_value(row.get("disabled"), "web").0)
            .map_or(Self::Off, |(strategy, _)| strategy)
    }

    fn provider_id(self) -> &'static str {
        match self {
            Self::FirstPrompt | Self::Off => TITLE_PROVIDER_ID,
            Self::AllPrompts => ALL_PROMPTS_PROVIDER_ID,
        }
    }

    fn automatic(self) -> SessionTitleAutomaticMode {
        match self {
            Self::FirstPrompt | Self::Off => SessionTitleAutomaticMode::FirstPrompt,
            Self::AllPrompts => SessionTitleAutomaticMode::AllPrompts,
        }
    }

    fn max_output_tokens(self, config: &FirstPromptConfig) -> u32 {
        match self {
            Self::FirstPrompt | Self::Off => config.max_output_tokens,
            Self::AllPrompts => ALL_PROMPTS_MAX_OUTPUT_TOKENS,
        }
    }
}

/// One provider call's model-visible request: system text, framed input, and
/// the human message seqs it covers.
#[derive(Debug, PartialEq, Eq)]
struct PreparedTitle {
    system: String,
    input: String,
    seqs: Vec<u64>,
}

/// Build the request each oracle provider sends. First-prompt frames only the
/// first human message; all-prompts frames every message and, when the
/// current title came from a provider, anchors it as `currentTitle` with the
/// stability rules (a fallback or user title is never an anchor).
fn prepare_title(
    strategy: TitleStrategy,
    config: &FirstPromptConfig,
    messages: &[dsh_session_session_title::units::u037c::SessionTitleUserMessage],
    current_title: Option<&dsh_session_session_title::units::u037c::SessionTitleSnapshot>,
) -> Result<PreparedTitle, String> {
    match strategy {
        TitleStrategy::Off => Err("session-title-llm: titles are turned off".to_owned()),
        TitleStrategy::FirstPrompt => {
            let messages: Vec<FirstPromptUserMessage> = messages
                .iter()
                .map(|message| FirstPromptUserMessage {
                    seq: message.seq,
                    text: message.text.clone(),
                })
                .collect();
            let first = first_message(&messages).map_err(|error| error.0)?;
            Ok(PreparedTitle {
                system: system_prompt(config),
                input: frame_messages(std::slice::from_ref(first)),
                seqs: message_seqs_of(first),
            })
        }
        TitleStrategy::AllPrompts => {
            if messages.is_empty() {
                return Err(
                    "session-title-llm: at least one source message is required".to_owned(),
                );
            }
            let anchor = current_title
                .filter(|title| {
                    matches!(
                        title.source,
                        dsh_session_session_title::units::u037c::SessionTitleSource::Provider { .. }
                    )
                })
                .map(|title| title.title.as_str());
            let targets = all_prompts::config::ResolvedConfig {
                max_input_bytes: config.max_input_bytes as u64,
                max_output_tokens: u64::from(ALL_PROMPTS_MAX_OUTPUT_TOKENS),
                timeout_ms: config.timeout_ms,
                provider: config.provider.clone(),
                model: config.model.clone(),
                target_words: u64::from(config.target_words),
                target_cjk_characters: u64::from(config.target_cjk_characters),
            };
            let framed: Vec<all_prompts::types::SessionTitleUserMessage> = messages
                .iter()
                .map(|message| all_prompts::types::SessionTitleUserMessage {
                    seq: message.seq,
                    text: message.text.clone(),
                })
                .collect();
            Ok(PreparedTitle {
                system: all_prompts::prompt::system_prompt(&targets, anchor.is_some()),
                input: all_prompts::prompt::frame_messages(&framed, anchor),
                seqs: messages.iter().map(|message| message.seq).collect(),
            })
        }
    }
}

/// The composed deployment's one OpenAI-completions route. The turn composer
/// is constructed with the same constants in
/// `OpenAiCompletionsModelAdapter::nvidia_nim`.
const COMPLETIONS_BASE_URL: &str = "https://integrate.api.nvidia.com/v1";
const COMPLETIONS_API_KEY_ENV: &str = "NVIDIA_NIM_API_KEY";

// ---------------------------------------------------------------------------
// Projections
// ---------------------------------------------------------------------------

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

fn eligible_user_message(event: &ProjectionEvent) -> Option<Value> {
    if event.kind != "user/message" {
        return None;
    }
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
    Some(json!({ "seq": event.seq, "text": text }))
}

/// The client-visible `title` projection: latest `session/title` text wins,
/// with `null` before the first accepted title. Wire summaries include it so
/// cold list rows surface titles without opening history.
pub fn title_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: "title".to_owned(),
        init: Box::new(|_, _| Value::Null),
        apply: Box::new(|state, event| {
            if event.kind != "session/title" {
                return state.clone();
            }
            event
                .data
                .get("title")
                .and_then(Value::as_str)
                .filter(|title| !title.is_empty())
                .map(|title| Value::String(title.to_owned()))
                .unwrap_or_else(|| state.clone())
        }),
        wire: Some(ProjectionWire {
            view: Box::new(|state| state.clone()),
            summary: true,
        }),
        state_version: 1,
    }
}

/// The host-only `titleInput` projection (`stateVersion` 3): first eligible
/// human message, total eligible count, and newest eligible seq.
pub fn title_input_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: "titleInput".to_owned(),
        init: Box::new(|_, _| json!({ "first": null, "count": 0, "lastSeq": null })),
        apply: Box::new(|state, event| {
            let Some(message) = eligible_user_message(event) else {
                return state.clone();
            };
            let count = state.get("count").and_then(Value::as_u64).unwrap_or(0) + 1;
            let first = state
                .get("first")
                .cloned()
                .filter(|first| !first.is_null())
                .unwrap_or_else(|| message.clone());
            json!({
                "first": first,
                "count": count,
                "lastSeq": message.get("seq").cloned().unwrap_or(Value::Null),
            })
        }),
        wire: None,
        state_version: 3,
    }
}

// ---------------------------------------------------------------------------
// Provider
// ---------------------------------------------------------------------------

struct TracingTitleLogger;

impl TitleLogger for TracingTitleLogger {
    fn warn(&self, message: &str) {
        tracing::warn!("{message}");
    }
}

/// The shipped title provider: one auxiliary OpenAI-completions call over the
/// session's logged main-request route. The profile's [`TitleStrategy`]
/// decides, per call, whether it behaves as the first-prompt provider
/// (`u025c`) or the conversation-following all-prompts provider (`u081a`).
struct FirstPromptTitleProvider {
    registry: LiveAgentRegistry,
    strategy: Arc<dyn Fn() -> TitleStrategy + Send + Sync>,
    api_keys: Arc<BackendModelApiKeyResolver>,
    config: FirstPromptConfig,
    /// The composition's model adapter, set once the turn composition exists;
    /// titles then run over the same provider route as the conversation.
    model: Arc<std::sync::OnceLock<Arc<dyn dsh_core_agent_loop::ModelAdapter>>>,
    /// The profile's LLM runtime, used to read the route's first supported
    /// reasoning effort the way the oracle's `selectReasoningEffort` does.
    llm: Arc<std::sync::OnceLock<Arc<dsh_llm_llm::units::u085c::runtime::LlmRuntime>>>,
    stand_in: Arc<std::sync::OnceLock<StandIn>>,
    choice: Arc<std::sync::OnceLock<Choice>>,
}

/// The model the person named for titles, asked for each title.
type Choice = Box<dyn Fn() -> Rows + Send + Sync>;

/// The model that writes the titles for chats of a provider that answers chats only.
type StandIn = Box<dyn Fn(&str) -> Option<(String, String)> + Send + Sync>;

/// Why one title call gave no title.
#[derive(Debug)]
struct TitleCallFailure {
    message: String,
    /// Asking differently may work: the provider called the request invalid
    /// (HTTP 400), or the output tokens ran out.
    ask_again: bool,
}

impl From<dsh_core_agent_loop::Failure> for TitleCallFailure {
    fn from(failure: dsh_core_agent_loop::Failure) -> Self {
        // The OpenAI-compatible routes report the status only as the start of
        // the message ("400: {...}").
        let status = failure.provider.status;
        let ask_again = status == Some(400)
            || status.is_none()
                && failure.message.strip_prefix("400").is_some_and(|rest| rest.starts_with([' ', ':']));
        Self { ask_again, message: failure.message }
    }
}

impl From<&str> for TitleCallFailure {
    fn from(message: &str) -> Self {
        Self { message: message.to_owned(), ask_again: false }
    }
}

/// How one title call asks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TitleAttempt {
    effort: Option<String>,
    max_tokens: u32,
}

/// The calls to try in turn: the lowest effort under the strategy's ceiling,
/// then the lowest thinking effort with `roomy` tokens. Where a route has no
/// way to say "off", the model thinks anyway and spends a small ceiling on it.
fn title_attempts(efforts: &[String], max_tokens: u32, roomy: u32) -> Vec<TitleAttempt> {
    let thinking = efforts.iter().find(|effort| *effort != "off").or(efforts.first());
    let mut attempts = vec![
        TitleAttempt { effort: efforts.first().cloned(), max_tokens },
        TitleAttempt { effort: thinking.cloned(), max_tokens: roomy.max(max_tokens) },
    ];
    attempts.dedup();
    attempts
}

/// The one call for an effort the person named. A level the model does not list
/// stops the title; one that thinks gets `roomy` tokens. Without a list, which
/// only a Host without a runtime has, the name is passed on.
fn named_attempt(
    route: &(String, String),
    efforts: &[String],
    effort: String,
    max_tokens: u32,
    roomy: u32,
) -> Result<TitleAttempt, String> {
    if !efforts.is_empty() && !efforts.contains(&effort) {
        return Err(format!(
            "session-title: {}/{} does not support reasoning effort \"{effort}\"",
            route.0, route.1
        ));
    }
    let max_tokens = if effort == "off" { max_tokens } else { roomy.max(max_tokens) };
    Ok(TitleAttempt { effort: Some(effort), max_tokens })
}

/// Try each call until one gives a title or fails in a way that asking
/// differently does not change. The error names every call made.
async fn first_accepted<Answer>(
    attempts: Vec<TitleAttempt>,
    mut ask: impl FnMut(TitleAttempt) -> Answer,
) -> Result<String, String>
where
    Answer: Future<Output = Result<String, TitleCallFailure>>,
{
    let mut failures = Vec::new();
    for attempt in attempts {
        let asked = format!("{}, {} tokens", attempt.effort.as_deref().unwrap_or("no effort"), attempt.max_tokens);
        match ask(attempt).await {
            Ok(title) => return Ok(title),
            Err(failure) => {
                failures.push(format!("{} ({asked})", failure.message));
                if !failure.ask_again {
                    break;
                }
            }
        }
    }
    Err(failures.join("; then "))
}

impl FirstPromptTitleProvider {
    /// The route's reasoning efforts, lowest first. Empty when no runtime is
    /// attached or the model has no reasoning controls.
    async fn title_efforts(&self, route: &(String, String)) -> Result<Vec<String>, String> {
        let Some(llm) = self.llm.get() else {
            return Ok(Vec::new());
        };
        let info = llm
            .resolve_model_info(&route.0, &route.1, None)
            .await
            .map_err(|error| format!("session-title-llm: {}", error.failure.message))?;
        Ok(info
            .reasoning
            .map(|reasoning| reasoning.efforts.iter().map(|effort| effort.id.clone()).collect())
            .unwrap_or_default())
    }

    /// Record the exact auxiliary request before dispatch, mirroring the
    /// oracle's log-only `session/title-llm-request` event. Append failure
    /// never retracts the generation: the oracle's append is durable-log
    /// bookkeeping, and a session that cannot accept it is already tearing
    /// down.
    fn record_request(
        &self,
        provider_id: &str,
        max_tokens: u32,
        session_id: &str,
        message_seqs: &[u64],
        route_provider: &str,
        route_model: &str,
        system: &str,
        input: &str,
        reasoning_effort: Option<&str>,
    ) {
        let Some(agent) = self.registry.get(&SessionId::from(session_id.to_owned())) else {
            return;
        };
        let messages = json!([{
            "id": uuid::Uuid::new_v4().to_string(),
            "role": "user",
            "source": { "kind": "dsh-session-title-llm" },
            "content": [{ "type": "text", "text": input }],
        }]);
        let mut data = json!({
            "titleProvider": provider_id,
            "messageSeqs": message_seqs,
            "route": { "provider": route_provider, "model": route_model },
            "system": system,
            "messages": messages,
            "maxTokens": max_tokens,
        });
        if let Some(effort) = reasoning_effort {
            data["reasoningEffort"] = Value::from(effort);
        }
        let _ = agent.append_event("session/title-llm-request", data);
    }

    /// One text-only auxiliary call through the composition's model adapter.
    async fn run_adapter(
        &self,
        model: Arc<dyn dsh_core_agent_loop::ModelAdapter>,
        route: &(String, String),
        system: &str,
        input: &str,
        session_id: &str,
        reasoning_effort: Option<String>,
        max_tokens: u32,
    ) -> Result<String, TitleCallFailure> {
        use dsh_core_agent_loop::{
            FinishReason as LoopFinish, ModelMessage, ModelRequest, ModelRoute, RequestHeader,
            StepPosition, StreamChunk,
        };
        let route = ModelRoute {
            provider: route.0.clone(),
            model: route.1.clone(),
            reasoning_effort,
            max_tokens: Some(u64::from(max_tokens)),
        };
        let (_cancel_source, cancellation) = dsh_core_agent::CancelSource::new();
        let prepared = model
            .prepare(&route, &cancellation)
            .await
            .map_err(TitleCallFailure::from)?;
        let message = |role, text: &str| {
            ModelMessage::from(dsh_core::events::Message {
                role,
                content: json!([{ "type": "text", "text": text }]),
                id: None,
                source: Some(json!({ "kind": "dsh-session-title-llm" })),
                name: None,
            })
        };
        let request = ModelRequest {
            session_id: SessionId::from(session_id.to_owned()),
            position: StepPosition { turn: 0, step: 0 },
            header: RequestHeader {
                config: route,
                adapter_defaults: None,
                tools: Vec::new(),
            },
            messages: vec![
                message(dsh_core::events::MessageRole::System, system),
                message(dsh_core::events::MessageRole::User, input),
            ],
            tool_history: None,
        };
        let mut stream = prepared
            .stream(request, cancellation)
            .map_err(TitleCallFailure::from)?;
        use futures::StreamExt;
        let mut text = String::new();
        let mut finish = None;
        while let Some(chunk) = stream.next().await {
            match chunk.map_err(TitleCallFailure::from)? {
                StreamChunk::TextDelta { text: delta, .. } => text.push_str(&delta),
                StreamChunk::ToolCallDelta { .. } => {
                    return Err("title output must contain text only".into());
                }
                StreamChunk::Finish { reason, .. } => {
                    finish = Some(reason);
                    break;
                }
                _ => {}
            }
        }
        match finish {
            Some(LoopFinish::Stop) | None => Ok(text),
            Some(LoopFinish::MaxTokens { .. }) => Err(TitleCallFailure {
                message: "title output reached maxOutputTokens".to_owned(),
                ask_again: true,
            }),
            Some(LoopFinish::ToolCalls) => {
                Err("title output must contain text only".into())
            }
            // The oracle's `terminalFinish` rethrows the failure itself.
            Some(LoopFinish::Error { failure } | LoopFinish::Aborted { failure }) => {
                Err(failure.into())
            }
        }
    }

    async fn generate_title(
        &self,
        request: &SessionTitleProviderRequest,
    ) -> Result<SessionTitleProviderResult, String> {
        request.signal.throw_if_aborted().map_err(|error| error.0)?;
        let strategy = (self.strategy)();
        let max_tokens = strategy.max_output_tokens(&self.config);
        let PreparedTitle { system, input, seqs } = prepare_title(
            strategy,
            &self.config,
            &request.messages,
            request.current_title.as_ref(),
        )?;
        let input_bytes = input.len();
        if input_bytes > self.config.max_input_bytes {
            return Err(format!(
                "session-title-llm: input is {input_bytes} bytes, exceeding maxInputBytes {}",
                self.config.max_input_bytes
            ));
        }
        let rows = self.choice.get().map(|choice| choice()).unwrap_or_default();
        let llm = self.llm.get().map(|llm| &**llm);
        let chosen = tokio::time::timeout(
            Duration::from_millis(self.config.timeout_ms),
            auxiliary_model::select(auxiliary_model::TITLES, &rows, llm),
        )
        .await
        .map_err(|_| "session-title-llm: SESSION_TITLE_TIMEOUT".to_owned())?
        .map_err(|error| format!("session-title-llm: {error}"))?;
        let chosen_route = chosen.as_ref().and_then(|chosen| chosen.route.clone());
        let route = match (chosen_route, &self.config.provider, &self.config.model) {
            (Some(route), ..) => route,
            (None, Some(provider), Some(model)) => (provider.clone(), model.clone()),
            _ => {
                let route = request.route.clone().ok_or_else(|| {
                    "session-title-llm: no logged request route is available; configure provider and model together".to_owned()
                })?;
                let stand_in = self.stand_in.get().and_then(|find| find(&route.provider));
                stand_in.unwrap_or((route.provider, route.model))
            }
        };
        let efforts = self.title_efforts(&route).await?;
        let attempts = match chosen.and_then(|chosen| chosen.effort) {
            Some(effort) => vec![named_attempt(&route, &efforts, effort, max_tokens, self.config.max_output_tokens)?],
            None => title_attempts(&efforts, max_tokens, self.config.max_output_tokens),
        };
        let record = |attempt: &TitleAttempt| {
            self.record_request(
                strategy.provider_id(),
                attempt.max_tokens,
                &request.session.id(),
                &seqs,
                &route.0,
                &route.1,
                &system,
                &input,
                attempt.effort.as_deref(),
            );
        };

        if let Some(model) = self.model.get().cloned() {
            let session_id = request.session.id();
            let (route, system, input, session_id) = (&route, &system, &input, &session_id);
            let answer = first_accepted(attempts, |attempt| {
                let model = model.clone();
                record(&attempt);
                async move {
                    request.signal.throw_if_aborted().map_err(|error| TitleCallFailure::from(error.0.as_str()))?;
                    self.run_adapter(model, route, system, input, session_id, attempt.effort, attempt.max_tokens).await
                }
            });
            let output = tokio::time::timeout(Duration::from_millis(self.config.timeout_ms), answer)
                .await
                .map_err(|_| "session-title-llm: SESSION_TITLE_TIMEOUT".to_owned())?
                .map_err(|error| format!("session-title-llm: {error}"))?;
            request.signal.throw_if_aborted().map_err(|error| error.0)?;
            let title = normalize_session_title(&title_from_output(&output), usize::MAX);
            if title.is_empty() {
                return Err("session-title-llm: title model produced no text".to_owned());
            }
            return Ok(SessionTitleProviderResult {
                title,
                message_seqs: seqs,
                model: Some(
                    dsh_session_session_title::units::u037c::SessionTitleModelIdentity {
                        provider: route.0.clone(),
                        model: route.1.clone(),
                    },
                ),
            });
        }
        record(&attempts[0]);
        request.signal.throw_if_aborted().map_err(|error| error.0)?;
        let resolved_key = self
            .api_keys
            .resolve_api_key(COMPLETIONS_API_KEY_ENV)
            .await?;
        let client = ChatCompletions::new(ChatConfig {
            base_url: COMPLETIONS_BASE_URL.to_owned(),
            model: route.1.clone(),
            api_key_env: COMPLETIONS_API_KEY_ENV.to_owned(),
            api_key: resolved_key.map(ChatApiKey::new),
            retry: RetryPolicy {
                max_retries: 0,
                ..RetryPolicy::default()
            },
            read_timeout: Duration::from_millis(self.config.timeout_ms.max(1)),
        })
        .map_err(|error| format!("session-title-llm: {error}"))?;

        let mut body = serde_json::Map::new();
        body.insert(
            "messages".into(),
            json!([
                { "role": "system", "content": system },
                { "role": "user", "content": input },
            ]),
        );
        body.insert(
            "max_tokens".into(),
            Value::from(max_tokens),
        );
        body.insert("stream_options".into(), json!({ "include_usage": true }));

        let token = dsh_llm_llm::chat_completions::CancellationToken::new();
        {
            let signal = request.signal.clone();
            let watcher = token.clone();
            tokio::spawn(async move {
                while !signal.aborted() {
                    if watcher.is_cancelled() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                watcher.cancel();
            });
        }

        let assembly = async {
            let mut text = String::new();
            let mut saw_tool_call = false;
            let mut finish = None;
            let stream = client.stream(body, token);
            tokio::pin!(stream);
            use futures::StreamExt;
            while let Some(item) = stream.next().await {
                match item.map_err(|error| format!("session-title-llm: {error}"))? {
                    ChatEvent::TextDelta(delta) => text.push_str(&delta),
                    ChatEvent::ToolCall(_) | ChatEvent::ToolCallDelta { .. } => {
                        saw_tool_call = true;
                    }
                    ChatEvent::Finish(reason) => finish = Some(reason),
                    ChatEvent::ReasoningDelta(_) | ChatEvent::Usage(_) => {}
                }
            }
            Ok::<_, String>((text, saw_tool_call, finish))
        };
        let (text, saw_tool_call, finish) =
            match tokio::time::timeout(Duration::from_millis(self.config.timeout_ms), assembly)
                .await
            {
                Ok(result) => result?,
                Err(_) => return Err("session-title-llm: SESSION_TITLE_TIMEOUT".to_owned()),
            };
        request.signal.throw_if_aborted().map_err(|error| error.0)?;
        match finish {
            Some(FinishReason::Stop) | None => {}
            Some(FinishReason::ToolCalls) => {
                return Err("session-title-llm: title output must contain text only".to_owned());
            }
            Some(FinishReason::Length) => {
                return Err("session-title-llm: title output reached maxOutputTokens".to_owned());
            }
            Some(FinishReason::ContentFilter | FinishReason::Other(_)) => {
                return Err("session-title-llm: title output must contain text only".to_owned());
            }
        }
        if saw_tool_call {
            return Err("session-title-llm: title output must contain text only".to_owned());
        }
        let title = normalize_session_title(&title_from_output(&text), usize::MAX);
        if title.is_empty() {
            return Err("session-title-llm: title model produced no text".to_owned());
        }
        Ok(SessionTitleProviderResult {
            title,
            message_seqs: seqs,
            model: Some(
                dsh_session_session_title::units::u037c::SessionTitleModelIdentity {
                    provider: route.0,
                    model: route.1,
                },
            ),
        })
    }
}

#[async_trait]
impl SessionTitleProvider for FirstPromptTitleProvider {
    fn id(&self) -> &str {
        (self.strategy)().provider_id()
    }

    fn automatic(&self) -> SessionTitleAutomaticMode {
        (self.strategy)().automatic()
    }

    fn enabled(&self) -> bool {
        (self.strategy)() != TitleStrategy::Off
    }

    async fn generate(
        &self,
        request: SessionTitleProviderRequest,
    ) -> Result<SessionTitleProviderResult, String> {
        self.generate_title(&request).await
    }
}

// ---------------------------------------------------------------------------
// Live driver
// ---------------------------------------------------------------------------

/// Title work waiting for the model request to be admitted. The oracle's
/// deferred fallback and provider revision run after the synchronous burst of
/// events that ends the request admission, so the fallback title lands after
/// `request/context` and before the provider's `session/title-llm-request`.
#[derive(Default)]
struct DeferredTitleWork {
    fallback: Option<Arc<dyn TitleSession>>,
    automatic: Option<(Arc<dyn TitleSession>, u64, u64, Option<dsh_session_session_title::units::u037c::SessionTitleModelIdentity>)>,
}

/// Longest wait for a request admission before deferred title work runs anyway.
const TITLE_DEFER_LIMIT: Duration = Duration::from_millis(750);

/// Run deferred fallback then provider work, in that order, on one task.
fn flush_deferred_title_work(service: &Arc<SessionTitleService>, deferred: &Arc<Mutex<DeferredTitleWork>>) {
    let work = std::mem::take(&mut *deferred.lock().expect("title deferral poisoned"));
    if work.fallback.is_none() && work.automatic.is_none() {
        return;
    }
    let service = service.clone();
    tokio::spawn(async move {
        if let Some(session) = work.fallback
            && let Err(error) = service.ensure_fallback(&session).await
        {
            tracing::warn!("session-title: fallback title update failed: {}", error.0);
        }
        if let Some((session, revision, through_seq, route)) = work.automatic
            && let Err(error) = service
                .run_automatic(session, revision, through_seq, route)
                .await
            && !error.0.contains("aborted")
            && !error.0.contains("state changed without cancellation")
            && !error.0.contains("disposed")
        {
            tracing::warn!(
                "session-title: automatic title generation failed: {}",
                error.0
            );
        }
    });
}

/// The title of a chat with this log. Before one is written, it is the first
/// words of the person, as the service's own fallback.
pub fn title_of(events: &[EventEnvelope]) -> Option<String> {
    let written = events.iter().rev().find(|event| event.kind == "session/title");
    if let Some(title) = written.and_then(|event| event.data["title"].as_str()) {
        return Some(title.to_owned());
    }
    let first = events.iter().find_map(|event| session_title_user_message_of(&title_event_of(event)))?;
    let title = fallback_session_title(&first.text, FALLBACK_MAX_WORDS, FALLBACK_MAX_BYTES);
    (!title.is_empty()).then_some(title)
}

/// Whether Claude wrote the title. It is written once then, also where titles
/// follow the conversation: each request counts toward the person's plan.
fn written_by_claude(title: &SessionTitleSnapshot) -> bool {
    matches!(
        &title.source,
        SessionTitleSource::Provider { model: Some(model), .. }
            if model.provider == crate::backend::claude_chats::PROVIDER
    )
}

/// Drive the oracle's `session/event` title hooks for one live agent. The
/// closure observes the committed session log: eligible human messages
/// schedule generation and defer the deterministic fallback; each matching
/// `request/header` starts the pending provider revision without blocking
/// the commit path.
fn attach_title_driver(service: Arc<SessionTitleService>, agent: &Arc<Agent>) {
    let weak: Weak<Agent> = Arc::downgrade(agent);
    let deferred = Arc::new(Mutex::new(DeferredTitleWork::default()));
    agent
        .session()
        .observe(Arc::new(move |event: &EventEnvelope| {
            let Some(agent) = weak.upgrade() else {
                return;
            };
            match event.kind.as_str() {
                "user/message" => {
                    let title_event = title_event_of(event);
                    if session_title_user_message_of(&title_event).is_none() {
                        return;
                    }
                    let session: Arc<dyn TitleSession> = LiveTitleSession::new(agent).into_facade();
                    let stays = service.get(&session).is_some_and(|title| written_by_claude(&title));
                    if stays || service.on_user_message(&session, event.seq.get()).is_none() {
                        tracing::debug!(
                            "session-title: user message at seq {} scheduled no automatic work",
                            event.seq.get()
                        );
                    }
                    deferred
                        .lock()
                        .expect("title deferral poisoned")
                        .fallback = Some(session);
                    let service = service.clone();
                    let deferred = deferred.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(TITLE_DEFER_LIMIT).await;
                        flush_deferred_title_work(&service, &deferred);
                    });
                }
                "request/header" => {
                    let session: Arc<dyn TitleSession> = LiveTitleSession::new(agent).into_facade();
                    let header_seq = event.seq.get();
                    let Some((revision, through_seq)) =
                        service.on_request_header(&session, header_seq)
                    else {
                        tracing::debug!(
                            "session-title: request/header at seq {header_seq} found no pending work"
                        );
                        return;
                    };
                    let route = event
                        .data
                        .get("header")
                        .and_then(|header| header.get("config"))
                        .map(|config| {
                            dsh_session_session_title::units::u037c::SessionTitleModelIdentity {
                                provider: config
                                    .get("provider")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned(),
                                model: config
                                    .get("model")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned(),
                            }
                        });
                    deferred
                        .lock()
                        .expect("title deferral poisoned")
                        .automatic = Some((session, revision, through_seq, route));
                    let service = service.clone();
                    let deferred = deferred.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(TITLE_DEFER_LIMIT).await;
                        flush_deferred_title_work(&service, &deferred);
                    });
                }
                "request/context" => flush_deferred_title_work(&service, &deferred),
                _ => {}
            }
        }));
}

// ---------------------------------------------------------------------------
// Composition
// ---------------------------------------------------------------------------

/// The installed title plane: projections, service, provider registration,
/// and the lifecycle driver. Dropping is process-lifetime in practice; the
/// service aborts in-flight generation on dispose.
pub struct TitlePlane {
    service: Arc<SessionTitleService>,
    model: Arc<std::sync::OnceLock<Arc<dyn dsh_core_agent_loop::ModelAdapter>>>,
    llm: Arc<std::sync::OnceLock<Arc<dsh_llm_llm::units::u085c::runtime::LlmRuntime>>>,
    stand_in: Arc<std::sync::OnceLock<StandIn>>,
    choice: Arc<std::sync::OnceLock<Choice>>,
    _registration: dsh_session_session_title::units::u037c::SessionTitleRegistrationDisposer,
}

impl TitlePlane {
    /// The composed service, for the command plane's rename facade.
    pub fn service(&self) -> Arc<SessionTitleService> {
        self.service.clone()
    }

    /// Route title generation through the composition's model adapter, as the
    /// conversation does; only the first call takes effect.
    pub fn set_model(&self, model: Arc<dyn dsh_core_agent_loop::ModelAdapter>) {
        let _ = self.model.set(model);
    }

    /// Attach the profile's LLM runtime so title requests carry the route's
    /// first supported reasoning effort; only the first call takes effect.
    pub fn set_llm(&self, llm: Arc<dsh_llm_llm::units::u085c::runtime::LlmRuntime>) {
        let _ = self.llm.set(llm);
    }

    /// Lets `choice` name the title model; only the first call takes effect.
    pub(crate) fn set_choice(&self, choice: impl Fn() -> Rows + Send + Sync + 'static) {
        let _ = self.choice.set(Box::new(choice));
    }

    /// Lets `find` name another model for the chats of a provider.
    pub fn set_stand_in(&self, find: impl Fn(&str) -> Option<(String, String)> + Send + Sync + 'static) {
        let _ = self.stand_in.set(Box::new(find));
    }
}

/// Install the complete session-title composition over the central
/// projection runtime and the composition's live-agent registry: register
/// the `title`/`titleInput` projections, create the service with the shipped
/// oracle limits, register the first-prompt provider, and drive automatic
/// generation for every live and future agent.
pub fn install_title_plane(
    projections: &SessionProjectionRuntime,
    registry: LiveAgentRegistry,
    api_keys: Arc<BackendModelApiKeyResolver>,
    strategy: Arc<dyn Fn() -> TitleStrategy + Send + Sync>,
) -> Result<TitlePlane, String> {
    projections
        .register(title_projection_definition())
        .map_err(|error| format!("title projection registration failed: {error}"))?;
    projections
        .register(title_input_projection_definition())
        .map_err(|error| format!("titleInput projection registration failed: {error}"))?;

    let config = SessionTitleConfig {
        fallback_max_words: FALLBACK_MAX_WORDS,
        fallback_max_bytes: FALLBACK_MAX_BYTES,
        max_title_bytes: MAX_TITLE_BYTES,
    };
    let service = SessionTitleService::new(
        config,
        Arc::new(LiveTitleSessionStore::new(registry.clone())),
        Arc::new(TracingTitleLogger),
    )
    .map_err(|error| error.0)?;

    let provider_config = resolve_config(&FirstPromptConfig {
        target_words: TARGET_WORDS,
        target_cjk_characters: TARGET_CJK_CHARACTERS,
        max_input_bytes: MAX_INPUT_BYTES,
        max_output_tokens: MAX_OUTPUT_TOKENS,
        timeout_ms: TIMEOUT_MS,
        provider: None,
        model: None,
    })
    .map_err(|error| error.0)?;
    let model_slot = Arc::new(std::sync::OnceLock::new());
    let llm_slot = Arc::new(std::sync::OnceLock::new());
    let stand_in = Arc::new(std::sync::OnceLock::new());
    let choice = Arc::new(std::sync::OnceLock::new());
    let registration = service
        .register(Arc::new(FirstPromptTitleProvider {
            registry: registry.clone(),
            strategy,
            api_keys,
            config: provider_config,
            model: model_slot.clone(),
            llm: llm_slot.clone(),
            stand_in: stand_in.clone(),
            choice: choice.clone(),
        }))
        .map_err(|error| error.0)?;

    {
        let driver = service.clone();
        registry.observe_lifecycle(move |agent, edge| match edge {
            AgentLifecycleEdge::Created => attach_title_driver(driver.clone(), agent),
            AgentLifecycleEdge::Disposed => {
                driver.on_session_disposed(agent.id().as_str());
            }
        });
    }
    for agent in registry.list() {
        attach_title_driver(service.clone(), &agent);
    }

    Ok(TitlePlane {
        service,
        model: model_slot,
        llm: llm_slot,
        stand_in,
        choice,
        _registration: registration,
    })
}

/// Command-plane rename facade over the composed service, resolving the exact
/// live agent per request exactly as the oracle resolves `ctx.sessions`.
pub struct ServiceTitleFacade {
    service: Arc<SessionTitleService>,
    registry: LiveAgentRegistry,
}

impl ServiceTitleFacade {
    pub fn new(service: Arc<SessionTitleService>, registry: LiveAgentRegistry) -> Self {
        Self { service, registry }
    }
}

impl dsh_api_session_controller::units::u002::commands::SessionTitleFacade for ServiceTitleFacade {
    fn rename(
        &self,
        session_id: &str,
        title: &str,
    ) -> Result<(String, i64), dsh_api_session_controller::units::u002::commands::TitleFailure>
    {
        use dsh_api_session_controller::units::u002::commands::TitleFailure;
        let Some(agent) = self.registry.get(&SessionId::from(session_id.to_owned())) else {
            return Err(TitleFailure::Internal(format!(
                "session \"{session_id}\" is not live in this store"
            )));
        };
        let session: Arc<dyn TitleSession> = LiveTitleSession::new(agent).into_facade();
        let snapshot = self.service.rename(&session, title).map_err(|error| {
            if error.0.contains("visible characters") {
                TitleFailure::Invalid(error.0)
            } else {
                TitleFailure::Internal(error.0)
            }
        })?;
        Ok((snapshot.title, snapshot.event_seq as i64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_session_session_projection::units::u038a::ProjectionEvent;
    use dsh_session_session_title::units::u037c::{
        SessionTitleAutomaticMode, SessionTitleSnapshot,
    };

    fn projection_event(kind: &str, seq: u64, data: Value) -> ProjectionEvent {
        ProjectionEvent {
            kind: kind.to_owned(),
            seq,
            time: 0,
            data: data.into(),
            surface_op: None,
        }
    }

    fn shipped_config() -> FirstPromptConfig {
        resolve_config(&FirstPromptConfig {
            target_words: TARGET_WORDS,
            target_cjk_characters: TARGET_CJK_CHARACTERS,
            max_input_bytes: MAX_INPUT_BYTES,
            max_output_tokens: MAX_OUTPUT_TOKENS,
            timeout_ms: TIMEOUT_MS,
            provider: None,
            model: None,
        })
        .expect("shipped config")
    }

    fn human(seq: u64, text: &str) -> dsh_session_session_title::units::u037c::SessionTitleUserMessage {
        dsh_session_session_title::units::u037c::SessionTitleUserMessage {
            seq,
            text: text.to_owned(),
        }
    }

    fn titled(title: &str, source: dsh_session_session_title::units::u037c::SessionTitleSource) -> SessionTitleSnapshot {
        SessionTitleSnapshot {
            title: title.to_owned(),
            message_seqs: vec![1],
            source,
            event_seq: 5,
            updated_at: 0.0,
        }
    }

    #[test]
    fn a_title_is_asked_for_again_with_thinking_and_more_tokens() {
        let efforts = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let attempt = |effort: Option<&str>, max_tokens| TitleAttempt { effort: effort.map(str::to_owned), max_tokens };
        assert_eq!(
            title_attempts(&efforts(&["off", "low", "high"]), 64, 4096),
            [attempt(Some("off"), 64), attempt(Some("low"), 4096)]
        );
        assert_eq!(title_attempts(&efforts(&["low", "high"]), 64, 4096), [attempt(Some("low"), 64), attempt(Some("low"), 4096)]);
        assert_eq!(title_attempts(&[], 64, 4096), [attempt(None, 64), attempt(None, 4096)]);
        assert_eq!(title_attempts(&efforts(&["low"]), 4096, 4096), [attempt(Some("low"), 4096)], "the same call is not made twice");
    }

    #[tokio::test]
    async fn a_refused_or_cut_off_title_call_gives_way_to_the_next_one() {
        let attempts = || title_attempts(&["off".to_owned(), "low".to_owned()], 64, 4096);
        let failure = |message: &str| TitleCallFailure::from(dsh_core_agent_loop::Failure::new("PROVIDER", message));
        // As GMI Cloud's answer arrives, without a status of its own.
        let refused = || failure(r#"400: {"message":"The model or service ID does not exist."}"#);
        let cut_off = || TitleCallFailure { message: "title output reached maxOutputTokens".to_owned(), ask_again: true };
        assert!(refused().ask_again);
        assert!(!failure("4000 tokens are left").ask_again);
        assert!(!failure("503 status code (no body)").ask_again);
        for first in [refused(), cut_off()] {
            let asked = std::cell::RefCell::new(Vec::new());
            let mut first = Some(first);
            let title = first_accepted(attempts(), |attempt| {
                asked.borrow_mut().push(attempt);
                std::future::ready(first.take().map_or_else(|| Ok("Title".to_owned()), Err))
            });
            assert_eq!(title.await.unwrap(), "Title");
            assert_eq!(asked.take(), attempts());
        }
        let mut calls = 0;
        let failed = first_accepted(attempts(), |_| {
            calls += 1;
            std::future::ready(Err("offline".into()))
        });
        assert_eq!(failed.await.unwrap_err(), "offline (off, 64 tokens)");
        assert_eq!(calls, 1, "asking differently does not help here");
        let failed = first_accepted(attempts(), |_| std::future::ready(Err(cut_off())));
        assert_eq!(
            failed.await.unwrap_err(),
            "title output reached maxOutputTokens (off, 64 tokens); then title output reached maxOutputTokens (low, 4096 tokens)"
        );
    }

    #[test]
    fn a_named_effort_is_the_only_call_and_an_unlisted_one_stops_the_title() {
        let route = ("example".to_owned(), "small".to_owned());
        let efforts = ["off".to_owned(), "high".to_owned()];
        let high = named_attempt(&route, &efforts, "high".into(), 64, 4096).unwrap();
        assert_eq!(high, TitleAttempt { effort: Some("high".into()), max_tokens: 4096 });
        let off = named_attempt(&route, &efforts, "off".into(), 64, 4096).unwrap();
        assert_eq!(off.max_tokens, 64);
        let refused = named_attempt(&route, &efforts, "max".into(), 64, 4096).unwrap_err();
        assert_eq!(refused, "session-title: example/small does not support reasoning effort \"max\"");
    }

    /// The default profile keeps the first-prompt provider: the first human
    /// message only, the shipped 4096-token ceiling, every prompt after the
    /// first leaves the title alone.
    #[test]
    fn first_prompt_strategy_frames_only_the_first_message() {
        let strategy = TitleStrategy::FirstPrompt;
        assert_eq!(strategy.automatic(), SessionTitleAutomaticMode::FirstPrompt);
        assert_eq!(strategy.provider_id(), "session-title-first-prompt-llm");
        assert_eq!(strategy.max_output_tokens(&shipped_config()), 4096);
        let prepared = prepare_title(
            strategy,
            &shipped_config(),
            &[human(1, "Fix the login bug"), human(4, "Now add tests")],
            None,
        )
        .expect("prepared");
        assert_eq!(prepared.seqs, vec![1]);
        assert_eq!(
            prepared.input,
            "Generate the session title from this JSON array of human messages:\n[{\"seq\":1,\"text\":\"Fix the login bug\"}]"
        );
        assert!(!prepared.system.contains("currentTitle"));
    }

    /// "Conversation-following titles" re-titles on every prompt from all
    /// human messages, anchored on the provider title, under its 64-token cap.
    #[test]
    fn all_prompts_strategy_follows_the_conversation() {
        use dsh_session_session_title::units::u037c::SessionTitleSource;
        let strategy = TitleStrategy::AllPrompts;
        assert_eq!(strategy.automatic(), SessionTitleAutomaticMode::AllPrompts);
        assert_eq!(strategy.provider_id(), "session-title-all-prompts-llm");
        assert_eq!(strategy.max_output_tokens(&shipped_config()), 64);
        let messages = [human(1, "Fix the login bug"), human(4, "Now add tests")];
        let provider_title = titled(
            "Login bug fix",
            SessionTitleSource::Provider {
                provider: "session-title-all-prompts-llm".into(),
                model: None,
            },
        );
        let prepared = prepare_title(strategy, &shipped_config(), &messages, Some(&provider_title))
            .expect("prepared");
        assert_eq!(prepared.seqs, vec![1, 4]);
        assert_eq!(
            prepared.input,
            "Update the session title from this JSON object:\n{\"currentTitle\":\"Login bug fix\",\"messages\":[{\"seq\":1,\"text\":\"Fix the login bug\"},{\"seq\":4,\"text\":\"Now add tests\"}]}"
        );
        assert!(prepared.system.contains("return it exactly unchanged"));

        // The fallback title is no anchor: the model titles from scratch.
        let fallback = titled("Fix the login", SessionTitleSource::Fallback);
        let prepared = prepare_title(strategy, &shipped_config(), &messages, Some(&fallback))
            .expect("prepared");
        assert!(prepared.input.starts_with("Generate the session title from this JSON array"));
        assert!(!prepared.system.contains("currentTitle"));
    }

    /// The profile manifest's bundle list selects the strategy.
    #[test]
    fn the_titles_bundle_selects_the_all_prompts_strategy() {
        let dir = std::env::temp_dir().join(format!("dsh-title-strategy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("profile dir");
        let write = |bundles: Value| {
            std::fs::write(
                dir.join("package.json"),
                json!({"dsh": {"profile": {"bundles": bundles}}}).to_string(),
            )
            .expect("manifest");
        };
        write(json!(["@deepseek-ai/dsh-base"]));
        assert_eq!(TitleStrategy::of_profile(&dir), TitleStrategy::FirstPrompt);
        write(json!(["@deepseek-ai/dsh-base", TITLES_BUNDLE]));
        assert_eq!(TitleStrategy::of_profile(&dir), TitleStrategy::AllPrompts);
        let patch = |rows: &str| std::fs::write(dir.join("cordis.patch.yml"), rows).expect("patch");
        patch("- insert:\n    - id: session-title-llm\n      name: '@deepseek-ai/dsh-session-title-first-prompt-llm'\n");
        write(json!([]));
        assert_eq!(TitleStrategy::of_profile(&dir), TitleStrategy::FirstPrompt);
        // A plugin that titles chats itself turns the shipped row off.
        patch("- insert:\n    - id: session-title-llm\n      name: '@deepseek-ai/dsh-session-title-first-prompt-llm'\n      disabled: true\n");
        assert_eq!(TitleStrategy::of_profile(&dir), TitleStrategy::Off);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn title_projection_is_latest_wins_with_summary_wire() {
        let definition = title_projection_definition();
        let init = (definition.init)(&Value::Null, 0);
        assert_eq!(init, Value::Null);
        let titled = (definition.apply)(
            &init,
            &projection_event(
                "session/title",
                3,
                json!({"title":"Fix the bug","messageSeqs":[1],"source":{"kind":"fallback"}}),
            ),
        );
        assert_eq!(titled, json!("Fix the bug"));
        let untitled = (definition.apply)(&titled, &projection_event("user/message", 4, json!({})));
        assert_eq!(untitled, json!("Fix the bug"));
        let wire = definition.wire.expect("title declares a wire view");
        assert!(wire.summary);
        assert_eq!((wire.view)(&untitled), json!("Fix the bug"));
    }

    #[test]
    fn title_input_projection_counts_only_eligible_human_messages() {
        let definition = title_input_projection_definition();
        assert!(definition.wire.is_none());
        assert_eq!(definition.state_version, 3);
        let init = (definition.init)(&Value::Null, 0);
        let user_message = |seq: u64, text: &str| {
            projection_event(
                "user/message",
                seq,
                json!({
                    "source": {"kind": "user"},
                    "content": [{"type": "text", "text": text}],
                }),
            )
        };
        let one = (definition.apply)(&init, &user_message(2, "hello there"));
        assert_eq!(one["count"], json!(1));
        assert_eq!(one["first"]["seq"], json!(2));
        assert_eq!(one["lastSeq"], json!(2));
        for source in ["progress-reminder", "progress-continuation"] {
            let note = projection_event("user/message", 3, json!({
                "source":{"kind":source},"content":[{"type":"text","text":"Go on with the work"}],
            }));
            assert_eq!((definition.apply)(&init, &note), init);
            assert_eq!((definition.apply)(&one, &note), one);
        }
        // Non-user sources and blank text never enter the aggregate.
        let system_message = projection_event(
            "user/message",
            3,
            json!({
                "source": {"kind": "system"},
                "content": [{"type": "text", "text": "system text"}],
            }),
        );
        let unchanged = (definition.apply)(&one, &system_message);
        assert_eq!(unchanged["count"], json!(1));
        let two = (definition.apply)(&unchanged, &user_message(5, "second"));
        assert_eq!(two["count"], json!(2));
        assert_eq!(two["first"]["seq"], json!(2));
        assert_eq!(two["lastSeq"], json!(5));
    }

    #[test]
    fn model_selection_unit_publishes_exact_wire_face() {
        use dsh_session_session_projection::units::u038a::SessionProjection;
        let unit = crate::command_plane::ModelSelectionProjectionUnit;
        assert_eq!(unit.id(), "modelSelection");
        assert_eq!(unit.version(), 3);
        assert!(unit.has_wire_view());
        let init = unit.initial_state();
        let selected = unit.apply(
            &init,
            &projection_event(
                "model/selection",
                1,
                json!({"provider":"nvidia-nim","model":"nvidia/nemotron-3.5-bolt-e4b"}),
            ),
        );
        let view = unit.wire_view(&selected).expect("wire view");
        assert_eq!(view["lastUsed"], Value::Null);
        assert_eq!(view["next"]["provider"], json!("nvidia-nim"));
        assert_eq!(view["next"]["model"], json!("nvidia/nemotron-3.5-bolt-e4b"));
        assert!(unit.validate_view(&view));
        let used = unit.apply(
            &selected,
            &projection_event(
                "request/header",
                2,
                json!({"header":{"config":{"provider":"nvidia-nim","model":"nvidia/nemotron-3.5-bolt-e4b"}}}),
            ),
        );
        let view = unit.wire_view(&used).expect("wire view");
        assert_eq!(
            view["lastUsed"]["model"],
            json!("nvidia/nemotron-3.5-bolt-e4b")
        );
        assert_eq!(view["next"]["model"], json!("nvidia/nemotron-3.5-bolt-e4b"));
    }

    struct FixedProvider;

    #[async_trait]
    impl SessionTitleProvider for FixedProvider {
        fn id(&self) -> &str {
            "session-title-first-prompt-llm"
        }

        fn automatic(&self) -> SessionTitleAutomaticMode {
            SessionTitleAutomaticMode::FirstPrompt
        }

        async fn generate(
            &self,
            request: SessionTitleProviderRequest,
        ) -> Result<SessionTitleProviderResult, String> {
            let first = request.messages.first().expect("one message");
            Ok(SessionTitleProviderResult {
                title: "Generated Title".to_owned(),
                message_seqs: vec![first.seq],
                model: None,
            })
        }
    }

    /// Stub whose mode and id follow a [`TitleStrategy`], as the shipped
    /// provider's do; it titles every message it is given, with a model of the
    /// named provider.
    struct StrategyProvider(TitleStrategy, &'static str);

    #[async_trait]
    impl SessionTitleProvider for StrategyProvider {
        fn id(&self) -> &str {
            self.0.provider_id()
        }

        fn automatic(&self) -> SessionTitleAutomaticMode {
            self.0.automatic()
        }

        async fn generate(
            &self,
            request: SessionTitleProviderRequest,
        ) -> Result<SessionTitleProviderResult, String> {
            Ok(SessionTitleProviderResult {
                title: format!("Title over {} messages", request.messages.len()),
                message_seqs: request.messages.iter().map(|message| message.seq).collect(),
                model: Some(dsh_session_session_title::units::u037c::SessionTitleModelIdentity {
                    provider: self.1.to_owned(),
                    model: "small".to_owned(),
                }),
            })
        }
    }

    /// Under the all-prompts strategy a later prompt re-titles the session
    /// over every human message; a user rename still stops it.
    #[tokio::test]
    async fn all_prompts_strategy_retitles_on_a_later_prompt() {
        let titles = titles_over_two_prompts("nvidia-nim").await;
        assert_eq!(titles, ["Title over 1 messages", "Title over 2 messages"]);
    }

    #[tokio::test]
    async fn a_title_from_claude_is_written_once() {
        let titles = titles_over_two_prompts(crate::backend::claude_chats::PROVIDER).await;
        assert_eq!(titles, ["Title over 1 messages"]);
    }

    /// The titles that a model of `provider` writes while the person sends two
    /// messages and titles follow the conversation.
    async fn titles_over_two_prompts(provider: &'static str) -> Vec<String> {
        let registry = LiveAgentRegistry::new();
        let service = SessionTitleService::new(
            SessionTitleConfig {
                fallback_max_words: FALLBACK_MAX_WORDS,
                fallback_max_bytes: FALLBACK_MAX_BYTES,
                max_title_bytes: MAX_TITLE_BYTES,
            },
            Arc::new(LiveTitleSessionStore::new(registry.clone())),
            Arc::new(TracingTitleLogger),
        )
        .expect("service");
        let _registration = service
            .register(Arc::new(StrategyProvider(TitleStrategy::AllPrompts, provider)))
            .expect("registration");
        let agent = activate(&registry, "title-follows");
        attach_title_driver(service.clone(), &agent);
        let session: Arc<dyn TitleSession> = LiveTitleSession::new(agent.clone()).into_facade();
        let prompt = |id: &str, text: &str| {
            agent
                .append_surface_event(
                    "user/message",
                    json!({
                        "id": id,
                        "role": "user",
                        "source": {"kind": "user"},
                        "content": [{"type": "text", "text": text}],
                    }),
                    json!("append"),
                    None,
                )
                .expect("user message");
            agent
                .append_event(
                    "request/header",
                    json!({"header":{"config":{"provider":"nvidia-nim","model":"nemotron"}},"reason":"initial"}),
                )
                .expect("request header");
        };
        let written = async || {
            for _ in 0..100 {
                tokio::time::sleep(Duration::from_millis(20)).await;
                let title = service.get(&session);
                if title.is_some_and(|title| title.source != SessionTitleSource::Fallback) {
                    return;
                }
            }
            panic!("no title was written");
        };

        prompt("m1", "fix the flaky test in the parser");
        written().await;
        prompt("m2", "now port the parser to the new lexer");
        tokio::time::sleep(TITLE_DEFER_LIMIT * 2).await;

        let events = agent.events();
        let titles = events.iter().filter(|event| {
            event.kind == "session/title" && event.data["source"]["kind"] == "provider"
        });
        let titles = titles.map(|event| event.data["title"].as_str().unwrap().to_owned());
        let titles = titles.collect();
        service.rename(&session, "Pinned").expect("rename");
        assert!(service.on_user_message(&session, 99).is_none());
        titles
    }

    fn activate(registry: &LiveAgentRegistry, id: &str) -> Arc<Agent> {
        let header = SessionHeader::new(SessionId::from(id), 0);
        let session = LiveSession::new(header, Vec::new()).expect("session");
        registry
            .activate(session, AgentOptions::default())
            .expect("agent")
    }

    #[tokio::test]
    async fn driver_generates_and_streams_titles_for_live_agents() {
        let registry = LiveAgentRegistry::new();
        let config = SessionTitleConfig {
            fallback_max_words: FALLBACK_MAX_WORDS,
            fallback_max_bytes: FALLBACK_MAX_BYTES,
            max_title_bytes: MAX_TITLE_BYTES,
        };
        let service = SessionTitleService::new(
            config,
            Arc::new(LiveTitleSessionStore::new(registry.clone())),
            Arc::new(TracingTitleLogger),
        )
        .expect("service");
        let _registration = service
            .register(Arc::new(FixedProvider))
            .expect("registration");
        {
            let driver = service.clone();
            registry.observe_lifecycle(move |agent, edge| match edge {
                AgentLifecycleEdge::Created => attach_title_driver(driver.clone(), agent),
                AgentLifecycleEdge::Disposed => {
                    driver.on_session_disposed(agent.id().as_str());
                }
            });
        }
        let agent = activate(&registry, "title-driven");
        agent
            .append_surface_event(
                "user/message",
                json!({
                    "id": "m1",
                    "role": "user",
                    "source": {"kind": "user"},
                    "content": [{"type": "text", "text": "fix the flaky test in the parser"}],
                }),
                json!("append"),
                None,
            )
            .expect("user message");
        agent
            .append_event(
                "request/header",
                json!({"header":{"config":{"provider":"nvidia-nim","model":"nemotron"}},"reason":"initial"}),
            )
            .expect("request header");

        let session: Arc<dyn TitleSession> = LiveTitleSession::new(agent.clone()).into_facade();
        let mut snapshot: Option<SessionTitleSnapshot> = None;
        for _ in 0..100 {
            if let Some(current) = service.get(&session) {
                if matches!(
                    &current.source,
                    dsh_session_session_title::units::u037c::SessionTitleSource::Provider {
                        provider,
                        ..
                    } if provider == TITLE_PROVIDER_ID
                ) {
                    snapshot = Some(current);
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let snapshot = snapshot.expect("provider-generated title committed");
        assert_eq!(snapshot.title, "Generated Title");
        assert_eq!(snapshot.message_seqs, vec![0]);

        // A user rename pins the title: later messages schedule nothing.
        let renamed = service
            .rename(&session, "  My pinned title  ")
            .expect("rename");
        assert_eq!(renamed.title, "My pinned title");
        assert!(service.on_user_message(&session, 10).is_none());
    }

    #[tokio::test]
    async fn fallback_lands_before_provider_generation() {
        let registry = LiveAgentRegistry::new();
        let config = SessionTitleConfig {
            fallback_max_words: FALLBACK_MAX_WORDS,
            fallback_max_bytes: FALLBACK_MAX_BYTES,
            max_title_bytes: MAX_TITLE_BYTES,
        };
        let service = SessionTitleService::new(
            config,
            Arc::new(LiveTitleSessionStore::new(registry.clone())),
            Arc::new(TracingTitleLogger),
        )
        .expect("service");
        let agent = activate(&registry, "fallback-driven");
        attach_title_driver(service.clone(), &agent);
        agent
            .append_surface_event(
                "user/message",
                json!({
                    "id": "m1",
                    "role": "user",
                    "source": {"kind": "user"},
                    "content": [{"type": "text", "text": "alpha beta gamma delta epsilon zeta"}],
                }),
                json!("append"),
                None,
            )
            .expect("user message");
        let before = title_of(&agent.events());
        let session: Arc<dyn TitleSession> = LiveTitleSession::new(agent).into_facade();
        let mut fallback = None;
        for _ in 0..100 {
            if let Some(current) = service.get(&session) {
                fallback = Some(current);
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let fallback = fallback.expect("fallback title committed");
        assert_eq!(
            fallback.source,
            dsh_session_session_title::units::u037c::SessionTitleSource::Fallback
        );
        // Oracle fallback caps: five whitespace-delimited words.
        assert_eq!(fallback.title, "alpha beta gamma delta epsilon");
        assert_eq!(before, Some(fallback.title));
    }
}
