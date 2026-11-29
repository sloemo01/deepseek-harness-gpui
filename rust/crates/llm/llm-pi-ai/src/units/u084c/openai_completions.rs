//! OpenAI Chat Completions streaming used by pi-ai compatible providers.
//!
//! The decoder is incremental at both UTF-8 and SSE frame boundaries. It keeps
//! only the current partial line/frame plus one request's assembled assistant
//! content; a hostile peer cannot grow an unbounded line or frame because both
//! are capped at [`MAX_SSE_FRAME_BYTES`]. There is no cross-request cache. The
//! response body is owned by the returned stream and is released by RAII when
//! the consumer drops it, which is also the consumer-stopped-early cancellation
//! path.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_stream::stream;
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::{FinishReason, LlmError, LlmFailure, StreamChunk};

use crate::units::u084a::adapter::{PiAiRuntime, PiAiStreamOptions};
use crate::units::u084a::model::PiAiModel;
use crate::units::u084c::auth::PiAiAuthResolver;
use crate::units::u084c::pi::{PiAssistantContent, PiAssistantMessage, PiCost, PiMessage, PiUsage};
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
    data: Vec<String>,
    data_bytes: usize,
}

impl OpenAiSseDecoder {
    /// Push one arbitrary network byte slice and return completed `data` frames.
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<Vec<String>, LlmError> {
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

    fn push_line(&mut self, line: &str) -> Result<Option<String>, LlmError> {
        if line.is_empty() {
            if self.data.is_empty() {
                return Ok(None);
            }
            let frame = self.data.join("\n");
            self.data.clear();
            self.data_bytes = 0;
            return Ok(Some(frame));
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
        }
        Ok(None)
    }

    /// Finish at EOF. SSE permits the final frame to omit its trailing blank line.
    pub fn finish(&mut self) -> Result<Vec<String>, LlmError> {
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
            frames.push(self.data.join("\n"));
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
    requires_reasoning_content_on_assistant_messages: bool,
}

fn compat_bool(model: &PiAiModel, key: &str, default: bool) -> bool {
    model
        .compat()
        .and_then(|compat| compat.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

fn openai_compat(model: &PiAiModel) -> OpenAiCompat {
    let base_url = model.base_url.as_deref().unwrap_or_default();
    let lower = base_url.to_ascii_lowercase();
    let nvidia = model.provider == "nvidia" || lower.contains("integrate.api.nvidia.com");
    let deepseek = model.provider == "deepseek" || lower.contains("deepseek.com");
    let zai = model.provider.starts_with("zai")
        || lower.contains("api.z.ai")
        || lower.contains("open.bigmodel.cn");
    let moonshot = model.provider.starts_with("moonshotai") || lower.contains("api.moonshot.");
    let together = model.provider == "together"
        || lower.contains("api.together.ai")
        || lower.contains("api.together.xyz");
    let ant_ling = model.provider == "ant-ling" || lower.contains("api.ant-ling.com");
    let xai = model.provider == "xai" || lower.contains("api.x.ai");
    let cloudflare = model.provider.starts_with("cloudflare-") || lower.contains("cloudflare.com");
    let nonstandard = nvidia
        || deepseek
        || zai
        || moonshot
        || together
        || ant_ling
        || xai
        || cloudflare
        || model.provider == "cerebras"
        || lower.contains("cerebras.ai")
        || model.provider == "opencode"
        || lower.contains("opencode.ai")
        || lower.contains("chutes.ai");
    let use_max_tokens = nvidia
        || deepseek
        || zai
        || moonshot
        || together
        || ant_ling
        || lower.contains("chutes.ai")
        || model.provider == "cloudflare-ai-gateway";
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
                || model.provider == "cloudflare-ai-gateway"),
        ),
        supports_developer_role: compat_bool(model, "supportsDeveloperRole", !nonstandard),
        supports_store: compat_bool(model, "supportsStore", !nonstandard),
        max_tokens_field: match explicit_field {
            Some("max_tokens") => "max_tokens",
            Some("max_completion_tokens") => "max_completion_tokens",
            _ if use_max_tokens => "max_tokens",
            _ => "max_completion_tokens",
        },
        requires_tool_result_name: compat_bool(model, "requiresToolResultName", false),
        requires_reasoning_content_on_assistant_messages: compat_bool(
            model,
            "requiresReasoningContentOnAssistantMessages",
            deepseek,
        ),
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn initial_output(model: &PiAiModel) -> PiAssistantMessage {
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
                caller_signal,
                requested_model,
                prefix_digest,
            ),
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

struct ParsedToolArguments {
    arguments: Value,
    error: Option<String>,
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

fn parse_json_with_repair(raw: &str) -> Result<Value, serde_json::Error> {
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

fn parse_tool_arguments(raw: &str) -> ParsedToolArguments {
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

fn text_of_content(content: &Value) -> String {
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

fn user_wire_content(content: &Value) -> Value {
    match content {
        Value::String(_) => content.clone(),
        Value::Array(parts) => Value::Array(parts.iter().filter_map(|part| {
            match part.get("type").and_then(Value::as_str) {
                Some("text") => part.get("text").and_then(Value::as_str).filter(|text| !text.is_empty())
                    .map(|text| json!({"type":"text","text":text})),
                Some("image") => Some(json!({"type":"image_url","image_url":{"url":format!("data:{};base64,{}", part.get("mimeType").and_then(Value::as_str).unwrap_or("application/octet-stream"), part.get("data").and_then(Value::as_str).unwrap_or_default())}})),
                _ => None,
            }
        }).collect()),
        _ => Value::Array(Vec::new()),
    }
}

/// Convert pi-ai's context vocabulary to Chat Completions messages. The
/// conversion preserves pi-ai's important wire distinctions: system prompt vs
/// in-history updates, plain assistant text, reasoning fields named by the
/// originating endpoint, tool calls, and tool-result messages.
pub fn openai_messages(context: &PrefixBoundContext, model: &PiAiModel) -> Vec<Value> {
    let compat = openai_compat(model);
    let instruction_role = if model.reasoning && compat.supports_developer_role {
        "developer"
    } else {
        "system"
    };
    let mut out = Vec::new();
    if let Some(system) = &context.context.system_prompt
        && !system.is_empty()
    {
        out.push(json!({"role":instruction_role,"content":system}));
    }
    for message in &context.context.messages {
        match message {
            PiMessage::System { content, .. } => {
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
                let mut wire = json!({"role":"assistant","content":if text.is_empty() { Value::Null } else { Value::String(text) }});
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
                let text = content
                    .iter()
                    .map(text_of_content)
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut wire = json!({"role":"tool","content":if text.is_empty() { "(no tool output)".into() } else { text },"tool_call_id":tool_call_id});
                if compat.requires_tool_result_name && !tool_name.is_empty() {
                    wire["name"] = Value::String(tool_name.clone());
                }
                out.push(wire);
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
    let messages = openai_messages(context, model);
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
    if let Some(tools) = &context.context.tools
        && !tools.is_empty()
    {
        body["tools"] = Value::Array(
            tools
                .iter()
                .map(|tool| {
                    json!({
                        "type":"function",
                        "function":tool,
                    })
                })
                .collect(),
        );
    }
    if model.reasoning
        && compat.supports_reasoning_effort
        && let Some(effort) = &options.reasoning
    {
        let mapped = model
            .thinking_level_map()
            .and_then(|map| map.get(effort))
            .and_then(Value::as_str)
            .unwrap_or(effort);
        body["reasoning_effort"] = Value::String(mapped.to_owned());
    }
    if let Some(sampling) = model.extra.get("samplingParams").and_then(Value::as_object) {
        for (key, value) in sampling {
            body[key] = value.clone();
        }
    }
    body
}

async fn bounded_error_body(response: reqwest::Response) -> String {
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

fn finish_error_chunk(message: impl Into<String>, code: &str) -> StreamChunk {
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
            user_agent: "deepseek-harness/0 (+https://github.com/deepseek-ai/deepseek-harness)"
                .into(),
            auth,
        }
    }
}

impl Default for NativeOpenAiPiAiRuntime {
    fn default() -> Self {
        Self {
            client: reqwest::Client::new(),
            user_agent: "deepseek-harness/0 (+https://github.com/deepseek-ai/deepseek-harness)"
                .into(),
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
        if model.api != "openai-completions" {
            return Err(LlmError::new(
                format!(
                    "pi-ai protocol \"{}\" has no Rust streaming implementation in the OpenAI completions runtime",
                    model.api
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
            let response = if let Some(token) = cancellation.clone() {
                tokio::select! {
                    _ = token.cancelled() => {
                        match assembler.finish_error("Request was aborted", true) {
                            Ok(chunks) => for chunk in chunks { yield chunk; },
                            Err(error) => yield finish_error_chunk(error.failure.message, "ABORTED"),
                        }
                        return;
                    }
                    response = request.send() => response,
                }
            } else {
                request.send().await
            };
            let response = match response {
                Ok(response) => response,
                Err(error) => {
                    let aborted = cancellation.as_ref().is_some_and(CancellationToken::is_cancelled);
                    let message = if aborted { "Request was aborted".into() } else { format!("pi-ai request failed: {error}") };
                    match assembler.finish_error(message, aborted) {
                        Ok(chunks) => for chunk in chunks { yield chunk; },
                        Err(error) => yield finish_error_chunk(error.failure.message, &error.failure.code),
                    }
                    return;
                }
            };
            if !response.status().is_success() {
                let status = response.status();
                let body = bounded_error_body(response).await;
                let message = format!("{status} {body}");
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
                        let message = if aborted { "Request was aborted".into() } else { format!("pi-ai stream transport failed: {error}") };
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
        let messages = openai_messages(&context, &model());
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
