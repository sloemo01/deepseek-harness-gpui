//! The `session-title-first-prompt-llm` plugin: one `sessionTitle` provider.
//!
//! Port of `packages/session/session-title-first-prompt-llm/src/index.ts`
//! `apply()`: validate the row's config, then register the
//! `first-prompt` provider with the `sessionTitle` service. The provider's
//! prompt, message framing, config validation, reasoning-effort selection, and
//! output interpretation live in [`crate::units::u025c`]; route preparation,
//! bounds, the pre-dispatch request record, cancellation, and stream assembly
//! live in `dsh-session-session-title-llm`.
//!
//! The auxiliary LLM call, the request recorder, and the resolved model
//! metadata are cross-lane surfaces, so [`TitleLlmHost`] supplies them.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value};
use dsh_session_session_title::units::u037c::normalize::normalize_session_title;
use dsh_session_session_title::units::u037c::{
    SessionTitleAutomaticMode, SessionTitleModelIdentity, SessionTitleProvider,
    SessionTitleProviderRequest, SessionTitleProviderResult, SessionTitleService,
    SessionTitleUserMessage,
};
use dsh_session_session_title_llm::units::u027c::{
    SessionTitleLlmConfig, SessionTitleLlmError, SessionTitleLlmFinish,
    SessionTitleLlmPreparedRequest, TitleLlm, TitleLlmBlock, TitleLlmExecutionContext,
    TitleLlmModelInfo, TitleLlmRoute, TitleLlmSession, execute_session_title_llm,
    resolve_session_title_llm_config,
};

use crate::units::u025c::{
    FirstPromptBlock, FirstPromptConfig, FirstPromptFinish, FirstPromptResponse, FirstPromptRoute,
    FirstPromptUserMessage, frame_messages, message_seqs_of, resolve_config,
    select_reasoning_effort, system_prompt, title_from_response,
};

/// Cordis plugin identity (`export const name`).
pub const NAME: &str = crate::units::u025c::NAME;

/// Required services (`export const inject`), in declaration order.
pub const INJECT: [&str; 3] = ["sessionTitle", "llm", "sessions"];

/// Title cadence this provider serves (`automatic`).
pub const AUTOMATIC: SessionTitleAutomaticMode = SessionTitleAutomaticMode::FirstPrompt;

/// The largest accepted title, the oracle's `Number.MAX_SAFE_INTEGER`: this
/// provider normalizes to one line and never truncates.
const NO_TITLE_LIMIT: usize = (1 << 53) - 1;

/// Parsed row configuration: this provider's targets plus the shared
/// execution controls.
#[derive(Debug, Clone)]
pub struct Config {
    /// Required execution controls plus title-length targets.
    pub first_prompt: FirstPromptConfig,
    /// The shared execution controls, validated by the title-LLM module.
    pub execution: SessionTitleLlmConfig,
}

/// The cross-lane surfaces one title request needs.
pub trait TitleLlmHost: Send + Sync {
    /// The auxiliary LLM call surface.
    fn llm(&self) -> Arc<dyn TitleLlm>;

    /// The exact-request recorder for one live session. `None` when this host
    /// cannot append `session/title-llm-request`; a request then fails loud
    /// instead of dispatching an unlogged model call.
    fn session(&self, session: &SessionTitleProviderRequest) -> Option<Arc<dyn TitleLlmSession>>;

    /// Resolved model metadata for the route a request will use.
    fn model_info(&self, route: &TitleLlmRoute) -> TitleLlmModelInfo;
}

