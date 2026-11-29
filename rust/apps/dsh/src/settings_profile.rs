use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use dsh_api_settings_controller::units::u006b::SettingsFormsAdapter;
use dsh_boot_app_boot::units::u093a::{PROFILE_PATCH_FILENAME, load_overlay_patches};
use dsh_boot_config_editor::units::u099a::{
    Config, Editor, Entry, LiveProfile, ProfileLayers, flatten,
};
use dsh_cordis::{
    EVENT_PLANE_SERVICE_KEY, Event, EventPlane, Runtime,
    js_bridge::{EvalScope, JsCompatFacade},
};
use dsh_prelude::{
    anyhow::{Result, anyhow, ensure},
    async_trait,
    serde_json::{self, Value, json},
};
use dsh_settings_settings::units::u041a::{
    PresentationOwner, SETTINGS_DOCUMENT_UPDATED_EVENT, SchemaNode, SettingsDocumentUpdated,
    SettingsEventSink, SettingsForms, SettingsPresentation, SettingsProfileContext,
    SettingsRuntimeCatalog, SettingsRuntimeEntry, SettingsSchema, TracingSettingsLogger,
};
use dsh_vendor_include::units::u102a::{self as include, ComposedEntries};
use dsh_vendor_loader::units::u101b::activation::{LiveNativeEntry, LoaderService};

pub(crate) const PROVIDER_NAMESPACES: &[&str] =
    &["llm-pi-ai", "llm-deepseek-api-key", "llm-deepseek-account"];
const DEEPSEEK_API_KEY_ENTRY: &str = "llm-deepseek";
const DEEPSEEK_API_KEY_NAMESPACE: &str = "llm-deepseek-api-key";

fn configured_entry_id<'a>(loader: &LoaderService, ns: &'a str) -> &'a str {
    if ns == DEEPSEEK_API_KEY_NAMESPACE && loader.live_native_entry(ns).is_none() {
        DEEPSEEK_API_KEY_ENTRY
    } else {
        ns
    }
}

pub(crate) struct ProviderProfileSource {
    pub document: PathBuf,
    pub bundle_patches: Vec<Value>,
    pub name: String,
    pub home: PathBuf,
    pub overlays: Vec<PathBuf>,
}

struct ProviderProfile {
    loader: Arc<LoaderService>,
    source: ProviderProfileSource,
}

impl ProviderProfile {
    fn entry(&self, entry: &Entry) -> Result<Arc<LiveNativeEntry>> {
        let live = self
            .loader
            .live_native_entry(&entry.id)
            .filter(|live| live.name() == entry.name)
            .ok_or_else(|| anyhow!("configuration entry {:?} is unavailable", entry.id))?;
        ensure!(
            live.config()
                .is_some_and(|config| config.revision == entry.revision),
            "configuration entry {:?} changed",
            entry.id,
        );
        Ok(live)
    }
}

#[async_trait]
impl LiveProfile for ProviderProfile {
    fn layers(&self) -> Result<ProfileLayers> {
        let home = self.source.home.join(PROFILE_PATCH_FILENAME);
        let mut overlays = if home.try_exists()? {
            load_overlay_patches("dsh", &home).map_err(|message| anyhow!(message))?
        } else {
            Vec::new()
        };
        for path in &self.source.overlays {
            overlays.extend(include::read_patch(path, false)?);
        }
        Ok(ProfileLayers {
            bundle_patches: self.source.bundle_patches.clone(),
            home_and_command_line_patches: overlays,
        })
    }

    fn entries(&self) -> Vec<Entry> {
        PROVIDER_NAMESPACES
            .iter()
            .filter_map(|ns| {
                let id = configured_entry_id(&self.loader, ns);
                let live = self.loader.live_native_entry(id)?;
                let config = live.config()?;
                Some(Entry {
                    id: id.into(),
                    name: live.name().into(),
                    revision: config.revision,
                })
            })
            .collect()
    }

    fn current_config(&self, entry: &Entry) -> Result<Config> {
        Ok(self
            .entry(entry)?
            .config()
            .and_then(|config| config.raw.as_object().cloned())
            .unwrap_or_default())
    }

    async fn validate(&self, entry: &Entry, config: &Config) -> Result<()> {
        self.entry(entry)?
            .validate(entry.revision, &Value::Object(config.clone()))
            .await
    }

    async fn reconcile(&self, tree: ComposedEntries, required: Option<&str>) -> Result<()> {
        let rows = flatten(&tree.entries);
        let mut changes = Vec::new();
        let entries = self.entries();
        if let Some(required) = required {
            ensure!(
                entries.iter().any(|entry| entry.id == required),
                "configuration entry {required:?} is inactive"
            );
        }
        for entry in entries {
            let live = self.entry(&entry)?;
            let row = rows
                .iter()
                .find(|row| row["id"] == entry.id && row["name"] == entry.name)
                .filter(|row| row["disabled"] != Value::Bool(true))
                .ok_or_else(|| {
                    anyhow!(
                        "configuration entry {:?} was removed or disabled; restart the profile",
                        entry.id
                    )
                })?;
            let next = Value::Object(row["config"].as_object().cloned().unwrap_or_default());
            let old = live
                .config()
                .ok_or_else(|| anyhow!("configuration entry {:?} is inactive", entry.id))?
                .raw;
            if old != next {
                live.validate(entry.revision, &next).await?;
                changes.push((live, old, next));
            }
        }
        let mut applied: Vec<(Arc<LiveNativeEntry>, Value)> = Vec::new();
        for (live, old, next) in changes {
            if let Err(error) = live.replace(next).await {
                for (entry, previous) in applied.into_iter().rev() {
                    if let Err(rollback) = entry.replace(previous).await {
                        return Err(anyhow!(
                            "provider configuration rejected: {error:#}; rollback failed: {rollback:#}"
                        ));
                    }
                }
                return Err(error);
            }
            applied.push((live, old));
        }
        Ok(())
    }
}

