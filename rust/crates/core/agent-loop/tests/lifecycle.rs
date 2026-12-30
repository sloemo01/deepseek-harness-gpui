use dsh_core::{
    SessionSeq,
    events::{Message, MessageRole},
};
use dsh_core_agent_loop::*;
use dsh_prelude::{
    async_trait,
    futures::{Future, StreamExt, stream},
    serde_json::{Value, json},
    tokio::{self, sync::Notify},
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

enum Observed {
    Event(TurnEvent),
    Frame(AssistantFrame),
    ModelRequest(Vec<ModelMessage>),
    ToolExecution(String),
    ToolDisposal,
    Error { turn: u64, description: String },
}

#[derive(Default)]
struct Fixture {
    observed: Mutex<Vec<Observed>>,
    streams: Mutex<VecDeque<ModelStream>>,
    step_inputs: Mutex<VecDeque<Vec<Message>>>,
    fail_event: Option<&'static str>,
    fail_claim: AtomicUsize,
    fail_tool_execution: Option<Failure>,
    block_tool: bool,
    tool_started: Notify,
    tool_cancelled: Notify,
    release_tool: Notify,
    cancel_on_tool_call: Mutex<Option<Arc<AgentLoop>>>,
    chunk_seen: Notify,
    /// Tool admission never finishes, like a provider that stops answering.
    block_admission: bool,
    admission_started: Notify,
    /// The tool never returns and never looks at Stop.
    ignore_stop: bool,
}

#[async_trait]
impl TurnSession for Fixture {
    async fn commit(&self, event: TurnEvent) -> Result<SessionSeq, Failure> {
        if self.fail_event == Some(event.kind()) {
            return Err(Failure::new("WRITE_FAILED", "injected commit failure"));
        }
        let cancel_driver = if matches!(&event, TurnEvent::ToolCall { .. }) {
            self.cancel_on_tool_call.lock().unwrap().clone()
        } else {
            None
        };
        let seq = {
            let mut observed = self.observed.lock().unwrap();
            let seq = observed
                .iter()
                .filter(|entry| matches!(entry, Observed::Event(_)))
                .count() as u64;
            observed.push(Observed::Event(event));
            seq
        };
        if let Some(driver) = cancel_driver {
            driver.cancel(CancelCause::User);
        }
        Ok(seq.try_into().unwrap())
    }

    async fn current_header(&self) -> Result<Option<RequestHeader>, Failure> {
        Ok(self
            .observed
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Observed::Event(TurnEvent::RequestHeader { header, .. }) => Some(header.clone()),
                _ => None,
            }))
    }

    async fn claim_step_input(&self, position: StepPosition) -> Result<Vec<Message>, Failure> {
        if self.fail_claim.load(Ordering::SeqCst) == position.step as usize {
            self.fail_claim.store(0, Ordering::SeqCst);
            return Err(Failure::new("CLAIM_FAILED", "injected claim failure"));
        }
        Ok(self
            .step_inputs
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default())
    }

    async fn model_messages(&self) -> Result<Vec<ModelMessage>, Failure> {
        Ok(self
            .observed
            .lock()
            .unwrap()
            .iter()
            .filter_map(|entry| match entry {
                Observed::Event(TurnEvent::Input { message, .. }) => Some(message.clone().into()),
                Observed::Event(TurnEvent::AssistantMessage(message)) => Some(ModelMessage {
                    message: Message {
                        role: MessageRole::Assistant,
                        content: json!(message.blocks),
                        id: None,
                        source: None,
                        name: None,
                    },
                    replay_state: message.replay_state.clone(),
                    tool_call_id: None,
                    is_error: false,
                }),
                Observed::Event(TurnEvent::ToolResult {
                    call_id, result, ..
                }) => Some(ModelMessage {
                    message: Message {
                        role: MessageRole::Tool,
                        content: match result {
                            ToolResult::Output(output) => output.clone(),
                            ToolResult::Error(_) => Value::Null,
                        },
                        id: None,
                        source: None,
                        name: None,
                    },
                    replay_state: None,
                    tool_call_id: Some(call_id.clone()),
                    is_error: matches!(result, ToolResult::Error(_)),
                }),
                _ => None,
            })
            .collect())
    }

    fn publish_assistant_frame(&self, frame: AssistantFrame) {
        if matches!(frame, AssistantFrame::Chunk { .. }) {
            self.chunk_seen.notify_one();
        }
        self.observed.lock().unwrap().push(Observed::Frame(frame));
    }

    fn report_turn_error(&self, turn: u64, error: &TurnError) {
        self.observed.lock().unwrap().push(Observed::Error {
            turn,
            description: error.to_string(),
        });
    }
}

