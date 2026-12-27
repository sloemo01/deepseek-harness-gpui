//! The `session-reference` plugin: exact cross-session snapshot preparation.
//!
//! Ported from `packages/context/session-reference/src/index.ts`. The plugin
//! owns the oracle's composition: validate the resolved limits, construct the
//! resolver over the injected ports, and publish both service faces — the
//! resolver itself and the pre-step listener the host registers on its
//! `agent/pre-step` seat.
//!
//! The ports in [`SessionReferenceDependencies`] are narrow by design: each one
//! names a service the oracle reaches through `ctx.sessionQuery`,
//! `ctx.sessionProjections`, `ctx.get('llm')`, and `ctx.get('spillStore')`.
//! Their adapters live in the composition that owns those services; this crate
//! deliberately implements none of them, so no service lane gains a dependency
//! on the other.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::Value;

use crate::units::u035a::resolver::{
    CancellationToken, PreStepDecision, SessionReferenceDependencies, SessionReferenceFailure,
    SessionReferenceResolver,
};
use crate::units::u035a::{Config, ReferenceTargetAgent, resolve_config};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "session-reference";

/// Services the composition must be able to adapt into the resolver's ports.
pub const INJECT: [&str; 3] = ["sessionQuery", "sessions", "sessionProjections"];

/// Service key the resolver is published under.
pub const SESSION_REFERENCE_SERVICE_KEY: &str = "sessionReferenceResolver";

/// Service key the `agent/pre-step` listener is published under.
pub const SESSION_REFERENCE_PRE_STEP_KEY: &str = "sessionReferencePreStep";

/// Parse the plugin config. Missing keys take the documented defaults; the
/// resolution step then enforces the same direct-construction checks as the
/// oracle's constructor.
pub fn parse_config(config: &Value) -> Result<Config> {
    if config.is_null() {
        return Ok(Config::default());
    }
    if !config.is_object() {
        return Err(anyhow!("session-reference: configuration must be an object"));
    }
    serde_json::from_value(config.clone())
        .map_err(|error| anyhow!("session-reference: invalid configuration: {error}"))
}

/// Resolve and validate one raw config value.
pub fn resolve_value(config: &Value) -> Result<crate::units::u035a::ResolvedConfig> {
    let config = parse_config(config)?;
    resolve_config(config).map_err(|error| anyhow!(error.message))
}

/// The `agent/pre-step` seat: expand canonical session mentions in the direct
/// messages of an accepted decision.
///
/// The oracle installs this as a prepended waterfall listener. The native host
/// has no `agent/pre-step` waterfall, so the composition registers this
/// listener on whichever seat it owns; the transformation itself is the
/// resolver's.
#[dsh_prelude::async_trait]
pub trait PreStepListener: Send + Sync {
    async fn pre_step(
        &self,
        agent: ReferenceTargetAgent,
        decision: PreStepDecision,
        provider: &str,
        model: &str,
        signal: Option<&CancellationToken>,
    ) -> Result<PreStepDecision, SessionReferenceFailure>;
}

/// Resolver-backed pre-step listener.
pub struct SessionReferencePreStep {
    resolver: Arc<SessionReferenceResolver>,
}

impl SessionReferencePreStep {
    pub fn new(resolver: Arc<SessionReferenceResolver>) -> Self {
        Self { resolver }
    }
}

#[dsh_prelude::async_trait]
impl PreStepListener for SessionReferencePreStep {
    async fn pre_step(
        &self,
        agent: ReferenceTargetAgent,
        decision: PreStepDecision,
        provider: &str,
        model: &str,
        signal: Option<&CancellationToken>,
    ) -> Result<PreStepDecision, SessionReferenceFailure> {
        self.resolver
            .prepare_pre_step_decision(&agent, decision, provider, model, signal)
            .await
    }
}

/// The session-reference service plugin.
pub struct SessionReferencePlugin {
    resolver: Arc<SessionReferenceResolver>,
}

