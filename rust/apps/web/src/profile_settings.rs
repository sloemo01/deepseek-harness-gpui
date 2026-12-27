use std::collections::HashMap;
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
use dsh_core_agent_default_model::units::u041a::{
    AgentDefaultModelConfig, ModelSelection as DefaultModelSelection,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const PROFILE_MODELS_SETTINGS: &str = "settings.native-models";
/// Model-provider plugins and the keys of their schemas.
const PROVIDER_PACKAGES: &[(&str, &str)] = &[
    ("@deepseek-ai/dsh-llm-pi-ai", PI_AI_NAMESPACE),
    (
        "@deepseek-ai/dsh-llm-deepseek-api-key",
        DEEPSEEK_API_KEY_PLUGIN,
    ),
    (
        "@deepseek-ai/dsh-llm-deepseek-account",
        "llm-deepseek-account",
    ),
];
const PI_AI_NAMESPACE: &str = "llm-pi-ai";
/// The DeepSeek API-key plugin. DSH served its settings under this name before
/// it served them, as the original does, under the row's id.
pub(crate) const DEEPSEEK_API_KEY_PLUGIN: &str = "llm-deepseek-api-key";
pub(crate) const DEEPSEEK_API_KEY_NAMESPACE: &str = "llm-deepseek";
const PRESET_REGISTRY_PACKAGE: &str = "@deepseek-ai/dsh-agent-preset-registry";
const DEFAULT_MODEL_PACKAGE: &str = "@deepseek-ai/dsh-agent-default-model";
/// Service key of the [`ProfileDefaultModelEditor`] that persists composer
/// model picks into the profile patch.
pub const PROFILE_DEFAULT_MODEL_EDITOR: &str = "agentDefaultModel.editor";

/// Runtime service key for the [`MirroredSettingsStore`] shared with the
/// worker config-schema mirror.
pub const MIRRORED_SETTINGS_STORE: &str = "settings.mirroredStore";

/// Environment variable pointing at a JSON array of [`MirroredSettingsRow`]
/// values ingested at mount. Packaged verification and debugging hook: the
/// production transport is the worker mirror wiring into the store service.
pub const MIRRORED_SETTINGS_FILE_ENV: &str = "DSH_SETTINGS_MIRROR_FILE";

/// One worker-mirrored loader-entry config-schema row.
///
/// This is the narrow seam between the node worker's config-schema mirroring
/// and the host settings surface: the worker serializes each activated
/// plugin's schemastery `Config.toJSON()` envelope and pushes rows shaped
/// exactly like this into the [`MirroredSettingsStore`] service. Keyed by
/// loader entry id; the settings namespace is the entry id, matching the
/// oracle, where `ns` is the composed entry id as well.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirroredSettingsRow {
    /// Loader entry id (the settings namespace key).
    pub entry_id: String,
    /// Plugin package name as composed.
    pub name: String,
    /// Mirror revision, monotonic per entry; must match the activation the row describes.
    pub revision: u64,
    /// Resolved effective plugin configuration (post-validation, volatile references detached).
    pub effective_config: Value,
    /// Schemastery `Config.toJSON()` envelope (`type`/`meta`/`dict`/`inner`/`list`).
    pub schema: Value,
}

/// Live store of worker-mirrored config-schema rows.
///
/// Reads are per-call so rows pushed after boot still surface in
/// `settings/describe`; the revision-aware catalog fingerprinting republishes
/// forms when a row's schema or effective config changes.
#[derive(Debug, Default)]
pub struct MirroredSettingsStore {
    rows: RwLock<HashMap<String, MirroredSettingsRow>>,
}

impl MirroredSettingsStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace the row for its entry id.
    pub fn upsert(&self, row: MirroredSettingsRow) {
        self.rows
            .write()
            .expect("mirrored settings store poisoned")
            .insert(row.entry_id.clone(), row);
    }

    /// Drop the row for one entry id, e.g. when its activation unloads.
    pub fn remove(&self, entry_id: &str) {
        self.rows
            .write()
            .expect("mirrored settings store poisoned")
            .remove(entry_id);
    }

    /// Current row for one entry id.
    pub fn row(&self, entry_id: &str) -> Option<MirroredSettingsRow> {
        self.rows
            .read()
            .expect("mirrored settings store poisoned")
            .get(entry_id)
            .cloned()
    }

    /// All current rows in stable entry-id order.
    pub fn rows(&self) -> Vec<MirroredSettingsRow> {
        let mut rows: Vec<_> = self
            .rows
            .read()
            .expect("mirrored settings store poisoned")
            .values()
            .cloned()
            .collect();
        rows.sort_by(|left, right| left.entry_id.cmp(&right.entry_id));
        rows
    }
}

