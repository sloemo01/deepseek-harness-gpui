//! Claude Code is a shell script, and `stand_in_sdk.mjs` takes the place of
//! Anthropic's Agent SDK. The helper between them is the real one.

use std::{os::unix::fs::PermissionsExt, path::Path, time::Duration};

use dsh_prelude::serde_json::json;

use super::*;
use crate::chat::session::Place;

pub(in super::super) fn helper() -> Helper {
    let node = std::env::var_os("DSH_NODE_EXECUTABLE").filter(|node| !node.is_empty());
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/chat/stand_in_sdk.mjs");
    Helper::new(node.unwrap_or_else(|| "node".into()).into(), sdk)
}

fn stand_in(folder: &Path, script: &str) -> Start {
    let program = folder.join("claude");
    std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    Start {
        helper: helper(),
        program,
        environment: vec![("PATH".into(), "/usr/bin:/bin".into())],
        folder: folder.to_owned(),
        title: None,
        folders: Vec::new(),
        instructions: None,
        conversation: Conversation::New("n1".into()),
        model: "opus".into(),
        effort: None,
        permission_mode: "default".into(),
        tool_server: None,
    }
}

pub(in super::super) fn place(folder: &Path, script: &str) -> Place {
    let start = stand_in(folder, script);
    Place {
        helper: start.helper,
        program: start.program,
        environment: start.environment,
        folder: start.folder,
        title: None,
        folders: Vec::new(),
        instructions: Some("Be short.".into()),
    }
}

