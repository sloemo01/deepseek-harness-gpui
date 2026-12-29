//! One Responses stream per attempt. HTTP status, SSE framing and retry scheduling belong to the caller.
//! See tests/transport-contract.test.mjs:33-55,105-109 and tests/pi-ai-runtime.test.mjs:35-62 (04bc028).
use std::collections::BTreeMap;

use dsh_llm_llm::units::u085b::types::{
    ContentBlock, FinishReason, ReplayEnvelope, StreamChunk, TokenUsage,
};
use serde_json::{Value, json};

use crate::failure::{Failure, Kind};

/// Why a stream ended early.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EventError {
    /// The stream broke the protocol. Parse errors can quote the payload, so none is kept.
    Invalid,
    Failed(Failure),
}
impl From<Kind> for EventError {
    fn from(kind: Kind) -> Self {
        Self::Failed(kind.into())
    }
}

#[derive(Default)]
pub(crate) struct Events {
    started: bool,
    finished: bool,
    response_id: Option<String>,
    // Sparse server output indices need not match the order DSH first saw each block.
    outputs: BTreeMap<u64, Block>,
    replay: Vec<Value>,
    tools: bool,
    /// The service's own summary of the chat and every item after it.
    compacted: Option<Vec<Value>>,
}

struct Block {
    index: usize,
    kind: &'static str,
    item: Value,
    parts: BTreeMap<u64, String>,
    ended: bool,
}

fn required(value: &Value) -> Result<&str, EventError> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(EventError::Invalid)
}

fn index(value: &Value) -> Result<u64, EventError> {
    if value.is_null() {
        Ok(0)
    } else {
        value.as_u64().ok_or(EventError::Invalid)
    }
}

impl Events {
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Returns exactly one Finish on success. An error terminates this attempt without
    /// synthesizing a successful completion or finalizing a pending tool.
    pub fn push(&mut self, data: &str) -> Result<Vec<StreamChunk>, EventError> {
        if self.finished || data.trim().is_empty() {
            return Ok(Vec::new());
        }
        let result = serde_json::from_str::<Value>(data)
            .map_err(|_| EventError::Invalid)
            .and_then(|event| self.apply(&event));
        match &result {
            Ok(chunks) => self.started |= !chunks.is_empty(),
            Err(_) => self.finished = true,
        }
        result
    }

    fn apply(&mut self, event: &Value) -> Result<Vec<StreamChunk>, EventError> {
        let mut chunks = Vec::new();
        // Unknown frames are not this reader's business (pi-ai skips them too).
        let Some(ty) = event["type"].as_str().filter(|ty| !ty.is_empty()) else {
            return Ok(chunks);
        };
        let response = &event["response"];
        if matches!(ty, "error" | "response.failed" | "response.cancelled")
            || matches!(response["status"].as_str(), Some("failed" | "cancelled"))
            || !response["error"].is_null()
        {
            return Err(EventError::Failed(Failure::event(event, self.started)));
        }
        if !ty.starts_with("response.") {
            return Ok(chunks);
        }
        if let Some(id) = response["id"].as_str() {
            if self
                .response_id
                .as_deref()
                .is_some_and(|previous| previous != id)
            {
                return Err(EventError::Invalid);
            }
            self.response_id = Some(id.to_owned());
        }
        if ty == "response.output_item.done" {
            let item = &event["item"];
            match &mut self.compacted {
                _ if item["type"] == "compaction" => self.compacted = Some(vec![item.clone()]),
                Some(items) => items.push(item.clone()),
                None => {}
            }
        }
        match ty {
            "response.output_item.added" | "response.output_item.done" => self.item(
                index(&event["output_index"])?,
                &event["item"],
                ty.ends_with(".done"),
                &mut chunks,
            )?,
            "response.output_text.delta"
            | "response.output_text.done"
            | "response.refusal.delta"
            | "response.refusal.done"
            | "response.reasoning_summary_text.delta"
            | "response.reasoning_summary_text.done"
            | "response.reasoning_text.delta"
            | "response.reasoning_text.done"
            | "response.function_call_arguments.delta"
            | "response.function_call_arguments.done" => {
                let (kind, field) = if ty.starts_with("response.reasoning") {
                    ("reasoning", "text")
                } else if ty.starts_with("response.function_call") {
                    ("tool-call", "arguments")
                } else if ty.starts_with("response.refusal") {
                    ("text", "refusal")
                } else {
                    ("text", "text")
                };
                let part = index(if ty.starts_with("response.reasoning_summary") {
                    &event["summary_index"]
                } else {
                    &event["content_index"]
                })?;
                let done = ty.ends_with(".done");
                let text = event[if done { field } else { "delta" }]
                    .as_str()
                    .ok_or(EventError::Invalid)?;
                let block = self.block(
                    index(&event["output_index"])?,
                    kind,
                    &Value::Null,
                    &mut chunks,
                )?;
                block.append(part, text, done, &mut chunks)?;
            }
            "response.done" | "response.completed" | "response.incomplete" => {
                self.complete(response, ty == "response.incomplete", &mut chunks)?
            }
            _ => {} // lifecycle, annotations and part boundaries carry no display deltas
        }
        Ok(chunks)
    }

