//! Legacy error-plane shim: the canonical error vocabulary is single-owned by
//! `u085c` (oracle `error.ts`) and re-exported here only while legacy consumer
//! import paths are rewritten.

pub use crate::units::u085c::error::{
    ACCOUNT_QUOTA_EXCEEDED_CODE, CONTEXT_WINDOW_EXCEEDED_CODE, EMPTY_RESPONSE_CODE,
    IMAGE_OFFLOAD_REQUIRED_CODE, INVALID_CREDENTIAL_CODE, LlmError, LlmErrorOptions,
    QUOTA_EXCEEDED_CODE, RETRY_CODE_CHOICES, error_chain, is_context_window_exceeded_error,
    is_quota_exceeded_error, normalize_llm_failure,
};
