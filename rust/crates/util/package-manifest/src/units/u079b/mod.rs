//! Shared package.json, plugin display metadata, and client module artifact types.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

/// Package identity and metadata; local profile readers may accept a partial declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DshPackageManifest {
    /// Published npm package name.
    pub name: String,
    /// Published npm package version.
    pub version: String,
    /// Package summary for discovery and display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Image file relative to this manifest's directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Prevent npm publication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional_dependencies: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_dependencies: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engines: Option<DshEnginesManifest>,
    /// DSH-specific author declarations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsh: Option<DshManifest>,
}

/// Public author fields under `package.json.dsh`; a package may declare several roles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DshManifest {
    /// Manifest format version, independent of package and session versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<DshBundleManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<DshProfileManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<DshClientManifest>,
}

/// Literal text or translations indexed by lowercase language id, with required English fallback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocalizedText {
    Literal(String),
    Translations(HashMap<String, String>),
}

impl LocalizedText {
    /// Resolve a locale with exact-match then English fallback behavior.
    pub fn resolve(&self, locale: &str) -> Option<&str> {
        match self {
            Self::Literal(text) => Some(text),
            Self::Translations(map) => map
                .get(locale)
                .or_else(|| map.get("en"))
                .map(String::as_str),
        }
    }
}

/// Validated plugin display fields and diagnostics from exported locales, manifests, or icon files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginLocalizedMeta {
    /// Display title; omission preserves the consumer's technical-name fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<LocalizedText>,
    /// Display introduction after locale and package-field fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<LocalizedText>,
    /// Base64 image data URL; render as an image, not inline markup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Unmodified local metadata diagnostic; the plugin remains manageable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Runtime version requirements under `package.json.engines`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DshEnginesManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsh: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npm: Option<String>,
    #[serde(flatten)]
    pub additional: HashMap<String, String>,
}

/// The configuration layer exported by a bundle package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DshBundleManifest {
    /// Supported Host platform names; omission allows every operating system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platforms: Option<Vec<String>>,
    /// One patch file path, or an ordered list applied in sequence.
    pub patch: StringOrList,
    /// Show the bundle in GUI lists before the profile enables or installs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed_by_default: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StringOrList {
    One(String),
    Many(Vec<String>),
}

/// The bundle composition declared by a profile directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DshProfileManifest {
    /// Ordered bundle layer list, using installed package names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundles: Option<Vec<String>>,
}

/// Client module declaration read by client-modules and the client build.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DshClientManifest {
    /// Client platform identifier; the Web consumer selects `web`.
    pub platform: String,
    /// Informational package-name dependencies, not service injection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inject: Option<Vec<String>>,
    /// Boot phase-one registration barrier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub immediately: Option<bool>,
    /// Exact module-table requests beyond the implicit client baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<Vec<String>>,
}

/// Metadata of one browser module artifact, with independently evaluated stylesheet text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientModuleMeta {
    /// Stylesheets keyed by their path within the module's owning package.
    pub stylesheets: HashMap<String, ClientModuleStylesheetDescriptor>,
}

/// One stylesheet's metadata and deferred text producer.
#[derive(Clone)]
pub struct ClientModuleStylesheetDescriptor {
    pub text: fn(&dyn ClientModuleStyleContext) -> String,
}

impl std::fmt::Debug for ClientModuleStylesheetDescriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClientModuleStylesheetDescriptor(<deferred>)")
    }
}

impl PartialEq for ClientModuleStylesheetDescriptor {
    fn eq(&self, other: &Self) -> bool {
        self.text as usize == other.text as usize
    }
}

impl Eq for ClientModuleStylesheetDescriptor {}

/// Existing package-asset resolution available while producing stylesheet text.
pub trait ClientModuleStyleContext {
    /// Resolve a package asset reference without loading another module.
    fn asset(&self, reference: &str) -> String;
}

/// Dependency resolver supplied to a JavaScript compatibility module factory.
pub trait ClientBundleRequire {
    /// Resolve a previously arrived shared module synchronously.
    fn require(&self, specifier: &str) -> JsonValue;
    /// Resolve a package asset reference.
    fn asset(&self, reference: &str) -> String;
}

/// One executable browser entry or package-local chunk. Native Rust UI does not
/// execute the factory; the JS compatibility bridge owns that narrow seam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DshClientModuleManifest {
    pub id: String,
    pub chunk: Option<String>,
}

fn join_slash_path(base: &Path, slash_path: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for segment in slash_path.split('/') {
        out.push(segment);
    }
    out
}

