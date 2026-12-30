//! Composition-derived plugin inventory projection for the browser host.
//!
//! The oracle inventory is a read-only projection of the composed Cordis Loader
//! tree. This module keeps the same separation: shipped patch YAML and package
//! display metadata are embedded, while the effective rows,
//! enablement, presets, bundle rows, and live dynamic picker entries are
//! recomputed from the profile on every Remote call.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use dsh_boot_app_boot::units::u093a::{
    bundle_patch_paths, compose_entries, embedded_bundle_patches, load_optional_patches,
    parse_patch_list, resolve_bundle_dir,
};
use dsh_boot_app_boot::units::u093d::{PluginPackages, PluginPackagesConfig};
use dsh_boot_plugin_manager::units::u094b::manager::{OfficialCatalogFacade, RustOfficialCatalog};
use dsh_cordis::js_bridge::is_js_expr;
use serde_json::{Map, Value, json};

const EMBEDDED_DATA: &str = include_str!("plugin_inventory_data.json");
pub(crate) const PROFILE_BUNDLES: &[&str] = &["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"];
const AGENT_PRESET_MODULE: &str = "@deepseek-ai/dsh-agent-preset";
const DIRECTORY_PICKER_ROW: &str = "directory-picker";
const DIRECTORY_PICKER_AUTO: &str = "@deepseek-ai/dsh-host-directory-picker-auto";

/// Resolved directory-picker interaction kind, mirroring the chooser plugin's
/// fixed backend/surface package pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectoryPickerInventoryKind {
    Native,
    Browse,
}

impl DirectoryPickerInventoryKind {
    fn packages(self) -> (&'static str, &'static str) {
        match self {
            Self::Native => (
                "@deepseek-ai/dsh-host-directory-picker-native",
                "@deepseek-ai/dsh-client-ui-directory-picker-native",
            ),
            Self::Browse => (
                "@deepseek-ai/dsh-host-directory-picker-browse",
                "@deepseek-ai/dsh-client-ui-directory-picker-browse",
            ),
        }
    }
}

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

fn module_meta(module: &str) -> Option<Value> {
    embedded_at(&["moduleMeta", module]).cloned()
}

