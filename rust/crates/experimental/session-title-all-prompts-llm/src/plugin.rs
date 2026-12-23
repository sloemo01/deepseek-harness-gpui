//! The `session-title-all-prompts-llm` plugin: one `sessionTitle` provider.
//!
//! Port of `packages/experimental/session-title-all-prompts-llm/src/index.ts`
//! `apply()`: validate the row's config, then register the `all-prompts`
//! provider with the `sessionTitle` service. The provider's prompt, message
//! framing, config validation, reasoning-effort selection, and output
//! interpretation live in [`crate::units::u081a`]; route preparation, bounds,
//! the pre-dispatch request record, cancellation, and stream assembly live in
//! `dsh-session-session-title-llm`.
//!
//! The auxiliary LLM call, the request recorder, and the resolved model
//! metadata are cross-lane surfaces. The composition supplies them through the
//! same [`TitleLlmHost`] the first-prompt provider uses, so one host adapter
//! serves every shipped title provider.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value};
use dsh_session_session_title::units::u037c::{
    SessionTitleAutomaticMode, SessionTitleModelIdentity, SessionTitleProvider,
    SessionTitleProviderRequest, SessionTitleProviderResult, SessionTitleService,
    SessionTitleSource, SessionTitleUserMessage,
};
use dsh_session_session_title_first_prompt_llm::plugin::TitleLlmHost;
use dsh_session_session_title_llm::units::u027c::{
    SessionTitleLlmConfig, SessionTitleLlmFinish, SessionTitleLlmPreparedRequest, TitleLlmBlock,
    TitleLlmExecutionContext, TitleLlmRoute, execute_session_title_llm,
    resolve_session_title_llm_config,
};

use crate::units::u081a::config::{ResolvedConfig, resolve_config};
use crate::units::u081a::output::{TitleOutputError, title_from_response};
use crate::units::u081a::prompt::{frame_messages, system_prompt};
use crate::units::u081a::provider::PROVIDER_NAME;
use crate::units::u081a::types::{
    ContentBlock, SessionTitleLlmFinish as UnitFinish, SessionTitleLlmResponse,
    SessionTitleModelIdentity as UnitModelIdentity, SessionTitleUserMessage as UnitUserMessage,
};

/// Cordis plugin identity (`export const name`), also the registered provider id.
pub const NAME: &str = PROVIDER_NAME;

/// Required services (`export const inject`), in declaration order.
pub const INJECT: [&str; 3] = ["sessionTitle", "llm", "sessions"];

/// Title cadence this provider serves (`automatic`).
pub const AUTOMATIC: SessionTitleAutomaticMode = SessionTitleAutomaticMode::AllPrompts;

/// Parsed row configuration: this provider's targets plus the shared
/// execution controls.
#[derive(Debug, Clone)]
pub struct Config {
    /// Title-length targets, validated with the row's own error texts.
    pub policy: ResolvedConfig,
    /// The shared execution controls, validated by the title-LLM module.
    pub execution: SessionTitleLlmConfig,
}

