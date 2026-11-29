use std::collections::BTreeMap;

use eventsource_stream::Eventsource;
use futures::{Stream, StreamExt};
use serde::Deserialize;
use serde_json::Value;

use super::{ProviderError, ProviderErrorKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatEvent {
    ReasoningDelta(String),
    TextDelta(String),
    ToolCallDelta {
        index: u32,
        id: Option<String>,
        name: Option<String>,
        arguments: Option<String>,
    },
    ToolCall(ToolCall),
    Usage(Usage),
    Finish(FinishReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub index: u32,
    pub id: String,
    pub name: String,
    /// Complete JSON object as it arrived (blank arguments become `{}`).
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    Other(String),
}

/// Canonical disjoint token buckets parsed from one OpenAI-compatible usage
/// object. `input_tokens` is the uncached prompt remainder exactly as in
/// pi-ai: providers report `prompt_tokens` as the complete prompt, while cache
/// hits and writes are disjoint rows subtracted into their own buckets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: Option<u64>,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

#[derive(Default, Deserialize)]
struct PromptUsageDetails {
    cached_tokens: Option<u64>,
    cache_write_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct UsageWire {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    prompt_tokens_details: Option<PromptUsageDetails>,
    prompt_cache_hit_tokens: Option<u64>,
    cached_tokens: Option<u64>,
}

impl<'de> Deserialize<'de> for Usage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = UsageWire::deserialize(deserializer)?;
        let details = wire.prompt_tokens_details.unwrap_or_default();
        let cache_read = details
            .cached_tokens
            .or(wire.prompt_cache_hit_tokens)
            .or(wire.cached_tokens)
            .unwrap_or(0);
        let cache_write = details.cache_write_tokens.unwrap_or(0);
        let input = wire
            .prompt_tokens
            .unwrap_or(0)
            .saturating_sub(cache_read)
            .saturating_sub(cache_write);
        let output = wire.completion_tokens.unwrap_or(0);
        Ok(Self {
            input_tokens: input,
            output_tokens: output,
            total_tokens: Some(
                input
                    .saturating_add(output)
                    .saturating_add(cache_read)
                    .saturating_add(cache_write),
            ),
            cache_read_tokens: cache_read,
            cache_write_tokens: cache_write,
        })
    }
}

#[derive(Deserialize)]
struct Chunk {
    choices: Option<Vec<Choice>>,
    usage: Option<Usage>,
    error: Option<Value>,
}

#[derive(Deserialize)]
struct Choice {
    index: u32,
    delta: Option<Delta>,
    finish_reason: Option<String>,
    usage: Option<Usage>,
}

#[derive(Default, Deserialize)]
struct Delta {
    content: Option<String>,
    reasoning_content: Option<String>,
    reasoning: Option<String>,
    reasoning_text: Option<String>,
    tool_calls: Option<Vec<ToolDelta>>,
}

#[derive(Deserialize)]
struct ToolDelta {
    index: u32,
    id: Option<String>,
    function: Option<FunctionDelta>,
}

#[derive(Default, Deserialize)]
struct FunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

#[derive(Default)]
struct PartialToolCall {
    id: String,
    name: String,
    arguments: String,
}

fn malformed() -> ProviderError {
    ProviderError::new(ProviderErrorKind::Parse)
}

// Deltas follow SSE frame order (reasoning, text, tool array order within a
// frame); completions follow tool index order, then usage and finish.
pub(super) fn decode<S, B>(bytes: S) -> impl Stream<Item = Result<ChatEvent, ProviderError>>
where
    S: Stream<Item = Result<B, reqwest::Error>>,
    B: AsRef<[u8]>,
{
    use eventsource_stream::EventStreamError;

    async_stream::try_stream! {
        let mut frames = std::pin::pin!(bytes.eventsource());
        let mut tools = BTreeMap::<u32, PartialToolCall>::new();
        let mut finish = None;
        let mut usage = None;
        let mut has_output = false;
        while let Some(frame) = frames.next().await {
            let frame = frame.map_err(|error| match error {
                EventStreamError::Transport(error) => ProviderError::transport(error),
                _ => malformed(),
            })?;
            if frame.data == "[DONE]" {
                break;
            }
            let chunk: Chunk = serde_json::from_str(&frame.data).map_err(|_| malformed())?;
            if let Some(error) = chunk.error {
                Err(ProviderError::in_band(&error))?;
            }
            if chunk.usage.is_none() && chunk.choices.is_none() {
                Err(malformed())?;
            }
            let has_chunk_usage = chunk.usage.is_some();
            if has_chunk_usage {
                usage = chunk.usage;
            }
            for choice in chunk.choices.into_iter().flatten().filter(|choice| choice.index == 0) {
                if finish.is_some() {
                    Err(malformed())?;
                }
                if !has_chunk_usage && choice.usage.is_some() {
                    usage = choice.usage;
                }
                let delta = choice.delta.unwrap_or_default();
                if let Some(reasoning) = [delta.reasoning_content, delta.reasoning, delta.reasoning_text]
                    .into_iter().flatten().find(|text| !text.is_empty())
                {
                    has_output = true;
                    yield ChatEvent::ReasoningDelta(reasoning);
                }
                if let Some(text) = delta.content.filter(|text| !text.is_empty()) {
                    has_output = true;
                    yield ChatEvent::TextDelta(text);
                }
                for tool in delta.tool_calls.into_iter().flatten() {
                    let part = tools.entry(tool.index).or_default();
                    let function = tool.function.unwrap_or_default();
                    if let Some(id) = tool.id.as_deref().filter(|id| !id.is_empty()) {
                        if !part.id.is_empty() && part.id != id {
                            Err(malformed())?;
                        }
                        part.id = id.into();
                    }
                    if let Some(name) = function.name.as_deref().filter(|name| !name.is_empty()) {
                        part.name = name.into();
                    }
                    if let Some(arguments) = &function.arguments {
                        part.arguments.push_str(arguments);
                    }
                    has_output = true;
                    yield ChatEvent::ToolCallDelta {
                        index: tool.index,
                        id: tool.id,
                        name: function.name,
                        arguments: function.arguments,
                    };
                }
                if choice.finish_reason.as_deref() == Some("network_error") {
                    Err(ProviderError::new(ProviderErrorKind::Network))?;
                }
                finish = choice.finish_reason.filter(|reason| !reason.is_empty()).map(|reason| match reason.as_str() {
                    "stop" | "end" => FinishReason::Stop,
                    "length" => FinishReason::Length,
                    "tool_calls" | "function_call" => FinishReason::ToolCalls,
                    "content_filter" => FinishReason::ContentFilter,
                    _ => FinishReason::Other(reason),
                });
            }
        }
        let finish = finish.ok_or_else(|| ProviderError::new(ProviderErrorKind::Network))?;
        if !has_output && finish == FinishReason::Stop {
            Err(ProviderError::new(ProviderErrorKind::EmptyResponse))?;
        }
        if finish == FinishReason::ToolCalls && tools.is_empty() {
            Err(malformed())?;
        }
        if matches!(finish, FinishReason::Stop | FinishReason::ToolCalls) {
            let completed = tools.into_iter().map(|(index, part)| {
                let arguments = if part.arguments.trim().is_empty() { "{}".into() } else { part.arguments };
                if part.id.is_empty() || part.name.is_empty()
                    || serde_json::from_str::<serde_json::Map<String, Value>>(&arguments).is_err()
                {
                    return Err(malformed());
                }
                Ok(ToolCall { index, id: part.id, name: part.name, arguments })
            }).collect::<Result<Vec<_>, _>>()?;
            for tool in completed {
                yield ChatEvent::ToolCall(tool);
            }
        }
        if let Some(usage) = usage {
            yield ChatEvent::Usage(usage);
        }
        yield ChatEvent::Finish(finish);
    }
}