struct Adapter(Arc<Fixture>);

#[async_trait]
impl ModelAdapter for Adapter {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(Prepared {
            fixture: self.0.clone(),
            route: route.clone(),
        }))
    }
}

struct Prepared {
    fixture: Arc<Fixture>,
    route: ModelRoute,
}

impl PreparedModel for Prepared {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        _signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        self.fixture
            .observed
            .lock()
            .unwrap()
            .push(Observed::ModelRequest(request.messages));
        Ok(self.fixture.streams.lock().unwrap().pop_front().unwrap())
    }
}

#[async_trait]
impl ToolResolver for Adapter {
    async fn resolve(
        &self,
        _position: StepPosition,
        _route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn StepTools>, Failure> {
        if self.0.block_admission {
            self.0.admission_started.notify_one();
            std::future::pending::<()>().await;
        }
        Ok(Box::new(Adapter(self.0.clone())))
    }
}

#[async_trait]
impl StepTools for Adapter {
    fn definitions(&self) -> &[ToolDefinition] {
        &[]
    }

    async fn execute(
        &self,
        call: &ToolRequest,
        signal: &Cancellation,
    ) -> Result<ToolOutcome, Failure> {
        self.0
            .observed
            .lock()
            .unwrap()
            .push(Observed::ToolExecution(call.id.as_str().to_owned()));
        if let Some(failure) = &self.0.fail_tool_execution {
            return Err(failure.clone());
        }
        if self.0.ignore_stop {
            self.0.tool_started.notify_one();
            std::future::pending::<()>().await;
        }
        if self.0.block_tool {
            self.0.tool_started.notify_one();
            signal.cancelled().await;
            self.0.tool_cancelled.notify_one();
            self.0.release_tool.notified().await;
            return Ok(ToolOutcome::Interrupted);
        }
        Ok(ToolOutcome::Success {
            output: json!("tool output"),
            concludes_turn: false,
        })
    }

    async fn dispose(self: Box<Self>) -> Result<(), Failure> {
        self.0.observed.lock().unwrap().push(Observed::ToolDisposal);
        Ok(())
    }
}

impl Fixture {
    fn driver(self: &Arc<Self>) -> Arc<AgentLoop> {
        let adapter = Arc::new(Adapter(self.clone()));
        Arc::new(AgentLoop::new(
            "fixture".into(),
            0,
            self.clone(),
            adapter.clone(),
            adapter,
        ))
    }

    fn driver_with_hooks(self: &Arc<Self>, hooks: Arc<dyn TurnHooks>) -> Arc<AgentLoop> {
        let adapter = Arc::new(Adapter(self.clone()));
        Arc::new(AgentLoop::new_with_hooks(
            "fixture".into(),
            0,
            self.clone(),
            adapter.clone(),
            adapter,
            hooks,
        ))
    }

    fn queue(&self, chunks: impl IntoIterator<IntoIter: Send + 'static, Item = StreamChunk>) {
        self.streams
            .lock()
            .unwrap()
            .push_back(stream::iter(chunks.into_iter().map(Ok)).boxed());
    }
}

fn run(scenario: impl Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(8), scenario)
                .await
                .unwrap();
        });
}

fn input() -> TurnInput {
    TurnInput {
        route: ModelRoute {
            provider: "fixture".into(),
            model: "model".into(),
            reasoning_effort: None,
            max_tokens: None,
        },
        messages: vec![Message {
            role: MessageRole::User,
            content: json!("prompt"),
            id: None,
            source: None,
            name: None,
        }],
    }
}

fn text_delta(text: &str) -> StreamChunk {
    StreamChunk::TextDelta {
        index: 1,
        text: text.into(),
    }
}

fn call_delta(index: u64, id: &str) -> StreamChunk {
    StreamChunk::ToolCallDelta {
        index,
        id: id.into(),
        name: Some("fixture_tool".into()),
        arguments_delta: "{}".into(),
    }
}

fn trace(observed: &[Observed]) -> Vec<&str> {
    observed
        .iter()
        .map(|entry| match entry {
            Observed::Event(event) => event.kind(),
            Observed::Frame(AssistantFrame::Start { .. }) => "stream/start",
            Observed::Frame(AssistantFrame::Chunk { .. }) => "stream/chunk",
            Observed::Frame(AssistantFrame::End { .. }) => "stream/end",
            Observed::ModelRequest(_) => "model/request",
            Observed::ToolExecution(_) => "tool/execute",
            Observed::ToolDisposal => "tools/dispose",
            Observed::Error { .. } => "agent/error",
        })
        .collect()
}

