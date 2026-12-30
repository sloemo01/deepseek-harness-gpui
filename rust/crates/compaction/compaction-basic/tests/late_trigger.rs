//! When a conversation is compacted, and what a summary request may carry
//! when it does not fit the context window.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dsh_compaction_compaction_basic::units::u032a::{
    BasicCompactionConfig, BasicCompactionEngine, CancellationToken, CompactionError, CompactionTrigger,
    ContentBlock, EpochHeader, FinishReason, GenerateOptions, HeuristicTokenMeter, LlmStreamProvider,
    Message, ModelContextInfo, Session, StaticModelInfoProvider, StreamChunk, SurfaceOp, TokenMeasurement,
    TokenMeter, TokenNode, ToolResultLimits, ToolResultPruner, ToolResultShortener,
};
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use serde_json::{Value, json};

const DEEPSEEK: (&str, u64, u64) = ("deepseek/pro", 1_048_576, 256_000);

/// Prices a message at the number its first text begins with.
struct PricedMeter;

impl TokenMeter for PricedMeter {
    fn measure(&self, session: &Session, _header: Option<&EpochHeader>) -> TokenMeasurement {
        let nodes: Vec<_> = session
            .surface_nodes()
            .into_iter()
            .map(|seq| {
                let message = session.event_at(seq).and_then(|event| session.derive_event_message(&event));
                let tokens = message.map_or(0, |message| self.estimate_message(&message));
                TokenNode { seq, tokens, heuristic_tokens: tokens }
            })
            .collect();
        TokenMeasurement { total_tokens: nodes.iter().map(|node| node.tokens).sum(), nodes }
    }

    fn estimate_message(&self, message: &Message) -> u64 {
        first_text(message)
            .and_then(|text| text.split(' ').next()?.parse().ok())
            .unwrap_or_else(|| HeuristicTokenMeter.estimate_message(message))
    }
}

fn first_text(message: &Message) -> Option<&str> {
    message.content.first().and_then(ContentBlock::text_value)
}

/// Answers each summary request with the next scripted failure code, else with a summary.
#[derive(Default)]
struct SummaryModel {
    requests: Mutex<Vec<GenerateOptions>>,
    failures: Mutex<VecDeque<&'static str>>,
}

impl LlmStreamProvider for SummaryModel {
    fn stream(&self, options: GenerateOptions) -> BoxStream<'static, StreamChunk> {
        self.requests.lock().unwrap().push(options);
        let reason = match self.failures.lock().unwrap().pop_front() {
            Some(code) => FinishReason::failure("error", json!({ "code": code, "message": "refused" })),
            None => FinishReason::stop(),
        };
        stream::iter([
            StreamChunk::TextDelta { index: 0, text: "short summary".into() },
            StreamChunk::Finish { reason, replay_state: None },
        ])
        .boxed()
    }
}

#[derive(Default)]
struct CountingPruner(AtomicUsize);

impl ToolResultPruner for CountingPruner {
    fn prune_session(&self, _session: &Session) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Cuts every result to 100 tokens.
struct ToHundred;

impl ToolResultShortener for ToHundred {
    fn shorten(&self, _content: &[ContentBlock], _limits: &ToolResultLimits) -> Option<Vec<ContentBlock>> {
        Some(vec![ContentBlock::text("100 cut")])
    }
}

struct Fixture {
    session: Session,
    engine: BasicCompactionEngine,
    model: Arc<SummaryModel>,
    pruner: Arc<CountingPruner>,
}

impl Fixture {
    /// An open turn on the model, with alternating user and assistant messages of these prices.
    fn new(route: (&str, u64, u64), config: Value, prices: &[u64]) -> Self {
        let mut info = StaticModelInfoProvider::new();
        for (key, window, output) in [route, ("other/model", 1_048_576, 256_000)] {
            let (provider, model) = key.split_once('/').unwrap();
            let context = ModelContextInfo { context_window: Some(window), default_max_tokens: Some(output) };
            info.insert(provider, model, context);
        }
        let config: BasicCompactionConfig = serde_json::from_value(config).unwrap();
        let model = Arc::new(SummaryModel::default());
        let mut engine =
            BasicCompactionEngine::new(&config, Arc::new(PricedMeter), model.clone(), Arc::new(info), None).unwrap();
        let pruner = Arc::new(CountingPruner::default());
        engine.set_tool_result_pruner(pruner.clone());
        let session = Session::new("s");
        session.append("turn/start", json!({ "turn": 1 }), None, Vec::new());
        let fixture = Self { session, engine, model, pruner };
        fixture.route(route.0);
        for (index, price) in prices.iter().enumerate() {
            fixture.say(index % 2 == 0, *price);
        }
        fixture
    }

    fn route(&self, key: &str) {
        let (provider, model) = key.split_once('/').unwrap();
        let header = json!({ "config": { "provider": provider, "model": model } });
        self.session.set_request_header(serde_json::from_value(header).unwrap());
    }

    fn say(&self, user: bool, price: u64) {
        let content = vec![ContentBlock::text(format!("{price} tokens"))];
        match user {
            true => self.session.append_message("user/message", &Message::user(content)),
            false => self.session.append_message("assistant/message", &Message::assistant(content)),
        };
    }

