//! Load-time validation and routed-model policy resolution.

use serde_json::Value;
use thiserror::Error;

use super::output_cap::fitted_output_cap;
use super::types::{
    BasicCompactionConfig, CompactionPolicyConfig, ModelCompactPolicyConfig, ResolvedCompactSpec,
    ResolvedConfig, ResolvedRetention, ResolvedTargetPolicy, RouteTarget, ToolResultLimits,
    ToolResultLimitsConfig,
};

/// Default request-pressure fraction for every routed model.
pub const DEFAULT_THRESHOLD_RATIO: f64 = 0.9;
/// Default verbatim-tail fraction for every routed model.
pub const DEFAULT_RETAIN_RATIO: f64 = 0.16;
/// Default tokens of the context window the pressure trigger keeps free.
pub const DEFAULT_HEADROOM_TOKENS: u64 = 32_768;
/// Default largest quote of the newest messages, as a fraction of the window.
pub const DEFAULT_QUOTE_RATIO: f64 = 0.16;
/// Default largest quote of the newest messages in tokens.
pub const DEFAULT_QUOTE_TOKENS: u64 = 32_768;
/// Default summary output cap when neither a cap nor a headroom is configured.
pub const DEFAULT_SUMMARY_TOKENS: u64 = 65_536;
const DEFAULT_MIN_SUMMARY_TOKENS: u64 = 16_384;
pub(super) const DEFAULT_MAX_SUMMARY_OMISSIONS: u64 = 3;
pub(super) const DEFAULT_SUMMARY_TOOL_RESULT_LIMITS: ToolResultLimits = ToolResultLimits {
    threshold_chars: 2_048,
    head_chars: 1_536,
    tail_chars: 448,
};
/// Length of the marker the tool-result pruner puts between head and tail.
const PRUNE_MARKER_CHARS: u64 = 39;

const POLICY_CONFIG_KEYS: &[&str] = &[
    "thresholdRatio",
    "headroomTokens",
    "retainRatio",
    "retainTokens",
    "retainTail",
    "quoteRatio",
    "quoteTokens",
    "quoteBeforeSummary",
    "includeFailedToolCalls",
    "summarizationProvider",
    "summarizationModel",
    "maxTokens",
    "minSummaryTokens",
    "maxSummaryOmissions",
    "summaryToolResultLimits",
    "maxPressureFailures",
    "compactionRetries",
    "maxOverflowRetries",
];

/// Target-specific pressure configuration failure eligible for warning suppression.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{message}")]
pub struct TargetPressureConfigError {
    /// Exact provider/model route used as the warning key.
    pub target_key: String,
    /// Actionable configuration failure detail.
    pub message: String,
}

impl TargetPressureConfigError {
    pub fn new(target_key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            target_key: target_key.into(),
            message: message.into(),
        }
    }
}

/// Configuration validation failure.  Messages intentionally match the TypeScript
/// implementation because plugin-load diagnostics are user-visible behavior.
#[derive(Debug, Error, PartialEq)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    TargetPressure(#[from] TargetPressureConfigError),
}

type ConfigResult<T> = Result<T, ConfigError>;

fn invalid<T>(message: impl Into<String>) -> ConfigResult<T> {
    Err(ConfigError::Invalid(message.into()))
}

