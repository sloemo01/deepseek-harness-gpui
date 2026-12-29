//! The recordings are Claude Code 2.1.357 against a made-up model server.

use dsh_prelude::serde_json;

use super::*;

fn recording(name: &str) -> Vec<Received> {
    let text = match name {
        "steer" => include_str!("recordings/steer.jsonl"),
        "stop" => include_str!("recordings/stop.jsonl"),
        "deny" => include_str!("recordings/deny.jsonl"),
        "two" => include_str!("recordings/two.jsonl"),
        "agent" => include_str!("recordings/agent.jsonl"),
        "nologin" => include_str!("recordings/nologin.jsonl"),
        "fail" => include_str!("recordings/fail.jsonl"),
        "overloaded" => include_str!("recordings/overloaded.jsonl"),
        "lost" => include_str!("recordings/lost.jsonl"),
        "ask" => include_str!("recordings/ask.jsonl"),
        "tools" => include_str!("recordings/tools.jsonl"),
        "background" => include_str!("recordings/background.jsonl"),
        "commands" => include_str!("recordings/commands.jsonl"),
        _ => unreachable!("no recording {name}"),
    };
    let messages = text.lines().map(|line| serde_json::from_str(line).unwrap());
    messages.map(|message| read(&message)).collect()
}

fn ends(received: &[Received]) -> Vec<&Ended> {
    received
        .iter()
        .filter_map(|one| match one {
            Received::Ended(ended) => Some(ended),
            _ => None,
        })
        .collect()
}

fn position(received: &[Received], wanted: impl Fn(&Received) -> bool) -> usize {
    received.iter().position(wanted).expect("in the recording")
}

