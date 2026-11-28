//! Canonical provider-neutral LLM vocabulary and exact JSON wire shapes.

use serde::{Deserialize, Serialize};
use serde_json::Value;

// Compile-time dedup: types wire-identical to the canonical u085b data plane
// are single-owned there and re-exported here only for legacy consumer paths.
pub use crate::units::u085b::types::{
    LlmConfigurableProvider, LlmModelBadge, LlmModelBadgeTone, LlmModelDiscoveryRequest,
    LlmModelInfo, LlmModelReasoningInfo, LlmNativeAuth, LlmProviderInfo, LlmReasoningEffortInfo,
    FinishReason, ImageBudgetRepresentation, LlmDiscoveredModel, LlmFailure, LlmImageRequestBudget,
    LlmImageRequestPrice, LlmModelContext, LlmResolvedModelInfo, LocalizedText, ModelModality,
    ReplayEnvelope, SystemPromptUpdate, TokenUsage, ToolHistory, ToolHistoryUpdate, ToolSchema,
    ToolUpdate,
};

/// Stable identity carried by one message across inbox, log, and model-request boundaries.
pub type MessageId = String;
/// Correlates a model-issued tool call with its result.
pub type ToolCallId = String;
/// Provider-issued request identifier retained for diagnostics.
pub type ProviderRequestId = String;
/// Identity of one model streaming attempt.
pub type LlmAttemptId = String;
/// Adapter-owned identifier for one selectable reasoning effort.
pub type ReasoningEffortId = String;

/// Attachment identity contract: LLM content carries the attachment service's
/// durable types unchanged. The oracle imports `FileAttachmentRef` and
/// `ImageAttachmentRef` from `@deepseek-ai/dsh-attachment` rather than declaring
/// a parallel LLM copy; request versions and projection targets have the same
/// single owner. LLM code re-exports them only for provider ergonomics.
pub use dsh_attachment_attachment::units::u009a::types::{
    AttachmentId, FileAttachmentRef, ImageAttachmentRef, ImageMediaType, ImageRequestTarget,
    ImageVariantId, RequestImageAttachment,
};

/// Merge-extensible model content. Unknown future blocks are retained losslessly.
#[derive(Clone, Debug, PartialEq)]
pub enum ContentBlock {
    Text {
        text: String,
    },
    Reasoning {
        text: String,
    },
    Image {
        attachment: ImageAttachmentRef,
        offloaded: Option<bool>,
    },
    File {
        attachment: FileAttachmentRef,
    },
    ToolCall {
        id: ToolCallId,
        name: String,
        arguments: String,
    },
    ToolAddition {
        tool_name: String,
    },
    ToolRemoval {
        tool_name: String,
    },
    Other(Value),
}

