//! The applications a chat's Session panel lists.
use super::*;
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_core_tools::units::u022b::{
    ResolvedToolSet, ScheduledToolDispatch, ScheduledToolPreparation, ToolExecutionInput,
    ToolExecutionPipeline, ToolExecutionResult, ToolSignal,
};

/// Allows every application for its chat, as a person who agrees.
struct Agrees;

#[async_trait]
impl Host for Agrees {
    async fn ask(&self, _: &Arc<Agent>, _: &ToolRunContext, _: Value) -> Result<Value, AskFailure> {
        Ok(json!({"answers":[{"id":"cua-app-access","selected":["Allow for this session"]}]}))
    }

    fn root_chat(&self, agent: &Arc<Agent>) -> Option<String> {
        agent
            .id()
            .to_string()
            .strip_suffix("-helper")
            .map(str::to_owned)
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        panic!("unexpected image persisted")
    }
}

/// A provider with the applications "One" (process 1) and "Two" (2).
pub(super) fn provider() -> Arc<ComputerUse> {
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(|call| {
        if call["method"] == "application" {
            let two = call["pid"] == 2 || call["name"] == "Two";
            let (name, pid) = if two { ("Two", 2) } else { ("One", 1) };
            return Ok(
                json!({ "name": name, "pid": pid, "bundleId": format!("test.{name}"),
                "path": format!("/Applications/{name}.app") }),
            );
        }
        let mut answer = json!({ "content": [text("done")] });
        if call["tool"] == "list_windows" {
            answer["structuredContent"] = json!({ "windows": [window(70)] });
        }
        if call["tool"] == "list_apps" {
            answer["structuredContent"] = json!({ "apps": [
                { "name": "One", "bundle_id": "test.One", "pid": 1, "running": true, "windows": [{ "window_id": 70, "title": "Private" }] },
                { "name": "Three", "bundle_id": "test.Three", "pid": 0, "running": false },
            ] });
        }
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Agrees));
    provider.pictures.store(false, Ordering::Relaxed);
    provider.permitted.store(true, Ordering::Relaxed);
    Arc::new(provider)
}

/// Run a tool as the model does, through every check.
pub(super) async fn act(
    provider: &Arc<ComputerUse>,
    agent: &Arc<Agent>,
    tool: &str,
    arguments: Value,
) -> ToolExecutionResult {
    let name = format!("{PREFIX}{tool}");
    let tools = provider
        .tools()
        .unwrap()
        .into_iter()
        .filter(|tool| tool.name == name);
    let pipeline = Arc::new(ToolExecutionPipeline::new(ResolvedToolSet::new(
        tools.map(Arc::new),
    )));
    let mut input = ToolExecutionInput::root("call", name, arguments, ToolSignal::new());
    input.agent = Some(agent.clone());
    let ScheduledToolPreparation::Dispatch { exec } = pipeline.prepare(input).await else {
        panic!("the call was refused");
    };
    match pipeline.dispatch(exec).await {
        ScheduledToolDispatch::PostResult { result }
        | ScheduledToolDispatch::FinalResult { result } => result,
    }
}

fn shown(list: &Value) -> Vec<(String, String)> {
    let text = |app: &Value, key: &str| app[key].as_str().unwrap().to_owned();
    list.as_array()
        .unwrap()
        .iter()
        .map(|app| (text(app, "appName"), text(app, "status")))
        .collect()
}

fn now(session: &str) -> Vec<(String, String)> {
    shown(&apps::list(session, Instant::now()).0)
}

fn rows(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(name, status)| ((*name).to_owned(), (*status).to_owned()))
        .collect()
}

pub(super) fn end_turn(agent: &Arc<Agent>, turn: u64, kind: &str) {
    let mut reason = json!({ "kind": kind });
    if kind == "aborted" {
        reason["reason"] = json!({ "kind": "user" });
    }
    let end = json!({ "type": "turn/end", "data": { "turn": turn, "reason": reason } });
    let end: SessionEventInput = dsh_prelude::serde_json::from_value(end).unwrap();
    agent.session().append(end).unwrap();
    agent.end_driver_turn(turn);
}

