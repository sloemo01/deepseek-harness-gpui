//! The `upstream-skills` plugin: the host service CLI app plugins register with.
//!
//! Port of `packages/connector/upstream-skills/src/index.ts`: `apply` mounts
//! one `UpstreamSkills` service under `upstreamSkills`, exactly as the oracle's
//! service class does, so a CLI plugin registration downloads, verifies, and
//! publishes its pinned upstream files and lists the entry skill once they are
//! in place. The service is runtime-neutral; this module supplies the two
//! composition facts it cannot own: the resolved `Config`, and a registrar that
//! turns the `skills` registry into the registration capability the service
//! borrows from the caller's context.

use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_skill_skill::units::u031c::{
    SkillProvider, SkillProviderControl, SkillRegistrationDisposer, SkillRegistry,
};

use crate::units::u042a::UpstreamSkillsRegistration;
use crate::units::u042a::service::{
    Config, PartialConfig, UpstreamProfileContext, UpstreamProviderControl,
    UpstreamProviderRegistrar, UpstreamSkillProvider, UpstreamSkills, UpstreamSkillsHandle,
    UpstreamSkillsLogger, resolve_config,
};

/// Cordis plugin identity: the package name, which the oracle derives from its
/// module location because the service class exports no `name`.
pub const NAME: &str = "upstream-skills";

/// Services the mounted service reads: the skill registry its registrations
/// enter, on the registering plugin's behalf.
pub const INJECT: [&str; 1] = ["skills"];

/// Service key the oracle declares as `Context.upstreamSkills`.
pub const SERVICE_KEY: &str = "upstreamSkills";

/// The mounted `upstreamSkills` service.
///
/// The oracle's `register()` reads `this.ctx.skills`; this value carries the
/// registrar resolved from the same context so a caller registers without
/// naming a registry, and keeps the runtime-neutral service underneath.
pub struct UpstreamSkillsService {
    service: Arc<UpstreamSkills>,
    registrar: Arc<dyn UpstreamProviderRegistrar>,
}

impl UpstreamSkillsService {
    /// The resolved service configuration.
    pub fn config(&self) -> &Config {
        self.service.config()
    }

    /// Register the calling plugin's entry skill and start downloading its
    /// upstream files unless they are in place.
    ///
    /// # Errors
    /// Fails when the entry has no skill name or description in its
    /// frontmatter, `skillsDir` is not a directory, or a skill provider with
    /// the same name is already registered.
    pub fn register(
        &self,
        registration: UpstreamSkillsRegistration,
    ) -> std::result::Result<UpstreamSkillsHandle, String> {
        self.service.register(registration, self.registrar.as_ref())
    }
}

/// Parse one composed row's config exactly as the oracle's schema does:
/// unknown keys stay unread, `skillsUrls` defaults to the archive host and must
/// hold at least one HTTPS prefix, and `skillsTimeoutMs` defaults to 120000.
///
/// # Errors
/// Fails on a non-object config, a non-array or empty `skillsUrls`, an element
/// that is not an acceptable HTTPS prefix, or a `skillsTimeoutMs` outside
/// `1..=MAX_TIMER_DELAY_MS` including non-integers.
pub fn parse_config(config: Value) -> Result<Config> {
    let config = if config.is_null() {
        Value::Object(Default::default())
    } else {
        config
    };
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("expected object but got {}", js_display(&config)))?;
    let skills_urls = match object.get("skillsUrls") {
        None | Some(Value::Null) => None,
        Some(Value::Array(values)) => {
            let mut urls = Vec::with_capacity(values.len());
            for value in values {
                match value.as_str() {
                    Some(url) => urls.push(url.to_owned()),
                    None => {
                        return Err(anyhow!(
                            "$.skillsUrls expected string but got {}",
                            js_display(value)
                        ));
                    }
                }
            }
            Some(urls)
        }
        Some(value) => {
            return Err(anyhow!(
                "$.skillsUrls expected array but got {}",
                js_display(value)
            ));
        }
    };
    let skills_timeout_ms = match object.get("skillsTimeoutMs") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => Some(number.as_f64().ok_or_else(|| {
            anyhow!(
                "$.skillsTimeoutMs expected number but got {}",
                js_display(&Value::Number(number.clone()))
            )
        })?),
        Some(value) => {
            return Err(anyhow!(
                "$.skillsTimeoutMs expected number but got {}",
                js_display(value)
            ));
        }
    };
    resolve_config(PartialConfig {
        skills_urls,
        skills_timeout_ms,
    })
    .map_err(|error| anyhow!(error))
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(_) => "[array]".to_owned(),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// Forward the service's warnings to the host log.
struct TracingLogger;

impl UpstreamSkillsLogger for TracingLogger {
    fn warn(&self, message: &str, error: &str) {
        dsh_prelude::tracing::warn!("{message}: {error}");
    }
}

/// The row's plugin: one service instance per composed row.
pub struct UpstreamSkillsPlugin {
    config: Config,
    profile: Option<UpstreamProfileContext>,
}

