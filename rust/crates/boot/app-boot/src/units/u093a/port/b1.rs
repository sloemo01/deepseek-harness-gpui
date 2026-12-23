//! Native factories for batch `port-b1` (core seams and storage).
//!
//! Six of the seven rows are bound here; `@deepseek-ai/dsh-session-stats` is
//! already served by the host's projection runtime and is stubbed through
//! `DESKTOP_NATIVE_SERVED_ROWS` instead of mounting twice.
//!
//! Rows whose oracle `apply` reads host-owned facts (the profile's live rows,
//! the persisted projection store, the settings runtime catalog) receive them
//! from the composition root through [`B1Wiring`]; everything else is built by
//! the plugin from the context.

use std::path::PathBuf;
use std::sync::Arc;

use crate::units::u093a::{NativeFactory, Registry};
use dsh_boot_config_editor::units::u099a::{ConfigEditorPlugin, LiveProfile};
use dsh_cordis::{Context, Plugin};
use dsh_feedback_command_feedback::plugin::CommandFeedbackPlugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};
use dsh_session_session_projection_cache::units::u031c::{
    Config as ProjectionCacheConfig, ProjectionRegistryPort, SessionProjectionCache,
    SessionStorePort,
};
use dsh_settings_settings::units::u041a::{
    SettingsConfigEditor, SettingsProfileContext, SettingsRuntimeCatalog, SettingsFormsPlugin,
};
use dsh_storage_storage::plugin::StoragePlugin;
use dsh_vendor_timer::plugin::TimerPlugin;

pub use dsh_session_session_projection_cache::plugin::{
    PROJECTION_CACHE_SERVICE_KEY, ProjectionCacheEvents, SessionProjectionCachePlugin,
};

/// Row names owned by this batch, in bundle order.
pub const B1_ROWS: [&str; 7] = [
    "@deepseek-ai/cordis-plugin-timer",
    "@deepseek-ai/dsh-settings",
    "@deepseek-ai/dsh-config-editor",
    "@deepseek-ai/dsh-storage",
    "@deepseek-ai/dsh-command-feedback",
    "@deepseek-ai/dsh-session-projection-cache",
    "@deepseek-ai/dsh-session-stats",
];

/// Rows this module binds to a native factory.
pub const B1_NATIVE_ROWS: [&str; 6] = [
    "@deepseek-ai/cordis-plugin-timer",
    "@deepseek-ai/dsh-settings",
    "@deepseek-ai/dsh-config-editor",
    "@deepseek-ai/dsh-storage",
    "@deepseek-ai/dsh-command-feedback",
    "@deepseek-ai/dsh-session-projection-cache",
];

/// The configuration editor's own document and live profile.
pub struct ConfigEditorWiring {
    pub document: PathBuf,
    pub profile: Arc<dyn LiveProfile>,
}

/// The settings service's persistence, Loader catalog, and profile facts.
pub struct SettingsWiring {
    pub editor: Arc<dyn SettingsConfigEditor>,
    pub runtime: Arc<dyn SettingsRuntimeCatalog>,
    pub profile: SettingsProfileContext,
}

/// The persisted projection cache's store tree and host adapters.
pub struct ProjectionCacheWiring {
    pub root: PathBuf,
    pub projections: Arc<dyn ProjectionRegistryPort>,
    pub sessions: Arc<dyn SessionStorePort>,
    pub events: Arc<dyn ProjectionCacheEvents>,
}

/// Host facts the six native rows cannot resolve from the plugin context.
#[derive(Default)]
pub struct B1Wiring {
    pub config_editor: Option<ConfigEditorWiring>,
    pub settings: Option<SettingsWiring>,
    pub projection_cache: Option<ProjectionCacheWiring>,
}

