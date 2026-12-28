//! pi-ai's `api/anthropic-messages`: Anthropic Messages streaming for routes
//! that name this protocol.
//!
//! Left out: Claude sign-in tokens, GitHub Copilot and identity federation
//! (refused by the runtime), strict tools (no tool here asks for them) and
//! message threads, which only save upload to Anthropic's own endpoint.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_stream::stream;
use futures::{StreamExt, stream::BoxStream};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::{LlmError, ModelModality, StreamChunk};
use dsh_llm_llm::units::u085c::model_fetch::{ModelSendError, send_model_request};

use super::openai_completions::{
    OpenAiSseDecoder, bounded_error_body, current_tools, finish_error_chunk, initial_output, initial_tools, now_ms,
    parse_json_with_repair, parse_tool_arguments, resolve_transcript_messages, text_of_content, tool_name,
    transport_message,
};
use super::pi::{PiAssistantContent, PiAssistantMessage, PiMessage};
use super::prefix_binding::PrefixBoundContext;
use super::simple_options::{
    MIN_ANSWER_TOKENS, clamp_max_tokens_to_context, clamp_thinking_budget_to_answer_room, thinking_budget_for_level,
};
use super::stream::PiStreamTranslator;
use crate::units::u084a::adapter::PiAiStreamOptions;
use crate::units::u084a::model::PiAiModel;

pub const API: &str = "anthropic-messages";
/// The SDK's own limit for the answer's first bytes.
const DEFAULT_TIMEOUT_MS: f64 = 600_000.0;

fn flag(model: &PiAiModel, key: &str, default: bool) -> bool {
    model.compat().and_then(|compat| compat.get(key)).and_then(Value::as_bool).unwrap_or(default)
}

fn is_openrouter(model: &PiAiModel) -> bool {
    model.provider == "openrouter" || model.base_url.as_deref().is_some_and(|url| url.contains("openrouter.ai"))
}

