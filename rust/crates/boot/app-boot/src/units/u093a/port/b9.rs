//! Native factories for the `port-b9` rows: session projections and storage
//! backends.
//!
//! Row → plugin:
//! - `@deepseek-ai/dsh-storage-json` → `dsh_storage_storage_json::plugin`
//! - `@deepseek-ai/dsh-storage-domain` → `dsh_storage_storage_domain::plugin`
//! - `@deepseek-ai/dsh-token-meter` → `dsh_llm_token_meter::plugin`
//! - `@deepseek-ai/dsh-session-title` → `dsh_session_session_title::plugin`
//! - `@deepseek-ai/dsh-session-reference` → `dsh_context_session_reference::plugin`
//!
//! Every row reads its settings, so none of these factories defers config
//! interpolation: the values are the row's contract (a required storage root,
//! a backend route, the title limits, the reference budgets), and rejecting a
//! bad config at construction is the documented behaviour.
//!
//! [`register`] binds the four rows whose seams are native;
//! [`register_session_reference`] binds the fifth once the host compositions
//! own its resolver ports.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_prelude::{anyhow::Result, serde_json::Value};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

// Rows and the services their oracle `inject` lists declare.
pub const STORAGE_JSON: &str = "@deepseek-ai/dsh-storage-json";
pub const STORAGE_DOMAIN: &str = "@deepseek-ai/dsh-storage-domain";
pub const TOKEN_METER: &str = "@deepseek-ai/dsh-token-meter";
pub const SESSION_TITLE: &str = "@deepseek-ai/dsh-session-title";
pub const SESSION_REFERENCE: &str = "@deepseek-ai/dsh-session-reference";

/// `json` KV backend registration.
struct StorageJsonFactory([String; 1]);

impl NativeFactory for StorageJsonFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let plugin = dsh_storage_storage_json::plugin::JsonStoragePlugin::from_value(&config)?;
        Ok(Arc::new(plugin))
    }
}

/// Domain data form over routed backends.
struct StorageDomainFactory([String; 1]);

impl NativeFactory for StorageDomainFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let plugin = dsh_storage_storage_domain::plugin::StorageDomainPlugin::from_value(&config)?;
        Ok(Arc::new(plugin))
    }
}

/// Replay-aware token meter.
struct TokenMeterFactory([String; 1]);

impl NativeFactory for TokenMeterFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let plugin = dsh_llm_token_meter::plugin::TokenMeterPlugin::from_value(&config)?;
        Ok(Arc::new(plugin))
    }
}

/// Log-backed session titles plus the optional provider seat.
struct SessionTitleFactory([String; 3]);

impl NativeFactory for SessionTitleFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let plugin = dsh_session_session_title::plugin::SessionTitlePlugin::from_value(&config)?;
        Ok(Arc::new(plugin))
    }
}

/// Cross-session reference preparation.
///
/// The resolver's ports are composed by the host that owns `sessionQuery`,
/// `sessions`, `sessionProjections`, `llm`, and `spillStore`; this factory
/// constructs the row with the ports the desktop composition supplies. Until
/// those adapters are installed the row publishes its services and refuses
/// reads with `MissingPort` rather than fabricating a snapshot.
struct SessionReferenceFactory {
    services: [String; 3],
    dependencies: dsh_context_session_reference::units::u035a::SessionReferenceDependencies,
}

impl NativeFactory for SessionReferenceFactory {
    fn required_services(&self) -> &[String] {
        &self.services
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let plugin = dsh_context_session_reference::plugin::SessionReferencePlugin::from_value(
            &config,
            self.dependencies.clone(),
        )?;
        Ok(Arc::new(plugin))
    }
}

/// Row names owned by this batch, in bundle order.
pub const ROW_PACKAGES: [&str; 5] = [
    STORAGE_JSON,
    STORAGE_DOMAIN,
    TOKEN_METER,
    SESSION_TITLE,
    SESSION_REFERENCE,
];

/// Register the four rows whose seams are native and return the count.
///
/// `@deepseek-ai/dsh-session-reference` keeps its legacy module until the host
/// owns the five services behind its ports; a native mount without them would
/// replace a working resolver with one that answers `MissingPort`.
pub fn register(registry: &mut Registry) -> usize {
    registry.register_default(
        STORAGE_JSON,
        Arc::new(StorageJsonFactory(["storage".to_string()])),
    );
    registry.register_default(
        STORAGE_DOMAIN,
        Arc::new(StorageDomainFactory(["storage".to_string()])),
    );
    registry.register_default(
        TOKEN_METER,
        Arc::new(TokenMeterFactory(["sessionProjections".to_string()])),
    );
    registry.register_default(
        SESSION_TITLE,
        Arc::new(SessionTitleFactory([
            "sessions".to_string(),
            "sessionProjections".to_string(),
            "agents".to_string(),
        ])),
    );
    4
}

