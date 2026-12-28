//! Output cap of one request inside its model's context window.
//!
//! Port of `packages/llm/llm/src/output-cap.ts`. The input is an estimate, so
//! part of the room it leaves stays unused: a quarter of the room, at most
//! 32,768 tokens. The prices equal those of `dsh-llm-token-meter`, which
//! depends on this crate.

use serde::Serialize;

use crate::units::u085b::types::{ContentBlock, GenerateOptions};

/// Largest part of the room held back for estimate error.
const MARGIN_TOKENS: f64 = 32_768.0;
/// The margin is one part in this many of the room, up to [`MARGIN_TOKENS`].
const MARGIN_ROOM_SHARE: f64 = 4.0;
/// Smallest output cap a request is lowered to.
const MIN_REQUEST_TOKENS: f64 = 1_024.0;
const CHARS_PER_TOKEN: usize = 4;
const BLOCK_OVERHEAD: usize = 4;
const ROLE_OVERHEAD: usize = 4;

/// JavaScript's `.length`.
fn js_len(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.encode_utf16().count() }
}

fn text_tokens(text: &str) -> usize {
    js_len(text).div_ceil(CHARS_PER_TOKEN)
}

fn json(value: &(impl Serialize + ?Sized)) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn block_tokens(block: &ContentBlock) -> usize {
    BLOCK_OVERHEAD
        + match block {
            ContentBlock::Text { text, .. } | ContentBlock::Reasoning { text, .. } => text_tokens(text),
            ContentBlock::ToolCall { name, arguments, .. } => text_tokens(name) + text_tokens(arguments),
            ContentBlock::Image { attachment, extra, .. } => text_tokens(&json(&ContentBlock::Image {
                attachment: attachment.clone(),
                offloaded: None,
                extra: extra.clone(),
            })),
            block => text_tokens(&json(block)),
        }
}

/// A system message is sent as plain text with blank lines between its blocks.
fn system_tokens(content: &[ContentBlock]) -> usize {
    let mut characters = 0;
    for block in content {
        let length = match block {
            ContentBlock::Text { text, .. } => js_len(text.trim()),
            block => js_len(&json(block)),
        };
        if length == 0 {
            continue;
        }
        if characters > 0 {
            characters += 2;
        }
        characters += length;
    }
    if characters == 0 { 0 } else { characters.div_ceil(CHARS_PER_TOKEN) + ROLE_OVERHEAD }
}

/// Estimated input tokens of a request: its system prompt, messages and tool schemas.
pub fn estimate_request_input_tokens(options: &GenerateOptions) -> usize {
    let system = match options.system.as_deref() {
        Some(system) if !system.is_empty() => text_tokens(system) + ROLE_OVERHEAD,
        _ => 0,
    };
    let messages: usize = options
        .messages
        .iter()
        .map(|message| match message.role() {
            "system" => system_tokens(message.content()),
            _ => message.content().iter().map(block_tokens).sum::<usize>() + ROLE_OVERHEAD,
        })
        .sum();
    let tools = match options.tools.as_deref() {
        Some(tools) if !tools.is_empty() => text_tokens(&json(tools)) + BLOCK_OVERHEAD,
        _ => 0,
    };
    system + messages + tools
}

/// The configured cap, or the room minus its margin when that is smaller. It
/// never falls below 1,024 tokens unless the configured cap is lower.
pub fn fitted_request_cap(max_tokens: f64, context_window: f64, input_tokens: f64) -> f64 {
    let room = context_window - input_tokens;
    let fitted = (room - MARGIN_TOKENS.min(room / MARGIN_ROOM_SHARE)).floor();
    fitted.min(max_tokens).max(MIN_REQUEST_TOKENS.min(max_tokens))
}

/// The cap to send for `options`; unchanged without a cap or a known window.
pub fn fit_output_cap(options: &GenerateOptions, context_window: Option<f64>) -> Option<f64> {
    let (Some(configured), Some(window)) = (options.max_tokens, context_window) else {
        return options.max_tokens;
    };
    Some(fitted_request_cap(configured, window, estimate_request_input_tokens(options) as f64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn request(messages: Value) -> GenerateOptions {
        serde_json::from_value(json!({ "provider": "p", "model": "m", "messages": messages })).unwrap()
    }

    #[test]
    fn a_cap_is_lowered_to_the_room_less_its_margin() {
        for (max, window, input, cap) in [
            (256_000.0, 1_000_000.0, 600_000.0, 256_000.0),
            (256_000.0, 1_000_000.0, 800_000.0, 167_232.0),
            (64_000.0, 100_000.0, 80_000.0, 15_000.0),
            (64_000.0, 100_000.0, 105_000.0, 1_024.0),
            (512.0, 100_000.0, 99_900.0, 512.0),
        ] {
            assert_eq!(fitted_request_cap(max, window, input), cap, "{max} of {window} after {input}");
        }
    }

    #[test]
    fn a_request_without_a_cap_or_a_known_window_stays_as_it_is() {
        let mut options = request(json!([{ "role": "user", "content": [{ "type": "text", "text": "hello" }] }]));
        assert_eq!(fit_output_cap(&options, Some(10_000.0)), None);
        options.max_tokens = Some(4_000.0);
        assert_eq!(fit_output_cap(&options, None), Some(4_000.0));
    }

    #[test]
    fn the_estimate_prices_every_part_of_a_request() {
        let reference = json!({ "attachmentId": format!("sha256:{}", "a".repeat(64)), "mediaType": "image/png", "bytes": 1, "width": 1, "height": 1 });
        let image = json!({ "type": "image", "attachment": reference });
        let mut marked = image.clone();
        marked["offloaded"] = json!(true);
        let removal = json!({ "type": "tool-removal", "toolName": "read" });
        let length = |value: &Value| value.to_string().len().div_ceil(4);
        for (messages, tokens) in [
            (json!([{ "role": "system", "content": [
                { "type": "text", "text": " abcd " }, { "type": "text", "text": " " }, { "type": "text", "text": "efgh" }
            ], "id": "s", "source": { "kind": "system-prompt" } }]), 3 + 4),
            (json!([{ "role": "system", "content": [], "id": "s", "source": { "kind": "system-prompt" } }]), 0),
            (json!([{ "role": "user", "content": [{ "type": "text", "text": "é😀" }] }]), 1 + 4 + 4),
            (json!([{ "role": "user", "content": [marked] }]), length(&image) + 4 + 4),
            (json!([{ "role": "user", "content": [removal] }]), length(&removal) + 4 + 4),
        ] {
            assert_eq!(estimate_request_input_tokens(&request(messages.clone())), tokens, "{messages}");
        }
        let mut options = request(json!([]));
        options.system = Some("outer".into());
        options.tools = Some(serde_json::from_value(json!([{ "name": "t", "description": "d", "parameters": {} }])).unwrap());
        let tools = serde_json::to_string(&options.tools).unwrap().len().div_ceil(4) + 4;
        assert_eq!(estimate_request_input_tokens(&options), 2 + 4 + tools);
    }
}