fn fallback_models(model: &PiAiModel) -> &[Value] {
    model
        .compat()
        .and_then(|compat| compat.get("allowedFallbackModels"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// `None` when the profile turned caching off.
fn cache_control(model: &PiAiModel, retention: Option<&str>) -> Option<Value> {
    match retention.unwrap_or("short") {
        "none" => None,
        "long" if flag(model, "supportsLongCacheRetention", true) => Some(json!({"type":"ephemeral","ttl":"1h"})),
        _ => Some(json!({"type":"ephemeral"})),
    }
}

// --- the request -----------------------------------------------------------

/// What `streamSimple` adds to the base options for a thinking level.
struct Thinking {
    enabled: bool,
    effort: Option<String>,
    budget: f64,
    max_tokens: Option<f64>,
}

/// `messages` is the whole transcript, prompt and tools included.
fn thinking_options(model: &PiAiModel, messages: &[PiMessage], options: &PiAiStreamOptions) -> Thinking {
    let clamp = |tokens: Option<f64>| tokens.map(|tokens| clamp_max_tokens_to_context(model, messages, tokens));
    let max_tokens = clamp(options.max_tokens.or(model.max_tokens));
    let Some(level) = options.reasoning.as_deref() else {
        return Thinking { enabled: false, effort: None, budget: 0.0, max_tokens };
    };
    if flag(model, "forceAdaptiveThinking", false) {
        let mapped = model.thinking_level_map().and_then(|map| map.get(level)).and_then(Value::as_str);
        let effort = mapped.unwrap_or(match level {
            "minimal" | "low" => "low",
            "medium" => "medium",
            _ => "high",
        });
        return Thinking { enabled: true, effort: Some(effort.to_owned()), budget: 0.0, max_tokens };
    }
    let mut budget = thinking_budget_for_level(level, options.thinking_budgets.as_ref()).unwrap_or(0.0);
    let ceiling = match (max_tokens, model.max_tokens) {
        (Some(base), Some(most)) => Some((base + budget).min(most)),
        (Some(base), None) => Some(base + budget),
        (None, most) => most,
    };
    if let Some(ceiling) = ceiling.filter(|ceiling| *ceiling <= budget) {
        budget = clamp_thinking_budget_to_answer_room(budget, ceiling);
    }
    let max_tokens = clamp(ceiling);
    if let Some(most) = max_tokens {
        budget = budget.min((most - MIN_ANSWER_TOKENS).max(0.0));
    }
    Thinking { enabled: true, effort: None, budget, max_tokens }
}

fn normalize_tool_call_id(id: &str) -> String {
    id.encode_utf16()
        .take(64)
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' => byte as char,
            _ => '_',
        })
        .collect()
}

fn is_image(block: &Value) -> bool {
    block["type"] == "image"
}

fn text_block(text: &str) -> Value {
    json!({"type":"text","text":text})
}

fn image_block(image: &Value) -> Value {
    json!({"type":"image","source":{"type":"base64","media_type":image["mimeType"],"data":image["data"]}})
}

/// Each run of images becomes one line of text.
fn without_images(content: &[Value], placeholder: &str) -> Vec<Value> {
    let mut out = Vec::with_capacity(content.len());
    let mut after_placeholder = false;
    for block in content {
        if is_image(block) {
            if !after_placeholder {
                out.push(text_block(placeholder));
            }
            after_placeholder = true;
        } else {
            after_placeholder = block["text"] == placeholder;
            out.push(block.clone());
        }
    }
    out
}

/// pi-ai `transformMessages`: only what this model may see again, and a result
/// for every tool call.
fn transform_messages(messages: Vec<PiMessage>, model: &PiAiModel) -> Vec<PiMessage> {
    let sees_images = model.input.contains(&ModelModality::Image);
    let mut ids = HashMap::<String, String>::new();
    let mut out = Vec::with_capacity(messages.len());
    let mut pending = Vec::<(String, String)>::new();
    let mut answered = HashSet::<String>::new();
    let mut held = Vec::new();
    let close = |out: &mut Vec<PiMessage>, pending: &mut Vec<(String, String)>, answered: &mut HashSet<String>, held: &mut Vec<PiMessage>| {
        for (tool_call_id, tool_name) in pending.drain(..) {
            if !answered.contains(&tool_call_id) {
                out.push(PiMessage::ToolResult {
                    tool_call_id,
                    tool_name,
                    content: vec![text_block("No result provided")],
                    is_error: true,
                    timestamp: now_ms(),
                });
            }
        }
        answered.clear();
        out.append(held);
    };
    for message in messages {
        match message {
            PiMessage::System { .. } if !pending.is_empty() => held.push(message),
            PiMessage::System { .. } => out.push(message),
            PiMessage::User { mut content, timestamp } => {
                close(&mut out, &mut pending, &mut answered, &mut held);
                if let (false, Some(parts)) = (sees_images, content.as_array()) {
                    content = without_images(parts, "(image omitted: model does not support images)").into();
                }
                out.push(PiMessage::User { content, timestamp });
            }
            PiMessage::ToolResult { tool_call_id, tool_name, mut content, is_error, timestamp } => {
                let tool_call_id = ids.get(&tool_call_id).cloned().unwrap_or(tool_call_id);
                if !sees_images {
                    content = without_images(&content, "(tool image omitted: model does not support images)");
                }
                answered.insert(tool_call_id.clone());
                out.push(PiMessage::ToolResult { tool_call_id, tool_name, content, is_error, timestamp });
            }
            PiMessage::Assistant(mut assistant) => {
                let same_model =
                    assistant.provider == model.provider && assistant.api == model.api && assistant.model == model.id;
                assistant.content.retain(|block| match block {
                    PiAssistantContent::Thinking { thinking, .. } => {
                        same_model && (block.signed() || !thinking.trim().is_empty())
                    }
                    _ => true,
                });
                if !same_model {
                    for block in &mut assistant.content {
                        if let PiAssistantContent::ToolCall { id, .. } = block {
                            let normalized = normalize_tool_call_id(id);
                            if normalized != *id {
                                ids.insert(std::mem::replace(id, normalized.clone()), normalized);
                            }
                        }
                    }
                }
                close(&mut out, &mut pending, &mut answered, &mut held);
                // An interrupted reply is incomplete and never sent again.
                if matches!(assistant.stop_reason.as_str(), "error" | "aborted") {
                    continue;
                }
                pending = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        PiAssistantContent::ToolCall { id, name, .. } => Some((id.clone(), name.clone())),
                        _ => None,
                    })
                    .collect();
                out.push(PiMessage::Assistant(assistant));
            }
        }
    }
    close(&mut out, &mut pending, &mut answered, &mut held);
    out
}

fn result_content(content: &[Value]) -> Value {
    if !content.iter().any(is_image) {
        let texts: Vec<_> = content.iter().map(|block| block["text"].as_str().unwrap_or_default()).collect();
        return texts.join("\n").into();
    }
    let mut blocks = Vec::with_capacity(content.len() + 1);
    if content.iter().all(is_image) {
        blocks.push(text_block("(see attached image)"));
    }
    blocks.extend(content.iter().map(|block| match is_image(block) {
        true => image_block(block),
        false => text_block(block["text"].as_str().unwrap_or_default()),
    }));
    blocks.into()
}