pub(super) fn begin_turn(agent: &Arc<Agent>, turn: u64) {
    let start = json!({ "type": "turn/start", "data": { "turn": turn } });
    let start: SessionEventInput = dsh_prelude::serde_json::from_value(start).unwrap();
    agent.session().append(start).unwrap();
    std::mem::forget(agent.begin_driver_turn(turn).unwrap());
}

/// A plugin that watches computer use reads which application each call meant.
#[tokio::test]
async fn a_result_names_the_application_and_its_windows_for_plugins() {
    let _live = LIVE.lock().await;
    let provider = provider();
    let agent = live_session("test-described");
    begin_turn(&agent, 1);
    let described = async |tool: &str, arguments: Value| {
        let result = act(&provider, &agent, tool, arguments).await;
        assert!(!result.is_error, "{:?}", result.content);
        result.value.unwrap()["structuredContent"].take()
    };
    assert_eq!(
        described("list_apps", json!({})).await,
        json!({ "apps": [{ "name": "One", "pid": 1, "bundle_id": "test.One" }] })
    );
    let one = json!({
        "name": "One", "pid": 1, "bundle_id": "test.One", "launch_path": "/Applications/One.app",
        "windows": [{
            "app_name": "One", "pid": 1, "bundle_id": "test.One", "launch_path": "/Applications/One.app",
            "window_id": 70, "title": window(70)["title"].as_str().unwrap_or_default(),
        }],
    });
    assert_eq!(described("list_windows", json!({ "app": "One" })).await, one);
    let read = described("get_window_state", json!({ "pid": 1, "window_id": 70 })).await;
    assert_eq!((&read["pid"], &read["window_id"]), (&json!(1), &json!(70)));
    let pressed = described("press_key", json!({ "pid": 1, "window_id": 70, "key": "a" })).await;
    assert_eq!((&pressed["windows"], &pressed["window_id"]), (&one["windows"], &json!(70)));
    end_turn(&agent, 1, "completed");
}

#[tokio::test]
async fn an_application_is_active_while_it_is_used_then_idle_and_finished_after_stop() {
    let _live = LIVE.lock().await;
    let (session, provider) = ("test-apps", provider());
    let agent = live_session(session);
    begin_turn(&agent, 1);
    let mut panel = apps::follow(session.into());
    assert_eq!(panel.next().await, json!([]));

    // Looking for windows is no use of an application.
    act(&provider, &agent, "list_windows", json!({ "app": "One" })).await;
    assert_eq!(now(session), []);

    let result = act(
        &provider,
        &agent,
        "get_window_state",
        json!({ "app": "One" }),
    )
    .await;
    assert!(!result.is_error, "{:?}", result.content);
    assert_eq!(shown(&panel.next().await), rows(&[("One", "running")]));
    act(
        &provider,
        &agent,
        "press_key",
        json!({ "pid": 2, "window_id": 70, "key": "a" }),
    )
    .await;
    assert_eq!(
        now(session),
        rows(&[("One", "running"), ("Two", "running")])
    );

    // Both rest a minute after their last operation, though the turn goes on.
    let (list, expires) = apps::list(session, Instant::now());
    let later = Instant::now() + apps::ACTIVE;
    assert!(expires.is_some_and(|at| at <= later));
    assert_eq!(
        shown(&apps::list(session, later).0),
        rows(&[("One", "done"), ("Two", "done")])
    );
    assert_eq!(
        apps::list(session, later).1,
        None,
        "nothing left to wait for"
    );
    assert!(list[0]["lastUsedAt"].as_u64().unwrap() > 1_700_000_000_000);

    end_turn(&agent, 1, "completed");
    assert_eq!(now(session), rows(&[("One", "done"), ("Two", "done")]));
    assert_eq!(
        apps::list(session, Instant::now()).1,
        None,
        "no clock runs between turns"
    );

    begin_turn(&agent, 2);
    act(
        &provider,
        &agent,
        "press_key",
        json!({ "pid": 2, "window_id": 70, "key": "a" }),
    )
    .await;
    end_turn(&agent, 2, "aborted");
    assert_eq!(
        now(session),
        rows(&[("One", "inactive"), ("Two", "inactive")])
    );

    // Used again after the Stop.
    begin_turn(&agent, 3);
    act(
        &provider,
        &agent,
        "press_key",
        json!({ "pid": 2, "window_id": 70, "key": "a" }),
    )
    .await;
    assert_eq!(
        now(session),
        rows(&[("One", "inactive"), ("Two", "running")])
    );
    end_turn(&agent, 3, "completed");

    // The chat closes, and its panel hears of it.
    agent.dispose();
    until("the list is empty", || now(session).is_empty()).await;
    assert!(
        tokio::time::timeout(Duration::from_secs(1), async {
            while panel.next().await != json!([]) {}
        })
        .await
        .is_ok()
    );
}