    async fn compact(&self, trigger: CompactionTrigger) -> Result<bool, CompactionError> {
        let result = self.engine.compact_if_needed(&self.session, trigger, CancellationToken::default()).await;
        result.map(|result| result.is_some())
    }

    async fn pressure(&self) -> Result<bool, CompactionError> {
        self.compact(CompactionTrigger::Pressure).await
    }

    fn requests(&self) -> usize {
        self.model.requests.lock().unwrap().len()
    }

    /// First texts of the messages in the last summary request, without the instruction.
    fn last_request(&self) -> Vec<String> {
        let requests = self.model.requests.lock().unwrap();
        let messages = &requests.last().expect("a summary request").messages;
        messages[..messages.len() - 1].iter().map(|message| first_text(message).unwrap_or("").to_owned()).collect()
    }

    fn summary(&self) -> Value {
        let events = self.session.events();
        let event = events.iter().rev().find(|event| event.is_type("compaction/summary")).expect("a summary");
        event.data.clone().into()
    }
}

#[tokio::test]
async fn the_default_deepseek_route_compacts_at_nine_tenths_of_its_window() {
    let below = Fixture::new(DEEPSEEK, json!({}), &[300_000, 300_000, 130_000]);
    assert!(!below.pressure().await.unwrap(), "730,000 tokens stay as they are");
    below.say(false, 213_717);
    assert!(!below.pressure().await.unwrap(), "943,717 tokens stay as they are");
    assert_eq!(below.requests(), 0);

    let at = Fixture::new(DEEPSEEK, json!({}), &[300_000, 300_000, 130_000, 213_718]);
    assert!(at.pressure().await.unwrap());
    assert_eq!(at.last_request(), ["300000 tokens", "300000 tokens", "130000 tokens", "213718 tokens"]);
    assert_eq!(at.model.requests.lock().unwrap()[0].max_tokens, Some(65_536));
}

#[tokio::test]
async fn tool_results_are_pruned_after_an_overflow_and_not_at_the_threshold() {
    let fixture = Fixture::new(DEEPSEEK, json!({}), &[500_000, 300_000, 143_718, 10]);
    assert!(fixture.pressure().await.unwrap());
    assert_eq!(fixture.pruner.0.load(Ordering::SeqCst), 0);
    fixture.say(false, 5_000);
    assert!(fixture.compact(CompactionTrigger::ContextOverflow).await.unwrap());
    assert_eq!(fixture.pruner.0.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn every_window_leaves_a_summary_that_fits() {
    for (window, output, threshold) in [
        (1_048_576, 256_000, 943_718),
        (262_144, 32_768, 229_376),
        (131_072, 8_192, 98_304),
        (131_072, 131_072, 98_304),
    ] {
        let route = ("small/model", window, output);
        let below = Fixture::new(route, json!({}), &[threshold - 101, 100]);
        assert!(!below.pressure().await.unwrap(), "{window}");
        let at = Fixture::new(route, json!({ "retainTokens": 0 }), &[threshold - 100, 100]);
        assert!(at.pressure().await.unwrap(), "{window}");
        let request = &at.model.requests.lock().unwrap()[0];
        let input: u64 = request.messages.iter().map(|message| PricedMeter.estimate_message(message)).sum();
        let summary = request.max_tokens.unwrap();
        assert!(summary >= 16_384 && input + summary < window, "{window}: {input} + {summary}");
    }
}

#[tokio::test]
async fn an_overflow_summary_leaves_out_the_oldest_messages_that_do_not_fit() {
    let small = ("small/model", 32_768, 8_192);
    let fixture = Fixture::new(small, json!({}), &[10_000, 10_000, 8_000, 2_000, 1_000]);
    assert!(fixture.compact(CompactionTrigger::ContextOverflow).await.unwrap());
    assert_eq!(fixture.requests(), 1, "a request that cannot fit is not sent");
    assert_eq!(fixture.last_request(), ["8000 tokens", "2000 tokens"]);
    let summary = fixture.summary();
    assert_eq!(summary["omittedSeqs"], json!([1, 2]));
    assert_eq!(summary["shadowedSeqs"], json!([1, 2, 3, 4]), "the checkpoint replaces them all");
    assert!(summary["maxTokens"].as_u64().unwrap() >= 16_384);

    // What is kept begins with an answer: a note stands in for the question.
    let fixture = Fixture::new(small, json!({}), &[10_000, 10_000, 12_000, 2_000, 1_000]);
    assert!(fixture.compact(CompactionTrigger::ContextOverflow).await.unwrap());
    assert_eq!(fixture.last_request(), ["[... earlier messages omitted ...]", "2000 tokens"]);

    let never = Fixture::new(small, json!({ "maxSummaryOmissions": 0 }), &[10_000, 10_000, 8_000, 2_000, 1_000]);
    let error = never.compact(CompactionTrigger::ContextOverflow).await.unwrap_err().to_string();
    assert!(error.contains("leaves fewer than 16384 output tokens in the 32768-token context window"), "{error}");
}

#[tokio::test]
async fn a_rejected_summary_request_is_sent_again_smaller() {
    let fixture = Fixture::new(DEEPSEEK, json!({}), &[400_000, 100_000, 100_000, 100]);
    fixture.model.failures.lock().unwrap().push_back("CONTEXT_WINDOW_EXCEEDED");
    assert!(fixture.compact(CompactionTrigger::ContextOverflow).await.unwrap());
    assert_eq!(fixture.requests(), 2);
    assert_eq!(fixture.last_request()[1..], ["100000 tokens", "100000 tokens", "100 tokens"]);

    // Another failure is not about size: it is reported as it is.
    let refused = Fixture::new(DEEPSEEK, json!({}), &[400_000, 100_000, 100_000, 100]);
    refused.model.failures.lock().unwrap().push_back("RATE_LIMIT");
    assert!(refused.compact(CompactionTrigger::ContextOverflow).await.is_err());
    assert_eq!(refused.requests(), 1);
}

#[tokio::test]
async fn long_tool_results_are_cut_before_messages_are_left_out() {
    let mut fixture = Fixture::new(DEEPSEEK, json!({}), &[1_000]);
    fixture.engine.set_tool_result_shortener(Arc::new(ToHundred));
    let call = vec![ContentBlock::text("50 call"), ContentBlock::tool_call("c", "read", "{}")];
    fixture.session.append_message("assistant/message", &Message::assistant(call));
    let result = json!({ "message": {
        "role": "tool", "content": [{ "type": "text", "text": "500000 tokens" }], "source": { "kind": "tool", "callId": "c" }
    } });
    let seq = fixture.session.append("tool/result", result.clone(), Some(SurfaceOp::append()), Vec::new()).seq;
    fixture.say(true, 100);
    fixture.model.failures.lock().unwrap().push_back("CONTEXT_WINDOW_EXCEEDED");
    assert!(fixture.compact(CompactionTrigger::ContextOverflow).await.unwrap());
    assert_eq!(fixture.last_request(), ["1000 tokens", "50 call", "100 cut"]);
    let summary = fixture.summary();
    assert_eq!(summary["toolResultLimits"], json!({ "thresholdChars": 2_048, "headChars": 1_536, "tailChars": 448 }));
    assert_eq!(summary.get("omittedSeqs"), None);
    assert_eq!(Value::from(fixture.session.event_at(seq).unwrap().data), result, "the log keeps the whole result");
}

#[tokio::test]
async fn the_check_pauses_after_repeated_failures() {
    let prices = [500_000, 300_000, 143_718, 10];
    let fixture = Fixture::new(DEEPSEEK, json!({}), &prices);
    fixture.model.failures.lock().unwrap().extend(["SERVER"; 4]);
    for attempt in 1..=3 {
        assert_eq!(fixture.engine.pressure_pause(&fixture.session), None);
        assert!(fixture.pressure().await.is_err());
        assert_eq!(fixture.requests(), attempt);
    }
    let pause = fixture.engine.pressure_pause(&fixture.session).expect("a pause");
    assert!(pause.contains("paused after 3 consecutive failures"), "{pause}");
    assert!(!fixture.pressure().await.unwrap());
    assert_eq!(fixture.requests(), 3, "the check is skipped");

    // Another model is tried again.
    fixture.route("other/model");
    assert!(fixture.pressure().await.is_err());
    assert_eq!(fixture.requests(), 4);

    // One that succeeds ends the pause.
    let fixture = Fixture::new(DEEPSEEK, json!({ "maxPressureFailures": 1 }), &prices);
    fixture.model.failures.lock().unwrap().push_back("SERVER");
    assert!(fixture.pressure().await.is_err());
    assert!(!fixture.pressure().await.unwrap());
    assert!(fixture.compact(CompactionTrigger::ContextOverflow).await.unwrap());
    assert_eq!(fixture.engine.pressure_pause(&fixture.session), None);
    for (user, price) in [(true, 500_000), (false, 500_000), (true, 10)] {
        fixture.say(user, price);
    }
    assert!(fixture.pressure().await.unwrap());
}

#[tokio::test]
async fn a_summary_that_cannot_fit_pauses_the_check_at_once() {
    let fixture = Fixture::new(("small/model", 131_072, 8_192), json!({}), &[1_000, 200_000]);
    assert!(fixture.pressure().await.is_err());
    assert_eq!(fixture.requests(), 0);
    let pause = fixture.engine.pressure_pause(&fixture.session).expect("a pause");
    assert!(pause.contains("because the summary request does not fit the context window"), "{pause}");
    assert!(!fixture.pressure().await.unwrap());
}

#[tokio::test]
async fn a_policy_that_does_not_suit_the_window_is_reported_and_never_pauses() {
    let fixture = Fixture::new(("small/model", 32_768, 8_192), json!({ "maxPressureFailures": 1 }), &[30_000, 100]);
    for _ in 0..2 {
        let error = fixture.pressure().await.unwrap_err();
        assert!(matches!(error, CompactionError::TargetPressure(_)), "{error}");
    }
    assert_eq!(fixture.engine.pressure_pause(&fixture.session), None);
}
