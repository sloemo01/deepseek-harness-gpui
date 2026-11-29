//! Persistent plugin management seam for the static browser host composition.
//!
//! The oracle's web deployment boots a Cordis Loader profile and exposes the
//! real `@deepseek-ai/dsh-plugin-manager` Remote namespace plus a
//! `pluginInventory/list` snapshot carrying `managementAvailable: true`. This
//! host composes its modules statically, but the management seam is real and
//! persistent: a profile directory under the state root owns the manifest and
//! the comment-preserving `cordis.patch.yml`, and enablement mutations write
//! through the same `PluginManager` the desktop host uses.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_boot_plugin_manager::units::u094b::manager::{
    OfficialCatalogFacade, PluginManager, PluginManagerConfig, PluginManagerRemoteNamespace,
    RustOfficialCatalog,
};
use dsh_boot_plugin_manager::units::u094c::types::{PluginFiberPhase, PluginInfo};
use dsh_host_plugin_inventory::units::u008c::{
    AgentPresetPluginGroup, AgentPresetPluginRow, PluginInventorySnapshot, PresetPluginEnablement,
    project_plugin_inventory,
};
use serde_json::{Value, json};

/// Modules the static browser host composition composes, in composition
/// order, as `(entryId, moduleName)` pairs. Entry ids are oracle-style slugs:
/// never `@`-prefixed, because the profile patch layer is YAML where a bare
/// `@` cannot open a plain scalar, and the oracle's own entry ids are slugs
/// rather than package names. Each row is one addressable patch entry of the
/// seeded composition, so oracle enablement mutations target them exactly.
pub const COMPOSED_MODULES: &[(&str, &str)] = &[
    (
        "api-workspace-controller",
        "@deepseek-ai/dsh-api-workspace-controller",
    ),
    (
        "api-session-controller",
        "@deepseek-ai/dsh-api-session-controller",
    ),
    (
        "api-settings-controller",
        "@deepseek-ai/dsh-api-settings-controller",
    ),
    (
        "api-terminal-controller",
        "@deepseek-ai/dsh-api-terminal-controller",
    ),
    (
        "api-workspace-files",
        "@deepseek-ai/dsh-api-workspace-files",
    ),
    ("credentials", "@deepseek-ai/dsh-credentials"),
    (
        "session-persistence-jsonl",
        "@deepseek-ai/dsh-session-persistence-jsonl",
    ),
    ("session-projection", "@deepseek-ai/dsh-session-projection"),
    ("session-title", "@deepseek-ai/dsh-session-title"),
    (
        "interaction-commands",
        "@deepseek-ai/dsh-interaction-commands",
    ),
    (
        "host-directory-picker",
        "@deepseek-ai/dsh-host-directory-picker",
    ),
    ("llm", "@deepseek-ai/dsh-llm"),
    ("tool-bash", "@deepseek-ai/dsh-tool-bash"),
    ("account", "@deepseek-ai/dsh-account"),
];

/// Bundles the oracle's `web` profile selects, mirrored so the seeded
/// persistent profile answers the same bundle names.
const PROFILE_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-base",
    "@deepseek-ai/dsh-web-app",
    "@deepseek-ai/dsh-experimental-plugin-market-bundle",
];

/// Oracle `pluginManager` Remote method parameter names in declaration order.
/// Optional trailing parameters tolerate absence through the gateway's
/// undefined acceptance, matching the oracle signatures.
pub const PLUGIN_MANAGER_PARAMETERS: &[(&str, &[&str])] = &[
    ("readBundleDetail", &["name", "language", "options"]),
    ("listVersionExemptions", &[]),
    (
        "setVersionExemption",
        &["packageVersion", "runtimeVersion", "enabled", "acceptRisk"],
    ),
    ("listPlugins", &[]),
    ("listBundles", &[]),
    ("registries", &[]),
    ("inspect", &["spec", "options"]),
    ("listVersions", &["name", "options"]),
    ("updateBundle", &["name", "version", "options"]),
    ("setPluginEnabled", &["id", "enabled"]),
    ("setBundleEnabled", &["name", "enabled"]),
    ("installBundle", &["spec", "options"]),
    ("waitForInstall", &["requestId"]),
    ("cancelInstall", &["requestId"]),
    ("removeBundle", &["name"]),
];

/// Real persistent plugin management composition: the manager, its transport
/// namespace adapter, and the profile directory it owns.
pub struct PluginManagement {
    pub namespace: Arc<PluginManagerRemoteNamespace>,
    manager: Arc<PluginManager>,
    profile_dir: PathBuf,
}

