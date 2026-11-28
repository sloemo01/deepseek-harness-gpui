//! Legacy retry-policy compatibility surface.

// Compile-time dedup: oracle `retry-policy.ts` is single-owned by the canonical
// u085b data plane and re-exported here only for legacy consumer paths.
pub use crate::units::u085b::retry_policy::{
    BackoffConfig, ResolvedRetryBackoff, ResolvedRetryPolicy, RetryPolicyConfig, RetryPolicyError,
    resolve_retry_policy, resolve_retry_policy_json, retry_policy_schema,
    DEFAULT_INITIAL_DELAY_MS, DEFAULT_JITTER_RATIO, DEFAULT_MAX_DELAY_MS, DEFAULT_MAX_RETRIES,
    DEFAULT_RETRYABLE_CODES, MAX_SAFE_INTEGER, MAX_TIMER_DELAY_MS, RETRY_CODE_CHOICES,
};
