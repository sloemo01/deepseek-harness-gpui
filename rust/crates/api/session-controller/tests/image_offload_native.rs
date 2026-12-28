//! Native image-offload recovery through the production composer: an
//! `IMAGE_OFFLOAD_REQUIRED` request failure records one durable
//! `image/offload` decision and retries without spending retry budget, and a
//! summary failure inside compaction does the same before re-summarizing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dsh_api_session_controller::units::u002::compaction::CompactionSettings;
use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, TurnCompositionServices,
};
use dsh_api_session_controller::units::u002::image_offload::ImageOffloadRecovery;
use dsh_compaction_compaction_basic::units::u032a::{
    BasicCompactionConfig, COMPACTION_INSTRUCTION,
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
use dsh_llm_llm::units::u085a::{AttachmentId, ContentBlock, ImageAttachmentRef, ImageMediaType};
use dsh_prelude::async_trait;
use dsh_prelude::futures::stream;
use dsh_prelude::serde_json::{Value, json};

#[derive(Default)]
struct ImageModel {
    /// Conversation requests carrying a retained image fail.
    fail_conversation: bool,
    /// Compaction summary requests carrying a retained image fail.
    fail_summary: bool,
    conversation_calls: AtomicUsize,
    summary_calls: AtomicUsize,
    overflowed: std::sync::atomic::AtomicBool,
    summaries: Mutex<Vec<String>>,
}

struct Shared(Arc<ImageModel>);

struct Prepared {
    route: ModelRoute,
    model: Arc<ImageModel>,
}

#[async_trait]
impl ModelAdapter for Shared {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(Prepared {
            route: route.clone(),
            model: self.0.clone(),
        }))
    }
}

/// Retained (not offloaded) image occurrences across the request.
fn retained_images(request: &ModelRequest) -> usize {
    fn walk(value: &Value, count: &mut usize) {
        match value {
            Value::Object(object) => {
                if object.get("type") == Some(&json!("image"))
                    && object.get("offloaded") != Some(&json!(true))
                {
                    *count += 1;
                }
                object.values().for_each(|value| walk(value, count));
            }
            Value::Array(items) => items.iter().for_each(|value| walk(value, count)),
            _ => {}
        }
    }
    let mut count = 0;
    for message in &request.messages {
        walk(&message.message.content, &mut count);
    }
    count
}

fn offload_failure(count: usize) -> Failure {
    let mut failure = Failure::new(
        "IMAGE_OFFLOAD_REQUIRED",
        format!("request images exceed the route budget; {count} more oldest occurrence(s) must be offloaded."),
    );
    failure.provider.offload_images = Some(count as u64);
    failure
}

fn reply(text: &str) -> Vec<Result<StreamChunk, Failure>> {
    vec![
        Ok(StreamChunk::TextDelta {
            index: 0,
            text: text.into(),
        }),
        Ok(StreamChunk::Finish {
            reason: FinishReason::Stop,
            replay_state: None,
        }),
    ]
}