/// Read the patch layer's explicit enablement overrides: entry id mapped to
/// its persisted enabled state. Rows without a literal `disabled` switch
/// contribute nothing.
fn patch_enablement(profile_dir: &Path) -> std::collections::BTreeMap<String, bool> {
    let patch_path = profile_dir.join("cordis.patch.yml");
    let rows = dsh_boot_app_boot::units::u093a::load_optional_patches("dsh", &patch_path)
        .ok()
        .flatten()
        .unwrap_or_default();
    let mut states = std::collections::BTreeMap::new();
    for row in rows.iter().rev() {
        let Some(id) = row.get("id").and_then(Value::as_str) else {
            continue;
        };
        if states.contains_key(id) {
            continue;
        }
        if let Some(disabled) = row.get("disabled").and_then(Value::as_bool) {
            states.insert(id.to_owned(), !disabled);
        }
    }
    states
}

/// Inventory rows of the static composition with patch-persisted enablement
/// applied, in the oracle's `PluginInfo` shape.
fn inventory_rows(profile_dir: &Path) -> Vec<PluginInfo> {
    let enablement = patch_enablement(profile_dir);
    COMPOSED_MODULES
        .iter()
        .map(|(id, module)| PluginInfo {
            entry_id: (*id).to_owned(),
            module_name: (*module).to_owned(),
            meta: None,
            enabled: enablement.get(*id).copied().unwrap_or(true),
            fiber_phase: Some(PluginFiberPhase::Active),
            diagnostic: None,
            patch_id: None,
            read_only_reason: None,
        })
        .collect()
}