/// Resolve and validate service defaults plus exact-target partial overrides.
pub fn resolve_config(config: &BasicCompactionConfig) -> ConfigResult<ResolvedConfig> {
    validate_policy(&config.policy, "BasicCompactionConfig")?;
    if let Some(auto) = config.auto {
        let _ = auto;
    }

    let headroom_tokens = config
        .policy
        .headroom_tokens
        .unwrap_or(DEFAULT_HEADROOM_TOKENS);
    let max_tokens = config
        .policy
        .max_tokens
        .or(config.policy.headroom_tokens)
        .unwrap_or(DEFAULT_SUMMARY_TOKENS);
    assert_positive_integer(
        "BasicCompactionConfig.maxTokens (explicit or from headroomTokens)",
        max_tokens,
    )?;
    let threshold_ratio = config
        .policy
        .threshold_ratio
        .unwrap_or(DEFAULT_THRESHOLD_RATIO);
    let retention = resolve_retention(
        &config.policy,
        ResolvedRetention::ratio(DEFAULT_RETAIN_RATIO),
    );
    validate_ratio_retention(threshold_ratio, retention, "BasicCompactionConfig")?;
    let min_summary_tokens = resolve_min_summary_tokens(
        "BasicCompactionConfig",
        config.policy.min_summary_tokens,
        max_tokens,
    )?;
    let summary_tool_result_limits = resolve_tool_result_limits(
        "BasicCompactionConfig",
        DEFAULT_SUMMARY_TOOL_RESULT_LIMITS,
        config.policy.summary_tool_result_limits,
    )?;
    let mut model_policies = resolve_model_policies(&config.model_policies)?;
    for (index, policy) in model_policies.iter_mut().enumerate() {
        if policy.policy.max_tokens.is_none()
            && config.policy.max_tokens.is_none()
            && policy.policy.headroom_tokens.is_some()
        {
            policy.policy.max_tokens = policy.policy.headroom_tokens;
        }
        assert_positive_integer(
            &format!(
                "BasicCompactionConfig: modelPolicies[{index}].maxTokens (explicit or from headroomTokens)"
            ),
            policy.policy.max_tokens.unwrap_or(max_tokens),
        )?;
        validate_ratio_retention(
            policy.policy.threshold_ratio.unwrap_or(threshold_ratio),
            resolve_retention(&policy.policy, retention),
            &format!("BasicCompactionConfig: modelPolicies[{index}]"),
        )?;
        policy.policy.min_summary_tokens = Some(resolve_min_summary_tokens(
            &format!("BasicCompactionConfig: modelPolicies[{index}]"),
            policy.policy.min_summary_tokens.or(config.policy.min_summary_tokens),
            policy.policy.max_tokens.unwrap_or(max_tokens),
        )?);
        resolve_tool_result_limits(
            &format!("BasicCompactionConfig: modelPolicies[{index}]"),
            summary_tool_result_limits,
            policy.policy.summary_tool_result_limits,
        )?;
    }

    Ok(ResolvedConfig {
        threshold_ratio,
        headroom_tokens,
        retention,
        retain_tail: config.policy.retain_tail.unwrap_or(false),
        quote_ratio: config.policy.quote_ratio.unwrap_or(DEFAULT_QUOTE_RATIO),
        quote_tokens: config.policy.quote_tokens.unwrap_or(DEFAULT_QUOTE_TOKENS),
        quote_before_summary: config.policy.quote_before_summary.unwrap_or(false),
        include_failed_tool_calls: config.policy.include_failed_tool_calls.unwrap_or(false),
        summarization_provider: config
            .policy
            .summarization_provider
            .clone()
            .unwrap_or_default(),
        summarization_model: config
            .policy
            .summarization_model
            .clone()
            .unwrap_or_default(),
        max_tokens,
        min_summary_tokens,
        max_summary_omissions: config
            .policy
            .max_summary_omissions
            .unwrap_or(DEFAULT_MAX_SUMMARY_OMISSIONS),
        summary_tool_result_limits,
        max_pressure_failures: config.policy.max_pressure_failures.unwrap_or(3),
        compaction_retries: config.policy.compaction_retries.unwrap_or(1),
        max_overflow_retries: config.policy.max_overflow_retries.unwrap_or(1),
        model_policies,
        auto: config.auto.unwrap_or(true),
    })
}

