//! The `skill-badge` plugin: publish the bundled `dsh-badge` skill provider.
//!
//! Port of `packages/experimental/skill-badge/src/index.ts` `apply()`: resolve
//! the `skills` registry and call `registerProvider(() => provider)`. The
//! behaviour library in [`crate::units::u076a`] owns the candidate, the loaded
//! definition, and the resource payloads; this module owns only the registry
//! binding and the provider adapter.
//!
//! The row reads no config, so the plugin is a unit struct and its factory
//! defers config interpolation.

use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_skill_skill::units::u031c::{
    SkillCandidate, SkillDefinition, SkillError, SkillErrorCode, SkillInvocationPolicy,
    SkillLookupOptions, SkillProvider, SkillProviderObservation, SkillRegistrationDisposer,
    SkillRegistry, SkillResourceBase, SkillSummary,
};

use crate::units::u076a as badge;

/// Cordis plugin identity (`export const name`).
pub const NAME: &str = badge::PLUGIN_NAME;

/// Services required by the bundled provider (`export const inject`).
pub const INJECT: &[&str] = badge::INJECT;

/// The `dsh-badge` provider registration.
///
/// The TypeScript row is a function plugin with no config, so this carries no
/// state: one mounted instance contributes exactly one provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct SkillBadgePlugin;

#[async_trait]
impl Plugin for SkillBadgePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<SkillRegistry>(SKILLS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("skill-badge: missing required service {SKILLS_SERVICE_KEY}"))?;
        let port = RegistryPort {
            registry,
            failure: Mutex::new(None),
            disposer: Mutex::new(None),
        };
        badge::apply(&port).map_err(|error| anyhow!("{error}"))?;
        // `registerProvider` throws in the oracle; the port records the
        // registry's rejection so the load fails instead of dropping the skill.
        let failure = port
            .failure
            .lock()
            .expect("skill-badge registration poisoned")
            .take();
        if let Some(error) = failure {
            return Err(anyhow!("skill-badge: {error}"));
        }
        let disposer = port
            .disposer
            .lock()
            .expect("skill-badge registration poisoned")
            .take();
        if let Some(disposer) = disposer {
            ctx.effect(move || async move {
                disposer.dispose();
            })?;
        }
        Ok(())
    }
}

/// Service key the oracle injects as `skills`.
pub const SKILLS_SERVICE_KEY: &str = "skills";

/// [`badge::SkillRegistryFacade`] over the production `skills` registry.
struct RegistryPort {
    registry: Arc<SkillRegistry>,
    failure: Mutex<Option<SkillError>>,
    disposer: Mutex<Option<SkillRegistrationDisposer>>,
}

impl badge::SkillRegistryFacade for RegistryPort {
    fn register_provider(
        &self,
        create: badge::SkillProviderFactory,
    ) -> dsh_prelude::anyhow::Result<()> {
        // The provider is workspace- and cancellation-independent, so the
        // registry control object is deliberately unused: this row never asks
        // the registry to invalidate a catalog.
        let registration = self.registry.register_provider(None, move |_control| {
            let provider = create();
            Arc::new(BadgeProviderAdapter(provider))
        });
        match registration {
            Ok(disposer) => {
                *self
                    .disposer
                    .lock()
                    .expect("skill-badge disposer poisoned") = Some(disposer);
            }
            Err(error) => {
                *self.failure.lock().expect("skill-badge failure poisoned") = Some(error);
            }
        }
        Ok(())
    }
}

/// The bundled provider as the `skills` registry consumes it.
struct BadgeProviderAdapter(Arc<dyn badge::SkillProvider>);

fn summary(candidate: &badge::SkillCandidate) -> SkillSummary {
    SkillSummary {
        // The bundled skill ships no instruction file on a discovered path.
        path: None,
        name: candidate.name.to_owned(),
        description: candidate.description.to_owned(),
        when_to_use: None,
        invocation: SkillInvocationPolicy {
            model_invocable: candidate.invocation.model_invocable,
            user_invocable: candidate.invocation.user_invocable,
        },
        source: candidate.source.to_owned(),
        provider: candidate.provider.to_owned(),
        resource_base: Some(match &candidate.resource_base {
            badge::SkillResourceBase::Directory { path } => {
                SkillResourceBase::Directory { path: path.clone() }
            }
            badge::SkillResourceBase::Url { url } => SkillResourceBase::Url { url: url.clone() },
            badge::SkillResourceBase::Opaque { description } => SkillResourceBase::Opaque {
                description: description.clone(),
            },
        }),
    }
}

#[async_trait]
impl SkillProvider for BadgeProviderAdapter {
    fn name(&self) -> &str {
        badge::PROVIDER_NAME
    }

    async fn list(
        &self,
        options: &SkillLookupOptions,
    ) -> std::result::Result<SkillProviderObservation, SkillError> {
        // The bundled provider ignores cancellation exactly as the oracle's
        // `list: () => Promise.resolve([CANDIDATE])` does; the registry owns
        // abort arbitration around the call.
        let lookup = badge::SkillLookupOptions {
            cwd: options.cwd.clone(),
        };
        let candidates = self.0.list(&lookup).await;
        Ok(SkillProviderObservation {
            complete: true,
            candidates: candidates
                .into_iter()
                .map(|candidate| SkillCandidate {
                    summary: summary(&candidate),
                    // `BUNDLED_SKILL_RANK` is 600.
                    rank: i64::from(candidate.rank),
                    locator: Arc::new(candidate),
                    metadata: None,
                })
                .collect(),
        })
    }