impl UpstreamSkillsPlugin {
    /// Build from already resolved configuration.
    pub fn new(config: Config, profile: Option<UpstreamProfileContext>) -> Self {
        Self { config, profile }
    }

    /// Build from one composed row's config value.
    ///
    /// # Errors
    /// See [`parse_config`].
    pub fn parse(config: Value, profile: Option<UpstreamProfileContext>) -> Result<Self> {
        Ok(Self::new(parse_config(config)?, profile))
    }
}

#[async_trait]
impl Plugin for UpstreamSkillsPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = Arc::new(UpstreamSkills::new(
            self.config.clone(),
            Arc::new(TracingLogger),
            self.profile.clone(),
        ));
        let registrar = Arc::new(RegistryRegistrar {
            services: ctx.weak_services(),
        });
        ctx.provide(
            SERVICE_KEY,
            Arc::new(UpstreamSkillsService { service, registrar }),
        )?;
        Ok(())
    }
}

/// [`UpstreamProviderRegistrar`] over the production `skills` registry.
struct RegistryRegistrar {
    services: WeakServices,
}

/// Provider registered when a registration's constructor rejects the row, so
/// the registry has something to withdraw before the failure surfaces.
struct RejectedProvider;

#[async_trait]
impl SkillProvider for RejectedProvider {
    fn name(&self) -> &str {
        NAME
    }

    async fn list(
        &self,
        _options: &dsh_skill_skill::units::u031c::SkillLookupOptions,
    ) -> std::result::Result<
        dsh_skill_skill::units::u031c::SkillProviderObservation,
        dsh_skill_skill::units::u031c::SkillError,
    > {
        Ok(dsh_skill_skill::units::u031c::SkillProviderObservation {
            candidates: vec![],
            complete: false,
        })
    }

    async fn get(
        &self,
        _candidate: &dsh_skill_skill::units::u031c::SkillCandidate,
        _options: &dsh_skill_skill::units::u031c::SkillLookupOptions,
    ) -> std::result::Result<
        Option<dsh_skill_skill::units::u031c::SkillDefinition>,
        dsh_skill_skill::units::u031c::SkillError,
    > {
        Ok(None)
    }
}