/// Resolve untrusted plugin JSON while rejecting stale or misspelled keys before
/// defaults can hide them.  This is the parser boundary; typed Rust callers can
/// use [`resolve_config`] directly.
pub fn resolve_config_value(value: &Value) -> ConfigResult<ResolvedConfig> {
    let object = value
        .as_object()
        .ok_or_else(|| ConfigError::Invalid("BasicCompactionConfig must be an object".into()))?;
    validate_keys(
        object.keys().map(String::as_str),
        &[POLICY_CONFIG_KEYS, &["modelPolicies", "auto"]].concat(),
        "BasicCompactionConfig",
    )?;
    let config: BasicCompactionConfig = serde_json::from_value(value.clone())
        .map_err(|error| ConfigError::Invalid(format!("BasicCompactionConfig: {error}")))?;

    if let Some(raw_policies) = object.get("modelPolicies") {
        let array = raw_policies.as_array().ok_or_else(|| {
            ConfigError::Invalid("BasicCompactionConfig: modelPolicies must be an array".into())
        })?;
        for (index, raw) in array.iter().enumerate() {
            let name = format!("BasicCompactionConfig: modelPolicies[{index}]");
            let policy_object = raw
                .as_object()
                .ok_or_else(|| ConfigError::Invalid(format!("{name} must be an object")))?;
            validate_keys(
                policy_object.keys().map(String::as_str),
                &[&["provider", "model"][..], POLICY_CONFIG_KEYS].concat(),
                &name,
            )?;
        }
    }
    resolve_config(&config)
}

/// Merge the exact provider/model override over the validated default policy.
pub fn resolve_target_policy(
    config: &ResolvedConfig,
    target: &RouteTarget,
) -> ResolvedTargetPolicy {
    let policy_override = config
        .model_policies
        .iter()
        .find(|policy| policy.provider == target.provider && policy.model == target.model);
    let empty = CompactionPolicyConfig::default();
    let over = policy_override
        .map(|policy| &policy.policy)
        .unwrap_or(&empty);
    ResolvedTargetPolicy {
        target: target.clone(),
        threshold_ratio: over.threshold_ratio.unwrap_or(config.threshold_ratio),
        headroom_tokens: over.headroom_tokens.unwrap_or(config.headroom_tokens),
        retention: resolve_retention(over, config.retention),
        retain_tail: over.retain_tail.unwrap_or(config.retain_tail),
        quote_ratio: over.quote_ratio.unwrap_or(config.quote_ratio),
        quote_tokens: over.quote_tokens.unwrap_or(config.quote_tokens),
        quote_before_summary: over.quote_before_summary.unwrap_or(config.quote_before_summary),
        include_failed_tool_calls: over
            .include_failed_tool_calls
            .unwrap_or(config.include_failed_tool_calls),
        summarization_provider: over
            .summarization_provider
            .clone()
            .unwrap_or_else(|| config.summarization_provider.clone()),
        summarization_model: over
            .summarization_model
            .clone()
            .unwrap_or_else(|| config.summarization_model.clone()),
        max_tokens: over.max_tokens.unwrap_or(config.max_tokens),
        min_summary_tokens: over.min_summary_tokens.unwrap_or(config.min_summary_tokens),
        max_summary_omissions: over
            .max_summary_omissions
            .unwrap_or(config.max_summary_omissions),
        summary_tool_result_limits: merge_tool_result_limits(
            config.summary_tool_result_limits,
            over.summary_tool_result_limits,
        ),
        max_pressure_failures: over
            .max_pressure_failures
            .unwrap_or(config.max_pressure_failures),
        compaction_retries: over.compaction_retries.unwrap_or(config.compaction_retries),
        max_overflow_retries: over
            .max_overflow_retries
            .unwrap_or(config.max_overflow_retries),
    }
}

