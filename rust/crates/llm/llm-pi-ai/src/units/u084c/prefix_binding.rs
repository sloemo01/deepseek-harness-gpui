//! Request-prefix binding for replayed Anthropic thinking.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::pi::{PiAssistantContent, PiAssistantMessage, PiContext, PiMessage};

pub const PREFIX_BOUND_API: &str = "anthropic-messages";
pub const DIGEST_SEED: &str = "dsh-llm-pi-ai/prefix-binding/v2";

/// Recorded request-prefix digests of reconstructed assistant messages.
///
/// TypeScript keys this map by object identity. Rust values are structural;
/// the serialized assistant value is the only stable same-process identity
/// available after reconstruction. Conversion and binding in this crate use
/// one consistent key function, so duplicate structurally equal messages share
/// their replay digest exactly as equivalent durable replay state does.
#[derive(Clone, Debug, Default)]
pub struct PrefixDigests {
    by_message: HashMap<String, String>,
}

fn assistant_key(message: &PiAssistantMessage) -> String {
    serde_json::to_string(message).unwrap_or_else(|_| "null".into())
}

impl PrefixDigests {
    pub fn set(&mut self, message: &PiAssistantMessage, digest: impl Into<String>) {
        self.by_message
            .insert(assistant_key(message), digest.into());
    }

    pub fn get(&self, message: &PiAssistantMessage) -> Option<&str> {
        self.by_message
            .get(&assistant_key(message))
            .map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.by_message.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_message.is_empty()
    }
}

