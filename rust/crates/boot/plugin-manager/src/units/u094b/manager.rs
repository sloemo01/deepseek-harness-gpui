//! Native profile plugin manager facade.
//!
//! This type owns the same profile files and pnpm operations as the TypeScript
//! manager. Live Cordis loader inventory, HMR application, approval UI, remote
//! events, and the Official bundle catalog are injected integration seams rather
//! than hidden global state; their absence is represented honestly as restart-
//! required/static inventory behavior.

use crate::units::u094a::{approve_builds, record_pending_builds};
use crate::units::u094b::install_spec::{ParsedInstallSpec, dependency_spec, parse_install_spec};
use crate::units::u094b::official_install_target::official_bundle_install_target;
use crate::units::u094c::operations::{
    OperationCancellation, PackageOperationContext, PackageOperationOptions, PackageViewOptions,
    anchor_path_spec, direct_dependencies, read_profile_registry, registry_arguments,
    run_plugin_command, run_profile_pnpm, view_profile_package,
};
use crate::units::u094c::patch::{PluginPatchContext, bundle_patch_rows, write_plugin_enabled};
use crate::units::u094c::registry::{
    RegistryFailureAttribution, attribute_failure, normalize_registry, registry_plan,
};
use crate::units::u094c::types::*;
use crate::units::u094c::versions::{
    VERSION_FIELDS, VERSION_LIST_FIELDS, newer_versions, version_facts,
};
use dsh_boot_app_boot::units::u093a::{
    PATCH_FILENAME, PROFILE_COMPATIBILITY_FILENAME, assert_bundle_platform, bundle_patch_paths,
    compose_entries, evaluate_plugin_compatibility, load_optional_patches,
    read_profile_compatibility, read_profile_manifest, read_profile_version_exemptions,
    resolve_bundle_dir, set_profile_version_exemption, write_profile_bundles,
};
use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, EventPlane};
use dsh_cordis::js_bridge::JsServiceValue;
use dsh_cordis::{Context as CordisContext, Plugin};
use dsh_prelude::async_trait;
use dsh_util_atomic_write::{FileLockOptions, with_file_lock};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const NPMMIRROR_REGISTRY: &str = "https://registry.npmmirror.com";

/// Static metadata for an Official catalog entry, injected by the application
/// because the catalog itself belongs to the official-bundles package.
#[derive(Debug, Clone, PartialEq)]
pub struct OfficialCatalogEntry {
    pub package_name: String,
    pub meta: Option<PluginLocalizedMeta>,
    pub platforms: Option<Value>,
}

/// Immutable manager configuration with the TypeScript defaults already applied.
#[derive(Debug, Clone)]
pub struct PluginManagerConfig {
    pub profile: String,
    pub profile_dir: PathBuf,
    pub install_anchor: PathBuf,
    pub cwd: PathBuf,
    pub home: Option<PathBuf>,
    pub pnpm_command: String,
    pub output_bytes: usize,
    pub lock_wait_ms: u64,
    pub inspect_timeout_ms: u64,
    pub idle_timeout_ms: u64,
    pub fallback_registries: Vec<String>,
    pub registry: RegistryValue,
    pub version_list_limit: usize,
    pub runtime_version: String,
    /// Whether the host HMR service is present. Without it every successful
    /// persistent change is restart-required, matching startup-only profiles.
    pub hmr: bool,
    /// Bundle layers that were running when this process started. Startup-only
    /// removal keeps their package payload available until restart.
    pub started_bundles: Vec<String>,
    pub optional_bundles: BTreeSet<String>,
    pub protected_plugins: BTreeSet<String>,
    pub official_catalog: Vec<OfficialCatalogEntry>,
}

impl PluginManagerConfig {
    pub fn new(profile: impl Into<String>, profile_dir: PathBuf, install_anchor: PathBuf) -> Self {
        Self {
            profile: profile.into(),
            profile_dir,
            install_anchor,
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            home: None,
            pnpm_command: "pnpm".into(),
            output_bytes: 16_384,
            lock_wait_ms: 120_000,
            inspect_timeout_ms: 20_000,
            idle_timeout_ms: 600_000,
            fallback_registries: vec![NPMMIRROR_REGISTRY.into()],
            registry: None,
            version_list_limit: 20,
            runtime_version: dsh_boot_app_boot::units::u093a::dsh_runtime_version(),
            hmr: false,
            started_bundles: Vec::new(),
            optional_bundles: BTreeSet::new(),
            protected_plugins: BTreeSet::new(),
            official_catalog: Vec::new(),
        }
    }
}

struct InstallControl {
    cancellation: OperationCancellation,
    applying: bool,
    result: Arc<Mutex<Option<ChangeResult>>>,
}

/// The profile files an installation may rewrite, as they are now; absent files
/// read as `None`, matching the oracle's `readRestoredFiles`.
fn read_restored_files(dir: &Path) -> Vec<(PathBuf, Option<String>)> {
    ["package.json", "pnpm-lock.yaml"]
        .iter()
        .map(|name| {
            let path = dir.join(name);
            let content = fs::read_to_string(&path).ok();
            (path, content)
        })
        .collect()
}

