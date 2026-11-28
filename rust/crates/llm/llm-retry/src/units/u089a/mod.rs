//! Migration unit `u089a`: oracle-faithful durable model-request recovery.

use std::future::Future;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use dsh_core_agent::Agent;
use dsh_core_agent_loop::{Failure, RequestErrorAction, RequestErrorHookInput};
use dsh_llm_llm::units::u085a::{LlmFailure, ResolvedRetryPolicy, resolve_retry_policy_json};
use dsh_llm_llm::units::u085b::retry_policy::MAX_SAFE_INTEGER;
use dsh_prelude::uuid::Uuid;

pub type RetryId = String;

/// Durable payload recorded before one provider-routed retry wait.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LlmRetryEventData {
    pub retry_id: RetryId,
    pub turn: u64,
    pub step: u64,
    pub provider: String,
    pub mode: String,
    pub policy_key: String,
    pub retry: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_retries: Option<f64>,
    pub delay_ms: f64,
    pub failure: LlmFailure,
}

/// Durable transition recorded after one retry wait completes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LlmRetryStartedEventData {
    pub retry_id: RetryId,
    pub turn: u64,
    pub step: u64,
    pub retry: u64,
}

fn json_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        format!("{}", value as i64)
    } else {
        serde_json::to_string(&value).unwrap_or_else(|_| "null".into())
    }
}

fn json_number_value(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        Value::from(value as i64)
    } else {
        serde_json::to_value(value).unwrap_or(Value::Null)
    }
}

/// Exact stable policy identity used to separate retry budgets when a serving
/// registration is replaced by another policy for the same provider.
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
            codes.sort();
            format!(
                "[\"normal\",{},{},{},{},{}]",
                json_number(*max_retries),
                serde_json::to_string(&codes).unwrap_or_else(|_| "[]".into()),
                json_number(*initial_delay_ms),
                json_number(*max_delay_ms),
                json_number(*jitter_ratio),
            )
        }
        ResolvedRetryPolicy::Always {
            initial_delay_ms,
            max_delay_ms,
            jitter_ratio,
        } => format!(
            "[\"always\",{},{},{}]",
            json_number(*initial_delay_ms),
            json_number(*max_delay_ms),
            json_number(*jitter_ratio),
        ),
    }
}

pub fn retry_state_key(provider: &str, policy_key: &str) -> String {
    serde_json::to_string(&[provider, policy_key]).unwrap_or_else(|_| "[]".into())
}

/// Exact local jittered exponential retry delay in fractional milliseconds.
pub fn local_delay(config: &ResolvedRetryPolicy, retry: u64, random: impl FnOnce() -> f64) -> f64 {
    let backoff = config.backoff();
    let exponent = retry.saturating_sub(1).min(1024) as f64;
    let exponential = (backoff.initial_delay_ms * 2_f64.powf(exponent)).min(backoff.max_delay_ms);
    let jitter = 1.0 - backoff.jitter_ratio + 2.0 * backoff.jitter_ratio * random();
    (exponential * jitter).min(backoff.max_delay_ms)
}

fn failure_as_llm(failure: &Failure) -> LlmFailure {
    LlmFailure {
        message: failure.message.clone(),
        code: failure.code.clone(),
        status: failure.provider.status.map(f64::from),
        provider_retry_after_ms: failure.provider.provider_retry_after_ms.map(|v| v as f64),
        request_id: failure
            .provider
            .request_id
            .clone()
            .map(dsh_llm_llm::units::u085a::ProviderRequestId::from),
        offload_images: failure.provider.offload_images.map(|v| v as f64),
    }
}

#[derive(Default)]
struct RetryScan {
    retry: u64,
    retry_id: Option<RetryId>,
}