#[test]
fn tool_result_enters_the_next_committed_model_request() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([call_delta(0, "first")]);
        fixture.queue([text_delta("answer")]);
        assert_eq!(
            fixture.driver().run_turn(input()).await.unwrap(),
            TurnEndReason::Completed
        );
        let observed = fixture.observed.lock().unwrap();
        assert_eq!(
            trace(&observed),
            [
                "turn/start",
                "step/start",
                "user/message",
                "request/header",
                "model/request",
                "stream/start",
                "stream/chunk",
                "assistant/message",
                "stream/end",
                "tool/call",
                "tool/execute",
                "tool/result",
                "step/end",
                "tools/dispose",
                "step/start",
                "model/request",
                "stream/start",
                "stream/chunk",
                "assistant/message",
                "stream/end",
                "step/end",
                "tools/dispose",
                "turn/end",
            ]
        );
        assert!(matches!(
            &observed[15],
            Observed::ModelRequest(messages)
                if messages.iter().map(|message| message.message.role).eq([MessageRole::User, MessageRole::Assistant, MessageRole::Tool])
                && messages[2].tool_call_id.as_ref().unwrap().as_str() == "first"
                && messages[2].message.content == json!("tool output")
        ));
        assert!(matches!(&observed[10], Observed::ToolExecution(id) if id == "first"));
        assert!(matches!(
            &observed[19], Observed::Frame(AssistantFrame::End {
                revision: 6, index: 1, outcome: AssistantSettlement::Committed {
                    event_type: AssistantEventType::Message, seq,
                }, ..
            }) if seq.get() == 9
        ));
    });
}

#[test]
fn assistant_message_retains_compact_delta_runs_not_a_second_raw_chunk_log() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([
            text_delta("he"),
            text_delta("llo"),
            StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: None,
            },
        ]);
        assert_eq!(
            fixture.driver().run_turn(input()).await.unwrap(),
            TurnEndReason::Completed
        );
        let observed = fixture.observed.lock().unwrap();
        let message = observed
            .iter()
            .find_map(|entry| match entry {
                Observed::Event(TurnEvent::AssistantMessage(message)) => Some(message),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            message.stream.len(),
            2,
            "same-index deltas must compact into one run plus the finish chunk"
        );
        assert!(matches!(
            &message.stream[0],
            AssistantStreamRecord::TextChunks { texts, dt, .. }
                if texts == &["he".to_owned(), "llo".to_owned()] && dt.len() == 1
        ));
        assert!(matches!(
            &message.stream[1],
            AssistantStreamRecord::Chunk {
                chunk: StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    ..
                },
                ..
            }
        ));
    });
}

#[test]
fn stop_ends_a_turn_whose_tool_ignores_it() {
    run(async {
        let fixture = Arc::new(Fixture {
            ignore_stop: true,
            ..Fixture::default()
        });
        fixture.queue([call_delta(0, "stuck")]);
        let driver = fixture.driver();
        let (source, external) = dsh_core_agent::CancelSource::new();
        let turn = driver.run_turn_with_cancellation(input(), Some(external));
        let stop = async {
            fixture.tool_started.notified().await;
            assert!(source.cancel(CancelCause::User));
        };
        let (reason, ()) = tokio::join!(turn, stop);
        assert_eq!(
            reason.unwrap(),
            TurnEndReason::Aborted {
                reason: CancelCause::User
            }
        );
        let observed = fixture.observed.lock().unwrap();
        let trace = trace(&observed);
        assert!(trace.contains(&"tool/result"), "{trace:?}");
        assert!(trace.ends_with(&["turn/end"]), "{trace:?}");
    });
}

#[test]
fn stop_ends_a_turn_whose_tool_admission_never_finishes() {
    run(async {
        let fixture = Arc::new(Fixture {
            block_admission: true,
            ..Fixture::default()
        });
        fixture.queue([text_delta("must not run")]);
        let driver = fixture.driver();
        let (source, external) = dsh_core_agent::CancelSource::new();
        let turn = driver.run_turn_with_cancellation(input(), Some(external));
        let stop = async {
            fixture.admission_started.notified().await;
            assert!(source.cancel(CancelCause::User));
        };
        let (reason, ()) = tokio::join!(turn, stop);
        assert_eq!(
            reason.unwrap(),
            TurnEndReason::Aborted {
                reason: CancelCause::User
            }
        );
        let observed = fixture.observed.lock().unwrap();
        assert!(
            !observed
                .iter()
                .any(|entry| matches!(entry, Observed::ModelRequest(_)))
        );
    });
}

