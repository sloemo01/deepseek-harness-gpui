//! Migration unit `u089a`: local retry decisions, cancellable waits, and retry event facts.

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::LlmFailure;
use dsh_llm_llm::units::u085b::retry_policy::ResolvedRetryPolicy;

/// Exact local jittered exponential retry delay.
pub fn local_delay(config: &ResolvedRetryPolicy, retry: u32, random: impl FnOnce() -> f64) -> u64 {
    let backoff = config.backoff();
    let exponent = retry.saturating_sub(1).min(1024);
    let exponential = ((backoff.initial_delay_ms as u128).saturating_mul(1u128 << exponent.min(63))
        as f64)
        .min(backoff.max_delay_ms);
    let jitter = 1.0 - backoff.jitter_ratio + 2.0 * backoff.jitter_ratio * random();
    (exponential * jitter).min(backoff.max_delay_ms).round() as u64
}

fn key_number(value: f64) -> serde_json::Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 {
        serde_json::Value::from(value as i64)
    } else {
        serde_json::Value::from(value)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LlmRetryEventData {
    pub provider: String,
    pub model: String,
    pub retry: u32,
    pub delay_ms: u64,
    pub failure: LlmFailure,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_delay_ms: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LlmRetryStartedEventData {
    pub provider: String,
    pub model: String,
    pub retry: u32,
}

/// Exact state keys used to fold repeated retry events.
pub fn retry_policy_key(policy: &ResolvedRetryPolicy) -> String {
    match policy {
        ResolvedRetryPolicy::Normal {
            max_retries,
            retryable_codes,
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
        } => serde_json::json!({
            "mode":"normal",
            "maxRetries":key_number(*max_retries),
            "initialDelayMs":key_number(*initial_delay_ms),
            "maxDelayMs":key_number(*max_delay_ms),
            "jitterRatio":jitter_ratio,
            "retryableCodes":retryable_codes,
        })
        .to_string(),
        ResolvedRetryPolicy::Always {
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
        } => serde_json::json!({
            "mode":"always",
            "initialDelayMs":key_number(*initial_delay_ms),
            "maxDelayMs":key_number(*max_delay_ms),
            "jitterRatio":jitter_ratio,
        })
        .to_string(),
    }
}

pub fn retry_state_key(provider: &str, policy: &ResolvedRetryPolicy) -> String {
    serde_json::json!([provider, retry_policy_key(policy)]).to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub enum RetryDecision {
    NoRetry,
    Retry {
        delay_ms: u64,
        provider_delay_ms: Option<f64>,
    },
}

/// Resolve whether one failure receives another attempt and which delay governs the wait.
pub fn retry_decision(
    policy: &ResolvedRetryPolicy,
    failure: &LlmFailure,
    retry: u32,
    random: impl FnOnce() -> f64,
) -> RetryDecision {
    let provider_delay = failure
        .provider_retry_after_ms
        .filter(|delay| delay.is_finite() && *delay > 0.0);
    let max_delay_ms = policy.backoff().max_delay_ms;
    if let ResolvedRetryPolicy::Normal {
        max_retries,
        retryable_codes,
        ..
    } = policy
    {
        if f64::from(retry) > *max_retries {
            return RetryDecision::NoRetry;
        }
        if !retryable_codes.iter().any(|code| code == &failure.code) {
            return RetryDecision::NoRetry;
        }
        if provider_delay.is_some_and(|delay| delay > max_delay_ms) {
            return RetryDecision::NoRetry;
        }
    }
    let delay_ms =
        if matches!(policy, ResolvedRetryPolicy::Always { .. }) && provider_delay.is_some() {
            provider_delay.unwrap().ceil().min(max_delay_ms) as u64
        } else {
            local_delay(policy, retry, random)
        };
    RetryDecision::Retry {
        delay_ms,
        provider_delay_ms: provider_delay,
    }
}

/// Wait for a retry delay; cancellation wins immediately and no retry-start event may be emitted.
pub async fn wait_for_retry(delay_ms: u64, cancellation: Option<&CancellationToken>) -> bool {
    let sleep = tokio::time::sleep(std::time::Duration::from_millis(delay_ms));
    match cancellation {
        None => {
            sleep.await;
            true
        }
        Some(token) => tokio::select! {
            _ = sleep => true,
            _ = token.cancelled() => false,
        },
    }
}

/// Event facts are committed in order by callers: durable `llm/retry` before wait,
/// `llm/retry-started` only after the wait completes successfully.
pub fn retry_event(
    provider: &str,
    model: &str,
    retry: u32,
    failure: &LlmFailure,
    delay_ms: u64,
) -> LlmRetryEventData {
    LlmRetryEventData {
        provider: provider.into(),
        model: model.into(),
        retry,
        delay_ms,
        failure: failure.clone(),
        provider_delay_ms: failure.provider_retry_after_ms,
    }
}

pub fn retry_started_event(provider: &str, model: &str, retry: u32) -> LlmRetryStartedEventData {
    LlmRetryStartedEventData {
        provider: provider.into(),
        model: model.into(),
        retry,
    }
}
