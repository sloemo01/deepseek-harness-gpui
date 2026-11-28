//! Production-composition test for transient assistant-stream bridging.
//!
//! Oracle: `packages/core/agent-loop/src/assistant-stream.ts` emission through
//! the agent dispatch, `packages/api/session-controller/src/history/
//! assistant-stream.ts` accumulation, and the browser wire spelling in
//! `packages/api/session-controller/src/types.ts`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use dsh_api_session_controller::units::u002::agent::{AgentCompositionRequest, AgentHostFacade};
use dsh_api_session_controller::units::u002::commands::CommandAgentResolver;
use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
use dsh_api_session_controller::units::u002::live::{
    LiveAgentHost, MaterializedSessionMap, StaticDefaultModel,
};
use dsh_api_session_controller::units::u002::wire::ModelSelection;
use dsh_api_session_controller::units::u003::remote::CancelToken;
use dsh_api_session_controller::units::u003::wire::{
    SessionAssistantStreamFrame, SessionId as WireSessionId,
};
use dsh_core_agent_loop::{
    Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
    PreparedModel, StreamChunk,
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_prelude::async_trait;
use dsh_prelude::futures::stream;
use dsh_prelude::serde_json::{Value, json};

fn model() -> ModelSelection {
    ModelSelection {
        provider: "fixture".into(),
        model: "fixture-model".into(),
        reasoning_effort: None,
    }
}

struct StreamingFixtureModel;

#[async_trait]
impl ModelAdapter for StreamingFixtureModel {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(StreamingFixturePrepared {
            route: route.clone(),
        }))
    }
}

struct StreamingFixturePrepared {
    route: ModelRoute,
}

impl PreparedModel for StreamingFixturePrepared {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn stream(
        self: Box<Self>,
        _request: ModelRequest,
        _signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        Ok(Box::pin(stream::iter(vec![
            Ok(StreamChunk::TextDelta {
                index: 0,
                text: "live ".into(),
            }),
            Ok(StreamChunk::TextDelta {
                index: 0,
                text: "bridging".into(),
            }),
            Ok(StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: None,
            }),
        ])))
    }
}

