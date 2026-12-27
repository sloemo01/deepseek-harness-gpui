//! What a fork inherits of its parent's chat, and what stays with the parent.
use super::tests::service_with_model;
use super::*;
use dsh_core_agent_loop::{
    Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
    PreparedModel, StreamChunk,
};
use dsh_core_tools::units::u022b::{HarnessError, ToolDefinition, ToolOutputDefinition, ToolRunContext};
use dsh_prelude::futures::{StreamExt, stream};
use dsh_prelude::tokio;
use std::collections::VecDeque;

/// Each request gets the next list of `probe` calls, or "answer" for an empty one.
#[derive(Clone, Default)]
struct Script {
    calls: Arc<Mutex<VecDeque<&'static [&'static str]>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

struct Prepared(ModelRoute, Script);

#[async_trait]
impl ModelAdapter for Script {
    async fn prepare(
        &self,
        route: &ModelRoute,
        _signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        Ok(Box::new(Prepared(route.clone(), self.clone())))
    }
}

impl PreparedModel for Prepared {
    fn route(&self) -> &ModelRoute {
        &self.0
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        _signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        let messages = request.messages.iter().map(|entry| &entry.message).collect::<Vec<_>>();
        self.1.asked.lock().unwrap().push(format!("{messages:?}"));
        let calls = self.1.calls.lock().unwrap().pop_front().unwrap_or_default();
        let mut chunks = Vec::new();
        for (index, call) in calls.iter().enumerate() {
            chunks.push(Ok(StreamChunk::ToolCallDelta {
                index: index as u64,
                id: (*call).to_owned().into(),
                name: Some("probe".into()),
                arguments_delta: "{}".into(),
            }));
        }
        let reason = if calls.is_empty() {
            chunks.push(Ok(StreamChunk::TextDelta { index: 0, text: "answer".into() }));
            FinishReason::Stop
        } else {
            FinishReason::ToolCalls
        };
        chunks.push(Ok(StreamChunk::Finish { reason, replay_state: None }));
        Ok(stream::iter(chunks).boxed())
    }
}

struct Fixture {
    service: Arc<NativeSubagentService>,
    parent: Arc<Agent>,
    script: Script,
    _composer: Arc<AgentTurnComposer>,
    _home: tempfile::TempDir,
}

/// A parent that runs its own turns, with the tool `probe`: the call `delegate`
/// starts a fork and waits for it, `lookup` queues input for the parent, and
/// every call answers with its id and "result".
async fn fixture(calls: impl IntoIterator<Item = &'static [&'static str]>) -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let script = Script { calls: Arc::new(Mutex::new(calls.into_iter().collect())), ..Script::default() };
    let (service, parent) = service_with_model(home.path(), Arc::new(script.clone())).await;
    service.register_provider(SubagentProviderDescriptor::fork("fork")).unwrap();
    let host = Arc::downgrade(&service);
    let probe = ToolDefinition {
        name: "probe".into(),
        description: "Probe the cut".into(),
        parameters: Default::default(),
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: json!({ "type": "string" }),
            render: Arc::new(|_, value| {
                Ok(vec![ContentBlock::Text {
                    text: value.as_str().unwrap_or_default().to_owned(),
                    extra: Default::default(),
                }])
            }),
            presentation_meta: None,
        },
        execute: Arc::new(move |_, exec: ToolRunContext| {
            let host = host.clone();
            Box::pin(async move {
                let parent = exec.agent.clone().unwrap();
                match exec.call_id.as_str() {
                    "delegate" => {
                        fork(&host.upgrade().unwrap(), &parent)
                            .await
                            .map_err(|error| HarnessError::named("TestError", error, "TEST"))?;
                    }
                    "lookup" => {
                        parent.steer(UserMessage::new_text("parent steer", "user")).unwrap();
                        parent.followup(UserMessage::new_text("parent follow-up", "user")).unwrap();
                    }
                    _ => {}
                }
                Ok(json!(format!("{} result", exec.call_id)))
            })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: None,
        present_call: None,
        present_result: None,
    };
    std::mem::forget(service.turn_composition.tool_registry.register(Arc::new(probe)).unwrap());
    let composer = service.install_composer(&parent);
    Fixture { service, parent, script, _composer: composer, _home: home }
}

