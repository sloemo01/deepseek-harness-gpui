//! Migration unit `u089a`: active-plugin package inventory request extension.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PLUGIN_PACKAGES_FIELD: &str = "dsh_plugin_packages";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginPackageEntry {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginPackageInventory {
    pub version: u32,
    pub packages: Vec<PluginPackageEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PluginPackageInventoryConfig {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}
fn default_enabled() -> bool {
    true
}
impl Default for PluginPackageInventoryConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Reject relative, absolute, drive/URL-colon package specifiers exactly as plugin inventory does.
pub fn bare_package_name(specifier: &str) -> Option<String> {
    if specifier.is_empty()
        || specifier.starts_with('.')
        || specifier.starts_with('/')
        || specifier.contains(':')
    {
        return None;
    }
    let segments: Vec<_> = specifier
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments.is_empty() {
        return None;
    }
    if segments[0].starts_with('@') {
        if segments.len() < 2 {
            return None;
        }
        Some(format!("{}/{}", segments[0], segments[1]))
    } else {
        Some(segments[0].to_owned())
    }
}

fn package_json_path(module_root: &Path) -> PathBuf {
    module_root.join("package.json")
}

/// Read nearest package identity. Blank names/versions are omitted rather than guessed.
pub fn package_identity(module_root: &Path) -> Result<Option<PluginPackageEntry>, String> {
    let path = package_json_path(module_root);
    let text = fs::read_to_string(&path).map_err(|error| {
        format!(
            "plugin-package-inventory: cannot read {}: {error}",
            path.display()
        )
    })?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| {
        format!(
            "plugin-package-inventory: invalid JSON in {}: {error}",
            path.display()
        )
    })?;
    let name = value
        .get("name")
        .and_then(|name| name.as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let Some(name) = name else { return Ok(None) };
    let version = value
        .get("version")
        .and_then(|version| version.as_str())
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned);
    Ok(Some(PluginPackageEntry {
        name: name.to_owned(),
        version,
    }))
}

/// Narrow Cordis-facing plugin fiber snapshot required by this package.
#[derive(Clone, Debug)]
pub struct PluginInventoryFiber {
    pub module_root: PathBuf,
    pub group: bool,
    pub disabled: bool,
    pub active: bool,
}

/// Collect, deduplicate, and sort package identity for active non-group fibers.
/// Unreadable package identities are reported once in `warnings` and omitted.
pub fn collect_inventory(
    fibers: &[PluginInventoryFiber],
    config: &PluginPackageInventoryConfig,
) -> (PluginPackageInventory, Vec<String>) {
    if !config.enabled {
        return (
            PluginPackageInventory {
                version: 1,
                packages: vec![],
            },
            Vec::new(),
        );
    }
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut warned = HashSet::new();
    for fiber in fibers {
        if fiber.group || fiber.disabled || !fiber.active {
            continue;
        }
        match package_identity(&fiber.module_root) {
            Ok(Some(entry)) => entries.push(entry),
            Ok(None) => {}
            Err(error) => {
                if warned.insert(fiber.module_root.clone()) {
                    warnings.push(error)
                }
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)));
    entries.dedup_by(|a, b| a.name == b.name && a.version == b.version);
    (
        PluginPackageInventory {
            version: 1,
            packages: entries,
        },
        warnings,
    )
}

/// Exact request-extension wire value inserted as top-level `dsh_plugin_packages`.
pub fn inventory_wire_value(inventory: &PluginPackageInventory) -> serde_json::Value {
    serde_json::to_value(inventory).expect("inventory is serializable")
}

/// One active, non-structural Loader entry: a bare package name, a relative or
/// absolute module path, or a `cordis:` pseudo-module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveEntry {
    /// The entry's module specifier.
    pub module_name: String,
    /// Directory the entry's module was resolved from, when the loader knows it.
    pub base_dir: Option<PathBuf>,
}

/// Directory list Node's `require.resolve.paths(name)` walks for one anchor.
pub fn node_modules_search_paths(anchor: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let start = if anchor.is_dir() {
        anchor
    } else {
        anchor.parent().unwrap_or(anchor)
    };
    let mut current = Some(start);
    while let Some(directory) = current {
        paths.push(directory.join("node_modules"));
        current = directory.parent();
    }
    paths
}

/// Find the nearest owning manifest for a relative or absolute plugin module.
pub fn nearest_manifest(module_path: &Path) -> Option<PathBuf> {
    let mut current = module_path.parent()?;
    loop {
        let manifest = current.join("package.json");
        if manifest.is_file() {
            return Some(manifest);
        }
        current = current.parent()?;
    }
}