fn written(received: &[Received]) -> String {
    received
        .iter()
        .filter_map(|one| match one {
            Received::Piece(Piece::Text { text, .. }) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_steered_message_is_read_after_the_running_call_and_before_the_next_reply() {
    let received = recording("steer");
    let states: Vec<_> = received
        .iter()
        .filter_map(|one| match one {
            Received::Message { id, state } => Some((id.clone(), *state)),
            _ => None,
        })
        .collect();
    let (first, steered) = (states[0].0.clone(), states[2].0.clone());
    assert_ne!(first, steered);
    use MessageState::*;
    assert_eq!(
        states,
        [
            (first.clone(), Queued),
            (first.clone(), Started),
            (steered.clone(), Queued),
            (steered.clone(), Started),
            (steered.clone(), Completed),
            (first, Completed),
        ]
    );
    let result = position(&received, |one| matches!(one, Received::ToolResults(_)));
    let read = position(&received, |one| {
        *one == Received::Message {
            id: steered.clone(),
            state: Started,
        }
    });
    let second = received
        .iter()
        .rposition(|one| matches!(one, Received::Piece(Piece::Begin { .. })));
    assert!(result < read && read < second.unwrap());
    assert_eq!(ends(&received).len(), 1);
}

#[test]
fn a_reply_arrives_in_pieces_with_its_call_and_tokens() {
    let received = recording("deny");
    let call = received.iter().find_map(|one| match one {
        Received::Piece(Piece::Block {
            kind: Block::Tool { id, name },
            ..
        }) => Some((id, name)),
        _ => None,
    });
    let (id, name) = call.unwrap();
    assert_eq!(name, "Bash");
    let arguments: String = received
        .iter()
        .filter_map(|one| match one {
            Received::Piece(Piece::Input { json, .. }) => Some(json.as_str()),
            _ => None,
        })
        .collect();
    let arguments: Value = serde_json::from_str(&arguments).unwrap();
    let asked = received.iter().find_map(|one| match one {
        Received::Ask(ask) => Some(ask),
        _ => None,
    });
    let asked = asked.unwrap();
    assert_eq!((&asked.call, &asked.tool), (id, name));
    assert_eq!(asked.input, arguments);
    assert!(!asked.suggestions.is_empty());
    let tokens = received.iter().find_map(|one| match one {
        Received::Piece(Piece::Stopped { reason, tokens }) => Some((reason.clone(), *tokens)),
        _ => None,
    });
    let tokens_of_reply = Tokens {
        input: 120,
        output: 42,
        cache_read: 5000,
        cache_write: 300,
    };
    assert_eq!(tokens, Some((Some("tool_use".into()), tokens_of_reply)));
    let done = received.iter().find_map(|one| match one {
        Received::ToolResults(done) => Some(done),
        _ => None,
    });
    let done = &done.unwrap()[0];
    assert_eq!((&done.call, done.is_error), (id, true));
    assert_eq!(done.content[0]["text"], "The person said no.");
}

#[test]
fn an_interrupted_reply_ends_and_the_next_message_is_answered() {
    let received = recording("stop");
    let ends = ends(&received);
    assert_eq!(ends[0].reason.as_deref(), Some("aborted_streaming"));
    assert!(ends[0].is_error);
    assert_eq!(ends[1].reason.as_deref(), Some("completed"));
    assert!(!ends[1].is_error);
    let cut_off =
        |one: &Received| matches!(one, Received::Piece(Piece::Stopped { reason: None, .. }));
    assert!(received.iter().any(cut_off));
}

#[test]
fn an_agent_of_claude_stays_out_of_the_reply_and_its_end_starts_another_one() {
    let received = recording("agent");
    assert!(!written(&received).contains("say hi"));
    let starts = received
        .iter()
        .filter(|one| matches!(one, Received::Started { .. }));
    assert_eq!((starts.count(), ends(&received).len()), (2, 2));
    let notices: Vec<_> = received
        .iter()
        .filter_map(|one| match one {
            Received::Agent(notice) => Some(notice),
            _ => None,
        })
        .collect();
    let [started, finished] = notices[..] else {
        panic!("{notices:?}");
    };
    assert_eq!((&started.id, &started.done), (&finished.id, &None));
    assert_eq!(started.call, finished.call);
    assert_eq!(finished.done.as_ref().unwrap().status, "completed");
    // Nobody sent a second message.
    let messages = received.iter().filter(|one| {
        matches!(
            one,
            Received::Message {
                state: MessageState::Started,
                ..
            }
        )
    });
    assert_eq!(messages.count(), 1);
}

#[test]
fn a_command_moved_to_the_background_is_known_as_such() {
    let received = recording("background");
    let moves: Vec<_> = received
        .iter()
        .filter_map(|one| match one {
            Received::Agent(notice) => Some((notice.background, notice.done.is_some())),
            _ => None,
        })
        .collect();
    assert_eq!(moves, [(false, false), (true, false), (true, true)]);
}

#[test]
fn a_workflow_is_work_in_the_background_and_its_question_says_what_it_does() {
    let started = json!({
        "type": "system", "subtype": "task_started", "task_id": "w1", "run_id": "r1",
        "tool_use_id": "toolu_1", "description": "Check two things",
        "task_type": "local_workflow", "workflow_name": "small-check", "prompt": "export const meta = {}"
    });
    let Received::Agent(notice) = read(&started) else {
        panic!("no notice");
    };
    assert!(notice.workflow && notice.background);
    assert_eq!(
        (notice.title.as_str(), notice.prompt),
        ("Check two things", None)
    );

    let asks = json!({
        "type": "control_request", "request_id": "q1",
        "request": {
            "subtype": "can_use_tool", "tool_name": "Workflow", "tool_use_id": "toolu_1",
            "input": { "script": "export const meta = {}" }, "description": "Check two things"
        }
    });
    let Received::Ask(ask) = read(&asks) else {
        panic!("no question");
    };
    assert_eq!(ask.about.as_deref(), Some("Check two things"));
}

#[test]
fn only_commands_and_agents_that_claude_waits_for_can_be_moved() {
    let call = |name: &str, input: Value| {
        let block = json!({ "type": "tool_use", "id": name, "name": name, "input": input });
        let line = json!({ "type": "assistant", "message": { "id": "m", "content": [block] } });
        let Received::Written { calls, .. } = read(&line) else {
            panic!("no reply");
        };
        calls[0].movable
    };
    assert!(call("Bash", json!({ "command": "make" })));
    assert!(call("Agent", json!({ "run_in_background": false })));
    assert!(!call(
        "Bash",
        json!({ "command": "make", "run_in_background": true })
    ));
    assert!(!call("Edit", json!({})));
}

#[test]
fn the_hosts_own_tools_are_called_through_the_same_streams() {
    let received = recording("tools");
    let asked: Vec<_> = received
        .iter()
        .map(|one| match one {
            Received::ToolServer { request, message } => (request, message),
            other => panic!("{other:?}"),
        })
        .collect();
    let methods: Vec<_> = asked
        .iter()
        .map(|(_, message)| &message["method"])
        .collect();
    assert_eq!(
        methods[..3],
        ["initialize", "notifications/initialized", "tools/list"]
    );
    let (request, call) = asked.last().unwrap();
    assert_eq!(call["params"]["name"], "start_subagent");
    let answer = tool_server(request, &call["id"], json!({ "content": [] }));
    let response = &answer["response"];
    assert_eq!(response["request_id"], **request);
    assert_eq!(
        response["response"]["mcp_response"],
        json!({ "jsonrpc": "2.0", "id": call["id"], "result": { "content": [] } })
    );
    let (request, notification) = asked[1];
    let answer = tool_server(request, &notification["id"], json!({}));
    assert!(
        answer["response"]["response"]["mcp_response"]
            .get("id")
            .is_none()
    );
}

#[test]
fn a_missing_sign_in_a_refused_request_and_a_lost_session_say_what_is_wrong() {
    let received = recording("nologin");
    let failed = received.iter().find_map(|one| match one {
        Received::Failed { kind, .. } => Some(kind.as_str()),
        _ => None,
    });
    assert_eq!(failed, Some("authentication_failed"));
    assert_eq!(ends(&received)[0].reason.as_deref(), Some("api_error"));

    let received = recording("fail");
    let end = ends(&received)[0];
    assert_eq!((end.status, end.is_error), (Some(400), true));
    assert_eq!(end.text, "API Error: 400 pretend failure");

    let received = recording("lost");
    assert!(
        ends(&received)[0]
            .text
            .starts_with("No conversation found with session ID")
    );
}

#[test]
fn a_compaction_says_how_it_ended() {
    let received = recording("commands");
    let states = received.iter().filter_map(|one| match one {
        Received::Compaction(state) => Some(state.clone()),
        _ => None,
    });
    assert_eq!(
        states.collect::<Vec<_>>(),
        [Compaction::Started, Compaction::Done]
    );

    let failed = |error: Value| {
        read(&json!({
            "type": "system", "subtype": "status", "status": null,
            "compact_result": "failed", "compact_error": error,
        }))
    };
    let why = |text: &str| Received::Compaction(Compaction::Failed(text.to_owned()));
    assert_eq!(failed(json!("no room")), why("no room"));
    assert_eq!(
        failed(Value::Null),
        why("Claude Code could not compact the conversation.")
    );
}

#[test]
fn a_repeated_request_says_why_it_failed() {
    let received = recording("overloaded");
    let retries = received.iter().filter_map(|one| match one {
        Received::Retry(retry) => Some(retry),
        _ => None,
    });
    let first = Retry {
        attempt: 1,
        attempts: 10,
        wait_ms: 589,
        reason: "The Claude API is overloaded.".to_owned(),
    };
    assert_eq!(retries.clone().next(), Some(&first));
    assert_eq!(retries.count(), 2);

    let reason = |error: &str, status: Value, limit: Value| {
        let message = json!({
            "type": "system", "subtype": "api_retry", "attempt": 1, "max_retries": 10,
            "retry_delay_ms": 500, "error": error, "error_status": status, "usage_limit": limit,
        });
        let Received::Retry(retry) = read(&message) else {
            panic!("no retry")
        };
        retry.reason
    };
    assert_eq!(
        reason("unknown", json!(502), Value::Null),
        "The Claude API answered with an error (502)."
    );
    assert_eq!(
        reason("unknown", Value::Null, Value::Null),
        "The Claude API did not answer."
    );
    assert_eq!(
        reason("rate_limit", json!(429), json!({ "resets_at": 1 })),
        "The usage limit of Claude is reached."
    );
}

#[test]
fn a_reached_limit_says_when_it_resets() {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    let limit = |window: &str, seconds: i64| {
        let limit = Limit {
            reached: true,
            window: Some(window.to_owned()),
            resets_at: Some(now + seconds),
            utilization: None,
        };
        limit.to_string()
    };
    assert_eq!(
        limit("five_hour", 7_530),
        "The 5-hour usage limit of Claude is reached. It resets in 2h 6m. Send the message again after that."
    );
    assert!(
        limit("seven_day_opus", 90_000)
            .contains("7-day usage limit of Claude is reached. It resets in 1d 1h.")
    );
    assert_eq!(
        limit("overage", -5),
        "The usage limit of Claude is reached. Send the message again once it resets."
    );
}

#[test]
fn a_question_is_withdrawn_when_the_work_is_stopped() {
    let received = recording("ask");
    let asked = received.iter().find_map(|one| match one {
        Received::Ask(ask) => Some(ask.request.clone()),
        _ => None,
    });
    let request = asked.unwrap();
    assert!(received.contains(&Received::AskWithdrawn { request }));
}

#[test]
fn a_usage_limit_counts_as_reached_only_when_requests_are_refused() {
    let line = |info: Value| read(&json!({ "type": "rate_limit_event", "rate_limit_info": info }));
    let refused =
        json!({ "status": "rejected", "rateLimitType": "five_hour", "resetsAt": 1798320000 });
    let limit = Limit {
        reached: true,
        window: Some("five_hour".into()),
        resets_at: Some(1_798_320_000),
        utilization: None,
    };
    assert_eq!(line(refused), Received::Limit(limit));
    for info in [
        json!({ "status": "allowed_warning" }),
        json!({ "status": "rejected", "isUsingOverage": true }),
    ] {
        assert!(matches!(
            line(info),
            Received::Limit(Limit { reached: false, .. })
        ));
    }
}

#[test]
fn a_rate_limit_event_keeps_its_reported_utilization() {
    let sample = read(&json!({
        "type": "rate_limit_event",
        "rate_limit_info": {"status": "allowed", "rateLimitType": "five_hour", "utilization": 0.42},
    }));
    assert_eq!(sample, Received::Limit(Limit {
        reached: false, window: Some("five_hour".into()), resets_at: None, utilization: Some(0.42),
    }));
}

#[test]
fn a_decision_names_the_question_and_keeps_changes_in_the_session() {
    let ask = Ask {
        request: "r1".into(),
        tool: "Bash".into(),
        call: "c1".into(),
        input: json!({ "command": "ls" }),
        about: None,
        suggestions: vec![json!({ "type": "addRules", "destination": "localSettings" })],
        standing: true,
        agent: None,
    };
    let once = allow(&ask, ask.input.clone(), false);
    assert_eq!(once["response"]["request_id"], "r1");
    let decision = &once["response"]["response"];
    assert_eq!(decision["behavior"], "allow");
    assert_eq!(decision["updatedInput"], ask.input);
    assert!(decision.get("updatedPermissions").is_none());
    let always = allow(&ask, ask.input.clone(), true);
    let changes = &always["response"]["response"]["updatedPermissions"];
    assert_eq!(
        *changes,
        json!([{ "type": "addRules", "destination": "session" }])
    );
    // Claude Code suggests nothing for some tools.
    let plain = Ask {
        suggestions: Vec::new(),
        ..ask.clone()
    };
    let always = allow(&plain, ask.input.clone(), true);
    let changes = &always["response"]["response"]["updatedPermissions"];
    assert_eq!(changes[0]["rules"], json!([{ "toolName": "Bash" }]));
    assert_eq!(changes[0]["destination"], "session");
    let refused = deny(&ask, "No.");
    assert_eq!(refused["response"]["response"]["behavior"], "deny");
}
