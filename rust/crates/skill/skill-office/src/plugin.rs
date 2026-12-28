//! The `skill-office` plugin: register the bundled `office` skill provider.
//!
//! Port of `packages/skill/skill-office/src/index.ts` `apply()`: resolve the
//! configuration schema, then register the `dsh-office` provider with the
//! `skills` registry. The registry supplies the invalidation control exactly
//! as the oracle's `registerProvider(control => provider)` does, so a load
//! that finds a skill file invalid or missing invalidates the catalog.
//!
//! The behaviour library in [`crate::units::u028c`] owns discovery, parsing,
//! the Python-environment section, and warning de-duplication; this module
//! owns only the registry binding and the provider adapter.

use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_skill_skill::units::u031c::{
    SkillCandidate, SkillDefinition, SkillError, SkillErrorCode, SkillLookupOptions, SkillProvider,
    SkillProviderObservation, SkillRegistrationDisposer, SkillRegistry, SkillResourceBase,
    SkillSummary,
};

use crate::units::u028c as office;

/// Cordis plugin identity (`export const name`).
pub const NAME: &str = office::PLUGIN_NAME;

/// Required services (`export const inject`).
pub const INJECT: [&str; 1] = office::INJECT;

/// The row's plugin: one validated configuration, one provider registration.
pub struct SkillOfficePlugin {
    config: office::ResolvedConfig,
}

impl SkillOfficePlugin {
    /// Validate one composed row's config exactly as the oracle's `Config`
    /// schema does, applying the `pythonEnvironment` default. `assetRoot`
    /// stays optional here: the provider falls back to the packaged assets.
    ///
    /// # Errors
    /// Fails on an unknown or invalid `pythonEnvironment`, a non-string or
    /// empty `assetRoot`, or a non-object config value.
    pub fn parse(config: Value) -> Result<Self> {
        let resolved = office::ConfigSchema
            .validate_json(config)
            .map_err(|error| anyhow!("{error}"))?;
        Ok(Self { config: resolved })
    }

    /// Build from an already resolved configuration.
    pub fn new(config: office::ResolvedConfig) -> Self {
        Self { config }
    }

    /// The resolved configuration this plugin registers with.
    pub fn config(&self) -> &office::ResolvedConfig {
        &self.config
    }
}

#[async_trait]
impl Plugin for SkillOfficePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<SkillRegistry>("skills")
            .ok_or_else(|| anyhow!("skill-office: missing required service skills"))?;
        let port = RegistryPort {
            registry: Arc::clone(&registry),
            failure: Mutex::new(None),
            disposer: Mutex::new(None),
        };
        office::apply(&port, self.config.clone()).map_err(|error| anyhow!("{error}"))?;
        // `registerProvider` throws in the oracle; the port records the
        // registry's rejection so the load fails instead of dropping the skill.
        let failure = port
            .failure
            .lock()
            .expect("skill-office registration poisoned")
            .take();
        if let Some(error) = failure {
            return Err(anyhow!("skill-office: {error}"));
        }
        let disposer = port
            .disposer
            .lock()
            .expect("skill-office registration poisoned")
            .take();
        if let Some(disposer) = disposer {
            ctx.effect(move || async move {
                disposer.dispose();
            })?;
        }
        Ok(())
    }
}

/// [`office::OfficeSkillRegistry`] over the production `skills` registry.
struct RegistryPort {
    registry: Arc<SkillRegistry>,
    failure: Mutex<Option<SkillError>>,
    disposer: Mutex<Option<SkillRegistrationDisposer>>,
}

impl office::OfficeSkillRegistry for RegistryPort {
    fn register_provider(
        &self,
        factory: Box<dyn FnOnce(office::ProviderControl) -> office::OfficeSkillProvider + Send>,
    ) {
        let registration = self.registry.register_provider(None, move |control| {
            let invalidate = control.clone();
            let provider = factory(office::ProviderControl::new(Arc::new(move || {
                invalidate.invalidate();
            })));
            Arc::new(OfficeProviderAdapter(provider))
        });
        match registration {
            Ok(disposer) => {
                *self
                    .disposer
                    .lock()
                    .expect("skill-office disposer poisoned") = Some(disposer);
            }
            Err(error) => {
                *self.failure.lock().expect("skill-office failure poisoned") = Some(error);
            }
        }
    }
}