fn valid_slash_path(path: &str) -> bool {
    !path.is_empty()
        && !Path::new(path).is_absolute()
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Path of an installed npm package below one module-resolution anchor.
pub fn package_install_path(anchor: &Path, package_name: &str) -> PathBuf {
    join_slash_path(&anchor.join("node_modules"), package_name)
}

/// Runtime anchors searched nearest-first: the current executable's directory
/// ancestry, then the current directory's ancestry. The vector is transient and
/// bounded by filesystem depth plus two seeds; no cross-process cache is kept.
pub fn runtime_resolution_anchors() -> Vec<PathBuf> {
    let mut anchors = Vec::new();
    let mut push_ancestors = |seed: PathBuf| {
        for ancestor in seed.ancestors() {
            let ancestor = ancestor.to_path_buf();
            if !anchors.contains(&ancestor) {
                anchors.push(ancestor);
            }
        }
    };
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        push_ancestors(directory.to_path_buf());
    }
    if let Ok(directory) = std::env::current_dir() {
        push_ancestors(directory);
    }
    if anchors.is_empty() {
        anchors.push(PathBuf::from("."));
    }
    anchors
}

/// Preferred runtime anchor for diagnostics and invalid-installation paths.
pub fn runtime_primary_anchor() -> PathBuf {
    runtime_resolution_anchors()
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Resolve an npm package root within explicit anchors. `source_relative` is
/// the oracle package's slash-separated workspace path used for source-tree
/// launches; installed `node_modules` resolution wins at the same anchor.
pub fn resolve_package_root_in_anchors(
    anchors: &[PathBuf],
    package_name: &str,
    source_relative: Option<&str>,
) -> Option<PathBuf> {
    if !valid_slash_path(package_name) {
        return None;
    }
    let source_relative = source_relative.filter(|path| valid_slash_path(path));
    for anchor in anchors {
        let installed = package_install_path(anchor, package_name);
        if installed.join("package.json").is_file() {
            return Some(installed);
        }
        if let Some(source_relative) = source_relative {
            let source = join_slash_path(anchor, source_relative);
            if source.join("package.json").is_file() {
                return Some(source);
            }
        }
    }
    None
}

/// Resolve an npm package root using the process runtime anchors.
pub fn resolve_runtime_package_root(
    package_name: &str,
    source_relative: Option<&str>,
) -> Option<PathBuf> {
    resolve_package_root_in_anchors(&runtime_resolution_anchors(), package_name, source_relative)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_shape_round_trips_package_json_fields() {
        let manifest: DshPackageManifest = serde_json::from_str(
            r#"{
            "name":"x","version":"1.0.0","optionalDependencies":{"a":"1"},
            "engines":{"dsh":"^1","custom":"2"},"dsh":{"manifestVersion":1}
        }"#,
        )
        .unwrap();
        assert_eq!(manifest.engines.unwrap().additional["custom"], "2");
        assert_eq!(manifest.dsh.unwrap().manifest_version, Some(1));
    }

    #[test]
    fn localized_text_uses_english_fallback() {
        let text = LocalizedText::Translations(HashMap::from([("en".into(), "Title".into())]));
        assert_eq!(text.resolve("zh"), Some("Title"));
    }

    #[test]
    fn package_resolution_prefers_installed_packages_and_accepts_source_layouts() {
        let root = std::env::temp_dir().join(format!(
            "dsh-package-resolution-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let installed = root
            .join("node_modules")
            .join("@deepseek-ai")
            .join("dsh-fixture");
        let source = root.join("packages").join("fixture");
        std::fs::create_dir_all(&installed).unwrap();
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(installed.join("package.json"), "{}").unwrap();
        std::fs::write(source.join("package.json"), "{}").unwrap();
        assert_eq!(
            resolve_package_root_in_anchors(
                &[root.clone()],
                "@deepseek-ai/dsh-fixture",
                Some("packages/fixture"),
            ),
            Some(installed)
        );
        std::fs::remove_file(
            root.join("node_modules")
                .join("@deepseek-ai")
                .join("dsh-fixture")
                .join("package.json"),
        )
        .unwrap();
        assert_eq!(
            resolve_package_root_in_anchors(
                &[root.clone()],
                "@deepseek-ai/dsh-fixture",
                Some("packages/fixture"),
            ),
            Some(source)
        );
        assert_eq!(
            resolve_package_root_in_anchors(&[root.clone()], "../escape", None),
            None
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
