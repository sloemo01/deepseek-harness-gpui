//! The `storage-domain` plugin: mounts the domain data form on the storage hub.
//!
//! Ported from `packages/storage/storage-domain/src/index.ts`. The plugin owns
//! exactly the composition the oracle's `apply()` owns: construct one facility
//! over the config, mount it as the `domain` storage form, publish it as the
//! `storageDomain` service, and close every domain the consumers left open
//! before unmounting the form — draining writes still emit `domain/changed`.

use std::sync::Arc;

use dsh_cordis::{Context, EventPlane, Plugin, EVENT_PLANE_SERVICE_KEY};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::Value;
use dsh_storage_storage::units::u034c::Storage;

use crate::units::u032c::{Config, DomainFacility};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "storage-domain";

/// The storage hub must be present before the form can mount.
pub const INJECT: [&str; 1] = ["storage"];

/// Service key the mounted facility is published under.
pub const STORAGE_DOMAIN_SERVICE_KEY: &str = "storageDomain";

/// Storage-form name the facility is mounted as.
pub const DOMAIN_FORM: &str = "domain";

/// Parse the plugin config: `backend` is required and `routes` defaults to an
/// empty map, exactly as the schemastery declaration reads.
pub fn parse_config(config: &Value) -> Result<Config> {
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("storage-domain: configuration must be an object"))?;
    let backend = match object.get("backend") {
        None | Some(Value::Null) => {
            return Err(anyhow!("storage-domain: backend is required"));
        }
        Some(Value::String(backend)) => backend.clone(),
        Some(other) => {
            return Err(anyhow!(
                "storage-domain: backend must be a string (got {})",
                json_type_name(other)
            ));
        }
    };
    let mut routes = std::collections::HashMap::new();
    match object.get("routes") {
        None | Some(Value::Null) => {}
        Some(Value::Object(entries)) => {
            for (domain, backend) in entries {
                let backend = backend.as_str().ok_or_else(|| {
                    anyhow!("storage-domain: routes.{domain} must be a string")
                })?;
                routes.insert(domain.clone(), backend.to_owned());
            }
        }
        Some(other) => {
            return Err(anyhow!(
                "storage-domain: routes must be an object (got {})",
                json_type_name(other)
            ));
        }
    }
    Ok(Config { backend, routes })
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The backend service keys this config routes domains to.
pub fn routed_backend_services(config: &Config) -> Vec<String> {
    let mut names: Vec<String> = std::iter::once(config.backend.clone())
        .chain(config.routes.values().cloned())
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| dsh_storage_storage::units::u034c::storage_backend_service_key(&name))
        .collect()
}

/// Mounted domain facility plugin.
pub struct StorageDomainPlugin {
    config: Config,
}

impl StorageDomainPlugin {
    /// Construct from the already-validated config.
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    /// Construct from the raw loader config.
    pub fn from_value(config: &Value) -> Result<Self> {
        Ok(Self::new(parse_config(config)?))
    }
}

