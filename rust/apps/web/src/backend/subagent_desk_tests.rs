use super::*;
use crate::backend::tests::DesktopProfile;
use dsh_interaction_permission_presets::units::u006b::{
    PermissionPresetService, PermissionPresetsConfig, SandboxMode,
};
use dsh_interaction_user_approval::units::u009c::{ApprovalConfig, ApprovalService};

fn permissions(desktop: &DesktopProfile, default: &'static str) {
    let live = Arc::new(crate::permission_plane::BackendLiveSessions(
        Arc::downgrade(&desktop.backend),
    ));
    let config = PermissionPresetsConfig::empty()
        .with_volatile_default(Arc::new(move || Some(default.to_owned())));
    let service =
        PermissionPresetService::new(config, Some(SandboxMode::WorkspaceWrite), None, live)
            .unwrap();
    let approval = Arc::new(ApprovalService::new(ApprovalConfig::default()));
    desktop
        .backend
        .install_session_permissions(Arc::new(service), approval)
        .unwrap();
}

fn folder(desktop: &DesktopProfile) -> String {
    let folder = desktop.root.join("project");
    std::fs::create_dir_all(&folder).unwrap();
    folder.display().to_string()
}

/// A chat for the subagents of a Claude Code outside DSH.
async fn outside(desktop: &DesktopProfile) -> (Arc<SubagentDesk>, String) {
    permissions(desktop, "danger-full-access");
    // The app's own profile has the permission service, which this one lacks.
    desktop
        .backend
        .settings
        .subagents()
        .unwrap()
        .set_approval_pinned(true);
    let desk = SubagentDesk::new(&desktop.backend);
    let chat = desk
        .open_chat("Claude Code", &folder(desktop))
        .await
        .unwrap();
    (desk, chat)
}

async fn ask(desk: &Arc<SubagentDesk>, chat: &str, tool: &str, given: Value) -> Value {
    desk.call(chat, Caller::Outside, tool, &given)
        .await
        .unwrap_or_else(|error| panic!("{tool}: {}", error.message))
}

fn named<'a>(told: &'a Value, name: &str) -> &'a Value {
    let mut rows = told["subagents"].as_array().unwrap().iter();
    rows.find(|row| row["name"] == name).unwrap_or(&Value::Null)
}

fn entry(seq: u64, kind: &str, data: Value) -> EventEnvelope {
    serde_json::from_value(json!({ "type": kind, "seq": seq, "time": 0, "data": data })).unwrap()
}

#[test]
fn a_task_works_in_a_project_folder_only() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("person");
    let project = home.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(home.join("file"), "").unwrap();
    let allowed = |folder: &Path| project_folder(&folder.display().to_string(), Some(&home));
    assert_eq!(
        allowed(&project).unwrap(),
        project.canonicalize().unwrap().display().to_string()
    );
    for folder in [
        Path::new("/"),
        &home,
        root.path(),
        &home.join("file"),
        &home.join("absent"),
        Path::new("project"),
    ] {
        assert!(allowed(folder).is_err(), "{}", folder.display());
    }
    assert!(!home.join("absent").exists());
}

#[test]
fn the_log_tells_where_a_task_stands() {
    let mut progress = Progress::default();
    assert_eq!(progress.state(false).1.unwrap(), "It did not start.");
    let mut seq = 0;
    let mut add = |progress: &mut Progress, kind: &str, data: Value| {
        progress.apply(&entry(seq, kind, data));
        seq += 1;
    };
    add(&mut progress, "turn/start", json!({ "turn": 1 }));
    assert_eq!(progress.state(true).0, "working");
    assert!(progress.state(false).1.unwrap().contains("DSH was closed"));
    add(
        &mut progress,
        "approval/asked",
        json!({ "id": "a", "toolName": "bash", "reason": "writes outside" }),
    );
    let (state, note) = progress.state(true);
    assert_eq!(state, "waiting_for_user");
    assert!(note.unwrap().contains("permission for bash"));
    add(
        &mut progress,
        "approval/decided",
        json!({ "id": "a", "outcome": "allow" }),
    );
    assert_eq!(progress.state(true).0, "working");
    let question = json!({ "questions": [{ "question": "Which one?" }] }).to_string();
    add(
        &mut progress,
        "tool/call",
        json!({ "callId": "q", "name": "ask_user_question", "arguments": question }),
    );
    assert!(progress.state(true).1.unwrap().contains("Which one?"));
    add(
        &mut progress,
        "tool/result",
        json!({ "message": { "toolCallId": "q" } }),
    );
    assert_eq!(progress.state(true).0, "working");
    add(
        &mut progress,
        "assistant/message",
        json!({ "message": { "content": [{ "type": "text", "text": "It works." }] } }),
    );
    for (kind, state) in [
        ("completed", "finished"),
        ("max-tokens", "finished"),
        ("aborted", "stopped"),
        ("interrupted", "stopped"),
        ("blocked", "failed"),
    ] {
        add(
            &mut progress,
            "turn/end",
            json!({ "reason": { "kind": kind } }),
        );
        assert_eq!(progress.state(false).0, state, "{kind}");
    }
    add(
        &mut progress,
        "turn/end",
        json!({ "reason": { "kind": "error", "error": { "message": "no key" } } }),
    );
    assert_eq!(progress.state(false), ("failed", Some("no key".into())));
    assert_eq!(shortened_answer(progress.answer.as_ref(), 20), ("It works.".into(), false));
    add(&mut progress, "turn/start", json!({ "turn": 2 }));
    assert_eq!(shortened_answer(progress.answer.as_ref(), 20), ("".into(), false));
}