impl Serialize for ContentBlock {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::Text { text } => serde_json::json!({"type":"text","text":text}),
            Self::Reasoning { text } => serde_json::json!({"type":"reasoning","text":text}),
            Self::Image {
                attachment,
                offloaded,
            } => {
                let mut value = serde_json::json!({"type":"image","attachment":attachment});
                if let Some(offloaded) = offloaded {
                    value["offloaded"] = serde_json::json!(offloaded);
                }
                value
            }
            Self::File { attachment } => serde_json::json!({"type":"file","attachment":attachment}),
            Self::ToolCall {
                id,
                name,
                arguments,
            } => serde_json::json!({"type":"tool-call","id":id,"name":name,"arguments":arguments}),
            Self::ToolAddition { tool_name } => {
                serde_json::json!({"type":"tool-addition","toolName":tool_name})
            }
            Self::ToolRemoval { tool_name } => {
                serde_json::json!({"type":"tool-removal","toolName":tool_name})
            }
            Self::Other(value) => value.clone(),
        };
        value.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ContentBlock {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let error =
            |message: &str| serde::de::Error::custom(format!("invalid content block: {message}"));
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let string = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        match kind {
            "text" => Ok(Self::Text {
                text: string("text").ok_or_else(|| error("text requires text"))?,
            }),
            "reasoning" => Ok(Self::Reasoning {
                text: string("text").ok_or_else(|| error("reasoning requires text"))?,
            }),
            "image" => Ok(Self::Image {
                attachment: serde_json::from_value(
                    value
                        .get("attachment")
                        .cloned()
                        .ok_or_else(|| error("image requires attachment"))?,
                )
                .map_err(serde::de::Error::custom)?,
                offloaded: value.get("offloaded").and_then(Value::as_bool),
            }),
            "file" => Ok(Self::File {
                attachment: serde_json::from_value(
                    value
                        .get("attachment")
                        .cloned()
                        .ok_or_else(|| error("file requires attachment"))?,
                )
                .map_err(serde::de::Error::custom)?,
            }),
            "tool-call" => Ok(Self::ToolCall {
                id: string("id").ok_or_else(|| error("tool-call requires id"))?,
                name: string("name").ok_or_else(|| error("tool-call requires name"))?,
                arguments: string("arguments")
                    .ok_or_else(|| error("tool-call requires arguments"))?,
            }),
            "tool-addition" => Ok(Self::ToolAddition {
                tool_name: string("toolName")
                    .ok_or_else(|| error("tool-addition requires toolName"))?,
            }),
            "tool-removal" => Ok(Self::ToolRemoval {
                tool_name: string("toolName")
                    .ok_or_else(|| error("tool-removal requires toolName"))?,
            }),
            _ => Ok(Self::Other(value)),
        }
    }
}

impl ContentBlock {
    pub fn block_type(&self) -> &str {
        match self {
            Self::Text { .. } => "text",
            Self::Reasoning { .. } => "reasoning",
            Self::Image { .. } => "image",
            Self::File { .. } => "file",
            Self::ToolCall { .. } => "tool-call",
            Self::ToolAddition { .. } => "tool-addition",
            Self::ToolRemoval { .. } => "tool-removal",
            Self::Other(value) => value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown"),
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text { text } | Self::Reasoning { text } => Some(text),
            _ => None,
        }
    }

    pub fn is_image(&self) -> bool {
        matches!(self, Self::Image { .. })
    }
    pub fn is_file(&self) -> bool {
        matches!(self, Self::File { .. })
    }

    pub fn as_image(&self) -> Option<(&ImageAttachmentRef, bool)> {
        match self {
            Self::Image {
                attachment,
                offloaded,
            } => Some((attachment, *offloaded == Some(true))),
            _ => None,
        }
    }

    pub fn as_file(&self) -> Option<&FileAttachmentRef> {
        match self {
            Self::File { attachment } => Some(attachment),
            _ => None,
        }
    }
}

/// Raw streaming protocol emitted by adapters.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum StreamChunk {
    #[serde(rename = "block-start")]
    BlockStart {
        index: usize,
        #[serde(rename = "blockType")]
        block_type: String,
    },
    #[serde(rename = "text-delta")]
    TextDelta { index: usize, text: String },
    #[serde(rename = "reasoning-delta")]
    ReasoningDelta { index: usize, text: String },
    #[serde(rename = "tool-call-delta")]
    ToolCallDelta {
        index: usize,
        id: ToolCallId,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(rename = "argumentsDelta")]
        arguments_delta: String,
    },
    #[serde(rename = "block-end")]
    BlockEnd { index: usize, block: ContentBlock },
    #[serde(rename = "usage")]
    Usage { usage: TokenUsage },
    #[serde(rename = "finish")]
    Finish {
        reason: FinishReason,
        #[serde(skip_serializing_if = "Option::is_none", rename = "replayState")]
        replay_state: Option<ReplayEnvelope>,
    },
}

impl StreamChunk {
    pub fn chunk_type(&self) -> &'static str {
        match self {
            Self::BlockStart { .. } => "block-start",
            Self::TextDelta { .. } => "text-delta",
            Self::ReasoningDelta { .. } => "reasoning-delta",
            Self::ToolCallDelta { .. } => "tool-call-delta",
            Self::BlockEnd { .. } => "block-end",
            Self::Usage { .. } => "usage",
            Self::Finish { .. } => "finish",
        }
    }
}