/// Put the profile files back; pnpm has exited by the time this runs.
/// Downloaded module files may remain, exactly as the oracle documents.
fn restore_restored_files(files: &[(PathBuf, Option<String>)]) {
    for (path, content) in files {
        match content {
            Some(text) => {
                let _ = fs::write(path, text);
            }
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
}

/// The package a spec names without installing it: the parsed registry name, or
/// the manifest name of a local path spec, as the oracle's `specPackageName`.
fn spec_package_name(spec: &str, cwd: &Path) -> Option<String> {
    match parse_install_spec(spec).ok()? {
        ParsedInstallSpec::Registry { name, .. } => Some(name),
        ParsedInstallSpec::Path { .. } => {
            let anchored = anchor_path_spec(spec, cwd);
            let stripped = anchored
                .strip_prefix("file:")
                .or_else(|| anchored.strip_prefix("link:"))
                .unwrap_or(&anchored);
            let manifest_path = PathBuf::from(stripped).join("package.json");
            fs::read_to_string(manifest_path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|value| {
                    value
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
        }
        _ => None,
    }
}

fn leaf_rows(rows: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    fn visit(row: &Value, out: &mut Vec<Value>) {
        out.push(row.clone());
        if row.get("group").and_then(Value::as_bool) == Some(true) {
            if let Some(children) = row.get("config").and_then(Value::as_array) {
                for child in children {
                    visit(child, out);
                }
            }
        }
    }
    for row in rows {
        visit(row, &mut out);
    }
    out
}

/// Native profile plugin manager.
pub struct PluginManager {
    config: PluginManagerConfig,
    events: Arc<dyn PluginManagerEventSink>,
    installs: Arc<Mutex<HashMap<PluginInstallRequestId, InstallControl>>>,
    installed_from: Arc<Mutex<HashMap<String, RegistryValue>>>,
    inventory: Arc<Mutex<Vec<PluginInfo>>>,
    inventory_facade: Option<Arc<dyn PluginInventoryFacade>>,
    hmr: Option<Arc<dyn PluginHmrFacade>>,
}

impl PluginManager {
    pub fn new(config: PluginManagerConfig) -> Self {
        Self {
            config,
            events: Arc::new(NullPluginManagerEvents),
            installs: Arc::new(Mutex::new(HashMap::new())),
            installed_from: Arc::new(Mutex::new(HashMap::new())),
            inventory: Arc::new(Mutex::new(Vec::new())),
            inventory_facade: None,
            hmr: None,
        }
    }

    pub fn config(&self) -> &PluginManagerConfig {
        &self.config
    }

    /// Install the event sink before the service is published. Construction-time
    /// injection keeps event publication free of a hidden global owner.
    pub fn with_events(mut self, events: Arc<dyn PluginManagerEventSink>) -> Self {
        self.events = events;
        self
    }

    /// Read inventory through the host facade on every list call. The fallback
    /// snapshot remains for embedders that genuinely cannot supply live Loader state.
    pub fn with_inventory_facade(mut self, inventory: Arc<dyn PluginInventoryFacade>) -> Self {
        self.inventory_facade = Some(inventory);
        self
    }

    /// Connect the lifecycle owner used after persistent composition changes.
    pub fn with_hmr(mut self, hmr: Arc<dyn PluginHmrFacade>) -> Self {
        self.hmr = Some(hmr);
        self
    }

    pub fn emit_event(&self, event: &'static str, payload: Value) {
        self.events.emit(event, payload);
    }

    fn emit_changed(&self, result: &ChangeResult, reason: PluginChangeReason) {
        if result.changed {
            self.emit_event(
                PLUGIN_MANAGER_CHANGED_EVENT,
                serde_json::json!({"reason": reason}),
            );
        }
    }

    /// Install/update the live inventory snapshot supplied by the host plugin
    /// inventory integration. This is data input, not a mutable authority.
    pub fn set_inventory_snapshot(&self, entries: Vec<PluginInfo>) {
        if let Ok(mut inventory) = self.inventory.lock() {
            *inventory = entries;
        }
    }

    fn operation_context(&self) -> PackageOperationContext {
        PackageOperationContext {
            profile: self.config.profile.clone(),
            dir: Some(self.config.profile_dir.clone()),
            install_anchor: self.config.install_anchor.clone(),
            cwd: self.config.cwd.clone(),
            home: self.config.home.clone(),
        }
    }

    fn operation_options(&self) -> PackageOperationOptions {
        PackageOperationOptions {
            command: Some(self.config.pnpm_command.clone()),
            output_bytes: self.config.output_bytes,
            lock_wait_ms: Some(self.config.lock_wait_ms),
            idle_timeout_ms: Some(self.config.idle_timeout_ms),
            lookup_timeout_ms: Some(self.config.inspect_timeout_ms),
            runtime_version: self.config.runtime_version.clone(),
            ..PackageOperationOptions::default()
        }
    }

    /// Persist one bundle selection change. The caller holds the profile write
    /// lock; validation is the same whether the gesture is direct enablement or
    /// the deselection phase of removal.
    fn persist_bundle_selection(&self, name: &str, enabled: bool) -> Result<bool, ManagementError> {
        let mut manifest = read_profile_manifest("dsh", &self.config.profile_dir)
            .map_err(ManagementError::operation)?;
        let mut bundles = manifest.bundles();
        let present = bundles.iter().position(|bundle| bundle == name);
        if enabled || present.is_none() {
            let package_dir = resolve_bundle_dir(
                "dsh",
                name,
                &self.config.install_anchor,
                &self.config.profile_dir,
            )
            .map_err(ManagementError::operation)?;
            let bundle_manifest =
                read_profile_manifest("dsh", &package_dir).map_err(ManagementError::operation)?;
            if bundle_manifest
                .bundle()
                .and_then(|bundle| bundle.get("patch"))
                .is_none()
            {
                return Err(ManagementError::new(ManagementErrorCode::NotBundle));
            }
        }
        let changed = match (enabled, present) {
            (true, Some(_)) | (false, None) => false,
            (true, None) => {
                bundles.push(name.to_owned());
                true
            }
            (false, Some(index)) => {
                bundles.remove(index);
                true
            }
        };
        if changed {
            manifest = manifest.with_bundles(&bundles);
            write_profile_bundles(&self.config.profile_dir, &manifest, &bundles)
                .map_err(ManagementError::operation)?;
        }
        Ok(changed)
    }

    /// The exact persistent inputs whose before/after comparison defines
    /// `ChangeResult.changed` in the oracle manager.
    fn disk_state(&self) -> Result<String, String> {
        let mut state = String::new();
        for file in [
            "package.json",
            PATCH_FILENAME,
            "pnpm-workspace.yaml",
            PROFILE_COMPATIBILITY_FILENAME,
        ] {
            match fs::read_to_string(self.config.profile_dir.join(file)) {
                Ok(text) => state.push_str(&text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
            state.push('\0');
        }
        Ok(state)
    }

    /// Whether any contributed row still has a live fiber. Inventory entry ids
    /// are Loader-owned and may carry include prefixes, while bundle patches
    /// address the raw row id; compare the final segment as the oracle's
    /// `entry.options.id` projection does.
    fn contributions_in_use(&self, rows: &[BundleRowInfo]) -> bool {
        let inventory = self.inventory_entries();
        rows.iter().any(|row| {
            inventory.iter().any(|entry| {
                entry.fiber_phase.is_some()
                    && entry.module_name == row.module_name
                    && (entry.entry_id == row.row_id
                        || entry.entry_id.rsplit(':').next() == Some(row.row_id.as_str()))
            })
        })
    }

    /// Complete one removal result with the oracle's disk-state changed bit.
    /// Event publication follows the same commit point as the result: no
    /// removal event is synthesized before the persistent operation settles.
    fn finish_remove_result(&self, before: String, mut result: ChangeResult) -> ChangeResult {
        result.changed = self
            .disk_state()
            .map(|after| after != before)
            .unwrap_or(false);
        if result.application != ChangeApplication::RestartRequired {
            result.restart_reason = None;
        }
        self.emit_event(
            PLUGIN_MANAGER_CHANGED_EVENT,
            serde_json::json!({"reason": PluginChangeReason::Remove}),
        );
        result
    }

    fn remove_failure(&self, before: String, name: &str, error: ManagementError) -> ChangeResult {
        let result = self.failed_result(ChangeStage::Remove, name, error);
        self.finish_remove_result(before, result)
    }

    fn success_result(
        &self,
        stage: ChangeStage,
        target: impl Into<String>,
        enabled: Option<bool>,
    ) -> ChangeResult {
        let mut result = ChangeResult::initial(stage, target, self.config.hmr);
        result.changed = true;
        result.enabled = enabled;
        result
    }

    fn failed_result(
        &self,
        stage: ChangeStage,
        target: impl Into<String>,
        error: ManagementError,
    ) -> ChangeResult {
        let mut result = ChangeResult::initial(stage, target, self.config.hmr);
        result.application = ChangeApplication::Failed;
        result.restart_reason = None;
        result.error = Some(error);
        result
    }

    /// Apply the saved composition through the lifecycle owner. Startup-only
    /// profiles still validate the saved composition and truthfully report
    /// `restart-required`; HMR-capable profiles reconcile before the result is
    /// called applied.
    async fn apply_reload(&self, result: &mut ChangeResult, required_ids: &[String]) {
        if let Some(hmr) = &self.hmr {
            match hmr.reconcile_profile(required_ids).await {
                Ok((warnings, restart)) => {
                    if !warnings.is_empty() {
                        result.warnings = Some(warnings);
                    }
                    if let Some(reason) = restart {
                        result.application = ChangeApplication::RestartRequired;
                        result.restart_reason = Some(reason);
                    }
                }
                Err(error) => {
                    result.application = ChangeApplication::Failed;
                    result.restart_reason = None;
                    result.error = Some(ManagementError::operation(error));
                }
            }
        } else if let Err(error) = self.composed_profile_rows() {
            result.application = ChangeApplication::Failed;
            result.restart_reason = None;
            result.error = Some(ManagementError::operation(error));
        }
    }

    async fn locked<T, Fut>(&self, operation: impl FnOnce() -> Fut) -> Result<T, String>
    where
        Fut: std::future::Future<Output = Result<T, String>>,
    {
        with_file_lock(
            self.config.profile_dir.join("package.json"),
            operation,
            FileLockOptions {
                wait_ms: Some(self.config.lock_wait_ms),
            },
        )
        .await
        .map_err(|error| error.to_string())
    }

    /// Read granted exact-version exemptions and non-fatal record warnings.
    pub fn list_version_exemptions(&self) -> Value {
        let compatibility = read_profile_compatibility(&self.config.profile_dir);
        serde_json::json!({
            "runtimeVersion": self.config.runtime_version,
            "exemptions": compatibility.exemptions,
            "warnings": compatibility.warnings,
        })
    }

    /// Grant or revoke one exact plugin/runtime exemption.
    pub async fn set_version_exemption(
        &self,
        package_version: &str,
        runtime_version: &str,
        enabled: bool,
        accept_risk: Option<bool>,
    ) -> Result<ChangeResult, String> {
        let this = self;
        self.locked(|| async {
            if let Err(error) = set_profile_version_exemption(
                &this.config.profile_dir,
                package_version,
                runtime_version,
                enabled,
                accept_risk.unwrap_or(false),
                &this.config.runtime_version,
            ) {
                return Ok(this.failed_result(
                    ChangeStage::Enable,
                    package_version,
                    ManagementError::operation(error),
                ));
            }
            let mut result =
                this.success_result(ChangeStage::Enable, package_version, Some(enabled));
            this.apply_reload(&mut result, &[]).await;
            Ok(result)
        })
        .await
    }

    fn selected_and_dependencies(&self) -> Result<(Vec<String>, BTreeMap<String, String>), String> {
        let manifest = read_profile_manifest("dsh", &self.config.profile_dir)?;
        Ok((manifest.bundles(), direct_dependencies(&manifest)))
    }

    fn profile_patch_context(&self) -> PluginPatchContext {
        PluginPatchContext {
            install_anchor: self.config.install_anchor.clone(),
            dir: self.config.profile_dir.clone(),
            patch_path: self.config.profile_dir.join(PATCH_FILENAME),
        }
    }

    fn composed_profile_rows(&self) -> Result<Vec<Value>, String> {
        let patches = load_optional_patches("dsh", &self.config.profile_dir.join(PATCH_FILENAME))?
            .unwrap_or_default();
        let mut rows: Vec<Value> = bundle_patch_rows(&self.profile_patch_context())?
            .into_iter()
            .flatten()
            .collect();
        rows.extend(patches);
        Ok(leaf_rows(&compose_entries(&[rows])))
    }

    /// Current Loader-projection rows before management patch addressing.
    /// The inventory facade owns freshness; this read keeps no second cache.
    /// Without a host inventory snapshot this returns the injected empty
    /// inventory rather than inventing live module state.
    pub fn inventory_entries(&self) -> Vec<PluginInfo> {
        if let Some(facade) = &self.inventory_facade {
            facade.plugin_inventory()
        } else {
            self.inventory
                .lock()
                .map(|rows| rows.clone())
                .unwrap_or_default()
        }
    }

    /// Read current plugins with oracle management patch addressing.
    pub fn list_plugins(&self) -> Result<Vec<PluginInfo>, String> {
        let rows = self.composed_profile_rows()?;
        let inventory = self.inventory_entries();
        Ok(inventory
            .into_iter()
            .map(|mut entry| {
                let runtime_id = entry
                    .entry_id
                    .rsplit(':')
                    .next()
                    .unwrap_or(entry.entry_id.as_str());
                let candidates: Vec<&Value> = rows
                    .iter()
                    .filter(|row| row.get("id").and_then(Value::as_str) == Some(runtime_id))
                    .collect();
                if self.config.protected_plugins.contains(&entry.module_name) {
                    entry.read_only_reason = Some(ReadOnlyReason::ManagementRequired);
                    entry.patch_id = None;
                } else if candidates.len() != 1
                    || candidates[0].get("name").and_then(Value::as_str)
                        != Some(entry.module_name.as_str())
                {
                    entry.read_only_reason = Some(ReadOnlyReason::Unaddressable);
                    entry.patch_id = None;
                } else {
                    entry.patch_id = candidates[0]
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    entry.read_only_reason = None;
                }
                entry
            })
            .collect())
    }

    fn declared_rows(
        &self,
        package_dir: &Path,
        manifest: &dsh_boot_app_boot::units::u093a::ProfileManifest,
    ) -> Result<Vec<BundleRowInfo>, String> {
        let Some(bundle) = manifest.bundle().cloned() else {
            return Ok(Vec::new());
        };
        let mut overlays = Vec::new();
        for file in bundle_patch_paths(package_dir, &bundle)? {
            if let Some(rows) = load_optional_patches("dsh", &file)? {
                overlays.push(rows);
            }
        }
        let rows = leaf_rows(&compose_entries(&overlays));
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let id = row.get("id").and_then(Value::as_str)?.to_owned();
                let module_name = row
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                (!module_name.is_empty()).then_some(BundleRowInfo {
                    row_id: id,
                    module_name,
                    meta: None,
                    entry_id: None,
                })
            })
            .collect())
    }

    fn bundle_row_ids(&self, name: &str) -> Vec<String> {
        let Ok(package_dir) = resolve_bundle_dir(
            "dsh",
            name,
            &self.config.install_anchor,
            &self.config.profile_dir,
        ) else {
            return Vec::new();
        };
        let Ok(manifest) = read_profile_manifest("dsh", &package_dir) else {
            return Vec::new();
        };
        self.declared_rows(&package_dir, &manifest)
            .map(|rows| rows.into_iter().map(|row| row.row_id).collect())
            .unwrap_or_default()
    }

    /// Read installed, installation-provided, and injected Official catalog bundles.
    pub fn list_bundles(&self) -> Result<Vec<BundleInfo>, String> {
        let manifest = read_profile_manifest("dsh", &self.config.profile_dir)?;
        let selected = manifest.bundles();
        let recorded = direct_dependencies(&manifest);
        let installation: Value = serde_json::from_str(
            &fs::read_to_string(&self.config.install_anchor).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let installation_dependencies = installation
            .get("dependencies")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let catalog: BTreeMap<String, OfficialCatalogEntry> = self
            .config
            .official_catalog
            .iter()
            .map(|entry| (entry.package_name.clone(), entry.clone()))
            .collect();
        let mut names = BTreeSet::new();
        names.extend(selected.iter().cloned());
        names.extend(recorded.keys().cloned());
        names.extend(installation_dependencies.keys().cloned());
        names.extend(catalog.keys().cloned());
        let exemptions = read_profile_version_exemptions(&self.config.profile_dir);
        let mut bundles = Vec::new();
        for name in names {
            let installed = recorded.contains_key(&name);
            let optional = self.config.optional_bundles.contains(&name);
            let enabled = selected.contains(&name);
            let shipped = installation_dependencies.contains_key(&name);
            let offered = catalog.get(&name);
            let official = optional || offered.is_some();
            let owned = installed && !shipped;
            let removable = owned || (enabled && !installed && !shipped);
            let mut error = None;
            let mut install_target = None;
            let mut listed_by_default = None;
            let mut availability = BundleAvailability::Missing;
            let mut version = None;
            let mut description = None;
            let mut rows = Vec::new();
            let mut meta = offered.and_then(|entry| entry.meta.clone());
            if let Some(entry) = offered {
                match official_bundle_install_target(
                    &name,
                    &self.config.install_anchor,
                    &self.config.runtime_version,
                ) {
                    Ok(target) => install_target = Some(target),
                    Err(target_error) => error = Some(ManagementError::operation(target_error)),
                }
                if !installed && !shipped {
                    if let Err(platform) = assert_bundle_platform(
                        entry.platforms.as_ref(),
                        crate::units::u094c::run_tree::node_platform(),
                    ) {
                        error = Some(ManagementError {
                            code: ManagementErrorCode::UnsupportedPlatform,
                            diagnostic: Some(platform),
                            incompatible: None,
                        });
                        listed_by_default = Some(false);
                    }
                }
            }
            let package_dir = resolve_bundle_dir(
                "dsh",
                &name,
                &self.config.install_anchor,
                &self.config.profile_dir,
            )
            .ok();
            if let Some(package_dir) = package_dir.clone() {
                if let Ok(info) = read_profile_manifest("dsh", &package_dir) {
                    availability = if shipped {
                        BundleAvailability::Installation
                    } else {
                        BundleAvailability::Profile
                    };
                    if info.bundle().is_some() {
                        version = info.version.clone();
                        description = info
                            .extra
                            .get("description")
                            .and_then(Value::as_str)
                            .filter(|text| !text.is_empty())
                            .map(str::to_owned);
                        if let Some(listed) = info
                            .bundle()
                            .and_then(|bundle| bundle.get("listedByDefault"))
                            .and_then(Value::as_bool)
                        {
                            listed_by_default = Some(listed);
                        }
                        match evaluate_plugin_compatibility(
                            &serde_json::to_value(&info).unwrap_or(Value::Null),
                            &exemptions,
                            &self.config.runtime_version,
                        ) {
                            Ok(Some(issue)) if !issue.exempted => {
                                error = Some(ManagementError {
                                    code: ManagementErrorCode::IncompatibleVersion,
                                    diagnostic: None,
                                    incompatible: Some(vec![IncompatiblePlugin {
                                        name: issue.name,
                                        version: issue.version,
                                        runtime_version: issue.runtime_version,
                                        requirements: issue.requirements,
                                    }]),
                                });
                            }
                            Ok(_) => {}
                            Err(problem) => error = Some(ManagementError::operation(problem)),
                        }
                        if let Err(platform) = assert_bundle_platform(
                            info.bundle().and_then(|bundle| bundle.get("platforms")),
                            crate::units::u094c::run_tree::node_platform(),
                        ) {
                            error = Some(ManagementError {
                                code: ManagementErrorCode::UnsupportedPlatform,
                                diagnostic: Some(platform),
                                incompatible: None,
                            });
                            listed_by_default = Some(false);
                        }
                        rows = self.declared_rows(&package_dir, &info).unwrap_or_default();
                    } else if enabled || offered.is_some() {
                        error =
                            error.or(Some(ManagementError::new(ManagementErrorCode::NotBundle)));
                    }
                }
            } else if enabled || offered.is_some() {
                error = error.or(Some(ManagementError::new(ManagementErrorCode::NotBundle)));
            }
            if !(enabled || installed || optional || offered.is_some() || shipped) {
                continue;
            }
            let read_only = if rows
                .iter()
                .any(|row| self.config.protected_plugins.contains(&row.module_name))
            {
                Some(ReadOnlyReason::ManagementRequired)
            } else {
                None
            };
            let source = owned.then(|| {
                dependency_spec(
                    &name,
                    &recorded[&name],
                    &self.config.profile_dir,
                    version.as_deref().map(|_| name.as_str()),
                )
            });
            let update = source.as_ref().and_then(|source| {
                parse_install_spec(source).ok().map(|parsed| match parsed {
                    ParsedInstallSpec::Git { .. } => BundleUpdateKind::Git,
                    _ => BundleUpdateKind::Registry,
                })
            });
            bundles.push(BundleInfo {
                name,
                official,
                availability,
                install_target,
                version,
                meta: meta.take(),
                description,
                listed_by_default,
                enabled,
                installed,
                source,
                optional,
                removable: removable && read_only.is_none(),
                update,
                read_only_reason: read_only,
                error,
                rows,
                overrides: Vec::new(),
            });
        }
        Ok(bundles)
    }

    /// Read the configured first registry, fallbacks, and the one pnpm itself resolves.
    pub async fn registries(&self) -> Result<PluginRegistries, String> {
        Ok(PluginRegistries {
            registry: self.config.registry.clone(),
            fallback_registries: self.config.fallback_registries.clone(),
            resolved: read_profile_registry(
                &self.config.profile_dir,
                Some(self.config.pnpm_command.as_str()),
                &[],
                &BTreeMap::new(),
                self.config.inspect_timeout_ms,
            )
            .await?,
        })
    }

    /// Read what a spec names before installing it.
    pub async fn inspect(
        &self,
        spec: &str,
        options: Option<InspectOptions>,
    ) -> PluginSpecInspection {
        let parsed = match parse_install_spec(spec) {
            Ok(parsed) => parsed,
            Err(error) => {
                return PluginSpecInspection::refused(
                    PluginInspectProblem::InvalidSpec,
                    error.reason,
                );
            }
        };
        let Ok((selected, dependencies)) = self.selected_and_dependencies() else {
            return PluginSpecInspection::refused(
                PluginInspectProblem::Unknown,
                "the profile manifest cannot be read",
            );
        };
        let installation_dependencies = fs::read_to_string(&self.config.install_anchor)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| {
                value
                    .get("dependencies")
                    .and_then(Value::as_object)
                    .cloned()
            })
            .unwrap_or_default();
        let known: BTreeSet<String> = selected
            .into_iter()
            .chain(dependencies.keys().cloned())
            .chain(installation_dependencies.keys().cloned())
            .collect();
        let configured = PluginRegistries {
            registry: self.config.registry.clone(),
            fallback_registries: self.config.fallback_registries.clone(),
            resolved: None,
        };
        let requested = options.and_then(|options| options.registry);
        let plan = registry_plan(requested.as_ref(), &configured)
            .unwrap_or_else(|_| vec![configured.registry.clone()]);
        let registry = plan.first().cloned().unwrap_or(None);
        match parsed {
            ParsedInstallSpec::Git { host, .. } => PluginSpecInspection::Accepted {
                kind: InstallSpecKind::Git,
                name: None,
                version: None,
                description: None,
                bundle: None,
                registry,
                host: Some(host),
            },
            ParsedInstallSpec::Tarball { path, host, .. } => {
                if path
                    .as_ref()
                    .is_some_and(|path| !PathBuf::from(path).exists())
                {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotAPackage,
                        "the tarball does not exist",
                    );
                }
                PluginSpecInspection::Accepted {
                    kind: InstallSpecKind::Tarball,
                    name: None,
                    version: None,
                    description: None,
                    bundle: None,
                    registry,
                    host,
                }
            }
            ParsedInstallSpec::Path { path, .. } => {
                if !PathBuf::from(&path).exists() {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotAPackage,
                        "the path does not exist",
                    );
                }
                let text = match fs::read_to_string(PathBuf::from(&path).join("package.json")) {
                    Ok(text) => text,
                    Err(error) => {
                        return PluginSpecInspection::refused(
                            PluginInspectProblem::NotAPackage,
                            format!("no readable package.json at the path: {error}"),
                        );
                    }
                };
                let value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(error) => {
                        return PluginSpecInspection::refused(
                            PluginInspectProblem::NotAPackage,
                            format!("no readable package.json at the path: {error}"),
                        );
                    }
                };
                let name = value.get("name").and_then(Value::as_str).map(str::to_owned);
                let Some(name) = name else {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotAPackage,
                        "the package.json names no package",
                    );
                };
                if known.contains(&name) {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::AlreadyInstalled,
                        format!("{name} is already installed"),
                    );
                }
                let bundle = value.pointer("/dsh/bundle").is_some();
                if !bundle {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotABundle,
                        format!("{name} declares no dsh.bundle"),
                    );
                }
                PluginSpecInspection::Accepted {
                    kind: InstallSpecKind::Path,
                    name: Some(name),
                    version: value
                        .get("version")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    description: value
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    bundle: Some(true),
                    registry,
                    host: None,
                }
            }
            ParsedInstallSpec::Registry { spec, name, .. } => {
                if known.contains(&name) {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::AlreadyInstalled,
                        format!("{name} is already installed"),
                    );
                }
                let fields: Vec<String> = ["name", "version", "description", "dsh"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                let mut attempts = Vec::new();
                for registry in plan.clone() {
                    let answer = view_profile_package(
                        &self.config.profile_dir,
                        &spec,
                        &PackageViewOptions {
                            command: Some(self.config.pnpm_command.clone()),
                            args: vec![],
                            env: BTreeMap::new(),
                            cancellation: None,
                            timeout_ms: self.config.inspect_timeout_ms,
                            registry: Some(registry.clone()),
                            fields: fields.clone(),
                        },
                    )
                    .await;
                    let Ok(answer) = answer else { continue };
                    if answer.exit_code == Some(0) {
                        if let Ok(value) = serde_json::from_str::<Value>(&answer.stdout) {
                            let value = match value {
                                Value::Array(mut rows) => rows.pop().unwrap_or(Value::Null),
                                value => value,
                            };
                            let facts = version_facts(
                                &value,
                                &name,
                                value.get("version").and_then(Value::as_str).unwrap_or(""),
                            );
                            if !facts.bundle {
                                return PluginSpecInspection::Refused {
                                    problem: PluginInspectProblem::NotABundle,
                                    reason: format!("{name} declares no dsh.bundle"),
                                    registries: Some(plan),
                                };
                            }
                            let answer_name = value
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or(&name)
                                .to_owned();
                            let answer_version = value
                                .get("version")
                                .and_then(Value::as_str)
                                .map(str::to_owned);
                            let answer_description = value
                                .get("description")
                                .and_then(Value::as_str)
                                .map(str::to_owned);
                            return PluginSpecInspection::Accepted {
                                kind: InstallSpecKind::Registry,
                                name: Some(answer_name),
                                version: answer_version,
                                description: answer_description,
                                bundle: Some(true),
                                registry,
                                host: None,
                            };
                        }
                    }
                    attempts.push(registry);
                }
                PluginSpecInspection::Refused {
                    problem: PluginInspectProblem::NotFound,
                    reason: format!("no registry names {spec}"),
                    registries: Some(attempts),
                }
            }
        }
    }

    /// Run a persistent bundle/profile enablement change.
    pub async fn set_bundle_enabled(
        &self,
        name: &str,
        enabled: bool,
    ) -> Result<ChangeResult, String> {
        self.locked(|| async {
            let changed = match self.persist_bundle_selection(name, enabled) {
                Ok(changed) => changed,
                Err(error) => {
                    return Ok(self.failed_result(ChangeStage::Enable, name, error));
                }
            };
            let mut result = self.success_result(ChangeStage::Enable, name, Some(enabled));
            result.changed = changed;
            let required = if enabled {
                self.bundle_row_ids(name)
            } else {
                Vec::new()
            };
            self.apply_reload(&mut result, &required).await;
            self.emit_changed(&result, PluginChangeReason::Bundle);
            Ok(result)
        })
        .await
    }

    /// Write one plugin enablement override through the comment-preserving patch editor.
    pub async fn set_plugin_enabled(
        &self,
        entry_id: &str,
        enabled: bool,
    ) -> Result<ChangeResult, String> {
        let inventory = self.list_plugins().unwrap_or_default();
        let Some(entry) = inventory.iter().find(|entry| entry.entry_id == entry_id) else {
            return Ok(self.failed_result(
                ChangeStage::Enable,
                entry_id,
                ManagementError::new(ManagementErrorCode::UnknownPlugin),
            ));
        };
        // Any read-only row refuses the change under its own reason, not only
        // the manager-protecting one, matching the oracle's readOnlyReason throw.
        if let Some(reason) = &entry.read_only_reason {
            let code = match reason {
                ReadOnlyReason::ManagementRequired => ManagementErrorCode::ManagementRequired,
                ReadOnlyReason::Unaddressable => ManagementErrorCode::Unaddressable,
            };
            return Ok(self.failed_result(
                ChangeStage::Enable,
                entry_id,
                ManagementError::new(code),
            ));
        }
        let Some(patch_id) = entry.patch_id.clone() else {
            return Ok(self.failed_result(
                ChangeStage::Enable,
                entry_id,
                ManagementError::new(ManagementErrorCode::Unaddressable),
            ));
        };
        self.locked(|| async {
            match write_plugin_enabled(
                &self.profile_patch_context(),
                &patch_id,
                &entry.module_name,
                enabled,
            )
            .await
            {
                Ok(changed) => {
                    let mut result =
                        self.success_result(ChangeStage::Enable, entry_id, Some(enabled));
                    result.changed = changed;
                    let required: &[String] = if enabled {
                        std::slice::from_ref(&patch_id)
                    } else {
                        &[]
                    };
                    self.apply_reload(&mut result, required).await;
                    // A live entry that does not run at the saved enablement was
                    // overridden by a higher-priority layer, as the oracle reads
                    // back after its reload.
                    if result.application == ChangeApplication::Applied && self.hmr.is_some() {
                        let current = self
                            .list_plugins()
                            .unwrap_or_default()
                            .into_iter()
                            .find(|item| item.entry_id == entry_id);
                        if current.map_or(true, |item| item.enabled != enabled) {
                            result.application = ChangeApplication::Overridden;
                        }
                    }
                    self.emit_changed(&result, PluginChangeReason::Plugin);
                    Ok(result)
                }
                Err(error) => Ok(self.failed_result(
                    ChangeStage::Enable,
                    entry_id,
                    ManagementError::operation(error),
                )),
            }
        })
        .await
    }

    /// Install a bundle through pnpm, including cancellation bookkeeping and result classification.
    pub async fn install_bundle(
        &self,
        spec: &str,
        options: Option<InstallBundleOptions>,
    ) -> Result<ChangeResult, String> {
        let options = options.unwrap_or_default();
        if spec.trim().is_empty() || spec.starts_with('-') || parse_install_spec(spec).is_err() {
            return Ok(self.failed_result(
                ChangeStage::Install,
                spec,
                ManagementError::new(ManagementErrorCode::InvalidSpec),
            ));
        }
        let request_id = options.request_id.clone();
        let cancellation = OperationCancellation::default();
        let result_slot = Arc::new(Mutex::new(None::<ChangeResult>));
        if let Some(id) = &request_id {
            if let Ok(mut installs) = self.installs.lock() {
                installs.insert(
                    id.clone(),
                    InstallControl {
                        cancellation: cancellation.clone(),
                        applying: false,
                        result: result_slot.clone(),
                    },
                );
            }
        }
        let cleanup = request_id.clone();
        let this = self;
        let outcome = async move {
            if let Some(approved) = options.approved_builds.clone() {
                if let Err(error) = approve_builds(&this.config.profile_dir, &approved) {
                    return Ok(this.failed_result(
                        ChangeStage::Install,
                        spec,
                        ManagementError::operation(error),
                    ));
                }
            }
            // The profile files an installation may rewrite, captured before the
            // first run so a failure, a cancellation, or the next registry retry
            // puts them back exactly as the oracle's restoreFiles does.
            let restored_files = read_restored_files(&this.config.profile_dir);
            let before_dependencies = read_profile_manifest("dsh", &this.config.profile_dir)
                .map(|manifest| direct_dependencies(&manifest))
                .unwrap_or_default();
            // With HMR an installed package is removed before another version is
            // installed, so its plugins stop first; a repeated add is refused.
            if this.config.hmr {
                if let Some(known) = spec_package_name(spec, &this.config.cwd) {
                    if before_dependencies.contains_key(&known) {
                        return Ok(this.failed_result(
                            ChangeStage::Install,
                            spec,
                            ManagementError::new(ManagementErrorCode::AlreadyInstalled),
                        ));
                    }
                }
            }
            let mut package_options = this.operation_options();
            package_options.cancellation = Some(cancellation.clone());
            package_options.expected = options.expected.clone();
            let configured = PluginRegistries {
                registry: this.config.registry.clone(),
                fallback_registries: this.config.fallback_registries.clone(),
                resolved: None,
            };
            let plan = registry_plan(options.registry.as_ref(), &configured)
                .unwrap_or_else(|_| vec![this.config.registry.clone()]);
            let plan_len = plan.len();
            let parsed_for_failure = parse_install_spec(spec).ok();
            let mut registries_asked = Vec::new();
            let mut used_registry = None;
            let mut failed_at = None;
            let mut run = None;
            for (index, registry) in plan.into_iter().enumerate() {
                // A stop that landed while the files went back, or before the
                // first run, starts no run with a dead signal.
                if cancellation.is_cancelled() {
                    break;
                }
                if index > 0 {
                    restore_restored_files(&restored_files);
                    if cancellation.is_cancelled() {
                        break;
                    }
                }
                let mut args = vec!["add".into(), anchor_path_spec(spec, &this.config.cwd)];
                if options.save_exact == Some(true) {
                    args.push("--save-exact".into());
                }
                args.extend(registry_arguments(&registry));
                registries_asked.push(registry.clone());
                // Each run announces its own attempt and streams its output as
                // install-log chunks under one job id, as the oracle's runPnpm.
                if let Some(id) = &request_id {
                    this.emit_event(
                        PLUGIN_MANAGER_INSTALL_STATE_EVENT,
                        serde_json::json!({
                            "requestId": id,
                            "phase": "installing",
                            "attempt": {"registry": registry.clone(), "index": index + 1, "total": plan_len},
                        }),
                    );
                }
                let job_id = dsh_prelude::uuid::Uuid::new_v4().simple().to_string();
                let argv: Vec<String> = std::iter::once("pnpm".to_owned())
                    .chain(args.iter().cloned())
                    .collect();
                let log_events = this.events.clone();
                let log_request = request_id.clone();
                let log_job = job_id.clone();
                let log_argv = argv.clone();
                let log_cwd = this.config.profile_dir.display().to_string();
                package_options.on_output = Some(Arc::new(move |text: &str, stream: InstallLogStream| {
                    let mut payload = serde_json::json!({
                        "jobId": log_job,
                        "argv": log_argv,
                        "cwd": log_cwd,
                        "stream": stream,
                        "text": text,
                    });
                    if let Some(id) = &log_request {
                        payload["requestId"] = serde_json::json!(id);
                    }
                    log_events.emit(PLUGIN_MANAGER_INSTALL_LOG_EVENT, payload);
                }));
                let attempt =
                    run_plugin_command(&this.operation_context(), &args, &package_options).await;
                // The last chunk records the exit status the run is read as; a
                // terminated run reports no exit code of its own.
                {
                    let exit_code: Option<Option<i32>> = match &attempt {
                        Ok(package) if cancellation.is_cancelled() => Some(None),
                        Ok(package) => Some(Some(package.exit_code)),
                        Err(_) => Some(None),
                    };
                    let mut payload = serde_json::json!({
                        "jobId": job_id,
                        "argv": argv,
                        "cwd": this.config.profile_dir.display().to_string(),
                        "stream": InstallLogStream::Stdout,
                        "text": "",
                    });
                    if let Some(id) = &request_id {
                        payload["requestId"] = serde_json::json!(id);
                    }
                    if let Some(code) = exit_code {
                        payload["exitCode"] = serde_json::json!(code);
                    }
                    this.emit_event(PLUGIN_MANAGER_INSTALL_LOG_EVENT, payload);
                }
                let attribution = attempt.as_ref().ok().and_then(|package| {
                    package.kind.and_then(|kind| {
                        parsed_for_failure
                            .as_ref()
                            .map(|parsed| attribute_failure(kind, &package.output, parsed))
                    })
                });
                let registry_failed = attribution == Some(RegistryFailureAttribution::Registry);
                let finished = attempt.as_ref().ok().is_some_and(|package| {
                    package.exit_code == 0 && package.timed_out != Some(true)
                        || package.incompatible.is_some()
                        || package.unmet.is_some()
                }) || cancellation.is_cancelled();
                used_registry = Some(registry);
                if !finished {
                    failed_at = match attribution {
                        Some(RegistryFailureAttribution::Registry) => {
                            Some(FailureLocation::Registry)
                        }
                        Some(RegistryFailureAttribution::SpecHost) => {
                            Some(FailureLocation::SpecHost)
                        }
                        _ => None,
                    };
                }
                run = Some(attempt);
                if finished || !registry_failed {
                    break;
                }
            }
            let run = run.unwrap_or_else(|| Err("no registry was asked".into()));
            match run {
                Ok(package) if package.exit_code == 0 && package.timed_out != Some(true) => {
                    let manifest = read_profile_manifest("dsh", &this.config.profile_dir)?;
                    let dependencies = direct_dependencies(&manifest);
                    // The installed package is the one dependency the run added
                    // or rewrote; anything else is an ambiguous installation.
                    let mut installed: Vec<String> = dependencies
                        .keys()
                        .filter(|name| before_dependencies.get(*name) != dependencies.get(*name))
                        .cloned()
                        .collect();
                    // Without HMR a repeated installation can leave the saved
                    // dependency as it was, so the spec's own package counts.
                    if installed.is_empty() {
                        if let Some(local) = spec_package_name(spec, &this.config.cwd) {
                            if dependencies.contains_key(&local) {
                                installed.push(local);
                            }
                        }
                    }
                    if installed.len() != 1 {
                        restore_restored_files(&restored_files);
                        return Ok(this.failed_result(
                            ChangeStage::Install,
                            spec,
                            ManagementError::new(ManagementErrorCode::AmbiguousInstall),
                        ));
                    }
                    let name = installed.into_iter().next().unwrap_or_default();
                    // A package without a bundle patch is not a bundle; the
                    // installation is rejected and the profile files go back.
                    let bundle_dir = resolve_bundle_dir(
                        "dsh",
                        &name,
                        &this.config.install_anchor,
                        &this.config.profile_dir,
                    );
                    let declares_bundle = bundle_dir
                        .as_ref()
                        .ok()
                        .and_then(|dir| read_profile_manifest("dsh", dir).ok())
                        .is_some_and(|manifest| manifest.bundle().is_some());
                    if !declares_bundle {
                        restore_restored_files(&restored_files);
                        return Ok(this.failed_result(
                            ChangeStage::Install,
                            spec,
                            ManagementError::new(ManagementErrorCode::NotBundle),
                        ));
                    }
                    // Activation is the installation's last phase: cancellation
                    // that arrives now is too late, as the oracle reports.
                    if let Some(id) = &request_id {
                        if let Ok(mut installs) = this.installs.lock() {
                            if let Some(control) = installs.get_mut(id) {
                                control.applying = true;
                            }
                        }
                        this.emit_event(
                            PLUGIN_MANAGER_INSTALL_STATE_EVENT,
                            serde_json::json!({"requestId": id, "phase": "applying"}),
                        );
                    }
                    if options.enabled != Some(false) {
                        let selected = this.set_bundle_enabled(&name, true).await?;
                        if selected.application == ChangeApplication::Failed {
                            return Ok(selected);
                        }
                    }
                    let mut result = this.success_result(
                        ChangeStage::Enable,
                        name.clone(),
                        Some(options.enabled != Some(false)),
                    );
                    result.registries = Some(registries_asked.clone());
                    result.package_result = Some(package);
                    result.bundle = Some(name.clone());
                    if let Some(package_dir) = resolve_bundle_dir(
                        "dsh",
                        &name,
                        &this.config.install_anchor,
                        &this.config.profile_dir,
                    )
                    .ok()
                    {
                        if let Ok(manifest) = read_profile_manifest("dsh", &package_dir) {
                            result.version = manifest.version;
                        }
                    }
                    if let Ok(mut installed) = this.installed_from.lock() {
                        installed.insert(name, used_registry.clone().unwrap_or(None));
                    }
                    Ok(result)
                }
                Ok(package) => {
                    let cancelled = cancellation.is_cancelled();
                    // pnpm has exited by now, so the files it rewrote go back as
                    // they were; downloaded module files may remain.
                    restore_restored_files(&restored_files);
                    let mut result = if cancelled {
                        let mut result =
                            ChangeResult::initial(ChangeStage::Install, spec, this.config.hmr);
                        result.application = ChangeApplication::Cancelled;
                        result.restart_reason = None;
                        result
                    } else {
                        let code = match package.unmet {
                            Some(PackageUnmet::NotBundle) => ManagementErrorCode::NotBundle,
                            Some(PackageUnmet::UnexpectedPackage) => {
                                ManagementErrorCode::UnexpectedPackage
                            }
                            None if package.incompatible.is_some() => {
                                ManagementErrorCode::IncompatibleVersion
                            }
                            None => ManagementErrorCode::OperationError,
                        };
                        let mut error = ManagementError::new(code);
                        error.diagnostic = Some(package.output.clone());
                        error.incompatible = package.incompatible.clone();
                        this.failed_result(ChangeStage::Install, spec, error)
                    };
                    result.pending_builds =
                        record_pending_builds(&this.config.profile_dir, &package.output)
                            .ok()
                            .filter(|builds| !builds.is_empty());
                    result.approved_builds = options.approved_builds.clone();
                    result.registries = Some(registries_asked.clone());
                    result.failed_at = failed_at;
                    result.package_result = Some(package);
                    Ok(result)
                }
                Err(error) => {
                    restore_restored_files(&restored_files);
                    Ok(this.failed_result(
                        ChangeStage::Install,
                        spec,
                        ManagementError::operation(error),
                    ))
                }
            }
        }
        .await;
        if let Ok(result) = &outcome {
            if let Ok(mut slot) = result_slot.lock() {
                *slot = Some(result.clone());
            }
        }
        if let Some(id) = cleanup {
            if let Ok(mut installs) = self.installs.lock() {
                installs.remove(&id);
            }
        }
        if let Ok(result) = &outcome {
            self.emit_changed(result, PluginChangeReason::Install);
        }
        outcome
    }

    /// Wait for an active installation this process owns. Completed results are
    /// not retained after the operation is removed from the active map.
    pub async fn wait_for_install(&self, request_id: &str) -> Option<ChangeResult> {
        loop {
            let state = self.installs.lock().ok().and_then(|installs| {
                installs
                    .get(request_id)
                    .map(|control| control.result.lock().ok().and_then(|result| result.clone()))
            });
            match state {
                Some(Some(result)) => return Some(result),
                Some(None) => {
                    dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                None => return None,
            }
        }
    }

    /// Stop an installation this manager owns and wait until its files are
    /// back: `cancelled` once the run exited and the profile files are restored,
    /// `too-late` once the bundle is being applied, `not-running` for any other
    /// id, as the oracle's `cancelInstall` contracts.
    pub async fn cancel_install(&self, request_id: &str) -> PluginInstallCancellation {
        let control = self.installs.lock().ok().and_then(|installs| {
            installs
                .get(request_id)
                .map(|control| (control.cancellation.clone(), control.applying))
        });
        let Some((cancellation, applying)) = control else {
            return PluginInstallCancellation::NotRunning;
        };
        if applying {
            return PluginInstallCancellation::TooLate;
        };
        self.emit_event(
            PLUGIN_MANAGER_INSTALL_STATE_EVENT,
            serde_json::json!({"requestId": request_id, "phase": "cancelling"}),
        );
        cancellation.cancel();
        // The cancellation is only reported once the operation settled: the run
        // exited and the profile files it rewrote are back in place.
        let _ = self.wait_for_install(request_id).await;
        PluginInstallCancellation::Cancelled
    }

    /// Cooperatively stop every process-owned package operation. Activation
    /// teardown calls this before services are removed; operations themselves
    /// retain bounded output and remove their active map entries when they settle.
    pub fn cancel_all_installs(&self) {
        if let Ok(installs) = self.installs.lock() {
            for control in installs.values() {
                control.cancellation.cancel();
            }
        }
    }

    /// Unload, unselect, and remove a profile-owned bundle dependency.
    ///
    /// The oracle orders the resource lifecycle strictly: persistent selection
    /// is removed and the live composition is reconciled first, retained rows
    /// are re-checked before payload deletion, `pnpm remove` then deletes the
    /// dependency payload, and a second reconciliation publishes the generation
    /// whose package routes no longer contain the removed bundle. Both the file
    /// mutation and package command run inside this method's single profile
    /// write lock, so no second manager operation can observe the half-removed
    /// state. No payload bytes, generations, or routes are cached here; HMR and
    /// the Loader remain their owners.
    pub async fn remove_bundle(&self, name: &str) -> Result<ChangeResult, String> {
        self.locked(|| async {
            let before = match self.disk_state() {
                Ok(before) => before,
                Err(error) => {
                    return Ok(self.failed_result(
                        ChangeStage::Remove,
                        name,
                        ManagementError::operation(error),
                    ));
                }
            };
            let bundle = match self.list_bundles() {
                Ok(bundles) => bundles.into_iter().find(|bundle| bundle.name == name),
                Err(error) => {
                    return Ok(self.remove_failure(
                        before,
                        name,
                        ManagementError::operation(error),
                    ));
                }
            };
            let Some(bundle) = bundle else {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::NotRemovable),
                ));
            };
            if !bundle.removable {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::NotRemovable),
                ));
            }

            let contributions = if bundle.error.is_none() {
                bundle.rows.clone()
            } else {
                Vec::new()
            };
            if !self.config.hmr
                && (self
                    .config
                    .started_bundles
                    .iter()
                    .any(|bundle| bundle == name)
                    || self.contributions_in_use(&contributions))
            {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::StopProfile),
                ));
            }

            let mut result = ChangeResult::initial(ChangeStage::Remove, name, self.config.hmr);
            if bundle.enabled {
                if let Err(error) = self.persist_bundle_selection(name, false) {
                    return Ok(self.remove_failure(before, name, error));
                }
                self.apply_reload(&mut result, &[]).await;
                if result.application == ChangeApplication::Failed {
                    return Ok(self.finish_remove_result(before, result));
                }
            }

            // A higher-priority overlay can retain the same row after the
            // bundle layer is gone. Its fiber still owns services and routes,
            // so deleting the package payload would strand the running code.
            if self.contributions_in_use(&contributions) {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::BundleInUse),
                ));
            }
            if !bundle.installed {
                return Ok(self.finish_remove_result(before, result));
            }

            let mut package_options = self.operation_options();
            package_options.activate_new_bundles = Some(false);
            let registry = self
                .installed_from
                .lock()
                .ok()
                .and_then(|installed| installed.get(name).cloned())
                .unwrap_or_else(|| self.config.registry.clone());
            let mut args = vec!["remove".into(), name.to_owned()];
            if let Some(registry) = registry {
                args.push(format!("--config.registry={registry}"));
            }
            match run_profile_pnpm(&self.operation_context(), &args, &package_options).await {
                Ok(package) if package.exit_code == 0 && package.timed_out != Some(true) => {
                    if let Ok(mut installed) = self.installed_from.lock() {
                        installed.remove(name);
                    }
                    result.package_result = Some(package);
                    // Dependency removal changes package resolution even when
                    // no patch row remains. Reconcile again so the successor
                    // generation revokes the removed package routes and the
                    // retired generation can be collected by its owner.
                    self.apply_reload(&mut result, &[]).await;
                    Ok(self.finish_remove_result(before, result))
                }
                Ok(package) => {
                    let mut error = ManagementError::new(ManagementErrorCode::OperationError);
                    error.diagnostic = Some(package.output.clone());
                    result.application = ChangeApplication::Failed;
                    result.restart_reason = None;
                    result.error = Some(error);
                    result.package_result = Some(package);
                    Ok(self.finish_remove_result(before, result))
                }
                Err(error) => {
                    result.application = ChangeApplication::Failed;
                    result.restart_reason = None;
                    result.error = Some(ManagementError::operation(error));
                    Ok(self.finish_remove_result(before, result))
                }
            }
        })
        .await
    }

    /// List newer versions of an installed registry bundle.
    pub async fn list_versions(
        &self,
        name: &str,
        options: Option<ListVersionsOptions>,
    ) -> PluginVersionList {
        let bundles = match self.list_bundles() {
            Ok(bundles) => bundles,
            Err(error) => {
                return PluginVersionList::Refused {
                    problem: VersionListProblem::Unknown,
                    reason: error,
                    attempts: vec![],
                };
            }
        };
        let Some(bundle) = bundles.into_iter().find(|bundle| bundle.name == name) else {
            return PluginVersionList::Refused {
                problem: VersionListProblem::NotUpdatable,
                reason: format!("{name} is not an installed updatable bundle"),
                attempts: vec![],
            };
        };
        if bundle.update == Some(BundleUpdateKind::Git) {
            return PluginVersionList::Refused {
                problem: VersionListProblem::NotUpdatable,
                reason: format!("{name} is installed from Git, which lists no versions"),
                attempts: vec![],
            };
        }
        let Some(installed) = bundle.version else {
            return PluginVersionList::Refused {
                problem: VersionListProblem::NotUpdatable,
                reason: format!("{name} is not installed"),
                attempts: vec![],
            };
        };
        let configured = PluginRegistries {
            registry: self.config.registry.clone(),
            fallback_registries: self.config.fallback_registries.clone(),
            resolved: None,
        };
        let requested = options.and_then(|options| options.registry);
        let plan = registry_plan(requested.as_ref(), &configured)
            .unwrap_or_else(|_| vec![configured.registry.clone()]);
        let mut attempts = Vec::new();
        for registry in plan {
            let answer = view_profile_package(
                &self.config.profile_dir,
                name,
                &PackageViewOptions {
                    command: Some(self.config.pnpm_command.clone()),
                    args: vec![],
                    env: BTreeMap::new(),
                    cancellation: None,
                    timeout_ms: self.config.inspect_timeout_ms,
                    registry: Some(registry.clone()),
                    fields: VERSION_LIST_FIELDS
                        .iter()
                        .map(|field| field.to_string())
                        .collect(),
                },
            )
            .await;
            let Ok(answer) = answer else { continue };
            if answer.exit_code != Some(0) {
                attempts.push(RegistryAttempt {
                    registry,
                    problem: Some(RegistryAttemptProblem::NotFound),
                    reason: Some(answer.stderr),
                });
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(&answer.stdout) else {
                return PluginVersionList::Refused {
                    problem: VersionListProblem::Unknown,
                    reason: "pnpm view answered no package".into(),
                    attempts,
                };
            };
            let newer = match newer_versions(&value, &installed) {
                Ok(newer) => newer,
                Err(reason) => {
                    return PluginVersionList::Refused {
                        problem: VersionListProblem::Unknown,
                        reason,
                        attempts,
                    };
                }
            };
            let total_newer = newer.len();
            let listed: Vec<_> = newer
                .into_iter()
                .take(self.config.version_list_limit)
                .collect();
            let omitted = total_newer.saturating_sub(listed.len());
            let exemptions = read_profile_version_exemptions(&self.config.profile_dir);
            let mut versions = Vec::new();
            for published in &listed {
                let spec = format!("{name}@{}", published.version);
                let detail = view_profile_package(
                    &self.config.profile_dir,
                    &spec,
                    &PackageViewOptions {
                        command: Some(self.config.pnpm_command.clone()),
                        args: vec![],
                        env: BTreeMap::new(),
                        cancellation: None,
                        timeout_ms: self.config.inspect_timeout_ms,
                        registry: Some(registry.clone()),
                        fields: VERSION_FIELDS
                            .iter()
                            .map(|field| field.to_string())
                            .collect(),
                    },
                )
                .await;
                let Ok(detail) = detail else { break };
                let Ok(answer) = serde_json::from_str::<Value>(&detail.stdout) else {
                    break;
                };
                let facts = version_facts(&answer, name, &published.version);
                let incompatible = evaluate_plugin_compatibility(
                    &facts.manifest,
                    &exemptions,
                    &self.config.runtime_version,
                )
                .ok()
                .flatten()
                .filter(|issue| !issue.exempted)
                .map(|issue| IncompatiblePlugin {
                    name: issue.name,
                    version: issue.version,
                    runtime_version: issue.runtime_version,
                    requirements: issue.requirements,
                });
                versions.push(PluginVersion {
                    version: published.version.clone(),
                    published_at: published.published_at.clone(),
                    tags: published.tags.clone(),
                    prerelease: published.prerelease,
                    deprecated: facts.deprecated,
                    bundle: facts.bundle,
                    incompatible,
                });
            }
            return PluginVersionList::Listed {
                installed,
                registry,
                attempts,
                versions,
                omitted,
            };
        }
        PluginVersionList::Refused {
            problem: VersionListProblem::Network,
            reason: format!("no registry could list {name}"),
            attempts,
        }
    }
    /// Replace an installed bundle with a newer version. Registry targets are
    /// checked before installation; Git targets must pin the same repository
    /// directory as the installed copy. HMR-capable hosts remove first so the
    /// old plugins stop, then restore the previous copy on failure.
    pub async fn update_bundle(
        &self,
        name: &str,
        version: &str,
        options: Option<UpdateBundleOptions>,
    ) -> PluginUpdateResult {
        let failed = |step: PluginUpdateResultStep, error: ManagementError, from: String| {
            let mut result = ChangeResult::initial(ChangeStage::Install, name, self.config.hmr);
            result.application = ChangeApplication::Failed;
            result.restart_reason = None;
            result.error = Some(error);
            PluginUpdateResult {
                from,
                to: version.to_owned(),
                step,
                result,
                restore: None,
            }
        };
        let bundles = match self.list_bundles() {
            Ok(bundles) => bundles,
            Err(error) => {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError::operation(error),
                    String::new(),
                );
            }
        };
        let Some(bundle) = bundles.into_iter().find(|bundle| bundle.name == name) else {
            return failed(
                PluginUpdateResultStep::Check,
                ManagementError::new(ManagementErrorCode::InvalidSpec),
                String::new(),
            );
        };
        let from = bundle.version.clone().unwrap_or_default();
        let valid = semver::Version::parse(version).ok();
        let installed = semver::Version::parse(&from).ok();
        if valid.is_none() || installed.is_none() || valid.as_ref() <= installed.as_ref() {
            return failed(
                PluginUpdateResultStep::Check,
                ManagementError {
                    code: ManagementErrorCode::InvalidSpec,
                    diagnostic: Some(format!(
                        "{version} is not a version newer than the installed {from}"
                    )),
                    incompatible: None,
                },
                from,
            );
        }
        let options = options.unwrap_or_default();
        let (spec, save_exact) = if bundle.update == Some(BundleUpdateKind::Git) {
            let origin = bundle
                .source
                .as_deref()
                .and_then(crate::units::u094b::install_spec::pinned_git_origin);
            let pinned = options
                .spec
                .as_deref()
                .and_then(crate::units::u094b::install_spec::pinned_git_origin);
            let Some(spec) = options.spec.clone() else {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError {
                        code: ManagementErrorCode::InvalidSpec,
                        diagnostic: Some(format!(
                            "{name} is installed from Git and updates only to a Git spec pinned to a full commit"
                        )),
                        incompatible: None,
                    },
                    from,
                );
            };
            if pinned.is_none() || origin.as_deref() != pinned.as_deref() {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError {
                        code: ManagementErrorCode::InvalidSpec,
                        diagnostic: Some(format!(
                            "{spec} is not in the repository directory {name} is installed from, {}",
                            origin.unwrap_or_default()
                        )),
                        incompatible: None,
                    },
                    from,
                );
            }
            (spec, false)
        } else {
            if options.spec.is_some() {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError {
                        code: ManagementErrorCode::InvalidSpec,
                        diagnostic: Some(format!(
                            "{name} is installed from a registry and updates only to {name}@{version}"
                        )),
                        incompatible: None,
                    },
                    from,
                );
            }
            (format!("{name}@{version}"), true)
        };
        let install_target = || {
            self.install_bundle(
                &spec,
                Some(InstallBundleOptions {
                    enabled: Some(bundle.enabled),
                    save_exact: Some(save_exact),
                    request_id: options.request_id.clone(),
                    approved_builds: None,
                    registry: options.registry.clone(),
                    expected: Some(ExpectedPackage {
                        name: name.to_owned(),
                        version: version.to_owned(),
                    }),
                }),
            )
        };
        if !self.config.hmr {
            return match install_target().await {
                Ok(result) => PluginUpdateResult {
                    from,
                    to: version.to_owned(),
                    step: PluginUpdateResultStep::Install,
                    result,
                    restore: None,
                },
                Err(error) => failed(
                    PluginUpdateResultStep::Install,
                    ManagementError::operation(error),
                    from,
                ),
            };
        }
        let removal = match self.remove_bundle(name).await {
            Ok(result) => result,
            Err(error) => {
                return failed(
                    PluginUpdateResultStep::Remove,
                    ManagementError::operation(error),
                    from,
                );
            }
        };
        if matches!(
            removal.application,
            ChangeApplication::Failed | ChangeApplication::Cancelled
        ) {
            return PluginUpdateResult {
                from,
                to: version.to_owned(),
                step: PluginUpdateResultStep::Remove,
                result: removal,
                restore: None,
            };
        }
        let result = match install_target().await {
            Ok(result) => result,
            Err(error) => {
                return failed(
                    PluginUpdateResultStep::Install,
                    ManagementError::operation(error),
                    from,
                );
            }
        };
        if !matches!(
            result.application,
            ChangeApplication::Failed | ChangeApplication::Cancelled
        ) {
            return PluginUpdateResult {
                from,
                to: version.to_owned(),
                step: PluginUpdateResultStep::Install,
                result,
                restore: None,
            };
        }
        let previous = bundle
            .source
            .clone()
            .unwrap_or_else(|| format!("{name}@{from}"));
        let restore = self
            .install_bundle(
                &previous,
                Some(InstallBundleOptions {
                    enabled: Some(bundle.enabled),
                    save_exact: Some(save_exact),
                    request_id: None,
                    approved_builds: None,
                    registry: options.registry.clone(),
                    expected: None,
                }),
            )
            .await
            .unwrap_or_else(|error| {
                self.failed_result(
                    ChangeStage::Install,
                    previous.clone(),
                    ManagementError::operation(error),
                )
            });
        PluginUpdateResult {
            from,
            to: version.to_owned(),
            step: PluginUpdateResultStep::Install,
            result,
            restore: Some(Box::new(restore)),
        }
    }

    /// Read a bundle's localized long description. Local locale-specific
    /// markdown wins over README; absent documents report `none`. Network npm
    /// file sources for not-yet-installed catalog entries are integration-owned.
    pub fn read_bundle_detail(&self, name: &str, language: &str) -> Result<BundleDetail, String> {
        let bundles = self.list_bundles()?;
        if !bundles.iter().any(|bundle| bundle.name == name) {
            return Err(format!("No such bundle: {name}"));
        }
        let package_dir = resolve_bundle_dir(
            "dsh",
            name,
            &self.config.install_anchor,
            &self.config.profile_dir,
        )?;
        let locale = language.to_ascii_lowercase();
        let mut candidates = Vec::new();
        if !locale.is_empty() {
            candidates.push((format!("README.{locale}.md"), BundleDetailOrigin::Locale));
            if let Some(short) = locale.split('-').next() {
                if short != locale {
                    candidates.push((format!("README.{short}.md"), BundleDetailOrigin::Locale));
                }
            }
        }
        candidates.push(("README.md".to_owned(), BundleDetailOrigin::Readme));
        for (file, origin) in candidates {
            let path = package_dir.join(&file);
            if let Ok(markdown) = fs::read_to_string(&path) {
                return Ok(BundleDetail::Found {
                    origin,
                    path: path.display().to_string(),
                    markdown,
                });
            }
        }
        Ok(BundleDetail::None)
    }
}

