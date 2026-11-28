//! Legacy message-plane shim: the canonical message vocabulary is single-owned
//! by `u085b` (oracle `message.ts`) and re-exported here only while legacy
//! consumer import paths are rewritten.

pub use crate::units::u085b::message::{
    AssistantProviderMetadata, CONTEXT_SUMMARY_MAX_CHARS, ContextForm, ContextFormed,
    ContextSnapshotSection, ExtractTextOptions, Message, MessageSource, NewMessage, RequestMessage,
    RequestUserInput, SystemPromptSectionState, ToolResultMessageInput, bound_context_summary,
    create_assistant_message, create_developer_message, create_message, create_system_message,
    create_tool_result_message, create_user_message, extract_text_content, freeze_message,
};
