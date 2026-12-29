//! Responses SSE requests. Reference: dsh-codex-subscription 04bc028,
//! src/pi-ai-runtime.js:29–98,169–214,435–449 and src/pi-ai-compat.js:38–62.

use dsh_llm_llm::units::u085b::{
    message::{Message, MessageSource, RequestMessage},
    types::{ContentBlock, GenerateOptions},
};
use dsh_llm_llm::units::u085c::error::LlmError;
use dsh_llm_llm_pi_ai::units::{
    u084b::context::{self, PiImageRequestContext},
    u084c::pi::PiMessage,
};
use serde_json::{Value, json};

/// Resolved by the caller against the active account and session. No setting
/// lookup here: preparing a retry must not pick up another session's choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub speed: String,
    /// Empty for an unsupported control, otherwise the resolved verbosity.
    pub detail: String,
    pub summary: String,
    pub image_detail: String,
    /// The user's standing instructions, empty for the host's own requests.
    pub instructions: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            speed: "standard".into(),
            detail: "default".into(),
            summary: "auto".into(),
            image_detail: "auto".into(),
            instructions: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.key())]
pub enum RequestError {
    UnresolvedEffort,
    UnsupportedContent,
    ImageUnavailable,
}

impl RequestError {
    pub fn key(&self) -> &'static str {
        match self {
            Self::ImageUnavailable => "imageLoadFailed",
            Self::UnresolvedEffort | Self::UnsupportedContent => "runtimeFailed",
        }
    }
}

/// Serialize only model-visible content from the prepared session request.
pub fn body(options: &GenerateOptions, prefs: &Preferences) -> Result<Value, RequestError> {
    assemble(options, prefs, &mut std::iter::empty())
}

/// Keep durable attachment access, budgeting, and offload text in the native
/// pi-ai adapter. Only image-bearing messages need projection; Codex replay
/// must not go through the completions adapter's assistant replay decoder.
pub async fn body_with_images(
    options: &GenerateOptions,
    prefs: &Preferences,
    images: PiImageRequestContext,
) -> Result<Value, LlmError> {
    let image_request = GenerateOptions {
        provider: options.provider.clone(),
        model: options.model.clone(),
        messages: options
            .messages
            .iter()
            .filter(|m| has_image(m))
            .cloned()
            .collect(),
        signal: options.signal.clone(),
        session_id: options.session_id.clone(),
        purpose: options.purpose.clone(),
        system: None,
        tools: None,
        tool_history: None,
        temperature: None,
        max_tokens: None,
        stop: None,
        reasoning_effort: None,
    };
    let projected =
        context::to_pi_context_with_images(&image_request, images, true, |_| {}, None).await?;
    assemble(options, prefs, &mut projected.messages.into_iter())
        .map_err(|e| LlmError::new(e.key(), "INVALID_REQUEST"))
}

pub(crate) fn has_image(message: &RequestMessage) -> bool {
    message
        .content()
        .iter()
        .any(|b| matches!(b, ContentBlock::Image { .. }))
}

// src/pi-ai-runtime.js:43–57; tests/codex-instructions.test.mjs:23–45.
fn tail_instructions(model: &str) -> bool {
    let Some(version) = model.strip_prefix("gpt-").and_then(|s| s.split('-').next()) else {
        return false;
    };
    let (major, minor) = version.split_once('.').unwrap_or((version, "0"));
    if !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    matches!((major.parse::<u32>(), minor.parse::<u32>()), (Ok(major), Ok(minor)) if (major,minor) >= (6,2))
}