impl PreparedModel for Prepared {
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
        let retained = retained_images(&request);
        let chunks = if last.contains(&COMPACTION_INSTRUCTION[..40]) {
            self.model.summary_calls.fetch_add(1, Ordering::SeqCst);
            if self.model.fail_summary && retained > 0 {
                vec![Err(offload_failure(retained))]
            } else {
                self.model.summaries.lock().unwrap().push(last);
                reply("Earlier work: an image was shared.")
            }
        } else {
            self.model.conversation_calls.fetch_add(1, Ordering::SeqCst);
            if last.contains("TRIGGER") && !self.model.overflowed.swap(true, Ordering::SeqCst) {
                vec![Err(Failure::new(
                    "CONTEXT_WINDOW_EXCEEDED",
                    "prompt is too long for the context window",
                ))]
            } else if self.model.fail_conversation && retained > 0 {
                vec![Err(offload_failure(retained))]
            } else {
                reply("recovered")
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
    LiveAgentRegistry::new()
        .activate(
            LiveSession::new_with_projections(
                header,
                Vec::new(),
                dsh_core_session::units::u023a::shared_message_projections(vec![Arc::new(
                    dsh_compaction_compaction_image_offload::units::u034a::ImageOffloadMessageProjection,
                )]),
            )
            .unwrap(),
            AgentOptions {
                provider: Some("fixture".into()),
                model: Some("fixture-model".into()),
                reasoning_effort: None,
                max_tokens: None,
            },
        )
        .unwrap()
}

fn image_message(text: &str) -> UserMessage {
    let image = ContentBlock::Image {
        attachment: ImageAttachmentRef {
            attachment_id: AttachmentId::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            width: 1,
            height: 1,
            bytes: 1,
            media_type: ImageMediaType::Png,
            name: None,
            coordinate_space: None,
            original_dimensions: None,
        },
        offloaded: None,
        extra: Default::default(),
    };
    UserMessage::from_value(json!({
        "id": format!("image-{text}"),
        "role": "user",
        "content": [
            { "type": "text", "text": format!("{text} {}", "padding ".repeat(400)) },
            dsh_prelude::serde_json::to_value(image).unwrap(),
        ],
        "source": { "kind": "test" },
    }))
    .unwrap()
}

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
    panic!("turn did not settle: {:?}", kinds(agent));
}

fn kinds(agent: &Agent) -> Vec<String> {
    agent.events().iter().map(|event| event.kind.clone()).collect()
}

fn count(agent: &Agent, kind: &str) -> usize {
    kinds(agent).iter().filter(|candidate| *candidate == kind).count()
}

fn last_assistant(agent: &Agent) -> String {
    agent
        .events()
        .iter()
        .rev()
        .find(|event| event.kind == "assistant/message")
        .map(|event| event.data.to_string())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn request_error_offloads_the_oldest_image_and_retries() {
    let agent = seeded_agent("image-offload-request");
    let model = Arc::new(ImageModel {
        fail_conversation: true,
        ..Default::default()
    });
    let recovery = Arc::new(ImageOffloadRecovery::default());
    let services =
        TurnCompositionServices::new(Arc::new(Shared(model.clone())), Arc::new(ToolRegistry::new()))
            .with_image_offload(recovery);
    let composer = AgentTurnComposer::install(agent.clone(), services);
    agent.followup(image_message("look")).unwrap();
    settle_turns(&agent, 1).await;

    let all = kinds(&agent);
    assert_eq!(count(&agent, "image/offload"), 1, "events: {all:?}");
    assert_eq!(count(&agent, "llm/retry"), 0, "events: {all:?}");
    let offload = agent
        .events()
        .into_iter()
        .find(|event| event.kind == "image/offload")
        .unwrap();
    assert_eq!(offload.data["targets"][0]["imageIndexes"], json!([0]), "{}", offload.data);
    assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 2);
    assert!(last_assistant(&agent).contains("recovered"), "events: {all:?}");
    assert_eq!(composer.last_error(), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unmounted_or_deactivated_row_does_not_recover() {
    for deactivate in [false, true] {
        let agent = seeded_agent(if deactivate {
            "image-offload-deactivated"
        } else {
            "image-offload-absent"
        });
        let model = Arc::new(ImageModel {
            fail_conversation: true,
            ..Default::default()
        });
        let mut services = TurnCompositionServices::new(
            Arc::new(Shared(model.clone())),
            Arc::new(ToolRegistry::new()),
        );
        if deactivate {
            let recovery = Arc::new(ImageOffloadRecovery::default());
            recovery.deactivate();
            services = services.with_image_offload(recovery);
        }
        let _composer = AgentTurnComposer::install(agent.clone(), services);
        agent.followup(image_message("look")).unwrap();
        settle_turns(&agent, 1).await;
        assert_eq!(count(&agent, "image/offload"), 0, "events: {:?}", kinds(&agent));
        assert_eq!(model.conversation_calls.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn summary_error_offloads_then_resummarizes() {
    let agent = seeded_agent("image-offload-summary");
    let model = Arc::new(ImageModel {
        fail_summary: true,
        ..Default::default()
    });
    let services =
        TurnCompositionServices::new(Arc::new(Shared(model.clone())), Arc::new(ToolRegistry::new()))
            .with_compaction(Arc::new(CompactionSettings::new(BasicCompactionConfig::default())))
            .with_image_offload(Arc::new(ImageOffloadRecovery::default()));
    let composer = AgentTurnComposer::install(agent.clone(), services);
    agent.followup(image_message("greeting 0")).unwrap();
    settle_turns(&agent, 1).await;
    for turn in 1..3 {
        agent
            .followup(UserMessage::new_text(
                &format!("greeting {turn} {}", "padding ".repeat(400)),
                "test",
            ))
            .unwrap();
        settle_turns(&agent, turn + 1).await;
    }
    agent
        .followup(UserMessage::new_text("TRIGGER", "test"))
        .unwrap();
    settle_turns(&agent, 4).await;

    let all = kinds(&agent);
    assert_eq!(count(&agent, "image/offload"), 1, "events: {all:?}");
    assert_eq!(model.summary_calls.load(Ordering::SeqCst), 2, "events: {all:?}");
    assert_eq!(model.summaries.lock().unwrap().len(), 1);
    let end = agent
        .events()
        .into_iter()
        .find(|event| event.kind == "compaction/end")
        .expect("compaction/end");
    assert!(end.data.get("error").is_none(), "{}", end.data);
    assert!(last_assistant(&agent).contains("recovered"), "events: {all:?}");
    assert_eq!(composer.last_error(), None, "events: {all:?}");
}
