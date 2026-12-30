//! What a checkpoint holds after its summary, and where a failed summary is
//! tried again.

use std::sync::{Arc, Mutex};

use dsh_compaction_compaction_basic::units::u032a::{
    BasicCompactionConfig, BasicCompactionEngine, CancellationToken, ContentBlock, FinishReason,
    GenerateOptions, HarnessError, HeuristicTokenMeter, LlmStreamProvider, Message,
    ModelContextInfo, QUOTE_MAX_BYTES, RouteTarget, Session, StaticModelInfoProvider, StreamChunk,
    SurfaceOp,
};
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use serde_json::{Value, json};

/// Summarizes as "Earlier work"; requests to a provider in `down` fail with its code.
#[derive(Default)]
struct Model {
    down: Mutex<Vec<(&'static str, &'static str)>>,
    requests: Mutex<Vec<String>>,
    /// Cancelled when a request arrives, as Stop during the request would.
    stop: Option<CancellationToken>,
}

impl LlmStreamProvider for Model {
    fn stream(&self, options: GenerateOptions) -> BoxStream<'static, StreamChunk> {
        self.requests
            .lock()
            .unwrap()
            .push(format!("{}/{}", options.provider, options.model));
        if let Some(stop) = &self.stop {
            stop.cancel();
        }
        let down = self
            .down
            .lock()
            .unwrap()
            .iter()
            .find(|(provider, _)| *provider == options.provider)
            .copied();
        let chunks = match down {
            Some((_, code)) => vec![StreamChunk::Finish {
                reason: FinishReason::failure("error", json!({ "code": code, "message": "down" })),
                replay_state: None,
            }],
            None => vec![
                StreamChunk::TextDelta {
                    index: 0,
                    text: "Earlier work".into(),
                },
                StreamChunk::Finish {
                    reason: FinishReason::stop(),
                    replay_state: None,
                },
            ],
        };
        stream::iter(chunks).boxed()
    }
}

fn engine(config: Value, model: Arc<Model>) -> BasicCompactionEngine {
    let mut info = StaticModelInfoProvider::new();
    for provider in ["first", "second"] {
        let context = ModelContextInfo {
            context_window: Some(1_000_000),
            default_max_tokens: Some(8_192),
        };
        info.insert(provider, "m", context);
    }
    let config: BasicCompactionConfig = serde_json::from_value(config).unwrap();
    BasicCompactionEngine::new(
        &config,
        Arc::new(HeuristicTokenMeter),
        model,
        Arc::new(info),
        None,
    )
    .unwrap()
}

fn user(session: &Session, kind: &str, text: &str) {
    let mut message = Message::user(vec![ContentBlock::text(text)]);
    message.source = Some(json!({ "kind": kind }));
    session.append_message("user/message", &message);
}

fn reply(session: &Session, content: Vec<ContentBlock>) {
    let mut message = Message::assistant(content);
    message.source = Some(json!({ "kind": "model", "provider": "first", "model": "m" }));
    session.append_message("assistant/message", &message);
}

fn step(session: &Session, id: &str, arguments: &str, result: &str, failed: bool) {
    reply(
        session,
        vec![ContentBlock::tool_call(id, "read", arguments)],
    );
    let message = json!({ "message": {
        "role": "tool", "isError": failed, "content": [{ "type": "text", "text": result }],
        "source": { "kind": "tool", "callId": id }
    } });
    session.append(
        "tool/result",
        message,
        Some(SurfaceOp::append()),
        Vec::new(),
    );
}

/// A chat on `first/m` that ends in a tool result no reply has read.
fn chat() -> Session {
    let session = Session::new("s");
    session.set_request_header(
        serde_json::from_value(json!({ "config": { "provider": "first", "model": "m" } })).unwrap(),
    );
    user(&session, "test", &"filler ".repeat(3_000));
    step(&session, "a", "{\"path\":\"a.rs\"}", "fn a() {}", false);
    step(&session, "b", "{}", "no such file", true);
    reply(
        &session,
        vec![
            ContentBlock::reasoning("secret thought"),
            ContentBlock::text("Read it."),
        ],
    );
    user(&session, "user", "now run the tests");
    step(&session, "c", "{}", "running", false);
    session
}

async fn compact(
    engine: &BasicCompactionEngine,
    session: &Session,
    signal: CancellationToken,
) -> bool {
    let flush = None::<fn() -> std::future::Ready<Result<(), HarnessError>>>;
    engine
        .compact_now(session, signal, None, flush)
        .await
        .is_ok_and(|result| result.is_some())
}

/// The texts of the checkpoint that leads the chat.
fn checkpoint(session: &Session) -> String {
    let event = session.event_at(session.surface_nodes()[0]).unwrap();
    let message = session.derive_event_message(&event).unwrap();
    message
        .content
        .iter()
        .filter_map(ContentBlock::text_value)
        .collect()
}