fn assistant_blocks(assistant: &PiAssistantMessage, allow_empty_signature: bool) -> Vec<Value> {
    let mut blocks = Vec::with_capacity(assistant.content.len());
    for block in &assistant.content {
        match block {
            PiAssistantContent::Text { text, .. } => {
                if !text.trim().is_empty() {
                    blocks.push(text_block(text));
                }
            }
            PiAssistantContent::Thinking { thinking, thinking_signature, redacted } => {
                let signature = thinking_signature.as_deref().unwrap_or_default();
                if *redacted == Some(true) {
                    blocks.push(json!({"type":"redacted_thinking","data":signature}));
                } else if !signature.trim().is_empty() {
                    blocks.push(json!({"type":"thinking","thinking":thinking,"signature":signature}));
                } else if !thinking.trim().is_empty() {
                    blocks.push(match allow_empty_signature {
                        true => json!({"type":"thinking","thinking":thinking,"signature":""}),
                        false => text_block(thinking),
                    });
                }
            }
            PiAssistantContent::ToolCall { id, name, arguments, .. } => {
                let input = if arguments.is_null() { json!({}) } else { arguments.clone() };
                blocks.push(json!({"type":"tool_use","id":id,"name":name,"input":input}));
            }
        }
    }
    blocks
}

fn convert_tools(tools: &[Value], eager: bool, cache_control: Option<&Value>) -> Vec<Value> {
    tools
        .iter()
        .enumerate()
        .map(|(index, tool)| {
            let schema = &tool["parameters"];
            let mut input_schema = json!({"type":"object","properties":{},"required":[]});
            // Anthropic refuses the other root keywords (anyOf, oneOf, allOf).
            for key in ["properties", "required", "additionalProperties", "$schema", "$defs", "definitions"] {
                if let Some(value) = schema.get(key).filter(|value| !value.is_null()) {
                    input_schema[key] = value.clone();
                }
            }
            let mut wire = Map::new();
            wire.insert("name".into(), tool["name"].clone());
            if let Some(description) = tool.get("description") {
                wire.insert("description".into(), description.clone());
            }
            if eager {
                wire.insert("eager_input_streaming".into(), true.into());
            }
            wire.insert("input_schema".into(), input_schema);
            if let Some(control) = cache_control.filter(|_| index + 1 == tools.len()) {
                wire.insert("cache_control".into(), control.clone());
            }
            Value::Object(wire)
        })
        .collect()
}

/// A later system message, where the model takes those in place.
fn system_update(content: &Value, added: &[Value], removed: &[Value], native_tools: bool, eager: bool) -> Option<Value> {
    let mut blocks = Vec::new();
    let text = text_of_content(content);
    if !text.is_empty() {
        blocks.push(text_block(&text));
    }
    if native_tools {
        let redefined: HashSet<_> = added.iter().filter_map(tool_name).collect();
        for name in removed.iter().filter_map(tool_name).filter(|name| !redefined.contains(name)) {
            blocks.push(json!({"type":"tool_removal","tool":{"type":"tool_reference","name":name}}));
        }
        for definition in convert_tools(added, eager, None) {
            blocks.push(json!({"type":"tool_addition","tool":{"type":"tool_definition","definition":definition}}));
        }
    }
    (!blocks.is_empty()).then(|| json!({"role":"system","content":blocks}))
}

fn is_effort(level: &str) -> bool {
    matches!(level, "low" | "medium" | "high" | "xhigh" | "max")
}

fn effort_marker(effort: &str) -> Value {
    json!({"role":"system","content":[],"output_config":{"effort":effort}})
}

struct Conversion<'a> {
    model: &'a PiAiModel,
    cache_control: Option<&'a Value>,
    native_tools: bool,
    eager: bool,
    /// The level of this request, for models that take one per reply.
    effort: Option<&'a str>,
}

