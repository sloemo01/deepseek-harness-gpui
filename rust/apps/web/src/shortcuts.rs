//! Server-backed Web shortcut preference transactions.
//!
//! The oracle browser adapter keeps the exact `ShortcutPersistence` transaction
//! semantics while isolating the raw document in origin storage. The Rust Web
//! backend has no access to a visitor's localStorage, so this adapter keeps the
//! same raw-document contract and conflict-checked transactions while storing
//! the document as the `shortcuts` namespace value in the product settings
//! store. Only the three platform lanes exist; there is no unbounded cache,
//! and one operation mutex serializes every read/modify/write because all
//! lanes share the same backing document.

use std::sync::{Arc, Mutex as SyncMutex};

use async_trait::async_trait;
use dsh_api_settings_controller::units::u006b::SettingsFormsPort;
use dsh_client_shortcuts::units::u144a::{
    ShortcutConfigSnapshot, ShortcutDefinition, ShortcutEdit, ShortcutPersistence,
    ShortcutPlatform, ShortcutRuntime, ShortcutSaveResult, ShortcutStorage,
};
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;

use crate::backend::SettingsBackend;

/// Settings namespace containing the complete shortcut preference document.
pub(crate) const SHORTCUTS_SETTINGS_NAMESPACE: &str = "shortcuts";
/// Trusted product catalogs are small; this cap rejects accidental or hostile
/// memory growth before validation materializes the parsed catalog.
pub(crate) const MAX_SHORTCUT_DEFINITIONS: usize = 512;
/// Serialized catalog ingress budget. The current product catalog is orders of
/// magnitude smaller, while dormant overrides remain bounded by the settings
/// document's own 1 MiB budget.
pub(crate) const MAX_SHORTCUT_DEFINITIONS_BYTES: usize = 256 * 1024;
/// One edit carries at most one binding and one command id.
pub(crate) const MAX_SHORTCUT_EDIT_BYTES: usize = 16 * 1024;

/// Raw-document storage backed by the settings service's atomic document.
///
/// The observed settings revision is one scalar owned by this adapter, not a
/// cache. It is used as a compare-and-swap guard so a direct settings write
/// racing a shortcut transaction is classified as a write failure instead of
/// silently replacing the newer document.
struct SettingsShortcutStorage {
    settings: SettingsBackend,
    observed_revision: SyncMutex<Option<u64>>,
    /// One bounded accepted document plus its oracle-formatted raw text. This
    /// is not a document history: it exists so persistence's no-change raw
    /// comparison does not invalidate every revision merely because settings
    /// stores JSON values rather than text bytes.
    accepted: SyncMutex<Option<(Value, String)>>,
}

impl SettingsShortcutStorage {
    fn new(settings: SettingsBackend) -> Self {
        Self {
            settings,
            observed_revision: SyncMutex::new(None),
            accepted: SyncMutex::new(None),
        }
    }
}

#[async_trait]
impl ShortcutStorage for SettingsShortcutStorage {
    async fn read(&self) -> Result<Option<String>, String> {
        let (value, revision) = {
            let rows = self
                .settings
                .state
                .lock()
                .map_err(|_| "settings state poisoned".to_owned())?;
            let row = rows.get(SHORTCUTS_SETTINGS_NAMESPACE);
            (
                row.and_then(|row| row.get("value")).cloned(),
                row.and_then(|row| row.get("revision"))
                    .and_then(Value::as_u64)
                    .or(Some(0)),
            )
        };
        *self
            .observed_revision
            .lock()
            .map_err(|_| "shortcut settings revision poisoned".to_owned())? = revision;
        if let Some(value) = value.as_ref() {
            let accepted = self
                .accepted
                .lock()
                .map_err(|_| "shortcut settings document poisoned".to_owned())?;
            if let Some((accepted_value, raw)) = accepted.as_ref()
                && accepted_value == value
            {
                return Ok(Some(raw.clone()));
            }
        }
        match value {
            None | Some(Value::Null) => Ok(None),
            Some(value) => serde_json::to_string_pretty(&value)
                .map(|raw| Some(format!("{raw}\n")))
                .map_err(|error| error.to_string()),
        }
    }

    async fn write(&self, raw: &str) -> Result<(), String> {
        let value: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
        let section = value
            .as_object()
            .cloned()
            .ok_or_else(|| "shortcut document must be an object".to_owned())?;
        let expected = *self
            .observed_revision
            .lock()
            .map_err(|_| "shortcut settings revision poisoned".to_owned())?;
        <SettingsBackend as SettingsFormsPort>::replace(
            &self.settings,
            SHORTCUTS_SETTINGS_NAMESPACE,
            section,
            expected,
        )
        .await
        .map_err(|error| error.to_string())?;
        *self
            .accepted
            .lock()
            .map_err(|_| "shortcut settings document poisoned".to_owned())? =
            Some((value, raw.to_owned()));
        Ok(())
    }
}

/// Backend owner for the oracle Web shortcut transaction surface.
pub(crate) struct BrowserShortcutsBackend {
    lanes: [(ShortcutPlatform, Arc<ShortcutPersistence>); 3],
    operations: AsyncMutex<()>,
}