/// Scale one routed policy into concrete token budgets for its model capacity.
///
/// Pressure is capped by both the window fraction and the window less
/// compaction headroom; the routed output reservation is not deducted, since a
/// request's output cap is lowered to the room its input leaves. Unless a
/// summary model is configured, the room above the trigger must give a summary
/// `min_summary_tokens` of output. A retention ratio scales the window less the
/// output reservation.
pub fn resolve_compact_spec(
    policy: &ResolvedTargetPolicy,
    context_window: u64,
    reserved_completion_tokens: u64,
) -> Result<ResolvedCompactSpec, TargetPressureConfigError> {
    let target_key = format!("{}/{}", policy.target.provider, policy.target.model);
    if context_window == 0 {
        return Err(TargetPressureConfigError::new(
            target_key,
            format!(
                "BasicCompactionConfig: contextWindow ({context_window}) must be a positive integer"
            ),
        ));
    }
    let pressure_budget_tokens = context_window.saturating_sub(policy.headroom_tokens);
    if pressure_budget_tokens == 0 {
        return Err(TargetPressureConfigError::new(
            target_key.clone(),
            format!(
                "compaction-basic: {target_key} keeps {} headroom tokens free of its {context_window}-token context window, leaving no pressure budget; reduce compaction headroomTokens or configure a larger adapter model contextWindow",
                policy.headroom_tokens
            ),
        ));
    }
    let threshold_tokens = ((context_window as f64 * policy.threshold_ratio).floor() as u64)
        .min(pressure_budget_tokens);
    if policy.summarization_provider.is_empty() {
        let summary_tokens = fitted_output_cap(policy.max_tokens, context_window, threshold_tokens);
        if summary_tokens < policy.min_summary_tokens {
            return Err(TargetPressureConfigError::new(
                target_key.clone(),
                format!(
                    "compaction-basic: {target_key} compacts at {threshold_tokens} tokens of its {context_window}-token context window, which leaves a summary at most {summary_tokens} output tokens, fewer than minSummaryTokens ({}); raise compaction headroomTokens, lower thresholdRatio, or lower minSummaryTokens",
                    policy.min_summary_tokens
                ),
            ));
        }
    }
    let message_budget_tokens = context_window.saturating_sub(reserved_completion_tokens);
    let retain_tokens = match policy.retention.retain_tokens {
        Some(tokens) => tokens,
        None => (message_budget_tokens as f64 * policy.retention.retain_ratio.unwrap_or(0.0))
            .floor() as u64,
    };
    if retain_tokens >= threshold_tokens {
        return Err(TargetPressureConfigError::new(
            target_key.clone(),
            format!(
                "BasicCompactionConfig: {target_key} retainTokens ({retain_tokens}) must be less than threshold tokens {threshold_tokens}"
            ),
        ));
    }
    Ok(ResolvedCompactSpec {
        target: policy.target.clone(),
        context_window,
        threshold_ratio: policy.threshold_ratio,
        threshold_tokens,
        retain_tokens,
        retain_tail: policy.retain_tail,
        quote_ratio: policy.quote_ratio,
        quote_tokens: resolve_quote_tokens(policy, Some(context_window)),
        quote_before_summary: policy.quote_before_summary,
        include_failed_tool_calls: policy.include_failed_tool_calls,
        summarization_provider: policy.summarization_provider.clone(),
        summarization_model: policy.summarization_model.clone(),
        max_tokens: policy.max_tokens,
        min_summary_tokens: policy.min_summary_tokens,
        max_summary_omissions: policy.max_summary_omissions,
        summary_tool_result_limits: policy.summary_tool_result_limits,
        max_pressure_failures: policy.max_pressure_failures,
        compaction_retries: policy.compaction_retries,
        max_overflow_retries: policy.max_overflow_retries,
    })
}

/// Most tokens a checkpoint may quote: the smaller of the absolute cap and the
/// share of the window; nothing when the newest messages stay as they are.
pub fn resolve_quote_tokens(policy: &ResolvedTargetPolicy, context_window: Option<u64>) -> u64 {
    if policy.retain_tail {
        return 0;
    }
    match context_window {
        Some(window) => policy.quote_tokens.min((window as f64 * policy.quote_ratio).floor() as u64),
        None => policy.quote_tokens,
    }
}

