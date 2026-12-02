use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use dsh_boot_app_boot::units::u093a::{Composition, PATCH_FILENAME, load_overlay_patches};
use dsh_boot_config_editor::units::u099a::{Config, Editor, Entry, LiveProfile, ProfileLayers};
use dsh_boot_plugin_manager::units::u094b::manager::PluginManagerProfileContext;
use dsh_prelude::anyhow::{Result, anyhow, ensure};
use dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry;
use dsh_settings_settings::units::u041a::{
    NullSettingsEventSink, PresentationOwner, SchemaNode, SettingsForms, SettingsProfileContext,
    SettingsRuntimeCatalog, SettingsRuntimeEntry, SettingsSchema, TracingSettingsLogger,
    provider_settings_schemas,
};
use dsh_vendor_include::units::u102a::{ComposedEntries, flatten, read_patch};
use dsh_vendor_loader::units::u101b::activation::{
    LiveNativeConfig, LiveNativeEntry, LoaderService,
};
use dsh_vendor_loader::units::u101b::{ActivationKind, Booted};
use serde_json::{Value, json};

pub const PROFILE_MODELS_SETTINGS: &str = "settings.native-models";
/// Model-provider plugins and the settings namespaces their directory entries name.
const PROVIDER_PACKAGES: &[(&str, &str)] = &[
    ("@deepseek-ai/dsh-llm-pi-ai", PI_AI_NAMESPACE),
    (
        "@deepseek-ai/dsh-llm-deepseek-api-key",
        DEEPSEEK_API_KEY_NAMESPACE,
    ),
    (
        "@deepseek-ai/dsh-llm-deepseek-account",
        "llm-deepseek-account",
    ),
];
const PI_AI_NAMESPACE: &str = "llm-pi-ai";
pub(crate) const DEEPSEEK_API_KEY_NAMESPACE: &str = "llm-deepseek-api-key";
/// Entry id of the DeepSeek API-key plugin in the base bundle, which differs
/// from its settings namespace.
pub(crate) const DEEPSEEK_API_KEY_ENTRY: &str = "llm-deepseek";
const PRESET_REGISTRY_PACKAGE: &str = "@deepseek-ai/dsh-agent-preset-registry";

pub(crate) struct ProfileModelsSettings {
    pub namespaces: Vec<String>,
    pub forms: Arc<SettingsForms>,
}

pub struct ProfileModelsSource {
    profile: PluginManagerProfileContext,
    bundle_patches: Vec<Value>,
}

impl ProfileModelsSource {
    pub fn new(profile: PluginManagerProfileContext, composition: &Composition) -> Self {
        let bundle_patches = composition
            .layers
            .iter()
            .filter(|layer| {
                !layer.paths.iter().any(|path| {
                    path == &profile.patch_path
                        || path == &profile.home.join(PATCH_FILENAME)
                        || profile.overlay_paths.contains(path)
                })
            })
            .flat_map(|layer| layer.patches.iter().cloned())
            .collect();
        Self {
            profile,
            bundle_patches,
        }
    }

    pub async fn mount(self, booted: &mut Booted) -> Result<()> {
        let loader = booted.runtime.get::<LoaderService>("loader");
        let mut entries = Vec::new();
        for row in booted
            .activations
            .iter()
            .filter(|row| row.kind == ActivationKind::Native)
        {
            let entry = || {
                loader
                    .as_ref()
                    .and_then(|loader| loader.live_native_entry(&row.id))
                    .ok_or_else(|| anyhow!("mounted {} has no live Loader entry", row.name))
            };
            let owner = match row.name.as_str() {
                name if provider_namespace(name).is_some() => NativeSettingsOwner::Models(entry()?),
                PRESET_REGISTRY_PACKAGE => {
                    NativeSettingsOwner::Presets {
                        registry: booted
                            .runtime
                            .get::<AgentPresetRegistry>("agentPresets")
                            .ok_or_else(|| anyhow!("mounted preset registry has no service"))?,
                        config: RwLock::new(entry()?.config().ok_or_else(|| {
                            anyhow!("preset registry has no active configuration")
                        })?),
                    }
                }
                _ => continue,
            };
            entries.push(NativeSettingsEntry {
                id: row.id.clone(),
                owner,
            });
        }
        if entries.is_empty() {
            return Ok(());
        }
        let namespaces = entries
            .iter()
            .map(|entry| {
                if entry.id == DEEPSEEK_API_KEY_ENTRY {
                    DEEPSEEK_API_KEY_NAMESPACE.to_owned()
                } else {
                    entry.id.clone()
                }
            })
            .collect();
        let profile = Arc::new(NativeModelsProfile {
            entries,
            bundle_patches: self.bundle_patches,
            home_patch: self.profile.home.join(PATCH_FILENAME),
            overlay_paths: self.profile.overlay_paths,
        });
        let editor = Editor::new(
            self.profile.patch_path,
            profile.clone(),
            Arc::new(tokio::sync::Mutex::new(())),
        );
        let forms = SettingsForms::new(
            Arc::new(editor),
            profile,
            SettingsProfileContext {
                name: self.profile.name,
                home: self.profile.home,
            },
            Arc::new(NullSettingsEventSink),
            Arc::new(TracingSettingsLogger),
        );
        booted
            .runtime
            .mount(&ModelsSettingsPlugin { namespaces, forms })
            .await
    }
}

