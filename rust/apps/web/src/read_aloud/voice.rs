//! The `text-to-speech` row's live configuration: the composed provider choice
//! and the saved voice (oracle `TextToSpeech.Config` and `configure()`). The
//! voice is written into the profile patch through the shared config editor,
//! as the oracle's `settings.update(entry, { voice })` does, and read back
//! after the editor reconciles the composed tree.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use dsh_boot_config_editor::units::u099a::{Config, Editor, Entry, LiveProfile, ProfileLayers};
use dsh_prelude::anyhow::{Result, anyhow, ensure};
use dsh_vendor_include::units::u102a::{ComposedEntries, flatten};
use serde_json::Value;
use tokio::sync::watch;

/// Entry id the bundle patch inserts.
pub(crate) const ROW_ID: &str = "text-to-speech";
/// Package the row names.
pub(crate) const ROW_PACKAGE: &str = "@deepseek-ai/dsh-text-to-speech";

/// One generation of the row's configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpeechConfig {
    /// Id of the registered provider that speaks every request.
    pub default_provider: String,
    /// Saved voice; absent, or a voice the provider does not offer, selects the provider's default.
    pub voice: Option<String>,
}

impl SpeechConfig {
    fn from_row(config: &Config) -> Result<Self> {
        let default_provider = config
            .get("defaultProvider")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| anyhow!("text-to-speech: defaultProvider must be a non-empty string"))?
            .to_owned();
        let voice = match config.get("voice") {
            None | Some(Value::Null) => None,
            Some(Value::String(voice)) if !voice.is_empty() => Some(voice.clone()),
            Some(_) => return Err(anyhow!("text-to-speech: voice must be a non-empty string")),
        };
        Ok(Self { default_provider, voice })
    }
}

/// The row's composed configuration, or `None` when the profile does not compose it.
fn composed(rows: &[Value]) -> Result<Option<Config>> {
    let rows = flatten(rows);
    let Some(entry) = rows.get(ROW_ID) else { return Ok(None) };
    let row = &entry.options;
    if row["name"] != ROW_PACKAGE || row["disabled"] == Value::Bool(true) {
        return Ok(None);
    }
    match row.get("config") {
        None | Some(Value::Null) => Ok(Some(Config::new())),
        Some(Value::Object(config)) => Ok(Some(config.clone())),
        _ => Err(anyhow!("text-to-speech: config is not an object")),
    }
}

/// Live owner of the `text-to-speech` row for the config editor.
struct SpeechProfile {
    profile_dir: PathBuf,
    revision: RwLock<(u64, Config)>,
    current: watch::Sender<SpeechConfig>,
}

impl SpeechProfile {
    fn entry(&self) -> Entry {
        Entry { id: ROW_ID.into(), name: ROW_PACKAGE.into(), revision: self.revision.read().unwrap().0 }
    }
}

#[async_trait]
impl LiveProfile for SpeechProfile {
    fn layers(&self) -> Result<ProfileLayers> {
        let bundle_patches = crate::plugin_inventory::bundle_layers(&self.profile_dir)
            .map_err(|error| anyhow!(error))?
            .into_iter()
            .flatten()
            .collect();
        let home = crate::plugin_inventory::profile_patch(&self.profile_dir).map_err(|error| anyhow!(error))?;
        Ok(ProfileLayers { bundle_patches, home_and_command_line_patches: home })
    }

    fn entries(&self) -> Vec<Entry> {
        vec![self.entry()]
    }

    fn current_config(&self, _entry: &Entry) -> Result<Config> {
        Ok(self.revision.read().unwrap().1.clone())
    }

    async fn validate(&self, _entry: &Entry, config: &Config) -> Result<()> {
        SpeechConfig::from_row(config).map(drop)
    }

    async fn reconcile(&self, tree: ComposedEntries, required: Option<&str>) -> Result<()> {
        ensure!(required.is_none_or(|id| id == ROW_ID), "unsupported configuration entry");
        let raw = composed(&tree.entries)?.ok_or_else(|| anyhow!("text-to-speech was removed or disabled"))?;
        let next = SpeechConfig::from_row(&raw)?;
        let mut revision = self.revision.write().unwrap();
        if revision.1 != raw {
            *revision = (revision.0 + 1, raw);
            self.current.send_replace(next);
        }
        Ok(())
    }
}

/// The saved voice and the configured provider, with a writer for the voice.
pub(crate) struct VoicePreference {
    profile: Arc<SpeechProfile>,
    editor: Editor,
}

impl VoicePreference {
    /// Read the composed row, or `None` when the profile does not compose `text-to-speech`.
    ///
    /// # Errors
    /// The row's configuration does not validate.
    pub(crate) fn open(profile_dir: &Path) -> Result<Option<Arc<Self>>> {
        let rows = crate::plugin_inventory::composed_rows(profile_dir).map_err(|error| anyhow!(error))?;
        let Some(raw) = composed(&rows)? else { return Ok(None) };
        let config = SpeechConfig::from_row(&raw)?;
        let profile = Arc::new(SpeechProfile {
            profile_dir: profile_dir.to_path_buf(),
            revision: RwLock::new((0, raw)),
            current: watch::channel(config).0,
        });
        let editor =
            Editor::new(profile_dir.join("cordis.patch.yml"), profile.clone(), Arc::new(tokio::sync::Mutex::new(())));
        Ok(Some(Arc::new(Self { profile, editor })))
    }

    /// The current generation.
    pub(crate) fn current(&self) -> SpeechConfig {
        self.profile.current.borrow().clone()
    }

    /// Each later generation.
    pub(crate) fn changes(&self) -> watch::Receiver<SpeechConfig> {
        self.profile.current.subscribe()
    }

    /// Persist the voice into the profile patch and apply it.
    ///
    /// # Errors
    /// The patch cannot be written, or a home patch or overlay masks the row.
    pub(crate) async fn save(&self, voice: &str) -> Result<()> {
        let voice = Value::String(voice.to_owned());
        self.editor
            .edit(&self.profile.entry(), move |mut current, _inherited| {
                current.insert("voice".into(), voice);
                Ok(current)
            })
            .await
    }
}