#[test]
fn a_subagent_gets_a_name_of_its_own() {
    let mut group = Group::default();
    let mut add = |wanted: &str| {
        let name = group.free_name(wanted);
        assert!(
            dsh_subagent_subagent::units::u021a::is_agent_name(&name),
            "{name}"
        );
        group.members.push(Member {
            name: name.clone(),
            child: String::new(),
            stage: Stage::Started,
            told: true,
        });
        name
    };
    assert_eq!(add("Fix the Tests!"), "fix-the-tests");
    assert_eq!(add("fix the tests"), "fix-the-tests-2");
    assert_eq!(add("2nd try"), "nd-try");
    assert_eq!(add("lead"), "lead-2");
    assert_eq!(add("Проверка"), "agent");
    assert_eq!(add("Проверка"), "agent-2");
    assert_eq!(add(&"long ".repeat(20)).len(), 26);
}

#[test]
fn a_long_answer_is_cut_between_characters() {
    let one_block = |text: &str| json!({"message": {"content": [{"type": "text", "text": text}]}}).into();
    assert_eq!(shortened_answer(Some(&one_block("éé")), 1), ("é".into(), true));
    assert_eq!(shortened_answer(Some(&one_block("short")), 5), ("short".into(), false));
    let two_blocks = json!({"message": {"content": [
        {"type": "text", "text": "é"}, {"type": "text", "text": "  "}, {"type": "text", "text": "🌱"}
    ]}}).into();
    assert_eq!(shortened_answer(Some(&two_blocks), 2), ("é\n".into(), true));
    assert_eq!(shortened_answer(Some(&two_blocks), 4), ("é\n\n🌱".into(), false));
}