async fn alive_after_a_moment(pid: libc::pid_t) -> bool {
    for _ in 0..250 {
        // SAFETY: signal 0 only asks whether the process exists.
        if unsafe { libc::kill(pid, 0) } != 0 {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

async fn written_pid(folder: &Path) -> libc::pid_t {
    loop {
        if let Ok(text) = std::fs::read_to_string(folder.join("pid"))
            && let Ok(pid) = text.trim().parse()
        {
            return pid;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[test]
fn a_chat_starts_continues_or_copies_a_conversation() {
    let folder = tempfile::tempdir().unwrap();
    let mut start = stand_in(folder.path(), "");
    let request = start.request();
    let options = &request["options"];
    assert_eq!(options["sessionId"], "n1");
    assert_eq!(options["model"], "opus");
    assert_eq!(options["env"], json!({ "PATH": "/usr/bin:/bin" }));
    for absent in [
        "effort",
        "resume",
        "allowedTools",
        "allowDangerouslySkipPermissions",
        "sandbox",
    ] {
        assert!(options[absent].is_null(), "{absent}");
    }

    // Without questions, commands stay in Claude Code's sandbox.
    start.permission_mode = IN_FOLDERS.into();
    let options = &start.request()["options"];
    assert_eq!(options["permissionMode"], "acceptEdits");
    assert_eq!(options["sandbox"]["enabled"], true);
    assert_eq!(options["sandbox"]["allowUnsandboxedCommands"], false);

    start.effort = Some("high".into());
    start.permission_mode = FULL_ACCESS.into();
    start.tool_server = Some("dsh".into());
    start.conversation = Conversation::Resume("n1".into());
    let request = start.request();
    let options = &request["options"];
    assert_eq!(options["resume"], "n1");
    assert!(options["sessionId"].is_null());
    assert_eq!(options["effort"], "high");
    assert_eq!(options["permissionMode"], "bypassPermissions");
    assert_eq!(options["allowDangerouslySkipPermissions"], true);
    assert_eq!(options["allowedTools"], json!(["mcp__dsh__*"]));
    assert_eq!(request["toolServer"], "dsh");

    start.conversation = Conversation::Fork {
        from: "n1".into(),
        until: Some("m3".into()),
        id: "n2".into(),
    };
    let options = &start.request()["options"];
    let copy = ["resume", "resumeSessionAt", "sessionId", "forkSession"].map(|name| &options[name]);
    assert_eq!(
        copy,
        [&json!("n1"), &json!("m3"), &json!("n2"), &json!(true)]
    );
}

#[test]
fn one_answer_has_no_tools_and_leaves_nothing_behind() {
    let folder = tempfile::tempdir().unwrap();
    let mut start = stand_in(folder.path(), "");
    start.conversation = Conversation::Once;
    start.instructions = Some("Be short.".into());
    let request = start.request();
    let options = &request["options"];
    assert_eq!(options["tools"], json!([]));
    assert_eq!(options["persistSession"], false);
    assert_eq!(options["settings"]["disableAllHooks"], true);
    assert!(options["sessionId"].is_null());
    assert_eq!(request["systemPrompt"]["append"], "Be short.");
}

#[tokio::test]
async fn messages_go_both_ways_and_nothing_stays_after_the_end() {
    let folder = tempfile::tempdir().unwrap();
    let script = r#"sleep 300 & echo $! > pid; read -r first
while read -r line; do printf '{"type":"result","is_error":false,"result":"%s"}\n' "${#line}"; done"#;
    let (process, mut received) = Process::start(&stand_in(folder.path(), script)).unwrap();
    for text in ["one", "another"] {
        let message = json!({ "type": "user", "text": text });
        let length = message.to_string().len().to_string();
        assert!(process.send(message));
        let Some(Received::Ended(ended)) = received.recv().await else {
            panic!("no answer");
        };
        assert_eq!(ended.text, length);
    }
    let left_behind = written_pid(folder.path()).await;
    process.finish().await;
    assert!(!alive_after_a_moment(left_behind).await);
    assert_eq!(received.recv().await, None);
}

#[tokio::test]
async fn a_program_that_does_not_leave_is_ended_with_its_handle() {
    let folder = tempfile::tempdir().unwrap();
    let script = "trap '' TERM; echo $$ > pid; while :; do sleep 1; done";
    let (process, _received) = Process::start(&stand_in(folder.path(), script)).unwrap();
    let pid = written_pid(folder.path()).await;
    drop(process);
    assert!(!alive_after_a_moment(pid).await);
}

#[tokio::test]
async fn a_failed_start_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let script = "echo 'error: unknown option' >&2; exit 1";
    let (_process, mut received) = Process::start(&stand_in(folder.path(), script)).unwrap();
    let failed = Received::Failed {
        kind: "start_failed".into(),
        text: "error: unknown option".into(),
    };
    assert_eq!(received.recv().await, Some(failed));
    assert_eq!(received.recv().await, None);
}

#[tokio::test]
async fn chats_share_one_program_that_ends_with_the_last() {
    let folders = [(); 2].map(|()| tempfile::tempdir().unwrap());
    let script = "echo $PPID > pid; read -r first; while read -r line; do printf '{\"type\":\"result\",\"result\":\"'$NAME'\"}\\n'; done";
    let helper = helper();
    let open = |at: usize| {
        let mut start = stand_in(folders[at].path(), script);
        start.helper = helper.clone();
        start
            .environment
            .push(("NAME".into(), at.to_string().into()));
        Process::start(&start).unwrap()
    };
    let (first, mut from_first) = open(0);
    let (second, mut from_second) = open(1);
    let program = written_pid(folders[0].path()).await;
    assert_eq!(written_pid(folders[1].path()).await, program);
    for (process, received, name) in [
        (&second, &mut from_second, "1"),
        (&first, &mut from_first, "0"),
    ] {
        assert!(process.send(json!({ "type": "user" })));
        let Some(Received::Ended(ended)) = received.recv().await else {
            panic!("no answer");
        };
        assert_eq!(ended.text, name);
    }
    first.finish().await;
    assert!(!first.send(json!({ "type": "user" })));
    assert!(
        second.send(json!({ "type": "user" })),
        "the other chat goes on"
    );
    assert!(from_second.recv().await.is_some());
    second.finish().await;
    assert!(!alive_after_a_moment(program).await);

    std::fs::remove_file(folders[0].path().join("pid")).unwrap();
    let (_third, _received) = open(0);
    assert_ne!(
        written_pid(folders[0].path()).await,
        program,
        "a later chat starts it again"
    );
}

#[tokio::test]
async fn chats_end_when_their_program_is_killed() {
    let folder = tempfile::tempdir().unwrap();
    let script = "echo $PPID > pid; read -r first; read -r line";
    let (process, mut received) = Process::start(&stand_in(folder.path(), script)).unwrap();
    let program = written_pid(folder.path()).await;
    // SAFETY: the pid is the helper this test started.
    unsafe { libc::kill(program, libc::SIGKILL) };
    assert_eq!(received.recv().await, None);
    assert!(!process.send(json!({ "type": "user" })));
}

#[tokio::test]
async fn only_the_named_conversations_are_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let file = |id: &str| folder.path().join(format!("{id}.jsonl"));
    for id in ["one", "two", "three"] {
        std::fs::write(file(id), "{}").unwrap();
    }
    let environment = vec![
        ("PATH".into(), std::env::var_os("PATH").unwrap()),
        ("CLAUDE_CONFIG_DIR".into(), folder.path().into()),
    ];
    let forget = async |ids: [&str; 2]| {
        let ids = ids.map(str::to_owned);
        helper().forget(&ids, environment.clone()).await
    };
    assert_eq!(forget(["one", "gone"]).await, Ok(()));
    assert!(!file("one").exists());

    std::fs::create_dir(file("folder")).unwrap();
    let refused = forget(["folder", "two"]).await.unwrap_err();
    assert!(refused.starts_with("folder: "), "{refused}");
    assert!(!file("two").exists());
    assert!(file("three").exists());
}
