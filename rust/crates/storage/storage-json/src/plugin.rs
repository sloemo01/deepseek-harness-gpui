//! The `storage-json` plugin: registers the `json` backend on the storage hub.
//!
//! Ported from `packages/storage/storage-json/src/index.ts`. The plugin owns
//! exactly the composition the oracle's `apply()` owns: construct one backend
//! over `config.root`, register it under `json`, publish it as the
//! `storage.backend.json` service, and close it when the activation unloads
//! (after unregistering, so no later caller can be handed a closed backend).

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};

use dsh_prelude::serde_json::Value;
use dsh_storage_storage::units::u034c::{
    Storage, StorageBackend, storage_backend_service_key,
};

use crate::units::u029b::{Config, JsonStorageBackend};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "storage-json";

/// The hub must exist before the backend can register.
pub const INJECT: [&str; 1] = ["storage"];

/// Name this backend registers under on the hub.
pub const BACKEND_NAME: &str = "json";

/// Parse the plugin config, rejecting a config that is not an object or that
/// omits the required `root`.
///
/// `root` has no default on purpose: a `process.cwd()` fallback would scatter
/// unit files wherever the process happens to start.
pub fn parse_config(config: &Value) -> Result<Config> {
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("storage-json: configuration must be an object"))?;
    match object.get("root") {
        None | Some(Value::Null) => Err(anyhow!("storage-json: root is required")),
        Some(Value::String(root)) => Ok(Config {
            root: root.into(),
        }),
        Some(other) => Err(anyhow!(
            "storage-json: root must be a string (got {})",
            json_type_name(other)
        )),
    }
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

/// Register the `json` backend on the storage hub.
pub struct JsonStoragePlugin {
    config: Config,
}

impl JsonStoragePlugin {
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
impl Plugin for JsonStoragePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let storage = ctx
            .get::<Storage>(INJECT[0])
            .ok_or_else(|| anyhow!("storage-json requires the `storage` service"))?;
        let backend = Arc::new(JsonStorageBackend::new(self.config.clone()));
        let registration = storage
            .backend
            .register(BACKEND_NAME, backend.clone())
            .map_err(|error| anyhow!("{error}"))?;
        // Unregister first, then drain and release the medium: a disposer that
        // closed before unregistering would publish a closed backend.
        let close = Arc::clone(&backend);
        ctx.effect(move || async move {
            drop(registration);
            let _ = close.close().await;
        })?;
        ctx.provide_dynamic(storage_backend_service_key(BACKEND_NAME), backend)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_storage_storage::units::u034c::{KvUnitDescriptor, KvUnitLayout};
    use std::collections::HashMap;
    use std::path::PathBuf;

