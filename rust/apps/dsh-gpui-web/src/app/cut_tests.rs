//! One made-up log, loaded from every position, compared with watching all of it.
//! Every difference is collected and printed by kind.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::chat::ChatLine;
use super::*;

const TURNS: u64 = 5;
const SESSION: &str = "w2-fixture";
const OTHER: &str = "w2-other";
const CWD: &str = "/fixture/other";

#[derive(Default)]
struct Log {
    events: Vec<Value>,
    /// Lengths at which something is open, so a cut can lose it.
    points: Vec<(&'static str, usize)>,
}

impl Log {
    fn add(&mut self, kind: &str, data: Value) {
        let seq = self.events.len();
        let mut event =
            json!({"type": kind, "seq": seq, "time": 10_000 + seq * 1_000, "data": data});
        if matches!(
            kind,
            "user/message" | "assistant/message" | "tool/result" | "system/message"
        ) {
            event["surfaceOp"] = json!("append");
        }
        self.events.push(event);
    }

    fn mark(&mut self, name: &'static str) {
        self.points.push((name, self.events.len()));
    }

    fn user(&mut self, id: &str, kind: &str, text: &str) {
        self.add(
            "user/message",
            json!({"id": id, "role": "user", "source": {"kind": kind, "rpcId": format!("r-{id}")},
            "content": [{"type": "text", "text": text}]}),
        );
    }

    fn system(&mut self, turn: u64, text: &str) {
        self.add("system/message", json!({"turn": turn, "step": 1, "message": {"id": format!("sys-{turn}"),
            "role": "system", "content": [{"type": "text", "text": text}], "source": {"kind": "system-prompt",
            "sections": [{"name": "tools:sdk", "state": "active", "order": 5000, "contentIndex": 0}]}}}));
    }

    fn reply(&mut self, turn: u64, step: u64, content: Value) {
        let id = format!("a{}", self.events.len());
        self.add("assistant/message", json!({"turn": turn, "step": step, "stream": [],
            "usage": {"inputTokens": 10, "outputTokens": 2, "totalTokens": 12},
            "message": {"id": id, "role": "assistant",
                "source": {"kind": "model", "provider": "fixture", "model": "fixture"}, "content": content}}));
    }

    fn step_start(&mut self, turn: u64, step: u64) {
        self.add("step/start", json!({"turn": turn, "step": step}));
    }

    fn step_end(&mut self, turn: u64, step: u64) {
        self.add("step/end", json!({"turn": turn, "step": step}));
    }

    /// The reply that asks for `name` and the call it logs.
    fn call(&mut self, turn: u64, step: u64, id: &str, name: &str, arguments: Value) {
        self.reply(
            turn,
            step,
            json!([{"type": "reasoning", "text": format!("Think about {id}")},
            {"type": "tool-call", "id": id, "name": name, "arguments": arguments.to_string()}]),
        );
        self.add(
            "tool/call",
            json!({"turn": turn, "step": step, "callId": id, "name": name,
            "arguments": arguments.to_string()}),
        );
    }

    fn result(&mut self, turn: u64, step: u64, id: &str, text: &str) {
        self.add(
            "tool/result",
            json!({"turn": turn, "step": step, "message": {"id": format!("res-{id}"),
            "role": "tool", "toolCallId": id, "source": {"kind": "tool", "callId": id},
            "content": [{"type": "text", "text": text}]}}),
        );
    }

    fn work(&mut self, turn: u64, step: u64, name: &str) {
        let id = format!("c{turn}-{step}");
        self.step_start(turn, step);
        self.call(
            turn,
            step,
            &id,
            name,
            json!({"file_path": format!("file{turn}-{step}.txt"),
            "command": format!("echo {step}")}),
        );
        self.result(turn, step, &id, "ok");
        self.step_end(turn, step);
    }

    fn sub_call(&mut self, turn: u64, step: u64, parent: &str, id: &str, done: bool) {
        let kind = if done {
            "tool/ptc-dispatch"
        } else {
            "tool/ptc-dispatch-start"
        };
        let mut data = json!({"turn": turn, "step": step, "parentCallId": parent, "subCallId": id, "name": "write",
            "arguments": {"file_path": format!("{id}.txt")}});
        if done {
            data["content"] = json!([{"type": "text", "text": "written"}]);
            data["isError"] = json!(false);
        }
        self.add(kind, data);
    }

    fn retry(&mut self, turn: u64, step: u64) {
        self.add(
            "assistant/attempt",
            json!({"turn": turn, "step": step, "stream": [{"type": "chunk", "chunk": {
                "type": "usage", "usage": {"inputTokens": 5, "outputTokens": 2, "totalTokens": 7}
            }}]}),
        );
        self.add(
            "llm/retry",
            json!({"turn": turn, "step": step, "retryId": format!("retry{turn}"), "retry": 1,
            "delayMs": 500, "mode": "normal", "maxRetries": 3,
            "failure": {"code": "SERVER", "message": "busy"}}),
        );
    }

    fn retry_started(&mut self, turn: u64, step: u64) {
        self.add(
            "llm/retry-started",
            json!({"turn": turn, "step": step, "retryId": format!("retry{turn}"),
            "retry": 1}),
        );
    }

    fn inbox(
        &mut self,
        lane: &str,
        start: usize,
        removed: usize,
        inserted: &[(&str, &str)],
        canceled: bool,
    ) {
        let rows: Vec<_> = inserted
            .iter()
            .map(|(id, text)| json!({"id": id, "role": "user", "source": {"kind": "user", "rpcId": format!("r-{id}")},
                "content": [{"type": "text", "text": text}]}))
            .collect();
        let mut data = json!({"target": lane, "start": start, "inserted": rows});
        if removed > 0 {
            data["removedCount"] = json!(removed);
        }
        if canceled {
            data["outcome"] = json!("canceled");
        }
        self.add("agent/inbox/spliced", data);
    }

    fn turn_start(&mut self, turn: u64) {
        self.add("turn/start", json!({"turn": turn}));
    }

