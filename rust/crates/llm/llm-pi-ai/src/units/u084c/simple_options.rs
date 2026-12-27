//! Port of pi-ai `api/simple-options.js` request-cap defaulting and
//! `utils/estimate.js` context estimation used by `streamSimple`.

use serde_json::{Map, Value};

use super::pi::{PiAssistantContent, PiContext, PiMessage};
use crate::units::u084a::catalog::supported_thinking_levels;
use crate::units::u084a::model::{PiAiModel, THINKING_LEVELS};

const CHARS_PER_TOKEN: f64 = 3.5;
const ESTIMATED_IMAGE_CHARS: usize = 4800;
const CONTEXT_SAFETY_TOKENS: f64 = 4096.0;
const MIN_MAX_TOKENS: f64 = 1.0;

/// The output cap `streamSimple` sends: the request's cap, else the model's
/// output capability, clamped to the context window left after the estimated
/// prompt and a safety margin.
///
/// @param model - the resolved catalog model.
/// @param context - the converted pi-ai request context.
/// @param requested - the request's explicit cap, if any.
/// @returns the cap, or `None` when neither the request nor the model names one.
pub fn resolve_max_tokens(model: &PiAiModel, context: &PiContext, requested: Option<f64>) -> Option<f64> {
    let max_tokens = requested.or(model.max_tokens)?;
    let context_window = model.context_window.unwrap_or(0.0);
    if context_window <= 0.0 {
        return Some(max_tokens.max(MIN_MAX_TOKENS));
    }
    let available = context_window - estimate_context_tokens(&context.messages) as f64 - CONTEXT_SAFETY_TOKENS;
    Some(max_tokens.min(available.max(MIN_MAX_TOKENS)))
}

/// The original's `clampMaxTokensToContext`: `max_tokens` fitted into what the
/// window leaves, with room for an input that is counted higher than estimated.
///
/// @param messages - the whole transcript, its prompt and tools included.
pub fn clamp_max_tokens_to_context(model: &PiAiModel, messages: &[PiMessage], max_tokens: f64) -> f64 {
    const CONTEXT_SAFETY_RATIO: f64 = 0.15;
    const MIN_OUTPUT_WITH_RATIO_MARGIN: f64 = 32768.0;
    let window = model.context_window.unwrap_or(0.0);
    if window <= 0.0 {
        return max_tokens.max(MIN_MAX_TOKENS);
    }
    let input = estimate_context_tokens(messages) as f64;
    let margin = CONTEXT_SAFETY_TOKENS.max((input * CONTEXT_SAFETY_RATIO).ceil());
    let mut room = window - input - margin;
    if room < MIN_OUTPUT_WITH_RATIO_MARGIN {
        room = MIN_OUTPUT_WITH_RATIO_MARGIN.min(window - input - CONTEXT_SAFETY_TOKENS);
    }
    max_tokens.min(room.max(MIN_MAX_TOKENS))
}

/// Tokens always left for the answer when a thinking budget shares the response ceiling.
pub const MIN_ANSWER_TOKENS: f64 = 1024.0;

/// pi-ai `DEFAULT_THINKING_BUDGETS`.
const DEFAULT_THINKING_BUDGETS: [(&str, f64); 4] = [
    ("minimal", 1024.0),
    ("low", 2048.0),
    ("medium", 8192.0),
    ("high", 16384.0),
];

/// pi-ai `thinkingBudgetForLevel`: the level's budget from the defaults merged
/// with the profile's `thinkingBudgets`, reading `xhigh` and `max` as `high`.
///
/// @param level - requested thinking level.
/// @param custom - the profile's `thinkingBudgets` object, if any.
/// @returns the budget, or `None` when neither table names the level.
pub fn thinking_budget_for_level(level: &str, custom: Option<&Value>) -> Option<f64> {
    let level = if level == "xhigh" || level == "max" { "high" } else { level };
    if let Some(value) = custom.and_then(|custom| custom.get(level)) {
        return value.as_f64();
    }
    DEFAULT_THINKING_BUDGETS
        .iter()
        .find(|(name, _)| *name == level)
        .map(|(_, budget)| *budget)
}