/// Resolve one bare package without requiring it to export `./package.json`.
pub fn bare_package_manifest(package_name: &str, anchors: &[PathBuf]) -> Option<PathBuf> {
    for anchor in anchors {
        for search_path in node_modules_search_paths(anchor) {
            let manifest = search_path.join(package_name).join("package.json");
            if manifest.is_file() {
                return Some(manifest);
            }
        }
    }
    None
}

/// Resolve one active entry's owning package, or absence for a non-package loose module.
///
/// # Errors
/// `plugin-package-inventory-deepseek: cannot resolve active package "<pkg>"` for a
/// bare specifier no anchor provides, matching the oracle's throw.
pub fn resolve_entry_identity(
    entry: &ActiveEntry,
    anchors: &[PathBuf],
    tree_base: &Path,
) -> Result<Option<PluginPackageEntry>, String> {
    let tree_base = entry.base_dir.as_deref().unwrap_or(tree_base);
    let package_name = bare_package_name(&entry.module_name);
    let manifest = if let Some(package_name) = package_name {
        match bare_package_manifest(&package_name, anchors) {
            Some(manifest) => Some(manifest),
            None => {
                return Err(format!(
                    "plugin-package-inventory-deepseek: cannot resolve active package {package_name:?}"
                ));
            }
        }
    } else if entry.module_name.starts_with("cordis:") {
        None
    } else {
        let module_path = Path::new(&entry.module_name);
        let module_path = if module_path.is_absolute() {
            module_path.to_path_buf()
        } else {
            tree_base.join(module_path)
        };
        nearest_manifest(&module_path)
    };
    let Some(manifest) = manifest else {
        return Ok(None);
    };
    identity_from_manifest(&manifest)
}

/// Read one manifest's identity, omitting a version that is not a non-blank string.
fn identity_from_manifest(path: &Path) -> Result<Option<PluginPackageEntry>, String> {
    let root = path.parent().unwrap_or(path);
    package_identity(root)
}