/// Register every row this batch binds natively and return the count.
///
/// The three context-free rows always register. A host-dependent row registers
/// only when the composition root supplied its adapters, so a composition that
/// does not own a profile still mounts the rest.
pub fn register_b1_factories(registry: &mut Registry, wiring: B1Wiring) -> usize {
    registry.register_default(
        "@deepseek-ai/cordis-plugin-timer",
        Arc::new(ContextFreeFactory::new(Arc::new(TimerPlugin))),
    );
    registry.register_default(
        "@deepseek-ai/dsh-storage",
        Arc::new(ContextFreeFactory::new(Arc::new(StoragePlugin))),
    );
    registry.register_default(
        "@deepseek-ai/dsh-command-feedback",
        Arc::new(RequiredServicesFactory::new(
            vec!["commands".to_owned(), "sessions".to_owned()],
            Arc::new(CommandFeedbackPlugin::default()),
        )),
    );
    let mut count = 3;
    if let Some(config_editor) = wiring.config_editor {
        registry.register_default(
            "@deepseek-ai/dsh-config-editor",
            Arc::new(ContextFreeFactory::new(
                Arc::new(ConfigEditorPlugin {
                    document: config_editor.document,
                    profile: config_editor.profile,
                    gate: Arc::new(dsh_prelude::tokio::sync::Mutex::new(())),
                }),
            )),
        );
        count += 1;
    }
    if let Some(settings) = wiring.settings {
        registry.register_default(
            "@deepseek-ai/dsh-settings",
            Arc::new(ContextFreeFactory::new(
                Arc::new(SettingsFormsPlugin::new(
                    settings.editor,
                    settings.runtime,
                    settings.profile,
                )),
            )),
        );
        count += 1;
    }
    if let Some(cache) = wiring.projection_cache {
        registry.register_default(
            "@deepseek-ai/dsh-session-projection-cache",
            Arc::new(ProjectionCacheFactory { wiring: cache }),
        );
        count += 1;
    }
    count
}

/// A row whose `apply` reads no configuration.
struct ContextFreeFactory {
    plugin: Arc<dyn Plugin>,
}

impl ContextFreeFactory {
    fn new(plugin: Arc<dyn Plugin>) -> Self {
        Self { plugin }
    }
}

impl NativeFactory for ContextFreeFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row's config schema is absent, so the loader has nothing to
        // interpolate before `create`.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(self.plugin.clone())
    }
}

/// A row that reads no config but must wait for services from other rows.
struct RequiredServicesFactory {
    required: Vec<String>,
    plugin: Arc<dyn Plugin>,
}

impl RequiredServicesFactory {
    fn new(required: Vec<String>, plugin: Arc<dyn Plugin>) -> Self {
        Self { required, plugin }
    }
}

impl NativeFactory for RequiredServicesFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn defers_config_interpolation(&self) -> bool {
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(self.plugin.clone())
    }
}

/// The projection cache reads `writeEveryEvents` and `writeIntervalMs` before
/// it activates, so its config is interpolated and validated by the factory.
struct ProjectionCacheFactory {
    wiring: ProjectionCacheWiring,
}