impl BrowserShortcutsBackend {
    pub(crate) fn new(settings: SettingsBackend) -> Self {
        let storage: Arc<dyn ShortcutStorage> = Arc::new(SettingsShortcutStorage::new(settings));
        let lane = |platform| {
            Arc::new(ShortcutPersistence::new(
                storage.clone(),
                ShortcutRuntime::Web,
                platform,
                true,
                |_| {},
            ))
        };
        Self {
            lanes: [
                (ShortcutPlatform::Macos, lane(ShortcutPlatform::Macos)),
                (ShortcutPlatform::Windows, lane(ShortcutPlatform::Windows)),
                (ShortcutPlatform::Linux, lane(ShortcutPlatform::Linux)),
            ],
            operations: AsyncMutex::new(()),
        }
    }

    fn lane(&self, platform: ShortcutPlatform) -> &Arc<ShortcutPersistence> {
        &self
            .lanes
            .iter()
            .find(|(candidate, _)| *candidate == platform)
            .expect("every shortcut platform has a fixed lane")
            .1
    }

    /// Oracle `get`: install the trusted catalog, invalidate older drafts, and
    /// read the complete current document.
    pub(crate) async fn get(
        &self,
        definitions: Vec<ShortcutDefinition>,
        platform: ShortcutPlatform,
    ) -> ShortcutConfigSnapshot {
        let _serialized = self.operations.lock().await;
        let lane = self.lane(platform);
        lane.set_definitions(Some(definitions));
        lane.read_current().await
    }

    /// Oracle `edit`: apply a set/clear, reset, or reset-all operation with
    /// revision, catalog, conflict, and browser-reservation checks intact.
    pub(crate) async fn edit(
        &self,
        edit: ShortcutEdit,
        revision: String,
        platform: ShortcutPlatform,
    ) -> ShortcutSaveResult {
        let _serialized = self.operations.lock().await;
        self.lane(platform).edit(edit, &revision).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_shortcuts::units::u144a::{ShortcutBinding, ShortcutModifier};
    use serde_json::json;
    use std::collections::BTreeMap;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn settings_storage_round_trips_the_raw_document_as_json() {
        let root = std::env::temp_dir().join(format!(
            "dsh-shortcut-storage-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create test root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let storage = SettingsShortcutStorage::new(settings);
        assert_eq!(ShortcutStorage::read(&storage).await.unwrap(), None);
        let raw = "{\"schemaVersion\":1,\"profiles\":{\"web:macos\":{}}}\n";
        ShortcutStorage::write(&storage, raw).await.unwrap();
        let read = ShortcutStorage::read(&storage).await.unwrap().unwrap();
        let document: Value = serde_json::from_str(&read).unwrap();
        assert_eq!(document["schemaVersion"], 1);
        assert!(document["profiles"].is_object());
        let file = std::fs::read_to_string(root.join("settings.json")).expect("settings file");
        assert!(file.contains("\"shortcuts\""));
        drop(storage);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn backend_get_edit_reset_round_trips_through_settings() {
        let root = std::env::temp_dir().join(format!(
            "dsh-shortcut-backend-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create test root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let shortcuts = BrowserShortcutsBackend::new(settings);
        let mut defaults = BTreeMap::new();
        defaults.insert(
            "web:macos".to_owned(),
            ShortcutBinding {
                code: "Slash".into(),
                second_code: None,
                modifiers: vec![ShortcutModifier::Primary],
            },
        );
        let definitions = vec![ShortcutDefinition {
            id: "shortcuts.open".into(),
            defaults,
            fixed: None,
        }];
        let initial = shortcuts
            .get(definitions.clone(), ShortcutPlatform::Macos)
            .await;
        assert_eq!(
            initial.status,
            dsh_client_shortcuts::units::u144a::ShortcutConfigStatus::Ready
        );
        assert!(initial.using_defaults);
        let saved = shortcuts
            .edit(
                ShortcutEdit::Set {
                    id: "shortcuts.open".into(),
                    binding: Some(ShortcutBinding {
                        code: "KeyK".into(),
                        second_code: None,
                        modifiers: vec![ShortcutModifier::Primary, ShortcutModifier::Shift],
                    }),
                },
                initial.revision.clone(),
                ShortcutPlatform::Macos,
            )
            .await;
        assert_eq!(
            saved.status,
            dsh_client_shortcuts::units::u144a::ShortcutSaveStatus::Saved
        );
        assert_eq!(
            saved.snapshot.document.profiles["web:macos"]["shortcuts.open"]
                .as_ref()
                .expect("saved binding")
                .code,
            "KeyK"
        );
        let reread = shortcuts.get(definitions, ShortcutPlatform::Macos).await;
        assert!(!reread.using_defaults);
        assert_eq!(
            reread.document.profiles["web:macos"]["shortcuts.open"]
                .as_ref()
                .expect("persisted binding")
                .code,
            "KeyK"
        );
        let reset = shortcuts
            .edit(
                ShortcutEdit::Reset {
                    id: "shortcuts.open".into(),
                },
                reread.revision.clone(),
                ShortcutPlatform::Macos,
            )
            .await;
        assert_eq!(
            reset.status,
            dsh_client_shortcuts::units::u144a::ShortcutSaveStatus::Saved
        );
        assert!(!reset.snapshot.document.profiles["web:macos"].contains_key("shortcuts.open"));
        drop(shortcuts);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn save_result_wire_shape_omits_empty_optional_fields() {
        let result = ShortcutSaveResult {
            status: dsh_client_shortcuts::units::u144a::ShortcutSaveStatus::Saved,
            snapshot: dsh_client_shortcuts::units::u144a::initial_shortcut_config(),
            issue: None,
            conflicts: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&result).unwrap(),
            json!({
                "status": "saved",
                "snapshot": serde_json::to_value(&result.snapshot).unwrap(),
            })
        );
    }
}