/// Start a fork and let it answer.
async fn fork(service: &Arc<NativeSubagentService>, parent: &Arc<Agent>) -> Result<(), String> {
    let task = json!({ "provider": "fork", "prompt": "child task", "label": "Probe", "delivery": "caller" });
    let receipt = service.start_activation(parent.clone(), task).await?;
    let result = service.activation_result(receipt["id"].as_str().unwrap()).await?;
    assert_eq!(result["stopReason"], "completed", "{result}");
    assert_eq!(result["output"][0]["text"], "answer", "{result}");
    Ok(())
}

impl Fixture {
    async fn ask(&self, text: &str) {
        self.parent.followup(UserMessage::new_text(text, "user")).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(10), self.parent.when_idle())
            .await
            .expect("the parent finishes");
    }

    fn child(&self) -> Arc<Agent> {
        let children = self.service.children.lock().unwrap();
        assert_eq!(children.len(), 1);
        children.values().next().unwrap().agent.clone()
    }

    fn asked(&self) -> Vec<String> {
        self.script.asked.lock().unwrap().clone()
    }

    fn step_start(&self, turn: u64, step: u64) -> usize {
        let position = json!({ "turn": turn, "step": step });
        let starts = |event: &EventEnvelope| event.kind == "step/start" && *event.data == position;
        self.parent.events().iter().position(starts).expect("the step started")
    }
}

/// The child's own events, after checking that it inherits the parent's first `count`.
fn own_events(fixture: &Fixture, count: usize) -> Vec<EventEnvelope> {
    let child = fixture.child();
    assert_eq!(child.inherited_event_count().get(), count as u64);
    let events = child.events();
    assert_eq!(events[..count], fixture.parent.events()[..count]);
    assert_eq!(events[count].kind, "session/end-seed");
    assert_eq!(*events[count].data, json!({ "inherited": true }));
    events[count + 1..].to_vec()
}

fn assert_closed_by_the_fork(event: &EventEnvelope, turn: u64) {
    assert_eq!(event.kind, "turn/end");
    assert_eq!(*event.data, json!({ "turn": turn, "reason": { "kind": "forked" } }));
}

/// Target and count of the queued messages the child gave up.
fn given_up(events: &[EventEnvelope]) -> Vec<(Value, Value)> {
    let spliced = events.iter().filter(|event| event.kind == "agent/inbox/spliced");
    let canceled = spliced.filter(|event| event.data["outcome"] == "canceled");
    canceled.map(|event| (event.data["target"].clone(), event.data["removedCount"].clone())).collect()
}

#[tokio::test]
async fn a_fork_sees_the_finished_steps_of_the_running_turn_and_not_the_running_one() {
    let fixture = fixture([&["lookup"][..], &["sibling", "delegate"], &[]]).await;
    fixture.ask("parent task").await;

    let own = own_events(&fixture, fixture.step_start(1, 2));
    assert_closed_by_the_fork(&own[0], 1);
    // The running step had claimed the steer; the follow-up was still queued.
    assert_eq!(given_up(&own), [(json!("next-turn"), json!(1))]);
    assert_eq!(own[2].kind, "subagent/descriptor");

    let asked = fixture.asked();
    let [_, second, child, third, follow_up] = &asked[..] else { panic!("{asked:#?}") };
    assert!(second.contains("parent steer"), "{second}");
    for seen in ["parent task", "lookup result", "child task"] {
        assert!(child.contains(seen), "{seen}: {child}");
    }
    for hidden in ["sibling", "delegate", "parent steer", "parent follow-up"] {
        assert!(!child.contains(hidden), "{hidden}: {child}");
    }
    // The parent goes on with its own step and its own queue.
    assert!(third.contains("sibling result") && third.contains("delegate result"), "{third}");
    assert!(follow_up.contains("parent follow-up"), "{follow_up}");

    // Every call the child reads has its result.
    let messages = fixture.child().session().derive_messages().unwrap();
    let blocks = |role: &str| {
        let of_role = messages.iter().filter(move |message| message["role"] == *role);
        of_role.cloned().collect::<Vec<_>>()
    };
    let calls: Vec<Value> = blocks("assistant")
        .iter()
        .flat_map(|message| message["content"].as_array().unwrap().clone())
        .filter(|block| block["type"] == "tool-call")
        .map(|block| block["id"].clone())
        .collect();
    let results: Vec<Value> = blocks("tool").iter().map(|message| message["toolCallId"].clone()).collect();
    assert_eq!(calls, [json!("lookup")]);
    assert_eq!(results, calls);
}