#[test]
fn externally_cancelled_signal_is_visible_before_turn_admission() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([text_delta("must not run")]);
        let driver = fixture.driver();
        let (source, external) = dsh_core_agent::CancelSource::new();
        assert!(source.cancel(CancelCause::User));

        assert_eq!(
            driver
                .run_turn_with_cancellation(input(), Some(external))
                .await
                .unwrap(),
            TurnEndReason::Aborted {
                reason: CancelCause::User
            }
        );
        let observed = fixture.observed.lock().unwrap();
        assert!(
            !observed
                .iter()
                .any(|entry| matches!(entry, Observed::ModelRequest(_)))
        );
    });
}

#[test]
fn next_step_input_continues_a_completed_turn_without_a_new_turn_boundary() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        let steering = Message {
            role: MessageRole::User,
            content: json!("steering"),
            id: None,
            source: None,
            name: None,
        };
        fixture
            .step_inputs
            .lock()
            .unwrap()
            .push_back(vec![steering]);
        fixture.queue([
            text_delta("first"),
            StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: None,
            },
        ]);
        fixture.queue([
            text_delta("second"),
            StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: None,
            },
        ]);

        assert_eq!(
            fixture.driver().run_turn(input()).await.unwrap(),
            TurnEndReason::Completed
        );
        let observed = fixture.observed.lock().unwrap();
        assert_eq!(
            observed
                .iter()
                .filter(|entry| matches!(entry, Observed::Event(TurnEvent::StepStart(_))))
                .count(),
            2
        );
        assert_eq!(
            observed
                .iter()
                .filter(|entry| matches!(entry, Observed::Event(TurnEvent::TurnStart { .. })))
                .count(),
            1
        );
        assert!(observed.iter().any(|entry| matches!(
            entry,
            Observed::Event(TurnEvent::Input {
                position: StepPosition { turn: 1, step: 2 },
                message,
            }) if message.content == json!("steering")
        )));
    });
}

#[test]
fn cancellation_commits_the_visible_prefix_and_balances_the_turn() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        let pending = stream::iter([Ok(text_delta("partial")), Ok(call_delta(2, "unfinished"))])
            .chain(stream::pending())
            .boxed();
        fixture.streams.lock().unwrap().push_back(pending);
        let driver = fixture.driver();
        let worker = tokio::spawn({
            let driver = driver.clone();
            async move { driver.run_turn(input()).await }
        });
        fixture.chunk_seen.notified().await;
        assert!(driver.cancel(CancelCause::User));
        assert!(!driver.cancel(CancelCause::Parent));
        assert_eq!(
            worker.await.unwrap().unwrap(),
            TurnEndReason::Aborted {
                reason: CancelCause::User
            }
        );

        let observed = fixture.observed.lock().unwrap();
        assert!(observed.iter().any(|entry| matches!(
            entry, Observed::Event(TurnEvent::AssistantMessage(message))
                if message.interrupted && message.blocks == [ContentBlock::Text { text: "partial".into() }]
        )));
        let trace = trace(&observed);
        assert!(trace.ends_with(&[
            "assistant/message",
            "stream/end",
            "step/end",
            "tools/dispose",
            "turn/end"
        ]));
        assert!(!trace.contains(&"tool/execute"));
    });
}

