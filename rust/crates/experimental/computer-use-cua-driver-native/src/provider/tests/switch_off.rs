//! The system mouse and keyboard switch, and the wait for a quiet person.
use super::session_apps::{act, begin_turn, end_turn, provider};
use super::*;

/// Allows the application, then the real pointer once.
struct AllowsOnce;

#[async_trait]
impl Host for AllowsOnce {
    async fn ask(
        &self,
        _: &Arc<Agent>,
        _: &ToolRunContext,
        question: Value,
    ) -> Result<Value, AskFailure> {
        let id = question["questions"][0]["id"].clone();
        let label = if id == "cua-system-input" {
            "Allow once"
        } else {
            "Allow for this session"
        };
        Ok(json!({ "answers": [{ "id": id, "selected": [label] }] }))
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        panic!("unexpected image persisted")
    }
}

/// A provider whose person typed `key_ms` ago on each of the first `busy`
/// looks and has been quiet since. Also the requests the helper got.
fn typing(busy: usize) -> (Arc<ComputerUse>, Arc<Mutex<Vec<Value>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        let mut seen = seen.lock().unwrap();
        seen.push(call.clone());
        if call["method"] == "user_activity" {
            let looks = seen
                .iter()
                .filter(|seen| seen["method"] == "user_activity")
                .count();
            return Ok(json!({ "key_ms": if looks <= busy { 10 } else { 5000 } }));
        }
        if call["method"] == "application" {
            return Ok(
                json!({ "name": "One", "pid": 1, "bundleId": "test.One", "path": "/Applications/One.app" }),
            );
        }
        let mut answer = json!({ "content": [text("done")] });
        if call["tool"] == "list_windows" {
            answer["structuredContent"] = json!({ "windows": [window(70)] });
        }
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(AllowsOnce));
    provider.pictures.store(false, Ordering::Relaxed);
    provider.permitted.store(true, Ordering::Relaxed);
    (Arc::new(provider), asked)
}

fn sent(asked: &Arc<Mutex<Vec<Value>>>, tool: &str) -> bool {
    asked
        .lock()
        .unwrap()
        .iter()
        .any(|call| call["tool"] == tool)
}

fn front() -> Value {
    json!({ "pid": 1, "window_id": 70 })
}

#[tokio::test]
async fn a_window_comes_forward_once_the_person_stops_typing() {
    let _live = LIVE.lock().await;
    let (provider, asked) = typing(3);
    let agent = live_session("test-quiet-after");
    begin_turn(&agent, 1);
    let result = act(&provider, &agent, "bring_to_front", front()).await;
    assert!(!result.is_error, "{:?}", result.content);
    let calls = asked.lock().unwrap().clone();
    let at = |key: &str, value: &str| calls.iter().position(|call| call[key] == value).unwrap();
    let looks = calls
        .iter()
        .filter(|call| call["method"] == "user_activity")
        .count();
    assert_eq!(looks, 4);
    assert!(at("method", "user_activity") < at("tool", "bring_to_front"));
    end_turn(&agent, 1, "completed");
}

#[tokio::test]
async fn nothing_comes_forward_while_the_person_keeps_typing() {
    let _live = LIVE.lock().await;
    let (provider, asked) = typing(usize::MAX);
    let agent = live_session("test-quiet-never");
    begin_turn(&agent, 1);
    let result = act(&provider, &agent, "bring_to_front", front()).await;
    assert!(result.is_error);
    assert!(
        format!("{:?}", result.content).contains("Nothing was sent"),
        "{:?}",
        result.content
    );
    assert!(!sent(&asked, "bring_to_front"));
    end_turn(&agent, 1, "completed");
}

#[tokio::test]
async fn with_the_switch_off_nothing_takes_the_front_and_background_input_still_works() {
    let _live = LIVE.lock().await;
    let provider = provider();
    provider.set_system_input_blocked(true).unwrap();
    assert_eq!(
        provider.system_input_configuration(),
        json!({ "blocked": true, "writable": true })
    );
    let agent = live_session("test-switch-off");
    begin_turn(&agent, 1);
    let click = json!({ "pid": 1, "window_id": 70, "x": 1, "y": 1 });
    let mut foreground = click.clone();
    foreground["delivery_mode"] = json!("foreground");
    let mut desktop = click.clone();
    desktop["scope"] = json!("desktop");
    for (tool, arguments) in [
        ("click", foreground),
        ("click", desktop),
        ("bring_to_front", front()),
    ] {
        let result = act(&provider, &agent, tool, arguments).await;
        assert!(result.is_error, "{tool}");
        assert!(
            format!("{:?}", result.content).contains("turned off system mouse"),
            "{:?}",
            result.content
        );
    }
    let result = act(&provider, &agent, "click", click).await;
    assert!(!result.is_error, "{:?}", result.content);
    end_turn(&agent, 1, "completed");
}

#[tokio::test]
async fn turning_the_switch_off_ends_what_was_approved_before() {
    use crate::grants::Foreground;
    let _live = LIVE.lock().await;
    let provider = provider();
    let app = Application::from_helper(&json!({ "name": "Test", "pid": 7 }));
    let session = "test-switch-ends";
    let agent = live_session(session);
    let _signal = agent.begin_driver_turn(1).unwrap();
    let call = live::Call::enter(&provider, &agent, "click").await.unwrap();
    let now = Instant::now();
    call.grant(Foreground::Window, &app, 70, now);
    call.grant_full(now);
    let check = InputCheck {
        call: &call,
        session,
        app: &app,
        window: 70,
        once: Some(now),
        destinations: &[],
    };
    assert!(call.full() && call.granted(&app, 70, now));
    provider.set_system_input_blocked(true).unwrap();
    assert!(!call.full() && !call.granted(&app, 70, now));
    let error = check.validate(&provider.access, now).unwrap_err();
    assert_eq!(error.code.as_deref(), Some("SYSTEM_INPUT_BLOCKED"));
    // A late answer to a question asked before does not bring it back.
    call.grant_full(now);
    call.grant(Foreground::Chat, &app, 70, now);
    assert!(!call.full());
    // Nor does turning the switch on again.
    provider.set_system_input_blocked(false).unwrap();
    assert!(!call.full() && !call.granted(&app, 70, now));
    drop(call);
    agent.end_driver_turn(1);
}

#[tokio::test]
async fn the_model_can_ask_what_it_may_do() {
    let _live = LIVE.lock().await;
    let provider = provider();
    let agent = live_session("test-abilities");
    begin_turn(&agent, 1);
    let read = async || {
        let result = act(&provider, &agent, "get_capabilities", json!({})).await;
        assert!(!result.is_error, "{:?}", result.content);
        format!("{:?}", result.content).replace('\\', "")
    };
    assert!(read().await.contains("systemInput\":true"));
    provider.set_system_input_blocked(true).unwrap();
    assert!(read().await.contains("systemInput\":false"));
    end_turn(&agent, 1, "completed");
}