fn convert_messages(messages: &[PiMessage], to: &Conversion<'_>) -> Vec<Value> {
    let allow_empty_signature = flag(to.model, "allowEmptySignature", false);
    let mut out = Vec::<Value>::with_capacity(messages.len());
    let mut levels = HashMap::<usize, &str>::new();
    // Held until the next reply: nothing may stand between a call and its result.
    let mut updates = Vec::new();
    let mut messages = messages.iter().peekable();
    while let Some(message) = messages.next() {
        match message {
            PiMessage::System { content, tools_added, tools_removed, .. } => updates.extend(system_update(
                content,
                tools_added.as_deref().unwrap_or_default(),
                tools_removed.as_deref().unwrap_or_default(),
                to.native_tools,
                to.eager,
            )),
            PiMessage::User { content: Value::String(text), .. } => {
                if !text.trim().is_empty() {
                    out.push(json!({"role":"user","content":text}));
                }
            }
            PiMessage::User { content, .. } => {
                let blocks: Vec<_> = content
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|block| match block["type"].as_str() {
                        Some("text") => {
                            let text = block["text"].as_str().unwrap_or_default();
                            (!text.trim().is_empty()).then(|| text_block(text))
                        }
                        _ => Some(image_block(block)),
                    })
                    .collect();
                if !blocks.is_empty() {
                    out.push(json!({"role":"user","content":blocks}));
                }
            }
            PiMessage::Assistant(assistant) => {
                let blocks = assistant_blocks(assistant, allow_empty_signature);
                if blocks.is_empty() {
                    continue;
                }
                out.append(&mut updates);
                if let Some(level) = assistant.provider_thinking_level.as_deref().filter(|level| is_effort(level))
                    && assistant.api == API
                    && assistant.provider == to.model.provider
                {
                    levels.insert(out.len(), level);
                }
                out.push(json!({"role":"assistant","content":blocks}));
            }
            PiMessage::ToolResult { .. } => {
                // All results of a turn go into one message, and the images of
                // failed ones after them: an error result may only hold text.
                let (mut results, mut images) = (Vec::new(), Vec::new());
                let mut next = Some(message);
                while let Some(PiMessage::ToolResult { tool_call_id, tool_name, content, is_error, .. }) = next {
                    let split = *is_error && content.iter().any(is_image);
                    let sent = if split {
                        images.push(text_block(&format!(
                            "Images from the error result of tool call {tool_call_id} ({tool_name}):"
                        )));
                        images.extend(content.iter().filter(|block| is_image(block)).map(image_block));
                        result_content(&without_images(content, "(image attached after the tool results)"))
                    } else {
                        result_content(content)
                    };
                    results.push(json!({
                        "type":"tool_result","tool_use_id":tool_call_id,"content":sent,"is_error":is_error
                    }));
                    next = messages.next_if(|message| matches!(message, PiMessage::ToolResult { .. }));
                }
                results.append(&mut images);
                out.push(json!({"role":"user","content":results}));
            }
        }
    }
    out.append(&mut updates);
    if let (Some(control), Some(last)) = (to.cache_control, out.last_mut().filter(|last| last["role"] != "assistant")) {
        if let Some(text) = last["content"].as_str() {
            last["content"] = json!([text_block(text)]);
        }
        if let Some(block) = last["content"].as_array_mut().and_then(|blocks| blocks.last_mut()) {
            block["cache_control"] = control.clone();
        }
    }
    let Some(effort) = to.effort else {
        return out;
    };
    let mut marked = Vec::with_capacity(out.len() + levels.len() + 1);
    for (index, message) in out.into_iter().enumerate() {
        marked.extend(levels.get(&index).map(|level| effort_marker(level)));
        marked.push(message);
    }
    marked.push(effort_marker(effort));
    marked
}

pub struct AnthropicRequest {
    pub body: Value,
    /// The features the request uses; a configured `anthropic-beta` replaces them.
    betas: Vec<&'static str>,
    provider_thinking_level: Option<String>,
}

/// pi-ai `buildParams`.
pub fn anthropic_request(model: &PiAiModel, context: &PrefixBoundContext, options: &PiAiStreamOptions) -> AnthropicRequest {
    let thinking = thinking_options(model, &resolve_transcript_messages(&context.context, true), options);
    let cache_control = cache_control(model, options.cache_retention.as_deref());
    let eager = flag(model, "supportsEagerToolInputStreaming", true);
    let in_place = flag(model, "supportsMidConvoSystemMessages", false);
    let transcript = resolve_transcript_messages(&context.context, in_place);
    let tools = current_tools(&transcript);
    let first_tools = initial_tools(&transcript);
    let native_tools = in_place && flag(model, "supportsMidConvoToolChanges", false) && !first_tools.is_empty();
    let thinking_off = model.reasoning
        && !thinking.enabled
        && !model.thinking_level_map().and_then(|map| map.get("off")).is_some_and(Value::is_null);
    let managed = flag(model, "supportsMidConvoEffort", false);
    let effort = (managed && !thinking_off).then(|| thinking.effort.clone().unwrap_or_else(|| "high".into()));

    let mut messages = transform_messages(transcript, model);
    let system = match messages.first() {
        Some(PiMessage::System { .. }) => match messages.remove(0) {
            PiMessage::System { content, .. } => text_of_content(&content),
            _ => String::new(),
        },
        _ => String::new(),
    };
    let messages = convert_messages(
        &messages,
        &Conversion { model, cache_control: cache_control.as_ref(), native_tools, eager, effort: effort.as_deref() },
    );
    let mut body = json!({"model":model.id,"messages":messages});
    if let Some(max_tokens) = thinking.max_tokens {
        body["max_tokens"] = json!(max_tokens as u64);
    }
    body["stream"] = true.into();
    if !system.is_empty() {
        let mut block = text_block(&system);
        if let Some(control) = &cache_control {
            block["cache_control"] = control.clone();
        }
        body["system"] = json!([block]);
    }
    if let Some(temperature) = options.temperature
        && !thinking.enabled
        && !managed
        && flag(model, "supportsTemperature", true)
    {
        body["temperature"] = json!(temperature);
    }
    let tool_control = cache_control.as_ref().filter(|_| flag(model, "supportsCacheControlOnTools", true));
    if native_tools {
        // The list stays as it was at first, with a placeholder that keeps the
        // provider's text for later changes in the cached part.
        let mut wire = convert_tools(&first_tools, eager, tool_control);
        wire.push(json!({
            "name":"__pi_deferred_placeholder__",
            "description":"Reserved placeholder. Never available. Never call this.",
            "input_schema":{"type":"object","properties":{},"required":[]},
            "defer_loading":true,
        }));
        body["tools"] = wire.into();
    } else if !tools.is_empty() {
        body["tools"] = convert_tools(&tools, eager, tool_control).into();
    }
    let adaptive = flag(model, "forceAdaptiveThinking", false);
    if thinking_off {
        body["thinking"] = json!({"type":"disabled"});
    } else if effort.is_some() {
        body["thinking"] = json!({
            "type":"adaptive","display":"summarized","block_binding":{"prefix_mismatch_behavior":"drop_block"}
        });
        body["output_config"] = json!({"effort":"low"});
    } else if model.reasoning && thinking.enabled {
        if adaptive {
            body["thinking"] = json!({"type":"adaptive","display":"summarized"});
            body["output_config"] = json!({"effort":thinking.effort});
        } else {
            let budget = if thinking.budget > 0.0 { thinking.budget } else { 1024.0 };
            body["thinking"] = json!({"type":"enabled","budget_tokens":budget as u64,"display":"summarized"});
        }
    }
    let fallbacks = fallback_models(model);
    if !fallbacks.is_empty() {
        body["fallbacks"] = fallbacks.iter().map(|fallback| json!({"model":fallback["model"]})).collect();
    }
    let betas = [
        (!tools.is_empty() && !eager, "fine-grained-tool-streaming-2025-05-14"),
        (model.reasoning && thinking.enabled && !adaptive, "interleaved-thinking-2025-05-14"),
        (!fallbacks.is_empty(), "server-side-fallback-2026-07-01"),
        (managed, "mid-conversation-output-config-2026-07-01"),
        (managed, "thinking-binding-controls-2026-08-01"),
        (native_tools, "inline-tools-2026-09-15"),
    ];
    let betas = betas.into_iter().filter_map(|(used, beta)| used.then_some(beta)).collect();
    AnthropicRequest { body, betas, provider_thinking_level: effort }
}