/// Bind the cross-session reference row over the host's resolver ports.
///
/// The host owning `sessionQuery`, `sessions`, `sessionProjections`, `llm` and
/// `spillStore` supplies the dependencies of
/// `dsh_context_session_reference::units::u035a::SessionReferenceDependencies`.
pub fn register_session_reference(
    registry: &mut Registry,
    dependencies: dsh_context_session_reference::units::u035a::SessionReferenceDependencies,
) -> usize {
    registry.register_default(
        SESSION_REFERENCE,
        Arc::new(SessionReferenceFactory {
            services: [
                "sessionQuery".to_string(),
                "sessions".to_string(),
                "sessionProjections".to_string(),
            ],
            dependencies,
        }),
    );
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn reference_services() -> [String; 3] {
        [
            "sessionQuery".to_string(),
            "sessions".to_string(),
            "sessionProjections".to_string(),
        ]
    }

    #[test]
    fn every_row_declares_its_oracle_inject_list() {
        assert_eq!(
            StorageJsonFactory(["storage".to_string()]).required_services(),
            ["storage"]
        );
        assert_eq!(
            StorageDomainFactory(["storage".to_string()]).required_services(),
            ["storage"]
        );
        assert_eq!(
            TokenMeterFactory(["sessionProjections".to_string()]).required_services(),
            ["sessionProjections"]
        );
        assert_eq!(
            SessionTitleFactory([
                "sessions".to_string(),
                "sessionProjections".to_string(),
                "agents".to_string(),
            ])
            .required_services(),
            ["sessions", "sessionProjections", "agents"]
        );
        assert_eq!(
            SessionReferenceFactory {
                services: reference_services(),
                dependencies:
                    dsh_context_session_reference::units::u035a::SessionReferenceDependencies::default(),
            }
            .required_services(),
            ["sessionQuery", "sessions", "sessionProjections"]
        );
    }

    #[test]
    fn config_errors_surface_from_create() {
        let error = StorageJsonFactory(["storage".to_string()])
            .create(json!({}))
            .err()
            .expect("root is required");
        assert_eq!(error.to_string(), "storage-json: root is required");
        let error = StorageDomainFactory(["storage".to_string()])
            .create(json!({}))
            .err()
            .expect("backend is required");
        assert_eq!(error.to_string(), "storage-domain: backend is required");
        let error = TokenMeterFactory(["sessionProjections".to_string()])
            .create(json!({"unexpected": true}))
            .err()
            .expect("unknown keys are rejected");
        assert!(error.to_string().contains("unknown key"));
        let error = SessionTitleFactory([
            "sessions".to_string(),
            "sessionProjections".to_string(),
            "agents".to_string(),
        ])
        .create(json!({}))
        .err()
        .expect("limits are required");
        assert_eq!(
            error.to_string(),
            "session-title: fallbackMaxWords must be a positive integer"
        );
        let error = SessionReferenceFactory {
            services: reference_services(),
            dependencies:
                dsh_context_session_reference::units::u035a::SessionReferenceDependencies::default(),
        }
        .create(json!({"maxReferences": 9}))
        .err()
        .expect("maxReferences is capped");
        assert_eq!(
            error.to_string(),
            "session-reference: maxReferences must not exceed 3"
        );
    }

    #[test]
    fn valid_configs_build_plugins() {
        for (factory, config) in [
            (
                Arc::new(StorageJsonFactory(["storage".to_string()])) as Arc<dyn NativeFactory>,
                json!({"root": "/tmp/dsh-port-b9"}),
            ),
            (
                Arc::new(StorageDomainFactory(["storage".to_string()])) as Arc<dyn NativeFactory>,
                json!({"backend": "json"}),
            ),
            (
                Arc::new(TokenMeterFactory(["sessionProjections".to_string()]))
                    as Arc<dyn NativeFactory>,
                json!({}),
            ),
            (
                Arc::new(SessionTitleFactory([
                    "sessions".to_string(),
                    "sessionProjections".to_string(),
                    "agents".to_string(),
                ])) as Arc<dyn NativeFactory>,
                json!({
                    "fallbackMaxWords": 8,
                    "fallbackMaxBytes": 200,
                    "maxTitleBytes": 400
                }),
            ),
            (
                Arc::new(SessionReferenceFactory {
                    services: reference_services(),
                    dependencies:
                        dsh_context_session_reference::units::u035a::SessionReferenceDependencies::default(),
                }) as Arc<dyn NativeFactory>,
                json!({}),
            ),
        ] {
            let plugin = factory.create(config).expect("valid config builds a plugin");
            let _ = plugin.name();
        }
    }

    #[test]
    fn the_reference_row_waits_for_the_host_ports() {
        let mut registry = Registry::default();
        assert_eq!(register(&mut registry), 4);
        for row in [STORAGE_JSON, STORAGE_DOMAIN, TOKEN_METER, SESSION_TITLE] {
            assert!(registry.has_native(row), "{row} is bound");
        }
        assert!(
            !registry.has_native(SESSION_REFERENCE),
            "the reference row keeps its legacy module until the host owns its ports"
        );
        let dependencies =
            dsh_context_session_reference::units::u035a::SessionReferenceDependencies::default();
        assert_eq!(register_session_reference(&mut registry, dependencies), 1);
        assert!(registry.has_native(SESSION_REFERENCE));
    }
}