    fn block(
        &mut self,
        output: u64,
        kind: &'static str,
        item: &Value,
        chunks: &mut Vec<StreamChunk>,
    ) -> Result<&mut Block, EventError> {
        let block = self.outputs.entry(output).or_insert_with(|| {
            let index = self.replay.len();
            self.replay.push(json!({"type":kind}));
            chunks.push(StreamChunk::BlockStart {
                index: index as f64,
                block_type: kind.into(),
            });
            Block {
                index,
                kind,
                item: item.clone(),
                parts: BTreeMap::new(),
                ended: false,
            }
        });
        if block.kind != kind {
            return Err(EventError::Invalid);
        }
        Ok(block)
    }

    fn item(
        &mut self,
        output: u64,
        item: &Value,
        done: bool,
        chunks: &mut Vec<StreamChunk>,
    ) -> Result<(), EventError> {
        let kind = match required(&item["type"])? {
            "message" => "text",
            "reasoning" => "reasoning",
            "function_call" => "tool-call",
            _ => return Ok(()),
        };
        if kind == "tool-call" && done && item["status"] == "incomplete" {
            // An incomplete call can be followed by response.incomplete, but it is never executable.
            self.block(output, kind, item, chunks)?;
            return Ok(());
        }
        let block = self.block(output, kind, item, chunks)?;
        if block.ended {
            return Ok(());
        }
        for field in ["id", "call_id", "name"] {
            if !block.item[field].is_null()
                && !item[field].is_null()
                && block.item[field] != item[field]
            {
                return Err(EventError::Invalid);
            }
        }
        if let Some(fields) = item.as_object() {
            for (key, value) in fields {
                block.item[key.as_str()] = value.clone();
            }
        }
        if done {
            let idx = block.index;
            let metadata = block.end(chunks)?;
            self.replay[idx] = metadata;
            self.tools |= kind == "tool-call";
        }
        Ok(())
    }

    fn complete(
        &mut self,
        response: &Value,
        incomplete: bool,
        chunks: &mut Vec<StreamChunk>,
    ) -> Result<(), EventError> {
        if !response.is_object()
            || !matches!(
                response["status"].as_str(),
                None | Some("completed" | "incomplete")
            )
        {
            return Err(EventError::Invalid);
        }
        let limited = incomplete || response["status"] == "incomplete";
        if limited
            && let Some(reason) = response
                .pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
                .filter(|reason| !matches!(*reason, "max_output_tokens" | "max_tokens"))
        {
            return Err(EventError::Failed(Failure::incomplete(reason)));
        }
        if let Some(items) = response["output"].as_array() {
            for (i, item) in items.iter().enumerate() {
                if limited && item["type"] == "function_call" {
                    continue;
                }
                self.item(i as u64, item, true, chunks)?;
            }
        }
        for block in self.outputs.values_mut().filter(|b| !b.ended) {
            if block.kind == "tool-call" {
                // No output_item.done and no authoritative completed output. Never commit a partial call.
                if limited {
                    continue;
                }
                return Err(EventError::Invalid);
            }
            self.replay[block.index] = block.end(chunks)?;
        }
        if response["usage"].is_object() {
            chunks.push(StreamChunk::Usage {
                usage: usage(&response["usage"]),
            });
        }
        let reason = if limited {
            FinishReason::MaxTokens
        } else if self.tools {
            FinishReason::ToolCalls
        } else if self.replay.is_empty() {
            return Err(Kind::Empty.into());
        } else {
            FinishReason::Stop
        };
        let mut metadata = json!({"kind":"openai-codex","version":1});
        if let Some(id) = self.response_id.take() {
            metadata["responseId"] = Value::String(id);
        }
        if !incomplete
            && let Some(items) = self.compacted.take()
            && crate::reasoning::bounded(&items, crate::compaction::MAX_BYTES).is_some()
        {
            metadata[crate::compaction::KEY] = json!(items);
        }
        chunks.push(StreamChunk::Finish {
            reason,
            replay_state: Some(ReplayEnvelope {
                response: metadata,
                blocks: Some(std::mem::take(&mut self.replay)),
            }),
        });
        self.finished = true;
        Ok(())
    }
}