/// Seed the persistent profile and installation on first launch, mirroring
/// the oracle web deployment's structure: the profile manifest selects the
/// oracle's three web bundles, the installation manifest ships them, and each
/// bundle package carries a real patch file. `dsh-base`'s patch inserts one
/// row per statically composed module, so the manager's composed-row
/// addressing treats them exactly like loader-composed oracle rows while the
/// profile's own patch layer stays reserved for enablement overrides.
fn seed_profile(profile_dir: &Path, install_anchor: &Path) -> Result<(), String> {
    std::fs::create_dir_all(profile_dir).map_err(|error| error.to_string())?;
    let installation = install_anchor
        .parent()
        .ok_or_else(|| "installation anchor must name a file".to_owned())?;
    std::fs::create_dir_all(installation).map_err(|error| error.to_string())?;
    let manifest_path = profile_dir.join("package.json");
    if !manifest_path.is_file() {
        let bundles = PROFILE_BUNDLES
            .iter()
            .map(|bundle| format!("{bundle:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let manifest = format!(
            "{{\n  \"name\": \"dsh-profile-web\",\n  \"private\": true,\n  \"dependencies\": {{}},\n  \"dsh\": {{\n    \"profile\": {{\n      \"bundles\": [{bundles}]\n    }}\n  }}\n}}\n"
        );
        std::fs::write(&manifest_path, manifest).map_err(|error| error.to_string())?;
    }
    if !install_anchor.is_file() {
        let dependencies = PROFILE_BUNDLES
            .iter()
            .map(|bundle| format!("{bundle:?}: \"0.2.3-alpha.2\""))
            .collect::<Vec<_>>()
            .join(", ");
        std::fs::write(
            install_anchor,
            format!("{{\n  \"name\": \"dsh-web-installation\",\n  \"private\": true,\n  \"dependencies\": {{{dependencies}}}\n}}\n"),
        )
        .map_err(|error| error.to_string())?;
    }
    for bundle in PROFILE_BUNDLES {
        seed_bundle_package(installation, bundle)?;
    }
    let patch_path = profile_dir.join("cordis.patch.yml");
    if !patch_path.is_file() {
        std::fs::write(
            &patch_path,
            "# Your patch layer for this dsh profile, applied after every bundle layer:\n\
             # a top-level YAML array of loader patch entries (id-targeted config\n\
             # overrides, disables, and insert lists; `!!js` expressions allowed).\n\
             []\n",
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Seed one shipped bundle package: a manifest exposing the `dsh.bundle`
/// patch list and the patch file itself. The base bundle's patch inserts the
/// statically composed module rows; the web bundles layer empty patches over
/// it, mirroring the oracle layering without inventing rows.
fn seed_bundle_package(installation: &Path, bundle: &str) -> Result<(), String> {
    let package_dir = installation.join("node_modules").join(bundle);
    std::fs::create_dir_all(&package_dir).map_err(|error| error.to_string())?;
    let manifest_path = package_dir.join("package.json");
    if !manifest_path.is_file() {
        std::fs::write(
            &manifest_path,
            format!(
                "{{\n  \"name\": \"{bundle}\",\n  \"version\": \"0.2.3-alpha.2\",\n  \"private\": true,\n  \"dsh\": {{\n    \"bundle\": {{\n      \"patch\": [\"./cordis.patch.yml\"]\n    }}\n  }}\n}}\n"
            ),
        )
        .map_err(|error| error.to_string())?;
    }
    let patch_path = package_dir.join("cordis.patch.yml");
    if !patch_path.is_file() {
        let patch = if bundle == "@deepseek-ai/dsh-base" {
            let mut patch = String::from(
                "# The dsh-base bundle patch of this static host composition: one\n\
                 # inserted row per module the host composes, in composition order.\n",
            );
            patch.push_str("- insert:\n");
            for (id, module) in COMPOSED_MODULES {
                patch.push_str(&format!("  - id: \"{id}\"\n    name: \"{module}\"\n"));
            }
            patch
        } else {
            format!("# The {bundle} patch layer of this static host composition.\n[]\n")
        };
        std::fs::write(&patch_path, patch).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Compose the persistent plugin manager over the host state root.
pub fn compose_plugin_management(state_root: &Path) -> Result<PluginManagement, String> {
    let profile_dir = state_root.join("profile");
    let install_anchor = state_root.join("installation").join("package.json");
    seed_profile(&profile_dir, &install_anchor)?;
    let catalog = RustOfficialCatalog;
    let mut config = PluginManagerConfig::new("web", profile_dir.clone(), install_anchor);
    config.official_catalog = catalog.entries();
    config.optional_bundles = catalog.optional_bundles();
    config.protected_plugins = catalog.protected_plugins();
    let manager = Arc::new(PluginManager::new(config));
    manager.set_inventory_snapshot(inventory_rows(&profile_dir));
    let namespace = Arc::new(PluginManagerRemoteNamespace::new(manager.clone()));
    Ok(PluginManagement {
        namespace,
        manager,
        profile_dir,
    })
}

impl PluginManagement {
    /// Oracle `pluginInventory/list` snapshot of this composition.
    pub fn inventory_snapshot(&self) -> Value {
        plugin_inventory_snapshot(&self.profile_dir)
    }

    /// Refresh the manager's inventory snapshot after an enablement mutation
    /// committed, so subsequent `listPlugins` reads project the persisted
    /// switch even before a restart.
    pub fn refresh_inventory(&self) {
        self.manager
            .set_inventory_snapshot(inventory_rows(&self.profile_dir));
    }

    /// Invoke one namespace method and project the outcome onto the gateway
    /// failure shape. Enablement mutations refresh the inventory snapshot at
    /// their commit point.
    pub async fn invoke(&self, method: &str, args: Value) -> Result<Value, RemoteFailure> {
        let result = self.namespace.invoke(method, args).await;
        if result.is_ok() && matches!(method, "setPluginEnabled" | "setBundleEnabled") {
            self.refresh_inventory();
        }
        result.map_err(|failure| {
            RemoteFailure::with_details(failure.code, failure.message, failure.details)
        })
    }
}

/// Oracle `pluginInventory/list` snapshot of this composition: the static
/// entries with persisted enablement, one standard agent-preset group over
/// the same rows, and `managementAvailable: true` because the persistent
/// manager above serves the namespace.
pub fn plugin_inventory_snapshot(profile_dir: &Path) -> Value {
    let enablement = patch_enablement(profile_dir);
    let loader_entries = COMPOSED_MODULES
        .iter()
        .map(
            |(id, module)| dsh_host_plugin_inventory::units::u008c::LoaderEntryProjection {
                entry_id: (*id).to_owned(),
                module_name: (*module).to_owned(),
                enabled: enablement.get(*id).copied().unwrap_or(true),
                fiber_state: Some(dsh_host_plugin_inventory::units::u008c::FiberState::Active),
                failure_diagnostic: None,
                meta: None,
                group: false,
            },
        )
        .collect::<Vec<_>>();
    let preset_rows = COMPOSED_MODULES
        .iter()
        .map(|(id, module)| AgentPresetPluginRow {
            entry_id: Some((*id).to_owned()),
            module_name: (*module).to_owned(),
            meta: None,
            enabled: PresetPluginEnablement::Enabled(enablement.get(*id).copied().unwrap_or(true)),
            condition: None,
            fiber_phase: Some(dsh_host_plugin_inventory::units::u008c::PluginFiberPhase::Active),
        })
        .collect::<Vec<_>>();
    let snapshot: PluginInventorySnapshot = project_plugin_inventory(
        &loader_entries,
        Some(vec![AgentPresetPluginGroup {
            id: "standard".to_owned(),
            name: None,
            is_default: true,
            broken: None,
            rows: preset_rows,
        }]),
        true,
    );
    serde_json::to_value(&snapshot).unwrap_or(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("dsh-pm-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        root
    }

    #[test]
    fn seeding_is_persistent_and_idempotent() {
        let root = test_root();
        let profile = root.join("profile");
        let anchor = root.join("installation").join("package.json");
        seed_profile(&profile, &anchor).expect("first seed");
        let manifest = std::fs::read_to_string(profile.join("package.json")).expect("manifest");
        assert!(manifest.contains("@deepseek-ai/dsh-web-app"));
        let patch = std::fs::read_to_string(
            root.join("installation")
                .join("node_modules/@deepseek-ai/dsh-base/cordis.patch.yml"),
        )
        .expect("base bundle patch");
        assert!(patch.contains("@deepseek-ai/dsh-tool-bash"));
        seed_profile(&profile, &anchor).expect("second seed");
        assert_eq!(
            std::fs::read_to_string(
                root.join("installation")
                    .join("node_modules/@deepseek-ai/dsh-base/cordis.patch.yml"),
            )
            .expect("base bundle patch"),
            patch,
            "seeding never rewrites an existing patch layer"
        );
        assert!(
            std::fs::read_to_string(profile.join("cordis.patch.yml"))
                .expect("profile patch")
                .ends_with("[]\n"),
            "profile patch seeds as the oracle's empty template"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn inventory_snapshot_carries_oracle_keys() {
        let root = test_root();
        let profile = root.join("profile");
        seed_profile(&profile, &root.join("installation").join("package.json")).expect("seed");
        let value = plugin_inventory_snapshot(&profile);
        assert_eq!(value["managementAvailable"], json!(true));
        assert!(value["entries"].as_array().expect("entries").len() == COMPOSED_MODULES.len());
        assert_eq!(value["entries"][0]["fiberPhase"], json!("active"));
        let presets = value["agentPresets"].as_array().expect("agentPresets");
        assert_eq!(presets[0]["id"], json!("standard"));
        assert_eq!(presets[0]["isDefault"], json!(true));
        assert_eq!(
            presets[0]["rows"].as_array().expect("rows").len(),
            COMPOSED_MODULES.len()
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn manager_lists_seeded_inventory_and_bundles() {
        let root = test_root();
        let management = compose_plugin_management(&root).expect("compose");
        let plugins = management
            .namespace
            .invoke("listPlugins", json!({}))
            .await
            .expect("listPlugins");
        let rows = plugins.as_array().expect("plugin rows");
        assert_eq!(rows.len(), COMPOSED_MODULES.len());
        assert!(
            rows.iter().all(|row| row["enabled"] == json!(true)),
            "seeded rows start enabled: {rows:?}"
        );
        let bundles = management
            .namespace
            .invoke("listBundles", json!({}))
            .await
            .expect("listBundles");
        assert!(bundles.is_array(), "listBundles answers an array");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn set_plugin_enabled_persists_through_the_patch_layer() {
        let root = test_root();
        let management = compose_plugin_management(&root).expect("compose");
        let result = management
            .invoke(
                "setPluginEnabled",
                json!({"id": "tool-bash", "enabled": false}),
            )
            .await
            .expect("disable");
        assert_eq!(result["changed"], json!(true), "disable commits: {result}");
        let reread = compose_plugin_management(&root).expect("recompose");
        let plugins = reread
            .namespace
            .invoke("listPlugins", json!({}))
            .await
            .expect("listPlugins");
        let row = plugins
            .as_array()
            .expect("rows")
            .iter()
            .find(|row| row["entryId"] == json!("tool-bash"))
            .expect("bash row");
        assert_eq!(
            row["enabled"],
            json!(false),
            "recomposed inventory reads the persisted disable"
        );
        let snapshot = plugin_inventory_snapshot(&root.join("profile"));
        let entry = snapshot["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|entry| entry["moduleName"] == json!("@deepseek-ai/dsh-tool-bash"))
            .expect("entry");
        assert_eq!(
            entry["enabled"],
            json!(false),
            "patch-persisted disable survives restart"
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