fn scan_retry_state(agent: &Agent, provider: &str, policy_key: &str) -> RetryScan {
    let key = retry_state_key(provider, policy_key);
    let mut scan = RetryScan::default();
    for event in agent.events() {
        if event.kind == "step/start" || event.kind == "turn/end" {
            scan = RetryScan::default();
            continue;
        }
        if event.kind != "llm/retry" {
            continue;
        }
        let data = &event.data;
        let event_key = retry_state_key(
            data.get("provider").and_then(Value::as_str).unwrap_or(""),
            data.get("policyKey").and_then(Value::as_str).unwrap_or(""),
        );
        if event_key != key {
            continue;
        }
        scan.retry = data.get("retry").and_then(Value::as_u64).unwrap_or(0);
        scan.retry_id = data
            .get("retryId")
            .and_then(Value::as_str)
            .map(str::to_owned);
    }
    scan
}

fn session_write_failure(error: impl std::fmt::Display) -> Failure {
    Failure::new("SESSION_WRITE_FAILED", error.to_string())
}

/// Production oracle `llm-retry` executor bound to one live Agent session log.
///
/// The executor is intentionally small: the agent-loop driver owns request
/// attempts, while this type owns only the waterfall decision, durable retry
/// record, cancellable wait, and retry-start transition.
pub struct LlmRetryExecutor {
    agent: Arc<Agent>,
    random: Arc<dyn Fn() -> f64 + Send + Sync>,
}

impl LlmRetryExecutor {
    pub fn new(agent: Arc<Agent>) -> Self {
        Self::with_random(agent, rand::random::<f64>)
    }

    pub fn with_random(
        agent: Arc<Agent>,
        random: impl Fn() -> f64 + Send + Sync + 'static,
    ) -> Self {
        Self {
            agent,
            random: Arc::new(random),
        }
    }

    /// Recover one failed model request using the oracle's provider-routed
    /// normal/always policy semantics. `downstream` is lazy: it is awaited only
    /// when the oracle delegates or when always mode gives specialized recovery
    /// the first opportunity to handle the failure.
    pub async fn recover<Fut>(
        &self,
        input: RequestErrorHookInput,
        downstream: Fut,
    ) -> Result<Option<RequestErrorAction>, Failure>
    where
        Fut: Future<Output = Result<Option<RequestErrorAction>, Failure>> + Send + 'static,
    {
        let mut downstream = Some(downstream);
        let Some(policy_value) = input.retry_policy.clone() else {
            return downstream.take().expect("request-error continuation").await;
        };
        let policy = resolve_retry_policy_json(Some(&policy_value), "retryPolicy")
            .map_err(|error| Failure::new("INVALID_RETRY_POLICY", error.to_string()))?;
        if input.signal.cause().is_some() {
            return Ok(None);
        }

        if matches!(policy, ResolvedRetryPolicy::Always { .. }) {
            let downstream_task =
                tokio::spawn(downstream.take().expect("request-error continuation"));
            let downstream_outcome = tokio::select! {
                biased;
                _ = input.signal.cancelled() => return Ok(None),
                settled = downstream_task => settled,
            };
            if input.signal.cause().is_some() {
                return Ok(None);
            }
            if let Ok(Ok(Some(action))) = downstream_outcome {
                return Ok(Some(action));
            }
        } else if let ResolvedRetryPolicy::Normal {
            retryable_codes, ..
        } = &policy
        {
            if !retryable_codes
                .iter()
                .any(|code| code == &input.failure.code)
            {
                return downstream.take().expect("request-error continuation").await;
            }
        }

        let policy_key = retry_policy_key(&policy);
        let previous = scan_retry_state(&self.agent, &input.provider, &policy_key);
        if let ResolvedRetryPolicy::Normal { max_retries, .. } = &policy
            && previous.retry as f64 >= *max_retries
        {
            return downstream.take().expect("request-error continuation").await;
        }
        let retry = previous.retry.saturating_add(1);
        let retry_id = previous
            .retry_id
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let llm_failure = failure_as_llm(&input.failure);
        let provider_delay = llm_failure
            .provider_retry_after_ms
            .filter(|delay| delay.is_finite() && *delay > 0.0);
        let max_delay_ms = policy.backoff().max_delay_ms;
        let delay_ms = if let Some(provider_delay) = provider_delay {
            if provider_delay > max_delay_ms {
                if matches!(policy, ResolvedRetryPolicy::Normal { .. }) {
                    return downstream.take().expect("request-error continuation").await;
                }
                local_delay(&policy, retry, || (self.random)())
            } else {
                provider_delay
            }
        } else {
            local_delay(&policy, retry, || (self.random)())
        };

        let failure_json = serde_json::to_value(&llm_failure)
            .map_err(|error| Failure::new("RETRY_EVENT_SERIALIZATION_FAILED", error.to_string()))?;
        let mut event = Map::new();
        event.insert("retryId".into(), retry_id.clone().into());
        event.insert("turn".into(), input.position.turn.into());
        event.insert("step".into(), input.position.step.into());
        event.insert("provider".into(), input.provider.clone().into());
        event.insert(
            "mode".into(),
            match &policy {
                ResolvedRetryPolicy::Normal { .. } => "normal",
                ResolvedRetryPolicy::Always { .. } => "always",
            }
            .into(),
        );
        event.insert("policyKey".into(), policy_key.into());
        event.insert("retry".into(), retry.into());
        if let ResolvedRetryPolicy::Normal { max_retries, .. } = &policy {
            event.insert("maxRetries".into(), json_number_value(*max_retries));
        }
        event.insert("delayMs".into(), json_number_value(delay_ms));
        event.insert("failure".into(), failure_json);
        self.agent
            .append_event("llm/retry", Value::Object(event))
            .map_err(session_write_failure)?;

        let delay = if delay_ms <= 0.0 {
            std::time::Duration::ZERO
        } else {
            std::time::Duration::from_secs_f64(delay_ms / 1000.0)
        };
        let waited = tokio::select! {
            biased;
            _ = input.signal.cancelled() => false,
            _ = tokio::time::sleep(delay) => true,
        };
        if !waited {
            return Ok(None);
        }
        self.agent
            .append_event(
                "llm/retry-started",
                serde_json::json!({
                    "retryId": retry_id,
                    "turn": input.position.turn,
                    "step": input.position.step,
                    "retry": retry,
                }),
            )
            .map_err(session_write_failure)?;
        Ok(Some(RequestErrorAction::Retry))
    }
}