#[tokio::test]
async fn a_fork_from_the_first_step_sees_only_what_came_before_it() {
    // Before any event there is nothing to inherit.
    let empty = fixture([]).await;
    fork(&empty.service, &empty.parent).await.unwrap();
    let child = empty.child();
    assert!(!child.header().is_seeded);
    assert_eq!(child.events()[0].kind, "subagent/descriptor");

    let fixture = fixture([&["delegate"][..]]).await;
    fixture.ask("parent task").await;

    let own = own_events(&fixture, fixture.step_start(1, 1));
    assert_closed_by_the_fork(&own[0], 1);
    let asked = fixture.asked();
    assert_eq!(asked.len(), 3);
    assert!(asked[1].contains("child task") && !asked[1].contains("parent task"), "{}", asked[1]);
    assert!(asked[2].contains("delegate result"), "{}", asked[2]);
}

#[tokio::test]
async fn a_fork_from_the_first_step_of_a_later_turn_sees_the_turns_before_it() {
    let fixture = fixture([&[][..], &["delegate"]]).await;
    fixture.ask("first question").await;
    fixture.ask("second question").await;

    let own = own_events(&fixture, fixture.step_start(2, 1));
    assert_closed_by_the_fork(&own[0], 2);
    let child = &fixture.asked()[2];
    assert!(child.contains("first question") && child.contains("child task"), "{child}");
    assert!(!child.contains("second question"), "{child}");
}

#[tokio::test]
async fn a_fork_of_an_idle_parent_gets_its_latest_events_and_leaves_its_queue_alone() {
    let fixture = fixture([]).await;
    fixture.ask("first question").await;
    let parent = &fixture.parent;
    parent.append_event("permission/preset", json!({ "preset": "auto" })).unwrap();
    parent.inject(UserMessage::new_text("parent only", "user")).unwrap();
    let count = parent.event_count();
    fork(&fixture.service, parent).await.unwrap();

    let own = own_events(&fixture, count);
    assert_eq!(given_up(&own), [(json!("next-step"), json!(1))]);
    assert!(!own.iter().any(|event| event.kind == "turn/end" && event.data["reason"]["kind"] == "forked"));
    let child = &fixture.asked()[1];
    assert!(child.contains("first question") && !child.contains("parent only"), "{child}");
    assert!(!fixture.child().inbox_state().has_pending());

    // The parent only notes the child, and still has its message.
    let added: Vec<String> = parent.events_from(count).into_iter().map(|event| event.kind).collect();
    assert_eq!(added, ["subagent/catalog"]);
    assert!(parent.inbox_state().has_pending());
}

#[tokio::test]
async fn what_the_parent_does_while_a_fork_starts_stays_with_the_parent() {
    let fixture = fixture([]).await;
    let parent = &fixture.parent;
    parent.append_event("turn/start", json!({ "turn": 1 })).unwrap();
    let count = parent.event_count();
    let other_start = fixture.service.start_lock.lock().await;
    let mut starting = Box::pin(fork(&fixture.service, parent));
    assert!(dsh_prelude::futures::poll!(&mut starting).is_pending());
    parent.append_event("turn/end", json!({ "turn": 1, "reason": { "kind": "blocked" } })).unwrap();
    drop(other_start);
    starting.await.unwrap();

    assert_closed_by_the_fork(&own_events(&fixture, count)[0], 1);
}