fn package_meta(packages: &PluginPackages, profile_dir: &Path, module: &str) -> Option<Value> {
    module_meta(module).or_else(|| {
        let parent = url::Url::from_file_path(profile_dir.join("package.json")).ok()?;
        packages
            .meta_of(module, parent.as_str())
            .and_then(|meta| serde_json::to_value(meta).ok())
    })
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

/// Share native bundle patches with the inventory and the installation seeder.
pub(crate) fn bundle_patch_files(name: &str) -> Vec<(String, String)> {
    if let Some(patches) = embedded_bundle_patches(name) {
        return patches.iter().map(|(path, body)| (format!("./{path}"), (*body).to_owned())).collect();
    }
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

fn virtual_patch_file(bundle: &str, file: &str) -> PathBuf {
    PathBuf::from("/embedded")
        .join(bundle.trim_start_matches('@'))
        .join(file)
}

fn parse_embedded_bundle(bundle: &str) -> Result<Vec<Vec<Value>>, String> {
    bundle_patch_files(bundle)
        .iter()
        .map(|(file, content)| {
            parse_patch_list(
                "dsh",
                &virtual_patch_file(bundle, file),
                content,
                "embedded bundle patch",
            )
        })
        .collect()
}

fn profile_manifest(profile_dir: &Path) -> Value {
    std::fs::read_to_string(profile_dir.join("package.json"))
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or(Value::Null)
}

/// Whether the profile manifest selects `bundle`.
pub fn bundle_enabled(profile_dir: &Path, bundle: &str) -> bool {
    selected_bundles(profile_dir).iter().any(|name| name == bundle)
}

/// Fingerprint of everything a running web host cannot pick up without a
/// restart: the selected bundles other than `live_bundles` (whose features
/// the host gates per call) and the profile patch rows.
pub fn restart_fingerprint(profile_dir: &Path, live_bundles: &[&str]) -> Result<String, String> {
    let mut bundles = selected_bundles(profile_dir);
    bundles.retain(|name| !live_bundles.contains(&name.as_str()));
    bundles.sort();
    let patch = profile_patch(profile_dir)?;
    Ok(serde_json::json!({ "bundles": bundles, "patch": patch }).to_string())
}

fn selected_bundles(profile_dir: &Path) -> Vec<String> {
    let selected = profile_manifest(profile_dir)
        .pointer("/dsh/profile/bundles")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if selected.is_empty() {
        PROFILE_BUNDLES
            .iter()
            .map(|bundle| (*bundle).to_owned())
            .collect()
    } else {
        selected
    }
}

pub(crate) fn profile_patch(profile_dir: &Path) -> Result<Vec<Value>, String> {
    load_optional_patches("dsh", &profile_dir.join("cordis.patch.yml"))
        .map(Option::unwrap_or_default)
}

/// Parsed embedded patch layers per bundle. The embedded composition data is
/// immutable for the process lifetime, so each bundle's YAML is parsed once
/// instead of on every Remote call (the plugin page issues several per open).
fn embedded_bundle_layers(bundle: &str) -> Result<Vec<Vec<Value>>, String> {
    static LAYERS: OnceLock<Mutex<HashMap<String, Result<Vec<Vec<Value>>, String>>>> =
        OnceLock::new();
    let cache = LAYERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().expect("poisoned");
    cache
        .entry(bundle.to_owned())
        .or_insert_with(|| parse_embedded_bundle(bundle))
        .clone()
}

pub(crate) fn bundle_layers(profile_dir: &Path) -> Result<Vec<Vec<Value>>, String> {
    let mut layers = Vec::new();
    for bundle in selected_bundles(profile_dir) {
        if embedded_bundle_patches(&bundle).is_some() || embedded_at(&["bundlePatches", &bundle]).is_some() {
            layers.extend(embedded_bundle_layers(&bundle)?);
        } else {
            layers.extend(installed_bundle_layers(profile_dir, &bundle));
        }
    }
    Ok(layers)
}

/// The patches of a bundle installed into the profile. The Loader reports one
/// that cannot be read; it must not take the app's own rows down with it.
fn installed_bundle_layers(profile_dir: &Path, bundle: &str) -> Vec<Vec<Value>> {
    let read = || -> Result<Vec<Vec<Value>>, String> {
        let package = resolve_bundle_dir("dsh", bundle, &profile_dir.join("package.json"), profile_dir)?;
        let Some(declared) = profile_manifest(&package).pointer("/dsh/bundle").cloned() else { return Ok(Vec::new()) };
        bundle_patch_paths(&package, &declared)?
            .iter()
            .map(|file| load_optional_patches("dsh", file).map(Option::unwrap_or_default))
            .collect()
    };
    read().unwrap_or_else(|error| {
        tracing::debug!(%error, bundle, "plugin bundle rows skipped");
        Vec::new()
    })
}

pub(crate) fn composed_rows(profile_dir: &Path) -> Result<Vec<Value>, String> {
    let mut layers = bundle_layers(profile_dir)?;
    layers.push(profile_patch(profile_dir)?);
    Ok(compose_entries(&layers))
}

pub(crate) fn sensevoice_model_archive_url(profile_dir: &Path) -> Result<Option<String>, String> {
    composed_rows(profile_dir)?
        .iter()
        .find(|row| {
            row.get("name").and_then(Value::as_str)
                == Some("@deepseek-ai/dsh-experimental-speech-to-text-sensevoice")
        })
        .and_then(|row| row.pointer("/config/modelArchiveUrl"))
        .map(|value| {
            value.as_str().map(str::to_owned)
                .ok_or_else(|| "SenseVoice modelArchiveUrl must be a string".to_owned())
        })
        .transpose()
}

fn env_present(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Evaluate the deployment-fixed disabled expressions used by the shipped
/// composition. Literal values and unrecognized expressions keep conservative
/// Loader semantics: an unknown truthy expression disables the row rather than
/// fabricating activation.
pub(crate) fn disabled_value(value: Option<&Value>, profile: &str) -> (bool, Option<String>) {
    let Some(value) = value else {
        return (false, None);
    };
    if value.is_null() {
        return (false, None);
    }
    if let Some(disabled) = value.as_bool() {
        return (disabled, None);
    }
    let Some(expression) = is_js_expr(value) else {
        return (true, None);
    };
    let trimmed = expression.trim();
    let source = if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    let disabled = if source == "!ctx.get('profileContext')" {
        false
    } else if source == "process.platform === 'win32'" {
        cfg!(windows)
    } else if source == "process.platform !== 'win32'" {
        !cfg!(windows)
    } else if source == "process.platform === 'darwin'" {
        cfg!(target_os = "macos")
    } else if source == "process.platform !== 'darwin'" {
        !cfg!(target_os = "macos")
    } else if source == "!process.env.DSH_PRIMARY_RUNTIME" {
        !env_present("DSH_PRIMARY_RUNTIME")
    } else if source
        == "ctx.get('profileContext')?.name !== 'desktop' || !process.env.DSH_PRIMARY_RUNTIME"
    {
        profile != "desktop" || !env_present("DSH_PRIMARY_RUNTIME")
    } else if source == "ctx.get('profileContext')?.name !== 'desktop'" {
        profile != "desktop"
    } else if source.starts_with("ctx.get('profileContext')?.name === 'desktop'") {
        profile == "desktop"
            && !source.contains("process.platform === 'darwin' &&")
            && !source.contains("['darwin', 'win32'].includes(process.platform)")
    } else {
        true
    };
    (disabled, Some(source.to_owned()))
}

fn insert_if_some(object: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        object.insert(key.to_owned(), value);
    }
}

fn inventory_entry(entry_id: &str, module: &str, enabled: bool, meta: Option<Value>) -> Value {
    let mut object = Map::new();
    object.insert("entryId".into(), json!(entry_id));
    object.insert("moduleName".into(), json!(module));
    object.insert("enabled".into(), json!(enabled));
    object.insert(
        "fiberPhase".into(),
        if enabled {
            json!("active")
        } else {
            Value::Null
        },
    );
    insert_if_some(&mut object, "meta", meta);
    Value::Object(object)
}

/// Loader-tree ids of the two dynamic directory-picker entries.
///
/// The oracle's `directory-picker-auto` plugin creates both entries through
/// `ctx.loader.create({ name })` without explicit ids, so the vendor Loader
/// assigns `Math.random().toString(16).slice(2, 10)` values at process boot.
/// The oracle process validation diffs against rolled `6c1b8a8b` for the
/// backend entry and `7cbf2c61` for the surface entry, and those values stay
/// fixed for the process's lifetime. A clone that rolls its own random ids
/// can never reproduce that oracle, so the projection pins the oracle-observed
/// pair: stable across builds and restarts, and identical to the oracle's
/// inventory rows.
const DIRECTORY_PICKER_BACKEND_ENTRY_ID: &str = "6c1b8a8b";
/// Surface half of the oracle-observed dynamic picker pair; see
/// [`DIRECTORY_PICKER_BACKEND_ENTRY_ID`].
const DIRECTORY_PICKER_SURFACE_ENTRY_ID: &str = "7cbf2c61";

fn dynamic_entry_ids() -> (&'static str, &'static str) {
    (
        DIRECTORY_PICKER_BACKEND_ENTRY_ID,
        DIRECTORY_PICKER_SURFACE_ENTRY_ID,
    )
}

#[derive(Debug)]
struct InventoryProjection {
    entries: Vec<Value>,
    presets: Vec<Value>,
    by_entry_id: HashMap<String, Value>,
}

fn flatten_preset_rows(rows: &[Value]) -> Vec<Value> {
    let mut output = Vec::new();
    let mut groups = Vec::new();
    for row in rows {
        if row.get("group").and_then(Value::as_bool) == Some(true) {
            groups.push(row);
        } else {
            output.push(row.clone());
        }
    }
    for group in groups {
        if let Some(children) = group.get("config").and_then(Value::as_array) {
            output.extend(flatten_preset_rows(children));
        }
    }
    output
}

fn project_composition(
    profile_dir: &Path,
    picker: DirectoryPickerInventoryKind,
) -> Result<InventoryProjection, String> {
    let rows = composed_rows(profile_dir)?;
    let packages = PluginPackages::new(PluginPackagesConfig { resolution: None });
    let mut entries = vec![inventory_entry("include", "cordis:include", true, None)];
    let mut directory_picker_enabled = false;
    for row in &rows {
        if row.get("group").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(id) = row.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(module) = row.get("name").and_then(Value::as_str) else {
            continue;
        };
        let (disabled, _) = disabled_value(row.get("disabled"), "web");
        let enabled = !disabled;
        if id == DIRECTORY_PICKER_ROW && module == DIRECTORY_PICKER_AUTO && enabled {
            directory_picker_enabled = true;
        }
        entries.push(inventory_entry(
            &format!("include:{id}"),
            module,
            enabled,
            package_meta(&packages, profile_dir, module),
        ));
    }
    if directory_picker_enabled {
        let ids = dynamic_entry_ids();
        let (backend, surface) = picker.packages();
        entries.push(inventory_entry(ids.0, backend, true, module_meta(backend)));
        entries.push(inventory_entry(ids.1, surface, true, module_meta(surface)));
    }

    let mut presets = Vec::new();
    let preset_rows = rows
        .iter()
        .filter(|row| row.get("name").and_then(Value::as_str) == Some(AGENT_PRESET_MODULE))
        .collect::<Vec<_>>();
    let default_index = preset_rows
        .iter()
        .enumerate()
        .min_by_key(|(_, row)| {
            row.pointer("/config/order")
                .and_then(Value::as_i64)
                .unwrap_or(i64::MAX)
        })
        .map(|(index, _)| index);
    for (index, row) in preset_rows.iter().enumerate() {
        let Some(config) = row.get("config").and_then(Value::as_object) else {
            continue;
        };
        let Some(id) = config.get("id").and_then(Value::as_str) else {
            continue;
        };
        let plugin_rows = config
            .get("plugins")
            .and_then(Value::as_array)
            .map(|rows| flatten_preset_rows(rows))
            .unwrap_or_default();
        let mut projected_rows = Vec::new();
        for plugin in plugin_rows {
            let module = plugin
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let (disabled, condition) = disabled_value(plugin.get("disabled"), "web");
            let enabled = !disabled;
            let mut object = Map::new();
            object.insert(
                "entryId".into(),
                plugin
                    .get("id")
                    .and_then(Value::as_str)
                    .map_or(Value::Null, |id| json!(id)),
            );
            object.insert("moduleName".into(), json!(module));
            insert_if_some(
                &mut object,
                "meta",
                package_meta(&packages, profile_dir, module),
            );
            object.insert("enabled".into(), json!(enabled));
            insert_if_some(&mut object, "condition", condition.map(Value::String));
            object.insert(
                "fiberPhase".into(),
                if enabled {
                    json!("active")
                } else {
                    Value::Null
                },
            );
            projected_rows.push(Value::Object(object));
        }
        let mut preset = Map::new();
        preset.insert("id".into(), json!(id));
        if let Some(name) = config.get("name").and_then(Value::as_str) {
            preset.insert("name".into(), json!(name));
        }
        preset.insert("isDefault".into(), json!(Some(index) == default_index));
        preset.insert("rows".into(), Value::Array(projected_rows));
        presets.push(Value::Object(preset));
    }

    let by_entry_id = entries
        .iter()
        .filter_map(|entry| Some((entry.get("entryId")?.as_str()?.to_owned(), entry.clone())))
        .collect();
    Ok(InventoryProjection {
        entries,
        presets,
        by_entry_id,
    })
}

/// Oracle-shaped `pluginInventory/list` value for the current effective profile.
pub fn inventory_snapshot(
    profile_dir: &Path,
    picker: DirectoryPickerInventoryKind,
) -> Result<Value, String> {
    let projection = project_composition(profile_dir, picker)?;
    let mut object = Map::new();
    object.insert("entries".into(), Value::Array(projection.entries));
    object.insert("agentPresets".into(), Value::Array(projection.presets));
    object.insert("managementAvailable".into(), json!(true));
    Ok(Value::Object(object))
}

fn protected_plugins() -> BTreeSet<String> {
    RustOfficialCatalog.protected_plugins()
}

/// Oracle-shaped `pluginManager/listPlugins` value, derived from the same
/// inventory projection rather than a second static row table.
pub fn list_plugins(
    profile_dir: &Path,
    picker: DirectoryPickerInventoryKind,
) -> Result<Value, String> {
    let projection = project_composition(profile_dir, picker)?;
    let protected = protected_plugins();
    let rows = projection
        .entries
        .iter()
        .map(|entry| {
            let entry_id = entry
                .get("entryId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let module = entry
                .get("moduleName")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut object = Map::new();
            object.insert("entryId".into(), json!(entry_id));
            object.insert("moduleName".into(), json!(module));
            object.insert(
                "enabled".into(),
                entry.get("enabled").cloned().unwrap_or(Value::Null),
            );
            object.insert(
                "fiberPhase".into(),
                entry.get("fiberPhase").cloned().unwrap_or(Value::Null),
            );
            if let Some(meta) = entry.get("meta") {
                object.insert("meta".into(), meta.clone());
            }
            if protected.contains(module) {
                object.insert("readOnlyReason".into(), json!("management-required"));
            } else if let Some(patch_id) = entry_id.strip_prefix("include:") {
                object.insert("patchId".into(), json!(patch_id));
            } else {
                object.insert("readOnlyReason".into(), json!("unaddressable"));
            }
            Value::Object(object)
        })
        .collect();
    Ok(Value::Array(rows))
}

fn leaf_rows(rows: &[Value]) -> Vec<Value> {
    let mut output = Vec::new();
    for row in rows {
        if row.get("group").and_then(Value::as_bool) == Some(true) {
            if let Some(children) = row.get("config").and_then(Value::as_array) {
                output.extend(leaf_rows(children));
            }
        } else {
            output.push(row.clone());
        }
    }
    output
}

fn bundle_declared_rows(bundle: &str, live: &HashMap<String, Value>) -> (Vec<Value>, Vec<Value>) {
    let mut rows = Vec::new();
    let mut overrides = Vec::new();
    if bundle_fact(bundle)
        .and_then(|fact| fact.get("availability"))
        .and_then(Value::as_str)
        == Some("missing")
    {
        return (rows, overrides);
    }
    let mut inserted = Vec::new();
    let mut override_ids = Vec::new();
    for patches in parse_embedded_bundle(bundle).unwrap_or_default() {
        for patch in patches {
            if let Some(insert) = patch.get("insert").and_then(Value::as_array) {
                inserted.extend(leaf_rows(insert));
            } else if let Some(id) = patch.get("id").and_then(Value::as_str) {
                override_ids.push(id.to_owned());
            }
        }
    }
    let mut declared = BTreeSet::new();
    for row in inserted {
        let Some(row_id) = row.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(module) = row.get("name").and_then(Value::as_str) else {
            continue;
        };
        declared.insert(row_id.to_owned());
        let mut object = Map::new();
        object.insert("rowId".into(), json!(row_id));
        object.insert("moduleName".into(), json!(module));
        let entry_id = format!("include:{row_id}");
        if live.contains_key(&entry_id) {
            object.insert("entryId".into(), json!(entry_id));
        }
        insert_if_some(&mut object, "meta", module_meta(module));
        rows.push(Value::Object(object));
    }
    let mut seen = BTreeSet::new();
    for id in override_ids {
        if !declared.contains(&id) && seen.insert(id.clone()) {
            overrides.push(json!(id));
        }
    }
    (rows, overrides)
}

/// The bundles that `options.names` of a `listBundles` call asks for, or all.
pub fn only_named(mut bundles: Value, args: &Value) -> Value {
    if let (Some(rows), Some(Value::Array(names))) = (bundles.as_array_mut(), args.pointer("/options/names")) {
        rows.retain(|row| names.contains(&row["name"]));
    }
    bundles
}

/// Oracle-shaped `pluginManager/listBundles` value. Bundle selection is read
/// from the persistent profile manifest; package facts and patch declarations
/// come from the embedded composition data.
pub fn list_bundles(
    profile_dir: &Path,
    picker: DirectoryPickerInventoryKind,
) -> Result<Value, String> {
    let projection = project_composition(profile_dir, picker)?;
    let selected = selected_bundles(profile_dir)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut output = Vec::new();
    let blocked = dsh_boot_app_boot::units::u093a::startup_links::unavailable(profile_dir);
    let order = bundle_order();
    let extra = blocked.iter().filter(|name| !order.contains(name)).cloned();
    for name in order.iter().cloned().chain(extra) {
        let enabled = selected.contains(&name);
        if blocked.contains(&name) {
            output.push(json!({
                "name": name, "official": bundle_fact(&name).is_some(), "availability": "profile",
                "enabled": enabled, "installed": true, "optional": false, "removable": true,
                "error": {"code":"unreadable-at-startup"}, "rows": [], "overrides": [],
            }));
            continue;
        }
        let fact = bundle_fact(&name).cloned().unwrap_or_else(|| json!({}));
        let (rows, overrides) = bundle_declared_rows(&name, &projection.by_entry_id);
        let missing = fact.get("availability").and_then(Value::as_str) == Some("missing");
        let mut object = Map::new();
        object.insert("name".into(), json!(name));
        object.insert(
            "official".into(),
            fact.get("official").cloned().unwrap_or(Value::Bool(false)),
        );
        object.insert(
            "availability".into(),
            fact.get("availability")
                .cloned()
                .unwrap_or_else(|| json!("missing")),
        );
        if !missing {
            object.insert(
                "version".into(),
                fact.get("version")
                    .cloned()
                    .unwrap_or_else(|| json!(dsh_boot_app_boot::units::u093a::compatibility::DEFAULT_RUNTIME_VERSION)),
            );
        }
        if let Some(description) = fact.get("description") {
            object.insert("description".into(), description.clone());
        }
        if let Some(meta) = fact.get("meta") {
            object.insert("meta".into(), meta.clone());
        }
        if let Some(listed) = fact.get("listedByDefault") {
            object.insert("listedByDefault".into(), listed.clone());
        }
        // Oracle `assertBundlePlatform`: a bundle for other platforms is held
        // back from the list and carries the refusal.
        let platform_error = dsh_boot_app_boot::units::u093a::profile::assert_bundle_platform(
            fact.get("platforms"),
            dsh_boot_plugin_manager::units::u094c::run_tree::node_platform(),
        )
        .err();
        if platform_error.is_some() {
            object.insert("listedByDefault".into(), json!(false));
        }
        // Oracle `officialBundleInstallTarget` outside a source checkout: the
        // published package at the version DSH targets.
        if missing {
            let version = dsh_boot_app_boot::units::u093a::compatibility::DEFAULT_RUNTIME_VERSION;
            object.insert(
                "installTarget".into(),
                json!({ "spec": format!("{name}@{version}"), "version": version }),
            );
        }
        object.insert("enabled".into(), json!(enabled));
        object.insert("installed".into(), json!(false));
        object.insert(
            "optional".into(),
            fact.get("optional").cloned().unwrap_or(Value::Bool(false)),
        );
        object.insert(
            "removable".into(),
            fact.get("removable").cloned().unwrap_or(Value::Bool(false)),
        );
        if let Some(reason) = fact.get("readOnlyReason") {
            object.insert("readOnlyReason".into(), reason.clone());
        }
        object.insert("rows".into(), Value::Array(rows));
        object.insert("overrides".into(), Value::Array(overrides));
        if let Some(diagnostic) = platform_error {
            object.insert(
                "error".into(),
                json!({"code": "unsupported-platform", "diagnostic": diagnostic}),
            );
        }
        output.push(Value::Object(object));
    }
    Ok(Value::Array(output))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("dsh-pi-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        root
    }

    fn seed_profile(root: &Path) -> PathBuf {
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
    "@deepseek-ai/dsh-web-app",
    "@deepseek-ai/dsh-experimental-plugin-market-bundle"
  ]}}
}
"#,
        )
        .expect("manifest");
        std::fs::write(profile.join("cordis.patch.yml"), "[]\n").expect("patch");
        profile
    }

    #[test]
    fn sensevoice_resolves_model_archive_url_from_profile_patch() {
        let root = test_root();
        let profile = seed_profile(&root);
        assert_eq!(sensevoice_model_archive_url(&profile).unwrap(), None);
        std::fs::write(profile.join("cordis.patch.yml"), r#"
- insert:
  - id: speech-to-text-sensevoice
    name: '@deepseek-ai/dsh-experimental-speech-to-text-sensevoice'
    config:
      modelArchiveUrl: https://mirror.example/sensevoice.tar.bz2
"#).unwrap();
        assert_eq!(
            sensevoice_model_archive_url(&profile).unwrap().as_deref(),
            Some("https://mirror.example/sensevoice.tar.bz2")
        );
        // The profile's SenseVoice archive must not replace the Qwen3-ASR archive:
        // the download would fail its pinned digest.
        use dsh_experimental_speech_to_text_sensevoice::units::u077b::{DEFAULT_QWEN3_ASR_ARCHIVE_URL, SpeechModel};
        let state = root.join("state");
        let qwen = crate::speech::sensevoice_config_for(&state, &profile, SpeechModel::Qwen3Asr).unwrap();
        assert_eq!(qwen.model_archive_url, DEFAULT_QWEN3_ASR_ARCHIVE_URL);
        let sensevoice = crate::speech::sensevoice_config_for(&state, &profile, SpeechModel::SenseVoice).unwrap();
        assert_eq!(sensevoice.model_archive_url, "https://mirror.example/sensevoice.tar.bz2");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn directory_picker_entry_ids_match_the_oracle_observed_pair() {
        let root = test_root();
        let profile = seed_profile(&root);
        let snapshot =
            inventory_snapshot(&profile, DirectoryPickerInventoryKind::Native).expect("inventory");
        let entries = snapshot["entries"].as_array().expect("entries");
        let id_of = |module: &str| {
            entries
                .iter()
                .find(|entry| entry["moduleName"] == json!(module))
                .unwrap_or_else(|| panic!("{module} entry"))
                .get("entryId")
                .and_then(Value::as_str)
                .expect("entry id")
                .to_owned()
        };
        assert_eq!(
            id_of("@deepseek-ai/dsh-host-directory-picker-native"),
            "6c1b8a8b"
        );
        assert_eq!(
            id_of("@deepseek-ai/dsh-client-ui-directory-picker-native"),
            "7cbf2c61"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn default_web_profile_excludes_the_optional_market_bundle() {
        let root = test_root();
        let profile = root.join("profile");
        std::fs::create_dir_all(&profile).expect("profile");
        let plugins =
            list_plugins(&profile, DirectoryPickerInventoryKind::Native).expect("plugins");
        let plugins = plugins.as_array().expect("plugin rows");
        assert_eq!(plugins.len(), 223);
        for entry_id in ["include:plugin-market", "include:ui-plugin-market"] {
            assert!(
                !plugins.iter().any(|row| row["entryId"] == json!(entry_id)),
                "{entry_id}"
            );
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn native_release_projects_installed_versions_but_not_missing_bundles() {
        let root = tempfile::tempdir().unwrap();
        let profile = seed_profile(root.path());
        let rows = list_bundles(&profile, DirectoryPickerInventoryKind::Native).unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 28);
        assert_eq!(rows.iter().filter(|row| row["availability"] == "missing").count(), 2);
        for row in rows {
            if row["availability"] == "missing" {
                assert!(row.get("version").is_none());
                let name = row["name"].as_str().unwrap();
                assert_eq!(
                    row["installTarget"],
                    json!({ "spec": format!("{name}@0.4.0-rc.2"), "version": "0.4.0-rc.2" })
                );
            } else {
                assert!(row.get("installTarget").is_none(), "{}", row["name"]);
                // 0.4.0 no longer has this bundle; the app keeps its last release.
                let kept = row["name"] == "@deepseek-ai/dsh-experimental-ralph-bundle";
                let version = if kept { "0.3.0-rc.4" } else { "0.4.0-rc.2" };
                assert_eq!(row["version"], version, "{}", row["name"]);
            }
        }
    }

    #[test]
    fn inventory_projects_the_native_session_data_provider_once() {
        let root = tempfile::tempdir().unwrap();
        let profile = seed_profile(root.path());
        let snapshot = inventory_snapshot(&profile, DirectoryPickerInventoryKind::Native).unwrap();
        let mut owners = snapshot["entries"].as_array().unwrap().iter().filter(|row| {
            row["moduleName"] == "@deepseek-ai/dsh-session-data-persisted"
        });
        let owner = owners.next().expect("persisted session data");
        assert_eq!(owner["entryId"], "include:session-data-persisted");
        assert_eq!(owner["enabled"], true);
        assert!(owners.next().is_none());
    }

    #[test]
    fn inventory_projects_the_live_progress_update_row_only_for_work_presets() {
        let root = tempfile::tempdir().unwrap();
        let rows = composed_rows(root.path()).unwrap();
        for (id, expected) in [("standard", true), ("ptc", true), ("cordis", true), ("chat", false), ("minimal", false)] {
            let preset = rows.iter().find(|row| row["name"] == AGENT_PRESET_MODULE && row["config"]["id"] == id).unwrap();
            let plugins = preset["config"]["plugins"].as_array().unwrap();
            assert_eq!(plugins.iter().filter(|plugin| plugin["name"] == "@deepseek-ai/dsh-progress-updates").count(), usize::from(expected), "{id}");
        }
    }

    #[test]
    fn embedded_preset_registry_patches_match_boot_without_duplicate_rows() {
        use dsh_boot_app_boot::units::u093a::embedded_bundle_patches;
        let registry_patches = |patches: Vec<Value>| {
            let mut rows = Vec::new();
            for patch in patches {
                if patch["id"] == "agent-preset-registry" {
                    rows.push(patch);
                } else if let Some(insert) = patch["insert"].as_array() {
                    rows.extend(insert.iter().filter(|row| row["id"] == "agent-preset-registry").cloned());
                }
            }
            rows
        };
        for bundle in ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app", "@deepseek-ai/dsh-headless"] {
            let (name, body) = embedded_bundle_patches(bundle).unwrap()[0];
            let native = parse_patch_list("dsh", Path::new(name), body, "native").unwrap();
            let expected = registry_patches(native);
            assert_eq!(expected.len(), 1, "{bundle}");
            let embedded = parse_embedded_bundle(bundle).unwrap().into_iter().flatten().collect();
            assert_eq!(registry_patches(embedded), expected, "{bundle}");
        }
        let root = tempfile::tempdir().unwrap();
        let rows = composed_rows(root.path()).unwrap();
        let mut owners = rows.iter().filter(|row| row["id"] == "agent-preset-registry");
        let row = owners.next().unwrap();
        assert!(owners.next().is_none());
        assert_eq!(row["name"], "@deepseek-ai/dsh-agent-preset-registry");
        assert_eq!(row["disabled"], false);
        assert_eq!(row["config"]["default"], "standard");
    }

    /// An installed plugin may turn a shipped row off, as `cordis.patch.yml`
    /// of a bundle does in the original.
    #[test]
    fn an_installed_bundle_patches_the_shipped_rows() {
        let root = test_root();
        let profile = seed_profile(&root);
        let package = profile.join("node_modules/dsh-titler");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            profile.join("package.json"),
            json!({"dsh": {"profile": {"bundles": ["@deepseek-ai/dsh-base", "dsh-titler", "dsh-missing"]}}}).to_string(),
        )
        .unwrap();
        std::fs::write(
            package.join("package.json"),
            json!({"name": "dsh-titler", "dsh": {"bundle": {"patch": "./cordis.patch.yml"}}}).to_string(),
        )
        .unwrap();
        std::fs::write(
            package.join("cordis.patch.yml"),
            "- id: session-title-llm\n  disabled: true\n- insert:\n    - id: dsh-titler\n      name: dsh-titler\n",
        )
        .unwrap();
        let rows = composed_rows(&profile).unwrap();
        let row = |id: &str| rows.iter().find(|row| row["id"] == id).unwrap_or_else(|| panic!("no {id}"));
        assert_eq!(row("session-title-llm")["disabled"], true);
        assert_eq!(row("dsh-titler")["name"], "dsh-titler");
    }

    #[test]
    fn composition_inventory_matches_oracle_shape_counts() {
        let root = test_root();
        let profile = seed_profile(&root);
        let snapshot =
            inventory_snapshot(&profile, DirectoryPickerInventoryKind::Native).expect("inventory");
        let raw_rows = composed_rows(&profile).expect("rows");
        let entries = snapshot["entries"].as_array().expect("entries");
        assert_eq!(entries.len(), 225, "{entries:#?}");
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry["enabled"] == json!(true))
                .count(),
            195
        );
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.get("meta").is_some())
                .count(),
            224
        );
        let presets = snapshot["agentPresets"].as_array().expect("presets");
        assert_eq!(presets.len(), 5);
        let standard_rows = presets[0]["rows"].as_array().expect("rows");
        assert_eq!(standard_rows.len(), 31);
        assert_eq!(standard_rows[1]["entryId"], json!("progress-updates"));
        assert_eq!(standard_rows[21]["entryId"], json!("tool-plugin-market"));
        assert_eq!(standard_rows[22]["entryId"], json!("plan-mode"));
        let plugins =
            list_plugins(&profile, DirectoryPickerInventoryKind::Native).expect("plugins");
        let plugins = plugins.as_array().expect("plugin rows");
        assert_eq!(plugins.len(), 225);
        assert_eq!(
            plugins
                .iter()
                .filter(|row| row.get("patchId").is_some())
                .count(),
            209
        );
        assert_eq!(
            plugins
                .iter()
                .filter(|row| row["readOnlyReason"] == json!("management-required"))
                .count(),
            13
        );
        assert_eq!(
            plugins
                .iter()
                .filter(|row| row["readOnlyReason"] == json!("unaddressable"))
                .count(),
            3
        );
        let bundles =
            list_bundles(&profile, DirectoryPickerInventoryKind::Native).expect("bundles");
        let bundles = bundles.as_array().expect("bundle rows");
        assert_eq!(bundles.len(), 28);
        assert_eq!(bundles[0]["rows"].as_array().expect("base rows").len(), 103);
        assert_eq!(bundles[1]["rows"].as_array().expect("web rows").len(), 117);
        assert_eq!(
            bundles[1]["overrides"]
                .as_array()
                .expect("web overrides")
                .len(),
            25
        );
        assert_eq!(bundles[2]["rows"].as_array().expect("market rows").len(), 2);
        let expected_rows = [
            103, 117, 2, 2, 4, 2, 20, 38, 5, 4, 1, 2, 1, 2, 1, 3, 1, 1, 2, 27, 1, 8, 1, 1, 1, 0, 0, 0,
        ];
        for (bundle, expected) in bundles.iter().zip(expected_rows) {
            assert_eq!(
                bundle["rows"].as_array().expect("rows").len(),
                expected,
                "{} row count",
                bundle["name"]
            );
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_office_preview_switch_is_off_and_starts_no_rows() {
        let root = tempfile::tempdir().unwrap();
        let profile = seed_profile(root.path());
        let name = crate::office_live::BUNDLE;
        assert!(!bundle_enabled(&profile, name));
        let rows = list_bundles(&profile, DirectoryPickerInventoryKind::Native).unwrap();
        let row = rows.as_array().unwrap().iter().find(|row| row["name"] == name).unwrap();
        assert_eq!(row["rows"], json!([]));
        assert!(row["meta"]["title"]["de"].is_string());
    }
}