#[tokio::test]
async fn the_checkpoint_quotes_the_newest_messages_and_replaces_everything_answered() {
    let session = chat();
    let engine = engine(json!({}), Arc::default());
    assert!(compact(&engine, &session, CancellationToken::default()).await);
    assert_eq!(
        session.surface_nodes().len(),
        3,
        "the checkpoint and the unread step"
    );
    let text = checkpoint(&session);
    let quote = "<recent-messages>\n[Tool call] read({\"path\":\"a.rs\"})\n[Tool result] fn a() {}\n\n\
        [Assistant] Read it.\n\n[User] now run the tests\n</recent-messages>";
    assert!(
        text.ends_with(&format!("Earlier work</compacted-summary>\n\n{quote}")),
        "{text}"
    );
    assert!(text.contains("failed tool calls left out"), "{text}");
    assert!(
        !text.contains("secret thought") && !text.contains("filler"),
        "{text}"
    );
}

#[tokio::test]
async fn failed_calls_and_long_texts_are_quoted_as_configured() {
    let session = chat();
    step(&session, "d", &"é".repeat(3_000), "ok", false);
    reply(&session, vec![ContentBlock::text("Done.")]);
    let engine = engine(
        json!({ "includeFailedToolCalls": true, "quoteBeforeSummary": true }),
        Arc::default(),
    );
    assert!(compact(&engine, &session, CancellationToken::default()).await);
    let text = checkpoint(&session);
    assert!(text.contains("[Tool error] no such file"), "{text}");
    let cut = format!(
        "{}\n[... 1016 characters omitted ...]\n{}",
        "é".repeat(1_536),
        "é".repeat(448)
    );
    assert!(text.contains(&cut), "{text}");
    assert!(
        text.find("</recent-messages>").unwrap() < text.find("Earlier work").unwrap(),
        "{text}"
    );
}

#[tokio::test]
async fn a_message_over_the_byte_limit_is_not_quoted() {
    let session = chat();
    user(&session, "user", &"x".repeat(QUOTE_MAX_BYTES));
    reply(&session, vec![ContentBlock::text("Done.")]);
    let engine = engine(
        json!({ "quoteTokens": 1_000_000, "quoteRatio": 1.0 }),
        Arc::default(),
    );
    assert!(compact(&engine, &session, CancellationToken::default()).await);
    let text = checkpoint(&session);
    assert!(
        text.ends_with("<recent-messages>\n[Assistant] Done.\n</recent-messages>"),
        "{}",
        text.len()
    );
}

#[tokio::test]
async fn a_kept_tail_stays_as_it_was_and_is_not_quoted() {
    let session = chat();
    let engine = engine(
        json!({ "retainTail": true, "compactionRetries": 3 }),
        Arc::default(),
    );
    assert!(compact(&engine, &session, CancellationToken::default()).await);
    // Outside step pressure the kept tail is the last step.
    assert_eq!(session.surface_nodes().len(), 3);
    assert!(!checkpoint(&session).contains("<recent-messages>"));
}

#[tokio::test]
async fn a_failed_summary_is_tried_once_on_the_selected_model() {
    let selected = |provider: &'static str| {
        Arc::new(move || {
            Some(RouteTarget {
                provider: provider.into(),
                model: "m".into(),
            })
        })
    };
    for (down, choice, config, requests, done) in [
        (
            vec![("first", "SERVER")],
            "second",
            json!({}),
            vec!["first/m", "second/m"],
            true,
        ),
        (
            vec![("first", "SERVER"), ("second", "SERVER")],
            "second",
            json!({}),
            vec!["first/m", "second/m"],
            false,
        ),
        (
            vec![("first", "SERVER")],
            "first",
            json!({}),
            vec!["first/m"],
            false,
        ),
        (
            vec![("first", "IMAGE_OFFLOAD_REQUIRED")],
            "second",
            json!({}),
            vec!["first/m"],
            false,
        ),
        (
            vec![("first", "SERVER")],
            "second",
            json!({ "summarizationProvider": "first", "summarizationModel": "m" }),
            vec!["first/m"],
            false,
        ),
    ] {
        let model = Arc::new(Model::default());
        *model.down.lock().unwrap() = down;
        let mut engine = engine(config, model.clone());
        engine.set_selected_route(selected(choice));
        let session = chat();
        assert_eq!(
            compact(&engine, &session, CancellationToken::default()).await,
            done,
            "{requests:?}"
        );
        assert_eq!(*model.requests.lock().unwrap(), requests);
        if done {
            let events = session.events();
            let summary = events
                .iter()
                .find(|event| event.is_type("compaction/summary"))
                .unwrap();
            assert_eq!(summary.data["provider"], "second");
        }
    }
}

#[tokio::test]
async fn stop_during_a_failing_summary_sends_no_second_request() {
    let stop = CancellationToken::default();
    let model = Arc::new(Model {
        stop: Some(stop.clone()),
        ..Model::default()
    });
    *model.down.lock().unwrap() = vec![("first", "SERVER")];
    let mut engine = engine(json!({}), model.clone());
    engine.set_selected_route(Arc::new(|| {
        Some(RouteTarget {
            provider: "second".into(),
            model: "m".into(),
        })
    }));
    assert!(!compact(&engine, &chat(), stop).await);
    assert_eq!(*model.requests.lock().unwrap(), ["first/m"]);
}
