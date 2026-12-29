use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_api_session_controller::units::u002::{
    agent_program::{AgentProgram, ProgramChat},
    composer::{
        AgentTurnComposer, TurnCompositionServices, TurnStoppingListener, canonical_loop_message,
    },
};
use dsh_core::session_header::{SessionHeader, SessionOrigin};
use dsh_core_agent::{Agent, CancelCause, UserMessage, units::u031b::AgentOptions};
use dsh_core_agent_loop::{
    Cancellation, ContentBlock, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute,
    ModelStream, PreparedModel, ReplayState, StreamChunk, ToolOutcome, ToolRequest,
    TurnStoppingHookInput,
};
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_system_prompt::units::u042a::{PromptSection, SystemPrompt};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{DefineToolOptions, define_tool};
use dsh_prelude::async_trait;
use dsh_prelude::futures::stream;
use dsh_prelude::serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};

const NOTE: &str = "progress-reminder";
const CONTINUE: &str = "progress-continuation";
const COMMENTARY: &[Option<&str>] = &[Some("commentary")];
const FINAL: &[Option<&str>] = &[Some("final_answer")];

type Phases = &'static [(u64, &'static [Option<&'static str>])];

#[derive(Clone)]
struct Script {
    /// Each entry before the last produces a tool call. The last ends the turn.
    replies: &'static [&'static str],
    /// Overrides a step with a no-tool reply carrying the listed text phases.
    phases: Phases,
    retry_at: Option<u64>,
    seen: Arc<Mutex<Vec<Seen>>>,
}

struct Seen {
    step: u64,
    messages: Vec<Value>,
}

impl Seen {
    fn note(&self) -> Option<&str> {
        let last = self.messages.last()?;
        (last["source"]["kind"] == NOTE).then(|| last["content"][0]["text"].as_str().unwrap())
    }
}

struct Prepared {
    route: ModelRoute,
    script: Script,
}

#[async_trait]
impl ModelAdapter for Script {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(Prepared {
            route: route.clone(),
            script: self.clone(),
        }))
    }
}

struct Program(Script);

impl AgentProgram for Program {
    fn provider(&self) -> &str {
        "fixture-program"
    }

    fn open(&self, _: &Arc<Agent>) -> Arc<dyn ProgramChat> {
        Arc::new(self.0.clone())
    }
}

#[async_trait]
impl ProgramChat for Script {
    async fn run(&self, _: &ToolRequest, _: &Cancellation) -> ToolOutcome {
        ToolOutcome::Success {
            output: json!("program tool result"),
            concludes_turn: false,
        }
    }
}

impl PreparedModel for Prepared {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn system_prompt_in_history(&self) -> bool {
        true
    }

    fn retry_policy(&self) -> Option<Value> {
        Some(json!({"mode":"normal", "maxRetries":1,
            "backoff":{"initialDelayMs":1,"maxDelayMs":1,"jitterRatio":0}}))
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        _: Cancellation,
    ) -> Result<ModelStream, Failure> {
        let step = request.position.step;
        let mut seen = self.script.seen.lock().unwrap();
        let retry =
            self.script.retry_at == Some(step) && !seen.iter().any(|call| call.step == step);
        seen.push(Seen {
            step,
            messages: request
                .messages
                .iter()
                .map(|message| canonical_loop_message(&message.message))
                .collect(),
        });
        drop(seen);
        if retry {
            return Ok(Box::pin(stream::iter([Err(Failure::new(
                "RATE_LIMIT",
                "fixture retry",
            ))])));
        }
        let index = step as usize - 1;
        let text = self.script.replies[index];
        let mut chunks = vec![Ok(StreamChunk::ReasoningDelta {
            index: 0,
            text: "not a progress update".into(),
        })];
        if let Some((_, phases)) = self.script.phases.iter().find(|(at, _)| *at == step) {
            let mut blocks = vec![Value::Null]; // The reasoning block is not spoken text.
            for (index, phase) in phases.iter().enumerate() {
                chunks.push(Ok(StreamChunk::TextDelta {
                    index: index as u64 + 1,
                    text: text.into(),
                }));
                blocks.push(match phase {
                    Some(phase) => json!({"type":"text","phase":phase}),
                    None => json!({"type":"text"}),
                });
            }
            chunks.push(Ok(StreamChunk::Finish {
                reason: FinishReason::Stop,
                replay_state: Some(ReplayState {
                    response: json!({"kind":"openai-codex","version":1}),
                    blocks: Some(blocks),
                }),
            }));
            return Ok(Box::pin(stream::iter(chunks)));
        }
        if !text.is_empty() {
            chunks.push(Ok(StreamChunk::TextDelta {
                index: 1,
                text: text.into(),
            }));
        }
        let reason = if index + 1 == self.script.replies.len() {
            FinishReason::Stop
        } else {
            chunks.push(Ok(StreamChunk::BlockEnd {
                index: 2,
                block: ContentBlock::ToolCall(ToolRequest {
                    id: format!("call-{step}").into(),
                    name: "fixture_step".into(),
                    arguments: "{}".into(),
                }),
            }));
            FinishReason::ToolCalls
        };
        chunks.push(Ok(StreamChunk::Finish {
            reason,
            replay_state: None,
        }));
        Ok(Box::pin(stream::iter(chunks)))
    }
}

