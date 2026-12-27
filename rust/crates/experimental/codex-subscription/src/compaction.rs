//! Long chats the service compacts itself (subscription-compaction.js). Its
//! sealed summary is stored with the answer it came with and replaces the text
//! before that answer in later requests, while the chat's own log stays whole.
use crate::reasoning::{BYTES, bounded, digest, hash};
use dsh_llm_llm::units::u085b::{
    message::{Message, RequestMessage},
    types::{ContentBlock, FinishReason, GenerateOptions, ReplayEnvelope, StreamChunk},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) const KEY: &str = "codexCompactionV1";
pub(crate) const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Checkpoint {
    created_at: i64,
    scope: String,
    prefix: String,
    content: String,
    items: Vec<Value>,
    digest: String,
}

/// What the chat says up to a point. An answer's private data is left out: it
/// changes with every checkpoint.
fn history(messages: &[RequestMessage]) -> Option<String> {
    let rows: Vec<_> = messages
        .iter()
        .map(|message| {
            let mut row = json!(message);
            if let Some(source) = row.get("source").cloned() {
                row["source"] = json!({"kind":source["kind"],"provider":source["provider"],"model":source["model"]});
            }
            row
        })
        .collect();
    digest(&rows)
}

/// When the service should compact: at 80% of the window, or early enough to
/// leave room for the answer (context-budget.js:15-25). `None` means the window
/// is too small for that.
pub(crate) fn threshold(window: Option<u64>, reserved: u64) -> Option<u64> {
    let Some(window) = window else {
        return Some(100_000);
    };
    let pressure = window.saturating_sub(reserved).saturating_sub(65_536);
    Some(pressure.min(window * 4 / 5)).filter(|limit| *limit >= 1000)
}

/// One request that lets the service compact the chat.
pub(crate) struct Request {
    scope: String,
    prefix: Option<String>,
    blocks: Vec<(f64, ContentBlock)>,
}
impl Request {
    /// Take over the newest checkpoint of `options`: its items, with the
    /// messages they stand for removed. Only one made for this account, model
    /// and exact history counts.
    pub fn begin(options: &mut GenerateOptions, account: &str, now: i64) -> (Self, Vec<Value>) {
        let scope = hash(json!([account, options.model]).to_string());
        let prefix = history(&options.messages);
        let messages = &options.messages;
        let found = messages.iter().enumerate().rev().find_map(|(at, message)| {
            let Some(Message::Assistant { source, content, .. }) = message.message() else {
                return None;
            };
            let saved = source.replay_state()?["response"].get(KEY)?;
            Some((at, serde_json::from_value::<Checkpoint>(saved.clone()).ok(), content))
        });
        let mut items = Vec::new();
        if let Some((at, Some(saved), content)) = found
            && saved.created_at <= now
            && now - saved.created_at <= MAX_AGE_MS
            && saved.scope == scope
            && Some(&saved.content) == digest(content).as_ref()
            && saved.items.first().is_some_and(|item| {
                item["type"] == "compaction" && item["encrypted_content"].is_string()
            })
            && bounded(&saved.items, MAX_BYTES).map(hash).as_ref() == Some(&saved.digest)
            && history(&messages[..at]).as_ref() == Some(&saved.prefix)
        {
            items = saved.items;
            let mut index = 0;
            options.messages.retain(|message| {
                index += 1;
                index > at + 1 || message.role() == "system"
            });
        }
        (Self { scope, prefix, blocks: Vec::new() }, items)
    }
    /// Store the summary a finished answer brought along. The stream hands it
    /// over as the bare items. Returns whether one came and was stored.
    pub fn observe(&mut self, chunk: &mut StreamChunk, now: i64) -> Option<bool> {
        match chunk {
            StreamChunk::BlockEnd { index, block } => self.blocks.push((*index, block.clone())),
            StreamChunk::Finish {
                reason: FinishReason::Stop | FinishReason::ToolCalls,
                replay_state: Some(ReplayEnvelope { response, .. }),
            } => {
                let Some(Value::Array(items)) = response.as_object_mut().and_then(|r| r.remove(KEY))
                else {
                    return None;
                };
                self.blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
                let blocks: Vec<_> = self.blocks.iter().map(|(_, block)| block).collect();
                if let (Some(prefix), Some(content), Some(sealed)) =
                    (self.prefix.take(), digest(&blocks), bounded(&items, MAX_BYTES).map(hash))
                {
                    response[KEY] = json!(Checkpoint {
                        created_at: now,
                        scope: self.scope.clone(),
                        prefix,
                        content,
                        items,
                        digest: sealed,
                    });
                }
                return Some(response.get(KEY).is_some());
            }
            _ => {}
        }
        None
    }
}