impl Block {
    /// A done payload is a snapshot, not another delta. Emit only unseen suffixes.
    fn append(
        &mut self,
        part: u64,
        text: &str,
        snapshot: bool,
        chunks: &mut Vec<StreamChunk>,
    ) -> Result<(), EventError> {
        if self.ended {
            return Ok(());
        }
        let paragraph =
            self.kind == "reasoning" && !self.parts.is_empty() && !self.parts.contains_key(&part);
        let existing = self.parts.entry(part).or_default();
        let delta = if !snapshot {
            text
        } else if let Some(unseen) = text.strip_prefix(existing.as_str()) {
            unseen
        } else {
            // The finished text wins; the block's end carries it whole.
            *existing = text.to_owned();
            return Ok(());
        };
        if delta.is_empty() {
            return Ok(());
        }
        existing.push_str(delta);
        let index = self.index as f64;
        chunks.push(match self.kind {
            "text" => StreamChunk::TextDelta {
                index,
                text: delta.into(),
            },
            "reasoning" => StreamChunk::ReasoningDelta {
                index,
                text: if paragraph {
                    format!("\n\n{delta}")
                } else {
                    delta.into()
                },
            },
            "tool-call" => StreamChunk::ToolCallDelta {
                index,
                id: required(&self.item["call_id"])?.into(),
                name: Some(required(&self.item["name"])?.into()),
                arguments_delta: delta.into(),
            },
            _ => return Err(EventError::Invalid),
        });
        Ok(())
    }

    fn end(&mut self, chunks: &mut Vec<StreamChunk>) -> Result<Value, EventError> {
        let item = std::mem::take(&mut self.item);
        let mut metadata = json!({"type":self.kind});
        if let Some(id) = item["id"].as_str() {
            metadata["id"] = json!(id);
        }
        let block = if self.kind == "tool-call" {
            let id = required(&item["call_id"])?.to_owned();
            let name = required(&item["name"])?.to_owned();
            let streamed = self.parts.remove(&0).unwrap_or_default();
            let arguments = item["arguments"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&streamed);
            if let Some(suffix) = arguments.strip_prefix(&streamed)
                && !suffix.is_empty()
            {
                chunks.push(StreamChunk::ToolCallDelta {
                    index: self.index as f64,
                    id: id.clone(),
                    name: Some(name.clone()),
                    arguments_delta: suffix.into(),
                });
            }
            ContentBlock::ToolCall {
                id,
                name,
                arguments: arguments.to_owned(),
                extra: Default::default(),
            }
        } else {
            let reasoning = self.kind == "reasoning";
            let field = if reasoning { "summary" } else { "content" };
            if let Some(parts) = item[field].as_array() {
                for (i, part) in parts.iter().enumerate() {
                    if let Some(text) = part["text"].as_str().or_else(|| part["refusal"].as_str()) {
                        self.append(i as u64, text, true, chunks)?;
                    }
                }
            }
            let text = self
                .parts
                .values()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(if reasoning { "\n\n" } else { "" });
            self.parts.clear();
            if reasoning {
                // The opaque reasoning item is model history, never display text.
                if item.is_object() {
                    metadata["item"] = item;
                }
                ContentBlock::reasoning_block(text)
            } else {
                if let Some(phase) = item["phase"].as_str() {
                    metadata["phase"] = json!(phase);
                }
                ContentBlock::text_block(text)
            }
        };
        self.ended = true;
        chunks.push(StreamChunk::BlockEnd {
            index: self.index as f64,
            block,
        });
        Ok(metadata)
    }
}