/// pi-ai `clampThinkingBudgetToAnswerRoom`: cap a thinking budget so at least
/// [`MIN_ANSWER_TOKENS`] remain under a shared response ceiling.
pub fn clamp_thinking_budget_to_answer_room(budget: f64, ceiling: f64) -> f64 {
    budget.min((ceiling - MIN_ANSWER_TOKENS).max(0.0))
}

/// pi-ai `clampThinkingLevel`: the requested level when the model supports
/// it, else the nearest supported level above it, else the nearest below.
pub fn clamp_thinking_level(model: &PiAiModel, level: &str) -> String {
    let available = supported_thinking_levels(model);
    if available.iter().any(|candidate| candidate == level) {
        return level.to_owned();
    }
    let first = || available.first().cloned().unwrap_or_else(|| "off".into());
    let Some(requested) = THINKING_LEVELS.iter().position(|candidate| *candidate == level) else {
        return first();
    };
    THINKING_LEVELS[requested..]
        .iter()
        .chain(THINKING_LEVELS[..requested].iter().rev())
        .find(|candidate| available.iter().any(|level| level == **candidate))
        .map_or_else(first, |level| (*level).to_owned())
}

/// pi-ai `resolveSamplingParams` without request-level parameters, which the
/// DSH adapter never passes: the model's `samplingParams` overlaid with its
/// `samplingParamsByThinkingLevel` entry for the clamped level.
pub fn resolve_sampling_params(model: &PiAiModel, level: &str) -> Option<Map<String, Value>> {
    let effective = clamp_thinking_level(model, level);
    let base = model.extra.get("samplingParams").and_then(Value::as_object);
    let by_level = model
        .extra
        .get("samplingParamsByThinkingLevel")
        .and_then(Value::as_object)
        .and_then(|levels| levels.get(&effective))
        .and_then(Value::as_object);
    if base.is_none() && by_level.is_none() {
        return None;
    }
    let mut merged = base.cloned().unwrap_or_default();
    for (key, value) in by_level.into_iter().flatten() {
        merged.insert(key.clone(), value.clone());
    }
    Some(merged)
}

/// JavaScript `String.length`: UTF-16 code units.
fn js_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn tokens_for_chars(chars: usize) -> u64 {
    (chars as f64 / CHARS_PER_TOKEN).ceil() as u64
}

fn content_chars(content: &Value) -> usize {
    match content {
        Value::String(text) => js_len(text),
        Value::Array(blocks) => blocks.iter().map(block_chars).sum(),
        _ => 0,
    }
}

fn block_chars(block: &Value) -> usize {
    if block.get("type").and_then(Value::as_str) == Some("text") {
        js_len(block.get("text").and_then(Value::as_str).unwrap_or_default())
    } else {
        ESTIMATED_IMAGE_CHARS
    }
}

fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn tools_tokens(tools: Option<&Vec<Value>>) -> u64 {
    match tools {
        Some(tools) if !tools.is_empty() => {
            tokens_for_chars(js_len(&serde_json::to_string(tools).unwrap_or_default()))
        }
        _ => 0,
    }
}

fn message_tokens(message: &PiMessage) -> u64 {
    match message {
        PiMessage::System { content, tools_added, tools_removed, .. } => {
            tokens_for_chars(js_len(&content_text(content)))
                + tools_tokens(tools_added.as_ref())
                + tools_tokens(tools_removed.as_ref())
        }
        PiMessage::User { content, .. } => tokens_for_chars(content_chars(content)),
        PiMessage::ToolResult { content, .. } => {
            tokens_for_chars(content.iter().map(block_chars).sum())
        }
        PiMessage::Assistant(assistant) => {
            let chars = assistant
                .content
                .iter()
                .map(|block| match block {
                    PiAssistantContent::Text { text, .. } => js_len(text),
                    PiAssistantContent::Thinking { thinking, .. } => js_len(thinking),
                    PiAssistantContent::ToolCall { name, arguments, .. } => {
                        js_len(name) + js_len(&serde_json::to_string(arguments).unwrap_or_default())
                    }
                })
                .sum();
            tokens_for_chars(chars)
        }
    }
}