/// Parse one composed row's config exactly as the oracle's schema does: five
/// required positive integers, optional `provider`/`model` supplied together,
/// and no other key.
///
/// # Errors
/// Fails on a non-object config, a missing required value, a non-number or
/// non-integer value, a non-positive target, a `timeoutMs` beyond
/// `MAX_TIMER_DELAY_MS`, an unpaired route override, or an unknown key.
pub fn parse_config(config: Value) -> Result<Config> {
    let config = if config.is_null() {
        Value::Object(Map::new())
    } else {
        config
    };
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("expected object but got {}", js_display(&config)))?;
    for key in object.keys() {
        if !matches!(
            key.as_str(),
            "targetWords"
                | "targetCjkCharacters"
                | "maxInputBytes"
                | "maxOutputTokens"
                | "timeoutMs"
                | "provider"
                | "model"
        ) {
            return Err(anyhow!("session-title-llm: unknown config key \"{key}\""));
        }
    }
    let number = |key: &str| -> Result<f64> {
        match object.get(key) {
            None | Some(Value::Null) => Err(anyhow!("$.{key} missing required value")),
            Some(Value::Number(value)) => Ok(value.as_f64().expect("finite JSON number")),
            Some(value) => Err(anyhow!(
                "$.{key} expected number but got {}",
                js_display(value)
            )),
        }
    };
    let positive_integer = |key: &str| -> Result<u64> {
        let value = number(key)?;
        if value.fract() != 0.0 || value < 1.0 {
            return Err(anyhow!(
                "session-title-first-prompt-llm: {key} must be a positive integer"
            ));
        }
        Ok(value as u64)
    };
    let optional_string = |key: &str| -> Result<Option<String>> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(value) => Err(anyhow!(
                "$.{key} expected string but got {}",
                js_display(value)
            )),
        }
    };
    let target_words = positive_integer("targetWords")?;
    let target_cjk_characters = positive_integer("targetCjkCharacters")?;
    let max_input_bytes = positive_integer("maxInputBytes")?;
    let max_output_tokens = positive_integer("maxOutputTokens")?;
    let timeout_ms = positive_integer("timeoutMs")?;
    let first_prompt = FirstPromptConfig {
        target_words: u32::try_from(target_words).map_err(|_| {
            anyhow!("$.targetWords expected number to be a 32-bit unsigned integer")
        })?,
        target_cjk_characters: u32::try_from(target_cjk_characters).map_err(|_| {
            anyhow!("$.targetCjkCharacters expected number to be a 32-bit unsigned integer")
        })?,
        max_input_bytes: usize::try_from(max_input_bytes)
            .map_err(|_| anyhow!("$.maxInputBytes expected number to fit the address space"))?,
        max_output_tokens: u32::try_from(max_output_tokens).map_err(|_| {
            anyhow!("$.maxOutputTokens expected number to be a 32-bit unsigned integer")
        })?,
        timeout_ms,
        provider: optional_string("provider")?,
        model: optional_string("model")?,
    };
    let execution = SessionTitleLlmConfig {
        max_input_bytes: first_prompt.max_input_bytes,
        max_output_tokens: first_prompt.max_output_tokens,
        timeout_ms: first_prompt.timeout_ms,
        provider: first_prompt.provider.clone(),
        model: first_prompt.model.clone(),
    };
    let execution =
        resolve_session_title_llm_config(&execution).map_err(|error| anyhow!("{error}"))?;
    let first_prompt = resolve_config(&first_prompt).map_err(|error| anyhow!("{error}"))?;
    Ok(Config {
        first_prompt,
        execution,
    })
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(_) => "[array]".to_owned(),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// The row's plugin: one provider registration per composed row.
pub struct FirstPromptTitlePlugin {
    config: Config,
    host: Arc<dyn TitleLlmHost>,
}

impl FirstPromptTitlePlugin {
    /// Build from already parsed configuration.
    pub fn new(config: Config, host: Arc<dyn TitleLlmHost>) -> Self {
        Self { config, host }
    }

    /// Build from one composed row's config value.
    ///
    /// # Errors
    /// See [`parse_config`].
    pub fn parse(config: Value, host: Arc<dyn TitleLlmHost>) -> Result<Self> {
        Ok(Self::new(parse_config(config)?, host))
    }
}

#[async_trait]
impl Plugin for FirstPromptTitlePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = ctx
            .get::<SessionTitleService>("sessionTitle")
            .ok_or_else(|| anyhow!("{NAME}: missing required service sessionTitle"))?;
        let provider = Arc::new(FirstPromptProvider {
            config: self.config.clone(),
            host: Arc::clone(&self.host),
        });
        let disposer = service
            .register(provider)
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move {
            disposer.dispose();
        })?;
        Ok(())
    }
}