impl SessionReferencePlugin {
    /// Construct from a validated config and the composed ports.
    pub fn new(
        config: Config,
        dependencies: SessionReferenceDependencies,
    ) -> Result<Self, crate::units::u035a::SessionReferenceError> {
        Ok(Self {
            resolver: Arc::new(SessionReferenceResolver::new(config, dependencies)?),
        })
    }

    /// Construct from the raw loader config and the composed ports.
    pub fn from_value(
        config: &Value,
        dependencies: SessionReferenceDependencies,
    ) -> Result<Self> {
        let config = parse_config(config)?;
        Self::new(config, dependencies).map_err(|error| anyhow!(error.message))
    }

    pub fn resolver(&self) -> &Arc<SessionReferenceResolver> {
        &self.resolver
    }
}

#[dsh_prelude::async_trait]
impl Plugin for SessionReferencePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide_dynamic(
            SESSION_REFERENCE_SERVICE_KEY,
            Arc::clone(&self.resolver),
        )?;
        ctx.provide_dynamic(
            SESSION_REFERENCE_PRE_STEP_KEY,
            Arc::new(SessionReferencePreStep::new(Arc::clone(&self.resolver))),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    use crate::units::u035a::SessionId;

    #[tokio::test]
    async fn apply_publishes_the_resolver_and_the_pre_step_listener() {
        let plugin = SessionReferencePlugin::from_value(
            &json!({"maxReferences": 2, "candidateLimit": 10}),
            SessionReferenceDependencies::default(),
        )
        .unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&plugin).await.unwrap();
        let resolver = runtime
            .get::<SessionReferenceResolver>(SESSION_REFERENCE_SERVICE_KEY)
            .expect("the resolver is published");
        assert_eq!(resolver.config().max_references, 2);
        assert_eq!(resolver.config().candidate_limit, 10);
        assert!(
            runtime
                .get::<SessionReferencePreStep>(SESSION_REFERENCE_PRE_STEP_KEY)
                .is_some()
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn the_pre_step_listener_passes_rejections_and_plain_messages_through() {
        let resolver = Arc::new(
            SessionReferenceResolver::new(
                Config::default(),
                SessionReferenceDependencies::default(),
            )
            .unwrap(),
        );
        let listener = SessionReferencePreStep::new(resolver);
        let agent = ReferenceTargetAgent {
            id: SessionId::new("target"),
            session_id: SessionId::new("target"),
            session_cwd: None,
        };
        assert_eq!(
            listener
                .pre_step(agent.clone(), PreStepDecision::Reject, "p", "m", None)
                .await
                .unwrap(),
            PreStepDecision::Reject
        );
        let message = crate::units::u035a::create_user_message(
            vec![crate::units::u035a::ContentBlock::text("hello")],
            json!({"kind": "user"}),
        );
        let entered = listener
            .pre_step(
                agent,
                PreStepDecision::Enter {
                    messages: vec![message.clone()],
                    starts_request_series: true,
                },
                "p",
                "m",
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            entered,
            PreStepDecision::Enter {
                messages: vec![message],
                starts_request_series: true,
            }
        );
    }

    #[test]
    fn config_validation_reuses_the_service_messages() {
        assert_eq!(
            resolve_value(&json!({})).unwrap().max_references,
            crate::units::u035a::MAX_REFERENCES
        );
        assert_eq!(
            resolve_value(&json!({"maxReferences": 0}))
                .unwrap_err()
                .to_string(),
            "session-reference: maxReferences must be a positive safe integer"
        );
        assert_eq!(
            resolve_value(&json!({"maxReferences": 4}))
                .unwrap_err()
                .to_string(),
            "session-reference: maxReferences must not exceed 3"
        );
        assert_eq!(
            resolve_value(&json!({"referenceContextFraction": 2.0}))
                .unwrap_err()
                .to_string(),
            "session-reference: referenceContextFraction must be between zero and one"
        );
        assert_eq!(
            resolve_value(&json!({"candidateLimit": -1}))
                .unwrap_err()
                .to_string(),
            "session-reference: candidateLimit must be a positive safe integer"
        );
        assert_eq!(
            resolve_value(&json!([])).unwrap_err().to_string(),
            "session-reference: configuration must be an object"
        );
    }
}