    fn turn_end(&mut self, turn: u64, reason: &str) {
        let mut data = json!({"turn": turn, "reason": {"kind": reason}});
        if reason == "error" {
            data["reason"]["error"] = json!({"code": "SERVER", "message": "it broke"});
        }
        self.add("turn/end", data);
    }
}

fn fixture() -> Log {
    let mut log = Log::default();
    let question =
        json!({"questions": [{"id": "q", "question": "Which one?", "options": [{"label": "A"}]}]});
    let answer = r#"{"answers":[{"id":"q","selected":["A"]}]}"#;

    log.turn_start(1);
    log.system(1, "You are a helper.");
    log.user("u1", "user", "prompt 1 please");
    for step in 1..=5 {
        log.work(1, step, if step % 2 == 0 { "write" } else { "read" });
    }
    log.step_start(1, 6);
    log.call(1, 6, "ask1", "ask_user_question", question.clone());
    log.result(1, 6, "ask1", answer);
    log.step_end(1, 6);
    log.step_start(1, 7);
    log.call(
        1,
        7,
        "show1",
        "present",
        json!({"files": [{"path": "report.md"}]}),
    );
    log.add(
        "deliverables/presented",
        json!({"turn": 1, "files": [{"path": "report.md"}]}),
    );
    log.result(1, 7, "show1", "shown");
    log.step_end(1, 7);
    log.step_start(1, 8);
    log.reply(1, 8, json!([{"type": "text", "text": "Answer one."}]));
    log.step_end(1, 8);
    log.add("workspace/changes", json!({"turn": 1}));
    log.turn_end(1, "completed");
    log.add("session/end-seed", json!({"inherited": true}));

    log.turn_start(2);
    log.system(2, "You are a careful helper.");
    log.add("workspace-root/change", json!({"cwd": CWD}));
    log.user("u2", "user", "prompt 2 please");
    log.add(
        "goal/change",
        json!({"kind": "goal/change", "version": 1, "operation": "create", "roundsStarted": 0,
            "createdAt": 54_000, "updatedAt": 54_000,
            "goal": {"id": "g1", "revision": 1, "objective": "finish", "phase": "active", "maxGoalRounds": 3}}),
    );
    log.add("plan/mode", json!({"active": true}));
    log.step_start(2, 1);
    log.call(
        2,
        1,
        "plan1",
        "exit_plan_mode",
        json!({"plan": "# The plan\n\nDo it."}),
    );
    log.result(2, 1, "plan1", "approved");
    log.step_end(2, 1);
    log.step_start(2, 2);
    log.call(
        2,
        2,
        "prog1",
        "run_code",
        json!({"description": "Write two files"}),
    );
    log.sub_call(2, 2, "prog1", "sub1", false);
    log.sub_call(2, 2, "prog1", "sub1", true);
    log.sub_call(2, 2, "prog1", "sub2", false);
    log.sub_call(2, 2, "prog1", "sub2", true);
    log.result(2, 2, "prog1", "done");
    log.step_end(2, 2);
    log.step_start(2, 3);
    log.retry(2, 3);
    log.retry_started(2, 3);
    log.reply(2, 3, json!([{"type": "text", "text": "Still here."}]));
    log.step_end(2, 3);
    log.add(
        "compaction/start",
        json!({"compactionId": "auto", "turn": 2}),
    );
    log.add(
        "compaction/summary",
        json!({"compactionId": "auto", "turn": 2, "shadowedTokenCount": 9,
        "shadowedSeqs": [1, 2]}),
    );
    log.add("compaction/end", json!({"compactionId": "auto", "turn": 2}));
    log.step_start(2, 4);
    log.call(
        2,
        4,
        "agent1",
        "subagent",
        json!({"description": "Look around"}),
    );
    log.add(
        "subagent/catalog",
        json!({"version": 3, "mode": "continuable",
        "childId": "w2-child", "childCreatedAt": 84_000, "label": "Look around", "name": "look"}),
    );
    log.result(
        2,
        4,
        "agent1",
        r#"{"id":"w2-child","name":"look","local":true}"#,
    );
    log.step_end(2, 4);
    log.step_start(2, 5);
    log.reply(2, 5, json!([{"type": "text", "text": "Answer two."}]));
    log.step_end(2, 5);
    log.add("workspace/changes", json!({"turn": 2}));
    log.turn_end(2, "completed");
    log.add(
        "command/run",
        json!({"commandId": "cmd1", "name": "compact"}),
    );
    log.add(
        "compaction/start",
        json!({"compactionId": "man", "sourceCommandId": "cmd1"}),
    );
    log.add(
        "compaction/summary",
        json!({"compactionId": "man", "sourceCommandId": "cmd1",
        "shadowedTokenCount": 9, "shadowedSeqs": [1, 2]}),
    );
    log.add(
        "user/message",
        json!({"id": "cp", "role": "user", "source": {"kind": "compact-checkpoint", "compactionId": "man",
        "sourceCommandId": "cmd1"}, "content": [{"type": "text", "text": "summary"}]}),
    );
    let checkpoint = log.events.len() - 1;
    log.add(
        "compaction/end",
        json!({"compactionId": "man", "sourceCommandId": "cmd1"}),
    );
    log.add(
        "command/done",
        json!({"commandId": "cmd1", "kind": "success", "text": "compressed",
        "sourceEventSeq": checkpoint}),
    );

    log.inbox("next-turn", 0, 0, &[("u3", "prompt 3 please")], false);
    log.turn_start(3);
    log.inbox("next-turn", 0, 1, &[], false);
    log.mark("undelivered opening message");
    log.turn_end(3, "error");
    log.mark("idle after an unread message");

    log.turn_start(4);
    log.user("job4", "job", "prompt 4 from a job");
    log.work(4, 1, "read");
    log.inbox("next-turn", 0, 0, &[("q1", "queued one")], false);
    log.inbox("next-turn", 1, 0, &[("q2", "queued two")], false);
    log.inbox("next-turn", 1, 1, &[("q2", "queued two edited")], true);
    log.inbox("next-turn", 2, 0, &[("q3", "queued three")], false);
    log.mark("three messages queued");
    log.inbox("next-turn", 2, 1, &[], true);
    log.step_start(4, 2);
    log.retry(4, 2);
    log.retry_started(4, 2);
    log.step_end(4, 2);
    log.turn_end(4, "error");
    log.mark("queued between turns");

    log.turn_start(5);
    log.inbox("next-turn", 0, 1, &[], false);
    log.mark("turn started, message taken");
    log.step_start(5, 1);
    log.user("q1", "user", "queued one");
    log.call(5, 1, "c5-1", "read", json!({"file_path": "a.txt"}));
    log.result(5, 1, "c5-1", "ok");
    log.step_end(5, 1);
    for step in 2..=4 {
        log.work(5, step, "read");
    }
    log.inbox("next-step", 0, 0, &[("s1", "steer one")], false);
    log.inbox("next-step", 1, 0, &[("s2", "steer two")], false);
    log.inbox("next-step", 1, 1, &[("s2", "steer two edited")], true);
    log.inbox("next-turn", 1, 0, &[("q4", "queued four")], false);
    log.mark("messages wait in both lanes");
    log.step_start(5, 5);
    log.call(5, 5, "slow", "bash", json!({"command": "sleep 9"}));
    log.mark("call without a result");
    log.result(5, 5, "slow", "woke");
    log.step_end(5, 5);
    log.inbox("next-step", 0, 1, &[], false);
    log.step_start(5, 6);
    log.user("s1", "user", "steer one");
    log.inbox("next-step", 1, 0, &[("s3", "steer three")], false);
    log.call(
        5,
        6,
        "prog5",
        "run_code",
        json!({"description": "Slow program"}),
    );
    log.sub_call(5, 6, "prog5", "sub5", false);
    log.mark("program and sub-call running");
    log.sub_call(5, 6, "prog5", "sub5", true);
    log.sub_call(5, 6, "prog5", "sub6", false);
    log.sub_call(5, 6, "prog5", "sub6", true);
    log.result(5, 6, "prog5", "done");
    log.step_end(5, 6);
    log.step_start(5, 7);
    log.call(5, 7, "ask5", "ask_user_question", question);
    log.mark("question open");
    log.result(5, 7, "ask5", answer);
    log.step_end(5, 7);
    log.step_start(5, 8);
    log.retry(5, 8);
    log.mark("retry waiting");
    log.retry_started(5, 8);
    log.reply(5, 8, json!([{"type": "text", "text": "Back again."}]));
    log.step_end(5, 8);
    log.add(
        "compaction/start",
        json!({"compactionId": "auto5", "turn": 5}),
    );
    log.mark("compaction running");
    log.add(
        "compaction/end",
        json!({"compactionId": "auto5", "turn": 5}),
    );
    log.inbox("next-turn", 0, 1, &[], true);
    log.inbox("next-step", 2, 0, &[("q2", "queued two edited")], false);
    log.mark("message moved from queue to steering");
    log.work(5, 9, "write");
    log.step_start(5, 10);
    let todos = json!({"todos": [{"content": "first", "status": "in_progress"}]});
    log.call(5, 10, "todo5", "todo_write", todos.clone());
    log.add("todo/write", todos);
    log.result(5, 10, "todo5", "Updated todos");
    log.step_end(5, 10);
    log.step_start(5, 11);
    log.call(5, 11, "last", "bash", json!({"command": "make"}));
    log.mark("end of the log, running");
    log
}

fn frame(event: &Value) -> Value {
    json!({"type": "event", "event": event})
}

/// Whole-session projections as of the snapshot cursor, not of the first loaded record.
fn host_values(log: &[Value], end: usize) -> Value {
    let mut next_turn = Vec::<&Value>::new();
    let mut next_step = Vec::<&Value>::new();
    let mut values = json!({"workingDirectory": "/fixture"});
    for event in &log[..end] {
        let data = &event["data"];
        match event["type"].as_str().unwrap_or_default() {
            "agent/inbox/spliced" => {
                let lane = match data["target"].as_str() {
                    Some("next-turn") => &mut next_turn,
                    Some("next-step") => &mut next_step,
                    _ => continue,
                };
                let first = data["start"].as_u64().unwrap() as usize;
                let count = data["removedCount"].as_u64().unwrap_or_default() as usize;
                lane.splice(first..first + count, data["inserted"].as_array().unwrap())
                    .for_each(drop);
            }
            "workspace-root/change" => values["workingDirectory"] = data["cwd"].clone(),
            "plan/mode" => values["plan"] = json!({"active": data["active"]}),
            "goal/change" => values["goal"] = json!({"goal": data["goal"]}),
            "todo/write" => values["todos"] = data["todos"].clone(),
            "turn/start" => {
                let _ = values.as_object_mut().unwrap().remove("todos");
            }
            "subagent/catalog" => {
                values["subagentCatalog"] = json!([{
                    "id": data["childId"], "createdAt": data["childCreatedAt"], "mode": data["mode"],
                    "label": data["label"], "name": data["name"],
                }])
            }
            _ => {}
        }
    }
    values["inbox"] = json!({"next-turn": next_turn, "next-step": next_step});
    values
}

/// What the Host's `opening_turn` sends with a page that starts at `first`.
fn opening(log: &[Value], first: usize) -> Option<Value> {
    let inbox_prefix = |start: usize| -> Vec<Value> {
        log[start.max(first.saturating_sub(256))..first].iter().filter_map(|event| {
            let kind = event["type"].as_str()?;
            let data = &event["data"];
            let facts = match kind {
                "agent/inbox/spliced" => data.clone(),
                "turn/start" | "turn/end" | "step/start" | "tool/call" | "llm/retry" =>
                    json!({"turn": data["turn"], "step": data["step"]}),
                "assistant/message" if event["surfaceOp"] == "append"
                    && data.pointer("/message/content").and_then(Value::as_array).is_some_and(|blocks| {
                        blocks.iter().any(|block| match block["type"].as_str() {
                            Some("tool-call") | None => false,
                            Some("text" | "reasoning") => block["text"].as_str().is_some_and(|text| !text.trim().is_empty()),
                            Some(_) => true,
                        })
                    }) => json!({"turn": data["turn"]}),
                "user/message" => json!({"id": data["id"]}),
                _ => return None,
            };
            Some(json!({"type": kind, "seq": event["seq"], "time": event["time"], "data": facts}))
        }).collect()
    };
    if log[first]["type"] == "turn/start" {
        let records = inbox_prefix(0);
        return records.iter().any(|event| event["type"] == "agent/inbox/spliced").then(|| json!({
            "turn": log[first]["data"]["turn"], "startSeq": log[first]["seq"], "startedAt": log[first]["time"],
            "inboxOnly": true, "inboxPrefix": records,
        }));
    }
    let mut usage = Vec::new();
    let mut steering = None;
    for event in log[..first].iter().rev() {
        let kind = event["type"].as_str().unwrap_or_default();
        if kind == "turn/end" {
            return None;
        }
        let data = &event["data"];
        if steering.is_none()
            && kind == "agent/inbox/spliced"
            && data["target"] == "next-step"
            && data["inserted"].as_array().is_some_and(|lane| {
                lane.iter()
                    .any(|message| message["source"]["kind"] == "user")
            })
        {
            steering = Some(json!({"seq": event["seq"], "time": event["time"]}));
        }
        if matches!(
            kind,
            "turn/start"
                | "step/start"
                | "step/end"
                | "assistant/attempt"
                | "assistant/message"
                | "llm/retry"
                | "llm/retry-started"
        ) {
            let mut facts = json!({"turn": data["turn"], "step": data["step"]});
            if matches!(kind, "assistant/attempt" | "assistant/message")
                && let Some(sample) = data["stream"].as_array().and_then(|stream| {
                    stream.iter().rev().find(|record| {
                        record
                            .pointer("/chunk/type")
                            .is_some_and(|kind| kind == "usage")
                    })
                })
            {
                facts["stream"] = json!([sample]);
            }
            if kind == "assistant/message" {
                facts["usage"] = data["usage"].clone();
                let source = &data["message"]["source"];
                facts["message"] =
                    json!({"source": {"provider": source["provider"], "model": source["model"]}});
            }
            usage.push(json!({"type": kind, "seq": event["seq"], "data": facts}));
        }
        if kind == "turn/start" {
            usage.reverse();
            let mut value = json!({"turn": event["data"]["turn"], "startSeq": event["seq"],
                "startedAt": event["time"], "usagePrefix": usage});
            if let Some(steering) = steering {
                value["lastSteering"] = steering;
            }
            let prefix = inbox_prefix(event["seq"].as_u64().unwrap() as usize);
            if prefix.iter().any(|event| event["type"] == "agent/inbox/spliced") {
                value["inboxPrefix"] = json!(prefix);
            }
            return Some(value);
        }
    }
    None
}

/// The same wire records and Host projections feed every replay of this log.
struct Replay {
    frames: Vec<Value>,
    projections: Vec<Value>,
    openings: Vec<Option<Value>>,
}

impl Replay {
    fn new(log: &[Value]) -> Self {
        Self {
            frames: log.iter().map(frame).collect(),
            projections: (0..=log.len()).map(|end| host_values(log, end)).collect(),
            openings: (0..log.len()).map(|first| opening(log, first)).collect(),
        }
    }