#[dsh_prelude::async_trait]
impl Plugin for StorageDomainPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let storage = ctx
            .get::<Storage>(INJECT[0])
            .ok_or_else(|| anyhow!("storage-domain requires the `storage` service"))?;
        let plane = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY);
        let facility = Arc::new(DomainFacility::with_event_plane(
            (*storage).clone(),
            self.config.clone(),
            plane,
        ));
        let unmount = storage
            .mount(DOMAIN_FORM, Arc::clone(&facility))
            .map_err(|error| anyhow!("{error}"))?;
        // Close leftovers before unmounting: draining writes still emit
        // `domain/changed`.
        let closing = Arc::clone(&facility);
        ctx.effect(move || async move {
            let _ = closing.close_all().await;
            drop(unmount);
        })?;
        ctx.provide_dynamic(STORAGE_DOMAIN_SERVICE_KEY, facility)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_storage_storage::units::u034c::{
        KvFacet, KvSnapshot, KvUnit, KvUnitDescriptor, StorageBackend, StorageError,
    };
    use std::collections::HashMap;

    use crate::units::u032c::{DomainGlobalSpec, DomainSpec, define_domain, descriptor_of, domain_table};

    struct StorageProvider(Storage);

    #[dsh_prelude::async_trait]
    impl Plugin for StorageProvider {
        fn name(&self) -> &'static str {
            "storage"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("storage", Arc::new(self.0.clone()))?;
            Ok(())
        }
    }

    struct Recorder {
        plane: Arc<EventPlane>,
        observed: Arc<std::sync::Mutex<Vec<Value>>>,
    }

    #[dsh_prelude::async_trait]
    impl Plugin for Recorder {
        fn name(&self) -> &'static str {
            "recorder"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            let sink = Arc::clone(&self.observed);
            self.plane
                .event::<crate::units::u032c::DomainChanged>(
                    crate::units::u032c::DOMAIN_CHANGED_EVENT,
                )
                .on(ctx, false, move |change: &crate::units::u032c::DomainChanged| {
                    sink.lock().unwrap().push(
                        dsh_prelude::serde_json::to_value(change).expect("serializable change"),
                    );
                    Ok(())
                })?;
            Ok(())
        }
    }

    struct PlaneProvider(Arc<EventPlane>);

    #[dsh_prelude::async_trait]
    impl Plugin for PlaneProvider {
        fn name(&self) -> &'static str {
            "cordis-event-plane"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(EVENT_PLANE_SERVICE_KEY, self.0.clone())?;
            Ok(())
        }
    }

    /// One in-memory backend so the plugin's composition can be exercised
    /// without a medium.
    #[derive(Default)]
    struct MemoryBackend;

    #[dsh_prelude::async_trait]
    impl StorageBackend for MemoryBackend {
        fn kv(&self) -> Option<Arc<dyn KvFacet>> {
            Some(Arc::new(MemoryFacet))
        }

        async fn close(&self) -> Result<(), StorageError> {
            Ok(())
        }
    }

    struct MemoryFacet;

    #[dsh_prelude::async_trait]
    impl KvFacet for MemoryFacet {
        async fn open(
            &self,
            _descriptor: KvUnitDescriptor,
        ) -> Result<Arc<dyn KvUnit>, StorageError> {
            Ok(Arc::new(MemoryUnit {
                state: std::sync::Mutex::new(KvSnapshot::default()),
            }))
        }
    }

    struct MemoryUnit {
        state: std::sync::Mutex<KvSnapshot>,
    }

    #[dsh_prelude::async_trait]
    impl KvUnit for MemoryUnit {
        async fn load_all(&self) -> Result<KvSnapshot, StorageError> {
            Ok(self.state.lock().unwrap().clone())
        }

        async fn put_record(
            &self,
            table: &str,
            key: &str,
            value: Value,
        ) -> Result<(), StorageError> {
            let mut state = self.state.lock().unwrap();
            state
                .tables
                .entry(table.into())
                .or_default()
                .insert(key.into(), value);
            Ok(())
        }

        async fn delete_record(&self, table: &str, key: &str) -> Result<(), StorageError> {
            self.state
                .lock()
                .unwrap()
                .tables
                .entry(table.into())
                .or_default()
                .remove(key);
            Ok(())
        }

        async fn delete_records(&self, table: &str, keys: &[String]) -> Result<(), StorageError> {
            let mut state = self.state.lock().unwrap();
            let records = state.tables.entry(table.into()).or_default();
            for key in keys {
                records.remove(key);
            }
            Ok(())
        }

        async fn set_global(&self, value: Value) -> Result<(), StorageError> {
            self.state.lock().unwrap().global = value;
            Ok(())
        }

        async fn close(&self) -> Result<(), StorageError> {
            Ok(())
        }
    }

    fn object_schema(value: &Value) -> Result<Value, String> {
        if value.is_object() {
            Ok(value.clone())
        } else {
            Err("expected an object".into())
        }
    }

    fn spec() -> DomainSpec {
        define_domain(DomainSpec {
            name: "demo".into(),
            version: 2,
            layout: Some(dsh_storage_storage::units::u034c::KvUnitLayout::Single),
            compatible_versions: vec![1],
            invalid_records: None,
            global: Some(DomainGlobalSpec {
                schema: Arc::new(object_schema),
                initial: json!({"enabled": true}),
            }),
            tables: HashMap::from([(
                "records".to_string(),
                domain_table(|value| Ok(value.clone())),
            )]),
        })
        .expect("valid spec")
    }

    #[tokio::test]
    async fn apply_mounts_the_domain_form_and_publishes_the_service() {
        let storage = Storage::default();
        let _registration = storage
            .backend
            .register("json", Arc::new(MemoryBackend::default()))
            .unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&StorageProvider(storage.clone())).await.unwrap();
        runtime
            .mount(&StorageDomainPlugin::new(Config {
                backend: "json".into(),
                routes: HashMap::new(),
            }))
            .await
            .unwrap();
        let facility = runtime
            .get_str::<DomainFacility>(STORAGE_DOMAIN_SERVICE_KEY)
            .expect("the facility is published");
        let form = storage.form::<DomainFacility>(DOMAIN_FORM).expect("mounted");
        assert!(Arc::ptr_eq(&form, &facility));
        let domain = facility.open(spec()).await.expect("open");
        assert_eq!(domain.name(), "demo");
        runtime.shutdown().await;
        assert!(
            storage.form::<DomainFacility>(DOMAIN_FORM).is_err(),
            "unloading the plugin unmounts the form"
        );
    }

    #[tokio::test]
    async fn apply_closes_domains_left_open_when_it_unloads() {
        let storage = Storage::default();
        let _registration = storage
            .backend
            .register("json", Arc::new(MemoryBackend::default()))
            .unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&StorageProvider(storage.clone())).await.unwrap();
        runtime
            .mount(&StorageDomainPlugin::new(Config {
                backend: "json".into(),
                routes: HashMap::new(),
            }))
            .await
            .unwrap();
        let facility = runtime
            .get_str::<DomainFacility>(STORAGE_DOMAIN_SERVICE_KEY)
            .unwrap();
        let domain = facility.open(spec()).await.unwrap();
        let table = domain.table("records").unwrap();
        table.put("k", json!({"v": 1})).await.unwrap();
        runtime.shutdown().await;
        assert!(
            table.get("k").is_err(),
            "the domain is closed with the plugin and rejects later reads"
        );
    }

    #[tokio::test]
    async fn committed_writes_republish_domain_changed_on_the_event_plane() {
        let storage = Storage::default();
        let _registration = storage
            .backend
            .register("json", Arc::new(MemoryBackend::default()))
            .unwrap();
        let plane = Arc::new(EventPlane::new());
        let mut runtime = Runtime::new();
        runtime
            .mount(&PlaneProvider(Arc::clone(&plane)))
            .await
            .unwrap();
        runtime.mount(&StorageProvider(storage.clone())).await.unwrap();
        runtime
            .mount(&StorageDomainPlugin::new(Config {
                backend: "json".into(),
                routes: HashMap::new(),
            }))
            .await
            .unwrap();
        let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::default();
        runtime
            .mount(&Recorder {
                plane: Arc::clone(&plane),
                observed: Arc::clone(&observed),
            })
            .await
            .unwrap();
        let facility = runtime
            .get_str::<DomainFacility>(STORAGE_DOMAIN_SERVICE_KEY)
            .unwrap();
        let domain = facility.open(spec()).await.unwrap();
        domain
            .table("records")
            .unwrap()
            .put("k", json!({"v": 1}))
            .await
            .unwrap();
        domain.global().unwrap().set(json!({"enabled": false})).await.unwrap();
        let changes = observed.lock().unwrap().clone();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0]["operation"], "put");
        assert_eq!(changes[0]["domain"], "demo");
        assert_eq!(changes[0]["table"], "records");
        assert_eq!(changes[0]["key"], "k");
        assert_eq!(changes[1]["table"], "");
        runtime.shutdown().await;
    }

    #[test]
    fn descriptor_projection_is_the_unit_identity() {
        let descriptor = descriptor_of(&spec());
        assert_eq!(descriptor.name, "demo");
        assert_eq!(descriptor.version, 2);
        assert_eq!(descriptor.compatible_versions, vec![1]);
        assert!(descriptor.has_global);
    }

    #[test]
    fn config_requires_a_backend_string_and_defaults_routes() {
        assert_eq!(
            parse_config(&json!({"backend": "json"})).unwrap(),
            Config {
                backend: "json".into(),
                routes: HashMap::new()
            }
        );
        assert_eq!(
            parse_config(&json!({})).unwrap_err().to_string(),
            "storage-domain: backend is required"
        );
        assert_eq!(
            parse_config(&json!([])).unwrap_err().to_string(),
            "storage-domain: configuration must be an object"
        );
        assert_eq!(
            parse_config(&json!({"backend": "json", "routes": {"a": 1}}))
                .unwrap_err()
                .to_string(),
            "storage-domain: routes.a must be a string"
        );
        let config = parse_config(&json!({
            "backend": "json",
            "routes": {"a": "sqlite", "b": "json"}
        }))
        .unwrap();
        assert_eq!(
            routed_backend_services(&config),
            [
                "storage.backend.json".to_string(),
                "storage.backend.sqlite".to_string()
            ]
        );
    }
}
