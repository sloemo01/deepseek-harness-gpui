//! When a chat is compacted and what happens near the end of its context
//! window, through the composer, the LLM runtime and an adapter.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use dsh_api_session_controller::units::u002::compaction::CompactionSettings;
use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, OpenAiCompletionsModelAdapter, TurnCompositionServices, llm_runtime_model,
};
use dsh_compaction_compaction_basic::units::u032a::{BasicCompactionConfig, COMPACTION_INSTRUCTION};
use dsh_compaction_compaction_tool_result_pruner::units::u025a::ToolResultPruneConfig;
use dsh_core::events::{EventEnvelope, SESSION_FORMAT_VERSION};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::{AgentOptions, ModelSelection};
use dsh_core_agent::{Agent, LiveAgentRegistry, UserMessage};
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_llm_llm::units::u085b::types::{
    FinishReason, GenerateOptions, LlmCallConfig, LlmModelContext, LlmModelReasoningInfo, LlmReasoningEffortInfo,
    LlmResolvedModelInfo, StreamChunk,
};
use dsh_llm_llm::units::u085c::error::LlmError;
use dsh_llm_llm::units::u085c::runtime::{AdapterRegistrationHandle, LlmAdapter, LlmRuntime, LlmStream};
use dsh_prelude::async_trait;
use dsh_prelude::futures::stream;
use dsh_prelude::serde_json::{Value, from_value, json, to_string};
use tokio_util::sync::CancellationToken;

/// Ends an ordinary reply or a summary with the next scripted reason, else with `stop`.
struct Provider {
    window: f64,
    output: f64,
    replies: Mutex<VecDeque<Value>>,
    summaries: Mutex<VecDeque<Value>>,
    efforts: Mutex<Vec<&'static str>>,
    summary_calls: Mutex<Vec<LlmCallConfig>>,
    /// Output limit of each request, and whether it asked for a summary.
    sent: Mutex<Vec<(bool, f64)>>,
}

#[async_trait]
impl LlmAdapter for Provider {
    async fn resolve_model(
        &self,
        provider: &str,
        model: &str,
        _signal: Option<CancellationToken>,
    ) -> Result<LlmResolvedModelInfo, LlmError> {
        let info = json!({ "provider": provider, "id": model, "name": model, "defaultMaxTokens": self.output });
        let mut info: LlmResolvedModelInfo = from_value(info).unwrap();
        info.context = Some(LlmModelContext { context_window: self.window });
        let efforts = self.efforts.lock().unwrap();
        if !efforts.is_empty() {
            info.reasoning = Some(LlmModelReasoningInfo {
                efforts: efforts.iter().map(|&id| LlmReasoningEffortInfo {
                    id: id.into(),
                    name: id.into(),
                    description: None,
                }).collect(),
                default_effort: None,
            });
        }
        Ok(info)
    }

    fn stream(&self, options: GenerateOptions) -> LlmStream {
        let last = to_string(options.messages.last().unwrap().content()).unwrap();
        let summary = last.contains(&COMPACTION_INSTRUCTION[..40]);
        self.sent.lock().unwrap().push((summary, options.max_tokens.unwrap()));
        if summary {
            self.summary_calls.lock().unwrap().push(options.call_config());
        }
        let script = if summary { &self.summaries } else { &self.replies };
        let reason = script.lock().unwrap().pop_front();
        let text = match (summary, &reason) {
            (true, _) => "Earlier work",
            (false, Some(_)) => "half an ans",
            (false, None) => "whole answer",
        };
        let reason: FinishReason = from_value(reason.unwrap_or(json!({ "kind": "stop" }))).unwrap();
        Box::pin(stream::iter([
            Ok(StreamChunk::TextDelta { index: 0.0, text: text.into() }),
            Ok(StreamChunk::Finish { reason, replay_state: None }),
        ]))
    }
}

struct Chat {
    agent: Arc<Agent>,
    provider: Arc<Provider>,
    turns: Mutex<usize>,
    settings: Arc<CompactionSettings>,
    _composer: Arc<AgentTurnComposer>,
    _registration: AdapterRegistrationHandle,
}

impl Chat {
    fn new(id: &str, window: f64, output: f64) -> Self {
        Self::with_config(id, window, output, BasicCompactionConfig::default())
    }