fn timestamp(message: &PiMessage) -> f64 {
    match message {
        PiMessage::System { timestamp, .. }
        | PiMessage::User { timestamp, .. }
        | PiMessage::ToolResult { timestamp, .. } => *timestamp,
        PiMessage::Assistant(assistant) => assistant.timestamp,
    }
}

/// Estimated prompt tokens: the latest usable assistant usage plus estimates
/// for the messages after it, else estimates for every message.
fn estimate_context_tokens(messages: &[PiMessage]) -> u64 {
    let mut latest_prefix_timestamp = f64::NEG_INFINITY;
    let mut usage_info = None;
    for (index, message) in messages.iter().enumerate() {
        if let PiMessage::Assistant(assistant) = message {
            let usage = &assistant.usage;
            let usage_tokens = if usage.total_tokens > 0 {
                usage.total_tokens
            } else {
                usage.input + usage.output + usage.cache_read + usage.cache_write
            };
            if assistant.timestamp >= latest_prefix_timestamp
                && assistant.stop_reason != "aborted"
                && assistant.stop_reason != "error"
                && usage_tokens > 0
            {
                usage_info = Some((usage_tokens, index));
            }
        }
        latest_prefix_timestamp = latest_prefix_timestamp.max(timestamp(message));
    }
    match usage_info {
        Some((usage_tokens, index)) => {
            usage_tokens + messages[index + 1..].iter().map(message_tokens).sum::<u64>()
        }
        None => messages.iter().map(message_tokens).sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(context_window: f64, max_tokens: f64) -> PiAiModel {
        serde_json::from_value(serde_json::json!({
            "id": "m", "name": "m", "api": "openai-completions", "provider": "p",
            "contextWindow": context_window, "maxTokens": max_tokens,
        }))
        .expect("model")
    }

    fn context(text: &str) -> PiContext {
        PiContext {
            system_prompt: None,
            messages: vec![PiMessage::User { content: Value::String(text.into()), timestamp: 0.0 }],
            tools: None,
        }
    }

    #[test]
    fn thinking_budgets_match_pi_ai_defaults_and_overrides() {
        assert_eq!(thinking_budget_for_level("low", None), Some(2048.0));
        assert_eq!(thinking_budget_for_level("max", None), Some(16384.0));
        assert_eq!(thinking_budget_for_level("xhigh", Some(&serde_json::json!({"high":20000}))), Some(20000.0));
        assert_eq!(thinking_budget_for_level("low", Some(&serde_json::json!({"high":20000}))), Some(2048.0));
        assert_eq!(thinking_budget_for_level("off", None), None);
        assert_eq!(clamp_thinking_budget_to_answer_room(16384.0, 3000.0), 1976.0);
        assert_eq!(clamp_thinking_budget_to_answer_room(2048.0, 1000.0), 0.0);
    }

    #[test]
    fn thinking_level_clamps_up_then_down() {
        let mut m = model(8192.0, 1024.0);
        m.reasoning = true;
        m.extra.insert("thinkingLevelMap".into(), serde_json::json!({"off":null,"minimal":null,"max":"max"}));
        assert_eq!(clamp_thinking_level(&m, "off"), "low");
        assert_eq!(clamp_thinking_level(&m, "xhigh"), "max");
        assert_eq!(clamp_thinking_level(&m, "high"), "high");
        m.extra.insert("thinkingLevelMap".into(), serde_json::json!({"high":null}));
        assert_eq!(clamp_thinking_level(&m, "max"), "medium");
        m.reasoning = false;
        assert_eq!(clamp_thinking_level(&m, "high"), "off");
    }

    #[test]
    fn defaults_to_model_capability() {
        assert_eq!(resolve_max_tokens(&model(1_000_000.0, 65536.0), &context("hi"), None), Some(65536.0));
    }

    #[test]
    fn request_cap_wins() {
        assert_eq!(resolve_max_tokens(&model(1_000_000.0, 65536.0), &context("hi"), Some(10.0)), Some(10.0));
    }

    #[test]
    fn clamps_to_remaining_context() {
        // 7 chars -> 2 tokens; 8192 - 2 - 4096 = 4094.
        assert_eq!(resolve_max_tokens(&model(8192.0, 65536.0), &context("abcdefg"), None), Some(4094.0));
    }
}
