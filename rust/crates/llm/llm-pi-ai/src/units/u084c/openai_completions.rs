//! OpenAI Chat Completions streaming used by pi-ai compatible providers.
//!
//! The decoder is incremental at both UTF-8 and SSE frame boundaries. It keeps
//! only the current partial line/frame plus one request's assembled assistant
//! content; a hostile peer cannot grow an unbounded line or frame because both
//! are capped at [`MAX_SSE_FRAME_BYTES`]. There is no cross-request cache. The
//! response body is owned by the returned stream and is released by RAII when
//! the consumer drops it, which is also the consumer-stopped-early cancellation
//! path.

use dsh_llm_llm::units::u085c::model_fetch::{ModelSendError, send_model_request};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_stream::stream;
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::{FinishReason, LlmError, LlmFailure, StreamChunk};

use crate::units::u084a::adapter::{PiAiRuntime, PiAiStreamOptions};
use crate::units::u084a::model::PiAiModel;
use crate::units::u084c::anthropic_messages;
use crate::units::u084c::auth::PiAiAuthResolver;
use crate::units::u084c::pi::{
    PiAssistantContent, PiAssistantMessage, PiContext, PiCost, PiMessage, PiUsage,
};
use crate::units::u084c::prefix_binding::PrefixBoundContext;
use crate::units::u084c::stream::PiStreamTranslator;

/// Defensive per-frame cap. Provider frames are normally a few KiB; this cap is
/// large enough for maximal tool arguments while bounding memory per response.
pub const MAX_SSE_FRAME_BYTES: usize = 16 * 1024 * 1024;

fn malformed(message: impl Into<String>) -> LlmError {
    LlmError::new(message, "MALFORMED_RESPONSE")
}

/// Incremental UTF-8 and server-sent-events frame decoder.
#[derive(Default)]
pub struct OpenAiSseDecoder {
    utf8: Vec<u8>,
    text: String,
    event: String,
    data: Vec<String>,
    data_bytes: usize,
}

impl OpenAiSseDecoder {
    /// Push one arbitrary network byte slice and return completed `data` frames.
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<Vec<String>, LlmError> {
        Ok(self.push_events(bytes)?.into_iter().map(|(_, data)| data).collect())
    }

    /// The same with the name of each event, empty without one.
    pub(super) fn push_events(&mut self, bytes: &[u8]) -> Result<Vec<(String, String)>, LlmError> {
        self.utf8.extend_from_slice(bytes);
        let valid = match std::str::from_utf8(&self.utf8) {
            Ok(_) => self.utf8.len(),
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => return Err(malformed("pi-ai stream emitted non-UTF8 bytes")),
        };
        if valid > 0 {
            let prefix: Vec<u8> = self.utf8.drain(..valid).collect();
            let text = String::from_utf8(prefix)
                .map_err(|_| malformed("pi-ai stream emitted non-UTF8 bytes"))?;
            self.text.push_str(&text);
        }
        let mut frames = Vec::new();
        while let Some(position) = self.text.find('\n') {
            let mut line = self.text.drain(..=position).collect::<String>();
            line.pop();
            if line.ends_with('\r') {
                line.pop();
            }
            if let Some(frame) = self.push_line(&line)? {
                frames.push(frame);
            }
        }
        if self.text.len() > MAX_SSE_FRAME_BYTES {
            return Err(malformed(
                "pi-ai SSE frame exceeded the 16 MiB protocol memory bound",
            ));
        }
        Ok(frames)
    }

    fn push_line(&mut self, line: &str) -> Result<Option<(String, String)>, LlmError> {
        if line.is_empty() {
            let event = std::mem::take(&mut self.event);
            if self.data.is_empty() {
                return Ok(None);
            }
            let frame = self.data.join("\n");
            self.data.clear();
            self.data_bytes = 0;
            return Ok(Some((event, frame)));
        }
        if let Some(data) = line.strip_prefix("data:") {
            let data = data.strip_prefix(' ').unwrap_or(data);
            self.data_bytes = self.data_bytes.saturating_add(data.len() + 1);
            if self.data_bytes > MAX_SSE_FRAME_BYTES {
                return Err(malformed(
                    "pi-ai SSE frame exceeded the 16 MiB protocol memory bound",
                ));
            }
            self.data.push(data.to_owned());
        } else if let Some(event) = line.strip_prefix("event:") {
            self.event = event.strip_prefix(' ').unwrap_or(event).to_owned();
        }
        Ok(None)
    }

    /// Finish at EOF. SSE permits the final frame to omit its trailing blank line.
    pub fn finish(&mut self) -> Result<Vec<String>, LlmError> {
        Ok(self.finish_events()?.into_iter().map(|(_, data)| data).collect())
    }

    pub(super) fn finish_events(&mut self) -> Result<Vec<(String, String)>, LlmError> {
        if !self.utf8.is_empty() {
            return Err(malformed("pi-ai stream ended inside a UTF-8 sequence"));
        }
        let mut frames = Vec::new();
        if !self.text.is_empty() {
            let mut line = std::mem::take(&mut self.text);
            if line.ends_with('\r') {
                line.pop();
            }
            if let Some(frame) = self.push_line(&line)? {
                frames.push(frame);
            }
        }
        if !self.data.is_empty() {
            frames.push((std::mem::take(&mut self.event), self.data.join("\n")));
            self.data.clear();
            self.data_bytes = 0;
        }
        Ok(frames)
    }
}

#[derive(Clone, Debug)]
struct OpenAiCompat {
    supports_usage_in_streaming: bool,
    supports_finish_reason: bool,
    supports_reasoning_effort: bool,
    supports_developer_role: bool,
    supports_store: bool,
    max_tokens_field: &'static str,
    requires_tool_result_name: bool,
    requires_assistant_after_tool_result: bool,
    requires_non_null_assistant_content: bool,
    requires_tools_with_tool_history: bool,
    prompt_cache_key_always: bool,
    requires_reasoning_content_on_assistant_messages: bool,
    thinking_format: String,
    chat_template_kwargs: Map<String, Value>,
    chat_template_args: Map<String, Value>,
    supports_thinking_token_budget: bool,
    thinking_token_budget_field: Option<String>,
    supports_strict_mode: bool,
    supports_mid_convo_system_messages: bool,
    supports_mid_convo_tool_additions: bool,
}

