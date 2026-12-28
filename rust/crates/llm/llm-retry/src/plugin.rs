//! Cordis plugin binding for the provider-routed model-request retry policy.
//!
//! Port of `packages/llm/llm-retry/src/index.ts` `apply()`: the executor has no
//! configuration (providers own `retryPolicy`), so the plugin rejects a
//! non-empty payload with the oracle's own messages and registers the durable
//! `llmRetry` projection.
//!
//! Native recovery seam. The oracle's `agent/request-error` listener is the
//! agent loop's own request-recovery extension point, and the Host composition
//! already binds it per agent through
//! `dsh_api_session_controller::units::u002::composer`'s durable request-retry
//! listener, which drives this crate's [`LlmRetryExecutor`]. Registering a
//! second listener here would spend each provider's retry budget twice and log
//! two `llm/retry` rows, so this plugin owns only what the executor does not:
//! config validation and the published projection.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::serde_json::Value;
use dsh_prelude::{async_trait, serde_json};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{ProjectionDefinition, ProjectionEvent};

use crate::units::u089a::{
    LlmRetryProjectionState, RETRY_PROJECTION_KEY, RETRY_PROJECTION_STATE_VERSION,
};

/// Plugin name, matching the oracle's `name` export.
pub const PLUGIN_NAME: &str = "llm-retry";

/// The services the oracle injects: the projection runtime owns the durable
/// unit; the agent registry is where recovery listeners bind.
pub const REQUIRED_SERVICES: [&str; 2] = ["agents", "sessionProjectionRuntime"];

/// Service key of the projection runtime the durable unit registers with.
pub const PROJECTION_SERVICE: &str = REQUIRED_SERVICES[1];

/// This policy executor has no config; providers own `retryPolicy`.
pub type Config = ();

/// Validate the row's payload against the oracle's fail-loud contract.
///
/// # Errors
/// `retryPolicy` in this row's config is a misplaced provider setting, and any
/// other key is unknown; both fail at load instead of being ignored.
pub fn validate_config(config: &Value) -> anyhow::Result<()> {
    let Some(object) = config.as_object() else {
        return Ok(());
    };
    let Some(key) = object.keys().next() else {
        return Ok(());
    };
    if key == "retryPolicy" {
        return Err(anyhow!(
            "{PLUGIN_NAME}: retryPolicy belongs under each provider configuration"
        ));
    }
    Err(anyhow!("{PLUGIN_NAME}: unknown key \"{key}\""))
}

/// The durable `llmRetry` unit: one schedule per provider/policy budget.
pub fn retry_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: RETRY_PROJECTION_KEY.to_string(),
        init: Box::new(|_, _| {
            serde_json::to_value(LlmRetryProjectionState::init()).unwrap_or(Value::Null)
        }),
        apply: Box::new(
            |state: &Value, event: &ProjectionEvent| -> Value {
                let decoded: LlmRetryProjectionState =
                    serde_json::from_value(state.clone()).unwrap_or_default();
                serde_json::to_value(decoded.apply(&event.kind, &event.data))
                    .unwrap_or_else(|_| state.clone())
            },
        ),
        wire: None,
        state_version: RETRY_PROJECTION_STATE_VERSION,
    }
}

/// Zero-configuration policy executor: validation plus the published unit.
pub struct LlmRetryPlugin {
    _config: Config,
}

impl LlmRetryPlugin {
    /// Parse and validate the row's config payload.
    ///
    /// # Errors
    /// Returns [`validate_config`]'s failure.
    pub fn from_value(config: &Value) -> anyhow::Result<Self> {
        validate_config(config)?;
        Ok(Self { _config: () })
    }
}

impl Default for LlmRetryPlugin {
    fn default() -> Self {
        Self { _config: () }
    }
}

#[async_trait]
impl Plugin for LlmRetryPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        for key in REQUIRED_SERVICES {
            if !ctx.has(key) {
                return Err(anyhow!("{PLUGIN_NAME} requires injected service {key}"));
            }
        }
        let projections = ctx.get::<SessionProjectionRuntime>(PROJECTION_SERVICE).ok_or_else(
            || anyhow!("{PLUGIN_NAME} requires injected service {PROJECTION_SERVICE}"),
        )?;
        projections
            .register(retry_projection_definition())
            .map_err(|error| anyhow!("{PLUGIN_NAME}: {error}"))?;
        let registry = projections.registry().clone();
        ctx.effect(move || async move {
            registry.release(RETRY_PROJECTION_KEY);
        })?;
        Ok(())
    }
}