/// Parse one composed row's config exactly as the oracle's schema does: five
/// required positive integers, optional `provider`/`model` supplied together,
/// and the two required title-length targets.
///
/// # Errors
/// Fails on a non-object config, a missing required value, a non-number, a
/// non-positive target, a `timeoutMs` beyond `MAX_TIMER_DELAY_MS`, an unpaired
/// route override, or an unknown key.
pub fn parse_config(config: Value) -> Result<Config> {
    // An absent config is the oracle's schemastery default `{}`; a non-object
    // is the loader's `expected object` failure. Both reach the same validator
    // the direct-construction path uses.
    let config = match config {
        Value::Null => Value::Object(Map::new()),
        other => other,
    };
    if !config.is_object() {
        return Err(anyhow!("expected object but got {}", js_display(&config)));
    }
    let policy = resolve_config(&config).map_err(|error| anyhow!("{error}"))?;
    let execution = SessionTitleLlmConfig {
        max_input_bytes: usize::try_from(policy.max_input_bytes)
            .map_err(|_| anyhow!("$.maxInputBytes expected number to fit the address space"))?,
        max_output_tokens: u32::try_from(policy.max_output_tokens).map_err(|_| {
            anyhow!("$.maxOutputTokens expected number to be a 32-bit unsigned integer")
        })?,
        timeout_ms: policy.timeout_ms,
        provider: policy.provider.clone(),
        model: policy.model.clone(),
    };
    let execution =
        resolve_session_title_llm_config(&execution).map_err(|error| anyhow!("{error}"))?;
    Ok(Config { policy, execution })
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

fn to_unit_message(message: &SessionTitleUserMessage) -> UnitUserMessage {
    UnitUserMessage {
        seq: message.seq,
        text: message.text.clone(),
    }
}

fn to_unit_block(block: TitleLlmBlock) -> ContentBlock {
    match block {
        TitleLlmBlock::Text { text } => ContentBlock::Text { text },
        TitleLlmBlock::ToolCall { .. } => ContentBlock::ToolCall,
        TitleLlmBlock::Other => ContentBlock::Other,
    }
}

fn to_unit_finish(finish: SessionTitleLlmFinish) -> UnitFinish {
    match finish {
        SessionTitleLlmFinish::Stop => UnitFinish::Stop,
        SessionTitleLlmFinish::ToolCalls => UnitFinish::ToolCalls,
        SessionTitleLlmFinish::MaxTokens => UnitFinish::MaxTokens,
    }
}

fn to_unit_response(
    blocks: Vec<TitleLlmBlock>,
    finish: SessionTitleLlmFinish,
    model: &TitleLlmRoute,
) -> SessionTitleLlmResponse {
    SessionTitleLlmResponse {
        blocks: blocks.into_iter().map(to_unit_block).collect(),
        finish: to_unit_finish(finish),
        model: UnitModelIdentity {
            provider: model.provider.clone(),
            model: model.model.clone(),
        },
    }
}

fn to_route(route: &SessionTitleModelIdentity) -> TitleLlmRoute {
    TitleLlmRoute {
        provider: route.provider.clone(),
        model: route.model.clone(),
    }
}

/// The row's plugin: one provider registration per composed row.
pub struct AllPromptsTitlePlugin {
    config: Config,
    host: Arc<dyn TitleLlmHost>,
}

impl AllPromptsTitlePlugin {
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
impl Plugin for AllPromptsTitlePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = ctx
            .get::<SessionTitleService>("sessionTitle")
            .ok_or_else(|| anyhow!("{NAME}: missing required service sessionTitle"))?;
        let provider = Arc::new(AllPromptsProvider {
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

/// The `all-prompts` provider itself.
struct AllPromptsProvider {
    config: Config,
    host: Arc<dyn TitleLlmHost>,
}

#[async_trait]
impl SessionTitleProvider for AllPromptsProvider {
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
        let messages: Vec<UnitUserMessage> = request.messages.iter().map(to_unit_message).collect();
        let message_seqs: Vec<u64> = messages.iter().map(|message| message.seq).collect();
        // The oracle anchors only on `source.kind === 'provider'` titles.
        let anchor: Option<&str> = match &request.current_title {
            Some(current) if matches!(current.source, SessionTitleSource::Provider { .. }) => {
                Some(current.title.as_str())
            }
            _ => None,
        };
        let session = self.host.session(&request).ok_or_else(|| {
            "session-title-llm: no request recorder is available for the titled session".to_string()
        })?;
        let route = request
            .route
            .as_ref()
            .map(to_route)
            .unwrap_or(TitleLlmRoute {
                provider: String::new(),
                model: String::new(),
            });
        let model_info = self.host.model_info(&route);
        let prepared = SessionTitleLlmPreparedRequest {
            system: system_prompt(&self.config.policy, anchor.is_some()),
            input: frame_messages(&messages, anchor),
            message_seqs: message_seqs.clone(),
            select_reasoning_effort: Arc::new(
                |model: &dsh_session_session_title_llm::units::u027c::TitleLlmModelInfo| {
                    model.reasoning_efforts.first().cloned()
                },
            ),
        };
        let context = TitleLlmExecutionContext {
            session,
            route: request.route.as_ref().map(to_route),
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
        let interpreted = to_unit_response(response.blocks, response.finish, &response.model);
        let title = title_from_response(&interpreted).map_err(|error: TitleOutputError| error.0)?;
        Ok(SessionTitleProviderResult {
            title,
            message_seqs,
            model: Some(SessionTitleModelIdentity {
                provider: response.model.provider,
                model: response.model.model,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Mutex;

    use dsh_prelude::serde_json::json;
    use dsh_session_session_title::units::u037c::{
        SessionTitleConfig, SessionTitleError, SessionTitleEventData, SessionTitleSnapshot,
        TitleAbortSignal, TitleEvent, TitleLogger, TitleSession, TitleSessionStore,
    };
    use dsh_session_session_title_first_prompt_llm::plugin::UnavailableTitleLlmHost;
    use dsh_session_session_title_llm::units::u027c::{
        SessionTitleLlmError, TitleLlm, TitleLlmModelInfo, TitleLlmRequestRecord, TitleLlmSession,
    };

    fn plugin_config() -> Config {
        parse_config(json!({
            "targetWords": 5,
            "targetCjkCharacters": 10,
            "maxInputBytes": 1000,
            "maxOutputTokens": 32,
            "timeoutMs": 1000,
            "provider": "title-route",
            "model": "title-model",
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
            SessionTitleConfig {
                fallback_max_words: 5,
                fallback_max_bytes: 40,
                max_title_bytes: 80,
            },
            Arc::new(NoSessions),
            Arc::new(QuietLogger),
        )
        .unwrap()
    }

    /// Everything one generation records, shared by the host and its LLM.
    struct Seams {
        records: Mutex<Vec<TitleLlmRequestRecord>>,
        system: Mutex<String>,
        input: Mutex<String>,
        reasoning_effort: Mutex<Option<String>>,
        efforts: Vec<String>,
        response: Mutex<(Vec<TitleLlmBlock>, SessionTitleLlmFinish)>,
        recorder: bool,
        failure: Option<String>,
    }

    impl Seams {
        fn new(blocks: Vec<TitleLlmBlock>, finish: SessionTitleLlmFinish) -> Arc<Self> {
            Arc::new(Self {
                records: Mutex::new(Vec::new()),
                system: Mutex::new(String::new()),
                input: Mutex::new(String::new()),
                reasoning_effort: Mutex::new(None),
                efforts: vec!["low".to_string(), "high".to_string()],
                response: Mutex::new((blocks, finish)),
                recorder: true,
                failure: None,
            })
        }
    }

    #[derive(Clone)]
    struct RecordingHost(Arc<Seams>);

    impl RecordingHost {
        fn new(blocks: Vec<TitleLlmBlock>, finish: SessionTitleLlmFinish) -> Self {
            Self(Seams::new(blocks, finish))
        }

        fn without_recorder() -> Self {
            Self(Arc::new(Seams {
                records: Mutex::new(Vec::new()),
                system: Mutex::new(String::new()),
                input: Mutex::new(String::new()),
                reasoning_effort: Mutex::new(None),
                efforts: Vec::new(),
                response: Mutex::new((Vec::new(), SessionTitleLlmFinish::Stop)),
                recorder: false,
                failure: None,
            }))
        }

        fn failing(message: &str) -> Self {
            Self(Arc::new(Seams {
                records: Mutex::new(Vec::new()),
                system: Mutex::new(String::new()),
                input: Mutex::new(String::new()),
                reasoning_effort: Mutex::new(None),
                efforts: Vec::new(),
                response: Mutex::new((Vec::new(), SessionTitleLlmFinish::Stop)),
                recorder: true,
                failure: Some(message.to_string()),
            }))
        }

        fn seams(&self) -> &Arc<Seams> {
            &self.0
        }
    }

    impl TitleLlmHost for RecordingHost {
        fn llm(&self) -> Arc<dyn TitleLlm> {
            Arc::new(SeamsLlm(Arc::clone(&self.0)))
        }

        fn session(
            &self,
            request: &SessionTitleProviderRequest,
        ) -> Option<Arc<dyn TitleLlmSession>> {
            self.0.recorder.then(|| {
                Arc::new(RecordingSession {
                    seams: Arc::clone(&self.0),
                    id: request.session.id(),
                }) as Arc<dyn TitleLlmSession>
            })
        }

        fn model_info(&self, _route: &TitleLlmRoute) -> TitleLlmModelInfo {
            TitleLlmModelInfo {
                reasoning_efforts: self.0.efforts.clone(),
            }
        }
    }

    struct SeamsLlm(Arc<Seams>);

    #[async_trait]
    impl TitleLlm for SeamsLlm {
        async fn execute(
            &self,
            _route: &TitleLlmRoute,
            _max_tokens: u32,
            system: &str,
            input: &str,
            reasoning_effort: Option<String>,
            _timeout_ms: u64,
        ) -> std::result::Result<(Vec<TitleLlmBlock>, SessionTitleLlmFinish), SessionTitleLlmError>
        {
            if let Some(message) = &self.0.failure {
                return Err(SessionTitleLlmError::new(message.clone()));
            }
            *self.0.system.lock().unwrap() = system.to_string();
            *self.0.input.lock().unwrap() = input.to_string();
            *self.0.reasoning_effort.lock().unwrap() = reasoning_effort;
            Ok(self.0.response.lock().unwrap().clone())
        }
    }

    struct RecordingSession {
        seams: Arc<Seams>,
        id: String,
    }

    impl TitleLlmSession for RecordingSession {
        fn id(&self) -> String {
            self.id.clone()
        }

        fn append_title_llm_request(&self, record: TitleLlmRequestRecord) {
            self.seams.records.lock().unwrap().push(record);
        }
    }

    fn request(current_title: Option<SessionTitleSnapshot>) -> SessionTitleProviderRequest {
        SessionTitleProviderRequest {
            session: Arc::new(UnrecordedSession),
            messages: vec![
                SessionTitleUserMessage {
                    seq: 3,
                    text: "first prompt".to_string(),
                },
                SessionTitleUserMessage {
                    seq: 9,
                    text: "follow up".to_string(),
                },
            ],
            route: Some(SessionTitleModelIdentity {
                provider: "title-route".to_string(),
                model: "title-model".to_string(),
            }),
            current_title,
            signal: TitleAbortSignal::default(),
        }
    }

    fn provider_title(title: &str) -> SessionTitleSnapshot {
        SessionTitleSnapshot {
            title: title.to_string(),
            message_seqs: vec![3, 9],
            source: SessionTitleSource::Provider {
                provider: "previous-provider".to_string(),
                model: None,
            },
            event_seq: 11,
            updated_at: 1000.0,
        }
    }

    fn run<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn provider(config: &Config, host: &RecordingHost) -> AllPromptsProvider {
        AllPromptsProvider {
            config: config.clone(),
            host: Arc::new(host.clone()),
        }
    }

    #[test]
    fn config_requires_both_targets_and_the_shared_controls() {
        let config = plugin_config();
        assert_eq!(config.policy.target_words, 5);
        assert_eq!(config.policy.target_cjk_characters, 10);
        assert_eq!(config.execution.timeout_ms, 1000);
        assert_eq!(config.execution.provider.as_deref(), Some("title-route"));

        let error = parse_config(json!({})).err().expect("empty");
        assert_eq!(
            error.to_string(),
            "session-title-llm: maxInputBytes must be a positive integer"
        );
        let missing_target = json!({
            "targetCjkCharacters": 10,
            "maxInputBytes": 1000,
            "maxOutputTokens": 32,
            "timeoutMs": 1000,
        });
        assert_eq!(
            parse_config(missing_target).err().unwrap().to_string(),
            "session-title-all-prompts-llm: targetWords must be a positive integer"
        );
        let missing_cjk = json!({
            "targetWords": 5,
            "maxInputBytes": 1000,
            "maxOutputTokens": 32,
            "timeoutMs": 1000,
        });
        assert_eq!(
            parse_config(missing_cjk).err().unwrap().to_string(),
            "session-title-all-prompts-llm: targetCjkCharacters must be a positive integer"
        );
    }

    #[test]
    fn config_rejects_shapes_the_oracle_rejects() {
        let base = json!({
            "targetWords": 5,
            "targetCjkCharacters": 10,
            "maxInputBytes": 1000,
            "maxOutputTokens": 32,
            "timeoutMs": 1000,
        });
        let mut unknown = base.clone();
        unknown["extra"] = json!(true);
        assert_eq!(
            parse_config(unknown).err().unwrap().to_string(),
            "session-title-llm: unknown config key \"extra\""
        );
        let mut unpaired = base.clone();
        unpaired["provider"] = json!("title-route");
        assert_eq!(
            parse_config(unpaired).err().unwrap().to_string(),
            "session-title-llm: provider and model must be supplied together"
        );
        let mut zero = base.clone();
        zero["targetWords"] = json!(0);
        assert_eq!(
            parse_config(zero).err().unwrap().to_string(),
            "session-title-all-prompts-llm: targetWords must be a positive integer"
        );
        let mut fraction = base.clone();
        fraction["targetCjkCharacters"] = json!(1.5);
        assert_eq!(
            parse_config(fraction).err().unwrap().to_string(),
            "session-title-all-prompts-llm: targetCjkCharacters must be a positive integer"
        );
        let mut slow = base;
        slow["timeoutMs"] =
            json!(dsh_session_session_title_llm::units::u027c::MAX_TIMER_DELAY_MS + 1);
        assert!(
            parse_config(slow)
                .err()
                .unwrap()
                .to_string()
                .contains("must not exceed")
        );
        assert_eq!(
            parse_config(json!("nope")).err().unwrap().to_string(),
            "expected object but got nope"
        );
    }

    #[test]
    fn registration_takes_the_all_prompts_cadence_and_our_id() {
        assert_eq!(NAME, "session-title-all-prompts-llm");
        assert_eq!(AUTOMATIC, SessionTitleAutomaticMode::AllPrompts);
        assert_eq!(INJECT, ["sessionTitle", "llm", "sessions"]);
    }

    #[test]
    fn generate_frames_every_message_and_selects_the_floor_effort() {
        let host = RecordingHost::new(
            vec![TitleLlmBlock::Text {
                text: "All messages model title".to_string(),
            }],
            SessionTitleLlmFinish::Stop,
        );
        let result =
            run(provider(&plugin_config(), &host).generate(request(None))).expect("generate");
        assert_eq!(result.title, "All messages model title");
        assert_eq!(result.message_seqs, vec![3, 9]);
        assert_eq!(
            result.model,
            Some(SessionTitleModelIdentity {
                provider: "title-route".to_string(),
                model: "title-model".to_string(),
            })
        );
        let seams = host.seams();
        assert_eq!(
            seams.input.lock().unwrap().as_str(),
            "Generate the session title from this JSON array of human messages:\n\
             [{\"seq\":3,\"text\":\"first prompt\"},{\"seq\":9,\"text\":\"follow up\"}]"
        );
        assert!(!seams.system.lock().unwrap().contains("currentTitle"));
        assert_eq!(
            seams.reasoning_effort.lock().unwrap().as_deref(),
            Some("low")
        );
        let records = seams.records.lock().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].title_provider, NAME);
        assert_eq!(records[0].message_seqs, vec![3, 9]);
        assert_eq!(records[0].max_tokens, 32);
        assert_eq!(records[0].reasoning_effort.as_deref(), Some("low"));
    }

    #[test]
    fn provider_sourced_title_anchors_the_revision_input() {
        let host = RecordingHost::new(
            vec![TitleLlmBlock::Text {
                text: "Existing".to_string(),
            }],
            SessionTitleLlmFinish::Stop,
        );
        run(provider(&plugin_config(), &host).generate(request(Some(provider_title("Existing")))))
            .expect("generate");
        let seams = host.seams();
        assert_eq!(
            seams.input.lock().unwrap().as_str(),
            "Update the session title from this JSON object:\n\
             {\"currentTitle\":\"Existing\",\"messages\":[{\"seq\":3,\"text\":\"first prompt\"},\
             {\"seq\":9,\"text\":\"follow up\"}]}"
        );
        assert!(
            seams
                .system
                .lock()
                .unwrap()
                .contains("return it exactly unchanged.")
        );
    }

    #[test]
    fn fallback_and_user_titles_do_not_anchor() {
        for source in [SessionTitleSource::Fallback, SessionTitleSource::User] {
            let snapshot = SessionTitleSnapshot {
                title: "Pinned".to_string(),
                message_seqs: vec![3],
                source,
                event_seq: 11,
                updated_at: 1000.0,
            };
            let host = RecordingHost::new(
                vec![TitleLlmBlock::Text {
                    text: "Fresh".to_string(),
                }],
                SessionTitleLlmFinish::Stop,
            );
            run(provider(&plugin_config(), &host).generate(request(Some(snapshot))))
                .expect("generate");
            assert!(
                host.seams()
                    .input
                    .lock()
                    .unwrap()
                    .starts_with("Generate the session title from this JSON array")
            );
        }
    }

    #[test]
    fn generation_requires_a_recorder_and_reports_executor_failures() {
        let host = RecordingHost::without_recorder();
        let error = run(provider(&plugin_config(), &host).generate(request(None)))
            .err()
            .expect("no recorder");
        assert!(error.contains("no request recorder"), "{error}");

        let host = RecordingHost::failing("session-title-llm: no auxiliary LLM surface is mounted");
        let error = run(provider(&plugin_config(), &host).generate(request(None)))
            .err()
            .expect("llm failure");
        assert_eq!(
            error,
            "session-title-llm: no auxiliary LLM surface is mounted"
        );

        let plugin = AllPromptsTitlePlugin::new(plugin_config(), Arc::new(UnavailableTitleLlmHost));
        let error = run(AllPromptsProvider {
            config: plugin.config.clone(),
            host: Arc::clone(&plugin.host),
        }
        .generate(request(None)))
        .err()
        .expect("host has no recorder");
        assert!(error.contains("no request recorder"), "{error}");
    }

    #[test]
    fn finish_kinds_and_blocks_are_rejected_before_a_title_is_returned() {
        let cases = [
            (
                vec![TitleLlmBlock::Text {
                    text: "Title from text".to_string(),
                }],
                SessionTitleLlmFinish::ToolCalls,
                "session-title-llm: title output must contain text only",
            ),
            (
                vec![TitleLlmBlock::Text {
                    text: "Partial title".to_string(),
                }],
                SessionTitleLlmFinish::MaxTokens,
                "session-title-llm: title output reached maxOutputTokens",
            ),
            (
                vec![TitleLlmBlock::ToolCall {
                    name: "unexpected".to_string(),
                }],
                SessionTitleLlmFinish::Stop,
                "session-title-llm: title output must contain text only",
            ),
            (
                vec![TitleLlmBlock::Other],
                SessionTitleLlmFinish::Stop,
                "session-title-llm: title model produced no text",
            ),
        ];
        for (blocks, finish, message) in cases {
            let host = RecordingHost::new(blocks, finish);
            assert_eq!(
                run(provider(&plugin_config(), &host).generate(request(None)))
                    .err()
                    .unwrap(),
                message
            );
        }
    }

    #[test]
    fn mounting_registers_one_provider_and_unload_withdraws_it() {
        run(async {
            let service = service();
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&TitleServiceProvider(service.clone()))
                .await
                .unwrap();
            let plugin =
                AllPromptsTitlePlugin::new(plugin_config(), Arc::new(UnavailableTitleLlmHost));
            runtime.mount(&plugin).await.unwrap();
            let duplicate = service.register(Arc::new(UnregisteredProvider));
            assert_eq!(
                duplicate.err().unwrap().to_string(),
                "session-title provider \"session-title-all-prompts-llm\" is already registered"
            );
            runtime.shutdown().await;
            assert!(
                service.register(Arc::new(UnregisteredProvider)).is_ok(),
                "unload withdraws exactly this registration"
            );
        });
    }

    struct UnregisteredProvider;

    #[async_trait]
    impl SessionTitleProvider for UnregisteredProvider {
        fn id(&self) -> &str {
            NAME
        }

        fn automatic(&self) -> SessionTitleAutomaticMode {
            AUTOMATIC
        }

        async fn generate(
            &self,
            _request: SessionTitleProviderRequest,
        ) -> std::result::Result<SessionTitleProviderResult, String> {
            Err("unused".to_string())
        }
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

    struct UnrecordedSession;

    impl TitleSession for UnrecordedSession {
        fn id(&self) -> String {
            "s".into()
        }

        fn object_identity(&self) -> usize {
            1
        }

        fn events(&self) -> Vec<TitleEvent> {
            vec![]
        }

        fn append_title(
            &self,
            _data: SessionTitleEventData,
        ) -> std::result::Result<(), SessionTitleError> {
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