#[test]
fn cancellation_after_call_record_but_before_dispatch_is_known_not_unknown() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([call_delta(0, "recorded"), call_delta(1, "queued")]);
        let driver = fixture.driver();
        *fixture.cancel_on_tool_call.lock().unwrap() = Some(driver.clone());
        assert_eq!(
            driver.run_turn(input()).await.unwrap(),
            TurnEndReason::Aborted {
                reason: CancelCause::User
            }
        );

        let observed = fixture.observed.lock().unwrap();
        assert!(!trace(&observed).contains(&"tool/execute"));
        let recovered: Vec<_> = observed
            .iter()
            .filter_map(|entry| match entry {
                Observed::Event(TurnEvent::ToolResult {
                    call_id,
                    call_seq,
                    result: ToolResult::Error(error),
                    ..
                }) => Some((
                    call_id.as_str(),
                    call_seq.is_some(),
                    error.code.as_deref(),
                    error.content.clone(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            recovered,
            [
                (
                    "recorded",
                    true,
                    Some("ABORTED_BEFORE_DISPATCH"),
                    vec![
                        json!({ "type": "text", "text": "Error: tool call aborted before dispatch" })
                    ]
                ),
                (
                    "queued",
                    true,
                    Some("ABORTED_BEFORE_DISPATCH"),
                    vec![
                        json!({ "type": "text", "text": "Error: tool call aborted before dispatch" })
                    ]
                )
            ]
        );
    });
}

#[test]
fn infrastructure_tool_failure_recovers_unknown_outcomes_and_reports_the_turn_error() {
    run(async {
        let fixture = Arc::new(Fixture {
            fail_tool_execution: Some(Failure::new("EXECUTOR_INFRA", "executor exploded")),
            ..Fixture::default()
        });
        fixture.queue([call_delta(0, "started"), call_delta(1, "queued")]);
        let result = fixture.driver().run_turn(input()).await;
        assert!(matches!(
            result,
            Err(TurnError::Work {
                stage: WorkStage::ToolExecution,
                failure,
                ..
            }) if failure.code == "EXECUTOR_INFRA"
        ));

        let observed = fixture.observed.lock().unwrap();
        let recovered: Vec<_> = observed
            .iter()
            .filter_map(|entry| match entry {
                Observed::Event(TurnEvent::ToolResult {
                    call_id,
                    call_seq,
                    result: ToolResult::Error(error),
                    ..
                }) => Some((call_id.as_str(), call_seq.is_some(), error.code.as_deref())),
                _ => None,
            })
            .collect();
        assert_eq!(
            recovered,
            [
                ("started", true, Some("TOOL_OUTCOME_UNKNOWN")),
                ("queued", false, Some("TOOL_NOT_STARTED"))
            ]
        );
        assert!(matches!(
            observed.iter().rev().find_map(|entry| match entry {
                Observed::Event(TurnEvent::TurnEnd { reason, .. }) => Some(reason),
                _ => None,
            }),
            Some(TurnEndReason::Error { error }) if error.code == "EXECUTOR_INFRA"
        ));
        assert!(matches!(
            observed.last(),
            Some(Observed::Error { turn: 1, description })
                if description.contains("EXECUTOR_INFRA") && description.contains("executor exploded")
        ));
    });
}

#[test]
fn disposal_stops_admission_and_drains_a_detached_tool_with_both_disposers_waiting() {
    run(async {
        let fixture = Arc::new(Fixture {
            block_tool: true,
            ..Fixture::default()
        });
        fixture.queue([call_delta(0, "started"), call_delta(1, "queued")]);
        let driver = fixture.driver();
        let waiter = tokio::spawn({
            let driver = driver.clone();
            async move { driver.run_turn(input()).await }
        });
        fixture.tool_started.notified().await;
        assert!(matches!(
            driver.run_turn(input()).await,
            Err(TurnError::Busy)
        ));
        waiter.abort();
        assert!(waiter.await.unwrap_err().is_cancelled());

        let mut first = Box::pin(driver.dispose());
        let mut second = Box::pin(driver.dispose());
        assert!(dsh_prelude::futures::poll!(first.as_mut()).is_pending());
        assert!(dsh_prelude::futures::poll!(second.as_mut()).is_pending());
        fixture.tool_cancelled.notified().await;
        assert!(matches!(
            driver.run_turn(input()).await,
            Err(TurnError::Closed)
        ));
        fixture.release_tool.notify_one();
        tokio::join!(first, second);

        let observed = fixture.observed.lock().unwrap();
        assert!(trace(&observed).ends_with(&[
            "tool/call",
            "tool/execute",
            "tool/result",
            "tool/call",
            "tool/result",
            "step/end",
            "tools/dispose",
            "turn/end",
        ]));
        let recovered: Vec<_> = observed
            .iter()
            .filter_map(|entry| match entry {
                Observed::Event(TurnEvent::ToolResult {
                    call_id,
                    call_seq,
                    result: ToolResult::Error(error),
                    ..
                }) => Some((call_id.as_str(), call_seq.is_some(), error.code.as_deref())),
                _ => None,
            })
            .collect();
        assert_eq!(
            recovered,
            [
                ("started", true, Some("TOOL_OUTCOME_UNKNOWN")),
                ("queued", true, Some("ABORTED_BEFORE_DISPATCH"))
            ]
        );
        assert!(matches!(
            observed.last(),
            Some(Observed::Event(TurnEvent::TurnEnd {
                reason: TurnEndReason::Aborted {
                    reason: CancelCause::Disposed
                },
                ..
            }))
        ));
    });
}

#[test]
fn provider_failure_and_rejected_settlement_keep_both_errors_and_abandon_the_stream() {
    run(async {
        let fixture = Arc::new(Fixture {
            fail_event: Some("assistant/attempt"),
            ..Fixture::default()
        });
        fixture.queue([StreamChunk::Finish {
            reason: FinishReason::Error {
                failure: Failure::new("PROVIDER_FAILURE", "injected provider error"),
            },
            replay_state: None,
        }]);
        let driver = fixture.driver();
        let result = driver.run_turn(input()).await;
        assert!(
            matches!(result, Err(TurnError::Settlement { primary, settlement })
                if matches!(primary.as_ref(), TurnError::Work { failure, .. } if failure.code == "PROVIDER_FAILURE")
                && matches!(settlement.as_ref(), TurnError::Session { operation: "assistant/attempt", .. })
            )
        );
        let observed = fixture.observed.lock().unwrap();
        assert!(trace(&observed).ends_with(&[
            "stream/chunk",
            "stream/end",
            "step/end",
            "tools/dispose",
            "turn/end",
            "agent/error"
        ]));
        assert!(observed.iter().any(|entry| matches!(
            entry,
            Observed::Frame(AssistantFrame::End {
                index: 1,
                outcome: AssistantSettlement::Abandoned,
                ..
            })
        )));
        assert!(
            matches!(observed.last(), Some(Observed::Error { turn: 1, description })
                if description.contains("PROVIDER_FAILURE") && description.contains("WRITE_FAILED")
            )
        );
    });
}

/// One failed inbox claim must end its turn with an error, not the session.
#[test]
fn a_failed_claim_ends_the_turn_and_the_next_turn_runs() {
    run(async {
        let fixture = Arc::new(Fixture {
            fail_claim: AtomicUsize::new(2),
            ..Fixture::default()
        });
        fixture.queue([call_delta(0, "first")]);
        fixture.queue([text_delta("answer")]);
        let driver = fixture.driver();
        assert!(matches!(
            driver.run_turn(input()).await,
            Err(TurnError::Session { operation: "claim step input", .. })
        ));
        assert!(trace(&fixture.observed.lock().unwrap()).ends_with(&[
            "tool/result",
            "step/end",
            "tools/dispose",
            "turn/end",
            "agent/error"
        ]));
        assert_eq!(
            driver.run_turn(input()).await.unwrap(),
            TurnEndReason::Completed
        );
        let observed = fixture.observed.lock().unwrap();
        let ends: Vec<_> = observed
            .iter()
            .filter_map(|entry| match entry {
                Observed::Event(TurnEvent::TurnEnd { turn, reason }) => Some((*turn, reason)),
                _ => None,
            })
            .collect();
        assert!(matches!(
            ends.as_slice(),
            [(1, TurnEndReason::Error { error }), (2, TurnEndReason::Completed)]
                if error.code == "CLAIM_FAILED"
        ));
    });
}

#[test]
fn max_tokens_omits_tool_calls_and_prunes_aligned_replay_metadata() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([
            call_delta(0, "partial"),
            text_delta("answer"),
            StreamChunk::Finish {
                reason: FinishReason::MaxTokens { max_tokens: None },
                replay_state: Some(ReplayState {
                    response: json!("provider"),
                    blocks: Some(vec![json!(0), json!(1)]),
                }),
            },
        ]);
        assert_eq!(
            fixture.driver().run_turn(input()).await.unwrap(),
            TurnEndReason::MaxTokens
        );
        let observed = fixture.observed.lock().unwrap();
        assert!(!trace(&observed).contains(&"tool/execute"));
        assert!(observed.iter().any(|entry| matches!(
            entry, Observed::Event(TurnEvent::AssistantMessage(message))
                if message.blocks == [ContentBlock::Text { text: "answer".into() }]
                && message.replay_state.as_ref().unwrap().blocks == Some(vec![json!(1)])
        )));
    });
}