struct ModelsSettingsPlugin {
    namespaces: Vec<String>,
    forms: Arc<SettingsForms>,
}

#[async_trait]
impl dsh_cordis::Plugin for ModelsSettingsPlugin {
    fn name(&self) -> &'static str {
        PROFILE_MODELS_SETTINGS
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
        self.forms.install_lifecycle(ctx)?;
        ctx.provide(
            PROFILE_MODELS_SETTINGS,
            Arc::new(ProfileModelsSettings {
                namespaces: self.namespaces.clone(),
                forms: self.forms.clone(),
            }),
        )?;
        Ok(())
    }
}

struct NativeModelsProfile {
    entries: Vec<NativeSettingsEntry>,
    bundle_patches: Vec<Value>,
    home_patch: PathBuf,
    overlay_paths: Vec<PathBuf>,
}

struct NativeSettingsEntry {
    id: String,
    owner: NativeSettingsOwner,
}

enum NativeSettingsOwner {
    Models(Arc<LiveNativeEntry>),
    Presets {
        registry: Arc<AgentPresetRegistry>,
        config: RwLock<LiveNativeConfig>,
    },
}

impl NativeSettingsEntry {
    fn name(&self) -> &str {
        match &self.owner {
            NativeSettingsOwner::Models(provider) => provider.name(),
            NativeSettingsOwner::Presets { .. } => PRESET_REGISTRY_PACKAGE,
        }
    }

    fn config(&self) -> Option<LiveNativeConfig> {
        match &self.owner {
            NativeSettingsOwner::Models(provider) => provider.config(),
            NativeSettingsOwner::Presets { config, .. } => Some(config.read().unwrap().clone()),
        }
    }

    async fn preset_selection(
        registry: &AgentPresetRegistry,
        current: &LiveNativeConfig,
        next: &Config,
    ) -> Result<Option<String>> {
        let mut previous = current.raw.as_object().cloned().unwrap_or_default();
        previous.remove("selectedDefault");
        let mut next = next.clone();
        let selected = next.remove("selectedDefault");
        ensure!(
            previous == next,
            "only the selected default preset can change live"
        );
        match selected {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(id)) => {
                let row = registry.resolve(Some(&id)).await?;
                ensure!(row.broken.is_none(), "agent preset {id} is unavailable");
                Ok(Some(id))
            }
            _ => Err(anyhow!("selectedDefault must be a preset id")),
        }
    }
}

fn provider_namespace(package: &str) -> Option<&'static str> {
    PROVIDER_PACKAGES
        .iter()
        .find_map(|(name, namespace)| (*name == package).then_some(*namespace))
}

/// One provider plugin's schema. pi-ai headers and inline keys can carry
/// credentials, so they never reach a browser.
fn provider_schema(namespace: &str) -> SchemaNode {
    let mut schema = provider_settings_schemas()
        .remove(namespace)
        .expect("every provider package has an embedded schema");
    if namespace == PI_AI_NAMESPACE
        && let Some(profile) = schema
            .dict
            .get_mut("providers")
            .and_then(|providers| providers.inner.as_mut())
    {
        if let Some(headers) = profile.dict.get_mut("headers") {
            headers.meta.role = Some("secret".into());
        }
        profile
            .dict
            .insert("apiKey".into(), SchemaNode::secret("string"));
    }
    schema
}

fn row_config(rows: &[Value], entry: &Entry) -> Result<Config> {
    let rows = flatten(rows);
    let row = &rows
        .get(&entry.id)
        .ok_or_else(|| anyhow!("configuration entry is no longer available"))?
        .options;
    ensure!(
        row["name"] == entry.name && (row["disabled"].is_null() || row["disabled"] == false),
        "configuration entry was replaced or disabled"
    );
    match row.get("config") {
        None | Some(Value::Null) => Ok(Config::new()),
        Some(Value::Object(config)) => Ok(config.clone()),
        _ => Err(anyhow!("configuration entry is not an object")),
    }
}