#[tokio::test]
async fn an_operation_that_takes_minutes_stays_active() {
    let (session, provider) = ("test-apps-long", provider());
    let agent = live_session(session);
    begin_turn(&agent, 1);
    let one = Application::from_helper(&json!({ "name": "One", "pid": 1 }));
    let operation = apps::Operation::begin(&provider, &agent, None, &one);
    let later = Instant::now() + 5 * apps::ACTIVE;
    assert_eq!(
        shown(&apps::list(session, later).0),
        rows(&[("One", "running")])
    );
    assert_eq!(apps::list(session, later).1, None);
    drop(operation);
    assert_eq!(now(session), rows(&[("One", "running")]));
    assert_eq!(
        shown(&apps::list(session, later).0),
        rows(&[("One", "done")])
    );
    end_turn(&agent, 1, "completed");
}

#[tokio::test]
async fn ended_access_finishes_one_application_and_the_plugins_end_removes_all() {
    let _live = LIVE.lock().await;
    let (session, provider, other) = ("test-apps-access", provider(), provider());
    let agent = live_session(session);
    begin_turn(&agent, 1);
    act(
        &provider,
        &agent,
        "get_window_state",
        json!({ "app": "One" }),
    )
    .await;
    act(
        &provider,
        &agent,
        "get_window_state",
        json!({ "app": "Two" }),
    )
    .await;
    let one = apps::list(session, Instant::now()).0[0]["appId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        apps::application(session, &one).unwrap().path.as_deref(),
        Some("/Applications/One.app")
    );
    apps::end(&other, &one);
    assert_eq!(
        now(session),
        rows(&[("One", "running"), ("Two", "running")]),
        "another provider's"
    );
    provider.revoke(&one).await.unwrap();
    assert_eq!(
        now(session),
        rows(&[("One", "inactive"), ("Two", "running")])
    );
    provider.stop().await;
    assert_eq!(now(session), []);
}

#[tokio::test]
async fn the_chat_of_a_subagent_lists_what_the_subagent_uses() {
    let _live = LIVE.lock().await;
    let (chat, provider) = ("test-apps-root", provider());
    let helper = live_session("test-apps-root-helper");
    begin_turn(&helper, 1);
    act(
        &provider,
        &helper,
        "get_window_state",
        json!({ "app": "One" }),
    )
    .await;
    assert_eq!(now(chat), rows(&[("One", "running")]));
    assert_eq!(now("test-apps-root-helper"), rows(&[("One", "running")]));
    end_turn(&helper, 1, "completed");
    assert_eq!(now(chat), rows(&[("One", "done")]));
    helper.dispose();
    until("the subagent is gone", || {
        now("test-apps-root-helper").is_empty()
    })
    .await;
    assert_eq!(
        now(chat),
        rows(&[("One", "inactive")]),
        "its chat still names the application"
    );
}