/// Whether the headers sign the request themselves.
pub fn has_own_auth(options: &PiAiStreamOptions) -> bool {
    options.headers.iter().flatten().any(|(name, value)| {
        !value.trim().is_empty()
            && ["authorization", "x-api-key", "cf-aig-authorization"].iter().any(|known| name.eq_ignore_ascii_case(known))
    })
}

fn request_headers(
    model: &PiAiModel,
    options: &PiAiStreamOptions,
    betas: &[&str],
    user_agent: &str,
) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    let mut set = |name: &str, value: &str| {
        let parsed = HeaderName::from_bytes(name.as_bytes()).ok().zip(HeaderValue::from_str(value).ok());
        let (key, value) = parsed.ok_or_else(|| format!("invalid request header \"{name}\""))?;
        headers.insert(key, value);
        Ok::<_, String>(())
    };
    set("user-agent", user_agent)?;
    set("accept", "application/json")?;
    set("content-type", "application/json")?;
    set("anthropic-version", "2023-06-01")?;
    set("anthropic-dangerous-direct-browser-access", "true")?;
    if let Some(key) = &options.api_key {
        set("x-api-key", key)?;
    }
    if let Some(session) = options.session_id.as_deref().filter(|_| {
        options.cache_retention.as_deref() != Some("none")
            && flag(model, "sendSessionAffinityHeaders", is_openrouter(model))
    }) {
        let format = model.compat().and_then(|compat| compat.get("sessionAffinityFormat")).and_then(Value::as_str);
        let openrouter = format.map_or_else(|| is_openrouter(model), |format| format == "openrouter");
        set(if openrouter { "x-session-id" } else { "x-session-affinity" }, session)?;
    }
    for (name, value) in model.extra.get("headers").and_then(Value::as_object).into_iter().flatten() {
        if let Some(value) = value.as_str() {
            set(name, value)?;
        }
    }
    for (name, value) in options.headers.iter().flatten() {
        set(name, value)?;
    }
    let configured = headers.get("anthropic-beta").and_then(|value| value.to_str().ok()).map(str::to_owned);
    let mut listed = Vec::new();
    for beta in configured.as_deref().map_or(betas.to_vec(), |list| list.split(',').map(str::trim).collect()) {
        if !beta.is_empty() && !listed.contains(&beta) {
            listed.push(beta);
        }
    }
    if !listed.is_empty() {
        let value = HeaderValue::from_str(&listed.join(",")).map_err(|error| error.to_string())?;
        headers.insert("anthropic-beta", value);
    }
    Ok(headers)
}

/// The SDK's wording of a refused request.
fn http_error(status: u16, body: &str) -> String {
    let body = match serde_json::from_str::<Value>(body) {
        Ok(Value::Null) | Err(_) => body.to_owned(),
        Ok(value) => match &value["message"] {
            Value::String(message) if !message.is_empty() => message.clone(),
            _ => value.to_string(),
        },
    };
    match body.is_empty() {
        true => format!("{status} status code (no body)"),
        false => format!("{status} {body}"),
    }
}