fn fixture_tool(
    action: impl Fn() + Send + Sync + 'static,
) -> Arc<dsh_core_tools::units::u022b::ToolDefinition> {
    Arc::new(
        define_tool(DefineToolOptions {
            name: "fixture_step".into(),
            description: "Synthetic tool used for progress fixtures".into(),
            parameters: json!({}),
            output_schema: json!({"type":"string"}),
            render: Arc::new(|_, value| {
                Ok(vec![
                    dsh_core_tools::units::u022b::ContentBlock::text_block(
                        value.as_str().unwrap().to_owned(),
                    ),
                ])
            }),
            execute: Arc::new(move |_, _| {
                action();
                Box::pin(async { Ok(json!("tool result")) })
            }),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            project_content: None,
            finalize_content: None,
            present_call: None,
            present_result: None,
        })
        .unwrap(),
    )
}

async fn run(agent: &Agent, composer: &AgentTurnComposer) {
    agent
        .followup(UserMessage::new_text("start", "user"))
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), agent.when_idle())
        .await
        .unwrap();
    assert_eq!(composer.last_error(), None);
    assert_eq!(agent.events().last().unwrap().kind, "turn/end");
}

#[tokio::test]
async fn silence_adds_only_a_logged_suffix_and_retries_do_not_duplicate_it() {
    static REPLIES: [&str; 17] = [" "; 17];
    for (provider, model) in [
        ("openai-codex", "gpt-6.2-fixture"),
        ("deepseek", "deepseek-fixture"),
    ] {
        let header = SessionHeader::new(format!("progress-{provider}").into(), 1);
        let agent = Agent::compose(
            LiveSession::new(header, Vec::new()).unwrap(),
            AgentOptions {
                provider: Some(provider.into()),
                model: Some(model.into()),
                ..Default::default()
            },
        )
        .unwrap();
        let script = Script {
            replies: &REPLIES,
            phases: &[],
            retry_at: Some(3),
            seen: Arc::default(),
        };
        let tools = Arc::new(ToolRegistry::new());
        let _tool = tools.register(fixture_tool(|| {})).unwrap();
        let prompt = Arc::new(SystemPrompt::new());
        let _section = prompt
            .section_until_disposed(
                None,
                PromptSection::static_text(
                    "behavior:progress-updates",
                    100,
                    "Write progress updates.",
                ),
            )
            .unwrap();
        let composer = AgentTurnComposer::install(
            agent.clone(),
            TurnCompositionServices::new(Arc::new(script.clone()), tools)
                .with_system_prompt(prompt),
        );
        run(&agent, &composer).await;

        let seen = script.seen.lock().unwrap();
        assert_eq!(
            seen.iter()
                .filter_map(|call| call.note().map(|_| call.step))
                .collect::<Vec<_>>(),
            [3, 3, 6, 9, 17]
        );
        assert!(seen[2].note().unwrap().contains("for 2 replies"));
        assert!(
            seen.iter()
                .find(|call| call.step == 6)
                .unwrap()
                .note()
                .unwrap()
                .contains("last reminder")
        );
        assert_eq!(
            seen[2].messages, seen[3].messages,
            "retry sends the same history"
        );
        for (earlier, later) in seen.iter().zip(seen.iter().skip(1)) {
            assert!(
                later.messages.starts_with(&earlier.messages),
                "{provider} changed messages before step {}",
                later.step
            );
        }
        drop(seen);
        let events = agent.events();
        let notes: Vec<_> = events
            .iter()
            .filter(|event| event.kind == "user/message" && event.data["source"]["kind"] == NOTE)
            .collect();
        assert_eq!(notes.len(), 4);
        assert!(notes.iter().all(|event| {
            event.data["content"][0]["text"]
                .as_str()
                .unwrap()
                .starts_with("<system-reminder>\n")
        }));
        assert!(
            !agent.inbox_state().has_pending(),
            "no reminder in either lane"
        );
    }
}

