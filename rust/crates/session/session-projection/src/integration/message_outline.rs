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
    entries: Vec<Message>,
    draft: String,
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
    prompt: String,
    response: String,
}

fn preview(content: &Value, limit: usize) -> String {
    content
        .as_array()
        .and_then(|blocks| preview_content(blocks, limit).ok())
        .unwrap_or_default()
}

impl Outline {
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
                self.draft.clear();
                false
            }
            "user/message"
                if event.data.pointer("/source/kind").and_then(Value::as_str) == Some("user") =>
            {
                let Some(turn) = self.open_turn else {
                    return false;
                };
                self.settle(turn);
                self.entries.push(Message {
                    turn,
                    seq: event.seq,
                    prompt: preview(&event.data["content"], PROMPT_PREVIEW_LIMIT),
                    response: String::new(),
                });
                true
            }
            "assistant/message"
                if self.open_turn.is_some_and(|turn| {
                    self.entries.last().is_some_and(|entry| entry.turn == turn)
                        && event.data["turn"]
                            .as_u64()
                            .is_none_or(|reported| reported == turn)
                }) =>
            {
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
                self.settle(turn)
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
        state_version: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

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