    fn with_config(id: &str, window: f64, output: f64, config: BasicCompactionConfig) -> Self {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        };
        let options = AgentOptions {
            provider: Some("fixture".into()),
            model: Some("model".into()),
            reasoning_effort: None,
            max_tokens: None,
        };
        let session = LiveSession::new(header, Vec::new()).unwrap();
        let agent = LiveAgentRegistry::new().activate(session, options).unwrap();
        let provider = Arc::new(Provider {
            window,
            output,
            replies: Mutex::default(),
            summaries: Mutex::default(),
            efforts: Mutex::default(),
            summary_calls: Mutex::default(),
            sent: Mutex::default(),
        });
        let runtime = Arc::new(LlmRuntime::new());
        let registration = runtime.register_adapter(&["fixture".into(), "alternate".into()], provider.clone()).unwrap();
        let settings = Arc::new(CompactionSettings::new(config));
        settings.set_prune(ToolResultPruneConfig { threshold_chars: None, head_chars: None, tail_chars: None });
        let model = llm_runtime_model(runtime, OpenAiCompletionsModelAdapter::nvidia_nim());
        let services =
            TurnCompositionServices::new(model, Arc::new(ToolRegistry::new())).with_compaction(settings.clone());
        let composer = AgentTurnComposer::install(agent.clone(), services);
        Self { agent, provider, turns: Mutex::new(0), settings, _composer: composer, _registration: registration }
    }

    /// Send a message of about `tokens` tokens and wait for the turn's end.
    async fn say(&self, tokens: usize) {
        self.agent.followup(UserMessage::new_text(&"word".repeat(tokens), "test")).unwrap();
        let turns = {
            let mut turns = self.turns.lock().unwrap();
            *turns += 1;
            *turns
        };
        for _ in 0..3_000 {
            if self.count("turn/end") >= turns {
                self.agent.when_idle().await;
                return;
            }
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the turn did not end");
    }

    fn events(&self, kind: &str) -> Vec<EventEnvelope> {
        self.agent.events().into_iter().filter(|event| event.kind == kind).collect()
    }

    fn count(&self, kind: &str) -> usize {
        self.agent.events().iter().filter(|event| event.kind == kind).count()
    }

    fn last_sent(&self) -> (bool, f64) {
        *self.provider.sent.lock().unwrap().last().unwrap()
    }

    fn summary_limits(&self) -> Vec<f64> {
        self.provider.sent.lock().unwrap().iter().filter(|(summary, _)| *summary).map(|(_, limit)| *limit).collect()
    }
}

#[dsh_prelude::tokio::test]
async fn summary_reuses_only_the_latest_supported_effort_on_its_exact_route() {
    let supported = &["low", "high", "off"][..];
    for (name, target, last_effort, current_efforts, expected) in [
        ("inherited-route", None, Some("high"), supported, Some("high")),
        ("configured-same-route", Some(("fixture", "model")), Some("high"), supported, Some("high")),
        ("off-is-a-level", None, Some("off"), supported, Some("off")),
        ("different-model", Some(("fixture", "summary")), Some("high"), supported, None),
        ("different-provider", Some(("alternate", "model")), Some("high"), supported, None),
        ("removed-effort", None, Some("high"), &["low"], None),
        ("no-reasoning-metadata", None, Some("high"), &[], None),
        ("latest-effort-absent", None, None, supported, None),
    ] {
        let mut config = BasicCompactionConfig::default();
        if let Some((provider, model)) = target {
            config.policy.summarization_provider = Some(provider.into());
            config.policy.summarization_model = Some(model.into());
        }
        let chat = Chat::with_config(name, 131_072.0, 8_192.0, config);
        let select = |effort: Option<&str>| {
            chat.agent.select_model(&ModelSelection {
                provider: "fixture".into(),
                model: "model".into(),
                reasoning_effort: effort.map(str::to_owned),
            }).unwrap();
        };
        *chat.provider.efforts.lock().unwrap() = supported.to_vec();
        select(Some("low"));
        chat.say(400).await;
        select(last_effort);
        chat.say(400).await;
        assert_eq!(
            chat.agent.request_header().unwrap()["config"]["reasoningEffort"].as_str(),
            last_effort,
            "{name}"
        );
        *chat.provider.efforts.lock().unwrap() = current_efforts.to_vec();
        select(Some("low")); // Selected, but not used by a chat request yet.

        let compaction = chat.settings.engine_for_live_agent(&chat.agent).unwrap();
        assert!(
            compaction.compact_now(None, CancellationToken::new()).await.unwrap().is_some(),
            "{name}"
        );
        let calls = chat.provider.summary_calls.lock().unwrap();
        let [call] = calls.as_slice() else { panic!("{name}: {calls:?}") };
        assert_eq!(
            (call.provider.as_str(), call.model.as_str()),
            target.unwrap_or(("fixture", "model")),
            "{name}"
        );
        assert_eq!(call.reasoning_effort.as_deref(), expected, "{name}");
    }
}

