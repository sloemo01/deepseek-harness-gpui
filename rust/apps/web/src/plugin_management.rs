//! Persistent plugin management seam for the browser host composition.
//!
//! The oracle's web deployment boots a Cordis Loader profile and exposes the
//! real `@deepseek-ai/dsh-plugin-manager` Remote namespace over the same
//! inventory that `pluginInventory/list` projects. This host composes its
//! runtime modules statically, but its management seam is persistent rather
//! than a parallel row table: the state-root installation carries the same
//! bundle patch files the inventory projection composes, and mutations edit
//! the same profile patch layer that the read surface rereads.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_boot_plugin_manager::units::u094b::manager::{
    OfficialCatalogFacade, PluginManager, PluginManagerConfig, PluginManagerRemoteNamespace,
    RustOfficialCatalog,
};
use dsh_boot_plugin_manager::units::u094c::types::PluginInfo;
use serde_json::{Value, json};

use crate::plugin_inventory::{DirectoryPickerInventoryKind, PROFILE_BUNDLES};

const EMBEDDED_DATA: &str = include_str!("plugin_inventory_data.json");
const VOICE_DETAIL_FILES: &[(&str, &str)] = &[
    ("locale/en.json", include_str!("../../../../packages/experimental/voice-input-bundle/locale/en.json")),
    ("locale/zh.json", include_str!("../../../../packages/experimental/voice-input-bundle/locale/zh.json")),
    ("docs/DETAIL.md", include_str!("../../../../packages/experimental/voice-input-bundle/docs/DETAIL.md")),
    ("docs/DETAIL.zh.md", include_str!("../../../../packages/experimental/voice-input-bundle/docs/DETAIL.zh.md")),
    ("docs/preview.svg", include_str!("../../../../packages/experimental/voice-input-bundle/docs/preview.svg")),
    ("docs/preview.zh.svg", include_str!("../../../../packages/experimental/voice-input-bundle/docs/preview.zh.svg")),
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
    ("listBundles", &["options"]),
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

/// Persistent operations whose commit can change the composition inventory.
const INVENTORY_MUTATIONS: &[&str] = &[
    "setVersionExemption",
    "setPluginEnabled",
    "setBundleEnabled",
    "installBundle",
    "updateBundle",
    "removeBundle",
];

fn embedded_data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(EMBEDDED_DATA).expect("embedded plugin inventory data is valid JSON")
    })
}

fn embedded_at(path: &[&str]) -> Option<&'static Value> {
    let mut value = embedded_data();
    for key in path {
        value = value.get(*key)?;
    }
    Some(value)
}

fn bundle_order() -> Vec<String> {
    embedded_at(&["bundleOrder"])
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn bundle_fact(name: &str) -> Option<&'static Value> {
    embedded_at(&["bundleFacts", name])
}