/// Exact forwarded Host event names owned by the plugin manager.
pub const PLUGIN_MANAGER_CHANGED_EVENT: &str = "plugin-manager/changed";
pub const PLUGIN_MANAGER_INSTALL_LOG_EVENT: &str = "plugin-manager/install-log";
pub const PLUGIN_MANAGER_INSTALL_STATE_EVENT: &str = "plugin-manager/install-state";
pub const PLUGIN_MANAGER_UPDATE_STATE_EVENT: &str = "plugin-manager/update-state";
pub const PLUGIN_MANAGER_SERVICE_KEY: &str = "pluginManager";
pub const PROFILE_CONTEXT_SERVICE_KEY: &str = "profileContext";

/// Event publication seam. Implementations are owned by the Cordis remote/event
/// plane; the manager itself keeps no subscriber list and therefore no
/// unbounded subscriber or replay growth.
pub trait PluginManagerEventSink: Send + Sync {
    fn emit(&self, event: &'static str, payload: Value);
}

pub struct NullPluginManagerEvents;

impl PluginManagerEventSink for NullPluginManagerEvents {
    fn emit(&self, _: &'static str, _: Value) {}
}

/// Native event-plane adapter. Payloads are serialized values because the
/// wire allowlist, not this business service, owns their transport typing.
pub struct CordisPluginManagerEvents {
    plane: Arc<EventPlane>,
}

impl CordisPluginManagerEvents {
    pub fn new(plane: Arc<EventPlane>) -> Self {
        Self { plane }
    }
}

impl PluginManagerEventSink for CordisPluginManagerEvents {
    fn emit(&self, event: &'static str, payload: Value) {
        // Listener failures are deliberately non-fatal for the management
        // operation, matching fire-and-forget `ctx.emit` publication. The
        // oracle's variadic `ctx.emit(event, payload)` carries its arguments
        // as one array on the plane, which is the typing the forwarded-event
        // allowlist and every other native emitter share.
        let args = vec![payload];
        let _ = self.plane.event::<Vec<Value>>(event).emit(&args);
    }
}

/// Profile facts the oracle reads from `profileContext`. The composition root
/// owns construction; the manager never rediscoveres a different profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManagerProfileContext {
    pub name: String,
    pub dir: PathBuf,
    pub patch_path: PathBuf,
    pub install_anchor: PathBuf,
    pub started_bundles: Vec<String>,
    pub cwd: PathBuf,
    pub home: PathBuf,
    pub overlay_paths: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_disabled_env: Option<String>,
}

/// Live inventory facade supplied by the host plugin-inventory service. The
/// manager reads a snapshot for every list call rather than retaining a second
/// authority.
pub trait PluginInventoryFacade: Send + Sync {
    fn plugin_inventory(&self) -> Vec<PluginInfo>;
}

/// Loader-backed inventory projection. The Loader service already owns the
/// bounded entry table; this facade translates it at each read and retains no
/// snapshot cache of its own.
struct LoaderPluginInventoryFacade {
    loader: dsh_vendor_loader::units::u101b::LoaderService,
    packages: Option<Arc<dsh_boot_app_boot::units::u093d::PluginPackages>>,
    parent_url: Option<String>,
}

impl PluginInventoryFacade for LoaderPluginInventoryFacade {
    fn plugin_inventory(&self) -> Vec<PluginInfo> {
        let entries = self.loader.entries();
        let disabled_groups = entries
            .iter()
            .filter(|entry| entry.is_tree && entry.disabled)
            .map(|entry| format!("{}:", entry.id))
            .collect::<Vec<_>>();
        entries
            .into_iter()
            .filter(|entry| !entry.is_tree)
            .map(|entry| {
                let group_disabled = disabled_groups
                    .iter()
                    .any(|prefix| entry.id.starts_with(prefix));
                let meta = self
                    .packages
                    .as_ref()
                    .zip(self.parent_url.as_deref())
                    .and_then(|(packages, parent)| packages.meta_of(&entry.name, parent))
                    .and_then(|meta| serde_json::to_value(meta).ok());
                PluginInfo {
                    entry_id: entry.id,
                    module_name: entry.name,
                    meta,
                    enabled: !entry.disabled && !group_disabled,
                    fiber_phase: entry.fiber_live.then_some(PluginFiberPhase::Active),
                    diagnostic: None,
                    patch_id: None,
                    read_only_reason: None,
                }
            })
            .collect()
    }
}

/// HMR facade seam. The concrete native implementation is `dsh_boot_hmr::Hmr`;
/// this narrow interface lets production construction prove presence while test
/// or embedding owners supply the exact runtime they own.
#[async_trait]
pub trait PluginHmrFacade: Send + Sync {
    async fn reconcile_profile(
        &self,
        required: &[String],
    ) -> Result<(Vec<String>, Option<RestartReason>), String>;
}

#[async_trait]
impl PluginHmrFacade for dsh_boot_hmr::units::u100a::Hmr {
    async fn reconcile_profile(
        &self,
        required: &[String],
    ) -> Result<(Vec<String>, Option<RestartReason>), String> {
        let result = dsh_boot_hmr::units::u100a::Hmr::reconcile_profile(self, required)
            .await
            .map_err(|error| error.to_string())?;
        let restart = result
            .restart_reason
            .map(|reason| match reason {
                dsh_boot_hmr::units::u100a::RestartReason::PackageMoved => {
                    RestartReason::PackageMoved
                }
                dsh_boot_hmr::units::u100a::RestartReason::ModuleComparison => {
                    RestartReason::ModuleComparison
                }
            })
            .or_else(|| {
                result.pending.first().map(|pending| match pending.reason {
                    dsh_boot_hmr::units::u100a::PendingReason::HostModule => {
                        RestartReason::HostModule
                    }
                    dsh_boot_hmr::units::u100a::PendingReason::UnmanagedPlugin => {
                        RestartReason::UnmanagedPlugin
                    }
                    dsh_boot_hmr::units::u100a::PendingReason::ModuleComparison => {
                        RestartReason::ModuleComparison
                    }
                })
            });
        Ok((result.warnings, restart))
    }
}

/// Official catalog facade. Entries are value snapshots at construction time;
/// detail payloads stay in their owning files/CDN reads rather than being
/// eagerly copied into the manager.
pub trait OfficialCatalogFacade: Send + Sync {
    fn entries(&self) -> Vec<OfficialCatalogEntry>;
    fn optional_bundles(&self) -> BTreeSet<String>;
    fn protected_plugins(&self) -> BTreeSet<String>;
}

pub struct RustOfficialCatalog;

impl OfficialCatalogFacade for RustOfficialCatalog {
    fn entries(&self) -> Vec<OfficialCatalogEntry> {
        dsh_util_official_bundles::units::u072b::official_on_demand_catalog()
            .into_iter()
            .map(|entry| OfficialCatalogEntry {
                package_name: entry.package_name.to_owned(),
                meta: Some(serde_json::json!({
                    "title": entry.title,
                    "description": entry.description,
                    "icon": entry.icon,
                })),
                platforms: entry
                    .platforms
                    .map(|platforms| serde_json::json!(platforms)),
            })
            .collect()
    }