// --- the reply -------------------------------------------------------------

enum Open {
    Text(usize),
    Thinking(usize),
    Tool(usize, String),
}

/// pi-ai's event loop: Anthropic events in, Harness chunks out. An error is
/// the text pi-ai would have thrown.
struct Assembler {
    model_id: String,
    output: PiAssistantMessage,
    open: HashMap<u64, Open>,
    translator: PiStreamTranslator,
    started: bool,
    stopped: bool,
}

fn end_turn(reason: &str, details: &Value) -> Result<(&'static str, Option<String>), String> {
    Ok(match reason {
        "end_turn" | "pause_turn" | "stop_sequence" => ("stop", None),
        "max_tokens" => ("length", None),
        "tool_use" => ("toolUse", None),
        "refusal" => {
            let explanation = details["explanation"].as_str().filter(|text| !text.is_empty());
            ("error", Some(explanation.unwrap_or("The model refused to complete the request").to_owned()))
        }
        "sensitive" => ("error", Some("Provider stopped with: sensitive".to_owned())),
        other => return Err(format!("Unhandled stop reason: {other}")),
    })
}

impl Assembler {
    fn new(model: &PiAiModel, signal: Option<CancellationToken>, digest: Option<String>, level: Option<String>) -> Self {
        let mut output = initial_output(model);
        output.provider_thinking_level = level;
        Self {
            model_id: model.id.clone(),
            output,
            open: HashMap::new(),
            translator: PiStreamTranslator::new(
                model.context_window.map(|window| window as u64),
                signal,
                Some(model.id.clone()),
                digest,
            ),
            started: false,
            stopped: false,
        }
    }

    fn translate(&mut self, event: Value) -> Result<Vec<StreamChunk>, String> {
        let translation = self.translator.process(&event).map_err(|error| error.failure.message)?;
        let mut chunks = translation.chunks;
        chunks.extend(translation.trailing_error.map(|error| finish_error_chunk(error.failure.message, &error.failure.code)));
        Ok(chunks)
    }

    fn open_block(&mut self, at: u64, block: &Value) -> Result<Vec<StreamChunk>, String> {
        let index = self.output.content.len();
        let text = |key: &str| block[key].as_str().unwrap_or_default().to_owned();
        let (content, open, event) = match block["type"].as_str() {
            Some("fallback") if index > 0 => {
                return Err("Anthropic performed an unsupported mid-output model fallback".to_owned());
            }
            Some("text") => (
                PiAssistantContent::Text { text: text("text"), text_signature: None },
                Open::Text(index),
                json!({"type":"text_start","contentIndex":index}),
            ),
            Some("thinking") => (
                PiAssistantContent::Thinking {
                    thinking: text("thinking"),
                    thinking_signature: Some(text("signature")),
                    redacted: None,
                },
                Open::Thinking(index),
                json!({"type":"thinking_start","contentIndex":index}),
            ),
            Some("redacted_thinking") => (
                PiAssistantContent::Thinking {
                    thinking: "[Reasoning redacted]".to_owned(),
                    thinking_signature: Some(text("data")),
                    redacted: Some(true),
                },
                Open::Thinking(index),
                json!({"type":"thinking_start","contentIndex":index}),
            ),
            Some("tool_use") => {
                let (id, name) = (text("id"), text("name"));
                let mut content = vec![Value::Null; index];
                content.push(json!({"type":"toolCall","id":id,"name":name}));
                (
                    PiAssistantContent::ToolCall {
                        id,
                        name,
                        arguments: json!({}),
                        thought_signature: None,
                        namespace: None,
                    },
                    Open::Tool(index, String::new()),
                    json!({"type":"toolcall_start","contentIndex":index,"partial":{"content":content}}),
                )
            }
            _ => return Ok(Vec::new()),
        };
        self.output.content.push(content);
        self.open.insert(at, open);
        self.translate(event)
    }

    fn append(&mut self, at: u64, delta: &Value) -> Result<Vec<StreamChunk>, String> {
        let text = |key: &str| delta[key].as_str().unwrap_or_default();
        let event = match (delta["type"].as_str(), self.open.get_mut(&at)) {
            (Some("text_delta"), Some(Open::Text(index))) => {
                if let Some(PiAssistantContent::Text { text: whole, .. }) = self.output.content.get_mut(*index) {
                    whole.push_str(text("text"));
                }
                json!({"type":"text_delta","contentIndex":*index,"delta":text("text")})
            }
            (Some(kind @ ("thinking_delta" | "signature_delta")), Some(Open::Thinking(index))) => {
                let Some(PiAssistantContent::Thinking { thinking, thinking_signature, .. }) =
                    self.output.content.get_mut(*index)
                else {
                    return Ok(Vec::new());
                };
                if kind == "signature_delta" {
                    thinking_signature.get_or_insert_default().push_str(text("signature"));
                    return Ok(Vec::new());
                }
                thinking.push_str(text("thinking"));
                json!({"type":"thinking_delta","contentIndex":*index,"delta":text("thinking")})
            }
            (Some("input_json_delta"), Some(Open::Tool(index, arguments))) => {
                arguments.push_str(text("partial_json"));
                json!({"type":"toolcall_delta","contentIndex":*index,"delta":text("partial_json")})
            }
            _ => return Ok(Vec::new()),
        };
        self.translate(event)
    }