impl NativeModelsProfile {
    fn live_entry(&self, entry: &Entry) -> Result<&NativeSettingsEntry> {
        self.entries
            .iter()
            .find(|live| live.id == entry.id && live.name() == entry.name)
            .ok_or_else(|| anyhow!("configuration entry was replaced"))
    }

    fn config(&self, entry: &Entry) -> Result<LiveNativeConfig> {
        self.live_entry(entry)?
            .config()
            .filter(|config| config.revision == entry.revision)
            .ok_or_else(|| anyhow!("configuration entry changed or is inactive"))
    }
}

#[async_trait]
impl LiveProfile for NativeModelsProfile {
    fn layers(&self) -> Result<ProfileLayers> {
        let mut overlays = Vec::new();
        if self.home_patch.try_exists()? {
            overlays.extend(
                load_overlay_patches("dsh", &self.home_patch)
                    .map_err(|message| anyhow!(message))?,
            );
        }
        for path in &self.overlay_paths {
            overlays.extend(read_patch(path, false)?);
        }
        Ok(ProfileLayers {
            bundle_patches: self.bundle_patches.clone(),
            home_and_command_line_patches: overlays,
        })
    }

    fn entries(&self) -> Vec<Entry> {
        self.entries
            .iter()
            .filter_map(|entry| {
                Some(Entry {
                    id: entry.id.clone(),
                    name: entry.name().to_owned(),
                    revision: entry.config()?.revision,
                })
            })
            .collect()
    }

    fn current_config(&self, entry: &Entry) -> Result<Config> {
        Ok(self
            .config(entry)?
            .raw
            .as_object()
            .cloned()
            .unwrap_or_default())
    }

    async fn validate(&self, entry: &Entry, config: &Config) -> Result<()> {
        let current = self.config(entry)?;
        match &self.live_entry(entry)?.owner {
            NativeSettingsOwner::Models(provider) => {
                provider
                    .validate(entry.revision, &Value::Object(config.clone()))
                    .await
            }
            NativeSettingsOwner::Presets { registry, .. } => {
                NativeSettingsEntry::preset_selection(registry, &current, config).await?;
                Ok(())
            }
        }
    }

    async fn reconcile(&self, tree: ComposedEntries, required: Option<&str>) -> Result<()> {
        ensure!(
            required.is_none_or(|id| self.entries.iter().any(|entry| entry.id == id)),
            "unsupported configuration entry"
        );
        for entry in self.entries() {
            let raw = row_config(&tree.entries, &entry)?;
            let current = self.config(&entry)?;
            if current.raw.as_object() == Some(&raw) || (current.raw.is_null() && raw.is_empty()) {
                continue;
            }
            match &self.live_entry(&entry)?.owner {
                NativeSettingsOwner::Models(provider) => {
                    provider.replace(Value::Object(raw)).await?
                }
                NativeSettingsOwner::Presets { registry, config } => {
                    let selected =
                        NativeSettingsEntry::preset_selection(registry, &current, &raw).await?;
                    let mut effective = current.effective.as_object().cloned().unwrap_or_default();
                    if let Some(id) = &selected {
                        effective.insert("selectedDefault".into(), json!(id));
                    } else {
                        effective.remove("selectedDefault");
                    }
                    let mut config = config.write().unwrap();
                    registry.set_default(selected);
                    *config = LiveNativeConfig {
                        revision: current.revision + 1,
                        raw: Value::Object(raw),
                        effective: Value::Object(effective),
                    };
                }
            }
        }
        Ok(())
    }
}

#[async_trait]
impl SettingsRuntimeCatalog for NativeModelsProfile {
    fn entry(&self, entry: &Entry) -> Option<SettingsRuntimeEntry> {
        let config = self.config(entry).ok()?;
        let schema = match provider_namespace(&entry.name) {
            Some(namespace) => provider_schema(namespace),
            None => serde_json::from_value(json!({"type":"object","dict":{
                "selectedDefault":{"type":"string","meta":{"volatile":true}}
            }}))
            .expect("preset settings schema"),
        };
        let effective =
            schema.with_defaults(config.effective.as_object().cloned().unwrap_or_default());
        Some(SettingsRuntimeEntry::active(
            entry.revision,
            SettingsSchema::Serialized(schema),
            config.raw.as_object().cloned().unwrap_or_default(),
            Value::Object(effective).into(),
            PresentationOwner::new(&entry.id),
        ))
    }
}