/// Choose an explicit retention form or inherit the already-resolved fallback.
fn resolve_retention(
    config: &CompactionPolicyConfig,
    fallback: ResolvedRetention,
) -> ResolvedRetention {
    if let Some(retain_tokens) = config.retain_tokens {
        ResolvedRetention::tokens(retain_tokens)
    } else if let Some(retain_ratio) = config.retain_ratio {
        ResolvedRetention::ratio(retain_ratio)
    } else {
        fallback
    }
}

fn resolve_min_summary_tokens(
    name: &str,
    configured: Option<u64>,
    max_tokens: u64,
) -> ConfigResult<u64> {
    match configured {
        None => Ok(DEFAULT_MIN_SUMMARY_TOKENS.min(max_tokens)),
        Some(configured) if configured > max_tokens => invalid(format!(
            "{name}.minSummaryTokens ({configured}) must not exceed maxTokens ({max_tokens})"
        )),
        Some(configured) => Ok(configured),
    }
}

fn merge_tool_result_limits(
    base: ToolResultLimits,
    over: Option<ToolResultLimitsConfig>,
) -> ToolResultLimits {
    let over = over.unwrap_or_default();
    ToolResultLimits {
        threshold_chars: over.threshold_chars.unwrap_or(base.threshold_chars),
        head_chars: over.head_chars.unwrap_or(base.head_chars),
        tail_chars: over.tail_chars.unwrap_or(base.tail_chars),
    }
}

/// Merge the budgets of one scope; what a cut keeps must be within its own threshold.
fn resolve_tool_result_limits(
    name: &str,
    base: ToolResultLimits,
    over: Option<ToolResultLimitsConfig>,
) -> ConfigResult<ToolResultLimits> {
    let limits = merge_tool_result_limits(base, over);
    let kept = limits
        .head_chars
        .saturating_add(PRUNE_MARKER_CHARS)
        .saturating_add(limits.tail_chars);
    if kept > limits.threshold_chars {
        return invalid(format!(
            "{name}.summaryToolResultLimits: headChars + marker + tailChars ({kept}) must be at most thresholdChars ({})",
            limits.threshold_chars
        ));
    }
    Ok(limits)
}

/// Reject a capacity-independent retention conflict at plugin load.
fn validate_ratio_retention(
    threshold_ratio: f64,
    retention: ResolvedRetention,
    name: &str,
) -> ConfigResult<()> {
    if let Some(retain_ratio) = retention.retain_ratio {
        if retain_ratio >= threshold_ratio {
            return invalid(format!(
                "{name}: retainRatio ({retain_ratio}) must be less than the resolved thresholdRatio ({threshold_ratio})"
            ));
        }
    }
    Ok(())
}

/// Validate, detach, and reject duplicate exact-target policies.
fn resolve_model_policies(
    configured: &[ModelCompactPolicyConfig],
) -> ConfigResult<Vec<ModelCompactPolicyConfig>> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(configured.len());
    for (index, source) in configured.iter().enumerate() {
        let name = format!("BasicCompactionConfig: modelPolicies[{index}]");
        assert_non_empty_string(&format!("{name}.provider"), &source.provider)?;
        assert_non_empty_string(&format!("{name}.model"), &source.model)?;
        validate_policy(&source.policy, &name)?;
        let key = format!("{}\0{}", source.provider, source.model);
        if !seen.insert(key) {
            return invalid(format!(
                "BasicCompactionConfig: duplicate model policy for {}/{}",
                source.provider, source.model
            ));
        }
        out.push(source.clone());
    }
    Ok(out)
}

