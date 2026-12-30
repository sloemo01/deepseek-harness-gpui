//! Native-only navigation previews. The shipped turn outline remains independent.

use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::{self, Value};
use dsh_session_session_turn_outline::units::u032b::{
    PROMPT_PREVIEW_LIMIT, RESPONSE_PREVIEW_LIMIT, preview_content,
};

use crate::units::u038a::{Folding, ProjectionDefinition, ProjectionEvent, ProjectionWire};

/// Host/window key; the worker's projection service does not expose it.
pub const MESSAGE_OUTLINE_KEY: &str = "messageOutline";

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(
    crate = "dsh_prelude::serde",
    rename_all = "camelCase",
    deny_unknown_fields
)]
struct Outline {
    open_turn: Option<u64>,
    start_seq: u64,
    started_reply: bool,
    entries: Vec<Message>,
    draft: String,
    plan: Option<Box<Command>>,
    goal: Option<Box<Command>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(
    crate = "dsh_prelude::serde",
    rename_all = "camelCase",
    deny_unknown_fields
)]
struct Message {
    turn: u64,
    seq: u64,
    prompt: Box<str>,
    response: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trigger: Option<TriggerSource>,
    #[serde(default, skip_serializing_if = "is_false")]
    command: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase", deny_unknown_fields)]
struct TriggerSource {
    kind: TriggerKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    detail: Option<TriggerDetail>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "kebab-case")]
enum TriggerKind {
    #[serde(rename = "")]
    Unknown,
    Retry, Goal, AgentMessage, TeamMessage, ClaudeCodeContinues, SubagentSettled,
    Webhook, Schedule, ToolJobs, CordisHostRunner,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "kebab-case")]
enum TriggerDetail {
    Empty, Job, Completed, Aborted, Error, MaxTokens, Refusal, Unknown, Github,
}