/// The chat that holds the subagents of a program outside DSH stays silent:
/// no turn of its own model starts, whatever its subagents report or say.
#[tokio::test(flavor = "multi_thread")]
async fn subagents_work_inside_one_chat_whose_own_model_never_runs() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;

    let started = ask(
        &desk,
        &chat,
        "start_subagent",
        json!({ "title": "Look around", "task": "Look at the code" }),
    )
    .await;
    assert_eq!(started["name"], "look-around");
    let told = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "wait_seconds": 10 }),
    )
    .await;
    let row = named(&told, "look-around");
    assert_eq!(
        (&row["state"], &row["answer"], &row["model"]),
        (&json!("finished"), &json!("done"), &json!("fixture/alpha"))
    );
    // Told once; by name it is told again.
    let again = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "wait_seconds": 10 }),
    )
    .await;
    assert_eq!(
        (&again["subagents"], &again["finished"]),
        (&json!([]), &json!(["look-around"]))
    );
    let again = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "names": ["look-around"] }),
    )
    .await;
    assert_eq!(named(&again, "look-around")["answer"], "done");

    // It is a subagent of the chat, not a chat of its own, and takes its sandbox from it.
    let service = desktop.backend.settings.subagents().unwrap();
    let rows = service.list_descendants(&chat).await.unwrap();
    let id = rows[0]["id"].as_str().unwrap();
    let (header, events) = desktop.backend.read_session(id).await.unwrap();
    assert_eq!(header.origin, Some(CoreOrigin::Subagent));
    assert_eq!(
        header.parent_session,
        Some(CoreSessionId::from(chat.as_str()))
    );
    let last = |kind: &str, key: &str| {
        events
            .iter()
            .rfind(|event| event.kind == kind)
            .map(|event| event.data[key].clone())
    };
    assert_eq!(last("sandbox/mode", "mode"), Some(json!("workspace-write")));
    assert_eq!(last("approval/policy", "policy"), Some(json!("never")));

    // More work with another model. Nobody has its chat open, so it is loaded
    // for this work only.
    let sent = json!({ "name": "look-around", "message": "Go on", "model": "fixture/beta" });
    ask(&desk, &chat, "message_subagent", sent).await;
    let told = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "wait_seconds": 10 }),
    )
    .await;
    assert_eq!(named(&told, "look-around")["model"], "fixture/beta");
    assert_eq!(named(&told, "look-around")["answer"], "done", "{told}");
    assert_eq!(
        desktop.model.0.lock().unwrap().last().unwrap()["model"],
        "beta"
    );

    // It stays loaded while its chat is open.
    let _open = desktop.backend.chat_residency.follow(id);
    let sent = json!({ "name": "look-around", "message": "And this" });
    ask(&desk, &chat, "message_subagent", sent).await;
    let wait = json!({ "wait_seconds": 10 });
    let told = ask(&desk, &chat, "check_subagents", wait).await;
    assert_eq!(named(&told, "look-around")["state"], "finished", "{told}");

    // What a subagent says to its lead is kept for the caller.
    service
        .send_message(
            desktop.agent(id),
            &chat,
            json!([{ "type": "text", "text": "Which branch?" }]),
        )
        .await
        .unwrap();
    let told = ask(&desk, &chat, "check_subagents", json!({})).await;
    assert!(
        told["messages"][0]
            .as_str()
            .unwrap()
            .contains("Which branch?"),
        "{told}"
    );

    let events = desktop.agent(&chat).events();
    assert!(!events.iter().any(|event| event.kind == "turn/start"));
    assert!(events.iter().any(|event| {
        event.kind == "session/title" && event.data["title"] == "Claude Code: project"
    }));
    desktop.close().await;
}

