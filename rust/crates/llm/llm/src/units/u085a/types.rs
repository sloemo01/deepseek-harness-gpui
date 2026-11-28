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
    ContentBlock, ReplayEnvelope, StreamChunk, SystemPromptUpdate, TokenUsage, ToolCallBlock, ToolHistory, ToolHistoryUpdate, ToolSchema,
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