/// Validate the fields common to defaults and exact-target partial overrides.
fn validate_policy(config: &CompactionPolicyConfig, name: &str) -> ConfigResult<()> {
    if let Some(value) = config.threshold_ratio {
        assert_ratio(&format!("{name}.thresholdRatio"), value)?;
    }
    if let Some(value) = config.headroom_tokens {
        let _ = value;
    }
    if let Some(value) = config.retain_ratio {
        assert_ratio(&format!("{name}.retainRatio"), value)?;
    }
    if let Some(value) = config.quote_ratio {
        assert_ratio(&format!("{name}.quoteRatio"), value)?;
    }
    if config.retain_ratio.is_some() && config.retain_tokens.is_some() {
        return invalid(format!(
            "{name}: retainRatio and retainTokens are mutually exclusive"
        ));
    }
    if let Some(value) = config.max_tokens {
        assert_positive_integer(&format!("{name}.maxTokens"), value)?;
    }
    if let Some(value) = config.min_summary_tokens {
        assert_positive_integer(&format!("{name}.minSummaryTokens"), value)?;
    }
    if let Some(value) = config.max_pressure_failures {
        assert_positive_integer(&format!("{name}.maxPressureFailures"), value)?;
    }
    validate_summarization_pair(config, name)
}

/// Require one scope to omit, clear, or replace the summarization target as a pair.
fn validate_summarization_pair(config: &CompactionPolicyConfig, name: &str) -> ConfigResult<()> {
    let provider = &config.summarization_provider;
    let model = &config.summarization_model;
    if provider.is_none() && model.is_none() {
        return Ok(());
    }
    if provider.is_none()
        || model.is_none()
        || (provider.as_deref().unwrap_or_default().is_empty()
            != model.as_deref().unwrap_or_default().is_empty())
    {
        return invalid(format!(
            "{name}: summarizationProvider and summarizationModel must be set together as an empty or non-empty pair"
        ));
    }
    Ok(())
}

fn validate_keys<'a>(
    keys: impl Iterator<Item = &'a str>,
    allowed: &[&str],
    name: &str,
) -> ConfigResult<()> {
    for key in keys {
        if !allowed.contains(&key) {
            return invalid(format!("{name}: unknown key \"{key}\""));
        }
    }
    Ok(())
}

fn assert_non_empty_string(name: &str, value: &str) -> ConfigResult<()> {
    if value.is_empty() {
        return invalid(format!("{name} must be a non-empty string"));
    }
    Ok(())
}

fn assert_positive_integer(name: &str, value: u64) -> ConfigResult<()> {
    if value == 0 {
        return invalid(format!("{name} ({value}) must be a positive integer"));
    }
    Ok(())
}

