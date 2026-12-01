//! Native compaction through the production composer: the context-overflow
//! recovery path appends the same lifecycle events as the TypeScript engine,
//! and a clean model response is untouched.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dsh_api_session_controller::units::u002::compaction::CompactionSettings;
use dsh_api_session_controller::units::u002::composer::{AgentTurnComposer, TurnCompositionServices};
use dsh_compaction_compaction_basic::units::u032a::{BasicCompactionConfig, COMPACTION_INSTRUCTION};
use dsh_core::events::SESSION_FORMAT_VERSION;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_agent::{Agent, LiveAgentRegistry, UserMessage};
use dsh_core_agent_loop::{
    Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream, PreparedModel,
    StreamChunk,
};
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_prelude::async_trait;
use dsh_prelude::futures::stream;
use dsh_prelude::serde_json::{Value, json};

/// Fails the first conversation request with a provider context overflow,
/// answers compaction requests with a summary, and answers later requests.
struct OverflowModel {
    conversation_calls: AtomicUsize,
    overflow_always: bool,
    summaries: Mutex<Vec<String>>,
}

struct OverflowPrepared {
    route: ModelRoute,
    model: Arc<OverflowModel>,
}

#[async_trait]
impl ModelAdapter for Arc<OverflowModel> {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(OverflowPrepared {
            route: route.clone(),
            model: self.clone(),
        }))
    }
}

impl PreparedModel for OverflowPrepared {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn context_window(&self) -> Option<u64> {
        Some(1_000_000)
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        _signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        let last = request
            .messages
            .last()
            .map(|message| message.message.content.to_string())
            .unwrap_or_default();
        let chunks = if last.contains(&COMPACTION_INSTRUCTION[..40]) {
            self.model.summaries.lock().unwrap().push(last);
            vec![
                Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: "Earlier work: three greetings exchanged.".into(),
                }),
                Ok(StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    replay_state: None,
                }),
            ]
        } else {
            let call = self.model.conversation_calls.fetch_add(1, Ordering::SeqCst);
            if call == 0 || self.model.overflow_always {
                vec![Err(Failure::new(
                    "CONTEXT_WINDOW_EXCEEDED",
                    "prompt is too long for the context window",
                ))]
            } else {
                vec![
                    Ok(StreamChunk::TextDelta {
                        index: 0,
                        text: "recovered".into(),
                    }),
                    Ok(StreamChunk::Finish {
                        reason: FinishReason::Stop,
                        replay_state: None,
                    }),
                ]
            }
        };
        Ok(Box::pin(stream::iter(chunks)))
    }
}

fn seeded_agent(id: &str) -> Arc<Agent> {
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
    let agent = LiveAgentRegistry::new()
        .activate(
            LiveSession::new(header, Vec::new()).unwrap(),
            AgentOptions {
                provider: Some("fixture".into()),
                model: Some("fixture-model".into()),
                reasoning_effort: None,
                max_tokens: None,
            },
        )
        .unwrap();
    for turn in 0..3 {
        for (kind, role, text) in [
            ("user/message", "user", format!("greeting {turn}")),
            ("assistant/message", "assistant", format!("hello {turn}")),
        ] {
            let message = json!({
                "role": role,
                "content": [{ "type": "text", "text": text }],
                "id": format!("{role}-{turn}"),
                "source": { "kind": "rpc" },
            });
            let data = if kind == "user/message" {
                message
            } else {
                json!({ "message": message })
            };
            agent
                .append_surface_event(kind, data, json!("append"), None)
                .unwrap();
        }
    }
    agent
}

async fn settle(agent: &Agent) {
    for _ in 0..400 {
        if agent
            .events()
            .iter()
            .any(|event| event.kind == "turn/end")
        {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("turn did not settle");
}

fn kinds(agent: &Agent) -> Vec<String> {
    agent.events().iter().map(|event| event.kind.clone()).collect()
}

fn install(agent: &Arc<Agent>, model: Arc<OverflowModel>) -> Arc<AgentTurnComposer> {
    let services = TurnCompositionServices::new(Arc::new(model), Arc::new(ToolRegistry::new()))
        .with_compaction(Arc::new(CompactionSettings::new(BasicCompactionConfig::default())));
    AgentTurnComposer::install(agent.clone(), services)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn context_overflow_compacts_then_retries() {
    let agent = seeded_agent("compaction-overflow");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        summaries: Mutex::new(Vec::new()),
    });
    let composer = install(&agent, model.clone());
    agent
        .followup(UserMessage::new_text("one more greeting", "test"))
        .unwrap();
    settle(&agent).await;

    let all = kinds(&agent);
    let position = |kind: &str| all.iter().position(|candidate| candidate == kind);
    let start = position("compaction/start").expect("compaction/start");
    let summary = position("compaction/summary").expect("compaction/summary");
    let end = position("compaction/end").expect("compaction/end");
    assert!(start < summary && summary < end, "events: {all:?}");
    assert!(
        agent.events().iter().any(|event| {
            event.kind == "user/message"
                && event.data["source"]["kind"] == "compact-checkpoint"
                && event.surface_op.as_ref().and_then(|op| op.get("op")) == Some(&json!("replace"))
        }),
        "events: {all:?}"
    );
    let end_event = agent
        .events()
        .into_iter()
        .find(|event| event.kind == "compaction/end")
        .unwrap();
    assert!(end_event.data.get("error").is_none(), "{}", end_event.data);
    assert_eq!(model.summaries.lock().unwrap().len(), 1);
    assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 2);
    assert_eq!(composer.last_error(), None, "events: {all:?}");
    let text: Value = agent
        .events()
        .iter()
        .rev()
        .find(|event| event.kind == "assistant/message")
        .unwrap()
        .data
        .clone();
    assert!(text.to_string().contains("recovered"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_overflow_stops_after_the_retry_cap() {
    let agent = seeded_agent("compaction-overflow-cap");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: true,
        summaries: Mutex::new(Vec::new()),
    });
    let _composer = install(&agent, model.clone());
    agent
        .followup(UserMessage::new_text("one more greeting", "test"))
        .unwrap();
    settle(&agent).await;
    let all = kinds(&agent);
    // One compaction transaction; maxOverflowRetries defaults to 1, so the
    // second overflow surfaces as the turn error.
    assert_eq!(
        all.iter().filter(|kind| *kind == "compaction/end").count(),
        1,
        "events: {all:?}"
    );
    assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_compaction_settings_overflow_is_not_recovered() {
    let agent = seeded_agent("compaction-absent");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        summaries: Mutex::new(Vec::new()),
    });
    let services = TurnCompositionServices::new(Arc::new(model.clone()), Arc::new(ToolRegistry::new()));
    let _composer = AgentTurnComposer::install(agent.clone(), services);
    agent
        .followup(UserMessage::new_text("one more greeting", "test"))
        .unwrap();
    settle(&agent).await;
    assert!(!kinds(&agent).iter().any(|kind| kind.starts_with("compaction/")));
    assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 1);
}
