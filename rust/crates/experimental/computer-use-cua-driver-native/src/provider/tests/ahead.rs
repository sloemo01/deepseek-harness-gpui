//! Batches and code in Blender that go on while the agent plans.
use std::sync::mpsc::{Receiver, Sender, channel};

use super::model::blender;
use super::session_apps::{act, begin_turn};
use super::*;
use crate::modelling::tests::Folder;

/// What the helper answers for a batch, once the test sends it.
type Answers = Receiver<Value>;

/// A chat in application 7 with window 70, and the tools its helper was asked
/// to run, in order.
async fn chat(session: &str, batches: Answers) -> (Arc<ComputerUse>, Arc<Agent>, Arc<Mutex<Vec<Value>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (batches, calls) = (Mutex::new(batches), asked.clone());
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        if call["method"] == "application" {
            return Ok(json!({ "name": "Test", "pid": 7 }));
        }
        let Some(tool) = call["tool"].as_str() else { return Ok(json!({})) };
        let mut answer = json!({ "content": [text(tool)] });
        match tool {
            "list_windows" => answer["structuredContent"] = json!({ "windows": [window(70)] }),
            STEPS => answer = batches.lock().unwrap().recv().unwrap(),
            _ => {}
        }
        calls.lock().unwrap().push(call);
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(NoImages));
    provider.pictures.store(false, Ordering::Relaxed);
    provider.permitted.store(true, Ordering::Relaxed);
    let provider = Arc::new(provider);
    let agent = working(&provider, session).await;
    (provider, agent, asked)
}

/// Whether the call failed, and what it said.
async fn said(provider: &Arc<ComputerUse>, agent: &Arc<Agent>, tool: &str, mut args: Value) -> (bool, String) {
    if tool != MODEL_3D {
        args["pid"] = json!(7);
        args["window_id"] = json!(70);
    }
    let result = act(provider, agent, tool, args).await;
    (result.is_error, joined(json!(result.content).as_array().unwrap()))
}

fn batch() -> Value {
    json!({ "ahead": true, "steps": [
        { "tool": "press_key", "args": { "key": "a" } },
        { "tool": "press_key", "args": { "key": "b" } },
    ] })
}

fn done() -> Value {
    json!({ "structuredContent": checked_batch(), "content": [text("2/2 steps ok")] })
}

fn inputs(asked: &Mutex<Vec<Value>>) -> Vec<String> {
    let asked = asked.lock().unwrap();
    let tools = asked.iter().map(|call| call["tool"].as_str().unwrap().to_owned());
    tools.filter(|tool| [STEPS, "press_key"].contains(&tool.as_str())).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn the_agent_plans_while_a_batch_goes_on() {
    let _live = LIVE.lock().await;
    let (gate, batches): (Sender<Value>, _) = channel();
    let (provider, agent, asked) = chat("test-batch-ahead", batches).await;
    let (failed, answer) = said(&provider, &agent, STEPS, batch()).await;
    assert!(!failed && answer.starts_with("Running 2 steps. Plan what comes next now"), "{answer}");
    assert!(inputs(&asked).is_empty(), "the batch still runs");
    // What was planned meanwhile waits for it.
    let (next, ()) = tokio::join!(said(&provider, &agent, "press_key", json!({ "key": "c" })), async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(inputs(&asked).is_empty());
        gate.send(done()).unwrap();
    });
    assert!(!next.0 && next.1.starts_with("The batch before: ") && next.1.contains("2/2 steps ok"), "{}", next.1);
    assert_eq!(inputs(&asked), [STEPS, "press_key"]);
    let sent = asked.lock().unwrap();
    assert!(sent.iter().all(|call| call["arguments"]["ahead"].is_null()), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_quick_batch_answers_in_full() {
    let _live = LIVE.lock().await;
    let (gate, batches) = channel();
    let (provider, agent, _) = chat("test-batch-quick", batches).await;
    gate.send(done()).unwrap();
    let (failed, answer) = said(&provider, &agent, STEPS, batch()).await;
    assert!(!failed && answer.contains("2/2 steps ok") && !answer.contains("Plan what comes next"), "{answer}");
    let (failed, answer) = said(&provider, &agent, "press_key", json!({ "key": "c" })).await;
    assert!(!failed && !answer.contains("The batch before"), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn input_planned_for_after_a_batch_that_failed_is_not_sent() {
    let _live = LIVE.lock().await;
    let (gate, batches) = channel();
    let (provider, agent, asked) = chat("test-batch-failed", batches).await;
    let broken = || json!({ "isError": true, "structuredContent": { "ok": false, "observation": { "ok": true } },
        "content": [text("step 2 found no button")] });
    for (tool, args) in [("press_key", json!({ "key": "c" })), ("get_window_state", json!({}))] {
        asked.lock().unwrap().clear();
        let (_, answer) = said(&provider, &agent, STEPS, batch()).await;
        assert!(answer.starts_with("Running 2 steps."), "{answer}");
        gate.send(broken()).unwrap();
        let (failed, answer) = said(&provider, &agent, tool, args).await;
        assert!(answer.contains("step 2 found no button"), "{answer}");
        // A read shows where the window stands now.
        assert_eq!(failed, tool == "press_key", "{answer}");
        assert_eq!(answer.contains("so press_key was not sent"), failed, "{answer}");
        assert_eq!(inputs(&asked), [STEPS]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_message_of_the_person_ends_a_batch_that_goes_on() {
    use dsh_core_agent::UserMessage;
    let _live = LIVE.lock().await;
    let (gate, batches) = channel();
    let (provider, agent, asked) = chat("test-batch-message", batches).await;
    let (_, answer) = said(&provider, &agent, STEPS, batch()).await;
    assert!(answer.starts_with("Running 2 steps."), "{answer}");
    agent.steer(UserMessage::new_text("use the other tab", "user")).unwrap();
    gate.send(stopped_batch(1)).unwrap();
    let (failed, answer) = said(&provider, &agent, "press_key", json!({ "key": "c" })).await;
    assert!(failed && answer.contains("so press_key was not sent") && answer.contains("the person sent a message"), "{answer}");
    assert_eq!(inputs(&asked), [STEPS]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn code_in_blender_goes_on_and_ends_with_the_turn() {
    let _live = LIVE.lock().await;
    let folder = Folder::new();
    let (provider, _, _) = blender(&folder, "Allow for this chat");
    let agent = live_session("test-blender-ahead");
    begin_turn(&agent, 1);
    let code = |code: &str| json!({ "title": "Cup", "code": code, "views": [], "ahead": true });
    let (failed, answer) = said(&provider, &agent, MODEL_3D, code("forever")).await;
    assert!(!failed && answer.starts_with("The code runs in Blender. Plan what comes next now"), "{answer}");
    agent.end_driver_turn(1);
    tokio::time::sleep(Duration::from_millis(200)).await;
    begin_turn(&agent, 2);
    let (failed, answer) = said(&provider, &agent, MODEL_3D, code("print(2)")).await;
    assert!(failed && answer.contains("The code in Blender before this did not finish"), "{answer}");
    assert!(answer.contains("because the turn it began in ended"), "{answer}");
    // Blender is free again.
    let (failed, answer) = said(&provider, &agent, MODEL_3D, code("print(3)")).await;
    assert!(!failed && answer.contains("print(3)"), "{answer}");
}