// tests/transport-contract.test.mjs:33-55: cached and written tokens are included in the wire input count.
fn usage(raw: &Value) -> TokenUsage {
    let input = raw["input_tokens"].as_u64().unwrap_or_default();
    let output = raw["output_tokens"].as_u64().unwrap_or_default();
    let details = &raw["input_tokens_details"];
    let read = details["cached_tokens"].as_u64().map(|v| v.min(input));
    let remaining = input - read.unwrap_or_default();
    let written = details["cache_write_tokens"]
        .as_u64()
        .map(|v| v.min(remaining));
    TokenUsage {
        input_tokens: (remaining - written.unwrap_or_default()) as f64,
        cache_read_tokens: read.map(|v| v as f64),
        cache_write_tokens: written.map(|v| v as f64),
        output_tokens: output as f64,
        reasoning_tokens: raw["output_tokens_details"]["reasoning_tokens"]
            .as_u64()
            .map(|v| v as f64),
        total_tokens: Some(
            raw["total_tokens"]
                .as_u64()
                .unwrap_or_else(|| input.saturating_add(output)) as f64,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(frames: &[Value]) -> Result<Vec<StreamChunk>, EventError> {
        let mut events = Events::default();
        let mut chunks = Vec::new();
        for frame in frames {
            chunks.extend(events.push(&frame.to_string())?);
        }
        Ok(chunks)
    }

    // tests/transport-contract.test.mjs:33-55,105-109 and tests/codex-instructions.test.mjs:26.
    #[test]
    fn reasoning_replay_text_and_disjoint_usage() -> Result<(), EventError> {
        let reason = json!({"type":"reasoning","id":"r1","summary":[{"type":"summary_text","text":"Part 1"},{"type":"summary_text","text":"Part 2"}],"encrypted_content":"opaque"});
        let message = json!({"type":"message","id":"m1","role":"assistant","phase":"final_answer","content":[{"type":"output_text","text":"ok"}]});
        let chunks = collect(&[
            json!({"type":"response.created","response":{"id":"resp_fixture"}}),
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"reasoning","id":"r1","summary":[]}}),
            json!({"type":"response.reasoning_summary_text.delta","summary_index":0,"output_index":0,"delta":"Part 1"}),
            json!({"type":"response.reasoning_summary_text.done","summary_index":0,"output_index":0,"text":"Part 1"}),
            json!({"type":"response.output_item.added","output_index":1,"item":{"type":"message","id":"m1","content":[]}}),
            json!({"type":"response.output_text.delta","output_index":1,"content_index":0,"delta":"o"}),
            json!({"type":"response.output_item.done","output_index":1,"item":message}),
            json!({"type":"response.output_item.done","output_index":0,"item":reason}),
            json!({"type":"response.done","response":{"status":"completed","output":[reason,message],"usage":{"input_tokens":100,"output_tokens":5,"total_tokens":105,"input_tokens_details":{"cached_tokens":80,"cache_write_tokens":7},"output_tokens_details":{"reasoning_tokens":3}}}}),
            json!({"type":"response.completed","response":{}}),
        ])?;
        assert_eq!(
            chunks
                .iter()
                .map(StreamChunk::chunk_type)
                .collect::<Vec<_>>(),
            [
                "block-start",
                "reasoning-delta",
                "block-start",
                "text-delta",
                "text-delta",
                "block-end",
                "reasoning-delta",
                "block-end",
                "usage",
                "finish"
            ]
        );
        assert_eq!(
            chunks[5],
            StreamChunk::BlockEnd {
                index: 1.0,
                block: ContentBlock::text_block("ok")
            }
        );
        assert_eq!(
            chunks[7],
            StreamChunk::BlockEnd {
                index: 0.0,
                block: ContentBlock::reasoning_block("Part 1\n\nPart 2")
            }
        );
        let StreamChunk::Usage { usage } = &chunks[8] else {
            panic!()
        };
        assert_eq!(
            (
                usage.input_tokens,
                usage.cache_read_tokens,
                usage.cache_write_tokens
            ),
            (13.0, Some(80.0), Some(7.0))
        );
        assert_eq!(
            (usage.accounted_total(), usage.reasoning_tokens),
            (105.0, Some(3.0))
        );
        let StreamChunk::Finish {
            reason: FinishReason::Stop,
            replay_state:
                Some(ReplayEnvelope {
                    response,
                    blocks: Some(blocks),
                }),
        } = &chunks[9]
        else {
            panic!()
        };
        assert_eq!(response["responseId"], "resp_fixture");
        assert_eq!(blocks[0]["item"], reason);
        assert_eq!(blocks[1]["phase"], "final_answer");
        Ok(())
    }

    // tests/pi-ai-runtime.test.mjs:35-62.
    #[test]
    fn tool_snapshots_do_not_duplicate_arguments_or_commit_interruptions() -> Result<(), EventError>
    {
        let added = json!({"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","name":"read","id":"fc_fixture","call_id":"call_fixture","arguments":""}});
        let args = r#"{"path":"notes.txt"}"#;
        let mut events = Events::default();
        let mut chunks = events.push(&added.to_string())?;
        for delta in [&args[..14], &args[14..]] {
            chunks.extend(events.push(&json!({"type":"response.function_call_arguments.delta","output_index":0,"delta":delta}).to_string())?);
        }
        assert!(
            !chunks
                .iter()
                .any(|c| matches!(c, StreamChunk::BlockEnd { .. }))
        );
        chunks.extend(events.push(&json!({"type":"response.function_call_arguments.done","output_index":0,"arguments":args}).to_string())?);
        chunks.extend(events.push(&json!({"type":"response.output_item.done","output_index":0,"item":{"type":"function_call","name":"read","id":"fc_fixture","call_id":"call_fixture","arguments":args}}).to_string())?);
        chunks.extend(
            events.push(r#"{"type":"response.completed","response":{"status":"completed"}}"#)?,
        );
        assert_eq!(chunks.len(), 5);
        assert!(
            matches!(&chunks[3],StreamChunk::BlockEnd{block:ContentBlock::ToolCall{id,name,arguments,..},..} if id=="call_fixture" && name=="read" && arguments==args)
        );
        assert!(
            matches!(&chunks[4],StreamChunk::Finish{reason:FinishReason::ToolCalls,replay_state:Some(ReplayEnvelope{blocks:Some(blocks),..})} if blocks[0]["id"]=="fc_fixture")
        );
        for terminal in [
            json!({"type":"error","message":"fixture interrupted"}),
            json!({"type":"response.completed","response":{"output":[]}}),
        ] {
            let mut interrupted = Events::default();
            interrupted.push(&added.to_string())?;
            interrupted.push(r#"{"type":"response.function_call_arguments.delta","delta":"{"}"#)?;
            assert!(interrupted.push(&terminal.to_string()).is_err());
            assert!(interrupted.finished());
        }
        Ok(())
    }

    #[test]
    fn terminal_output_without_deltas_retains_hidden_reasoning_and_refusal()
    -> Result<(), EventError> {
        let chunks = collect(&[
            json!({"type":"response.completed","response":{"output":[{"type":"reasoning","id":"r","encrypted_content":"opaque","summary":[]},{"type":"message","id":"m","content":[{"type":"refusal","refusal":"No"}]}]}}),
        ])?;
        assert_eq!(
            chunks[1],
            StreamChunk::BlockEnd {
                index: 0.0,
                block: ContentBlock::reasoning_block("")
            }
        );
        assert_eq!(
            chunks[4],
            StreamChunk::BlockEnd {
                index: 1.0,
                block: ContentBlock::text_block("No")
            }
        );
        assert!(
            matches!(&chunks[5],StreamChunk::Finish{replay_state:Some(ReplayEnvelope{blocks:Some(blocks),..}),..} if blocks[0]["item"]["encrypted_content"]=="opaque")
        );
        Ok(())
    }

    #[test]
    fn progress_text_remains_a_distinct_block_before_a_tool_call() -> Result<(), EventError> {
        let text = "I checked the input; I’ll read the next file.";
        let message = json!({"type":"message","id":"m1","role":"assistant","phase":"commentary",
            "content":[{"type":"output_text","text":text}]});
        let call = json!({"type":"function_call","id":"f1","call_id":"c1","name":"read","arguments":"{}"});
        let chunks = collect(&[
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"message","id":"m1","content":[]}}),
            json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":text}),
            json!({"type":"response.output_item.done","output_index":0,"item":message}),
            json!({"type":"response.output_item.done","output_index":1,"item":call}),
            json!({"type":"response.completed","response":{"output":[message,call],"status":"completed"}}),
        ])?;
        assert_eq!(chunks[1], StreamChunk::TextDelta { index: 0.0, text: text.into() });
        let settled: Vec<_> = chunks.iter().filter_map(|chunk| match chunk {
            StreamChunk::BlockEnd { block, .. } => Some(block),
            _ => None,
        }).collect();
        assert_eq!(settled.len(), 2);
        assert_eq!(settled[0], &ContentBlock::text_block(text));
        assert!(matches!(settled[1], ContentBlock::ToolCall { id, name, .. } if id == "c1" && name == "read"));
        assert!(matches!(chunks.last(), Some(StreamChunk::Finish {
            reason: FinishReason::ToolCalls, replay_state: Some(ReplayEnvelope { blocks: Some(blocks), .. }),
        }) if blocks.len() == 2 && blocks[0]["phase"] == "commentary" && blocks[1]["type"] == "tool-call"));
        Ok(())
    }

    fn failed(result: Result<Vec<StreamChunk>, EventError>) -> Failure {
        match result {
            Err(EventError::Failed(failure)) => failure,
            other => panic!("{other:?}"),
        }
    }

    // tests/model-retry-hint.test.mjs:119-132: output, not the opening event, rules out a replay.
    #[test]
    fn an_overload_is_replayed_until_output_starts() -> Result<(), EventError> {
        let overload = r#"{"type":"error","message":"Our servers are currently overloaded. Please try again later."}"#;
        let mut events = Events::default();
        events.push(r#"{"type":"ping"}"#)?;
        events.push(r#"{"type":"response.created","response":{"id":"resp_fixture"}}"#)?;
        events.push(r#"{"response":{}}"#)?;
        assert_eq!(failed(events.push(overload)).kind, Kind::Server);
        assert!(events.finished());
        assert!(
            events
                .push(r#"{"type":"response.done","response":{}}"#)?
                .is_empty()
        );
        let mut events = Events::default();
        events.push(r#"{"type":"response.output_text.delta","delta":"partial output"}"#)?;
        let late = failed(events.push(overload));
        assert_eq!(
            (late.kind, late.cause.as_deref()),
            (Kind::Refused, Some("capacity"))
        );
        assert_eq!(Events::default().push("{private"), Err(EventError::Invalid));
        Ok(())
    }

    #[test]
    fn a_completed_answer_needs_content() {
        let done =
            json!({"type":"response.completed","response":{"status":"completed","output":[]}});
        assert_eq!(failed(collect(&[done])).kind, Kind::Empty);
        // Reasoning alone is an answer, and an output limit is its own reason.
        assert!(collect(&[json!({"type":"response.completed","response":{"output":[{"type":"reasoning","id":"r","summary":[]}]}})]).is_ok());
    }

    #[test]
    fn the_finished_text_replaces_a_different_stream() -> Result<(), EventError> {
        let chunks = collect(&[
            json!({"type":"response.output_text.delta","delta":"teh answer"}),
            json!({"type":"response.output_item.done","item":{"type":"message","id":"m","content":[{"type":"output_text","text":"the answer"}]}}),
        ])?;
        assert_eq!(
            chunks.last(),
            Some(&StreamChunk::BlockEnd {
                index: 0.0,
                block: ContentBlock::text_block("the answer")
            })
        );
        Ok(())
    }

    #[test]
    fn output_limit_and_content_filter_are_distinct() -> Result<(), EventError> {
        let terminal = |reason: &str| json!({"type":"response.incomplete","response":{"status":"incomplete","incomplete_details":{"reason":reason}}});
        let chunks = collect(&[terminal("max_output_tokens")])?;
        assert!(matches!(
            chunks.as_slice(),
            [StreamChunk::Finish {
                reason: FinishReason::MaxTokens,
                ..
            }]
        ));
        assert_eq!(
            failed(collect(&[terminal("content_filter")]))
                .message
                .as_deref(),
            Some("Response incomplete: content_filter")
        );
        Ok(())
    }

    // tests/subscription-compaction.test.mjs: the summary and all after it.
    #[test]
    fn a_compacted_answer_carries_the_summary() -> Result<(), EventError> {
        let message = json!({"type":"message","id":"msg_1","role":"assistant","content":[{"type":"output_text","text":"ok"}]});
        let sealed = json!({"type":"compaction","encrypted_content":"opaque"});
        let finish = |status: &str| -> Result<Value, EventError> {
            let chunks = collect(&[
                json!({"type":"response.output_item.done","output_index":0,"item":sealed}),
                json!({"type":"response.output_item.done","output_index":1,"item":message}),
                json!({"type":format!("response.{status}"),"response":{"status":status}}),
            ])?;
            match chunks.last() {
                Some(StreamChunk::Finish { replay_state: Some(replay), .. }) => Ok(replay.response.clone()),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(finish("completed")?[crate::compaction::KEY], json!([sealed, message]));
        Ok(())
    }
}