impl UpstreamProviderRegistrar for RegistryRegistrar {
    fn register_provider(
        &self,
        create: Box<
            dyn FnOnce(
                    &UpstreamProviderControl,
                ) -> std::result::Result<Arc<UpstreamSkillProvider>, String>
                + Send,
        >,
    ) -> std::result::Result<Box<dyn FnOnce() + Send>, String> {
        let registry = self
            .services
            .get::<SkillRegistry>("skills")
            .ok_or_else(|| format!("{NAME}: missing required service skills"))?;
        // A provider constructor can reject the registration (a `skillsDir`
        // that is not a directory); the registry's factory cannot fail, so the
        // rejection is recorded and the just-created registration withdrawn.
        let failure: Arc<Mutex<Option<String>>> = Arc::default();
        let recorded = Arc::clone(&failure);
        let registration: std::result::Result<SkillRegistrationDisposer, _> = registry
            .register_provider(None, move |control: &SkillProviderControl| {
                let invalidate = control.clone();
                let bridged = UpstreamProviderControl::new(control.signal.clone(), move || {
                    invalidate.invalidate();
                });
                match create(&bridged) {
                    Ok(provider) => provider as Arc<dyn SkillProvider>,
                    Err(error) => {
                        *recorded.lock().expect("upstream-skills failure poisoned") = Some(error);
                        Arc::new(RejectedProvider)
                    }
                }
            });
        let disposer = match registration {
            Ok(disposer) => disposer,
            Err(error) => return Err(error.to_string()),
        };
        let rejected = failure
            .lock()
            .expect("upstream-skills failure poisoned")
            .take();
        if let Some(error) = rejected {
            disposer.dispose();
            return Err(error);
        }
        Ok(Box::new(move || disposer.dispose()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    use dsh_prelude::serde_json::json;
    use dsh_skill_skill::units::u031c::{NoopLogger, SkillViewOptions};

    const DEFAULT_URL: &str = "https://codeload.github.com";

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

    /// One throwaway directory; the test owns its removal.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "dsh-upstream-skills-{label}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn mounts_the_upstream_skills_service_under_its_oracle_key() {
        let registry = registry();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillsProvider(Arc::clone(&registry)))
            .await
            .unwrap();
        runtime
            .mount(&UpstreamSkillsPlugin::parse(json!({}), None).unwrap())
            .await
            .unwrap();
        let service = runtime
            .get::<UpstreamSkillsService>(SERVICE_KEY)
            .expect("upstreamSkills is provided");
        assert_eq!(service.config().skills_urls, vec![DEFAULT_URL.to_owned()]);
        assert_eq!(service.config().skills_timeout_ms, 120_000);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_configured_skills_directory_publishes_the_entry_skill() {
        let dir = TempDir::new("skills-dir");
        std::fs::write(
            dir.0.join("SKILL.md"),
            "---\nname: vendor-entry\ndescription: Vendor entry skill.\n---\n\n# Entry\n",
        )
        .unwrap();
        let registry = registry();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillsProvider(Arc::clone(&registry)))
            .await
            .unwrap();
        runtime
            .mount(&UpstreamSkillsPlugin::parse(json!({}), None).unwrap())
            .await
            .unwrap();
        let service = runtime
            .get::<UpstreamSkillsService>(SERVICE_KEY)
            .expect("upstreamSkills is provided");
        let handle = service
            .register(UpstreamSkillsRegistration {
                name: "vendor".into(),
                entry: dir.0.join("SKILL.md").to_string_lossy().into_owned(),
                set: crate::units::u042a::UpstreamSkillSet {
                    selection: crate::units::u042a::UpstreamSkillSelection {
                        repository: "vendor/repo".into(),
                        commit: "0".repeat(40),
                        directory: "skills".into(),
                        license: "LICENSE".into(),
                        exclude: vec![],
                    },
                    bytes: 1,
                    sha256: "0".repeat(64),
                },
                skills_dir: Some(dir.0.to_string_lossy().into_owned()),
            })
            .expect("registration");
        assert_eq!(
            handle.state(),
            crate::units::u042a::UpstreamSkillsState::Installed
        );
        let snapshot = registry.list(&SkillViewOptions::default()).await.unwrap();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].name, "vendor-entry");
        assert_eq!(snapshot[0].provider, "vendor");
        // The registration belongs to the caller: disposing it withdraws the skill.
        handle.dispose();
        assert!(
            registry
                .list(&SkillViewOptions::default())
                .await
                .unwrap()
                .is_empty()
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_rejected_registration_leaves_no_provider_behind() {
        let registry = registry();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&SkillsProvider(Arc::clone(&registry)))
            .await
            .unwrap();
        runtime
            .mount(&UpstreamSkillsPlugin::parse(json!({}), None).unwrap())
            .await
            .unwrap();
        let service = runtime
            .get::<UpstreamSkillsService>(SERVICE_KEY)
            .expect("upstreamSkills is provided");
        let dir = TempDir::new("missing-skills-dir");
        let entry = dir.0.join("SKILL.md");
        std::fs::write(
            &entry,
            "---\nname: vendor-entry\ndescription: Entry.\n---\n# Body\n",
        )
        .unwrap();
        let error = service
            .register(UpstreamSkillsRegistration {
                name: "vendor".into(),
                entry: entry.to_string_lossy().into_owned(),
                set: crate::units::u042a::UpstreamSkillSet {
                    selection: crate::units::u042a::UpstreamSkillSelection {
                        repository: "vendor/repo".into(),
                        commit: "0".repeat(40),
                        directory: "skills".into(),
                        license: "LICENSE".into(),
                        exclude: vec![],
                    },
                    bytes: 1,
                    sha256: "0".repeat(64),
                },
                skills_dir: Some(dir.0.join("absent").to_string_lossy().into_owned()),
            })
            .err()
            .expect("a missing skillsDir rejects the registration");
        assert!(error.contains("is not a directory"), "{error}");
        assert!(
            registry
                .list(&SkillViewOptions::default())
                .await
                .unwrap()
                .is_empty()
        );
        runtime.shutdown().await;
    }

    #[test]
    fn config_defaults_and_validation_match_the_schema() {
        assert_eq!(
            parse_config(Value::Null).unwrap().skills_urls,
            vec![DEFAULT_URL]
        );
        assert_eq!(
            parse_config(
                json!({"skillsUrls": ["https://mirror.example/base"], "skillsTimeoutMs": 5000})
            )
            .unwrap(),
            Config {
                skills_urls: vec!["https://mirror.example/base".into()],
                skills_timeout_ms: 5000,
            }
        );
        let error = parse_config(json!({"skillsUrls": []}))
            .err()
            .expect("empty");
        assert_eq!(
            error.to_string(),
            "skillsUrls: must contain at least 1 element"
        );
        let error = parse_config(json!({"skillsUrls": ["http://insecure.example"]}))
            .err()
            .expect("insecure");
        assert_eq!(
            error.to_string(),
            "skillsUrls: http://insecure.example is not an HTTPS URL without credentials, a query, or a fragment"
        );
        let error = parse_config(json!({"skillsTimeoutMs": 0}))
            .err()
            .expect("zero");
        assert!(
            error
                .to_string()
                .starts_with("skillsTimeoutMs: must be a positive integer")
        );
        let error = parse_config(json!({"skillsTimeoutMs": 1.5}))
            .err()
            .expect("fraction");
        assert!(
            error
                .to_string()
                .starts_with("skillsTimeoutMs: must be a positive integer")
        );
        assert_eq!(
            parse_config(json!({"skillsUrls": "https://one.example"}))
                .err()
                .unwrap()
                .to_string(),
            "$.skillsUrls expected array but got https://one.example"
        );
        assert_eq!(
            parse_config(json!([1])).err().unwrap().to_string(),
            "expected object but got [array]"
        );
        // Unknown keys stay unread, as an open schemastery object does.
        assert!(parse_config(json!({"unknown": true})).is_ok());
    }
}