/// Collect available identities from active entries for one request.
///
/// `unreadable` persists across requests so each module's first failure is reported once.
pub fn collect_active_plugin_packages(
    entries: &[ActiveEntry],
    anchors: &[PathBuf],
    tree_base: &Path,
    config: &PluginPackageInventoryConfig,
    unreadable: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) -> PluginPackageInventory {
    if !config.enabled {
        return PluginPackageInventory {
            version: 1,
            packages: vec![],
        };
    }
    let mut unique: Vec<PluginPackageEntry> = Vec::new();
    for entry in entries {
        match resolve_entry_identity(entry, anchors, tree_base) {
            Ok(Some(identity)) => {
                if !unique.iter().any(|existing| {
                    existing.name == identity.name && existing.version == identity.version
                }) {
                    unique.push(identity);
                }
            }
            Ok(None) => {}
            Err(error) => {
                if unreadable.insert(entry.module_name.clone()) {
                    warnings.push(error);
                }
            }
        }
    }
    unique.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.version.cmp(&right.version))
    });
    PluginPackageInventory {
        version: 1,
        packages: unique,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dsh-plugin-inventory-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_package(root: &Path, relative: &str, body: &str) {
        let directory = root.join(relative);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("package.json"), body).unwrap();
    }

    #[test]
    fn bare_package_names_reject_structural_specifiers() {
        assert_eq!(bare_package_name("@scope/pkg/sub"), Some("@scope/pkg".into()));
        assert_eq!(bare_package_name("plain"), Some("plain".into()));
        assert_eq!(bare_package_name("./relative"), None);
        assert_eq!(bare_package_name("/absolute"), None);
        assert_eq!(bare_package_name("cordis:group"), None);
        assert_eq!(bare_package_name("@scope"), None);
    }

    #[test]
    fn search_paths_walk_the_anchor_to_the_root() {
        let root = fixture("paths");
        let nested = root.join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        let paths = node_modules_search_paths(&nested);
        assert_eq!(paths[0], nested.join("node_modules"));
        assert_eq!(paths[1], root.join("a").join("node_modules"));
        assert!(paths.contains(&PathBuf::from("/node_modules")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn identity_is_read_from_the_nearest_manifest() {
        let root = fixture("identity");
        write_package(&root, "node_modules/@scope/pkg", r#"{"name":"@scope/pkg","version":"1.2.3"}"#);
        write_package(&root, "loose", r#"{"name":"loose-pkg","version":"  "}"#);
        let manifest =
            bare_package_manifest("@scope/pkg", &[root.clone()]).expect("nested anchor resolves");
        assert_eq!(
            identity_from_manifest(&manifest).unwrap(),
            Some(PluginPackageEntry {
                name: "@scope/pkg".into(),
                version: Some("1.2.3".into()),
            })
        );
        let loose = root.join("loose/package.json");
        assert_eq!(
            identity_from_manifest(&loose).unwrap(),
            Some(PluginPackageEntry {
                name: "loose-pkg".into(),
                version: None,
            })
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unresolved_bare_packages_are_reported_once() {
        let root = fixture("unresolved");
        let config = PluginPackageInventoryConfig::default();
        let entries = vec![ActiveEntry {
            module_name: "@scope/missing".into(),
            base_dir: None,
        }];
        let mut unreadable = HashSet::new();
        let mut warnings = Vec::new();
        let inventory = collect_active_plugin_packages(
            &entries,
            &[root.clone()],
            &root,
            &config,
            &mut unreadable,
            &mut warnings,
        );
        assert!(inventory.packages.is_empty());
        assert_eq!(
            warnings,
            [r#"plugin-package-inventory-deepseek: cannot resolve active package "@scope/missing""#]
        );
        // The second request stays silent for the same module.
        let mut second = Vec::new();
        collect_active_plugin_packages(
            &entries,
            &[root.clone()],
            &root,
            &config,
            &mut unreadable,
            &mut second,
        );
        assert!(second.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn active_entries_dedupe_and_sort_by_name_then_version() {
        let root = fixture("collect");
        write_package(&root, "node_modules/beta", r#"{"name":"beta","version":"2.0.0"}"#);
        write_package(&root, "node_modules/alpha2", r#"{"name":"alpha","version":"2.0.0"}"#);
        write_package(&root, "node_modules/alpha1", r#"{"name":"alpha","version":"1.0.0"}"#);
        write_package(&root, "node_modules/no-version", r#"{"name":"no-version"}"#);
        write_package(&root, "loose/plugin", r#"{"name":"loose-pkg","version":"0.1.0"}"#);
        let entries = vec![
            ActiveEntry {
                module_name: "beta".into(),
                base_dir: None,
            },
            ActiveEntry {
                module_name: "alpha2".into(),
                base_dir: None,
            },
            ActiveEntry {
                module_name: "alpha1".into(),
                base_dir: None,
            },
            // Duplicate identity collapses.
            ActiveEntry {
                module_name: "beta".into(),
                base_dir: None,
            },
            ActiveEntry {
                module_name: "no-version".into(),
                base_dir: None,
            },
            ActiveEntry {
                module_name: "./loose/plugin/index.js".into(),
                base_dir: Some(root.clone()),
            },
            ActiveEntry {
                module_name: "cordis:group".into(),
                base_dir: None,
            },
        ];
        let mut unreadable = HashSet::new();
        let mut warnings = Vec::new();
        let inventory = collect_active_plugin_packages(
            &entries,
            &[root.clone()],
            &root,
            &PluginPackageInventoryConfig::default(),
            &mut unreadable,
            &mut warnings,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            inventory.packages,
            [
                PluginPackageEntry {
                    name: "alpha".into(),
                    version: Some("1.0.0".into()),
                },
                PluginPackageEntry {
                    name: "alpha".into(),
                    version: Some("2.0.0".into()),
                },
                PluginPackageEntry {
                    name: "beta".into(),
                    version: Some("2.0.0".into()),
                },
                PluginPackageEntry {
                    name: "loose-pkg".into(),
                    version: Some("0.1.0".into()),
                },
                PluginPackageEntry {
                    name: "no-version".into(),
                    version: None,
                },
            ]
        );
        assert_eq!(
            inventory_wire_value(&inventory),
            serde_json::json!({
                "version": 1,
                "packages": [
                    {"name": "alpha", "version": "1.0.0"},
                    {"name": "alpha", "version": "2.0.0"},
                    {"name": "beta", "version": "2.0.0"},
                    {"name": "loose-pkg", "version": "0.1.0"},
                    {"name": "no-version"},
                ]
            })
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn disabled_inventory_contributes_nothing() {
        let root = fixture("disabled");
        let mut unreadable = HashSet::new();
        let mut warnings = Vec::new();
        let inventory = collect_active_plugin_packages(
            &[ActiveEntry {
                module_name: "beta".into(),
                base_dir: None,
            }],
            &[root.clone()],
            &root,
            &PluginPackageInventoryConfig { enabled: false },
            &mut unreadable,
            &mut warnings,
        );
        assert_eq!(inventory.packages, []);
        assert!(warnings.is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
