//! Migration unit `u089a`: local retry decisions, cancellable waits, and retry event facts.
//!
//! This is the pure timing/event core of `packages/llm/llm-retry/src/index.ts`.
//! Session projection and agent-loop listener orchestration are intentionally
//! owned by their integration planes; the functions here preserve the oracle's
//! exact policy keys, provider-delay precedence, fractional delays, and durable
//! event shapes for that integration.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085b::{LlmFailure, ResolvedRetryPolicy};

/// Opaque retry identity shared by one retry chain.
pub type RetryId = String;

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn backoff(policy: &ResolvedRetryPolicy) -> (f64, f64, f64) {
    match policy {
        ResolvedRetryPolicy::Normal {
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
            ..
        }
        | ResolvedRetryPolicy::Always {
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
        } => (*initial_delay_ms, *max_delay_ms, *jitter_ratio),
    }
}

/// Exact local jittered exponential retry delay. JavaScript timers accept
/// fractional milliseconds; rounding here would change both the wait and the
/// durable `delayMs` fact.
pub fn local_delay(policy: &ResolvedRetryPolicy, retry: u32, random: impl FnOnce() -> f64) -> f64 {
    let (initial_delay_ms, max_delay_ms, jitter_ratio) = backoff(policy);
    let exponent = retry.saturating_sub(1).min(1024);
    let exponential = (initial_delay_ms * 2f64.powi(exponent as i32)).min(max_delay_ms);
    let jitter = 1.0 - jitter_ratio + 2.0 * jitter_ratio * random();
    (exponential * jitter).min(max_delay_ms)
}

/// JSON numbers inside policy keys use JavaScript's `JSON.stringify` spelling:
/// integral finite values have no `.0` suffix.
fn js_number(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        json!(value as u64)
    } else {
        json!(value)
    }
}

fn utf16_sort_key(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}

/// Exact state key input used to fold repeated retry events. The oracle key is
/// an array, not an object, and normal-mode retryable codes are sorted before
/// serialization so semantically equal policy fields cannot fork retry state.
pub fn retry_policy_key(policy: &ResolvedRetryPolicy) -> String {
    match policy {
        ResolvedRetryPolicy::Normal {
            max_retries,
            retryable_codes,
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
        } => {
            let mut codes = retryable_codes.clone();
            // JavaScript Array#sort compares UTF-16 code units, not Unicode
            // scalar bytes. Provider-added failure codes are arbitrary strings.
            codes.sort_by_key(|code| utf16_sort_key(code));
            json!([
                "normal",
                js_number(*max_retries),
                codes,
                js_number(*initial_delay_ms),
                js_number(*max_delay_ms),
                js_number(*jitter_ratio),
            ])
            .to_string()
        }
        ResolvedRetryPolicy::Always {
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
        } => json!([
            "always",
            js_number(*initial_delay_ms),
            js_number(*max_delay_ms),
            js_number(*jitter_ratio),
        ])
        .to_string(),
    }
}

/// Exact projection state key: provider route plus the already canonicalized
/// policy key string.
pub fn retry_state_key(provider: &str, policy_key: &str) -> String {
    json!([provider, policy_key]).to_string()
}

/// Durable payload recorded before one provider-routed retry wait. This is the
/// oracle's discriminated union: `maxRetries` exists only for normal mode.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "mode")]
pub enum LlmRetryEventData {
    #[serde(rename = "normal")]
    Normal {
        #[serde(rename = "retryId")]
        retry_id: RetryId,
        turn: u64,
        step: u64,
        provider: String,
        #[serde(rename = "policyKey")]
        policy_key: String,
        retry: u64,
        #[serde(rename = "maxRetries")]
        max_retries: u64,
        #[serde(rename = "delayMs")]
        delay_ms: f64,
        failure: LlmFailure,
    },
    #[serde(rename = "always")]
    Always {
        #[serde(rename = "retryId")]
        retry_id: RetryId,
        turn: u64,
        step: u64,
        provider: String,
        #[serde(rename = "policyKey")]
        policy_key: String,
        retry: u64,
        #[serde(rename = "delayMs")]
        delay_ms: f64,
        failure: LlmFailure,
    },
}

/// Durable transition recorded after one retry delay completes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LlmRetryStartedEventData {
    #[serde(rename = "retryId")]
    pub retry_id: RetryId,
    pub turn: u64,
    pub step: u64,
    pub retry: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RetryDecision {
    NoRetry,
    Retry {
        delay_ms: f64,
        provider_delay_ms: Option<f64>,
    },
}

/// Resolve whether one failure receives another attempt and which delay
/// governs the wait. `retry` is the one-based ordinal of the retry being
/// scheduled (`previousRetry + 1` in the oracle).
pub fn retry_decision(
    policy: &ResolvedRetryPolicy,
    failure: &LlmFailure,
    retry: u32,
    random: impl FnOnce() -> f64,
) -> RetryDecision {
    let provider_delay = failure
        .provider_retry_after_ms
        .filter(|delay| delay.is_finite() && *delay > 0.0);
    let (_, max_delay_ms, _) = backoff(policy);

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

    let delay_ms = match provider_delay {
        // A provider delay inside the accepted bound is exact in both modes.
        // In always mode an excessive provider delay falls back to local
        // backoff rather than being clamped; normal mode returned above.
        Some(delay) if delay <= max_delay_ms => delay,
        _ => local_delay(policy, retry, random),
    };
    RetryDecision::Retry {
        delay_ms,
        provider_delay_ms: provider_delay,
    }
}