fn assemble(
    options: &GenerateOptions,
    prefs: &Preferences,
    images: &mut impl Iterator<Item = PiMessage>,
) -> Result<Value, RequestError> {
    context::assert_supported_history(&options.messages)
        .map_err(|_| RequestError::UnsupportedContent)?;
    let split = context::split_system_prompt(options);
    let mut instructions = split
        .system_prompt
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "You are a helpful assistant.".into());
    let mut input = Vec::new();
    if tail_instructions(&options.model) {
        input.push(developer(&instructions));
        instructions.clear();
    }
    // pi-ai-runtime.js:31-41. They belong to this request only, so an edit
    // applies at once and leaves the cached prefix and the chat as they are.
    if !prefs.instructions.is_empty() {
        if !instructions.is_empty() {
            instructions.push_str("\n\n");
        }
        instructions.push_str("User response preferences (apply as defaults when compatible with the current request, workspace instructions, and host policies):\n");
        instructions.push_str(&prefs.instructions);
    }
    for (index, message) in split.messages.iter().enumerate() {
        match message.message() {
            Some(Message::Assistant {
                source, content, ..
            }) => assistant(&mut input, source, content, &options.model, index)?,
            Some(Message::System { content, .. } | Message::Developer { content, .. }) => {
                // This route declares the current tools up front; it does not
                // advertise native mid-conversation tool changes.
                if content
                    .iter()
                    .any(|b| !matches!(b, ContentBlock::Text { .. }))
                {
                    return Err(RequestError::UnsupportedContent);
                }
                let text = context::system_text(content);
                // context.ts:205-206: this model takes no later system message.
                if options.model == "gpt-5.3-codex-spark" && !text.is_empty() {
                    let text = text.replace("</system-reminder>", "<\\/system-reminder>");
                    let text = format!("<system-reminder>\n{text}\n</system-reminder>");
                    input
                        .push(json!({"role":"user","content":[{"type":"input_text","text":text}]}));
                } else if !text.is_empty() {
                    input.push(developer(&text));
                }
            }
            Some(Message::Tool { tool_call_id, .. }) => {
                let parts = input_parts(message, prefs, images)?;
                input.push(json!({"type":"function_call_output", "call_id":call_id(tool_call_id), "output":tool_output(parts)}));
            }
            Some(Message::User { .. }) | None if message.role() == "user" => {
                let parts = input_parts(message, prefs, images)?;
                if !parts.is_empty() {
                    input.push(json!({"role":"user", "content":parts}));
                }
            }
            _ => return Err(RequestError::UnsupportedContent),
        }
    }
    // tests/transport-contract.test.mjs:131–137,328–330,370–372,646–647,675–676.
    // The audited peer's low wire default survives on non-verbosity models.
    let detail = match prefs.detail.as_str() {
        "" => "low",
        value @ ("low" | "medium" | "high") => value,
        _ => "medium",
    };
    let mut result = json!({"model":options.model, "stream":true, "store":false,
        "instructions":instructions, "include":["reasoning.encrypted_content"],
        "text":{"verbosity":detail}, "tool_choice":"auto", "parallel_tool_calls":true});
    result["input"] = Value::Array(input);
    if let Some(session) = options.session_id.as_deref().filter(|s| !s.is_empty()) {
        result["prompt_cache_key"] = json!(session_key(session));
    }
    match prefs.speed.as_str() {
        "fast" => result["service_tier"] = json!("priority"),
        "ultrafast" => result["service_tier"] = json!("ultrafast"),
        _ => {}
    }
    // src/model-catalog.js:58–68. Ultra is a host preset, never a wire value.
    if let Some(effort) = options.reasoning_effort.as_deref() {
        let effort = match effort {
            "off" => "none",
            "minimal" | "low" | "medium" | "high" | "xhigh" | "max" => effort,
            // Codex openai_models/reasoning_effort.rs: the service's name for it.
            crate::catalog::PERSISTENT => "disabled",
            _ => return Err(RequestError::UnresolvedEffort),
        };
        let mut reasoning = json!({"effort":effort});
        match prefs.summary.as_str() {
            "none" => {}
            s @ ("concise" | "detailed") => reasoning["summary"] = json!(s),
            _ if effort == "none" => {}
            _ => reasoning["summary"] = json!("auto"),
        }
        result["reasoning"] = reasoning;
    }
    if let Some(mut tools) = context::tools_of(options).filter(|t| !t.is_empty()) {
        for tool in &mut tools {
            tool["type"] = json!("function");
            tool["strict"] = Value::Null;
        }
        result["tools"] = Value::Array(tools);
    }
    Ok(result)
}

/// The session as the service accepts it: at most 64 characters.
pub(crate) fn session_key(session: &str) -> &str {
    session
        .char_indices()
        .nth(64)
        .map_or(session, |(end, _)| &session[..end])
}

