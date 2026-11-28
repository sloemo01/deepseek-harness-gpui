//! Conversation contract, registry, input-policy, prompt, and stop-sequence port.
//!
//! Cross-lane service seams are narrow traits documented in the modules;
//! GPUI rendering lives in `u125a` and `u119c`. Canonical data types already
//! owned by earlier conversation units are re-exported rather than duplicated.

pub mod contracts;
pub mod decorations;
pub mod image_labels;
pub mod input;
pub mod prompt;
pub mod registries;
pub mod shortcut;
pub mod stop;

pub use crate::units::u117c::context_meter::{
    ContextOccupancy, ContextPressureProjection, context_occupancy,
};
pub use crate::units::u117c::session::ViewTab;
pub use crate::units::u121a::{ContextProducerView, ContextRole, KnownContextForm};
pub use crate::units::u121b::{PositionedSystem, SystemPromptState, inspect_system_prompt};
pub use crate::units::u125a::{ConversationStoreState, ConversationViewRequest};
pub use crate::units::u125b::ConversationPhase;
pub use contracts::{
    CONTEXT_BREAKDOWN_KEY, CONTEXT_PRESSURE_KEY, ComposerBlock, TextInteractionTrigger,
    decode_context_breakdown, decode_context_pressure, select_context_breakdown,
    select_context_pressure,
};
pub use decorations::{TextRefRange, scan_text_refs};
pub use image_labels::{
    attachment_error_text, attachment_error_text_for_language, image_size_text,
};
pub use input::{
    BUSY_ENTER_FIELD, CONVERSATION_SETTINGS_NAMESPACE, ComposerBlockRegistry,
    ComposerSubmissionPolicy, ComposerSubmitGesture, ConversationHostConfig, ConversationSettings,
    ConversationSettingsForm, DEFAULT_BUSY_ENTER_BEHAVIOR, ProductAnalyticsSink,
    decode_conversation_settings, report_message_submission, resolve_submit_mode,
};
pub use prompt::{
    serialize_draft_prompt_async, serialize_draft_prompt_with, serialize_reference_free_draft,
};
pub use registries::{
    ConversationDefinitionRegistry, ConversationEventDefinition, ConversationEventRegistry,
    ConversationEventRoute, ConversationGroupRegistry, ConversationInteractionRegistry,
    ConversationMatchResult, ConversationMatchRole, ConversationViewRegistry, EffectScope,
    LocalEffectScope, RegistrationDisposer, TargetedDefinition, TextInteractionDefinition,
    TextInteractionGesture, TextInteractionRequest, UserTextEvaluator, UserTextRegistry,
};
pub use shortcut::{EscapeKeyEvent, EscapeSessionBinding, EscapeShortcut, EscapeTargetFacts};
pub use stop::{StopSequence, StopTarget};