/// The `first-prompt` provider itself.
struct FirstPromptProvider {
    config: Config,
    host: Arc<dyn TitleLlmHost>,
}

#[async_trait]
impl SessionTitleProvider for FirstPromptProvider {
    fn id(&self) -> &str {
        NAME
    }

    fn automatic(&self) -> SessionTitleAutomaticMode {
        AUTOMATIC
    }

    async fn generate(
        &self,
        request: SessionTitleProviderRequest,
    ) -> std::result::Result<SessionTitleProviderResult, String> {
        let messages: Vec<FirstPromptUserMessage> = request
            .messages
            .iter()
            .map(|message: &SessionTitleUserMessage| FirstPromptUserMessage {
                seq: message.seq,
                text: message.text.clone(),
            })
            .collect();
        let first =
            crate::units::u025c::first_message(&messages).map_err(|error| error.to_string())?;
        let session = self.host.session(&request).ok_or_else(|| {
            "session-title-llm: no request recorder is available for the titled session".to_string()
        })?;
        let route = request
            .route
            .as_ref()
            .map(|route| TitleLlmRoute {
                provider: route.provider.clone(),
                model: route.model.clone(),
            })
            .unwrap_or_else(|| TitleLlmRoute {
                provider: String::new(),
                model: String::new(),
            });
        let model_info = self.host.model_info(&route);
        let prepared = SessionTitleLlmPreparedRequest {
            system: system_prompt(&self.config.first_prompt),
            input: frame_messages(&[first.clone()]),
            message_seqs: message_seqs_of(first),
            select_reasoning_effort: Arc::new(|model: &TitleLlmModelInfo| {
                select_reasoning_effort(&model.reasoning_efforts)
            }),
        };
        let context = TitleLlmExecutionContext {
            session,
            route: request.route.as_ref().map(|route| TitleLlmRoute {
                provider: route.provider.clone(),
                model: route.model.clone(),
            }),
            aborted: request.signal.aborted(),
        };
        let response = execute_session_title_llm(
            &self.host.llm(),
            &self.config.execution,
            &context,
            NAME,
            &prepared,
            &model_info,
        )
        .await
        .map_err(|error| error.message)?;
        let interpreted = FirstPromptResponse {
            blocks: response
                .blocks
                .into_iter()
                .map(|block| match block {
                    TitleLlmBlock::Text { text } => FirstPromptBlock::Text(text),
                    TitleLlmBlock::ToolCall { .. } => FirstPromptBlock::ToolCall,
                    TitleLlmBlock::Other => FirstPromptBlock::Other,
                })
                .collect(),
            finish: match response.finish {
                SessionTitleLlmFinish::Stop => FirstPromptFinish::Stop,
                SessionTitleLlmFinish::ToolCalls => FirstPromptFinish::ToolCalls,
                SessionTitleLlmFinish::MaxTokens => FirstPromptFinish::MaxTokens,
            },
            model: FirstPromptRoute {
                provider: response.model.provider.clone(),
                model: response.model.model.clone(),
            },
        };
        let title = title_from_response(&interpreted, |title| {
            normalize_session_title(title, NO_TITLE_LIMIT)
        })
        .map_err(|error| error.to_string())?;
        Ok(SessionTitleProviderResult {
            title,
            message_seqs: message_seqs_of(first),
            model: Some(SessionTitleModelIdentity {
                provider: response.model.provider,
                model: response.model.model,
            }),
        })
    }
}

/// A host with no auxiliary LLM: a row mounting this provider cannot generate.
pub struct UnavailableTitleLlmHost;

#[async_trait]
impl TitleLlm for UnavailableTitleLlmHost {
    async fn execute(
        &self,
        _route: &TitleLlmRoute,
        _max_tokens: u32,
        _system: &str,
        _input: &str,
        _reasoning_effort: Option<String>,
        _timeout_ms: u64,
    ) -> std::result::Result<(Vec<TitleLlmBlock>, SessionTitleLlmFinish), SessionTitleLlmError>
    {
        Err(SessionTitleLlmError::new(
            "session-title-llm: no auxiliary LLM surface is mounted",
        ))
    }
}