/// The `dsh-office` provider as the `skills` registry consumes it.
struct OfficeProviderAdapter(office::OfficeSkillProvider);

fn office_error(error: office::SkillOfficeError) -> SkillError {
    SkillError::new(error.to_string(), SkillErrorCode::SkillReadFailed)
}

fn summary(candidate: &office::SkillCandidate) -> SkillSummary {
    SkillSummary {
        path: candidate.path.clone(),
        name: candidate.name.clone(),
        description: candidate.description.clone(),
        when_to_use: candidate.when_to_use.clone(),
        invocation: dsh_skill_skill::units::u031c::SkillInvocationPolicy {
            model_invocable: candidate.invocation.model_invocable,
            user_invocable: candidate.invocation.user_invocable,
        },
        source: candidate.source.clone(),
        provider: candidate.provider.clone(),
        resource_base: candidate.resource_base.as_ref().map(|base| match base {
            office::SkillResourceBase::Directory { path } => {
                SkillResourceBase::Directory { path: path.clone() }
            }
        }),
    }
}

/// Bridge the registry's cancellation into the provider's own signal: the
/// oracle forwards the same `AbortSignal` object, and this task ends when
/// either the lookup settles or the caller aborts.
fn bridged_signal(
    signal: Option<&dsh_skill_skill::units::u031c::AbortSignal>,
) -> Option<office::SkillAbortSignal> {
    let signal = signal.cloned()?;
    let office_signal = office::SkillAbortSignal::aborted();
    if signal.aborted() {
        office_signal.abort();
        return Some(office_signal);
    }
    let bridged = office_signal.clone();
    tokio::spawn(async move {
        signal.wait().await;
        bridged.abort();
    });
    Some(office_signal)
}

#[async_trait]
impl SkillProvider for OfficeProviderAdapter {
    fn name(&self) -> &str {
        office::PROVIDER_NAME
    }

