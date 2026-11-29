use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use dsh_boot_app_boot::units::u093a::{Composition, PATCH_FILENAME, load_overlay_patches};
use dsh_boot_config_editor::units::u099a::{Config, Editor, Entry, LiveProfile, ProfileLayers};
use dsh_boot_plugin_manager::units::u094b::manager::PluginManagerProfileContext;
use dsh_prelude::anyhow::{Result, anyhow, ensure};
use dsh_settings_settings::units::u041a::{
    NullSettingsEventSink, PresentationOwner, SettingsForms, SettingsProfileContext,
    SettingsRuntimeCatalog, SettingsRuntimeEntry, SettingsSchema, TracingSettingsLogger,
};
use dsh_vendor_include::units::u102a::{ComposedEntries, flatten, read_patch};
use dsh_vendor_loader::units::u101b::activation::{
    LiveNativeConfig, LiveNativeEntry, LoaderService,
};
use dsh_vendor_loader::units::u101b::{ActivationKind, Booted};
use serde_json::{Value, json};

pub const PROFILE_MODELS_SETTINGS: &str = "settings.native-models";
const PI_AI_PACKAGE: &str = "@deepseek-ai/dsh-llm-pi-ai";

pub(crate) struct ProfileModelsSettings {
    pub namespace: String,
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
        let Some(row) = booted
            .activations
            .iter()
            .find(|row| row.kind == ActivationKind::Native && row.name == PI_AI_PACKAGE)
        else {
            return Ok(());
        };
        let provider = booted
            .runtime
            .get::<LoaderService>("loader")
            .and_then(|loader| loader.live_native_entry(&row.id))
            .ok_or_else(|| anyhow!("mounted pi-ai provider has no live Loader entry"))?;
        let namespace = row.id.clone();
        let profile = Arc::new(NativeModelsProfile {
            id: namespace.clone(),
            provider,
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
            .mount(&ModelsSettingsPlugin { namespace, forms })
            .await
    }
}

struct ModelsSettingsPlugin {
    namespace: String,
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
                namespace: self.namespace.clone(),
                forms: self.forms.clone(),
            }),
        )?;
        Ok(())
    }
}

struct NativeModelsProfile {
    id: String,
    provider: Arc<LiveNativeEntry>,
    bundle_patches: Vec<Value>,
    home_patch: PathBuf,
    overlay_paths: Vec<PathBuf>,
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
    fn config(&self, entry: &Entry) -> Result<LiveNativeConfig> {
        ensure!(
            entry.id == self.id && entry.name == self.provider.name(),
            "configuration entry was replaced"
        );
        self.provider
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
        self.provider
            .config()
            .map(|config| Entry {
                id: self.id.clone(),
                name: self.provider.name().to_owned(),
                revision: config.revision,
            })
            .into_iter()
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
        self.config(entry)?;
        self.provider
            .validate(entry.revision, &Value::Object(config.clone()))
            .await
    }

    async fn reconcile(&self, tree: ComposedEntries, required: Option<&str>) -> Result<()> {
        ensure!(
            required.is_none_or(|id| id == self.id),
            "unsupported configuration entry"
        );
        let entry = self
            .entries()
            .pop()
            .ok_or_else(|| anyhow!("configuration entry is inactive"))?;
        let raw = row_config(&tree.entries, &entry)?;
        if raw != self.current_config(&entry)? {
            self.provider.replace(Value::Object(raw)).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl SettingsRuntimeCatalog for NativeModelsProfile {
    fn entry(&self, entry: &Entry) -> Option<SettingsRuntimeEntry> {
        let config = self.config(entry).ok()?;
        let schema = serde_json::from_value(json!({"type":"object","dict":{
            "providers":{"type":"dict","meta":{"volatile":true},"inner":{"type":"object","dict":{
                "apiKeyEnv":{"type":"string","meta":{"role":"credential-ref"}},
                "apiKey":{"type":"string","meta":{"role":"secret"}},
                "headers":{"type":"dict","meta":{"role":"secret"}}
            }}}
        }}))
        .expect("provider settings schema");
        Some(SettingsRuntimeEntry::active(
            entry.revision,
            SettingsSchema::Serialized(schema),
            config.raw.as_object().cloned().unwrap_or_default(),
            config.effective.into(),
            PresentationOwner::new(&entry.id),
        ))
    }
}
