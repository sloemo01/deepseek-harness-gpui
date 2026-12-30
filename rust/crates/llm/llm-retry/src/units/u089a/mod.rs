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
        trace_id: failure.provider.trace_id.clone(),
        offload_images: failure.provider.offload_images.map(|v| v as f64),
    }
}

/// Projection key of the durable retry-state unit, matching the oracle.
pub const RETRY_PROJECTION_KEY: &str = "llmRetry";

/// Persisted-cache invalidation version of [`RETRY_PROJECTION_KEY`].
pub const RETRY_PROJECTION_STATE_VERSION: u64 = 1;

/// One provider/policy retry budget's newest scheduled retry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetryStateEntry {
    pub retry: u64,
    pub retry_id: RetryId,
}

/// Durable retry state, keyed by [`retry_state_key`].
///
/// Empty after every step start and turn end: a retry budget is per attempt
/// chain, so the oracle's projection resets there and keeps only the schedule
/// recorded inside the current chain.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LlmRetryProjectionState(pub std::collections::BTreeMap<String, RetryStateEntry>);

impl LlmRetryProjectionState {
    /// State for an empty log.
    pub fn init() -> Self {
        Self::default()
    }

    /// Record one `llm/retry` schedule, or reset on a chain boundary.
    ///
    /// A record that repeats the state already held returns the state
    /// unchanged, so publication stays quiet across a replayed event.
    pub fn apply(&self, kind: &str, data: &Value) -> Self {
        if kind == "step/start" || kind == "turn/end" {
            return Self::default();
        }
        if kind != "llm/retry" {
            return self.clone();
        }
        let Some(provider) = data.get("provider").and_then(Value::as_str) else {
            return self.clone();
        };
        let Some(policy_key) = data.get("policyKey").and_then(Value::as_str) else {
            return self.clone();
        };
        let Some(retry) = data.get("retry").and_then(Value::as_u64) else {
            return self.clone();
        };
        let Some(retry_id) = data.get("retryId").and_then(Value::as_str) else {
            return self.clone();
        };
        let key = retry_state_key(provider, policy_key);
        if let Some(entry) = self.0.get(&key)
            && entry.retry == retry
            && entry.retry_id == retry_id
        {
            return self.clone();
        }
        let mut next = self.clone();
        next.0.insert(
            key,
            RetryStateEntry {
                retry,
                retry_id: retry_id.to_owned(),
            },
        );
        next
    }
}

#[derive(Default)]
struct RetryScan {
    retry: u64,
    retry_id: Option<RetryId>,
}

/// Replay the durable projection over one agent's log and read its entry for
/// this provider/policy pair. Sharing the fold keeps the executor's budget and
/// the published `llmRetry` projection from ever disagreeing.
fn scan_retry_state(agent: &Agent, provider: &str, policy_key: &str) -> RetryScan {
    let mut state = LlmRetryProjectionState::init();
    for event in agent.events() {
        state = state.apply(&event.kind, &event.data);
    }
    match state.0.get(&retry_state_key(provider, policy_key)) {
        Some(entry) => RetryScan {
            retry: entry.retry,
            retry_id: Some(entry.retry_id.clone()),
        },
        None => RetryScan::default(),
    }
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
    fn projection_keeps_the_newest_schedule_per_provider_and_policy() {
        let mut state = LlmRetryProjectionState::init();
        assert_eq!(state, LlmRetryProjectionState::default());
        let first = serde_json::json!({
            "retryId": "r1", "turn": 1, "step": 1, "provider": "mock",
            "mode": "normal", "policyKey": r#"["normal",2,[],500,10000,0]"#,
            "retry": 1, "maxRetries": 2, "delayMs": 500,
            "failure": {"message": "busy", "code": "SERVER"},
        });
        state = state.apply("llm/retry", &first);
        let key = retry_state_key("mock", r#"["normal",2,[],500,10000,0]"#);
        assert_eq!(state.0[&key].retry, 1);
        assert_eq!(state.0[&key].retry_id, "r1");

        // A replayed identical record leaves the state value unchanged.
        let replay = state.apply("llm/retry", &first);
        assert_eq!(replay, state);

        let second = serde_json::json!({
            "retryId": "r1", "retry": 2, "provider": "mock",
            "policyKey": r#"["normal",2,[],500,10000,0]"#,
        });
        state = state.apply("llm/retry", &second);
        assert_eq!(state.0[&key].retry, 2);

        // Another provider keeps its own budget.
        let other = serde_json::json!({
            "retryId": "r2", "retry": 1, "provider": "other",
            "policyKey": r#"["always",1,2,0]"#,
        });
        state = state.apply("llm/retry", &other);
        assert_eq!(state.0.len(), 2);

        // Chain boundaries reset the whole budget set.
        assert_eq!(state.apply("step/start", &Value::Null), LlmRetryProjectionState::default());
        assert_eq!(state.apply("turn/end", &Value::Null), LlmRetryProjectionState::default());
        // Unrelated events and malformed payloads keep the previous state.
        assert_eq!(state.apply("assistant/message", &Value::Null), state);
        assert_eq!(state.apply("llm/retry", &serde_json::json!({"retry": 3})), state);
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