fn developer(text: &str) -> Value {
    json!({"role":"developer", "content":[{"type":"input_text", "text":text}]})
}

fn input_parts(
    message: &RequestMessage,
    prefs: &Preferences,
    images: &mut impl Iterator<Item = PiMessage>,
) -> Result<Vec<Value>, RequestError> {
    let mut content = Vec::new();
    for block in message.content() {
        match block {
            ContentBlock::Text { text, .. } => {
                if !text.is_empty() {
                    content.push(json!({"type":"input_text", "text":text}));
                }
            }
            ContentBlock::Image { .. } => {}
            _ => return Err(RequestError::UnsupportedContent),
        }
    }
    if !has_image(message) {
        return Ok(content);
    }
    let parts = match images.next() {
        Some(PiMessage::User {
            content: Value::Array(parts),
            ..
        }) if message.role() == "user" => parts,
        Some(PiMessage::ToolResult { content, .. }) if message.role() == "tool" => content,
        _ => return Err(RequestError::ImageUnavailable),
    };
    let detail = match prefs.image_detail.as_str() {
        s @ ("high" | "low" | "original") => s,
        _ => "auto",
    };
    parts.into_iter().map(|part| match part["type"].as_str() {
        Some("text") => Ok(json!({"type":"input_text","text":part["text"]})),
        Some("image") => {
            let mime = part["mimeType"].as_str().ok_or(RequestError::ImageUnavailable)?;
            let data = part["data"].as_str().ok_or(RequestError::ImageUnavailable)?;
            Ok(json!({"type":"input_image","detail":detail,"image_url":format!("data:{mime};base64,{data}")}))
        }
        _ => Err(RequestError::ImageUnavailable),
    }).collect()
}

// src/pi-ai-runtime.js:78–98; tests/codex-instructions.test.mjs:26–28.
fn tool_output(parts: Vec<Value>) -> Value {
    let text = parts
        .iter()
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let mut images: Vec<_> = parts
        .into_iter()
        .filter(|p| p["type"] == "input_image")
        .collect();
    if images.is_empty() {
        return Value::String(if text.is_empty() {
            "(no output)".into()
        } else {
            text
        });
    }
    if !text.is_empty() {
        images.insert(0, json!({"type":"input_text", "text":text}));
    }
    Value::Array(images)
}

fn call_id(id: &str) -> &str {
    id.split_once('|').map_or(id, |(call, _)| call)
}

/// How a later request repeats an answer (see `assistant`).
pub(crate) fn answer(model: &str, blocks: Vec<ContentBlock>, replay: Value) -> Vec<Value> {
    let source = MessageSource::model(crate::provider::PROVIDER, model, Some(replay));
    let mut items = Vec::new();
    // An answer that cannot be repeated makes the next request send everything.
    let _ = assistant(&mut items, &source, &blocks, model, 0);
    items
}