    fn optional_bundles(&self) -> BTreeSet<String> {
        dsh_util_official_bundles::units::u072b::ON_DEMAND_BUNDLES
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    fn protected_plugins(&self) -> BTreeSet<String> {
        dsh_util_official_bundles::units::u072b::PROTECTED_PLUGINS
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }
}

/// Validated service configuration after oracle defaults are applied.
#[derive(Debug, Clone)]
pub struct PluginManagerServiceConfig {
    pub pnpm_command: String,
    pub output_bytes: usize,
    pub lock_wait_ms: u64,
    pub inspect_timeout_ms: u64,
    pub idle_timeout_ms: u64,
    pub registry: RegistryValue,
    pub fallback_registries: Vec<String>,
    pub version_list_limit: usize,
    pub runtime_version: String,
}

impl Default for PluginManagerServiceConfig {
    fn default() -> Self {
        Self {
            pnpm_command: "pnpm".into(),
            output_bytes: 16_384,
            lock_wait_ms: 120_000,
            inspect_timeout_ms: 20_000,
            idle_timeout_ms: 600_000,
            registry: None,
            fallback_registries: vec![NPMMIRROR_REGISTRY.into()],
            version_list_limit: 20,
            runtime_version: dsh_boot_app_boot::units::u093a::dsh_runtime_version(),
        }
    }
}

impl PluginManagerServiceConfig {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let mut config = Self::default();
        let Some(object) = value.as_object() else {
            if value.is_null() {
                return Ok(config);
            }
            return Err("plugin-manager config must be an object".into());
        };
        fn integer(
            object: &serde_json::Map<String, Value>,
            key: &str,
            target: &mut u64,
            minimum: u64,
        ) -> Result<(), String> {
            if let Some(value) = object.get(key) {
                let number = value
                    .as_u64()
                    .ok_or_else(|| format!("plugin-manager {key} must be an integer"))?;
                if number < minimum {
                    return Err(format!("plugin-manager {key} must be at least {minimum}"));
                }
                *target = number;
            }
            Ok(())
        }
        if let Some(value) = object.get("pnpmCommand") {
            config.pnpm_command = value
                .as_str()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "plugin-manager pnpmCommand must be a non-empty string".to_owned())?
                .to_owned();
        }
        integer(object, "lockWaitMs", &mut config.lock_wait_ms, 0)?;
        integer(
            object,
            "inspectTimeoutMs",
            &mut config.inspect_timeout_ms,
            1_000,
        )?;
        integer(object, "idleTimeoutMs", &mut config.idle_timeout_ms, 1_000)?;
        let mut output = config.output_bytes as u64;
        integer(object, "outputBytes", &mut output, 1)?;
        config.output_bytes = usize::try_from(output)
            .map_err(|_| "plugin-manager outputBytes is too large".to_owned())?;
        let mut versions = config.version_list_limit as u64;
        integer(object, "versionListLimit", &mut versions, 1)?;
        config.version_list_limit = usize::try_from(versions)
            .map_err(|_| "plugin-manager versionListLimit is too large".to_owned())?;
        if let Some(value) = object.get("registry") {
            if value.is_null() {
                config.registry = None;
            } else {
                let url = value
                    .as_str()
                    .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
                    .ok_or_else(|| "plugin-manager registry must be an http(s) URL".to_owned())?;
                config.registry = Some(normalize_registry(url)?);
            }
        }
        if let Some(value) = object.get("fallbackRegistries") {
            let rows = value
                .as_array()
                .ok_or_else(|| "plugin-manager fallbackRegistries must be an array".to_owned())?;
            config.fallback_registries = rows
                .iter()
                .map(|row| {
                    let url = row
                        .as_str()
                        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
                        .ok_or_else(|| {
                            "plugin-manager fallbackRegistries entries must be http(s) URLs"
                                .to_owned()
                        })?;
                    normalize_registry(url)
                })
                .collect::<Result<Vec<_>, String>>()?;
        }
        Ok(config)
    }