/// Ask for compaction at `limit` and put the last summary first.
pub(crate) fn prepare(body: &mut Value, mut items: Vec<Value>, limit: u64) {
    if let Value::Array(input) = body["input"].take() {
        items.extend(input);
    }
    body["input"] = Value::Array(items);
    body["context_management"] = json!([{"type":"compaction","compact_threshold":limit}]);
}

const _: () = assert!(MAX_BYTES < BYTES);

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_llm_llm::units::u085b::message::create_assistant_message;

    fn user(text: &str) -> Value {
        json!({"role":"user","id":text,"content":[{"type":"text","text":text}],"source":{"kind":"user"}})
    }
    fn options(rows: &[Value]) -> GenerateOptions {
        serde_json::from_value(json!({"provider":"openai-codex","model":"gpt-6.1-sol","messages":rows}))
            .unwrap()
    }
    fn sealed() -> Value {
        json!([{"type":"compaction","encrypted_content":"opaque"},{"type":"message","id":"msg_1"}])
    }
    /// The answer to `rows`, with the summary the service sent along.
    fn answer(rows: &[Value], now: i64) -> Value {
        let (mut request, items) = Request::begin(&mut options(rows), "account", now);
        assert!(items.is_empty());
        let block = ContentBlock::Text { text: "answer".into(), extra: Default::default() };
        request.observe(&mut StreamChunk::BlockEnd { index: 0.0, block: block.clone() }, now);
        let mut finish = StreamChunk::Finish {
            reason: FinishReason::Stop,
            replay_state: Some(ReplayEnvelope {
                response: json!({"kind":"openai-codex","version":1,KEY:sealed()}),
                blocks: Some(vec![json!({"type":"text"})]),
            }),
        };
        request.observe(&mut finish, now);
        let StreamChunk::Finish { replay_state: Some(replay), .. } = finish else { panic!() };
        json!(create_assistant_message(vec![block], "openai-codex", "gpt-6.1-sol", Some(json!(replay))))
    }

    // tests/subscription-compaction.test.mjs
    #[test]
    fn a_summary_replaces_the_text_before_its_answer() {
        let system = json!({"role":"system","id":"s","content":[{"type":"text","text":"rules"}],"source":{"kind":"system-prompt"}});
        let mut rows = vec![system, user("first")];
        rows.push(answer(&rows, 1_000));
        rows.push(user("second"));
        let mut next = options(&rows);
        let (_, items) = Request::begin(&mut next, "account", 2_000);
        assert_eq!(json!(items), sealed());
        let roles: Vec<_> = next.messages.iter().map(RequestMessage::role).collect();
        assert_eq!(roles, ["system", "user"]);
        let mut body = json!({"input":[{"role":"user"}]});
        prepare(&mut body, items, 1234);
        assert_eq!(body["input"][0]["type"], "compaction");
        assert_eq!(body["input"][2]["role"], "user");
        assert_eq!(body["context_management"][0]["compact_threshold"], 1234);
    }

    #[test]
    fn another_account_edited_text_and_age_drop_the_summary() {
        let mut rows = vec![user("first")];
        rows.push(answer(&rows, 1_000));
        rows.push(user("second"));
        let kept = |rows: &[Value], account: &str, now: i64| {
            let mut next = options(rows);
            let (_, items) = Request::begin(&mut next, account, now);
            assert_eq!(items.is_empty(), next.messages.len() == rows.len());
            !items.is_empty()
        };
        assert!(kept(&rows, "account", 2_000));
        assert!(!kept(&rows, "another", 2_000));
        assert!(!kept(&rows, "account", 2_000 + MAX_AGE_MS));
        assert!(!kept(&rows, "account", 0));
        for (row, field) in [(0, "first"), (1, "answer")] {
            let mut edited = rows.clone();
            assert_eq!(edited[row]["content"][0]["text"], field);
            edited[row]["content"][0]["text"] = json!("edited");
            assert!(!kept(&edited, "account", 2_000));
        }
        let saved = &mut rows[1]["source"]["replayState"]["response"][KEY];
        saved["items"][0]["encrypted_content"] = json!("changed");
        assert!(!kept(&rows, "account", 2_000));
    }

    // tests/subscription-compaction.test.mjs, context-budget.js
    #[test]
    fn the_limit_leaves_room_for_the_answer() {
        assert_eq!(threshold(None, 0), Some(100_000));
        assert_eq!(threshold(Some(400_000), 0), Some(320_000));
        assert_eq!(threshold(Some(258_400), 0), Some(192_864));
        assert_eq!(threshold(Some(258_400), 100_000), Some(92_864));
        assert_eq!(threshold(Some(66_000), 0), None);
    }
}