    fn snapshot(&self, first: usize, end: usize) -> Value {
        let cursor = end as i64 - 1;
        let mut snapshot = json!({"type": "snapshot", "cursor": cursor, "hasMore": first > 0,
            "header": {"version": 4, "id": SESSION, "createdAt": 10_000, "cwd": "/fixture", "isSeeded": true},
            "projections": {"asOfSeq": cursor, "values": null}, "records": null});
        snapshot["projections"]["values"] = self.projections[end].clone();
        snapshot["records"] = Value::Array(self.frames[first..end].to_vec());
        if first < end && let Some(opening) = &self.openings[first] {
            snapshot["openingTurn"] = opening.clone();
        }
        snapshot
    }
}

fn notice(notice: &activity::Notice) -> String {
    match notice {
        // The deadline counts from the moment the event was read.
        activity::Notice::Retry {
            retry,
            max,
            started,
            cancelled,
            in_flight,
            failed,
            ..
        } => format!(
            "retry {retry}/{max:?} started={started} cancelled={cancelled} in_flight={in_flight} failed={failed}"
        ),
        other => format!("{other:?}"),
    }
}

fn step(step: &activity::Step) -> String {
    format!(
        "{:?} {:?} {:?} id={:?} parent={:?} error={} waiting={} {}",
        step.kind,
        step.tool,
        step.summary,
        step.call_id(),
        step.parent,
        step.error,
        step.awaiting_result,
        step.notice.as_ref().map(notice).unwrap_or_default()
    )
}

fn member(member: &steps::Member) -> String {
    format!("[{} {}]", member.depth, step(&member.step))
}

fn line(line: &ChatLine) -> String {
    match line {
        ChatLine::GoalCommandInput(text) => format!("goal command {text}"),
        ChatLine::Command { .. } => "command".into(),
        ChatLine::Compact { fallback, .. } => format!("compact {fallback:?}"),
        ChatLine::User { text, time, .. } => format!("user {text:?} at {time:?}"),
        ChatLine::Disclosure {
            duration_ms,
            expanded,
            foldable,
            failed,
            stopped,
            ..
        } => format!(
            "disclosure {duration_ms}ms expanded={expanded} foldable={foldable} failed={failed} stopped={stopped}"
        ),
        ChatLine::Retry { notice: value, .. } => format!("retry row {}", notice(value)),
        ChatLine::TurnError { code, message, .. } => format!("turn error {code:?} {message}"),
        ChatLine::MaxTokens { .. } => "max tokens".into(),
        ChatLine::Step { member: value, .. } => format!("step {}", member(value)),
        ChatLine::Answers { answers, .. } => format!(
            "answers {} {:?} {}",
            answers.call_id, answers.place, answers.text
        ),
        ChatLine::Trigger { trigger, .. } => {
            format!("trigger {:?} {}", trigger.title, trigger.text)
        }
        ChatLine::Inherited { .. } => "inherited".into(),
        ChatLine::Presented { files, .. } => {
            format!(
                "presented {:?}",
                files.iter().map(|file| &file.path).collect::<Vec<_>>()
            )
        }
        ChatLine::Plans { plans, .. } => {
            format!(
                "plans {:?}",
                plans.iter().map(|plan| &plan.title).collect::<Vec<_>>()
            )
        }
        ChatLine::Summary {
            kinds,
            live,
            members,
            ..
        } => format!(
            "summary {kinds:?} live={live:?} {}",
            members.iter().map(member).collect::<String>()
        ),
        ChatLine::Live {
            started_at,
            divider,
            ..
        } => format!("running line from {started_at:?} divider={divider}"),
        ChatLine::Assistant {
            text,
            live,
            stopped,
            ..
        } => format!("reply {text:?} live={live} stopped={stopped}"),
        ChatLine::Actions {
            total_tokens,
            time,
            seq,
            ..
        } => {
            format!("actions tokens={total_tokens} at {time:?} seq={seq:?}")
        }
        ChatLine::Error { text, .. } => format!("error {text}"),
        ChatLine::Pictures { .. } => "pictures".into(),
        ChatLine::ActionCard { card, .. } => format!("action card {card}"),
        ChatLine::Changes { seq, turn, .. } => format!("changes of turn {turn} seq={seq}"),
    }
}

/// One entry of a turn, with the event it comes from where there is one.
type Fact = (Option<i64>, String);

#[derive(Default)]
struct Seen {
    now: BTreeMap<&'static str, String>,
    turns: BTreeMap<(u64, &'static str), Vec<Fact>>,
    inherited: Option<i64>,
    compactions: Vec<Fact>,
    lines: Vec<String>,
    loaded_lines: Vec<Fact>,
    steering: Vec<Fact>,
    admitted_steers: Vec<i64>,
}

fn seen(chat: &mut Hero, events: &[Value]) -> Seen {
    chat.turn.sync_lines();
    let mut seen = Seen::default();
    let activity = &chat.turn.activity;
    let lines = chat.turn.lines.borrow();
    let row_seq: BTreeMap<_, _> = chat
        .turn
        .transcript
        .rows
        .iter()
        .filter_map(|row| Some((row.key.as_str(), row.seq?)))
        .collect();
    for row in &*lines {
        let key = row.key().unwrap_or_default();
        if let ChatLine::User {
            steering, waiting, ..
        } = row
        {
            if *waiting || key.starts_with("unread:") {
                seen.steering.push((None, line(row)));
                continue;
            }
            if let Some(seq) = row_seq.get(key) {
                seen.steering
                    .push((Some(*seq), format!("{key} {steering:?}")));
                if steering.is_some() {
                    seen.admitted_steers.push(*seq);
                }
            }
        }
        let text = line(row);
        // The clipped turn can legitimately fold differently and omit the chrome of a lost reply.
        // Compare the content and ordering of its rows that still have a durable source.
        let seq = match row {
            ChatLine::User { .. } | ChatLine::Assistant { .. } => row_seq.get(key).copied(),
            ChatLine::Actions { .. } => key
                .strip_suffix(":actions")
                .and_then(|key| row_seq.get(key).copied()),
            ChatLine::Answers { answers, .. } => Some(answers.seq),
            ChatLine::Trigger { trigger, .. } => Some(trigger.seq),
            ChatLine::Inherited { .. } => activity.inherited_seq(),
            ChatLine::Presented { files, .. } => files.first().map(|file| file.seq),
            ChatLine::Changes { seq, .. } => Some(*seq),
            _ => None,
        };
        if let Some(seq) = seq {
            seen.loaded_lines.push((Some(seq), text.clone()));
        }
        seen.lines.push(text);
    }
    let live = lines.iter().find_map(|row| match row {
        ChatLine::Live { started_at, .. } => Some(*started_at),
        _ => None,
    });
    seen.now.insert(
        "running",
        format!("{} {}", chat.turn.running(), activity.is_running()),
    );
    seen.now.insert("running line", format!("{live:?}"));
    seen.now
        .insert("can continue", activity.continuable().to_string());
    let asked = activity.is_running().then(|| {
        (1..=TURNS)
            .rev()
            .find(|&turn| activity.is_current(turn))
            .and_then(|turn| activity.asked_at(turn))
    });
    seen.now.insert("running since", format!("{asked:?}"));
    seen.now.insert(
        "interaction question request",
        format!("{:?}", chat.questions.pending_review(SESSION)),
    );
    let projections = chat.shown_projections();
    let values = projections.borrow();
    seen.now.insert(
        "working directory",
        format!("{:?}", values.working_directory),
    );
    seen.now.insert(
        "todo strip",
        values.todos.as_ref().map_or(0, Vec::len).to_string(),
    );
    seen.now
        .insert("goal strip", values.goal.is_some().to_string());
    seen.now.insert(
        "plan strip",
        values.plan.is_some_and(|plan| plan.target()).to_string(),
    );
    seen.now.insert(
        "subagent header count",
        chat.subagents
            .catalog(SESSION)
            .map_or(0, |catalog| {
                catalog
                    .entries
                    .iter()
                    .filter(|entry| !entry.mode.is_external())
                    .count()
            })
            .to_string(),
    );
    let queued: Vec<_> = chat
        .queued_rows()
        .into_iter()
        .map(|row| format!("{} {}", row.id, row.text))
        .collect();
    seen.now.insert("W1 queued", format!("{queued:?}"));
    let steering: Vec<_> = activity
        .waiting_steering()
        .map(|(id, row)| format!("{id} {}", row.text))
        .collect();
    seen.now.insert("W1 steering", format!("{steering:?}"));
    seen.inherited = activity.inherited_seq();
    seen.compactions = activity
        .manual_compactions()
        .iter()
        .map(|node| (i64::try_from(node.seq()).ok(), format!("{node:?}")))
        .collect();
    let presented: BTreeSet<_> = activity
        .all_presented()
        .map(|file| file.path.to_string())
        .collect();
    seen.now
        .insert("presented anywhere", format!("{presented:?}"));
    let step_anchor = |step: &activity::Step| {
        // When a sub-call starts off the page, its standalone settlement can
        // still show it correctly with the parent id and result already known.
        if step.parent.is_some()
            && let Some(seq) = step.call.as_ref().and_then(|call| call.result_seq())
        {
            return seq;
        }
        // A compaction summary can be displayed without its start as well.
        if matches!(step.notice, Some(activity::Notice::Compacted { .. }))
            && let Some(first) = usize::try_from(step.seq)
                .ok()
                .and_then(|seq| events.get(seq))
            && first["type"] == "compaction/start"
            && first["data"]["compactionId"].is_string()
            && let Some(last) = events.iter().skip(step.seq as usize + 1).find(|event| {
                event["type"] == "compaction/summary"
                    && event["data"]["compactionId"] == first["data"]["compactionId"]
            })
            && let Some(seq) = last["seq"].as_i64()
        {
            return seq;
        }
        step.seq
    };
    for turn in 1..=TURNS {
        let mut put = |name, facts: Vec<Fact>| {
            if !facts.is_empty() {
                seen.turns.insert((turn, name), facts);
            }
        };
        let one = |value: Option<String>| -> Vec<Fact> {
            value.into_iter().map(|value| (None, value)).collect()
        };
        put(
            "began",
            one(activity.began(turn).map(|value| value.to_string())),
        );
        put(
            "duration",
            one(activity.duration(turn).map(|value| value.to_string())),
        );
        put(
            "tokens",
            one(activity.usage(turn).map(|value| format!("{value:?}"))),
        );
        put(
            "outcome",
            one(activity.outcome(turn).map(|value| format!("{value:?}"))),
        );
        put(
            "steps",
            activity
                .steps(turn)
                .iter()
                .map(|value| (Some(step_anchor(value)), step(value)))
                .collect(),
        );
        put(
            "tool results",
            activity
                .steps(turn)
                .iter()
                .filter_map(|row| {
                    let call = row.call.as_ref()?;
                    Some((
                        Some(call.result_seq()?),
                        format!("{} error={}", call.call_id(), row.error),
                    ))
                })
                .collect(),
        );
        put(
            "open question",
            activity
                .steps(turn)
                .iter()
                .filter(|row| row.kind == activity::StepKind::Questions && row.awaiting_result)
                .map(|row| (None, step(row)))
                .collect(),
        );
        put(
            "open calls",
            activity
                .steps(turn)
                .iter()
                .filter(|row| row.awaiting_result)
                .map(|row| (None, step(row)))
                .collect(),
        );
        put(
            "answers",
            activity
                .answers(turn)
                .iter()
                .map(|value| {
                    (
                        Some(value.seq),
                        format!("{} {:?} {}", value.call_id, value.place, value.text),
                    )
                })
                .collect(),
        );
        put(
            "trigger",
            activity
                .trigger(turn)
                .into_iter()
                .map(|value| (Some(value.seq), format!("{:?} {}", value.title, value.text)))
                .collect(),
        );
        put(
            "presented",
            activity
                .presented(turn)
                .iter()
                .map(|value| (Some(value.seq), value.path.to_string()))
                .collect(),
        );
        put(
            "changes",
            activity
                .changes_seq(turn)
                .map(|seq| (Some(seq), seq.to_string()))
                .into_iter()
                .collect(),
        );
        put(
            "plans",
            activity
                .settled_plans(turn)
                .iter()
                .map(|value| (None, value.title.to_string()))
                .collect(),
        );
        put(
            "W1 unread",
            activity
                .unread(turn)
                .iter()
                .map(|value| (None, value.id.to_string()))
                .collect(),
        );
    }
    seen
}

#[derive(Default)]
struct Kind {
    count: usize,
    cuts: BTreeMap<(usize, usize), String>,
    examples: Vec<(usize, usize, String)>,
}

#[derive(Default)]
struct Findings(BTreeMap<String, Kind>);

impl Findings {
    fn add(
        &mut self,
        kind: String,
        log: &[Value],
        cut: usize,
        end: usize,
        expected: &str,
        got: &str,
    ) {
        let event = log.get(cut).map_or("end of log", |event| {
            event["type"].as_str().unwrap_or_default()
        });
        let found = self.0.entry(kind).or_default();
        found.count += 1;
        found
            .cuts
            .entry((cut, end))
            .or_insert_with(|| event.to_owned());
        if found.examples.len() < 4
            && found
                .examples
                .iter()
                .all(|(old_cut, old_end, _)| *old_end != end || old_cut.abs_diff(cut) > 8)
        {
            let short = |text: &str, other: &str| {
                let same = text
                    .chars()
                    .zip(other.chars())
                    .take_while(|(a, b)| a == b)
                    .count();
                let from = same.saturating_sub(60);
                let part: String = text.chars().skip(from).take(220).collect();
                if from > 0 { format!("…{part}") } else { part }
            };
            let detail = format!(
                "cut {cut} ({event}), end {end}\n      whole: {}\n      got:   {}",
                short(expected, got),
                short(got, expected)
            );
            found.examples.push((cut, end, detail));
        }
    }