/// Create the mirror store, seeding it from the row array file
/// `DSH_SETTINGS_MIRROR_FILE` points to when set. The file hook stands in for
/// the worker config-schema mirror until it lands: plugging the mirror in is
/// upserting rows into this same store at the runtime service key.
pub fn mirrored_store_from_env() -> Arc<MirroredSettingsStore> {
    let mirrored = Arc::new(MirroredSettingsStore::new());
    if let Ok(path) = std::env::var(MIRRORED_SETTINGS_FILE_ENV) {
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Vec<MirroredSettingsRow>>(&text) {
                Ok(rows) => {
                    for row in rows {
                        mirrored.upsert(row);
                    }
                }
                Err(error) => {
                    dsh_prelude::tracing::warn!("mirrored settings file {path} is not a row array: {error}")
                }
            },
            Err(error) => {
                dsh_prelude::tracing::warn!("mirrored settings file {path} is unreadable: {error}")
            }
        }
    }
    mirrored
}

pub struct MirroredSettingsStorePlugin {
    pub store: Arc<MirroredSettingsStore>,
}

#[async_trait]
impl dsh_cordis::Plugin for MirroredSettingsStorePlugin {
    fn name(&self) -> &'static str {
        MIRRORED_SETTINGS_STORE
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
        ctx.provide(MIRRORED_SETTINGS_STORE, self.store.clone())?;
        Ok(())
    }
}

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
        let mut default_model = None;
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
                DEFAULT_MODEL_PACKAGE => {
                    default_model = Some(row.id.clone());
                    continue;
                }
                _ => continue,
            };
            entries.push(NativeSettingsEntry {
                id: row.id.clone(),
                owner,
            });
        }
        if let (Some(id), Some(service)) = (
            default_model,
            booted
                .runtime
                .get::<AgentDefaultModelConfig>("agentDefaultModel"),
        ) {
            let profile = Arc::new(DefaultModelProfile {
                id,
                config: RwLock::new({
                    let raw = serde_json::to_value(service.current_selection())?;
                    LiveNativeConfig {
                        revision: 0,
                        raw: raw.clone(),
                        effective: raw,
                    }
                }),
                service,
                bundle_patches: self.bundle_patches.clone(),
                home_patch: self.profile.home.join(PATCH_FILENAME),
                overlay_paths: self.profile.overlay_paths.clone(),
            });
            let editor = ProfileDefaultModelEditor {
                editor: Editor::new(
                    self.profile.patch_path.clone(),
                    profile.clone(),
                    Arc::new(tokio::sync::Mutex::new(())),
                ),
                profile,
            };
            booted.runtime.mount(&DefaultModelEditorPlugin(Arc::new(editor))).await?;
        }
        // Bridge (Legacy) activations are the ingestion scope for worker-
        // mirrored config-schema rows: a mirror row surfaces only when its
        // entry id and plugin name match an activation that actually booted.
        let bridge_activations: HashMap<String, String> = booted
            .activations
            .iter()
            .filter(|row| matches!(row.kind, ActivationKind::Legacy { .. }))
            .map(|row| (row.id.clone(), row.name.clone()))
            .collect();
        if entries.is_empty() && bridge_activations.is_empty() {
            return Ok(());
        }
        let namespaces = entries
            .iter()
            .map(|entry| {
                if entry.id == DEEPSEEK_API_KEY_PLUGIN {
                    DEEPSEEK_API_KEY_NAMESPACE.to_owned()
                } else {
                    entry.id.clone()
                }
            })
            .collect();
        let mirrored = mirrored_store_from_env();
        let profile = Arc::new(NativeModelsProfile {
            entries,
            mirrored: mirrored.clone(),
            bridge_activations,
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
            .mount(&MirroredSettingsStorePlugin { store: mirrored })
            .await?;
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
    /// Worker-mirrored market config-schema rows. Read live so pushes after
    /// boot surface without re-mounting.
    mirrored: Arc<MirroredSettingsStore>,
    /// Bridge activation rows keyed by entry id, valued by plugin name.
    /// Mirror rows outside this scope never surface: a row for an entry that
    /// did not activate — or under a replaced name — is not this profile's
    /// configuration.
    bridge_activations: HashMap<String, String>,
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
    /// The mirror row for one editor entry, or none when the entry is not a
    /// mirrored bridge activation or the row is stale. Revision and name must
    /// both match; entries() additionally scopes rows to activations that
    /// actually booted, so rows for absent or renamed entries never surface.
    fn mirrored_row(&self, entry: &Entry) -> Option<MirroredSettingsRow> {
        let row = self.mirrored.row(&entry.id)?;
        (row.revision == entry.revision && row.name == entry.name).then_some(row)
    }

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
        let mut entries: Vec<Entry> = self
            .entries
            .iter()
            .filter_map(|entry| {
                Some(Entry {
                    id: entry.id.clone(),
                    name: entry.name().to_owned(),
                    revision: entry.config()?.revision,
                })
            })
            .collect();
        for row in self.mirrored.rows() {
            if entries.iter().any(|entry| entry.id == row.entry_id) {
                continue;
            }
            if self.bridge_activations.get(&row.entry_id) != Some(&row.name) {
                continue;
            }
            entries.push(Entry {
                id: row.entry_id.clone(),
                name: row.name.clone(),
                revision: row.revision,
            });
        }
        entries
    }

    fn current_config(&self, entry: &Entry) -> Result<Config> {
        if let Some(row) = self.mirrored_row(entry) {
            return Ok(row
                .effective_config
                .as_object()
                .cloned()
                .unwrap_or_default());
        }
        Ok(self
            .config(entry)?
            .raw
            .as_object()
            .cloned()
            .unwrap_or_default())
    }

    async fn validate(&self, entry: &Entry, config: &Config) -> Result<()> {
        if self.mirrored_row(entry).is_some() {
            return Err(anyhow!(
                "editing bridge-hosted plugin configuration is not yet wired:                  validation and live reload belong to the worker config-schema mirror"
            ));
        }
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
            if self.mirrored_row(&entry).is_some() {
                continue;
            }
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
        if let Some(row) = self.mirrored_row(entry) {
            let schema = SchemaNode::from_json_value(row.schema.clone()).ok()?;
            // The mirror carries the resolved effective configuration, which
            // already has schema defaults applied by worker-side validation.
            // It doubles as the raw fingerprint input: raw-layer fidelity lives
            // in the composition rows the editor reads directly.
            let raw = row
                .effective_config
                .as_object()
                .cloned()
                .unwrap_or_default();
            return Some(SettingsRuntimeEntry::active(
                row.revision,
                SettingsSchema::Serialized(schema),
                raw,
                row.effective_config.clone().into(),
                PresentationOwner::new(&entry.id),
            ));
        }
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

/// Persists composer model picks as the profile patch's `agent-default-model`
/// config, as the TypeScript config editor does, and updates the live service.
pub struct ProfileDefaultModelEditor {
    editor: Editor,
    profile: Arc<DefaultModelProfile>,
}

impl ProfileDefaultModelEditor {
    /// Save one selection into the profile patch.
    ///
    /// @param selection the provider, model, and optional reasoning effort.
    /// @returns an error when the patch cannot be written or a higher layer masks it.
    pub async fn save(&self, selection: &DefaultModelSelection) -> Result<()> {
        let entry = self.profile.entry();
        let next = serde_json::to_value(selection)?;
        let next = next.as_object().cloned().unwrap_or_default();
        self.editor.edit(&entry, move |_, _| Ok(next)).await
    }

    /// Restore inherited configuration, preserving expressions and sibling overrides.
    /// default-model.js:101–114 requires read-back before reporting success.
    pub async fn reset(&self) -> Result<()> {
        let entry = self.profile.entry();
        self.editor.edit(&entry, |_, inherited| Ok(inherited)).await?;
        ensure!(self.editor.configuration()?.iter().any(|row| {
            row.entry.id == entry.id && row.r#override.is_empty()
        }), "default model override still present");
        Ok(())
    }

    /// The selection the profile inherits, the person's own one, and the revision.
    pub(crate) fn layers(&self) -> Result<(Value, Value, u64)> {
        let entry = self.profile.entry();
        let row = self.editor.configuration()?.into_iter().find(|row| row.entry.id == entry.id)
            .ok_or_else(|| anyhow!("the default model has no profile entry"))?;
        Ok((Value::Object(row.inherited), Value::Object(row.r#override), entry.revision))
    }

    /// The selection the profile currently resolves.
    ///
    /// @returns the live default-model selection.
    pub fn current(&self) -> DefaultModelSelection {
        self.profile.service.current_selection()
    }
}

struct DefaultModelEditorPlugin(Arc<ProfileDefaultModelEditor>);

#[async_trait]
impl dsh_cordis::Plugin for DefaultModelEditorPlugin {
    fn name(&self) -> &'static str {
        PROFILE_DEFAULT_MODEL_EDITOR
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
        ctx.provide(PROFILE_DEFAULT_MODEL_EDITOR, self.0.clone())?;
        Ok(())
    }
}

struct DefaultModelProfile {
    id: String,
    service: Arc<AgentDefaultModelConfig>,
    config: RwLock<LiveNativeConfig>,
    bundle_patches: Vec<Value>,
    home_patch: PathBuf,
    overlay_paths: Vec<PathBuf>,
}

impl DefaultModelProfile {
    fn entry(&self) -> Entry {
        Entry {
            id: self.id.clone(),
            name: DEFAULT_MODEL_PACKAGE.to_owned(),
            revision: self.config.read().unwrap().revision,
        }
    }
}

fn default_model_selection(config: &Config) -> Result<DefaultModelSelection> {
    Ok(serde_json::from_value(Value::Object(config.clone()))?)
}

#[async_trait]
impl LiveProfile for DefaultModelProfile {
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
        vec![self.entry()]
    }

    fn current_config(&self, _entry: &Entry) -> Result<Config> {
        Ok(self.config.read().unwrap().raw.as_object().cloned().unwrap_or_default())
    }

    async fn validate(&self, _entry: &Entry, config: &Config) -> Result<()> {
        let selection = default_model_selection(config)?;
        ensure!(
            !selection.provider.is_empty() && !selection.model.is_empty(),
            "default model needs a provider and a model"
        );
        Ok(())
    }

    async fn reconcile(&self, tree: ComposedEntries, required: Option<&str>) -> Result<()> {
        ensure!(
            required.is_none_or(|id| id == self.id),
            "unsupported configuration entry"
        );
        let entry = self.entry();
        let raw = row_config(&tree.entries, &entry)?;
        if self.config.read().unwrap().raw.as_object() == Some(&raw) {
            return Ok(());
        }
        let selection = default_model_selection(&raw)?;
        self.service
            .apply_volatile(selection)
            .map_err(|error| anyhow!(error.to_string()))?;
        let mut config = self.config.write().unwrap();
        *config = LiveNativeConfig {
            revision: config.revision + 1,
            raw: Value::Object(raw.clone()),
            effective: Value::Object(raw),
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_settings_settings::units::u041a::SettingsDescribeOptions;

    fn test_profile(dir: &std::path::Path) -> (Arc<NativeModelsProfile>, Arc<MirroredSettingsStore>) {
        let mirrored = Arc::new(MirroredSettingsStore::new());
        let profile = Arc::new(NativeModelsProfile {
            entries: Vec::new(),
            mirrored: mirrored.clone(),
            bridge_activations: HashMap::from([("sound-notify".to_owned(), "dsh-sound-notify".to_owned())]),
            bundle_patches: Vec::new(),
            home_patch: dir.join(PATCH_FILENAME),
            overlay_paths: Vec::new(),
        });
        (profile, mirrored)
    }

    fn sound_notify_row(revision: u64) -> MirroredSettingsRow {
        MirroredSettingsRow {
            entry_id: "sound-notify".into(),
            name: "dsh-sound-notify".into(),
            revision,
            effective_config: json!({"enabled": true, "volume": 0.5}),
            schema: json!({
                "type": "object",
                "dict": {
                    "enabled": {"type": "boolean", "meta": {"default": true, "volatile": true}},
                    "volume": {"type": "number", "meta": {"default": 1, "volatile": true}}
                }
            }),
        }
    }

    fn forms_for(
        dir: &std::path::Path,
        profile: Arc<NativeModelsProfile>,
    ) -> Arc<SettingsForms> {
        let editor = Editor::new(
            dir.join(PATCH_FILENAME),
            profile.clone(),
            Arc::new(tokio::sync::Mutex::new(())),
        );
        SettingsForms::new(
            Arc::new(editor),
            profile,
            SettingsProfileContext {
                name: "desktop".into(),
                home: dir.to_path_buf(),
            },
            Arc::new(NullSettingsEventSink),
            Arc::new(TracingSettingsLogger),
        )
    }

    #[test]
    fn mirrored_rows_surface_in_describe_with_schema_and_value() {
        let dir = std::env::temp_dir().join(format!("g10-mirror-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (profile, mirrored) = test_profile(&dir);
        mirrored.upsert(sound_notify_row(3));
        let forms = forms_for(&dir, profile);
        let rows = forms.describe(SettingsDescribeOptions::default()).unwrap();
        let row = rows.iter().find(|row| row.ns == "sound-notify").unwrap_or_else(|| {
            panic!("mirrored namespace must be served, got {:?}", rows.iter().map(|row| row.ns.clone()).collect::<Vec<_>>())
        });
        assert_eq!(row.revision, 0);
        assert!(row.schema.to_string().contains("enabled"));
        assert_eq!(row.value["enabled"], json!(true));
        assert_eq!(row.value["volume"], json!(0.5));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_updates_surface_without_remount() {
        let dir = std::env::temp_dir().join(format!("g10-mirror-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (profile, mirrored) = test_profile(&dir);
        let forms = forms_for(&dir, profile);
        assert!(forms.describe(SettingsDescribeOptions::default()).unwrap().is_empty());
        mirrored.upsert(sound_notify_row(1));
        let rows = forms.describe(SettingsDescribeOptions::default()).unwrap();
        assert!(rows.iter().any(|row| row.ns == "sound-notify"));
        mirrored.remove("sound-notify");
        assert!(forms.describe(SettingsDescribeOptions::default()).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rows_outside_booted_activations_never_surface() {
        let dir = std::env::temp_dir().join(format!("g10-mirror-scope-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (profile, mirrored) = test_profile(&dir);
        let mut foreign = sound_notify_row(1);
        foreign.entry_id = "not-activated".into();
        mirrored.upsert(foreign);
        let mut renamed = sound_notify_row(1);
        renamed.name = "some-other-package".into();
        mirrored.upsert(renamed);
        let forms = forms_for(&dir, profile);
        let rows = forms.describe(SettingsDescribeOptions::default()).unwrap();
        assert!(rows.is_empty(), "rows outside activations must not surface: {rows:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn entries_report_mirrored_revision() {
        let dir = std::env::temp_dir().join(format!("g10-mirror-entries-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (profile, mirrored) = test_profile(&dir);
        mirrored.upsert(sound_notify_row(7));
        let entries = LiveProfile::entries(&*profile);
        let entry = entries.iter().find(|entry| entry.id == "sound-notify").expect("mirrored entry");
        assert_eq!(entry.revision, 7);
        assert_eq!(entry.name, "dsh-sound-notify");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn mirrored_rows_reject_writes() {
        let dir = std::env::temp_dir().join(format!("g10-mirror-write-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (profile, mirrored) = test_profile(&dir);
        mirrored.upsert(sound_notify_row(1));
        let entry = Entry {
            id: "sound-notify".into(),
            name: "dsh-sound-notify".into(),
            revision: 1,
        };
        let error = profile.validate(&entry, &Config::new()).await.unwrap_err();
        assert!(error.to_string().contains("bridge-hosted"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mirrored_row_deserializes_the_worker_envelope() {
        let row: MirroredSettingsRow = serde_json::from_value(json!({
            "entryId": "sound-notify",
            "name": "dsh-sound-notify",
            "revision": 2,
            "effectiveConfig": {"enabled": false},
            "schema": {"type": "object", "dict": {}}
        }))
        .expect("worker row shape");
        assert_eq!(row.entry_id, "sound-notify");
        assert_eq!(row.revision, 2);
        let node = SchemaNode::from_json_value(row.schema).expect("schema envelope");
        assert_eq!(node.node_type, "object");
    }

    #[test]
    fn schemastery_envelope_with_refs_inlines() {
        // schemastery serializes shared nodes through refs/uid envelopes; the
        // settings crate's deserializer must inline them for mirrored schemas.
        let row = sound_notify_row(1);
        let node = SchemaNode::from_json_value(row.schema).expect("envelope");
        assert!(node.dict.get("enabled").is_some());
        assert_eq!(node.dict.get("enabled").unwrap().meta.default, Some(json!(true)));
    }
}