    /// Construct the immutable manager config from the authoritative profile
    /// context and facades. No mutable runtime state is copied into the config.
    pub fn manager_config(
        &self,
        profile: &PluginManagerProfileContext,
        hmr: bool,
        catalog: &dyn OfficialCatalogFacade,
    ) -> PluginManagerConfig {
        let mut config = PluginManagerConfig::new(
            profile.name.clone(),
            profile.dir.clone(),
            profile.install_anchor.clone(),
        );
        config.pnpm_command = self.pnpm_command.clone();
        config.output_bytes = self.output_bytes;
        config.lock_wait_ms = self.lock_wait_ms;
        config.inspect_timeout_ms = self.inspect_timeout_ms;
        config.idle_timeout_ms = self.idle_timeout_ms;
        config.registry = self.registry.clone();
        config.fallback_registries = self.fallback_registries.clone();
        config.version_list_limit = self.version_list_limit;
        config.runtime_version = self.runtime_version.clone();
        config.hmr = hmr;
        config.started_bundles = profile.started_bundles.clone();
        config.optional_bundles = catalog.optional_bundles();
        config.protected_plugins = catalog.protected_plugins();
        config.official_catalog = catalog.entries();
        config
    }
}

/// Production Cordis service plugin. It publishes the manager as
/// `pluginManager`, wires the event plane, refreshes inventory from the live
/// facade on every list call through a lightweight adapter, and owns disposal
/// of package-operation state through the manager value itself.
pub struct PluginManagerPlugin {
    config: PluginManagerServiceConfig,
    catalog: Arc<dyn OfficialCatalogFacade>,
}