struct RejectHooks;

#[async_trait]
impl TurnHooks for RejectHooks {
    async fn pre_step(
        &self,
        _input: PreStepHookInput,
        _fallback_messages: Vec<Message>,
    ) -> Result<PreStepDecision, Failure> {
        Ok(PreStepDecision::Reject)
    }
}

#[test]
fn pre_step_rejection_blocks_before_step_or_model_request() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([StreamChunk::Finish {
            reason: FinishReason::Stop,
            replay_state: None,
        }]);
        let driver = fixture.driver_with_hooks(Arc::new(RejectHooks));
        let result = driver.run_turn(input()).await.unwrap();
        assert_eq!(result, TurnEndReason::Blocked);
        let observed = fixture.observed.lock().unwrap();
        assert!(!observed.iter().any(|entry| matches!(
            entry,
            Observed::Event(TurnEvent::StepStart(_)) | Observed::ModelRequest(_)
        )));
        assert!(
            observed
                .iter()
                .any(|entry| matches!(entry, Observed::ToolDisposal))
        );
    });
}

struct RetryOnceHooks {
    calls: AtomicUsize,
}

#[async_trait]
impl TurnHooks for RetryOnceHooks {
    async fn request_error(
        &self,
        _input: RequestErrorHookInput,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Ok(Some(RequestErrorAction::Retry))
        } else {
            Ok(None)
        }
    }
}