fn test_agent(header: SessionHeader, provider: &str) -> Arc<Agent> {
    Agent::compose(
        LiveSession::new(header, Vec::new()).unwrap(),
        AgentOptions {
            provider: Some(provider.into()),
            model: Some("fixture".into()),
            ..Default::default()
        },
    )
    .unwrap()
}

fn prompt() -> (
    Arc<SystemPrompt>,
    dsh_core_system_prompt::units::u042a::RegistrationDisposer,
) {
    let prompt = Arc::new(SystemPrompt::new());
    let section = prompt
        .section_until_disposed(
            None,
            PromptSection::static_text("behavior:progress-updates", 100, "Write progress updates."),
        )
        .unwrap();
    (prompt, section)
}

#[tokio::test]
async fn reminder_waits_for_one_silent_reply_to_running_user_steering() {
    let agent = test_agent(SessionHeader::new("steer".into(), 1), "fixture");
    let weak = Arc::downgrade(&agent);
    let tools = Arc::new(ToolRegistry::new());
    let calls = AtomicUsize::new(0);
    let _tool = tools
        .register(fixture_tool(move || {
            if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                weak.upgrade()
                    .unwrap()
                    .steer(UserMessage::new_text(
                        "Please check the second file",
                        "user",
                    ))
                    .unwrap();
            }
        }))
        .unwrap();
    let (prompt, _section) = prompt();
    let script = Script {
        replies: &["I started", " ", "Done"],
        phases: &[],
        retry_at: None,
        seen: Arc::default(),
    };
    let composer = AgentTurnComposer::install(
        agent.clone(),
        TurnCompositionServices::new(Arc::new(script.clone()), tools).with_system_prompt(prompt),
    );
    run(&agent, &composer).await;
    let seen = script.seen.lock().unwrap();
    assert!(seen[0].note().is_none() && seen[1].note().is_none());
    assert_eq!(
        seen[1].messages.last().unwrap()["content"][0]["text"],
        "Please check the second file"
    );
    let note = seen[2].note().unwrap();
    assert!(
        note.contains("for 1 reply") && note.contains("waiting for an answer to their message")
    );
}

#[tokio::test]
async fn progress_reminders_skip_excluded_and_ended_turns() {
    for case in [
        "worker", "chat", "minimal", "program", "disabled", "stop", "final",
    ] {
        let mut header = SessionHeader::new(case.into(), 1);
        if case == "worker" {
            header.origin = Some(SessionOrigin::Subagent);
            header.parent_session = Some("parent".into());
        } else if matches!(case, "chat" | "minimal") {
            header.agent_preset = Some(case.into());
        }
        let provider = if case == "program" {
            "fixture-program"
        } else {
            "fixture"
        };
        let agent = test_agent(header, provider);
        let (prompt, section) = prompt();
        let weak = Arc::downgrade(&agent);
        let enabled = section.clone();
        let calls = AtomicUsize::new(0);
        let tools = Arc::new(ToolRegistry::new());
        let _tool = tools
            .register(fixture_tool(move || {
                if calls.fetch_add(1, Ordering::Relaxed) == 1 {
                    match case {
                        "stop" => weak
                            .upgrade()
                            .unwrap()
                            .cancel(CancelCause::User, false)
                            .unwrap(),
                        "disabled" => {
                            enabled.dispose();
                        }
                        _ => {}
                    }
                }
            }))
            .unwrap();
        // The final-only case still has two silent replies, but its last one
        // has no tool call. Stop interrupts the second tool before step three.
        let replies: &[&str] = if case == "final" {
            &["", " "]
        } else {
            &["", " ", "", "Done"]
        };
        let script = Script {
            replies,
            phases: &[],
            retry_at: None,
            seen: Arc::default(),
        };
        let mut services = TurnCompositionServices::new(Arc::new(script.clone()), tools)
            .with_system_prompt(prompt);
        if case == "program" {
            services = services.with_agent_program(Arc::new(Program(script.clone())));
        }
        let composer = AgentTurnComposer::install(agent.clone(), services);
        run(&agent, &composer).await;
        let seen = script.seen.lock().unwrap();
        assert_eq!(
            seen.len(),
            if matches!(case, "stop" | "final") {
                2
            } else {
                4
            },
            "{case}"
        );
        assert!(
            agent
                .events()
                .iter()
                .all(|event| event.data["source"]["kind"] != NOTE),
            "{case}"
        );
    }
}