impl TitleLlmHost for UnavailableTitleLlmHost {
    fn llm(&self) -> Arc<dyn TitleLlm> {
        Arc::new(UnavailableTitleLlmHost)
    }

    fn session(&self, _request: &SessionTitleProviderRequest) -> Option<Arc<dyn TitleLlmSession>> {
        None
    }

    fn model_info(&self, _route: &TitleLlmRoute) -> TitleLlmModelInfo {
        TitleLlmModelInfo::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_prelude::serde_json::json;
    use dsh_session_session_title::units::u037c::{
        SessionTitleService, TitleAbortSignal, TitleLogger, TitleSession, TitleSessionStore,
    };

    fn plugin_config() -> Config {
        parse_config(json!({
            "targetWords": 6,
            "targetCjkCharacters": 16,
            "maxInputBytes": 4096,
            "maxOutputTokens": 64,
            "timeoutMs": 10000,
        }))
        .expect("complete config")
    }

    struct QuietLogger;

    impl TitleLogger for QuietLogger {
        fn warn(&self, _message: &str) {}
    }

    struct NoSessions;

    impl TitleSessionStore for NoSessions {
        fn is_live(&self, _session: &Arc<dyn TitleSession>) -> bool {
            true
        }
    }

    fn service() -> Arc<SessionTitleService> {
        SessionTitleService::new(
            dsh_session_session_title::units::u037c::SessionTitleConfig {
                fallback_max_words: 6,
                fallback_max_bytes: 400,
                max_title_bytes: 400,
            },
            Arc::new(NoSessions),
            Arc::new(QuietLogger),
        )
        .unwrap()
    }

    fn provider(config: &Config) -> FirstPromptProvider {
        FirstPromptProvider {
            config: config.clone(),
            host: Arc::new(UnavailableTitleLlmHost),
        }
    }

    #[test]
    fn config_requires_the_oracle_controls() {
        let config = parse_config(json!({
            "targetWords": 6,
            "targetCjkCharacters": 16,
            "maxInputBytes": 4096,
            "maxOutputTokens": 64,
            "timeoutMs": 10000,
        }))
        .expect("complete config");
        assert_eq!(config.first_prompt.target_words, 6);
        assert_eq!(config.execution.timeout_ms, 10_000);
        assert_eq!(config.execution.provider, None);

        let error = parse_config(json!({"targetWords": 6}))
            .err()
            .expect("missing");
        assert_eq!(
            error.to_string(),
            "$.targetCjkCharacters missing required value"
        );
        let error = parse_config(json!({})).err().expect("empty");
        assert_eq!(error.to_string(), "$.targetWords missing required value");
    }

    #[test]
    fn config_rejects_shapes_the_oracle_rejects() {
        let base = json!({
            "targetWords": 6,
            "targetCjkCharacters": 16,
            "maxInputBytes": 4096,
            "maxOutputTokens": 64,
            "timeoutMs": 10000,
        });
        let mut unknown = base.clone();
        unknown["extra"] = json!(1);
        assert_eq!(
            parse_config(unknown).err().unwrap().to_string(),
            "session-title-llm: unknown config key \"extra\""
        );
        let mut unpaired = base.clone();
        unpaired["provider"] = json!("deepseek");
        assert_eq!(
            parse_config(unpaired).err().unwrap().to_string(),
            "session-title-llm: provider and model must be supplied together"
        );
        let mut zero = base.clone();
        zero["targetWords"] = json!(0);
        assert_eq!(
            parse_config(zero).err().unwrap().to_string(),
            "session-title-first-prompt-llm: targetWords must be a positive integer"
        );
        let mut fraction = base.clone();
        fraction["targetCjkCharacters"] = json!(1.5);
        assert_eq!(
            parse_config(fraction).err().unwrap().to_string(),
            "session-title-first-prompt-llm: targetCjkCharacters must be a positive integer"
        );
        let mut slow = base.clone();
        slow["timeoutMs"] =
            json!(dsh_session_session_title_llm::units::u027c::MAX_TIMER_DELAY_MS + 1);
        assert!(
            parse_config(slow)
                .err()
                .unwrap()
                .to_string()
                .contains("must not exceed")
        );
        let mut wrong = base;
        wrong["maxInputBytes"] = json!("many");
        assert_eq!(
            parse_config(wrong).err().unwrap().to_string(),
            "$.maxInputBytes expected number but got many"
        );
    }

    #[test]
    fn registration_takes_the_first_prompt_cadence_and_our_id() {
        let provider = provider(&plugin_config());
        assert_eq!(provider.id(), "session-title-first-prompt-llm");
        assert_eq!(provider.automatic(), SessionTitleAutomaticMode::FirstPrompt);
        assert_eq!(INJECT, ["sessionTitle", "llm", "sessions"]);
    }

    #[test]
    fn mounting_registers_one_provider_and_unload_withdraws_it() {
        dsh_prelude::futures::executor::block_on(async {
            let service = service();
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&TitleServiceProvider(service.clone()))
                .await
                .unwrap();
            let plugin =
                FirstPromptTitlePlugin::new(plugin_config(), Arc::new(UnavailableTitleLlmHost));
            runtime.mount(&plugin).await.unwrap();
            let duplicate = service.register(Arc::new(provider(&plugin_config())));
            assert_eq!(
                duplicate.err().unwrap().to_string(),
                "session-title provider \"session-title-first-prompt-llm\" is already registered"
            );
            runtime.shutdown().await;
            assert!(
                service
                    .register(Arc::new(provider(&plugin_config())))
                    .is_ok(),
                "unload withdraws exactly this registration"
            );
        });
    }