fn bundle_patch_files(name: &str) -> Vec<(String, String)> {
    embedded_at(&["bundlePatches", name])
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            Some((
                file.get("path")?.as_str()?.to_owned(),
                file.get("content")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn installation_bundles() -> Vec<String> {
    bundle_order()
        .into_iter()
        .filter(|name| {
            bundle_fact(name)
                .and_then(|fact| fact.get("availability"))
                .and_then(Value::as_str)
                == Some("installation")
        })
        .collect()
}

fn write_text_if_changed(path: &Path, content: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(content) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, content).map_err(|error| error.to_string())
}

/// Real persistent plugin management composition: the manager, its transport
/// namespace adapter, and the profile directory it owns. The inventory kind is
/// supplied at each mutation invocation because the backend-owned picker choice
/// is composition state, not profile data.
pub struct PluginManagement {
    pub namespace: Arc<PluginManagerRemoteNamespace>,
    manager: Arc<PluginManager>,
    profile_dir: PathBuf,
}

/// Seed the oracle web profile files without overwriting user-owned edits.
/// The selected bundle list is the oracle web profile's; the patch and pnpm
/// workspace files are the same templates `dsh` profile initialization writes.
fn seed_profile_dir(profile_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(profile_dir).map_err(|error| error.to_string())?;
    let manifest_path = profile_dir.join("package.json");
    if !manifest_path.is_file() {
        let bundles = PROFILE_BUNDLES
            .iter()
            .map(|bundle| format!("{bundle:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        write_text_if_changed(
            &manifest_path,
            &format!(
                "{{\n  \"name\": \"dsh-profile-web\",\n  \"private\": true,\n  \"dependencies\": {{}},\n  \"dsh\": {{\n    \"profile\": {{\n      \"bundles\": [{bundles}]\n    }}\n  }}\n}}\n"
            ),
        )?;
    }
    let patch_path = profile_dir.join("cordis.patch.yml");
    if !patch_path.is_file() {
        write_text_if_changed(
            &patch_path,
            "# Your patch layer for this dsh profile, applied after every bundle layer:\n\
             # a top-level YAML array of loader patch entries (id-targeted config\n\
             # overrides, disables, and insert lists; `!!js` expressions allowed).\n\
             []\n",
        )?;
    }
    let workspace_path = profile_dir.join("pnpm-workspace.yaml");
    if !workspace_path.is_file() {
        write_text_if_changed(
            &workspace_path,
            "packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n",
        )?;
    }
    Ok(())
}

fn bundle_version(bundle: &str) -> &'static str {
    bundle_fact(bundle)
        .and_then(|fact| fact.get("version"))
        .and_then(Value::as_str)
        .unwrap_or(dsh_boot_app_boot::units::u093a::compatibility::DEFAULT_RUNTIME_VERSION)
}

/// Seed one installation-owned bundle package from the same embedded patch
/// bytes the inventory projection composes. These files model shipped,
/// immutable installation assets, so a stale legacy-generated copy is replaced
/// rather than preserved as user data.
fn seed_bundle_package(installation: &Path, bundle: &str) -> Result<(), String> {
    let package_dir = installation.join("node_modules").join(bundle);
    let patches = bundle_patch_files(bundle);
    if patches.is_empty() {
        return Err(format!(
            "embedded inventory names no patch files for {bundle}"
        ));
    }
    let fact = bundle_fact(bundle).cloned().unwrap_or(Value::Null);
    let version = bundle_version(bundle);
    let patch_values = patches
        .iter()
        .map(|(path, _)| format!("{path:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let patch = if patches.len() == 1 {
        format!("{:?}", patches[0].0)
    } else {
        format!("[{patch_values}]")
    };
    let description = fact
        .get("description")
        .and_then(Value::as_str)
        .map(|description| format!("\n  \"description\": {description:?},"))
        .unwrap_or_default();
    let listed_by_default = fact
        .get("listedByDefault")
        .and_then(Value::as_bool)
        .map(|listed| format!("\n      \"listedByDefault\": {listed},"))
        .unwrap_or_default();
    let manifest = format!(
        "{{\n  \"name\": \"{bundle}\",{description}\n  \"version\": \"{version}\",\n  \"private\": true,\n  \"dsh\": {{\n    \"bundle\": {{{listed_by_default}\n      \"patch\": {patch}\n    }}\n  }}\n}}\n"
    );
    write_text_if_changed(&package_dir.join("package.json"), &manifest)?;
    for (file, content) in patches {
        let relative = file.strip_prefix("./").unwrap_or(&file);
        write_text_if_changed(&package_dir.join(relative), &content)?;
    }
    if bundle == crate::speech::VOICE_INPUT_BUNDLE {
        for (path, content) in VOICE_DETAIL_FILES {
            write_text_if_changed(&package_dir.join(path), content)?;
        }
    }
    Ok(())
}

/// Seed the immutable installation package set. The oracle web installation
/// ships every installation-availability bundle, while only the three web
/// profile bundles are selected; keeping that distinction is what makes
/// bundle enable/disable and removal eligibility operate on the same inventory
/// the read surface exposes.
fn seed_installation(install_anchor: &Path) -> Result<(), String> {
    let installation = install_anchor
        .parent()
        .ok_or_else(|| "installation anchor must name a file".to_owned())?;
    std::fs::create_dir_all(installation).map_err(|error| error.to_string())?;
    let bundles = installation_bundles();
    let dependencies = bundles
        .iter()
        .map(|bundle| format!("{bundle:?}: {:?}", bundle_version(bundle)))
        .collect::<Vec<_>>()
        .join(", ");
    write_text_if_changed(
        install_anchor,
        &format!(
            "{{\n  \"name\": \"dsh-web-installation\",\n  \"private\": true,\n  \"dependencies\": {{{dependencies}}}\n}}\n"
        ),
    )?;
    for bundle in bundles {
        seed_bundle_package(installation, &bundle)?;
    }
    Ok(())
}

/// Seed the persistent oracle web profile and installation.
fn seed_profile(profile_dir: &Path, install_anchor: &Path) -> Result<(), String> {
    seed_profile_dir(profile_dir)?;
    seed_installation(install_anchor)
}

/// Deserialize the read surface's own `pluginManager/listPlugins` projection
/// as the manager inventory input. This is the seam invariant: there is one
/// inventory projection, not a mutation-side table that can drift from reads.
fn inventory_rows(
    profile_dir: &Path,
    picker: DirectoryPickerInventoryKind,
) -> Result<Vec<PluginInfo>, String> {
    let rows = crate::plugin_inventory::list_plugins(profile_dir, picker)?;
    serde_json::from_value(rows).map_err(|error| format!("plugin inventory shape: {error}"))
}

/// Bundles whose server features read the profile on every call, so enabling
/// or disabling them takes effect without a restart.
const LIVE_BUNDLES: &[&str] = &[crate::speech::VOICE_INPUT_BUNDLE];

/// Live profile reconcile for the web host. The host composes its services at
/// startup; only the [`LIVE_BUNDLES`] re-read the profile per call. A change
/// that touches anything else is reported as restart-required.
struct StartupLiveProfile {
    profile_dir: PathBuf,
    baseline: String,
}

impl StartupLiveProfile {
    fn new(profile_dir: &Path) -> Result<Self, String> {
        Ok(Self {
            profile_dir: profile_dir.to_owned(),
            baseline: crate::plugin_inventory::restart_fingerprint(profile_dir, LIVE_BUNDLES)?,
        })
    }
}

#[async_trait::async_trait]
impl dsh_boot_plugin_manager::units::u094b::manager::PluginHmrFacade for StartupLiveProfile {
    async fn reconcile_profile(
        &self,
        _required: &[String],
    ) -> Result<
        (
            Vec<String>,
            Option<dsh_boot_plugin_manager::units::u094c::types::RestartReason>,
        ),
        String,
    > {
        let current = crate::plugin_inventory::restart_fingerprint(&self.profile_dir, LIVE_BUNDLES)?;
        let restart = (current != self.baseline)
            .then_some(dsh_boot_plugin_manager::units::u094c::types::RestartReason::HostModule);
        Ok((Vec::new(), restart))
    }
}

/// Compose the persistent plugin manager over the host state root's own
/// managed profile.
pub fn compose_plugin_management(state_root: &Path) -> Result<PluginManagement, String> {
    compose_plugin_management_in(state_root, &state_root.join("profile"))
}

/// Compose the persistent plugin manager over `profile_dir`, seeding its
/// manifest files when absent; the installation anchor stays below the state
/// root.
pub fn compose_plugin_management_in(
    state_root: &Path,
    profile_dir: &Path,
) -> Result<PluginManagement, String> {
    let profile_dir = profile_dir.to_path_buf();
    let install_anchor = state_root.join("installation").join("package.json");
    seed_profile(&profile_dir, &install_anchor)?;
    let catalog = RustOfficialCatalog;
    let mut config = PluginManagerConfig::new("web", profile_dir.clone(), install_anchor);
    config.official_catalog = catalog.entries();
    config.optional_bundles = catalog.optional_bundles();
    config.protected_plugins = catalog.protected_plugins();
    config.hmr = true;
    let live = StartupLiveProfile::new(&profile_dir)?;
    let manager = Arc::new(PluginManager::new(config).with_hmr(Arc::new(live)));
    // The dynamic picker entry ids are picker-independent in the inventory
    // projection; Native is only the canonical initial module spelling. Every
    // mutation invocation refreshes with the backend's actual picker kind.
    manager.set_inventory_snapshot(inventory_rows(
        &profile_dir,
        DirectoryPickerInventoryKind::Native,
    )?);
    let namespace = Arc::new(PluginManagerRemoteNamespace::new(manager.clone()));
    Ok(PluginManagement {
        namespace,
        manager,
        profile_dir,
    })
}

impl PluginManagement {
    pub(crate) fn shared_manager(&self) -> Arc<PluginManager> {
        self.manager.clone()
    }

    pub(crate) fn manager(&self) -> &PluginManager {
        &self.manager
    }

    /// Refresh the manager's inventory input after a persistent mutation.
    /// Reads still recompute their own projection; this keeps mutation-time
    /// addressability checks on the identical row set.
    pub fn refresh_inventory(&self, picker: DirectoryPickerInventoryKind) -> Result<(), String> {
        self.manager
            .set_inventory_snapshot(inventory_rows(&self.profile_dir, picker)?);
        Ok(())
    }

    /// Invoke one namespace method and project the outcome onto the gateway
    /// failure shape. Committed inventory mutations refresh the manager input
    /// at their commit point, after the profile write has succeeded.
    pub async fn invoke(
        &self,
        picker: DirectoryPickerInventoryKind,
        method: &str,
        args: Value,
    ) -> Result<Value, RemoteFailure> {
        // `ChangeResult.enabled` echoes the requested enablement even when
        // validation refuses the change before the manager can apply it.
        let requested_enabled = match method {
            "setPluginEnabled" | "setBundleEnabled" | "setVersionExemption" => {
                args.get("enabled").cloned()
            }
            "installBundle" => Some(json!(
                args.get("options")
                    .and_then(|options| options.get("enabled"))
                    .and_then(Value::as_bool)
                    != Some(false)
            )),
            _ => None,
        };
        let mut result = self.namespace.invoke(method, args).await;
        if let Ok(value) = &mut result
            && let Some(object) = value.as_object_mut()
        {
            if object.contains_key("application")
                && !object.contains_key("enabled")
                && let Some(enabled) = requested_enabled
            {
                object.insert("enabled".to_owned(), enabled);
            }
            if matches!(
                method,
                "setPluginEnabled" | "setBundleEnabled" | "setVersionExemption"
            ) && matches!(
                object.get("application").and_then(Value::as_str),
                Some("applied" | "restart-required" | "overridden")
            ) && !object.contains_key("warnings")
            {
                object.insert("warnings".to_owned(), json!([]));
            }
        }
        if result
            .as_ref()
            .ok()
            .and_then(|value| value.get("changed"))
            .and_then(Value::as_bool)
            == Some(true)
            && INVENTORY_MUTATIONS.contains(&method)
            && let Err(error) = self.refresh_inventory(picker)
        {
            tracing::warn!("plugin management inventory refresh failed after {method}: {error}");
        }
        result.map_err(|failure| {
            RemoteFailure::with_details(failure.code, failure.message, failure.details)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("dsh-pm-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        root
    }

    fn mutable_row(rows: &Value) -> String {
        rows.as_array()
            .expect("plugin rows")
            .iter()
            .find(|row| {
                row.get("patchId").is_some()
                    && row.get("enabled") == Some(&json!(true))
                    && row.get("entryId") != Some(&json!("include:plugin-manager"))
            })
            .and_then(|row| row.get("entryId"))
            .and_then(Value::as_str)
            .expect("one mutable enabled oracle row")
            .to_owned()
    }

    #[test]
    fn seeding_materializes_the_real_bundle_composition() {
        let root = test_root();
        let profile = root.join("profile");
        let anchor = root.join("installation").join("package.json");
        seed_profile(&profile, &anchor).expect("first seed");
        let installation: Value =
            serde_json::from_str(&std::fs::read_to_string(&anchor).expect("installation manifest"))
                .expect("installation json");
        assert_eq!(
            installation["dependencies"]
                .as_object()
                .expect("deps")
                .len(),
            25,
            "the oracle web installation ships every installation-availability bundle"
        );
        for (bundle, version) in installation["dependencies"].as_object().unwrap() {
            let path = root.join("installation/node_modules").join(bundle).join("package.json");
            let package: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(version, "0.3.0-rc.4", "{bundle}");
            assert_eq!(&package["version"], version, "{bundle}");
        }
        let base_patch = std::fs::read_to_string(
            root.join("installation")
                .join("node_modules/@deepseek-ai/dsh-base/cordis.patch.yml"),
        )
        .expect("base bundle patch");
        assert!(base_patch.contains("tool-bash"));
        assert!(base_patch.contains("plugin-manager"));
        for bundle in ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-sdk-minimal"] {
            let native = dsh_boot_app_boot::units::u093a::embedded_bundle_patches(bundle).unwrap();
            for (file, body) in native {
                let path = root.join("installation/node_modules").join(bundle).join(file);
                assert_eq!(std::fs::read_to_string(path).unwrap(), *body, "{bundle}");
            }
        }
        let web_patch = std::fs::read_to_string(
            root.join("installation")
                .join("node_modules/@deepseek-ai/dsh-web-app/presets/standard.patch.yml"),
        )
        .expect("web preset patch");
        assert!(web_patch.contains("agent-preset"));
        let voice = root.join("installation/node_modules").join(crate::speech::VOICE_INPUT_BUNDLE);
        for (path, content) in VOICE_DETAIL_FILES {
            assert_eq!(std::fs::read_to_string(voice.join(path)).unwrap(), *content);
        }
        seed_profile(&profile, &anchor).expect("second seed");
        assert!(
            std::fs::read_to_string(profile.join("cordis.patch.yml"))
                .expect("profile patch")
                .ends_with("[]\n"),
            "profile patch seeds as the oracle's empty template"
        );
        assert!(
            profile.join("pnpm-workspace.yaml").is_file(),
            "pnpm mutations run in the oracle profile workspace shape"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn seeding_preserves_existing_market_selections() {
        let root = test_root();
        let profile = root.join("profile");
        std::fs::create_dir_all(&profile).expect("profile");
        std::fs::write(
            profile.join("package.json"),
            r#"{
  "name": "dsh-profile-web",
  "private": true,
  "dependencies": {},
  "dsh": {"profile": {"bundles": [
    "@deepseek-ai/dsh-base",
    "@deepseek-ai/dsh-web-app"
  ]}}
}
"#,
        )
        .expect("legacy manifest");
        seed_profile(&profile, &root.join("installation").join("package.json")).expect("seed");
        let manifest: Value = serde_json::from_str(
            &std::fs::read_to_string(profile.join("package.json")).expect("manifest"),
        )
        .expect("manifest json");
        assert_eq!(
            manifest.pointer("/dsh/profile/bundles"),
            Some(&json!(PROFILE_BUNDLES)),
            "an existing profile without the market bundle is not opted in"
        );

        std::fs::write(
            profile.join("package.json"),
            r#"{
  "name": "dsh-profile-web",
  "private": true,
  "dependencies": {},
  "dsh": {"profile": {"bundles": [
    "@deepseek-ai/dsh-base",
    "@deepseek-ai/dsh-web-app",
    "@deepseek-ai/dsh-experimental-plugin-market-bundle"
  ]}}
}
"#,
        )
        .expect("opted-in manifest");
        seed_profile(&profile, &root.join("installation").join("package.json")).expect("reseed");
        let opted_in: Value = serde_json::from_str(
            &std::fs::read_to_string(profile.join("package.json")).expect("manifest"),
        )
        .expect("deselected json");
        assert_eq!(
            opted_in.pointer("/dsh/profile/bundles"),
            Some(&json!([
                "@deepseek-ai/dsh-base",
                "@deepseek-ai/dsh-web-app",
                "@deepseek-ai/dsh-experimental-plugin-market-bundle"
            ])),
            "an existing profile that selects the market bundle is not opted out"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn management_uses_the_given_profile_directory() {
        let root = test_root();
        let profile = root.join("home").join("profiles").join("web");
        let management = compose_plugin_management_in(&root, &profile).expect("compose");
        assert_eq!(management.profile_dir, profile);
        assert!(profile.join("package.json").is_file());
        assert!(!root.join("profile").exists(), "no second managed profile is seeded");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn manager_inventory_is_the_read_surface_inventory() {
        let root = test_root();
        let management = compose_plugin_management(&root).expect("compose");
        let expected = crate::plugin_inventory::list_plugins(
            &root.join("profile"),
            DirectoryPickerInventoryKind::Native,
        )
        .expect("read inventory");
        let actual = management
            .namespace
            .invoke("listPlugins", json!({}))
            .await
            .expect("listPlugins");
        assert_eq!(
            actual, expected,
            "manager rows must be byte-identical to the read surface rows"
        );
        assert_eq!(actual.as_array().expect("rows").len(), 223);
        assert!(
            actual
                .as_array()
                .expect("rows")
                .iter()
                .any(|row| row["entryId"] == json!("include:tool-bash")),
            "real composition rows replace the legacy fourteen-row static seed"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn voice_bundle_toggles_apply_without_a_restart() {
        let root = test_root();
        let management = compose_plugin_management(&root).expect("compose");
        let picker = DirectoryPickerInventoryKind::Native;
        for enabled in [true, false] {
            let result = management
                .invoke(
                    picker,
                    "setBundleEnabled",
                    json!({"name": crate::speech::VOICE_INPUT_BUNDLE, "enabled": enabled}),
                )
                .await
                .expect("bundle change returns a ChangeResult");
            assert_eq!(result["application"], json!("applied"), "{result}");
            assert_eq!(
                crate::plugin_inventory::bundle_enabled(
                    &root.join("profile"),
                    crate::speech::VOICE_INPUT_BUNDLE
                ),
                enabled
            );
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn set_plugin_enabled_round_trips_through_the_shared_inventory() {
        let root = test_root();
        let picker = DirectoryPickerInventoryKind::Native;
        let management = compose_plugin_management(&root).expect("compose");
        let initial = crate::plugin_inventory::list_plugins(&root.join("profile"), picker)
            .expect("initial inventory");
        let entry_id = mutable_row(&initial);
        let result = management
            .invoke(
                picker,
                "setPluginEnabled",
                json!({"id": entry_id, "enabled": false}),
            )
            .await
            .expect("disable returns a ChangeResult");
        assert_eq!(result["changed"], json!(true), "disable commits: {result}");
        assert_eq!(result["application"], json!("restart-required"));
        assert_eq!(result["restartReason"], json!("host-module"));
        assert_eq!(result["stage"], json!("enable"));
        assert_eq!(result["target"], json!(entry_id));
        assert_eq!(result["enabled"], json!(false));
        assert_eq!(result["warnings"], json!([]));

        let after = crate::plugin_inventory::list_plugins(&root.join("profile"), picker)
            .expect("reread inventory");
        let row = after
            .as_array()
            .expect("rows")
            .iter()
            .find(|row| row["entryId"] == json!(entry_id))
            .expect("mutated row");
        assert_eq!(row["enabled"], json!(false));
        assert_eq!(row["fiberPhase"], Value::Null);
        let inventory = crate::plugin_inventory::inventory_snapshot(&root.join("profile"), picker)
            .expect("inventory snapshot");
        let inventory_row = inventory["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|row| row["entryId"] == json!(entry_id))
            .expect("inventory row");
        assert_eq!(inventory_row["enabled"], json!(false));

        let result = management
            .invoke(
                picker,
                "setPluginEnabled",
                json!({"id": entry_id, "enabled": true}),
            )
            .await
            .expect("enable returns a ChangeResult");
        assert_eq!(result["changed"], json!(true), "enable commits: {result}");
        let restored = crate::plugin_inventory::list_plugins(&root.join("profile"), picker)
            .expect("restored inventory");
        let row = restored
            .as_array()
            .expect("rows")
            .iter()
            .find(|row| row["entryId"] == json!(entry_id))
            .expect("restored row");
        assert_eq!(row["enabled"], json!(true));
        assert_eq!(row["fiberPhase"], json!("active"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn bundle_mutations_use_the_same_composition_inventory() {
        let root = test_root();
        let picker = DirectoryPickerInventoryKind::Native;
        let management = compose_plugin_management(&root).expect("compose");
        let bundle = "@deepseek-ai/dsh-experimental-plugin-market-bundle";
        let before = crate::plugin_inventory::inventory_snapshot(&root.join("profile"), picker)
            .expect("before inventory");
        assert_eq!(before["entries"].as_array().expect("entries").len(), 223);

        let enabled = management
            .invoke(
                picker,
                "setBundleEnabled",
                json!({"name": bundle, "enabled": true}),
            )
            .await
            .expect("opt in to market bundle");
        assert_eq!(enabled["changed"], json!(true));
        assert_eq!(enabled["application"], json!("restart-required"));
        assert_eq!(enabled["enabled"], json!(true));

        let management = compose_plugin_management(&root).expect("restart with market enabled");
        let disabled = management
            .invoke(
                picker,
                "setBundleEnabled",
                json!({"name": bundle, "enabled": false}),
            )
            .await
            .expect("disable bundle");
        assert_eq!(disabled["changed"], json!(true));
        assert_eq!(disabled["application"], json!("restart-required"));
        assert_eq!(disabled["enabled"], json!(false));
        let without = crate::plugin_inventory::inventory_snapshot(&root.join("profile"), picker)
            .expect("disabled inventory");
        assert_eq!(
            without["entries"].as_array().expect("entries").len(),
            223,
            "deselecting the real two-row market bundle changes the inventory reads expose"
        );
        let listed = crate::plugin_inventory::list_bundles(&root.join("profile"), picker)
            .expect("read bundle inventory");
        let market = listed
            .as_array()
            .expect("bundles")
            .iter()
            .find(|row| row["name"] == json!(bundle))
            .expect("market bundle");
        assert_eq!(market["enabled"], json!(false));
        assert_eq!(market["availability"], json!("installation"));

        let enabled = management
            .invoke(
                picker,
                "setBundleEnabled",
                json!({"name": bundle, "enabled": true}),
            )
            .await
            .expect("enable bundle");
        assert_eq!(enabled["changed"], json!(true));
        let restored = crate::plugin_inventory::inventory_snapshot(&root.join("profile"), picker)
            .expect("restored inventory");
        assert_eq!(restored["entries"].as_array().expect("entries").len(), 225);

        let remove = management
            .invoke(
                picker,
                "removeBundle",
                json!({"name": "@deepseek-ai/dsh-base"}),
            )
            .await
            .expect("removal refusal is a ChangeResult");
        assert_eq!(remove["application"], json!("failed"));
        assert_eq!(remove["error"]["code"], json!("not-removable"));
        assert_eq!(remove["stage"], json!("remove"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn mutation_failures_use_oracle_change_result_shapes() {
        let root = test_root();
        let picker = DirectoryPickerInventoryKind::Native;
        let management = compose_plugin_management(&root).expect("compose");
        let unknown = management
            .invoke(
                picker,
                "setPluginEnabled",
                json!({"id": "include:definitely-not-real", "enabled": false}),
            )
            .await
            .expect("unknown plugin is a ChangeResult, not a transport failure");
        assert_eq!(unknown["changed"], json!(false));
        assert_eq!(unknown["application"], json!("failed"));
        assert_eq!(unknown["error"]["code"], json!("unknown-plugin"));
        assert_eq!(unknown["target"], json!("include:definitely-not-real"));
        assert_eq!(
            unknown["enabled"],
            json!(false),
            "oracle ChangeResult echoes requested enablement on validation failures"
        );

        let unaddressable = management
            .invoke(
                picker,
                "setPluginEnabled",
                json!({"id": "include", "enabled": false}),
            )
            .await
            .expect("unaddressable row is a ChangeResult");
        assert_eq!(unaddressable["error"]["code"], json!("unaddressable"));

        let rows = crate::plugin_inventory::list_plugins(&root.join("profile"), picker)
            .expect("inventory");
        let protected = rows
            .as_array()
            .expect("rows")
            .iter()
            .find(|row| row["readOnlyReason"] == json!("management-required"))
            .and_then(|row| row["entryId"].as_str())
            .expect("protected row")
            .to_owned();
        let protected_result = management
            .invoke(
                picker,
                "setPluginEnabled",
                json!({"id": protected, "enabled": false}),
            )
            .await
            .expect("protected row is a ChangeResult");
        assert_eq!(
            protected_result["error"]["code"],
            json!("management-required")
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