#[derive(Default)]
struct CountStops(AtomicUsize);

#[async_trait]
impl TurnStoppingListener for CountStops {
    async fn call(&self, _: TurnStoppingHookInput) -> Result<(), Failure> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

#[tokio::test]
async fn commentary_only_continues_twice_before_running_finalizers() {
    let agent = test_agent(
        SessionHeader::new("commentary-loop".into(), 1),
        "openai-codex",
    );
    let (prompt, _section) = prompt();
    let script = Script {
        replies: &[
            "I checked the input",
            "I found the next step",
            "I am still narrating",
            "Unexpected step",
        ],
        phases: &[(1, COMMENTARY), (2, COMMENTARY), (3, COMMENTARY)],
        retry_at: None,
        seen: Arc::default(),
    };
    let services =
        TurnCompositionServices::new(Arc::new(script.clone()), Arc::new(ToolRegistry::new()))
            .with_system_prompt(prompt);
    let composer = AgentTurnComposer::install(agent.clone(), services);
    let stops = Arc::new(CountStops::default());
    let _finalizer = composer
        .hooks()
        .register_turn_stopping(Some(agent.scope_key()), stops.clone());
    run(&agent, &composer).await;
    let seen = script.seen.lock().unwrap();
    assert_eq!(
        seen.iter().map(|request| request.step).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    for pair in seen.windows(2) {
        let note = pair[1].messages.last().unwrap();
        assert_eq!(note["source"]["kind"], CONTINUE);
        assert!(
            note["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("go on with the work")
        );
        assert!(pair[1].messages.starts_with(&pair[0].messages));
    }
    let events = agent.events();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == "turn/start")
            .count(),
        1
    );
    assert_eq!(events.iter().filter(|event| event.kind == "user/message" && event.data["source"]["kind"] == CONTINUE).count(), 2);
    assert_eq!(
        stops.0.load(Ordering::Relaxed),
        1,
        "only the real end reaches a finalizer"
    );
    assert!(!agent.inbox_state().has_pending());
}

#[tokio::test]
async fn final_unmarked_and_empty_text_finish_without_a_continuation() {
    const CASES: &[(&str, &[&str], Phases)] = &[
        ("final", &["Done"], &[(1, FINAL)]),
        ("unmarked", &["Done"], &[(1, &[None])]),
        ("mixed-final", &["Done"], &[(1, &[Some("commentary"), Some("final_answer")])]),
        ("mixed-unmarked", &["Done"], &[(1, &[Some("commentary"), None])]),
        ("whitespace", &[" \n"], &[(1, COMMENTARY)]),
    ];
    for &(name, replies, phases) in CASES {
        let agent = test_agent(SessionHeader::new(name.into(), 1), "openai-codex");
        let (prompt, _section) = prompt();
        let script = Script { replies, phases, retry_at: None, seen: Arc::default() };
        let composer = AgentTurnComposer::install(agent.clone(),
            TurnCompositionServices::new(Arc::new(script.clone()), Arc::new(ToolRegistry::new())).with_system_prompt(prompt));
        run(&agent, &composer).await;
        assert_eq!(script.seen.lock().unwrap().len(), 1, "{name}");
        assert!(agent.events().iter().all(|event| event.data["source"]["kind"] != CONTINUE));
        assert!(!agent.inbox_state().has_pending(), "{name}");
    }
}

#[tokio::test]
async fn tool_call_renews_the_budget_and_old_continuation_input_does_not_cross_turns() {
    let agent = test_agent(SessionHeader::new("commentary-tool-reset".into(), 1), "openai-codex");
    let (prompt, _section) = prompt();
    // A non-waking splice can survive a crash before the note enters a step.
    let mut stale = UserMessage::new_text("stale note", CONTINUE).into_value();
    stale["source"]["turn"] = 0.into();
    agent.inject(UserMessage::from_value(stale).unwrap()).unwrap();
    let script = Script {
        replies: &["Checking the input", "Next I will read", "Reading now", "The read is done", "Wrapping up", "Done"],
        phases: &[(1, COMMENTARY), (2, &[Some("commentary"), Some("commentary")]), (4, COMMENTARY), (5, COMMENTARY), (6, FINAL)],
        retry_at: None,
        seen: Arc::default(),
    };
    let tools = Arc::new(ToolRegistry::new());
    let _tool = tools.register(fixture_tool(|| {})).unwrap();
    let composer = AgentTurnComposer::install(agent.clone(),
        TurnCompositionServices::new(Arc::new(script.clone()), tools).with_system_prompt(prompt));
    run(&agent, &composer).await;
    let seen = script.seen.lock().unwrap();
    assert_eq!(seen.len(), 6);
    assert_eq!(seen.iter().filter(|call| call.messages.last().unwrap()["source"]["kind"] == CONTINUE)
        .map(|call| call.step).collect::<Vec<_>>(), [2, 3, 5, 6]);
    assert!(seen.iter().flat_map(|call| &call.messages).all(|msg| msg["content"][0]["text"] != "stale note"));
    assert!(!agent.inbox_state().has_pending());
}

#[tokio::test]
async fn stopping_after_the_continuation_is_queued_leaves_human_input_only() {
    let agent = test_agent(SessionHeader::new("commentary-stop".into(), 1), "openai-codex");
    let (prompt, _section) = prompt();
    let script = Script { replies: &["I will check one more thing", "Unexpected step"],
        phases: &[(1, COMMENTARY)], retry_at: None, seen: Arc::default() };
    let composer = AgentTurnComposer::install(agent.clone(),
        TurnCompositionServices::new(Arc::new(script.clone()), Arc::new(ToolRegistry::new())).with_system_prompt(prompt));
    let called = Arc::new(AtomicUsize::new(0));
    let stopped = called.clone();
    let cancel = Arc::downgrade(&agent);
    let session = agent.session();
    let subscription = session.observe(Arc::new(move |event| {
        if event.kind == "agent/inbox/spliced" && event.data["inserted"].as_array().is_some_and(|inserted| {
            inserted.iter().any(|message| message["source"]["kind"] == CONTINUE)
        }) && stopped.fetch_add(1, Ordering::Relaxed) == 0 {
            cancel.upgrade().unwrap().cancel(CancelCause::User, true).unwrap();
        }
    }));
    // An ordinary queued message must not be removed by Stop's cleanup.
    agent.send(UserMessage::new_text("start", "user"), dsh_core_agent::InboxTarget::NextTurn, false).unwrap();
    agent.send(UserMessage::new_text("keep me", "user"), dsh_core_agent::InboxTarget::NextTurn, false).unwrap();
    composer.wake();
    tokio::time::timeout(Duration::from_secs(10), agent.when_idle()).await.unwrap();
    session.unobserve(subscription);
    assert!(called.load(Ordering::Relaxed) > 0);
    assert_eq!(script.seen.lock().unwrap().len(), 1);
    let inbox = agent.inbox_state();
    assert!(inbox.next_step.is_empty());
    assert_eq!(inbox.next_turn.len(), 1);
    assert_eq!(inbox.next_turn[0].as_value()["content"][0]["text"], "keep me");
    assert_eq!(agent.events().last().unwrap().data["reason"]["kind"], "aborted");
}