    struct TitleServiceProvider(Arc<SessionTitleService>);

    #[async_trait]
    impl Plugin for TitleServiceProvider {
        fn name(&self) -> &'static str {
            "session-title"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("sessionTitle", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    /// Without a request recorder a generation fails loud instead of logging
    /// nothing, and without an LLM it fails before any model call.
    #[test]
    fn generation_requires_a_recorder_and_an_llm() {
        dsh_prelude::futures::executor::block_on(async {
            let provider = provider(&plugin_config());
            let request = SessionTitleProviderRequest {
                session: Arc::new(UnrecordedSession),
                messages: vec![SessionTitleUserMessage {
                    seq: 1,
                    text: "hello".into(),
                }],
                route: None,
                current_title: None,
                signal: TitleAbortSignal::default(),
            };
            let error = provider.generate(request).await.err().expect("no recorder");
            assert!(error.contains("no request recorder"), "{error}");
            assert_eq!(
                provider
                    .generate(SessionTitleProviderRequest {
                        session: Arc::new(UnrecordedSession),
                        messages: vec![],
                        route: None,
                        current_title: None,
                        signal: TitleAbortSignal::default(),
                    })
                    .await
                    .err()
                    .unwrap(),
                "first-prompt title provider requires one human message"
            );
        });
    }

    struct UnrecordedSession;

    impl TitleSession for UnrecordedSession {
        fn id(&self) -> String {
            "s".into()
        }

        fn object_identity(&self) -> usize {
            1
        }

        fn events(&self) -> Vec<dsh_session_session_title::units::u037c::TitleEvent> {
            vec![]
        }

        fn append_title(
            &self,
            _data: dsh_session_session_title::units::u037c::SessionTitleEventData,
        ) -> std::result::Result<(), dsh_session_session_title::units::u037c::SessionTitleError>
        {
            Ok(())
        }

        fn is_seeded(&self) -> bool {
            false
        }

        fn origin(&self) -> Option<String> {
            None
        }

        fn request_route(&self) -> Option<SessionTitleModelIdentity> {
            None
        }

        // No durable step boundary has been recorded for this mock.
        fn last_step_is_start(&self) -> bool {
            false
        }
    }
}