impl NativeFactory for ProjectionCacheFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        false
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: ProjectionCacheConfig = dsh_prelude::serde_json::from_value(config)
            .map_err(|error| anyhow!("session-projection-cache config: {error}"))?;
        let plugin = SessionProjectionCachePlugin::open(
            &self.wiring.root,
            config,
            self.wiring.projections.clone(),
            self.wiring.sessions.clone(),
            self.wiring.events.clone(),
        )
        .map_err(|error| anyhow!("session-projection-cache: {error}"))?;
        Ok(Arc::new(plugin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn context_free_rows_defer_config_interpolation() {
        let factory = ContextFreeFactory::new(Arc::new(TimerPlugin));
        assert!(factory.defers_config_interpolation());
        assert!(factory.required_services().is_empty());
        assert!(Arc::ptr_eq(&factory.create(Value::Null).unwrap(), &factory.create(json!({})).unwrap()));
    }

    #[test]
    fn command_feedback_waits_for_the_command_registry_and_sessions() {
        let factory = RequiredServicesFactory::new(
            vec!["commands".to_owned(), "sessions".to_owned()],
            Arc::new(CommandFeedbackPlugin::default()),
        );
        assert_eq!(factory.required_services(), ["commands", "sessions"]);
        assert!(factory.defers_config_interpolation());
    }

    #[test]
    fn the_projection_cache_factory_validates_its_config_on_create() {
        let directory = std::env::temp_dir().join(format!(
            "dsh-b1-projection-cache-{}",
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let factory = ProjectionCacheFactory {
            wiring: ProjectionCacheWiring {
                root: directory.clone(),
                projections: Arc::new(NoopProjections),
                sessions: Arc::new(NoopSessions),
                events: Arc::new(NoopEvents),
            },
        };
        assert!(!factory.defers_config_interpolation());
        let error = factory
            .create(json!({"writeEveryEvents": 0, "writeIntervalMs": 250}))
            .err()
            .expect("zero trigger rejected");
        assert!(
            format!("{error:#}").contains("writeEveryEvents must be a positive integer"),
            "{error:#}"
        );
        assert!(factory.create(json!({"writeIntervalMs": 250})).is_err());
        let _ = std::fs::remove_dir_all(&directory);
    }

    struct NoopProjections;

    impl ProjectionRegistryPort for NoopProjections {
        fn view_checkpoint(
            &self,
            _: &dsh_session_session_projection_cache::units::u031c::ProjectionCheckpoint,
            _: Option<&[String]>,
        ) -> dsh_session_session_projection_cache::units::u031c::ProjectionValues {
            Default::default()
        }
        fn checkpoint(
            &self,
            _: &dsh_session_session_projection_cache::units::u031c::SessionRef,
        ) -> dsh_session_session_projection_cache::units::u031c::ProjectionCheckpoint {
            Default::default()
        }
        fn hydrate(
            &self,
            _: &dsh_session_session_projection_cache::units::u031c::SessionRef,
            _: &dsh_session_session_projection_cache::units::u031c::ProjectionCheckpoint,
            _: &[dsh_session_session_projection_cache::units::u031c::EventEnvelope],
            _: dsh_session_session_projection_cache::units::u031c::SessionLogOffset,
        ) -> std::result::Result<
            dsh_session_session_projection_cache::units::u031c::ProjectionSnapshot,
            String,
        > {
            unreachable!()
        }
        fn restore(
            &self,
            _: &dsh_session_session_projection_cache::units::u031c::ProjectionCheckpoint,
            _: &[dsh_session_session_projection_cache::units::u031c::EventEnvelope],
            _: dsh_session_session_projection_cache::units::u031c::SessionLogOffset,
            _: &dsh_session_session_projection_cache::units::u031c::SessionHeader,
            _: dsh_session_session_projection_cache::units::u031c::SessionLogOffset,
        ) -> std::result::Result<
            dsh_session_session_projection_cache::units::u031c::RestoredProjection,
            String,
        > {
            unreachable!()
        }
    }

    struct NoopSessions;

    #[async_trait]
    impl SessionStorePort for NoopSessions {
        async fn flush_live_session(
            &self,
            _: &dsh_session_session_projection_cache::units::u031c::SessionRef,
        ) -> std::result::Result<(), String> {
            Ok(())
        }
    }

    struct NoopEvents;

    impl ProjectionCacheEvents for NoopEvents {
        fn install(
            &self,
            _: &Context,
            _: std::sync::Weak<SessionProjectionCache>,
        ) -> Result<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod forwarded_event_payload_tests {
    use super::*;
    use dsh_api_remotes::units::u010b::{API_REMOTE_FORWARDED_EVENTS, ForwardedEventMode};
    use dsh_cordis::EventPlane;
    use dsh_settings_settings::units::u041a::CordisSettingsEventSink;

    /// Every forwarded Host event resolves as the forwarded argument list.
    ///
    /// The Remote forwarder registers each allowlisted name as `Vec<Value>`;
    /// resolving the same name with a concrete payload struct panics the shared
    /// event plane. Producers registered by this batch take part here, so a new
    /// producer that declares a struct payload fails this test at composition
    /// instead of panicking the shipped application.
    #[test]
    fn forwarded_events_are_registered_as_the_argument_list() {
        let plane = Arc::new(EventPlane::new());
        // The settings row registers `settings/document-updated` when its plugin
        // applies; constructing the sink is that exact registration.
        let _settings_sink = CordisSettingsEventSink::new(&plane);
        for entry in API_REMOTE_FORWARDED_EVENTS {
            if entry.mode == ForwardedEventMode::Emit {
                let _ = plane.event::<Vec<Value>>(entry.event);
            }
        }
    }
}