/// Runtime-free reader of the projection this plugin publishes.
pub fn retry_state_of(state: &Value) -> LlmRetryProjectionState {
    serde_json::from_value(state.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
    use dsh_core_session::{SESSION_FORMAT_VERSION, SessionHeader, SessionId};
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    fn header(id: &str) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    struct AgentsStub;

    #[async_trait]
    impl Plugin for AgentsStub {
        fn name(&self) -> &'static str {
            "agents"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("agents", Arc::new(0_u8))?;
            Ok(())
        }
    }

    struct Projections {
        runtime: Arc<SessionProjectionRuntime>,
    }

    #[async_trait]
    impl Plugin for Projections {
        fn name(&self) -> &'static str {
            "session-projections"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide(PROJECTION_SERVICE, self.runtime.clone())?;
            Ok(())
        }
    }

    #[test]
    fn a_non_empty_config_fails_loud_with_the_oracle_messages() {
        assert_eq!(
            validate_config(&json!({"retryPolicy": {}})).err().unwrap().to_string(),
            "llm-retry: retryPolicy belongs under each provider configuration"
        );
        assert_eq!(
            validate_config(&json!({"timeoutMs": 5})).err().unwrap().to_string(),
            "llm-retry: unknown key \"timeoutMs\""
        );
        assert!(validate_config(&json!({})).is_ok());
        assert!(validate_config(&Value::Null).is_ok());
        assert!(LlmRetryPlugin::from_value(&json!({"retryPolicy": {}})).is_err());
    }

    #[test]
    fn the_published_unit_matches_the_executor_fold() {
        let definition = retry_projection_definition();
        assert_eq!(definition.key, "llmRetry");
        assert_eq!(definition.state_version, 1);
        assert!(definition.wire.is_none());

        let mut state = (definition.init)(&Value::Null, 0);
        assert_eq!(retry_state_of(&state).0.len(), 0);
        let event = |kind: &str, data: Value| ProjectionEvent {
            kind: kind.to_string(),
            seq: 1,
            time: 0,
            data: data.into(),
            surface_op: None,
        };
        state = (definition.apply)(
            &state,
            &event(
                "llm/retry",
                json!({
                    "retryId": "r1",
                    "retry": 1,
                    "provider": "mock",
                    "policyKey": r#"["always",500,10000,0.1]"#,
                }),
            ),
        );
        let folded = retry_state_of(&state);
        assert_eq!(folded.0.len(), 1);
        let entry = folded
            .0
            .get(&crate::units::u089a::retry_state_key("mock", r#"["always",500,10000,0.1]"#))
            .expect("entry");
        assert_eq!(entry.retry, 1);
        assert_eq!(entry.retry_id, "r1");

        state = (definition.apply)(&state, &event("turn/end", json!({"turn": 1})));
        assert_eq!(retry_state_of(&state).0.len(), 0);
    }

    #[tokio::test]
    async fn activation_publishes_the_retry_unit_and_disposal_releases_it() {
        let runtime = SessionProjectionRuntime::new();
        let mut ctx = Runtime::new();
        ctx.mount(&Projections {
            runtime: runtime.clone(),
        })
        .await
        .expect("projections service");
        ctx.mount(&AgentsStub).await.expect("agents service");
        ctx.mount(&LlmRetryPlugin::default()).await.expect("mounted");

        let session = LiveSession::new(header("retry-session"), vec![]).expect("session");
        runtime.attach_retained(&session);
        session
            .append(SessionEventInput {
                kind: "llm/retry".into(),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
                data: json!({
                    "retryId": "r1",
                    "turn": 1,
                    "step": 1,
                    "provider": "mock",
                    "mode": "always",
                    "policyKey": r#"["always",500,10000,0.1]"#,
                    "retry": 1,
                    "delayMs": 750,
                    "failure": {"message": "busy", "code": "RATE_LIMIT"},
                }),
            })
            .expect("appended retry");
        let facade = runtime.facade_of(&session.id()).expect("attached facade");
        let state = runtime
            .registry()
            .state_of(RETRY_PROJECTION_KEY, facade.as_ref())
            .expect("registered unit");
        let folded = retry_state_of(&state);
        assert_eq!(
            folded
                .0
                .get(&crate::units::u089a::retry_state_key(
                    "mock",
                    r#"["always",500,10000,0.1]"#
                ))
                .map(|entry| entry.retry),
            Some(1)
        );

        ctx.shutdown().await;
        assert!(
            runtime
                .registry()
                .state_of(RETRY_PROJECTION_KEY, facade.as_ref())
                .is_none(),
            "disposal withdraws the unit"
        );
    }

    #[tokio::test]
    async fn a_missing_projection_runtime_fails_loud() {
        let mut ctx = Runtime::new();
        let error = ctx.mount(&LlmRetryPlugin::default()).await.expect_err("required service");
        assert!(
            format!("{error:#}").contains("llm-retry requires injected service agents"),
            "{error:#}"
        );

        struct Agents;
        #[async_trait]
        impl Plugin for Agents {
            fn name(&self) -> &'static str {
                "agents"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("agents", Arc::new(0_u8))?;
                Ok(())
            }
        }
        let mut ctx = Runtime::new();
        ctx.mount(&Agents).await.expect("agents");
        let error = ctx.mount(&LlmRetryPlugin::default()).await.expect_err("required service");
        assert!(
            format!("{error:#}").contains("llm-retry requires injected service sessionProjectionRuntime"),
            "{error:#}"
        );
    }
}