#[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_on_the_default_deepseek_window_is_compacted_at_nine_tenths_of_it() {
    let chat = Chat::new("late-deepseek", 1_048_576.0, 256_000.0);
    chat.say(500_000).await;
    chat.say(230_000).await;
    chat.say(205_000).await;
    chat.say(20_000).await;
    // 730,000 and 935,000 tokens were not enough.
    assert_eq!(chat.count("compaction/start"), 0);
    // The request near the end of the window got a lower limit; its header kept the model's own.
    let (_, limit) = chat.last_sent();
    assert!(limit > 60_000.0 && limit < 75_000.0, "{limit}");
    let header = &chat.events("request/header")[0].data;
    assert_eq!(header["header"]["config"]["maxTokens"].as_f64().or(header["config"]["maxTokens"].as_f64()), Some(256_000.0));

    // An oversized tool result among the messages that stay.
    let step = json!({ "turn": 4, "step": 2 });
    chat.agent.append_event("step/start", step.clone()).unwrap();
    let model = json!({ "kind": "model", "provider": "fixture", "model": "model" });
    let call = json!({ "turn": 4, "step": 2, "stream": [], "message": { "id": "a", "role": "assistant", "source": model,
        "content": [{ "type": "tool-call", "id": "c", "name": "read", "arguments": "{}" }] } });
    chat.agent.append_surface_event("assistant/message", call, json!("append"), None).unwrap();
    let result = json!({ "turn": 4, "step": 2, "message": { "id": "r", "role": "tool", "toolCallId": "c", "source": { "kind": "tool", "callId": "c" },
        "content": [{ "type": "text", "text": "x".repeat(20_000) }] } });
    chat.agent.append_surface_event("tool/result", result, json!("append"), None).unwrap();
    chat.agent.append_event("step/end", step).unwrap();

    chat.say(1).await;
    assert_eq!(chat.count("compaction/summary"), 1);
    assert_eq!(chat.summary_limits(), [65_536.0]);
    assert_eq!(chat.count("compaction/prune"), 0, "nothing is trimmed at the threshold");
    assert_eq!(chat.last_sent(), (false, 256_000.0));

    // The provider's own refusal still trims it.
    let refused = json!({ "kind": "error", "failure": { "code": "CONTEXT_WINDOW_EXCEEDED", "message": "too long" } });
    chat.provider.replies.lock().unwrap().push_back(refused);
    chat.say(1).await;
    assert_eq!(chat.count("compaction/prune"), 1);
}

#[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_cut_for_lack_of_room_is_asked_for_again_after_a_compaction() {
    let chat = Chat::new("late-cut-reply", 32_768.0, 8_192.0);
    chat.say(14_000).await;
    chat.say(6_000).await;
    chat.provider.replies.lock().unwrap().push_back(json!({ "kind": "max-tokens" }));
    chat.say(8_000).await;

    let sent = chat.provider.sent.lock().unwrap().clone();
    let [.., (false, cut), (true, summary), (false, whole)] = sent[..] else { panic!("{sent:?}") };
    assert!(cut < 5_000.0 && summary >= 16_384.0 && whole == 8_192.0, "{sent:?}");
    assert_eq!(chat.count("assistant/attempt"), 1);
    let summary = &chat.events("compaction/summary")[0].data;
    assert!(!summary["omittedSeqs"].as_array().unwrap().is_empty(), "{summary}");
    assert_eq!(chat.events("turn/end").last().unwrap().data["reason"]["kind"], "completed");
    let answer = chat.events("assistant/message").last().unwrap().data.to_string();
    assert!(answer.contains("whole answer"), "{answer}");

    // Cut at the model's own limit: the reply stays and ends the turn.
    chat.provider.replies.lock().unwrap().push_back(json!({ "kind": "max-tokens" }));
    chat.say(1).await;
    assert_eq!(chat.count("assistant/attempt"), 1);
    assert_eq!(chat.events("turn/end").last().unwrap().data["reason"]["kind"], "max-tokens");
}

#[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failing_compaction_is_tried_three_times_and_then_left_alone() {
    let chat = Chat::new("late-pause", 131_072.0, 8_192.0);
    let down = json!({ "kind": "error", "failure": { "code": "SERVER", "message": "down" } });
    chat.provider.summaries.lock().unwrap().extend(vec![down; 8]);
    chat.say(60_000).await;
    chat.say(40_000).await;
    for _ in 0..5 {
        chat.say(1).await;
    }
    assert_eq!(chat.summary_limits().len(), 3);
    assert_eq!(chat.count("assistant/message"), 7, "the chat itself goes on");
}
