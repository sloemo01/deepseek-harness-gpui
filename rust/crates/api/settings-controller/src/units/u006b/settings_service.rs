//! Integration adapter from the migrated `settings` service to this controller's
//! narrow provider port.
//!
//! The oracle crosses this boundary through Cordis service lookup and structural
//! typing. Rust keeps the same seam explicit here: the controller owns wire
//! projection and failure classification; the settings service owns schema
//! projection, persistence, revision checks, and redaction.

use super::ports::{
    SettingsConflictFacts, SettingsDescriptor, SettingsFormsPort, SettingsWriteError,
};
use super::wire::{SettingsApplies as WireSettingsApplies, SettingsPathOpView};
use async_trait::async_trait;
use dsh_settings_settings::units::u041a::{
    SettingsApplies as ServiceSettingsApplies, SettingsDescribeOptions,
    SettingsError as ServiceSettingsError, SettingsForms, SettingsPathOp as ServiceSettingsPathOp,
};
use serde_json::Value;
use std::sync::Arc;

/// Shared adapter for one mounted [`SettingsForms`] service.
///
/// Cloning shares the same service instance, matching the oracle's singleton
/// `ctx.settings` reference. No write or read state is stored in the adapter.
#[derive(Clone)]
pub struct SettingsFormsAdapter {
    service: Arc<SettingsForms>,
    namespace_alias: Option<(&'static str, &'static str)>,
}

impl SettingsFormsAdapter {
    pub fn new(service: Arc<SettingsForms>) -> Self {
        Self {
            service,
            namespace_alias: None,
        }
    }

    pub fn with_namespace_alias(mut self, namespace: &'static str, entry_id: &'static str) -> Self {
        self.namespace_alias = Some((namespace, entry_id));
        self
    }

    fn entry_id<'a>(&self, ns: &'a str) -> &'a str {
        match self.namespace_alias {
            Some((namespace, entry)) if namespace == ns => entry,
            _ => ns,
        }
    }

    pub fn service(&self) -> &Arc<SettingsForms> {
        &self.service
    }
}

fn descriptor_view(
    descriptor: dsh_settings_settings::units::u041a::SettingsDescriptor,
) -> SettingsDescriptor {
    SettingsDescriptor {
        ns: descriptor.ns,
        auto_generate: descriptor.auto_generate,
        schema: descriptor.schema,
        value: descriptor.value,
        base: descriptor.base,
        user: descriptor.user,
        revision: descriptor.revision,
        applies: match descriptor.applies {
            ServiceSettingsApplies::Live => WireSettingsApplies::Live,
        },
        secrets: descriptor.secrets.map(|secrets| {
            secrets
                .into_iter()
                .map(|secret| (secret.path, secret.set))
                .collect()
        }),
    }
}

fn write_error(error: ServiceSettingsError) -> SettingsWriteError {
    match error {
        ServiceSettingsError::Conflict(conflict) => {
            SettingsWriteError::Conflict(SettingsConflictFacts {
                message: conflict.to_string(),
                expected: conflict.expected,
                actual: conflict.actual,
            })
        }
        ServiceSettingsError::Rejected(message) => SettingsWriteError::Rejected(message),
    }
}

fn path_op(op: SettingsPathOpView) -> ServiceSettingsPathOp {
    match op {
        SettingsPathOpView::Set { path, value } => ServiceSettingsPathOp::Set { path, value },
        SettingsPathOpView::Unset { path } => ServiceSettingsPathOp::Unset { path },
    }
}

#[async_trait]
impl SettingsFormsPort for SettingsFormsAdapter {
    fn writable(&self) -> bool {
        self.service.writable()
    }

    fn describe_redacted(&self) -> Result<Vec<SettingsDescriptor>, String> {
        self.service
            .describe(SettingsDescribeOptions {
                redact_secrets: true,
            })
            .map_err(|error| error.message())
            .map(|descriptors| {
                descriptors
                    .into_iter()
                    .map(|mut descriptor| {
                        if let Some((namespace, entry)) = self.namespace_alias
                            && entry == descriptor.ns
                        {
                            descriptor.ns = namespace.into();
                        }
                        descriptor_view(descriptor)
                    })
                    .collect()
            })
    }

    async fn update(
        &self,
        ns: &str,
        patch: serde_json::Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        self.service
            .update(self.entry_id(ns), patch, expected_revision)
            .await
            .map_err(write_error)
    }