#[test]
fn request_error_retry_reprepares_without_duplicating_step_input() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        fixture.queue([StreamChunk::Finish {
            reason: FinishReason::Error {
                failure: Failure::new("SERVER", "temporary"),
            },
            replay_state: None,
        }]);
        fixture.queue([StreamChunk::Finish {
            reason: FinishReason::Stop,
            replay_state: None,
        }]);
        let driver = fixture.driver_with_hooks(Arc::new(RetryOnceHooks {
            calls: AtomicUsize::new(0),
        }));
        let result = driver.run_turn(input()).await.unwrap();
        assert_eq!(result, TurnEndReason::Completed);
        let observed = fixture.observed.lock().unwrap();
        assert_eq!(
            observed
                .iter()
                .filter(|entry| matches!(entry, Observed::ModelRequest(_)))
                .count(),
            2
        );
        assert_eq!(
            observed
                .iter()
                .filter(|entry| matches!(entry, Observed::Event(TurnEvent::Input { .. })))
                .count(),
            1
        );
        assert!(
            observed
                .iter()
                .any(|entry| matches!(entry, Observed::Event(TurnEvent::AssistantAttempt { .. })))
        );
    });
}

/// What a plugin around the model call throws ends the turn at once.
#[test]
fn an_error_a_plugin_threw_is_not_retried() {
    run(async {
        let fixture = Arc::new(Fixture::default());
        let mut failure = Failure::new("RATE_LIMIT", "slow down");
        failure.provider.thrown = Some("thrown-1".to_owned());
        fixture.streams.lock().unwrap().push_back(stream::iter([Err(failure)]).boxed());
        let hooks = Arc::new(RetryOnceHooks { calls: AtomicUsize::new(0) });
        let error = fixture.driver_with_hooks(hooks.clone()).run_turn(input()).await.unwrap_err();
        assert!(error.to_string().contains("slow down"), "{error}");
        assert_eq!(hooks.calls.load(Ordering::SeqCst), 0);
        let observed = fixture.observed.lock().unwrap();
        let end = observed.iter().find_map(|entry| match entry {
            Observed::Event(TurnEvent::TurnEnd { reason, .. }) => Some(dsh_prelude::serde_json::to_value(reason).unwrap()),
            _ => None,
        });
        let error = json!({ "code": "RATE_LIMIT", "message": "slow down" });
        assert_eq!(end, Some(json!({ "kind": "error", "error": error })));
    });
}

/// Sends a cut reply again as often as it was told to, and records when.
struct ResendHooks {
    fixture: Arc<Fixture>,
    allowed: AtomicUsize,
    events_before_resend: Mutex<Vec<Option<&'static str>>>,
}

#[async_trait]
impl TurnHooks for ResendHooks {
    async fn resend_cut_reply(&self, _input: CutReplyHookInput) -> bool {
        self.allowed.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1)).is_ok()
    }

    async fn before_resend(&self, _input: CutReplyHookInput) {
        let observed = self.fixture.observed.lock().unwrap();
        let last = observed.iter().rev().find_map(|entry| match entry {
            Observed::Event(event) => Some(event.kind()),
            _ => None,
        });
        self.events_before_resend.lock().unwrap().push(last);
    }
}

fn cut_at(max_tokens: Option<u64>) -> [StreamChunk; 2] {
    [
        text_delta("half an ans"),
        StreamChunk::Finish { reason: FinishReason::MaxTokens { max_tokens }, replay_state: None },
    ]
}