fn compat_bool(model: &PiAiModel, key: &str, default: bool) -> bool {
    model
        .compat()
        .and_then(|compat| compat.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

fn compat_object(model: &PiAiModel, key: &str) -> Map<String, Value> {
    model
        .compat()
        .and_then(|compat| compat.get(key))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn openai_compat(model: &PiAiModel) -> OpenAiCompat {
    let base_url = model.base_url.as_deref().unwrap_or_default();
    let lower = base_url.to_ascii_lowercase();
    let nvidia = model.provider == "nvidia" || lower.contains("integrate.api.nvidia.com");
    let deepseek = model.provider == "deepseek" || lower.contains("deepseek.com");
    let zai = matches!(model.provider.as_str(), "zai" | "zai-coding-cn")
        || lower.contains("api.z.ai")
        || lower.contains("open.bigmodel.cn");
    let moonshot = matches!(model.provider.as_str(), "moonshotai" | "moonshotai-cn")
        || lower.contains("api.moonshot.");
    let together = model.provider == "together"
        || lower.contains("api.together.ai")
        || lower.contains("api.together.xyz");
    let ant_ling = model.provider == "ant-ling" || lower.contains("api.ant-ling.com");
    let xai = model.provider == "xai" || lower.contains("api.x.ai");
    let cloudflare_workers_ai = model.provider == "cloudflare-workers-ai"
        || lower.contains("api.cloudflare.com");
    let cloudflare_ai_gateway = model.provider == "cloudflare-ai-gateway"
        || lower.contains("gateway.ai.cloudflare.com");
    let openrouter = model.provider == "openrouter" || lower.contains("openrouter.ai");
    // pi-ai gives the developer role only to OpenAI's own API: other hosts'
    // chat templates often reject it, and every host accepts `system`.
    let openai = model.provider == "openai" || lower.contains("api.openai.com");
    let gmi = model.provider == "gmi-cloud" || lower.contains("api.gmi-serving.com");
    let nonstandard = nvidia
        || gmi
        || deepseek
        || zai
        || moonshot
        || together
        || ant_ling
        || xai
        || cloudflare_workers_ai
        || cloudflare_ai_gateway
        || model.provider == "cerebras"
        || lower.contains("cerebras.ai")
        || model.provider == "opencode"
        || lower.contains("opencode.ai")
        || lower.contains("chutes.ai");
    let use_max_tokens = nvidia
        // GMI Cloud passes its OpenAI models `max_completion_tokens`.
        || (gmi && !model.id.starts_with("openai/"))
        || deepseek
        || zai
        || moonshot
        || together
        || ant_ling
        || lower.contains("chutes.ai")
        || cloudflare_ai_gateway;
    let explicit_field = model
        .compat()
        .and_then(|compat| compat.get("maxTokensField"))
        .and_then(Value::as_str);
    OpenAiCompat {
        supports_usage_in_streaming: compat_bool(model, "supportsUsageInStreaming", true),
        supports_finish_reason: compat_bool(model, "supportsFinishReason", true),
        supports_reasoning_effort: compat_bool(
            model,
            "supportsReasoningEffort",
            !(xai
                || zai
                || moonshot
                || together
                || ant_ling
                || nvidia
                || cloudflare_ai_gateway),
        ),
        supports_developer_role: compat_bool(model, "supportsDeveloperRole", openai),
        supports_store: compat_bool(model, "supportsStore", !nonstandard),
        max_tokens_field: match explicit_field {
            Some("max_tokens") => "max_tokens",
            Some("max_completion_tokens") => "max_completion_tokens",
            _ if use_max_tokens => "max_tokens",
            _ => "max_completion_tokens",
        },
        requires_tool_result_name: compat_bool(model, "requiresToolResultName", false),
        requires_non_null_assistant_content: compat_bool(model, "requiresNonNullAssistantContent", false),
        // Sent unless a profile says the endpoint needs no empty list.
        requires_tools_with_tool_history: compat_bool(model, "requiresToolsWithToolHistory", true),
        prompt_cache_key_always: model
            .compat()
            .and_then(|compat| compat.get("promptCacheKeyMode"))
            .and_then(Value::as_str)
            == Some("enabled"),
        requires_assistant_after_tool_result: compat_bool(
            model,
            "requiresAssistantAfterToolResult",
            false,
        ),
        requires_reasoning_content_on_assistant_messages: compat_bool(
            model,
            "requiresReasoningContentOnAssistantMessages",
            deepseek,
        ),
        thinking_format: match model
            .compat()
            .and_then(|compat| compat.get("thinkingFormat"))
            .and_then(Value::as_str)
        {
            Some("ant-ling") => "deepseek",
            Some(format) => format,
            None if deepseek || ant_ling => "deepseek",
            None if zai => "zai",
            None if together => "together",
            None if openrouter => "openrouter",
            None => "openai",
        }
        .to_owned(),
        chat_template_kwargs: compat_object(model, "chatTemplateKwargs"),
        chat_template_args: compat_object(model, "chatTemplateArgs"),
        supports_thinking_token_budget: compat_bool(model, "supportsThinkingTokenBudget", false),
        thinking_token_budget_field: model
            .compat()
            .and_then(|compat| compat.get("thinkingTokenBudgetField"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        supports_strict_mode: compat_bool(model, "supportsStrictMode", false),
        supports_mid_convo_system_messages: compat_bool(
            model,
            "supportsMidConvoSystemMessages",
            false,
        ),
        supports_mid_convo_tool_additions: compat_bool(
            model,
            "supportsMidConvoToolAdditions",
            false,
        ),
    }
}

pub(super) fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub(super) fn initial_output(model: &PiAiModel) -> PiAssistantMessage {
    PiAssistantMessage {
        role: "assistant".into(),
        content: Vec::new(),
        api: model.api.clone(),
        provider: model.provider.clone(),
        model: model.id.clone(),
        response_model: None,
        response_id: None,
        provider_thinking_level: None,
        thinking_level: None,
        usage: PiUsage::zero(),
        stop_reason: "pending".into(),
        error_message: None,
        raw_stop_reason: None,
        end_turn: None,
        timestamp: now_ms(),
        duration_ms: None,
        extra: Map::new(),
    }
}

#[derive(Clone, Debug)]
enum OpenBlock {
    Text {
        text: String,
    },
    Thinking {
        text: String,
        signature: Option<String>,
    },
    Tool {
        id: String,
        name: String,
        partial_args: String,
        stream_index: Option<usize>,
        thought_signature: Option<String>,
    },
}

/// Stateful OpenAI-chunk to Harness-chunk assembler. The state machine mirrors
/// pi-ai's `api/openai-completions` stream loop: one text block, one thinking
/// block, tool blocks keyed by stream index/id, end events only at stream end,
/// usage replacement on every usage-bearing chunk, and terminal `done`/`error`.
pub struct OpenAiCompletionsAssembler {
    output: PiAssistantMessage,
    blocks: Vec<OpenBlock>,
    reasoning_details: Vec<Value>,
    has_finish_reason: bool,
    supports_finish_reason: bool,
    finished: bool,
    cost: Option<Value>,
    translator: PiStreamTranslator,
    caller_signal: Option<CancellationToken>,
    /// Oracle tool-call correlation aliases. Entries are per response only and
    /// are dropped with the assembler; no unbounded cross-stream cache exists.
    tool_blocks_by_index: HashMap<usize, usize>,
    tool_blocks_by_id: HashMap<String, usize>,
    trailing_error: Option<LlmError>,
}

impl OpenAiCompletionsAssembler {
    pub fn new(
        model: &PiAiModel,
        caller_signal: Option<CancellationToken>,
        requested_model: Option<String>,
        prefix_digest: Option<String>,
    ) -> Self {
        Self {
            output: initial_output(model),
            blocks: Vec::new(),
            reasoning_details: Vec::new(),
            has_finish_reason: false,
            supports_finish_reason: openai_compat(model).supports_finish_reason,
            finished: false,
            cost: model.cost().cloned(),
            translator: PiStreamTranslator::new(
                model.context_window.map(|window| window as u64),
                caller_signal.clone(),
                requested_model,
                prefix_digest,
            ),
            caller_signal,
            tool_blocks_by_index: HashMap::new(),
            tool_blocks_by_id: HashMap::new(),
            trailing_error: None,
        }
    }

    pub fn start(&mut self) -> Result<Vec<StreamChunk>, LlmError> {
        self.translate(json!({"type":"start","partial":{}}))
    }

    fn translate(&mut self, event: Value) -> Result<Vec<StreamChunk>, LlmError> {
        let translated = self.translator.process(&event)?;
        if let Some(error) = translated.trailing_error {
            self.trailing_error = Some(error);
        }
        Ok(translated.chunks)
    }

    fn block_start(&mut self, index: usize, kind: &str) -> Result<Vec<StreamChunk>, LlmError> {
        self.translate(json!({"type":match kind {
            "text" => "text_start", "thinking" => "thinking_start", _ => "toolcall_start"
        },"contentIndex":index,"partial":{}}))
    }

    fn partial_tool_start_event(index: usize, id: &str, name: &str) -> Value {
        let content = (0..=index)
            .map(|content_index| {
                if content_index == index {
                    json!({"type":"toolCall","id":id,"name":name,"arguments":{}})
                } else {
                    json!({"type":"text","text":""})
                }
            })
            .collect::<Vec<_>>();
        json!({"type":"toolcall_start","contentIndex":index,"partial":{"content":content}})
    }

    fn ensure_text(&mut self) -> Result<(usize, Vec<StreamChunk>), LlmError> {
        if let Some((index, _)) = self
            .blocks
            .iter()
            .enumerate()
            .find(|(_, block)| matches!(block, OpenBlock::Text { .. }))
        {
            return Ok((index, Vec::new()));
        }
        let index = self.blocks.len();
        self.blocks.push(OpenBlock::Text {
            text: String::new(),
        });
        let chunks = self.block_start(index, "text")?;
        Ok((index, chunks))
    }

    fn ensure_thinking(
        &mut self,
        signature: Option<String>,
    ) -> Result<(usize, Vec<StreamChunk>), LlmError> {
        if let Some((index, _)) = self
            .blocks
            .iter()
            .enumerate()
            .find(|(_, block)| matches!(block, OpenBlock::Thinking { .. }))
        {
            return Ok((index, Vec::new()));
        }
        let index = self.blocks.len();
        self.blocks.push(OpenBlock::Thinking {
            text: String::new(),
            signature,
        });
        let chunks = self.block_start(index, "thinking")?;
        Ok((index, chunks))
    }

    fn ensure_tool(&mut self, call: &Value) -> Result<(usize, Vec<StreamChunk>), LlmError> {
        let stream_index = call
            .get("index")
            .and_then(Value::as_u64)
            .map(|index| index as usize);
        let id = call.get("id").and_then(Value::as_str).unwrap_or_default();
        let name = call
            .get("function")
            .and_then(|function| function.get("name"))
            .or_else(|| call.get("custom").and_then(|custom| custom.get("name")))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let thought_signature = call
            .pointer("/extra_content/google/thought_signature")
            .and_then(Value::as_str)
            .filter(|signature| !signature.is_empty())
            .map(str::to_owned);
        let existing = stream_index
            .and_then(|index| self.tool_blocks_by_index.get(&index).copied())
            .or_else(|| {
                (!id.is_empty())
                    .then(|| self.tool_blocks_by_id.get(id).copied())
                    .flatten()
            });
        if let Some(index) = existing {
            let mut bind_stream_index = None;
            if let Some(OpenBlock::Tool {
                stream_index: block_stream_index,
                name: block_name,
                thought_signature: block_thought_signature,
                ..
            }) = self.blocks.get_mut(index)
            {
                if block_stream_index.is_none() {
                    if let Some(stream_index) = stream_index {
                        *block_stream_index = Some(stream_index);
                        bind_stream_index = Some(stream_index);
                    }
                }
                if block_name.is_empty() && !name.is_empty() {
                    *block_name = name.clone();
                }
                if let Some(signature) = thought_signature {
                    *block_thought_signature = Some(signature);
                }
            }
            if let Some(stream_index) = bind_stream_index {
                self.tool_blocks_by_index.insert(stream_index, index);
            }
            if !id.is_empty() {
                self.tool_blocks_by_id.insert(id.to_owned(), index);
            }
            return Ok((index, Vec::new()));
        }
        let index = self.blocks.len();
        self.blocks.push(OpenBlock::Tool {
            id: id.to_owned(),
            name: name.clone(),
            partial_args: String::new(),
            stream_index,
            thought_signature,
        });
        if let Some(stream_index) = stream_index {
            self.tool_blocks_by_index.insert(stream_index, index);
        }
        if !id.is_empty() {
            self.tool_blocks_by_id.insert(id.to_owned(), index);
        }
        self.translate(Self::partial_tool_start_event(index, id, &name))
            .map(|chunks| (index, chunks))
    }

    /// Process one decoded OpenAI Chat Completions JSON chunk.
    pub fn push_chunk(&mut self, chunk: &Value) -> Result<Vec<StreamChunk>, LlmError> {
        if self.finished {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        if self.output.response_id.is_none() {
            self.output.response_id = chunk
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_owned);
        }
        if self.output.response_model.is_none()
            && let Some(response_model) =
                chunk
                    .get("model")
                    .and_then(Value::as_str)
                    .filter(|response_model| {
                        !response_model.is_empty() && *response_model != self.output.model
                    })
        {
            self.output.response_model = Some(response_model.to_owned());
        }
        if let Some(usage) = chunk.get("usage") {
            self.output.usage = parse_chunk_usage(usage, self.cost.as_ref());
        }
        let Some(choice) = chunk
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
        else {
            return Ok(out);
        };
        if chunk.get("usage").is_none()
            && let Some(usage) = choice.get("usage")
        {
            self.output.usage = parse_chunk_usage(usage, self.cost.as_ref());
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.output.raw_stop_reason = Some(reason.to_owned());
            let (stop, error) = map_openai_stop_reason(reason);
            self.output.stop_reason = stop.into();
            self.output.error_message = error;
            self.has_finish_reason = true;
        }
        let Some(delta) = choice.get("delta") else {
            return Ok(out);
        };
        let reasoning = ["reasoning_content", "reasoning", "reasoning_text"]
            .iter()
            .find_map(|field| {
                delta
                    .get(*field)
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(|text| (*field, text))
            });
        if let Some((field, text)) = reasoning {
            let signature = if self.output.provider == "opencode-go" && field == "reasoning" {
                "reasoning_content"
            } else {
                field
            };
            let (index, start) = self.ensure_thinking(Some(signature.into()))?;
            out.extend(start);
            if let Some(OpenBlock::Thinking { text: thinking, .. }) = self.blocks.get_mut(index) {
                thinking.push_str(text);
            }
            out.extend(self.translate(
                json!({"type":"thinking_delta","contentIndex":index,"delta":text,"partial":{}}),
            )?);
        }
        if let Some(details) = delta.get("reasoning_details").and_then(Value::as_array) {
            let valid = details
                .iter()
                .filter(|detail| is_openai_reasoning_detail(detail))
                .collect::<Vec<_>>();
            if !valid.is_empty() {
                let (_, start) = self.ensure_thinking(Some(String::new()))?;
                out.extend(start);
                for detail in valid {
                    append_reasoning_detail(&mut self.reasoning_details, detail);
                }
            }
        }
        if let Some(text) = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            let (index, start) = self.ensure_text()?;
            out.extend(start);
            if let Some(OpenBlock::Text { text: content }) = self.blocks.get_mut(index) {
                content.push_str(text);
            }
            out.extend(self.translate(
                json!({"type":"text_delta","contentIndex":index,"delta":text,"partial":{}}),
            )?);
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for call in calls {
                let (index, start) = self.ensure_tool(call)?;
                out.extend(start);
                if let Some(OpenBlock::Tool {
                    id,
                    name,
                    partial_args: _,
                    stream_index,
                    ..
                }) = self.blocks.get_mut(index)
                {
                    if id.is_empty()
                        && let Some(next_id) = call.get("id").and_then(Value::as_str)
                    {
                        *id = next_id.to_owned();
                    }
                    if name.is_empty()
                        && let Some(next_name) = call
                            .get("function")
                            .and_then(|function| function.get("name"))
                            .or_else(|| call.get("custom").and_then(|custom| custom.get("name")))
                            .and_then(Value::as_str)
                    {
                        *name = next_name.to_owned();
                    }
                    if stream_index.is_none() {
                        *stream_index = call
                            .get("index")
                            .and_then(Value::as_u64)
                            .map(|index| index as usize);
                    }
                }
                let mut arguments_delta = String::new();
                if let Some(arguments) = call
                    .get("function")
                    .and_then(|function| function.get("arguments"))
                    .and_then(Value::as_str)
                {
                    arguments_delta = arguments.to_owned();
                    if let Some(OpenBlock::Tool { partial_args, .. }) = self.blocks.get_mut(index) {
                        partial_args.push_str(arguments);
                    }
                } else if let Some(input) = call
                    .get("custom")
                    .and_then(|custom| custom.get("input"))
                    .and_then(Value::as_str)
                {
                    arguments_delta = input.to_owned();
                    if let Some(OpenBlock::Tool { partial_args, .. }) = self.blocks.get_mut(index) {
                        partial_args.push_str(input);
                    }
                }
                out.extend(self.translate(json!({"type":"toolcall_delta","contentIndex":index,"delta":arguments_delta,"partial":{}}))?);
            }
        }
        Ok(out)
    }

    fn sync_output_content(&mut self) {
        let details = (!self.reasoning_details.is_empty())
            .then(|| serde_json::to_string(&self.reasoning_details).unwrap_or_default());
        self.output.content = self
            .blocks
            .iter()
            .map(|block| match block {
                OpenBlock::Text { text } => PiAssistantContent::Text {
                    text: text.clone(),
                    text_signature: None,
                },
                OpenBlock::Thinking { text, signature } => PiAssistantContent::Thinking {
                    thinking: text.clone(),
                    thinking_signature: details
                        .clone()
                        .or_else(|| signature.clone().filter(|signature| !signature.is_empty())),
                    redacted: None,
                },
                OpenBlock::Tool {
                    id,
                    name,
                    partial_args,
                    thought_signature,
                    ..
                } => {
                    let parsed = parse_tool_arguments(partial_args);
                    PiAssistantContent::ToolCall {
                        id: id.clone(),
                        name: name.clone(),
                        arguments: parsed.arguments,
                        thought_signature: thought_signature.clone(),
                        namespace: None,
                    }
                }
            })
            .collect();
    }

    /// Terminate after EOF or `[DONE]` and emit pi-ai's block-end plus terminal events.
    pub fn finish_success(&mut self) -> Result<Vec<StreamChunk>, LlmError> {
        if self.finished {
            return Ok(Vec::new());
        }
        self.finished = true;
        let mut out = Vec::new();
        for index in 0..self.blocks.len() {
            match self.blocks[index].clone() {
                OpenBlock::Text { text } => out.extend(self.translate(
                    json!({"type":"text_end","contentIndex":index,"content":text,"partial":{}}),
                )?),
                OpenBlock::Thinking { text, .. } => out.extend(self.translate(
                    json!({"type":"thinking_end","contentIndex":index,"content":text,"partial":{}}),
                )?),
                OpenBlock::Tool {
                    id,
                    name,
                    partial_args,
                    ..
                } => {
                    let parsed = parse_tool_arguments(&partial_args);
                    let mut tool =
                        json!({"type":"toolCall","id":id,"name":name,"arguments":parsed.arguments});
                    if let Some(error) = parsed.error {
                        tool["argumentsError"] = Value::String(error);
                    }
                    out.extend(self.translate(json!({"type":"toolcall_end","contentIndex":index,"toolCall":tool,"partial":{}}))?);
                }
            }
        }
        self.sync_output_content();
        if self
            .caller_signal
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
            || self.output.stop_reason == "aborted"
        {
            self.output.stop_reason = "aborted".into();
            self.output.error_message = Some("Request was aborted".into());
            self.output.duration_ms = Some((now_ms() - self.output.timestamp).max(0.0));
            out.extend(
                self.translate(json!({"type":"error","reason":"aborted","error":self.output}))?,
            );
            return Ok(out);
        }
        if !self.has_finish_reason && !self.supports_finish_reason {
            self.output.stop_reason = if self
                .output
                .content
                .iter()
                .any(|block| matches!(block, PiAssistantContent::ToolCall { .. }))
            {
                "toolUse".into()
            } else {
                "stop".into()
            };
        }
        if self.output.stop_reason == "error" {
            let message = self
                .output
                .error_message
                .clone()
                .unwrap_or_else(|| "Provider returned an error stop reason".into());
            self.output.error_message = Some(message);
            out.extend(
                self.translate(json!({"type":"error","reason":"error","error":self.output}))?,
            );
            return Ok(out);
        }
        if (self.supports_finish_reason && !self.has_finish_reason)
            || self.output.stop_reason == "pending"
        {
            self.output.stop_reason = "error".into();
            self.output.error_message = Some("Stream ended without finish_reason".into());
            out.extend(
                self.translate(json!({"type":"error","reason":"error","error":self.output}))?,
            );
            return Ok(out);
        }
        self.output.duration_ms = Some((now_ms() - self.output.timestamp).max(0.0));
        out.extend(self.translate(
            json!({"type":"done","reason":self.output.stop_reason,"message":self.output}),
        )?);
        // The production runtime's infallible chunk surface cannot throw after
        // yielding usage. Preserve the oracle ordering and billed-usage visibility
        // by appending the equivalent terminal error chunk after those chunks.
        if let Some(error) = self.trailing_error.take() {
            out.push(finish_error_chunk(
                error.failure.message.clone(),
                &error.failure.code,
            ));
        }
        Ok(out)
    }

    /// Terminate with pi-ai's in-stream error event. Cancellation is represented
    /// as `aborted`; no block-end events follow an interrupted stream.
    pub fn finish_error(
        &mut self,
        message: impl Into<String>,
        aborted: bool,
    ) -> Result<Vec<StreamChunk>, LlmError> {
        if self.finished {
            return Ok(Vec::new());
        }
        self.finished = true;
        self.sync_output_content();
        self.output.stop_reason = if aborted {
            "aborted".into()
        } else {
            "error".into()
        };
        self.output.error_message = Some(message.into());
        self.output.duration_ms = Some((now_ms() - self.output.timestamp).max(0.0));
        self.translate(json!({"type":"error","reason":self.output.stop_reason,"error":self.output}))
    }
}

pub(super) struct ParsedToolArguments {
    pub(super) arguments: Value,
    pub(super) error: Option<String>,
}

fn repair_json(input: &str) -> String {
    fn escape_control(ch: char, out: &mut String) {
        match ch {
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch => out.push_str(&format!("\\u{:04x}", ch as u32)),
        }
    }
    let chars = input.chars().collect::<Vec<_>>();
    let mut repaired = String::with_capacity(input.len());
    let mut in_string = false;
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if !in_string {
            repaired.push(ch);
            if ch == '"' {
                in_string = true;
            }
            index += 1;
            continue;
        }
        if ch == '"' {
            repaired.push(ch);
            in_string = false;
            index += 1;
            continue;
        }
        if ch == '\\' {
            let Some(next) = chars.get(index + 1).copied() else {
                repaired.push_str("\\\\");
                index += 1;
                continue;
            };
            if next == 'u' {
                let digits = chars.get(index + 2..index + 6).unwrap_or(&[]);
                if digits.len() == 4 && digits.iter().all(|digit| digit.is_ascii_hexdigit()) {
                    repaired.push_str("\\u");
                    repaired.extend(digits.iter());
                    index += 6;
                    continue;
                }
            }
            if matches!(next, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') {
                repaired.push('\\');
                repaired.push(next);
                index += 2;
                continue;
            }
            repaired.push_str("\\\\");
            index += 1;
            continue;
        }
        if ch.is_control() {
            escape_control(ch, &mut repaired);
        } else {
            repaired.push(ch);
        }
        index += 1;
    }
    repaired
}

pub(super) fn parse_json_with_repair(raw: &str) -> Result<Value, serde_json::Error> {
    match serde_json::from_str::<Value>(raw) {
        Ok(value) => Ok(value),
        Err(error) => {
            let repaired = repair_json(raw);
            if repaired != raw {
                serde_json::from_str::<Value>(&repaired)
            } else {
                Err(error)
            }
        }
    }
}

pub(super) fn parse_tool_arguments(raw: &str) -> ParsedToolArguments {
    if raw.trim().is_empty() {
        return ParsedToolArguments {
            arguments: json!({}),
            error: None,
        };
    }
    match parse_json_with_repair(raw) {
        Ok(value) if value.is_object() => ParsedToolArguments {
            arguments: value,
            error: None,
        },
        Ok(_) => ParsedToolArguments {
            arguments: json!({}),
            error: Some(format!(
                "Tool arguments must be a JSON object\n\nReceived arguments:\n{raw}"
            )),
        },
        Err(error) => ParsedToolArguments {
            arguments: json!({}),
            error: Some(format!("{error}\n\nReceived arguments:\n{raw}")),
        },
    }
}

/// pi-ai's structural acceptance rule for OpenRouter `reasoning_details`.
fn is_openai_reasoning_detail(detail: &Value) -> bool {
    let Some(object) = detail.as_object() else {
        return false;
    };
    let id_valid = object
        .get("id")
        .is_none_or(|value| value.is_null() || value.is_string());
    let format_valid = object.get("format").is_none_or(|value| value.is_string());
    let index_valid = object.get("index").is_none_or(|value| value.is_number());
    if !id_valid || !format_valid || !index_valid {
        return false;
    }
    match object.get("type").and_then(Value::as_str) {
        Some("reasoning.summary") => object.get("summary").is_some_and(Value::is_string),
        Some("reasoning.encrypted") => object.get("data").is_some_and(Value::is_string),
        Some("reasoning.text") => {
            object.get("text").is_some_and(Value::is_string)
                && object
                    .get("signature")
                    .is_none_or(|value| value.is_null() || value.is_string())
        }
        _ => false,
    }
}

fn parse_openai_reasoning_details(signature: Option<&String>) -> Option<Vec<Value>> {
    let parsed = serde_json::from_str::<Value>(signature?).ok()?;
    let details = parsed.as_array()?;
    (!details.is_empty() && details.iter().all(is_openai_reasoning_detail)).then(|| details.clone())
}

fn parse_legacy_encrypted_reasoning_detail(signature: Option<&String>) -> Option<Value> {
    let parsed = serde_json::from_str::<Value>(signature?).ok()?;
    if !is_openai_reasoning_detail(&parsed)
        || parsed.get("type").and_then(Value::as_str) != Some("reasoning.encrypted")
        || parsed
            .get("id")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        || parsed
            .get("data")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
    {
        return None;
    }
    Some(parsed)
}

fn fill_missing_reasoning_detail_fields(target: &mut Map<String, Value>, source: &Value) {
    if target.get("id").is_none_or(Value::is_null)
        && let Some(id) = source.get("id")
    {
        target.insert("id".into(), id.clone());
    }
    let format_empty = target
        .get("format")
        .is_none_or(|value| value.is_null() || value.as_str().is_some_and(str::is_empty));
    if format_empty
        && let Some(format) = source.get("format").and_then(Value::as_str)
        && !format.is_empty()
    {
        target.insert("format".into(), Value::String(format.to_owned()));
    }
    if target.get("index").is_none_or(Value::is_null)
        && let Some(index) = source.get("index")
    {
        target.insert("index".into(), index.clone());
    }
}

fn append_reasoning_detail(details: &mut Vec<Value>, detail: &Value) {
    if !is_openai_reasoning_detail(detail) {
        return;
    }
    let kind = detail
        .get("type")
        .and_then(Value::as_str)
        .expect("validated detail type");
    if matches!(kind, "reasoning.text" | "reasoning.summary") {
        let text_key = if kind == "reasoning.text" {
            "text"
        } else {
            "summary"
        };
        let text = detail
            .get(text_key)
            .and_then(Value::as_str)
            .expect("validated detail text");
        if let Some(last) = details.last_mut()
            && last.get("type").and_then(Value::as_str) == Some(kind)
            && let Some(object) = last.as_object_mut()
        {
            let prior = object
                .get(text_key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            object.insert(text_key.into(), Value::String(prior + text));
            let signature_empty = object
                .get("signature")
                .is_none_or(|value| value.is_null() || value.as_str().is_some_and(str::is_empty));
            if kind == "reasoning.text"
                && signature_empty
                && let Some(signature) = detail.get("signature").and_then(Value::as_str)
                && !signature.is_empty()
            {
                object.insert("signature".into(), Value::String(signature.to_owned()));
            }
            fill_missing_reasoning_detail_fields(object, detail);
            return;
        }
    }
    details.push(detail.clone());
}

/// Exact pi-ai usage split for OpenAI-compatible chunks, including the three
/// provider spellings of cache reads and the reasoning subset of output tokens.
pub fn parse_chunk_usage(raw: &Value, cost_rates: Option<&Value>) -> PiUsage {
    let prompt = raw
        .get("prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_read = raw
        .pointer("/prompt_tokens_details/cached_tokens")
        .and_then(Value::as_u64)
        .or_else(|| raw.get("prompt_cache_hit_tokens").and_then(Value::as_u64))
        .or_else(|| raw.get("cached_tokens").and_then(Value::as_u64))
        .unwrap_or(0);
    let cache_write = raw
        .pointer("/prompt_tokens_details/cache_write_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let input = prompt
        .saturating_sub(cache_read)
        .saturating_sub(cache_write);
    let output = raw
        .get("completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let reasoning = Some(
        raw.pointer("/completion_tokens_details/reasoning_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    );
    let mut cost = PiCost::zero();
    if let Some(model_cost) = cost_rates {
        let input_tokens = input + cache_read + cache_write;
        let mut rates = model_cost;
        let mut matched_threshold = -1.0;
        if let Some(tiers) = model_cost.get("tiers").and_then(Value::as_array) {
            for tier in tiers {
                let threshold = tier
                    .get("inputTokensAbove")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                if input_tokens as f64 > threshold && threshold > matched_threshold {
                    rates = tier;
                    matched_threshold = threshold;
                }
            }
        }
        let rate = |key: &str| rates.get(key).and_then(Value::as_f64).unwrap_or(0.0) / 1_000_000.0;
        let long_write = 0;
        let short_write = cache_write;
        cost.input = rate("input") * input as f64;
        cost.output = rate("output") * output as f64;
        cost.cache_read = rate("cacheRead") * cache_read as f64;
        cost.cache_write =
            rate("cacheWrite") * short_write as f64 + (rate("input") * 2.0) * long_write as f64;
        cost.total = Some(cost.input + cost.output + cost.cache_read + cost.cache_write);
    }
    PiUsage {
        input,
        output,
        cache_read,
        cache_write,
        cache_write_1h: None,
        reasoning,
        total_tokens: input + output + cache_read + cache_write,
        cost,
    }
}

fn map_openai_stop_reason(reason: &str) -> (&'static str, Option<String>) {
    match reason {
        "stop" | "end" => ("stop", None),
        "length" => ("length", None),
        "function_call" | "tool_calls" => ("toolUse", None),
        "content_filter" => (
            "error",
            Some("Provider finish_reason: content_filter".into()),
        ),
        "network_error" => (
            "error",
            Some("Provider finish_reason: network_error".into()),
        ),
        other => ("error", Some(format!("Provider finish_reason: {other}"))),
    }
}

pub(super) fn text_of_content(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            .map(|part| part.get("text").and_then(Value::as_str).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn image_wire_part(part: &Value) -> Value {
    let field = |name: &str| part.get(name).and_then(Value::as_str);
    let media_type = field("mimeType").unwrap_or("application/octet-stream");
    let data = field("data").unwrap_or_default();
    json!({"type":"image_url","image_url":{"url":format!("data:{media_type};base64,{data}")}})
}

fn user_wire_content(content: &Value) -> Value {
    match content {
        Value::String(_) => content.clone(),
        Value::Array(parts) => Value::Array(parts.iter().filter_map(|part| {
            match part.get("type").and_then(Value::as_str) {
                Some("text") => part.get("text").and_then(Value::as_str).filter(|text| !text.is_empty())
                    .map(|text| json!({"type":"text","text":text})),
                Some("image") => Some(image_wire_part(part)),
                _ => None,
            }
        }).collect()),
        _ => Value::Array(Vec::new()),
    }
}

pub(super) fn tool_name(tool: &Value) -> Option<&str> {
    tool.get("name").and_then(Value::as_str)
}

fn initial_system_message(context: &PiContext) -> Option<PiMessage> {
    let has_prompt = context
        .system_prompt
        .as_deref()
        .is_some_and(|prompt| !prompt.is_empty());
    let tools = context.tools.clone().unwrap_or_default();
    if !has_prompt && tools.is_empty() {
        return None;
    }
    Some(PiMessage::System {
        content: Value::String(context.system_prompt.clone().unwrap_or_default()),
        tools_added: (!tools.is_empty()).then_some(tools),
        tools_removed: None,
        timestamp: 0.0,
    })
}

/// Fold the request-level prompt and declarations into pi-ai's leading system
/// message. The clones stay request-local and are dropped with the prepared
/// transcript; there is no cross-request tool-definition cache.
fn normalize_context_messages(context: &PiContext) -> Vec<PiMessage> {
    let mut messages = Vec::with_capacity(context.messages.len() + 1);
    if let Some(initial) = initial_system_message(context) {
        messages.push(initial);
    }
    messages.extend(context.messages.iter().cloned());
    messages
}

pub(super) fn current_tools(messages: &[PiMessage]) -> Vec<Value> {
    let mut order = Vec::<String>::new();
    let mut values = BTreeMap::<String, Value>::new();
    for message in messages {
        let PiMessage::System {
            tools_added,
            tools_removed,
            ..
        } = message
        else {
            continue;
        };
        for tool in tools_removed.iter().flatten() {
            if let Some(name) = tool_name(tool) {
                values.remove(name);
                order.retain(|existing| existing != name);
            }
        }
        for tool in tools_added.iter().flatten() {
            let Some(name) = tool_name(tool) else {
                continue;
            };
            if !values.contains_key(name) {
                order.push(name.to_owned());
            }
            values.insert(name.to_owned(), tool.clone());
        }
    }
    order
        .into_iter()
        .filter_map(|name| values.get(&name).cloned())
        .collect()
}

fn collapse_system_messages(messages: &[PiMessage]) -> Vec<PiMessage> {
    let mut prompt = Vec::new();
    for message in messages {
        if let PiMessage::System { content, .. } = message {
            let text = text_of_content(content);
            if !text.is_empty() {
                prompt.push(text);
            }
        }
    }
    let tools = current_tools(messages);
    let head = if prompt.is_empty() && tools.is_empty() {
        None
    } else {
        Some(PiMessage::System {
            content: Value::String(prompt.join("\n\n")),
            tools_added: (!tools.is_empty()).then_some(tools),
            tools_removed: None,
            timestamp: 0.0,
        })
    };
    let capacity = messages.len() + usize::from(head.is_some());
    let mut collapsed = Vec::with_capacity(capacity);
    if let Some(head) = head {
        collapsed.push(head);
    }
    collapsed.extend(
        messages
            .iter()
            .filter(|message| !matches!(message, PiMessage::System { .. }))
            .cloned(),
    );
    collapsed
}

pub(super) fn resolve_transcript_messages(context: &PiContext, supports_mid_convo: bool) -> Vec<PiMessage> {
    let normalized = normalize_context_messages(context);
    if supports_mid_convo {
        normalized
    } else {
        collapse_system_messages(&normalized)
    }
}

fn has_non_additive_tool_changes(messages: &[PiMessage]) -> bool {
    let mut declared = HashSet::new();
    for message in messages {
        let PiMessage::System {
            tools_added,
            tools_removed,
            ..
        } = message
        else {
            continue;
        };
        if tools_removed
            .as_ref()
            .is_some_and(|tools| !tools.is_empty())
        {
            return true;
        }
        for tool in tools_added.iter().flatten() {
            if let Some(name) = tool_name(tool)
                && !declared.insert(name.to_owned())
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn initial_tools(messages: &[PiMessage]) -> Vec<Value> {
    match messages.first() {
        Some(PiMessage::System {
            tools_added: Some(tools),
            ..
        }) => tools.clone(),
        _ => Vec::new(),
    }
}

struct PreparedOpenAiTranscript {
    messages: Vec<PiMessage>,
    request_tools: Vec<Value>,
    anchors_additions: bool,
}

fn prepare_openai_transcript(
    context: &PiContext,
    compat: &OpenAiCompat,
) -> PreparedOpenAiTranscript {
    let messages = resolve_transcript_messages(context, compat.supports_mid_convo_system_messages);
    let anchors_additions = compat.supports_mid_convo_system_messages
        && compat.supports_mid_convo_tool_additions
        && !has_non_additive_tool_changes(&messages);
    let request_tools = if anchors_additions {
        initial_tools(&messages)
    } else {
        current_tools(&messages)
    };
    PreparedOpenAiTranscript {
        messages,
        request_tools,
        anchors_additions,
    }
}

fn convert_tools(tools: &[Value], compat: &OpenAiCompat) -> Vec<Value> {
    tools
        .iter()
        .map(|tool| {
            let mut function = Map::new();
            if let Some(name) = tool.get("name") {
                function.insert("name".into(), name.clone());
            }
            if let Some(description) = tool.get("description") {
                function.insert("description".into(), description.clone());
            }
            if let Some(parameters) = tool.get("parameters") {
                function.insert("parameters".into(), parameters.clone());
            }
            if compat.supports_strict_mode {
                function.insert("strict".into(), Value::Bool(false));
            }
            let mut wire = Map::new();
            wire.insert("type".into(), Value::String("function".into()));
            wire.insert("function".into(), Value::Object(function));
            Value::Object(wire)
        })
        .collect()
}

fn has_tool_history(messages: &[PiMessage]) -> bool {
    messages.iter().any(|message| match message {
        PiMessage::ToolResult { .. } => true,
        PiMessage::Assistant(assistant) => assistant
            .content
            .iter()
            .any(|block| matches!(block, PiAssistantContent::ToolCall { .. })),
        _ => false,
    })
}

fn openai_messages_from_transcript(
    transcript: &PreparedOpenAiTranscript,
    model: &PiAiModel,
    compat: &OpenAiCompat,
) -> Vec<Value> {
    let instruction_role = if model.reasoning && compat.supports_developer_role {
        "developer"
    } else {
        "system"
    };
    let accepts_images = model
        .input
        .contains(&dsh_llm_llm::units::u085a::ModelModality::Image);
    let bridge = || json!({"role":"assistant","content":"I have processed the tool results."});
    let mut out = Vec::new();
    // A tool message carries text only, so the images of consecutive results
    // follow them in one user message.
    let mut result_images = Vec::new();
    let mut after_results = false;
    for (index, message) in transcript.messages.iter().enumerate() {
        if compat.requires_assistant_after_tool_result
            && after_results
            && matches!(message, PiMessage::User { .. })
        {
            out.push(bridge());
        }
        after_results = false;
        match message {
            PiMessage::System {
                content,
                tools_added,
                ..
            } => {
                let added_tools = if index > 0 && transcript.anchors_additions {
                    tools_added.clone().unwrap_or_default()
                } else {
                    Vec::new()
                };
                if !added_tools.is_empty() {
                    out.push(json!({
                        "role":"system",
                        "tools": convert_tools(&added_tools, compat),
                    }));
                }
                let text = text_of_content(content);
                if !text.is_empty() {
                    out.push(json!({"role":instruction_role,"content":text}));
                }
            }
            PiMessage::User { content, .. } => {
                let wire = user_wire_content(content);
                let nonempty = wire.as_str().is_some_and(|text| !text.is_empty())
                    || wire.as_array().is_some_and(|parts| !parts.is_empty());
                if nonempty {
                    out.push(json!({"role":"user","content":wire}));
                }
            }
            PiMessage::Assistant(assistant) => {
                let text = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        PiAssistantContent::Text { text, .. } if !text.trim().is_empty() => {
                            Some(text.as_str())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("");
                let reasoning_text = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        PiAssistantContent::Thinking { thinking, .. }
                            if !thinking.trim().is_empty() =>
                        {
                            Some(thinking.as_str())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let signed_reasoning_details =
                    assistant.content.iter().find_map(|block| match block {
                        PiAssistantContent::Thinking {
                            thinking_signature, ..
                        } => parse_openai_reasoning_details(thinking_signature.as_ref()),
                        _ => None,
                    });
                let legacy_reasoning_details = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        PiAssistantContent::ToolCall {
                            thought_signature, ..
                        } => parse_legacy_encrypted_reasoning_detail(thought_signature.as_ref()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let preserved_reasoning_details = signed_reasoning_details.or_else(|| {
                    (!legacy_reasoning_details.is_empty()).then_some(legacy_reasoning_details)
                });
                let first_reasoning_signature = assistant
                    .content
                    .iter()
                    .find_map(|block| match block {
                        PiAssistantContent::Thinking {
                            thinking,
                            thinking_signature,
                            ..
                        } if !thinking.trim().is_empty() => {
                            Some(thinking_signature.as_ref().cloned())
                        }
                        _ => None,
                    })
                    .flatten();
                let reasoning_field = first_reasoning_signature.and_then(|stored| {
                    let signature = if model.provider == "opencode-go" && stored == "reasoning" {
                        "reasoning_content"
                    } else {
                        stored.as_str()
                    };
                    matches!(
                        signature,
                        "reasoning" | "reasoning_content" | "reasoning_text"
                    )
                    .then(|| signature.to_owned())
                });
                let tool_calls = assistant.content.iter().filter_map(|block| match block {
                    PiAssistantContent::ToolCall {
                        id,
                        name,
                        arguments,
                        thought_signature,
                        ..
                    } => {
                        let mut call = json!({
                            "id":id,"type":"function","function":{"name":name,"arguments":serde_json::to_string(arguments).unwrap_or_else(|_| "{}".into())}
                        });
                        let gemini_signature = thought_signature
                            .as_ref()
                            .filter(|signature| !signature.is_empty())
                            .filter(|signature| {
                                parse_legacy_encrypted_reasoning_detail(Some(signature)).is_none()
                            });
                        if let Some(signature) = gemini_signature {
                            call["extra_content"] = json!({"google":{"thought_signature":signature}});
                        }
                        Some(call)
                    }
                    _ => None,
                }).collect::<Vec<_>>();
                if text.is_empty() && tool_calls.is_empty() {
                    continue;
                }
                let content = if !text.is_empty() || compat.requires_non_null_assistant_content {
                    Value::String(text)
                } else {
                    Value::Null
                };
                let mut wire = json!({"role":"assistant","content":content});
                if !tool_calls.is_empty() {
                    wire["tool_calls"] = Value::Array(tool_calls);
                }
                if !reasoning_text.is_empty()
                    && preserved_reasoning_details.is_none()
                    && let Some(field) = reasoning_field
                {
                    wire[field] = Value::String(reasoning_text);
                }
                if let Some(details) = preserved_reasoning_details {
                    wire["reasoning_details"] = Value::Array(details);
                }
                if compat.requires_reasoning_content_on_assistant_messages
                    && model.reasoning
                    && wire.get("reasoning_content").is_none()
                {
                    wire["reasoning_content"] = Value::String(String::new());
                }
                out.push(wire);
            }
            PiMessage::ToolResult {
                tool_call_id,
                tool_name,
                content,
                ..
            } => {
                let is_image = |part: &Value| part.get("type").and_then(Value::as_str) == Some("image");
                let mut images = content.iter().filter(|part| is_image(part)).peekable();
                let text = content
                    .iter()
                    .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                let text = if !text.trim().is_empty() {
                    text
                } else if images.peek().is_some() {
                    "(see attached image)".into()
                } else {
                    "(no tool output)".into()
                };
                let mut wire = json!({"role":"tool","content":text,"tool_call_id":tool_call_id});
                if compat.requires_tool_result_name && !tool_name.is_empty() {
                    wire["name"] = Value::String(tool_name.clone());
                }
                out.push(wire);
                if accepts_images {
                    result_images.extend(images.map(image_wire_part));
                }
                let more = matches!(
                    transcript.messages.get(index + 1),
                    Some(PiMessage::ToolResult { .. })
                );
                if more {
                    continue;
                }
                after_results = result_images.is_empty();
                if !after_results {
                    if compat.requires_assistant_after_tool_result {
                        out.push(bridge());
                    }
                    let mut parts =
                        vec![json!({"type":"text","text":"Attached image(s) from tool result:"})];
                    parts.append(&mut result_images);
                    out.push(json!({"role":"user","content":parts}));
                }
            }
        }
    }
    out
}

/// Request body construction for the OpenAI-compatible subset pi-ai can send
/// without provider-specific grammar or chat-template extensions. Compatibility
/// flags remain model-controlled; absent flags use pi-ai's endpoint detection.
pub fn openai_request_body(
    model: &PiAiModel,
    context: &PrefixBoundContext,
    options: &PiAiStreamOptions,
) -> Value {
    let compat = openai_compat(model);
    let transcript = prepare_openai_transcript(&context.context, &compat);
    let messages = openai_messages_from_transcript(&transcript, model, &compat);
    let mut body = json!({"model":model.id,"messages":messages,"stream":true});
    if compat.supports_usage_in_streaming {
        body["stream_options"] = json!({"include_usage":true});
    }
    if compat.supports_store {
        body["store"] = Value::Bool(false);
    }
    if let Some(max_tokens) = options
        .max_tokens
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        body[compat.max_tokens_field] = json!(max_tokens as u64);
    }
    if let Some(temperature) = options.temperature.filter(|value| value.is_finite()) {
        body["temperature"] = json!(temperature);
    }
    if !transcript.request_tools.is_empty() {
        body["tools"] = Value::Array(convert_tools(&transcript.request_tools, &compat));
    } else if compat.requires_tools_with_tool_history && has_tool_history(&transcript.messages) {
        body["tools"] = Value::Array(Vec::new());
    }
    if compat.prompt_cache_key_always
        && options.cache_retention.as_deref() != Some("none")
        && let Some(session) = options.session_id.as_deref()
    {
        // OpenAI takes at most 64 characters.
        body["prompt_cache_key"] = Value::String(session.chars().take(64).collect());
    }
    apply_reasoning_fields(&mut body, model, &compat, options);
    // Last, so model sampling parameters override named request fields.
    let level = options.reasoning.as_deref().unwrap_or("off");
    for (key, value) in super::simple_options::resolve_sampling_params(model, level)
        .into_iter()
        .flatten()
    {
        body[key] = value;
    }
    body
}

/// pi-ai `thinkingLevelMap[level]`: `None` when absent, `Some(Null)` when the
/// map pins the level unsupported.
fn mapped_level<'a>(model: &'a PiAiModel, level: &str) -> Option<&'a Value> {
    model.thinking_level_map().and_then(|map| map.get(level))
}

/// pi-ai `thinkingLevelMap[level] ?? level`.
fn mapped_or_level(model: &PiAiModel, level: &str) -> Value {
    match mapped_level(model, level) {
        Some(value) if !value.is_null() => value.clone(),
        _ => Value::String(level.to_owned()),
    }
}

/// pi-ai `mapped === undefined ? level : mapped`, kept only when a string: an
/// explicit `null` mapping omits the field.
fn mapped_string(level: Option<&str>, mapped: Option<&Value>) -> Option<Value> {
    match mapped {
        None => level.map(|level| Value::String(level.to_owned())),
        Some(value @ Value::String(_)) => Some(value.clone()),
        Some(_) => None,
    }
}

/// Whether `thinkingLevelMap.off !== null`: an absent map or key still counts.
fn off_not_null(model: &PiAiModel) -> bool {
    !matches!(mapped_level(model, "off"), Some(Value::Null))
}

/// pi-ai `thinkingLevelMap.off ?? "none"`.
fn off_or_none(model: &PiAiModel) -> Value {
    match mapped_level(model, "off") {
        Some(value) if !value.is_null() => value.clone(),
        _ => Value::String("none".into()),
    }
}

/// A JavaScript number the way `JSON.stringify` prints it: integral values
/// without a fraction.
fn js_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn js_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// pi-ai `resolveThinkingTokenBudgetField`.
fn thinking_token_budget_field(compat: &OpenAiCompat) -> Option<&str> {
    compat
        .thinking_token_budget_field
        .as_deref()
        .filter(|field| !field.is_empty())
        .or(compat.supports_thinking_token_budget.then_some("thinking_token_budget"))
}

/// pi-ai `resolveClampedThinkingBudget`: the level's budget capped to leave
/// answer room under the request's output ceiling, omitted when not positive.
fn clamped_thinking_budget(model: &PiAiModel, options: &PiAiStreamOptions, body: &Value) -> Option<f64> {
    let effort = options.reasoning.as_deref()?;
    if !model.reasoning {
        return None;
    }
    let ceiling = body
        .get("max_tokens")
        .and_then(Value::as_f64)
        .or_else(|| body.get("max_completion_tokens").and_then(Value::as_f64))
        .or(model.max_tokens)?;
    let budget = super::simple_options::thinking_budget_for_level(
        effort,
        options.thinking_budgets.as_ref(),
    )?;
    let budget = super::simple_options::clamp_thinking_budget_to_answer_room(budget, ceiling);
    (budget > 0.0).then_some(budget)
}

/// pi-ai `resolveChatTemplateKwargValue`.
fn chat_template_value(
    model: &PiAiModel,
    options: &PiAiStreamOptions,
    value: &Value,
    budget: Option<f64>,
) -> Option<Value> {
    let (Value::Object(_) | Value::Array(_)) = value else {
        return Some(value.clone());
    };
    let effort = options.reasoning.as_deref();
    if effort.is_none() && js_truthy(value.get("omitWhenOff")) {
        return None;
    }
    match value.get("$var").and_then(Value::as_str) {
        Some("thinking.enabled") => return Some(Value::Bool(effort.is_some())),
        Some("thinking.budget") => return budget.map(js_number),
        _ => {}
    }
    let mapped = mapped_level(model, effort.unwrap_or("off"));
    mapped_string(effort, mapped)
}

/// pi-ai `buildChatTemplateValues`: resolved entries, or `None` when none remain.
fn chat_template_values(
    model: &PiAiModel,
    options: &PiAiStreamOptions,
    values: &Map<String, Value>,
    budget: Option<f64>,
) -> Option<Value> {
    let resolved = values
        .iter()
        .filter_map(|(key, value)| {
            chat_template_value(model, options, value, budget).map(|value| (key.clone(), value))
        })
        .collect::<Map<_, _>>();
    (!resolved.is_empty()).then_some(Value::Object(resolved))
}

/// pi-ai `buildParams` reasoning dispatch: one branch per `thinkingFormat`,
/// then the generic OpenAI `reasoning_effort`, then the budget field, which is
/// independent of the format.
fn apply_reasoning_fields(
    body: &mut Value,
    model: &PiAiModel,
    compat: &OpenAiCompat,
    options: &PiAiStreamOptions,
) {
    let effort = options.reasoning.as_deref();
    let budget_field = thinking_token_budget_field(compat);
    let budget = clamped_thinking_budget(model, options, body);
    let format = compat.thinking_format.as_str();
    if !model.reasoning {
        // Every branch below requires a reasoning model; only the budget
        // field remains, and it also requires one.
    } else if format == "zai" {
        body["thinking"] = match effort {
            Some(_) => json!({"type":"enabled","clear_thinking":false}),
            None => json!({"type":"disabled"}),
        };
        if let Some(effort) = effort.filter(|_| compat.supports_reasoning_effort)
            && let Some(value) = mapped_string(Some(effort), mapped_level(model, effort))
        {
            body["reasoning_effort"] = value;
        }
    } else if format == "qwen" {
        body["enable_thinking"] = Value::Bool(effort.is_some());
        if let Some(effort) = effort.filter(|_| compat.supports_reasoning_effort)
            && let value @ Value::String(_) = mapped_or_level(model, effort)
        {
            body["reasoning_effort"] = value;
        }
    } else if format == "qwen-chat-template" {
        body["chat_template_kwargs"] =
            json!({"enable_thinking": effort.is_some(), "preserve_thinking": true});
    } else if format == "chat-template" {
        if let Some(values) =
            chat_template_values(model, options, &compat.chat_template_kwargs, budget)
        {
            body["chat_template_kwargs"] = values;
        }
    } else if format == "baseten" {
        if let Some(values) =
            chat_template_values(model, options, &compat.chat_template_args, budget)
        {
            body["chat_template_args"] = values;
        }
        if compat.supports_reasoning_effort
            && let Some(value) =
                mapped_string(effort, mapped_level(model, effort.unwrap_or("off")))
        {
            body["reasoning_effort"] = value;
        }
    } else if format == "deepseek" {
        if effort.is_some() {
            body["thinking"] = json!({"type":"enabled"});
        } else if off_not_null(model) {
            body["thinking"] = json!({"type":"disabled"});
        }
        if let Some(effort) = effort.filter(|_| compat.supports_reasoning_effort) {
            body["reasoning_effort"] = mapped_or_level(model, effort);
        }
    } else if format == "openrouter" {
        if let Some(effort) = effort {
            body["reasoning"] = json!({"effort": mapped_or_level(model, effort)});
        } else if off_not_null(model) {
            body["reasoning"] = json!({"effort": off_or_none(model)});
        }
    } else if format == "together" {
        body["reasoning"] = json!({"enabled": effort.is_some()});
        if let Some(effort) = effort.filter(|_| compat.supports_reasoning_effort) {
            body["reasoning_effort"] = mapped_or_level(model, effort);
        }
    } else if format == "string-thinking" {
        if let Some(effort) = effort {
            body["thinking"] = mapped_or_level(model, effort);
        } else if off_not_null(model) {
            body["thinking"] = off_or_none(model);
        }
    } else if compat.supports_reasoning_effort {
        // OpenAI-style `reasoning_effort`; Off sends the map's `off` string.
        match effort {
            Some(effort) => body["reasoning_effort"] = mapped_or_level(model, effort),
            None => {
                if let Some(off @ Value::String(_)) = mapped_level(model, "off") {
                    body["reasoning_effort"] = off.clone();
                }
            }
        }
    }
    if let (Some(field), Some(budget)) = (budget_field, budget) {
        body[field] = js_number(budget);
    }
}

/// Compose the OpenAI SDK/pi-ai terminal error string for one non-2xx body.
/// The oracle keeps the provider's structured body in the user-visible text,
/// truncated at 4000 characters, rather than reqwest's canonical reason phrase.
fn format_openai_http_error(status: u16, body: &str) -> String {
    const MAX_PROVIDER_ERROR_BODY_CHARS: usize = 4000;
    let raw = body.trim();
    let parsed = serde_json::from_str::<Value>(raw).ok();
    let error_value = parsed.as_ref().and_then(|value| {
        if let Some(object) = value.as_object() {
            match object.get("error") {
                None => Some(Value::Object(object.clone())),
                Some(error) if error.is_null() => Some(Value::Object(object.clone())),
                Some(error) => Some(error.clone()),
            }
        } else {
            None
        }
    });
    let sdk_detail = error_value.as_ref().and_then(|error| {
        if let Some(message) = error.get("message") {
            if message.as_str().is_some_and(|message| !message.is_empty()) {
                return message.as_str().map(str::to_owned);
            }
        }
        (!error.is_null()).then(|| serde_json::to_string(error).unwrap_or_default())
    });
    let fallback = if parsed.is_some() {
        None
    } else {
        (!raw.is_empty()).then(|| raw.to_owned())
    };
    let detail = sdk_detail.or(fallback);
    let sdk_message = detail.map_or_else(
        || format!("{status} status code (no body)"),
        |detail| format!("{status} {detail}"),
    );
    let Some(error) = error_value
        .as_ref()
        .filter(|error| error.as_object().is_some_and(|object| !object.is_empty()))
    else {
        return sdk_message;
    };
    let mut serialized = serde_json::to_string(error).unwrap_or_default();
    if serialized.chars().count() > MAX_PROVIDER_ERROR_BODY_CHARS {
        let omitted = serialized.chars().count() - MAX_PROVIDER_ERROR_BODY_CHARS;
        serialized = serialized
            .chars()
            .take(MAX_PROVIDER_ERROR_BODY_CHARS)
            .collect();
        serialized.push_str(&format!("... [truncated {omitted} chars]"));
    }
    if sdk_message.contains(&serialized) {
        sdk_message
    } else {
        format!("{status}: {serialized}")
    }
}

pub(super) async fn bounded_error_body(response: reqwest::Response) -> String {
    const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;
    let mut bytes = response.bytes_stream();
    let mut body = Vec::new();
    while let Some(item) = bytes.next().await {
        match item {
            Ok(chunk) => {
                let remaining = MAX_ERROR_BODY_BYTES.saturating_sub(body.len());
                if remaining == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
                if body.len() >= MAX_ERROR_BODY_BYTES {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&body).into_owned()
}

/// Words a failed connection so that it classifies as `TIMEOUT` or `TRANSPORT`.
/// reqwest names only the stage that failed and keeps the reason in its sources.
pub(super) fn transport_message(prefix: &str, error: reqwest::Error) -> String {
    let kind = if error.is_timeout() {
        "timed out"
    } else {
        "connection error"
    };
    let error = error.without_url();
    let mut cause: &dyn std::error::Error = &error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    format!("{prefix}: {kind}: {cause}")
}

pub(super) fn finish_error_chunk(message: impl Into<String>, code: &str) -> StreamChunk {
    StreamChunk::Finish {
        reason: FinishReason::Error {
            failure: LlmFailure::new(message, code),
        },
        replay_state: None,
    }
}

fn error_status_code(status: u16) -> &'static str {
    match status {
        401 | 403 => "AUTH",
        429 => "RATE_LIMIT",
        400 | 413 => "INVALID_REQUEST",
        500..=599 => "SERVER",
        _ => "TRANSPORT",
    }
}

/// Native runtime for pi-ai's OpenAI Chat Completions protocol.
///
/// Other pi-ai protocols fail loud instead of being silently misserialized;
/// catalog providers that use those protocols remain outside this runtime's
/// coverage until their protocol units exist.
pub struct NativeOpenAiPiAiRuntime {
    client: reqwest::Client,
    user_agent: String,
    auth: PiAiAuthResolver,
}

impl NativeOpenAiPiAiRuntime {
    pub fn with_auth(auth: PiAiAuthResolver) -> Self {
        Self {
            client: reqwest::Client::new(),
            user_agent: dsh_llm_llm::units::u085a::harness_user_agent(),
            auth,
        }
    }
}

impl Default for NativeOpenAiPiAiRuntime {
    fn default() -> Self {
        Self {
            client: reqwest::Client::new(),
            user_agent: dsh_llm_llm::units::u085a::harness_user_agent(),
            auth: PiAiAuthResolver::new(
                crate::units::u084a::auth::PiAiCredentialStore::new(None),
                crate::units::u084a::auth::PiAiAuthContext::new(
                    None,
                    dsh_util_launch_environment::units::u078a::process_launch_environment_snapshot(
                    ),
                ),
            ),
        }
    }
}

fn has_authorization(headers: Option<&BTreeMap<String, String>>) -> bool {
    headers.is_some_and(|headers| {
        headers.keys().any(|name| {
            name.eq_ignore_ascii_case("authorization")
                || name.eq_ignore_ascii_case("cf-aig-authorization")
        })
    })
}

#[async_trait]
impl PiAiRuntime for NativeOpenAiPiAiRuntime {
    async fn stream_simple(
        &self,
        mut model: PiAiModel,
        context: PrefixBoundContext,
        mut stream_options: PiAiStreamOptions,
    ) -> Result<BoxStream<'static, StreamChunk>, LlmError> {
        let anthropic = model.api == anthropic_messages::API;
        if !anthropic && model.api != "openai-completions" || anthropic && model.provider == "github-copilot" {
            return Err(LlmError::new(
                format!(
                    "pi-ai protocol \"{}\" has no Rust streaming implementation for provider \"{}\"",
                    model.api, model.provider
                ),
                "UNSUPPORTED_PROTOCOL",
            ));
        }
        let resolution = self
            .auth
            .resolve(
                &model,
                stream_options.api_key.as_deref(),
                stream_options.signal.as_ref(),
            )
            .await?;
        let Some(auth) = resolution else {
            return Err(LlmError::new(
                format!("Provider is not configured: {}", model.provider),
                "MISSING_CREDENTIAL",
            ));
        };
        if let Some(base_url) = auth.base_url {
            model.base_url = Some(base_url);
        }
        stream_options.api_key = auth.api_key;
        if !auth.headers.is_empty() {
            let mut headers = auth.headers;
            if let Some(request_headers) = stream_options.headers.take() {
                headers.extend(request_headers);
            }
            stream_options.headers = Some(headers);
        }
        let base_url = model.base_url.clone().ok_or_else(|| {
            LlmError::new(
                format!("pi-ai model \"{}\" has no baseUrl", model.id),
                "INVALID_CONFIG",
            )
        })?;
        if anthropic {
            let sign_in = crate::units::u084b::login::is_claude_sign_in;
            if stream_options.api_key.as_deref().is_some_and(sign_in)
                || stream_options.headers.iter().flatten().any(|(_, value)| sign_in(value))
            {
                return Err(LlmError::new("Claude sign-in tokens are not supported here; use an API key", "UNSUPPORTED_PROTOCOL"));
            }
            if stream_options.api_key.is_none() && !anthropic_messages::has_own_auth(&stream_options) {
                return Err(LlmError::new(format!("No API key for provider: {}", model.provider), "MISSING_CREDENTIAL"));
            }
            return anthropic_messages::stream_messages(
                &self.client,
                &self.user_agent,
                &base_url,
                &model,
                &context,
                stream_options,
            );
        }
        stream_options.max_tokens = super::simple_options::resolve_max_tokens(
            &model,
            &context.context,
            stream_options.max_tokens,
        );
        if stream_options.api_key.is_none() && !has_authorization(stream_options.headers.as_ref()) {
            return Err(LlmError::new(
                format!("No API key for provider: {}", model.provider),
                "MISSING_CREDENTIAL",
            ));
        }
        let client = self.client.clone();
        let user_agent = self.user_agent.clone();
        let cancellation = stream_options.signal.clone();
        let stream = stream! {
            let mut assembler = OpenAiCompletionsAssembler::new(
                &model,
                cancellation.clone(),
                Some(model.id.clone()),
                context.digest.clone(),
            );
            let body = openai_request_body(&model, &context, &stream_options);
            let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
            let mut request = client.post(url)
                .header(reqwest::header::USER_AGENT, user_agent)
                .header(reqwest::header::ACCEPT, "text/event-stream")
                .json(&body);
            if let Some(timeout) = stream_options.timeout_ms.filter(|timeout| timeout.is_finite() && *timeout > 0.0) {
                request = request.timeout(Duration::from_secs_f64(timeout / 1000.0));
            }
            if let Some(headers) = &stream_options.headers {
                for (name, value) in headers {
                    request = request.header(name.as_str(), value.as_str());
                }
            }
            if !has_authorization(stream_options.headers.as_ref())
                && let Some(key) = &stream_options.api_key
            {
                request = request.bearer_auth(key);
            }
            if let Some(model_headers) = model.extra.get("headers").and_then(Value::as_object) {
                for (name, value) in model_headers {
                    if let Some(value) = value.as_str() {
                        request = request.header(name.as_str(), value);
                    }
                }
            }
            // The request carries its own text from here on.
            drop((context, body));
            let response = if let Some(token) = cancellation.clone() {
                tokio::select! {
                    _ = token.cancelled() => {
                        match assembler.finish_error("Request was aborted", true) {
                            Ok(chunks) => for chunk in chunks { yield chunk; },
                            Err(error) => yield finish_error_chunk(error.failure.message, "ABORTED"),
                        }
                        return;
                    }
                    response = send_model_request(request) => response,
                }
            } else {
                send_model_request(request).await
            };
            let response = match response {
                Ok(response) => response,
                Err(error) => {
                    let aborted = cancellation.as_ref().is_some_and(CancellationToken::is_cancelled);
                    let message = if aborted {
                        "Request was aborted".into()
                    } else {
                        match error {
                            ModelSendError::Native(error) => transport_message("pi-ai request failed", error),
                            ModelSendError::Bridged(message) => format!("pi-ai request failed: {message}"),
                        }
                    };
                    match assembler.finish_error(message, aborted) {
                        Ok(chunks) => for chunk in chunks { yield chunk; },
                        Err(error) => yield finish_error_chunk(error.failure.message, &error.failure.code),
                    }
                    return;
                }
            };
            if !response.status().is_success() {
                let status = response.status();
                let body = if let Some(token) = cancellation.clone() {
                    tokio::select! {
                        body = bounded_error_body(response) => Some(body),
                        _ = token.cancelled() => None,
                    }
                } else {
                    Some(bounded_error_body(response).await)
                };
                let Some(body) = body else {
                    match assembler.finish_error("Request was aborted", true) {
                        Ok(chunks) => for chunk in chunks { yield chunk; },
                        Err(error) => yield finish_error_chunk(error.failure.message, "ABORTED"),
                    }
                    return;
                };
                let message = format_openai_http_error(status.as_u16(), &body);
                match assembler.finish_error(message, false) {
                    Ok(chunks) => for chunk in chunks { yield chunk; },
                    Err(_) => yield finish_error_chunk(format!("pi-ai request failed with HTTP {status}"), error_status_code(status.as_u16())),
                }
                return;
            }
            match assembler.start() {
                Ok(chunks) => for chunk in chunks { yield chunk; },
                Err(error) => {
                    yield finish_error_chunk(error.failure.message, &error.failure.code);
                    return;
                }
            }
            let mut decoder = OpenAiSseDecoder::default();
            let mut bytes = response.bytes_stream();
            let idle_ms = stream_options.stream_idle_timeout_ms;
            let idle = (idle_ms.is_finite() && idle_ms > 0.0).then(|| Duration::from_secs_f64(idle_ms / 1000.0));
            loop {
                if cancellation.as_ref().is_some_and(CancellationToken::is_cancelled) {
                    match assembler.finish_error("Request was aborted", true) {
                        Ok(chunks) => for chunk in chunks { yield chunk; },
                        Err(error) => yield finish_error_chunk(error.failure.message, "ABORTED"),
                    }
                    return;
                }
                let next = bytes.next();
                enum NextItem {
                    Item(Result<bytes::Bytes, reqwest::Error>),
                    EndOfStream,
                    IdleExpired,
                    Cancelled,
                }
                let item = match (idle, cancellation.clone()) {
                    (Some(idle), Some(token)) => tokio::select! {
                        _ = token.cancelled() => NextItem::Cancelled,
                        item = tokio::time::timeout(idle, next) => match item {
                            Ok(Some(item)) => NextItem::Item(item),
                            Ok(None) => NextItem::EndOfStream,
                            Err(_) => NextItem::IdleExpired,
                        },
                    },
                    (Some(idle), None) => match tokio::time::timeout(idle, next).await {
                        Ok(Some(item)) => NextItem::Item(item),
                        Ok(None) => NextItem::EndOfStream,
                        Err(_) => NextItem::IdleExpired,
                    },
                    (None, Some(token)) => tokio::select! {
                        _ = token.cancelled() => NextItem::Cancelled,
                        item = next => match item {
                            Some(item) => NextItem::Item(item),
                            None => NextItem::EndOfStream,
                        },
                    },
                    (None, None) => match next.await {
                        Some(item) => NextItem::Item(item),
                        None => NextItem::EndOfStream,
                    },
                };
                if matches!(item, NextItem::IdleExpired | NextItem::Cancelled) {
                    let idle_expired = matches!(item, NextItem::IdleExpired);
                    let message = if idle_expired {
                        format!("pi-ai stream idle timeout after {idle_ms}ms")
                    } else {
                        "Request was aborted".into()
                    };
                    match assembler.finish_error(message, !idle_expired) {
                        Ok(chunks) => for chunk in chunks { yield chunk; },
                        Err(error) => yield finish_error_chunk(error.failure.message, &error.failure.code),
                    }
                    return;
                }
                if matches!(item, NextItem::EndOfStream) {
                    match decoder.finish() {
                        Ok(frames) => {
                            for frame in frames {
                                if frame == "[DONE]" {
                                    continue;
                                }
                                let value = match serde_json::from_str::<Value>(&frame) {
                                    Ok(value) => value,
                                    Err(error) => {
                                        match assembler.finish_error(format!("pi-ai stream returned malformed JSON: {error}"), false) {
                                            Ok(chunks) => for chunk in chunks { yield chunk; },
                                            Err(inner) => yield finish_error_chunk(inner.failure.message, &inner.failure.code),
                                        }
                                        return;
                                    }
                                };
                                match assembler.push_chunk(&value) {
                                    Ok(chunks) => for chunk in chunks { yield chunk; },
                                    Err(error) => {
                                        yield finish_error_chunk(error.failure.message, &error.failure.code);
                                        return;
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            match assembler.finish_error(error.failure.message, false) {
                                Ok(chunks) => for chunk in chunks { yield chunk; },
                                Err(inner) => yield finish_error_chunk(inner.failure.message, &inner.failure.code),
                            }
                            return;
                        }
                    }
                    match assembler.finish_success() {
                        Ok(chunks) => for chunk in chunks { yield chunk; },
                        Err(error) => yield finish_error_chunk(error.failure.message, &error.failure.code),
                    }
                    return;
                }
                let NextItem::Item(item) = item else { unreachable!() };
                match item {
                    Ok(bytes) => {
                        let frames = match decoder.push_bytes(&bytes) {
                            Ok(frames) => frames,
                            Err(error) => {
                                match assembler.finish_error(error.failure.message, false) {
                                    Ok(chunks) => for chunk in chunks { yield chunk; },
                                    Err(inner) => yield finish_error_chunk(inner.failure.message, &inner.failure.code),
                                }
                                return;
                            }
                        };
                        let mut terminal = false;
                        for frame in frames {
                            if frame == "[DONE]" {
                                terminal = true;
                                continue;
                            }
                            let value = match serde_json::from_str::<Value>(&frame) {
                                Ok(value) => value,
                                Err(error) => {
                                    match assembler.finish_error(format!("pi-ai stream returned malformed JSON: {error}"), false) {
                                        Ok(chunks) => for chunk in chunks { yield chunk; },
                                        Err(inner) => yield finish_error_chunk(inner.failure.message, &inner.failure.code),
                                    }
                                    return;
                                }
                            };
                            match assembler.push_chunk(&value) {
                                Ok(chunks) => for chunk in chunks { yield chunk; },
                                Err(error) => {
                                    yield finish_error_chunk(error.failure.message, &error.failure.code);
                                    return;
                                }
                            }
                        }
                        if terminal {
                            break;
                        }
                    }
                    Err(error) => {
                        let aborted = cancellation.as_ref().is_some_and(CancellationToken::is_cancelled);
                        let message = if aborted { "Request was aborted".into() } else { transport_message("pi-ai stream transport failed", error) };
                        match assembler.finish_error(message, aborted) {
                            Ok(chunks) => for chunk in chunks { yield chunk; },
                            Err(inner) => yield finish_error_chunk(inner.failure.message, &inner.failure.code),
                        }
                        return;
                    }
                }
            }
            match assembler.finish_success() {
                Ok(chunks) => for chunk in chunks { yield chunk; },
                Err(error) => yield finish_error_chunk(error.failure.message, &error.failure.code),
            }
        };
        Ok(Box::pin(stream))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio_util::sync::CancellationToken;

    use dsh_llm_llm::units::u085a::ContentBlock;

    use super::*;
    use crate::units::u084a::model::PiAiModel;

    fn model() -> PiAiModel {
        PiAiModel {
            id: "m".into(),
            name: "M".into(),
            api: "openai-completions".into(),
            base_url: Some("https://integrate.api.nvidia.com/v1".into()),
            provider: "nvidia".into(),
            reasoning: true,
            input: vec![],
            context_window: Some(8192.0),
            max_tokens: Some(1024.0),
            extra: Map::new(),
        }
    }

    #[test]
    fn sse_decoder_handles_partial_utf8_multiline_and_eof_frames() {
        let mut decoder = OpenAiSseDecoder::default();
        let payload = "data: {\"a\":\"☃\"}\n\n";
        let bytes = payload.as_bytes();
        let split = bytes.iter().position(|byte| *byte == 0x98).unwrap();
        assert!(decoder.push_bytes(&bytes[..split]).unwrap().is_empty());
        assert_eq!(
            decoder.push_bytes(&bytes[split..]).unwrap(),
            vec!["{\"a\":\"☃\"}".to_owned()]
        );
        assert!(
            decoder
                .push_bytes(b"data: one\ndata: two")
                .unwrap()
                .is_empty()
        );
        assert_eq!(decoder.finish().unwrap(), vec!["one\ntwo".to_owned()]);
    }

    #[test]
    fn assembler_maps_reasoning_usage_and_finish() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, Some("m".into()), None);
        assembler.start().unwrap();
        let chunks = assembler.push_chunk(&json!({
            "id":"chatcmpl-live","model":"m",
            "choices":[{"index":0,"delta":{"reasoning_content":"think","content":"answer"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":10,"completion_tokens":4,"prompt_tokens_details":{"cached_tokens":3},"completion_tokens_details":{"reasoning_tokens":2}}
        })).unwrap();
        assert!(chunks.iter().any(
            |chunk| matches!(chunk, StreamChunk::ReasoningDelta { text, .. } if text == "think")
        ));
        assert!(
            chunks.iter().any(
                |chunk| matches!(chunk, StreamChunk::TextDelta { text, .. } if text == "answer")
            )
        );
        let final_chunks = assembler.finish_success().unwrap();
        assert!(final_chunks.iter().any(|chunk| matches!(chunk, StreamChunk::Usage { usage } if usage.input_tokens == 7.0 && usage.total_tokens == Some(14.0))));
    }

    #[test]
    fn assembler_marks_cancellation_terminal_without_block_end() {
        let token = CancellationToken::new();
        let mut assembler =
            OpenAiCompletionsAssembler::new(&model(), Some(token.clone()), None, None);
        assembler.start().unwrap();
        assembler.push_chunk(&json!({"choices":[{"index":0,"delta":{"content":"partial"},"finish_reason":null}]})).unwrap();
        token.cancel();
        let chunks = assembler.finish_error("Request was aborted", true).unwrap();
        assert!(
            !chunks
                .iter()
                .any(|chunk| matches!(chunk, StreamChunk::BlockEnd { .. }))
        );
        assert!(chunks.iter().any(|chunk| matches!(
            chunk,
            StreamChunk::Finish {
                reason: FinishReason::Aborted { .. },
                ..
            }
        )));
    }

    #[test]
    fn assembler_reports_truncated_stream_as_transport() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, None, None);
        assembler.start().unwrap();
        assembler.push_chunk(&json!({"choices":[{"index":0,"delta":{"content":"partial"},"finish_reason":null}]})).unwrap();
        let chunks = assembler.finish_success().unwrap();
        assert!(chunks.iter().any(|chunk| matches!(chunk, StreamChunk::Finish { reason: FinishReason::Error { failure }, .. } if failure.code == "TRANSPORT")));
    }
    #[test]
    fn assembler_accumulates_fragmented_tool_arguments_and_finalizes_once() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, Some("m".into()), None);
        assembler.start().unwrap();
        let first = assembler.push_chunk(&json!({
            "choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"lookup","arguments":"{\"city\":"}}]},"finish_reason":null}]
        })).unwrap();
        let second = assembler.push_chunk(&json!({
            "choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"Paris\"}"}}]},"finish_reason":"tool_calls"}]
        })).unwrap();
        let deltas = first
            .iter()
            .chain(second.iter())
            .filter(|chunk| matches!(chunk, StreamChunk::ToolCallDelta { .. }))
            .count();
        assert_eq!(deltas, 2);
        let final_chunks = assembler.finish_success().unwrap();
        let block = final_chunks
            .iter()
            .find_map(|chunk| match chunk {
                StreamChunk::BlockEnd {
                    block: ContentBlock::ToolCall { arguments, .. },
                    ..
                } => Some(arguments),
                _ => None,
            })
            .expect("tool block end");
        assert_eq!(
            serde_json::from_str::<Value>(block).unwrap(),
            json!({"city":"Paris"})
        );
        assert!(final_chunks.iter().any(|chunk| matches!(
            chunk,
            StreamChunk::Finish {
                reason: FinishReason::ToolCalls,
                ..
            }
        )));
    }

    #[test]
    fn tool_argument_finalization_uses_oracle_repair_and_reports_malformed_objects() {
        let repaired = parse_tool_arguments("{\"x\":\"a\\q\"}");
        assert_eq!(repaired.arguments, json!({"x":"a\\q"}));
        assert!(repaired.error.is_none());
        let malformed = parse_tool_arguments("not json");
        assert_eq!(malformed.arguments, json!({}));
        assert!(
            malformed
                .error
                .as_deref()
                .is_some_and(|error| error.contains("Received arguments:\nnot json"))
        );
    }

    #[tokio::test]
    async fn dropped_and_refused_connections_are_transport_failures() {
        use super::super::stream::classify_pi_ai_error;
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let _ = socket.read(&mut [0; 1024]);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nhello\r\n")
                .unwrap();
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client.get(&url).send().await.unwrap();
        server.join().unwrap();
        let dropped = transport_message("stream", response.bytes().await.unwrap_err());
        assert_eq!(classify_pi_ai_error(&dropped), "TRANSPORT", "{dropped}");

        let refused = transport_message("request", client.get(&url).send().await.unwrap_err());
        assert_eq!(classify_pi_ai_error(&refused), "TRANSPORT", "{refused}");
    }

    #[test]
    fn midstream_error_preserves_usage_and_omits_block_end() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, None, None);
        assembler.start().unwrap();
        assembler
            .push_chunk(&json!({
                "choices":[{"index":0,"delta":{"content":"partial"},"finish_reason":null}],
                "usage":{"prompt_tokens":4,"completion_tokens":2}
            }))
            .unwrap();
        let chunks = assembler
            .finish_error("pi-ai stream transport failed: connection reset", false)
            .unwrap();
        assert!(
            !chunks
                .iter()
                .any(|chunk| matches!(chunk, StreamChunk::BlockEnd { .. }))
        );
        assert!(chunks.iter().any(|chunk| matches!(chunk, StreamChunk::Usage { usage } if usage.input_tokens == 4.0 && usage.output_tokens == 2.0)));
        assert!(chunks.iter().any(|chunk| matches!(chunk, StreamChunk::Finish { reason: FinishReason::Error { failure }, .. } if failure.code == "TRANSPORT")));
    }

    fn schema_tool(name: &str, description: &str) -> Value {
        json!({
            "name": name,
            "description": description,
            "parameters": {"type":"object","properties":{}},
        })
    }

    fn compat_model(provider: &str, id: &str, compat: Value) -> PiAiModel {
        let mut model = model();
        model.provider = provider.into();
        model.id = id.into();
        model.reasoning = false;
        model.base_url = Some("https://example.test/v1".into());
        model.extra.insert("compat".into(), compat);
        model
    }

    fn request_context(
        system_prompt: Option<&str>,
        tools: Vec<Value>,
        messages: Vec<PiMessage>,
    ) -> PrefixBoundContext {
        PrefixBoundContext {
            context: crate::units::u084c::pi::PiContext {
                system_prompt: system_prompt.map(str::to_owned),
                messages,
                tools: Some(tools),
            },
            digest: None,
        }
    }

    fn detected_request_fields(provider: &str, url: &str, compat: Value) -> Value {
        let mut model = compat_model(provider, "m", compat);
        model.base_url = Some(url.into());
        model.reasoning = true;
        let options = PiAiStreamOptions {
            max_tokens: Some(128.0),
            reasoning: Some("high".into()),
            ..Default::default()
        };
        let context = request_context(None, Vec::new(), Vec::new());
        let mut body = openai_request_body(&model, &context, &options);
        body.as_object_mut().unwrap().retain(|key, _| matches!(key.as_str(),
            "thinking" | "max_tokens" | "max_completion_tokens" | "store" | "reasoning_effort"
        ));
        body
    }

    #[test]
    fn completion_compatibility_matches_exact_provider_names() {
        let generic = json!({"max_completion_tokens":128,"store":false,"reasoning_effort":"high"});
        let zai = json!({"max_tokens":128,"thinking":{"type":"enabled","clear_thinking":false}});
        let expected = [
            ("zai", zai.clone()),
            ("zai-coding-cn", zai),
            ("zai-proxy", generic.clone()),
            ("moonshotai", json!({"max_tokens":128})),
            ("moonshotai-cn", json!({"max_tokens":128})),
            ("moonshotai-proxy", generic.clone()),
            ("cloudflare-workers-ai", json!({"max_completion_tokens":128,"reasoning_effort":"high"})),
            ("cloudflare-ai-gateway", json!({"max_tokens":128})),
            ("cloudflare-proxy", generic),
        ];
        let sent: Vec<_> = expected.iter().map(|(provider, _)| {
            (*provider, detected_request_fields(provider, "https://example.test/v1", json!({})))
        }).collect();
        assert_eq!(sent, expected);
    }

    #[test]
    fn completion_compatibility_recognizes_the_known_addresses() {
        let expected = [
            ("https://API.Z.AI/v1", json!({"max_tokens":128,"thinking":{"type":"enabled","clear_thinking":false}})),
            ("https://api.cloudflare.com/v1", json!({"max_completion_tokens":128,"reasoning_effort":"high"})),
            ("https://gateway.ai.cloudflare.com/v1", json!({"max_tokens":128})),
            ("https://www.cloudflare.com/v1", json!({"max_completion_tokens":128,"store":false,"reasoning_effort":"high"})),
        ];
        let sent: Vec<_> = expected.iter().map(|(url, _)| {
            (*url, detected_request_fields("zai-proxy", url, json!({})))
        }).collect();
        assert_eq!(sent, expected);
    }

    #[test]
    fn completion_compatibility_prefers_explicit_model_options() {
        let fields = detected_request_fields("zai-proxy", "https://example.test/v1", json!({
            "thinkingFormat": "string-thinking"
        }));
        assert_eq!(fields, json!({"max_completion_tokens":128,"store":false,"thinking":"high"}));
        let fields = detected_request_fields("zai-proxy", "https://api.z.ai/v1", json!({
            "thinkingFormat": "openai",
            "maxTokensField": "max_completion_tokens",
            "supportsReasoningEffort": true,
            "supportsStore": true,
        }));
        assert_eq!(fields, json!({"max_completion_tokens":128,"store":false,"reasoning_effort":"high"}));
    }

    #[test]
    fn tool_results_reach_the_model() {
        let model = compat_model("nvidia", "m", json!({}));
        let result = |id: &str, content: Vec<Value>| PiMessage::ToolResult {
            tool_call_id: id.into(),
            tool_name: "bash".into(),
            content,
            is_error: false,
            timestamp: 0.0,
        };
        let context = request_context(
            None,
            Vec::new(),
            vec![
                result(
                    "a",
                    vec![
                        json!({"type":"text","text":"one"}),
                        json!({"type":"text","text":"two"}),
                    ],
                ),
                result("b", Vec::new()),
            ],
        );
        let body = openai_request_body(&model, &context, &PiAiStreamOptions::default());
        assert_eq!(
            body["messages"],
            json!([
                {"role":"tool","content":"one\ntwo","tool_call_id":"a"},
                {"role":"tool","content":"(no tool output)","tool_call_id":"b"},
            ])
        );
    }

    #[test]
    fn tool_result_images_follow_their_results() {
        let image = |data: &str| json!({"type":"image","data":data,"mimeType":"image/png"});
        let url = |data: &str| {
            json!({"type":"image_url","image_url":{"url":format!("data:image/png;base64,{data}")}})
        };
        let result = |id: &str, content: Vec<Value>| PiMessage::ToolResult {
            tool_call_id: id.into(),
            tool_name: "read_image".into(),
            content,
            is_error: false,
            timestamp: 0.0,
        };
        let context = request_context(
            None,
            Vec::new(),
            vec![
                result("a", vec![json!({"type":"text","text":"shot"}), image("AA")]),
                result("b", vec![image("BB")]),
                PiMessage::User {
                    content: json!("Next"),
                    timestamp: 0.0,
                },
                result("c", vec![image("CC")]),
            ],
        );
        let messages = |compat: Value, vision: bool| {
            let mut model = compat_model("cmdcode", "m", compat);
            model.input = vec![dsh_llm_llm::units::u085a::ModelModality::Text];
            if vision {
                model.input.push(dsh_llm_llm::units::u085a::ModelModality::Image);
            }
            openai_request_body(&model, &context, &PiAiStreamOptions::default())["messages"].clone()
        };
        let a = json!({"role":"tool","content":"shot","tool_call_id":"a"});
        let b = json!({"role":"tool","content":"(see attached image)","tool_call_id":"b"});
        let c = json!({"role":"tool","content":"(see attached image)","tool_call_id":"c"});
        let next = json!({"role":"user","content":"Next"});
        let bridge = json!({"role":"assistant","content":"I have processed the tool results."});
        let label = json!({"type":"text","text":"Attached image(s) from tool result:"});
        let first = json!({"role":"user","content":[label, url("AA"), url("BB")]});
        let last = json!({"role":"user","content":[label, url("CC")]});
        assert_eq!(messages(json!({}), true), json!([a, b, first, next, c, last]));
        assert_eq!(messages(json!({}), false), json!([a, b, next, c]));
        let strict = json!({"requiresAssistantAfterToolResult": true});
        assert_eq!(
            messages(strict.clone(), true),
            json!([a, b, bridge, first, next, c, bridge, last])
        );
        assert_eq!(messages(strict, false), json!([a, b, bridge, next, c]));
    }

    #[test]
    fn profile_switches_change_tool_history_empty_content_and_the_cache_key() {
        let history = || {
            vec![PiMessage::ToolResult {
                tool_call_id: "call_1".into(),
                tool_name: "read".into(),
                content: vec![],
                is_error: false,
                timestamp: 0.0,
            }]
        };
        let options = PiAiStreamOptions {
            session_id: Some("s".repeat(80)),
            ..Default::default()
        };
        let body = |compat: Value| {
            let model = compat_model("acme", "m", compat);
            openai_request_body(&model, &request_context(None, Vec::new(), history()), &options)
        };
        let plain = body(json!({}));
        assert_eq!(plain["tools"], json!([]));
        assert!(plain.get("prompt_cache_key").is_none());
        let changed = body(json!({"requiresToolsWithToolHistory":false,"promptCacheKeyMode":"enabled"}));
        assert!(changed.get("tools").is_none());
        assert_eq!(changed["prompt_cache_key"], json!("s".repeat(64)));
    }

    #[test]
    fn openai_tool_advertisement_matches_oracle_strict_wire_shape() {
        let model = compat_model("openai", "gpt-4.1", json!({"supportsStrictMode":true}));
        let context = request_context(
            Some("be helpful"),
            vec![schema_tool("read", "Read a file")],
            Vec::new(),
        );
        let body = openai_request_body(&model, &context, &PiAiStreamOptions::default());
        assert_eq!(
            body["tools"],
            json!([{
                "type":"function",
                "function":{
                    "name":"read",
                    "description":"Read a file",
                    "parameters":{"type":"object","properties":{}},
                    "strict":false,
                },
            }])
        );
    }

    #[test]
    fn kimi_tool_additions_anchor_in_system_messages_like_the_oracle() {
        let model = compat_model(
            "moonshotai",
            "kimi-k3",
            json!({
                "supportsMidConvoSystemMessages":true,
                "supportsMidConvoToolAdditions":true,
            }),
        );
        let context = request_context(
            None,
            vec![schema_tool("read", "Read a file")],
            vec![
                PiMessage::User {
                    content: json!("first"),
                    timestamp: 0.0,
                },
                PiMessage::System {
                    content: json!("Instruction one.\n\nInstruction two."),
                    tools_added: Some(vec![schema_tool("search", "Search files")]),
                    tools_removed: None,
                    timestamp: 0.0,
                },
            ],
        );
        let body = openai_request_body(&model, &context, &PiAiStreamOptions::default());
        assert_eq!(
            body["tools"],
            json!([{"type":"function","function":{
                "name":"read","description":"Read a file","parameters":{"type":"object","properties":{}}
            }}])
        );
        assert_eq!(
            body["messages"],
            json!([
                {"role":"user","content":"first"},
                {"role":"system","tools":[{"type":"function","function":{
                    "name":"search","description":"Search files","parameters":{"type":"object","properties":{}}
                }}]},
                {"role":"system","content":"Instruction one.\n\nInstruction two."},
            ])
        );
    }

    #[test]
    fn gmi_cloud_requests_use_the_fields_its_reference_documents() {
        let options = PiAiStreamOptions {
            max_tokens: Some(64.0),
            ..PiAiStreamOptions::default()
        };
        for (id, field) in [
            ("moonshotai/kimi-k3", "max_tokens"),
            ("openai/gpt-6.2-sol", "max_completion_tokens"),
        ] {
            let model = compat_model("gmi-cloud", id, json!({}));
            let context = request_context(None, vec![], vec![]);
            let body = openai_request_body(&model, &context, &options);
            assert_eq!(body[field], json!(64));
            assert!(body.get("store").is_none());
        }
    }

    #[test]
    fn nonadditive_tool_history_rebases_the_current_openai_tool_set() {
        let model = compat_model(
            "moonshotai",
            "kimi-k3",
            json!({
                "supportsMidConvoSystemMessages":true,
                "supportsMidConvoToolAdditions":true,
            }),
        );
        let context = request_context(
            None,
            vec![schema_tool("read", "Read a file")],
            vec![
                PiMessage::System {
                    content: json!("add search"),
                    tools_added: Some(vec![schema_tool("search", "Search files")]),
                    tools_removed: None,
                    timestamp: 0.0,
                },
                PiMessage::System {
                    content: json!("remove read"),
                    tools_added: None,
                    tools_removed: Some(vec![json!({"name":"read"})]),
                    timestamp: 0.0,
                },
            ],
        );
        let body = openai_request_body(&model, &context, &PiAiStreamOptions::default());
        assert_eq!(
            body["tools"],
            json!([{"type":"function","function":{
                "name":"search","description":"Search files","parameters":{"type":"object","properties":{}}
            }}])
        );
        assert!(!body["messages"].to_string().contains("\"tools\""));
    }

    #[test]
    fn oracle_wire_matrix_preserves_reasoning_tool_signatures_and_final_usage() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, Some("m".into()), None);
        assembler.start().unwrap();
        let first = assembler.push_chunk(&json!({
            "id":"",
            "choices":[{"index":0,"delta":{
                "reasoning_content":"think-a",
                "reasoning":"duplicate-field-ignored",
                "reasoning_details":[
                    {"type":"ignored","text":"noise"},
                    {"type":"reasoning.text","text":"alpha","format":"openai"},
                    {"type":"reasoning.text","text":"beta","id":"rs_1","index":2,"signature":"detail-sig"}
                ],
                "content":"answer",
                "tool_calls":[
                    {"index":0,"id":"call_a","type":"function","function":{"name":"lookup","arguments":"{\"a\":1"},"extra_content":{"google":{"thought_signature":"gemini-signature"}}},
                    {"index":1,"id":"call_b","type":"function","function":{"name":"lookup","arguments":"{\"b\":"}}
                ]
            },"finish_reason":null}],
            "usage":{"prompt_tokens":99,"completion_tokens":99}
        })).unwrap();
        let second = assembler
            .push_chunk(&json!({
                "id":"chatcmpl-real",
                "choices":[{"index":0,"delta":{
                    "tool_calls":[
                        {"id":"call_a","function":{"arguments":"}"}},
                        {"index":1,"function":{"arguments":"2}"}}
                    ]
                },"finish_reason":"tool_calls"}],
                "usage":{
                    "prompt_tokens":12,
                    "completion_tokens":5,
                    "prompt_cache_hit_tokens":4,
                    "prompt_tokens_details":{"cache_write_tokens":1},
                    "completion_tokens_details":{"reasoning_tokens":3}
                }
            }))
            .unwrap();
        let final_chunks = assembler.finish_success().unwrap();
        let all = first
            .iter()
            .chain(second.iter())
            .chain(final_chunks.iter())
            .cloned()
            .collect::<Vec<_>>();
        assert!(all.iter().any(
            |chunk| matches!(chunk, StreamChunk::ReasoningDelta { text, .. } if text == "think-a")
        ));
        assert!(!all.iter().any(|chunk| matches!(chunk, StreamChunk::ReasoningDelta { text, .. } if text.contains("duplicate"))));
        assert_eq!(
            all.iter()
                .filter(|chunk| matches!(chunk, StreamChunk::ToolCallDelta { .. }))
                .count(),
            4
        );
        assert!(all.iter().any(|chunk| matches!(chunk, StreamChunk::Usage { usage } if usage.input_tokens == 7.0 && usage.output_tokens == 5.0 && usage.cache_read_tokens == Some(4.0) && usage.cache_write_tokens == Some(1.0) && usage.total_tokens == Some(17.0))));
        assert!(all.iter().any(|chunk| matches!(
            chunk,
            StreamChunk::Finish {
                reason: FinishReason::ToolCalls,
                ..
            }
        )));
        let finish = all
            .iter()
            .find_map(|chunk| match chunk {
                StreamChunk::Finish {
                    replay_state: Some(replay),
                    ..
                } => Some(replay),
                _ => None,
            })
            .expect("finish replay");
        assert_eq!(
            finish.response.get("responseId").and_then(Value::as_str),
            Some("chatcmpl-real")
        );
        let blocks = finish.blocks.as_ref().expect("replay blocks");
        let reasoning_signature = blocks
            .iter()
            .find_map(|block| block.get("thinkingSignature").and_then(Value::as_str))
            .expect("reasoning signature");
        let details = serde_json::from_str::<Value>(reasoning_signature).unwrap();
        assert_eq!(
            details,
            json!([{"type":"reasoning.text","text":"alphabeta","format":"openai","signature":"detail-sig","id":"rs_1","index":2}])
        );
        let signatures = blocks
            .iter()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool-call"))
            .map(|block| block.get("thoughtSignature").and_then(Value::as_str))
            .collect::<Vec<_>>();
        assert_eq!(signatures, vec![Some("gemini-signature"), None]);
    }

    #[test]
    fn reasoning_details_without_valid_entries_do_not_open_reasoning_block() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, None, None);
        assembler.start().unwrap();
        let chunks = assembler.push_chunk(&json!({
            "choices":[{"index":0,"delta":{"reasoning_details":[{"type":"reasoning.text","text":1},{"type":"other"}],"content":"answer"},"finish_reason":"stop"}]
        })).unwrap();
        assert!(!chunks.iter().any(|chunk| match chunk {
            StreamChunk::ReasoningDelta { .. } => true,
            StreamChunk::BlockStart { block_type, .. } => block_type == "reasoning",
            _ => false,
        }));
    }

    #[test]
    fn usage_cache_spellings_and_overflow_safe_subtraction_match_oracle() {
        for (usage, cache_read) in [
            (
                json!({"prompt_tokens":10,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":3}}),
                3,
            ),
            (
                json!({"prompt_tokens":10,"completion_tokens":2,"prompt_cache_hit_tokens":4}),
                4,
            ),
            (
                json!({"prompt_tokens":10,"completion_tokens":2,"cached_tokens":5}),
                5,
            ),
        ] {
            let parsed = parse_chunk_usage(&usage, None);
            assert_eq!(parsed.cache_read, cache_read);
            assert_eq!(parsed.input, 10 - cache_read);
            assert_eq!(parsed.total_tokens, 12);
        }
        let saturated = parse_chunk_usage(
            &json!({"prompt_tokens":1,"completion_tokens":2,"cached_tokens":99,"prompt_tokens_details":{"cache_write_tokens":99}}),
            None,
        );
        assert_eq!(saturated.input, 0);
        assert_eq!(saturated.total_tokens, 200);
    }

    #[test]
    fn assistant_wire_replay_preserves_reasoning_details_and_gemini_signatures() {
        let detail = json!({"type":"reasoning.encrypted","id":"rs_1","data":"encrypted"});
        let signed_details = serde_json::to_string(&json!([detail.clone()])).unwrap();
        let legacy_detail = serde_json::to_string(&detail).unwrap();
        let assistant = PiAssistantMessage {
            role: "assistant".into(),
            content: vec![
                PiAssistantContent::Thinking {
                    thinking: "think".into(),
                    thinking_signature: Some(signed_details.clone()),
                    redacted: None,
                },
                PiAssistantContent::Text {
                    text: "answer".into(),
                    text_signature: None,
                },
                PiAssistantContent::ToolCall {
                    id: "gemini".into(),
                    name: "lookup".into(),
                    arguments: json!({}),
                    thought_signature: Some("gemini-signature".into()),
                    namespace: None,
                },
                PiAssistantContent::ToolCall {
                    id: "legacy".into(),
                    name: "lookup".into(),
                    arguments: json!({}),
                    thought_signature: Some(legacy_detail),
                    namespace: None,
                },
            ],
            api: "openai-completions".into(),
            provider: "nvidia".into(),
            model: "m".into(),
            response_model: None,
            response_id: None,
            provider_thinking_level: None,
            thinking_level: None,
            usage: PiUsage::zero(),
            stop_reason: "toolUse".into(),
            error_message: None,
            raw_stop_reason: None,
            end_turn: None,
            timestamp: 0.0,
            duration_ms: None,
            extra: Map::new(),
        };
        let context = PrefixBoundContext {
            context: crate::units::u084c::pi::PiContext {
                system_prompt: None,
                messages: vec![PiMessage::Assistant(assistant)],
                tools: None,
            },
            digest: None,
        };
        let body = openai_request_body(&model(), &context, &PiAiStreamOptions::default());
        let messages = body["messages"].as_array().expect("request messages");
        let wire = &messages[0];
        assert_eq!(wire.get("reasoning_details"), Some(&json!([detail])));
        assert!(wire.get("reasoning_content").is_none());
        let calls = wire.get("tool_calls").and_then(Value::as_array).unwrap();
        assert_eq!(
            calls[0]
                .pointer("/extra_content/google/thought_signature")
                .and_then(Value::as_str),
            Some("gemini-signature")
        );
        assert!(calls[1].get("extra_content").is_none());
    }

    #[test]
    fn malformed_tool_terminal_preserves_usage_before_runtime_error_chunk() {
        let mut assembler = OpenAiCompletionsAssembler::new(&model(), None, None, None);
        assembler.start().unwrap();
        assembler.push_chunk(&json!({
            "choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"bad","function":{"name":"write","arguments":"not json"}}]},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":4,"completion_tokens":2}
        })).unwrap();
        let chunks = assembler.finish_success().unwrap();
        let usage_position = chunks
            .iter()
            .position(
                |chunk| matches!(chunk, StreamChunk::Usage { usage } if usage.input_tokens == 4.0),
            )
            .expect("usage");
        let error_position = chunks.iter().position(|chunk| matches!(chunk, StreamChunk::Finish { reason: FinishReason::Error { failure }, .. } if failure.code == "MALFORMED_RESPONSE")).expect("malformed finish");
        assert!(usage_position < error_position);
    }

    #[test]
    fn cancellation_after_final_wire_chunk_still_finishes_aborted_after_block_end() {
        let token = CancellationToken::new();
        let mut assembler =
            OpenAiCompletionsAssembler::new(&model(), Some(token.clone()), None, None);
        assembler.start().unwrap();
        assembler
            .push_chunk(&json!({
                "choices":[{"index":0,"delta":{"content":"done"},"finish_reason":"stop"}],
                "usage":{"prompt_tokens":3,"completion_tokens":1}
            }))
            .unwrap();
        token.cancel();
        let chunks = assembler.finish_success().unwrap();
        assert!(chunks.iter().any(|chunk| matches!(
            chunk,
            StreamChunk::BlockEnd {
                block: ContentBlock::Text { text, .. },
                ..
            } if text == "done"
        )));
        assert!(chunks.iter().any(|chunk| matches!(
            chunk,
            StreamChunk::Finish {
                reason: FinishReason::Aborted { .. },
                ..
            }
        )));
    }

    /// The cmdcode route the user actually runs (openai-completions with
    /// `thinkingFormat: deepseek` and `supportsReasoningEffort`): every saved
    /// effort level must reach the wire as pi-ai's deepseek branch builds it.
    #[test]
    fn cmdcode_deepseek_effort_levels_build_the_exact_request_fields() {
        let mut model = compat_model(
            "cmdcode",
            "deepseek/deepseek-v4.1-flash",
            json!({
                "thinkingFormat": "deepseek",
                "supportsReasoningEffort": true,
            }),
        );
        model.base_url = Some("https://api.commandcode.ai/provider/v1".into());
        model.reasoning = true;
        model.extra.insert("thinkingLevelMap".into(), json!({"off":"none"}));
        let context = request_context(
            Some("sys"),
            Vec::new(),
            vec![PiMessage::User {
                content: json!("hi"),
                timestamp: 0.0,
            }],
        );

        // Off: the switch alone disables thinking; no effort field is sent.
        let off = openai_request_body(&model, &context, &PiAiStreamOptions::default());
        assert_eq!(off["thinking"], json!({"type":"disabled"}));
        assert!(off.get("reasoning_effort").is_none());

        // Every other level keeps thinking on and carries its exact id.
        for level in ["low", "medium", "high", "max"] {
            let options = PiAiStreamOptions {
                reasoning: Some(level.to_owned()),
                ..PiAiStreamOptions::default()
            };
            let body = openai_request_body(&model, &context, &options);
            assert_eq!(body["thinking"], json!({"type":"enabled"}), "{level}");
            assert_eq!(body["reasoning_effort"], json!(level), "{level}");
        }
    }

    #[test]
    fn nvidia_deepseek_reasoning_wire_uses_oracle_thinking_switch() {
        let mut model = compat_model(
            "nvidia",
            "deepseek-ai/deepseek-v4.1-flash",
            json!({
                "thinkingFormat":"deepseek",
                "requiresReasoningContentOnAssistantMessages":true,
            }),
        );
        model.base_url = Some("https://integrate.api.nvidia.com/v1".into());
        model.reasoning = true;
        model.extra.insert(
            "thinkingLevelMap".into(),
            json!({"minimal":null,"low":null,"medium":null,"high":"high","max":"max"}),
        );
        let context = request_context(Some("be brief"), Vec::new(), Vec::new());
        let mut options = PiAiStreamOptions {
            max_tokens: Some(128.0),
            ..PiAiStreamOptions::default()
        };
        let disabled = openai_request_body(&model, &context, &options);
        assert_eq!(disabled["thinking"], json!({"type":"disabled"}));
        assert_eq!(disabled["max_tokens"], json!(128));
        assert!(disabled.get("max_completion_tokens").is_none());
        assert!(disabled.get("store").is_none());
        assert_eq!(disabled["messages"][0]["role"], json!("system"));
        options.reasoning = Some("high".into());
        let enabled = openai_request_body(&model, &context, &options);
        assert_eq!(enabled["thinking"], json!({"type":"enabled"}));
        assert!(enabled.get("reasoning_effort").is_none());

        // A route that supports `reasoning_effort` carries the mapped level too,
        // as pi-ai's deepseek branch does.
        let mut model = compat_model(
            "cmdcode",
            "deepseek/deepseek-v4.1-flash",
            json!({"thinkingFormat":"deepseek"}),
        );
        model.base_url = Some("https://api.commandcode.ai/provider/v1".into());
        model.reasoning = true;
        model.extra.insert("thinkingLevelMap".into(), json!({"off":"none","max":"max"}));
        options.reasoning = Some("max".into());
        let max = openai_request_body(&model, &context, &options);
        assert_eq!(max["thinking"], json!({"type":"enabled"}));
        assert_eq!(max["reasoning_effort"], json!("max"));
    }

    /// Request bodies captured from installed pi-ai 1.9.0 `streamSimple`
    /// through its `onPayload` hook (messages reduced to their roles), one
    /// scenario per thinking format, detection rule, budget field and
    /// sampling table. Every scenario uses a reasoning model with
    /// `contextWindow` 1e6 and `maxTokens` 32000 unless it names `maxTokens`.
    #[test]
    fn reasoning_bodies_match_installed_pi_ai() {
        let scenarios: Vec<Value> =
            serde_json::from_str(include_str!("reasoning_bodies.expected.json")).expect("expected bodies");
        let context = request_context(Some("sys"), Vec::new(), vec![PiMessage::User {
            content: json!("hi"),
            timestamp: 0.0,
        }]);
        for scenario in &scenarios {
            let name = scenario["name"].as_str().expect("name");
            let mut model = model();
            model.provider = scenario["provider"].as_str().unwrap_or("custom").into();
            model.base_url = Some(
                scenario["baseUrl"].as_str().unwrap_or("https://example.test/v1").into(),
            );
            model.reasoning = true;
            model.context_window = Some(1_000_000.0);
            model.max_tokens = Some(32000.0);
            if let Some(compat) = scenario.get("compat") {
                model.extra.insert("compat".into(), compat.clone());
            }
            if let Some(map) = scenario.get("map") {
                model.extra.insert("thinkingLevelMap".into(), map.clone());
            }
            for (key, value) in scenario.get("extra").and_then(Value::as_object).into_iter().flatten() {
                model.extra.insert(key.clone(), value.clone());
            }
            for case in scenario["cases"].as_array().expect("cases") {
                let level = case["level"].as_str().expect("level");
                let options = PiAiStreamOptions {
                    reasoning: (level != "default").then(|| level.to_owned()),
                    max_tokens: Some(scenario["maxTokens"].as_f64().unwrap_or(32000.0)),
                    thinking_budgets: scenario.get("thinkingBudgets").cloned(),
                    ..PiAiStreamOptions::default()
                };
                let mut body = openai_request_body(&model, &context, &options);
                let messages = body.as_object_mut().expect("body").remove("messages");
                let roles = messages
                    .and_then(|messages| messages.as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .map(|message| message["role"].clone())
                    .collect::<Vec<_>>();
                assert_eq!(body, case["body"], "{name} at {level}");
                assert_eq!(Value::Array(roles), case["roles"], "{name} roles at {level}");
            }
        }
    }

    #[test]
    fn openai_http_error_format_matches_oracle_structured_and_raw_bodies() {
        assert_eq!(
            format_openai_http_error(
                401,
                r#"{"error":{"message":"bad key","code":"invalid_api_key"}}"#,
            ),
            r#"401: {"message":"bad key","code":"invalid_api_key"}"#,
        );
        assert_eq!(
            format_openai_http_error(500, "upstream socket reset"),
            "500 upstream socket reset",
        );
        assert_eq!(
            format_openai_http_error(503, ""),
            "503 status code (no body)",
        );
    }

    fn live_context() -> PrefixBoundContext {
        PrefixBoundContext {
            context: crate::units::u084c::pi::PiContext {
                system_prompt: Some("Answer briefly and accurately.".into()),
                messages: vec![PiMessage::User {
                    content: json!("What is 17 + 25? Think briefly, then answer."),
                    timestamp: 0.0,
                }],
                tools: None,
            },
            digest: None,
        }
    }

    #[tokio::test]
    async fn caller_cancellation_interrupts_error_body_read_and_closes_socket() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (headers_tx, headers_rx) = tokio::sync::oneshot::channel();
        let (closed_tx, closed_rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut received = Vec::new();
            let mut buffer = [0_u8; 1024];
            while !received.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = socket.read(&mut buffer).await.unwrap();
                if read == 0 {
                    return;
                }
                received.extend_from_slice(&buffer[..read]);
            }
            socket
                .write_all(
                    b"HTTP/1.1 500 Internal Server Error\r\ncontent-type: text/plain\r\n\r\n",
                )
                .await
                .unwrap();
            let _ = headers_tx.send(());
            // A close with unread data arrives as a reset.
            while socket.read(&mut buffer).await.is_ok_and(|read| read > 0) {}
            let _ = closed_tx.send(());
        });

        let token = CancellationToken::new();
        let mut nim = model();
        nim.base_url = Some(format!("http://{address}/v1"));
        let options = PiAiStreamOptions {
            api_key: Some("test-key".into()),
            signal: Some(token.clone()),
            ..PiAiStreamOptions::default()
        };
        let runtime = NativeOpenAiPiAiRuntime::default();
        let mut stream = PiAiRuntime::stream_simple(&runtime, nim, live_context(), options)
            .await
            .expect("stream construction");
        let next = tokio::spawn(async move {
            while let Some(chunk) = stream.next().await {
                if matches!(chunk, StreamChunk::Finish { .. }) {
                    return Some(chunk);
                }
            }
            None
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), headers_rx)
            .await
            .expect("provider response headers arrived")
            .expect("headers notification");
        token.cancel();
        let terminal = tokio::time::timeout(std::time::Duration::from_secs(2), next)
            .await
            .expect("cancellation settles the error-body read")
            .expect("stream task joined")
            .expect("stream emits a terminal chunk");
        assert!(
            matches!(
                terminal,
                StreamChunk::Finish {
                    reason: FinishReason::Aborted { .. },
                    ..
                }
            ),
            "unexpected terminal: {terminal:?}"
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), closed_rx)
            .await
            .expect("provider socket closed after cancellation")
            .expect("close notification");
    }

    #[tokio::test]
    #[ignore = "live NVIDIA NIM validation; requires NVIDIA_NIM_API_KEY"]
    async fn live_nvidia_stream_reasoning_usage_and_cancellation() {
        let Ok(key) = std::env::var("NVIDIA_NIM_API_KEY") else {
            eprintln!("NVIDIA_NIM_API_KEY unavailable; live NIM validation skipped");
            return;
        };
        let runtime = NativeOpenAiPiAiRuntime::default();
        let mut nim = model();
        nim.id = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning".into();
        let options = PiAiStreamOptions {
            api_key: Some(key.clone()),
            max_tokens: Some(512.0),
            stream_idle_timeout_ms: 30_000.0,
            ..PiAiStreamOptions::default()
        };
        let mut stream = PiAiRuntime::stream_simple(&runtime, nim.clone(), live_context(), options)
            .await
            .expect("NIM stream construction");
        let mut saw_reasoning = false;
        let mut saw_text = false;
        let mut saw_usage = false;
        let mut terminal = None;
        while let Some(chunk) = stream.next().await {
            match chunk {
                StreamChunk::ReasoningDelta { text, .. } if !text.is_empty() => {
                    saw_reasoning = true
                }
                StreamChunk::TextDelta { text, .. } if !text.is_empty() => saw_text = true,
                StreamChunk::Usage { usage } => {
                    saw_usage = usage.input_tokens > 0.0 && usage.output_tokens > 0.0;
                }
                StreamChunk::Finish { reason, .. } => terminal = Some(reason),
                _ => {}
            }
        }
        assert!(
            saw_reasoning,
            "live NIM stream must expose reasoning deltas"
        );
        assert!(saw_text, "live NIM stream must expose answer text deltas");
        assert!(saw_usage, "live NIM stream must finalize nonzero usage");
        assert!(
            matches!(
                terminal,
                Some(FinishReason::Stop) | Some(FinishReason::MaxTokens)
            ),
            "unexpected live terminal: {terminal:?}"
        );

        let token = CancellationToken::new();
        let cancelled_options = PiAiStreamOptions {
            api_key: Some(key),
            max_tokens: Some(512.0),
            stream_idle_timeout_ms: 30_000.0,
            signal: Some(token.clone()),
            ..PiAiStreamOptions::default()
        };
        let mut cancel_context = live_context();
        cancel_context.context.messages = vec![PiMessage::User {
            content: json!("Write a long detailed story about a lighthouse."),
            timestamp: 0.0,
        }];
        let mut stream =
            PiAiRuntime::stream_simple(&runtime, nim, cancel_context, cancelled_options)
                .await
                .expect("NIM cancellation stream construction");
        let mut cancelled_terminal = None;
        while let Some(chunk) = stream.next().await {
            match chunk {
                StreamChunk::ReasoningDelta { .. } | StreamChunk::TextDelta { .. } => {
                    token.cancel()
                }
                StreamChunk::Finish { reason, .. } => {
                    cancelled_terminal = Some(reason);
                    break;
                }
                _ => {}
            }
        }
        assert!(
            matches!(cancelled_terminal, Some(FinishReason::Aborted { .. })),
            "unexpected cancellation terminal: {cancelled_terminal:?}"
        );
    }

    #[tokio::test]
    #[ignore = "live NVIDIA NIM error-mapping validation; requires network"]
    async fn live_nvidia_invalid_key_maps_structured_error_to_auth() {
        let runtime = NativeOpenAiPiAiRuntime::default();
        let mut nim = model();
        nim.id = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning".into();
        let options = PiAiStreamOptions {
            api_key: Some("invalid-live-validation-key".into()),
            max_tokens: Some(8.0),
            stream_idle_timeout_ms: 15_000.0,
            ..PiAiStreamOptions::default()
        };
        let mut stream = PiAiRuntime::stream_simple(&runtime, nim, live_context(), options)
            .await
            .expect("NIM invalid-key stream construction");
        let mut terminal = None;
        while let Some(chunk) = stream.next().await {
            if let StreamChunk::Finish { reason, .. } = chunk {
                terminal = Some(reason);
                break;
            }
        }
        let Some(FinishReason::Error { failure }) = terminal else {
            panic!("invalid-key live validation must finish with an error: {terminal:?}")
        };
        assert_eq!(failure.code, "AUTH");
        assert!(
            failure.message.starts_with("401") || failure.message.starts_with("403"),
            "oracle-style HTTP status must lead the error text: {}",
            failure.message
        );
        assert!(
            !failure.message.contains("Unauthorized"),
            "provider body, not reqwest's canonical reason, owns the oracle text: {}",
            failure.message
        );
    }

    #[tokio::test]
    #[ignore = "live NVIDIA NIM production-runtime validation; requires NVIDIA_NIM_API_KEY"]
    async fn live_nvidia_production_runtime_requests_and_preserves_exact_usage() {
        let Ok(key) = std::env::var("NVIDIA_NIM_API_KEY") else {
            eprintln!("NVIDIA_NIM_API_KEY unavailable; live production validation skipped");
            return;
        };
        let environment =
            dsh_util_launch_environment::units::u078a::create_launch_environment_snapshot(&[]);
        let resolver = crate::units::u084c::auth::PiAiAuthResolver::new(
            crate::units::u084a::auth::PiAiCredentialStore::new(None),
            crate::units::u084a::auth::PiAiAuthContext::new(None, environment),
        );
        let runtime = crate::units::u084b::plugin::OpenAiCompletionsPiAiRuntime::new(resolver);
        let mut nim = model();
        nim.id = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning".into();
        let options = PiAiStreamOptions {
            api_key: Some(key),
            max_tokens: Some(32.0),
            ..PiAiStreamOptions::default()
        };
        let mut stream = PiAiRuntime::stream_simple(&runtime, nim, live_context(), options)
            .await
            .expect("production NIM stream construction");
        let mut final_usage = None;
        while let Some(chunk) = stream.next().await {
            if let StreamChunk::Usage { usage } = chunk {
                final_usage = Some(usage);
            }
        }
        let usage = final_usage.expect("production runtime must emit provider usage");
        assert!(usage.input_tokens > 0.0, "prompt tokens missing: {usage:?}");
        assert!(
            usage.output_tokens > 0.0,
            "output tokens missing: {usage:?}"
        );
        let prompt = usage.input_tokens
            + usage.cache_read_tokens.unwrap_or(0.0)
            + usage.cache_write_tokens.unwrap_or(0.0);
        assert_eq!(
            usage.total_tokens,
            Some(prompt + usage.output_tokens),
            "usage buckets must reconstruct the oracle exact total: {usage:?}"
        );
    }
}
