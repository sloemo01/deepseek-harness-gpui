//! Configuration vocabulary for the replay-aware basic compaction backend.
//!
//! The field names intentionally mirror the TypeScript plugin configuration in
//! `packages/compaction/compaction-basic`.  They serialize in camelCase so a
//! migrated `cordis.yml` overlay keeps the same externally visible shape.

use serde::{Deserialize, Serialize};

/// Budgets for a long tool result in a summary request, in characters. An
/// omitted field keeps the next wider scope's value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolResultLimitsConfig {
    /// Cut a result longer than this. Defaults to `2048`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold_chars: Option<u64>,
    /// Leading characters kept. Defaults to `1536`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_chars: Option<u64>,
    /// Trailing characters kept. Defaults to `448`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail_chars: Option<u64>,
}

/// Merged and checked [`ToolResultLimitsConfig`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResultLimits {
    pub threshold_chars: u64,
    pub head_chars: u64,
    pub tail_chars: u64,
}

/// Policy fields shared by the default policy and exact model overrides.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CompactionPolicyConfig {
    /// Window fraction for pressure; capped at context window minus
    /// `headroom_tokens`. Defaults to `0.9`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold_ratio: Option<f64>,
    /// Tokens of the context window the pressure trigger keeps free.
    /// Defaults to `32768`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom_tokens: Option<u64>,
    /// Recent context retained as a fraction of context window minus reserved
    /// output tokens. Defaults to `0.16`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_ratio: Option<f64>,
    /// Absolute recent-context budget; mutually exclusive with `retain_ratio`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_tokens: Option<u64>,
    /// Keep the newest messages as they are instead of quoting them in the
    /// checkpoint; the retention settings apply only then. Defaults to `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_tail: Option<bool>,
    /// Most tokens of the quote as a fraction of the context window.
    /// Defaults to `0.16`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote_ratio: Option<f64>,
    /// Most tokens of the quote; `0` quotes nothing. Defaults to `32768`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote_tokens: Option<u64>,
    /// Put the quote before the summary instead of after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote_before_summary: Option<bool>,
    /// Quote tool calls whose result is an error too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_failed_tool_calls: Option<bool>,
    /// Summary provider; set together with `summarization_model`, or inherit
    /// the conversation target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summarization_provider: Option<String>,
    /// Summary model; set together with `summarization_provider`, or inherit
    /// the conversation target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summarization_model: Option<String>,
    /// Provider generation cap for summarization, lowered to the room the
    /// input leaves. Defaults to a configured `headroom_tokens`, else `65536`;
    /// an explicit cap must be positive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    /// Smallest output a summary request is sent with. Defaults to `16384`, or
    /// `max_tokens` when that is lower.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_summary_tokens: Option<u64>,
    /// How often one summary may drop its oldest messages because its request
    /// does not fit the window; `0` never drops. Defaults to `3`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_summary_omissions: Option<u64>,
    /// Budgets for the one resend that cuts long tool results in the request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_tool_result_limits: Option<ToolResultLimitsConfig>,
    /// Failures in a row after which step-boundary compaction pauses until one
    /// succeeds or the model changes. Defaults to `3`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_pressure_failures: Option<u64>,
    /// Accepted for older profiles and not used: each check summarizes once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compaction_retries: Option<u64>,
    /// Maximum retries after canonical context overflow; `0` disables
    /// recovery. Defaults to `1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_overflow_retries: Option<u64>,
}

/// Exact provider/model override merged over the default compaction policy.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelCompactPolicyConfig {
    /// Registered provider route to match.
    pub provider: String,
    /// Exact routed model id to match within `provider`.
    pub model: String,
    #[serde(flatten)]
    pub policy: CompactionPolicyConfig,
}

/// Basic compaction configuration with an optional exact-target policy table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BasicCompactionConfig {
    #[serde(flatten)]
    pub policy: CompactionPolicyConfig,
    /// Exact provider/model overrides; duplicate targets fail plugin load.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub model_policies: Vec<ModelCompactPolicyConfig>,
    /// Enable automatic step-boundary pressure and overflow-recovery listeners.
    /// Defaults to `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
}

/// Exactly one validated retention form.  The struct keeps both optional fields
/// so its JSON representation remains the TypeScript shape rather than adding a
/// Rust-only discriminant.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRetention {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_tokens: Option<u64>,
}

impl ResolvedRetention {
    pub fn ratio(value: f64) -> Self {
        Self {
            retain_ratio: Some(value),
            retain_tokens: None,
        }
    }

    pub fn tokens(value: u64) -> Self {
        Self {
            retain_ratio: None,
            retain_tokens: Some(value),
        }
    }
}

/// Validated immutable config whose target-specific defaults remain unresolved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedConfig {
    pub threshold_ratio: f64,
    pub headroom_tokens: u64,
    #[serde(flatten)]
    pub retention: ResolvedRetention,
    pub retain_tail: bool,
    pub quote_ratio: f64,
    pub quote_tokens: u64,
    pub quote_before_summary: bool,
    pub include_failed_tool_calls: bool,
    pub summarization_provider: String,
    pub summarization_model: String,
    pub max_tokens: u64,
    pub min_summary_tokens: u64,
    pub max_summary_omissions: u64,
    pub summary_tool_result_limits: ToolResultLimits,
    pub max_pressure_failures: u64,
    pub compaction_retries: u64,
    pub max_overflow_retries: u64,
    #[serde(default)]
    pub model_policies: Vec<ModelCompactPolicyConfig>,
    pub auto: bool,
}

/// Exact provider/model route used by a request or a summary call.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteTarget {
    pub provider: String,
    pub model: String,
}

/// Fully merged policy for one routed conversation target, before capacity scaling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedTargetPolicy {
    pub target: RouteTarget,
    pub threshold_ratio: f64,
    pub headroom_tokens: u64,
    #[serde(flatten)]
    pub retention: ResolvedRetention,
    pub retain_tail: bool,
    pub quote_ratio: f64,
    pub quote_tokens: u64,
    pub quote_before_summary: bool,
    pub include_failed_tool_calls: bool,
    pub summarization_provider: String,
    pub summarization_model: String,
    pub max_tokens: u64,
    pub min_summary_tokens: u64,
    pub max_summary_omissions: u64,
    pub summary_tool_result_limits: ToolResultLimits,
    pub max_pressure_failures: u64,
    pub compaction_retries: u64,
    pub max_overflow_retries: u64,
}

/// One routed model's concrete pressure and retention budget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedCompactSpec {
    pub target: RouteTarget,
    /// Adapter-declared full window.
    pub context_window: u64,
    pub threshold_ratio: f64,
    pub threshold_tokens: u64,
    pub retain_tokens: u64,
    pub retain_tail: bool,
    pub quote_ratio: f64,
    pub quote_tokens: u64,
    pub quote_before_summary: bool,
    pub include_failed_tool_calls: bool,
    pub summarization_provider: String,
    pub summarization_model: String,
    pub max_tokens: u64,
    pub min_summary_tokens: u64,
    pub max_summary_omissions: u64,
    pub summary_tool_result_limits: ToolResultLimits,
    pub max_pressure_failures: u64,
    pub compaction_retries: u64,
    pub max_overflow_retries: u64,
}