    fn close_block(&mut self, at: u64) -> Result<Vec<StreamChunk>, String> {
        let Some(open) = self.open.remove(&at) else {
            return Ok(Vec::new());
        };
        let (Open::Text(index) | Open::Thinking(index) | Open::Tool(index, _)) = &open;
        let index = *index;
        let event = match (self.output.content.get_mut(index), open) {
            (Some(PiAssistantContent::Text { text, .. }), _) => {
                json!({"type":"text_end","contentIndex":index,"content":text})
            }
            (Some(PiAssistantContent::Thinking { thinking, .. }), _) => {
                json!({"type":"thinking_end","contentIndex":index,"content":thinking})
            }
            (Some(PiAssistantContent::ToolCall { id, name, arguments, .. }), Open::Tool(_, raw)) => {
                let parsed = parse_tool_arguments(&raw);
                *arguments = parsed.arguments;
                let mut call = json!({"type":"toolCall","id":id,"name":name,"arguments":arguments});
                if let Some(error) = parsed.error {
                    call["argumentsError"] = error.into();
                }
                json!({"type":"toolcall_end","contentIndex":index,"toolCall":call})
            }
            _ => return Ok(Vec::new()),
        };
        self.translate(event)
    }

    /// Fields a proxy leaves out keep what an earlier event said.
    fn count(&mut self, usage: &Value) {
        let known = &mut self.output.usage;
        for (key, field) in [
            ("input_tokens", &mut known.input),
            ("output_tokens", &mut known.output),
            ("cache_read_input_tokens", &mut known.cache_read),
            ("cache_creation_input_tokens", &mut known.cache_write),
        ] {
            if let Some(tokens) = usage[key].as_u64() {
                *field = tokens;
            }
        }
        if let Some(tokens) = usage["cache_creation"]["ephemeral_1h_input_tokens"].as_u64() {
            known.cache_write_1h = Some(tokens);
        }
        if let Some(tokens) = usage["output_tokens_details"]["thinking_tokens"].as_u64() {
            known.reasoning = Some(tokens);
        }
        known.total_tokens = known.input + known.output + known.cache_read + known.cache_write;
    }

    fn push(&mut self, name: &str, data: &str) -> Result<Vec<StreamChunk>, String> {
        if name == "error" {
            return Err(data.to_owned());
        }
        if !matches!(
            name,
            "message_start" | "message_delta" | "message_stop" | "content_block_start" | "content_block_delta" | "content_block_stop"
        ) {
            return Ok(Vec::new());
        }
        let event = parse_json_with_repair(data)
            .map_err(|error| format!("Could not parse Anthropic SSE event {name}: {error}; data={data}"))?;
        let at = event["index"].as_u64().unwrap_or_default();
        match event["type"].as_str() {
            Some("message_start") => {
                self.started = true;
                let message = &event["message"];
                self.output.response_id = message["id"].as_str().map(str::to_owned);
                if let Some(model) = message["model"].as_str().filter(|model| *model != self.model_id) {
                    self.output.response_model = Some(model.to_owned());
                }
                self.count(&message["usage"]);
            }
            Some("message_delta") => {
                let delta = &event["delta"];
                if let Some(reason) = delta["stop_reason"].as_str().filter(|reason| !reason.is_empty()) {
                    self.output.raw_stop_reason = Some(reason.to_owned());
                    let (stop_reason, message) = end_turn(reason, &delta["stop_details"])?;
                    self.output.stop_reason = stop_reason.to_owned();
                    self.output.error_message = message.or(self.output.error_message.take());
                }
                self.count(&event["usage"]);
            }
            Some("message_stop") => self.stopped = true,
            Some("content_block_start") => return self.open_block(at, &event["content_block"]),
            Some("content_block_delta") => return self.append(at, &event["delta"]),
            Some("content_block_stop") => return self.close_block(at),
            _ => {}
        }
        Ok(Vec::new())
    }

    fn finish(&mut self) -> Result<Vec<StreamChunk>, String> {
        if self.started && !self.stopped {
            return Err("Anthropic stream ended before message_stop".to_owned());
        }
        match self.output.stop_reason.as_str() {
            "pending" => return Err("Anthropic stream ended without a stop reason".to_owned()),
            "error" => {
                return Err(self.output.error_message.clone().unwrap_or_else(|| "An unknown error occurred".to_owned()));
            }
            _ => {}
        }
        self.output.duration_ms = Some((now_ms() - self.output.timestamp).max(0.0));
        self.translate(json!({"type":"done","reason":self.output.stop_reason,"message":self.output}))
    }