/// The helper draws the window's border from these: where the chat works, when
/// it waits for the person and when its turn is over.
#[tokio::test]
async fn the_helper_hears_where_a_chat_works_waits_and_ends() {
    let _live = LIVE.lock().await;
    let mut provider = provider();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let heard = sent.clone();
    let helper = &mut Arc::get_mut(&mut provider).unwrap().helper;
    let answer = helper.respond.take().unwrap();
    helper.respond = Some(Box::new(move |call| {
        if call["method"] == "window_hint" {
            heard.lock().unwrap().push(call.clone());
        }
        answer(call)
    }));
    let agent = live_session("test-hint");
    begin_turn(&agent, 1);
    act(&provider, &agent, "get_window_state", json!({ "pid": 1, "window_id": 70 })).await;
    let append = |kind: &str, data: Value| {
        let event = json!({ "type": kind, "data": data });
        let event: SessionEventInput = dsh_prelude::serde_json::from_value(event).unwrap();
        agent.session().append(event).unwrap();
    };
    let told = || {
        sent.lock()
            .unwrap()
            .drain(..)
            .map(|call| (call["action"].as_str().unwrap().to_owned(), call["waiting"].as_bool()))
            .collect::<Vec<_>>()
    };
    assert!(told().iter().any(|(action, _)| action == "work"));
    append("approval/asked", json!({ "id": "one", "toolName": "bash" }));
    assert_eq!(told(), [("wait".to_owned(), Some(true))]);
    append("approval/decided", json!({ "id": "one", "outcome": "allowed-once" }));
    assert_eq!(told(), [("wait".to_owned(), Some(false))]);
    // A wait that was broken off stays grey until the turn ends.
    append("approval/asked", json!({ "id": "two", "toolName": "bash" }));
    append("approval/decided", json!({ "id": "two", "outcome": "cancelled" }));
    assert_eq!(told(), [("wait".to_owned(), Some(true))]);
    end_turn(&agent, 1, "completed");
    assert_eq!(told(), [("end".to_owned(), None)]);
}