async fn bridged_host() -> (LiveAgentHost, String) {
    let session_id = "assistant-stream-bridge-fixture".to_owned();
    let host = LiveAgentHost::new(
        dsh_core_agent::LiveAgentRegistry::new(),
        Arc::new(MaterializedSessionMap::new()),
        Arc::new(StaticDefaultModel(model())),
        None,
    )
    .with_turn_composition(TurnCompositionServices::new(
        Arc::new(StreamingFixtureModel),
        Arc::new(ToolRegistry::new()),
    ));
    AgentHostFacade::create_agent(
        &host,
        AgentCompositionRequest {
            session_id: session_id.clone(),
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
    (host, session_id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_turn_frames_reach_follow_listeners_before_commit() {
    let (host, session_id) = bridged_host().await;
    let listener = host
        .assistant_streams()
        .bind(WireSessionId::new(session_id.as_str()), CancelToken::new())
        .expect("bind assistant stream listener");
    let (baseline, ordinal) = listener.snapshot();
    assert_eq!(baseline.revision, 0);
    assert_eq!(ordinal, 0);
    listener.set_ordinal_cut(ordinal);

    let agent = CommandAgentResolver::live_agent(&host, &session_id)
        .expect("created agent is exposed through the production command facade");
    agent
        .followup(dsh_core_agent::UserMessage::new_text("stream", "test").into_value())
        .expect("admit prompt");

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut frames = Vec::new();
    while Instant::now() < deadline {
        let frame = tokio::time::timeout(Duration::from_secs(2), listener.next())
            .await
            .expect("listener frame arrives promptly")
            .expect("assistant listener channel stays open");
        let is_end = matches!(frame.frame, SessionAssistantStreamFrame::End { .. });
        frames.push(frame.frame);
        if is_end {
            break;
        }
    }

    let (starts, chunks, ends) = frames
        .iter()
        .fold((0, 0, 0), |(s, c, e), frame| match frame {
            SessionAssistantStreamFrame::Start { .. } => (s + 1, c, e),
            SessionAssistantStreamFrame::Chunk { .. } => (s, c + 1, e),
            SessionAssistantStreamFrame::End { .. } => (s, c, e + 1),
        });
    assert_eq!((starts, chunks, ends), (1, 3, 1), "frames: {frames:?}");

    let SessionAssistantStreamFrame::Start {
        started_after_seq,
        revision: start_revision,
        ..
    } = &frames[0]
    else {
        panic!("first frame is the attempt start: {frames:?}")
    };
    // turn/start, step/start, user/message and request/header commit before the
    // model stream opens, so the durable cursor is a small non-negative seq.
    assert!(
        *started_after_seq >= 0,
        "startedAfterSeq reflects the durable log cursor: {frames:?}"
    );
    assert_eq!(*start_revision, 1, "lifecycle revisions restart at 1");

    for (position, frame) in frames.iter().enumerate() {
        let revision = match frame {
            SessionAssistantStreamFrame::Start { revision, .. }
            | SessionAssistantStreamFrame::Chunk { revision, .. }
            | SessionAssistantStreamFrame::End { revision, .. } => *revision,
        };
        assert_eq!(
            revision,
            position as u64 + 1,
            "revisions are dense within the lifecycle: {frames:?}"
        );
    }

    let text_deltas = frames
        .iter()
        .filter_map(|frame| match frame {
            SessionAssistantStreamFrame::Chunk { chunk, .. }
                if chunk.get("type").and_then(Value::as_str) == Some("text-delta") =>
            {
                chunk.get("text").and_then(Value::as_str).map(str::to_owned)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(text_deltas, vec!["live ".to_owned(), "bridging".to_owned()]);

    let SessionAssistantStreamFrame::End { outcome, .. } = frames.last().expect("end frame") else {
        unreachable!()
    };
    let outcome = serde_json::to_value(outcome).expect("outcome serializes");
    assert_eq!(outcome["kind"], json!("committed"));
    assert_eq!(outcome["eventType"], json!("assistant/message"));
    let committed_seq = outcome["seq"].as_i64().expect("committed seq");
    let live_agent = host
        .live_registry()
        .get(&dsh_core::ids::SessionId::from(session_id.as_str()))
        .expect("live agent");
    let committed = live_agent
        .events()
        .into_iter()
        .find(|event| event.kind == "assistant/message")
        .expect("durable assistant message committed");
    assert_eq!(committed_seq, committed.seq.get() as i64);

    // After the terminal frame the shared baseline carries no active attempt
    // but retains the lifecycle revision for reconnecting followers.
    let mut revision = 0;
    while Instant::now() < deadline {
        let snapshot = host.assistant_streams();
        let listener = snapshot
            .bind(WireSessionId::new(session_id.as_str()), CancelToken::new())
            .expect("rebind");
        let (baseline, _) = listener.snapshot();
        revision = baseline.revision;
        assert!(baseline.active_attempt.is_none());
        if revision > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        revision >= frames.len() as u64,
        "baseline revision advanced"
    );
}

#[test]
fn wire_spelling_matches_the_oracle_browser_contract() {
    let frame = SessionAssistantStreamFrame::Start {
        attempt_id: dsh_api_session_controller::units::u003::wire::LlmAttemptId::new("session:1"),
        revision: 1,
        started_after_seq: -1,
        turn: 1,
        step: 1,
    };
    let value = serde_json::to_value(&frame).expect("frame serializes");
    assert_eq!(
        value,
        json!({
            "type": "start",
            "attemptId": "session:1",
            "revision": 1,
            "startedAfterSeq": -1,
            "turn": 1,
            "step": 1,
        })
    );

    let end = serde_json::to_value(SessionAssistantStreamFrame::End {
        attempt_id: dsh_api_session_controller::units::u003::wire::LlmAttemptId::new("session:1"),
        revision: 5,
        index: 2,
        outcome: dsh_api_session_controller::units::u003::wire::AssistantStreamOutcome::Committed {
            event_type:
                dsh_api_session_controller::units::u003::wire::AssistantCommitEventType::Message,
            seq: 7,
        },
    })
    .expect("end frame serializes");
    assert_eq!(
        end,
        json!({
            "type": "end",
            "attemptId": "session:1",
            "revision": 5,
            "index": 2,
            "outcome": {
                "kind": "committed",
                "eventType": "assistant/message",
                "seq": 7,
            },
        })
    );

    let roundtrip: SessionAssistantStreamFrame =
        serde_json::from_value(end).expect("wire spelling round-trips");
    assert!(matches!(roundtrip, SessionAssistantStreamFrame::End { .. }));
}