/// Wait for a retry delay; cancellation wins immediately and no retry-start
/// event may be emitted. Fractional delays retain sub-millisecond precision up
/// to Tokio timer resolution.
pub async fn wait_for_retry(delay_ms: f64, cancellation: Option<&CancellationToken>) -> bool {
    if cancellation.is_some_and(CancellationToken::is_cancelled) {
        return false;
    }
    // A zero-length jitter sample is legal. Negative values are not reachable
    // from valid jitter randoms, but clamping matches JavaScript's timer
    // behavior for a hostile deterministic hook without changing valid input.
    let duration = std::time::Duration::from_secs_f64((delay_ms.max(0.0)) / 1000.0);
    let sleep = tokio::time::sleep(duration);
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

/// Durable `llm/retry` facts are committed before the wait. The event carries
/// no model field in the oracle; route identity is the provider field.
pub fn retry_event(
    retry_id: impl Into<RetryId>,
    turn: u64,
    step: u64,
    provider: &str,
    policy: &ResolvedRetryPolicy,
    retry: u64,
    failure: &LlmFailure,
    delay_ms: f64,
) -> LlmRetryEventData {
    let retry_id = retry_id.into();
    let policy_key = retry_policy_key(policy);
    match policy {
        ResolvedRetryPolicy::Normal { max_retries, .. } => LlmRetryEventData::Normal {
            retry_id,
            turn,
            step,
            provider: provider.into(),
            policy_key,
            retry,
            max_retries: *max_retries as u64,
            delay_ms,
            failure: failure.clone(),
        },
        ResolvedRetryPolicy::Always { .. } => LlmRetryEventData::Always {
            retry_id,
            turn,
            step,
            provider: provider.into(),
            policy_key,
            retry,
            delay_ms,
            failure: failure.clone(),
        },
    }
}

/// Durable `llm/retry-started` facts after a successful wait.
pub fn retry_started_event(
    retry_id: impl Into<RetryId>,
    turn: u64,
    step: u64,
    retry: u64,
) -> LlmRetryStartedEventData {
    LlmRetryStartedEventData {
        retry_id: retry_id.into(),
        turn,
        step,
        retry,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal_policy() -> ResolvedRetryPolicy {
        ResolvedRetryPolicy::Normal {
            max_retries: 2.0,
            retryable_codes: [
                "EMPTY_RESPONSE",
                "RATE_LIMIT",
                "SERVER",
                "TIMEOUT",
                "TRANSPORT",
            ]
            .iter()
            .map(|code| (*code).to_owned())
            .collect(),
            initial_delay_ms: 1.0,
            max_delay_ms: 1.0,
            jitter_ratio: 0.0,
        }
    }

    #[test]
    fn policy_key_matches_the_recorded_oracle_key() {
        assert_eq!(
            retry_policy_key(&normal_policy()),
            "[\"normal\",2,[\"EMPTY_RESPONSE\",\"RATE_LIMIT\",\"SERVER\",\"TIMEOUT\",\"TRANSPORT\"],1,1,0]"
        );
    }

    #[test]
    fn provider_delay_inside_the_bound_is_exact_in_normal_mode() {
        let mut failure = LlmFailure::new("busy", "RATE_LIMIT");
        failure.provider_retry_after_ms = Some(0.5);
        assert_eq!(
            retry_decision(&normal_policy(), &failure, 1, || 0.5),
            RetryDecision::Retry {
                delay_ms: 0.5,
                provider_delay_ms: Some(0.5),
            }
        );
    }

    #[test]
    fn excessive_provider_delay_uses_local_backoff_only_in_always_mode() {
        let always = ResolvedRetryPolicy::Always {
            initial_delay_ms: 3.0,
            max_delay_ms: 10.0,
            jitter_ratio: 0.0,
        };
        let mut failure = LlmFailure::new("busy", "RATE_LIMIT");
        failure.provider_retry_after_ms = Some(11.0);
        assert_eq!(
            retry_decision(&always, &failure, 1, || 0.5),
            RetryDecision::Retry {
                delay_ms: 3.0,
                provider_delay_ms: Some(11.0),
            }
        );
        assert_eq!(
            retry_decision(&normal_policy(), &failure, 1, || 0.5),
            RetryDecision::NoRetry
        );
    }

    #[test]
    fn retry_event_wire_shape_is_oracle_exact() {
        let failure = LlmFailure::new(
            "model returned a completed response with no content",
            "EMPTY_RESPONSE",
        );
        let event = retry_event(
            "{{retry:1}}",
            1,
            1,
            "deepseek-official",
            &normal_policy(),
            1,
            &failure,
            1.0,
        );
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            json!({
                "retryId": "{{retry:1}}",
                "turn": 1,
                "step": 1,
                "provider": "deepseek-official",
                "mode": "normal",
                "policyKey": "[\"normal\",2,[\"EMPTY_RESPONSE\",\"RATE_LIMIT\",\"SERVER\",\"TIMEOUT\",\"TRANSPORT\"],1,1,0]",
                "retry": 1,
                "maxRetries": 2,
                "delayMs": 1.0,
                "failure": {
                    "message": "model returned a completed response with no content",
                    "code": "EMPTY_RESPONSE"
                }
            })
        );
        assert_eq!(
            serde_json::to_value(retry_started_event("{{retry:1}}", 1, 1, 1)).unwrap(),
            json!({"retryId":"{{retry:1}}","turn":1,"step":1,"retry":1})
        );
    }
}
