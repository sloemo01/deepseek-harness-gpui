//! Cordis face of `@deepseek-ai/dsh-skill`.
//!
//! The oracle plugin is the `SkillRegistry` service class published as
//! `skills`; its `Config` schema is the only setting and its `skills/change`
//! notification is the catalog invalidation consumers refetch on. Mounting
//! publishes one empty registry; providers and runtime contributions register
//! through the service.

use std::fmt;
use std::sync::Arc;

use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, EventPlane};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde::Deserialize,
    serde_json::Value,
};

use crate::units::u031c::{
    DEFAULT_COLLECT_CACHE_ENTRIES, SkillLogger, SkillRegistry, SkillRegistryConfig,
};

/// Cordis service key published by the oracle service class.
pub const SKILLS_SERVICE_KEY: &str = "skills";

/// Notification consumers subscribe to for catalog invalidation.
pub const SKILLS_CHANGE_EVENT: &str = "skills/change";

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "skill";

/// Wire configuration: the completed-catalog cache bound.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct Config {
    pub collect_cache_max_entries: Option<f64>,
}

/// A rejected configuration value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Resolve the registry configuration, rejecting a non-integer or
    /// non-positive cache bound exactly as `assertPositiveInteger` does.
    pub fn resolve(self) -> std::result::Result<SkillRegistryConfig, ConfigError> {
        let value = self
            .collect_cache_max_entries
            .unwrap_or(DEFAULT_COLLECT_CACHE_ENTRIES as f64);
        if !value.is_finite() || value.fract() != 0.0 || value < 1.0 {
            return Err(ConfigError(
                "skill: collectCacheMaxEntries must be an integer greater than or equal to 1".into(),
            ));
        }
        Ok(SkillRegistryConfig {
            collect_cache_max_entries: value as usize,
        })
    }
}

/// Logger backed by tracing, matching the runtime's warning channel.
struct TracingSkillLogger;

impl SkillLogger for TracingSkillLogger {
    fn warn(&self, message: &str) {
        dsh_prelude::tracing::warn!("{message}");
    }
}

/// Publishes the skill provider registry as the `skills` service.
pub struct SkillPlugin {
    config: SkillRegistryConfig,
}

impl SkillPlugin {
    /// Resolve a raw `Config` value once, at load time, so a rejected cache
    /// bound fails before the service appears.
    pub fn resolve(value: Value) -> Result<Self> {
        let config: Config = dsh_prelude::serde_json::from_value(value)
            .map_err(|error| anyhow!("skill config: {error}"))?;
        let config = config.resolve().map_err(|error| anyhow!("{error}"))?;
        Ok(Self::with_config(config))
    }

    /// Build the plugin from an already resolved configuration.
    pub fn with_config(config: SkillRegistryConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Plugin for SkillPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = SkillRegistry::new(self.config, Arc::new(TracingSkillLogger));
        // The oracle dispatches `skills/change` on its context; forward the
        // registry's own invalidation to the native event plane when the
        // composition provides one. Listener failures never veto a mutation.
        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            let event = plane.event::<()>(SKILLS_CHANGE_EVENT);
            registry.on_change(Box::new(move || {
                if let Err(error) = event.emit(&()) {
                    dsh_prelude::tracing::warn!("skills/change listener failed: {error}");
                }
            }));
        }
        ctx.provide(SKILLS_SERVICE_KEY, registry)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u031c::{
        SkillInvocationPolicy, SkillRegistration, SkillSource, SkillSummary, SkillViewOptions,
    };
    use dsh_cordis::EventPlaneProvider;
    use dsh_prelude::serde_json::json;

    fn runtime_skill(name: &str, description: &str) -> SkillRegistration {
        SkillRegistration {
            summary: SkillSummary {
                path: None,
                name: name.into(),
                description: description.into(),
                when_to_use: None,
                invocation: SkillInvocationPolicy {
                    model_invocable: true,
                    user_invocable: true,
                },
                source: SkillSource::from("runtime"),
                provider: "runtime".into(),
                resource_base: None,
            },
            content: format!("# {name}\n"),
            metadata: None,
        }
    }

    #[tokio::test]
    async fn mounting_publishes_an_empty_registry() {
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillPlugin::resolve(json!({})).unwrap())
            .await
            .unwrap();
        let registry = runtime
            .get::<SkillRegistry>(SKILLS_SERVICE_KEY)
            .expect("skills service is published");
        let options = SkillViewOptions::default();
        assert!(registry.list(&options).await.unwrap().is_empty());
        let mut registration = Some(registry.register(None, runtime_skill("beta", "b")).unwrap());
        registry.register(None, runtime_skill("alpha", "a")).unwrap();
        let summaries = registry.list(&options).await.unwrap();
        assert_eq!(
            summaries
                .iter()
                .map(|summary| summary.name.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "beta"]
        );
        assert_eq!(summaries[1].provider, "runtime");
        registration.take().unwrap().dispose();
        assert_eq!(
            registry
                .list(&options)
                .await
                .unwrap()
                .iter()
                .map(|summary| summary.name.as_str())
                .collect::<Vec<_>>(),
            ["alpha"]
        );
        runtime.shutdown().await;
    }

    /// Subscribes from its own activation so the listener is disposed with it.
    struct ChangeSubscriber {
        event: Arc<dsh_cordis::events::Event<()>>,
        seen: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait]
    impl Plugin for ChangeSubscriber {
        fn name(&self) -> &'static str {
            "test-skills-change-subscriber"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            let seen = self.seen.clone();
            self.event.on(ctx, false, move |_: &()| {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            })?;
            Ok(())
        }
    }

    #[tokio::test]
    async fn registry_invalidations_reach_the_event_plane() {
        let plane = Arc::new(EventPlane::new());
        let event = plane.event::<()>(SKILLS_CHANGE_EVENT);
        let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&EventPlaneProvider::new(plane.clone()))
            .await
            .unwrap();
        runtime
            .mount(&ChangeSubscriber {
                event,
                seen: seen.clone(),
            })
            .await
            .unwrap();
        runtime
            .mount(&SkillPlugin::resolve(json!({ "collectCacheMaxEntries": 1 })).unwrap())
            .await
            .unwrap();
        let registry = runtime
            .get::<SkillRegistry>(SKILLS_SERVICE_KEY)
            .expect("skills service is published");
        let _registration = registry.register(None, runtime_skill("alpha", "a")).unwrap();
        assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 1);
        runtime.shutdown().await;
    }

    #[test]
    fn cache_bound_must_be_a_positive_integer() {
        assert_eq!(
            SkillPlugin::resolve(json!({ "collectCacheMaxEntries": 1.5 }))
                .err()
                .expect("non-integer bound rejected")
                .to_string(),
            "skill: collectCacheMaxEntries must be an integer greater than or equal to 1"
        );
        assert_eq!(
            SkillPlugin::resolve(json!({ "collectCacheMaxEntries": 0 }))
                .err()
                .expect("zero bound rejected")
                .to_string(),
            "skill: collectCacheMaxEntries must be an integer greater than or equal to 1"
        );
        assert_eq!(
            SkillPlugin::resolve(json!({ "collectCacheMaxEntries": 1 }))
                .unwrap()
                .config
                .collect_cache_max_entries,
            1
        );
        assert_eq!(
            SkillPlugin::resolve(json!({}))
                .unwrap()
                .config
                .collect_cache_max_entries,
            128
        );
    }
}