    async fn list(
        &self,
        options: &SkillLookupOptions,
    ) -> std::result::Result<SkillProviderObservation, SkillError> {
        let catalog = self
            .0
            .list(office::SkillLookupOptions {
                signal: bridged_signal(options.signal.as_ref()),
            })
            .await
            .map_err(office_error)?;
        Ok(SkillProviderObservation {
            complete: catalog.complete,
            candidates: catalog
                .candidates
                .into_iter()
                .map(|candidate| SkillCandidate {
                    summary: summary(&candidate),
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
            .downcast_ref::<office::SkillCandidate>()
            .ok_or_else(|| {
                SkillError::new(
                    "skill-office: candidate was not produced by the dsh-office provider",
                    SkillErrorCode::SkillInvalidDefinition,
                )
            })?;
        let loaded = self
            .0
            .get(
                candidate,
                office::SkillLookupOptions {
                    signal: bridged_signal(options.signal.as_ref()),
                },
            )
            .await
            .map_err(office_error)?;
        Ok(loaded.map(|row| SkillDefinition {
            summary: summary(candidate),
            content: row.content,
            metadata: None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_prelude::serde_json::json;
    use dsh_skill_skill::units::u031c::{AbortSignal, NoopLogger, SkillViewOptions};

    struct SkillsProvider(Arc<SkillRegistry>);

    #[async_trait]
    impl Plugin for SkillsProvider {
        fn name(&self) -> &'static str {
            "skills"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("skills", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    fn registry() -> Arc<SkillRegistry> {
        SkillRegistry::new(Default::default(), Arc::new(NoopLogger))
    }

    async fn mounted(config: Value) -> (dsh_cordis::Runtime, Arc<SkillRegistry>) {
        let registry = registry();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillsProvider(Arc::clone(&registry)))
            .await
            .unwrap();
        let plugin = SkillOfficePlugin::parse(config).unwrap();
        runtime.mount(&plugin).await.unwrap();
        (runtime, registry)
    }

    #[tokio::test]
    async fn registers_the_bundled_office_skill_with_the_registry() {
        let (runtime, registry) = mounted(json!({})).await;
        let snapshot = registry
            .snapshot(&SkillViewOptions::default())
            .await
            .unwrap();
        assert_eq!(snapshot.skills.len(), 1, "{:?}", snapshot.skills);
        let row = &snapshot.skills[0];
        assert_eq!(row.name, "office");
        assert_eq!(row.provider, office::PROVIDER_NAME);
        assert_eq!(row.source, "bundled");
        assert_eq!(
            row.path, None,
            "the bundled skill has no filesystem summary path"
        );
        assert!(row.invocation.model_invocable && row.invocation.user_invocable);
        assert!(matches!(
            row.resource_base,
            Some(SkillResourceBase::Directory { .. })
        ));
        assert!(snapshot.complete);
        // Disposing the plugin withdraws exactly its provider registration.
        runtime.shutdown().await;
        assert!(
            registry
                .snapshot(&SkillViewOptions::default())
                .await
                .unwrap()
                .skills
                .is_empty()
        );
    }

    #[tokio::test]
    async fn loaded_content_appends_the_python_environment_section() {
        let (runtime, registry) = mounted(json!({"pythonEnvironment": "user"})).await;
        let definition = registry
            .get("office", &SkillViewOptions::default())
            .await
            .unwrap()
            .expect("office skill loads");
        assert!(definition.content.starts_with("# Office tasks"));
        assert!(definition.content.ends_with(
            "## Python environment\n\nFollow an explicit user or applicable AGENTS.md requirement for a Python environment. Otherwise use the project's or user's existing Python, such as `python3` or `python` on PATH. Before the first script, check that this Python can import the libraries the workflow needs. If Python or a library is missing, tell the user which packages to install; do not install packages into a global environment without the user's agreement."
        ));
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn aborting_the_lookup_stops_provider_work() {
        let (runtime, registry) = mounted(json!({})).await;
        let signal = AbortSignal::default();
        signal.abort();
        let failed = registry
            .list(&SkillViewOptions {
                signal: Some(signal),
                ..Default::default()
            })
            .await;
        assert!(
            failed.is_err(),
            "an aborted lookup does not report a catalog"
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn rejects_a_relative_asset_root_before_registering() {
        let registry = registry();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillsProvider(Arc::clone(&registry)))
            .await
            .unwrap();
        let plugin = SkillOfficePlugin::parse(json!({"assetRoot": "relative/assets"})).unwrap();
        let error = runtime
            .mount(&plugin)
            .await
            .err()
            .expect("relative asset root");
        assert!(
            format!("{error:#}").contains("skill-office: assetRoot must be an absolute directory"),
            "{error:#}"
        );
        assert!(
            registry
                .snapshot(&SkillViewOptions::default())
                .await
                .unwrap()
                .skills
                .is_empty(),
            "a rejected row registers no provider"
        );
    }

    #[test]
    fn rejects_an_unknown_environment() {
        let error = SkillOfficePlugin::parse(json!({"pythonEnvironment": "system"}))
            .err()
            .expect("unknown environment");
        assert_eq!(
            error.to_string(),
            "Error: pythonEnvironment must be \"workspace-dependencies\" or \"user\""
        );
        assert!(SkillOfficePlugin::parse(json!({"assetRoot": ""})).is_err());
        let office_error = office::SkillOfficeError::InvalidAssetRoot;
        assert_eq!(
            office_error.to_string(),
            "Error: skill-office: assetRoot must be an absolute directory"
        );
    }

    #[test]
    fn defaults_match_the_schema() {
        assert_eq!(
            SkillOfficePlugin::parse(json!({})).unwrap().config(),
            &office::ResolvedConfig::default()
        );
        assert_eq!(
            SkillOfficePlugin::parse(json!({"pythonEnvironment": "workspace-dependencies"}))
                .unwrap()
                .config()
                .python_environment,
            office::PythonEnvironment::WorkspaceDependencies
        );
    }
}
