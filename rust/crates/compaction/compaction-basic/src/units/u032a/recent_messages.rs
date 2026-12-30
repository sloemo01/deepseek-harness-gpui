//! The newest messages of a summarized span, quoted as text after its summary.

use std::collections::HashMap;

use serde_json::Value;

use super::session::{Session, SessionSeq, TokenMeter};
use super::summarizer::{ContentBlock, Message};
use super::types::ToolResultLimits;

/// Most bytes of quoted text, whatever the token budget allows.
pub const QUOTE_MAX_BYTES: usize = 512 * 1024;

/// Message sources that carry a person's or an external task's input.
const DIALOGUE_SOURCE_KINDS: &[&str] = &[
    "user",
    "user-question-reply",
    "im",
    "agent-message",
    "team-message",
    "goal",
    "schedule",
    "webhook",
];

/// Tool result waiting for the assistant message that called it, already cut.
struct ToolRecord {
    failed: bool,
    text: String,
}

/// Records whole messages from the newest backwards until the next one would
/// exceed `budget_tokens` or [`QUOTE_MAX_BYTES`]. Only one message is read
/// from the log at a time.
pub(super) fn recent_messages(
    session: &Session,
    seqs: &[SessionSeq],
    budget_tokens: u64,
    meter: &dyn TokenMeter,
    limits: &ToolResultLimits,
    failed_tool_calls: bool,
) -> Option<String> {
    if budget_tokens == 0 {
        return None;
    }
    let mut kept = Vec::new();
    let mut results = HashMap::new();
    let mut used_tokens = 0_u64;
    let mut used_bytes = 0_usize;
    for seq in seqs.iter().rev() {
        let Some(mut message) = session
            .event_at(*seq)
            .and_then(|event| session.derive_event_message(&event))
        else {
            continue;
        };
        if message.role == "tool" {
            if let Some(id) = call_id(&message) {
                let failed = message.extra.get("isError").and_then(Value::as_bool) == Some(true);
                let text = cut_middle(&content_text(&message.content), limits);
                results.insert(id, ToolRecord { failed, text });
            }
            continue;
        }
        let entries = message_entries(&message, limits, &results, failed_tool_calls);
        // A provider may issue the same call id again in another step.
        if message.role == "assistant" {
            results.clear();
        }
        if entries.is_empty() {
            continue;
        }
        let recorded = entries.join("\n");
        used_bytes = used_bytes.saturating_add(recorded.len() + 2);
        if used_bytes > QUOTE_MAX_BYTES {
            break;
        }
        message.content = vec![ContentBlock::text(recorded.clone())];
        used_tokens = used_tokens.saturating_add(meter.estimate_message(&message));
        if used_tokens > budget_tokens {
            break;
        }
        kept.push(recorded);
    }
    kept.reverse();
    (!kept.is_empty()).then(|| kept.join("\n\n"))
}

/// The call a tool result answers.
fn call_id(message: &Message) -> Option<String> {
    message
        .extra
        .get("toolCallId")
        .or_else(|| {
            message
                .source
                .as_ref()
                .and_then(|source| source.get("callId"))
        })
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Text of one user message or tool result; a picture or file leaves only its name.
fn content_text(content: &[ContentBlock]) -> String {
    let mut parts = Vec::new();
    for block in content {
        match block.kind() {
            "text" => parts.extend(block.text_value().map(str::to_owned)),
            kind @ ("image" | "file") => {
                let name = block
                    .0
                    .get("attachment")
                    .and_then(|attachment| attachment.get("name"));
                parts.push(match name.and_then(Value::as_str) {
                    Some(name) => format!("[{kind}: {name}]"),
                    None => format!("[{kind}]"),
                });
            }
            _ => {}
        }
    }
    parts.join("\n").trim().to_owned()
}

/// `text` with its middle replaced by the number of characters left out.
fn cut_middle(text: &str, limits: &ToolResultLimits) -> String {
    let threshold = usize::try_from(limits.threshold_chars).unwrap_or(usize::MAX);
    if text.len() <= threshold {
        return text.to_owned();
    }
    let count = text.chars().count();
    if count <= threshold {
        return text.to_owned();
    }
    let head = usize::try_from(limits.head_chars).unwrap_or(usize::MAX);
    let tail = usize::try_from(limits.tail_chars).unwrap_or(usize::MAX);
    let head_end = text
        .char_indices()
        .nth(head)
        .map_or(text.len(), |(index, _)| index);
    let tail_start = match tail {
        0 => text.len(),
        tail => text
            .char_indices()
            .rev()
            .nth(tail - 1)
            .map_or(0, |(index, _)| index),
    };
    format!(
        "{}\n[... {} characters omitted ...]\n{}",
        &text[..head_end],
        count.saturating_sub(head.saturating_add(tail)),
        &text[tail_start..]
    )
}

/// The recorded lines of one message; empty when it is not dialogue. An
/// assistant message lists each tool call with its result.
fn message_entries(
    message: &Message,
    limits: &ToolResultLimits,
    results: &HashMap<String, ToolRecord>,
    failed_tool_calls: bool,
) -> Vec<String> {
    let mut entries = Vec::new();
    match message.role.as_str() {
        "user" => {
            let kind = message
                .source
                .as_ref()
                .and_then(|source| source.get("kind"))
                .and_then(Value::as_str);
            if kind.is_some_and(|kind| DIALOGUE_SOURCE_KINDS.contains(&kind)) {
                let text = content_text(&message.content);
                if !text.is_empty() {
                    entries.push(format!("[User] {text}"));
                }
            }
        }
        "assistant" => {
            let text = message
                .content
                .iter()
                .filter(|block| block.is_text())
                .filter_map(ContentBlock::text_value)
                .collect::<Vec<_>>()
                .join("\n");
            if !text.trim().is_empty() {
                entries.push(format!("[Assistant] {}", text.trim()));
            }
            for block in message
                .content
                .iter()
                .filter(|block| block.kind() == "tool-call")
            {
                let field = |name: &str| block.0.get(name).and_then(Value::as_str).unwrap_or("");
                let result = results.get(field("id"));
                let failed = result.is_some_and(|result| result.failed);
                if failed && !failed_tool_calls {
                    continue;
                }
                entries.push(format!(
                    "[Tool call] {}({})",
                    field("name"),
                    cut_middle(field("arguments"), limits)
                ));
                if let Some(result) = result {
                    let label = if failed {
                        "[Tool error]"
                    } else {
                        "[Tool result]"
                    };
                    entries.push(format!("{label} {}", result.text).trim_end().to_owned());
                }
            }
        }
        _ => {}
    }
    entries
}