/// The turn's end, the replies kept, the attempts discarded and what was logged before each resend.
async fn cut_reply_turn(
    allowed: usize,
    replies: Vec<Vec<StreamChunk>>,
) -> (TurnEndReason, Vec<Value>, usize, Vec<Option<&'static str>>) {
    let fixture = Arc::new(Fixture::default());
    replies.into_iter().for_each(|reply| fixture.queue(reply));
    let hooks = Arc::new(ResendHooks {
        fixture: fixture.clone(),
        allowed: AtomicUsize::new(allowed),
        events_before_resend: Mutex::default(),
    });
    let end = fixture.driver_with_hooks(hooks.clone()).run_turn(input()).await.unwrap();
    let observed = fixture.observed.lock().unwrap();
    let kept = observed
        .iter()
        .filter_map(|entry| match entry {
            Observed::Event(TurnEvent::AssistantMessage(message)) => Some(json!(message.blocks)),
            _ => None,
        })
        .collect();
    let discarded = trace(&observed).iter().filter(|kind| **kind == "assistant/attempt").count();
    let before = hooks.events_before_resend.lock().unwrap().clone();
    (end, kept, discarded, before)
}

#[test]
fn a_reply_cut_at_a_lowered_limit_is_discarded_and_asked_for_again() {
    run(async {
        let whole = vec![
            text_delta("a whole answer"),
            StreamChunk::Finish { reason: FinishReason::Stop, replay_state: None },
        ];
        let half = json!([{ "type": "text", "text": "half an ans" }]);
        let (end, kept, discarded, before) = cut_reply_turn(1, vec![cut_at(Some(1_494)).into(), whole]).await;
        assert_eq!(end, TurnEndReason::Completed);
        assert_eq!(kept, [json!([{ "type": "text", "text": "a whole answer" }])]);
        assert_eq!((discarded, before), (1, vec![Some("assistant/attempt")]));

        // Cut again with no resend left: the second reply stays.
        let twice = vec![cut_at(Some(1_494)).into(), cut_at(Some(1_494)).into()];
        let (end, kept, discarded, _) = cut_reply_turn(1, twice).await;
        assert_eq!((end, kept, discarded), (TurnEndReason::MaxTokens, vec![half.clone()], 1));

        // The configured limit is the person's own choice: nothing is asked again.
        let (end, kept, discarded, before) = cut_reply_turn(1, vec![cut_at(None).into()]).await;
        assert_eq!((end, kept, discarded), (TurnEndReason::MaxTokens, vec![half], 0));
        assert!(before.is_empty());
    });
}

#[test]
fn a_lowered_limit_travels_with_the_finish_reason() {
    let wire = json!({ "kind": "max-tokens", "maxTokens": 1494 });
    let reason: FinishReason = dsh_prelude::serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(reason, FinishReason::MaxTokens { max_tokens: Some(1_494) });
    assert_eq!(json!(reason), wire);
    assert_eq!(json!(FinishReason::MaxTokens { max_tokens: None }), json!({ "kind": "max-tokens" }));
}

/// Asks for the first finished request again, and remembers every reason.
#[derive(Default)]
struct ResendFirstHooks {
    reasons: Mutex<Vec<FinishReason>>,
    prepared: Arc<AtomicUsize>,
}

#[async_trait]
impl TurnHooks for ResendFirstHooks {
    async fn request_finish(
        &self,
        input: RequestFinishHookInput,
    ) -> Result<Option<RequestFinishRetry>, Failure> {
        let mut reasons = self.reasons.lock().unwrap();
        reasons.push(input.reason);
        let prepared = self.prepared.clone();
        Ok((reasons.len() == 1).then(|| RequestFinishRetry {
            before_resend: Some(Box::new(move |send| {
                Box::pin(async move {
                    if send {
                        prepared.fetch_add(1, Ordering::SeqCst);
                    }
                    Ok(())
                })
            })),
        }))
    }
}

#[test]
fn every_finished_request_is_told_and_can_be_sent_again() {
    run(async {
        for first in [
            FinishReason::Stop,
            FinishReason::Error {
                failure: Failure::new("SERVER", "temporary"),
            },
        ] {
            let fixture = Arc::new(Fixture::default());
            fixture.queue([StreamChunk::Finish {
                reason: first.clone(),
                replay_state: None,
            }]);
            fixture.queue([StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: None,
            }]);
            let hooks = Arc::new(ResendFirstHooks::default());
            let driver = fixture.driver_with_hooks(hooks.clone());
            let result = driver.run_turn(input()).await.unwrap();
            assert_eq!(result, TurnEndReason::Completed);
            assert_eq!(*hooks.reasons.lock().unwrap(), [first, FinishReason::Stop]);
            assert_eq!(hooks.prepared.load(Ordering::SeqCst), 1);
        }
    });
}