/// Its panel covers the person's windows, so it does not outlast the turn.
#[tokio::test]
async fn control_center_opens_by_name_and_closes_once_when_the_turn_ends() {
    let _live = LIVE.lock().await;
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let (log, open) = (asked.clone(), Arc::new(AtomicBool::new(false)));
    let shown = open.clone();
    let mut panel = window(70);
    panel["layer"] = json!(101);
    panel["kind"] = json!(windows::CONTROL_CENTER_PANEL);
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        let name = call["tool"].as_str().or(call["method"].as_str()).unwrap().to_owned();
        let answer = match name.as_str() {
            "application" => json!({ "name": "Control Center", "pid": 9, "bundleId": CONTROL_CENTER,
                "path": "/System/Library/CoreServices/ControlCenter.app" }),
            "launch_app" => {
                open.store(true, Ordering::Relaxed);
                json!({ "content": [text("opened")], "structuredContent": { "pid": 9, "windows": [panel] } })
            }
            "list_windows" if open.load(Ordering::Relaxed) => {
                json!({ "content": [text("listed")], "structuredContent": { "windows": [panel] } })
            }
            "list_windows" => json!({ "content": [text("none")], "structuredContent": { "windows": [] } }),
            "click" => json!({ "isError": true, "content": [text("no record of window 70")] }),
            _ => json!({ "content": [text("done")] }),
        };
        log.lock().unwrap().push(name);
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = Arc::new(ComputerUse::new(helper, access, Arc::new(Agrees)));
    provider.pictures.store(false, Ordering::Relaxed);
    provider.permitted.store(true, Ordering::Relaxed);
    let agent = live_session("test-control-center");
    begin_turn(&agent, 1);
    let times = |name: &str| asked.lock().unwrap().iter().filter(|asked| *asked == name).count();

    act(&provider, &agent, "list_windows", json!({ "app": "Control Center" })).await;
    for _ in 0..2 {
        let read = act(&provider, &agent, "get_window_state", json!({ "app": "Control Center" })).await;
        assert!(!read.is_error, "{:?}", read.content);
    }
    assert_eq!((times("launch_app"), times("close_control_center")), (1, 0));
    // The person clicked elsewhere, which closes the panel.
    shown.store(false, Ordering::Relaxed);
    let click = json!({ "pid": 9, "window_id": 70, "x": 5, "y": 5, "picture": false });
    let refused = act(&provider, &agent, "click", click).await;
    let said = serde_json::to_string(&refused.content).unwrap();
    assert!(refused.is_error && said.contains("its app name opens it again"), "{said}");
    end_turn(&agent, 1, "completed");
    tokio::time::timeout(Duration::from_secs(5), async {
        while times("close_control_center") == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(times("close_control_center"), 1);
}

/// Models give it the options of `get_window_state`, which the driver refuses.
#[tokio::test]
async fn a_window_list_takes_the_options_of_a_read() {
    let _live = LIVE.lock().await;
    let requests = Arc::new(Mutex::new(Vec::<Value>::new()));
    let log = requests.clone();
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        let answer = match call["tool"].as_str().or(call["method"].as_str()).unwrap() {
            "application" => json!({ "name": "One", "pid": 9, "bundleId": "com.example.one" }),
            _ => json!({ "content": [text("listed")], "structuredContent": { "windows": [window(70)] } }),
        };
        log.lock().unwrap().push(call);
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = Arc::new(ComputerUse::new(helper, access, Arc::new(Agrees)));
    provider.permitted.store(true, Ordering::Relaxed);
    let agent = live_session("test-list-options");
    begin_turn(&agent, 1);
    let given = json!({ "app": "One", "on_screen_only": true, "max_elements": 50, "picture": false, "query": "Save" });
    assert!(!act(&provider, &agent, "list_windows", given).await.is_error);
    let requests = requests.lock().unwrap();
    let list = requests.iter().rfind(|call| call["tool"] == "list_windows").unwrap();
    let asked = list["arguments"].as_object().unwrap();
    assert_eq!(asked["on_screen_only"], true);
    assert!(["max_elements", "picture", "query"].iter().all(|name| !asked.contains_key(*name)), "{asked:?}");
}

/// Finder runs without a window when only the desktop is open.
#[tokio::test]
async fn reading_finder_without_a_window_opens_the_home_folder() {
    let requests = Arc::new(Mutex::new(Vec::<Value>::new()));
    let log = requests.clone();
    let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
    helper.respond = Some(Box::new(move |call| {
        let opened = log.lock().unwrap().iter().any(|call| call["tool"] == "launch_app");
        let windows = if opened { vec![window(70)] } else { Vec::new() };
        let answer = match call["tool"].as_str().or(call["method"].as_str()).unwrap() {
            "application" => json!({ "name": "Finder", "pid": 9, "bundleId": FINDER }),
            "launch_app" => json!({ "content": [text("opened")], "structuredContent": { "pid": 9, "windows": [] } }),
            "list_windows" => json!({ "content": [text("listed")], "structuredContent": { "windows": windows } }),
            _ => json!({ "content": [text("done")] }),
        };
        log.lock().unwrap().push(call);
        Ok(answer)
    }));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let provider = ComputerUse::new(helper, access, Arc::new(Agrees));
    provider.pictures.store(false, Ordering::Relaxed);
    let finder = Application::from_helper(&json!({ "name": "Finder", "pid": 9, "bundleId": FINDER }));
    let read = catalog::tool("get_window_state").unwrap();
    provider.reach(read, &finder, json!({ "session": "a", "app": "Finder" }), None, None).await.unwrap();
    let requests = requests.lock().unwrap();
    let opened: Vec<&Value> = requests.iter().filter(|call| call["tool"] == "launch_app").collect();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0]["arguments"]["urls"], json!(["~"]));
    let read = requests.iter().find(|call| call["tool"] == "get_window_state").unwrap();
    assert_eq!(read["arguments"]["window_id"], 70);
}
