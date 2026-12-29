use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_api_session_controller::units::u002::{
    agent_program::{AgentProgram, ProgramChat},
    composer::{AgentTurnComposer, TurnCompositionServices, canonical_loop_message},
};
use dsh_core::session_header::{SessionHeader, SessionOrigin};
use dsh_core_agent::{Agent, CancelCause, UserMessage, units::u031b::AgentOptions};
use dsh_core_agent_loop::{
    Cancellation, ContentBlock, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute,
    ModelStream, PreparedModel, StreamChunk, ToolOutcome, ToolRequest,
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

#[derive(Clone)]
struct Script {
    /// Each entry before the last produces a tool call. The last ends the turn.
    replies: &'static [&'static str],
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