    async fn get(
        &self,
        candidate: &SkillCandidate,
        options: &SkillLookupOptions,
    ) -> std::result::Result<Option<SkillDefinition>, SkillError> {
        let candidate = candidate
            .locator
            .downcast_ref::<badge::SkillCandidate>()
            .ok_or_else(|| {
                SkillError::new(
                    "skill-badge: candidate was not produced by the dsh-badge provider",
                    SkillErrorCode::SkillInvalidDefinition,
                )
            })?;
        let lookup = badge::SkillLookupOptions {
            cwd: options.cwd.clone(),
        };
        let loaded = self
            .0
            .get(candidate, &lookup)
            .await
            .map_err(|error| {
                SkillError::new(
                    format!("skill-badge: failed to read the bundled skill body: {error}"),
                    SkillErrorCode::SkillReadFailed,
                )
            })?;
        Ok(Some(SkillDefinition {
            summary: summary(candidate),
            content: loaded.content,
            metadata: None,
        }))
    }
}

/// The row accepts no configuration; a non-null value would be ignored by the
/// oracle because the module exports no `Config`. Reject it so a mistaken
/// profile entry fails loudly instead of silently losing settings.
///
/// # Errors
/// Fails for any config other than `null`, `{}`.
pub fn validate_config(config: &Value) -> Result<()> {
    match config {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(anyhow!(
            "skill-badge: this row has no configuration schema, but the profile entry sets {} field(s)",
            config
                .as_object()
                .map_or(0, dsh_prelude::serde_json::Map::len)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_prelude::serde_json::json;
    use dsh_skill_skill::units::u031c::{
        AbortSignal, NoopLogger, SkillCatalogSnapshot, SkillViewOptions,
    };

    struct SkillsProvider(Arc<SkillRegistry>);

    #[async_trait]
    impl Plugin for SkillsProvider {
        fn name(&self) -> &'static str {
            "skills"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(SKILLS_SERVICE_KEY, Arc::clone(&self.0))?;
            Ok(())
        }
    }

    fn registry() -> Arc<SkillRegistry> {
        SkillRegistry::new(Default::default(), Arc::new(NoopLogger))
    }

    async fn mounted() -> (dsh_cordis::Runtime, Arc<SkillRegistry>) {
        let registry = registry();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillsProvider(Arc::clone(&registry)))
            .await
            .unwrap();
        runtime.mount(&SkillBadgePlugin).await.unwrap();
        (runtime, registry)
    }

    fn snapshot_names(snapshot: &SkillCatalogSnapshot) -> Vec<&str> {
        snapshot
            .skills
            .iter()
            .map(|skill| skill.name.as_str())
            .collect()
    }

    #[test]
    fn plugin_identity_matches_the_source_module() {
        assert_eq!(NAME, "skill-badge");
        assert_eq!(INJECT, ["skills"]);
    }

    #[test]
    fn a_row_without_a_config_schema_rejects_settings() {
        assert!(validate_config(&Value::Null).is_ok());
        assert!(validate_config(&json!({})).is_ok());
        assert!(validate_config(&json!({"rank": 1})).is_err());
    }

    #[tokio::test]
    async fn registers_the_bundled_badge_skill_with_the_registry() {
        let (runtime, registry) = mounted().await;
        let snapshot = registry
            .snapshot(&SkillViewOptions::default())
            .await
            .unwrap();
        assert_eq!(snapshot_names(&snapshot), ["dsh-badge"]);
        let row = &snapshot.skills[0];
        assert_eq!(row.provider, "dsh-badge");
        assert_eq!(row.source, "bundled");
        assert_eq!(row.description, badge::DESCRIPTION);
        assert_eq!(row.path, None);
        assert!(row.invocation.model_invocable && row.invocation.user_invocable);
        assert!(matches!(
            row.resource_base,
            Some(SkillResourceBase::Directory { .. })
        ));
        assert!(snapshot.complete);
        runtime.shutdown().await;
        assert!(
            registry
                .snapshot(&SkillViewOptions::default())
                .await
                .unwrap()
                .skills
                .is_empty(),
            "disposal withdraws exactly this provider registration"
        );
    }

    #[tokio::test]
    async fn loaded_definition_carries_the_embedded_body() {
        let (runtime, registry) = mounted().await;
        let definition = registry
            .get("dsh-badge", &SkillViewOptions::default())
            .await
            .unwrap()
            .expect("dsh-badge loads");
        assert_eq!(definition.summary.name, "dsh-badge");
        assert_eq!(definition.content, badge::SKILL_BODY);
        assert!(definition.content.contains("powered_by-dsh"));
        assert!(definition.metadata.is_none());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn duplicate_registration_is_rejected_and_keeps_the_first_provider() {
        let (mut runtime, registry) = mounted().await;
        let second = runtime.mount(&SkillBadgePlugin).await;
        assert!(
            second.is_err(),
            "a second registration of the same provider name must fail"
        );
        assert_eq!(
            snapshot_names(
                &registry
                    .snapshot(&SkillViewOptions::default())
                    .await
                    .unwrap()
            ),
            ["dsh-badge"]
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn pre_aborted_lookups_settle_without_reading_the_body() {
        let (runtime, registry) = mounted().await;
        let signal = AbortSignal::default();
        signal.abort();
        let failed = registry
            .list(&SkillViewOptions {
                signal: Some(signal),
                ..SkillViewOptions::default()
            })
            .await;
        assert!(failed.is_err(), "an aborted catalog must not report skills");
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn missing_skills_service_fails_loudly() {
        let mut runtime = dsh_cordis::Runtime::new();
        let error = runtime.mount(&SkillBadgePlugin).await.unwrap_err();
        assert!(
            format!("{error:#}").contains("skill-badge: missing required service skills"),
            "{error:#}"
        );
    }
}