impl PluginManagerPlugin {
    pub fn new(
        config: PluginManagerServiceConfig,
        catalog: Arc<dyn OfficialCatalogFacade>,
    ) -> Self {
        Self { config, catalog }
    }

    pub fn production(config: PluginManagerServiceConfig) -> Self {
        Self::new(config, Arc::new(RustOfficialCatalog))
    }
}

#[async_trait]
impl Plugin for PluginManagerPlugin {
    fn name(&self) -> &'static str {
        "plugin-manager"
    }

    async fn apply(&self, ctx: &CordisContext) -> dsh_prelude::anyhow::Result<()> {
        let profile = ctx
            .get::<JsServiceValue>(PROFILE_CONTEXT_SERVICE_KEY)
            .ok_or_else(|| {
                dsh_prelude::anyhow::anyhow!("plugin-manager requires the `profileContext` service")
            })?;
        let profile: PluginManagerProfileContext = serde_json::from_value(profile.0.clone())?;
        let hmr =
            ctx.get::<dsh_boot_hmr::units::u100a::Hmr>(dsh_boot_hmr::units::u100a::HMR_SERVICE);
        let events: Arc<dyn PluginManagerEventSink> = ctx
            .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
            .map(|plane| {
                Arc::new(CordisPluginManagerEvents::new(plane)) as Arc<dyn PluginManagerEventSink>
            })
            .unwrap_or_else(|| Arc::new(NullPluginManagerEvents));
        let mut manager = PluginManager::new(self.config.manager_config(
            &profile,
            hmr.is_some(),
            self.catalog.as_ref(),
        ))
        .with_events(events);
        if let Some(hmr) = hmr {
            manager = manager.with_hmr(hmr);
        }
        if let Some(loader) = ctx.get::<dsh_vendor_loader::units::u101b::LoaderService>("loader") {
            let packages =
                ctx.get::<dsh_boot_app_boot::units::u093d::PluginPackages>("pluginPackages");
            let parent_url = url::Url::from_directory_path(&profile.dir)
                .ok()
                .map(|url| url.to_string());
            manager = manager.with_inventory_facade(Arc::new(LoaderPluginInventoryFacade {
                loader: (*loader).clone(),
                packages,
                parent_url,
            }));
        } else if let Some(inventory) = ctx.get::<Arc<dyn PluginInventoryFacade>>("pluginInventory")
        {
            manager = manager.with_inventory_facade(inventory.as_ref().clone());
        }
        let manager = Arc::new(manager);
        ctx.provide(PLUGIN_MANAGER_SERVICE_KEY, manager.clone())?;
        ctx.effect(move || async move {
            manager.cancel_all_installs();
        })?;
        Ok(())
    }
}