/// JavaScript writes a whole number without a fraction.
fn as_javascript_writes(value: &mut Value) {
    match value {
        Value::Number(number) => {
            let whole = number.as_f64().filter(|n| number.is_f64() && n.fract() == 0.0 && n.abs() < 9e15);
            if let Some(whole) = whole {
                *value = json!(whole as i64);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(as_javascript_writes),
        Value::Object(fields) => fields.values_mut().for_each(as_javascript_writes),
        _ => {}
    }
}

/// Hash one JSON value into the digest chain using the exact input bytes of
/// JavaScript's UTF-8 JSON serialization.
pub fn chain(previous: &str, value: &Value) -> String {
    let mut value = value.clone();
    as_javascript_writes(&mut value);
    let mut hasher = Sha256::new();
    hasher.update(previous.as_bytes());
    hasher.update([0]);
    hasher.update(
        serde_json::to_string(&value)
            .unwrap_or_else(|_| "null".into())
            .as_bytes(),
    );
    format!("{:x}", hasher.finalize())
}

/// Index of the assistant message whose tool round the request continues with
/// tool results, or `-1` when the suffix is not an open tool round.
pub fn open_tool_round_assistant(messages: &[PiMessage]) -> isize {
    let mut results = 0usize;
    for index in (0..messages.len()).rev() {
        match &messages[index] {
            PiMessage::Assistant(_) => return if results > 0 { index as isize } else { -1 },
            PiMessage::ToolResult { .. } => results += 1,
            _ => return -1,
        }
    }
    -1
}

/// Whether a thinking block carries signature/redacted payload bound to its prefix.
pub fn signed(block: &PiAssistantContent) -> bool {
    block.signed()
}

/// Copy of an assistant message without signed thinking blocks.
pub fn without_signed_thinking(message: &PiAssistantMessage) -> PiAssistantMessage {
    let mut copy = message.clone();
    copy.content.retain(|block| !signed(block));
    copy
}

/// Context whose stale thinking is removed, with the digest of the complete request.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrefixBoundContext {
    pub context: PiContext,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

/// Remove signed thinking from replayed Anthropic Messages assistant messages
/// whose request prefix changed since generation. With manual thinking, the
/// final assistant turn of the currently open tool round is exempt because
/// Anthropic requires that turn to start with thinking.
pub fn bind_thinking_to_prefix(
    context: &PiContext,
    api: &str,
    prefix_digests: &PrefixDigests,
    manual_thinking: bool,
    mut on_omitted: impl FnMut(usize),
) -> PrefixBoundContext {
    if api != PREFIX_BOUND_API {
        return PrefixBoundContext {
            context: context.clone(),
            digest: None,
        };
    }
    let kept = if manual_thinking {
        open_tool_round_assistant(&context.messages)
    } else {
        -1
    };
    let mut digest = chain(
        DIGEST_SEED,
        &json!({
            "systemPrompt": context.system_prompt.as_deref(),
            "tools": context.tools.as_ref(),
        }),
    );
    let mut messages: Option<Vec<PiMessage>> = None;
    let mut omitted = 0usize;
    for (index, original) in context.messages.iter().enumerate() {
        let mut message = original.clone();
        if let PiMessage::Assistant(assistant) = &message {
            if assistant.api == PREFIX_BOUND_API
                && index as isize != kept
                && prefix_digests.get(assistant) != Some(digest.as_str())
                && assistant.content.iter().any(signed)
            {
                let stripped = without_signed_thinking(assistant);
                message = PiMessage::Assistant(stripped);
                let target = messages.get_or_insert_with(|| context.messages.clone());
                target[index] = message.clone();
                omitted += 1;
            }
        }
        digest = chain(
            &digest,
            &serde_json::to_value(&message).unwrap_or(Value::Null),
        );
    }
    match messages {
        None => PrefixBoundContext {
            context: context.clone(),
            digest: Some(digest),
        },
        Some(messages) => {
            on_omitted(omitted);
            PrefixBoundContext {
                context: PiContext {
                    system_prompt: context.system_prompt.clone(),
                    messages,
                    tools: context.tools.clone(),
                },
                digest: Some(digest),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u084c::pi::{PiAssistantContent, PiAssistantMessage, PiUsage};

    fn signed_assistant() -> PiAssistantMessage {
        PiAssistantMessage {
            role: "assistant".into(),
            content: vec![PiAssistantContent::Thinking {
                thinking: "think".into(),
                thinking_signature: Some("sig".into()),
                redacted: None,
            }],
            api: PREFIX_BOUND_API.into(),
            provider: "anthropic".into(),
            model: "claude".into(),
            response_model: None,
            response_id: None,
            provider_thinking_level: None,
            thinking_level: None,
            usage: PiUsage::zero(),
            stop_reason: "stop".into(),
            error_message: None,
            raw_stop_reason: None,
            end_turn: None,
            timestamp: 0.0,
            duration_ms: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn open_tool_round_counts_only_tool_result_suffix() {
        let assistant = PiMessage::Assistant(signed_assistant());
        let result = PiMessage::ToolResult {
            tool_call_id: "1".into(),
            tool_name: "tool".into(),
            content: vec![],
            is_error: false,
            timestamp: 0.0,
        };
        assert_eq!(open_tool_round_assistant(&[assistant.clone(), result]), 0);
        assert_eq!(open_tool_round_assistant(&[assistant]), -1);
    }

    #[test]
    fn non_anthropic_context_is_unchanged_and_undigested() {
        let context = PiContext {
            system_prompt: None,
            messages: vec![],
            tools: None,
        };
        let bound = bind_thinking_to_prefix(
            &context,
            "openai-completions",
            &PrefixDigests::default(),
            false,
            |_| {},
        );
        assert_eq!(bound.context, context);
        assert!(bound.digest.is_none());
    }

    #[test]
    fn stale_signed_thinking_is_removed_and_reported() {
        let context = PiContext {
            system_prompt: Some("system".into()),
            messages: vec![PiMessage::Assistant(signed_assistant())],
            tools: None,
        };
        let mut omitted = 0;
        let bound = bind_thinking_to_prefix(
            &context,
            PREFIX_BOUND_API,
            &PrefixDigests::default(),
            false,
            |count| omitted = count,
        );
        assert_eq!(omitted, 1);
        let PiMessage::Assistant(assistant) = &bound.context.messages[0] else {
            panic!("assistant remains");
        };
        assert!(assistant.content.is_empty());
        assert!(bound.digest.is_some());
    }

    /// Recorded from rc.4's own `prefix-binding.ts`.
    #[test]
    fn digests_are_the_original_ones() {
        let context: PiContext = serde_json::from_value(json!({
            "systemPrompt": "Be brief \u{2013} \u{e9}.",
            "tools": [{ "name": "look", "description": "Looks", "parameters": {
                "type": "object", "properties": { "depth": { "type": "number", "maximum": 1.5 } } } }],
            "messages": [
                { "role": "user", "content": [{ "type": "text", "text": "hi" }], "timestamp": 0 },
                { "role": "assistant", "content": [
                    { "type": "thinking", "thinking": "hm", "thinkingSignature": "sig" },
                    { "type": "toolCall", "id": "t1", "name": "look", "arguments": { "depth": 1 } },
                ], "api": "anthropic-messages", "provider": "p", "model": "m", "usage": PiUsage::zero(),
                    "stopReason": "toolUse", "timestamp": 0 },
                { "role": "toolResult", "toolCallId": "t1", "toolName": "look",
                    "content": [{ "type": "text", "text": "seen" }], "isError": false, "timestamp": 0 },
            ],
        }))
        .unwrap();
        let digest = |context: &PiContext, known: &PrefixDigests| {
            bind_thinking_to_prefix(context, PREFIX_BOUND_API, known, false, |_| {}).digest.unwrap()
        };
        let mut known = PrefixDigests::default();
        let first = digest(&PiContext { messages: context.messages[..1].to_vec(), ..context.clone() }, &known);
        assert_eq!(first, "8f9f41664169b41c2988f63cc4b3a0922d00091f1c3c0bd79ad26bdc37662dec");
        assert_eq!(digest(&context, &known), "073736572b65d265ee53fcda8d34e38e10f7ac3106575f1db71278f62c4e8148");
        let PiMessage::Assistant(assistant) = &context.messages[1] else { panic!() };
        known.set(assistant, first);
        assert_eq!(digest(&context, &known), "32a911a114aa71a2951b44d93dd3d4502a0fc7a1a2362da723295d05ae220cce");
    }
}