// Only provider-owned, block-aligned replay metadata may restore opaque
// reasoning. Never turn visible reasoning summaries into assistant output.
fn assistant(
    input: &mut Vec<Value>,
    source: &MessageSource,
    blocks: &[ContentBlock],
    model: &str,
    index: usize,
) -> Result<(), RequestError> {
    let replay = match source {
        MessageSource::Model {
            provider,
            model: previous,
            replay_state: Some(state),
            ..
        } if provider == "openai-codex"
            && previous == model
            && state["response"]["kind"] == "openai-codex"
            && state["response"]["version"] == 1 =>
        {
            state["blocks"]
                .as_array()
                .filter(|r| r.len() == blocks.len())
        }
        _ => None,
    };
    let mut text_index = 0;
    for (i, block) in blocks.iter().enumerate() {
        let meta = replay.and_then(|r| r.get(i)).unwrap_or(&Value::Null);
        match block {
            ContentBlock::Reasoning { .. } => {
                if meta["type"] == "reasoning" && meta["item"]["type"] == "reasoning" {
                    input.push(meta["item"].clone());
                }
            }
            ContentBlock::Text { text, .. } => {
                let fallback = if text_index == 0 {
                    format!("msg_pi_{index}")
                } else {
                    format!("msg_pi_{index}_{text_index}")
                };
                text_index += 1;
                let id = meta["id"]
                    .as_str()
                    .filter(|id| meta["type"] == "text" && id.starts_with("msg_") && id.len() <= 64)
                    .unwrap_or(&fallback);
                let mut item = json!({"type":"message","id":id,"role":"assistant","status":"completed","content":[{"type":"output_text","text":text,"annotations":[]}]});
                if meta["type"] == "text"
                    && matches!(meta["phase"].as_str(), Some("commentary" | "final_answer"))
                {
                    item["phase"] = meta["phase"].clone();
                }
                input.push(item);
            }
            ContentBlock::ToolCall {
                id,
                name,
                arguments,
                ..
            } => {
                let mut item = json!({"type":"function_call", "call_id":call_id(id), "name":name,"arguments":arguments});
                if meta["type"] == "tool-call"
                    && meta["id"].as_str().is_some_and(|id| id.starts_with("fc_"))
                {
                    item["id"] = meta["id"].clone();
                }
                input.push(item);
            }
            _ => return Err(RequestError::UnsupportedContent),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Result<GenerateOptions, serde_json::Error> {
        serde_json::from_value(json!({
            "provider":"openai-codex","model":"gpt-5.6-luna","sessionId":"session-stable",
            "system":"Stable prefix", "messages":[{"role":"user","content":[{"type":"text","text":"hello"}]}],
            "temperature":0.8,"maxTokens":3000,"stop":["stop"]
        }))
    }

    // Handwritten wire fixtures: tests/transport-contract.test.mjs:118–139,
    // 328–330,370–372,646–647,675–676; src/model-catalog.js:58–68.
    #[test]
    fn effort_by_speed_by_detail_and_summary() -> Result<(), Box<dyn std::error::Error>> {
        let mut opts = options()?;
        let baseline = json!({"model":"gpt-5.6-luna","store":false,"stream":true,"instructions":"Stable prefix",
            "input":[{"role":"user","content":[{"type":"input_text","text":"hello"}]}],
            "prompt_cache_key":"session-stable","include":["reasoning.encrypted_content"],
            "tool_choice":"auto","parallel_tool_calls":true,"text":{"verbosity":"medium"}});
        assert_eq!(body(&opts, &Preferences::default())?, baseline);
        let mut count = 0;
        for (choice, wire) in [
            ("off", "none"),
            ("minimal", "minimal"),
            ("low", "low"),
            ("medium", "medium"),
            ("high", "high"),
            ("xhigh", "xhigh"),
            ("max", "max"),
            ("persistent", "disabled"),
        ] {
            opts.reasoning_effort = Some(choice.into());
            for (speed, tier) in [
                ("default", None),
                ("standard", None),
                ("fast", Some("priority")),
                ("ultrafast", Some("ultrafast")),
            ] {
                for (detail, verbosity) in [
                    ("default", "medium"),
                    ("low", "low"),
                    ("medium", "medium"),
                    ("high", "high"),
                    ("", "low"),
                ] {
                    for summary in ["auto", "concise", "detailed", "none"] {
                        let prefs = Preferences {
                            speed: speed.into(),
                            detail: detail.into(),
                            summary: summary.into(),
                            ..Default::default()
                        };
                        let mut expected = baseline.clone();
                        expected["text"]["verbosity"] = json!(verbosity);
                        expected["reasoning"] = json!({"effort":wire});
                        if summary != "none" && (summary, wire) != ("auto", "none") {
                            expected["reasoning"]["summary"] = json!(summary);
                        }
                        if let Some(value) = tier {
                            expected["service_tier"] = json!(value);
                        }
                        assert_eq!(body(&opts, &prefs)?, expected, "{choice} {prefs:?}");
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, 640);
        opts.reasoning_effort = Some("ultra".into());
        assert_eq!(
            body(&opts, &Preferences::default()),
            Err(RequestError::UnresolvedEffort)
        );
        Ok(())
    }

    #[test]
    fn cacheable_leading_instructions_only() -> Result<(), Box<dyn std::error::Error>> {
        let mut opts = options()?;
        opts.messages.insert(0,serde_json::from_value(json!({"id":"s", "role":"system", "source":{"kind":"system-prompt"}, "content":[{"type":"text","text":"Workspace"}]}))?);
        opts.messages.push(serde_json::from_value(json!({"id":"d", "role":"developer", "source":{"kind":"system-prompt"}, "content":[{"type":"text","text":"Update"}]}))?);
        for model in ["gpt-6.2-sol", "gpt-6.3-luna", "gpt-7-sol", "gpt-7.0-sol"] {
            opts.model = model.into();
            let wire = body(&opts, &Preferences::default())?;
            assert_eq!(wire["instructions"], "");
            assert_eq!(
                wire["input"],
                json!([
                    {"role":"developer","content":[{"type":"input_text","text":"Stable prefix\n\nWorkspace"}]},
                    {"role":"user","content":[{"type":"input_text","text":"hello"}]},
                    {"role":"developer","content":[{"type":"input_text","text":"Update"}]}
                ])
            );
        }
        for model in ["gpt-6.1-sol", "gpt-5.6-luna", "gpt-6.2x", "unknown-model"] {
            opts.model = model.into();
            let wire = body(&opts, &Preferences::default())?;
            assert_eq!(wire["instructions"], "Stable prefix\n\nWorkspace");
            assert_eq!(wire["input"][0]["role"], "user");
        }
        Ok(())
    }

    // tests/codex-instructions.test.mjs.
    #[test]
    fn standing_instructions_follow_the_system_prompt() -> Result<(), Box<dyn std::error::Error>> {
        let mut opts = options()?;
        let prefs = Preferences {
            instructions: "Answer in French".into(),
            ..Default::default()
        };
        let note = "User response preferences (apply as defaults when compatible with the current request, workspace instructions, and host policies):\nAnswer in French";
        let wire = body(&opts, &prefs)?;
        assert_eq!(wire["instructions"], format!("Stable prefix\n\n{note}"));
        opts.model = "gpt-6.3-astra".into();
        let wire = body(&opts, &prefs)?;
        assert_eq!(wire["instructions"], note);
        assert_eq!(wire["input"][0]["content"][0]["text"], "Stable prefix");
        opts.system = None;
        let wire = body(&opts, &Preferences::default())?;
        assert_eq!(wire["instructions"], "");
        assert_eq!(
            wire["input"][0]["content"][0]["text"],
            "You are a helpful assistant."
        );
        opts.session_id = Some("é".repeat(70));
        assert_eq!(
            body(&opts, &prefs)?["prompt_cache_key"],
            json!("é".repeat(64))
        );
        Ok(())
    }

    #[test]
    fn progress_reminder_only_extends_the_responses_input() -> Result<(), Box<dyn std::error::Error>> {
        let mut options: GenerateOptions = serde_json::from_value(json!({
            "provider":"openai-codex", "model":"gpt-6.2-fixture", "sessionId":"stable-session",
            "system":"Stable instructions", "tools":[{"name":"read","description":"Read","parameters":{"type":"object"}}],
            "messages":[
                {"role":"user","content":[{"type":"text","text":"Start"}]},
                {"role":"assistant","id":"a1","source":{"kind":"model","provider":"openai-codex","model":"gpt-6.2-fixture",
                    "replayState":{"response":{"kind":"openai-codex","version":1},"blocks":[
                        {"type":"text","id":"msg_1","phase":"commentary"},{"type":"tool-call","id":"fc_1"}]}},
                    "content":[{"type":"text","text":"Checking"},
                        {"type":"tool-call","id":"c1","name":"read","arguments":"{}"}]},
                {"role":"tool","id":"t1","toolCallId":"c1","source":{"kind":"tool","callId":"c1"},
                    "content":[{"type":"text","text":"Result"}]}
            ]
        }))?;
        let before = body(&options, &Preferences::default())?;
        let note = "<system-reminder>\nWrite a progress update.\n</system-reminder>";
        options.messages.push(serde_json::from_value(json!({"id":"note","role":"user",
            "source":{"kind":"progress-reminder"},"content":[{"type":"text","text":note}]}))?);
        let mut after = body(&options, &Preferences::default())?;
        assert_eq!(after["input"].as_array_mut().unwrap().pop(),
            Some(json!({"role":"user","content":[{"type":"input_text","text":note}]})));
        assert_eq!(serde_json::to_vec(&after)?, serde_json::to_vec(&before)?);
        Ok(())
    }

    #[test]
    fn preserves_tools_and_scopes_opaque_replay_to_model() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut opts: GenerateOptions = serde_json::from_value(json!({
            "provider":"openai-codex","model":"gpt-6.2-sol","system":"Prompt",
            "tools":[{"name":"read","description":"Read","parameters":{"type":"object"}},
                {"name":"later","description":"Later","parameters":{},"deferLoading":true}],
            "messages":[
                {"role":"assistant","id":"a1","source":{"kind":"model","provider":"openai-codex","model":"gpt-6.2-sol",
                    "replayState":{"response":{"kind":"openai-codex","version":1},"blocks":[
                    {"type":"reasoning","item":{"type":"reasoning","id":"r1","encrypted_content":"opaque"}},
                    {"type":"text","id":"msg_1","phase":"commentary"},{"type":"tool-call","id":"fc_1"}]}},
                    "content":[{"type":"reasoning","text":"summary"},{"type":"text","text":"Checking"},
                    {"type":"tool-call","id":"c1","name":"read","arguments":"{}"}]},
                {"role":"tool","id":"t1","toolCallId":"c1","source":{"kind":"tool","callId":"c1"},
                    "content":[{"type":"text","text":"Result"}]}]
        }))?;
        let wire = body(&opts, &Preferences::default())?;
        assert_eq!(
            wire["tools"],
            json!([{"type":"function","name":"read","description":"Read","parameters":{"type":"object"},"strict":null}])
        );
        assert_eq!(
            wire["input"],
            json!([
                {"role":"developer","content":[{"type":"input_text","text":"Prompt"}]},
                {"type":"reasoning","id":"r1","encrypted_content":"opaque"},
                {"type":"message","role":"assistant","id":"msg_1","phase":"commentary","status":"completed","content":[{"type":"output_text","text":"Checking","annotations":[]}]},
                {"type":"function_call","id":"fc_1","call_id":"c1","name":"read","arguments":"{}"},
                {"type":"function_call_output","call_id":"c1","output":"Result"}
            ])
        );
        opts.model = "gpt-6.3-luna".into();
        let wire = body(&opts, &Preferences::default())?;
        assert!(wire.get("prompt_cache_key").is_none());
        assert_eq!(wire["input"][1]["type"], "message");
        assert!(wire["input"][1].get("phase").is_none());
        assert!(wire["input"][2].get("id").is_none());
        assert_eq!(wire["input"][2]["call_id"], "c1");
        Ok(())
    }

    #[test]
    fn images_require_materialization_and_preserve_detail() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut opts = options()?;
        let reference = json!({"type":"image","attachment":{"attachmentId":format!("sha256:{}","a".repeat(64)),"mediaType":"image/png","bytes":1,"width":1,"height":1}});
        opts.messages = serde_json::from_value(json!([
            {"role":"user","content":[reference]},
            {"role":"tool","id":"t","toolCallId":"call","source":{"kind":"tool","callId":"call"},"content":[reference]}
        ]))?;
        let prefs = Preferences {
            image_detail: "original".into(),
            ..Default::default()
        };
        assert_eq!(body(&opts, &prefs), Err(RequestError::ImageUnavailable));
        let image = json!({"type":"image","mimeType":"image/png","data":"YQ=="});
        let mut projected = [
            PiMessage::User {
                content: json!([image]),
                timestamp: 0.,
            },
            PiMessage::ToolResult {
                tool_call_id: "call".into(),
                tool_name: "read".into(),
                is_error: false,
                content: vec![image],
                timestamp: 0.,
            },
        ]
        .into_iter();
        let wire = assemble(&opts, &prefs, &mut projected)?;
        let expected = json!([{"type":"input_image","detail":"original","image_url":"data:image/png;base64,YQ=="}]);
        assert_eq!(wire["input"][0]["content"], expected);
        assert_eq!(wire["input"][1]["output"], expected);
        Ok(())
    }
}