/// The person looks at a chat in DSH, so its subagents ask as the chat does.
#[tokio::test(flavor = "multi_thread")]
async fn a_subagent_of_a_chat_in_dsh_asks_as_the_chat_does() {
    let desktop = DesktopProfile::open().await;
    let service = desktop.backend.settings.subagents().unwrap();
    service.set_approval_pinned(true);
    let desk = SubagentDesk::new(&desktop.backend);
    let chat = desktop.chat().await;
    let policy = json!({ "policy": "ask" });
    chat.append_event("approval/policy", policy).unwrap();
    let id = chat.id().to_string();
    let given = json!({ "title": "Look around", "task": "Look at the code" });
    let caller = Caller::Inside { unread: &|| false };
    let started = desk.call(&id, caller, "start_subagent", &given).await;
    assert!(started.is_ok());

    let rows = service.list_descendants(&id).await.unwrap();
    let child = desktop.agent(rows[0]["id"].as_str().unwrap());
    let events = child.events();
    let policy = events.iter().rfind(|event| event.kind == "approval/policy");
    assert_eq!(policy.unwrap().data["policy"], "ask");
    desktop.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn subagents_beyond_the_limit_wait_for_a_place() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;
    let calls = (0..10).map(|count| {
        let (desk, chat) = (desk.clone(), chat.clone());
        async move {
            let given = json!({ "title": "Part", "task": format!("HOLD {count}") });
            ask(&desk, &chat, "start_subagent", given).await
        }
    });
    let started = futures::future::join_all(calls).await;
    let of = |state: &str| {
        let rows = started.iter().filter(|row| row["state"] == state);
        rows.map(|row| row["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let (working, waiting) = (of("working"), of("waiting_for_place"));
    assert_eq!((working.len(), waiting.len()), (8, 2), "{started:?}");

    // A place that becomes free goes to the oldest one that waits; one that is stopped first never starts.
    ask(
        &desk,
        &chat,
        "message_subagent",
        json!({ "name": waiting[1], "message": "And more" }),
    )
    .await;
    let stopped = ask(
        &desk,
        &chat,
        "stop_subagents",
        json!({ "names": [working[0], waiting[0]] }),
    )
    .await;
    assert_eq!(stopped["stopped"].as_array().unwrap().len(), 2);
    let told = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "names": [working[0], waiting[0], waiting[1]], "wait_seconds": 0 }),
    )
    .await;
    let state = |name: &str| named(&told, name)["state"].clone();
    assert_eq!(
        (state(&working[0]), state(&waiting[0]), state(&waiting[1])),
        (json!("stopped"), json!("stopped"), json!("working"))
    );
    let mut started = false;
    for _ in 0..100 {
        started = json!(*desktop.model.0.lock().unwrap())
            .to_string()
            .contains("And more");
        if started {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(started, "the message reached the subagent with its task");

    desk.stop_all(&chat).await;
    let told = ask(&desk, &chat, "check_subagents", json!({})).await;
    assert!(
        told["working"].is_null() && told["waiting_for_place"].is_null(),
        "{told}"
    );
    desktop.close().await;
}

/// The limit is the one of the settings page, also for subagents that wait already.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_limit_counts_at_once() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;
    let limit = async |most: u32| {
        let patch = json!({ "maxActiveSubagents": most });
        let settings = &desktop.backend.settings;
        settings
            .update("subagent".into(), patch, None)
            .await
            .unwrap();
    };
    let counts = async || {
        let now = json!({ "wait_seconds": 0 });
        let told = ask(&desk, &chat, "check_subagents", now).await;
        let count = |list: &str| told[list].as_array().map_or(0, Vec::len);
        (count("working"), count("waiting_for_place"))
    };
    limit(2).await;
    for part in 0..14 {
        let given = json!({ "title": "Part", "task": format!("HOLD {part}") });
        ask(&desk, &chat, "start_subagent", given).await;
    }
    assert_eq!(counts().await, (2, 12));
    limit(5000).await;
    for _ in 0..100 {
        if counts().await == (14, 0) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(counts().await, (14, 0));
    // A lower one stops nobody.
    limit(1).await;
    assert_eq!(counts().await, (14, 0));
    desk.stop_all(&chat).await;
    desktop.close().await;
}

/// A new conversation takes an empty chat, and this one never has a turn.
#[tokio::test(flavor = "multi_thread")]
async fn the_chat_that_holds_subagents_is_not_an_empty_one() {
    let desktop = DesktopProfile::open().await;
    let blank = async |id: &str| {
        let list = desktop.backend.session_list().await.unwrap();
        let rows = list["items"].as_array().unwrap().clone();
        let row = rows.into_iter().find(|row| row["sessionId"] == id);
        row.unwrap()["blank"].clone()
    };
    let (_desk, chat) = outside(&desktop).await;
    assert_eq!(
        blank(&chat).await,
        json!(false),
        "before its first subagent"
    );
    let empty = desktop
        .backend
        .session_create(SessionCreateRequest::default())
        .await
        .unwrap();
    assert_eq!(
        blank(empty["sessionId"].as_str().unwrap()).await,
        json!(true)
    );
    desktop.close().await;
}

/// The person can open that chat and write in it, which makes it a chat like any other.
#[tokio::test(flavor = "multi_thread")]
async fn subagents_report_to_the_chat_once_its_own_model_leads_them() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;
    let service = desktop.backend.settings.subagents().unwrap();
    let id = CoreSessionId::from(chat.as_str());
    ask(&desk, &chat, "check_subagents", json!({})).await;
    assert!(service.leads_elsewhere(&id));
    let caller = Caller::Inside { unread: &|| false };
    let told = desk
        .call(&chat, caller, "check_subagents", &json!({}))
        .await;
    assert!(told.is_ok());
    assert!(!service.leads_elsewhere(&id));
    desktop.close().await;
}

/// Claude reads a message only after its calls, so one that waits gives way.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_from_the_person_ends_the_wait_for_subagents() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;
    let given = json!({ "title": "Part", "task": "HOLD 1" });
    ask(&desk, &chat, "start_subagent", given).await;
    let wrote = std::sync::atomic::AtomicBool::new(false);
    let unread = || wrote.load(std::sync::atomic::Ordering::SeqCst);
    let caller = Caller::Inside { unread: &unread };
    let given = json!({ "wait_seconds": 600 });
    let begun = std::time::Instant::now();
    let person = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        wrote.store(true, std::sync::atomic::Ordering::SeqCst);
        desk.look();
    };
    let (told, ()) = tokio::join!(desk.call(&chat, caller, "check_subagents", &given), person);
    let told = told.unwrap_or_else(|error| panic!("{}", error.message));
    let took = begun.elapsed();
    assert!(took >= Duration::from_millis(300), "it waited: {took:?}");
    assert!(
        took < Duration::from_millis(1500),
        "it ended at once: {took:?}"
    );
    assert_eq!(told["working"], json!(["part"]), "the subagent goes on");
    assert!(told["user_message"].is_string(), "{told}");

    // One that was written just before the call does not wait either.
    let begun = std::time::Instant::now();
    let told = desk.call(&chat, caller, "check_subagents", &given).await;
    assert!(begun.elapsed() < Duration::from_millis(1500));
    assert!(told.is_ok_and(|told| told["user_message"].is_string()));

    // Once Claude has read it, a call waits as before.
    wrote.store(false, std::sync::atomic::Ordering::SeqCst);
    let begun = std::time::Instant::now();
    let given = json!({ "wait_seconds": 1 });
    let told = desk.call(&chat, caller, "check_subagents", &given).await;
    assert!(begun.elapsed() >= Duration::from_secs(1));
    assert!(told.is_ok_and(|told| told["user_message"].is_null()));
    desk.stop_all(&chat).await;
    desktop.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn models_are_found_by_words_and_a_wrong_one_starts_nothing() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;
    let listed = ask(
        &desk,
        "",
        "list_models",
        json!({ "search": "FIXTURE beta" }),
    )
    .await;
    assert_eq!(listed["models"], json!(["fixture/beta: Beta, fixture"]));
    assert_eq!(listed["default"], "fixture/alpha");
    for (given, reason) in [
        (json!({ "model": "fixture/gamma" }), "list_models"),
        (json!({ "effort": "huge" }), "no effort"),
    ] {
        let mut call = json!({ "title": "T", "task": "Do it" });
        call.as_object_mut()
            .unwrap()
            .extend(given.as_object().unwrap().clone());
        let refused = desk
            .call(&chat, Caller::Outside, "start_subagent", &call)
            .await
            .unwrap_err();
        assert!(refused.message.contains(reason), "{}", refused.message);
    }
    ask(
        &desk,
        &chat,
        "start_subagent",
        json!({ "title": "T", "task": "Do it", "model": "beta" }),
    )
    .await;
    let told = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "wait_seconds": 10 }),
    )
    .await;
    assert_eq!(named(&told, "t")["model"], "fixture/beta");
    assert_eq!(desktop.model.0.lock().unwrap().len(), 1);
    desktop.close().await;
}