    use crate::units::u029b::{UnitState, parse_unit, serialize_unit};

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "dsh-storage-json-{}-{tag}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create temp root");
        root
    }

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

    async fn mount(root: &PathBuf) -> (Runtime, Storage) {
        let storage = Storage::default();
        let mut runtime = Runtime::new();
        runtime
            .mount(&StorageProvider(storage.clone()))
            .await
            .unwrap();
        runtime
            .mount(&JsonStoragePlugin::new(Config { root: root.clone() }))
            .await
            .unwrap();
        (runtime, storage)
    }

    fn descriptor() -> KvUnitDescriptor {
        KvUnitDescriptor {
            name: "settings".into(),
            version: 2,
            tables: vec!["records".into()],
            has_global: true,
            layout: KvUnitLayout::Single,
            compatible_versions: vec![1],
        }
    }

    #[tokio::test]
    async fn apply_registers_and_publishes_the_json_backend() {
        let root = temp_root("plugin");
        let (runtime, storage) = mount(&root).await;
        assert!(storage.backend.get("json").is_ok());
        let key = storage_backend_service_key("json");
        let service = runtime
            .get_str::<JsonStorageBackend>(&key)
            .expect("the backend service is published");
        assert_eq!(service.root(), root.as_path());
        drop(service);
        runtime.shutdown().await;
        assert!(
            storage.backend.get("json").is_err(),
            "unloading the plugin unregisters the backend"
        );
    }

    #[tokio::test]
    async fn apply_fails_loud_without_the_storage_hub() {
        let root = temp_root("no-hub");
        let mut runtime = Runtime::new();
        let error = runtime
            .mount(&JsonStoragePlugin::new(Config { root }))
            .await
            .err()
            .expect("the hub is required");
        assert!(format!("{error:#}").contains("requires the `storage` service"));
    }

    #[test]
    fn config_requires_a_string_root() {
        assert!(parse_config(&json!({"root": "/tmp/x"})).is_ok());
        assert_eq!(
            parse_config(&json!({})).unwrap_err().to_string(),
            "storage-json: root is required"
        );
        assert_eq!(
            parse_config(&json!(null)).unwrap_err().to_string(),
            "storage-json: configuration must be an object"
        );
        assert_eq!(
            parse_config(&json!({"root": 3})).unwrap_err().to_string(),
            "storage-json: root must be a string (got number)"
        );
    }

    #[tokio::test]
    async fn a_preexisting_whole_unit_document_still_loads_and_keeps_its_bytes() {
        let root = temp_root("legacy");
        // Byte-for-byte the document the TypeScript backend writes.
        let document = "{\n  \"unit\": {\n    \"name\": \"settings\",\n    \"version\": 2\n  },\n  \"global\": {\n    \"enabled\": true\n  },\n  \"tables\": {\n    \"records\": {\n      \"a\": {\n        \"x\": 1\n      },\n      \"b\": [\n        1,\n        2\n      ]\n    }\n  }\n}\n";
        std::fs::write(root.join("settings.json"), document).expect("seed legacy document");

        let storage = Storage::default();
        let _registration = storage
            .backend
            .register(
                "json",
                Arc::new(JsonStorageBackend::new(Config { root: root.clone() })),
            )
            .unwrap();
        let backend = storage.backend.get("json").unwrap();
        let unit = backend.kv().unwrap().open(descriptor()).await.unwrap();
        let snapshot = unit.load_all().await.unwrap();
        assert_eq!(snapshot.global, json!({"enabled": true}));
        assert_eq!(snapshot.tables["records"]["a"], json!({"x": 1}));
        assert_eq!(snapshot.tables["records"]["b"], json!([1, 2]));
        unit.close().await.unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("settings.json")).unwrap(),
            document,
            "opening a unit never rewrites the file"
        );
    }

    #[tokio::test]
    async fn a_preexisting_per_record_tree_still_loads() {
        let root = temp_root("per-record");
        let dir = root.join("settings");
        std::fs::create_dir_all(dir.join("records")).unwrap();
        std::fs::write(
            dir.join("records").join("a.json"),
            "{\n  \"version\": 2,\n  \"record\": {\n    \"x\": 1\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("global.json"),
            "{\n  \"version\": 2,\n  \"record\": {\n    \"enabled\": true\n  }\n}\n",
        )
        .unwrap();
        // A stale stamp reads as an absent record; it must not brick the unit.
        std::fs::write(
            dir.join("records").join("stale.json"),
            "{\"version\":9,\"record\":{\"x\":0}}",
        )
        .unwrap();

        let storage = Storage::default();
        let _registration = storage
            .backend
            .register(
                "json",
                Arc::new(JsonStorageBackend::new(Config { root: root.clone() })),
            )
            .unwrap();
        let backend = storage.backend.get("json").unwrap();
        let mut per_record = descriptor();
        per_record.layout = KvUnitLayout::PerRecord;
        let unit = backend.kv().unwrap().open(per_record).await.unwrap();
        let snapshot = unit.load_all().await.unwrap();
        assert_eq!(snapshot.global, json!({"enabled": true}));
        assert_eq!(
            snapshot.tables["records"],
            HashMap::from([("a".to_string(), json!({"x": 1}))])
        );
        unit.close().await.unwrap();
    }

    #[tokio::test]
    async fn a_published_unit_is_byte_identical_to_the_typescript_file() {
        let root = temp_root("publish");
        let mut single = descriptor();
        single.tables = vec!["t".into()];
        let storage = Storage::default();
        let _registration = storage
            .backend
            .register(
                "json",
                Arc::new(JsonStorageBackend::new(Config { root: root.clone() })),
            )
            .unwrap();
        let backend = storage.backend.get("json").unwrap();
        let unit = backend.kv().unwrap().open(single).await.unwrap();
        unit.put_record("t", "k", json!({"hello": "world"}))
            .await
            .unwrap();
        unit.close().await.unwrap();
        // `JSON.stringify({unit:{name,version},global:null,tables:{t:{k:{...}}}}, null, 2)`
        assert_eq!(
            std::fs::read_to_string(root.join("settings.json")).unwrap(),
            "{\n  \"unit\": {\n    \"name\": \"settings\",\n    \"version\": 2\n  },\n  \"global\": null,\n  \"tables\": {\n    \"t\": {\n      \"k\": {\n        \"hello\": \"world\"\n      }\n    }\n  }\n}\n"
        );
    }

    #[test]
    fn whole_unit_document_shape_is_stable() {
        // Guard the on-disk contract against a serializer change.
        let d = descriptor();
        let mut state = UnitState {
            version: d.version,
            global: Value::Null,
            tables: HashMap::from([("records".to_string(), HashMap::new())]),
        };
        state
            .tables
            .get_mut("records")
            .unwrap()
            .insert("k".into(), json!({"hello": "world"}));
        assert_eq!(
            serialize_unit("settings", &state),
            "{\n  \"unit\": {\n    \"name\": \"settings\",\n    \"version\": 2\n  },\n  \"global\": null,\n  \"tables\": {\n    \"records\": {\n      \"k\": {\n        \"hello\": \"world\"\n      }\n    }\n  }\n}\n"
        );
        let parsed = parse_unit(&serialize_unit("settings", &state), &d).unwrap();
        assert_eq!(parsed.global, Value::Null);
    }
}