struct ProviderSettingsCatalog {
    profile: Arc<ProviderProfile>,
    schemas: BTreeMap<String, SchemaNode>,
    inherited_config: Vec<(Config, Config)>,
}

struct RemoteSettingsEventSink(Arc<Event<Vec<Value>>>);

impl SettingsEventSink for RemoteSettingsEventSink {
    fn document_updated(&self, update: &SettingsDocumentUpdated) -> Result<(), String> {
        let ns = if update.ns == DEEPSEEK_API_KEY_ENTRY {
            DEEPSEEK_API_KEY_NAMESPACE
        } else {
            &update.ns
        };
        self.0
            .emit(&vec![json!(ns), json!(update.revision)])
            .map_err(|error| error.to_string())
    }
}

impl SettingsRuntimeCatalog for ProviderSettingsCatalog {
    fn entry(&self, entry: &Entry) -> Option<SettingsRuntimeEntry> {
        let config = self.profile.entry(entry).ok()?.config()?;
        let schema = self.schemas.get(&entry.id)?;
        let effective = self.with_schema_defaults(schema, config.effective.as_object()?.clone());
        Some(SettingsRuntimeEntry::active(
            config.revision,
            SettingsSchema::Serialized(schema.clone()),
            config.raw.as_object()?.clone(),
            Value::Object(effective).into(),
            PresentationOwner::new(&entry.id),
        ))
    }

    fn interpolate(&self, inherited: Config) -> Result<Config, String> {
        Ok(self
            .inherited_config
            .iter()
            .find(|(raw, _)| raw == &inherited)
            .map_or(inherited, |(_, evaluated)| evaluated.clone()))
    }
}

impl ProviderSettingsCatalog {
    fn with_schema_defaults(&self, schema: &SchemaNode, mut config: Config) -> Config {
        for (key, field) in &schema.dict {
            if let Some(default) = &field.meta.default {
                config.entry(key.clone()).or_insert_with(|| default.clone());
            }
        }
        config
    }
}

impl ProviderProfileSource {
    pub(crate) async fn forms(
        self,
        runtime: &Runtime,
        facade: &JsCompatFacade,
        scope: &EvalScope,
    ) -> Result<SettingsFormsAdapter> {
        let plane = runtime
            .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
            .ok_or_else(|| anyhow!("desktop profile does not provide the event plane"))?;
        let loader = runtime
            .get::<LoaderService>("loader")
            .ok_or_else(|| anyhow!("desktop profile does not provide the loader"))?;
        let document = self.document.clone();
        let context = SettingsProfileContext {
            name: self.name.clone(),
            home: self.home.clone(),
        };
        let profile = Arc::new(ProviderProfile {
            loader,
            source: self,
        });
        let editor = Arc::new(Editor::new(
            document,
            profile.clone(),
            Arc::new(tokio::sync::Mutex::new(())),
        ));
        let schemas: BTreeMap<String, SchemaNode> =
            serde_json::from_str(include_str!("provider-settings-schemas.json"))?;
        let schemas = PROVIDER_NAMESPACES
            .iter()
            .map(|ns| {
                (
                    configured_entry_id(&profile.loader, ns).into(),
                    schemas[*ns].clone(),
                )
            })
            .collect();
        let deepseek_entry = configured_entry_id(&profile.loader, DEEPSEEK_API_KEY_NAMESPACE);
        let aliases_deepseek = deepseek_entry != DEEPSEEK_API_KEY_NAMESPACE;
        let presentation_ids = profile.entries();
        let mut catalog = ProviderSettingsCatalog {
            profile,
            schemas,
            inherited_config: Vec::new(),
        };
        for row in editor.configuration()? {
            let schema = &catalog.schemas[&row.entry.id];
            let evaluated = facade
                .interpolate_value(&Value::Object(row.inherited.clone()), scope)
                .await?;
            catalog.inherited_config.push((
                row.inherited,
                catalog.with_schema_defaults(
                    schema,
                    evaluated.as_object().cloned().unwrap_or_default(),
                ),
            ));
        }
        let forms = SettingsForms::new(
            editor,
            Arc::new(catalog),
            context,
            Arc::new(RemoteSettingsEventSink(
                plane.event(SETTINGS_DOCUMENT_UPDATED_EVENT),
            )),
            Arc::new(TracingSettingsLogger),
        );
        for entry in presentation_ids {
            forms.configure(
                SettingsPresentation::auto(false),
                PresentationOwner::new(entry.id),
            )?;
        }
        let adapter = SettingsFormsAdapter::new(forms);
        Ok(if aliases_deepseek {
            adapter.with_namespace_alias(DEEPSEEK_API_KEY_NAMESPACE, DEEPSEEK_API_KEY_ENTRY)
        } else {
            adapter
        })
    }
}