    async fn replace(
        &self,
        ns: &str,
        section: serde_json::Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        self.service
            .replace(self.entry_id(ns), section, expected_revision)
            .await
            .map_err(write_error)
    }

    async fn mutate(
        &self,
        ns: &str,
        ops: Vec<SettingsPathOpView>,
        expected_revision: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        self.service
            .mutate(
                self.entry_id(ns),
                ops.into_iter().map(path_op).collect(),
                expected_revision,
            )
            .await
            .map_err(write_error)
    }

    async fn prepare_document(&self) -> Result<String, String> {
        let path = self
            .service
            .prepare_document()
            .await
            .map_err(|error| error.message())?;
        path.to_str().map(str::to_owned).ok_or_else(|| {
            format!(
                "settings document path is not valid Unicode: {}",
                path.display()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u006b::ports::StaticServiceLocator;
    use crate::units::u006b::settings::SettingsController;
    use async_trait::async_trait;
    use dsh_boot_config_editor::units::u099a::{Config, Configuration, Entry};
    use dsh_settings_settings::units::u041a::{
        NullSettingsEventSink, PresentationOwner, SchemaNode, SettingsConfigEditor,
        SettingsEditChange, SettingsProfileContext, SettingsRuntimeCatalog, SettingsRuntimeEntry,
        SettingsSchema, TracingSettingsLogger,
    };
    use serde_json::{Map, json};
    use std::collections::{BTreeMap, HashMap};
    use std::path::PathBuf;
    use std::sync::{Mutex, RwLock};

    fn object(value: Value) -> Config {
        value.as_object().expect("object fixture").clone()
    }

    fn schema() -> SchemaNode {
        let mut dict = BTreeMap::new();
        dict.insert("apiKey".into(), SchemaNode::secret("string").volatile());
        dict.insert("model".into(), SchemaNode::scalar("string").volatile());
        dict.insert("staticField".into(), SchemaNode::scalar("string"));
        SchemaNode::object(dict)
    }

    #[derive(Default)]
    struct MemoryEditor {
        entries: Vec<Entry>,
        configurations: Mutex<HashMap<String, (Config, Config)>>,
        current: Mutex<HashMap<String, Config>>,
    }

    impl MemoryEditor {
        fn new(entry: Entry, raw: Config, inherited: Config, override_: Config) -> Self {
            Self {
                entries: vec![entry.clone()],
                configurations: Mutex::new(
                    vec![(entry.id.clone(), (inherited, override_))]
                        .into_iter()
                        .collect(),
                ),
                current: Mutex::new(vec![(entry.id, raw)].into_iter().collect()),
            }
        }
    }

    #[async_trait]
    impl SettingsConfigEditor for MemoryEditor {
        fn entries(&self) -> Vec<Entry> {
            self.entries.clone()
        }

        fn configuration(&self) -> Result<Vec<Configuration>, String> {
            let configurations = self.configurations.lock().unwrap();
            Ok(self
                .entries
                .iter()
                .map(|entry| {
                    let (inherited, override_) =
                        configurations.get(&entry.id).cloned().unwrap_or_default();
                    Configuration {
                        entry: entry.clone(),
                        inherited,
                        r#override: override_,
                    }
                })
                .collect())
        }

        fn document_path(&self) -> PathBuf {
            PathBuf::from("/profile/cordis.patch.yml")
        }

        async fn edit(&self, entry: &Entry, change: SettingsEditChange) -> Result<(), String> {
            let inherited = self
                .configurations
                .lock()
                .unwrap()
                .get(&entry.id)
                .map(|row| row.0.clone())
                .unwrap_or_default();
            let current = self
                .current
                .lock()
                .unwrap()
                .get(&entry.id)
                .cloned()
                .unwrap_or_default();
            let next = change(current, inherited)?;
            self.current.lock().unwrap().insert(entry.id.clone(), next);
            Ok(())
        }
    }

    /// Catalog snapshots follow the editor's reconciled config, as the Loader
    /// catalog does after a real editor transaction.
    struct MemoryCatalog {
        editor: Arc<MemoryEditor>,
        templates: RwLock<HashMap<String, SettingsRuntimeEntry>>,
    }

    #[async_trait]
    impl SettingsRuntimeCatalog for MemoryCatalog {
        fn entry(&self, entry: &Entry) -> Option<SettingsRuntimeEntry> {
            let mut runtime = self.templates.read().unwrap().get(&entry.id).cloned()?;
            let raw = self
                .editor
                .current
                .lock()
                .unwrap()
                .get(&entry.id)
                .cloned()
                .unwrap_or_default();
            let raw_value = Value::Object(raw.clone());
            runtime.effective_config = raw_value.into();
            runtime.raw_config = raw;
            Some(runtime)
        }
    }

    fn fixture() -> (SettingsController, Arc<MemoryEditor>) {
        let entry = Entry {
            id: "first".into(),
            name: "probe".into(),
            revision: 0,
        };
        let raw = json!({"model":"custom","staticField":"keep","apiKey":"private"});
        let inherited = json!({"model":"base"});
        let editor = Arc::new(MemoryEditor::new(
            entry.clone(),
            object(raw.clone()),
            object(inherited),
            Map::new(),
        ));
        let mut templates = HashMap::new();
        templates.insert(
            entry.id.clone(),
            SettingsRuntimeEntry::active(
                7,
                SettingsSchema::Serialized(schema()),
                object(raw.clone()),
                raw.into(),
                PresentationOwner::new("first-owner"),
            ),
        );
        let catalog = Arc::new(MemoryCatalog {
            editor: editor.clone(),
            templates: RwLock::new(templates),
        });
        let service = SettingsForms::new(
            editor.clone(),
            catalog,
            SettingsProfileContext {
                name: "test".into(),
                home: PathBuf::from("/unused"),
            },
            Arc::new(NullSettingsEventSink),
            Arc::new(TracingSettingsLogger),
        );
        let adapter: Arc<dyn SettingsFormsPort> = Arc::new(SettingsFormsAdapter::new(service));
        let controller = SettingsController::new(Arc::new(StaticServiceLocator {
            settings: Some(adapter),
            credentials: None,
        }));
        (controller, editor)
    }

    #[tokio::test]
    async fn controller_round_trips_through_the_real_settings_service() {
        let (controller, editor) = fixture();
        let described = controller.describe().unwrap();
        assert!(described.writable);
        assert!(described.has_document);
        assert_eq!(described.namespaces.len(), 1);
        let initial = &described.namespaces[0];
        assert_eq!(initial.ns, "first");
        assert_eq!(initial.revision, 0);
        assert_eq!(initial.value, json!({"model":"custom"}));
        assert!(!initial.value.as_object().unwrap().contains_key("apiKey"));
        assert_eq!(initial.secrets.len(), 1);
        assert_eq!(initial.secrets[0].path, vec!["apiKey"]);
        assert!(initial.secrets[0].set);

        let mut patch = Map::new();
        patch.insert("model".into(), json!("next"));
        let written = controller
            .update("first".into(), patch, Some(0))
            .await
            .unwrap();
        assert_eq!(written.revision, 1);
        assert_eq!(written.value, json!({"model":"next"}));
        assert_eq!(
            editor.current.lock().unwrap()["first"]["apiKey"],
            json!("private")
        );

        let mut stale = Map::new();
        stale.insert("model".into(), json!("stale"));
        let conflict = controller
            .update("first".into(), stale, Some(0))
            .await
            .unwrap_err();
        assert_eq!(conflict.code, "settings/conflict");
        assert_eq!(
            conflict.details,
            json!({"ns":"first","expected":0,"actual":1})
        );

        let rotated = controller
            .mutate(
                "first".into(),
                vec![SettingsPathOpView::Set {
                    path: vec!["apiKey".into()],
                    value: json!("rotated"),
                }],
                Some(1),
            )
            .await
            .unwrap();
        assert_eq!(rotated.revision, 2);
        assert!(!rotated.value.as_object().unwrap().contains_key("apiKey"));
        assert!(rotated.secrets[0].set);
        assert_eq!(
            editor.current.lock().unwrap()["first"]["apiKey"],
            json!("rotated")
        );

        let reset = controller
            .mutate(
                "first".into(),
                vec![SettingsPathOpView::Unset {
                    path: vec!["model".into()],
                }],
                Some(2),
            )
            .await
            .unwrap();
        assert_eq!(reset.revision, 3);
        assert_eq!(reset.value, json!({"model":"base"}));

        let mut section = Map::new();
        section.insert("model".into(), json!("replacement"));
        let replaced = controller
            .replace("first".into(), section, Some(3))
            .await
            .unwrap();
        assert_eq!(replaced.revision, 4);
        assert_eq!(replaced.value, json!({"model":"replacement"}));
        assert!(!replaced.secrets[0].set);
    }
}
