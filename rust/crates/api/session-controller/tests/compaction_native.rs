//! Native compaction through the production composer: the context-overflow
//! recovery path appends the same lifecycle events as the TypeScript engine,
//! and a clean model response is untouched.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dsh_api_session_controller::units::u002::compaction::{
    CompactionSettings, CompactionTrigger, ManualFailure,
};
use tokio_util::sync::CancellationToken;
use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, TurnCompositionServices,
};
use dsh_compaction_compaction_basic::units::u032a::{
    BasicCompactionConfig, COMPACTION_INSTRUCTION, ManualCompactionErrorCode,
};
use dsh_core::events::SESSION_FORMAT_VERSION;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_agent::{Agent, LiveAgentRegistry, UserMessage};
use dsh_core_agent_loop::{
    Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
    PreparedModel, StreamChunk,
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
    overflowed: std::sync::atomic::AtomicBool,
    summaries: Mutex<Vec<String>>,
}

struct SharedModel(Arc<OverflowModel>);

struct OverflowPrepared {
    route: ModelRoute,
    model: Arc<OverflowModel>,
}

#[async_trait]
impl ModelAdapter for SharedModel {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(OverflowPrepared {
            route: route.clone(),
            model: self.0.clone(),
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
            if request.session_id.as_str() == "compaction-cancel-stream" {
                // Intentionally ignore the signal. The native adapter itself
                // must stop polling this stream and let the transaction close.
                return Ok(Box::pin(stream::pending()));
            }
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
            let triggered = last.contains("TRIGGER")
                || request
                    .messages
                    .iter()
                    .any(|message| message.message.content.to_string().contains("TRIGGER"));
            let first_trigger = triggered && !self.model.overflowed.swap(true, Ordering::SeqCst);
            if triggered && (first_trigger || self.model.overflow_always) {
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
    agent
}

/// Wait until `turns` turns have ended.
async fn settle_turns(agent: &Agent, turns: usize) {
    for _ in 0..600 {
        if agent
            .events()
            .iter()
            .filter(|event| event.kind == "turn/end")
            .count()
            >= turns
        {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("turn did not settle");
}

/// Three ordinary turns so the log has a compactable history before the trigger turn.
async fn warm_up(agent: &Agent) {
    for turn in 0..3 {
        agent
            .followup(UserMessage::new_text(
                &format!("greeting {turn} {}", "padding ".repeat(400)),
                "test",
            ))
            .unwrap();
        settle_turns(agent, turn + 1).await;
    }
}

fn kinds(agent: &Agent) -> Vec<String> {
    agent
        .events()
        .iter()
        .map(|event| event.kind.clone())
        .collect()
}

fn install_with_compaction(
    agent: &Arc<Agent>,
    model: Arc<OverflowModel>,
    settings: Arc<CompactionSettings>,
) -> Arc<AgentTurnComposer> {
    let services =
        TurnCompositionServices::new(Arc::new(SharedModel(model)), Arc::new(ToolRegistry::new()))
            .with_compaction(settings);
    AgentTurnComposer::install(agent.clone(), services)
}

fn install(agent: &Arc<Agent>, model: Arc<OverflowModel>) -> Arc<AgentTurnComposer> {
    install_with_compaction(
        agent,
        model,
        Arc::new(CompactionSettings::new(BasicCompactionConfig::default())),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manual_compaction_engine_is_registered_when_the_composer_installs() {
    let agent = seeded_agent("compaction-manual-registration");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        overflowed: Default::default(),
        summaries: Mutex::new(Vec::new()),
    });
    let settings = Arc::new(CompactionSettings::new(BasicCompactionConfig::default()));
    let _composer = install_with_compaction(&agent, model.clone(), settings.clone());
    let engine = settings.engine_for_live_agent(&agent).expect("live owner");
    assert!(Arc::ptr_eq(&engine, &settings.engine_for_agent(agent.id().as_str()).unwrap()));
    let other = seeded_agent(agent.id().as_str());
    assert!(settings.engine_for_live_agent(&other).is_none());
    assert!(CompactionSettings::default().engine_for_live_agent(&agent).is_none());
    let reserved = engine.reserve_manual(None, CancellationToken::new()).unwrap();
    assert!(!agent.is_settled(), "reserved before first poll");
    // The synchronous worker must reject before handing out another job id.
    assert!(matches!(
        engine.reserve_manual(None, CancellationToken::new()),
        Err(ManualFailure::Expected(e)) if e.code == ManualCompactionErrorCode::Busy
    ));
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(matches!(
        engine.reserve_manual(None, cancelled),
        Err(ManualFailure::Expected(e)) if e.code == ManualCompactionErrorCode::Cancelled
    ));
    let second = engine.compact_now(None, CancellationToken::new()).await;
    assert!(matches!(second, Err(ManualFailure::Expected(e)) if e.code == ManualCompactionErrorCode::Busy));
    drop(reserved);
    assert!(agent.is_settled());
    let cancel = CancellationToken::new();
    let job = engine.compact_now(None, cancel.clone());
    cancel.cancel();
    assert!(matches!(job.await, Err(ManualFailure::Expected(e)) if e.code == ManualCompactionErrorCode::Cancelled));
    assert!(agent.is_settled());
    assert!(engine.compact_now(None, CancellationToken::new()).await.unwrap().is_none());
    assert!(engine.compact_if_needed(CompactionTrigger::Pressure, CancellationToken::new()).await.unwrap().is_none());
    assert!(engine.compact_region(0, 1, CancellationToken::new()).await.is_err());
    assert!(agent.events().is_empty());
    assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 0);
    assert!(model.summaries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn manual_result_matches_durable_markers_and_defers_waking_input() {
    let agent = seeded_agent("compaction-manual-settlement");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        overflowed: Default::default(),
        summaries: Mutex::new(Vec::new()),
    });
    let settings = Arc::new(CompactionSettings::default());
    let composer = install_with_compaction(&agent, model.clone(), settings.clone());
    let engine = settings.engine_for_live_agent(&agent).unwrap();
    agent.followup(UserMessage::new_text("initial", "test")).unwrap();
    // The driver was admitted but cannot have run on this current-thread executor.
    let denied = engine.compact_now(None, CancellationToken::new());
    assert!(matches!(denied.await, Err(ManualFailure::Expected(e)) if e.code == ManualCompactionErrorCode::Busy));
    settle_turns(&agent, 1).await;
    for turn in 2..=4 {
        agent.followup(UserMessage::new_text(&"history ".repeat(400), "test")).unwrap();
        settle_turns(&agent, turn).await;
    }
    agent.when_idle().await;
    let job = engine.compact_now(Some("cmd-1".to_string()), CancellationToken::new());
    agent.followup(UserMessage::new_text("after", "test")).unwrap();
    assert_eq!(agent.inbox_state().next_turn.len(), 1);
    let result = job.await.unwrap().expect("useful history");
    settle_turns(&agent, 5).await;
    let events = agent.events();
    let start = &events[result.start_seq as usize];
    let summary = &events[result.summary_seq as usize];
    let end = &events[result.end_seq as usize];
    assert_eq!(start.kind, "compaction/start");
    assert_eq!(summary.kind, "compaction/summary");
    assert_eq!(end.kind, "compaction/end");
    assert_eq!(start.data["sourceCommandId"], "cmd-1");
    assert_eq!(start.data["turn"], Value::Null);
    assert_eq!(summary.data["shadowedSeqs"], json!(result.shadowed_seqs));
    assert_eq!(summary.data["compactionId"], json!(result.compaction_id));
    assert_eq!(events[result.summary_seq as usize + 1].kind, "user/message");
    assert!(events[result.end_seq as usize + 1..].iter().any(|event| event.kind == "turn/start"));
    assert_eq!(model.summaries.lock().unwrap().len(), 1);
    assert_eq!(composer.last_error(), None);
}

#[tokio::test]
async fn manual_cancel_during_model_stream_closes_the_durable_attempt() {
    let agent = seeded_agent("compaction-cancel-stream");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        overflowed: Default::default(),
        summaries: Mutex::new(Vec::new()),
    });
    let settings = Arc::new(CompactionSettings::default());
    let _composer = install_with_compaction(&agent, model.clone(), settings.clone());
    warm_up(&agent).await;
    agent.when_idle().await;
    let engine = settings.engine_for_live_agent(&agent).unwrap();
    let cancel = CancellationToken::new();
    let task = tokio::spawn(engine.compact_now(None, cancel.clone()));
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while model.summaries.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        cancel.cancel();
        let result = task.await.unwrap();
        assert!(matches!(result, Err(ManualFailure::Expected(e)) if e.code == ManualCompactionErrorCode::Cancelled));
    }).await.expect("cancelled transaction settled");
    assert!(agent.is_settled());
    let markers = kinds(&agent).into_iter()
        .filter(|kind| kind.starts_with("compaction/"))
        .collect::<Vec<_>>();
    assert_eq!(markers, ["compaction/start", "compaction/end"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn context_overflow_compacts_then_retries() {
    let agent = seeded_agent("compaction-overflow");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        overflowed: Default::default(),
        summaries: Mutex::new(Vec::new()),
    });
    let composer = install(&agent, model.clone());
    warm_up(&agent).await;
    let base_calls = model.conversation_calls.load(Ordering::SeqCst);
    agent
        .followup(UserMessage::new_text("TRIGGER", "test"))
        .unwrap();
    settle_turns(&agent, 4).await;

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
    assert_eq!(
        model.conversation_calls.load(Ordering::SeqCst),
        base_calls + 2
    );
    assert_eq!(composer.last_error(), None, "events: {all:?}");
    let text: Value = agent
        .events()
        .iter()
        .rev()
        .find(|event| event.kind == "assistant/message")
        .unwrap()
        .data
        .clone().into();
    assert!(text.to_string().contains("recovered"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_overflow_stops_after_the_retry_cap() {
    let agent = seeded_agent("compaction-overflow-cap");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: true,
        overflowed: Default::default(),
        summaries: Mutex::new(Vec::new()),
    });
    let _composer = install(&agent, model.clone());
    warm_up(&agent).await;
    let base_calls = model.conversation_calls.load(Ordering::SeqCst);
    agent
        .followup(UserMessage::new_text("TRIGGER", "test"))
        .unwrap();
    settle_turns(&agent, 4).await;
    let all = kinds(&agent);
    // One compaction transaction; maxOverflowRetries defaults to 1, so the
    // second overflow surfaces as the turn error.
    assert_eq!(
        all.iter().filter(|kind| *kind == "compaction/end").count(),
        1,
        "events: {all:?}"
    );
    assert_eq!(
        model.conversation_calls.load(Ordering::SeqCst),
        base_calls + 2
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_compaction_settings_overflow_is_not_recovered() {
    let agent = seeded_agent("compaction-absent");
    let model = Arc::new(OverflowModel {
        conversation_calls: AtomicUsize::new(0),
        overflow_always: false,
        overflowed: Default::default(),
        summaries: Mutex::new(Vec::new()),
    });
    let services = TurnCompositionServices::new(
        Arc::new(SharedModel(model.clone())),
        Arc::new(ToolRegistry::new()),
    );
    let _composer = AgentTurnComposer::install(agent.clone(), services);
    warm_up(&agent).await;
    agent
        .followup(UserMessage::new_text("TRIGGER", "test"))
        .unwrap();
    settle_turns(&agent, 4).await;
    assert!(
        !kinds(&agent)
            .iter()
            .any(|kind| kind.starts_with("compaction/"))
    );
    assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 4);
}