fn assert_ratio(name: &str, value: f64) -> ConfigResult<()> {
    if !value.is_finite() || value <= 0.0 || value > 1.0 {
        return invalid(format!("{name} ({value}) must be a number in (0, 1]"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_resolution_matches_typescript() {
        let resolved = resolve_config(&BasicCompactionConfig::default()).unwrap();
        assert_eq!(resolved.threshold_ratio, 0.9);
        assert_eq!(resolved.headroom_tokens, 32_768);
        assert_eq!(resolved.retention.retain_ratio, Some(0.16));
        assert_eq!(resolved.max_tokens, 65_536);
        assert_eq!(resolved.min_summary_tokens, 16_384);
        assert_eq!(resolved.max_summary_omissions, 3);
        assert_eq!(resolved.max_pressure_failures, 3);
        assert_eq!(resolved.compaction_retries, 1);
        assert_eq!(resolved.max_overflow_retries, 1);
        assert!(resolved.auto);
    }

    #[test]
    fn exact_policy_scales_budgets() {
        let resolved = resolve_config(&BasicCompactionConfig::default()).unwrap();
        let target = RouteTarget {
            provider: "deepseek".into(),
            model: "chat".into(),
        };
        let policy = resolve_target_policy(&resolved, &target);
        let spec = resolve_compact_spec(&policy, 128_000, 8_192).unwrap();
        assert_eq!(spec.threshold_tokens, 95_232);
        assert_eq!(spec.retain_tokens, 19_169);
    }

    fn spec(config: Value, window: u64, reserved: u64) -> Result<ResolvedCompactSpec, String> {
        let config = resolve_config_value(&config).map_err(|error| error.to_string())?;
        let target = RouteTarget { provider: "p".into(), model: "m".into() };
        resolve_compact_spec(&resolve_target_policy(&config, &target), window, reserved)
            .map_err(|error| error.message)
    }

    #[test]
    fn every_window_compacts_as_late_as_leaves_room_for_the_summary() {
        for (window, reserved, threshold) in [
            (1_048_576, 256_000, 943_718),
            (262_144, 32_768, 229_376),
            (131_072, 8_192, 98_304),
            // A model whose answers may be as long as its window compacts too.
            (131_072, 131_072, 98_304),
        ] {
            let spec = spec(json!({}), window, reserved).unwrap();
            assert_eq!(spec.threshold_tokens, threshold, "{window}");
            let summary = fitted_output_cap(spec.max_tokens, window, threshold);
            assert!(summary >= 16_384 && threshold + summary < window, "{window}: {summary}");
        }
        let error = spec(json!({}), 32_768, 8_192).unwrap_err();
        assert!(error.contains("leaving no pressure budget"), "{error}");
        let small = json!({ "modelPolicies": [{ "provider": "p", "model": "m", "headroomTokens": 8_192, "maxTokens": 4_096 }] });
        assert_eq!(spec(small, 32_768, 8_192).unwrap().threshold_tokens, 24_576);
    }

    #[test]
    fn configured_values_keep_their_meaning() {
        let ratio = spec(json!({ "thresholdRatio": 0.5 }), 1_048_576, 256_000).unwrap();
        assert_eq!((ratio.threshold_tokens, ratio.max_tokens), (524_288, 65_536));
        // A headroom is also the summary cap unless one is set.
        let headroom = spec(json!({ "headroomTokens": 200_000 }), 1_048_576, 256_000).unwrap();
        assert_eq!((headroom.threshold_tokens, headroom.max_tokens), (848_576, 200_000));
        let cap = spec(json!({ "headroomTokens": 200_000, "maxTokens": 8_192 }), 1_048_576, 256_000).unwrap();
        assert_eq!((cap.threshold_tokens, cap.max_tokens, cap.min_summary_tokens), (848_576, 8_192, 8_192));
        assert_eq!(spec(json!({ "retainRatio": 0.25 }), 1_048_576, 48_576).unwrap().retain_tokens, 250_000);
        assert_eq!(spec(json!({ "retainTokens": 7 }), 1_048_576, 48_576).unwrap().retain_tokens, 7);
        assert_eq!(spec(json!({ "compactionRetries": 4 }), 1_048_576, 0).unwrap().compaction_retries, 4);
    }

    #[test]
    fn a_trigger_that_leaves_no_room_for_a_summary_is_refused() {
        let error = spec(json!({ "headroomTokens": 4_096, "maxTokens": 65_536 }), 131_072, 0).unwrap_err();
        assert!(error.contains("a summary at most 9831 output tokens, fewer than minSummaryTokens (16384)"), "{error}");
        // Another model writes the summary: its own window decides.
        let other = json!({ "headroomTokens": 4_096, "maxTokens": 65_536, "summarizationProvider": "q", "summarizationModel": "n" });
        assert_eq!(spec(other, 131_072, 0).unwrap().threshold_tokens, 117_964);
        for (config, reason) in [
            (json!({ "maxTokens": 100, "minSummaryTokens": 101 }), "minSummaryTokens (101) must not exceed maxTokens (100)"),
            (json!({ "maxPressureFailures": 0 }), "maxPressureFailures (0) must be a positive integer"),
            (json!({ "summaryToolResultLimits": { "headChars": 2_000 } }), "must be at most thresholdChars (2048)"),
        ] {
            let error = spec(config, 131_072, 0).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn duplicate_model_policy_is_rejected() {
        let mut config = BasicCompactionConfig::default();
        config.model_policies.push(ModelCompactPolicyConfig {
            provider: "p".into(),
            model: "m".into(),
            policy: CompactionPolicyConfig::default(),
        });
        config.model_policies.push(config.model_policies[0].clone());
        let error = resolve_config(&config).unwrap_err().to_string();
        assert!(error.contains("duplicate model policy"));
    }
}
