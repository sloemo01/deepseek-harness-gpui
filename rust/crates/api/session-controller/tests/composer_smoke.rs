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

mod cancellation_during_model_stream {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use dsh_api_session_controller::units::u002::composer::{
        AgentTurnComposer, TurnCompositionServices,
    };
    use dsh_core::events::{MessageRole, SESSION_FORMAT_VERSION};
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_agent::{CancelCause, LiveAgentRegistry, UserMessage};
    use dsh_core_agent_loop::{
        AssistantFrame, Cancellation, Failure, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
        PreparedModel, StreamChunk,
    };
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_core_tools::units::u022a::ToolRegistry;
    use dsh_prelude::async_trait;
    use dsh_prelude::futures::{StreamExt, stream};
    use dsh_prelude::serde_json::{Value, json};
    use tokio::sync::Notify;

    struct DropProbe {
        dropped: Arc<AtomicBool>,
    }

    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::SeqCst);
        }
    }

    type CapturedRequests = Arc<Mutex<Vec<Vec<(String, Value)>>>>;

    struct PendingStreamModel {
        dropped: Arc<AtomicBool>,
        requests: CapturedRequests,
    }

    #[async_trait]
    impl ModelAdapter for PendingStreamModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(PendingStreamPrepared {
                route: route.clone(),
                dropped: self.dropped.clone(),
                requests: self.requests.clone(),
            }))
        }
    }

    struct PendingStreamPrepared {
        route: ModelRoute,
        dropped: Arc<AtomicBool>,
        requests: CapturedRequests,
    }

    impl PreparedModel for PendingStreamPrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }

        fn stream(
            self: Box<Self>,
            request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            let captured = request
                .messages
                .iter()
                .map(|message| {
                    let role = match message.message.role {
                        MessageRole::System => "system",
                        MessageRole::Developer => "developer",
                        MessageRole::User => "user",
                        MessageRole::Assistant => "assistant",
                        MessageRole::Tool => "tool",
                    };
                    (role.to_owned(), message.message.content.clone())
                })
                .collect::<Vec<_>>();
            let mut requests = self.requests.lock().expect("captured requests poisoned");
            requests.push(captured);
            let first_request = requests.len() == 1;
            drop(requests);
            let inner = if first_request {
                stream::iter(vec![Ok::<_, Failure>(StreamChunk::TextDelta {
                    index: 0,
                    text: "partial".into(),
                })])
                .chain(stream::pending())
                .boxed()
            } else {
                stream::iter(vec![
                    Ok(StreamChunk::TextDelta {
                        index: 0,
                        text: "continued".into(),
                    }),
                    Ok(StreamChunk::Finish {
                        reason: dsh_core_agent_loop::FinishReason::Stop,
                        replay_state: None,
                    }),
                ])
                .boxed()
            };
            let probe = DropProbe {
                dropped: self.dropped,
            };
            Ok(
                stream::unfold((inner, probe), |(mut inner, probe)| async move {
                    inner.next().await.map(|item| (item, (inner, probe)))
                })
                .boxed(),
            )
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_commits_the_streamed_prefix_and_releases_the_model_stream() {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("composer-cancel-stream"),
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
        let dropped = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let composer = AgentTurnComposer::install(
            agent.clone(),
            TurnCompositionServices::new(
                Arc::new(PendingStreamModel {
                    dropped: dropped.clone(),
                    requests: requests.clone(),
                }),
                Arc::new(ToolRegistry::new()),
            ),
        );
        let chunk_seen = Arc::new(Notify::new());
        composer.frames().observe({
            let chunk_seen = chunk_seen.clone();
            move |frame| {
                if matches!(frame, AssistantFrame::Chunk { .. }) {
                    chunk_seen.notify_one();
                }
            }
        });

        agent
            .followup(UserMessage::new_text("stream then hang", "test"))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), chunk_seen.notified())
            .await
            .expect("model stream published its first chunk");
        agent.cancel(CancelCause::User, true).unwrap();
        tokio::time::timeout(Duration::from_secs(2), agent.when_idle())
            .await
            .expect("cancelled turn reached quiescence");

        assert!(
            dropped.load(Ordering::SeqCst),
            "the in-flight model stream was not dropped"
        );
        let events = agent.events();
        let kinds = events
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>();
        let assistant_index = kinds
            .iter()
            .position(|kind| *kind == "assistant/message")
            .expect("interrupted assistant message committed");
        let step_end = kinds
            .iter()
            .position(|kind| *kind == "step/end")
            .expect("step closed");
        let turn_end = kinds
            .iter()
            .position(|kind| *kind == "turn/end")
            .expect("turn closed");
        assert!(assistant_index < step_end, "events: {kinds:?}");
        assert!(step_end < turn_end, "events: {kinds:?}");

        let assistant = &events[assistant_index];
        assert_eq!(assistant.data.get("interrupted"), Some(&json!(true)));
        assert_eq!(
            assistant.data.pointer("/message/content"),
            Some(&json!([{ "type": "text", "text": "partial" }]))
        );
        let stream = assistant
            .data
            .get("stream")
            .and_then(|stream| stream.as_array())
            .expect("assistant stream records");
        assert!(
            stream.iter().any(|record| {
                record.get("type").and_then(|kind| kind.as_str()) == Some("text-chunks")
                    && record.get("texts") == Some(&json!(["partial"]))
            }),
            "stream records: {stream:?}"
        );
        assert_eq!(
            events[turn_end].data.get("reason"),
            Some(&json!({ "kind": "aborted", "reason": { "kind": "user" } }))
        );
        assert_eq!(composer.last_error(), None);

        agent
            .followup(UserMessage::new_text("continue", "test"))
            .unwrap();
        for _ in 0..100 {
            if agent
                .events()
                .iter()
                .filter(|event| event.kind == "turn/end")
                .count()
                == 2
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let events = agent.events();
        assert_eq!(
            events
                .iter()
                .filter(|event| event.kind == "turn/end")
                .count(),
            2,
            "continuation turn did not settle"
        );
        let requests = requests.lock().expect("captured requests poisoned");
        assert!(requests.len() >= 2, "requests: {requests:?}");
        assert!(
            requests[1].iter().any(|(role, content)| {
                role == "assistant" && content == &json!([{ "type": "text", "text": "partial" }])
            }),
            "second request did not replay the interrupted prefix: {requests:?}"
        );
        assert_eq!(composer.last_error(), None);
    }
}