/// A chat closed and opened again, as after a restart of DSH.
#[tokio::test(flavor = "multi_thread")]
async fn subagents_of_an_earlier_run_are_still_known_and_can_go_on() {
    let desktop = DesktopProfile::open().await;
    let (desk, chat) = outside(&desktop).await;
    ask(
        &desk,
        &chat,
        "start_subagent",
        json!({ "title": "Look", "task": "Look at the code" }),
    )
    .await;
    ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "wait_seconds": 10 }),
    )
    .await;
    drop(desk);
    desktop.backend.unload_idle_chats(Duration::ZERO).await;

    let desk = SubagentDesk::new(&desktop.backend);
    assert!(desk.has_chat(&chat).await.unwrap());
    assert!(!desk.has_chat("absent").await.unwrap());
    desk.hold(&chat).unwrap();
    let told = ask(&desk, &chat, "check_subagents", json!({})).await;
    assert_eq!(told["finished"], json!(["look"]));
    ask(
        &desk,
        &chat,
        "message_subagent",
        json!({ "name": "look", "message": "Go on" }),
    )
    .await;
    let told = ask(
        &desk,
        &chat,
        "check_subagents",
        json!({ "wait_seconds": 10 }),
    )
    .await;
    assert_eq!(named(&told, "look")["state"], "finished");
    assert_eq!(desktop.model.0.lock().unwrap().len(), 2);
    let next = ask(
        &desk,
        &chat,
        "start_subagent",
        json!({ "title": "Look", "task": "Again" }),
    )
    .await;
    assert_eq!(next["name"], "look-2");
    desktop.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_sandbox_or_a_folder_there_is_no_chat() {
    let desktop = DesktopProfile::open().await;
    let desk = SubagentDesk::new(&desktop.backend);
    let folder = folder(&desktop);
    assert!(
        desk.open_chat("Claude Code", &format!("{folder}/absent"))
            .await
            .is_err()
    );
    // No permission service, so the chat's sandbox cannot be set.
    assert!(desk.open_chat("Claude Code", &folder).await.is_err());
    assert!(desktop.model.0.lock().unwrap().is_empty());
    desktop.close().await;
}