/// Wait for a retry delay; cancellation wins immediately and no retry-start event may be emitted.
pub async fn wait_for_retry(
    delay_ms: f64,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> bool {
    let delay = if delay_ms <= 0.0 {
        std::time::Duration::ZERO
    } else {
        std::time::Duration::from_secs_f64(delay_ms / 1000.0)
    };
    let sleep = tokio::time::sleep(delay);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn normal_policy() -> ResolvedRetryPolicy {
        resolve_retry_policy_json(
            Some(&serde_json::json!({
                "mode": "normal",
                "maxRetries": 2,
                "retryableCodes": ["SERVER", "RATE_LIMIT"],
                "backoff": {
                    "initialDelayMs": 500,
                    "maxDelayMs": 10000,
                    "jitterRatio": 0,
                },
            })),
            "retryPolicy",
        )
        .unwrap()
    }

    #[test]
    fn policy_keys_match_the_oracle_exactly() {
        assert_eq!(
            retry_policy_key(&normal_policy()),
            r#"["normal",2,["RATE_LIMIT","SERVER"],500,10000,0]"#
        );
        assert_eq!(
            retry_policy_key(&ResolvedRetryPolicy::Always {
                initial_delay_ms: 500.0,
                max_delay_ms: 10_000.0,
                jitter_ratio: 0.1,
            }),
            r#"["always",500,10000,0.1]"#
        );
    }

    #[test]
    fn local_delay_uses_unrounded_bounded_exponential_jitter() {
        let policy = resolve_retry_policy_json(
            Some(&serde_json::json!({
                "mode": "always",
                "backoff": {
                    "initialDelayMs": 1,
                    "maxDelayMs": 4,
                    "jitterRatio": 0.1,
                },
            })),
            "retryPolicy",
        )
        .unwrap();
        assert_eq!(local_delay(&policy, 1, || 1.0), 1.1);
        assert_eq!(local_delay(&policy, 2, || 1.0), 2.2);
        assert_eq!(local_delay(&policy, 3, || 1.0), 4.0);
        assert_eq!(local_delay(&policy, 1, || 0.0), 0.9);
    }
}