/// Structured failure returned by the transport-neutral Remote namespace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginManagerRemoteFailure {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: serde_json::Map<String, Value>,
}

impl PluginManagerRemoteFailure {
    pub fn invalid(method: &str, message: impl Into<String>) -> Self {
        Self {
            code: "plugin-manager/arguments-invalid".into(),
            message: format!("{method}: {}", message.into()),
            details: Default::default(),
        }
    }
    pub fn operation(method: &str, message: impl Into<String>) -> Self {
        Self {
            code: "plugin-manager/operation-error".into(),
            message: format!("{method}: {}", message.into()),
            details: Default::default(),
        }
    }
}

fn arg<'a>(
    args: &'a Value,
    method: &str,
    key: &str,
) -> Result<&'a Value, PluginManagerRemoteFailure> {
    args.get(key)
        .ok_or_else(|| PluginManagerRemoteFailure::invalid(method, format!("missing `{key}`")))
}
fn string_arg(args: &Value, method: &str, key: &str) -> Result<String, PluginManagerRemoteFailure> {
    arg(args, method, key)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            PluginManagerRemoteFailure::invalid(method, format!("`{key}` must be a string"))
        })
}
fn bool_arg(args: &Value, method: &str, key: &str) -> Result<bool, PluginManagerRemoteFailure> {
    arg(args, method, key)?.as_bool().ok_or_else(|| {
        PluginManagerRemoteFailure::invalid(method, format!("`{key}` must be a boolean"))
    })
}
fn optional_object(args: &Value) -> Option<Value> {
    args.get("options")
        .cloned()
        .filter(|value| !value.is_null())
}
fn decode<T: for<'de> Deserialize<'de>>(
    value: Value,
    method: &str,
    key: &str,
) -> Result<T, PluginManagerRemoteFailure> {
    serde_json::from_value(value).map_err(|error| {
        PluginManagerRemoteFailure::invalid(method, format!("invalid `{key}`: {error}"))
    })
}

/// Exact unary Remote namespace of the oracle service. This adapter is transport
/// neutral: Host gateway composition invokes it with the already decoded named
/// argument object, while tests can exercise every method without a web server.
pub struct PluginManagerRemoteNamespace {
    manager: Arc<PluginManager>,
}

impl PluginManagerRemoteNamespace {
    pub const METHODS: [&'static str; 15] = [
        "readBundleDetail",
        "listVersionExemptions",
        "setVersionExemption",
        "listPlugins",
        "listBundles",
        "registries",
        "inspect",
        "listVersions",
        "updateBundle",
        "setPluginEnabled",
        "setBundleEnabled",
        "installBundle",
        "waitForInstall",
        "cancelInstall",
        "removeBundle",
    ];

    pub fn new(manager: Arc<PluginManager>) -> Self {
        Self { manager }
    }

    pub async fn invoke(
        &self,
        method: &str,
        args: Value,
    ) -> Result<Value, PluginManagerRemoteFailure> {
        let manager = self.manager.clone();
        let value = match method {
            "readBundleDetail" => {
                let name = string_arg(&args, method, "name")?;
                let language = string_arg(&args, method, "language")?;
                serde_json::to_value(
                    manager
                        .read_bundle_detail(&name, &language)
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "listVersionExemptions" => manager.list_version_exemptions(),
            "setVersionExemption" => {
                let package = string_arg(&args, method, "packageVersion")?;
                let runtime = string_arg(&args, method, "runtimeVersion")?;
                let enabled = bool_arg(&args, method, "enabled")?;
                let accept = args.get("acceptRisk").and_then(Value::as_bool);
                serde_json::to_value(
                    manager
                        .set_version_exemption(&package, &runtime, enabled, accept)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "listPlugins" => serde_json::to_value(
                manager
                    .list_plugins()
                    .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
            )
            .unwrap_or(Value::Null),
            "listBundles" => serde_json::to_value(
                manager
                    .list_bundles()
                    .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
            )
            .unwrap_or(Value::Null),
            "registries" => serde_json::to_value(
                manager
                    .registries()
                    .await
                    .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
            )
            .unwrap_or(Value::Null),
            "inspect" => {
                let spec = string_arg(&args, method, "spec")?;
                let options = optional_object(&args)
                    .map(|value| decode::<InspectOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(manager.inspect(&spec, options).await).unwrap_or(Value::Null)
            }
            "listVersions" => {
                let name = string_arg(&args, method, "name")?;
                let options = optional_object(&args)
                    .map(|value| decode::<ListVersionsOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(manager.list_versions(&name, options).await)
                    .unwrap_or(Value::Null)
            }
            "updateBundle" => {
                let name = string_arg(&args, method, "name")?;
                let version = string_arg(&args, method, "version")?;
                let options = optional_object(&args)
                    .map(|value| decode::<UpdateBundleOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(manager.update_bundle(&name, &version, options).await)
                    .unwrap_or(Value::Null)
            }
            "setPluginEnabled" => {
                let id = string_arg(&args, method, "id")?;
                let enabled = bool_arg(&args, method, "enabled")?;
                serde_json::to_value(
                    manager
                        .set_plugin_enabled(&id, enabled)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "setBundleEnabled" => {
                let name = string_arg(&args, method, "name")?;
                let enabled = bool_arg(&args, method, "enabled")?;
                serde_json::to_value(
                    manager
                        .set_bundle_enabled(&name, enabled)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "installBundle" => {
                let spec = string_arg(&args, method, "spec")?;
                let options = optional_object(&args)
                    .map(|value| decode::<InstallBundleOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(
                    manager
                        .install_bundle(&spec, options)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "waitForInstall" => {
                let id = string_arg(&args, method, "requestId")?;
                serde_json::to_value(manager.wait_for_install(&id).await).unwrap_or(Value::Null)
            }
            "cancelInstall" => {
                let id = string_arg(&args, method, "requestId")?;
                serde_json::to_value(manager.cancel_install(&id).await).unwrap_or(Value::Null)
            }
            "removeBundle" => {
                let name = string_arg(&args, method, "name")?;
                serde_json::to_value(
                    manager
                        .remove_bundle(&name)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            _ => {
                return Err(PluginManagerRemoteFailure {
                    code: "plugin-manager/method-unavailable".into(),
                    message: format!("no such pluginManager Remote method: {method}"),
                    details: Default::default(),
                });
            }
        };
        Ok(value)
    }
}

/// Startup provider for the oracle's data-only profile service. The launch
/// process owns discovery; this plugin only publishes the frozen facts.
pub struct PluginManagerProfileContextProvider {
    pub context: PluginManagerProfileContext,
}

#[async_trait]
impl Plugin for PluginManagerProfileContextProvider {
    fn name(&self) -> &'static str {
        "plugin-manager-profile-context"
    }

    async fn apply(&self, ctx: &CordisContext) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide(
            PROFILE_CONTEXT_SERVICE_KEY,
            Arc::new(JsServiceValue(serde_json::to_value(&self.context)?)),
        )?;
        Ok(())
    }
}

/// Native Loader factory for `@deepseek-ai/dsh-plugin-manager`.
pub struct PluginManagerNativeFactory {
    required: Vec<String>,
}

impl Default for PluginManagerNativeFactory {
    fn default() -> Self {
        Self {
            required: vec!["profileContext".into()],
        }
    }
}

impl dsh_vendor_loader::units::u101b::NativeFactory for PluginManagerNativeFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> dsh_prelude::anyhow::Result<Arc<dyn Plugin>> {
        let config = PluginManagerServiceConfig::from_value(&config)
            .map_err(|message| dsh_prelude::anyhow::anyhow!(message))?;
        Ok(Arc::new(PluginManagerPlugin::production(config)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PluginManagerConfig) {
        let root = tempfile::tempdir().expect("temporary profile");
        let profile = root.path().join("profile");
        fs::create_dir_all(&profile).expect("profile directory");
        fs::write(
            profile.join("package.json"),
            r#"{"name":"test-profile","dsh":{"profile":{"bundles":[]}}}"#,
        )
        .expect("profile manifest");
        fs::write(
            profile.join(PATCH_FILENAME),
            "- insert:\n  - id: row\n    name: module\n",
        )
        .expect("profile patch");
        let anchor = root.path().join("installation.json");
        fs::write(&anchor, r#"{"name":"installation","dependencies":{}}"#)
            .expect("installation anchor");
        let config = PluginManagerConfig::new("test", profile, anchor);
        (root, config)
    }

    fn write_bundle(root: &tempfile::TempDir, name: &str) {
        let package = root.path().join("node_modules").join(name);
        fs::create_dir_all(&package).expect("bundle directory");
        fs::write(
            package.join("package.json"),
            format!(
                r#"{{"name":"{name}","version":"0.1.0","dsh":{{"bundle":{{"patch":"cordis.yml"}}}}}}"#
            ),
        )
        .expect("bundle manifest");
        fs::write(
            package.join("cordis.yml"),
            "- insert:\n  - id: bundle-row\n    name: bundle-module\n",
        )
        .expect("bundle patch");
    }

    fn write_profile_payload(root: &tempfile::TempDir, name: &str) {
        let source = root.path().join("node_modules").join(name);
        let target = root.path().join("profile").join("node_modules").join(name);
        fs::create_dir_all(&target).expect("profile bundle directory");
        for file in ["package.json", "cordis.yml"] {
            fs::copy(source.join(file), target.join(file)).expect("copy profile bundle payload");
        }
    }

    fn select_bundle(root: &tempfile::TempDir, name: &str, installed: bool) {
        let path = root.path().join("profile").join("package.json");
        let mut manifest: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("profile manifest text"))
                .expect("profile manifest json");
        if installed {
            if manifest.get("dependencies").is_none() {
                manifest["dependencies"] = Value::Object(Default::default());
            }
            manifest["dependencies"][name] = Value::String("0.1.0".into());
        }
        manifest["dsh"]["profile"]["bundles"] = Value::Array(vec![Value::String(name.into())]);
        fs::write(
            path,
            serde_json::to_string(&manifest).expect("profile manifest serialization"),
        )
        .expect("write selected profile manifest");
    }

    #[cfg(unix)]
    fn write_remove_pnpm(root: &tempfile::TempDir) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let script = root.path().join("fake-pnpm");
        let root_literal =
            serde_json::to_string(&root.path().display().to_string()).expect("root path json");
        fs::write(
            &script,
            format!(
                r#"#!/usr/bin/env python3
import json
import os
import shutil
import sys

if len(sys.argv) < 3 or sys.argv[1] != "remove":
    sys.exit(2)
name = sys.argv[2]
with open("package.json", encoding="utf-8") as source:
    manifest = json.load(source)
for section in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies"):
    if isinstance(manifest.get(section), dict):
        manifest[section].pop(name, None)
with open("package.json", "w", encoding="utf-8") as target:
    json.dump(manifest, target)
shutil.rmtree(os.path.join({root_literal}, "profile", "node_modules", name), ignore_errors=True)
print("removed")
"#,
            ),
        )
        .expect("fake pnpm");
        let mut permissions = fs::metadata(&script)
            .expect("fake pnpm metadata")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("fake pnpm executable");
        script
    }

    fn recording_hmr(restart: bool) -> Arc<RecordingHmr> {
        Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart,
        })
    }

    fn plugin_info() -> PluginInfo {
        PluginInfo {
            entry_id: "row".into(),
            module_name: "module".into(),
            meta: None,
            enabled: true,
            fiber_phase: Some(PluginFiberPhase::Active),
            diagnostic: None,
            patch_id: None,
            read_only_reason: None,
        }
    }

    struct DynamicInventory(Mutex<Vec<PluginInfo>>);

    impl PluginInventoryFacade for DynamicInventory {
        fn plugin_inventory(&self) -> Vec<PluginInfo> {
            self.0.lock().expect("inventory").clone()
        }
    }

    struct RecordingHmr {
        calls: Mutex<Vec<Vec<String>>>,
        restart: bool,
        /// The live inventory a real reconcile recomposes; the double mirrors
        /// the saved enablement of the rows it is asked about so a post-reload
        /// read observes the applied composition rather than a stale snapshot.
        inventory: Option<Arc<DynamicInventory>>,
    }

    #[dsh_prelude::async_trait]
    impl PluginHmrFacade for RecordingHmr {
        async fn reconcile_profile(
            &self,
            required: &[String],
        ) -> Result<(Vec<String>, Option<RestartReason>), String> {
            self.calls
                .lock()
                .expect("hmr calls")
                .push(required.to_vec());
            if let Some(inventory) = &self.inventory {
                let mut entries = inventory.0.lock().expect("inventory");
                for entry in entries.iter_mut() {
                    entry.enabled = required.iter().any(|id| id == &entry.entry_id);
                }
            }
            Ok((
                Vec::new(),
                self.restart.then_some(RestartReason::ModuleComparison),
            ))
        }
    }

    #[test]
    fn inventory_facade_is_read_on_every_list() {
        let (_root, config) = fixture();
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![plugin_info()])));
        let manager = PluginManager::new(config).with_inventory_facade(inventory.clone());

        let first = manager.list_plugins().expect("first inventory");
        assert_eq!(first[0].fiber_phase, Some(PluginFiberPhase::Active));
        assert_eq!(first[0].patch_id.as_deref(), Some("row"));

        inventory.0.lock().expect("inventory")[0].fiber_phase = None;
        inventory.0.lock().expect("inventory")[0].enabled = false;
        let second = manager.list_plugins().expect("second inventory");
        assert_eq!(second[0].fiber_phase, None);
        assert!(!second[0].enabled);
    }

    #[dsh_prelude::tokio::test]
    async fn plugin_enablement_reconciles_the_saved_profile_lifecycle() {
        let (_root, mut config) = fixture();
        config.hmr = true;
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![plugin_info()])));
        let hmr = Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart: false,
            inventory: Some(inventory.clone()),
        });
        let manager = PluginManager::new(config)
            .with_inventory_facade(inventory)
            .with_hmr(hmr.clone());

        let disabled = manager
            .set_plugin_enabled("row", false)
            .await
            .expect("disable plugin");
        assert_eq!(disabled.application, ChangeApplication::Applied);
        let enabled = manager
            .set_plugin_enabled("row", true)
            .await
            .expect("enable plugin");
        assert_eq!(enabled.application, ChangeApplication::Applied);
        assert_eq!(
            hmr.calls.lock().expect("hmr calls").as_slice(),
            &[Vec::<String>::new(), vec!["row".to_owned()]]
        );
    }

    #[dsh_prelude::tokio::test]
    async fn unchanged_bundle_enablement_still_reconciles_lifecycle() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        config.hmr = true;
        let hmr = Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart: false,
            inventory: None,
        });
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        manager
            .set_bundle_enabled("extra", true)
            .await
            .expect("enable bundle");
        let repeated = manager
            .set_bundle_enabled("extra", true)
            .await
            .expect("repeat enablement");
        assert!(!repeated.changed);
        assert_eq!(repeated.application, ChangeApplication::Applied);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 2);
    }

