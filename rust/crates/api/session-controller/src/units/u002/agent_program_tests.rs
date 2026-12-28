use std::sync::Mutex;

use dsh_core::{ToolCallId, events::SESSION_FORMAT_VERSION, session_header::SessionHeader};
use dsh_core_agent::{CancelSource, units::u031b::AgentOptions};
use dsh_core_agent_loop::{StepPosition, ToolError};
use dsh_core_session::units::u023a::LiveSession;
use dsh_prelude::{
    serde_json::{Value, json},
    tokio::{self, sync::Notify},
};

use super::*;

fn agent(id: &str) -> Arc<Agent> {
    let header = SessionHeader {
        version: SESSION_FORMAT_VERSION,
        id: id.into(),
        created_at: 1,
        is_seeded: false,
        cwd: None,
        parent_session: None,
        origin: None,
        delegation_depth: None,
        agent_preset: None,
    };
    let session = LiveSession::new(header, Vec::new()).unwrap();
    Agent::compose(session, AgentOptions::default()).unwrap()
}

fn route(provider: &str) -> ModelRoute {
    ModelRoute {
        provider: provider.into(),
        model: "model".into(),
        reasoning_effort: None,
        max_tokens: None,
    }
}

/// A model that only tells who was asked.
struct Named(&'static str);

#[async_trait]
impl ModelAdapter for Named {
    async fn prepare(
        &self,
        _route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Err(Failure::new("TEST", self.0))
    }
}

/// Reports the second call's result before the first one's.
struct Program {
    agent: Arc<Agent>,
    second_is_done: Notify,
    /// How many calls the log held each time one was waited for.
    written: Mutex<Vec<usize>>,
}

fn count(agent: &Agent, kind: &str) -> usize {
    let events = agent.events();
    events.iter().filter(|event| event.kind == kind).count()
}

#[async_trait]
impl ModelAdapter for Program {
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Named("program").prepare(route, signal).await
    }
}

#[async_trait]
impl ProgramChat for Program {
    async fn run(&self, call: &ToolRequest, _signal: &Cancellation) -> ToolOutcome {
        self.written
            .lock()
            .unwrap()
            .push(count(&self.agent, "tool/call"));
        if call.id.as_str() == "first" {
            self.second_is_done.notified().await;
        } else {
            self.second_is_done.notify_one();
        }
        ToolOutcome::Failed(ToolError::with_info(
            call.id.as_str(),
            "Error",
            "TEST",
            None,
            Vec::new(),
        ))
    }
}

fn program(agent: &Arc<Agent>) -> (Arc<Program>, Arc<Served>) {
    let program = Arc::new(Program {
        agent: agent.clone(),
        second_is_done: Notify::new(),
        written: Mutex::default(),
    });
    let served = Arc::new(Served {
        provider: "program".into(),
        chat: program.clone(),
    });
    (program, served)
}

#[tokio::test]
async fn only_the_models_of_the_program_are_asked_from_it() {
    let agent = agent("program-model");
    let (_program, served) = program(&agent);
    let model = ProgramModel {
        served,
        own: Arc::new(Named("own")),
    };
    let (_stop, signal) = CancelSource::new();
    for (provider, asked) in [("program", "program"), ("deepseek", "own")] {
        let refused = model.prepare(&route(provider), &signal).await.err();
        assert_eq!(refused.unwrap().message, asked);
    }
}

#[tokio::test]
async fn every_call_is_logged_before_any_result() {
    let agent = agent("program-calls");
    agent
        .append_event("turn/start", json!({ "turn": 1 }))
        .unwrap();
    agent
        .append_event("step/start", json!({ "turn": 1, "step": 1 }))
        .unwrap();
    let (program, served) = program(&agent);
    let step = ProgramStepTools {
        chat: served.chat.clone(),
        session: Arc::new(LiveAgentTurnSession::new(agent.clone(), Arc::default())),
        position: StepPosition { turn: 1, step: 1 },
    };
    let calls = ["first", "second"].map(|id| ToolRequest {
        id: ToolCallId::from(id.to_owned()),
        name: "Bash".into(),
        arguments: "{}".into(),
    });
    agent
        .append_surface_event(
            "assistant/message",
            json!({ "turn": 1, "step": 1, "stream": [], "message": {
                "id": "answer",
                "source": { "kind": "model", "provider": "program", "model": "model" },
                "role": "assistant",
                "content": calls.iter().map(|call| json!({
                    "type": "tool-call", "id": call.id, "name": "Bash", "arguments": "{}",
                })).collect::<Vec<_>>(),
            }}),
            json!("append"),
            None,
        )
        .unwrap();

    let (_stop, signal) = CancelSource::new();
    let batch = step.execute_batch(&calls, &signal).await.unwrap();

    assert!(batch.events_committed);
    assert_eq!(*program.written.lock().unwrap(), [2, 2]);
    let results: Vec<Value> = agent
        .events()
        .iter()
        .filter(|event| event.kind == "tool/result")
        .map(|event| event.data["message"]["toolCallId"].clone())
        .collect();
    assert_eq!(
        results,
        ["first", "second"],
        "results keep the order of the calls"
    );
}