    fn report(&self) -> String {
        let mut text = String::new();
        for (name, kind) in &self.0 {
            text.push_str(&format!(
                "\n== {name}: {} differences across {} (cut, end) pairs\n",
                kind.count,
                kind.cuts.len()
            ));
            for (i, (&(cut, end), event)) in kind.cuts.iter().enumerate() {
                if i % 5 == 0 {
                    text.push_str("\n   ");
                }
                text.push_str(&format!("{cut}:{event}@{end}  "));
            }
            text.push('\n');
            for (_, _, example) in &kind.examples {
                text.push_str(&format!("   {example}\n"));
            }
        }
        text
    }
}

fn group_name(group: &str, subject: &str) -> String {
    if let Some(subject) = subject.strip_prefix("W1 ") {
        format!("W1 queues / {group}{subject}")
    } else {
        format!("{group}{subject}")
    }
}

/// The range of seqs of each turn.
fn turn_ranges(log: &[Value]) -> Vec<(u64, usize, usize)> {
    let mut ranges: Vec<(u64, usize, usize)> = Vec::new();
    for (seq, event) in log.iter().enumerate() {
        match event["type"].as_str() {
            Some("turn/start") => {
                ranges.push((event["data"]["turn"].as_u64().unwrap(), seq, usize::MAX))
            }
            Some("turn/end") => ranges.last_mut().unwrap().2 = seq,
            _ => {}
        }
    }
    ranges
}

fn compare_values<I>(
    found: &mut Findings,
    kind: &str,
    log: &[Value],
    cut: usize,
    end: usize,
    expected: I,
    actual: I,
) where
    I: IntoIterator,
    I::Item: std::fmt::Debug + PartialEq,
{
    let expected: Vec<_> = expected.into_iter().collect();
    let actual: Vec<_> = actual.into_iter().collect();
    if expected != actual {
        found.add(
            kind.to_owned(),
            log,
            cut,
            end,
            &format!("{expected:?}"),
            &format!("{actual:?}"),
        );
    }
}

/// List missing and extra rows without making every subsequent row a mismatch.
fn compare_rows(
    found: &mut Findings,
    group: &str,
    log: &[Value],
    cut: usize,
    end: usize,
    expected: &[&str],
    actual: &[&str],
    clipped_steering_order: bool,
) {
    if expected == actual {
        return;
    }
    let mut counts = BTreeMap::<&str, (usize, usize)>::new();
    for &row in expected {
        counts.entry(row).or_default().0 += 1;
    }
    for &row in actual {
        counts.entry(row).or_default().1 += 1;
    }
    for (&row, &(whole_count, got_count)) in &counts {
        if whole_count != got_count {
            let row_kind = row.split_whitespace().next().unwrap_or("unknown");
            found.add(
                format!("{group} / {row_kind}"),
                log,
                cut,
                end,
                &format!("{whole_count} × {row}"),
                &format!("{got_count} × {row}"),
            );
        }
    }
    // Different rows are already reported above. Check the relative order of the ones they share.
    let common = |rows: &[&str]| -> Vec<String> {
        let mut used = BTreeMap::<&str, usize>::new();
        rows.iter()
            .filter_map(|&row| {
                let seen = used.entry(row).or_default();
                *seen += 1;
                let (whole_count, got_count) = counts[row];
                (*seen <= whole_count.min(got_count)).then(|| row.to_owned())
            })
            .collect()
    };
    let order = if clipped_steering_order && counts.values().all(|(whole, got)| whole == got) {
        format!("W1 queues / {group} / order")
    } else {
        format!("{group} / order")
    };
    compare_values(
        found,
        &order,
        log,
        cut,
        end,
        common(expected),
        common(actual),
    );
}

fn order_is_only_clipped_steering(expected: &[&Fact], actual: &[&Fact], whole: &[i64], shown: &[i64]) -> bool {
    let lost = |seq: Option<i64>| seq.is_some_and(|seq| whole.contains(&seq) && !shown.contains(&seq));
    expected.iter().any(|row| lost(row.0))
        && expected.iter().filter(|row| !lost(row.0)).eq(actual.iter().filter(|row| !lost(row.0)))
}

#[test]
fn an_unrelated_row_reordering_is_not_reported_as_clipped_steering() {
    let steer = (Some(3), "a steer".into());
    let answer = (Some(4), "a tool answer".into());
    let reply = (Some(5), "a reply".into());
    let expected = [&steer, &answer, &reply];
    assert!(order_is_only_clipped_steering(&expected, &[&answer, &steer, &reply], &[3], &[]));
    assert!(!order_is_only_clipped_steering(&expected, &[&reply, &steer, &answer], &[3], &[]));
    assert!(!order_is_only_clipped_steering(&expected, &[&answer, &steer, &reply], &[3], &[3]));
}

/// Compare what belongs to the loaded part or is true now.
fn compare_cut(
    found: &mut Findings,
    group: &str,
    log: &[Value],
    cut: usize,
    end: usize,
    whole: &Seen,
    got: &Seen,
) {
    let raw_cut;
    let group: &str = match log
        .get(cut)
        .map(|event| (&event["type"], &event["surfaceOp"]))
    {
        Some((kind, _)) if kind == "turn/start" => group,
        Some((kind, op))
            if (kind == "user/message" || kind == "assistant/message") && op == "append" =>
        {
            group
        }
        _ => {
            // Probe raw record cuts too, without implying the Host aligns pages at each of them.
            raw_cut = format!("raw record probe / {group}");
            &raw_cut
        }
    };
    for (name, expected) in &whole.now {
        // A file presented before the page is not part of it.
        if *name == "presented anywhere" {
            continue;
        }
        let actual = &got.now[name];
        if actual != expected {
            found.add(group_name(group, name), log, cut, end, expected, actual);
        }
    }
    let from = cut as i64;
    compare_values(
        found,
        &format!("{group}inherited marker"),
        log,
        cut,
        end,
        whole.inherited.filter(|&seq| seq >= from),
        got.inherited,
    );
    let ranges = turn_ranges(&log[..end]);
    for &(turn, start, over) in &ranges {
        if over < cut {
            continue;
        }
        let part = if start >= cut {
            "turn after the cut"
        } else {
            "turn that is cut"
        };
        for name in [
            "began",
            "duration",
            "tokens",
            "outcome",
            "steps",
            "tool results",
            "open calls",
            "open question",
            "answers",
            "trigger",
            "presented",
            "changes",
            "plans",
            "W1 unread",
        ] {
            // The existing Activity API doesn't carry the original sequence of these rows.
            if start < cut && matches!(name, "plans" | "W1 unread") {
                continue;
            }
            let keep = |seen: &Seen| {
                seen.turns
                    .get(&(turn, name))
                    .into_iter()
                    .flatten()
                    .filter(|(seq, _)| start >= cut || seq.is_none_or(|seq| seq >= from))
                    .map(|(_, text)| text.clone())
                    .collect::<Vec<_>>()
            };
            let kind = name.strip_prefix("W1 ").map_or_else(
                || format!("{group}{part} / {name}"),
                |name| format!("W1 queues / {group}{part} / {name}"),
            );
            compare_values(found, &kind, log, cut, end, keep(whole), keep(got));
        }
    }
    let expected: Vec<_> = whole.loaded_lines.iter()
        .filter(|(seq, _)| seq.is_some_and(|seq| seq >= from)).collect();
    let actual: Vec<_> = got.loaded_lines.iter().collect();
    compare_rows(
        found,
        &format!("{group}loaded rows"),
        log,
        cut,
        end,
        &expected.iter().map(|row| row.1.as_str()).collect::<Vec<_>>(),
        &actual.iter().map(|row| row.1.as_str()).collect::<Vec<_>>(),
        order_is_only_clipped_steering(&expected, &actual, &whole.admitted_steers, &got.admitted_steers),
    );
    compare_values(
        found,
        &group_name(group, "W1 steering row placement"),
        log,
        cut,
        end,
        whole
            .steering
            .iter()
            .filter(|(seq, _)| seq.is_some_and(|seq| seq >= from))
            .collect::<Vec<_>>(),
        got.steering
            .iter()
            .filter(|(seq, _)| seq.is_some())
            .collect::<Vec<_>>(),
    );
    // A partial manual command can legitimately be drawn without its start or outcome.
    if log[cut..end]
        .iter()
        .any(|event| event["type"] == "command/run")
    {
        compare_values(
            found,
            &format!("{group}manual compaction"),
            log,
            cut,
            end,
            whole
                .compactions
                .iter()
                .filter(|(seq, _)| seq.is_some_and(|seq| seq >= from))
                .collect::<Vec<_>>(),
            got.compactions.iter().collect::<Vec<_>>(),
        );
    }
}

#[test]
fn the_clipped_running_clock_keeps_the_last_steering_time_until_replay_catches_up() {
    let opening = activity::OpeningTurn::deserialize(&json!({
        "turn": 1, "startSeq": 0, "startedAt": 1000, "lastSteering": {"seq": 3, "time": 4000},
    }))
    .unwrap();
    let mut activity = activity::Activity::default();
    activity.seed_history(Some(&opening));
    assert_eq!(activity.asked_at(1), Some(4000));

    let earlier = opening.before(3).unwrap();
    activity.clear();
    activity.seed_history(Some(&earlier));
    assert_eq!(activity.asked_at(1), Some(1000));
    activity.apply(&json!({"seq": 3, "time": 4000, "type": "agent/inbox/spliced", "data": {
        "target": "next-step", "start": 0, "inserted": [{"id": "s1", "source": {"kind": "user"}}],
    }}));
    assert_eq!(activity.asked_at(1), Some(4000));
}

#[test]
fn a_retry_can_fail_in_the_step_that_started_before_the_page() {
    let opening = activity::OpeningTurn::deserialize(&json!({
        "turn": 1, "startSeq": 0, "startedAt": 1000,
        "usagePrefix": [{"type": "step/start", "seq": 5, "data": {"turn": 1, "step": 2}}],
    }))
    .unwrap();
    let mut activity = activity::Activity::default();
    activity.seed_history(Some(&opening));
    for (seq, kind, data) in [
        (
            6,
            "llm/retry",
            json!({"retryId": "r", "turn": 1, "step": 2, "retry": 1}),
        ),
        (
            7,
            "llm/retry-started",
            json!({"retryId": "r", "turn": 1, "step": 2}),
        ),
        (
            8,
            "turn/end",
            json!({"turn": 1, "reason": {"kind": "error"}}),
        ),
    ] {
        activity.apply(&json!({"seq": seq, "time": seq * 1000, "type": kind, "data": data}));
    }
    assert!(matches!(activity.steps(1), [row]
        if matches!(row.notice, Some(activity::Notice::Retry { failed: true, .. }))));
}

#[test]
fn a_retained_system_message_has_a_row_even_if_the_earlier_prompt_was_not_loaded() {
    let fixture = fixture();
    let events = &fixture.events;
    let start = events
        .iter()
        .position(|event| event["type"] == "turn/start" && event["data"]["turn"] == 2)
        .unwrap();
    let cut = &events[start..=start + 1];
    assert_eq!(cut[1]["type"], "system/message");
    let mut activity = activity::Activity::default();
    for event in cut {
        activity.apply(event);
    }
    assert!(
        matches!(activity.steps(2), [row] if row.kind == activity::StepKind::SystemPrompt
        && row.seq == cut[1]["seq"].as_i64().unwrap())
    );
}

#[test]
fn omitting_only_the_first_turn_start_does_not_turn_its_initial_prompt_into_an_update() {
    let fixture = fixture();
    assert_eq!(fixture.events[0]["type"], "turn/start");
    assert_eq!(fixture.events[1]["type"], "system/message");
    let seed = activity::OpeningTurn::deserialize(&opening(&fixture.events, 1).unwrap()).unwrap();
    let mut activity = activity::Activity::default();
    activity.seed_history(Some(&seed));
    activity.apply(&fixture.events[1]);
    assert!(activity.steps(1).is_empty());
}

/// Everything must be as if the chat had watched from the start.
fn compare_all(
    found: &mut Findings,
    group: &str,
    log: &[Value],
    cut: usize,
    end: usize,
    whole: &Seen,
    got: &Seen,
) {
    for (name, expected) in &whole.now {
        if &got.now[name] != expected {
            found.add(
                group_name(group, name),
                log,
                cut,
                end,
                expected,
                &got.now[name],
            );
        }
    }
    let keys: BTreeSet<_> = whole.turns.keys().chain(got.turns.keys()).collect();
    for key in keys {
        let (expected, actual) = (whole.turns.get(key), got.turns.get(key));
        if expected != actual {
            found.add(
                group_name(group, key.1),
                log,
                cut,
                end,
                &format!("turn {}: {expected:?}", key.0),
                &format!("turn {}: {actual:?}", key.0),
            );
        }
    }
    if whole.inherited != got.inherited {
        found.add(
            format!("{group}inherited marker"),
            log,
            cut,
            end,
            &format!("{:?}", whole.inherited),
            &format!("{:?}", got.inherited),
        );
    }
    if whole.compactions != got.compactions {
        found.add(
            format!("{group}manual compaction"),
            log,
            cut,
            end,
            &format!("{:?}", whole.compactions),
            &format!("{:?}", got.compactions),
        );
    }
    compare_values(
        found,
        &group_name(group, "W1 steering row placement"),
        log,
        cut,
        end,
        &whole.steering,
        &got.steering,
    );
    compare_rows(
        found,
        &format!("{group}rows"),
        log,
        cut,
        end,
        &whole.lines.iter().map(String::as_str).collect::<Vec<_>>(),
        &got.lines.iter().map(String::as_str).collect::<Vec<_>>(),
        false,
    );
}

fn fresh(chat: &mut Hero) {
    chat.turn = Turn::new();
    chat.subagents.enter(None);
    chat.questions.clear();
}

/// These host responses travel independently of `session/follow`'s records.
fn observe(
    chat: &mut Hero,
    log: &[Value],
    replay: &Replay,
    end: usize,
    window: &mut Window,
    cx: &mut Context<Hero>,
) -> Seen {
    use dsh_client_ui_core::interaction::RemoteEventInvocation;

    let values = &replay.projections[end];
    *chat.turn.projections.borrow_mut() = chat::ProjectionValues::deserialize(values).unwrap();
    if !values["subagentCatalog"].is_null() && chat.subagents.catalog(SESSION).is_none() {
        chat.adopt_subagents(SESSION, values.clone(), window, cx);
    }
    for (turn, seq) in chat.turn.activity.missing_changes() {
        if log[seq as usize]["type"] == "workspace/changes" {
            chat.turn.activity.set_changes(
                turn,
                vec![activity::ChangedFile {
                    display: "notes.md".into(),
                    path: "/fixture/notes.md".into(),
                    added: 3,
                    deleted: 1,
                    uncounted: None,
                }],
            );
        }
    }
    let session = chat.turn.session.replace(SESSION.into());
    for question in ["ask1", "ask5"] {
        let pending = log[..end]
            .iter()
            .rev()
            .find(|event| {
                event["type"] == "tool/call" && event["data"]["callId"] == question
                    || event["type"] == "tool/result"
                        && event["data"]["message"]["toolCallId"] == question
            })
            .filter(|event| event["type"] == "tool/call");
        if let Some(event) = pending {
            if chat.questions.pending_review(SESSION).is_none() {
                chat.receive_question(
                    RemoteEventInvocation {
                        event: "user-questions/request".into(),
                        event_id: question.into(),
                        agent_id: SESSION.into(),
                        request: serde_json::from_str(event["data"]["arguments"].as_str().unwrap())
                            .unwrap(),
                    },
                    window,
                    cx,
                );
            }
        } else {
            chat.questions.cancel(question);
        }
    }
    let mut facts = seen(chat, &log[..end]);
    facts.now.insert(
        "interaction question card",
        chat.takeover(window, cx).is_some().to_string(),
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        use dsh_client_ui_jobs::units::u158a::{JobStatus, JobView, is_live};
        // The roster starts independently of the transcript while a tool is running.
        let mut rows = Vec::new();
        if let Some(event) = log[..end].iter().rev().find(|event| {
            event["data"]["callId"] == "slow" || event["data"]["message"]["toolCallId"] == "slow"
        }) {
            let done = event["type"] == "tool/result";
            rows.push(JobView {
                id: "bash-w2".into(),
                kind: "bash".into(),
                label: "fixture job".into(),
                status: if done {
                    JobStatus::Completed
                } else {
                    JobStatus::Running
                },
                ..JobView::default()
            });
        }
        if chat
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.session() != SESSION)
        {
            chat.jobs = None;
        }
        chat.publish_jobs_fixture(SESSION, rows, cx);
        let jobs = chat.jobs.as_ref().unwrap().snapshot().borrow();
        let rows = &jobs.rows[SESSION];
        let running = rows.iter().filter(|job| is_live(job)).count();
        facts.now.insert(
            "jobs header count",
            if running == 0 { rows.len() } else { running }.to_string(),
        );
    }
    facts.now.insert(
        "activity header visible",
        chat.activity_pills(1200.0, &[], &"Fixture".into(), window, cx)
            .is_some()
            .to_string(),
    );
    chat.turn.session = session;
    facts
}

fn live(
    chat: &mut Hero,
    replay: &Replay,
    range: std::ops::Range<usize>,
    window: &mut Window,
    cx: &mut Context<Hero>,
) {
    for event in &replay.frames[range] {
        chat.receive_session(event.clone(), window, cx);
    }
}

fn check_fixture(found: &mut Findings, log: &[Value], points: &[(&str, usize)], whole: &[Seen]) {
    let total = log.len();
    let end = &whole[total];
    let at = |name: &str| {
        points
            .iter()
            .find(|(label, _)| *label == name)
            .map_or(total, |&(_, end)| end)
    };
    let question = at("question open");
    let queued = at("messages wait in both lanes");
    let ask = &whole[question];
    let queue = &whole[queued];
    let has = |view: &Seen, turn, key| view.turns.contains_key(&(turn, key));
    for (label, end_at, good) in [
        ("150 to 300 events", total, (150..=300).contains(&total)),
        (
            "open question card",
            question,
            ask.now["interaction question card"] == "true",
        ),
        ("open question tool", question, has(ask, 5, "open question")),
        ("answered question", total, has(end, 5, "answers")),
        (
            "next-turn lane",
            queued,
            queue.now["W1 queued"].contains("queued two edited"),
        ),
        (
            "next-step lane",
            queued,
            queue.now["W1 steering"].contains("steer two edited"),
        ),
        ("unread opening message", total, has(end, 3, "W1 unread")),
        ("copied history marker", total, end.inherited.is_some()),
        ("manual compaction", total, !end.compactions.is_empty()),
        ("background trigger", total, has(end, 4, "trigger")),
        ("presented file", total, has(end, 1, "presented")),
        (
            "changed file row",
            total,
            end.lines
                .iter()
                .any(|line| line.starts_with("changes of turn 1")),
        ),
        ("plan", total, has(end, 2, "plans")),
        (
            "goal and to-dos",
            total,
            end.now["goal strip"] == "true" && end.now["todo strip"] == "1",
        ),
        (
            "subagent header count",
            total,
            end.now["subagent header count"] == "1",
        ),
        (
            "workspace move",
            total,
            end.now["working directory"].contains(CWD),
        ),
        (
            "running line",
            total,
            end.now["running line"].starts_with("Some(Some("),
        ),
        ("late running tool", total, has(end, 5, "open calls")),
        (
            "turn usage",
            total,
            has(end, 1, "tokens") && has(end, 2, "tokens"),
        ),
        (
            "step and turn failure",
            total,
            has(end, 4, "outcome")
                && end.turns.get(&(4, "steps")).is_some_and(|steps| {
                    steps.iter().any(|(_, step)| step.contains("failed=true"))
                }),
        ),
    ] {
        if !good {
            found.add(
                format!("fixture / {label}"),
                log,
                end_at,
                end_at,
                "exercised",
                "not observed",
            );
        }
    }
}

#[gpui::test]
fn a_chat_loaded_from_any_position_shows_what_a_watched_one_shows(cx: &mut gpui::TestAppContext) {
    let started = gpui::Instant::now();
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (view, cx) = cx.add_window_view(Hero::new);
    let fixture = fixture();
    let (log, points) = (fixture.events.as_slice(), fixture.points.as_slice());
    let replay = Replay::new(log);
    let total = log.len();
    let mut found = Findings::default();
    for (seq, event) in log.iter().enumerate() {
        let parsed = serde_json::from_value::<
            dsh_client_ui_core::conversation::browser::SessionWireEvent,
        >(event.clone());
        if let Err(error) = parsed {
            found.add(
                "fixture / event schema".into(),
                log,
                seq,
                total,
                "valid wire envelope",
                &error.to_string(),
            );
        }
    }
    view.update_in(cx, |chat, window, cx| {
        // `whole[n]` is what a chat shows that watched the first `n` events.
        fresh(chat);
        chat.receive_session(replay.snapshot(0, 0), window, cx);
        let mut whole = vec![observe(chat, log, &replay, 0, window, cx)];
        for end in 1..=total {
            live(chat, &replay, end - 1..end, window, cx);
            whole.push(observe(chat, log, &replay, end, window, cx));
        }
        check_fixture(&mut found, log, points, &whole);

        // Every nonempty page, including the full snapshot. A Host never cuts after its last record.
        for cut in 0..total {
            fresh(chat);
            chat.receive_session(replay.snapshot(cut, total), window, cx);
            let got = observe(chat, log, &replay, total, window, cx);
            if cut == 0 {
                compare_all(
                    &mut found,
                    "full snapshot: ",
                    log,
                    cut,
                    total,
                    &whole[total],
                    &got,
                );
            } else {
                compare_cut(&mut found, "cut: ", log, cut, total, &whole[total], &got);
            }
        }
        // Intermediate states that disappear by the end need cuts on both sides of their events.
        for &(name, end) in points.iter().filter(|(_, end)| *end < total) {
            let cuts: BTreeSet<_> = if name == "question open" {
                (1..end).collect()
            } else {
                [
                    1,
                    end / 2,
                    end.saturating_sub(12),
                    end - 3,
                    end - 2,
                    end - 1,
                ]
                .into_iter()
                .collect()
            };
            for cut in cuts {
                fresh(chat);
                chat.receive_session(replay.snapshot(cut, end), window, cx);
                let got = observe(chat, log, &replay, end, window, cx);
                compare_cut(
                    &mut found,
                    "cut at a checkpoint: ",
                    log,
                    cut,
                    end,
                    &whole[end],
                    &got,
                );
            }
        }
        eprintln!("cuts done at {:?}", started.elapsed());

        // Prepend the prefix at every cut. Also split it in two near Turn and inbox changes.
        for cut in 1..total {
            fresh(chat);
            chat.receive_session(replay.snapshot(cut, total), window, cx);
            let split = cut % 16 == 0
                || matches!(
                    log[cut]["type"].as_str(),
                    Some("turn/start" | "turn/end" | "agent/inbox/spliced")
                );
            let middle = if split { cut / 2 } else { 0 };
            for (first, last) in [(middle, cut), (0, middle)] {
                if first == last {
                    continue;
                }
                let start = replay.openings[first].as_ref()
                    .map(|value| activity::OpeningTurn::deserialize(value).unwrap());
                chat.prepend_history(log[first..last].to_vec(), first > 0, start);
            }
            let got = observe(chat, log, &replay, total, window, cx);
            compare_all(
                &mut found,
                "older pages: ",
                log,
                cut,
                total,
                &whole[total],
                &got,
            );
        }
        eprintln!("older pages done at {:?}", started.elapsed());

        // Watch up to every position, replace its overlapping snapshot, then play every remaining event.
        for at in 0..=total {
            fresh(chat);
            let watched = at.saturating_sub(1);
            chat.receive_session(replay.snapshot(0, watched), window, cx);
            live(chat, &replay, watched..at, window, cx);
            chat.receive_session(replay.snapshot(at / 2, at), window, cx);
            let got = observe(chat, log, &replay, at, window, cx);
            compare_all(&mut found, "reload: ", log, at, at, &whole[at], &got);
            live(chat, &replay, at..total, window, cx);
            let got = observe(chat, log, &replay, total, window, cx);
            compare_all(
                &mut found,
                "reload, then live: ",
                log,
                at,
                total,
                &whole[total],
                &got,
            );
        }
        eprintln!("reloads done at {:?}", started.elapsed());

        // Switch around every turn, question and inbox transition, as well as the checkpoints.
        let mut other = Log::default();
        other.turn_start(1);
        other.user("outside", "user", "Message in a different chat.");
        other.turn_end(1, "completed");
        let mut other_page = Replay::new(&other.events).snapshot(0, other.events.len());
        other_page["header"]["id"] = json!(OTHER);
        let mut returns: BTreeSet<_> = points.iter().map(|&(_, end)| end).collect();
        for (seq, event) in log.iter().enumerate() {
            if matches!(
                event["type"].as_str(),
                Some("turn/start" | "turn/end" | "agent/inbox/spliced")
            ) || event["data"]["name"] == "ask_user_question"
                || matches!(
                    event
                        .pointer("/data/message/toolCallId")
                        .and_then(Value::as_str),
                    Some("ask1" | "ask5")
                )
            {
                returns.extend([seq, seq + 1]);
            }
        }
        for at in returns {
            let first = at.saturating_sub(12);
            fresh(chat);
            chat.turn.session = Some(SESSION.into());
            chat.receive_session(replay.snapshot(0, at), window, cx);
            chat.open_session(Some(OTHER), window, cx);
            chat.receive_session(other_page.clone(), window, cx);
            if chat.turn.session.as_deref() != Some(OTHER) {
                found.add(
                    "switch: other session".into(),
                    log,
                    at,
                    at,
                    OTHER,
                    chat.turn.session.as_deref().unwrap_or("none"),
                );
            }
            chat.open_session(Some(SESSION), window, cx);
            chat.receive_session(replay.snapshot(first, at), window, cx);
            if chat.turn.session.as_deref() != Some(SESSION) {
                found.add(
                    "switch: original session".into(),
                    log,
                    at,
                    at,
                    SESSION,
                    chat.turn.session.as_deref().unwrap_or("none"),
                );
            }
            let got = observe(chat, log, &replay, at, window, cx);
            compare_cut(&mut found, "return: ", log, first, at, &whole[at], &got);
            live(chat, &replay, at..total, window, cx);
            let got = observe(chat, log, &replay, total, window, cx);
            compare_cut(
                &mut found,
                "return, then live: ",
                log,
                first,
                total,
                &whole[total],
                &got,
            );
        }
        eprintln!("returns done at {:?}", started.elapsed());
    });
    eprintln!("{total} events, {:?}", started.elapsed());
    // No Host starts a page at a raw record. And what was queued before a page
    // is not in it: such a steered message has the row of a plain one.
    let (known, new): (Vec<_>, Vec<_>) = std::mem::take(&mut found.0)
        .into_iter()
        .partition(|(name, _)| name.contains("raw record probe") || name.starts_with("W1 queues"));
    found.0 = known.into_iter().collect();
    eprintln!("known differences\n{}", found.report());
    found.0 = new.into_iter().collect();
    assert!(
        found.0.is_empty(),
        "{} kinds of differences\n{}",
        found.0.len(),
        found.report()
    );
}
