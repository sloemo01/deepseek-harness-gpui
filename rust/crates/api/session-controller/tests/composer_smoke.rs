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
    use std::sync::Mutex;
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
    use dsh_prelude::uuid::Uuid;
    use dsh_session_session_persistence::{
        SessionAccess, SessionPersistence, SessionPersistenceRuntime,
    };
    use dsh_session_session_persistence_jsonl::JsonlCompression;
    use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;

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

    type RequestSummary = Vec<(
        dsh_core::events::MessageRole,
        Value,
        Option<dsh_core_agent_loop::ReplayState>,
        Option<Value>,
    )>;

    struct ReplayRecordingModel {
        calls: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<RequestSummary>>>,
    }

    #[async_trait]
    impl ModelAdapter for ReplayRecordingModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(ReplayRecordingPrepared {
                route: route.clone(),
                calls: self.calls.clone(),
                requests: self.requests.clone(),
            }))
        }
    }

    struct ReplayRecordingPrepared {
        route: ModelRoute,
        calls: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<RequestSummary>>>,
    }

    impl PreparedModel for ReplayRecordingPrepared {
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
                    .map(|message| {
                        (
                            message.message.role,
                            message.message.content.clone(),
                            message.replay_state.clone(),
                            message.message.source.clone(),
                        )
                    })
                    .collect(),
            );
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            let (text, replay_state) = if call == 0 {
                (
                    "first answer",
                    Some(dsh_core_agent_loop::ReplayState {
                        response: json!({ "responseId": "first-response" }),
                        blocks: Some(vec![json!({ "block": 0 })]),
                    }),
                )
            } else {
                ("resumed answer", None)
            };
            Ok(Box::pin(stream::iter(vec![
                Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: text.into(),
                }),
                Ok(StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    replay_state,
                }),
            ])))
        }
    }

    fn replay_session_header(id: &str) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        }
    }

    fn replay_agent_options() -> AgentOptions {
        AgentOptions {
            provider: Some("fixture".into()),
            model: Some("fixture-model".into()),
            reasoning_effort: None,
            max_tokens: None,
        }
    }

    struct RuntimeMaterialized(SessionPersistenceRuntime);

    impl dsh_api_session_controller::units::u002::live::MaterializedSessionProvider
        for RuntimeMaterialized
    {
        fn materialized_session(&self, session_id: &SessionId) -> Option<LiveSession> {
            self.0.materialized_session(session_id)
        }
    }

    async fn wait_for_turn_end_count(agent: &dsh_core_agent::Agent, count: usize) {
        for _ in 0..200 {
            if agent
                .events()
                .iter()
                .filter(|event| event.kind == "turn/end")
                .count()
                >= count
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "turn did not settle; events: {:?}",
            agent
                .events()
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn persisted_resume_replays_history_and_restored_inbox_in_the_next_turn() {
        let model = Arc::new(ReplayRecordingModel {
            calls: Arc::new(AtomicUsize::new(0)),
            requests: Arc::new(Mutex::new(Vec::new())),
        });
        let tools = Arc::new(ToolRegistry::new());
        let services = TurnCompositionServices::new(model.clone(), tools);

        let root = std::env::temp_dir().join(format!("dsh-composer-resume-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let warm_backend: Arc<dyn SessionPersistence> =
            Arc::new(JsonlSessionPersistence::open_root(&root, JsonlCompression::Zstd).unwrap());
        let warm_runtime = SessionPersistenceRuntime::new(warm_backend);
        let warm_session = warm_runtime
            .create_session(replay_session_header("composer-resume"))
            .await
            .unwrap();
        let warm_id = warm_session.id();
        let warm = warm_runtime
            .activate_agent(warm_session.clone(), replay_agent_options())
            .unwrap();
        let warm_composer = AgentTurnComposer::install(warm.clone(), services.clone());
        warm.followup(UserMessage::new_text("first prompt", "test"))
            .unwrap();
        wait_for_turn_end_count(&warm, 1).await;
        assert_eq!(warm_composer.last_error(), None);
        warm.inject(UserMessage::new_text("queued before restart", "test"))
            .unwrap();
        assert!(warm_runtime.flush_session(&warm_session).await.unwrap());
        warm_runtime.close_session(&warm_id).await.unwrap();
        drop(warm_composer);
        drop(warm);
        drop(warm_runtime);

        let cold_backend: Arc<dyn SessionPersistence> =
            Arc::new(JsonlSessionPersistence::open_root(&root, JsonlCompression::Zstd).unwrap());
        let cold_runtime = SessionPersistenceRuntime::new(cold_backend.clone());
        let materialized = cold_runtime.resume_session(&warm_id).await.unwrap();
        assert_eq!(materialized.events(), warm_session.events());
        let sessions = Arc::new(RuntimeMaterialized(cold_runtime.clone()));
        let host = dsh_api_session_controller::units::u002::live::LiveAgentHost::new(
            cold_runtime.agents(),
            sessions,
            Arc::new(
                dsh_api_session_controller::units::u002::live::StaticDefaultModel(
                    dsh_api_session_controller::units::u002::wire::ModelSelection {
                        provider: "fixture".into(),
                        model: "fixture-model".into(),
                        reasoning_effort: None,
                    },
                ),
            ),
            None,
        )
        .with_turn_composition(services);
        let request = dsh_api_session_controller::units::u002::agent::AgentCompositionRequest {
            session_id: "composer-resume".into(),
            cwd: Some("/tmp".into()),
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: None,
            model: dsh_api_session_controller::units::u002::wire::ModelSelection {
                provider: "fixture".into(),
                model: "fixture-model".into(),
                reasoning_effort: None,
            },
            is_seeded: false,
        };
        let resumed_facade =
            dsh_api_session_controller::units::u002::agent::AgentHostFacade::resume_agent(
                &host, request,
            )
            .await
            .unwrap();
        drop(resumed_facade);
        let resumed = host
            .live_registry()
            .get(&SessionId::from("composer-resume"))
            .unwrap();
        resumed
            .followup(UserMessage::new_text("resume prompt", "test"))
            .unwrap();
        wait_for_turn_end_count(&resumed, 2).await;
        assert!(
            cold_runtime
                .flush_session(&resumed.session())
                .await
                .unwrap()
        );
        cold_runtime.close_session(&warm_id).await.unwrap();
        let stored_handle = cold_backend
            .open(&warm_id, SessionAccess::Read)
            .await
            .unwrap();
        let stored_events = stored_handle.read(0, None).await.unwrap().events;
        stored_handle.close().await.unwrap();
        assert_eq!(stored_events, resumed.events());

        let headers = resumed
            .events()
            .into_iter()
            .filter(|event| event.kind == "request/header")
            .collect::<Vec<_>>();
        assert_eq!(
            headers
                .iter()
                .map(|event| event.data["reason"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>(),
            ["initial", "resume"]
        );
        let turn_starts = resumed
            .events()
            .into_iter()
            .filter(|event| event.kind == "turn/start")
            .map(|event| event.data["turn"].as_u64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(turn_starts, [1, 2]);

        let requests = model.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        let second = &requests[1];
        let texts = second
            .iter()
            .filter(|(role, _, _, _)| *role == dsh_core::events::MessageRole::User)
            .filter_map(|(_, content, _, _)| {
                content.as_array()?.iter().find_map(|block| {
                    if block.get("type").and_then(Value::as_str) != Some("text") {
                        return None;
                    }
                    block.get("text").and_then(Value::as_str).map(str::to_owned)
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            ["first prompt", "queued before restart", "resume prompt"]
        );
        let assistant = second
            .iter()
            .find(|(role, _, _, _)| *role == dsh_core::events::MessageRole::Assistant)
            .expect("resumed request includes assistant history");
        assert_eq!(
            assistant.2.as_ref().expect("typed replay state").response,
            json!({ "responseId": "first-response" })
        );
        assert_eq!(
            assistant
                .3
                .as_ref()
                .expect("assistant source")
                .get("replayState")
                .unwrap(),
            &json!({
                "response": { "responseId": "first-response" },
                "blocks": [{ "block": 0 }]
            })
        );
    }
}
