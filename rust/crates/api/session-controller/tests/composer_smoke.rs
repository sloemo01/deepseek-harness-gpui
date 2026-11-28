//! Real end-to-end smoke for the production composer lane.
//!
//! Run explicitly with:
//! `NVIDIA_NIM_API_KEY=... cargo test -p dsh-api-session-controller --test composer_smoke -- --ignored --nocapture`

use std::sync::Arc;
use std::time::{Duration, Instant};

use dsh_api_session_controller::units::u002::agent::{AgentCompositionRequest, AgentHostFacade};
use dsh_api_session_controller::units::u002::commands::CommandAgentResolver;
use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
use dsh_api_session_controller::units::u002::live::{
    LiveAgentHost, MaterializedSessionMap, StaticDefaultModel,
};
use dsh_api_session_controller::units::u002::wire::ModelSelection;
use dsh_core::ids::SessionId;
use dsh_core_agent::UserMessage;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_prelude::serde_json::Value;

fn model() -> ModelSelection {
    ModelSelection {
        provider: "nvidia-nim".into(),
        model: "nvidia/nemotron-3.5-bolt-e4b".into(),
        reasoning_effort: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires a real NVIDIA_NIM_API_KEY and network access"]
async fn nvidia_nim_openai_completions_turn_smoke() {
    assert!(
        std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
        "NVIDIA_NIM_API_KEY is required for this real-provider smoke"
    );
    let host = LiveAgentHost::new(
        dsh_core_agent::LiveAgentRegistry::new(),
        Arc::new(MaterializedSessionMap::new()),
        Arc::new(StaticDefaultModel(model())),
        None,
    )
    .with_turn_composition(TurnCompositionServices::nvidia_nim_smoke(Arc::new(
        ToolRegistry::new(),
    )));
    AgentHostFacade::create_agent(
        &host,
        AgentCompositionRequest {
            session_id: "composer-nim-smoke".into(),
            cwd: Some("/tmp".into()),
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: None,
            model: model(),
            is_seeded: false,
        },
    )
    .await
    .expect("create composed live agent");
    let command_agent = CommandAgentResolver::live_agent(&host, "composer-nim-smoke")
        .expect("created agent is exposed through the production command facade");
    command_agent
        .followup(
            UserMessage::new_text(
                "Reply with exactly one short sentence describing what you are.",
                "rpc",
            )
            .into_value(),
        )
        .expect("admit prompt through CommandAgentFacade");

    let agent = host
        .live_registry()
        .get(&SessionId::from("composer-nim-smoke"))
        .expect("live agent object");
    let facade = host.facade_for(agent.clone());
    let composer = facade.turn_composer().expect("turn composer installed");
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut settled = false;
    while Instant::now() < deadline {
        if agent.events().iter().any(|event| event.kind == "turn/end") {
            settled = true;
            break;
        }
        if let Some(error) = composer.last_error() {
            panic!("turn composition failed before settlement: {error}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(settled, "turn did not settle within 90 seconds");

    let assistant = agent
        .events()
        .into_iter()
        .find(|event| event.kind == "assistant/message")
        .expect("durable assistant message");
    let text = assistant
        .data
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<String>();
    println!(
        "events: {:?}",
        agent
            .events()
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>()
    );
    println!("streamed content: {text}");
    println!(
        "usage: {}",
        assistant.data.get("usage").cloned().unwrap_or(Value::Null)
    );
    assert!(!text.trim().is_empty(), "model produced visible text");
    assert!(
        assistant.data.get("usage").is_some(),
        "provider usage accounting was not committed"
    );
    assert_eq!(composer.last_error(), None);
}

mod fixture_tool_turn {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use dsh_api_session_controller::units::u002::composer::{
        AgentTurnComposer, TurnCompositionServices,
    };
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::{SessionId, ToolCallId};
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_agent::{LiveAgentRegistry, UserMessage};
    use dsh_core_agent_loop::{
        Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
        PreparedModel, StreamChunk, TokenUsage,
    };
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_core_tools::units::u022a::ToolRegistry;
    use dsh_core_tools::units::u022b::{ContentBlock, ToolDefinition, ToolOutputDefinition};
    use dsh_prelude::async_trait;
    use dsh_prelude::futures::{FutureExt, stream};
    use dsh_prelude::serde_json::{Map, Value, json};

    struct FixtureModel {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl ModelAdapter for FixtureModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(FixturePrepared {
                route: route.clone(),
                calls: self.calls.clone(),
            }))
        }
    }

    struct FixturePrepared {
        route: ModelRoute,
        calls: Arc<AtomicUsize>,
    }

    impl PreparedModel for FixturePrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }

        fn stream(
            self: Box<Self>,
            _request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            let usage = StreamChunk::Usage {
                usage: TokenUsage {
                    input_tokens: 1,
                    output_tokens: 1,
                    total_tokens: Some(2),
                    cache_read_tokens: None,
                    cache_write_tokens: None,
                    reasoning_tokens: None,
                },
            };
            let chunks = if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                vec![
                    Ok(StreamChunk::ToolCallDelta {
                        index: 0,
                        id: ToolCallId::from("fixture-call"),
                        name: Some("fixture_echo".into()),
                        arguments_delta: "{}".into(),
                    }),
                    Ok(StreamChunk::BlockEnd {
                        index: 0,
                        block: dsh_core_agent_loop::ContentBlock::ToolCall(
                            dsh_core_agent_loop::ToolRequest {
                                id: ToolCallId::from("fixture-call"),
                                name: "fixture_echo".into(),
                                arguments: "{}".into(),
                            },
                        ),
                    }),
                    Ok(usage),
                    Ok(StreamChunk::Finish {
                        reason: FinishReason::ToolCalls,
                        replay_state: None,
                    }),
                ]
            } else {
                vec![
                    Ok(StreamChunk::TextDelta {
                        index: 0,
                        text: "tool settled".into(),
                    }),
                    Ok(usage),
                    Ok(StreamChunk::Finish {
                        reason: FinishReason::Stop,
                        replay_state: None,
                    }),
                ]
            };
            Ok(Box::pin(stream::iter(chunks)))
        }
    }

    fn fixture_tool() -> ToolDefinition {
        let mut parameters = Map::new();
        parameters.insert("type".into(), json!("object"));
        parameters.insert("properties".into(), json!({}));
        ToolDefinition {
            name: "fixture_echo".into(),
            description: "fixture echo".into(),
            parameters,
            defer_loading: None,
            timeout_ms: None,
            output: ToolOutputDefinition {
                schema: json!({ "type": "object" }),
                render: Arc::new(|_arguments, value| {
                    Ok(vec![ContentBlock::Text {
                        text: value
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .into(),
                    }])
                }),
                presentation_meta: None,
            },
            execute: Arc::new(|_arguments, _context| {
                async move { Ok(json!({ "text": "fixture output" })) }.boxed()
            }),
            project_content: None,
            finalize_content: None,
            is_concurrency_safe: None,
            present_call: None,
            present_result: None,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn canonical_tool_result_commits_and_enters_the_next_step() {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("composer-fixture-tool"),
            created_at: 1,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        };
        let session = LiveSession::new(header, Vec::new()).unwrap();
        let registry = LiveAgentRegistry::new();
        let agent = registry
            .activate(
                session,
                AgentOptions {
                    provider: Some("fixture".into()),
                    model: Some("fixture-model".into()),
                    reasoning_effort: None,
                    max_tokens: None,
                },
            )
            .unwrap();
        let tools = Arc::new(ToolRegistry::new());
        let _registration = tools.register(Arc::new(fixture_tool())).unwrap();
        let services = TurnCompositionServices::new(
            Arc::new(FixtureModel {
                calls: Arc::new(AtomicUsize::new(0)),
            }),
            tools,
        );
        let composer = AgentTurnComposer::install(agent.clone(), services);
        agent
            .followup(UserMessage::new_text("use the fixture", "test"))
            .unwrap();
        for _ in 0..100 {
            if agent.events().iter().any(|event| event.kind == "turn/end") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let kinds = agent
            .events()
            .into_iter()
            .map(|event| event.kind)
            .collect::<Vec<_>>();
        assert!(
            kinds.iter().any(|kind| kind == "tool/call"),
            "events: {kinds:?}"
        );
        assert!(
            kinds.iter().any(|kind| kind == "tool/result"),
            "events: {kinds:?}"
        );
        assert!(
            kinds.iter().any(|kind| kind == "assistant/message"),
            "events: {kinds:?}"
        );
        assert_eq!(composer.last_error(), None);
    }
}

mod cancellation_queue_regressions {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use dsh_api_session_controller::units::u002::composer::{
        AgentTurnComposer, TurnCompositionServices,
    };
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_agent::{CancelCause, InboxTarget, LiveAgentRegistry, UserMessage};
    use dsh_core_agent_loop::{
        AssistantFrame, Cancellation, Failure, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
        PreparedModel, StreamChunk,
    };
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_core_tools::units::u022a::ToolRegistry;
    use dsh_prelude::async_trait;
    use dsh_prelude::futures::{StreamExt, stream};
    use dsh_prelude::serde_json::json;
    use dsh_prelude::tokio::sync::Notify;

    struct PendingThenTextModel {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl ModelAdapter for PendingThenTextModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(PendingThenTextPrepared {
                route: route.clone(),
                calls: self.calls.clone(),
            }))
        }
    }

    struct PendingThenTextPrepared {
        route: ModelRoute,
        calls: Arc<AtomicUsize>,
    }

    impl PreparedModel for PendingThenTextPrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }

        fn stream(
            self: Box<Self>,
            _request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                let first = stream::iter(vec![Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: "active partial".into(),
                })]);
                return Ok(Box::pin(first.chain(stream::pending())));
            }
            Ok(Box::pin(stream::iter(vec![
                Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: "replayed".into(),
                }),
                Ok(StreamChunk::Finish {
                    reason: dsh_core_agent_loop::FinishReason::Stop,
                    replay_state: None,
                }),
            ])))
        }
    }

    fn bare_agent(session_id: &str) -> Arc<dsh_core_agent::Agent> {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(session_id),
            created_at: 1,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        };
        let session = LiveSession::new(header, Vec::new()).unwrap();
        LiveAgentRegistry::new()
            .activate(
                session,
                AgentOptions {
                    provider: Some("fixture".into()),
                    model: Some("fixture-model".into()),
                    reasoning_effort: None,
                    max_tokens: None,
                },
            )
            .unwrap()
    }

    fn install_model(
        agent: Arc<dsh_core_agent::Agent>,
        model: Arc<dyn ModelAdapter>,
    ) -> Arc<AgentTurnComposer> {
        AgentTurnComposer::install(
            agent,
            TurnCompositionServices::new(model, Arc::new(ToolRegistry::new())),
        )
    }

    fn fixture_agent(
        session_id: &str,
    ) -> (
        Arc<dsh_core_agent::Agent>,
        Arc<AgentTurnComposer>,
        Arc<AtomicUsize>,
    ) {
        let agent = bare_agent(session_id);
        let calls = Arc::new(AtomicUsize::new(0));
        let composer = install_model(
            agent.clone(),
            Arc::new(PendingThenTextModel {
                calls: calls.clone(),
            }),
        );
        (agent, composer, calls)
    }

    struct SteeringModel {
        calls: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<String>>>,
    }

    #[async_trait]
    impl ModelAdapter for SteeringModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(SteeringPrepared {
                route: route.clone(),
                calls: self.calls.clone(),
                requests: self.requests.clone(),
            }))
        }
    }

    struct SteeringPrepared {
        route: ModelRoute,
        calls: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl PreparedModel for SteeringPrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }

        fn stream(
            self: Box<Self>,
            request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            self.requests.lock().unwrap().push(
                request
                    .messages
                    .iter()
                    .map(|message| message.message.content.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            let text = if call == 0 {
                "first reply"
            } else {
                "steered reply"
            };
            Ok(Box::pin(stream::iter(vec![
                Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: text.into(),
                }),
                Ok(StreamChunk::Finish {
                    reason: dsh_core_agent_loop::FinishReason::Stop,
                    replay_state: None,
                }),
            ])))
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn cancel_keep_inbox_parks_preexisting_queued_work_until_a_new_wake() {
        let (agent, composer, calls) = fixture_agent("composer-cancel-parks-queue");
        let chunk_seen = Arc::new(Notify::new());
        let chunk_observer = chunk_seen.clone();
        composer.frames().observe(move |frame| {
            if matches!(frame, AssistantFrame::Chunk { .. }) {
                chunk_observer.notify_one();
            }
        });

        agent
            .followup(UserMessage::new_text("active", "test"))
            .unwrap();
        chunk_seen.notified().await;
        agent
            .followup(UserMessage::new_text("preserved", "test"))
            .unwrap();
        agent.cancel(CancelCause::User, true).unwrap();
        dsh_prelude::tokio::time::timeout(Duration::from_secs(2), agent.when_idle())
            .await
            .unwrap();

        let pending = agent.inbox_state();
        assert_eq!(pending.next_turn.len(), 1);
        assert_eq!(
            pending.next_turn[0].as_value()["content"][0]["text"],
            json!("preserved")
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn direct_wake_whose_message_is_removed_still_commits_an_empty_turn() {
        let (agent, _composer, calls) = fixture_agent("composer-empty-direct-wake");
        let message = UserMessage::new_text("removed before admission", "test");
        let id = message.id().to_owned();
        agent.followup(message).unwrap();
        let state = agent.inbox_state();
        let position = state
            .next_turn
            .iter()
            .position(|message| message.id() == id)
            .unwrap();
        agent
            .splice_inbox(InboxTarget::NextTurn, position, 1, Vec::new())
            .unwrap();
        for _ in 0..100 {
            if agent.events().iter().any(|event| event.kind == "turn/end") {
                break;
            }
            dsh_prelude::tokio::task::yield_now().await;
        }

        let kinds = agent
            .events()
            .into_iter()
            .map(|event| event.kind)
            .collect::<Vec<_>>();
        assert!(kinds.iter().any(|kind| kind == "turn/start"), "{kinds:?}");
        assert!(kinds.iter().any(|kind| kind == "turn/end"), "{kinds:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn steering_during_a_completing_step_enters_the_same_turn_before_its_next_request() {
        let agent = bare_agent("composer-steering-same-turn");
        let calls = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let composer = install_model(
            agent.clone(),
            Arc::new(SteeringModel {
                calls: calls.clone(),
                requests: requests.clone(),
            }),
        );
        let steering_agent = agent.clone();
        let steering_sent = Arc::new(AtomicUsize::new(0));
        let steering_observer = steering_sent.clone();
        composer.frames().observe(move |frame| {
            if matches!(frame, AssistantFrame::Chunk { .. })
                && steering_observer
                    .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                steering_agent
                    .steer(UserMessage::new_text("change of plans", "test"))
                    .unwrap();
            }
        });

        agent
            .followup(UserMessage::new_text("start", "test"))
            .unwrap();
        for _ in 0..200 {
            if calls.load(Ordering::SeqCst) == 2
                && agent.events().iter().any(|event| event.kind == "turn/end")
            {
                break;
            }
            dsh_prelude::tokio::task::yield_now().await;
        }

        let events = agent.events();
        assert_eq!(
            events
                .iter()
                .filter(|event| event.kind == "turn/start")
                .count(),
            1,
            "events: {:?}",
            events
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| event.kind == "step/start")
                .count(),
            2
        );
        let second_step = events
            .iter()
            .filter(|event| event.kind == "step/start")
            .nth(1)
            .unwrap();
        let steering = events
            .iter()
            .find(|event| {
                event.kind == "user/message" && event.data.to_string().contains("change of plans")
            })
            .unwrap();
        assert!(steering.seq.get() > second_step.seq.get());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(!requests[0].contains("change of plans"));
        assert!(requests[1].contains("change of plans"));
        assert!(agent.inbox_state().next_step.is_empty());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn user_cancel_during_a_fast_stream_aborts_before_later_chunks_settle() {
        let agent = bare_agent("composer-fast-cancel");
        let calls = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let composer = install_model(agent.clone(), Arc::new(SteeringModel { calls, requests }));
        let cancelling_agent = agent.clone();
        let cancelled = Arc::new(AtomicUsize::new(0));
        let cancel_observer = cancelled.clone();
        composer.frames().observe(move |frame| {
            if matches!(frame, AssistantFrame::Chunk { .. })
                && cancel_observer
                    .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                cancelling_agent.cancel(CancelCause::User, true).unwrap();
            }
        });

        agent
            .followup(UserMessage::new_text("cancel me", "test"))
            .unwrap();
        for _ in 0..200 {
            if events_turn_end_count(&agent) == 1 {
                break;
            }
            dsh_prelude::tokio::task::yield_now().await;
        }

        let reason = agent
            .events()
            .iter()
            .find(|event| event.kind == "turn/end")
            .map(|event| event.data["reason"].clone())
            .unwrap();
        assert_eq!(reason["kind"], json!("aborted"), "turn end: {reason}");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn waking_prompt_after_cancel_replays_at_abort_convergence() {
        let (agent, composer, calls) = fixture_agent("composer-cancel-replays-wake");
        let chunk_seen = Arc::new(Notify::new());
        let chunk_observer = chunk_seen.clone();
        composer.frames().observe(move |frame| {
            if matches!(frame, AssistantFrame::Chunk { .. }) {
                chunk_observer.notify_one();
            }
        });

        agent
            .followup(UserMessage::new_text("active", "test"))
            .unwrap();
        chunk_seen.notified().await;
        agent.cancel(CancelCause::User, true).unwrap();
        agent
            .followup(UserMessage::new_text("replacement", "test"))
            .unwrap();
        for _ in 0..200 {
            if calls.load(Ordering::SeqCst) == 2 && events_turn_end_count(&agent) == 2 {
                break;
            }
            dsh_prelude::tokio::task::yield_now().await;
        }

        let reasons = agent
            .events()
            .iter()
            .filter(|event| event.kind == "turn/end")
            .map(|event| event.data["reason"].clone())
            .collect::<Vec<_>>();
        assert_eq!(reasons.len(), 2);
        assert_eq!(reasons[0]["kind"], json!("aborted"));
        assert_eq!(reasons[1]["kind"], json!("completed"));
        assert!(agent.inbox_state().next_turn.is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn queued_followups_run_one_per_turn_in_fifo_order() {
        let agent = bare_agent("composer-queue-fifo");
        let calls = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let _composer = install_model(
            agent.clone(),
            Arc::new(SteeringModel {
                calls: calls.clone(),
                requests: requests.clone(),
            }),
        );

        agent
            .followup(UserMessage::new_text("first queued", "test"))
            .unwrap();
        agent
            .followup(UserMessage::new_text("second queued", "test"))
            .unwrap();
        for _ in 0..200 {
            if calls.load(Ordering::SeqCst) == 2 && events_turn_end_count(&agent) == 2 {
                break;
            }
            dsh_prelude::tokio::task::yield_now().await;
        }

        let events = agent.events();
        assert_eq!(
            events
                .iter()
                .filter(|event| event.kind == "turn/start")
                .count(),
            2
        );
        let first_turn_start = events
            .iter()
            .position(|event| event.kind == "turn/start")
            .unwrap();
        let first_claim = events
            .iter()
            .position(|event| {
                event.kind == "agent/inbox/spliced" && event.data["removedCount"] == 1
            })
            .unwrap();
        assert!(
            first_turn_start < first_claim,
            "oracle order is inbox insertion, turn/start, durable claim: {events:?}"
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("first queued"));
        assert!(!requests[0].contains("second queued"));
        assert!(requests[1].contains("second queued"));
        assert!(agent.inbox_state().next_turn.is_empty());
    }

    fn events_turn_end_count(agent: &dsh_core_agent::Agent) -> usize {
        agent
            .events()
            .iter()
            .filter(|event| event.kind == "turn/end")
            .count()
    }
}