    fn fail(&mut self, message: String, aborted: bool) -> Vec<StreamChunk> {
        self.output.stop_reason = if aborted { "aborted" } else { "error" }.to_owned();
        self.output.error_message = Some(message);
        self.output.duration_ms = Some((now_ms() - self.output.timestamp).max(0.0));
        self.translate(json!({"type":"error","reason":self.output.stop_reason,"error":self.output}))
            .unwrap_or_else(|message| vec![finish_error_chunk(message, "MALFORMED_RESPONSE")])
    }
}

/// One request on its way: sent by the first read, then read to its end.
struct Exchange {
    request: Option<(reqwest::RequestBuilder, Duration)>,
    bytes: Option<BoxStream<'static, reqwest::Result<bytes::Bytes>>>,
    decoder: OpenAiSseDecoder,
    idle_ms: f64,
    assembler: Assembler,
}

impl Exchange {
    /// Read once more. Answers whether the reply is complete; what was read
    /// before a failure is in `chunks` too.
    async fn read(&mut self, chunks: &mut Vec<StreamChunk>) -> Result<bool, String> {
        if let Some((request, limit)) = self.request.take() {
            let response = tokio::time::timeout(limit, send_model_request(request))
                .await
                .map_err(|_| "Request timed out.".to_owned())?
                .map_err(|error| match error {
                    ModelSendError::Native(error) => transport_message("pi-ai request failed", error),
                    ModelSendError::Bridged(message) => format!("pi-ai request failed: {message}"),
                })?;
            let status = response.status();
            if !status.is_success() {
                return Err(http_error(status.as_u16(), &bounded_error_body(response).await));
            }
            self.bytes = Some(response.bytes_stream().boxed());
        }
        let Some(bytes) = &mut self.bytes else {
            return Ok(true);
        };
        let next = if self.idle_ms.is_finite() && self.idle_ms > 0.0 {
            tokio::time::timeout(Duration::from_secs_f64(self.idle_ms / 1000.0), bytes.next())
                .await
                .map_err(|_| format!("pi-ai stream idle timeout after {}ms", self.idle_ms))?
        } else {
            bytes.next().await
        };
        let done = next.is_none();
        let events = match next {
            Some(Ok(bytes)) => self.decoder.push_events(&bytes),
            Some(Err(error)) => return Err(transport_message("pi-ai stream transport failed", error)),
            None => self.decoder.finish_events(),
        };
        for (name, data) in events.map_err(|error| error.failure.message)? {
            chunks.extend(self.assembler.push(&name, &data)?);
        }
        if done {
            chunks.extend(self.assembler.finish()?);
        }
        Ok(done)
    }
}

/// Send one request and yield its reply, ending in exactly one finish chunk.
pub(super) fn stream_messages(
    client: &reqwest::Client,
    user_agent: &str,
    base_url: &str,
    model: &PiAiModel,
    context: &PrefixBoundContext,
    options: PiAiStreamOptions,
) -> Result<BoxStream<'static, StreamChunk>, LlmError> {
    let request = anthropic_request(model, context, &options);
    let headers = request_headers(model, &options, &request.betas, user_agent)
        .map_err(|message| LlmError::new(message, "INVALID_CONFIG"))?;
    let url = format!("{}/v1/messages?beta=true", base_url.strip_suffix('/').unwrap_or(base_url));
    let limit = options.timeout_ms.filter(|limit| limit.is_finite() && *limit > 0.0).unwrap_or(DEFAULT_TIMEOUT_MS);
    let mut exchange = Exchange {
        request: Some((client.post(url).headers(headers).json(&request.body), Duration::from_secs_f64(limit / 1000.0))),
        bytes: None,
        decoder: OpenAiSseDecoder::default(),
        idle_ms: options.stream_idle_timeout_ms,
        assembler: Assembler::new(model, options.signal.clone(), context.digest.clone(), request.provider_thinking_level),
    };
    let signal = options.signal.unwrap_or_default();
    Ok(stream! {
        loop {
            let mut chunks = Vec::new();
            let read = tokio::select! {
                biased;
                _ = signal.cancelled() => Err("Request was aborted".to_owned()),
                read = exchange.read(&mut chunks) => read,
            };
            for chunk in chunks {
                yield chunk;
            }
            match read {
                Ok(false) => {}
                Ok(true) => return,
                Err(message) => {
                    for chunk in exchange.assembler.fail(message, signal.is_cancelled()) {
                        yield chunk;
                    }
                    return;
                }
            }
        }
    }
    .boxed())
}

#[cfg(test)]
#[path = "anthropic_messages_tests.rs"]
mod tests;