    #[dsh_prelude::tokio::test]
    async fn lifecycle_restart_reason_is_not_reported_as_applied() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        config.hmr = true;
        let hmr = Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart: true,
            inventory: None,
        });
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        let result = manager
            .set_bundle_enabled("extra", true)
            .await
            .expect("enable bundle");
        assert_eq!(result.application, ChangeApplication::RestartRequired);
        assert_eq!(result.restart_reason, Some(RestartReason::ModuleComparison));
        assert_eq!(
            hmr.calls.lock().expect("hmr calls").as_slice(),
            &[vec!["bundle-row".to_owned()]]
        );
    }

    #[dsh_prelude::tokio::test]
    async fn removing_a_selected_uninstalled_bundle_only_deselects_it() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        select_bundle(&root, "extra", false);
        config.hmr = true;
        let hmr = recording_hmr(false);
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        let result = manager
            .remove_bundle("extra")
            .await
            .expect("remove selected missing bundle");

        assert_eq!(result.application, ChangeApplication::Applied);
        assert!(result.changed);
        assert!(result.package_result.is_none());
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 1);
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert_eq!(manifest["dsh"]["profile"]["bundles"], Value::Array(vec![]));
        assert!(root.path().join("node_modules").join("extra").exists());
    }

    #[cfg(unix)]
    #[dsh_prelude::tokio::test]
    async fn installed_removal_deletes_payload_and_reconciles_successor_generation() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        select_bundle(&root, "extra", true);
        config.hmr = true;
        config.pnpm_command = write_remove_pnpm(&root).display().to_string();
        let hmr = recording_hmr(false);
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        let result = manager
            .remove_bundle("extra")
            .await
            .expect("remove installed bundle");

        assert_eq!(result.application, ChangeApplication::Applied);
        assert!(result.changed);
        assert_eq!(
            result
                .package_result
                .as_ref()
                .map(|package| package.exit_code),
            Some(0)
        );
        assert!(
            !root
                .path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );
        assert!(
            !root
                .path()
                .join("profile")
                .join("package.json.lock")
                .exists()
        );
        assert!(
            !root
                .path()
                .join("profile")
                .join(".plugin-manager")
                .join("run.json")
                .exists()
        );
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert_eq!(manifest["dsh"]["profile"]["bundles"], Value::Array(vec![]));
        assert!(manifest["dependencies"].get("extra").is_none());
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 2);

        let repeated = manager
            .remove_bundle("extra")
            .await
            .expect("repeat removal result");
        assert_eq!(repeated.application, ChangeApplication::Failed);
        assert_eq!(
            repeated.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::NotRemovable)
        );
        assert!(!repeated.changed);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 2);
    }

    #[cfg(unix)]
    #[dsh_prelude::tokio::test]
    async fn retained_contribution_blocks_payload_removal_without_repeating_state_cleanup() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        select_bundle(&root, "extra", true);
        config.hmr = true;
        config.pnpm_command = write_remove_pnpm(&root).display().to_string();
        let mut live = plugin_info();
        live.entry_id = "include:bundle-row".into();
        live.module_name = "bundle-module".into();
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![live])));
        let hmr = recording_hmr(false);
        let manager = PluginManager::new(config)
            .with_inventory_facade(inventory)
            .with_hmr(hmr.clone());

        let first = manager
            .remove_bundle("extra")
            .await
            .expect("first retained removal result");
        assert_eq!(first.application, ChangeApplication::Failed);
        assert_eq!(
            first.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::BundleInUse)
        );
        assert!(first.changed);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 1);
        assert!(
            root.path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );

        let second = manager
            .remove_bundle("extra")
            .await
            .expect("second retained removal result");
        assert_eq!(second.application, ChangeApplication::Failed);
        assert_eq!(
            second.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::BundleInUse)
        );
        assert!(!second.changed);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 1);
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert!(manifest["dependencies"].get("extra").is_some());
        assert!(
            root.path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );
    }

    #[dsh_prelude::tokio::test]
    async fn startup_profile_refuses_payload_removal_while_started_bundle_needs_it() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        select_bundle(&root, "extra", true);
        config.started_bundles = vec!["extra".into()];
        let manager = PluginManager::new(config);

        let result = manager
            .remove_bundle("extra")
            .await
            .expect("startup removal refusal");

        assert_eq!(result.application, ChangeApplication::Failed);
        assert_eq!(
            result.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::StopProfile)
        );
        assert!(!result.changed);
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert_eq!(
            manifest["dsh"]["profile"]["bundles"],
            Value::Array(vec![Value::String("extra".into())])
        );
        assert!(manifest["dependencies"].get("extra").is_some());
        assert!(
            root.path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );
    }

    /// Oracle-faithful lifecycle end-to-end through a real pnpm installation of
    /// a local `file:` bundle: install lists the bundle, disable/enable toggle
    /// its selection, removal uninstalls it, and the cancellation surface
    /// reports honestly. Ignored by default because it spawns the host pnpm;
    /// run explicitly with `cargo test -p dsh-boot-plugin-manager -- --ignored`.
    #[dsh_prelude::tokio::test]
    #[ignore]
    async fn install_enable_disable_remove_lifecycle_end_to_end() {
        let (root, config) = fixture();
        // A local bundle package the installation links without a registry.
        let bundle_source = root.path().join("source-bundle");
        fs::create_dir_all(&bundle_source).expect("bundle source");
        fs::write(
            bundle_source.join("package.json"),
            r#"{"name":"life-bundle","version":"0.1.0","dsh":{"bundle":{"patch":"cordis.yml"}}}"#,
        )
        .expect("bundle source manifest");
        fs::write(
            bundle_source.join("cordis.yml"),
            "- insert:\n  - id: life-row\n    name: life-module\n",
        )
        .expect("bundle source patch");
        let manager = PluginManager::new(config);

        // An id nothing runs is not-running, before and after the lifecycle.
        assert_eq!(
            manager.cancel_install("missing-request").await,
            PluginInstallCancellation::NotRunning
        );

        let spec = format!("file:{}", bundle_source.display());
        let installed = manager
            .install_bundle(
                &spec,
                Some(InstallBundleOptions {
                    request_id: Some("life-request".into()),
                    ..InstallBundleOptions::default()
                }),
            )
            .await
            .expect("install runs");
        assert_eq!(
            installed.error, None,
            "installation succeeds against the local bundle: {installed:?}"
        );
        assert_eq!(installed.bundle.as_deref(), Some("life-bundle"));
        assert_ne!(installed.application, ChangeApplication::Failed);

        let bundles = manager.list_bundles().expect("list bundles");
        let listed = bundles
            .iter()
            .find(|bundle| bundle.name == "life-bundle")
            .expect("installed bundle is listed");
        assert!(listed.enabled);
        assert!(listed.removable);

        let disabled = manager
            .set_bundle_enabled("life-bundle", false)
            .await
            .expect("disable bundle");
        assert_ne!(disabled.application, ChangeApplication::Failed);
        let enabled = manager
            .set_bundle_enabled("life-bundle", true)
            .await
            .expect("enable bundle");
        assert_ne!(enabled.application, ChangeApplication::Failed);

        let removed = manager
            .remove_bundle("life-bundle")
            .await
            .expect("remove bundle");
        assert_eq!(
            removed.error, None,
            "removal uninstalls the local bundle: {removed:?}"
        );
        let remaining = manager.list_bundles().expect("list bundles after removal");
        assert!(
            !remaining
                .iter()
                .any(|bundle| bundle.name == "life-bundle" && bundle.installed),
            "the removed bundle is no longer installed"
        );
        // Completed results are not retained: the settled request answers null.
        assert_eq!(manager.wait_for_install("life-request").await, None);
        assert_eq!(
            manager.cancel_install("life-request").await,
            PluginInstallCancellation::NotRunning
        );
    }
}