impl TriggerSource {
    fn read(message: &Value) -> Option<Self> {
        let source = &message["source"];
        let kind = match source["kind"].as_str()? {
            "retry" => TriggerKind::Retry,
            "goal" => TriggerKind::Goal,
            "agent-message" => TriggerKind::AgentMessage,
            "team-message" => TriggerKind::TeamMessage,
            "claude-code-continues" => TriggerKind::ClaudeCodeContinues,
            "subagent-settled" => TriggerKind::SubagentSettled,
            "webhook" => TriggerKind::Webhook,
            "schedule" => TriggerKind::Schedule,
            "tool-jobs" => TriggerKind::ToolJobs,
            "cordis-host-runner" => TriggerKind::CordisHostRunner,
            _ => return None,
        };
        let detail = match kind {
            TriggerKind::Retry => {
                let content = &message["content"];
                let empty = if let Some(blocks) = content.as_array() {
                    blocks.iter().all(|block| block["text"].as_str().is_none_or(str::is_empty))
                } else {
                    content.as_str().is_none_or(str::is_empty)
                };
                empty.then_some(TriggerDetail::Empty)
            }
            TriggerKind::ClaudeCodeContinues if matches!(source["work"].as_str(), Some("command" | "workflow")) => Some(TriggerDetail::Job),
            TriggerKind::SubagentSettled | TriggerKind::ClaudeCodeContinues => match source["stopReason"].as_str() {
                None | Some("") => None,
                Some("completed") => Some(TriggerDetail::Completed),
                Some("aborted") => Some(TriggerDetail::Aborted),
                Some("error") => Some(TriggerDetail::Error),
                Some("max-tokens") => Some(TriggerDetail::MaxTokens),
                Some("refusal") => Some(TriggerDetail::Refusal),
                Some(_) => Some(TriggerDetail::Unknown),
            },
            TriggerKind::Webhook => (source["provider"] == "github").then_some(TriggerDetail::Github),
            _ => None,
        };
        Some(Self { kind, detail })
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase", deny_unknown_fields)]
struct Command {
    id: String,
    seq: u64,
    prompt: Box<str>,
    goal_ref: Option<(String, u64)>,
}

fn preview(content: &Value, limit: usize) -> String {
    content
        .as_array()
        .and_then(|blocks| preview_content(blocks, limit).ok())
        .unwrap_or_default()
}

impl Outline {
    fn add_turn(&mut self, turn: u64, trigger: Option<TriggerSource>, command: Option<Box<Command>>) {
        let is_command = command.is_some();
        self.entries.push(Message {
            turn,
            seq: self.start_seq,
            prompt: command.map_or_else(Box::default, |command| command.prompt),
            response: String::new(),
            trigger: (!is_command).then(|| trigger.unwrap_or(TriggerSource { kind: TriggerKind::Unknown, detail: None })),
            command: is_command,
        });
    }

    fn command_run(&mut self, data: &Value, seq: u64) {
        if data["source"]["kind"] != "user" { return; }
        let Some(id) = data["commandId"].as_str() else { return; };
        let Some(text) = data["args"].as_str().map(str::trim).filter(|text| !text.is_empty()) else { return; };
        let slot = match data["name"].as_str() {
            Some("plan") if text != "off" => &mut self.plan,
            Some("goal") if !["pause", "resume", "clear", "edit"].iter().any(|verb| text.eq_ignore_ascii_case(verb)) => &mut self.goal,
            _ => return,
        };
        let prompt = preview_content(&[serde_json::json!({"type":"text","text":text})], PROMPT_PREVIEW_LIMIT).unwrap_or_default();
        if !prompt.is_empty() {
            *slot = Some(Box::new(Command { id: id.into(), seq, prompt: prompt.into_boxed_str(), goal_ref: None }));
        }
    }

    fn settle(&mut self, turn: u64) -> bool {
        let draft = std::mem::take(&mut self.draft);
        if let Some(last) = self
            .entries
            .last_mut()
            .filter(|entry| entry.turn == turn && entry.response != draft)
        {
            last.response = draft;
            true
        } else {
            false
        }
    }

    fn apply(&mut self, event: &ProjectionEvent) -> bool {
        match event.kind.as_str() {
            "turn/start" => {
                let Some(turn) = event.data["turn"].as_u64() else {
                    return false;
                };
                self.open_turn = Some(turn);
                self.start_seq = event.seq;
                self.started_reply = false;
                self.draft.clear();
                false
            }
            "command/run" => {
                self.command_run(&event.data, event.seq);
                false
            }
            "command/done" if event.data["kind"] == "error" => {
                for slot in [&mut self.plan, &mut self.goal] {
                    if slot.as_ref().is_some_and(|command| event.data["commandId"].as_str() == Some(command.id.as_str())) {
                        *slot = None;
                    }
                }
                false
            }
            "goal/change" => {
                if let Some(command) = &mut self.goal {
                    match event.data["operation"].as_str() {
                        Some("create" | "edit") => {
                            let goal = &event.data["goal"];
                            command.goal_ref = goal["id"].as_str().zip(goal["revision"].as_u64())
                                .map(|(id, revision)| (id.to_owned(), revision));
                        }
                        Some("clear") => self.goal = None,
                        _ => {}
                    }
                }
                false
            }
            "user/message"
                if event.data.pointer("/source/kind").and_then(Value::as_str) == Some("user") =>
            {
                let Some(turn) = self.open_turn else {
                    return false;
                };
                self.plan = None;
                if self.entries.last().is_some_and(|entry| entry.turn == turn && entry.trigger.is_some()) {
                    self.entries.pop();
                    self.draft.clear();
                } else {
                    self.settle(turn);
                }
                self.entries.push(Message {
                    turn,
                    seq: event.seq,
                    prompt: preview(&event.data["content"], PROMPT_PREVIEW_LIMIT).into_boxed_str(),
                    response: String::new(),
                    trigger: None,
                    command: false,
                });
                true
            }
            "user/message" if !self.started_reply => {
                let Some(turn) = self.open_turn else { return false; };
                if self.entries.last().is_some_and(|entry| entry.turn == turn) { return false; }
                let Some(trigger) = TriggerSource::read(&event.data) else { return false; };
                let source = &event.data["source"];
                let matches_goal = trigger.kind == TriggerKind::Goal && self.goal.as_ref().and_then(|command| command.goal_ref.as_ref())
                    .is_some_and(|(id, revision)| source["goalId"].as_str() == Some(id) && source["revision"].as_u64() == Some(*revision));
                self.plan = None;
                let command = if matches_goal { self.goal.take() } else { None };
                self.add_turn(turn, Some(trigger), command);
                true
            }
            "assistant/message"
                if self.open_turn.is_some_and(|turn| {
                    event.data["turn"]
                            .as_u64()
                            .is_none_or(|reported| reported == turn)
                }) =>
            {
                self.started_reply = true;
                let draft = preview(&event.data["message"]["content"], RESPONSE_PREVIEW_LIMIT);
                if draft.is_empty() || self.draft == draft {
                    return false;
                }
                self.draft = draft;
                false
            }
            "turn/end" => {
                let Some(turn) = self.open_turn.take() else {
                    return false;
                };
                let plan = if self.plan.as_ref().is_some_and(|command| command.seq < self.start_seq) {
                    self.plan.take()
                } else {
                    None
                };
                let new = self.entries.last().is_none_or(|entry| entry.turn != turn);
                if new { self.add_turn(turn, None, plan); }
                self.settle(turn) || new
            }
            _ => false,
        }
    }

    fn wire(&self) -> Value {
        serde_json::to_value(&self.entries).expect("message outline entries serialize")
    }
}

/// Fold already-read events, and publish only delivered messages and settled previews.
/// The window owner registers it, not the shared ready-unit/plugin inventory.
pub fn message_outline_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        key: MESSAGE_OUTLINE_KEY.into(),
        init: Box::new(|_, _| {
            serde_json::to_value(Outline::default()).expect("empty outline serializes")
        }),
        apply: Box::new(|old, event| {
            let Ok(mut state) = Outline::deserialize(old) else {
                return old.clone();
            };
            state.apply(event);
            serde_json::to_value(state).expect("message outline state serializes")
        }),
        fold: None,
        decode: Some(Box::new(|value| {
            Some(Box::new(Folding {
                state: Outline::deserialize(value).ok()?,
                apply: Outline::apply,
                view: Some(Outline::wire),
            }))
        })),
        wire: Some(ProjectionWire {
            view: Box::new(|value| {
                Outline::deserialize(value).map_or(Value::Null, |state| state.wire())
            }),
            summary: false,
        }),
        state_version: 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn ordinary_outline_entry_does_not_grow_to_store_triggers() {
        assert!(size_of::<Message>() <= 2 * size_of::<u64>() + 2 * size_of::<String>());
    }

    #[test]
    fn failed_commands_and_mismatched_goal_rounds_do_not_become_prompts() {
        let mut outline = Outline::default();
        let mut seq = 0;
        let mut apply = |kind: &str, data: Value| {
            outline.apply(&ProjectionEvent {kind: kind.into(), seq, time: 0, data: data.into(), surface_op: None});
            seq += 1;
        };
        apply("command/run", json!({"commandId":"bad","name":"plan","args":" Queued elsewhere","source":{"kind":"user"}}));
        apply("command/done", json!({"commandId":"bad","kind":"error"}));
        apply("turn/start", json!({"turn":1}));
        apply("turn/end", json!({"turn":1}));
        apply("command/run", json!({"commandId":"goal","name":"goal","args":" fix the tests","source":{"kind":"user"}}));
        apply("goal/change", json!({"operation":"edit","goal":{"id":"current","revision":2}}));
        for (turn, id, revision) in [(2,"old",2), (3,"current",1), (4,"current",2), (5,"current",2)] {
            apply("turn/start", json!({"turn":turn}));
            apply("user/message", json!({"source":{"kind":"goal","goalId":id,"revision":revision}}));
            apply("turn/end", json!({"turn":turn}));
        }
        let view = outline.wire();
        assert!(view[0]["trigger"].is_object());
        let prompts: Vec<_> = view.as_array().unwrap().iter().filter(|entry| entry["command"] == true)
            .map(|entry| (&entry["turn"], &entry["prompt"])).collect();
        assert_eq!(prompts, [(&json!(4), &json!("fix the tests"))]);
    }

    #[test]
    fn automatic_rounds_keep_the_trigger_and_last_text_beside_two_prompts() {
        let def = message_outline_definition();
        let mut state = (def.decode.as_ref().unwrap())(&(def.init)(&Value::Null, 0)).unwrap();
        let mut seq = 0;
        let mut apply = |kind: &str, data: Value| {
            state.apply(&ProjectionEvent {kind: kind.into(), seq, time: 0, data: data.into(), surface_op: None});
            seq += 1;
        };
        for turn in 1..=12 {
            apply("turn/start", json!({"turn":turn}));
            let source = if turn <= 2 { "user" } else { "goal" };
            apply("user/message", json!({"role":"user","source":{"kind":source},
                "content":[{"type":"text","text":"Continue the fixture"}]}));
            for text in ["An intermediate reply", "The last answer", "  "] {
                apply("assistant/message", json!({"turn":turn,"message":{"content":[{"type":"text","text":text}]}}));
            }
            apply("turn/end", json!({"turn":turn}));
        }
        let view = state.view().unwrap();
        let bars = view.as_array().unwrap();
        assert_eq!(bars.len(), 12);
        assert!(bars[..2].iter().all(|bar| bar.get("trigger").is_none()));
        for (ix, bar) in bars[2..].iter().enumerate() {
            assert_eq!(bar["seq"], (ix + 2) * 6, "automatic bars anchor to turn/start");
            assert_eq!(bar["trigger"]["kind"], "goal");
            assert_eq!(bar["response"], "The last answer");
        }
        let restored = (def.decode.as_ref().unwrap())(&state.encode()).unwrap();
        assert_eq!(restored.view(), Some(view));
    }

    #[test]
    fn typed_plan_and_goal_commands_are_a_single_prompt_each() {
        let mut outline = Outline::default();
        let mut seq = 0;
        let mut apply = |kind: &str, data: Value| {
            outline.apply(&ProjectionEvent {kind: kind.into(), seq, time: 0, data: data.into(), surface_op: None});
            seq += 1;
        };
        for (turn, name, text) in [(1,"plan","make it faster"), (2,"goal","fix the tests")] {
            apply("command/run", json!({"commandId":name,"name":name,"args":format!(" {text}"),"source":{"kind":"user"}}));
            if name == "goal" {
                apply("goal/change", json!({"operation":"create","goal":{"id":"fixture-goal","revision":1}}));
                apply("command/done", json!({"kind":"success","commandId":name}));
            }
            apply("turn/start", json!({"turn":turn}));
            if name == "plan" {
                apply("user/message", json!({"role":"user","source":{"kind":"user"},
                    "content":[{"type":"text","text":text}]}));
            } else {
                apply("user/message", json!({"role":"user","source":{"kind":"goal","goalId":"fixture-goal","revision":1},
                    "content":[{"type":"text","text":"Continue the goal"}]}));
            }
            apply("turn/end", json!({"turn":turn}));
        }
        let view = outline.wire();
        let bars = view.as_array().unwrap();
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0]["prompt"], "make it faster");
        assert_eq!(bars[1]["prompt"], "fix the tests");
        assert!(bars.iter().all(|bar| bar.get("trigger").is_none()));
    }

    #[test]
    fn delivered_input_changes_the_view_but_unsettled_replies_do_not() {
        let def = message_outline_definition();
        let mut state = (def.decode.as_ref().unwrap())(&(def.init)(&Value::Null, 0)).unwrap();
        let mut seq = 0;
        let mut event = |kind: &str, data| {
            let at = seq;
            seq += 1;
            ProjectionEvent {
                kind: kind.into(),
                seq: at,
                time: 0,
                data,
                surface_op: None,
            }
        };
        let user = |kind, content| json!({"source":{"kind":kind},"content":content});
        state.apply(&event("turn/start", json!({"turn":1}).into()));
        state.apply(&event(
            "user/message",
            user("user", json!([{"type":"image"}])).into(),
        ));
        let first = state.view().unwrap();
        assert_eq!(first, json!([{"turn":1,"seq":1,"prompt":"","response":""}]));
        for text in ["First update", "Second update", "   "] {
            state.apply(&event(
                "assistant/message",
                json!({"turn":1,
                "message":{"content":[{"type":"text","text":text}]}})
                .into(),
            ));
            assert_eq!(state.view().unwrap(), first);
        }
        for kind in [
            "progress-continuation",
            "runtime-context",
            "skill-invocation",
        ] {
            state.apply(&event(
                "user/message",
                user(kind, json!([{"type":"text","text":"internal"}])).into(),
            ));
        }
        assert_eq!(state.view().unwrap(), first);
        let long = "界".repeat(100);
        state.apply(&event(
            "user/message",
            user("user", json!([{"type":"text","text":long}])).into(),
        ));
        let second = state.view().unwrap();
        assert_eq!(second[0]["response"], "Second update");
        let prompt = second[1]["prompt"].as_str().unwrap();
        assert_eq!(prompt.encode_utf16().count(), 50);
        assert!(prompt.ends_with('…'));
        state.apply(&event(
            "user/message",
            user("user", json!([{"type":"text","text":"Together"}])).into(),
        ));
        assert_eq!(state.view().unwrap()[1]["response"], "");
        let resumed = state.encode();
        let mut restored = (def.decode.as_ref().unwrap())(&resumed).unwrap();
        let final_reply = event(
            "assistant/message",
            json!({"message":{"content":[{"type":"text","text":"Done"}]} }).into(),
        );
        let end = event("turn/end", json!({"turn":1}).into());
        for event in [&final_reply, &end] {
            restored.apply(event);
            state.apply(event);
        }
        let done = state.view().unwrap();
        assert_eq!(done[2]["response"], "Done");
        assert_eq!(restored.view().unwrap(), done);
    }
}
